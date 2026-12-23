//! Page pictures: thumbnails for the page tools, and PDF to images.

use crate::document::{self, Opening};
use crate::fonts;
use crate::pdf_operations::{pdf_path_error, run_blocking, PdfError, ProcessResult};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::object::ObjectIdentifier;
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::{ExtendedColorType, RgbImage};
use lopdf::ObjectId;
use std::fs;
use std::io::BufWriter;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::ipc::{Channel, Response};
use tauri::State;

const THUMBNAIL_QUALITY: u8 = 80;
const IMAGE_QUALITY: u8 = 90;
/// The largest picture of one page, about 800 MB in memory (A0 at 300 DPI has 140 million pixels).
const MAX_PAGE_PIXELS: f64 = 200_000_000.0;
/// Pages are drawn in parallel as long as their pictures together stay below this.
const MAX_PARALLEL_PIXELS: f64 = 100_000_000.0;
const MAX_WORKERS: usize = 4;
/// Fonts and images stay in memory while they may be reused. Start over after this many pages.
const PAGES_PER_CACHE: usize = 16;

/// A PDF that is ready to be drawn.
struct RenderDocument {
    pdf: Pdf,
    /// Index into `pdf.pages()` for each page, or `None` if the renderer does not know the page.
    pages: Vec<Option<usize>>,
}

impl RenderDocument {
    fn open(path: &Path, password: Option<&str>) -> Result<Self, PdfError> {
        let mut opened = match document::open(path, password)? {
            Opening::Ready(opened) => opened,
            Opening::NeedsPassword => {
                return Err(PdfError::InvalidOperation(
                    "这个 PDF 已加密，需要密码才能打开".to_string(),
                ))
            }
        };

        // Page numbers come from `document`, and pages are matched by object: the renderer may
        // count the pages of a damaged file differently.
        let data = fs::read(path).map_err(|error| pdf_path_error("读取 PDF", path, error))?;
        let direct = Pdf::new_with_password(data, password.unwrap_or(""))
            .ok()
            .map(|pdf| Self::new(pdf, &opened.source_pages));
        if let Some(direct) = direct {
            if direct.pages.iter().all(Option::is_some) {
                return Ok(direct);
            }
        }

        // The renderer cannot read the file as it is, so give it a cleaned-up copy.
        let mut copy = Vec::new();
        opened
            .doc
            .save_to(&mut copy)
            .map_err(|error| pdf_path_error("读取 PDF", path, error))?;
        let pages: Vec<Option<ObjectId>> = opened.pages.iter().copied().map(Some).collect();
        let pdf = Pdf::new(copy).map_err(|error| pdf_path_error("读取 PDF", path, error))?;
        Ok(Self::new(pdf, &pages))
    }

    fn new(pdf: Pdf, page_ids: &[Option<ObjectId>]) -> Self {
        let known: std::collections::HashMap<ObjectIdentifier, usize> = pdf
            .pages()
            .iter()
            .enumerate()
            .filter_map(|(index, page)| Some((page.raw().obj_id()?, index)))
            .collect();
        let pages = page_ids
            .iter()
            .map(|id| {
                let (number, generation) = (*id)?;
                let id = ObjectIdentifier::new(number, i32::from(generation));
                known.get(&id).copied()
            })
            .collect();
        Self { pdf, pages }
    }

    fn page(&self, index: usize) -> Result<&Page<'_>, PdfError> {
        self.pages
            .get(index)
            .copied()
            .flatten()
            .and_then(|position| self.pdf.pages().get(position))
            .ok_or_else(|| PdfError::InvalidOperation(format!("第 {} 页无法读取", index + 1)))
    }
}

fn interpreter_settings() -> InterpreterSettings {
    InterpreterSettings {
        font_resolver: Arc::new(fonts::resolve),
        ..Default::default()
    }
}

/// Size in pixels of a page drawn at `scale`. A partly covered pixel at the edge counts.
fn pixel_size((width, height): (f32, f32), scale: f64) -> (f64, f64) {
    let pixels = |length: f32| (f64::from(length) * scale - 0.01).ceil().max(1.0);
    (pixels(width), pixels(height))
}

