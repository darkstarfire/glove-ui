//! The tiles of the scrolling layers painted by the GPU of the app (PLANO, Fase 27.5).
//!
//! A tile painted in GPU mode is a list of commands (`glove_paint::gpu::GCmd`): solid
//! rectangles and letters (from an atlas of letter bitmaps) are drawn by OpenGL ES 2, and
//! the rest (painted on the CPU) goes as small pictures. Each tile surface gets an EGL
//! window. EGL, GLES and wayland-egl are loaded when the app starts (no build dependency):
//! without them, or with `GLOVE_NO_GPU_PAINT=1`, the tiles stay painted on the CPU.

use glove_paint::gpu::{GCmd, GlyphKey};
use libloading::Library;
use std::collections::HashMap;
use std::ffi::{c_char, c_void};

type EglDisplay = *mut c_void;
type EglConfig = *mut c_void;
type EglContext = *mut c_void;
type EglSurface = *mut c_void;

const EGL_NONE: i32 = 0x3038;
const EGL_RED_SIZE: i32 = 0x3024;
const EGL_GREEN_SIZE: i32 = 0x3023;
const EGL_BLUE_SIZE: i32 = 0x3022;
const EGL_ALPHA_SIZE: i32 = 0x3021;
const EGL_SURFACE_TYPE: i32 = 0x3033;
const EGL_WINDOW_BIT: i32 = 0x0004;
const EGL_RENDERABLE_TYPE: i32 = 0x3040;
const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
const EGL_OPENGL_ES_API: u32 = 0x30A0;
const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
const EGL_PLATFORM_WAYLAND_KHR: u32 = 0x31D8;

const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_BLEND: u32 = 0x0BE2;
const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_ZERO: u32 = 0;
const GL_SRC_ALPHA: u32 = 0x0302;
const EGL_BUFFER_AGE_EXT: i32 = 0x313D;
const GL_ONE: u32 = 1;
const GL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
const GL_TRIANGLES: u32 = 4;
const GL_FLOAT: u32 = 0x1406;
const GL_ARRAY_BUFFER: u32 = 0x8892;
const GL_ELEMENT_ARRAY_BUFFER: u32 = 0x8893;
const GL_STATIC_DRAW: u32 = 0x88E4;
const GL_UNSIGNED_SHORT: u32 = 0x1403;
const GL_MAX_TEXTURE_SIZE: u32 = 0x0D33;
const GL_STREAM_DRAW: u32 = 0x88E0;
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE0: u32 = 0x84C0;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_NEAREST: i32 = 0x2600;
const GL_TEXTURE_WRAP_S: u32 = 0x2802;
const GL_TEXTURE_WRAP_T: u32 = 0x2803;
const GL_CLAMP_TO_EDGE: i32 = 0x812F;
const GL_ALPHA: u32 = 0x1906;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_UNPACK_ALIGNMENT: u32 = 0x0CF5;
const GL_VERTEX_SHADER: u32 = 0x8B31;
const GL_FRAGMENT_SHADER: u32 = 0x8B30;
const GL_COMPILE_STATUS: u32 = 0x8B81;
const GL_LINK_STATUS: u32 = 0x8B82;

