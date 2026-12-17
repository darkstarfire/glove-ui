//! Drawing recorded for the GPU (PLANO, Fase 27.5): a canvas in GPU mode does not paint
//! solid rectangles and letters, it lists them (the GPU of the app draws them from a glyph
//! atlas). Everything else (paths, gradients, images) is still painted on the CPU, into the
//! canvas, and goes in the list as a picture of the part it touched, in the same order:
//! the result is the same as painting everything on the CPU.

use std::rc::Rc;

/// The coverage of one letter (0 = nothing, 255 = full), as `Fonts` rasterized it.
pub struct GlyphBits {
    pub left: i32,
    pub top: i32,
    pub w: usize,
    pub h: usize,
    pub cov: Vec<u8>,
}

/// What identifies a letter bitmap in the atlas: the fonts, the character, the size in
/// pixels and bold.
pub type GlyphKey = (u64, char, u32, bool);

/// One drawing command, in pixels of the whole canvas.
/// The pixels of a picture the GPU keeps (by id): shared, never copied for the list.
#[derive(Clone)]
pub enum Pic {
    Vec(Rc<Vec<u8>>),
    Pixmap(Rc<tiny_skia::Pixmap>),
}

impl std::ops::Deref for Pic {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Pic::Vec(v) => v,
            Pic::Pixmap(p) => p.data(),
        }
    }
}

/// A new id for a picture kept by the GPU (`GCmd::Cached`/`Sprite`): unique in the process.
pub fn new_picture_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    0x7069_6300_0000_0000 | NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// How a shape is filled: a premultiplied color, or a gradient (pixels: two points for a
/// linear one, center and radius for a radial one) with its stops (unpremultiplied colors,
/// mixed as tiny-skia mixes them).
#[derive(Clone, Debug)]
pub enum GFill {
    Solid([f32; 4]),
    Linear([f32; 4], Vec<(f32, [f32; 4])>),
    Radial([f32; 4], Vec<(f32, [f32; 4])>),
}

/// A rounded rectangle or an oval the GPU draws by its distance (`Canvas::gpu_shape`).
/// The path and the paint go along: played on the CPU, it is painted as before.
#[derive(Clone)]
pub struct ShapeCmd {
    /// x0, y0, x1, y1 in pixels.
    pub rect: [f32; 4],
    /// The corners (top-left, top-right, bottom-right, bottom-left), pixels.
    pub radii: [f32; 4],
    pub oval: bool,
    /// The width of the outline in pixels; 0: filled.
    pub stroke: f32,
    pub fill: GFill,
    pub clip: [i32; 4],
    pub path: tiny_skia::Path,
    pub paint: tiny_skia::Paint<'static>,
    pub scale: f32,
    /// A free shape given as quads (four corners each, pixels: top-left, top-right,
    /// bottom-left, bottom-right) that the GPU fills whole with `fill` (no smoothed edge);
    /// `rect` is then only its bounds. The CPU paints `path`.
    pub mesh: Option<Rc<Vec<[f32; 8]>>>,
    /// Only what falls inside this other shape shows (`Canvas::fill_clipped`: a gradient
    /// inside a rounded box, a ring inside a field): the GPU multiplies the two coverages.
    pub within: Option<Rc<Within>>,
    /// A shadow (`Canvas::shadow_gpu`), in pixels: the color times `(1 - d / blur)³` at the
    /// distance `d` outside the shape (whole inside it). 0: a plain shape.
    pub blur: f32,
    /// A free shape (any path, `Canvas::fill` and `stroke` of what is not a rounded box or
    /// an oval): its edges as line segments, which the GPU walks for each pixel (`rect` is
    /// then its bounds). The CPU paints `path`.
    pub segs: Option<Rc<Segs>>,
}

/// The edges of a free shape for the GPU: each point two texels' worth of RGBA (x and y in
/// 1/16 pixel, 16 bits each, from the corner of `ShapeCmd::rect`), two points a segment.
pub struct Segs {
    /// RGBA bytes: x high, x low, y high, y low — one texel a point.
    pub texels: Vec<u8>,
    pub n: usize,
    pub even_odd: bool,
    /// Made from an outline: the CPU strokes `ShapeCmd::path` with it (as it would have),
    /// the GPU fills the outline's shape.
    pub cpu_stroke: Option<tiny_skia::Stroke>,
}

/// Most segments of a free shape the GPU fills (more: painted once on the CPU and kept).
pub const MAX_SEGS: usize = 1024;
/// The biggest free shape (pixels across): the points are kept in 16 bits of 1/16 pixel.
pub const MAX_SEG_SPAN: f32 = 4000.0;

impl Segs {
    /// The segments (x0, y0, x1, y1 in pixels from `origin`). `None`: too many, or a point
    /// out of reach.
    pub fn new(segs: &[[f32; 4]], origin: [f32; 2], even_odd: bool) -> Option<Self> {
        if segs.is_empty() || segs.len() > MAX_SEGS {
            return None;
        }
        let mut texels = Vec::with_capacity(segs.len() * 8);
        let q = |v: f32| -> Option<u16> {
            let f = (v * 16.0).round();
            (0.0..=65535.0).contains(&f).then_some(f as u16)
        };
        for s in segs {
            for (x, y) in [(s[0], s[1]), (s[2], s[3])] {
                let (x, y) = (q(x - origin[0])?, q(y - origin[1])?);
                texels.extend_from_slice(&[(x >> 8) as u8, x as u8, (y >> 8) as u8, y as u8]);
            }
        }
        Some(Self { texels, n: segs.len(), even_odd, cpu_stroke: None })
    }
}

