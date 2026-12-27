//! The same short album clip in Settings and on the expanded player. The existing
//! decoder delivers egui textures, so it needs no second Android surface.

use std::time::Duration;

use egui::{Align, Id, Rect, TextureHandle, Vec2, pos2, vec2};

use super::super::{App, NpTab, nowplaying, widgets};
use super::draw::{self, Sky};
use super::pace::{Need, need};
use super::parts::{M, Pen};
use super::look::Role;
use super::{listening, motion_options, settings};
use crate::model::Track;
use crate::platform;

fn used() -> Id {
    Id::unique("m-animated-cover")
}

fn network_allows(net: platform::Net, over_data: bool) -> bool {
    net.online && (!net.metered || over_data)
}

pub(crate) fn network(app: &App) -> bool {
    !app.offline && network_allows(platform::get().net(), app.mobile.prefs.data_moving_covers)
}

fn allowed(app: &App, song: &Track) -> bool {
    app.animated_covers && !app.window_hidden && network(app) && !app.buffering && app.playing()
        && !song.has_video() && app.shown_video().is_none() && app.current_id() == Some(&song.id)
        && song.album.as_ref().is_some_and(|a| !a.name.is_empty())
        && !motion_options::blocked(app) && motion_options::decorative(app) && platform::get().on_screen()
}

fn frame(app: &mut App, pen: &Pen, song: &Track) -> Option<(TextureHandle, f32)> {
    if !allowed(app, song) {
        return None;
    }
    let ctx = pen.ui.ctx();
    ctx.data_mut(|d| d.insert_temp(used(), true));
    // One rendition through changes of layout. The static cover keeps its full resolution.
    let px = ((pen.screen.width() * ctx.pixels_per_point()) as u32).min(540);
    let clip = nowplaying::cover_clip(app, ctx, song, px, pen.now)?;
    need(ctx, Need::In(Duration::from_secs_f32(1.0 / 30.0)), "cover clip");
    Some(clip)
}

/// A swipe, a panel over the cover or a pause stops the decoder. The shared engine
/// also drops it on screen-off, even when the phone no longer draws a final frame.
pub fn settle(app: &mut App, pen: &Pen) {
    if app.cover_clip.is_some() && pen.ui.ctx().data_mut(|d| d.remove_temp::<bool>(used())) != Some(true) {
        app.drop_cover_clip(pen.now);
    }
}

/// Crop to fill without changing the album's proportions on a short screen.
fn uv(size: Vec2, rect: Rect) -> Rect {
    let ratio = (rect.width() / rect.height()) / (size.x / size.y);
    Rect::from_center_size(pos2(0.5, 0.5), vec2(ratio.min(1.0), ratio.recip().min(1.0)))
}

pub fn cover(app: &mut App, pen: &Pen, song: &Track, rect: Rect, rise: f32, panel: f32, pass: f32) {
    if !app.np_open || app.np_tab != NpTab::Art || app.mobile.menu_open || listening::active(app)
        || rise < 0.98 || panel.abs() > 0.02 || pass < 1.0 || !rect.is_positive()
    {
        return;
    }
    let Some((tex, solid)) = frame(app, pen, song) else { return };
    draw::sky(pen.ui.painter(), Sky {
        tex: tex.id(), uv: uv(tex.size_vec2(), rect), rect, tint: 1.0, solid,
        melt: (rect.top() + rect.height() * 0.48, rect.bottom() + 0.5),
        shade: (0.5 + 0.38 * app.art_brightness, 150.0), edge: (0.0, 0.0, 1.0),
    });
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let (mut y, tapped) = settings::toggle(pen, y, Id::unique("m-moving-covers"), tr!("settings-animated-covers"), tr!("phone-play-art-why"), app.animated_covers);
    if tapped {
        app.animated_covers = !app.animated_covers;
    }
    if app.animated_covers {
        let over_data = app.mobile.prefs.data_moving_covers;
        let (end, tapped) = settings::toggle(pen, y, Id::unique("m-art-over-data"), tr!("phone-play-art-mobile"), tr!("phone-play-art-mobile-why"), over_data);
        if tapped { app.mobile.prefs.data_moving_covers = !over_data; }
        y = end;
    }
    let l = pen.look.clone();
    if let Some(song) = app.current().cloned() {
        let side = (pen.wide() - 2.0 * M).min(pen.screen.height() * 0.37).min(360.0);
        let mid = pen.left + pen.wide() / 2.0;
        let rect = Rect::from_center_size(pos2(mid, y + 22.0 + side / 2.0), Vec2::splat(side));
        if pen.ui.is_rect_visible(rect) {
            widgets::paint_song_cover(pen.ui, rect, &song, 26.0);
            if let Some((tex, k)) = frame(app, pen, &song) {
                widgets::paint_squircle_image(pen.ui.painter(), tex.id(), rect, 26.0, uv(tex.size_vec2(), rect), egui::Color32::WHITE.gamma_multiply(k));
            }
        }
        pen.write(pos2(mid, rect.bottom() + 28.0), Align::Center, Role::Heading, &song.title, l.ink, pen.wide() - 2.0 * M);
        pen.write(pos2(mid, rect.bottom() + 54.0), Align::Center, Role::Body, &song.artist_line(), l.ink2, pen.wide() - 2.0 * M);
        y = rect.bottom() + 72.0;
    }
    let why = if app.animated_covers && !motion_options::decorative(app) {
        motion_options::pause_reason().unwrap_or_else(|| tr!("phone-play-art-still"))
    } else if app.animated_covers && !network(app) {
        tr!("phone-play-art-network")
    } else {
        tr!("phone-play-art-data")
    };
    y + 18.0 + pen.lines(pos2(pen.left + M, y + 18.0), Align::Min, Role::Body, why, l.ink3, pen.wide() - 2.0 * M, usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;
    use crate::model::Link;

    #[test]
    fn moving_covers_stay_off_metered_connections_unless_allowed() {
        let net = platform::Net { online: true, metered: true };
        assert!(!network_allows(net, false));
        assert!(network_allows(net, true));
        assert!(!network_allows(platform::Net { online: false, ..net }, true));
        assert!(network_allows(platform::Net { metered: false, ..net }, false));
    }

    #[test]
    fn preview_crops_never_stretch_a_frame() {
        for size in [vec2(640.0, 640.0), vec2(1280.0, 720.0), vec2(800.0, 1100.0)] {
            for h in [295.0, 360.0] {
                let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, h));
                let part = uv(size, area);
                let out = vec2(part.width() * size.x, part.height() * size.y);
                assert!((out.x / out.y - area.width() / area.height()).abs() < 0.001);
                assert!(part.width() == 1.0 || part.height() == 1.0);
            }
        }
    }

    #[test]
    fn artwork_is_opt_in_and_the_closed_player_never_asks() {
        let mut app = App::for_tests();
        let track = Track { id: "song1".into(), title: "Test".into(), album: Some(Link { name: "One".into(), id: None }), ..Default::default() };
        app.play_loose(vec![track.clone()], 0);
        app.animated_covers = false;
        assert!(!allowed(&app, &track));
        app.animated_covers = true;
        app.set_np_open(false);
        app.frame([360.0, 640.0], 0.1);
        assert!(app.cover_clip.is_none() && !app.asked().iter().any(|r| matches!(r, Req::Canvas(_))));
        app.window_hidden = true;
        assert!(!allowed(&app, &track));
    }
}
