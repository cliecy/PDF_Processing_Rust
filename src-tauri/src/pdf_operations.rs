use crate::document::{self, Lock, Opening};
use lopdf::{Document, Object, ObjectId};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum PdfError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("PDF error: {0}")]
    Pdf(#[from] lopdf::Error),
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("{0}")]
    InvalidOperation(String),
}

impl serde::Serialize for PdfError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

#[derive(Debug, Serialize)]
pub struct PdfInfo {
    pub page_count: usize,
    pub file_size: u64,
    pub title: Option<String>,
    pub author: Option<String>,
    pub pdf_version: String,
    pub is_encrypted: bool,
    /// Set when a (different) password is needed first. The page count is 0 if the file could not
    /// be opened at all.
    pub locked: Option<Lock>,
    /// Pages the file lists but that are too damaged to read.
    pub unreadable_pages: usize,
    /// Why this file can only be shown, not edited.
    pub not_editable: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct ProcessResult {
    pub message: String,
    pub output_path: Option<String>,
}

pub async fn run_blocking<F, T>(task: F) -> Result<T, PdfError>
where
    F: FnOnce() -> Result<T, PdfError> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| {
            PdfError::InvalidOperation(format!("处理时发生意外错误，文件可能已损坏：{}", error))
        })?
}

pub fn pdf_path_error(action: &str, path: &Path, error: impl ToString) -> PdfError {
    let detail = error.to_string();
    let mut message = format!("{}失败：{}\n{}", action, path.display(), detail);
    let detail_lower = detail.to_ascii_lowercase();

    if detail_lower.contains("timed out") || detail_lower.contains("os error 60") {
        message.push_str(
            "\n该路径读写超时。常见原因是文件位于 iCloud、网盘、外置磁盘，或目录尚未完成同步。请先改到本地磁盘目录后再试。",
        );
    }

    PdfError::InvalidOperation(message)
}

fn pdf_metadata_string(doc: &Document, key: &[u8]) -> Option<String> {
    doc.trailer
        .get(b"Info")
        .ok()
        .and_then(|info| info.as_reference().ok())
        .and_then(|info_ref| doc.get_object(info_ref).ok())
        .and_then(|object| object.as_dict().ok())
        .and_then(|dictionary| dictionary.get(key).ok())
        .and_then(|value| match value {
            Object::String(..) => lopdf::decode_text_string(value).ok(),
            _ => None,
        })
}

fn load_pdf_info(file_path: &str, password: Option<&str>) -> Result<PdfInfo, PdfError> {
    let path = Path::new(file_path);
    let file_size = fs::metadata(path)
        .map_err(|error| pdf_path_error("读取文件信息", path, error))?
        .len();

    let opened = match document::open(path, password)? {
        Opening::Ready(opened) => opened,
        Opening::NeedsPassword => {
            return Ok(PdfInfo {
                page_count: 0,
                file_size,
                title: None,
                author: None,
                pdf_version: String::new(),
                is_encrypted: true,
                locked: Some(Lock::Open),
                unreadable_pages: 0,
                not_editable: None,
            })
        }
    };

    Ok(PdfInfo {
        page_count: opened.pages.len(),
        file_size,
        title: pdf_metadata_string(&opened.doc, b"Title"),
        author: pdf_metadata_string(&opened.doc, b"Author"),
        pdf_version: opened.doc.version.clone(),
        is_encrypted: opened.is_encrypted,
        locked: opened.restricted.then_some(Lock::Permissions),
        unreadable_pages: opened.unreadable_pages,
        not_editable: opened.not_editable,
    })
}

fn ensure_output_directory(output_path: &Path) -> Result<PathBuf, PdfError> {
    let parent = output_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    if !parent.exists() {
        return Err(PdfError::InvalidOperation(format!(
            "输出目录不存在：{}",
            parent.display()
        )));
    }

    if !parent.is_dir() {
        return Err(PdfError::InvalidOperation(format!(
            "输出路径的上级不是目录：{}",
            parent.display()
        )));
    }

    Ok(parent)
}

fn same_filesystem_path(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }

    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn ensure_output_is_not_an_input(
    input_paths: &[String],
    output_path: impl AsRef<Path>,
) -> Result<(), PdfError> {
    let output_path = output_path.as_ref();

    if input_paths
        .iter()
        .map(Path::new)
        .any(|input_path| same_filesystem_path(input_path, output_path))
    {
        return Err(PdfError::InvalidOperation(
            "输出文件不能覆盖输入文件，请选择新的保存路径。".to_string(),
        ));
    }

    Ok(())
}

/// Write to a temporary file, check that every page is there, and only then put it in place.
pub(crate) fn save_pdf_document(
    document: &mut Document,
    output_path: impl AsRef<Path>,
    expected_pages: usize,
    password: Option<&str>,
) -> Result<(), PdfError> {
    let output_path = output_path.as_ref();
    let output_dir = ensure_output_directory(output_path)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".pdf-toolkit-").suffix(".pdf");
    #[cfg(unix)]
    {
        // Temporary files are private by default. The output gets the usual permissions instead
        // (the umask still applies).
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let temp_path = builder
        .tempfile_in(&output_dir)
        .map_err(|error| pdf_path_error("创建临时输出文件", &output_dir, error))?
        .into_temp_path();

    document
        .save(&temp_path)
        .map_err(|error| pdf_path_error("写入输出 PDF", output_path, error))?;

    let written_pages = match document::open(&temp_path, password)? {
        Opening::Ready(opened) => opened.pages.len(),
        Opening::NeedsPassword => 0,
    };
    if written_pages != expected_pages {
        return Err(PdfError::InvalidOperation(format!(
            "输出应有 {expected_pages} 页，实际为 {written_pages} 页，没有保存文件"
        )));
    }

    // Replaces an existing file in one step, so a failure never leaves the user without it.
    temp_path
        .persist(output_path)
        .map_err(|error| pdf_path_error("保存输出 PDF", output_path, error.error))?;

    Ok(())
}

/// Get PDF information
#[tauri::command]
pub async fn get_pdf_info(
    file_path: String,
    password: Option<String>,
) -> Result<PdfInfo, PdfError> {
    run_blocking(move || load_pdf_info(&file_path, password.as_deref())).await
}

/// Open folder in system file explorer
#[tauri::command]
pub async fn open_folder(path: String) -> Result<(), PdfError> {
    let path = Path::new(&path);
    let folder = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(folder)
            .spawn()
            .map_err(|e| PdfError::InvalidOperation(format!("无法打开文件夹：{}", e)))?;
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(folder)
            .spawn()
            .map_err(|e| PdfError::InvalidOperation(format!("无法打开文件夹：{}", e)))?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(folder)
            .spawn()
            .map_err(|e| PdfError::InvalidOperation(format!("无法打开文件夹：{}", e)))?;
    }

    Ok(())
}

