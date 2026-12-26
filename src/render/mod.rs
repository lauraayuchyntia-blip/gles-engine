//! Lightweight batched 2D draw list targeting OpenGL ES 3.0 (`#version 300 es`).
//! Uses a true ordered painter's-order command queue (`DrawCmd`) so textured sprites
//! and colored geometry interleave in exact Flixel/FNF Z-order while still auto-batching
//! consecutive calls of the same kind/texture.

pub mod atlas;
pub mod font;
pub mod gles3;
pub mod sprite_manager;

use crate::core::constants::{DESIGN_HEIGHT, DESIGN_WIDTH};

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TexVertex {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub enum DrawCmd {
    Color(Vec<Vertex>),
    Tex { tex_id: u32, verts: Vec<TexVertex> },
}

pub struct BatchRenderer {
    pub draws: Vec<DrawCmd>,
    pub clear_color: [f32; 4],
    pub camera_zoom: f32,
    pub shake_x: f32,
    pub shake_y: f32,
}

impl Default for BatchRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl BatchRenderer {
    pub fn new() -> Self {
        Self {
            draws: Vec::with_capacity(64),
            clear_color: [0.06, 0.07, 0.09, 1.0],
            camera_zoom: 1.0,
            shake_x: 0.0,
            shake_y: 0.0,
        }
    }

    pub fn begin(&mut self, clear_color: [f32; 4]) {
        self.draws.clear();
        self.clear_color = clear_color;
    }

    #[inline]
    fn to_ndc(&self, x: f32, y: f32) -> (f32, f32) {
        let cx = DESIGN_WIDTH * 0.5;
        let cy = DESIGN_HEIGHT * 0.5;
        let sx = (x + self.shake_x - cx) * self.camera_zoom + cx;
        let sy = (y + self.shake_y - cy) * self.camera_zoom + cy;
        let nx = (sx / DESIGN_WIDTH) * 2.0 - 1.0;
        let ny = 1.0 - (sy / DESIGN_HEIGHT) * 2.0;
        (nx, ny)
    }

    pub fn draw_textured_quad(&mut self, tex_id: u32, x: f32, y: f32, w: f32, h: f32, u0: f32, v0: f32, u1: f32, v1: f32, tint: [f32; 4]) {
        let (x0, y0) = self.to_ndc(x, y);
        let (x1, y1) = self.to_ndc(x + w, y);
        let (x2, y2) = self.to_ndc(x + w, y + h);
        let (x3, y3) = self.to_ndc(x, y + h);
        let tri = [
            TexVertex { x: x0, y: y0, u: u0, v: v0, r: tint[0], g: tint[1], b: tint[2], a: tint[3] },
            TexVertex { x: x1, y: y1, u: u1, v: v0, r: tint[0], g: tint[1], b: tint[2], a: tint[3] },
            TexVertex { x: x2, y: y2, u: u1, v: v1, r: tint[0], g: tint[1], b: tint[2], a: tint[3] },
            TexVertex { x: x0, y: y0, u: u0, v: v0, r: tint[0], g: tint[1], b: tint[2], a: tint[3] },
            TexVertex { x: x2, y: y2, u: u1, v: v1, r: tint[0], g: tint[1], b: tint[2], a: tint[3] },
            TexVertex { x: x3, y: y3, u: u0, v: v1, r: tint[0], g: tint[1], b: tint[2], a: tint[3] },
        ];
        if let Some(DrawCmd::Tex { tex_id: last_id, verts }) = self.draws.last_mut() {
            if *last_id == tex_id {
                verts.extend_from_slice(&tri);
                return;
            }
        }
        self.draws.push(DrawCmd::Tex {
            tex_id,
            verts: tri.to_vec(),
        });
    }

    #[inline]
    pub fn push_tri(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), c: [f32; 4]) {
        let (x0, y0) = self.to_ndc(p0.0, p0.1);
        let (x1, y1) = self.to_ndc(p1.0, p1.1);
        let (x2, y2) = self.to_ndc(p2.0, p2.1);
        let v0 = Vertex { x: x0, y: y0, r: c[0], g: c[1], b: c[2], a: c[3] };
        let v1 = Vertex { x: x1, y: y1, r: c[0], g: c[1], b: c[2], a: c[3] };
        let v2 = Vertex { x: x2, y: y2, r: c[0], g: c[1], b: c[2], a: c[3] };
        if let Some(DrawCmd::Color(verts)) = self.draws.last_mut() {
            verts.push(v0);
            verts.push(v1);
            verts.push(v2);
        } else {
            self.draws.push(DrawCmd::Color(vec![v0, v1, v2]));
        }
    }

    pub fn draw_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: [f32; 4]) {
        let p0 = (x, y);
        let p1 = (x + w, y);
        let p2 = (x + w, y + h);
        let p3 = (x, y + h);
        self.push_tri(p0, p1, p2, c);
        self.push_tri(p0, p2, p3, c);
    }

    pub fn draw_rect_outline(&mut self, x: f32, y: f32, w: f32, h: f32, thickness: f32, c: [f32; 4]) {
        self.draw_rect(x, y, w, thickness, c);
        self.draw_rect(x, y + h - thickness, w, thickness, c);
        self.draw_rect(x, y, thickness, h, c);
        self.draw_rect(x + w - thickness, y, thickness, h, c);
    }

    pub fn draw_arrow(&mut self, cx: f32, cy: f32, size: f32, lane: u8, fill: [f32; 4], outline: [f32; 4]) {
        self.draw_arrow_raw(cx, cy, size * 1.12, lane, outline);
        self.draw_arrow_raw(cx, cy, size * 0.92, lane, fill);
    }

    fn draw_arrow_raw(&mut self, cx: f32, cy: f32, size: f32, lane: u8, color: [f32; 4]) {
        let hs = size * 0.5;
        let angle: f32 = match lane {
            0 => std::f32::consts::PI,
            1 => std::f32::consts::FRAC_PI_2,
            2 => -std::f32::consts::FRAC_PI_2,
            _ => 0.0,
        };
        let (sin_a, cos_a) = angle.sin_cos();
        let rot = |lx: f32, ly: f32| -> (f32, f32) {
            (cx + lx * cos_a - ly * sin_a, cy + lx * sin_a + ly * cos_a)
        };
        let tip = rot(hs * 0.95, 0.0);
        let top_wing = rot(0.0, -hs * 0.92);
        let bot_wing = rot(0.0, hs * 0.92);
        self.push_tri(tip, top_wing, bot_wing, color);

        let s0 = rot(-hs * 0.88, -hs * 0.36);
        let s1 = rot(hs * 0.05, -hs * 0.36);
        let s2 = rot(hs * 0.05, hs * 0.36);
        let s3 = rot(-hs * 0.88, hs * 0.36);
        self.push_tri(s0, s1, s2, color);
        self.push_tri(s0, s2, s3, color);
    }

    pub fn draw_character_silhouette(&mut self, cx: f32, base_y: f32, scale: f32, accent: [f32; 4], pose: i8, bop: f32) {
        let (dx, dy) = match pose {
            0 => (-14.0 * scale, 0.0),
            1 => (0.0, 14.0 * scale),
            2 => (0.0, -16.0 * scale),
            3 => (14.0 * scale, 0.0),
            _ => (0.0, -6.0 * scale * bop),
        };
        let body_w = 56.0 * scale;
        let body_h = 84.0 * scale;
        let bx = cx - body_w * 0.5 + dx * 0.5;
        let by = base_y - body_h + dy * 0.4;
        self.draw_rect(cx - 48.0 * scale, base_y - 6.0, 96.0 * scale, 12.0, [0.02, 0.02, 0.04, 0.65]);
        self.draw_rect(bx, by, body_w, body_h, [0.14, 0.17, 0.23, 0.95]);
        self.draw_rect_outline(bx, by, body_w, body_h, 2.0, accent);
        let head = 44.0 * scale;
        self.draw_rect(bx + 6.0 * scale, by - head - 4.0, head, head, [0.18, 0.22, 0.30, 0.98]);
        self.draw_rect_outline(bx + 6.0 * scale, by - head - 4.0, head, head, 2.0, accent);
        self.draw_rect(bx + 14.0 * scale, by - head * 0.55, head - 16.0 * scale, 8.0 * scale, accent);
    }

    pub fn draw_text(&mut self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4]) {
        let mut cx = x;
        let step = (font::GLYPH_W as f32 + 1.0) * scale;
        for ch in text.chars() {
            let rows = font::glyph(ch);
            for (ry, row_bits) in rows.iter().enumerate() {
                for rx in 0..font::GLYPH_W {
                    if (row_bits >> (4 - rx)) & 1 == 1 {
                        self.draw_rect(cx + (rx as f32) * scale, y + (ry as f32) * scale, scale, scale, color);
                    }
                }
            }
            cx += step;
        }
    }

    pub fn draw_text_centered(&mut self, text: &str, center_x: f32, y: f32, scale: f32, color: [f32; 4]) {
        let w = font::measure_text(text, scale);
        self.draw_text(text, center_x - w * 0.5, y, scale, color);
    }
}
