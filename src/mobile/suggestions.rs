//! Songs to try at the end of one's own playlist. A tap plays just this batch,
//! without making it part of the playlist or marking one's place in it.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::suggested::{self, Shelf};
use super::super::App;
use super::look::Role;
use super::parts::{Icon, M, Pen, ROW};
use super::{haptic, list_order, pace, settings};
use crate::platform::Haptic;
use crate::theme::icon;
use crate::ytm::Duplicates;

pub(super) fn setting(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-suggested");
    let label = tr!("ui-suggested-songs");
    let (end, tapped) = settings::toggle(pen, y, id, label, tr!("phone-lib-suggest-why"), app.playlist_suggestions);
    if tapped {
        app.playlist_suggestions = !app.playlist_suggestions;
    }
    if let Some(r) = pen.ui.ctx().read_response(id) {
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, app.playlist_suggestions, label));
    }
    end
}

fn available(app: &App, id: &str) -> bool {
    app.playlist_suggestions && !app.offline && !app.find.searching(&app.page) && !app.selection.on(&app.page)
        && !app.mobile.selection.active() && app.mobile.order.is_none() && !app.mobile.collaborate.active()
        && list_order::owner(app).is_some_and(|o| o.c.id == id && o.complete) && !list_order::busy(app, id)
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, id: &str, y: f32) -> f32 {
    if !suggested::near_view(y, pen.screen.bottom()) || !available(app, id) {
        return y;
    }
    let Some(o) = app.lists.get(id) else { return y };
    let epoch = app.backend.api().epoch();
    app.suggested.prepare(&app.backend, &o.c, pen.now);
    let Some(batch) = app.suggested.shelf(&o.c, app.hide_explicit) else { return y };
    let key = Id::unique(("m-list-suggestions", id, o.load, epoch));
    let (songs, more, refreshing) = match batch {
        Shelf::Waiting(n) => {
            let top = pen.heading(y + 24.0, key, tr!("ui-suggested-songs"), None, None).0;
            return if top > pen.screen.bottom() { top + n as f32 * ROW } else { pen.waiting(top, n) };
        }
        Shelf::Failed => {
            let (end, retry) = pen.card(y + 24.0, key, tr!("ui-suggested-songs"), tr!("phone-lib-suggest-failed"), tr!("ui-try-again"));
            if retry && app.backend.api().epoch() == epoch {
                again(app, pen, id);
            }
            return end;
        }
        Shelf::Songs { mut rows, more, refreshing } => {
            let mut seen = std::collections::HashSet::new();
            rows.retain(|&t| !t.id.is_empty() && seen.insert(t.id.as_str())
                && !app.hidden_tracks.contains(&t.id) && !app.removal_pending(id, &t.id)
                && !app.lists.edits.recently_removed(id, &t.id));
            if rows.is_empty() && !more {
                return y;
            }
            (rows, more, refreshing)
        }
    };
    let clip = pen.ui.clip_rect();
    // Nothing under the sticky playlist title should add a song.
    pen.ui.set_clip_rect(clip.intersect(pen.screen.with_min_y(pen.top + 52.0)));
    let title = if refreshing { tr!("phone-lib-suggest-refreshing") } else { tr!("ui-suggested-songs") };
    let action = (more && !refreshing).then_some(tr!("ui-suggested-refresh"));
    let (mut y, refresh) = pen.heading(y + 24.0, key, title, None, action);
    if let Some(label) = action && let Some(r) = pen.ui.ctx().read_response(key.with("more")) {
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    }
    if songs.is_empty() && !refreshing {
        y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("phone-lib-suggest-empty"), pen.look.ink2, pen.wide() - 2.0 * M, 3) + 10.0;
    }
    let (mut play, mut add) = (None, None);
    for (i, t) in songs.iter().enumerate() {
        let row = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide() - 54.0, ROW));
        if row.intersects(pen.ui.clip_rect()) {
            let id = key.with(&t.id);
            if pen.song(row, id, t, None) {
                play = Some(i);
            }
            let at = pos2(pen.right - 30.0, row.center().y);
            if pen.icon(id.with("add"), at, Icon::Glyph(icon::LIST_PLUS), 22.0, pen.look.ink) {
                add = Some((*t).clone());
            }
            for (button, label) in [(id, tr!("ui-play")), (id.with("dots"), tr!("ui-more-options")), (id.with("add"), tr!("ui-suggested-add"))] {
                if let Some(r) = pen.ui.ctx().read_response(button) {
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} · {}", t.title, label)));
                }
            }
        }
        y += ROW;
    }
    pen.ui.set_clip_rect(clip);
    if app.backend.api().epoch() != epoch {
        return y;
    }
    if let Some(t) = add {
        app.add_to_playlist(id.to_owned(), &[t], Duplicates::Skip, false);
        haptic::play(Haptic::Confirm);
        pace::need(pen.ui.ctx(), pace::Need::Next, "add suggestion");
    } else if let Some(i) = play {
        app.play_loose(songs.into_iter().cloned().collect(), i);
    } else if refresh {
        again(app, pen, id);
    }
    y
}

