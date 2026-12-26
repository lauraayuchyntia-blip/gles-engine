//! Pure-Rust Sparrow XML sprite atlas parser & PNG image loader
//! (PowerVR GE8320 safe: flags/clamps oversized textures > 1536 px).

use crate::core::constants::MAX_RECOMMENDED_TEXTURE_PX;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct AtlasFrame {
    pub name: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub frame_x: i32,
    pub frame_y: i32,
    pub frame_w: u32,
    pub frame_h: u32,
}

#[derive(Debug, Clone)]
pub struct SparrowAtlas {
    pub image_path: String,
    pub frames: Vec<AtlasFrame>,
    pub by_prefix: HashMap<String, Vec<usize>>,
}

#[derive(Debug, Clone)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub downscaled_for_gpu: bool,
}

/// Loads PNG/JPEG into RGBA8 pixels, automatically downscaling if > 1536 px for PowerVR GE8320 stability.
pub fn load_rgba_texture(path: &Path) -> Result<DecodedTexture, String> {
    let img = image::open(path).map_err(|e| format!("Image load failed ({}): {e}", path.display()))?;
    let (w, h) = (img.width(), img.height());
    let (img, downscaled) = if w > MAX_RECOMMENDED_TEXTURE_PX || h > MAX_RECOMMENDED_TEXTURE_PX {
        let resized = img.resize(
            MAX_RECOMMENDED_TEXTURE_PX,
            MAX_RECOMMENDED_TEXTURE_PX,
            image::imageops::FilterType::Triangle,
        );
        (resized, true)
    } else {
        (img, false)
    };
    let rgba = img.to_rgba8();
    Ok(DecodedTexture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
        downscaled_for_gpu: downscaled,
    })
}

/// Lightweight Sparrow XML (`<SubTexture ... />`) parser requiring zero external XML crates.
pub fn parse_sparrow_xml(xml_path: &Path) -> Result<SparrowAtlas, String> {
    let text = fs::read_to_string(xml_path)
        .map_err(|e| format!("Failed to read Sparrow XML ({}): {e}", xml_path.display()))?;
    Ok(parse_sparrow_xml_str(&text))
}

pub fn parse_sparrow_xml_str(text: &str) -> SparrowAtlas {
    let mut image_path = String::new();
    let mut frames = Vec::new();
    let mut by_prefix: HashMap<String, Vec<usize>> = HashMap::new();

    for line in text.split('<') {
        let trimmed = line.trim();
        if trimmed.starts_with("TextureAtlas") {
            if let Some(p) = extract_attr(trimmed, "imagePath") {
                image_path = p;
            }
        } else if trimmed.starts_with("SubTexture") {
            let name = extract_attr(trimmed, "name").unwrap_or_default();
            let x = extract_attr(trimmed, "x").and_then(|v| v.parse().ok()).unwrap_or(0);
            let y = extract_attr(trimmed, "y").and_then(|v| v.parse().ok()).unwrap_or(0);
            let w = extract_attr(trimmed, "width").and_then(|v| v.parse().ok()).unwrap_or(0);
            let h = extract_attr(trimmed, "height").and_then(|v| v.parse().ok()).unwrap_or(0);
            let frame_x = extract_attr(trimmed, "frameX").and_then(|v| v.parse().ok()).unwrap_or(0);
            let frame_y = extract_attr(trimmed, "frameY").and_then(|v| v.parse().ok()).unwrap_or(0);
            let frame_w = extract_attr(trimmed, "frameWidth").and_then(|v| v.parse().ok()).unwrap_or(w);
            let frame_h = extract_attr(trimmed, "frameHeight").and_then(|v| v.parse().ok()).unwrap_or(h);

            let idx = frames.len();
            let prefix = strip_trailing_digits(&name);
            by_prefix.entry(prefix).or_default().push(idx);
            frames.push(AtlasFrame {
                name,
                x,
                y,
                w,
                h,
                frame_x,
                frame_y,
                frame_w,
                frame_h,
            });
        }
    }

    SparrowAtlas {
        image_path,
        frames,
        by_prefix,
    }
}

fn extract_attr(tag: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn strip_trailing_digits(s: &str) -> String {
    s.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
}

impl SparrowAtlas {
    pub fn frame_for_anim(&self, prefix: &str, elapsed_sec: f64, fps: f64, looped: bool) -> Option<&AtlasFrame> {
        let list = self.by_prefix.get(prefix)?;
        if list.is_empty() {
            return None;
        }
        let raw_idx = (elapsed_sec * fps.max(1.0)).floor() as usize;
        let pick = if looped {
            raw_idx % list.len()
        } else {
            raw_idx.min(list.len() - 1)
        };
        self.frames.get(list[pick])
    }
}
