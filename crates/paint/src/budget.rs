//! A time limit for the pictures a painting makes for the first time (reading an icon of
//! the system from disk, decoding an emoji): past it, the ones not made yet are left for
//! the next painting, so a screen full of new pictures never costs a long frame. The one
//! who paints starts the limit, and afterwards asks whether anything was left (and then
//! paints again).

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

thread_local! {
    /// Until when new pictures may still be made in this painting (None: always).
    static UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
    /// A picture was left for the next painting.
    static LEFT: Cell<bool> = const { Cell::new(false) };
}

/// From now on, for `time`, pictures not made yet are made; after that they are left.
pub fn start(time: Duration) {
    UNTIL.with(|u| u.set(Some(Instant::now() + time)));
    LEFT.with(|l| l.set(false));
}

/// Ends the limit; true when a picture was left for the next painting.
pub fn end() -> bool {
    UNTIL.with(|u| u.set(None));
    LEFT.with(|l| l.replace(false))
}

/// Asked before making a new picture: true when the time is over (the picture is then
/// noted as left, and its maker gives none).
pub fn over() -> bool {
    let over = UNTIL.with(|u| u.get()).is_some_and(|until| Instant::now() > until);
    if over {
        LEFT.with(|l| l.set(true));
    }
    over
}

/// Whether a limit is on in this painting (the painter will paint again when told that
/// something was left, so slow pictures may be made off the frame).
pub fn on() -> bool {
    UNTIL.with(|u| u.get()).is_some()
}

/// Notes a picture as left for the next painting (it is being made off the frame).
pub fn leave() {
    LEFT.with(|l| l.set(true));
}

/// Whether a limit is on and something was already left in this painting.
pub fn left() -> bool {
    LEFT.with(|l| l.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn past_the_limit_things_are_left_and_the_painter_is_told() {
        // No limit on: nothing is ever left.
        assert!(!over() && !left() && !end() && !on());
        start(Duration::from_secs(60));
        assert!(on() && !over() && !left());
        leave();
        assert!(left() && end() && !on());
        start(Duration::ZERO);
        std::thread::sleep(Duration::from_millis(2));
        assert!(over() && left());
        assert!(end());
        // The next painting starts clean.
        assert!(!left() && !over());
    }
}
