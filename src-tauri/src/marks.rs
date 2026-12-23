//! Page numbers and watermarks, drawn over the pages.

use crate::document::{self, OpenedPdf};
use crate::pdf_operations::{run_blocking, save_pdf_document, PdfError, ProcessResult};
use crate::render;
use lopdf::content::Content;
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::Deserialize;
use std::path::Path;
use tauri::ipc::Response;

/// Short side of A4 in points. Page numbers grow and shrink with the page.
const REFERENCE_SIDE: f64 = 595.0;
const NUMBER_SIZE: f64 = 10.0;
const NUMBER_MARGIN: f64 = 28.0;
/// How far a watermark reaches along its line across the page, and its largest height compared
/// with the short side of the page.
const WATERMARK_LENGTH: f64 = 0.75;
const WATERMARK_HEIGHT: f64 = 0.14;
const WATERMARK_GRAY: u8 = 0x60;
const MAX_PICTURE_SIDE: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Vertical {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Horizontal {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Marks {
    Numbers {
        vertical: Vertical,
        horizontal: Horizontal,
        /// The first page that gets a number, counted from 1
        first_page: usize,
        first_number: u32,
        /// `3 / 12` instead of `3`
        show_total: bool,
    },
    Watermark {
        /// PNG of the text. Only its transparency counts. A picture works for every script,
        /// without a font in the PDF.
        picture: Vec<u8>,
        opacity: f64,
        diagonal: bool,
    },
}

/// The visible part of a page as the reader sees it, with the origin at the bottom left.
struct VisiblePage {
    width: f64,
    height: f64,
    /// From these coordinates to those of the page content
    matrix: [f64; 6],
}

fn rectangle(doc: &Document, page: &Dictionary, key: &[u8]) -> Option<[f64; 4]> {
    let values = page.get_deref(key, doc).ok()?.as_array().ok()?;
    let mut numbers = values
        .iter()
        .map(|value| doc.dereference(value).ok()?.1.as_float_f64().ok());
    let mut next = || numbers.next().flatten().filter(|number| number.is_finite());
    let (x0, y0, x1, y1) = (next()?, next()?, next()?, next()?);
    let rectangle = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
    (rectangle[2] > rectangle[0] && rectangle[3] > rectangle[1]).then_some(rectangle)
}

fn visible_page(doc: &Document, page: &Dictionary) -> VisiblePage {
    let media = rectangle(doc, page, b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let [x0, y0, x1, y1] = rectangle(doc, page, b"CropBox")
        .map(|crop| {
            [
                crop[0].max(media[0]),
                crop[1].max(media[1]),
                crop[2].min(media[2]),
                crop[3].min(media[3]),
            ]
        })
        .filter(|b| b[2] > b[0] && b[3] > b[1])
        .unwrap_or(media);
    let (width, height) = (x1 - x0, y1 - y0);
    let rotation = page
        .get_deref(b"Rotate", doc)
        .and_then(Object::as_i64)
        .unwrap_or(0)
        .rem_euclid(360);
    let (width, height, matrix) = match rotation {
        90 => (height, width, [0.0, 1.0, -1.0, 0.0, x1, y0]),
        180 => (width, height, [-1.0, 0.0, 0.0, -1.0, x1, y1]),
        270 => (height, width, [0.0, -1.0, 1.0, 0.0, x0, y1]),
        _ => (width, height, [1.0, 0.0, 0.0, 1.0, x0, y0]),
    };
    VisiblePage {
        width,
        height,
        matrix,
    }
}

fn matrix_operator(matrix: [f64; 6]) -> String {
    let numbers: Vec<String> = matrix.iter().map(|value| format!("{value:.4}")).collect();
    format!("{} cm\n", numbers.join(" "))
}

/// Width of digits, spaces and slashes in Helvetica, for a font size of 1
fn helvetica_width(text: &str) -> f64 {
    text.chars()
        .map(|c| if c.is_ascii_digit() { 0.556 } else { 0.278 })
        .sum()
}

fn number_content(
    page: &VisiblePage,
    vertical: Vertical,
    horizontal: Horizontal,
    text: &str,
    font: &str,
) -> String {
    let scale = page.width.min(page.height) / REFERENCE_SIDE;
    let (size, margin) = (NUMBER_SIZE * scale, NUMBER_MARGIN * scale);
    let free = page.width - helvetica_width(text) * size;
    let x = match horizontal {
        Horizontal::Left => margin,
        Horizontal::Center => free / 2.0,
        Horizontal::Right => free - margin,
    };
    let y = match vertical {
        Vertical::Bottom => margin,
        // Digits are about 0.7 as high as the font size.
        Vertical::Top => page.height - margin - 0.7 * size,
    };
    format!("BT 0 g 0 Tr /{font} {size:.4} Tf {x:.4} {y:.4} Td ({text}) Tj ET\n")
}

/// Places a picture that is `aspect` times as wide as high in the middle of the page.
fn watermark_content(page: &VisiblePage, diagonal: bool, aspect: f64, picture: &str) -> String {
    let (line, angle) = if diagonal {
        (page.width.hypot(page.height), page.height.atan2(page.width))
    } else {
        (page.width, 0.0)
    };
    let height =
        (WATERMARK_LENGTH * line / aspect).min(WATERMARK_HEIGHT * page.width.min(page.height));
    let width = height * aspect;
    let (sin, cos) = angle.sin_cos();
    let matrix = [
        width * cos,
        width * sin,
        -height * sin,
        height * cos,
        (page.width - width * cos + height * sin) / 2.0,
        (page.height - width * sin - height * cos) / 2.0,
    ];
    format!("{}/{picture} Do\n", matrix_operator(matrix))
}

/// The text of the watermark as an image that is transparent around the letters.
fn add_watermark_picture(
    doc: &mut Document,
    png: &[u8],
    opacity: f64,
) -> Result<(ObjectId, f64), PdfError> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(png), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_SIDE);
    limits.max_image_height = Some(MAX_PICTURE_SIDE);
    reader.limits(limits);
    let picture = reader.decode()?.into_rgba8();
    let (width, height) = picture.dimensions();
    let opacity = opacity.clamp(0.0, 1.0);
    let mask: Vec<u8> = picture
        .pixels()
        .map(|pixel| (f64::from(pixel[3]) * opacity).round() as u8)
        .collect();
    if mask.iter().all(|&alpha| alpha == 0) {
        return Err(PdfError::InvalidOperation("请输入水印文字".to_string()));
    }

    let mut image = |data: Vec<u8>, mask: Option<ObjectId>| -> Result<ObjectId, PdfError> {
        let mut dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => i64::from(width),
            "Height" => i64::from(height),
            "ColorSpace" => "DeviceGray",
            "BitsPerComponent" => 8,
        };
        if let Some(mask) = mask {
            dict.set("SMask", mask);
        }
        let mut stream = Stream::new(dict, data);
        stream.compress()?;
        Ok(doc.add_object(stream))
    };
    let pixels = mask.len();
    let mask_id = image(mask, None)?;
    let picture_id = image(vec![WATERMARK_GRAY; pixels], Some(mask_id))?;
    Ok((picture_id, f64::from(width) / f64::from(height)))
}

