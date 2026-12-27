//! Pure OpenGL ES 3.0 painter's-order DrawCmd queue with auto-batching.
//! Virtual canvas is fixed at 1280x720 landscape (aspect-preserving letterbox/viewport).

use std::collections::HashMap;

pub const VIRTUAL_W: f32 = 1280.0;
pub const VIRTUAL_H: f32 = 720.0;

#[derive(Debug, Clone, Copy)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const WHITE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    pub const BLACK: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }
    pub const fn hex(v: u32, a: f32) -> Self {
        Self {
            r: ((v >> 16) & 0xFF) as f32 / 255.0,
            g: ((v >> 8) & 0xFF) as f32 / 255.0,
            b: (v & 0xFF) as f32 / 255.0,
            a,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DrawCmd {
    pub tex_id: u32, // 0 = solid white pixel texture
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub color: Color,
    pub flip_x: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct TexInfo {
    pub id: u32,
    pub w: f32,
    pub h: f32,
}

pub struct DrawQueue {
    pub cmds: Vec<DrawCmd>,
    pub clear_color: Color,
}

impl Default for DrawQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl DrawQueue {
    pub fn new() -> Self {
        Self {
            cmds: Vec::with_capacity(512),
            clear_color: Color::hex(0x0b1120, 1.0),
        }
    }

    pub fn clear(&mut self, color: Color) {
        self.clear_color = color;
        self.cmds.clear();
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.cmds.push(DrawCmd {
            tex_id: 0,
            x,
            y,
            w,
            h,
            u0: 0.0,
            v0: 0.0,
            u1: 1.0,
            v1: 1.0,
            color,
            flip_x: false,
        });
    }

    pub fn sprite(&mut self, tex_id: u32, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.cmds.push(DrawCmd {
            tex_id,
            x,
            y,
            w,
            h,
            u0: 0.0,
            v0: 0.0,
            u1: 1.0,
            v1: 1.0,
            color,
            flip_x: false,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sprite_uv(
        &mut self,
        tex_id: u32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        color: Color,
        flip_x: bool,
    ) {
        self.cmds.push(DrawCmd {
            tex_id,
            x,
            y,
            w,
            h,
            u0,
            v0,
            u1,
            v1,
            color,
            flip_x,
        });
    }

    /// Minimal built-in 5x7 block glyph drawer for crisp HUD numbers & fallback labels
    /// when a dedicated PNG font sheet isn't loaded.
    pub fn text(&mut self, s: &str, mut x: f32, y: f32, scale: f32, color: Color) {
        let step = 6.0 * scale;
        for ch in s.chars() {
            if ch == ' ' {
                x += step;
                continue;
            }
            let bits = glyph_5x7(ch.to_ascii_uppercase());
            for (row, mask) in bits.iter().enumerate() {
                for col in 0..5 {
                    if (mask & (1 << (4 - col))) != 0 {
                        self.rect(
                            x + col as f32 * scale,
                            y + row as f32 * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            x += step;
        }
    }
}

fn glyph_5x7(c: char) -> [u8; 7] {
    match c {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        _ => [0; 7],
    }
}

#[derive(Default)]
pub struct TextureCache {
    pub map: HashMap<String, TexInfo>,
}

#[cfg(target_os = "android")]
pub mod gl {
    use super::*;
    use std::ffi::CString;

    pub type GLuint = u32;
    pub type GLint = i32;
    pub type GLenum = u32;
    pub type GLsizei = i32;
    pub type GLboolean = u8;
    pub type GLchar = core::ffi::c_char;
    pub type GLfloat = f32;
    pub type GLbitfield = u32;
    pub type GLsizeiptr = isize;

    pub const GL_COLOR_BUFFER_BIT: GLbitfield = 0x00004000;
    pub const GL_BLEND: GLenum = 0x0BE2;
    pub const GL_SRC_ALPHA: GLenum = 0x0302;
    pub const GL_ONE_MINUS_SRC_ALPHA: GLenum = 0x0303;
    pub const GL_VERTEX_SHADER: GLenum = 0x8B31;
    pub const GL_FRAGMENT_SHADER: GLenum = 0x8B30;
    pub const GL_ARRAY_BUFFER: GLenum = 0x8892;
    pub const GL_DYNAMIC_DRAW: GLenum = 0x88E8;
    pub const GL_FLOAT: GLenum = 0x1406;
    pub const GL_TRIANGLES: GLenum = 0x0004;
    pub const GL_TEXTURE_2D: GLenum = 0x0DE1;
    pub const GL_TEXTURE0: GLenum = 0x84C0;
    pub const GL_RGBA: GLenum = 0x1908;
    pub const GL_UNSIGNED_BYTE: GLenum = 0x1401;
    pub const GL_TEXTURE_MIN_FILTER: GLenum = 0x2801;
    pub const GL_TEXTURE_MAG_FILTER: GLenum = 0x2800;
    pub const GL_TEXTURE_WRAP_S: GLenum = 0x2802;
    pub const GL_TEXTURE_WRAP_T: GLenum = 0x2803;
    pub const GL_LINEAR: GLint = 0x2601;
    pub const GL_CLAMP_TO_EDGE: GLint = 0x812F;
    pub const GL_COMPILE_STATUS: GLenum = 0x8B81;
    pub const GL_LINK_STATUS: GLenum = 0x8B82;

    #[link(name = "GLESv3")]
    extern "C" {
        pub fn glViewport(x: GLint, y: GLint, width: GLsizei, height: GLsizei);
        pub fn glClearColor(r: GLfloat, g: GLfloat, b: GLfloat, a: GLfloat);
        pub fn glClear(mask: GLbitfield);
        pub fn glEnable(cap: GLenum);
        pub fn glBlendFunc(sfactor: GLenum, dfactor: GLenum);
        pub fn glCreateShader(shader_type: GLenum) -> GLuint;
        pub fn glShaderSource(
            shader: GLuint,
            count: GLsizei,
            string: *const *const GLchar,
            length: *const GLint,
        );
        pub fn glCompileShader(shader: GLuint);
        pub fn glGetShaderiv(shader: GLuint, pname: GLenum, params: *mut GLint);
        pub fn glCreateProgram() -> GLuint;
        pub fn glAttachShader(program: GLuint, shader: GLuint);
        pub fn glLinkProgram(program: GLuint);
        pub fn glGetProgramiv(program: GLuint, pname: GLenum, params: *mut GLint);
        pub fn glDeleteShader(shader: GLuint);
        pub fn glUseProgram(program: GLuint);
        pub fn glGetUniformLocation(program: GLuint, name: *const GLchar) -> GLint;
        pub fn glUniform1i(location: GLint, v0: GLint);
        pub fn glUniform2f(location: GLint, v0: GLfloat, v1: GLfloat);
        pub fn glGenVertexArrays(n: GLsizei, arrays: *mut GLuint);
        pub fn glBindVertexArray(array: GLuint);
        pub fn glGenBuffers(n: GLsizei, buffers: *mut GLuint);
        pub fn glBindBuffer(target: GLenum, buffer: GLuint);
        pub fn glBufferData(
            target: GLenum,
            size: GLsizeiptr,
            data: *const core::ffi::c_void,
            usage: GLenum,
        );
        pub fn glEnableVertexAttribArray(index: GLuint);
        pub fn glVertexAttribPointer(
            index: GLuint,
            size: GLint,
            type_: GLenum,
            normalized: GLboolean,
            stride: GLsizei,
            pointer: *const core::ffi::c_void,
        );
        pub fn glDrawArrays(mode: GLenum, first: GLint, count: GLsizei);
        pub fn glGenTextures(n: GLsizei, textures: *mut GLuint);
        pub fn glBindTexture(target: GLenum, texture: GLuint);
        pub fn glActiveTexture(texture: GLenum);
        pub fn glTexParameteri(target: GLenum, pname: GLenum, param: GLint);
        pub fn glTexImage2D(
            target: GLenum,
            level: GLint,
            internalformat: GLint,
            width: GLsizei,
            height: GLsizei,
            border: GLint,
            format: GLenum,
            type_: GLenum,
            pixels: *const core::ffi::c_void,
        );
    }

    const VERT_SRC: &str = "#version 300 es
precision mediump float;
layout(location = 0) in vec2 aPos;
layout(location = 1) in vec2 aUv;
layout(location = 2) in vec4 aCol;
uniform vec2 uViewport;
out vec2 vUv;
out vec4 vCol;
void main() {
    vec2 ndc = (aPos / uViewport) * 2.0 - 1.0;
    gl_Position = vec4(ndc.x, -ndc.y, 0.0, 1.0);
    vUv = aUv;
    vCol = aCol;
}
";

    const FRAG_SRC: &str = "#version 300 es
precision mediump float;
in vec2 vUv;
in vec4 vCol;
uniform sampler2D uTex;
out vec4 FragColor;
void main() {
    FragColor = texture(uTex, vUv) * vCol;
}
";

    pub struct GlesRenderer {
        program: GLuint,
        vao: GLuint,
        vbo: GLuint,
        white_tex: GLuint,
        u_viewport: GLint,
        u_tex: GLint,
        vertices: Vec<f32>,
    }

    impl GlesRenderer {
        pub unsafe fn new() -> Result<Self, String> {
            let vs = compile_shader(GL_VERTEX_SHADER, VERT_SRC)?;
            let fs = compile_shader(GL_FRAGMENT_SHADER, FRAG_SRC)?;
            let program = glCreateProgram();
            glAttachShader(program, vs);
            glAttachShader(program, fs);
            glLinkProgram(program);
            let mut ok = 0;
            glGetProgramiv(program, GL_LINK_STATUS, &mut ok);
            glDeleteShader(vs);
            glDeleteShader(fs);
            if ok == 0 {
                return Err("GL program link failed".into());
            }

            let mut vao = 0;
            let mut vbo = 0;
            glGenVertexArrays(1, &mut vao);
            glGenBuffers(1, &mut vbo);
            glBindVertexArray(vao);
            glBindBuffer(GL_ARRAY_BUFFER, vbo);
            let stride = (8 * std::mem::size_of::<f32>()) as GLsizei;
            glEnableVertexAttribArray(0);
            glVertexAttribPointer(0, 2, GL_FLOAT, 0, stride, core::ptr::null());
            glEnableVertexAttribArray(1);
            glVertexAttribPointer(1, 2, GL_FLOAT, 0, stride, (2 * 4) as *const core::ffi::c_void);
            glEnableVertexAttribArray(2);
            glVertexAttribPointer(2, 4, GL_FLOAT, 0, stride, (4 * 4) as *const core::ffi::c_void);

            let white: [u8; 4] = [255, 255, 255, 255];
            let white_tex = upload_rgba_texture(1, 1, &white);

            let u_vp_name = CString::new("uViewport").unwrap();
            let u_tex_name = CString::new("uTex").unwrap();
            let u_viewport = glGetUniformLocation(program, u_vp_name.as_ptr());
            let u_tex = glGetUniformLocation(program, u_tex_name.as_ptr());

            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);

            Ok(Self {
                program,
                vao,
                vbo,
                white_tex,
                u_viewport,
                u_tex,
                vertices: Vec::with_capacity(4096 * 8),
            })
        }

        pub unsafe fn render(&mut self, queue: &DrawQueue, screen_w: i32, screen_h: i32) {
            glViewport(0, 0, screen_w.max(1), screen_h.max(1));
            glClearColor(
                queue.clear_color.r,
                queue.clear_color.g,
                queue.clear_color.b,
                queue.clear_color.a,
            );
            glClear(GL_COLOR_BUFFER_BIT);

            glUseProgram(self.program);
            glUniform2f(self.u_viewport, VIRTUAL_W, VIRTUAL_H);
            glActiveTexture(GL_TEXTURE0);
            glUniform1i(self.u_tex, 0);
            glBindVertexArray(self.vao);
            glBindBuffer(GL_ARRAY_BUFFER, self.vbo);

            let mut i = 0;
            while i < queue.cmds.len() {
                let batch_tex = if queue.cmds[i].tex_id == 0 {
                    self.white_tex
                } else {
                    queue.cmds[i].tex_id
                };
                self.vertices.clear();
                while i < queue.cmds.len() {
                    let c = &queue.cmds[i];
                    let tid = if c.tex_id == 0 { self.white_tex } else { c.tex_id };
                    if tid != batch_tex {
                        break;
                    }
                    let (u0, u1) = if c.flip_x { (c.u1, c.u0) } else { (c.u0, c.u1) };
                    let (x0, y0, x1, y1) = (c.x, c.y, c.x + c.w, c.y + c.h);
                    let r = c.color.r;
                    let g = c.color.g;
                    let b = c.color.b;
                    let a = c.color.a;
                    // 2 triangles = 6 vertices
                    let quad: [f32; 48] = [
                        x0, y0, u0, c.v0, r, g, b, a,
                        x1, y0, u1, c.v0, r, g, b, a,
                        x1, y1, u1, c.v1, r, g, b, a,
                        x0, y0, u0, c.v0, r, g, b, a,
                        x1, y1, u1, c.v1, r, g, b, a,
                        x0, y1, u0, c.v1, r, g, b, a,
                    ];
                    self.vertices.extend_from_slice(&quad);
                    i += 1;
                }
                let vert_count = (self.vertices.len() / 8) as GLsizei;
                if vert_count > 0 {
                    glBindTexture(GL_TEXTURE_2D, batch_tex);
                    glBufferData(
                        GL_ARRAY_BUFFER,
                        (self.vertices.len() * 4) as GLsizeiptr,
                        self.vertices.as_ptr() as *const core::ffi::c_void,
                        GL_DYNAMIC_DRAW,
                    );
                    glDrawArrays(GL_TRIANGLES, 0, vert_count);
                }
            }
        }
    }

    unsafe fn compile_shader(ty: GLenum, src: &str) -> Result<GLuint, String> {
        let s = glCreateShader(ty);
        let c = CString::new(src).unwrap();
        let ptr = c.as_ptr();
        glShaderSource(s, 1, &ptr, core::ptr::null());
        glCompileShader(s);
        let mut ok = 0;
        glGetShaderiv(s, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            return Err("Shader compile failed".into());
        }
        Ok(s)
    }

    pub unsafe fn upload_rgba_texture(w: i32, h: i32, rgba: &[u8]) -> GLuint {
        let mut id = 0;
        glGenTextures(1, &mut id);
        glBindTexture(GL_TEXTURE_2D, id);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        glTexImage2D(
            GL_TEXTURE_2D,
            0,
            GL_RGBA as GLint,
            w,
            h,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            rgba.as_ptr() as *const core::ffi::c_void,
        );
        id
    }

    pub fn load_png_texture(bytes: &[u8]) -> Option<TexInfo> {
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        let id = unsafe { upload_rgba_texture(w as i32, h as i32, img.as_raw()) };
        Some(TexInfo {
            id,
            w: w as f32,
            h: h as f32,
        })
    }
}
