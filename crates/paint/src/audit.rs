//! The CPU audit (`GLOVE_CPU_AUDIT`, see `glove_ui::audit`): while it is on, every drawing that
//! a canvas in GPU mode paints on the CPU (what the GPU cannot draw yet, sent as a picture)
//! is counted by where it comes from in the code, in pixels. It is off otherwise and costs
//! one check per drawing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static SITES: RefCell<HashMap<String, (u64, u32)>> = RefCell::new(HashMap::new());
    static OWN: Cell<std::time::Duration> = const { Cell::new(std::time::Duration::ZERO) };
}

/// The time the audit itself spent (naming the places in the code) since the last call:
/// taken out of the time of a frame.
pub fn own_time() -> std::time::Duration {
    OWN.with(|o| o.replace(std::time::Duration::ZERO))
}

/// Starts counting (on this thread).
pub fn start() {
    ON.with(|o| o.set(true));
    SITES.with(|s| s.borrow_mut().clear());
}

#[inline]
pub fn on() -> bool {
    ON.with(|o| o.get())
}

/// What was counted since `start` (or the last `take`): (where, pixels, times), most first.
pub fn take() -> Vec<(String, u64, u32)> {
    let mut v: Vec<(String, u64, u32)> = SITES.with(|s| s.borrow_mut().drain().map(|(k, (px, n))| (k, px, n)).collect());
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}

/// A drawing painted on the CPU over `r` (pixels): counted under the first frames of the
/// call that are not the canvas itself (the widget or the app that drew it).
pub fn painted_on_cpu(r: [i32; 4]) {
    let px = (r[2] - r[0]).max(0) as u64 * (r[3] - r[1]).max(0) as u64;
    if px == 0 {
        return;
    }
    let started = std::time::Instant::now();
    let bt = std::backtrace::Backtrace::force_capture().to_string();
    let mut what = None;
    let mut chain = Vec::new();
    for l in bt.lines() {
        let l = l.trim();
        let Some((_, name)) = l.split_once(": ") else { continue };
        if !l.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        if name.starts_with("std::") || name.starts_with("core::") || name.starts_with("alloc::") || name.contains("backtrace") || name.contains("glove_paint::audit") {
            continue;
        }
        let short = name.trim_start_matches('<').replace(" as glove_ui::platform::App>", "").replace('>', "");
        if short.starts_with("glove_paint::draw::Canvas") {
            // The drawing itself (fill, stroke…): the last one before the caller.
            what = Some(short.rsplit("::").next().unwrap_or("").to_string());
            continue;
        }
        chain.push(short);
        if chain.len() == 4 {
            break;
        }
    }
    let key = format!("{} <- {}", what.unwrap_or_default(), chain.join(" <- "));
    SITES.with(|s| {
        let mut s = s.borrow_mut();
        let e = s.entry(key).or_insert((0, 0));
        e.0 += px;
        e.1 += 1;
    });
    OWN.with(|o| o.set(o.get() + started.elapsed()));
}
