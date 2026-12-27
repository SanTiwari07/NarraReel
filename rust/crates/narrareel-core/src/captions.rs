use crate::analyze::{is_combining_mark, is_digit_char, is_emoji, is_letter};
use crate::config;
use crate::error::{NarraReelError, Result};
use crate::models::{ScriptAnalysis, WordTiming};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;

// ------------------------------------------------------------------ formats, styles, fonts

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoFormat {
    pub id: String,
    pub name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub positions: HashMap<String, f64>,
    #[serde(default = "default_max_text_width")]
    pub max_text_width: f64,
    #[serde(default)]
    pub safe_zone: HashMap<String, f64>,
    #[serde(default = "default_bold_pop")]
    pub default_style: String,
    #[serde(default)]
    pub note: String,
}

fn default_fps() -> u32 {
    30
}
fn default_max_text_width() -> f64 {
    0.84
}
fn default_bold_pop() -> String {
    "bold-pop".to_string()
}

impl VideoFormat {
    pub fn is_video(&self) -> bool {
        self.width.unwrap_or(0) > 0 && self.height.unwrap_or(0) > 0
    }

    pub fn anchor_x(&self, align: &str, offset: i32) -> Result<(i32, i32, f64)> {
        if !self.is_video() {
            return Err(NarraReelError::Format(
                "Audio-only exports have no caption position.".to_string(),
            ));
        }
        let w = self.width.unwrap() as f64;
        let margin = w * (1.0 - self.max_text_width) / 2.0;
        match align {
            "left" => Ok((margin.round() as i32 + offset, 4, w - 2.0 * margin)),
            "right" => {
                let right_safe = self.safe_zone.get("right").copied().unwrap_or(0.0) * w;
                let edge = w - margin.max(right_safe);
                Ok((edge.round() as i32 + offset, 6, edge - margin))
            }
            _ => Ok(((self.width.unwrap() / 2) as i32 + offset, 5, w * self.max_text_width)),
        }
    }

