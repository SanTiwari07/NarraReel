use crate::analyze::{is_combining_mark, is_digit_char, is_emoji, is_letter};
use crate::config;
use crate::error::{NarraReelError, Result};
use crate::models::{ScriptAnalysis, WordTiming};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;

// ------------------------------------------------------------------ colors

pub fn parse_hex(value: &str) -> Result<(u8, u8, u8, u8)> {
    let s = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if !matches!(s.len(), 3 | 6 | 8) || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(NarraReelError::Style(format!(
            "'{value}' is not a colour. Use a hex value like #FFE600."
        )));
    }
    let expanded = if s.len() == 3 {
        s.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        s.to_string()
    };
    let r = u8::from_str_radix(&expanded[0..2], 16).unwrap();
    let g = u8::from_str_radix(&expanded[2..4], 16).unwrap();
    let b = u8::from_str_radix(&expanded[4..6], 16).unwrap();
    let a = if expanded.len() == 8 {
        u8::from_str_radix(&expanded[6..8], 16).unwrap()
    } else {
        255
    };
    Ok((r, g, b, a))
}

pub fn ass_style_color(value: &str) -> Result<String> {
    let (r, g, b, a) = parse_hex(value)?;
    Ok(format!("&H{:02X}{:02X}{:02X}{:02X}", 255 - a, b, g, r))
}

pub fn ass_tag_color(value: &str) -> Result<String> {
    let (r, g, b, _) = parse_hex(value)?;
    Ok(format!("&H{:02X}{:02X}{:02X}&", b, g, r))
}

pub fn ass_tag_alpha(value: &str) -> Result<String> {
    let (_, _, _, a) = parse_hex(value)?;
    Ok(format!("&H{:02X}&", 255 - a))
}

// ------------------------------------------------------------------ SRT

const SRT_MAX_LINE_CHARS: usize = 42;
const SRT_MAX_CUE_CHARS: usize = SRT_MAX_LINE_CHARS * 2;
const SRT_MAX_CUE_SECONDS: f64 = 6.0;
const SRT_BREAK_GAP: f64 = 0.5;
const SRT_HOLD: f64 = 0.15;

pub fn srt_time(seconds: f64) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let h = ms / 3_600_000;
    let rem = ms % 3_600_000;
    let m = rem / 60_000;
    let rem = rem % 60_000;
    let s = rem / 1000;
    let ms = rem % 1000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

fn wrap_two_lines(text: &str) -> String {
    if text.chars().count() <= SRT_MAX_LINE_CHARS {
        return text.to_string();
    }
    let words: Vec<&str> = text.split(' ').collect();
    if words.len() < 2 {
        return text.to_string();
    }
    let mut best = 1usize;
    let mut best_diff = usize::MAX;
    for i in 1..words.len() {
        let left = words[..i].join(" ").chars().count();
        let right = words[i..].join(" ").chars().count();
        let diff = left.abs_diff(right);
        if diff < best_diff {
            best = i;
            best_diff = diff;
        }
    }
    format!("{}\n{}", words[..best].join(" "), words[best..].join(" "))
}

fn build_cues(analysis: &ScriptAnalysis, words: &[WordTiming]) -> Vec<(f64, f64, String)> {
    let mut cues: Vec<Vec<&WordTiming>> = Vec::new();
    let mut current: Vec<&WordTiming> = Vec::new();
    for w in words {
        if let Some(&prev) = current.last() {
            let same_sentence = analysis
                .tokens
                .get(w.token_idx)
                .map(|t| t.sentence_idx)
                == analysis.tokens.get(prev.token_idx).map(|t| t.sentence_idx);
            let cur_len = current
                .iter()
                .map(|x| x.text.chars().count())
                .sum::<usize>()
                + current.len()
                + w.text.chars().count();
            let too_long =
                cur_len > SRT_MAX_CUE_CHARS || (w.end - current[0].start) > SRT_MAX_CUE_SECONDS;
            if !same_sentence || (w.start - prev.end) > SRT_BREAK_GAP || too_long {
                cues.push(current);
                current = Vec::new();
            }
        }
        current.push(w);
    }
    if !current.is_empty() {
        cues.push(current);
    }

    let mut blocks = Vec::with_capacity(cues.len());
    for (i, cue) in cues.iter().enumerate() {
        let start = cue[0].start;
        let mut end = cue.last().unwrap().end + SRT_HOLD;
        if let Some(next) = cues.get(i + 1) {
            end = end.min(next[0].start);
        }
        end = end.max(start + 0.2);
        let text = cue
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        blocks.push((start, end, wrap_two_lines(&text)));
    }
    blocks
}