fn merge_pdf_documents(
    file_paths: &[String],
    passwords: &HashMap<String, String>,
) -> Result<(Document, usize), PdfError> {
    let mut page_count = 0;
    let merged = document::merge(file_paths.iter().map(|path| {
        let password = passwords.get(path).map(String::as_str);
        let opened = document::open_for_editing(Path::new(path), password).map_err(|error| {
            PdfError::InvalidOperation(format!("{}：{}", file_name(Path::new(path)), error))
        })?;
        page_count += opened.pages.len();
        Ok(opened)
    }))?;
    Ok((merged, page_count))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn apply_compression_profile(doc: &mut Document, level: u8) {
    doc.compress();

    if level >= 50 {
        doc.delete_zero_length_streams();
    }

    if level >= 75 {
        doc.prune_objects();
    }

    if level >= 90 {
        doc.renumber_objects();
    }
}

fn format_size_change_message(original_size: u64, new_size: u64) -> String {
    let sizes = format!("{} KB → {} KB", original_size / 1024, new_size / 1024);
    let percent =
        |difference: u64| (difference as f64 / original_size.max(1) as f64 * 100.0).round() as u32;

    match new_size.cmp(&original_size) {
        std::cmp::Ordering::Less => {
            format!("{sizes}（减小 {}%）", percent(original_size - new_size))
        }
        std::cmp::Ordering::Greater => format!(
            "{sizes}（增大 {}%，原文件已经足够紧凑）",
            percent(new_size - original_size)
        ),
        std::cmp::Ordering::Equal => format!("{sizes}（大小不变）"),
    }
}

/// Merge multiple PDFs into one. `passwords` holds the password of each protected file by path.
#[tauri::command]
pub async fn merge_pdfs(
    file_paths: Vec<String>,
    passwords: HashMap<String, String>,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        ensure_output_is_not_an_input(&file_paths, &output_path)?;
        let (mut merged_doc, page_count) = merge_pdf_documents(&file_paths, &passwords)?;
        save_pdf_document(&mut merged_doc, &output_path, page_count, None)?;

        Ok(ProcessResult {
            message: format!("已合并 {} 个文件，共 {} 页", file_paths.len(), page_count),
            output_path: Some(output_path),
        })
    })
    .await
}

/// A path for `stem.pdf` in `directory` that does not exist yet: `stem.pdf`, `stem (2).pdf`, ...
fn unused_pdf_path(directory: &Path, stem: &str) -> PathBuf {
    let mut path = directory.join(format!("{stem}.pdf"));
    let mut number = 2;
    while path.exists() {
        path = directory.join(format!("{stem} ({number}).pdf"));
        number += 1;
    }
    path
}

fn split_pdf_file(
    file_path: &str,
    password: Option<&str>,
    ranges: &[(usize, usize)],
    output_dir: &Path,
) -> Result<Vec<PathBuf>, PdfError> {
    if ranges.is_empty() {
        return Err(PdfError::InvalidOperation(
            "请至少添加一个页面范围".to_string(),
        ));
    }

    let mut opened = document::open_for_editing(Path::new(file_path), password)?;
    let total_pages = opened.pages.len();
    if let Some((start, end)) = ranges
        .iter()
        .find(|(start, end)| *start < 1 || *end > total_pages || start > end)
    {
        return Err(PdfError::InvalidOperation(format!(
            "页面范围无效：{start}-{end}（共 {total_pages} 页）"
        )));
    }

    let base_name = Path::new(file_path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("split");

    ranges
        .iter()
        .enumerate()
        .map(|(index, (start, end))| {
            let selection = opened.pages[start - 1..*end].to_vec();
            let mut new_doc = opened.with_pages(&selection)?;
            let output_path = unused_pdf_path(output_dir, &format!("{base_name}_{}", index + 1));
            save_pdf_document(&mut new_doc, &output_path, selection.len(), None)?;
            Ok(output_path)
        })
        .collect()
}

/// Split PDF by page ranges
#[tauri::command]
pub async fn split_pdf(
    file_path: String,
    password: Option<String>,
    ranges: Vec<(usize, usize)>,
    output_dir: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        let files = split_pdf_file(
            &file_path,
            password.as_deref(),
            &ranges,
            Path::new(&output_dir),
        )?;

        Ok(ProcessResult {
            message: format!("已分割为 {} 个文件", files.len()),
            output_path: Some(output_dir),
        })
    })
    .await
}

/// The page objects for page numbers that start at 1. Every number may appear only once.
fn select_pages(pages: &[ObjectId], numbers: &[u32]) -> Result<Vec<ObjectId>, PdfError> {
    if numbers.is_empty() {
        return Err(PdfError::InvalidOperation("请至少选择一页".to_string()));
    }

    let mut seen = BTreeSet::new();
    numbers
        .iter()
        .map(|&number| {
            let page_id = (number as usize)
                .checked_sub(1)
                .and_then(|index| pages.get(index))
                .ok_or_else(|| {
                    PdfError::InvalidOperation(format!(
                        "第 {number} 页不存在（共 {} 页）",
                        pages.len()
                    ))
                })?;
            if !seen.insert(number) {
                return Err(PdfError::InvalidOperation(format!(
                    "第 {number} 页重复出现"
                )));
            }
            Ok(*page_id)
        })
        .collect()
}

fn delete_pages_document(
    file_path: &str,
    password: Option<&str>,
    pages_to_delete: &[u32],
) -> Result<(Document, usize), PdfError> {
    let opened = document::open_for_editing(Path::new(file_path), password)?;
    let deleted: BTreeSet<ObjectId> = select_pages(&opened.pages, pages_to_delete)?
        .into_iter()
        .collect();
    let remaining: Vec<ObjectId> = opened
        .pages
        .iter()
        .copied()
        .filter(|page_id| !deleted.contains(page_id))
        .collect();

    if remaining.is_empty() {
        return Err(PdfError::InvalidOperation(
            "不能删除全部页面，请至少保留 1 页".to_string(),
        ));
    }

    Ok((opened.into_pages(&remaining)?, remaining.len()))
}

fn extract_pages_document(
    file_path: &str,
    password: Option<&str>,
    pages_to_extract: &[u32],
) -> Result<Document, PdfError> {
    let opened = document::open_for_editing(Path::new(file_path), password)?;
    let selection = select_pages(&opened.pages, pages_to_extract)?;
    opened.into_pages(&selection)
}

fn reordered_pdf_document(
    file_path: &str,
    password: Option<&str>,
    new_order: &[u32],
) -> Result<Document, PdfError> {
    let opened = document::open_for_editing(Path::new(file_path), password)?;
    let selection = select_pages(&opened.pages, new_order)?;

    if selection.len() != opened.pages.len() {
        return Err(PdfError::InvalidOperation(format!(
            "新顺序必须包含全部 {} 页，现在只有 {} 页",
            opened.pages.len(),
            selection.len()
        )));
    }

    opened.into_pages(&selection)
}

