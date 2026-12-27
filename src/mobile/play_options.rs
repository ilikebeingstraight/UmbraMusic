//! Transitions, skips and the display while a song is playing.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, fmt_end};
use super::look::Role;
use super::parts::Pen;
use super::settings::toggle;
use crate::platform::Haptic;

pub(super) fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-play-options");
    let y = super::transitions::draw(app, pen, y);
    let (y, pause) = toggle(pen, y, id.with("pause"), tr!("settings-fade-when-pausing"), tr!("phone-play-flow-pause-why"), app.pause_fade);
    if pause {
        app.pause_fade = !app.pause_fade;
        app.audio.set_pause_fade(app.pause_fade);
    }
    let (y, silence) = toggle(pen, y, id.with("silence"), tr!("phone-play-flow-silence"), tr!("phone-play-flow-silence-why"), app.skip_silence);
    if silence {
        app.skip_silence = !app.skip_silence;
        app.audio.set_skip_silence(app.skip_silence);
    }
    let (y, skip) = toggle(pen, y, id.with("segments"), tr!("settings-skip-non-music-parts"), tr!("settings-skip-non-music-parts-desc"), app.sponsorblock);
    if skip {
        segments(app);
    }
    let y = pen.heading(y + 20.0, id, tr!("phone-play-flow-display"), None, None).0 - 4.0;
    let (y, awake) = toggle(pen, y, id.with("awake"), tr!("phone-play-flow-awake"), tr!("phone-play-flow-awake-why"), app.keep_screen_on);
    if awake {
        app.keep_screen_on = !app.keep_screen_on;
    }
    let (y, time) = toggle(pen, y, id.with("time"), tr!("phone-play-flow-left"), tr!("phone-play-flow-left-why"), app.time_left);
    if time {
        app.time_left = !app.time_left;
    }
    let (y, handle) = toggle(pen, y, id.with("handle"), tr!("phone-play-flow-handle"), tr!("phone-play-flow-handle-why"), app.seek_knob_always);
    if handle {
        app.seek_knob_always = !app.seek_knob_always;
    }
    y
}

fn segments(app: &mut App) {
    app.sponsorblock = !app.sponsorblock;
    app.request_segments();
}

/// Only the right label changes. The seek preview still shows the destination.
pub(super) fn end(app: &mut App, pen: &mut Pen, right: f32, y: f32, at: f32, total: f32) {
    let id = Id::unique("m-player-time-left");
    let hit = Rect::from_center_size(pos2(right - 32.0, y + 6.0), vec2(96.0, 40.0));
    if total > 0.0 && pen.tap(id, hit).tapped {
        app.time_left = !app.time_left;
        super::haptic::play(Haptic::Step);
    }
    pen.write(pos2(right, y), Align::Max, Role::Small, &fmt_end(at, total, app.time_left), pen.look.ink3, 92.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{layout, listening, nav};
    use crate::backend::Req;
    use crate::model::Track;

    #[test]
    fn opting_in_checks_the_playing_video_and_leaves_album_songs_alone() {
        for video in [true, false] {
            let mut app = App::for_tests();
            app.play_songs = false;
            app.play_loose(vec![Track { video, id: "live".into(), duration: Some(200), ..Default::default() }], 0);
            assert!(!app.asked().iter().any(|r| matches!(r, Req::Segments { .. })));
            segments(&mut app);
            assert_eq!(video, app.asked().iter().any(|r| matches!(r, Req::Segments { video_id } if video_id == "live")));
            segments(&mut app);
            assert!(!app.sponsorblock && !app.asked().iter().any(|r| matches!(r, Req::Segments { .. })));
        }
    }

    #[test]
    fn selecting_crossfade_survives_back_and_the_time_tap_does_not_seek() {
        let mut app = App::for_tests();
        let (size, bars) = ([360.0, 640.0], crate::platform::get().insets());
        app.play_loose(vec![Track { id: "song".into(), duration: Some(200), ..Default::default() }], 0);
        app.set_np_open(true);
        listening::open(&mut app, listening::Page::Playback);
        let ctx = app.ctx.clone();
        let p = layout::places(layout::Room { w: size[0], h: size[1], top: bars.top, bottom: bars.bottom });
        for (i, pos) in [pos2(288.0, bars.top + 144.0), pos2(314.0, p.times + 3.0)].into_iter().enumerate() {
            let t = i as f64;
            for frame in 1..=24 {
                app.frame(size, t + frame as f64 / 30.0);
            }
            for (dt, pressed) in [(0.84, true), (0.88, false)] {
                let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                app.frame_with(size, t + dt, vec![egui::Event::PointerMoved(pos), button]);
            }
            if i == 0 {
                assert!(app.crossfade && nav::back(&mut app, &ctx));
                assert!(!listening::active(&app) && app.np_open);
            }
        }
        assert!(app.time_left && app.seek_drag.is_none() && app.mobile.landing.is_none());
    }
}
