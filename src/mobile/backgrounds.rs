//! The cover's light on the player and in Settings. Drift is a slow crop of the blur
//! the phone already has. It needs no new texture or render pass.

use std::time::Duration;

use egui::{Align, Color32, Id, Painter, Rect, Stroke, TextureId, pos2, vec2};

use super::super::{App, NpTab, shell, widgets};
use super::look::Role;
use super::pace::{Need, need};
use super::parts::{M, Pen};
use super::{draw, listening, motion_options, settings};
use crate::{platform, theme};

fn still(app: &App) -> bool {
    !motion_options::decorative(app)
}

fn live(app: &App) -> bool {
    !app.window_hidden && app.playing() && !app.buffering && !still(app) && !motion_options::blocked(app)
        && app.current().is_some() && app.shown_video().is_none() && platform::get().on_screen()
}

pub(super) fn player_live(app: &App) -> bool {
    app.np_open && app.np_tab == NpTab::Art && !app.mobile.menu_open && !listening::active(app)
        && live(app)
}

/// Keep the usual contrast at 100%. Above that, lift the light more gently,
/// especially on pale covers where the title needs its dark backing.
pub fn shade(app: &App) -> f32 {
    if app.flat_bg {
        return 0.0;
    }
    let base = draw::under(if app.dim_bright { app.art_brightness } else { 0.0 });
    let factor = app.bg_brightness;
    base * (factor.min(1.0) + 0.25 * (factor - 1.0).max(0.0))
}

#[derive(Default, Clone, Copy)]
struct Drift {
    last: f64,
    phase: f32,
}

impl Drift {
    fn step(&mut self, now: f64, speed: f32) -> Rect {
        // A pause, a hidden window or a panel over the player freezes its clock.
        let elapsed = (now - self.last).clamp(0.0, 0.12) as f32;
        self.last = now;
        self.phase += speed * 0.32 * elapsed;
        let centre = pos2(0.5 + 0.15 * self.phase.sin(), 0.5 + 0.15 * (self.phase * 0.7).cos());
        Rect::from_center_size(centre, vec2(0.68, 0.68))
    }
}

pub struct Light {
    crop: Option<Rect>,
    pulse: f32,
}

impl Light {
    pub fn paint(&self, painter: &Painter, tex: TextureId, rect: Rect, shade: f32) {
        if shade > 0.0 {
            let tint = theme::with_alpha(Color32::WHITE, shade * self.pulse);
            if let Some(uv) = self.crop {
                painter.image(tex, rect, uv, tint);
            } else {
                draw::blur(painter, tex, rect, tint);
            }
        }
    }
}

fn sample(app: &App, pen: &Pen, preview: bool) -> Light {
    let mut light = Light { crop: None, pulse: 1.0 };
    if app.flat_bg || !(app.anim_bg || app.reactive_bg) || app.mobile.light.is_none() || still(app) {
        return light;
    }
    let active = if preview { listening::active(app) && live(app) } else { player_live(app) };
    let ctx = pen.ui.ctx();
    if app.anim_bg {
        let id = Id::unique(("m-light-drift", preview));
        light.crop = Some(ctx.data_mut(|d| {
            let mut drift = d.get_temp::<Drift>(id).unwrap_or_default();
            let part = drift.step(pen.now, if active { app.bg_speed } else { 0.0 });
            d.insert_temp(id, drift);
            part
        }));
    }
    if active {
        if app.reactive_bg {
            let strength = draw::smooth(0.03, 0.75, app.audio.status.level());
            light.pulse = 0.72 + strength * 0.28;
        }
        // A slow drift needs fewer updates than a beat. Neither asks for high refresh.
        let ms = if app.reactive_bg { 42 } else { 84 };
        need(ctx, Need::In(Duration::from_millis(ms)), "cover light");
    }
    light
}

pub fn light(app: &App, pen: &Pen) -> Light {
    sample(app, pen, false)
}

fn preview(app: &App, pen: &Pen, y: f32) -> f32 {
    let Some(song) = app.current() else { return y };
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 100.0));
    if pen.ui.is_rect_visible(rect) {
        let painter = pen.ui.painter();
        let look = &pen.look;
        painter.rect_filled(rect, 24.0, look.ground);
        if !app.flat_bg && let Some((_, tex)) = app.mobile.light.as_ref().filter(|(of, _)| of == &song.id) {
            let light = sample(app, pen, true);
            let uv = light.crop.unwrap_or(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
            let tint = theme::with_alpha(Color32::WHITE, shade(app) * light.pulse);
            widgets::paint_squircle_image(painter, tex.id(), rect, 24.0, uv, tint);
        }
        let (x, width) = (rect.left() + M, rect.width() - 2.0 * M);
        pen.write(pos2(x, y + 36.0), Align::Min, Role::Heading, &song.title, look.ink, width);
        pen.write(pos2(x, y + 66.0), Align::Min, Role::Body, &song.artist_line(), look.ink2, width);
    }
    rect.bottom() + 10.0
}

const COLOURS: [Color32; 6] = [
    Color32::BLACK, Color32::from_rgb(28, 29, 34), Color32::from_rgb(17, 33, 54),
    Color32::from_rgb(16, 43, 41), Color32::from_rgb(43, 25, 55), Color32::from_rgb(55, 28, 34),
];

