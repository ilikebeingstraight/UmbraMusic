//! Fine adjustments to this listening session, then loudness and headphones.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, pages, shell};
use super::listening::adjust;
use super::look::Role;
use super::motion::Feel;
use super::parts::{M, Pen};
use super::{haptic, settings};
use crate::audio::{Normalize, reverb::RoomSize, stereo::Crossfeed, tempo};
use crate::platform::Haptic;
use crate::theme;

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-effects");
    let y = session(app, pen, y, id.with("session")) + 28.0;
    let y = loudness(app, pen, y, id.with("level")) + 28.0;
    headphones(app, pen, y, id.with("output"))
}

fn note(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink3, pen.wide() - 2.0 * M, usize::MAX)
}

/// Keep every label readable, splitting a long row into pairs or single options.
fn columns(count: usize, available: f32, widest: f32) -> usize {
    (1..=count).rev().find(|&n| count.is_multiple_of(n) && available / n as f32 >= (widest + 14.0).max(48.0)).unwrap_or(1)
}

pub(super) fn choose<T: Copy + Eq>(pen: &mut Pen, y: f32, id: Id, current: &mut T, choices: &[T], label: fn(T) -> &'static str) -> f32 {
    let l = pen.look.clone();
    let w = pen.wide() - 2.0 * M - 8.0;
    let widest = choices.iter().map(|&v| pen.text(Role::Body, label(v), l.ink, f32::INFINITY).size().x).fold(0.0, f32::max);
    let cols = columns(choices.len(), w, widest);
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(w + 8.0, 48.0 * (choices.len() / cols) as f32 + 8.0));
    if !pen.sees(rect) {
        return rect.bottom();
    }
    let cell = vec2(w / cols as f32, 48.0);
    let corner = |i: usize| vec2((i % cols) as f32, (i / cols) as f32);
    let left = rect.min + vec2(4.0, 4.0);
    let selected = choices.iter().position(|v| v == current).unwrap_or_default();
    let target = corner(selected);
    let ctx = pen.ui.ctx().clone();
    let at = vec2(pen.touch.glide(&ctx, id.with("x"), target.x, Feel::LINE), pen.touch.glide(&ctx, id.with("y"), target.y, Feel::LINE));
    let lit = Rect::from_min_size(left + cell * at, cell);
    pen.raised(rect, 24.0, 0.0);
    pen.ui.painter().rect_filled(lit, 20.0, l.ink);
    for (i, &v) in choices.iter().enumerate() {
        let part = Rect::from_min_size(left + cell * corner(i), cell);
        let k = 1.0 - (corner(i) - at).length().min(1.0);
        pen.write(part.center(), Align::Center, Role::Body, label(v), theme::lerp_color(l.ink2, l.canvas, k), cell.x - 8.0);
        if pen.tap(id.with(i), part).tapped && *current != v {
            haptic::play(Haptic::Step);
            *current = v;
        }
    }
    rect.bottom()
}

/// The 1× preset restores the speed alone, even when the song is in another key.
pub(super) fn speed_preset(app: &mut App, speed: f32) {
    if app.jam.active() {
        app.toast(pages::tempo_in_jam());
        return;
    }
    app.speed = speed.clamp(tempo::MIN_SPEED, tempo::MAX_SPEED);
    app.tempo_on = app.tempo_changed();
    app.sync_tempo();
    crate::platform::get().tempo(app.speed);
}

fn step(speed: f32, delta: i32) -> f32 {
    (((speed * 20.0).round() + delta as f32) / 20.0).clamp(tempo::MIN_SPEED, tempo::MAX_SPEED)
}