fn render_page<'a>(
    page: &'a Page<'a>,
    scale: f64,
    cache: &RenderCache<'a>,
) -> Result<RgbImage, PdfError> {
    let (page_width, page_height) = page.render_dimensions();
    let (width, height) = pixel_size((page_width, page_height), scale);
    if width * height > MAX_PAGE_PIXELS || width.max(height) > f64::from(u16::MAX) {
        return Err(PdfError::InvalidOperation(
            "页面太大，请选择较低的 DPI".to_string(),
        ));
    }

    // The renderer rounds down, so aim at the middle of the last pixel.
    let settings = PixmapSettings {
        x_scale: ((width + 0.5) / f64::from(page_width)) as f32,
        y_scale: ((height + 0.5) / f64::from(page_height)) as f32,
        bg_color: WHITE,
    };
    let pixmap = catch_unwind(AssertUnwindSafe(|| {
        hayro::render(
            page,
            cache,
            &interpreter_settings(),
            &RenderSettings::default(),
            &settings,
        )
    }))
    .map_err(|_| PdfError::InvalidOperation("页面内容已损坏".to_string()))?;

    // The background is opaque, so the alpha channel can be dropped.
    let rgb = pixmap
        .data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, _]| [r, g, b])
        .collect();
    RgbImage::from_raw(u32::from(pixmap.width()), u32::from(pixmap.height()), rgb)
        .ok_or_else(|| PdfError::InvalidOperation("页面内容已损坏".to_string()))
}

fn encode_jpeg(
    image: &RgbImage,
    quality: u8,
    dpi: Option<u32>,
    target: impl std::io::Write,
) -> Result<(), PdfError> {
    let mut encoder = JpegEncoder::new_with_quality(target, quality);
    if let Some(dpi) = dpi {
        encoder.set_pixel_density(PixelDensity::dpi(dpi as u16));
    }
    encoder.encode(
        image.as_raw(),
        image.width(),
        image.height(),
        ExtendedColorType::Rgb8,
    )?;
    Ok(())
}

fn encode_png(image: &RgbImage, dpi: u32, target: impl std::io::Write) -> Result<(), PdfError> {
    let write_error = |error: png::EncodingError| PdfError::Io(error.into());
    let mut encoder = png::Encoder::new(target, image.width(), image.height());
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels_per_meter = (f64::from(dpi) / 0.0254).round() as u32;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: pixels_per_meter,
        yppu: pixels_per_meter,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header().map_err(write_error)?;
    writer
        .write_image_data(image.as_raw())
        .map_err(write_error)?;
    writer.finish().map_err(write_error)
}

fn render_thumbnail(
    document: &RenderDocument,
    index: usize,
    max_side: u32,
) -> Result<Vec<u8>, PdfError> {
    page_jpeg(document.page(index)?, max_side)
}

/// A JPEG of the only page of a PDF
pub fn picture_of_single_page(data: Vec<u8>, max_side: u32) -> Result<Vec<u8>, PdfError> {
    let unreadable = || PdfError::InvalidOperation("无法显示这一页".to_string());
    let pdf = Pdf::new(data).map_err(|_| unreadable())?;
    page_jpeg(pdf.pages().first().ok_or_else(unreadable)?, max_side)
}

fn page_jpeg(page: &Page<'_>, max_side: u32) -> Result<Vec<u8>, PdfError> {
    let (width, height) = page.render_dimensions();
    let scale = f64::from(max_side) / f64::from(width.max(height));
    let image = render_page(page, scale, &RenderCache::new())?;
    let mut jpeg = Vec::new();
    encode_jpeg(&image, THUMBNAIL_QUALITY, None, &mut jpeg)?;
    Ok(jpeg)
}

#[derive(PartialEq, Eq, Clone)]
struct ThumbnailKey {
    path: PathBuf,
    password: Option<String>,
    size: u64,
    modified: Option<SystemTime>,
}

/// The document whose thumbnails were asked for last, so that it is not read again for each page.
#[derive(Default)]
pub struct ThumbnailState(Mutex<Option<(ThumbnailKey, Arc<RenderDocument>)>>);

impl ThumbnailState {
    fn document(
        &self,
        path: &str,
        password: Option<String>,
    ) -> Result<Arc<RenderDocument>, PdfError> {
        let path = PathBuf::from(path);
        let metadata =
            fs::metadata(&path).map_err(|error| pdf_path_error("读取 PDF", &path, error))?;
        let key = ThumbnailKey {
            path,
            password,
            size: metadata.len(),
            modified: metadata.modified().ok(),
        };

        // Held while loading, so that parallel requests load the document once.
        let mut current = self.0.lock().unwrap_or_else(|poisoned| {
            let mut guard = poisoned.into_inner();
            *guard = None;
            guard
        });
        if let Some((current_key, document)) = current.as_ref() {
            if *current_key == key {
                return Ok(document.clone());
            }
        }
        *current = None;
        let document = Arc::new(RenderDocument::open(&key.path, key.password.as_deref())?);
        *current = Some((key, document.clone()));
        Ok(document)
    }
}

