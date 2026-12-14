//! Colour emoji: the pictures of the emoji font of the system (Noto Color Emoji and the
//! like, with the glyphs stored as PNG), one per emoji and size, kept by the GPU once
//! drawn. A sequence (a flag, a skin tone, a family) is one glyph through the ligatures
//! of the font.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use tiny_skia::Pixmap;
use ttf_parser::{gsub::SubstitutionSubtable, Face, GlyphId, RasterImageFormat};

use crate::draw::Canvas;

/// The bytes of the emoji font, read once for the whole program (each thread reads its
/// tables from them).
static FONT_DATA: std::sync::OnceLock<Option<&'static [u8]>> = std::sync::OnceLock::new();

thread_local! {
    /// Until when pictures not made yet may still be made in this painting (None: always).
    static BUDGET: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    /// A picture was left for the next painting.
    static PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The emoji font (None: the system has none with colour pictures).
    static FONT: std::cell::OnceCell<Option<Face<'static>>> = const { std::cell::OnceCell::new() };
    /// The pictures already made: (the emoji, the side in pixels).
    static PICTURES: RefCell<HashMap<(String, u32), Option<Rc<Canvas>>>> = RefCell::new(HashMap::new());
}

fn load() -> Option<Face<'static>> {
    // Read once and kept while the program lives (the face borrows the bytes).
    let data = (*FONT_DATA.get_or_init(|| {
        let path = crate::font::font_file("Noto Color Emoji").or_else(|| crate::font::font_file("emoji"))?;
        Some(&*Box::leak(std::fs::read(path).ok()?.into_boxed_slice()))
    }))?;
    let face = Face::parse(data, 0).ok()?;
    // fontconfig answers with some other font when there is no emoji one: it has to have
    // the picture of an emoji.
    let probe = face.glyph_index('\u{1F600}')?;
    let img = face.glyph_raster_image(probe, 64)?;
    (img.format == RasterImageFormat::PNG).then_some(face)
}

fn with_font<R>(f: impl FnOnce(&Face<'static>) -> Option<R>) -> Option<R> {
    FONT.with(|cell| cell.get_or_init(load).as_ref().and_then(f))
}

/// Whether the system has a font with colour emoji this module can draw.
pub fn available() -> bool {
    with_font(|_| Some(())).is_some()
}

/// The ligatures of the font applied to a run of glyphs (in the order of the font).
fn ligate(face: &Face, glyphs: &mut Vec<GlyphId>) {
    let Some(gsub) = face.tables().gsub else { return };
    for lookup in gsub.lookups {
        let mut i = 0;
        while i < glyphs.len() {
            let mut replaced = false;
            'tables: for sub in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                let SubstitutionSubtable::Ligature(lig) = sub else { continue };
                let Some(set) = lig.coverage.get(glyphs[i]).and_then(|at| lig.ligature_sets.get(at)) else { continue };
                for l in set {
                    let n = l.components.len() as usize;
                    if i + n < glyphs.len() && l.components.into_iter().zip(&glyphs[i + 1..]).all(|(a, b)| a == *b) {
                        glyphs.splice(i..=i + n, [l.glyph]);
                        replaced = true;
                        break 'tables;
                    }
                }
            }
            // The same place again after a ligature: it may be the start of another.
            if !replaced {
                i += 1;
            }
        }
    }
}

/// The one glyph of an emoji (None: the font does not have it as one picture).
fn glyph(face: &Face, text: &str) -> Option<GlyphId> {
    let run = |keep_selector: bool| -> Option<GlyphId> {
        let mut glyphs: Vec<GlyphId> = text.chars().filter(|c| keep_selector || *c != '\u{fe0f}').map(|c| face.glyph_index(c)).collect::<Option<_>>()?;
        if glyphs.len() > 1 {
            ligate(face, &mut glyphs);
        }
        (glyphs.len() == 1).then(|| glyphs[0])
    };
    // The fonts differ on whether the variation selector is part of the sequences.
    run(false).or_else(|| run(true))
}

/// Whether the font draws this emoji as one colour picture.
pub fn has(text: &str) -> bool {
    with_font(|f| {
        let g = glyph(f, text)?;
        f.glyph_raster_image(g, 64).map(|_| ())
    })
    .is_some()
}

