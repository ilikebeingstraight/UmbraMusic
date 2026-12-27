//! The song switch is temporary. These choices persist across plays.

use egui::{Align, Id, pos2};

use super::super::{Action, App, VIDEO_QUALITIES, nowplaying};
use super::look::Role;
use super::parts::{M, Pen};
use super::{effects, listening, settings, video_controls};

fn framing(fill: bool) -> &'static str {
    if fill { tr!("phone-play-video-fill") } else { tr!("phone-play-video-fit") }
}

fn quality(pen: &mut Pen, y: f32, id: Id, height: u32) -> (f32, u32) {
    // The shared list is ordered from largest to smallest.
    let levels = VIDEO_QUALITIES;
    let at = levels.iter().position(|h| *h == height).unwrap_or(1);
    let (end, step) = listening::adjust(pen, y, id, tr!("settings-video-quality"), &format!("{height}p"), at + 1 < levels.len(), at > 0);
    let next = at.saturating_add_signed(-(step as isize)).min(levels.len() - 1);
    (end, levels[next])
}

fn note(pen: &Pen, y: f32, why: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, why, pen.look.ink3, pen.wide() - 2.0 * M, usize::MAX)
}

pub fn draw(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    let id = Id::unique("m-video-settings");
    if let Some(song) = app.current().cloned() && let Some((label, action)) = video_controls::action(app, &song) {
        let (end, _) = pen.heading(y + 8.0, id.with("song"), tr!("phone-play-video-this"), None, None);
        if pen.pill(id.with("choice"), pen.left + M, end, label, false).0 {
            pen.acts.push(action);
        }
        y = end + 68.0;
    }
    let (end, tapped) = settings::toggle(pen, y, id.with("watch"), tr!("phone-play-video-default"), tr!("phone-play-video-default-why"), app.show_video);
    if tapped {
        pen.acts.push(Action::ToggleVideo);
    }
    y = end;
    if !app.show_video {
        let (end, tapped) = settings::toggle(pen, y, id.with("album"), tr!("phone-play-video-album"), tr!("phone-play-video-album-why"), app.play_songs);
        if tapped {
            app.play_songs = !app.play_songs;
        }
        y = end;
    }
    let (end, height) = quality(pen, y + 10.0, id.with("quality"), app.video_quality);
    if height != app.video_quality {
        nowplaying::set_video_quality(app, height);
    }
    y = note(pen, end + 2.0, tr!("phone-play-video-quality")) + 28.0;
    let (y, _) = pen.heading(y, id.with("picture"), tr!("phone-play-video-frame"), None, None);
    let mut fill = app.video_fill;
    let y = effects::choose(pen, y, id.with("fit"), &mut fill, &[false, true], framing);
    if fill != app.video_fill {
        app.video_fill = fill;
        app.video_content = None;
        app.video_content_at = 0.0;
    }
    let y = note(pen, y + 10.0, if fill { tr!("phone-play-video-fill-why") } else { tr!("phone-play-video-fit-why") });
    let (end, tapped) = settings::toggle(pen, y + 10.0, id.with("glow"), tr!("settings-ambient-light"), tr!("phone-play-video-light"), app.ambient_light);
    if tapped {
        app.ambient_light = !app.ambient_light;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;

    #[test]
    fn changing_the_quality_invalidates_the_old_request_and_keeps_the_song() {
        let mut app = App::for_tests();
        let wanted = std::sync::Arc::new(());
        let old = std::sync::Arc::downgrade(&wanted);
        app.video = Some(("show".into(), None, wanted));
        app.video_quality = 720;
        nowplaying::set_video_quality(&mut app, 480);
        nowplaying::set_video_quality(&mut app, 480);
        assert!(old.upgrade().is_none());
        assert_eq!(app.asked().iter().filter(|r| matches!(r, Req::VideoStream { video_id, max_height: 480, .. } if video_id == "show")).count(), 1);
    }
}
