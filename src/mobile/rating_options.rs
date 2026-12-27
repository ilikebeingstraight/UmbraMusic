//! Ratings sync with YouTube Music. Hiding a song only changes what Umbra shows and skips.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, ratings::{MAX_UNLIKE_MS, MIN_UNLIKE_MS}};
use super::listening;
use super::look::Role;
use super::parts::{M, Pen, ROW};
use super::{settings, track_actions};

fn toggle(pen: &mut Pen, y: f32, id: Id, label: &str, detail: &str, value: &mut bool) -> f32 {
    let (end, tapped) = settings::toggle(pen, y, id, label, detail, *value);
    if tapped {
        *value = !*value;
    }
    end
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-rating-options");
    let r = &mut app.rating_settings;
    let mut y = toggle(pen, y, id.with("safe"), tr!("phone-play-hold-like"), tr!("phone-play-hold-why"), &mut r.confirm_unlike);
    if r.confirm_unlike {
        let ms = r.unlike_hold_ms;
        let (end, delta) = listening::adjust(pen, y, id.with("duration"), tr!("phone-play-rating-hold"), &format!("{ms:.0} ms"), ms > MIN_UNLIKE_MS, ms < MAX_UNLIKE_MS);
        r.unlike_hold_ms = (ms + 50.0 * delta as f32).clamp(MIN_UNLIKE_MS, MAX_UNLIKE_MS);
        y = end;
    }
    y = toggle(pen, y, id.with("undo"), tr!("phone-play-rating-undo"), tr!("settings-ratings-unlike-notices-desc"), &mut r.unlike_notices);
    y = pen.heading(y + 16.0, id.with("dislikes"), tr!("phone-play-rating-dislikes"), None, None).0 - 8.0;
    y = toggle(pen, y, id.with("button"), tr!("phone-play-rating-button"), tr!("phone-play-rating-button-why"), &mut r.player_button);
    y = toggle(pen, y, id.with("skip"), tr!("phone-play-rating-skip"), tr!("settings-ratings-skip-disliked-desc"), &mut r.skip_disliked);
    y = toggle(pen, y, id.with("notice"), tr!("settings-ratings-dislike-notices"), tr!("settings-ratings-dislike-notices-desc"), &mut r.dislike_notices);
    y = pen.heading(y + 16.0, id.with("lists"), tr!("phone-play-rating-lists"), None, None).0 - 8.0;
    y = toggle(pen, y, id.with("marks"), tr!("phone-play-rating-icons"), tr!("phone-play-rating-icons-why"), &mut r.list_icons);
    y = toggle(pen, y, id.with("dim"), tr!("settings-ratings-dim-disliked"), tr!("settings-ratings-dim-disliked-desc"), &mut r.dim_disliked);
    hidden(app, pen, y + 16.0, id.with("hidden"))
}

fn hidden(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let look = pen.look.clone();
    let mut y = pen.heading(y, id, tr!("phone-play-rating-hidden"), None, None).0;
    let width = pen.wide() - 2.0 * M;
    let x = pen.left + M;
    let why = if app.hidden_tracks.is_empty() { tr!("phone-play-rating-none") } else { tr!("phone-play-rating-hidden-why") };
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, why, look.ink3, width, 5) + 10.0;
    let mut songs: Vec<_> = app.hidden_tracks.iter().collect();
    let labels = &app.mobile.prefs.hidden_labels;
    songs.sort_unstable_by_key(|key| (labels.get(*key), *key));
    let mut restore = None;
    for key in songs {
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), ROW));
        y = rect.bottom();
        if !pen.sees(rect) {
            continue;
        }
        let tap = pen.tap(id.with(key), rect);
        pen.lit(rect, tap.press);
        let mid = rect.center().y;
        let end = pen.write(pos2(pen.right - M, mid), Align::Max, Role::Small, tr!("phone-play-rating-unhide"), look.ink2, width * 0.35);
        let room = end.left() - x - 14.0;
        // Settings from a PC carry only song IDs. Use the queue's titles when available.
        let entry = labels.get(key).cloned().or_else(|| {
            let t = &app.queue.entries.iter().find(|e| e.track.id == *key)?.track;
            Some((t.title.clone(), t.artist_line()))
        });
        let (title, artist) = entry.unwrap_or_else(|| (key.clone(), String::new()));
        let title = if title.is_empty() { key } else { &title };
        let offset = if artist.is_empty() { 0.0 } else { 11.0 };
        pen.write(pos2(x, mid - offset), Align::Min, Role::Row, title, look.ink, room);
        if !artist.is_empty() {
            pen.write(pos2(x, mid + offset), Align::Min, Role::Body, &artist, look.ink3, room);
        }
        if tap.tapped {
            restore = Some(key.clone());
        }
    }
    if let Some(key) = restore {
        track_actions::set_hidden(app, pen, key, false);
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::nav;
    use crate::ui::testing::Memory;

    #[test]
    fn hold_protection_can_be_switched_off_without_losing_the_duration() {
        let mut app = App::for_tests();
        let size = [360.0, 640.0];
        let ctx = app.ctx.clone();
        let duration = 950.0;
        app.rating_settings.unlike_hold_ms = duration;
        listening::open(&mut app, listening::Page::Ratings);
        for i in 1..=15 {
            app.frame(size, i as f64 / 30.0);
        }
        let pos = pos2(100.0, crate::platform::get().insets().top + 105.0);
        for (time, pressed) in [(0.6, true), (0.65, false)] {
            let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, time, vec![egui::Event::PointerMoved(pos), button]);
        }
        assert!(!app.rating_settings.confirm_unlike);
        assert!(nav::back(&mut app, &ctx));
        let mut settings = Memory::default();
        app.save_to(&mut settings);
        let next = App::for_tests_with(&settings);
        assert!(!next.rating_settings.confirm_unlike);
        assert_eq!(next.rating_settings.unlike_hold_ms, duration);
    }
}
