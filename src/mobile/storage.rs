//! Space used by the cache, including the songs kept for replay.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::App;
use super::look::Role;
use super::motion::Feel;
use super::nav;
use super::parts::{M, Pen};
use super::settings::{self, Sub};
use crate::audio_cache::{CAPS_GB, cap_bytes};
use crate::cache::size_text;
use crate::platform::Haptic;

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-storage");
    if app.mobile.sub == Sub::ClearCache {
        let body = match app.storage.known() {
            Some(size) => tr!("phone-set-privacy-free", size = size_text(size)),
            None => tr!("phone-set-privacy-clear-cache").to_owned(),
        };
        let (end, clear) = confirm(app, pen, at, id.with("ask"), tr!("dialog-clear-cache-title"), &body);
        if clear {
            app.clear_cache(pen.ui.ctx());
        }
        return end;
    }

    let mut y = settings::head(app, pen, id, at, tr!("settings-storage"));
    if let Some(freed) = app.storage.take_freed() {
        app.toast(tr!("settings-cache-cleared", size = size_text(freed)));
    }
    let size = app.storage.size(pen.ui.ctx(), app.backend.data_dir(), pen.now);
    let clearing = app.storage.clearing();
    let total = match size {
        _ if clearing => tr!("settings-clearing").to_owned(),
        Some(n) => size_text(n),
        None => tr!("settings-measuring").to_owned(),
    };
    let (x, w, look) = (pen.left + M, pen.wide() - 2.0 * M, pen.look.clone());
    pen.write(pos2(x, y + 12.0), Align::Min, Role::Row, tr!("settings-cache"), look.ink2, w);
    pen.write(pos2(x, y + 54.0), Align::Min, Role::Page, &total, look.ink, w);
    y += 86.0;
    if let (Some(n), Some(audio)) = (size, app.storage.audio_size()) && n > 0 && !clearing {
        let other = n.saturating_sub(audio);
        let how = tr!("phone-set-privacy-parts", songs = size_text(audio), other = size_text(other));
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, &how, look.ink3, w, 3) + 10.0;
    }
    if !clearing && size.is_some_and(|n| n > 0) {
        if pen.pill(id.with("clear"), x, y + 4.0, tr!("settings-clear-cache"), false).0 {
            app.mobile.sub = Sub::ClearCache;
        }
        y += 52.0;
    }
    let (end, change) = settings::toggle(pen, y + 22.0, id.with("audio"), tr!("phone-set-keep-audio"), tr!("phone-set-privacy-audio"), app.audio_cache);
    if change {
        app.audio_cache = !app.audio_cache;
        app.apply_audio_cache();
    }
    if !app.audio_cache {
        return end;
    }
    y = pen.heading(end + 16.0, id.with("limit"), tr!("settings-audio-cache-limit"), None, None).0 - 4.0;
    if let Some(n) = app.storage.audio_size() {
        let fraction = (n as f32 / cap_bytes(app.audio_cache_gb) as f32).min(1.0);
        let fill = pen.touch.glide(pen.ui.ctx(), id.with("used"), fraction, Feel::QUICK).clamp(0.0, 1.0);
        let rail = Rect::from_min_size(pos2(x, y), vec2(w, 6.0));
        pen.ui.painter().rect_filled(rail, 3.0, look.raised_hi);
        if fill > 0.0 {
            pen.ui.painter().rect_filled(rail.with_max_x(x + (w * fill).max(4.0)), 3.0, look.ink);
        }
        let used = tr!("settings-audio-cache-used", used = size_text(n), limit = limit(app.audio_cache_gb));
        y += 16.0 + pen.lines(pos2(x, y + 16.0), Align::Min, Role::Body, &used, look.ink3, w, 2) + 14.0;
    }
    let mut left = x;
    for (i, gb) in CAPS_GB.into_iter().enumerate() {
        let label = limit(gb);
        let width = pen.pill_width(&label);
        if left > x && left + width > pen.right - M {
            (left, y) = (x, y + 58.0);
        }
        let on = app.audio_cache_gb == gb;
        if pen.pill(id.with(("gb", i)), left, y, &label, on).0 && !on {
            super::haptic::play(Haptic::Step);
            app.audio_cache_gb = gb;
            app.apply_audio_cache();
        }
        left += width + 10.0;
    }
    y + 48.0
}

fn limit(gb: f32) -> String {
    if gb < 1.0 { size_text(cap_bytes(gb)) } else { tr!("settings-size-gb", size = gb.to_string()) }
}

/// A separate step so Android's Back is always a cancellation.
pub(super) fn confirm(app: &mut App, pen: &mut Pen, at: f32, id: Id, title: &str, body: &str) -> (f32, bool) {
    let mut y = settings::head(app, pen, id, at, title);
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    y += pen.lines(pos2(x, y), Align::Min, Role::Artist, body, pen.look.ink2, w, usize::MAX) + 24.0;
    let cancel = pen.pill(id.with("cancel"), x, y, tr!("ui-cancel"), true).0;
    let width = pen.pill_width(tr!("settings-clear")).min(w);
    if pen.pill_width(tr!("ui-cancel")) + 12.0 + width > w {
        y += 60.0;
    }
    let clear = pen.pill(id.with("yes"), pen.right - M - width, y, tr!("settings-clear"), false).0;
    if cancel || clear {
        nav::back(app, pen.ui.ctx());
    }
    (y + 48.0, clear)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::super::testing::Memory;
    use super::super::privacy::tests::tap;

    #[test]
    fn limits_include_the_phone_size_and_survive_restart() {
        let mut app = App::for_tests();
        (app.settings_open, app.mobile.sub) = (true, Sub::Storage);
        let (mut now, id) = (0.0, Id::unique("m-storage"));
        let tall = [480.0, 1067.0];
        tap(&mut app, &mut now, tall, id.with("audio"));
        assert!(app.audio_cache);
        tap(&mut app, &mut now, tall, id.with(("gb", 0usize)));
        assert_eq!(limit(app.audio_cache_gb), size_text(512 << 20));
        let mut saved = Memory::default();
        app.save_settings(&mut saved);
        let again = App::for_tests_with(&saved);
        assert!(again.audio_cache);
        assert_eq!(again.audio_cache_gb, 0.5);
    }

    #[test]
    fn cancel_does_not_clear_storage() {
        let mut app = App::for_tests();
        (app.settings_open, app.mobile.sub) = (true, Sub::ClearCache);
        let mut now = 0.0;
        tap(&mut app, &mut now, [360.0, 640.0], Id::unique("m-storage").with("ask").with("cancel"));
        assert_eq!(app.mobile.sub, Sub::Storage);
        assert!(!app.storage.clearing() && app.storage.take_freed().is_none());
    }
}