/// Add an entry to one kind of page resources, under a name that is still free. Resources may be
/// shared between pages, so the page gets its own copy of the lists that change.
fn add_resource(
    doc: &mut Document,
    page_id: ObjectId,
    kind: &str,
    id: ObjectId,
) -> Result<String, PdfError> {
    let dictionary = |dict: &Dictionary, key: &[u8]| {
        dict.get_deref(key, doc)
            .and_then(Object::as_dict)
            .cloned()
            .unwrap_or_default()
    };
    let mut resources = dictionary(doc.get_dictionary(page_id)?, b"Resources");
    let mut entries = dictionary(&resources, kind.as_bytes());
    let name = (1..)
        .map(|number| format!("PdfToolkit{number}"))
        .find(|name| !entries.has(name.as_bytes()))
        .expect("a free name");
    entries.set(name.as_bytes(), id);
    resources.set(kind, entries);
    doc.get_dictionary_mut(page_id)?.set("Resources", resources);
    Ok(name)
}

fn content_streams(doc: &Document, page_id: ObjectId) -> Result<Vec<Object>, PdfError> {
    let Ok(contents) = doc.get_dictionary(page_id)?.get(b"Contents") else {
        return Ok(Vec::new());
    };
    Ok(match doc.dereference(contents) {
        Ok((_, Object::Array(streams))) => streams.clone(),
        Ok((_, Object::Stream(_))) => vec![contents.clone()],
        _ => Vec::new(),
    })
}

