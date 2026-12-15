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
    /// The emoji font (None: the system has none with colour pictures).
    static FONT: std::cell::OnceCell<Option<Face<'static>>> = const { std::cell::OnceCell::new() };
    /// Whether the font has each sequence asked about (`has`).
    static KNOWN: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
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
    if let Some(known) = KNOWN.with(|k| k.borrow().get(text).copied()) {
        return known;
    }
    let has = with_font(|f| {
        let g = glyph(f, text)?;
        f.glyph_raster_image(g, 64).map(|_| ())
    })
    .is_some();
    KNOWN.with(|k| {
        let mut k = k.borrow_mut();
        if k.len() > 8000 {
            k.clear();
        }
        k.insert(text.to_string(), has);
    });
    has
}

fn is_modifier(c: char) -> bool {
    ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
}

fn is_flag_letter(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// Where (in bytes) the emoji sequence that starts at the beginning of `text` ends: the
/// character, then what joins to it (the colour selector, a skin tone, a joined emoji, the
/// second letter of a flag, the letters of a region, the key cap).
fn sequence_end(text: &str) -> usize {
    let mut it = text.char_indices().peekable();
    let Some((_, first)) = it.next() else { return 0 };
    let mut end = first.len_utf8();
    if is_flag_letter(first) {
        if let Some((i, c)) = it.peek().copied().filter(|(_, c)| is_flag_letter(*c)) {
            end = i + c.len_utf8();
        }
        return end;
    }
    while let Some((i, c)) = it.peek().copied() {
        match c {
            '\u{FE0F}' | '\u{20E3}' | '\u{E0020}'..='\u{E007F}' => {}
            c if is_modifier(c) => {}
            // A joiner takes the character after it too.
            '\u{200D}' => {
                it.next();
                match it.peek().copied() {
                    Some((j, next)) => {
                        end = j + next.len_utf8();
                        it.next();
                        continue;
                    }
                    None => break,
                }
            }
            _ => break,
        }
        end = i + c.len_utf8();
        it.next();
    }
    end
}

/// Where the caret goes from `pos` one step forward: after the next character, or after the
/// whole emoji when one starts there (a flag, a skin tone, a family are one step).
pub fn next_stop(text: &str, pos: usize) -> usize {
    match text.get(pos..) {
        Some(rest) if !rest.is_empty() => pos + sequence_end(rest),
        _ => pos.min(text.len()),
    }
}

/// Where the caret goes from `pos` one step back: before the previous character, or before
/// the whole emoji that ends there.
pub fn prev_stop(text: &str, pos: usize) -> usize {
    let Some(before) = text.get(..pos) else { return pos.min(text.len()) };
    let mut starts = before.char_indices().rev();
    let Some((last, c)) = starts.next() else { return 0 };
    // Plain text: nothing joins to it.
    if c < '\u{200D}' {
        return last;
    }
    // The longest sequence (of a sensible length) that ends exactly here.
    let mut best = last;
    for (s, _) in starts.take(24) {
        if s + sequence_end(&text[s..]) == pos {
            best = s;
        }
    }
    best
}

/// The text cut into the pieces drawn with the text font and the emoji drawn as colour
/// pictures: (start, end, is an emoji), in bytes. None when there is no emoji in it (the
/// usual case, found without looking at the font). `in_text_font` says whether the text
/// font has a character: a symbol it has (©, →, ✓) stays text unless the colour selector
/// follows it.
pub fn runs(text: &str, in_text_font: impl Fn(char) -> bool) -> Option<Vec<(usize, usize, bool)>> {
    // Every emoji is at U+203C or after: three bytes or more, the first one E2 or higher.
    if !text.bytes().any(|b| b >= 0xE2) {
        return None;
    }
    let mut out: Vec<(usize, usize, bool)> = Vec::new();
    let mut any = false;
    let mut i = 0;
    while i < text.len() {
        let c = text[i..].chars().next()?;
        let mut len = c.len_utf8();
        let mut emoji = false;
        if c >= '\u{203C}' && !is_modifier(c) {
            let end = sequence_end(&text[i..]);
            let asked_colour = text[i + c.len_utf8()..].starts_with('\u{FE0F}');
            if c >= '\u{1F000}' || asked_colour || !in_text_font(c) {
                // The whole sequence when the font has it; otherwise the first one alone.
                if has(&text[i..i + end]) {
                    (len, emoji) = (end, true);
                } else if end > c.len_utf8() && has(&text[i..i + c.len_utf8()]) {
                    emoji = true;
                }
            }
        }
        match out.last_mut() {
            Some(last) if !emoji && !last.2 => last.1 = i + len,
            _ => out.push((i, i + len, emoji)),
        }
        any |= emoji;
        i += len;
    }
    any.then_some(out)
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

/// The picture of an emoji in a square of `side` points at `scale`, ready to be drawn with
/// `Canvas::draw_canvas` (in GPU mode it is sent once and kept). None: no emoji font, or
/// the font does not have this one.
pub fn picture(text: &str, side: f32, scale: f32) -> Option<Rc<Canvas>> {
    let px = (side * scale).round().max(1.0) as u32;
    let key = (text.to_string(), px);
    if let Some(known) = PICTURES.with(|p| p.borrow().get(&key).cloned()) {
        return known;
    }
    // Past the time limit of this painting (`budget`): left for the next one.
    if crate::budget::over() {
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
        crate::budget::start(std::time::Duration::ZERO);
        std::thread::sleep(std::time::Duration::from_millis(2));
        // The one already made still comes; a new one does not, and it is not forgotten.
        assert!(Rc::ptr_eq(&known, &picture("\u{1F600}", 20.0, 1.0).unwrap()));
        assert!(picture("\u{1F60D}", 20.0, 1.0).is_none());
        assert!(crate::budget::end());
        assert!(picture("\u{1F60D}", 20.0, 1.0).is_some());
        assert!(!crate::budget::end());
    }

    #[test]
    fn the_caret_steps_over_a_whole_emoji() {
        let t = "e 👨\u{200D}👩\u{200D}👧 f 🇧🇷🇵🇹 👋🏽 1\u{FE0F}\u{20E3} ok";
        // Forward, from the start: every stop, as text.
        let mut stops = vec![0];
        while *stops.last().unwrap() < t.len() {
            stops.push(next_stop(t, *stops.last().unwrap()));
        }
        let pieces: Vec<&str> = stops.windows(2).map(|w| &t[w[0]..w[1]]).collect();
        assert_eq!(pieces, ["e", " ", "👨\u{200D}👩\u{200D}👧", " ", "f", " ", "🇧🇷", "🇵🇹", " ", "👋🏽", " ", "1\u{FE0F}\u{20E3}", " ", "o", "k"]);
        // Back, from the end: the same stops.
        let mut back = vec![t.len()];
        while *back.last().unwrap() > 0 {
            back.push(prev_stop(t, *back.last().unwrap()));
        }
        back.reverse();
        assert_eq!(back, stops);
        assert_eq!(prev_stop("ação", "ação".len()), "açã".len());
        assert_eq!(next_stop("ok", 2), 2);
        assert_eq!(prev_stop("ok", 0), 0);
    }

    #[test]
    fn a_text_is_cut_into_text_and_emoji() {
        // No emoji: nothing to cut, whatever the font.
        assert_eq!(runs("Olá, ação — “aspas” €", |_| true), None);
        assert_eq!(sequence_end("\u{1F44B}\u{1F3FD}!"), 8);
        assert_eq!(sequence_end("\u{1F1E7}\u{1F1F7}\u{1F1E7}"), 8);
        assert_eq!(sequence_end("\u{1F9D1}\u{200D}\u{1F680} x"), 11);
        assert_eq!(sequence_end("\u{2764}\u{FE0F}a"), 6);
        assert_eq!(sequence_end("a\u{1F680}"), 1);
        if !font() {
            return;
        }
        let text = "oi \u{1F680} e \u{1F44B}\u{1F3FD}\u{1F1E7}\u{1F1F7} fim";
        let cut: Vec<(&str, bool)> = runs(text, |_| false).unwrap().into_iter().map(|(a, b, e)| (&text[a..b], e)).collect();
        assert_eq!(cut, [("oi ", false), ("\u{1F680}", true), (" e ", false), ("\u{1F44B}\u{1F3FD}", true), ("\u{1F1E7}\u{1F1F7}", true), (" fim", false)]);
        // A symbol the text font has stays text; with the colour selector it is an emoji.
        assert_eq!(runs("a \u{2764} b", |_| true), None);
        assert_eq!(runs("a \u{2764}\u{FE0F} b", |_| true).unwrap()[1], (2, 8, true));
        assert_eq!(runs("\u{2192} seta", |_| true), None);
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