fn again(app: &mut App, pen: &Pen, id: &str) {
    if let Some(req) = app.suggested.again(id, pen.now) {
        app.backend.request(req);
        pace::need(pen.ui.ctx(), pace::Need::Next, "refresh suggestions");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{Collection, Req};
    use crate::model::Track;
    use crate::ui::Page;
    use crate::ui::testing::Tested;
    use crate::ytm::SuggestedSongs;

    fn song(id: &str) -> Track {
        Track { id: id.into(), title: id.into(), ..Default::default() }
    }

    fn playlist(id: &str, count: usize) -> Tested {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.page = Page::Playlist(id.into());
        let list = Collection {
            id: id.into(), title: "Evening".into(), owned: true, suggestions_token: Some("first".into()),
            is_album: false, save_id: None, mix: None, subtitle: String::new(), artists: vec![], thumbs: vec![],
            description: None, album_credit_videos: vec![], count: Some(count as u64), sorts: vec![],
            tracks: (0..count).map(|i| song(&format!("Song {i}"))).collect(),
            set_ids: (0..count).map(|i| Some(format!("set-{i}"))).collect(),
        };
        let load = app.lists.load(id, false, false).unwrap().load;
        app.lists.arrived(load, list, false, &[]).unwrap();
        app
    }

    fn request(app: &Tested, expected: &str, more: bool) -> (u64, u64) {
        let mut asks = app.asked().into_iter().filter_map(|r| match r {
            Req::Suggestions { token, refresh, generation, epoch, .. } => {
                assert_eq!((token.as_str(), refresh), (expected, more));
                Some((generation, epoch))
            }
            _ => None,
        });
        let one = asks.next().unwrap();
        assert!(asks.next().is_none());
        one
    }

    #[test]
    fn only_near_the_end_of_an_editable_playlist() {
        let size = [360.0, 640.0];
        let mut app = playlist("PL1", 50);
        app.frame(size, 0.1);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::Suggestions { .. })));
        assert!(available(&app, "PL1"));
        super::super::selection::start(&mut app);
        assert!(!available(&app, "PL1"));
        app.mobile.selection.close();
        list_order::open(&mut app);
        assert!(!available(&app, "PL1"));
        assert!(list_order::back(&mut app));
        super::super::collaborate::open(&mut app);
        assert!(!available(&app, "PL1"));
        super::super::collaborate::close(&mut app);
        assert!(available(&app, "PL1"));
        app.logged_in = false;
        assert!(!available(&app, "PL1"));
        app.logged_in = true;
        app.offline = true;
        assert!(!available(&app, "PL1"));
        app.offline = false;
        app.lists.collection_mut("PL1").unwrap().owned = false;
        assert!(!available(&app, "PL1"));
        for id in ["LM", "SE"] {
            assert!(!available(&playlist(id, 1), id));
        }
    }

    #[test]
    fn retry_and_refresh_follow_the_current_token_and_keep_the_old_batch_on_failure() {
        let mut app = playlist("PL1", 0);
        let size = [360.0, 640.0];
        app.playlist_suggestions = false;
        app.frame(size, 0.1);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::Suggestions { .. })));
        app.playlist_suggestions = true;
        app.frame(size, 0.2);
        app.frame(size, 0.3);
        let (g, epoch) = request(&app, "first", false);
        app.suggested.on_resp("PL1", g, epoch, epoch, None, 0.4);
        let retry = app.suggested.again("PL1", 0.5).unwrap();
        app.backend.request(retry);
        let (retry, _) = request(&app, "first", false);
        assert!(retry > g);
        let batch = SuggestedSongs { tracks: vec![song("Bright")], next: Some("next".into()) };
        app.suggested.on_resp("PL1", retry, epoch, epoch, Some(batch), 0.6);
        let refresh = app.suggested.again("PL1", 0.7).unwrap();
        app.backend.request(refresh);
        let (refresh, _) = request(&app, "next", true);
        assert!(app.suggested.again("PL1", 0.8).is_none());
        app.suggested.on_resp("PL1", refresh, epoch, epoch, None, 0.9);
        let list = &app.lists.get("PL1").unwrap().c;
        let Some(Shelf::Songs { rows, more: true, refreshing: false }) = app.suggested.shelf(list, false) else { panic!("no retry") };
        assert_eq!(rows[0].id, "Bright");
    }

    #[test]
    fn a_late_suggestion_cannot_race_removal_after_undo_expires() {
        use crate::ui::Action;

        let mut app = playlist("PL1", 1);
        let size = [480.0, 1067.0];
        app.frame(size, 0.1);
        let (g, epoch) = request(&app, "first", false);
        let load = app.lists.get("PL1").unwrap().load;
        let key = Id::unique(("m-list-suggestions", "PL1", load, epoch));
        let offered = |app: &Tested, video: &str| app.ctx.read_response(key.with(video).with("add")).is_some();
        app.apply(Action::RemoveFromPlaylist(vec![0]));
        assert!(app.removal_pending("PL1", "Song 0"));
        let batch = SuggestedSongs { tracks: vec![song("Song 0"), song("Bright")], next: None };
        app.suggested.on_resp("PL1", g, epoch, epoch, Some(batch), 0.2);
        app.frame(size, 0.3);
        assert!(offered(&app, "Bright") && !offered(&app, "Song 0"));
        app.apply(Action::Undo);
        assert!(!app.lists.edits.recently_removed("PL1", "Song 0"));
        app.apply(Action::RemoveFromPlaylist(vec![0]));
        app.settle();
        assert!(!app.removal_pending("PL1", "Song 0"));
        assert!(app.asked().iter().any(|r| matches!(r, Req::RemoveFromPlaylist { .. })));
        app.frame(size, 0.5);
        assert!(offered(&app, "Bright") && !offered(&app, "Song 0"));
    }

    #[test]
    fn a_tap_adds_the_offered_song_once_and_a_failure_offers_it_again() {
        let mut app = playlist("PL1", 1);
        let size = [480.0, 1067.0];
        app.frame(size, 0.1);
        let (g, epoch) = request(&app, "first", false);
        let batch = SuggestedSongs { tracks: vec![song("Song 0"), song("Bright"), song("Bright")], next: None };
        app.suggested.on_resp("PL1", g, epoch, epoch, Some(batch), 0.2);
        let out = app.frame(size, 1.0);
        let rows: Vec<_> = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Bright" => Some(t.pos.y + t.galley.size().y / 2.0),
            _ => None,
        }).collect();
        assert_eq!(rows.len(), 1);
        let pos = pos2(size[0] - 30.0, rows[0]);
        for (now, pressed) in [(1.1, true), (1.2, false)] {
            let tap = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![egui::Event::PointerMoved(pos), tap]);
        }
        let adds: Vec<_> = app.asked().into_iter().filter_map(|r| match r {
            Req::AddToPlaylist { playlist_id, tracks, duplicates, done } => Some((playlist_id, tracks, duplicates, done)),
            _ => None,
        }).collect();
        assert_eq!(adds, [("PL1".to_owned(), vec![song("Bright")], Duplicates::Skip, false)]);
        let offered = |app: &App| {
            let list = &app.lists.get("PL1").unwrap().c;
            matches!(app.suggested.shelf(list, false), Some(Shelf::Songs { rows, .. }) if rows.iter().any(|t| t.id == "Bright"))
        };
        assert!(!offered(&app));
        app.lists.add_failed("PL1", &["Bright".into()]);
        assert!(offered(&app));
    }
}