/// What the content of a page leaves open, so that marks can be drawn in a clean state.
#[derive(Debug, Default, PartialEq)]
struct Leftover {
    text: bool,
    saved_states: usize,
    /// The content without "restore" operators that have no "save". They have no effect, but
    /// would end the state that is saved around the content.
    cleaned: Option<Vec<u8>>,
}

fn leftover(doc: &Document, streams: &[Object]) -> Leftover {
    let mut data = Vec::new();
    for stream in streams {
        let Ok(stream) = doc.dereference(stream).and_then(|(_, s)| s.as_stream()) else {
            continue;
        };
        match stream.get_plain_content() {
            Ok(content) => data.extend(content),
            Err(_) => return Leftover::default(),
        }
        data.push(b'\n');
    }
    // The tolerant parser may stop early. That is enough to count, but not to write the content
    // again.
    let complete = Content::decode_strict(&data).ok();
    let can_clean = complete.is_some();
    let Some(mut content) = complete.or_else(|| Content::decode(&data).ok()) else {
        return Leftover::default();
    };

    let mut left = Leftover::default();
    let before = content.operations.len();
    content.operations.retain(|operation| {
        match operation.operator.as_str() {
            "BT" => left.text = true,
            "ET" => left.text = false,
            "q" => left.saved_states += 1,
            "Q" if left.saved_states == 0 => return false,
            "Q" => left.saved_states -= 1,
            _ => {}
        }
        true
    });
    if can_clean && content.operations.len() < before {
        left.cleaned = content.encode().ok();
    }
    left
}

/// Draw `mark` over a page, whatever state its content leaves behind.
fn draw_over(doc: &mut Document, page_id: ObjectId, mark: &str) -> Result<(), PdfError> {
    let mut streams = content_streams(doc, page_id)?;
    let left = leftover(doc, &streams);
    if let Some(cleaned) = left.cleaned {
        let mut stream = Stream::new(Dictionary::new(), cleaned);
        stream.compress()?;
        streams = vec![doc.add_object(stream).into()];
    }

    let mut after = String::from("\n");
    if left.text {
        after.push_str("ET\n");
    }
    after.push_str(&"Q\n".repeat(left.saved_states + 1));
    after.push_str(&format!("/Artifact BMC\nq\n{mark}Q\nEMC\n"));
    let before = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let after = doc.add_object(Stream::new(Dictionary::new(), after.into_bytes()));
    streams.insert(0, before.into());
    streams.push(after.into());
    doc.get_dictionary_mut(page_id)?.set("Contents", streams);
    Ok(())
}

/// Draw the marks on `pages`, given as page index and id in `doc`. `total` is the page count of
/// the whole file. Returns the number of changed pages.
fn mark_pages(
    doc: &mut Document,
    pages: &[(usize, ObjectId)],
    total: usize,
    marks: &Marks,
) -> Result<usize, PdfError> {
    match marks {
        Marks::Numbers {
            vertical,
            horizontal,
            first_page,
            first_number,
            show_total,
        } => {
            if !(1..=total).contains(first_page) {
                return Err(PdfError::InvalidOperation(format!(
                    "起始页必须在 1 到 {total} 之间"
                )));
            }
            let number = |index: usize| u64::from(*first_number) + (index + 1 - first_page) as u64;
            let font_id = doc.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => "Helvetica",
                "Encoding" => "WinAnsiEncoding",
            });
            let mut changed = 0;
            for &(index, page_id) in pages.iter().filter(|(index, _)| index + 1 >= *first_page) {
                let text = if *show_total {
                    format!("{} / {}", number(index), number(total - 1))
                } else {
                    number(index).to_string()
                };
                let visible = visible_page(doc, doc.get_dictionary(page_id)?);
                let font = add_resource(doc, page_id, "Font", font_id)?;
                let mark = matrix_operator(visible.matrix)
                    + &number_content(&visible, *vertical, *horizontal, &text, &font);
                draw_over(doc, page_id, &mark)?;
                changed += 1;
            }
            Ok(changed)
        }
        Marks::Watermark {
            picture,
            opacity,
            diagonal,
        } => {
            let (picture_id, aspect) = add_watermark_picture(doc, picture, *opacity)?;
            for &(_, page_id) in pages {
                let visible = visible_page(doc, doc.get_dictionary(page_id)?);
                let name = add_resource(doc, page_id, "XObject", picture_id)?;
                let mark = matrix_operator(visible.matrix)
                    + &watermark_content(&visible, *diagonal, aspect, &name);
                draw_over(doc, page_id, &mark)?;
            }
            Ok(pages.len())
        }
    }
}