fn session(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let jam = app.jam.active();
    let reset = (!jam && app.tempo_changed()).then(|| tr!("ui-back-normal"));
    let (y, tapped) = pen.heading(y + 8.0, id, tr!("phone-play-fx-session"), None, reset);
    if jam {
        return note(pen, y, pages::tempo_in_jam());
    }
    if tapped {
        (app.transpose, app.reverb) = (0, 0);
        speed_preset(app, 1.0);
        haptic::play(Haptic::Confirm);
    }
    let y = note(pen, y - 6.0, tr!("phone-play-fx-session-why")) + 8.0;
    let speed = app.speed;
    let (y, delta) = adjust(pen, y, id.with("speed"), tr!("settings-speed"), &pages::times(speed), speed > tempo::MIN_SPEED, speed < tempo::MAX_SPEED);
    if delta != 0 {
        speed_preset(app, step(speed, delta));
    }
    let (y, tapped) = settings::toggle(pen, y, id.with("pitch"), tr!("settings-keep-pitch"), tr!("phone-keep-pitch-why"), app.keep_pitch);
    if tapped {
        app.keep_pitch = !app.keep_pitch;
        app.sync_tempo();
    }
    let low = tempo::lowest_semitones(app.speed, app.keep_pitch);
    let (y, delta) = adjust(pen, y, id.with("key"), tr!("settings-transpose"), &pages::semitones(app.transpose), app.transpose > low, app.transpose < tempo::MAX_SEMITONES);
    if delta != 0 {
        app.transpose = (app.transpose + delta).clamp(low, tempo::MAX_SEMITONES);
        app.tempo_on = app.tempo_changed();
        app.sync_tempo();
    }
    let y = note(pen, y, tr!("settings-transpose-desc")) + 12.0;
    let (y, delta) = adjust(pen, y, id.with("reverb"), tr!("phone-play-reverb-amount"), &format!("{}%", app.reverb), app.reverb > 0, app.reverb < 100);
    if delta != 0 {
        app.reverb = (i32::from(app.reverb) + 5 * delta).clamp(0, 100) as u8;
        app.tempo_on = app.tempo_changed();
        app.sync_tempo();
    }
    let before = app.reverb_room;
    let y = choose(pen, y + 6.0, id.with("room"), &mut app.reverb_room, &RoomSize::ALL, RoomSize::label);
    if before != app.reverb_room {
        app.sync_tempo();
    }
    y
}

fn loudness(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let y = pen.heading(y, id, tr!("settings-volume-normalization"), None, None).0;
    let before = app.normalize;
    let levels = [Normalize::Off, Normalize::Quiet, Normalize::Normal, Normalize::Loud];
    let y = choose(pen, y, id, &mut app.normalize, &levels, Normalize::label);
    if before != app.normalize {
        app.audio.set_normalize(app.normalize);
    }
    let y = note(pen, y + 12.0, tr!("phone-play-fx-levels"));
    if app.current().is_some() && let Some(s) = shell::normalization_note(app) {
        return note(pen, y + 4.0, &s);
    }
    y
}

fn headphones(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let before = app.stereo;
    let y = pen.heading(y, id, tr!("phone-play-fx-output"), None, None).0 - 8.0;
    let (y, tapped) = settings::toggle(pen, y, id.with("mono"), tr!("settings-mono-audio"), tr!("phone-play-fx-mono"), app.stereo.mono);
    if tapped {
        app.stereo.mono = !app.stereo.mono;
    }
    let b = app.stereo.balance;
    let side = match b {
        0 => tr!("settings-centre").to_owned(),
        v if v < 0 => format!("L {}", -v),
        v => format!("R {v}"),
    };
    let (y, delta) = adjust(pen, y, id.with("balance"), tr!("settings-balance"), &side, b > -100, b < 100);
    app.stereo.balance = (i32::from(b) + 5 * delta).clamp(-100, 100) as i8;
    let y = if app.stereo.mono {
        note(pen, y + 12.0, tr!("phone-play-fx-mono-feed"))
    } else {
        let y = pen.heading(y + 24.0, id.with("crossfeed"), tr!("settings-headphone-crossfeed"), None, None).0;
        let y = choose(pen, y, id.with("feed"), &mut app.stereo.crossfeed, &Crossfeed::ALL, Crossfeed::label);
        note(pen, y + 12.0, tr!("phone-play-fx-crossfeed"))
    };
    if app.stereo != before {
        app.audio.set_stereo(app.stereo);
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precise_steps_land_on_normal_speed_and_stay_in_range() {
        let mut v = tempo::MIN_SPEED;
        for i in 1..=30 {
            v = step(v, 1);
            assert_eq!(v, (10 + i) as f32 / 20.0);
        }
        assert_eq!(step(v, 1), tempo::MAX_SPEED);
        assert_eq!(step(tempo::MIN_SPEED, -1), tempo::MIN_SPEED);
    }

    #[test]
    fn speed_presets_keep_reverb_and_only_permitted_pitch() {
        let mut app = App::for_tests();
        app.transpose = -12;
        app.reverb = 30;
        speed_preset(&mut app, 1.5);
        assert_eq!(app.audio.status.speed(), 1.5);
        assert_eq!(app.transpose, -5);
        speed_preset(&mut app, 1.0);
        assert!(app.tempo_on && app.reverb == 30 && app.transpose == -5);
        assert_eq!(app.audio.status.speed_arc().pitch(), tempo::pitch_ratio(-5));
        (app.transpose, app.reverb) = (0, 0);
        speed_preset(&mut app, 1.0);
        assert!(!app.tempo_on);
    }

    #[test]
    fn choices_give_wide_labels_more_room() {
        assert_eq!(columns(4, 312.0, 58.0), 4);
        assert_eq!(columns(4, 312.0, 82.0), 2);
        assert_eq!(columns(3, 312.0, 124.0), 1);
        assert_eq!(columns(3, 432.0, 124.0), 3);
    }
}