/// Delete specific pages from PDF
#[tauri::command]
pub async fn delete_pages(
    file_path: String,
    password: Option<String>,
    pages_to_delete: Vec<u32>,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        let (mut new_doc, remaining) =
            delete_pages_document(&file_path, password.as_deref(), &pages_to_delete)?;
        save_pdf_document(&mut new_doc, &output_path, remaining, None)?;

        Ok(ProcessResult {
            message: format!("已删除 {} 页，保留 {} 页", pages_to_delete.len(), remaining),
            output_path: Some(output_path),
        })
    })
    .await
}

/// Extract specific pages from PDF
#[tauri::command]
pub async fn extract_pages(
    file_path: String,
    password: Option<String>,
    pages_to_extract: Vec<u32>,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        let mut new_doc =
            extract_pages_document(&file_path, password.as_deref(), &pages_to_extract)?;
        save_pdf_document(&mut new_doc, &output_path, pages_to_extract.len(), None)?;

        Ok(ProcessResult {
            message: format!("已提取 {} 页", pages_to_extract.len()),
            output_path: Some(output_path),
        })
    })
    .await
}

fn compress_pdf_file(
    file_path: &str,
    password: Option<&str>,
    output_path: &str,
    level: u8,
) -> Result<String, PdfError> {
    let mut opened = document::open_for_editing(Path::new(file_path), password)?;
    // Before saving, because the output may replace the input.
    let original_size = fs::metadata(file_path)
        .map_err(|error| pdf_path_error("读取文件信息", Path::new(file_path), error))?
        .len();

    apply_compression_profile(&mut opened.doc, level);
    save_pdf_document(&mut opened.doc, output_path, opened.pages.len(), None)?;

    let new_size = fs::metadata(output_path)
        .map_err(|error| pdf_path_error("读取文件信息", Path::new(output_path), error))?
        .len();
    Ok(format_size_change_message(original_size, new_size))
}

/// Compress PDF with lossless structural optimizations
#[tauri::command]
pub async fn compress_pdf(
    file_path: String,
    password: Option<String>,
    output_path: String,
    quality: u8,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        Ok(ProcessResult {
            message: compress_pdf_file(&file_path, password.as_deref(), &output_path, quality)?,
            output_path: Some(output_path),
        })
    })
    .await
}

fn protect_pdf_file(
    file_path: &str,
    password: Option<&str>,
    new_password: &str,
    output_path: &str,
) -> Result<(), PdfError> {
    let opened = document::open_for_editing(Path::new(file_path), password)?;
    let pages = opened.pages.clone();
    let mut doc = opened.into_pages(&pages)?;
    document::encrypt(&mut doc, new_password)?;
    save_pdf_document(&mut doc, output_path, pages.len(), Some(new_password))
}

fn unlock_pdf_file(
    file_path: &str,
    password: Option<&str>,
    output_path: &str,
) -> Result<(), PdfError> {
    let opened = document::open_for_editing(Path::new(file_path), password)?;
    let pages = opened.pages.clone();
    let mut doc = opened.into_pages(&pages)?;
    save_pdf_document(&mut doc, output_path, pages.len(), None)
}

/// Save a copy that needs `new_password` to open
#[tauri::command]
pub async fn protect_pdf(
    file_path: String,
    password: Option<String>,
    new_password: String,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        protect_pdf_file(&file_path, password.as_deref(), &new_password, &output_path)?;
        Ok(ProcessResult {
            message: "已添加密码。请记好密码，忘记后无法找回。".to_string(),
            output_path: Some(output_path),
        })
    })
    .await
}

/// Save a copy without password
#[tauri::command]
pub async fn unlock_pdf(
    file_path: String,
    password: Option<String>,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        unlock_pdf_file(&file_path, password.as_deref(), &output_path)?;
        Ok(ProcessResult {
            message: "已移除密码，新文件可以直接打开".to_string(),
            output_path: Some(output_path),
        })
    })
    .await
}

/// The number of colour channels in a JPEG, from its frame header.
fn jpeg_channels(bytes: &[u8]) -> Option<u8> {
    let mut at = 2;
    loop {
        // Any number of 0xFF bytes may come before a marker.
        while bytes.get(at)? == &0xFF && bytes.get(at + 1)? == &0xFF {
            at += 1;
        }
        let &[0xFF, marker, high, low] = bytes.get(at..at + 4)? else {
            return None;
        };
        match marker {
            // Frame headers: C0 to CF, except tables (C4, CC) and the reserved C8
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                return bytes.get(at + 9).copied();
            }
            _ => at += 2 + usize::from(u16::from_be_bytes([high, low])),
        }
    }
}

fn images_to_pdf_document(image_paths: &[String]) -> Result<Document, PdfError> {
    if image_paths.is_empty() {
        return Err(PdfError::InvalidOperation("请至少选择一张图片".to_string()));
    }
    use image::metadata::Orientation;
    use image::{
        ColorType, DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader,
    };
    use lopdf::dictionary;
    use lopdf::Stream;

    let mut doc = Document::with_version("1.5");
    let mut pages_kids = Vec::new();

    for image_path in image_paths.iter() {
        let reader = ImageReader::open(image_path)?.with_guessed_format()?;
        let format = reader.format();
        let mut decoder = reader.into_decoder()?;
        // Phones store portrait photos sideways and note how to turn them.
        let orientation = decoder.orientation()?;
        let mut img = DynamicImage::from_decoder(decoder)?;

        let page_rotation = match orientation {
            Orientation::NoTransforms => Some(0),
            Orientation::Rotate90 => Some(90),
            Orientation::Rotate180 => Some(180),
            Orientation::Rotate270 => Some(270),
            _ => None,
        };
        let bytes = fs::read(image_path)?;
        // The decoder turns CMYK into RGB, but the JPEG bytes stay CMYK.
        let embed_jpeg = format == Some(ImageFormat::Jpeg)
            && match img.color() {
                ColorType::Rgb8 => jpeg_channels(&bytes) == Some(3),
                ColorType::L8 => jpeg_channels(&bytes) == Some(1),
                _ => false,
            };
        let page_rotation = match page_rotation {
            Some(rotation) if embed_jpeg => Some(rotation),
            _ => {
                img.apply_orientation(orientation);
                None
            }
        };
        let (width, height) = img.dimensions();

        let image_stream = if page_rotation.is_some() {
            // Embed the original JPEG bytes directly: no re-encoding, no size blowup
            let color_space = if img.color() == ColorType::L8 {
                "DeviceGray"
            } else {
                "DeviceRGB"
            };
            Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Image",
                    "Width" => width as i64,
                    "Height" => height as i64,
                    "ColorSpace" => color_space,
                    "BitsPerComponent" => 8,
                    "Filter" => "DCTDecode",
                },
                bytes,
            )
        } else {
            let img_data = if img.color().has_alpha() {
                // Composite transparent pixels over white instead of dropping alpha
                let rgba = img.to_rgba8();
                let mut data = Vec::with_capacity((width as usize) * (height as usize) * 3);
                for pixel in rgba.pixels() {
                    let [r, g, b, a] = pixel.0;
                    let alpha = a as u32;
                    for channel in [r, g, b] {
                        data.push(((channel as u32 * alpha + 255 * (255 - alpha)) / 255) as u8);
                    }
                }
                data
            } else {
                img.to_rgb8().into_raw()
            };

            // No Filter here: doc.compress() below deflates filterless streams
            Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Image",
                    "Width" => width as i64,
                    "Height" => height as i64,
                    "ColorSpace" => "DeviceRGB",
                    "BitsPerComponent" => 8,
                },
                img_data,
            )
        };

        let image_id = doc.add_object(image_stream);
        let resources_id = doc.add_object(dictionary! {
            "XObject" => dictionary! {
                "Im1" => image_id,
            },
        });

        let content = format!("q {} 0 0 {} 0 0 cm /Im1 Do Q", width, height);
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.into(), 0.into(), (width as i64).into(), (height as i64).into()],
            "Resources" => resources_id,
            "Contents" => content_id,
            "Rotate" => page_rotation.unwrap_or(0),
        });

        pages_kids.push(page_id.into());
    }

    let pages_id = doc.add_object(dictionary! {
        "Type" => "Pages",
        "Kids" => pages_kids.clone(),
        "Count" => pages_kids.len() as i64,
    });

    for kid in &pages_kids {
        if let Object::Reference(page_ref) = kid {
            if let Ok(Object::Dictionary(ref mut page_dict)) = doc.get_object_mut(*page_ref) {
                page_dict.set("Parent", pages_id);
            }
        }
    }

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });

    doc.trailer.set("Root", catalog_id);
    doc.compress();

    Ok(doc)
}