fn mark_file(
    file_path: &str,
    password: Option<&str>,
    marks: &Marks,
    output_path: &str,
) -> Result<usize, PdfError> {
    let opened = document::open_for_editing(Path::new(file_path), password)?;
    let ids = opened.pages.clone();
    let pages: Vec<(usize, ObjectId)> = ids.iter().copied().enumerate().collect();
    let mut doc = opened.into_pages(&ids)?;
    let changed = mark_pages(&mut doc, &pages, ids.len(), marks)?;
    save_pdf_document(&mut doc, output_path, ids.len(), None)?;
    Ok(changed)
}

/// One page (index from 0) with its marks, as a PDF of its own
fn marked_page(mut opened: OpenedPdf, index: usize, marks: &Marks) -> Result<Vec<u8>, PdfError> {
    let total = opened.pages.len();
    let page_id = *opened
        .pages
        .get(index)
        .ok_or_else(|| PdfError::InvalidOperation(format!("没有第 {} 页", index + 1)))?;
    let mut doc = opened.with_pages(&[page_id])?;
    mark_pages(&mut doc, &[(index, page_id)], total, marks)?;
    let mut data = Vec::new();
    doc.save_to(&mut data)?;
    Ok(data)
}

/// Save a copy with page numbers or a watermark
#[tauri::command]
pub async fn mark_pdf(
    file_path: String,
    password: Option<String>,
    marks: Marks,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        let changed = mark_file(&file_path, password.as_deref(), &marks, &output_path)?;
        let what = match marks {
            Marks::Numbers { .. } => "页码",
            Marks::Watermark { .. } => "水印",
        };
        Ok(ProcessResult {
            message: format!("已为 {changed} 页添加{what}"),
            output_path: Some(output_path),
        })
    })
    .await
}