/// The shape a `ShapeCmd` is cut to: a rounded rectangle or an oval, by its distance.
#[derive(Clone)]
pub struct Within {
    /// x0, y0, x1, y1 in pixels.
    pub rect: [f32; 4],
    /// The corners (top-left, top-right, bottom-right, bottom-left), pixels.
    pub radii: [f32; 4],
    pub oval: bool,
    /// Its path in points (played on the CPU: the mask).
    pub path: tiny_skia::Path,
}

#[derive(Clone)]
pub enum GCmd {
    /// A rectangle of one color (premultiplied RGBA, 0 to 1), already cropped.
    Rect { r: [i32; 4], color: [f32; 4] },
    /// A letter with its top-left corner at (x, y), cropped to `clip`.
    Glyph { x: i32, y: i32, key: GlyphKey, bits: Rc<GlyphBits>, clip: [i32; 4], color: [f32; 4] },
    /// A picture (premultiplied RGBA, `w`×`h`) painted on the CPU, at (x, y).
    Image { x: i32, y: i32, w: u32, h: u32, data: Vec<u8> },
    /// A picture that does not change (a menu shadow), kept by the GPU by `id`: sent once.
    /// At (x, y), cropped to `clip`.
    Cached { x: i32, y: i32, w: u32, h: u32, id: u64, data: Pic, clip: [i32; 4] },
    /// A picture that does not change, kept by the GPU by `id` (sent once) and drawn scaled
    /// to `dst` (pixels, not rounded) with smoothing: what moves in an animation (the items
    /// of a view changing in Files) is moved by the GPU, not painted again on the CPU and
    /// sent as a new picture every frame. Cropped to `clip`, times `alpha` (a fading picture).
    Sprite { dst: [f32; 4], w: u32, h: u32, id: u64, data: Pic, clip: [i32; 4], alpha: f32 },
    /// A rounded rectangle or an oval, filled or outlined (see `ShapeCmd`).
    Shape(Box<ShapeCmd>),
    /// Makes a rectangle transparent (what is under the window shows there).
    Clear { r: [i32; 4] },
    /// Multiplies what is there by `cov` (0 to 255, one byte per pixel, `w`×`h` at (x, y)):
    /// the rounded corners of a window.
    Mask { x: i32, y: i32, w: u32, h: u32, cov: Vec<u8> },
}

/// The recording of a canvas in GPU mode.
#[derive(Default)]
pub struct GpuRec {
    pub cmds: Vec<GCmd>,
    /// The part of the canvas painted on the CPU since the last command (to cut out as a
    /// picture before the next GPU command).
    pub seg: Option<[i32; 4]>,
}

impl GpuRec {
    pub fn touch(&mut self, b: [i32; 4]) {
        if b[0] >= b[2] || b[1] >= b[3] {
            return;
        }
        self.seg = Some(match self.seg {
            Some(s) => [s[0].min(b[0]), s[1].min(b[1]), s[2].max(b[2]), s[3].max(b[3])],
            None => b,
        });
    }
}

/// A fast hasher for small keys (letters in caches): the default one is made to resist
/// attacks and costs more than the lookup itself here.
#[derive(Default, Clone, Copy)]
pub struct FxHasher(u64);

impl FxHasher {
    #[inline]
    fn add(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl std::hash::Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for c in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            self.add(u64::from_le_bytes(b));
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(i as u64);
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(i as u64);
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

pub type FxBuild = std::hash::BuildHasherDefault<FxHasher>;

/// Premultiplied color, 0 to 1.
pub fn premul_f(c: tiny_skia::Color) -> [f32; 4] {
    let a = c.alpha();
    [c.red() * a, c.green() * a, c.blue() * a, a]
}

/// Plays a list on the CPU (over what `pm` has): the reference of what the GPU draws, and
/// the way back when there is no GPU.
/// A shape played on the CPU: its path painted as `Canvas::fill`/`stroke` would, cut to its
/// clip.
fn paint_shape(pm: &mut tiny_skia::Pixmap, sh: &ShapeCmd) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let [x0, y0, x1, y1] = [sh.clip[0].max(0), sh.clip[1].max(0), sh.clip[2].min(pw), sh.clip[3].min(ph)];
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    if sh.blur > 0.0 {
        // A shadow: as `Canvas::shadow` paints it, pixel by pixel.
        let GFill::Solid(c) = sh.fill else { return };
        let r = sh.radii[0];
        let data = pm.data_mut();
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let qx = (sh.rect[0] + r - px).max(px - (sh.rect[2] - r)).max(0.0);
                let qy = (sh.rect[1] + r - py).max(py - (sh.rect[3] - r)).max(0.0);
                let d = (qx * qx + qy * qy).sqrt() - r;
                let k = (1.0 - (d / sh.blur).clamp(0.0, 1.0)).powi(3);
                let a = c[3] * k;
                if a <= 0.002 {
                    continue;
                }
                let i = ((y * pw + x) * 4) as usize;
                let inv = 1.0 - a;
                for j in 0..3 {
                    data[i + j] = (c[j] * k * 255.0 + data[i + j] as f32 * inv) as u8;
                }
                data[i + 3] = (a * 255.0 + data[i + 3] as f32 * inv) as u8;
            }
        }
        return;
    }
    let mask = if [x0, y0, x1, y1] == [0, 0, pw, ph] {
        None
    } else {
        let mut m = tiny_skia::Mask::new(pm.width(), pm.height());
        if let (Some(m), Some(r)) = (m.as_mut(), tiny_skia::Rect::from_ltrb(x0 as f32, y0 as f32, x1 as f32, y1 as f32)) {
            m.fill_path(&tiny_skia::PathBuilder::from_rect(r), tiny_skia::FillRule::Winding, false, tiny_skia::Transform::identity());
        }
        m
    };
    let t = tiny_skia::Transform::from_scale(sh.scale, sh.scale);
    let mask = match &sh.within {
        Some(w) => {
            let mut m = mask.or_else(|| {
                let mut m = tiny_skia::Mask::new(pm.width(), pm.height())?;
                m.data_mut().fill(255);
                Some(m)
            });
            if let Some(m) = m.as_mut() {
                m.intersect_path(&w.path, tiny_skia::FillRule::Winding, true, t);
            }
            m
        }
        None => mask,
    };
    if let Some(s) = sh.segs.as_ref().and_then(|s| s.cpu_stroke.as_ref()) {
        pm.stroke_path(&sh.path, &sh.paint, s, t, mask.as_ref());
    } else if sh.stroke > 0.0 {
        let s = tiny_skia::Stroke { width: sh.stroke / sh.scale, ..Default::default() };
        pm.stroke_path(&sh.path, &sh.paint, &s, t, mask.as_ref());
    } else {
        let rule = if sh.segs.as_ref().is_some_and(|s| s.even_odd) { tiny_skia::FillRule::EvenOdd } else { tiny_skia::FillRule::Winding };
        pm.fill_path(&sh.path, &sh.paint, rule, t, mask.as_ref());
    }
}

