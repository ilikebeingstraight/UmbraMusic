//! What a finger feels. Never for scrolling, for tabs, or for what the music does by itself.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::platform::{self, Haptic};

static OFF: AtomicBool = AtomicBool::new(false);

/// The setting, once a frame.
pub(super) fn set(on: bool) {
    OFF.store(!on, Ordering::Relaxed);
}

/// At most one in 40 ms: more run into each other.
pub fn play(h: Haptic) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if OFF.load(Ordering::Relaxed) {
        return;
    }
    let mut last = LAST.lock().unwrap();
    if last.is_some_and(|at| at.elapsed() < Duration::from_millis(40)) {
        return;
    }
    *last = Some(Instant::now());
    drop(last);
    platform::get().haptic(h);
}
