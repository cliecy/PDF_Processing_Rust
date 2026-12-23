mod document;
mod fonts;
mod marks;
mod pdf_operations;
mod render;

use marks::{mark_pdf, preview_marks};
use pdf_operations::*;
use render::{page_thumbnail, pdf_to_images};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(std::sync::Arc::new(render::ThumbnailState::default()))
        .invoke_handler(tauri::generate_handler![
            merge_pdfs,
            split_pdf,
            delete_pages,
            extract_pages,
            compress_pdf,
            pdf_to_images,
            images_to_pdf,
            get_pdf_info,
            rotate_pages,
            reorder_pages,
            protect_pdf,
            unlock_pdf,
            mark_pdf,
            preview_marks,
            page_thumbnail,
            open_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
