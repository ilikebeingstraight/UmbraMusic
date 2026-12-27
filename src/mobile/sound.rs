//! The equalizer: its presets, and the curve that a finger draws over the ten bands. A page of the
//! settings, and with the speed a sheet over the player.

use egui::{Align, Color32, Id, Rect, Stroke, pos2, vec2};

use super::super::{App, pages, widgets};
use super::layout::{self, PRESETS, SPEED, SWITCH};
use super::look::Role;
use super::menu::speed;
use super::motion::Feel;
use super::owner::Kind;
use super::parts::{M, Pen};
use super::settings;
use crate::audio::eq::{self, BANDS, MAX_DB};
use crate::platform::Haptic;
use crate::theme;

const LABELS: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

/// The name of what's set.
pub fn preset(app: &App) -> &'static str {
    eq::preset_name(&app.eq_gains).map_or(tr!("settings-custom"), pages::eq_preset_label)
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-sound");
    let y = settings::head(app, pen, id, at, tr!("settings-equalizer"));
    let (mut y, tapped) = settings::toggle(pen, y, id.with("on"), tr!("settings-equalizer"), tr!("phone-equalizer-why"), app.eq_on);
    if tapped {
        app.eq_on = !app.eq_on;
        app.set_eq();
    }
    y = bands(app, pen, y + 10.0, id.with("bands"), layout::BANDS) + 22.0;
    // The presets, as many to a line as fit.
    let mut x = pen.left + M;
    for (i, (name, gains)) in eq::PRESETS.iter().enumerate() {
        let label = pages::eq_preset_label(name);
        let w = pen.pill_width(label);
        if x + w > pen.right - M && x > pen.left + M {
            (x, y) = (pen.left + M, y + 58.0);
        }
        if pen.pill(id.with(("preset", i)), x, y, label, app.eq_on && app.eq_gains == *gains).0 {
            super::haptic::play(Haptic::Confirm);
            // Picking one is asking for it.
            (app.eq_on, app.eq_gains) = (true, *gains);
            app.set_eq();
        }
        x += w + 10.0;
    }
    y += 48.0 + 20.0;
    let (end, tapped) = settings::toggle(pen, y, id.with("clip"), tr!("settings-prevent-clipping"), tr!("settings-prevent-clipping-desc"), app.eq_no_clip);
    if tapped {
        app.eq_no_clip = !app.eq_no_clip;
        app.set_eq();
    }
    end
}

// ---- over the player

const SPEEDS: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
/// What's set, in a word or two; nothing when songs sound as they are.
pub fn now(app: &App) -> String {
    let mut all = Vec::new();
    if speed(app) != 1.0 {
        all.push(pages::times(speed(app)));
    }
    if app.eq_on {
        all.push(preset(app).to_owned());
    }
    all.join(" \u{2022} ")
}

/// Heard at once, so the sheet stays until it's closed.
pub fn sheet(app: &mut App, pen: &mut Pen, y: f32, high: f32) -> bool {
    let id = Id::unique("m-sound-sheet");
    let (left, wide, look) = (pen.left + M, pen.wide() - 2.0 * M, pen.look.clone());
    pen.write(pos2(left, y + 14.0), Align::Min, Role::Row, tr!("settings-speed"), look.ink, wide);
    speeds(app, pen, Rect::from_min_size(pos2(left, y + 32.0), vec2(wide, 48.0)), id.with("speed"));
    let row = |i: f32| Rect::from_min_size(pos2(pen.left, y + SPEED + i * SWITCH), vec2(pen.wide(), SWITCH));
    let (pitch, equalizer) = (row(0.0), row(1.0));
    if pen.switch(id.with("pitch"), pitch, M, tr!("settings-keep-pitch"), tr!("phone-keep-pitch-why"), app.keep_pitch) {
        app.keep_pitch = !app.keep_pitch;
    }
    let what = if app.eq_on { preset(app) } else { tr!("phone-equalizer-off") };
    if pen.switch(id.with("eq"), equalizer, M, tr!("settings-equalizer"), what, app.eq_on) {
        app.eq_on = !app.eq_on;
        app.set_eq();
    }
    if app.eq_on {
        shelf(app, pen, equalizer.bottom() + 2.0, id.with("shelf"));
        bands(app, pen, equalizer.bottom() + PRESETS, id.with("bands"), high);
    }
    false
}

/// One bar with all the speeds, the one that's set lit.
fn speeds(app: &mut App, pen: &mut Pen, rect: Rect, id: Id) {
    let (look, ctx) = (pen.look.clone(), pen.ui.ctx().clone());
    pen.raised(rect, 22.0, 0.0);
    let now = speed(app);
    let wide = (rect.width() - 8.0) / SPEEDS.len() as f32;
    let x = |i: f32| rect.left() + 4.0 + wide * i;
    // A speed of the PC's own, between two of these, lights none.
    let on = SPEEDS.iter().position(|v| (v - now).abs() < 0.001);
    let at = pen.touch.glide(&ctx, id.with("x"), on.unwrap_or(2) as f32, Feel::LINE);
    if on.is_some() {
        let lit = Rect::from_min_size(pos2(x(at), rect.top() + 4.0), vec2(wide, rect.height() - 8.0));
        pen.ui.painter().add(egui::Shape::convex_polygon(widgets::squircle(lit, 18.0), look.ink, Stroke::NONE));
    }
    for (i, v) in SPEEDS.into_iter().enumerate() {
        let part = Rect::from_min_size(pos2(x(i as f32), rect.top()), vec2(wide, rect.height()));
        // The number turns dark as the white slides under it.
        let k = if on.is_some() { 1.0 - (at - i as f32).abs().min(1.0) } else { 0.0 };
        pen.write(part.center(), Align::Center, Role::Body, &pages::times(v), theme::lerp_color(look.ink2, look.canvas, k), wide);
        if pen.tap(id.with(i), part).tapped && on != Some(i) {
            super::haptic::play(Haptic::Step);
            super::effects::speed_preset(app, v);
        }
    }
}

