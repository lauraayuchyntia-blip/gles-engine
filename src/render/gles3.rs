//! Pure-Rust OpenGL ES 3.0 + EGL 1.4 backend with BOTH:
//! - Colored geometry batching (UI, arrows, sustains, particles)
//! - Textured sprite/atlas batching (PNG/JPEG, Sparrow XML frames)
//! Zero Vulkan/wgpu overhead — built for PowerVR GE8320 / Android 10 stability.

use crate::render::{DrawCmd, TexVertex, Vertex};

#[cfg(target_os = "android")]
mod imp {
    use super::{DrawCmd, TexVertex, Vertex};
    use std::collections::HashMap;
    use std::ffi::{c_char, c_int, c_uint, c_void, CString};
    use std::ptr;

    type EGLDisplay = *mut c_void;
    type EGLConfig = *mut c_void;
    type EGLContext = *mut c_void;
    type EGLSurface = *mut c_void;
    type EGLNativeWindowType = *mut c_void;
    type EGLBoolean = c_uint;
    type EGLint = i32;

    const EGL_DEFAULT_DISPLAY: *mut c_void = ptr::null_mut();
    const EGL_NO_DISPLAY: EGLDisplay = ptr::null_mut();
    const EGL_NO_CONTEXT: EGLContext = ptr::null_mut();
    const EGL_NO_SURFACE: EGLSurface = ptr::null_mut();
    const EGL_FALSE: EGLBoolean = 0;

    const EGL_RENDERABLE_TYPE: EGLint = 0x3040;
    const EGL_OPENGL_ES3_BIT: EGLint = 0x0040;
    const EGL_SURFACE_TYPE: EGLint = 0x3033;
    const EGL_WINDOW_BIT: EGLint = 0x0004;
    const EGL_BLUE_SIZE: EGLint = 0x3022;
    const EGL_GREEN_SIZE: EGLint = 0x3023;
    const EGL_RED_SIZE: EGLint = 0x3024;
    const EGL_ALPHA_SIZE: EGLint = 0x3021;
    const EGL_CONTEXT_CLIENT_VERSION: EGLint = 0x3098;
    const EGL_NONE: EGLint = 0x3038;
    const EGL_WIDTH: EGLint = 0x3057;
    const EGL_HEIGHT: EGLint = 0x3056;

    const GL_COLOR_BUFFER_BIT: c_uint = 0x0000_4000;
    const GL_TRIANGLES: c_uint = 0x0004;
    const GL_FLOAT: c_uint = 0x1406;
    const GL_UNSIGNED_BYTE: c_uint = 0x1401;
    const GL_BLEND: c_uint = 0x0BE2;
    const GL_SRC_ALPHA: c_uint = 0x0302;
    const GL_ONE_MINUS_SRC_ALPHA: c_uint = 0x0303;
    const GL_ARRAY_BUFFER: c_uint = 0x8892;
    const GL_DYNAMIC_DRAW: c_uint = 0x88E8;
    const GL_VERTEX_SHADER: c_uint = 0x8B31;
    const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
    const GL_COMPILE_STATUS: c_uint = 0x8B81;
    const GL_LINK_STATUS: c_uint = 0x8B82;
    const GL_TEXTURE_2D: c_uint = 0x0DE1;
    const GL_RGBA: c_uint = 0x1908;
    const GL_LINEAR: c_int = 0x2601;
    const GL_CLAMP_TO_EDGE: c_int = 0x812F;
    const GL_TEXTURE_MIN_FILTER: c_uint = 0x2801;
    const GL_TEXTURE_MAG_FILTER: c_uint = 0x2800;
    const GL_TEXTURE_WRAP_S: c_uint = 0x2802;
    const GL_TEXTURE_WRAP_T: c_uint = 0x2803;
    const GL_TEXTURE0: c_uint = 0x84C0;

    #[link(name = "EGL")]
    extern "C" {
        fn eglGetDisplay(display_id: *mut c_void) -> EGLDisplay;
        fn eglInitialize(dpy: EGLDisplay, major: *mut EGLint, minor: *mut EGLint) -> EGLBoolean;
        fn eglChooseConfig(dpy: EGLDisplay, attribs: *const EGLint, configs: *mut EGLConfig, size: EGLint, num: *mut EGLint) -> EGLBoolean;
        fn eglCreateContext(dpy: EGLDisplay, config: EGLConfig, share: EGLContext, attribs: *const EGLint) -> EGLContext;
        fn eglCreateWindowSurface(dpy: EGLDisplay, config: EGLConfig, win: EGLNativeWindowType, attribs: *const EGLint) -> EGLSurface;
        fn eglMakeCurrent(dpy: EGLDisplay, draw: EGLSurface, read: EGLSurface, ctx: EGLContext) -> EGLBoolean;
        fn eglSwapBuffers(dpy: EGLDisplay, surface: EGLSurface) -> EGLBoolean;
        fn eglSwapInterval(dpy: EGLDisplay, interval: EGLint) -> EGLBoolean;
        fn eglDestroySurface(dpy: EGLDisplay, surface: EGLSurface) -> EGLBoolean;
        fn eglDestroyContext(dpy: EGLDisplay, ctx: EGLContext) -> EGLBoolean;
        fn eglTerminate(dpy: EGLDisplay) -> EGLBoolean;
        fn eglQuerySurface(dpy: EGLDisplay, surface: EGLSurface, attribute: EGLint, value: *mut EGLint) -> EGLBoolean;
    }

