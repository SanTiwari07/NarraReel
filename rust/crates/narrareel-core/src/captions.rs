use crate::analyze::{is_combining_mark, is_digit_char, is_emoji, is_letter};
use crate::config;
use crate::error::{NarraReelError, Result};
use crate::models::{ScriptAnalysis, WordTiming};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontInfo {
    pub id: String,
    pub family: String,
    #[serde(default)]
    pub style: String,
    #[serde(default = "default_weight")]
    pub weight: u32,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub scripts: Vec<String>,
    #[serde(default)]
    pub user: bool,
    #[serde(default)]
    pub name: String,
    #[serde(skip)]
    pub path: PathBuf,
    #[serde(skip)]
    pub ass_family: String,
    #[serde(skip)]
    pub ass_bold: bool,
}
fn default_weight() -> u32 {
    700
}

#[derive(Debug, Deserialize)]
struct FontManifestItem {
    id: String,
    family: String,
    #[serde(default)]
    style: String,
    #[serde(default = "default_weight")]
    weight: u32,
    #[serde(default)]
    license: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    scripts: Vec<String>,
    file: String,
    #[serde(default)]
    ass_family: Option<String>,
    #[serde(default)]
    ass_bold: Option<bool>,
}

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for c in raw.to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

fn infer_font_scripts(face: &ttf_parser::Face<'_>) -> Vec<String> {
    let mut scripts = Vec::new();
    if face.glyph_index('A').is_some() {
        scripts.push("latin".to_string());
    }
    if face.glyph_index('Д').is_some() {
        scripts.push("cyrillic".to_string());
    }
    if face.glyph_index('क').is_some() {
        scripts.push("devanagari".to_string());
    }
    if face.glyph_index('க').is_some() {
        scripts.push("tamil".to_string());
    }
    if scripts.is_empty() {
        scripts.push("latin".to_string());
    }
    scripts
}

fn load_user_font(path: &std::path::Path) -> Option<FontInfo> {
    let stem = path.file_stem()?.to_str()?;
    let bytes = fs::read(path).ok()?;
    let face = ttf_parser::Face::parse(&bytes, 0).ok()?;
    let mut family = String::new();
    let mut style = String::new();
    for name in face.names() {
        if let Some(s) = name.to_string() {
            match name.name_id {
                ttf_parser::name_id::TYPOGRAPHIC_FAMILY if family.is_empty() => family = s,
                ttf_parser::name_id::FAMILY if family.is_empty() => family = s,
                ttf_parser::name_id::SUBFAMILY if style.is_empty() => style = s,
                _ => {}
            }
        }
    }
    if family.is_empty() {
        family = stem.to_string();
    }
    if style.is_empty() {
        style = "Regular".to_string();
    }
    let weight = face.weight().to_number() as u32;
    let display = if style == "Regular" {
        family.clone()
    } else {
        format!("{family} {style}")
    };
    let slug = slugify(stem);
    Some(FontInfo {
        id: format!("user-{slug}"),
        ass_family: family.clone(),
        ass_bold: weight >= 700,
        family,
        style,
        weight,
        license: "user-supplied".to_string(),
        tags: vec!["yours".to_string()],
        scripts: infer_font_scripts(&face),
        user: true,
        name: display,
        path: path.to_path_buf(),
    })
}

pub fn list_fonts(tag: Option<&str>) -> Result<Vec<FontInfo>> {
    let fonts_dir = config::assets_dir().join("fonts");
    let manifest_path = fonts_dir.join("manifest.json");
    let mut out = Vec::new();
    if manifest_path.is_file() {
        let raw = fs::read_to_string(&manifest_path)?;
        let val: serde_json::Value = serde_json::from_str(&raw)?;
        let items_val = val.get("fonts").cloned().unwrap_or(val);
        if let Ok(items) = serde_json::from_value::<Vec<FontManifestItem>>(items_val) {
            for it in items {
                let path = fonts_dir.join(&it.file);
                if !path.is_file() {
                    continue;
                }
                let display = if it.style.is_empty() || it.style == "Regular" {
                    it.family.clone()
                } else {
                    format!("{} {}", it.family, it.style)
                };
                let ass_family = it.ass_family.unwrap_or_else(|| it.family.clone());
                let ass_bold = it.ass_bold.unwrap_or(it.weight >= 700);
                out.push(FontInfo {
                    id: it.id,
                    family: it.family,
                    style: it.style,
                    weight: it.weight,
                    license: it.license,
                    tags: it.tags,
                    scripts: it.scripts,
                    user: false,
                    name: display,
                    path,
                    ass_family,
                    ass_bold,
                });
            }
        }
    }
    // Scan user-uploaded fonts from <data_dir>/fonts/user
    let user_dir = config::user_fonts_dir();
    if user_dir.is_dir() {
        let mut paths: Vec<PathBuf> = fs::read_dir(&user_dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                matches!(
                    p.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
                    Some("ttf" | "otf")
                )
            })
            .collect();
        paths.sort();
        for p in paths {
            if let Some(info) = load_user_font(&p) {
                out.push(info);
            }
        }
    }
    if let Some(t) = tag {
        let low = t.to_ascii_lowercase();
        out.retain(|f| f.tags.iter().any(|x| x.to_ascii_lowercase() == low));
    }
    Ok(out)
}

pub fn get_font(id: &str) -> Result<FontInfo> {
    let all = list_fonts(None)?;
    all.into_iter()
        .find(|f| f.id == id)
        .ok_or_else(|| NarraReelError::Font(format!("Unknown font '{id}'.")))
}

pub fn add_user_font(data: &[u8], filename: &str) -> Result<FontInfo> {
    let ext = std::path::Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "ttf" && ext != "otf" {
        return Err(NarraReelError::Font(
            "Only .ttf and .otf font files are supported.".into(),
        ));
    }
    ttf_parser::Face::parse(data, 0).map_err(|_| {
        NarraReelError::Font("That file is not a valid .ttf or .otf font.".into())
    })?;
    let stem = std::path::Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("font");
    let clean_stem = slugify(stem);
    let safe_stem = if clean_stem.is_empty() {
        "custom-font".to_string()
    } else {
        clean_stem
    };
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(data);
    let digest = format!("{:x}", h.finalize())[..8].to_string();
    let dest = config::user_fonts_dir().join(format!("{safe_stem}-{digest}.{ext}"));
    fs::write(&dest, data)?;
    load_user_font(&dest).ok_or_else(|| {
        let _ = fs::remove_file(&dest);
        NarraReelError::Font("Saved font could not be loaded.".into())
    })
}

pub fn copy_fonts_for_job(fonts: &[&FontInfo], dest_dir: &std::path::Path) -> Result<()> {
    fs::create_dir_all(dest_dir)?;
    for f in fonts {
        if !f.path.is_file() {
            return Err(NarraReelError::Font(format!(
                "Font file for '{}' is missing: {}",
                f.id,
                f.path.display()
            )));
        }
        if let Some(name) = f.path.file_name() {
            fs::copy(&f.path, dest_dir.join(name))?;
        }
    }
    Ok(())
}
