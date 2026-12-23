//! Fonts for text whose font is not embedded in the PDF.
//!
//! hayro brings substitutes for the 14 standard (Latin) fonts. Chinese, Japanese and Korean text
//! needs a font from the system, which is looked up only when a document asks for one.

use hayro::hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery};
use hayro::hayro_interpret::hayro_cmap::CidFamily;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_FONT_DIR_DEPTH: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Script {
    SimplifiedChinese,
    TraditionalChinese,
    Japanese,
    Korean,
}

impl Script {
    /// Lower-case file names, best first: macOS, Windows, then Linux.
    fn font_files(self) -> &'static [&'static str] {
        match self {
            Script::SimplifiedChinese => &[
                "hiragino sans gb.ttc",
                "stheiti light.ttc",
                "songti.ttc",
                "msyh.ttc",
                "msyh.ttf",
                "simsun.ttc",
                "simhei.ttf",
            ],
            Script::TraditionalChinese => &[
                "stheiti light.ttc",
                "songti.ttc",
                "msjh.ttc",
                "msjh.ttf",
                "mingliu.ttc",
            ],
            Script::Japanese => &[
                "ヒラギノ角ゴシック w3.ttc",
                "hiragino sans gb.ttc",
                "yugothm.ttc",
                "meiryo.ttc",
                "msgothic.ttc",
                "ipagp.ttf",
                "ipag.ttf",
            ],
            Script::Korean => &[
                "applesdgothicneo.ttc",
                "applegothic.ttf",
                "malgun.ttf",
                "gulim.ttc",
                "nanumgothic.ttf",
            ],
        }
    }
}

/// Fonts that cover every script above, so they are the last resort for all of them.
const PAN_CJK_FILES: &[&str] = &[
    "notosanscjk-regular.ttc",
    "notosanscjk-vf.ttc",
    "notosanscjksc-regular.otf",
    "sourcehansanssc-regular.otf",
    "sourcehansans-regular.ttc",
    "notoserifcjk-regular.ttc",
    "wqy-microhei.ttc",
    "wqy-zenhei.ttc",
    "droidsansfallbackfull.ttf",
    "droidsansfallback.ttf",
    "arial unicode.ttf",
];

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
    } else if cfg!(target_os = "windows") {
        let windows = env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        dirs.push(PathBuf::from(windows).join("Fonts"));
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft\\Windows\\Fonts"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        dirs.push(PathBuf::from("/run/current-system/sw/share/X11/fonts"));
        if let Some(data_dirs) = env::var_os("XDG_DATA_DIRS") {
            dirs.extend(env::split_paths(&data_dirs).map(|dir| dir.join("fonts")));
        }
    }

    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        if cfg!(target_os = "macos") {
            dirs.push(home.join("Library/Fonts"));
        } else {
            dirs.push(home.join(".local/share/fonts"));
            dirs.push(home.join(".fonts"));
            dirs.push(home.join(".nix-profile/share/fonts"));
        }
    }

    dirs
}

fn collect_font_files(dir: &Path, depth: usize, files: &mut HashMap<String, PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_font_files(&path, depth - 1, files);
            }
        } else if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            files.entry(name.to_lowercase()).or_insert(path);
        }
    }
}

fn installed_fonts() -> &'static HashMap<String, PathBuf> {
    static FILES: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();
    FILES.get_or_init(|| {
        let mut files = HashMap::new();
        for dir in font_dirs() {
            collect_font_files(&dir, MAX_FONT_DIR_DEPTH, &mut files);
        }
        files
    })
}

fn choose_font_file(script: Script, installed: &HashMap<String, PathBuf>) -> Option<&PathBuf> {
    script
        .font_files()
        .iter()
        .chain(PAN_CJK_FILES)
        .find_map(|name| installed.get(*name))
}

/// The system font for `script`, read once and then shared.
fn system_font(script: Script) -> Option<FontData> {
    static LOADED: OnceLock<Mutex<HashMap<Script, Option<FontData>>>> = OnceLock::new();
    let mut loaded = LOADED.get_or_init(Default::default).lock().ok()?;

    loaded
        .entry(script)
        .or_insert_with(|| {
            let data = fs::read(choose_font_file(script, installed_fonts())?).ok()?;
            Some(Arc::new(data) as FontData)
        })
        .clone()
}

fn script_of(query: &FallbackFontQuery) -> Option<Script> {
    match query.character_collection.as_ref()?.family {
        CidFamily::AdobeGB1 => Some(Script::SimplifiedChinese),
        CidFamily::AdobeCNS1 => Some(Script::TraditionalChinese),
        CidFamily::AdobeJapan1 => Some(Script::Japanese),
        CidFamily::AdobeKorea1 => Some(Script::Korean),
        _ => None,
    }
}

pub fn resolve(query: &FontQuery) -> Option<(FontData, u32)> {
    match query {
        FontQuery::Standard(font) => Some(font.get_font_data()),
        FontQuery::Fallback(query) => script_of(query)
            .and_then(system_font)
            .map(|font| (font, 0))
            .or_else(|| Some(query.pick_standard_font().get_font_data())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_fonts_prefer_the_script_and_fall_back_to_a_pan_cjk_font() {
        let installed: HashMap<String, PathBuf> =
            ["msyh.ttc", "malgun.ttf", "notosanscjk-regular.ttc"]
                .into_iter()
                .map(|name| (name.to_string(), PathBuf::from(name)))
                .collect();

        assert_eq!(
            choose_font_file(Script::SimplifiedChinese, &installed),
            Some(&PathBuf::from("msyh.ttc"))
        );
        assert_eq!(
            choose_font_file(Script::Korean, &installed),
            Some(&PathBuf::from("malgun.ttf"))
        );
        assert_eq!(
            choose_font_file(Script::Japanese, &installed),
            Some(&PathBuf::from("notosanscjk-regular.ttc"))
        );
        assert_eq!(choose_font_file(Script::Japanese, &HashMap::new()), None);
    }
}