fn colours(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let unit = (pen.wide() - 2.0 * M) / COLOURS.len() as f32;
    let picked = shell::base_color(app);
    for (i, c) in COLOURS.into_iter().enumerate() {
        let at = pos2(pen.left + M + unit * (i as f32 + 0.5), y + 28.0);
        let tap = pen.tap(id.with(i), Rect::from_center_size(at, vec2(unit, 52.0)));
        let r = 18.0 - 1.5 * tap.press;
        let painter = pen.ui.painter();
        painter.circle_filled(at, r, c);
        painter.circle_stroke(at, r, Stroke::new(1.0, pen.look.rule));
        if c == picked {
            painter.circle_stroke(at, r + 3.0, Stroke::new(2.0, pen.look.ink));
        }
        if tap.tapped {
            app.flat_color = Some(c);
            super::haptic::play(platform::Haptic::Step);
        }
    }
    y + 60.0
}

fn adjust(pen: &mut Pen, y: f32, id: Id, label: &str, value: &mut f32, bounds: (f32, f32, f32)) -> f32 {
    let (min, max, step) = bounds;
    let text = format!("{:.0}%", *value * 100.0);
    let (end, change) = listening::adjust(pen, y, id, label, &text, *value > min, *value < max);
    if change != 0 {
        *value = (((*value / step).round() + change as f32) * step).clamp(min, max);
    }
    end
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-background");
    let mut y = preview(app, pen, y);
    let toggle = |pen: &mut Pen, y, key, label: &str, why: &str, on: &mut bool| {
        let (end, tap) = settings::toggle(pen, y, id.with(key), label, why, *on);
        if tap {
            *on = !*on;
        }
        end
    };
    y = toggle(pen, y, "flat", tr!("settings-flat-background"), tr!("phone-play-bg-flat"), &mut app.flat_bg);
    if app.flat_bg {
        y = colours(app, pen, y, id.with("colour"));
    } else {
        y = toggle(pen, y, "dim", tr!("settings-dim-bright-covers"), tr!("phone-play-bg-dim"), &mut app.dim_bright);
        y = adjust(pen, y, id.with("light"), tr!("settings-background-brightness"), &mut app.bg_brightness, shell::BG_BRIGHTNESS);
        y = toggle(pen, y, "animate", tr!("settings-animated-background"), tr!("phone-play-bg-drift"), &mut app.anim_bg);
        if app.anim_bg {
            y = adjust(pen, y, id.with("speed"), tr!("settings-background-speed"), &mut app.bg_speed, shell::BG_SPEED);
        }
        y = toggle(pen, y, "pulse", tr!("settings-pulse-with-the-music"), tr!("phone-play-bg-pulse"), &mut app.reactive_bg);
    }
    y = toggle(pen, y, "bars", tr!("settings-visualizer"), tr!("phone-play-bg-bars"), &mut app.visualizer);
    if still(app) && (app.visualizer || (!app.flat_bg && (app.anim_bg || app.reactive_bg))) {
        let why = motion_options::pause_reason().unwrap_or_else(|| tr!("phone-play-bg-still"));
        y += 14.0 + pen.lines(pos2(pen.left + M, y + 14.0), Align::Min, Role::Body, why, pen.look.ink3, pen.wide() - M * 2.0, usize::MAX);
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::nav;
    use crate::ui::testing::Memory;

    #[test]
    fn a_long_pause_freezes_the_crop_and_never_exposes_an_edge() {
        let mut drift = Drift::default();
        for i in 1..900 {
            let crop = drift.step(i as f64 * 0.1, shell::BG_SPEED.1);
            assert!(crop.min.x >= 0.0 && crop.min.y >= 0.0 && crop.max.x <= 1.0 && crop.max.y <= 1.0);
        }
        let at = drift.step(90.0, 1.0);
        assert_eq!(drift.step(3600.0, 0.0), at);
    }

    #[test]
    fn flat_colour_and_cover_settings_survive_reopening_the_app() {
        let mut app = App::for_tests();
        let size = [360.0, 640.0];
        let ctx = app.ctx.clone();
        app.art_brightness = 1.0;
        assert_eq!(shade(&app), draw::under(1.0));
        app.bg_brightness = 2.0;
        assert!(shade(&app) > draw::under(1.0) && shade(&app) < 0.4);
        app.flat_bg = true;
        app.flat_color = Some(COLOURS[2]);
        app.bg_speed = 2.5;
        app.anim_bg = true;
        assert_eq!(shade(&app), 0.0);
        listening::open(&mut app, listening::Page::Background);
        app.frame(size, 0.1);
        assert!(nav::back(&mut app, &ctx));
        let mut memory = Memory::default();
        app.save_to(&mut memory);
        let restored = App::for_tests_with(&memory);
        assert!(restored.flat_bg && restored.anim_bg);
        assert_eq!(shell::base_color(&restored), COLOURS[2]);
        assert_eq!((restored.bg_speed, restored.bg_brightness), (2.5, 2.0));
    }
}
