//! One transition can be heard at a time. Crossfade keeps the gapless
//! preference underneath it, as it does on the desktop.

use egui::{Align, Id, Rect, Shape, Stroke, pos2, vec2};

use super::super::{App, CROSSFADE_MAX, widgets};
use super::listening;
use super::look::Role;
use super::motion::Feel;
use super::parts::{M, Pen};
use super::settings::toggle;
use crate::audio::CrossfadeStyle;
use crate::platform::Haptic;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode { Standard, Gapless, Crossfade }

impl Mode {
    const ALL: [Self; 3] = [Self::Standard, Self::Gapless, Self::Crossfade];

    fn active(app: &App) -> Self {
        if app.crossfade { Self::Crossfade } else if app.gapless { Self::Gapless } else { Self::Standard }
    }

    fn set(self, app: &mut App) {
        if self != Self::Crossfade && app.gapless != (self == Self::Gapless) {
            app.gapless = self == Self::Gapless;
            app.set_gapless();
        }
        if app.crossfade != (self == Self::Crossfade) {
            app.crossfade = self == Self::Crossfade;
            app.set_crossfade();
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Standard => tr!("phone-play-flow-normal"),
            Self::Gapless => tr!("phone-play-flow-gapless"),
            Self::Crossfade => tr!("phone-play-flow-blend"),
        }
    }

    fn why(self) -> &'static str {
        match self {
            Self::Standard => tr!("phone-play-flow-normal-why"),
            Self::Gapless => tr!("settings-gapless-playback-desc"),
            Self::Crossfade => tr!("settings-crossfade-songs-desc"),
        }
    }
}

fn length(app: &mut App, delta: i32) {
    let seconds = app.crossfade_secs.saturating_add_signed(delta).clamp(1, CROSSFADE_MAX);
    if seconds != app.crossfade_secs {
        app.crossfade_secs = seconds;
        app.set_crossfade();
    }
}

/// Short labels keep the three choices side by side, like the player's speeds.
fn choose<T: Copy + Eq>(pen: &mut Pen, y: f32, id: Id, current: T, options: [T; 3], label: fn(T) -> &'static str) -> Option<T> {
    let r = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 52.0));
    if !pen.sees(r) {
        return None;
    }
    let look = pen.look.clone();
    pen.raised(r, 24.0, 0.0);
    let w = (r.width() - 8.0) / options.len() as f32;
    let active = options.iter().position(|v| *v == current).unwrap_or_default();
    let at = pen.touch.glide(pen.ui.ctx(), id.with("choice"), active as f32, Feel::LINE);
    let cell = |i: f32| Rect::from_min_size(r.min + vec2(4.0 + w * i, 0.0), vec2(w, r.height()));
    let lit = cell(at).shrink2(vec2(0.0, 4.0));
    pen.ui.painter().add(Shape::convex_polygon(widgets::squircle(lit, 20.0), look.ink, Stroke::NONE));
    let mut picked = None;
    for (i, v) in options.into_iter().enumerate() {
        let rect = cell(i as f32);
        let k = 1.0 - (at - i as f32).abs().min(1.0);
        pen.write(rect.center(), Align::Center, Role::Small, label(v), theme::lerp_color(look.ink2, look.canvas, k), w - 8.0);
        if pen.tap(id.with(i), rect).tapped && v != current {
            super::haptic::play(Haptic::Step);
            picked = Some(v);
        }
    }
    picked
}

fn why(pen: &Pen, y: f32, text: &str) -> f32 {
    y + 12.0 + pen.lines(pos2(pen.left + M, y + 12.0), Align::Min, Role::Body, text, pen.look.ink3, pen.wide() - M * 2.0, 4)
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-transitions");
    let y = pen.heading(y, id, tr!("phone-play-flow-between"), None, None).0;
    if let Some(mode) = choose(pen, y, id, Mode::active(app), Mode::ALL, Mode::label) {
        mode.set(app);
    }
    let y = why(pen, y + 52.0, Mode::active(app).why()) + 8.0;
    let k = pen.touch.glide(pen.ui.ctx(), id.with("expand"), if app.crossfade { 1.0 } else { 0.0 }, Feel::LINE).clamp(0.0, 1.0);
    if k <= 0.0 {
        return y;
    }
    // Let the lower rows slide out of the way. Only visible controls take a tap.
    let clip = pen.ui.clip_rect();
    let alpha = pen.ui.opacity();
    let height = pen.ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(230.0);
    pen.ui.set_clip_rect(clip.intersect(Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), height * k))));
    pen.ui.set_opacity(alpha * k);
    let end = crossfade(app, pen, id, y);
    pen.ui.set_opacity(alpha);
    pen.ui.set_clip_rect(clip);
    pen.ui.ctx().data_mut(|d| d.insert_temp(id, end - y));
    y + (end - y) * k
}

fn crossfade(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let seconds = app.crossfade_secs;
    let value = tr!("ui-duration-seconds", seconds = seconds);
    let (y, delta) = listening::adjust(pen, y, id.with("length"), tr!("settings-crossfade-length"), &value, seconds > 1, seconds < CROSSFADE_MAX);
    length(app, delta);
    pen.write(pos2(pen.left + M, y + 19.0), Align::Min, Role::Row, tr!("settings-crossfade-style"), pen.look.ink, pen.wide() - M * 2.0);
    if let Some(style) = choose(pen, y + 42.0, id.with("style"), app.crossfade_style, CrossfadeStyle::ALL, CrossfadeStyle::label) {
        app.crossfade_style = style;
        app.audio.set_crossfade_style(style);
    }
    let detail = match app.crossfade_style {
        CrossfadeStyle::Linear => tr!("phone-play-flow-linear"),
        CrossfadeStyle::Smooth => tr!("phone-play-flow-smooth"),
        CrossfadeStyle::BassSwap => tr!("phone-play-flow-bass"),
    };
    let y = why(pen, y + 94.0, detail) + 4.0;
    let (end, tapped) = toggle(pen, y, id.with("skips"), tr!("phone-play-flow-skips"), tr!("settings-crossfade-when-skipping-desc"), app.crossfade_skips);
    if tapped {
        app.crossfade_skips = !app.crossfade_skips;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::testing::Memory;

    #[test]
    fn a_single_active_transition_and_shared_preferences() {
        let mut app = App::for_tests();
        Mode::Gapless.set(&mut app);
        Mode::Crossfade.set(&mut app);
        assert!(app.gapless && app.crossfade);
        assert_eq!(Mode::active(&app), Mode::Crossfade);
        length(&mut app, 100);
        assert_eq!(app.crossfade_secs, CROSSFADE_MAX);
        length(&mut app, -100);
        assert_eq!(app.crossfade_secs, 1);
        length(&mut app, 1);
        app.crossfade_style = CrossfadeStyle::BassSwap;
        app.crossfade_skips = true;
        let mut settings = Memory::default();
        app.save_to(&mut settings);
        let mut loaded = App::for_tests_with(&settings);
        assert_eq!(Mode::active(&loaded), Mode::Crossfade);
        assert!(loaded.gapless && loaded.crossfade_skips);
        assert_eq!(loaded.crossfade_secs, 2);
        assert_eq!(loaded.crossfade_style, CrossfadeStyle::BassSwap);
        Mode::Standard.set(&mut loaded);
        assert!(!loaded.gapless && !loaded.crossfade);
        Mode::Gapless.set(&mut loaded);
        assert!(loaded.gapless && !loaded.crossfade);
    }
}