    pub fn position_y(&self, position: &str, offset: i32) -> Result<i32> {
        if !self.is_video() {
            return Err(NarraReelError::Format(
                "Audio-only exports have no caption position.".to_string(),
            ));
        }
        let frac = self.positions.get(position).copied().unwrap_or(0.62);
        Ok((self.height.unwrap() as f64 * frac).round() as i32 + offset)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontSpec {
    #[serde(default = "default_font_id")]
    pub id: String,
    #[serde(default = "default_font_size")]
    pub size: u32,
    #[serde(default = "default_true")]
    pub uppercase: bool,
    #[serde(default)]
    pub letter_spacing: f64,
}
fn default_font_id() -> String {
    "montserrat-black".to_string()
}
fn default_font_size() -> u32 {
    88
}
fn default_true() -> bool {
    true
}

// Note: JSON uses key "box" on colors
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Colors {
    #[serde(default = "default_white")]
    pub text: String,
    #[serde(default = "default_yellow")]
    pub highlight: String,
    #[serde(default = "default_black")]
    pub outline: String,
    #[serde(default = "default_shadow")]
    pub shadow: String,
    #[serde(rename = "box", default)]
    pub bg_box: Option<String>,
}
fn default_white() -> String {
    "#FFFFFF".to_string()
}
fn default_yellow() -> String {
    "#FFE600".to_string()
}
fn default_black() -> String {
    "#000000".to_string()
}
fn default_shadow() -> String {
    "#000000AA".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default = "default_wpc")]
    pub words_per_chunk: usize,
    #[serde(default = "default_max_lines")]
    pub max_lines: usize,
    #[serde(default = "default_lower_third")]
    pub position: String,
    #[serde(default)]
    pub offset_y: i32,
    #[serde(default = "default_center")]
    pub align_x: String,
    #[serde(default)]
    pub offset_x: i32,
}
fn default_wpc() -> usize {
    3
}
fn default_max_lines() -> usize {
    2
}
fn default_lower_third() -> String {
    "lower_middle".to_string()
}
fn default_center() -> String {
    "center".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Highlight {
    #[serde(default = "default_hl_word")]
    pub mode: String,
    #[serde(default = "default_hl_scale")]
    pub scale: f64,
    #[serde(rename = "box", default)]
    pub bg_box: bool,
    #[serde(default = "default_box_c")]
    pub box_color: String,
    #[serde(default = "default_box_pad")]
    pub box_padding: u32,
}
fn default_hl_word() -> String {
    "word".to_string()
}
fn default_hl_scale() -> f64 {
    1.15
}
fn default_box_c() -> String {
    "#FF3B6B".to_string()
}
fn default_box_pad() -> u32 {
    14
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Animation {
    #[serde(rename = "in", default = "default_pop")]
    pub in_anim: String,
    #[serde(default = "default_anim_ms")]
    pub duration_ms: u32,
}
fn default_pop() -> String {
    "pop".to_string()
}
fn default_anim_ms() -> u32 {
    120
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Emphasis {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub auto: bool,
    #[serde(default = "default_emph_c")]
    pub color: String,
    #[serde(default = "default_emph_scale")]
    pub scale: f64,
}
fn default_emph_c() -> String {
    "#00E5FF".to_string()
}
fn default_emph_scale() -> f64 {
    1.25
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionStyle {
    pub id: String,
    pub name: String,
    #[serde(default = "default_v1")]
    pub version: u32,
    pub font: FontSpec,
    pub colors: Colors,
    #[serde(default = "default_outline_w")]
    pub outline_width: f64,
    #[serde(default = "default_shadow_off")]
    pub shadow_offset: f64,
    #[serde(default)]
    pub blur: f64,
    #[serde(default = "default_outline")]
    pub border_style: String,
    pub layout: Layout,
    pub highlight: Highlight,
    pub animation: Animation,
    pub emphasis: Emphasis,
}
fn default_v1() -> u32 {
    1
}
fn default_outline_w() -> f64 {
    6.0
}
fn default_shadow_off() -> f64 {
    3.0
}
fn default_outline() -> String {
    "outline".to_string()
}

impl CaptionStyle {
    pub fn validate(&self) -> Result<()> {
        if !(20..=300).contains(&self.font.size) {
            return Err(NarraReelError::Style("font.size must be between 20 and 300.".into()));
        }
        if !(-5.0..=20.0).contains(&self.font.letter_spacing) {
            return Err(NarraReelError::Style(
                "font.letter_spacing must be between -5 and 20.".into(),
            ));
        }
        if !(0.0..=30.0).contains(&self.outline_width) {
            return Err(NarraReelError::Style(
                "outline_width must be between 0 and 30.".into(),
            ));
        }
        if !(0.0..=20.0).contains(&self.shadow_offset) {
            return Err(NarraReelError::Style(
                "shadow_offset must be between 0 and 20.".into(),
            ));
        }
        if !(0.0..=10.0).contains(&self.blur) {
            return Err(NarraReelError::Style("blur must be between 0 and 10.".into()));
        }
        if !matches!(self.border_style.as_str(), "outline" | "box") {
            return Err(NarraReelError::Style(
                "border_style must be 'outline' or 'box'.".into(),
            ));
        }
        if !(1..=8).contains(&self.layout.words_per_chunk) {
            return Err(NarraReelError::Style(
                "layout.words_per_chunk must be between 1 and 8.".into(),
            ));
        }
        if !(1..=2).contains(&self.layout.max_lines) {
            return Err(NarraReelError::Style(
                "layout.max_lines must be 1 or 2.".into(),
            ));
        }
        if !matches!(
            self.layout.position.as_str(),
            "top" | "middle" | "lower_middle" | "bottom"
        ) {
            return Err(NarraReelError::Style(format!(
                "Invalid layout.position '{}'.",
                self.layout.position
            )));
        }
        if !(-1000..=1000).contains(&self.layout.offset_y)
            || !(-1000..=1000).contains(&self.layout.offset_x)
        {
            return Err(NarraReelError::Style(
                "layout offsets must be between -1000 and 1000.".into(),
            ));
        }
        if !matches!(self.layout.align_x.as_str(), "left" | "center" | "right") {
            return Err(NarraReelError::Style(
                "layout.align_x must be 'left', 'center' or 'right'.".into(),
            ));
        }
        if !matches!(self.highlight.mode.as_str(), "word" | "karaoke" | "none") {
            return Err(NarraReelError::Style(
                "highlight.mode must be 'word', 'karaoke' or 'none'.".into(),
            ));
        }
        if !(0.5..=2.0).contains(&self.highlight.scale) {
            return Err(NarraReelError::Style(
                "highlight.scale must be between 0.5 and 2.0.".into(),
            ));
        }
        if self.highlight.box_padding > 60 {
            return Err(NarraReelError::Style(
                "highlight.box_padding must be between 0 and 60.".into(),
            ));
        }
        if !matches!(self.animation.in_anim.as_str(), "none" | "pop" | "fade" | "bounce") {
            return Err(NarraReelError::Style(
                "animation.in must be 'none', 'pop', 'fade' or 'bounce'.".into(),
            ));
        }
        if self.animation.duration_ms > 1000 {
            return Err(NarraReelError::Style(
                "animation.duration_ms must be between 0 and 1000.".into(),
            ));
        }
        if !(0.5..=2.0).contains(&self.emphasis.scale) {
            return Err(NarraReelError::Style(
                "emphasis.scale must be between 0.5 and 2.0.".into(),
            ));
        }
        parse_hex(&self.colors.text)?;
        parse_hex(&self.colors.highlight)?;
        parse_hex(&self.colors.outline)?;
        parse_hex(&self.colors.shadow)?;
        if let Some(b) = &self.colors.bg_box {
            parse_hex(b)?;
        }
        parse_hex(&self.highlight.box_color)?;
        parse_hex(&self.emphasis.color)?;
        Ok(())
    }
}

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

pub fn list_formats() -> Result<Vec<VideoFormat>> {
    let dir = config::presets_dir().join("formats");
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    entries.sort();
    let mut out = Vec::new();
    for p in entries {
        let raw = fs::read_to_string(&p)?;
        let fmt: VideoFormat = serde_json::from_str(&raw)
            .map_err(|e| NarraReelError::Format(format!("Format preset {} is invalid: {e}", p.display())))?;
        out.push(fmt);
    }
    Ok(out)
}

pub fn get_format(id: &str) -> Result<VideoFormat> {
    let all = list_formats()?;
    if let Some(found) = all.iter().find(|f| f.id == id) {
        return Ok(found.clone());
    }
    let names = all.iter().map(|f| f.id.as_str()).collect::<Vec<_>>().join(", ");
    Err(NarraReelError::Format(format!(
        "Unknown format '{id}'. Available: {names}."
    )))
}

pub fn list_styles() -> Result<Vec<CaptionStyle>> {
    let mut out = Vec::new();
    let dir = config::presets_dir().join("styles");
    if dir.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(&dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension().and_then(|s| s.to_str()) == Some("json")
                    && p.file_name().and_then(|s| s.to_str()) != Some("schema.json")
            })
            .collect();
        entries.sort();
        for p in entries {
            let raw = fs::read_to_string(&p)?;
            let st: CaptionStyle = serde_json::from_str(&raw)
                .map_err(|e| NarraReelError::Style(format!("Style preset {} is invalid: {e}", p.display())))?;
            out.push(st);
        }
    }
    let user_dir = config::user_presets_dir();
    if user_dir.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(&user_dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
            .collect();
        entries.sort();
        for p in entries {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(st) = serde_json::from_str::<CaptionStyle>(&raw) {
                    out.push(st);
                }
            }
        }
    }
    Ok(out)
}

pub fn get_style(id: &str) -> Result<CaptionStyle> {
    let all = list_styles()?;
    if let Some(found) = all.iter().find(|s| s.id == id) {
        return Ok(found.clone());
    }
    let names = all.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(", ");
    Err(NarraReelError::Style(format!(
        "Unknown caption style '{id}'. Available: {names}."
    )))
}

fn merge_json(base: &mut serde_json::Value, patch: &serde_json::Value) {
    if let (Some(b), Some(p)) = (base.as_object_mut(), patch.as_object()) {
        for (k, v) in p {
            if let Some(existing) = b.get_mut(k) {
                if existing.is_object() && v.is_object() {
                    merge_json(existing, v);
                    continue;
                }
            }
            b.insert(k.clone(), v.clone());
        }
    }
}

pub fn resolve_style(
    preset: &str,
    overrides: Option<&HashMap<String, serde_json::Value>>,
    font_override: Option<&str>,
) -> Result<CaptionStyle> {
    let base = get_style(preset)?;
    let mut val = serde_json::to_value(&base)?;
    if let Some(ov) = overrides {
        if !ov.is_empty() {
            let patch = serde_json::to_value(ov)?;
            merge_json(&mut val, &patch);
        }
    }
    if let Some(fid) = font_override.filter(|s| !s.trim().is_empty()) {
        if let Some(font_obj) = val.get_mut("font").and_then(|f| f.as_object_mut()) {
            font_obj.insert("id".to_string(), serde_json::Value::String(fid.to_string()));
        }
    }
    let resolved: CaptionStyle = serde_json::from_value(val)
        .map_err(|e| NarraReelError::Style(format!("Invalid caption settings: {e}")))?;
    resolved.validate()?;
    Ok(resolved)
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

fn builtin_style_ids() -> BTreeSet<String> {
    let dir = config::presets_dir().join("styles");
    let mut ids = BTreeSet::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json")
                && p.file_name().and_then(|s| s.to_str()) != Some("schema.json")
            {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(st) = serde_json::from_str::<CaptionStyle>(&raw) {
                        ids.insert(st.id);
                    }
                }
            }
        }
    }
    ids
}

