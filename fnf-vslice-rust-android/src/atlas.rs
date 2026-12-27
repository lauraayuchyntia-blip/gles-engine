use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct AtlasFrame {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub frame_x: f32,
    pub frame_y: f32,
    pub frame_w: f32,
    pub frame_h: f32,
    pub rotated: bool,
}

#[derive(Debug, Clone)]
pub struct SparrowAtlas {
    pub tex_id: u32,
    pub tex_w: f32,
    pub tex_h: f32,
    pub frames: Vec<AtlasFrame>,
    pub animations: HashMap<String, Vec<usize>>,
}

impl SparrowAtlas {
    pub fn parse_xml(xml_str: &str, tex_id: u32, tex_w: f32, tex_h: f32) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml_str).map_err(|e| format!("XML parse: {e}"))?;
        let mut frames = Vec::new();
        for node in doc.descendants().filter(|n| n.has_tag_name("SubTexture")) {
            let name = node.attribute("name").unwrap_or("").to_string();
            let x: f32 = node.attribute("x").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let y: f32 = node.attribute("y").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let w: f32 = node.attribute("width").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let h: f32 = node.attribute("height").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let frame_x: f32 = node.attribute("frameX").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let frame_y: f32 = node.attribute("frameY").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let frame_w: f32 = node.attribute("frameWidth").and_then(|v| v.parse().ok()).unwrap_or(w);
            let frame_h: f32 = node.attribute("frameHeight").and_then(|v| v.parse().ok()).unwrap_or(h);
            let rotated = node.attribute("rotated").map(|v| v == "true").unwrap_or(false);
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
                rotated,
            });
        }
        Ok(Self {
            tex_id,
            tex_w,
            tex_h,
            frames,
            animations: HashMap::new(),
        })
    }

    pub fn add_prefix_anim(&mut self, anim_name: &str, prefix: &str) {
        let mut indices: Vec<usize> = self
            .frames
            .iter()
            .enumerate()
            .filter(|(_, f)| f.name.starts_with(prefix))
            .map(|(i, _)| i)
            .collect();
        indices.sort_by(|&a, &b| self.frames[a].name.cmp(&self.frames[b].name));
        if !indices.is_empty() {
            self.animations.insert(anim_name.to_string(), indices);
        }
    }

    pub fn first_frame_by_prefix(&self, prefix: &str) -> Option<&AtlasFrame> {
        self.frames.iter().find(|f| f.name.starts_with(prefix))
    }

    pub fn anim_frame(&self, anim_name: &str, time_sec: f32, fps: f32, looped: bool) -> Option<&AtlasFrame> {
        let list = self.animations.get(anim_name)?;
        if list.is_empty() {
            return None;
        }
        let raw_idx = (time_sec * fps).floor().max(0.0) as usize;
        let idx = if looped {
            raw_idx % list.len()
        } else {
            raw_idx.min(list.len() - 1)
        };
        self.frames.get(list[idx])
    }

    pub fn uv_rect(&self, frame: &AtlasFrame) -> (f32, f32, f32, f32) {
        if self.tex_w <= 0.0 || self.tex_h <= 0.0 {
            return (0.0, 0.0, 1.0, 1.0);
        }
        let u0 = frame.x / self.tex_w;
        let v0 = frame.y / self.tex_h;
        let u1 = (frame.x + frame.w) / self.tex_w;
        let v1 = (frame.y + frame.h) / self.tex_h;
        (u0, v0, u1, v1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sparrow_xml_and_prefix() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<TextureAtlas imagePath="NOTE_assets.png">
  <SubTexture name="arrowLEFT0000" x="10" y="20" width="100" height="100"/>
  <SubTexture name="purple0000" x="110" y="20" width="100" height="100"/>
  <SubTexture name="purple0001" x="210" y="20" width="100" height="100"/>
</TextureAtlas>"#;
        let mut atlas = SparrowAtlas::parse_xml(xml, 1, 512.0, 512.0).unwrap();
        atlas.add_prefix_anim("purple", "purple");
        assert_eq!(atlas.frames.len(), 3);
        let f = atlas.anim_frame("purple", 0.05, 24.0, true).unwrap();
        assert_eq!(f.name, "purple0001");
        let (u0, v0, u1, v1) = atlas.uv_rect(f);
        assert!(u1 > u0 && v1 > v0);
    }
}
