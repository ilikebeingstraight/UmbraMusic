//! The audible position, the song's own correction and the shifts for this
//! listening setup. Only the song's correction follows its download.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, widgets};
use super::look::Role;
use super::parts::{M, Pen};
use super::{listening, lyric_type};
use crate::platform::Haptic;

fn shifted(v: f32, delta: i32) -> f32 {
    ((v * 10.0).round() + delta as f32) / 10.0
}

fn seconds(v: f32) -> String {
    if v == 0.0 { "0.0 s".into() } else { format!("{v:+.1} s") }
}

fn step(pen: &mut Pen, y: f32, id: Id, label: &str, value: &mut f32) -> f32 {
    let (end, delta) = listening::adjust(pen, y, id, label, &seconds(*value), true, true);
    if delta != 0 {
        *value = shifted(*value, delta);
    }
    end
}

fn note(pen: &Pen, y: f32, label: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, label, pen.look.ink3, pen.wide() - 2.0 * M, 4)
}

fn song(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    lyric_type::ask(app);
    let Some(track) = app.playing_track() else {
        return note(pen, y, tr!("phone-play-type-no-song"));
    };
    let Some((song, lyrics)) = lyric_type::current(app) else {
        let text = if !app.lyrics.as_ref().is_some_and(|(id, _)| *id == track.id) {
            tr!("player-loading-lyrics")
        } else if app.lyric_choice().is_some_and(|l| l.sync == crate::lyrics::Sync::None) {
            tr!("player-lyrics-unsynced")
        } else {
            tr!("player-no-lyrics")
        };
        let y = note(pen, y, text);
        return listening::link(app, pen, y + 4.0, listening::Page::Sources);
    };
    // A skip or a new answer during a long press must not retime another song.
    let (song, provider) = (song.to_owned(), lyrics.provider);
    let key = id.with((&song, provider));
    let pic = Rect::from_min_size(pos2(pen.left + M, y), vec2(50.0, 50.0));
    widgets::paint_song_cover(pen.ui, pic, track, 14.0);
    let (x, right) = (pic.right() + 14.0, pen.right - M);
    let width = right - x - 56.0;
    pen.write(pos2(x, y + 14.0), Align::Min, Role::Row, &track.title, pen.look.ink, width);
    pen.write(pos2(x, y + 36.0), Align::Min, Role::Body, provider.name(), pen.look.ink3, width);
    if pen.disc(id.with("play"), pos2(right - 23.0, y + 25.0), 20.0, app.playing()) {
        super::haptic::play(Haptic::On);
        app.toggle();
    }
    let y = lyric_type::preview(app, pen, y + 64.0) + 18.0;
    let off = app.lyric_prefs.song_offset(&song, provider);
    let reset = (off != 0.0).then(|| tr!("phone-play-type-reset"));
    let (y, clear) = pen.heading(y, key, tr!("phone-play-type-song"), None, reset);
    let mut value = if clear { 0.0 } else { off };
    let y = step(pen, y - 6.0, key.with("shift"), tr!("phone-play-type-offset"), &mut value);
    if value != off {
        app.lyric_prefs.set_song_offset(&song, provider, value);
    }
    y
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-lyric-timing");
    let y = song(app, pen, y, id);
    let p = &mut app.lyric_prefs;
    let changed = p.global_offset != 0.0 || p.word_trim != 0.0 || p.line_trim != 0.0;
    let reset = changed.then(|| tr!("phone-play-type-reset"));
    let (y, clear) = pen.heading(y + 18.0, id, tr!("phone-play-type-all"), None, reset);
    if clear {
        (p.global_offset, p.word_trim, p.line_trim) = (0.0, 0.0, 0.0);
    }
    let y = note(pen, y - 4.0, tr!("phone-play-type-why")) + 8.0;
    let y = step(pen, y, id.with("all"), tr!("settings-timing-offset"), &mut p.global_offset);
    let y = step(pen, y, id.with("word"), tr!("settings-word-synced-trim"), &mut p.word_trim);
    step(pen, y, id.with("line"), tr!("settings-line-synced-trim"), &mut p.line_trim)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{listening::Page, nav};
    use crate::lyrics::{LyricsSet, Provider, from_local_file};
    use crate::model::Track;

    #[test]
    fn earlier_and_later_return_exactly_to_zero() {
        let mut v = 0.0;
        for _ in 0..15 { v = shifted(v, -1); }
        assert_eq!(v, -1.5);
        for _ in 0..15 { v = shifted(v, 1); }
        assert_eq!(v, 0.0);
    }

    #[test]
    fn no_song_and_plain_or_stale_words_have_no_song_adjustment() {
        let mut app = App::for_tests();
        listening::open(&mut app, Page::Timing);
        app.frame([360.0, 640.0], 0.1);
        assert!(lyric_type::current(&app).is_none());
        app.play_loose(vec![Track { id: "now".into(), duration: Some(200), ..Default::default() }], 0);
        for (id, text) in [("now", "First\nSecond"), ("before", "[00:01.00]First\n[00:02.00]Second")] {
            let lyrics = from_local_file(text, 30_000).unwrap();
            app.lyrics = Some((id.into(), LyricsSet { sources: vec![lyrics], ..Default::default() }));
            assert!(lyric_type::current(&app).is_none());
        }
    }

    #[test]
    fn adjusting_and_resetting_a_preview_leaves_device_timing_alone() {
        let mut app = App::for_tests();
        let size = [480.0, 1067.0];
        app.play_loose(vec![Track { id: "local".into(), duration: Some(200), ..Default::default() }], 0);
        let lyrics = from_local_file("[00:00.00]First\n[00:03.00]Second", 30_000).unwrap();
        app.lyrics = Some(("local".into(), LyricsSet { sources: vec![lyrics], ..Default::default() }));
        app.lyric_prefs.global_offset = -0.2;
        app.lyric_prefs.word_trim = 0.3;
        app.lyric_prefs.line_trim = 0.4;
        listening::open(&mut app, Page::Timing);
        let section = crate::platform::get().insets().top + 78.0 + 64.0 + 204.0 + 18.0;
        for (i, pos) in [pos2(436.0, section + 64.0), pos2(439.0, section + 13.0)].into_iter().enumerate() {
            let t = i as f64;
            for frame in 1..=16 {
                app.frame(size, t + frame as f64 / 30.0);
            }
            for (dt, pressed) in [(0.6, true), (0.65, false)] {
                let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                app.frame_with(size, t + dt, vec![egui::Event::PointerMoved(pos), button]);
            }
            assert_eq!(app.lyric_prefs.song_offset("local", Provider::LocalSynced), if i == 0 { 0.1 } else { 0.0 });
        }
        let p = &app.lyric_prefs;
        assert!(p.song_offsets.is_empty());
        assert!((p.offset("local", Provider::LocalSynced, false) - 0.2).abs() < 0.001);
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx) && !listening::active(&app));
    }
}
