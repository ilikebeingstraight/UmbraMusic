//! App fonts and readability. Lyrics have their own override and stay in time.

use egui::{Align, Align2, Id, Rect, Stroke, pos2, vec2};

use super::super::{App, widgets};
use super::look::Role;
use super::motion::Feel;
use super::parts::{Icon, M, Pen};
use super::{haptic, listening, settings};
use crate::platform::Haptic;
use crate::preset::Weight;
use crate::theme::{self, icon};

fn step(size: u32, delta: i32) -> u32 {
    size.saturating_add_signed(5 * delta).clamp(80, 130)
}

fn face(app: &mut App, name: &str) {
    if !theme::font_choice_is(name) {
        theme::set_font_choice(name);
        // Reinstall the UI families next frame without resetting the texture loader.
        app.chrome_applied = Some(String::new());
    }
}

fn sample(app: &App, pen: &Pen, y: f32) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 112.0));
    if pen.sees(rect) {
        let l = pen.look.clone();
        let (title, artist) = match app.current() {
            Some(song) => (song.title.as_str(), song.artist_line()),
            None => (tr!("phone-play-motion-library"), tr!("phone-play-motion-library-why").to_owned()),
        };
        let w = rect.width() - 28.0;
        pen.raised(rect, 24.0, 0.0);
        pen.write(pos2(rect.center().x, y + 42.0), Align::Center, Role::Title, title, l.ink, w);
        pen.write(pos2(rect.center().x, y + 76.0), Align::Center, Role::Body, &artist, l.ink3, w);
    }
    rect.bottom()
}

fn faces(app: &mut App, pen: &mut Pen, mut y: f32, id: Id) -> f32 {
    let l = pen.look.clone();
    let ctx = pen.ui.ctx().clone();
    let font = theme::font_choice();
    let index = theme::BUNDLED_FONTS.iter().position(|f| f.eq_ignore_ascii_case(&font));
    // Keep an imported desktop font until the listener explicitly replaces it.
    let imported = !font.is_empty() && index.is_none();
    let selected = index.map_or(0, |i| i + 1);
    let mark = pen.touch.glide(&ctx, id.with("choice"), selected as f32, Feel::LINE);
    for (i, &name) in std::iter::once(&"").chain(theme::BUNDLED_FONTS).enumerate() {
        let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 54.0));
        y = rect.bottom();
        if !pen.sees(rect) {
            continue;
        }
        let tap = pen.tap(id.with(i), rect);
        pen.lit(rect, tap.press);
        let on = if imported { 0.0 } else { (1.0 - (i as f32 - mark).abs()).max(0.0) };
        let color = theme::lerp_color(l.ink2, l.ink, on);
        let label = if i == 0 { tr!("settings-themes-font") } else { name };
        let family = if i == 0 { crate::preset::active().app.font.clone() } else { name.to_owned() };
        let style = theme::lyric_line_font_with(&family, "", Weight::Semibold, 17.0 * l.text.clamp(0.8, 1.3), label);
        let g = widgets::galley(pen.ui, label, style, color, rect.width() - 54.0);
        let r = Align2::LEFT_CENTER.anchor_size(rect.left_center(), g.size());
        let p = pen.ui.painter();
        p.galley(r.min, g, color);
        let dot = rect.right_center() - vec2(16.0, 0.0);
        p.circle_stroke(dot, 10.0, Stroke::new(1.3, theme::lerp_color(l.ink3, l.ink, on)));
        if on > 0.0 {
            p.circle_filled(dot, 11.0 * on, l.ink);
            pen.draw_icon(dot, Icon::Glyph(icon::CHECK), 14.0 * on, l.canvas);
        }
        if tap.tapped && !theme::font_choice_is(name) {
            face(app, name);
            haptic::play(Haptic::Step);
        }
    }
    y
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-text-options");
    let changed = app.mobile.prefs.text_size != 100 || app.mobile.prefs.strong_text || !theme::font_choice_is("");
    let (y, reset) = pen.heading(y + 6.0, id, tr!("settings-preview"), None, changed.then(|| tr!("extra-reset")));
    if reset {
        app.mobile.prefs.text_size = 100;
        app.mobile.prefs.strong_text = false;
        face(app, "");
        haptic::play(Haptic::Confirm);
    }
    let y = sample(app, pen, y) + 10.0;
    let size = app.mobile.prefs.text_size;
    let (y, delta) = listening::adjust(pen, y, id.with("size"), tr!("settings-text-size"), &format!("{size}%"), size > 80, size < 130);
    if delta != 0 {
        app.mobile.prefs.text_size = step(size, delta);
    }
    let hint = tr!("phone-play-motion-scale");
    let y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, hint, pen.look.ink3, pen.wide() - 2.0 * M, usize::MAX) + 8.0;
    let (y, tapped) = settings::toggle(pen, y, id.with("contrast"), tr!("phone-play-motion-contrast"), tr!("phone-play-motion-contrast-why"), app.mobile.prefs.strong_text);
    if tapped {
        app.mobile.prefs.strong_text = !app.mobile.prefs.strong_text;
    }
    let (y, _) = pen.heading(y + 20.0, id.with("font"), tr!("settings-font"), None, None);
    faces(app, pen, y - 10.0, id.with("faces"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_size_stays_in_the_range_supported_by_phone_rows() {
        assert_eq!((step(80, -1), step(130, 1)), (80, 130));
        assert_eq!((step(100, 1), step(100, -1)), (105, 95));
    }

    #[test]
    fn preview_works_at_both_ends_without_music_or_a_network() {
        let mut app = App::for_tests();
        app.offline = true;
        listening::open(&mut app, listening::Page::Text);
        for (i, (size, scale)) in [([360.0, 640.0], 130), ([480.0, 1067.0], 80)].into_iter().enumerate() {
            app.mobile.prefs.text_size = scale;
            app.mobile.prefs.strong_text = i == 0;
            app.frame(size, i as f64 + 0.1);
            assert_eq!(app.mobile.prefs.text_size, scale);
        }
        assert!(listening::back(&mut app));
    }
}