/// A JPEG of one page (numbers start at 1) whose longer side has `max_side` pixels
#[tauri::command]
pub async fn page_thumbnail(
    state: State<'_, Arc<ThumbnailState>>,
    file_path: String,
    password: Option<String>,
    page: usize,
    max_side: u32,
) -> Result<Response, PdfError> {
    let state = state.inner().clone();
    run_blocking(move || {
        let document = state.document(&file_path, password)?;
        let index = page
            .checked_sub(1)
            .ok_or_else(|| PdfError::InvalidOperation("页码从 1 开始".to_string()))?;
        render_thumbnail(&document, index, max_side.clamp(16, 2000)).map(Response::new)
    })
    .await
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutputFormat {
    Png,
    Jpeg,
}

impl OutputFormat {
    fn parse(format: &str) -> Result<Self, PdfError> {
        match format.trim().to_lowercase().as_str() {
            "png" => Ok(Self::Png),
            "jpg" | "jpeg" => Ok(Self::Jpeg),
            other => Err(PdfError::InvalidOperation(format!(
                "不支持的图片格式：{other}（支持 PNG 和 JPG）"
            ))),
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}

fn validate_dpi(dpi: u32) -> Result<u32, PdfError> {
    if (9..=2400).contains(&dpi) {
        Ok(dpi)
    } else {
        Err(PdfError::InvalidOperation(
            "DPI 必须在 9 到 2400 之间".to_string(),
        ))
    }
}

fn image_paths(
    file_path: &Path,
    output_dir: &Path,
    count: usize,
    format: OutputFormat,
) -> Vec<PathBuf> {
    let base_name = file_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("page");
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_millis())
        .unwrap_or_default();
    let digits = count.to_string().len();
    (1..=count)
        .map(|number| {
            output_dir.join(format!(
                "{base_name}_{timestamp}-{number:0digits$}.{}",
                format.extension()
            ))
        })
        .collect()
}

/// Write one picture per page. If any page fails, no pictures are left behind.
fn convert_to_images(
    file_path: &Path,
    password: Option<&str>,
    output_dir: &Path,
    format: OutputFormat,
    dpi: u32,
    on_page: impl Fn(usize) + Sync,
) -> Result<usize, PdfError> {
    fs::create_dir_all(output_dir)?;
    let document = RenderDocument::open(file_path, password)?;
    let count = document.pages.len();
    let scale = f64::from(dpi) / 72.0;

    let mut largest: f64 = 1.0;
    for index in 0..count {
        let (width, height) = pixel_size(document.page(index)?.render_dimensions(), scale);
        largest = largest.max(width * height);
    }
    let workers = ((MAX_PARALLEL_PIXELS / largest) as usize)
        .min(MAX_WORKERS)
        .min(std::thread::available_parallelism().map_or(1, usize::from))
        .clamp(1, count);

    let paths = image_paths(file_path, output_dir, count, format);
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let error = Mutex::new(None);

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let mut cache = RenderCache::new();
                let mut cached_pages = 0;
                while !failed.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= count {
                        break;
                    }
                    if cached_pages == PAGES_PER_CACHE {
                        cache = RenderCache::new();
                        cached_pages = 0;
                    }
                    cached_pages += 1;

                    let result = document
                        .page(index)
                        .and_then(|page| render_page(page, scale, &cache))
                        .and_then(|image| write_image(&image, &paths[index], format, dpi));
                    match result {
                        Ok(()) => on_page(done.fetch_add(1, Ordering::Relaxed) + 1),
                        Err(page_error) => {
                            failed.store(true, Ordering::Relaxed);
                            if let Ok(mut error) = error.lock() {
                                error.get_or_insert((index, page_error));
                            }
                        }
                    }
                }
            });
        }
    });

    if let Some((index, page_error)) = error.into_inner().unwrap_or_default() {
        for path in &paths {
            let _ = fs::remove_file(path);
        }
        return Err(PdfError::InvalidOperation(format!(
            "第 {} 页转换失败：{}",
            index + 1,
            page_error
        )));
    }
    Ok(count)
}