/// A JPEG of one page (numbers start at 1) as `mark_pdf` would save it
#[tauri::command]
pub async fn preview_marks(
    file_path: String,
    password: Option<String>,
    marks: Marks,
    page: usize,
    max_side: u32,
) -> Result<Response, PdfError> {
    run_blocking(move || {
        let opened = document::open_for_editing(Path::new(&file_path), password.as_deref())?;
        let index = page
            .checked_sub(1)
            .ok_or_else(|| PdfError::InvalidOperation("页码从 1 开始".to_string()))?;
        let data = marked_page(opened, index, &marks)?;
        render::picture_of_single_page(data, max_side.clamp(16, 2000)).map(Response::new)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Opening;
    use image::RgbImage;
    use std::fs;
    use tempfile::tempdir;

    /// A page that shows 100 x 200 points, starting at (30, 40), when it is not rotated
    fn pdf(path: &Path, rotations: &[i64], content: &str) {
        let mut doc = Document::with_version("1.5");
        let root_id = doc.new_object_id();
        // Shared by all pages, to see that each page gets its own changes
        let content_id = doc.add_object(Stream::new(Dictionary::new(), content.into()));
        let resources_id = doc.add_object(dictionary! { "Font" => Dictionary::new() });
        let kids: Vec<Object> = rotations
            .iter()
            .map(|&rotation| {
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => root_id, "Rotate" => rotation,
                    "MediaBox" => vec![0.into(), 0.into(), 400.into(), 400.into()],
                    "CropBox" => vec![30.into(), 40.into(), 130.into(), 240.into()],
                    "Contents" => content_id, "Resources" => resources_id,
                })
                .into()
            })
            .collect();
        doc.objects.insert(
            root_id,
            dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids }.into(),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root_id });
        doc.trailer.set("Root", catalog_id);
        doc.save(path).expect("fixture");
    }

    fn numbers(vertical: Vertical, horizontal: Horizontal, first_page: usize) -> Marks {
        Marks::Numbers {
            vertical,
            horizontal,
            first_page,
            first_number: 8,
            show_total: false,
        }
    }

    fn watermark(diagonal: bool) -> Marks {
        // Twice as wide as high, opaque, except for the left half
        let picture = image::RgbaImage::from_fn(40, 20, |x, _| {
            image::Rgba([0, 0, 0, if x < 20 { 0 } else { 255 }])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("png");
        Marks::Watermark {
            picture: png.into_inner(),
            opacity: 0.5,
            diagonal,
        }
    }

    fn preview(path: &Path, index: usize, marks: &Marks) -> RgbImage {
        let Opening::Ready(opened) = document::open(path, None).expect("open") else {
            panic!("locked");
        };
        let data = marked_page(*opened, index, marks).expect("marked page");
        let side = 800;
        let jpeg = render::picture_of_single_page(data, side).expect("picture");
        image::load_from_memory(&jpeg).expect("jpeg").into_rgb8()
    }

    /// Bounds of everything that is darker than `limit`, as fractions of the page
    fn dark_area(picture: &RgbImage, limit: u8) -> [f64; 4] {
        let mut bounds = [1.0, 1.0, 0.0, 0.0];
        for (x, y, _) in picture.enumerate_pixels().filter(|(_, _, p)| p[0] < limit) {
            let x = f64::from(x) / f64::from(picture.width());
            let y = f64::from(y) / f64::from(picture.height());
            bounds = [
                f64::min(bounds[0], x),
                f64::min(bounds[1], y),
                f64::max(bounds[2], x),
                f64::max(bounds[3], y),
            ];
        }
        bounds
    }

    #[test]
    fn numbers_stand_upright_in_the_chosen_corner() {
        let temp_dir = tempdir().expect("temp dir");
        let path = temp_dir.path().join("source.pdf");
        pdf(&path, &[0, 90, 180, 270, -90], "");
        for index in 0..5 {
            for (vertical, horizontal) in [
                (Vertical::Top, Horizontal::Left),
                (Vertical::Bottom, Horizontal::Center),
                (Vertical::Bottom, Horizontal::Right),
            ] {
                let picture = preview(&path, index, &numbers(vertical, horizontal, index + 1));
                let [x0, y0, x1, y1] = dark_area(&picture, 200);
                let context =
                    format!("page {index} {vertical:?} {horizontal:?}: {x0} {y0} {x1} {y1}");
                assert!(x1 > x0 && y1 > y0, "{context}");
                // Digits are higher than wide.
                let (width, height) = (f64::from(picture.width()), f64::from(picture.height()));
                assert!((y1 - y0) * height > (x1 - x0) * width, "{context}");
                match vertical {
                    Vertical::Top => assert!(y1 < 0.15, "{context}"),
                    Vertical::Bottom => assert!(y0 > 0.85, "{context}"),
                }
                match horizontal {
                    Horizontal::Left => assert!(x1 < 0.15, "{context}"),
                    Horizontal::Center => assert!((x0 + x1 - 1.0).abs() < 0.03, "{context}"),
                    Horizontal::Right => assert!(x0 > 0.85, "{context}"),
                }
            }
        }
    }

    #[test]
    fn watermarks_are_centered_and_see_through() {
        let temp_dir = tempdir().expect("temp dir");
        let path = temp_dir.path().join("source.pdf");
        pdf(&path, &[0, 90], "");
        for index in 0..2 {
            let picture = preview(&path, index, &watermark(false));
            let [x0, y0, x1, y1] = dark_area(&picture, 220);
            // The visible half starts in the middle of the page.
            assert!((x0 - 0.5).abs() < 0.02, "{x0}");
            assert!((y0 + y1 - 1.0).abs() < 0.02, "{y0} {y1}");
            let pixel = picture.get_pixel(
                (f64::from(picture.width()) * (x0 + x1) / 2.0) as u32,
                picture.height() / 2,
            );
            assert!(pixel[0].abs_diff(0xB0) < 6, "{pixel:?}");

            // Diagonal text rises to the right.
            let [x0, y0, x1, y1] = dark_area(&preview(&path, index, &watermark(true)), 220);
            assert!(x0 + x1 > 1.04 && y0 + y1 < 0.96, "{x0} {y0} {x1} {y1}");
        }
    }

    #[test]
    fn marks_do_not_depend_on_what_the_content_leaves_behind() {
        let temp_dir = tempdir().expect("temp dir");
        let path = temp_dir.path().join("source.pdf");
        let marks = numbers(Vertical::Bottom, Horizontal::Center, 1);
        pdf(&path, &[0], "");
        let expected = preview(&path, 0, &marks);
        for content in [
            "0.1 0 0 0.1 9 9 cm 1 g",
            "q q 0.1 0 0 0.1 9 9 cm 1 g",
            "Q 0.1 0 0 0.1 9 9 cm Q Q 1 g",
            "BT 3 Tr 0.1 0 0 0.1 9 9 cm",
        ] {
            pdf(&path, &[0], content);
            assert!(preview(&path, 0, &marks) == expected, "{content}");
        }

        // A "restore" without a "save" changes nothing: this square is where it always was.
        pdf(&path, &[0], "1 0 0 1 50 100 cm Q 0 0 50 50 re f");
        let [x0, _, _, y1] = dark_area(&preview(&path, 0, &watermark(false)), 64);
        assert!(
            (x0 - 0.2).abs() < 0.02 && (y1 - 0.7).abs() < 0.02,
            "{x0} {y1}"
        );
    }

    #[test]
    fn all_pages_are_kept_and_numbering_can_start_later() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = temp_dir.path().join("source.pdf");
        pdf(&source, &[0; 12], "0 0 1 rg 60 100 20 20 re f");
        let before = fs::read(&source)?;
        let output = temp_dir.path().join("out.pdf");
        let marks = Marks::Numbers {
            vertical: Vertical::Bottom,
            horizontal: Horizontal::Right,
            first_page: 3,
            first_number: 5,
            show_total: true,
        };
        let changed = mark_file(
            &source.to_string_lossy(),
            None,
            &marks,
            &output.to_string_lossy(),
        )?;
        assert_eq!(changed, 10);
        assert_eq!(fs::read(&source)?, before);

        let doc = Document::load(&output)?;
        let texts: Vec<String> = doc
            .get_pages()
            .values()
            .map(|&id| {
                let content = doc.get_page_content(id);
                let content = String::from_utf8_lossy(&content).into_owned();
                assert!(content.contains("60 100 20 20 re"), "{content}");
                let text = content.split_once(" Td (").map(|(_, rest)| rest);
                text.map_or(String::new(), |rest| {
                    rest.split(')').next().unwrap_or_default().to_string()
                })
            })
            .collect();
        assert_eq!(texts.len(), 12);
        assert_eq!(texts[..4], ["", "", "5 / 14", "6 / 14"]);
        assert_eq!(texts[11], "14 / 14");
        Ok(())
    }

    #[test]
    fn unusable_marks_are_rejected() {
        let temp_dir = tempdir().expect("temp dir");
        let source = temp_dir.path().join("source.pdf");
        pdf(&source, &[0, 0], "");
        let output = temp_dir.path().join("out.pdf");
        let empty = Marks::Watermark {
            picture: Vec::new(),
            opacity: 0.5,
            diagonal: true,
        };
        for marks in [
            numbers(Vertical::Top, Horizontal::Left, 0),
            numbers(Vertical::Top, Horizontal::Left, 3),
            empty,
        ] {
            let (source, output) = (source.to_string_lossy(), output.to_string_lossy());
            assert!(mark_file(&source, None, &marks, &output).is_err());
        }
        assert!(!output.exists());
    }

    #[test]
    fn the_frontend_format_is_understood() {
        let marks: Marks = serde_json::from_str(
            r#"{"kind":"numbers","vertical":"bottom","horizontal":"center","firstPage":2,"firstNumber":1,"showTotal":true}"#,
        )
        .expect("numbers");
        assert!(matches!(marks, Marks::Numbers { first_page: 2, .. }));
        let marks: Marks = serde_json::from_str(
            r#"{"kind":"watermark","picture":[1,2],"opacity":0.3,"diagonal":true}"#,
        )
        .expect("watermark");
        assert!(matches!(marks, Marks::Watermark { diagonal: true, .. }));
    }
}