    #[link(name = "GLESv3")]
    extern "C" {
        fn glViewport(x: c_int, y: c_int, width: c_int, height: c_int);
        fn glClearColor(r: f32, g: f32, b: f32, a: f32);
        fn glClear(mask: c_uint);
        fn glEnable(cap: c_uint);
        fn glBlendFunc(sfactor: c_uint, dfactor: c_uint);
        fn glCreateShader(shader_type: c_uint) -> c_uint;
        fn glShaderSource(shader: c_uint, count: c_int, string: *const *const c_char, length: *const c_int);
        fn glCompileShader(shader: c_uint);
        fn glGetShaderiv(shader: c_uint, pname: c_uint, params: *mut c_int);
        fn glGetShaderInfoLog(shader: c_uint, max_len: c_int, len: *mut c_int, log: *mut c_char);
        fn glCreateProgram() -> c_uint;
        fn glAttachShader(program: c_uint, shader: c_uint);
        fn glLinkProgram(program: c_uint);
        fn glGetProgramiv(program: c_uint, pname: c_uint, params: *mut c_int);
        fn glDeleteShader(shader: c_uint);
        fn glUseProgram(program: c_uint);
        fn glGetUniformLocation(program: c_uint, name: *const c_char) -> c_int;
        fn glUniform1i(location: c_int, v0: c_int);
        fn glGenVertexArrays(n: c_int, arrays: *mut c_uint);
        fn glBindVertexArray(array: c_uint);
        fn glGenBuffers(n: c_int, buffers: *mut c_uint);
        fn glBindBuffer(target: c_uint, buffer: c_uint);
        fn glBufferData(target: c_uint, size: isize, data: *const c_void, usage: c_uint);
        fn glVertexAttribPointer(index: c_uint, size: c_int, type_: c_uint, normalized: u8, stride: c_int, pointer: *const c_void);
        fn glEnableVertexAttribArray(index: c_uint);
        fn glDrawArrays(mode: c_uint, first: c_int, count: c_int);
        fn glGenTextures(n: c_int, textures: *mut c_uint);
        fn glActiveTexture(texture: c_uint);
        fn glBindTexture(target: c_uint, texture: c_uint);
        fn glTexParameteri(target: c_uint, pname: c_uint, param: c_int);
        fn glTexImage2D(target: c_uint, level: c_int, internal_format: c_int, width: c_int, height: c_int, border: c_int, format: c_uint, type_: c_uint, data: *const c_void);
        fn glDeleteTextures(n: c_int, textures: *const c_uint);
        fn glDeleteProgram(program: c_uint);
        fn glDeleteBuffers(n: c_int, buffers: *const c_uint);
        fn glDeleteVertexArrays(n: c_int, arrays: *const c_uint);
    }

