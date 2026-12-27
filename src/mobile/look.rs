//! Colours and type for the phone. The player keeps a dark surface over its cover.

use std::sync::Arc;

use egui::{Color32, Context, FontId, Id};

use super::super::{App, shell};
use crate::preset::Weight;
use crate::{platform, theme};

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// The page, the dark side under the line, a raised box, a pressed one, hairlines.
    pub canvas: Color32,
    pub ground: Color32,
    pub raised: Color32,
    pub raised_hi: Color32,
    pub rule: Color32,
    pub light: bool,
    pub accent: Color32,
    pub control: Option<Color32>,
    /// Text, first to third; the first is also what a filled button is made of.
    pub ink: Color32,
    pub ink2: Color32,
    pub ink3: Color32,
    /// Android's text size.
    pub text: f32,
}

/// The small dot or tick on what's switched on.
pub const ON: Color32 = Color32::from_rgb(0x9d, 0xdd, 0xbb);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role { Page, Song, Title, Heading, Row, Artist, Body, Small, Label }

pub struct Type {
    pub font: FontId,
    /// Between letters, in dp.
    pub track: f32,
}

fn id() -> Id {
    Id::unique("m-look")
}

/// Worked out by `mobile::show` at the start of the frame; cheap to read (an `Arc`).
pub fn get(ctx: &Context) -> Arc<Look> {
    ctx.data(|d| d.get_temp(id())).unwrap_or_else(|| Arc::new(work_out(Color32::from_rgb(10, 11, 14), theme::TEXT, Color32::from_gray(170), 1.0)))
}

pub(super) fn refresh(app: &mut App, ctx: &Context) {
    let scale = platform::get().font_scale() * app.mobile.prefs.text_size as f32 / 100.0;
    let mut look = work_out(opaque(shell::base_color(app)), theme::text(), theme::text_dim(), scale);
    if app.mobile.prefs.strong_text {
        look.ink2 = theme::lerp_color(look.ink2, look.ink, 0.6);
        look.ink3 = theme::lerp_color(look.ink3, look.ink, 0.6);
    }
    look.accent = readable(app.base_accent(), look.canvas, 3.0);
    look.control = app.accent_controls.then_some(look.accent);
    if app.mobile.dark_icons != Some(look.light) {
        platform::get().bars(look.light, false);
        app.mobile.dark_icons = Some(look.light);
    }
    if *get(ctx) != look {
        ctx.data_mut(|d| d.insert_temp(id(), Arc::new(look)));
    }
}

/// The size with Android's text size in it, up to 1.3 so that rows and titles still fit.
pub fn typed(role: Role, text: f32) -> Type {
    let (size, weight, em) = match role {
        Role::Page => (34.0, Weight::Bold, -0.025),
        Role::Song => (32.0, Weight::Bold, -0.025),
        Role::Title => (24.0, Weight::Bold, -0.02),
        Role::Heading => (20.0, Weight::Bold, -0.015),
        Role::Row => (16.0, Weight::Semibold, -0.005),
        Role::Artist => (17.0, Weight::Medium, 0.0),
        Role::Body => (13.5, Weight::Medium, 0.0),
        Role::Small => (12.5, Weight::Semibold, 0.01),
        Role::Label => (11.5, Weight::Semibold, 0.01),
    };
    let size = size * text.clamp(0.8, 1.3);
    Type { font: theme::weighted(weight, size), track: size * em }
}

fn opaque(c: Color32) -> Color32 {
    Color32::from_rgb(c.r(), c.g(), c.b())
}

fn work_out(canvas: Color32, ink: Color32, ink3: Color32, text: f32) -> Look {
    let light = theme::on_fill(canvas) != Color32::WHITE;
    let ink = readable(ink, canvas, 7.0);
    let ink3 = readable(ink3, canvas, 4.5);
    let veil = |a: f32| theme::over(theme::with_alpha(if light { Color32::BLACK } else { Color32::WHITE }, a), canvas);
    Look {
        canvas,
        light,
        accent: ink,
        control: None,
        ground: if light { veil(0.03) } else { theme::lerp_color(Color32::BLACK, canvas, 0.7) },
        raised: veil(0.05),
        raised_hi: veil(0.10),
        rule: veil(0.105),
        ink,
        ink2: theme::lerp_color(ink, ink3, 0.5),
        ink3,
        text,
    }
}

fn readable(color: Color32, background: Color32, minimum: f32) -> Color32 {
    if theme::contrast(color, background) >= minimum {
        return color;
    }
    let toward = theme::on_fill(background);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..8 {
        let half = (lo + hi) * 0.5;
        if theme::contrast(theme::lerp_color(color, toward, half), background) >= minimum {
            hi = half;
        } else {
            lo = half;
        }
    }
    theme::lerp_color(color, toward, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_modes_keep_readable_text_and_controls() {
        for bg in [Color32::from_gray(18), Color32::from_gray(247)] {
            let look = work_out(bg, bg, bg, 1.0);
            assert!(theme::contrast(look.ink, bg) >= 7.0);
            assert!(theme::contrast(look.ink3, bg) >= 4.5);
            assert!(theme::contrast(readable(bg, bg, 3.0), bg) >= 3.0);
        }
    }
}