/// A picture made smaller by averaging the pixels each new one covers (the glyphs come at
/// 136 pixels; reduced five times any other way they come out jagged).
fn shrink(src: &Pixmap, side: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(side, side)?;
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    // The whole picture inside the square, centred, keeping its shape.
    let k = (side as f32 / sw).min(side as f32 / sh);
    let (dw, dh) = (sw * k, sh * k);
    let (ox, oy) = ((side as f32 - dw) / 2.0, (side as f32 - dh) / 2.0);
    let data = src.data();
    let stride = src.width() as usize * 4;
    for y in 0..side {
        for x in 0..side {
            // The part of the source this pixel covers.
            let (x0, x1) = (((x as f32 - ox) / k).max(0.0), ((x as f32 + 1.0 - ox) / k).min(sw));
            let (y0, y1) = (((y as f32 - oy) / k).max(0.0), ((y as f32 + 1.0 - oy) / k).min(sh));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let mut sum = [0f32; 4];
            let mut weight = 0f32;
            for sy in y0.floor() as usize..(y1.ceil() as usize).min(src.height() as usize) {
                let wy = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
                for sx in x0.floor() as usize..(x1.ceil() as usize).min(src.width() as usize) {
                    let w = wy * (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
                    let p = &data[sy * stride + sx * 4..sy * stride + sx * 4 + 4];
                    for c in 0..4 {
                        sum[c] += p[c] as f32 * w;
                    }
                    weight += w;
                }
            }
            // A pixel only partly over the picture is that much transparent.
            let full = (1.0 / k) * (1.0 / k);
            let i = (y * side + x) as usize * 4;
            let px = &mut out.data_mut()[i..i + 4];
            for c in 0..4 {
                px[c] = (sum[c] / full.max(weight)).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Some(out)
}

/// From now on, for `time`, the pictures not made yet are made; after that they are left
/// for the next painting (`end_budget` says whether any was): a page of new emoji never
/// costs a long frame.
pub fn start_budget(time: std::time::Duration) {
    BUDGET.with(|b| b.set(Some(std::time::Instant::now() + time)));
    PENDING.with(|p| p.set(false));
}

/// Ends the limit of `start_budget`; true when a picture was left for the next painting.
pub fn end_budget() -> bool {
    BUDGET.with(|b| b.set(None));
    PENDING.with(|p| p.replace(false))
}

/// The picture of an emoji in a square of `side` points at `scale`, ready to be drawn with
/// `Canvas::draw_canvas` (in GPU mode it is sent once and kept). None: no emoji font, or
/// the font does not have this one.
pub fn picture(text: &str, side: f32, scale: f32) -> Option<Rc<Canvas>> {
    let px = (side * scale).round().max(1.0) as u32;
    let key = (text.to_string(), px);
    if let Some(known) = PICTURES.with(|p| p.borrow().get(&key).cloned()) {
        return known;
    }
    if BUDGET.with(|b| b.get()).is_some_and(|until| std::time::Instant::now() > until) {
        PENDING.with(|p| p.set(true));
        return None;
    }
    let made = with_font(|face| {
        let g = glyph(face, text)?;
        let img = face.glyph_raster_image(g, px.min(u16::MAX as u32) as u16)?;
        if img.format != RasterImageFormat::PNG {
            return None;
        }
        let src = Pixmap::decode_png(img.data).ok()?;
        let mut c = Canvas::new(px as f32 / scale, px as f32 / scale, scale)?;
        if c.pm.width() != px || c.pm.height() != px {
            return None;
        }
        c.pm = shrink(&src, px)?;
        c.freeze();
        Some(Rc::new(c))
    });
    PICTURES.with(|p| {
        let mut p = p.borrow_mut();
        // The grid shows a few dozen at a time; a long session through the whole table
        // does not keep them all.
        if p.len() > 4000 {
            p.clear();
        }
        p.insert(key, made.clone());
    });
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without an emoji font on the machine there is nothing to check.
    fn font() -> bool {
        if !available() {
            eprintln!("no colour emoji font: test skipped");
        }
        available()
    }

    #[test]
    fn an_emoji_is_painted_in_colour() {
        if !font() {
            return;
        }
        let c = picture("\u{1F680}", 24.0, 1.0).expect("the rocket");
        assert_eq!((c.pm.width(), c.pm.height()), (24, 24));
        let px: Vec<&[u8]> = c.pm.data().chunks_exact(4).collect();
        // Something painted, and not in shades of grey only.
        assert!(px.iter().filter(|p| p[3] > 200).count() > 100);
        assert!(px.iter().any(|p| p[3] > 200 && (p[0] as i32 - p[2] as i32).abs() > 60));
        // The same picture the second time (kept), and another size is another one.
        assert!(Rc::ptr_eq(&c, &picture("\u{1F680}", 24.0, 1.0).unwrap()));
        assert_eq!(picture("\u{1F680}", 24.0, 2.0).unwrap().pm.width(), 48);
        // What is not an emoji has no picture.
        assert!(picture("a", 24.0, 1.0).is_none());
    }

    #[test]
    fn past_the_time_limit_a_new_picture_waits_for_the_next_painting() {
        if !font() {
            return;
        }
        let known = picture("\u{1F600}", 20.0, 1.0).unwrap();
        start_budget(std::time::Duration::ZERO);
        std::thread::sleep(std::time::Duration::from_millis(2));
        // The one already made still comes; a new one does not, and it is not forgotten.
        assert!(Rc::ptr_eq(&known, &picture("\u{1F600}", 20.0, 1.0).unwrap()));
        assert!(picture("\u{1F60D}", 20.0, 1.0).is_none());
        assert!(end_budget());
        assert!(picture("\u{1F60D}", 20.0, 1.0).is_some());
        assert!(!end_budget());
    }

    #[test]
    fn sequences_are_one_picture() {
        if !font() {
            return;
        }
        // A flag (two letters), a skin tone, a person and a thing joined, a heart with the
        // variation selector.
        for s in ["\u{1F1E7}\u{1F1F7}", "\u{1F44B}\u{1F3FD}", "\u{1F9D1}\u{200D}\u{1F680}", "\u{2764}\u{FE0F}"] {
            assert!(has(s), "{s} has no picture");
            assert!(picture(s, 32.0, 1.0).is_some(), "{s} is not painted");
        }
        // The flag is not the picture of its first letter.
        let (flag, letter) = (picture("\u{1F1E7}\u{1F1F7}", 32.0, 1.0).unwrap(), picture("\u{1F1E7}", 32.0, 1.0));
        assert!(letter.is_none_or(|l| l.pm.data() != flag.pm.data()));
    }
}