    const COLOR_VERT: &str = r#"#version 300 es
precision mediump float;
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec4 a_col;
out vec4 v_col;
void main() {
    v_col = a_col;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

    const COLOR_FRAG: &str = r#"#version 300 es
precision mediump float;
in vec4 v_col;
out vec4 frag_color;
void main() {
    frag_color = v_col;
}
"#;

    const TEX_VERT: &str = r#"#version 300 es
precision mediump float;
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec4 a_col;
out vec2 v_uv;
out vec4 v_col;
void main() {
    v_uv = a_uv;
    v_col = a_col;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

    const TEX_FRAG: &str = r#"#version 300 es
precision mediump float;
uniform sampler2D u_tex;
in vec2 v_uv;
in vec4 v_col;
out vec4 frag_color;
void main() {
    frag_color = texture(u_tex, v_uv) * v_col;
}
"#;

    pub struct Gles3Context {
        display: EGLDisplay,
        surface: EGLSurface,
        context: EGLContext,
        color_prog: c_uint,
        color_vao: c_uint,
        color_vbo: c_uint,
        tex_prog: c_uint,
        tex_vao: c_uint,
        tex_vbo: c_uint,
        tex_uniform: c_int,
        textures: HashMap<u32, c_uint>,
        pub width: i32,
        pub height: i32,
    }

    impl Gles3Context {
        pub unsafe fn init(native_window: *mut c_void) -> Result<Self, String> {
            let display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
            if display == EGL_NO_DISPLAY {
                return Err("eglGetDisplay failed".into());
            }
            let (mut major, mut minor) = (0, 0);
            if eglInitialize(display, &mut major, &mut minor) == EGL_FALSE {
                return Err("eglInitialize failed".into());
            }

            let attribs = [
                EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
                EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
                EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
                EGL_NONE,
            ];
            let mut config: EGLConfig = ptr::null_mut();
            let mut num_configs = 0;
            if eglChooseConfig(display, attribs.as_ptr(), &mut config, 1, &mut num_configs) == EGL_FALSE || num_configs < 1 {
                return Err("eglChooseConfig failed for OpenGL ES 3.0".into());
            }

            let ctx_attribs = [EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE];
            let context = eglCreateContext(display, config, EGL_NO_CONTEXT, ctx_attribs.as_ptr());
            if context == EGL_NO_CONTEXT {
                return Err("eglCreateContext(GLES 3.0) failed".into());
            }
            let surface = eglCreateWindowSurface(display, config, native_window, ptr::null());
            if surface == EGL_NO_SURFACE {
                eglDestroyContext(display, context);
                return Err("eglCreateWindowSurface failed".into());
            }
            if eglMakeCurrent(display, surface, surface, context) == EGL_FALSE {
                eglDestroySurface(display, surface);
                eglDestroyContext(display, context);
                return Err("eglMakeCurrent failed".into());
            }

            eglSwapInterval(display, 1);

            let (mut width, mut height) = (1280, 720);
            eglQuerySurface(display, surface, EGL_WIDTH, &mut width);
            eglQuerySurface(display, surface, EGL_HEIGHT, &mut height);
            glViewport(0, 0, width, height);
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);

            let color_prog = link_program(COLOR_VERT, COLOR_FRAG)?;
            let mut color_vao = 0;
            let mut color_vbo = 0;
            glGenVertexArrays(1, &mut color_vao);
            glGenBuffers(1, &mut color_vbo);
            glBindVertexArray(color_vao);
            glBindBuffer(GL_ARRAY_BUFFER, color_vbo);
            let stride = std::mem::size_of::<Vertex>() as c_int;
            glVertexAttribPointer(0, 2, GL_FLOAT, 0, stride, ptr::null());
            glEnableVertexAttribArray(0);
            glVertexAttribPointer(1, 4, GL_FLOAT, 0, stride, (2 * std::mem::size_of::<f32>()) as *const c_void);
            glEnableVertexAttribArray(1);

            let tex_prog = link_program(TEX_VERT, TEX_FRAG)?;
            let u_name = CString::new("u_tex").unwrap();
            let tex_uniform = glGetUniformLocation(tex_prog, u_name.as_ptr());
            let mut tex_vao = 0;
            let mut tex_vbo = 0;
            glGenVertexArrays(1, &mut tex_vao);
            glGenBuffers(1, &mut tex_vbo);
            glBindVertexArray(tex_vao);
            glBindBuffer(GL_ARRAY_BUFFER, tex_vbo);
            let t_stride = std::mem::size_of::<TexVertex>() as c_int;
            glVertexAttribPointer(0, 2, GL_FLOAT, 0, t_stride, ptr::null());
            glEnableVertexAttribArray(0);
            glVertexAttribPointer(1, 2, GL_FLOAT, 0, t_stride, (2 * std::mem::size_of::<f32>()) as *const c_void);
            glEnableVertexAttribArray(1);
            glVertexAttribPointer(2, 4, GL_FLOAT, 0, t_stride, (4 * std::mem::size_of::<f32>()) as *const c_void);
            glEnableVertexAttribArray(2);

            Ok(Self {
                display,
                surface,
                context,
                color_prog,
                color_vao,
                color_vbo,
                tex_prog,
                tex_vao,
                tex_vbo,
                tex_uniform,
                textures: HashMap::new(),
                width,
                height,
            })
        }

        pub unsafe fn upload_texture(&mut self, id: u32, w: u32, h: u32, rgba: &[u8]) {
            let mut tex = 0;
            glGenTextures(1, &mut tex);
            glBindTexture(GL_TEXTURE_2D, tex);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as c_int, w as c_int, h as c_int, 0, GL_RGBA, GL_UNSIGNED_BYTE, rgba.as_ptr() as *const c_void);
            if let Some(old) = self.textures.insert(id, tex) {
                glDeleteTextures(1, &old);
            }
        }

        pub unsafe fn render(&mut self, clear: [f32; 4], draws: &[DrawCmd]) {
            let (mut w, mut h) = (self.width, self.height);
            eglQuerySurface(self.display, self.surface, EGL_WIDTH, &mut w);
            eglQuerySurface(self.display, self.surface, EGL_HEIGHT, &mut h);
            if w != self.width || h != self.height {
                self.width = w;
                self.height = h;
                glViewport(0, 0, w, h);
            }

            glClearColor(clear[0], clear[1], clear[2], clear[3]);
            glClear(GL_COLOR_BUFFER_BIT);

            for cmd in draws {
                match cmd {
                    DrawCmd::Tex { tex_id, verts } => {
                        if verts.is_empty() {
                            continue;
                        }
                        if let Some(&gl_tex) = self.textures.get(tex_id) {
                            glUseProgram(self.tex_prog);
                            glActiveTexture(GL_TEXTURE0);
                            glUniform1i(self.tex_uniform, 0);
                            glBindVertexArray(self.tex_vao);
                            glBindBuffer(GL_ARRAY_BUFFER, self.tex_vbo);
                            glBindTexture(GL_TEXTURE_2D, gl_tex);
                            glBufferData(GL_ARRAY_BUFFER, std::mem::size_of_val(verts.as_slice()) as isize, verts.as_ptr() as *const c_void, GL_DYNAMIC_DRAW);
                            glDrawArrays(GL_TRIANGLES, 0, verts.len() as c_int);
                        }
                    }
                    DrawCmd::Color(color_verts) => {
                        if color_verts.is_empty() {
                            continue;
                        }
                        glUseProgram(self.color_prog);
                        glBindVertexArray(self.color_vao);
                        glBindBuffer(GL_ARRAY_BUFFER, self.color_vbo);
                        glBufferData(GL_ARRAY_BUFFER, std::mem::size_of_val(color_verts.as_slice()) as isize, color_verts.as_ptr() as *const c_void, GL_DYNAMIC_DRAW);
                        glDrawArrays(GL_TRIANGLES, 0, color_verts.len() as c_int);
                    }
                }
            }

            eglSwapBuffers(self.display, self.surface);
        }
    }

