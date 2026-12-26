//! Sprite & texture upload queue bridging decoded PNG/JPEG images and Sparrow XML
//! atlases into the OpenGL ES 3.0 backend (`Gles3Context`).

use crate::render::atlas::{load_rgba_texture, parse_sparrow_xml, DecodedTexture, SparrowAtlas};
use std::collections::HashMap;
use std::path::Path;

pub struct PendingUpload {
    pub tex_id: u32,
    pub texture: DecodedTexture,
}

#[derive(Debug, Clone)]
pub struct LoadedSpriteSheet {
    pub tex_id: u32,
    pub tex_width: u32,
    pub tex_height: u32,
    pub atlas: SparrowAtlas,
}

#[derive(Debug, Clone)]
pub struct LoadedImage {
    pub tex_id: u32,
    pub width: u32,
    pub height: u32,
}

pub struct SpriteManager {
    next_id: u32,
    pub sheets: HashMap<String, LoadedSpriteSheet>,
    pub images: HashMap<String, LoadedImage>,
    pub pending_uploads: Vec<PendingUpload>,
}

impl Default for SpriteManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SpriteManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            sheets: HashMap::new(),
            images: HashMap::new(),
            pending_uploads: Vec::new(),
        }
    }

    /// Loads a static PNG/JPEG image (background, stage layer, health bar, icon).
    pub fn load_image(&mut self, key: &str, png_path: &Path) -> bool {
        if self.images.contains_key(key) {
            return true;
        }
        if !png_path.exists() {
            return false;
        }
        let Ok(tex) = load_rgba_texture(png_path) else {
            return false;
        };
        let id = self.next_id;
        self.next_id += 1;
        let (w, h) = (tex.width, tex.height);
        self.pending_uploads.push(PendingUpload { tex_id: id, texture: tex });
        self.images.insert(
            key.to_string(),
            LoadedImage {
                tex_id: id,
                width: w,
                height: h,
            },
        );
        true
    }

    /// Loads a PNG + Sparrow XML pair if present, queueing it for GLES 3.0 upload.
    pub fn load_sparrow_pair(&mut self, key: &str, png_path: &Path, xml_path: &Path) -> bool {
        if self.sheets.contains_key(key) {
            return true;
        }
        if !png_path.exists() || !xml_path.exists() {
            return false;
        }
        let Ok(tex) = load_rgba_texture(png_path) else {
            return false;
        };
        let Ok(atlas) = parse_sparrow_xml(xml_path) else {
            return false;
        };
        let id = self.next_id;
        self.next_id += 1;
        let (w, h) = (tex.width, tex.height);
        self.pending_uploads.push(PendingUpload { tex_id: id, texture: tex });
        self.sheets.insert(
            key.to_string(),
            LoadedSpriteSheet {
                tex_id: id,
                tex_width: w,
                tex_height: h,
                atlas,
            },
        );
        true
    }

    pub fn total_loaded(&self) -> usize {
        self.sheets.len() + self.images.len()
    }

    pub fn take_pending_uploads(&mut self) -> Vec<PendingUpload> {
        std::mem::take(&mut self.pending_uploads)
    }
}