/// The presets side by side, moved by the finger.
fn shelf(app: &mut App, pen: &mut Pen, y: f32, id: Id) {
    const HIGH: f32 = 48.0;
    let view = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), HIGH));
    let wide = eq::PRESETS.map(|(name, _)| pen.pill_width(pages::eq_preset_label(name)));
    let len = wide.iter().sum::<f32>() + 8.0 * (wide.len() - 1) as f32 + 2.0 * M;
    let ctx = pen.ui.ctx().clone();
    let at = pen.touch.roll(&ctx, id, view, pen.layer, true, Some(len), 0.0);
    let mut x = pen.left + M - at;
    for (i, (name, gains)) in eq::PRESETS.iter().enumerate() {
        if x < pen.right && x + wide[i] > pen.left && pen.pill(id.with(i), x, y, pages::eq_preset_label(name), app.eq_gains == *gains).0 {
            super::haptic::play(Haptic::Step);
            app.eq_gains = *gains;
            app.set_eq();
        }
        x += wide[i] + 8.0;
    }
}

/// The ten bands. A finger sets the one it's on, and those it goes over.
fn bands(app: &mut App, pen: &mut Pen, y: f32, id: Id, high: f32) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, high));
    if !pen.sees(rect) {
        return rect.bottom();
    }
    let look = pen.look.clone();
    pen.raised(rect, 28.0, 0.0);
    let pad = (high * 0.21).clamp(34.0, 46.0);
    let (top, bottom) = (rect.top() + pad, rect.bottom() - pad);
    let (mid, half) = ((top + bottom) / 2.0, (bottom - top) / 2.0);
    let step = (rect.width() - 20.0) / BANDS.len() as f32;
    let x_of = |i: f32| rect.left() + 10.0 + step * (i + 0.5);
    let y_of = |db: f32| mid - db / MAX_DB * half;
    if app.eq_on {
        pen.touch.zone(id, rect.intersect(pen.ui.clip_rect()), pen.layer, Kind::Handle);
        if let Some(d) = pen.touch.drag(id) {
            let band = |x: f32| (((x - rect.left() - 10.0) / step).floor().max(0.0) as usize).min(BANDS.len() - 1);
            // Half a decibel at a time, and level is easy to find.
            let db = ((mid - d.at.y) / half * MAX_DB * 2.0).round() / 2.0;
            let db = if db.abs() < 1.0 { 0.0 } else { db.clamp(-MAX_DB, MAX_DB) };
            let (a, b) = (band(d.at.x - d.by.x), band(d.at.x));
            let was = app.eq_gains;
            app.eq_gains[a.min(b)..=a.max(b)].fill(db);
            if was != app.eq_gains {
                if db == 0.0 {
                    super::haptic::play(Haptic::Past);
                }
                app.set_eq();
            }
        }
    }
    let fade = if app.eq_on { 1.0 } else { 0.4 };
    let (ink, ink3) = (theme::with_alpha(look.ink, fade), theme::with_alpha(look.ink3, fade));
    let p = pen.ui.painter().clone();
    p.line_segment([pos2(x_of(-0.3), mid), pos2(x_of(9.3), mid)], Stroke::new(1.0, look.rule));
    // What it does to the sound, between the bands too.
    let db_at = eq::response(&app.eq_gains);
    let curve = (0..=120).map(|k| {
        let i = 9.0 * k as f32 / 120.0;
        pos2(x_of(i), y_of(db_at(BANDS[0] * 2f32.powf(i))).clamp(rect.top() + 6.0, rect.bottom() - 6.0))
    });
    p.add(egui::Shape::line(curve.collect(), Stroke::new(2.0, theme::with_alpha(look.ink2, 0.55 * fade))));
    for (i, db) in app.eq_gains.iter().enumerate() {
        let at = pos2(x_of(i as f32), y_of(*db));
        p.line_segment([pos2(at.x, mid), at], Stroke::new(3.0, theme::with_alpha(look.ink, 0.28 * fade)));
        p.circle_filled(at, 7.0, if app.eq_on { Color32::WHITE } else { theme::lerp_color(look.raised, look.ink3, 0.6) });
        pen.write(pos2(at.x, rect.bottom() - 20.0), Align::Center, Role::Label, LABELS[i], ink3, step);
        let shown = if *db == 0.0 { "0".to_owned() } else { format!("{}{}", if *db > 0.0 { "+" } else { "\u{2212}" }, db.abs()) };
        pen.write(pos2(at.x, rect.top() + 20.0), Align::Center, Role::Label, &shown, if *db == 0.0 { ink3 } else { ink }, step);
    }
    rect.bottom()
}