    impl Drop for Gles3Context {
        fn drop(&mut self) {
            unsafe {
                for &tex in self.textures.values() {
                    glDeleteTextures(1, &tex);
                }
                glDeleteProgram(self.color_prog);
                glDeleteBuffers(1, &self.color_vbo);
                glDeleteVertexArrays(1, &self.color_vao);
                glDeleteProgram(self.tex_prog);
                glDeleteBuffers(1, &self.tex_vbo);
                glDeleteVertexArrays(1, &self.tex_vao);
                eglMakeCurrent(self.display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
                eglDestroySurface(self.display, self.surface);
                eglDestroyContext(self.display, self.context);
                eglTerminate(self.display);
            }
        }
    }

    unsafe fn link_program(vert: &str, frag: &str) -> Result<c_uint, String> {
        let vs = compile_shader(GL_VERTEX_SHADER, vert)?;
        let fs = compile_shader(GL_FRAGMENT_SHADER, frag)?;
        let prog = glCreateProgram();
        glAttachShader(prog, vs);
        glAttachShader(prog, fs);
        glLinkProgram(prog);
        let mut linked = 0;
        glGetProgramiv(prog, GL_LINK_STATUS, &mut linked);
        glDeleteShader(vs);
        glDeleteShader(fs);
        if linked == 0 {
            return Err("GLES 3.0 shader link failed".into());
        }
        Ok(prog)
    }

    unsafe fn compile_shader(shader_type: c_uint, src: &str) -> Result<c_uint, String> {
        let s = glCreateShader(shader_type);
        let cstr = CString::new(src).map_err(|_| "Shader source contained NUL".to_string())?;
        let ptr = cstr.as_ptr();
        glShaderSource(s, 1, &ptr, ptr::null());
        glCompileShader(s);
        let mut status = 0;
        glGetShaderiv(s, GL_COMPILE_STATUS, &mut status);
        if status == 0 {
            let mut log_buf = vec![0u8; 512];
            let mut len = 0;
            glGetShaderInfoLog(s, 512, &mut len, log_buf.as_mut_ptr() as *mut c_char);
            let msg = String::from_utf8_lossy(&log_buf[..len.max(0) as usize]).to_string();
            glDeleteShader(s);
            return Err(format!("Shader compile error: {msg}"));
        }
        Ok(s)
    }
}

#[cfg(target_os = "android")]
pub use imp::Gles3Context;

#[cfg(not(target_os = "android"))]
pub struct Gles3Context {
    pub width: i32,
    pub height: i32,
}

#[cfg(not(target_os = "android"))]
impl Gles3Context {
    pub fn init(_native_window: *mut std::ffi::c_void) -> Result<Self, String> {
        Ok(Self { width: 1280, height: 720 })
    }
    pub fn upload_texture(&mut self, _id: u32, _w: u32, _h: u32, _rgba: &[u8]) {}
    pub fn render(&mut self, _clear: [f32; 4], _draws: &[DrawCmd]) {}
}
