//! A video is a texture on the phone's existing surface. Only the expanded player
//! borrows the shared decoder, which follows the audio clock through seeks and pauses.

use egui::{Color32, Id, Rect, Vec2, pos2};

use super::super::{App, NpTab, nowplaying, shell};
use super::motion::Feel;
use super::parts::Pen;
use super::{listening, video_controls};
use crate::platform;

pub(crate) fn glow(app: &App) -> bool {
    app.ambient_light && super::motion_options::decorative(app)
}

fn id() -> Id {
    Id::unique("m-video-surface")
}

/// A lookup that returned no stream is distinct from a pending lookup. A retry or
/// a different video gets a new request and releases the old cancellation token.
pub fn unavailable(app: &mut App) {
    app.mobile.video_unavailable = true;
}

pub fn detach(app: &mut App, now: f64) {
    if app.video.is_some() {
        app.now_playing_closed(now);
    }
    app.video_content = None;
    app.video_content_at = 0.0;
    app.mobile.video_unavailable = false;
}

/// Called once after drawing. Includes the paths where the player wasn't drawn at
/// all. Screen-off also has a separate teardown in App::logic.
pub fn settle(app: &mut App, pen: &Pen) {
    if app.video.is_some() && pen.ui.ctx().data_mut(|d| d.remove_temp::<bool>(id())) != Some(true) {
        detach(app, pen.now);
    }
}

fn visible(app: &App, rise: f32, panel: f32, pass: f32) -> bool {
    app.np_open && app.np_tab == NpTab::Art && !app.window_hidden && platform::get().on_screen()
        && !app.mobile.menu_open && !listening::active(app) && !super::motion_options::blocked(app)
        && rise >= 0.98 && panel.abs() <= 0.02 && pass >= 1.0
}

/// Keep the artist and the upper line of a long title clear. On very short screens
/// the header lies over the top of the picture, with a shade behind it.
fn area(rect: Rect, top: f32) -> Rect {
    let bottom = rect.bottom() - 96.0;
    let start = (bottom - rect.width() * 9.0 / 16.0).clamp(top, top + 56.0);
    rect.with_min_y(start).with_max_y(bottom)
}

fn frame_rect(area: Rect, size: Vec2, content: Option<Rect>, fill: bool) -> (Rect, Rect) {
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if !fill {
        let scale = (area.width() / size.x).min(area.height() / size.y);
        return (Rect::from_center_size(area.center(), size * scale), full);
    }
    // The engine detects the picture inside letterboxing. Crop that picture, not
    // the whole encoded frame, to keep narrow uploads and vertical clips centered.
    let uv = content.filter(Rect::is_positive).unwrap_or(full);
    let pixels = size * uv.size();
    let scale = (area.width() / pixels.x).max(area.height() / pixels.y);
    (area, Rect::from_center_size(uv.center(), area.size() / scale / size))
}

pub fn cover(app: &mut App, pen: &mut Pen, rect: Rect, rise: f32, panel: f32, pass: f32) {
    if !visible(app, rise, panel, pass) {
        return;
    }
    let Some(track) = app.shown_video().cloned() else { return };
    let area = area(rect, pen.top);
    if !area.is_positive() {
        return;
    }
    if app.offline {
        video_controls::status(app, pen, area, false);
        video_controls::options(app, pen, area);
        return;
    }
    let ctx = pen.ui.ctx().clone();
    ctx.data_mut(|d| d.insert_temp(id(), true));
    let fade = id().with("fade");
    if app.video.as_ref().is_none_or(|(of, ..)| *of != track.id) {
        app.mobile.video_unavailable = false;
        app.video_content_at = 0.0;
        pen.touch.kick(fade, 0.0);
    }
    let frame = nowplaying::video_frame(app, &ctx, &track);
    let failed = app.mobile.video_unavailable || app.video.as_ref().and_then(|(_, p, _)| p.as_ref()).is_some_and(|p| p.failed());
    if let Some(texture) = frame.filter(|_| !failed) {
        let k = pen.touch.glide(&ctx, fade, 1.0, Feel::PASS).clamp(0.0, 1.0);
        let opacity = pen.ui.opacity();
        pen.ui.set_opacity(opacity * k);
        let p = pen.ui.painter().clone();
        p.rect_filled(rect, 0.0, Color32::BLACK);
        if glow(app) {
            nowplaying::paint_glow(app, pen.ui, rect, rect.intersect(p.clip_rect()));
        }
        let (picture, uv) = frame_rect(area, texture.size_vec2(), app.video_content, app.video_fill);
        p.image(texture.id(), picture, uv, Color32::WHITE);
        let shade = Color32::from_black_alpha(171);
        shell::smooth_vgradient(&p, rect.with_max_y(pen.top + 56.0), shade, Color32::TRANSPARENT);
        shell::smooth_vgradient(&p, rect.with_min_y(area.bottom()), Color32::TRANSPARENT, pen.look.ground);
        pen.ui.set_opacity(opacity);
    } else {
        video_controls::status(app, pen, area, failed);
    }
    video_controls::options(app, pen, area);
}