/// Convert images to PDF
#[tauri::command]
pub async fn images_to_pdf(
    image_paths: Vec<String>,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        let mut doc = images_to_pdf_document(&image_paths)?;
        save_pdf_document(&mut doc, &output_path, image_paths.len(), None)?;

        Ok(ProcessResult {
            message: format!("已将 {} 张图片转换为 PDF", image_paths.len()),
            output_path: Some(output_path),
        })
    })
    .await
}

/// Turn pages clockwise by the given degrees, on top of the rotation they already have.
fn rotate_pages_document(
    file_path: &str,
    password: Option<&str>,
    rotations: &[(u32, i64)],
) -> Result<(Document, usize), PdfError> {
    if rotations
        .iter()
        .any(|(_, degrees)| !matches!(degrees, 90 | 180 | 270))
    {
        return Err(PdfError::InvalidOperation(
            "旋转角度只能是 90、180 或 270 度".to_string(),
        ));
    }

    let mut opened = document::open_for_editing(Path::new(file_path), password)?;
    let numbers: Vec<u32> = rotations.iter().map(|(number, _)| *number).collect();
    let page_ids = select_pages(&opened.pages, &numbers)?;

    for (page_id, (_, degrees)) in page_ids.into_iter().zip(rotations) {
        let current = opened
            .doc
            .get_dictionary(page_id)?
            .get_deref(b"Rotate", &opened.doc)
            .and_then(Object::as_float)
            .unwrap_or(0.0) as i64;
        opened
            .doc
            .get_dictionary_mut(page_id)?
            .set("Rotate", (current + degrees).rem_euclid(360));
    }

    let pages = opened.pages.clone();
    Ok((opened.into_pages(&pages)?, pages.len()))
}

/// Rotate pages in PDF. `rotations` holds page numbers and clockwise degrees.
#[tauri::command]
pub async fn rotate_pages(
    file_path: String,
    password: Option<String>,
    rotations: Vec<(u32, i64)>,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        let (mut doc, page_count) =
            rotate_pages_document(&file_path, password.as_deref(), &rotations)?;
        save_pdf_document(&mut doc, &output_path, page_count, None)?;

        Ok(ProcessResult {
            message: format!("已旋转 {} 页", rotations.len()),
            output_path: Some(output_path),
        })
    })
    .await
}