macro_rules! api {
    ($name:ident { $($f:ident : fn($($a:ty),*) $(-> $r:ty)?;)* }) => {
        #[allow(non_snake_case)]
        struct $name { $($f: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl $name {
            /// # Safety
            /// The library has to be the one with these functions.
            unsafe fn load(lib: &Library, extra: impl Fn(&str) -> *const c_void) -> Option<Self> {
                Some(Self { $($f: {
                    let name = concat!(stringify!($f), "\0");
                    let p = unsafe { lib.get::<*const c_void>(name.as_bytes()).map(|s| *s).unwrap_or(std::ptr::null()) };
                    let p = if p.is_null() { extra(stringify!($f)) } else { p };
                    if p.is_null() { return None; }
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(p) }
                },)* })
            }
        }
    };
}

api!(Egl {
    eglGetProcAddress: fn(*const c_char) -> *const c_void;
    eglGetDisplay: fn(*mut c_void) -> EglDisplay;
    eglInitialize: fn(EglDisplay, *mut i32, *mut i32) -> u32;
    eglBindAPI: fn(u32) -> u32;
    eglChooseConfig: fn(EglDisplay, *const i32, *mut EglConfig, i32, *mut i32) -> u32;
    eglCreateContext: fn(EglDisplay, EglConfig, EglContext, *const i32) -> EglContext;
    eglCreateWindowSurface: fn(EglDisplay, EglConfig, *mut c_void, *const isize) -> EglSurface;
    eglDestroySurface: fn(EglDisplay, EglSurface) -> u32;
    eglMakeCurrent: fn(EglDisplay, EglSurface, EglSurface, EglContext) -> u32;
    eglSwapBuffers: fn(EglDisplay, EglSurface) -> u32;
    eglSwapInterval: fn(EglDisplay, i32) -> u32;
    eglCreatePbufferSurface: fn(EglDisplay, EglConfig, *const i32) -> EglSurface;
    eglQuerySurface: fn(EglDisplay, EglSurface, i32, *mut i32) -> u32;
});

api!(Gles {
    glViewport: fn(i32, i32, i32, i32);
    glClearColor: fn(f32, f32, f32, f32);
    glClear: fn(u32);
    glEnable: fn(u32);
    glBlendFunc: fn(u32, u32);
    glDisable: fn(u32);
    glScissor: fn(i32, i32, i32, i32);
    glCreateShader: fn(u32) -> u32;
    glShaderSource: fn(u32, i32, *const *const c_char, *const i32);
    glCompileShader: fn(u32);
    glGetShaderiv: fn(u32, u32, *mut i32);
    glCreateProgram: fn() -> u32;
    glAttachShader: fn(u32, u32);
    glBindAttribLocation: fn(u32, u32, *const c_char);
    glLinkProgram: fn(u32);
    glGetProgramiv: fn(u32, u32, *mut i32);
    glUseProgram: fn(u32);
    glGetUniformLocation: fn(u32, *const c_char) -> i32;
    glUniform1i: fn(i32, i32);
    glUniform2f: fn(i32, f32, f32);
    glGenTextures: fn(i32, *mut u32);
    glBindTexture: fn(u32, u32);
    glTexParameteri: fn(u32, u32, i32);
    glTexImage2D: fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    glTexSubImage2D: fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    glPixelStorei: fn(u32, i32);
    glActiveTexture: fn(u32);
    glGenBuffers: fn(i32, *mut u32);
    glBindBuffer: fn(u32, u32);
    glBufferData: fn(u32, isize, *const c_void, u32);
    glEnableVertexAttribArray: fn(u32);
    glVertexAttribPointer: fn(u32, i32, u32, u8, i32, *const c_void);
    glDrawElements: fn(u32, i32, u32, *const c_void);
    glGetIntegerv: fn(u32, *mut i32);
    glFinish: fn();
    glGetString: fn(u32) -> *const c_char;
    glReadPixels: fn(i32, i32, i32, i32, u32, u32, *mut c_void);
});

api!(WlEgl {
    wl_egl_window_create: fn(*mut c_void, i32, i32) -> *mut c_void;
    wl_egl_window_destroy: fn(*mut c_void);
    wl_egl_window_resize: fn(*mut c_void, i32, i32, i32, i32);
});

// One program for everything: letters and rectangles take the coverage of the atlas (one
// byte per pixel) times their color; pictures (mode 1) take their own pixels. The
// coordinates of the textures go in pixels and are divided here.
const VS: &str = "attribute vec2 a_pos; attribute vec2 a_uv; attribute vec4 a_color; attribute float a_mode;
uniform vec2 u_size; uniform vec2 u_atlas; uniform vec2 u_isize;
varying highp vec2 v_uv; varying vec4 v_color; varying float v_mode;
void main() { v_mode = a_mode; v_color = a_color;
  v_uv = a_mode > 0.5 ? a_uv / u_isize : a_uv / u_atlas;
  gl_Position = vec4(a_pos.x / u_size.x * 2.0 - 1.0, 1.0 - a_pos.y / u_size.y * 2.0, 0.0, 1.0); }\0";
const FS: &str = "#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 v_uv; varying vec4 v_color; varying float v_mode;
uniform sampler2D u_tex; uniform sampler2D u_img;
void main() { gl_FragColor = v_mode > 0.5 ? texture2D(u_img, v_uv) : v_color * texture2D(u_tex, v_uv).a; }\0";

/// One corner of a quad: position and texture (pixels), color (premultiplied) and mode.
#[repr(C)]
#[derive(Clone, Copy)]
struct Vert {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    color: [u8; 4],
    mode: [u8; 4],
}

/// Quads per draw call (indices are 16 bits).
const QUADS: usize = 16384;

/// Size of the atlas of letters (one byte per pixel).
const ATLAS: i32 = 1024;

/// The atlas of letters: shelves filled left to right; full, it starts over.
struct Atlas {
    tex: u32,
    slots: HashMap<GlyphKey, (i32, i32), glove_paint::gpu::FxBuild>,
    x: i32,
    y: i32,
    row_h: i32,
}

/// The EGL window of one tile surface.
pub struct EglTile {
    win: *mut c_void,
    surf: EglSurface,
    size: (i32, i32),
}

pub struct Gpu {
    _libs: (Library, Library, Library),
    egl: Egl,
    gl: Gles,
    wl: WlEgl,
    dpy: EglDisplay,
    cfg: EglConfig,
    ctx: EglContext,
    /// Program, its uniforms (size, size of the picture page) and the buffers (vertices,
    /// indices), made with the first tile.
    prog: Option<(u32, i32, i32, u32, u32)>,
    atlas: Option<Atlas>,
    image_tex: u32,
    max_tex: i32,
    verts: Vec<Vert>,
    /// The pictures of the tile being painted, side by side in one texture (shelves).
    page: Vec<u8>,
    page_w: i32,
    page_h: i32,
    shelf: (i32, i32, i32),
    /// Could not paint (no program, or the GPU is emulated): every window paints on the CPU.
    broken: bool,
    /// `eglSwapBuffersWithDamage` (only the areas that changed go to the compositor).
    swap_damage: Option<unsafe extern "C" fn(EglDisplay, EglSurface, *const i32, i32) -> u32>,
}

thread_local! {
    static GPU: std::cell::RefCell<Option<Option<Gpu>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with the GPU of this app (opened the first time; `None` when there is none).
pub(crate) fn with<R>(display: *mut c_void, f: impl FnOnce(Option<&mut Gpu>) -> R) -> R {
    GPU.with(|g| {
        let mut g = g.borrow_mut();
        if g.is_none() {
            let opened = if std::env::var_os("GLOVE_NO_GPU_PAINT").is_some() || display.is_null() { None } else { unsafe { Gpu::open(display) } };
            if opened.is_none() {
                eprintln!("glove-ui: tiles painted on the CPU (no EGL/GLES)");
            }
            *g = Some(opened);
        }
        f(g.as_mut().unwrap().as_mut().filter(|g| !g.broken))
    })
}

/// Lets go of the EGL window of a tile (even when the GPU stopped being used).
pub(crate) fn drop_tile(t: EglTile) {
    GPU.with(|g| {
        if let Some(Some(g)) = g.borrow_mut().as_mut() {
            g.drop_tile(t);
        }
    })
}

/// Is there a GPU to paint with (without opening it)?
pub(crate) fn available(display: *mut c_void) -> bool {
    with(display, |g| g.is_some())
}

impl Gpu {
    unsafe fn open(display: *mut c_void) -> Option<Self> {
        unsafe { Self::open_on(EGL_PLATFORM_WAYLAND_KHR, display, EGL_WINDOW_BIT) }
    }

    unsafe fn open_on(platform: u32, display: *mut c_void, surface_bit: i32) -> Option<Self> {
        unsafe {
            let le = Library::new("libEGL.so.1").ok()?;
            let lg = Library::new("libGLESv2.so.2").ok()?;
            let lw = Library::new("libwayland-egl.so.1").ok()?;
            let egl = Egl::load(&le, |_| std::ptr::null())?;
            let gpa = egl.eglGetProcAddress;
            let gl = Gles::load(&lg, |n| {
                let c = std::ffi::CString::new(n).unwrap();
                gpa(c.as_ptr())
            })?;
            let wl = WlEgl::load(&lw, |_| std::ptr::null())?;
            // The Wayland platform by name when EGL knows it (EGL 1.5), else the default.
            let dpy = {
                type GetPlatform = unsafe extern "C" fn(u32, *mut c_void, *const isize) -> EglDisplay;
                let p = gpa(c"eglGetPlatformDisplay".as_ptr());
                let p = if p.is_null() { gpa(c"eglGetPlatformDisplayEXT".as_ptr()) } else { p };
                if p.is_null() {
                    (egl.eglGetDisplay)(display)
                } else {
                    let f: GetPlatform = std::mem::transmute(p);
                    f(platform, display, std::ptr::null())
                }
            };
            if dpy.is_null() || (egl.eglInitialize)(dpy, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                return None;
            }
            if (egl.eglBindAPI)(EGL_OPENGL_ES_API) == 0 {
                return None;
            }
            let attrs = [EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8, EGL_SURFACE_TYPE, surface_bit, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_NONE];
            let mut cfg: EglConfig = std::ptr::null_mut();
            let mut n = 0;
            if (egl.eglChooseConfig)(dpy, attrs.as_ptr(), &mut cfg, 1, &mut n) == 0 || n < 1 {
                return None;
            }
            let swap_damage = [c"eglSwapBuffersWithDamageKHR", c"eglSwapBuffersWithDamageEXT"].iter().map(|n| gpa(n.as_ptr())).find(|p| !p.is_null()).map(|p| std::mem::transmute::<*const c_void, unsafe extern "C" fn(EglDisplay, EglSurface, *const i32, i32) -> u32>(p));
            let cattrs = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
            let ctx = (egl.eglCreateContext)(dpy, cfg, std::ptr::null_mut(), cattrs.as_ptr());
            if ctx.is_null() {
                return None;
            }
            Some(Self { _libs: (le, lg, lw), egl, gl, wl, dpy, cfg, ctx, prog: None, atlas: None, image_tex: 0, max_tex: 2048, verts: Vec::new(), page: Vec::new(), page_w: 0, page_h: 0, shelf: (0, 0, 0), broken: false, swap_damage })
        }
    }

    /// The EGL window of a tile surface (`surface`: the `wl_surface` pointer).
    pub(crate) fn new_tile(&mut self, surface: *mut c_void, w: i32, h: i32) -> Option<EglTile> {
        unsafe {
            let win = (self.wl.wl_egl_window_create)(surface, w.max(1), h.max(1));
            if win.is_null() {
                return None;
            }
            let surf = (self.egl.eglCreateWindowSurface)(self.dpy, self.cfg, win, std::ptr::null());
            if surf.is_null() {
                (self.wl.wl_egl_window_destroy)(win);
                return None;
            }
            // Never wait for the compositor: the window commits the tiles with it.
            if (self.egl.eglMakeCurrent)(self.dpy, surf, surf, self.ctx) != 0 {
                (self.egl.eglSwapInterval)(self.dpy, 0);
            }
            Some(EglTile { win, surf, size: (w, h) })
        }
    }

    pub(crate) fn drop_tile(&mut self, t: EglTile) {
        unsafe {
            (self.egl.eglMakeCurrent)(self.dpy, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            (self.egl.eglDestroySurface)(self.dpy, t.surf);
            (self.wl.wl_egl_window_destroy)(t.win);
        }
    }

    unsafe fn setup(&mut self) -> bool {
        if self.prog.is_some() {
            return true;
        }
        unsafe {
            let gl = &self.gl;
            let shader = |kind: u32, src: &str| {
                let s = (gl.glCreateShader)(kind);
                let p = src.as_ptr() as *const c_char;
                (gl.glShaderSource)(s, 1, &p, std::ptr::null());
                (gl.glCompileShader)(s);
                let mut ok = 0;
                (gl.glGetShaderiv)(s, GL_COMPILE_STATUS, &mut ok);
                (ok != 0).then_some(s)
            };
            let (Some(vs), Some(fs)) = (shader(GL_VERTEX_SHADER, VS), shader(GL_FRAGMENT_SHADER, FS)) else { return false };
            let prog = (gl.glCreateProgram)();
            (gl.glAttachShader)(prog, vs);
            (gl.glAttachShader)(prog, fs);
            (gl.glBindAttribLocation)(prog, 0, c"a_pos".as_ptr());
            (gl.glBindAttribLocation)(prog, 1, c"a_uv".as_ptr());
            (gl.glBindAttribLocation)(prog, 2, c"a_color".as_ptr());
            (gl.glBindAttribLocation)(prog, 3, c"a_mode".as_ptr());
            (gl.glLinkProgram)(prog);
            let mut ok = 0;
            (gl.glGetProgramiv)(prog, GL_LINK_STATUS, &mut ok);
            if ok == 0 {
                return false;
            }
            // A GPU emulated on the CPU (llvmpipe, in a virtual machine or without a driver)
            // costs more than painting on the CPU: then the tiles go back to the CPU.
            // GLOVE_GPU_PAINT_SOFTWARE=1 keeps it (to test the path without a GPU).
            let name = (gl.glGetString)(0x1F01);
            let name = if name.is_null() { String::new() } else { std::ffi::CStr::from_ptr(name).to_string_lossy().to_lowercase() };
            if ["llvmpipe", "softpipe", "swiftshader", "software"].iter().any(|s| name.contains(s)) && std::env::var_os("GLOVE_GPU_PAINT_SOFTWARE").is_none() {
                eprintln!("glove-ui: the GPU is emulated ({name}); tiles painted on the CPU");
                return false;
            }
            let u_size = (gl.glGetUniformLocation)(prog, c"u_size".as_ptr());
            let u_isize = (gl.glGetUniformLocation)(prog, c"u_isize".as_ptr());
            (gl.glUseProgram)(prog);
            (gl.glUniform1i)((gl.glGetUniformLocation)(prog, c"u_tex".as_ptr()), 0);
            (gl.glUniform1i)((gl.glGetUniformLocation)(prog, c"u_img".as_ptr()), 1);
            (gl.glUniform2f)((gl.glGetUniformLocation)(prog, c"u_atlas".as_ptr()), ATLAS as f32, ATLAS as f32);
            let mut bufs = [0u32; 2];
            (gl.glGenBuffers)(2, bufs.as_mut_ptr());
            // The indices of every quad (two triangles over four corners), once.
            let idx: Vec<u16> = (0..QUADS as u16).flat_map(|q| {
                let b = q * 4;
                [b, b + 1, b + 2, b + 1, b + 3, b + 2]
            }).collect();
            (gl.glBindBuffer)(GL_ELEMENT_ARRAY_BUFFER, bufs[1]);
            (gl.glBufferData)(GL_ELEMENT_ARRAY_BUFFER, (idx.len() * 2) as isize, idx.as_ptr() as *const c_void, GL_STATIC_DRAW);
            let mut tex = [0u32; 2];
            (gl.glGenTextures)(2, tex.as_mut_ptr());
            (gl.glPixelStorei)(GL_UNPACK_ALIGNMENT, 1);
            for (i, t) in tex.into_iter().enumerate() {
                (gl.glActiveTexture)(GL_TEXTURE0 + i as u32);
                (gl.glBindTexture)(GL_TEXTURE_2D, t);
                (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
                (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
                (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
                (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            }
            (gl.glActiveTexture)(GL_TEXTURE0);
            let mut max = 0;
            (gl.glGetIntegerv)(GL_MAX_TEXTURE_SIZE, &mut max);
            self.max_tex = max.max(2048);
            self.image_tex = tex[1];
            self.prog = Some((prog, u_size, u_isize, bufs[0], bufs[1]));
            self.atlas = Some(Atlas { tex: tex[0], slots: HashMap::default(), x: 0, y: 0, row_h: 0 });
            self.reset_atlas();
            true
        }
    }

    /// Clears the atlas; its first pixels are full (the rectangles use them).
    fn reset_atlas(&mut self) {
        let Some(a) = &mut self.atlas else { return };
        unsafe {
            let gl = &self.gl;
            (gl.glActiveTexture)(GL_TEXTURE0);
            (gl.glBindTexture)(GL_TEXTURE_2D, a.tex);
            let mut zero = vec![0u8; (ATLAS * ATLAS) as usize];
            zero[..4].fill(255);
            zero[ATLAS as usize..ATLAS as usize + 4].fill(255);
            (gl.glTexImage2D)(GL_TEXTURE_2D, 0, GL_ALPHA as i32, ATLAS, ATLAS, 0, GL_ALPHA, GL_UNSIGNED_BYTE, zero.as_ptr() as *const c_void);
        }
        a.slots.clear();
        a.x = 4;
        a.y = 0;
        a.row_h = 4;
    }

    /// Where a letter is in the atlas (put in now if it is not); `None` = the atlas is full.
    fn glyph_slot(&mut self, key: GlyphKey, bits: &glove_paint::gpu::GlyphBits) -> Option<(i32, i32)> {
        let a = self.atlas.as_mut()?;
        if let Some(p) = a.slots.get(&key) {
            return Some(*p);
        }
        let (w, h) = (bits.w as i32, bits.h as i32);
        if w + 1 > ATLAS || h + 1 > ATLAS {
            return None;
        }
        if a.x + w + 1 > ATLAS {
            a.x = 0;
            a.y += a.row_h;
            a.row_h = 0;
        }
        if a.y + h + 1 > ATLAS {
            return None;
        }
        let p = (a.x, a.y);
        a.x += w + 1;
        a.row_h = a.row_h.max(h + 1);
        a.slots.insert(key, p);
        unsafe {
            (self.gl.glBindTexture)(GL_TEXTURE_2D, a.tex);
            (self.gl.glTexSubImage2D)(GL_TEXTURE_2D, 0, p.0, p.1, w, h, GL_ALPHA, GL_UNSIGNED_BYTE, bits.cov.as_ptr() as *const c_void);
        }
        Some(p)
    }

    fn quad(v: &mut Vec<Vert>, r: [f32; 4], uv: [f32; 4], c: [f32; 4], mode: u8) {
        let [x0, y0, x1, y1] = r;
        let [u0, v0, u1, v1] = uv;
        let color = c.map(|k| (k * 255.0 + 0.5).clamp(0.0, 255.0) as u8);
        let mode = [mode, 0, 0, 0];
        for (x, y, u, v_) in [(x0, y0, u0, v0), (x1, y0, u1, v0), (x0, y1, u0, v1), (x1, y1, u1, v1)] {
            v.push(Vert { x, y, u, v: v_, color, mode });
        }
    }

    /// Where a picture goes in the page of pictures (`None`: the page is full).
    fn page_slot(&mut self, w: i32, h: i32) -> Option<(i32, i32)> {
        let (x, y, row) = self.shelf;
        let (x, y, row) = if x + w > self.page_w { (0, y + row, 0) } else { (x, y, row) };
        if w > self.page_w || y + h > self.max_tex.min(4096) {
            return None;
        }
        self.shelf = (x + w, y, row.max(h));
        self.page_h = self.page_h.max(y + h);
        Some((x, y))
    }

    /// Draws what is queued (letters, rectangles and pictures, in order), in one call.
    unsafe fn flush(&mut self) {
        if self.verts.is_empty() {
            return;
        }
        let Some((_, _, u_isize, vbo, _)) = self.prog else { return };
        unsafe {
            let gl = &self.gl;
            if self.page_h > 0 {
                (gl.glActiveTexture)(GL_TEXTURE0 + 1);
                (gl.glBindTexture)(GL_TEXTURE_2D, self.image_tex);
                let n = (self.page_w * self.page_h * 4) as usize;
                (gl.glTexImage2D)(GL_TEXTURE_2D, 0, GL_RGBA as i32, self.page_w, self.page_h, 0, GL_RGBA, GL_UNSIGNED_BYTE, self.page[..n].as_ptr() as *const c_void);
                (gl.glActiveTexture)(GL_TEXTURE0);
                (gl.glUniform2f)(u_isize, self.page_w as f32, self.page_h as f32);
            }
            (gl.glBindBuffer)(GL_ARRAY_BUFFER, vbo);
            for chunk in self.verts.chunks(QUADS * 4) {
                (gl.glBufferData)(GL_ARRAY_BUFFER, std::mem::size_of_val(chunk) as isize, chunk.as_ptr() as *const c_void, GL_STREAM_DRAW);
                for (i, n, ty, norm, off) in [(0u32, 2, GL_FLOAT, 0u8, 0usize), (1, 2, GL_FLOAT, 0, 8), (2, 4, GL_UNSIGNED_BYTE, 1, 16), (3, 1, GL_UNSIGNED_BYTE, 0, 20)] {
                    (gl.glEnableVertexAttribArray)(i);
                    (gl.glVertexAttribPointer)(i, n, ty, norm, std::mem::size_of::<Vert>() as i32, off as *const c_void);
                }
                (gl.glDrawElements)(GL_TRIANGLES, (chunk.len() / 4 * 6) as i32, GL_UNSIGNED_SHORT, std::ptr::null());
            }
        }
        self.verts.clear();
        self.page_h = 0;
        self.shelf = (0, 0, 0);
    }

    /// Paints a tile (`w`×`h` pixels) from its list and sends it (the surface commits;
    /// with synchronized subsurfaces it shows when the window commits). `false`: failed.
    pub(crate) fn paint(&mut self, t: &mut EglTile, w: i32, h: i32, cmds: &[GCmd]) -> bool {
        unsafe {
            if t.size != (w, h) {
                (self.wl.wl_egl_window_resize)(t.win, w, h, 0, 0);
                t.size = (w, h);
            }
            self.paint_on(t.surf, w, h, cmds, true, None)
        }
    }

    /// The window: how many frames old the buffer it paints next is (0 = unknown, paint all).
    /// The EGL window follows the size first.
    pub(crate) fn window_age(&mut self, t: &mut EglTile, w: i32, h: i32) -> Option<i32> {
        unsafe {
            if t.size != (w, h) {
                (self.wl.wl_egl_window_resize)(t.win, w, h, 0, 0);
                t.size = (w, h);
            }
            if (self.egl.eglMakeCurrent)(self.dpy, t.surf, t.surf, self.ctx) == 0 {
                return None;
            }
            let mut age = 0;
            if (self.egl.eglQuerySurface)(self.dpy, t.surf, EGL_BUFFER_AGE_EXT, &mut age) == 0 {
                age = 0;
            }
            Some(age)
        }
    }

    /// Paints the areas of the window that changed (`damage`, pixels; the list covers them
    /// all) over what the buffer had, and sends them.
    pub(crate) fn paint_window(&mut self, t: &mut EglTile, w: i32, h: i32, cmds: &[GCmd], damage: &[[i32; 4]]) -> bool {
        unsafe { self.paint_on(t.surf, w, h, cmds, false, Some(damage)) }
    }

    unsafe fn paint_on(&mut self, surf: EglSurface, w: i32, h: i32, cmds: &[GCmd], clear: bool, damage: Option<&[[i32; 4]]>) -> bool {
        unsafe {
            if (self.egl.eglMakeCurrent)(self.dpy, surf, surf, self.ctx) == 0 {
                return false;
            }
            if !self.setup() {
                self.broken = true;
                return false;
            }
            let Some((prog, u_size, _, _, ibo)) = self.prog else { return false };
            let gl = &self.gl;
            (gl.glUseProgram)(prog);
            (gl.glBindBuffer)(GL_ELEMENT_ARRAY_BUFFER, ibo);
            (gl.glViewport)(0, 0, w, h);
            (gl.glUniform2f)(u_size, w as f32, h as f32);
            (gl.glEnable)(GL_BLEND);
            (gl.glBlendFunc)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
            (gl.glClearColor)(0.0, 0.0, 0.0, 0.0);
            if clear {
                (gl.glClear)(GL_COLOR_BUFFER_BIT);
            }
            // The page of pictures: as wide as the widest one (at least 1024).
            let widest = cmds.iter().map(|c| match c { GCmd::Image { w, .. } | GCmd::Mask { w, .. } => *w as i32, _ => 0 }).max().unwrap_or(0);
            self.page_w = widest.max(1024).min(self.max_tex);
            self.page_h = 0;
            self.shelf = (0, 0, 0);
            // The full pixels of the atlas, for the rectangles.
            let solid = [1.0, 1.0, 1.0, 1.0];
            for c in cmds {
                match c {
                    GCmd::Rect { r, color } => Self::quad(&mut self.verts, r.map(|v| v as f32), solid, *color, 0),
                    GCmd::Glyph { x, y, key, bits, clip, color } => {
                        let slot = match self.glyph_slot(*key, bits) {
                            Some(s) => s,
                            None => {
                                // Full: what is queued is drawn, and the atlas starts over.
                                self.flush();
                                self.reset_atlas();
                                match self.glyph_slot(*key, bits) {
                                    Some(s) => s,
                                    None => continue,
                                }
                            }
                        };
                        let (gw, gh) = (bits.w as i32, bits.h as i32);
                        let x0 = (*x).max(clip[0]);
                        let y0 = (*y).max(clip[1]);
                        let x1 = (x + gw).min(clip[2]);
                        let y1 = (y + gh).min(clip[3]);
                        if x0 >= x1 || y0 >= y1 {
                            continue;
                        }
                        let (u0, v0) = (slot.0 + x0 - x, slot.1 + y0 - y);
                        let (u1, v1) = (slot.0 + x1 - x, slot.1 + y1 - y);
                        Self::quad(&mut self.verts, [x0 as f32, y0 as f32, x1 as f32, y1 as f32], [u0 as f32, v0 as f32, u1 as f32, v1 as f32], *color, 0);
                    }
                    GCmd::Clear { r } => {
                        self.flush();
                        let gl = &self.gl;
                        (gl.glEnable)(GL_SCISSOR_TEST);
                        (gl.glScissor)(r[0], h - r[3], r[2] - r[0], r[3] - r[1]);
                        (gl.glClear)(GL_COLOR_BUFFER_BIT);
                        (gl.glDisable)(GL_SCISSOR_TEST);
                    }
                    GCmd::Mask { x, y, w: mw, h: mh, cov } => {
                        // What is there times the coverage: drawn on its own, with dst·src_alpha.
                        self.flush();
                        let (mw, mh) = (*mw as i32, *mh as i32);
                        let Some(slot) = self.page_slot(mw, mh) else { continue };
                        let need = (self.page_w * self.page_h * 4) as usize;
                        if self.page.len() < need {
                            self.page.resize(need, 0);
                        }
                        for row in 0..mh as usize {
                            for col in 0..mw as usize {
                                let d = ((slot.1 as usize + row) * self.page_w as usize + slot.0 as usize + col) * 4;
                                self.page[d..d + 4].fill(cov[row * mw as usize + col]);
                            }
                        }
                        let r = [*x as f32, *y as f32, (x + mw) as f32, (y + mh) as f32];
                        let uv = [slot.0 as f32, slot.1 as f32, (slot.0 + mw) as f32, (slot.1 + mh) as f32];
                        Self::quad(&mut self.verts, r, uv, [1.0; 4], 1);
                        (self.gl.glBlendFunc)(GL_ZERO, GL_SRC_ALPHA);
                        self.flush();
                        (self.gl.glBlendFunc)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
                    }
                    GCmd::Image { x, y, w: iw, h: ih, data } => {
                        let (iw, ih) = ((*iw as i32).min(self.max_tex), *ih as i32);
                        let slot = match self.page_slot(iw, ih) {
                            Some(s) => s,
                            None => {
                                self.flush();
                                match self.page_slot(iw, ih) {
                                    Some(s) => s,
                                    None => continue,
                                }
                            }
                        };
                        let need = (self.page_w * self.page_h * 4) as usize;
                        if self.page.len() < need {
                            self.page.resize(need, 0);
                        }
                        let (pw, src_w) = (self.page_w as usize, *iw_src(c) as usize);
                        for row in 0..ih as usize {
                            let s0 = row * src_w * 4;
                            let d0 = ((slot.1 as usize + row) * pw + slot.0 as usize) * 4;
                            self.page[d0..d0 + iw as usize * 4].copy_from_slice(&data[s0..s0 + iw as usize * 4]);
                        }
                        let r = [*x as f32, *y as f32, (x + iw) as f32, (y + ih) as f32];
                        let uv = [slot.0 as f32, slot.1 as f32, (slot.0 + iw) as f32, (slot.1 + ih) as f32];
                        Self::quad(&mut self.verts, r, uv, [1.0; 4], 1);
                    }
                }
            }
            self.flush();
            match (damage, self.swap_damage) {
                (Some(d), Some(swap)) if !d.is_empty() => {
                    // EGL counts the rows from the bottom.
                    let rects: Vec<i32> = d.iter().flat_map(|r| [r[0], h - r[3], r[2] - r[0], r[3] - r[1]]).collect();
                    swap(self.dpy, surf, rects.as_ptr(), d.len() as i32) != 0
                }
                _ => (self.egl.eglSwapBuffers)(self.dpy, surf) != 0,
            }
        }
    }
}

/// The real width of a picture command (rows of its data).
fn iw_src(c: &GCmd) -> &u32 {
    match c {
        GCmd::Image { w, .. } => w,
        _ => &0,
    }
}

/// Measures painting a list on the real GPU, off screen (no window, nothing shown): the
/// time the CPU spends sending it and the time until the GPU finished. For the audit
/// (`examples/gpu_bench.rs`).
#[doc(hidden)]
pub fn bench(w: i32, h: i32, cmds: &[GCmd], rounds: u32) -> Option<(std::time::Duration, std::time::Duration, i32)> {
    const EGL_PLATFORM_SURFACELESS_MESA: u32 = 0x31DD;
    const EGL_PBUFFER_BIT: i32 = 0x0001;
    const EGL_WIDTH: i32 = 0x3057;
    const EGL_HEIGHT: i32 = 0x3056;
    unsafe {
        let mut g = Gpu::open_on(EGL_PLATFORM_SURFACELESS_MESA, std::ptr::null_mut(), EGL_PBUFFER_BIT)?;
        let attrs = [EGL_WIDTH, w, EGL_HEIGHT, h, EGL_NONE];
        let surf = (g.egl.eglCreatePbufferSurface)(g.dpy, g.cfg, attrs.as_ptr());
        if surf.is_null() {
            return None;
        }
        g.paint_on(surf, w, h, cmds, true, None);
        (g.gl.glFinish)();
        let (mut send, mut total) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        for _ in 0..rounds {
            let t = std::time::Instant::now();
            g.paint_on(surf, w, h, cmds, true, None);
            send += t.elapsed();
            (g.gl.glFinish)();
            total += t.elapsed();
        }
        // What the GPU drew against the same list played on the CPU (the rows of GL go
        // bottom up).
        let mut px = vec![0u8; (w * h * 4) as usize];
        (g.gl.glReadPixels)(0, 0, w, h, GL_RGBA, GL_UNSIGNED_BYTE, px.as_mut_ptr() as *mut c_void);
        let mut cpu = glove_paint::Pixmap::new(w as u32, h as u32)?;
        glove_paint::gpu::replay(cmds, &mut cpu);
        let stride = (w * 4) as usize;
        let mut worst = 0;
        for y in 0..h as usize {
            let a = &px[(h as usize - 1 - y) * stride..][..stride];
            let b = &cpu.data()[y * stride..][..stride];
            worst = a.iter().zip(b).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0).max(worst);
        }
        Some((send / rounds, total / rounds, worst))
    }
}

/// The name of the GPU (off screen), for the audit.
#[doc(hidden)]
pub fn renderer() -> String {
    unsafe {
        let Some(mut g) = Gpu::open_on(0x31DD, std::ptr::null_mut(), 0x0001) else { return String::new() };
        let attrs = [0x3057, 16, 0x3056, 16, EGL_NONE];
        let surf = (g.egl.eglCreatePbufferSurface)(g.dpy, g.cfg, attrs.as_ptr());
        if surf.is_null() || (g.egl.eglMakeCurrent)(g.dpy, surf, surf, g.ctx) == 0 {
            return String::new();
        }
        let _ = g.setup();
        let p = (g.gl.glGetString)(0x1F01);
        if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
    }
}