/// A command listed on a canvas of its own, moved by (`dx`, `dy`) pixels and cropped to
/// `clip` (pixels of the canvas it goes into): what a scratch canvas painted (`Ui::clipped`)
/// goes into the window's list as it is, for the GPU. `Clear` goes away: a scratch canvas
/// made clear shows what is under it, as when it was copied over on the CPU. `None`: nothing
/// shows.
/// A list that only shows right on a canvas of its own: a `Mask` (it multiplies what is
/// under it, which in another canvas is that canvas's drawing too) or a `Clear` after
/// something was drawn (it would wipe what is under it). Such a list cannot go into
/// another as it is (`moved`).
pub fn needs_own_canvas(cmds: &[GCmd]) -> bool {
    let mut drawn = false;
    for c in cmds {
        match c {
            GCmd::Mask { .. } => return true,
            GCmd::Clear { .. } if drawn => return true,
            GCmd::Clear { .. } => {}
            _ => drawn = true,
        }
    }
    false
}

pub fn moved(cmd: GCmd, dx: i32, dy: i32, clip: [i32; 4]) -> Option<GCmd> {
    let meet = |a: [i32; 4], b: [i32; 4]| [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    let shift = |r: [i32; 4]| [r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy];
    let empty = |r: [i32; 4]| r[0] >= r[2] || r[1] >= r[3];
    match cmd {
        GCmd::Rect { r, color } => {
            let r = meet(shift(r), clip);
            (!empty(r)).then_some(GCmd::Rect { r, color })
        }
        GCmd::Glyph { x, y, key, bits, clip: c, color } => {
            let c = meet(shift(c), clip);
            (!empty(c)).then_some(GCmd::Glyph { x: x + dx, y: y + dy, key, bits, clip: c, color })
        }
        GCmd::Image { x, y, w, h, data } => {
            let (x, y) = (x + dx, y + dy);
            let r = meet([x, y, x + w as i32, y + h as i32], clip);
            if empty(r) {
                return None;
            }
            if r == [x, y, x + w as i32, y + h as i32] {
                return Some(GCmd::Image { x, y, w, h, data });
            }
            // Only the part inside.
            let (cw, ch) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
            let mut out = Vec::with_capacity(cw * ch * 4);
            for row in 0..ch {
                let at = ((r[1] - y) as usize + row) * w as usize * 4 + (r[0] - x) as usize * 4;
                out.extend_from_slice(&data[at..at + cw * 4]);
            }
            Some(GCmd::Image { x: r[0], y: r[1], w: cw as u32, h: ch as u32, data: out })
        }
        GCmd::Cached { x, y, w, h, id, data, clip: c } => {
            let c = meet(shift(c), clip);
            (!empty(c)).then_some(GCmd::Cached { x: x + dx, y: y + dy, w, h, id, data, clip: c })
        }
        GCmd::Sprite { dst, w, h, id, data, clip: c, alpha } => {
            let c = meet(shift(c), clip);
            let (fx, fy) = (dx as f32, dy as f32);
            (!empty(c)).then_some(GCmd::Sprite { dst: [dst[0] + fx, dst[1] + fy, dst[2] + fx, dst[3] + fy], w, h, id, data, clip: c, alpha })
        }
        GCmd::Shape(mut sh) => {
            let c = meet(shift(sh.clip), clip);
            if empty(c) {
                return None;
            }
            let (fx, fy) = (dx as f32, dy as f32);
            sh.clip = c;
            sh.rect = [sh.rect[0] + fx, sh.rect[1] + fy, sh.rect[2] + fx, sh.rect[3] + fy];
            // The path is in points (painted times the scale).
            sh.path = sh.path.clone().transform(tiny_skia::Transform::from_translate(fx / sh.scale, fy / sh.scale))?;
            if let Some(w) = &sh.within {
                let k = sh.scale;
                let path = w.path.clone().transform(tiny_skia::Transform::from_translate(fx / k, fy / k))?;
                sh.within = Some(Rc::new(Within { rect: [w.rect[0] + fx, w.rect[1] + fy, w.rect[2] + fx, w.rect[3] + fy], radii: w.radii, oval: w.oval, path }));
            }
            if let Some(m) = &sh.mesh {
                let quads: Vec<[f32; 8]> = m.iter().map(|q| [q[0] + fx, q[1] + fy, q[2] + fx, q[3] + fy, q[4] + fx, q[5] + fy, q[6] + fx, q[7] + fy]).collect();
                sh.mesh = Some(Rc::new(quads));
            }
            Some(GCmd::Shape(sh))
        }
        GCmd::Clear { .. } => None,
        GCmd::Mask { x, y, w, h, cov } => Some(GCmd::Mask { x: x + dx, y: y + dy, w, h, cov }),
    }
}

pub fn replay(cmds: &[GCmd], pm: &mut tiny_skia::Pixmap) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let over = |data: &mut [u8], i: usize, c: [f32; 4], k: f32| {
        let a = c[3] * k;
        let inv = 1.0 - a;
        for j in 0..3 {
            data[i + j] = (c[j] * k * 255.0 + data[i + j] as f32 * inv) as u8;
        }
        data[i + 3] = (a * 255.0 + data[i + 3] as f32 * inv) as u8;
    };
    for c in cmds {
        if let GCmd::Shape(sh) = c {
            paint_shape(pm, sh);
            continue;
        }
        let data = pm.data_mut();
        match c {
            GCmd::Shape(_) => {}
            GCmd::Rect { r, color } => {
                for y in r[1].max(0)..r[3].min(ph) {
                    for x in r[0].max(0)..r[2].min(pw) {
                        over(data, ((y * pw + x) * 4) as usize, *color, 1.0);
                    }
                }
            }
            GCmd::Glyph { x, y, bits, clip, color, .. } => {
                let [cx0, cy0, cx1, cy1] = [clip[0].max(0), clip[1].max(0), clip[2].min(pw), clip[3].min(ph)];
                for row in 0..bits.h as i32 {
                    let yy = y + row;
                    if yy < cy0 || yy >= cy1 {
                        continue;
                    }
                    for col in 0..bits.w as i32 {
                        let xx = x + col;
                        if xx < cx0 || xx >= cx1 {
                            continue;
                        }
                        let cov = bits.cov[row as usize * bits.w + col as usize];
                        if cov != 0 {
                            over(data, ((yy * pw + xx) * 4) as usize, *color, cov as f32 / 255.0);
                        }
                    }
                }
            }
            GCmd::Cached { x, y, w, h, data: img, clip, .. } => {
                let [cx0, cy0, cx1, cy1] = [clip[0].max(0), clip[1].max(0), clip[2].min(pw), clip[3].min(ph)];
                for row in 0..*h as i32 {
                    let yy = y + row;
                    if yy < cy0 || yy >= cy1 {
                        continue;
                    }
                    for col in 0..*w as i32 {
                        let xx = x + col;
                        if xx < cx0 || xx >= cx1 {
                            continue;
                        }
                        let s = ((row * *w as i32 + col) * 4) as usize;
                        let a = img[s + 3] as u32;
                        if a == 0 {
                            continue;
                        }
                        let i = ((yy * pw + xx) * 4) as usize;
                        let inv = 255 - a;
                        for j in 0..4 {
                            data[i + j] = (img[s + j] as u32 + (data[i + j] as u32 * inv + 127) / 255).min(255) as u8;
                        }
                    }
                }
            }
            GCmd::Sprite { dst, w, h, data: img, clip, alpha, .. } => {
                // On the CPU (a recording played back): smoothed, as the GPU samples it.
                let [cx0, cy0, cx1, cy1] = [clip[0].max(0), clip[1].max(0), clip[2].min(pw), clip[3].min(ph)];
                let (dw, dh) = (dst[2] - dst[0], dst[3] - dst[1]);
                if dw <= 0.0 || dh <= 0.0 || img.len() < (*w * *h * 4) as usize || cx0 >= cx1 || cy0 >= cy1 {
                    continue;
                }
                let Some(src) = tiny_skia::PixmapRef::from_bytes(&img[..(*w * *h * 4) as usize], *w, *h) else { continue };
                let Some(mut mask) = tiny_skia::Mask::new(pw as u32, ph as u32) else { continue };
                if let Some(r) = tiny_skia::Rect::from_ltrb(cx0 as f32, cy0 as f32, cx1 as f32, cy1 as f32) {
                    mask.fill_path(&tiny_skia::PathBuilder::from_rect(r), tiny_skia::FillRule::Winding, false, tiny_skia::Transform::identity());
                }
                let paint = tiny_skia::PixmapPaint { opacity: alpha.clamp(0.0, 1.0), quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
                let t = tiny_skia::Transform::from_scale(dw / *w as f32, dh / *h as f32).post_translate(dst[0], dst[1]);
                if let Some(mut dstpm) = tiny_skia::PixmapMut::from_bytes(data, pw as u32, ph as u32) {
                    dstpm.draw_pixmap(0, 0, src, &paint, t, Some(&mask));
                }
            }
            GCmd::Clear { r } => {
                for y in r[1].max(0)..r[3].min(ph) {
                    let a = ((y * pw + r[0].max(0)) * 4) as usize;
                    let b = ((y * pw + r[2].min(pw)) * 4) as usize;
                    if b > a {
                        data[a..b].fill(0);
                    }
                }
            }
            GCmd::Mask { x, y, w, h, cov } => {
                for row in 0..*h as i32 {
                    for col in 0..*w as i32 {
                        let (xx, yy) = (x + col, y + row);
                        if xx < 0 || yy < 0 || xx >= pw || yy >= ph {
                            continue;
                        }
                        let k = cov[(row * *w as i32 + col) as usize] as f32 / 255.0;
                        let i = ((yy * pw + xx) * 4) as usize;
                        for j in 0..4 {
                            data[i + j] = (data[i + j] as f32 * k) as u8;
                        }
                    }
                }
            }
            GCmd::Image { x, y, w, h, data: img } => {
                for row in 0..*h as i32 {
                    let yy = y + row;
                    if yy < 0 || yy >= ph {
                        continue;
                    }
                    for col in 0..*w as i32 {
                        let xx = x + col;
                        if xx < 0 || xx >= pw {
                            continue;
                        }
                        let s = ((row * *w as i32 + col) * 4) as usize;
                        let a = img[s + 3] as u32;
                        if a == 0 {
                            continue;
                        }
                        let i = ((yy * pw + xx) * 4) as usize;
                        let inv = 255 - a;
                        for j in 0..4 {
                            data[i + j] = (img[s + j] as u32 + (data[i + j] as u32 * inv + 127) / 255).min(255) as u8;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_scratch_command_moves_and_stays_inside() {
        use super::{moved, GCmd};
        let clip = [10, 10, 60, 60];
        match moved(GCmd::Rect { r: [0, 0, 100, 20], color: [1.0; 4] }, 5, 5, clip) {
            Some(GCmd::Rect { r, .. }) => assert_eq!(r, [10, 10, 60, 25]),
            _ => panic!("a rectangle in view stays"),
        }
        assert!(moved(GCmd::Rect { r: [0, 0, 4, 4], color: [1.0; 4] }, 0, 0, clip).is_none());
        // A scratch canvas made clear shows what is under it: no hole in the window.
        assert!(moved(GCmd::Clear { r: [0, 0, 100, 100] }, 0, 0, clip).is_none());
        // A picture half outside: only its part inside, the right pixels.
        let data: Vec<u8> = (0..20 * 20).flat_map(|i| [(i % 20) as u8, (i / 20) as u8, 0, 255]).collect();
        match moved(GCmd::Image { x: 0, y: 0, w: 20, h: 20, data }, 50, 50, clip) {
            Some(GCmd::Image { x, y, w, h, data }) => {
                assert_eq!((x, y, w, h), (50, 50, 10, 10));
                assert_eq!(&data[..4], &[0, 0, 0, 255]);
                assert_eq!(&data[(9 * 10 + 9) * 4..][..2], &[9, 9]);
            }
            _ => panic!("the part of the picture inside stays"),
        }
    }

    use super::*;
    use crate::draw::{rgba, rrect, solid, Canvas};

    fn scene(c: &mut Canvas, f: &crate::Fonts) {
        c.clear(rgba(250, 250, 250, 255));
        c.pinstripes(0.0, 0.0, 200.0, 9.0, rgba(236, 236, 236, 255), rgba(230, 230, 230, 255));
        c.fill_cell(0.0, 10.0, 200.0, 18.0, rgba(237, 243, 254, 255));
        c.fill_rect(0.0, 82.0, 200.0, 8.0, &crate::draw::vgrad(82.0, 90.0, &[(0.0, rgba(232, 232, 232, 255)), (1.0, rgba(190, 190, 200, 255))]));
        c.fill(rrect(4.0, 30.0, 120.0, 18.0, 5.0), &solid(rgba(56, 117, 215, 255)));
        f.draw(c, "Arquivo de teste — çãõ", 8.0, 44.0, 12.0, false, rgba(255, 255, 255, 255));
        c.hline(0.0, 50.0, 200.0, rgba(0, 0, 0, 40));
        c.set_clip(Some([0, 0, 60, 200]));
        f.draw(c, "Cortado na coluna", 8.0, 66.0, 12.0, true, rgba(0, 0, 0, 255));
        c.set_clip(None);
        c.fill_rect(3.3, 70.2, 50.0, 8.0, &solid(rgba(200, 30, 30, 180)));
        c.fill_rect(120.4, 52.0, 70.7, 30.3, &solid(rgba(255, 255, 255, 255)));
        c.fill_rect(130.25, 60.6, 0.5, 9.0, &solid(rgba(0, 90, 200, 255)));
        f.draw(c, "Por cima", 8.0, 78.0, 11.0, false, rgba(0, 0, 0, 220));
        let mut frozen = Canvas::new(30.0, 12.0, c.scale).unwrap();
        frozen.fill(rrect(1.0, 1.0, 28.0, 10.0, 4.0), &solid(rgba(10, 120, 60, 160)));
        frozen.freeze();
        c.draw_canvas(&frozen, 160.0, 60.0);
        c.clear_rect(150.0, 5.0, 30.0, 20.0);
        c.clip_top_corners(6.0);
        c.clip_bottom_corners(6.0);
    }

    /// Gradients worked out row by row look like the ones tiny-skia paints pixel by pixel.
    #[test]
    fn gradient_rows_match_tiny_skia() {
        use crate::draw::{linear, vgrad};
        for scale in [1.0f32, 1.25, 2.0] {
            let (w, h) = (100.0, 60.0);
            let mut fast = Canvas::new(w, h, scale).unwrap();
            let paints = [
                vgrad(2.0, 50.0, &[(0.0, rgba(232, 232, 232, 255)), (0.5, rgba(150, 180, 220, 255)), (1.0, rgba(200, 200, 200, 255))]),
                linear(10.0, 0.0, 90.0, 0.0, &[(0.0, rgba(255, 0, 0, 120)), (1.0, rgba(0, 0, 255, 200))]),
            ];
            for p in &paints {
                fast.fill_rect(0.0, 0.0, w, h, p);
            }
            // tiny-skia itself, without the shortcut.
            let mut slow = tiny_skia::Pixmap::new(fast.px_width(), fast.px_height()).unwrap();
            for p in &paints {
                slow.fill_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, w, h).unwrap(), p, tiny_skia::Transform::from_scale(scale, scale), None);
            }
            let worst = fast.data().iter().zip(slow.data()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
            assert!(worst <= 2, "scale {scale}: differs by {worst}");
        }
    }

    /// The pieces of the compositor recorded for the GPU give the same pixels as painted.
    #[test]
    fn chrome_pieces_match_cpu() {
        use crate::chrome::{menu, menu_with_pointer, quick_search, set_chrome_gpu, MenuItem};
        let Some(f) = crate::Fonts::load_system() else { return };
        for variant in ["", "modern"] {
            let theme = crate::Theme::new(crate::Variant::from_config(variant));
            let items: Vec<MenuItem> = ["Novo", "Abrir…", "Fechar", "Salvar"].iter().map(|s| MenuItem::item(*s)).collect();
            for scale in [1.0f32, 1.25] {
                let st = crate::chrome::TitleBarState { active: true, hover: false, pressed: None, zoom_enabled: true, edited: true, pill: true };
                let titles = vec!["Arquivo".to_string(), "Editar".to_string()];
                let pieces: [&dyn Fn() -> Option<Canvas>; 5] = [
                    &|| crate::chrome::titlebar(&f, &theme, 300.0, "Documento", &st, None, scale),
                    &|| crate::chrome::menubar(&f, &theme, 400.0, &titles, &[], "", Some(1), None, false, scale).map(|m| m.0),
                    &|| menu(&f, &theme, &items, Some(1), scale),
                    &|| menu_with_pointer(&f, &theme, &items, Some(2), 40.0, scale),
                    &|| quick_search(&f, &theme, &crate::chrome::QsPanel { query: "glo", title: "", caret: true, rows: &[], selected: None, searching: false, listed: true, empty: "", footer: &[], grid: None }, scale),
                ];
                for (k, piece) in pieces.iter().enumerate() {
                    set_chrome_gpu(false);
                    let cpu = piece().unwrap();
                    set_chrome_gpu(true);
                    let mut g = piece().unwrap();
                    set_chrome_gpu(false);
                    assert!(g.gpu_on(), "piece {k} in GPU mode");
                    let cmds = g.take_gpu();
                    let mut out = tiny_skia::Pixmap::new(cpu.px_width(), cpu.px_height()).unwrap();
                    replay(&cmds, &mut out);
                    let worst = cpu.data().iter().zip(out.data()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                    // Up to 4: a smoothed edge painted on its own and then composed rounds twice.
                    if worst > 4 {
                        let w = cpu.px_width() as usize;
                        for (i, (a, b)) in cpu.data().chunks(4).zip(out.data().chunks(4)).enumerate().filter(|(_, (a, b))| a.iter().zip(b.iter()).any(|(x, y)| (*x as i32 - *y as i32).abs() > 4)).take(8) {
                            eprintln!("px ({}, {}) cpu {:?} gpu {:?}", i % w, i / w, a, b);
                        }
                    }
                    assert!(worst <= 4, "{variant} piece {k} scale {scale}: differs by {worst}");
                }
            }
        }
    }

    /// The pieces of the compositor recorded for the GPU (Force Quit with its title inside,
    /// the Dock, Exposé, the switchers, the volume notice, the dashboard widgets), played
    /// back, give the same pixels as painted on the CPU, in light and dark themes.
    #[test]
    fn compositor_pieces_match_cpu() {
        use crate::chrome::*;
        let Some(f) = crate::Fonts::load_system() else { return };
        for variant in ["light", "modern-dark"] {
            let theme = crate::Theme::new(crate::Variant::from_config(variant));
            for scale in [1.0f32, 1.25] {
                let pieces: Vec<(&str, Box<dyn Fn() -> Option<Canvas>>)> = vec![
                    ("force_quit", Box::new(|| force_quit_panel(&f, &theme, &[], None, None, None, false, scale))),
                    ("dock_label", Box::new(|| dock_label(&f, "Arquivos", scale))),
                    ("dock_indicator", Box::new(|| dock_indicator(DockSide::Bottom, scale))),
                    ("expose_label", Box::new(|| expose_label(&f, "Editor de Texto", scale))),
                    ("osd", Box::new(|| osd(OsdKind::Volume, 0.6, false, 1.0, scale))),
                    ("ending_spinner", Box::new(|| ending_spinner(&theme, 0.3, scale))),
                    ("widget_bar", Box::new(|| crate::widgets::widget_bar(&f, 600.0, scale))),
                    ("close_button", Box::new(|| crate::widgets::close_button(scale))),
                    ("dock_icon", Box::new(|| dock_icon(&f, crate::icons::Icon::Files, None, 48.0, scale).map(|d| d.0))),
                    ("dock_icon_calc", Box::new(|| dock_icon(&f, crate::icons::Icon::Calculator, None, 64.0, scale).map(|d| d.0))),
                    ("clock_face", Box::new(|| crate::widgets::clock_face(&f, "Sao Paulo", scale))),
                    ("clock_glass", Box::new(|| crate::widgets::clock_glass(scale))),
                    ("clock_hand", Box::new(|| crate::widgets::clock_hand(2, scale).map(|h| h.0))),
                    ("lock_modern", Box::new(|| crate::screens::lock_modern(&f, "ana", "Ana", None, 3, Some("Senha incorreta"), false, true, 0.0, scale))),
                    ("lock_clock", Box::new(|| crate::screens::lock_clock(&f, "10:42", "quinta-feira, 11 de dezembro", scale))),
                    ("startup_modern", Box::new(|| crate::screens::startup_modern(&f, "ana", "Ana", None, 0.4, scale))),
                    ("cursor", Box::new(|| crate::cursors::draw(crate::cursors::Shape::Arrow, scale))),
                    ("saver_aurora", Box::new(|| saver_piece("aurora", &f, scale))),
                    ("saver_bubbles", Box::new(|| saver_piece("bubbles", &f, scale))),
                    ("saver_stars", Box::new(|| saver_piece("stars", &f, scale))),
                    ("saver_waves", Box::new(|| saver_piece("waves", &f, scale))),
                ];
                for (name, make) in &pieces {
                    set_chrome_gpu(false);
                    let cpu = make().unwrap();
                    set_chrome_gpu(true);
                    let mut g = make().unwrap();
                    set_chrome_gpu(false);
                    assert!(g.gpu_on(), "{name} is recorded");
                    let cmds = g.take_gpu();
                    let mut out = tiny_skia::Pixmap::new(cpu.px_width(), cpu.px_height()).unwrap();
                    replay(&cmds, &mut out);
                    let worst = cpu.data().iter().zip(out.data()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                    if worst > 4 {
                        let w = cpu.px_width() as usize;
                        for (i, (a, b)) in cpu.data().chunks(4).zip(out.data().chunks(4)).enumerate().filter(|(_, (a, b))| a.iter().zip(b.iter()).any(|(x, y)| (*x as i32 - *y as i32).abs() > 4)).take(6) {
                            eprintln!("{name} px ({}, {}) of {}x{} cpu {:?} gpu {:?}", i % w, i / w, w, cpu.px_height(), a, b);
                        }
                    }
                    assert!(worst <= 4, "{variant} {name} scale {scale}: differs by {worst}");
                }
            }
        }
    }

    /// A frame of a screen saver (as the compositor draws it: half the pixels).
    fn saver_piece(kind: &str, f: &crate::Fonts, scale: f32) -> Option<Canvas> {
        let (w, h) = (320.0, 200.0);
        let mut c = crate::chrome::gpu_canvas(w, h, scale * 0.5)?;
        crate::saver::draw(&mut c, f, kind, w, h, 7.5, ("10:42", "quinta-feira"));
        Some(c)
    }

    /// The screen savers go to the GPU as shapes, meshes and letters: nothing painted on the CPU.
    #[test]
    fn savers_are_shapes() {
        let Some(f) = crate::Fonts::load_system() else { return };
        for kind in ["aurora", "stars", "bubbles", "waves", "clock"] {
            crate::chrome::set_chrome_gpu(true);
            let mut c = saver_piece(kind, &f, 1.0).unwrap();
            crate::chrome::set_chrome_gpu(false);
            let cmds = c.take_gpu();
            let images: usize = cmds.iter().filter_map(|c| match c { GCmd::Image { w, h, .. } => Some((*w * *h) as usize), _ => None }).sum();
            eprintln!("{kind}: {} commands, {images} pixels painted on the CPU", cmds.len());
            assert!(cmds.iter().any(|c| matches!(c, GCmd::Shape(_) | GCmd::Rect { .. } | GCmd::Glyph { .. })), "{kind}");
            assert_eq!(images, 0, "{kind}: nothing painted on the CPU");
        }
    }

    /// The GPU list, played back, gives the same pixels as painting on the CPU.
    #[test]
    fn gpu_list_matches_cpu() {
        let Some(f) = crate::Fonts::load_system() else { return };
        for scale in [1.0, 1.25, 2.0] {
            let mut cpu = Canvas::new(200.0, 90.0, scale).unwrap();
            scene(&mut cpu, &f);
            let mut g = Canvas::new(200.0, 90.0, scale).unwrap();
            g.start_gpu();
            scene(&mut g, &f);
            let cmds = g.take_gpu();
            assert!(cmds.iter().any(|c| matches!(c, GCmd::Glyph { .. })));
            // Shapes go as shapes now (the GPU draws them); the rest as pictures.
            assert!(cmds.iter().any(|c| matches!(c, GCmd::Image { .. } | GCmd::Shape(_))));
            assert!(cmds.iter().any(|c| matches!(c, GCmd::Shape(_))), "the rounded shapes are listed as shapes");
            assert!(g.data().iter().all(|&b| b == 0), "the canvas stays clear");
            let mut out = tiny_skia::Pixmap::new(cpu.px_width(), cpu.px_height()).unwrap();
            replay(&cmds, &mut out);
            let worst = cpu.data().iter().zip(out.data()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
            if worst > 3 {
                let w = cpu.px_width() as usize;
                for (i, (a, b)) in cpu.data().chunks(4).zip(out.data().chunks(4)).enumerate() {
                    if a.iter().zip(b).any(|(x, y)| (*x as i32 - *y as i32).abs() > 3) {
                        eprintln!("px ({}, {}) cpu {:?} gpu {:?}", i % w, i / w, a, b);
                    }
                }
            }
            assert!(worst <= 3, "scale {scale}: differs by {worst}");
        }
    }

    /// A window painted again only in some areas (partial redraw): the GPU list of those
    /// areas, played over the last frame, gives the same pixels as the CPU.
    #[test]
    fn gpu_regions_match_cpu() {
        let Some(f) = crate::Fonts::load_system() else { return };
        for scale in [1.0, 1.25] {
            let mut cpu = Canvas::new(200.0, 90.0, scale).unwrap();
            scene(&mut cpu, &f);
            let mut out = tiny_skia::Pixmap::new(cpu.px_width(), cpu.px_height()).unwrap();
            out.data_mut().copy_from_slice(cpu.data());
            let regions = [[10, 30, 90, 60], [0, 0, 40, 20], [100, 60, 250, 112]];
            let mut g = Canvas::new(200.0, 90.0, scale).unwrap();
            g.start_gpu_clean();
            for r in regions {
                cpu.set_region(Some(r));
                scene(&mut cpu, &f);
                cpu.set_region(None);
                g.set_region(Some(r));
                scene(&mut g, &f);
                g.set_region(None);
            }
            let cmds = g.take_gpu();
            assert!(g.data().iter().all(|&b| b == 0), "the canvas stays clear");
            replay(&cmds, &mut out);
            let worst = cpu.data().iter().zip(out.data()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
            assert!(worst <= 3, "scale {scale}: differs by {worst}");
        }
    }
}

#[cfg(test)]
mod bench {
    use crate::draw::{rgba, solid, Canvas};

    fn page(c: &mut Canvas, f: &crate::Fonts) {
        c.fill_rect(0.0, 0.0, 800.0, 256.0, &solid(rgba(255, 255, 255, 255)));
        for i in 0..16 {
            f.draw(c, "o glove desenha cada quadro da tela com cuidado e rapidez para ficar leve quadro tela cuidado leve glove", 10.0, 14.0 + i as f32 * 15.0, 12.0, false, rgba(0, 0, 0, 255));
        }
    }

    #[test]
    #[ignore]
    fn bench_tile() {
        let Some(f) = crate::Fonts::load_system() else { return };
        let mut c = Canvas::new(800.0, 256.0, 1.0).unwrap();
        page(&mut c, &f);
        let t = std::time::Instant::now();
        for _ in 0..50 {
            page(&mut c, &f);
        }
        let cpu = t.elapsed() / 50;
        let t = std::time::Instant::now();
        let mut n = 0;
        for _ in 0..50 {
            c.start_gpu();
            page(&mut c, &f);
            n = c.take_gpu().len();
        }
        let gpu = t.elapsed() / 50;
        eprintln!("cpu {cpu:?} gpu-record {gpu:?} ({n} cmds)");
    }
}

#[cfg(test)]
mod bench_parts {
    use crate::draw::{rgba, rrect, solid, vgrad, Canvas};

    #[test]
    #[ignore]
    fn bench_parts() {
        let Some(f) = crate::Fonts::load_system() else { return };
        let mut c = Canvas::new(1280.0, 800.0, 1.0).unwrap();
        let parts: [(&str, &dyn Fn(&mut Canvas)); 4] = [
            ("text", &|c: &mut Canvas| {
                for i in 0..44 {
                    let y = 70.0 + i as f32 * 16.0;
                    f.draw(c, &format!("arquivo-{i}.txt"), 222.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
                    f.draw(c, "Hoje, 12:47", 600.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
                    f.draw(c, "2 bytes", 800.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
                    f.draw(c, "Documento de texto", 900.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
                }
            }),
            ("icons", &|c: &mut Canvas| {
                for i in 0..44 {
                    let y = 70.0 + i as f32 * 16.0;
                    c.fill(rrect(204.0, y + 2.0, 12.0, 12.0, 2.0), &solid(rgba(120, 140, 170, 255)));
                }
            }),
            ("gradient", &|c: &mut Canvas| {
                c.fill_rect(0.0, 0.0, 1280.0, 60.0, &vgrad(0.0, 60.0, &[(0.0, rgba(232, 232, 232, 255)), (1.0, rgba(200, 200, 200, 255))]));
            }),
            ("clear", &|c: &mut Canvas| c.clear(rgba(236, 236, 236, 255))),
        ];
        for (name, p) in parts {
            let n = 50;
            let t = std::time::Instant::now();
            for _ in 0..n {
                p(&mut c);
            }
            let cpu = t.elapsed() / n;
            c.start_gpu();
            c.take_gpu();
            let t = std::time::Instant::now();
            for _ in 0..n {
                c.start_gpu_clean();
                p(&mut c);
                c.take_gpu();
            }
            eprintln!("{name}: cpu {cpu:?} gpu-record {:?}", t.elapsed() / n);
        }
    }
}

#[cfg(test)]
mod bench_menu {
    #[test]
    #[ignore]
    fn bench_menu() {
        use crate::chrome::{menu, MenuItem};
        let Some(f) = crate::Fonts::load_system() else { return };
        let theme = crate::Theme::new(crate::Variant::from_config(""));
        let items: Vec<MenuItem> = ["Novo", "Abrir…", "Abrir Recente", "Fechar", "Salvar", "Salvar Como…", "Exportar como PDF…", "Imprimir…", "Configurar Página…", "Propriedades"].iter().map(|s| MenuItem::item(*s)).collect();
        for scale in [1.0f32, 1.25] {
            let _ = menu(&f, &theme, &items, Some(2), scale);
            let n = 50;
            let t = std::time::Instant::now();
            for i in 0..n {
                let _ = menu(&f, &theme, &items, Some(i as usize % 10), scale);
            }
            let cpu = t.elapsed() / n;
            crate::chrome::set_chrome_gpu(true);
            let t = std::time::Instant::now();
            for i in 0..n {
                let mut c = menu(&f, &theme, &items, Some(i as usize % 10), scale).unwrap();
                let _ = c.take_gpu();
            }
            crate::chrome::set_chrome_gpu(false);
            eprintln!("menu ×{scale}: CPU paint {cpu:?}, GPU record {:?}", t.elapsed() / n);
        }
    }
}
