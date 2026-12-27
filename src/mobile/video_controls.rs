//! A choice for this play. The default for future plays lives in Video settings.

use egui::{Align, Color32, Id, Rect, pos2, vec2};

use super::super::{Action, App};
use super::listening::{self, Page};
use super::look::Role;
use super::parts::{Icon, Pen};
use super::pace::{Need, need};
use super::video_surface;
use crate::model::Track;
use crate::theme::icon;

pub fn action(app: &mut App, t: &Track) -> Option<(&'static str, Action)> {
    if app.current_id() != Some(&t.id) || app.jam.active() {
        return None;
    }
    if app.video_picked() {
        return Some((tr!("phone-play-video-song"), Action::SongVideo(false)));
    }
    if app.offline || !app.shows_video_switch() {
        return None;
    }
    Some((tr!("phone-play-video-watch"), Action::SongVideo(true)))
}

/// Keep the playing source, share button and close handle above the picture. The
/// settings button sits below that row, where it also works against a white frame.
pub fn options(app: &mut App, pen: &mut Pen, area: Rect) {
    let mid = pos2(area.right() - 32.0, (pen.top + 80.0).max(area.bottom() - 28.0));
    pen.ui.painter().circle_filled(mid, 18.0, Color32::from_black_alpha(148));
    if pen.icon(Id::unique("m-video-options"), mid, Icon::Glyph(icon::SETTINGS), 20.0, Color32::WHITE) {
        listening::open(app, Page::Video);
    }
}

pub fn status(app: &mut App, pen: &mut Pen, area: Rect, failed: bool) {
    let text = if app.offline { tr!("phone-play-video-offline") } else if failed { tr!("ui-try-again") } else { tr!("ui-loading") };
    let x = area.center().x;
    let label = pen.text(Role::Row, text, Color32::WHITE, area.width() - 144.0);
    let at = pos2(x, (pen.top + 80.0).max(area.center().y));
    let r = Rect::from_center_size(at, vec2(label.size().x + 28.0, 48.0));
    let retry = failed && !app.offline;
    let tap = retry.then(|| pen.tap(Id::unique("m-retry-video"), r));
    pen.ui.painter().rect_filled(r.shrink(tap.as_ref().map_or(0.0, |t| t.press * 2.0)), 24.0, Color32::from_black_alpha(180));
    pen.ui.painter().galley(at - label.size() / 2.0, label, Color32::WHITE);
    if tap.is_some_and(|t| t.tapped) {
        video_surface::detach(app, pen.now);
        need(pen.ui.ctx(), Need::Next, "retry video");
    }
}

/// Video audio can start before the album recording or have a different arrangement.
pub fn lyrics(_app: &mut App, pen: &mut Pen, area: Rect) {
    let x = area.center().x;
    let y = area.center().y - 70.0;
    let h = pen.lines(pos2(x, y), Align::Center, Role::Heading, tr!("phone-play-video-lyrics"), pen.look.ink2, area.width() - 40.0, 3);
    let label = tr!("phone-play-video-song");
    if pen.pill(Id::unique("m-lyrics-song"), x - pen.pill_width(label) / 2.0, y + h + 18.0, label, true).0 {
        pen.acts.push(Action::SongVideo(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;

    #[test]
    fn a_switch_is_for_this_song_and_does_not_change_the_default() {
        let mut app = App::for_tests();
        let video = Track { id: "show".into(), video: true, ..Default::default() };
        app.show_video = false;
        app.play_loose(vec![video.clone()], 0);
        assert!(action(&mut app, &Track::default()).is_none());
        let (_, watch) = action(&mut app, &video).unwrap();
        app.apply(watch);
        assert!(app.video_picked() && !app.show_video);
        let (_, song) = action(&mut app, &video).unwrap();
        app.apply(song);
        assert!(!app.video_picked() && !app.show_video);
    }

    #[test]
    fn offline_and_songs_only_skip_video_searches() {
        let mut app = App::for_tests();
        let song = Track { id: "single".into(), ..Default::default() };
        app.play_loose(vec![song.clone()], 0);
        app.play_songs = true;
        app.show_video = false;
        assert!(action(&mut app, &song).is_none());
        app.offline = true;
        app.show_video = true;
        assert!(action(&mut app, &song).is_none());
        assert!(!app.asked().iter().any(|r| matches!(r, Req::MusicVideo(_))));
    }
}
