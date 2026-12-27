//! The same presets, appearance and accent as the desktop theme picker.

use egui::{Align, Color32, Id, Rect, Stroke, pos2, vec2};

use super::super::{AccentSource, App};
use super::look::Role;
use super::owner::Kind;
use super::parts::{Icon, M, Pen};
use super::{library, settings};
use crate::theme::{self, Appearance, icon};

pub(super) fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let key = Id::unique("m-appearance");
    let mut y = settings::head(app, pen, key, at, tr!("settings-appearance"));
    let labels = Appearance::ALL.map(Appearance::label);
    let on = Appearance::ALL.iter().position(|a| a == &app.appearance).unwrap_or_default();
    if let Some(i) = library::chips(pen, y, key.with("mode"), &labels, on) {
        app.appearance = Appearance::ALL[i];
        if matches!(app.accent_source, AccentSource::File) && theme::file_light().is_some() {
            app.accent_source = AccentSource::Theme;
        }
    }
    y = pen.heading(y + 72.0, key, tr!("settings-accent-colour"), None, None).0;
    let labels = [tr!("ui-theme"), tr!("settings-custom")];
    let on = match app.accent_source {
        AccentSource::Theme => 0,
        AccentSource::Custom(_) => 1,
        _ => usize::MAX,
    };
    let base = app.base_accent();
    if let Some(i) = library::chips(pen, y, key.with("source"), &labels, on) {
        app.accent_source = if i == 0 { AccentSource::Theme } else { AccentSource::Custom(base) };
    }
    let dot = pos2(pen.right - M - 17.0, y + 24.0);
    pen.ui.painter().circle(dot, 15.0, base, Stroke::new(1.0, pen.look.rule));
    y += 54.0;
    if let AccentSource::Custom(c) = &mut app.accent_source {
        y = picker(pen, key, y, c);
    }
    let (end, tapped) = settings::toggle(pen, y, key.with("controls"), tr!("settings-accent-coloured-controls"), tr!("phone-lib-control-colour"), app.accent_controls);
    if tapped {
        app.accent_controls = !app.accent_controls;
    }
    y = super::launcher::entry(app, pen, end + 12.0);
    y = pen.heading(y + 20.0, key.with("themes"), tr!("settings-themes"), None, None).0;
    y = super::themes::entry(app, pen, y);
    presets(app, pen, key, y + 10.0)
}

/// Taps jump to a value, horizontal motion fine tunes it. Vertical motion
/// belongs to the page even when it starts on a colour.
fn picker(pen: &mut Pen, key: Id, mut y: f32, c: &mut Color32) -> f32 {
    let mut rgb = [c.r(), c.g(), c.b()];
    for (i, label) in ["R", "G", "B"].into_iter().enumerate() {
        let mid = y + 24.0;
        let x = pen.left + M;
        let r = Rect::from_min_max(pos2(x + 24.0, y), pos2(pen.right - M - 44.0, y + 48.0));
        y += 48.0;
        if !pen.sees(r) {
            continue;
        }
        let id = key.with(("rgb", i));
        pen.touch.zone(id, r, pen.layer, Kind::Shelf);
        let tap = pen.tap(id, r);
        let p = pen.touch.drag(id).map(|d| d.at).or_else(|| if tap.tapped { pen.ui.input(|v| v.pointer.interact_pos()) } else { None });
        if let Some(p) = p.filter(|_| !pen.touch.taken) {
            rgb[i] = (255.0 * ((p.x - r.left()) / r.width()).clamp(0.0, 1.0)).round() as u8;
        }
        let value = rgb[i];
        pen.write(pos2(x, mid), Align::Min, Role::Body, label, pen.look.ink2, 20.0);
        pen.write(pos2(pen.right - M, mid), Align::Max, Role::Body, &value.to_string(), pen.look.ink2, 40.0);
        let channel = |v| {
            let mut s = rgb;
            s[i] = v;
            Color32::from_rgb(s[0], s[1], s[2])
        };
        let bar = Rect::from_center_size(r.center(), vec2(r.width(), 8.0));
        super::super::shell::hgradient(pen.ui.painter(), bar, channel(0), channel(255));
        let thumb = pos2(r.left() + r.width() * f32::from(value) / 255.0, mid);
        pen.ui.painter().circle(thumb, 10.0, channel(value), Stroke::new(2.5, pen.look.ink));
    }
    *c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    y
}

fn presets(app: &mut App, pen: &mut Pen, key: Id, y: f32) -> f32 {
    let gap = 14.0;
    let cols = ((pen.wide() - 2.0 * M + gap) / 157.0).floor().max(1.0) as usize;
    let step = (pen.wide() - 2.0 * M + gap) / cols as f32;
    let width = step - gap;
    let high = width * 0.625;
    let row = high + 64.0 * pen.look.text;
    let presets = crate::preset::all();
    for (i, p) in presets.iter().enumerate() {
        let x = pen.left + M + (i % cols) as f32 * step;
        let top = y + (i / cols) as f32 * row;
        let area = Rect::from_min_size(pos2(x, top), vec2(width, row - 6.0));
        if !pen.sees(area) {
            continue;
        }
        let tap = pen.tap(key.with(&p.id), area);
        let pic = Rect::from_min_size(area.min, vec2(width, high)).shrink(tap.press * 2.0);
        if let Some(bytes) = crate::preset::cover(&p.id) {
            egui::Image::from_bytes(format!("bytes://phone-theme-{}.jpg", p.id), bytes)
                .fit_to_exact_size(pic.size()).corner_radius(17.0).paint_at(pen.ui, pic);
        } else {
            pen.ui.painter().rect_filled(pic, 17.0, p.solid());
            pen.ui.painter().circle_filled(pic.center(), 20.0, p.accent(app.base_accent()));
        }
        if app.theme_id == p.id {
            let at = pic.right_top() + vec2(-20.0, 20.0);
            pen.ui.painter().circle_filled(at, 13.0, pen.look.ink);
            pen.draw_icon(at, Icon::Glyph(icon::CHECK), 17.0, pen.look.canvas);
        }
        let by = if p.creators.is_empty() { tr!("extra-built-in").to_owned() } else { p.creators.join(", ") };
        pen.write(pos2(x, top + high + 17.0 * pen.look.text), Align::Min, Role::Row, &p.name, pen.look.ink, width);
        pen.write(pos2(x, top + high + 38.0 * pen.look.text), Align::Min, Role::Small, &by, pen.look.ink3, width);
        if tap.tapped {
            app.set_theme(&p.id);
        }
    }
    y + presets.len().div_ceil(cols) as f32 * row
}