/// Reorder pages in PDF
#[tauri::command]
pub async fn reorder_pages(
    file_path: String,
    password: Option<String>,
    new_order: Vec<u32>,
    output_path: String,
) -> Result<ProcessResult, PdfError> {
    run_blocking(move || {
        let mut reordered_doc =
            reordered_pdf_document(&file_path, password.as_deref(), &new_order)?;
        save_pdf_document(&mut reordered_doc, &output_path, new_order.len(), None)?;

        Ok(ProcessResult {
            message: format!("已按新顺序保存全部 {} 页", new_order.len()),
            output_path: Some(output_path),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};
    use tempfile::tempdir;

    fn object_to_f32(object: &Object) -> Result<f32, PdfError> {
        match object {
            Object::Integer(value) => Ok(*value as f32),
            Object::Real(value) => Ok(*value as f32),
            _ => Err(PdfError::InvalidOperation(
                "Page box contains a non-numeric value".to_string(),
            )),
        }
    }

    fn page_media_box(doc: &Document, page_id: ObjectId) -> Result<Vec<f32>, PdfError> {
        let mut current_id = page_id;

        loop {
            let dictionary = doc.get_dictionary(current_id)?;

            if let Ok(media_box) = dictionary.get(b"MediaBox") {
                let media_box = media_box.as_array()?;
                return media_box.iter().map(object_to_f32).collect();
            }

            current_id = dictionary.get(b"Parent")?.as_reference()?;
        }
    }

    fn create_test_pdf(path: &Path, width: i64, height: i64, title: &str) -> Result<(), PdfError> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let page_id = doc.new_object_id();
        let content_id = doc.add_object(Stream::new(dictionary! {}, Vec::new()));

        doc.objects.insert(
            page_id,
            dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), width.into(), height.into()],
                "Contents" => content_id,
            }
            .into(),
        );
        doc.objects.insert(
            pages_id,
            dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
            }
            .into(),
        );

        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        let info_id = doc.add_object(dictionary! {
            "Title" => Object::string_literal(title),
            "Author" => Object::string_literal("PDF Toolkit Tests"),
        });
        doc.trailer.set("Root", catalog_id);
        doc.trailer.set("Info", info_id);
        save_pdf_document(&mut doc, path, 1, None)
    }

    fn create_fixture_pdfs(directory: &Path) -> Result<Vec<String>, PdfError> {
        let fixtures = [
            ("portrait.pdf", 612, 792, "Portrait"),
            ("landscape.pdf", 640, 480, "Landscape"),
            ("tall.pdf", 300, 900, "Tall"),
        ];

        fixtures
            .iter()
            .map(|(name, width, height, title)| {
                let path = directory.join(name);
                create_test_pdf(&path, *width, *height, title)?;
                Ok(path.to_string_lossy().into_owned())
            })
            .collect()
    }

    #[test]
    fn merge_preserves_page_sizes_from_source_documents() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let input_paths = create_fixture_pdfs(temp_dir.path())?;
        let output_path = temp_dir.path().join("merged.pdf");

        merge_files(&input_paths, &output_path)?;

        let merged_doc = load(&output_path)?;
        let merged_pages = merged_doc.get_pages();
        assert_eq!(merged_pages.len(), input_paths.len());

        for (source_path, (_, merged_page_id)) in input_paths.iter().zip(merged_pages) {
            let source_doc = load(source_path)?;
            let (_, source_page_id) =
                source_doc.get_pages().into_iter().next().ok_or_else(|| {
                    PdfError::InvalidOperation("Source PDF has no pages".to_string())
                })?;

            assert_eq!(
                page_media_box(&source_doc, source_page_id)?,
                page_media_box(&merged_doc, merged_page_id)?,
            );
        }

        Ok(())
    }

    #[test]
    fn reorder_preserves_requested_page_sequence() -> Result<(), PdfError> {
        let requested_order = vec![3, 1, 2];
        let temp_dir = tempdir()?;
        let source_paths = create_fixture_pdfs(temp_dir.path())?;
        let expected_source_paths = [&source_paths[2], &source_paths[0], &source_paths[1]];
        let merged_input_path = temp_dir.path().join("merged-input.pdf");
        let output_path = temp_dir.path().join("reordered.pdf");

        merge_files(&source_paths, &merged_input_path)?;

        let mut reordered_doc = reordered_pdf_document(
            merged_input_path.to_string_lossy().as_ref(),
            None,
            &requested_order,
        )?;
        save_pdf_document(&mut reordered_doc, &output_path, 3, None)?;

        let reordered_doc = load(&output_path)?;
        let reordered_pages = reordered_doc.get_pages();
        assert_eq!(reordered_pages.len(), requested_order.len());

        for (source_path, (_, reordered_page_id)) in
            expected_source_paths.iter().zip(reordered_pages)
        {
            let source_doc = load(source_path)?;
            let (_, source_page_id) =
                source_doc.get_pages().into_iter().next().ok_or_else(|| {
                    PdfError::InvalidOperation("Source PDF has no pages".to_string())
                })?;

            assert_eq!(
                page_media_box(&source_doc, source_page_id)?,
                page_media_box(&reordered_doc, reordered_page_id)?,
            );
        }

        Ok(())
    }

    #[test]
    fn size_change_message_handles_growth_without_underflow() {
        assert_eq!(
            format_size_change_message(10_240, 8_192),
            "10 KB → 8 KB（减小 20%）"
        );
        assert_eq!(
            format_size_change_message(8_192, 10_240),
            "8 KB → 10 KB（增大 25%，原文件已经足够紧凑）"
        );
        assert_eq!(
            format_size_change_message(1_024, 1_024),
            "1 KB → 1 KB（大小不变）"
        );
    }

    #[test]
    fn page_operations_reject_unusable_page_numbers() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let paths = create_fixture_pdfs(temp_dir.path())?;
        let source = &paths[0];
        let message = |result: Result<(), PdfError>| result.expect_err("must fail").to_string();

        for (error, expected) in [
            (
                message(delete_pages_document(source, None, &[1]).map(drop)),
                "不能删除全部页面",
            ),
            (
                message(delete_pages_document(source, None, &[1, 99]).map(drop)),
                "第 99 页不存在",
            ),
            (
                message(extract_pages_document(source, None, &[0]).map(drop)),
                "第 0 页不存在",
            ),
            (
                message(extract_pages_document(source, None, &[1, 1]).map(drop)),
                "第 1 页重复出现",
            ),
            (
                message(extract_pages_document(source, None, &[]).map(drop)),
                "请至少选择一页",
            ),
            (
                message(rotate_pages_document(source, None, &[(99, 90)]).map(drop)),
                "第 99 页不存在",
            ),
            (
                message(rotate_pages_document(source, None, &[(1, 45)]).map(drop)),
                "90、180 或 270",
            ),
        ] {
            assert!(error.contains(expected), "unexpected error: {error}");
        }
        Ok(())
    }

    #[test]
    fn pdf_info_reads_title_and_author_metadata() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source_paths = create_fixture_pdfs(temp_dir.path())?;
        let info = load_pdf_info(&source_paths[0], None)?;

        assert_eq!(info.page_count, 1);
        assert_eq!(info.title.as_deref(), Some("Portrait"));
        assert_eq!(info.author.as_deref(), Some("PDF Toolkit Tests"));
        Ok(())
    }

    #[test]
    fn delete_pages_prunes_orphaned_objects() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source_paths = create_fixture_pdfs(temp_dir.path())?;
        let input_path = temp_dir.path().join("input.pdf");
        let output_path = temp_dir.path().join("output.pdf");

        merge_files(&source_paths, &input_path)?;

        let (mut new_doc, _) =
            delete_pages_document(input_path.to_string_lossy().as_ref(), None, &[2, 3])?;
        new_doc.save(&output_path)?;

        let saved_doc = Document::load(&output_path)?;
        assert_eq!(saved_doc.get_pages().len(), 1);

        // Only page 1 (from plot_01) is kept, so the output should not be much
        // larger than that page's source document; without pruning it would
        // stay close to the full merged input size.
        let retained_source_size = fs::metadata(&source_paths[0])?.len();
        let output_size = fs::metadata(&output_path)?.len();
        assert!(
            output_size <= retained_source_size * 11 / 10,
            "deleted pages should be pruned from the output: retained source {} bytes, output {} bytes",
            retained_source_size,
            output_size
        );

        Ok(())
    }

    #[test]
    fn images_to_pdf_embeds_jpeg_directly_and_composites_alpha() -> Result<(), PdfError> {
        use image::{Rgb, RgbImage, Rgba, RgbaImage};

        let temp_dir = tempdir()?;
        let jpeg_path = temp_dir.path().join("photo.jpg");
        let png_path = temp_dir.path().join("transparent.png");

        RgbImage::from_pixel(64, 64, Rgb([200, 30, 30])).save(&jpeg_path)?;
        RgbaImage::from_pixel(32, 32, Rgba([0, 0, 0, 0])).save(&png_path)?;

        let mut doc = images_to_pdf_document(&[
            jpeg_path.to_string_lossy().into_owned(),
            png_path.to_string_lossy().into_owned(),
        ])?;
        let output_path = temp_dir.path().join("output.pdf");
        doc.save(&output_path)?;

        let saved_doc = Document::load(&output_path)?;
        assert_eq!(saved_doc.get_pages().len(), 2);

        let mut found_jpeg = false;
        let mut found_flate = false;
        for object in saved_doc.objects.values() {
            let Object::Stream(stream) = object else {
                continue;
            };
            if stream.dict.get(b"Subtype").and_then(Object::as_name).ok()
                != Some(b"Image".as_slice())
            {
                continue;
            }

            match stream.dict.get(b"Filter").and_then(Object::as_name) {
                Ok(b"DCTDecode") => {
                    assert_eq!(
                        stream.content,
                        fs::read(&jpeg_path)?,
                        "JPEG bytes should be embedded unchanged"
                    );
                    found_jpeg = true;
                }
                Ok(b"FlateDecode") => {
                    // lopdf refuses decompressed_content() on Subtype /Image
                    // streams, so strip the key on a clone before inflating
                    let mut stream = stream.clone();
                    stream.dict.remove(b"Subtype");
                    let data = stream.decompressed_content()?;
                    assert_eq!(
                        &data[..3],
                        &[255, 255, 255],
                        "transparent pixels should be composited over white"
                    );
                    found_flate = true;
                }
                other => panic!("unexpected image filter: {:?}", other),
            }
        }

        assert!(found_jpeg, "output should contain a DCTDecode image stream");
        assert!(
            found_flate,
            "output should contain a FlateDecode image stream"
        );

        Ok(())
    }

    #[test]
    fn reorder_needs_every_page_exactly_once() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 3)?;

        let duplicate = reordered_pdf_document(&source, None, &[1, 1, 2])
            .expect_err("duplicate page order should fail");
        assert!(duplicate.to_string().contains("第 1 页重复出现"));
        let missing =
            reordered_pdf_document(&source, None, &[3, 1]).expect_err("a missing page should fail");
        assert!(missing.to_string().contains("必须包含全部 3 页"));
        Ok(())
    }

    #[test]
    fn images_to_pdf_converts_cmyk_jpegs() -> Result<(), PdfError> {
        // An 8 × 8 CMYK JPEG
        let hex = "\
            FFD8FFEE000E41646F626500640000000000FFDB004300281C1E231E19282321232D2B28\
            303C64413C37373C7B585D4964918099968F808C8AA0B4E6C3A0AADAAD8A8CC8FFCBDAEE\
            F5FFFFFF9BC1FFFFFFFAFFE6FDFFF8FFC000140800080008044311004D11005911004B11\
            00FFC40014000100000000000000000000000000000005FFC40014100100000000000000\
            000000000000000000FFDA000E0443004D0059004B00003F006428532FFFD9";
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
            .collect();
        let temp_dir = tempdir()?;
        let path = temp_dir.path().join("cmyk.jpg");
        fs::write(&path, bytes)?;

        let doc = images_to_pdf_document(&[path.to_string_lossy().into_owned()])?;
        let image = doc
            .objects
            .values()
            .filter_map(|object| object.as_stream().ok())
            .find(|stream| stream.dict.has_type(b"XObject"))
            .expect("image");
        // CMYK data labelled as RGB would show wrong colours.
        assert_eq!(image.dict.get(b"ColorSpace")?.as_name()?, b"DeviceRGB");
        assert_eq!(image.decompressed_content()?.len(), 8 * 8 * 3);
        Ok(())
    }

    #[test]
    fn images_to_pdf_rejects_empty_input() {
        let error = images_to_pdf_document(&[]).expect_err("empty image list must fail");
        assert!(error.to_string().contains("请至少选择一张图片"));
    }

    fn load(path: impl AsRef<Path>) -> Result<Document, PdfError> {
        Ok(Document::load(path)?)
    }

    fn merge_files(inputs: &[String], output: &Path) -> Result<(), PdfError> {
        let (mut merged, pages) = merge_pdf_documents(inputs, &HashMap::new())?;
        assert_eq!(pages, inputs.len());
        save_pdf_document(&mut merged, output, pages, None)
    }

    /// A PDF with a nested page tree. Page N is N points taller than 100, and its width, rotation
    /// and resources are inherited from the page tree.
    fn numbered_pdf(directory: &Path, name: &str, pages: i64) -> Result<String, PdfError> {
        let mut doc = Document::with_version("1.4");
        // As text, so that tests can damage it.
        doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
        let root_id = doc.new_object_id();
        let node_id = doc.new_object_id();
        let mut kids: Vec<Object> = Vec::new();
        for number in 1..=pages {
            let content = format!("BT /F1 12 Tf 10 10 Td (page {number}) Tj ET");
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => node_id,
                "UserPage" => number,
                "Contents" => content_id,
            });
            kids.push(page_id.into());
        }
        let first_page = kids[0].clone();
        doc.objects.insert(
            node_id,
            dictionary! {
                "Type" => "Pages", "Parent" => root_id, "Count" => pages, "Kids" => kids,
                "Rotate" => 90,
            }
            .into(),
        );
        doc.objects.insert(
            root_id,
            dictionary! {
                "Type" => "Pages", "Count" => pages, "Kids" => vec![node_id.into()],
                "MediaBox" => vec![0.into(), 0.into(), (100 + pages).into(), 200.into()],
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => dictionary! {
                    "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
                } } },
            }
            .into(),
        );
        let outline_id = doc.new_object_id();
        let item_id = doc.add_object(dictionary! {
            "Title" => Object::string_literal("Start"), "Parent" => outline_id,
            "Dest" => vec![first_page, "Fit".into()],
        });
        doc.objects.insert(
            outline_id,
            dictionary! { "Type" => "Outlines", "First" => item_id, "Last" => item_id, "Count" => 1 }
                .into(),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog", "Pages" => root_id, "Outlines" => outline_id,
        });
        doc.trailer.set("Root", catalog_id);
        let path = directory.join(name);
        doc.save(&path)?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// For each page: its number in the source, width, rotation and whether it has its font.
    fn describe(doc: &Document) -> Vec<(i64, i64, i64, bool)> {
        doc.page_iter()
            .map(|id| {
                let page = doc.get_dictionary(id).expect("page");
                let number = |key: &[u8]| page.get(key).and_then(Object::as_i64).unwrap_or(-1);
                let width = page
                    .get(b"MediaBox")
                    .and_then(Object::as_array)
                    .and_then(|media_box| media_box[2].as_i64())
                    .unwrap_or(-1);
                let has_font = doc
                    .get_page_fonts(id)
                    .is_ok_and(|fonts| fonts.contains_key(b"F1".as_slice()));
                (number(b"UserPage"), width, number(b"Rotate"), has_font)
            })
            .collect()
    }

    #[test]
    fn merge_keeps_what_pages_inherit_from_their_own_file() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let inputs = [
            numbered_pdf(temp_dir.path(), "a.pdf", 2)?,
            numbered_pdf(temp_dir.path(), "b.pdf", 3)?,
            numbered_pdf(temp_dir.path(), "a2.pdf", 2)?,
        ];
        let output = temp_dir.path().join("merged.pdf");

        let (mut merged, pages) = merge_pdf_documents(&inputs, &HashMap::new())?;
        save_pdf_document(&mut merged, &output, pages, None)?;

        assert_eq!(
            describe(&load(&output)?),
            vec![
                (1, 102, 90, true),
                (2, 102, 90, true),
                (1, 103, 90, true),
                (2, 103, 90, true),
                (3, 103, 90, true),
                (1, 102, 90, true),
                (2, 102, 90, true),
            ]
        );
        Ok(())
    }

    #[test]
    fn page_operations_keep_inherited_attributes_and_exact_pages() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 5)?;
        let numbers = |doc: &Document| -> Vec<i64> {
            describe(doc)
                .into_iter()
                .map(|(number, width, rotation, has_font)| {
                    assert_eq!((width, rotation, has_font), (105, 90, true));
                    number
                })
                .collect()
        };

        let (deleted, remaining) = delete_pages_document(&source, None, &[1, 4])?;
        assert_eq!((numbers(&deleted), remaining), (vec![2, 3, 5], 3));
        let extracted = extract_pages_document(&source, None, &[2, 5])?;
        assert_eq!(numbers(&extracted), vec![2, 5]);
        let reordered = reordered_pdf_document(&source, None, &[5, 1, 4, 2, 3])?;
        assert_eq!(numbers(&reordered), vec![5, 1, 4, 2, 3]);
        assert!(
            reordered.catalog()?.has(b"Outlines"),
            "reordering keeps bookmarks"
        );
        Ok(())
    }

    #[test]
    fn references_to_removed_pages_become_null() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 2)?;
        let (doc, _) = delete_pages_document(&source, None, &[1])?;

        let destination = doc
            .objects
            .values()
            .filter_map(|object| object.as_dict().ok()?.get(b"Dest").ok()?.as_array().ok())
            .next()
            .expect("the bookmark stays");
        assert_eq!(destination[0], Object::Null);
        Ok(())
    }

    #[test]
    fn rotation_adds_to_inherited_rotation() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 3)?;
        let (doc, pages) = rotate_pages_document(&source, None, &[(1, 90), (3, 270)])?;

        assert_eq!(pages, 3);
        let rotations: Vec<i64> = describe(&doc).into_iter().map(|page| page.2).collect();
        assert_eq!(rotations, vec![180, 90, 0]);
        Ok(())
    }

    #[test]
    fn a_page_listed_twice_stays_two_pages() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 2)?;
        let mut doc = load(&source)?;
        let pages: Vec<ObjectId> = doc.page_iter().collect();
        let node_id = doc
            .get_dictionary(pages[0])?
            .get(b"Parent")?
            .as_reference()?;
        doc.get_dictionary_mut(node_id)?.set(
            "Kids",
            vec![pages[0].into(), pages[1].into(), pages[0].into()],
        );
        doc.save(&source)?;

        assert_eq!(load_pdf_info(&source, None)?.page_count, 3);
        let (rest, remaining) = delete_pages_document(&source, None, &[1])?;
        assert_eq!(remaining, 2);
        let numbers: Vec<i64> = describe(&rest).into_iter().map(|page| page.0).collect();
        assert_eq!(numbers, vec![2, 1]);
        Ok(())
    }

    #[test]
    fn split_writes_every_page_and_never_replaces_files() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 5)?;
        let existing = temp_dir.path().join("source_1.pdf");
        fs::write(&existing, "something else")?;

        let files = split_pdf_file(&source, None, &[(1, 2), (3, 5)], temp_dir.path())?;

        assert_eq!(fs::read(&existing)?, b"something else");
        assert_eq!(files[0], temp_dir.path().join("source_1 (2).pdf"));
        let numbers: Vec<i64> = files
            .iter()
            .flat_map(|file| describe(&load(file).expect("output")))
            .map(|page| page.0)
            .collect();
        assert_eq!(numbers, vec![1, 2, 3, 4, 5]);

        assert!(split_pdf_file(&source, None, &[(1, 2), (3, 6)], temp_dir.path()).is_err());
        assert!(
            !temp_dir.path().join("source_1 (3).pdf").exists(),
            "an invalid range is found before anything is written"
        );
        Ok(())
    }

    #[test]
    fn saving_checks_the_page_count_and_keeps_the_old_file() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 2)?;
        let before = fs::read(&source)?;
        let mut doc = extract_pages_document(&source, None, &[1])?;

        let error = save_pdf_document(&mut doc, &source, 2, None).expect_err("a page is missing");
        assert!(error.to_string().contains("没有保存文件"));
        assert_eq!(fs::read(&source)?, before);
        assert_eq!(
            fs::read_dir(temp_dir.path())?.count(),
            1,
            "no temporary file"
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn saved_files_have_normal_permissions() -> Result<(), PdfError> {
        use std::os::unix::fs::PermissionsExt;
        let temp_dir = tempdir()?;
        let plain = temp_dir.path().join("plain");
        fs::write(&plain, "")?;
        let output = temp_dir.path().join("output.pdf");
        create_test_pdf(&output, 100, 100, "Permissions")?;

        assert_eq!(
            fs::metadata(&output)?.permissions().mode(),
            fs::metadata(&plain)?.permissions().mode()
        );
        Ok(())
    }

    #[test]
    fn compressing_in_place_reports_the_original_size() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 2)?;
        let mut doc = load(&source)?;
        doc.add_object(Stream::new(dictionary! {}, vec![b' '; 200_000]));
        doc.save(&source)?;

        let message = compress_pdf_file(&source, None, &source, 75)?;
        assert!(message.contains("减小"), "unexpected message: {message}");
        assert_eq!(load(&source)?.page_iter().count(), 2);
        Ok(())
    }

    #[test]
    fn a_password_can_be_added_and_removed() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 3)?;
        let path = |name: &str| temp_dir.path().join(name).to_string_lossy().into_owned();
        let (locked, unlocked) = (path("locked.pdf"), path("unlocked.pdf"));

        for password in ["correct horse", "密码 １，カナ"] {
            protect_pdf_file(&source, None, password, &locked)?;

            let raw = fs::read(&locked)?;
            assert!(
                !raw.windows(5).any(|bytes| bytes == b"Start"),
                "strings must be encrypted"
            );
            assert!(raw.windows(5).any(|bytes| bytes == b"AESV3"));

            let info = load_pdf_info(&locked, None)?;
            assert_eq!((info.locked, info.page_count), (Some(Lock::Open), 0));
            let wrong = load_pdf_info(&locked, Some("wrong"))?;
            assert_eq!(wrong.locked, Some(Lock::Open));
            let info = load_pdf_info(&locked, Some(password))?;
            assert_eq!(
                (info.locked, info.page_count, info.is_encrypted),
                (None, 3, true)
            );

            unlock_pdf_file(&locked, Some(password), &unlocked)?;
            assert_eq!(
                describe(&load(&unlocked)?),
                describe(&load_source(&source)?)
            );
            assert!(!load_pdf_info(&unlocked, None)?.is_encrypted);
        }
        Ok(())
    }

    fn load_source(path: &str) -> Result<Document, PdfError> {
        extract_pages_document(path, None, &[1, 2, 3])
    }

    #[test]
    fn unusable_passwords_are_rejected() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 1)?;
        let output = temp_dir.path().join("output.pdf");
        // The last ones cannot be typed in macOS Preview.
        let unusable = [
            "",
            &"x".repeat(128),
            "pässword",
            "e\u{301}",
            "がんばる",
            "𠮷",
        ];
        for password in unusable {
            assert!(protect_pdf_file(&source, None, password, &output.to_string_lossy()).is_err());
        }
        assert!(!output.exists());
        Ok(())
    }

    #[test]
    fn editing_protected_files_needs_the_password() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 3)?;
        let locked = temp_dir.path().join("locked.pdf");
        let locked = locked.to_string_lossy().into_owned();
        protect_pdf_file(&source, None, "secret", &locked)?;

        for (password, expected) in [(None, "需要密码"), (Some("wrong"), "密码不正确")] {
            let error = delete_pages_document(&locked, password, &[1]).expect_err("must fail");
            assert!(error.to_string().contains(expected), "unexpected: {error}");
        }
        let (doc, remaining) = delete_pages_document(&locked, Some("secret"), &[1])?;
        assert_eq!((describe(&doc).len(), remaining), (2, 2));

        let inputs = [source, locked.clone()];
        assert!(merge_pdf_documents(&inputs, &HashMap::new()).is_err());
        let passwords = HashMap::from([(locked, "secret".to_string())]);
        assert_eq!(merge_pdf_documents(&inputs, &passwords)?.1, 6);
        Ok(())
    }

    #[test]
    fn restricted_files_need_the_permissions_password_to_be_edited() -> Result<(), PdfError> {
        use lopdf::{EncryptionState, EncryptionVersion, Permissions};
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 2)?;
        let mut doc = load(&source)?;
        let id = Object::string_literal("0123456789abcdef");
        doc.trailer.set("ID", vec![id.clone(), id]);
        let state = EncryptionState::try_from(EncryptionVersion::V2 {
            document: &doc,
            owner_password: "owner",
            user_password: "",
            key_length: 128,
            permissions: Permissions::PRINTABLE,
        })?;
        doc.encrypt(&state)?;
        doc.save(&source)?;

        let info = load_pdf_info(&source, None)?;
        assert_eq!((info.locked, info.page_count), (Some(Lock::Permissions), 2));
        assert!(extract_pages_document(&source, None, &[1]).is_err());
        assert_eq!(load_pdf_info(&source, Some("owner"))?.locked, None);
        assert!(extract_pages_document(&source, Some("owner"), &[1]).is_ok());
        Ok(())
    }

    /// Change bytes in a file without moving anything.
    fn patch(path: &str, from: &[u8], to: &[u8]) {
        assert_eq!(from.len(), to.len());
        let mut data = fs::read(path).expect("file");
        let at = data
            .windows(from.len())
            .position(|bytes| bytes == from)
            .expect("text to replace");
        data[at..at + to.len()].copy_from_slice(to);
        fs::write(path, data).expect("file");
    }

    #[test]
    fn a_wrong_table_of_contents_does_not_hide_pages() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 3)?;
        // Point the entry of page 1 (object 4) into nowhere.
        let data = fs::read(&source)?;
        let offset = data
            .windows(8)
            .position(|bytes| bytes == b"\n4 0 obj")
            .expect("page 1")
            + 1;
        let entry = format!("{offset:010} 00000 n");
        patch(&source, entry.as_bytes(), b"0000000003 00000 n");
        assert_eq!(load(&source)?.page_iter().filter(|id| id.0 == 4).count(), 1);
        assert!(load(&source)?.get_dictionary((4, 0)).is_err());

        let info = load_pdf_info(&source, None)?;
        assert_eq!((info.page_count, info.not_editable), (3, None));
        let doc = extract_pages_document(&source, None, &[1])?;
        assert_eq!(describe(&doc)[0].0, 1);
        Ok(())
    }

    #[test]
    fn a_page_that_cannot_be_read_is_reported_and_never_dropped() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let source = numbered_pdf(temp_dir.path(), "source.pdf", 3)?;
        patch(&source, b"<</Type/Page/Parent", b"((/Type/Page/Parent");

        let info = load_pdf_info(&source, None)?;
        assert_eq!((info.page_count, info.unreadable_pages), (2, 1));
        assert!(info.not_editable.is_some());
        let error = extract_pages_document(&source, None, &[1]).expect_err("must not lose a page");
        assert!(error.to_string().contains("已损坏"), "{error}");
        Ok(())
    }

    /// Every tool shows `unreadable_pages` before it saves, so a file that is accepted with fewer
    /// pages must report it.
    #[test]
    fn pages_missing_from_an_accepted_file_are_reported() -> Result<(), PdfError> {
        let temp_dir = tempdir()?;
        let whole = numbered_pdf(temp_dir.path(), "whole.pdf", 2)?;
        assert_eq!(load_pdf_info(&whole, None)?.unreadable_pages, 0);

        // One page of three does not exist.
        let page = numbered_pdf(temp_dir.path(), "page.pdf", 3)?;
        patch(&page, b"/Kids[4 0 R", b"/Kids[0 0 R");
        // One of two groups of pages has lost its list.
        let group = temp_dir.path().join("group.pdf");
        let mut doc = load(&whole)?;
        let root_id = doc.catalog()?.get(b"Pages")?.as_reference()?;
        let broken = doc.add_object(dictionary! {
            "Type" => "Pages", "Parent" => root_id, "Count" => 5, "Kids" => (999, 0),
        });
        doc.get_dictionary_mut(root_id)?
            .get_mut(b"Kids")?
            .as_array_mut()?
            .push(broken.into());
        doc.save(&group)?;
        let group = group.to_string_lossy().into_owned();

        for damaged in [page, group] {
            let info = load_pdf_info(&damaged, None)?;
            assert_eq!((info.page_count, info.unreadable_pages), (2, 1));
            assert_eq!(info.not_editable, None);
            let (_, merged) = merge_pdf_documents(&[damaged, whole.clone()], &HashMap::new())?;
            assert_eq!(merged, info.page_count + 2);
        }
        Ok(())
    }

    #[test]
    fn sideways_photos_are_turned_upright() -> Result<(), PdfError> {
        use image::codecs::jpeg::JpegEncoder;
        use image::{ExtendedColorType, ImageEncoder, RgbImage};

        let temp_dir = tempdir()?;
        let path = temp_dir.path().join("photo.jpg");
        let photo = RgbImage::new(40, 20);
        let mut encoder = JpegEncoder::new(fs::File::create(&path)?);
        // TIFF header and one entry: Orientation = 6 (turn 90 degrees clockwise)
        encoder
            .set_exif_metadata(
                b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec(),
            )
            .expect("JPEG supports EXIF");
        encoder.write_image(photo.as_raw(), 40, 20, ExtendedColorType::Rgb8)?;

        let doc = images_to_pdf_document(&[path.to_string_lossy().into_owned()])?;
        let page_id = doc.page_iter().next().expect("one page");
        assert_eq!(doc.get_dictionary(page_id)?.get(b"Rotate")?.as_i64()?, 90);
        Ok(())
    }
}