#[cfg(test)]
mod tests {
    use egui::vec2;
    use super::*;
    use crate::backend::Req;
    use crate::model::Track;

    #[test]
    fn both_phone_shapes_keep_portraits_and_widescreen_pictures_in_proportion() {
        let bars = Rect::from_min_max(pos2(0.125, 0.0), pos2(0.875, 1.0));
        for sky in [vec2(360.0, 288.0), vec2(480.0, 480.0)] {
            let r = area(Rect::from_min_size(egui::Pos2::ZERO, sky), 40.0);
            assert!(r.is_positive());
            for size in [vec2(1920.0, 1080.0), vec2(720.0, 1280.0)] {
                for fill in [false, true] {
                    let (picture, uv) = frame_rect(r, size, Some(bars), fill);
                    let scale = picture.size() / (size * uv.size());
                    assert!((scale.x - scale.y).abs() < 0.001);
                    assert!(r.expand(0.001).contains_rect(picture));
                    if fill {
                        assert_eq!(picture, r);
                        assert!(bars.expand(0.001).contains_rect(uv));
                    } else {
                        assert_eq!(uv.size(), Vec2::splat(1.0));
                    }
                }
            }
        }
    }

    #[test]
    fn hidden_or_covered_players_release_the_pending_request() {
        let mut app = App::for_tests();
        app.play_loose(vec![Track { video: true, id: "show".into(), ..Default::default() }], 0);
        app.set_np_open(true);
        app.np_tab = NpTab::Art;
        assert!(visible(&app, 1.0, 0.0, 1.0));
        assert!(!visible(&app, 0.6, 0.0, 1.0));
        assert!(!visible(&app, 1.0, 0.0, 0.5));
        let token = std::sync::Arc::new(());
        let weak = std::sync::Arc::downgrade(&token);
        app.video = Some(("show".into(), None, token));
        unavailable(&mut app);
        listening::open(&mut app, listening::Page::Video);
        assert!(!visible(&app, 1.0, 0.0, 1.0));
        app.frame([360.0, 640.0], 0.1);
        assert!(weak.upgrade().is_none());
        assert!(!app.mobile.video_unavailable && app.video.is_none());
        assert!(!app.asked().iter().any(|r| matches!(r, Req::VideoStream { .. })));
    }

    #[test]
    fn one_stream_per_attachment_and_none_in_the_background() {
        let mut app = App::for_tests();
        app.show_video = true;
        app.play_loose(vec![Track { video: true, id: "show".into(), ..Default::default() }], 0);
        app.set_np_open(true);
        app.np_tab = NpTab::Art;
        app.mobile.rise.x = 1.0;
        for n in 1..=4 {
            app.frame([480.0, 1067.0], f64::from(n) * 0.1);
        }
        assert_eq!(app.asked().iter().filter(|r| matches!(r, Req::VideoStream { video_id, .. } if video_id == "show")).count(), 1);
        app.screen_off(0.8, |app| assert!(app.video.is_none()));
        assert!(!app.asked().iter().any(|r| matches!(r, Req::VideoStream { .. })));
    }
}