pub fn save_user_style(style: &CaptionStyle) -> Result<PathBuf> {
    style.validate()?;
    let dir = config::user_presets_dir();
    fs::create_dir_all(&dir)?;
    let source = if style.name.trim().is_empty() {
        style.id.as_str()
    } else {
        style.name.as_str()
    };
    let mut id = slugify(source);
    if id.is_empty() {
        id = "custom-style".to_string();
    }
    if builtin_style_ids().contains(&id) {
        id = format!("my-{id}");
    }
    let mut to_save = style.clone();
    to_save.id = id.clone();
    let path = dir.join(format!("{id}.json"));
    fs::write(&path, serde_json::to_string_pretty(&to_save)?)?;
    Ok(path)
}

fn measure_text_px(face: Option<&ttf_parser::Face<'_>>, size: f64, spacing: f64, text: &str) -> f64 {
    let count = text.chars().count();
    if let Some(f) = face {
        // libass scales Fontsize so (ascender - descender) == Fontsize.
        let line_units = (f.ascender() as f64 - f.descender() as f64).max(1.0);
        let scale = size / line_units;
        let mut total = 0.0;
        for ch in text.chars() {
            let adv = f
                .glyph_index(ch)
                .and_then(|gid| f.glyph_hor_advance(gid))
                .map(|a| a as f64 * scale)
                .unwrap_or(size * 0.55);
            total += adv;
        }
        return total + spacing * count as f64;
    }
    // Fallback proportional metric when font file is absent.
    count as f64 * size * 0.56 + count as f64 * spacing
}

fn missing_glyphs(face: Option<&ttf_parser::Face<'_>>, text: &str) -> BTreeSet<char> {
    let mut missing = BTreeSet::new();
    let Some(f) = face else {
        return missing;
    };
    for ch in text.chars() {
        if ch.is_whitespace() || ch.is_control() {
            continue;
        }
        if f.glyph_index(ch).is_none() {
            missing.insert(ch);
        }
    }
    missing
}