pub fn build_srt(analysis: &ScriptAnalysis, words: &[WordTiming]) -> String {
    build_cues(analysis, words)
        .into_iter()
        .enumerate()
        .map(|(i, (start, end, text))| {
            format!("{}\n{} --> {}\n{text}\n", i + 1, srt_time(start), srt_time(end))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn build_vtt(analysis: &ScriptAnalysis, words: &[WordTiming]) -> String {
    let time = |seconds| srt_time(seconds).replace(',', ".");
    let mut blocks = vec!["WEBVTT\n".to_string()];
    for (i, (start, end, text)) in build_cues(analysis, words).into_iter().enumerate() {
        let escaped = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        blocks.push(format!("{}\n{} --> {}\n{escaped}\n", i + 1, time(start), time(end)));
    }
    blocks.join("\n")
}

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

// ------------------------------------------------------------------ ASS writer

#[derive(Debug, Clone)]
pub struct CapWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub sentence_idx: usize,
    pub emphasis: bool,
}

#[derive(Debug, Clone)]
pub struct CaptionChunk {
    pub words: Vec<CapWord>,
    pub lines: Vec<Vec<usize>>,
    pub start: f64,
    pub end: f64,
    pub sentence_idx: usize,
}

pub struct CaptionResult {
    pub ass: String,
    pub chunks: Vec<CaptionChunk>,
    pub font: FontInfo,
    pub warnings: Vec<String>,
}

pub fn ass_time(seconds: f64) -> String {
    let cs = (seconds.max(0.0) * 100.0).round() as u64;
    let h = cs / 360_000;
    let rem = cs % 360_000;
    let m = rem / 6_000;
    let rem = rem % 6_000;
    let s = rem / 100;
    let cs = rem % 100;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

fn escape_ass(text: &str) -> String {
    text.replace(['\\', '{', '}'], "").replace('\n', " ")
}

fn display_text(raw: &str, uppercase: bool, keep_emoji: bool) -> String {
    let filtered: String = if keep_emoji {
        raw.to_string()
    } else {
        raw.chars()
            .filter(|&c| !is_emoji(c) && c != '\u{fe0f}')
            .collect()
    };
    let collapsed = filtered.split_whitespace().collect::<Vec<_>>().join(" ");
    if uppercase {
        collapsed.to_uppercase()
    } else {
        collapsed
    }
}

fn auto_emphasis(text: &str) -> bool {
    let letters: Vec<char> = text.chars().filter(|&c| is_letter(c)).collect();
    text.chars().any(is_digit_char)
        || letters.len() >= 8
        || (letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase()))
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

fn fit_lines(widths: &[f64], space: f64, max_width: f64, max_lines: usize) -> Option<Vec<Vec<usize>>> {
    let n = widths.len();
    if n == 0 {
        return Some(Vec::new());
    }
    let line_w = |i: usize, j: usize| -> f64 {
        widths[i..j].iter().sum::<f64>() + space * (j - i).saturating_sub(1) as f64
    };
    if line_w(0, n) <= max_width {
        return Some(vec![(0..n).collect()]);
    }
    if max_lines < 2 || n < 2 {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    for cut in 1..n {
        let w = line_w(0, cut).max(line_w(cut, n));
        if w <= max_width && best.map(|(_, bw)| w < bw).unwrap_or(true) {
            best = Some((cut, w));
        }
    }
    best.map(|(cut, _)| vec![(0..cut).collect(), (cut..n).collect()])
}

pub fn build_captions(
    words: &[WordTiming],
    analysis: &ScriptAnalysis,
    style: &CaptionStyle,
    fmt: &VideoFormat,
    keep_emoji: bool,
) -> Result<CaptionResult> {
    let font = get_font(&style.font.id)?;
    let font_bytes = fs::read(&font.path).ok();
    let parsed_face = font_bytes
        .as_deref()
        .and_then(|b| ttf_parser::Face::parse(b, 0).ok());

    let mut cap_words: Vec<CapWord> = Vec::new();
    for w in words {
        let text = display_text(&w.text, style.font.uppercase, keep_emoji);
        if text.is_empty() || !text.chars().any(|c| is_letter(c) || is_digit_char(c)) {
            if let Some(prev) = cap_words.last_mut() {
                if !text.is_empty() {
                    prev.text = format!("{} {text}", prev.text);
                    prev.end = prev.end.max(w.end);
                }
            }
            continue;
        }
        let Some(token) = analysis.tokens.get(w.token_idx) else {
            continue;
        };
        let mut emph = token.emphasis;
        if style.emphasis.enabled && style.emphasis.auto && !emph {
            let bare: String = text.chars().filter(|&c| is_letter(c) || is_digit_char(c)).collect();
            emph = auto_emphasis(&bare);
        }
        if !style.emphasis.enabled {
            emph = false;
        }
        cap_words.push(CapWord {
            text,
            start: w.start,
            end: w.end,
            sentence_idx: token.sentence_idx,
            emphasis: emph,
        });
    }

    let mut eff_style = style.clone();
    let all_text: String = cap_words.iter().map(|w| w.text.as_str()).collect();
    if eff_style.font.letter_spacing != 0.0 && all_text.chars().any(is_combining_mark) {
        eff_style.font.letter_spacing = 0.0;
    }

    let mut warnings = Vec::new();
    let lacking = missing_glyphs(parsed_face.as_ref(), &all_text);
    if !lacking.is_empty() {
        let sample = lacking
            .iter()
            .take(8)
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let mut hint = String::new();
        if lacking.iter().any(|&c| ('\u{0900}'..='\u{097F}').contains(&c)) {
            hint.push_str(" Try Noto Sans Devanagari.");
        }
        if lacking.iter().any(|&c| ('\u{0B80}'..='\u{0BFF}').contains(&c)) {
            hint.push_str(" Try Noto Sans Tamil.");
        }
        if lacking.iter().any(|&c| ('\u{0400}'..='\u{04FF}').contains(&c)) {
            hint.push_str(" Try Montserrat for Russian text.");
        }
        warnings.push(format!("{} can't show these characters: {sample}.{hint}", font.name));
    }

    let pad = if eff_style.highlight.bg_box {
        eff_style.highlight.box_padding as f64
    } else {
        0.0
    };
    let grow = (if eff_style.highlight.mode != "none" {
        eff_style.highlight.scale
    } else {
        1.0
    })
    .max(if eff_style.emphasis.enabled {
        eff_style.emphasis.scale
    } else {
        1.0
    });
    let fsize = eff_style.font.size as f64;
    let spacing = eff_style.font.letter_spacing;
    let space = measure_text_px(
        parsed_face.as_ref(),
        fsize,
        spacing,
        if pad > 0.0 { "  " } else { " " },
    );
    // Precompute every word width once (O(N), no repeated font parsing).
    let pre_widths: Vec<f64> = cap_words
        .iter()
        .map(|w| measure_text_px(parsed_face.as_ref(), fsize, spacing, &w.text) * grow + 2.0 * pad)
        .collect();

    let (x, an, room) = fmt.anchor_x(&eff_style.layout.align_x, eff_style.layout.offset_x)?;
    let y = fmt.position_y(&eff_style.layout.position, eff_style.layout.offset_y)?;

    // Chunk words by index into cap_words / pre_widths.
    let wpc = eff_style.layout.words_per_chunk.max(1);
    let max_lines = eff_style.layout.max_lines.max(1);
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    for (idx, w) in cap_words.iter().enumerate() {
        if let Some(&prev_idx) = cur.last() {
            let prev = &cap_words[prev_idx];
            let mut trial_w: Vec<f64> = cur.iter().map(|&k| pre_widths[k]).collect();
            trial_w.push(pre_widths[idx]);
            let fits = fit_lines(&trial_w, space, room, max_lines).is_some();
            if w.sentence_idx != prev.sentence_idx
                || (w.start - prev.end) > 0.35
                || cur.len() >= wpc
                || !fits
            {
                groups.push(cur);
                cur = Vec::new();
            }
        }
        cur.push(idx);
        if wpc > 1 && cur.len() >= 2 {
            let last_t = cap_words[*cur.last().unwrap()]
                .text
                .trim_end_matches(['"', '\'', '”', '’', ')', ']']);
            if last_t.ends_with([',', ';', ':', '—', '–']) {
                groups.push(cur);
                cur = Vec::new();
            }
        }
    }
    if !cur.is_empty() {
        groups.push(cur);
    }

    // Orphan-word merging: glue a lone short word (<= 3 word chars) onto an adjacent group if it fits.
    if wpc > 1 {
        let mut gi = 0usize;
        while gi < groups.len() {
            if groups[gi].len() == 1 {
                let widx = groups[gi][0];
                let gw = &cap_words[widx];
                let word_chars = gw
                    .text
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == '_')
                    .count();
                if word_chars <= 3 {
                    let prev_ok = gi > 0 && {
                        let prev_last = &cap_words[*groups[gi - 1].last().unwrap()];
                        prev_last.sentence_idx == gw.sentence_idx
                            && gw.start - prev_last.end <= 0.35
                            && {
                                let mut tw: Vec<f64> =
                                    groups[gi - 1].iter().map(|&k| pre_widths[k]).collect();
                                tw.push(pre_widths[widx]);
                                fit_lines(&tw, space, room, max_lines).is_some()
                            }
                    };
                    if prev_ok {
                        groups[gi - 1].push(widx);
                        groups.remove(gi);
                        continue;
                    }
                    let next_ok = gi + 1 < groups.len() && {
                        let next_first = &cap_words[groups[gi + 1][0]];
                        next_first.sentence_idx == gw.sentence_idx
                            && next_first.start - gw.end <= 0.35
                            && {
                                let mut tw = Vec::with_capacity(groups[gi + 1].len() + 1);
                                tw.push(pre_widths[widx]);
                                tw.extend(groups[gi + 1].iter().map(|&k| pre_widths[k]));
                                fit_lines(&tw, space, room, max_lines).is_some()
                            }
                    };
                    if next_ok {
                        groups[gi + 1].insert(0, widx);
                        groups.remove(gi);
                        continue;
                    }
                }
            }
            gi += 1;
        }
    }

    let mut chunks = Vec::with_capacity(groups.len());
    for g_indices in groups {
        let ws: Vec<f64> = g_indices.iter().map(|&k| pre_widths[k]).collect();
        let lines = fit_lines(&ws, space, room, max_lines)
            .unwrap_or_else(|| vec![(0..g_indices.len()).collect()]);
        let g: Vec<CapWord> = g_indices.iter().map(|&k| cap_words[k].clone()).collect();
        let start = g[0].start;
        let end = g.last().unwrap().end;
        let sidx = g[0].sentence_idx;
        chunks.push(CaptionChunk {
            words: g,
            lines,
            start,
            end,
            sentence_idx: sidx,
        });
    }
    for i in 0..chunks.len() {
        let nxt = chunks.get(i + 1).map(|c| c.start);
        let mut end = chunks[i].words.last().unwrap().end + 0.15;
        if end - chunks[i].start < 0.4 {
            end = chunks[i].start + 0.4;
        }
        if let Some(ns) = nxt {
            end = end.min(ns);
        }
        chunks[i].end = end.max(chunks[i].start + 0.05);
    }

    // Build ASS document
    let box_style = eff_style.border_style == "box" && eff_style.colors.bg_box.is_some();
    let border_style_num = if box_style { 3 } else { 1 };
    let outline_col = if let Some(b) = eff_style.colors.bg_box.as_deref().filter(|_| box_style) {
        ass_style_color(b)?
    } else {
        ass_style_color(&eff_style.colors.outline)?
    };
    let style_line = format!(
        "Style: Main,{},{},{},{},{},{},{},0,0,0,100,100,{},0,{},{},{},5,0,0,0,1",
        font.ass_family,
        eff_style.font.size,
        ass_style_color(&eff_style.colors.text)?,
        ass_style_color(&eff_style.colors.highlight)?,
        outline_col,
        ass_style_color(&eff_style.colors.shadow)?,
        if font.ass_bold { "-1" } else { "0" },
        eff_style.font.letter_spacing,
        border_style_num,
        eff_style.outline_width,
        eff_style.shadow_offset,
    );

    let mut out = String::new();
    out.push_str(&format!(
        "[Script Info]\n; Generated by NarraReel\nScriptType: v4.00+\nPlayResX: {}\nPlayResY: {}\nWrapStyle: 2\nScaledBorderAndShadow: yes\nYCbCr Matrix: None\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n{}\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        fmt.width.unwrap(),
        fmt.height.unwrap(),
        style_line
    ));

    let sep = if eff_style.highlight.bg_box && eff_style.highlight.mode != "none" {
        "  "
    } else {
        " "
    };
    let base_tag = if eff_style.blur > 0.0 {
        format!("\\an{an}\\pos({x},{y})\\blur{}", eff_style.blur)
    } else {
        format!("\\an{an}\\pos({x},{y})")
    };

    for chunk in &chunks {
        let boundaries: Vec<(f64, f64, Option<usize>)> = if eff_style.highlight.mode == "none" {
            vec![(chunk.start, chunk.end, None)]
        } else {
            chunk
                .words
                .iter()
                .enumerate()
                .map(|(k, w)| {
                    let s = if k == 0 { chunk.start } else { w.start };
                    let e = chunk
                        .words
                        .get(k + 1)
                        .map(|nw| nw.start)
                        .unwrap_or(chunk.end);
                    (s, e.max(s + 0.02), Some(k))
                })
                .collect()
        };
        let last = boundaries.len().saturating_sub(1);
        for (n, (start, end, active)) in boundaries.into_iter().enumerate() {
            let intro = if n == 0
                && matches!(eff_style.animation.in_anim.as_str(), "pop" | "bounce")
                && eff_style.animation.duration_ms > 0
            {
                Some(eff_style.animation.in_anim.as_str())
            } else {
                None
            };
            let fade = if eff_style.animation.in_anim == "fade" && eff_style.animation.duration_ms > 0 {
                let fi = if n == 0 { eff_style.animation.duration_ms } else { 0 };
                let fo = if n == last { 60 } else { 0 };
                if fi > 0 || fo > 0 {
                    format!("\\fad({fi},{fo})")
                } else {
                    String::new()
                }
            } else {
                String::new()
            };

            let mut rendered_lines = Vec::with_capacity(chunk.lines.len());
            for line in &chunk.lines {
                let mut parts = Vec::with_capacity(line.len());
                for &wi in line {
                    let w = &chunk.words[wi];
                    let is_active = active == Some(wi);
                    let mut color = eff_style.colors.text.as_str();
                    let mut scale = 1.0;
                    let mut use_box = false;
                    if w.emphasis && eff_style.emphasis.enabled {
                        color = eff_style.emphasis.color.as_str();
                        scale = eff_style.emphasis.scale;
                    }
                    if is_active && eff_style.highlight.mode != "none" {
                        scale = if w.emphasis {
                            scale.max(eff_style.highlight.scale)
                        } else {
                            eff_style.highlight.scale
                        };
                        if eff_style.highlight.bg_box {
                            use_box = true;
                        } else {
                            color = eff_style.colors.highlight.as_str();
                        }
                    }
                    let pct = (scale * 100.0).round() as i32;
                    let mut tag = format!("\\c{}", ass_tag_color(color)?);
                    if use_box {
                        let bc = &eff_style.highlight.box_color;
                        tag.push_str(&format!(
                            "\\bord{}\\3c{}\\3a{}\\shad0",
                            eff_style.highlight.box_padding as f64 + eff_style.outline_width,
                            ass_tag_color(bc)?,
                            ass_tag_alpha(bc)?
                        ));
                    } else {
                        let oc = if box_style {
                            eff_style.colors.bg_box.as_deref().unwrap_or(&eff_style.colors.outline)
                        } else {
                            &eff_style.colors.outline
                        };
                        tag.push_str(&format!(
                            "\\bord{}\\3c{}\\3a{}\\shad{}",
                            eff_style.outline_width,
                            ass_tag_color(oc)?,
                            ass_tag_alpha(oc)?,
                            eff_style.shadow_offset
                        ));
                    }
                    let dur_ms = eff_style.animation.duration_ms;
                    match intro {
                        Some("pop") => {
                            let s0 = (pct as f64 * 0.8).round() as i32;
                            tag.push_str(&format!(
                                "\\fscx{s0}\\fscy{s0}\\t(0,{dur_ms},\\fscx{pct}\\fscy{pct})"
                            ));
                        }
                        Some("bounce") => {
                            let s0 = (pct as f64 * 0.7).round() as i32;
                            let s1 = (pct as f64 * 1.12).round() as i32;
                            let mid = (dur_ms as f64 * 0.6).round() as u32;
                            tag.push_str(&format!(
                                "\\fscx{s0}\\fscy{s0}\\t(0,{mid},\\fscx{s1}\\fscy{s1})\\t({mid},{dur_ms},\\fscx{pct}\\fscy{pct})"
                            ));
                        }
                        _ => tag.push_str(&format!("\\fscx{pct}\\fscy{pct}")),
                    }
                    parts.push(format!("{{{tag}}}{}", escape_ass(&w.text)));
                }
                rendered_lines.push(parts.join(sep));
            }
            out.push_str(&format!(
                "Dialogue: 0,{},{},Main,,0,0,0,,{{{base_tag}{fade}}}{}\n",
                ass_time(start),
                ass_time(end),
                rendered_lines.join("\\N")
            ));
        }
    }

    Ok(CaptionResult {
        ass: out,
        chunks,
        font,
        warnings,
    })
}