fn write_image(
    image: &RgbImage,
    path: &Path,
    format: OutputFormat,
    dpi: u32,
) -> Result<(), PdfError> {
    let mut file = BufWriter::new(fs::File::create_new(path)?);
    match format {
        OutputFormat::Png => encode_png(image, dpi, &mut file)?,
        OutputFormat::Jpeg => encode_jpeg(image, IMAGE_QUALITY, Some(dpi), &mut file)?,
    }
    std::io::Write::flush(&mut file)?;
    Ok(())
}

/// Convert PDF pages to images. `on_page` receives the number of finished pages.
#[tauri::command]
pub async fn pdf_to_images(
    file_path: String,
    password: Option<String>,
    output_dir: String,
    format: String,
    dpi: Option<u32>,
    on_page: Channel<usize>,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        let dpi = validate_dpi(dpi.unwrap_or(150))?;
        let format = OutputFormat::parse(&format)?;
        let count = convert_to_images(
            Path::new(&file_path),
            password.as_deref(),
            Path::new(&output_dir),
            format,
            dpi,
            |done| {
                let _ = on_page.send(done);
            },
        )?;

        Ok(ProcessResult {
            message: format!(
                "已转换为 {} 张 {} 图片（{} DPI）",
                count,
                format.extension().to_uppercase(),
                dpi
            ),
            output_path: Some(output_dir),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document;
    use lopdf::{dictionary, Document, Object, Stream};
    use tempfile::tempdir;

    /// Pages of 72 x 144 points: red, green and blue in turn, with a white top half.
    fn color_pdf(path: &Path, pages: usize, rotate_first: i64) {
        let mut doc = Document::with_version("1.5");
        let root_id = doc.new_object_id();
        let kids: Vec<Object> = (0..pages)
            .map(|index| {
                let color = ["1 0 0", "0 1 0", "0 0 1"][index % 3];
                let content = format!("{color} rg 0 0 72 72 re f");
                let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => root_id, "Contents" => content_id,
                    "MediaBox" => vec![0.into(), 0.into(), 72.into(), 144.into()],
                    "Rotate" => if index == 0 { rotate_first } else { 0 },
                })
                .into()
            })
            .collect();
        doc.objects.insert(
            root_id,
            dictionary! { "Type" => "Pages", "Count" => pages as i64, "Kids" => kids }.into(),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root_id });
        doc.trailer.set("Root", catalog_id);
        doc.save(path).expect("fixture");
    }

    fn output_files(directory: &Path) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = fs::read_dir(directory)
            .expect("output")
            .map(|entry| entry.expect("entry").path())
            .collect();
        files.sort();
        files
    }

    fn assert_color(actual: [u8; 3], expected: [u8; 3]) {
        let close = actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 6);
        assert!(close, "{actual:?} is not {expected:?}");
    }

    #[test]
    fn every_page_becomes_a_picture_in_order() {
        let temp_dir = tempdir().expect("temp dir");
        let source = temp_dir.path().join("colors.pdf");
        color_pdf(&source, 35, 90);

        for format in [OutputFormat::Png, OutputFormat::Jpeg] {
            let output = temp_dir.path().join(format.extension());
            let calls = AtomicUsize::new(0);
            let count = convert_to_images(&source, None, &output, format, 144, |_| {
                calls.fetch_add(1, Ordering::Relaxed);
            })
            .expect("conversion");

            let files = output_files(&output);
            assert_eq!((count, files.len(), calls.into_inner()), (35, 35, 35));
            for (index, file) in files.iter().enumerate() {
                let picture = image::open(file).expect("picture").to_rgb8();
                let color = [[255, 0, 0], [0, 255, 0], [0, 0, 255]][index % 3];
                if index == 0 {
                    // Turned clockwise: the bottom is now on the left.
                    assert_eq!(picture.dimensions(), (288, 144));
                    assert_color(picture.get_pixel(20, 70).0, color);
                    assert_color(picture.get_pixel(260, 70).0, [255, 255, 255]);
                } else {
                    assert_eq!(picture.dimensions(), (144, 288));
                    assert_color(picture.get_pixel(70, 260).0, color);
                    assert_color(picture.get_pixel(70, 20).0, [255, 255, 255]);
                }
            }
        }
    }

    #[test]
    fn pictures_record_their_resolution() {
        let temp_dir = tempdir().expect("temp dir");
        let source = temp_dir.path().join("colors.pdf");
        color_pdf(&source, 1, 0);
        convert_to_images(
            &source,
            None,
            &temp_dir.path().join("out"),
            OutputFormat::Png,
            300,
            |_| {},
        )
        .expect("conversion");

        let file = fs::File::open(&output_files(&temp_dir.path().join("out"))[0]).expect("file");
        let reader = png::Decoder::new(std::io::BufReader::new(file))
            .read_info()
            .expect("PNG");
        let dimensions = reader.info().pixel_dims.expect("resolution");
        assert_eq!((dimensions.xppu, dimensions.yppu), (11811, 11811));
    }

    #[test]
    fn a_page_that_is_too_large_leaves_no_pictures() {
        let temp_dir = tempdir().expect("temp dir");
        let source = temp_dir.path().join("large.pdf");
        color_pdf(&source, 3, 0);
        let mut doc = Document::load(&source).expect("fixture");
        let last = doc.page_iter().last().expect("page");
        doc.get_dictionary_mut(last).expect("page").set(
            "MediaBox",
            vec![0.into(), 0.into(), 14400.into(), 14400.into()],
        );
        doc.save(&source).expect("fixture");

        let output = temp_dir.path().join("out");
        let error = convert_to_images(&source, None, &output, OutputFormat::Png, 600, |_| {})
            .expect_err("too large");
        assert!(error.to_string().contains("第 3 页"), "{error}");
        assert!(error.to_string().contains("较低的 DPI"), "{error}");
        assert!(output_files(&output).is_empty());
    }

    #[test]
    fn thumbnails_show_the_page_with_that_number() {
        let temp_dir = tempdir().expect("temp dir");
        let source = temp_dir.path().join("colors.pdf");
        color_pdf(&source, 3, 0);

        // Page 1 is listed again at the end, which the renderer itself would skip.
        let mut doc = Document::load(&source).expect("fixture");
        let root_id = doc
            .catalog()
            .and_then(|catalog| catalog.get(b"Pages"))
            .and_then(Object::as_reference)
            .expect("root");
        let mut kids: Vec<Object> = doc.page_iter().map(Object::Reference).collect();
        kids.push(kids[0].clone());
        doc.get_dictionary_mut(root_id)
            .expect("root")
            .set("Kids", kids);
        doc.save(&source).expect("fixture");

        let state = ThumbnailState::default();
        let document = state
            .document(&source.to_string_lossy(), None)
            .expect("document");
        for (index, color) in [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 0, 0]]
            .into_iter()
            .enumerate()
        {
            let jpeg = render_thumbnail(&document, index, 100).expect("thumbnail");
            let picture = image::load_from_memory(&jpeg).expect("JPEG").to_rgb8();
            assert_eq!(picture.dimensions(), (50, 100));
            assert_color(picture.get_pixel(25, 90).0, color);
        }
        assert!(render_thumbnail(&document, 4, 100).is_err());
    }

    #[test]
    fn protected_files_are_drawn_with_their_password() {
        let temp_dir = tempdir().expect("temp dir");
        let source = temp_dir.path().join("colors.pdf");
        color_pdf(&source, 2, 0);
        let mut doc = Document::load(&source).expect("fixture");
        document::encrypt(&mut doc, "密码 1").expect("encrypt");
        doc.save(&source).expect("fixture");

        let state = ThumbnailState::default();
        let path = source.to_string_lossy();
        assert!(state.document(&path, None).is_err());
        assert!(state.document(&path, Some("wrong".to_string())).is_err());
        let document = state
            .document(&path, Some("密码 1".to_string()))
            .expect("document");
        assert!(render_thumbnail(&document, 1, 100).is_ok());
    }

    #[test]
    fn formats_and_resolutions_are_checked() {
        for dpi in [9, 150, 2400] {
            assert_eq!(validate_dpi(dpi).expect("valid"), dpi);
        }
        assert!(validate_dpi(8).is_err());
        assert!(validate_dpi(2401).is_err());

        for (name, format) in [
            ("png", OutputFormat::Png),
            ("PNG", OutputFormat::Png),
            ("jpg", OutputFormat::Jpeg),
            ("JPEG", OutputFormat::Jpeg),
        ] {
            assert_eq!(OutputFormat::parse(name).expect("valid"), format);
        }
        assert!(OutputFormat::parse("tiff").is_err());
        assert!(OutputFormat::parse("").is_err());
    }
}
