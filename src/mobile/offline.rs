//! A kept playlist stays in its own order, including missing files. The account and
//! channel have to match the snapshot before anything about it is shown.

use std::collections::BTreeMap;
use std::sync::{Arc, mpsc};

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::lists::LIKED_MUSIC;
use super::super::offline_playlists::{PendingPlay, Playlist};
use super::super::{Action, App, LibTab, Page, widgets};
use super::look::Role;
use super::nav;
use super::parts::{Icon, M, Pen, ROW};
use super::settings::{self as prefs, Sub};
use crate::model::Track;
use crate::theme::icon;

pub fn settings(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-keep");
    if app.mobile.sub == Sub::ConfirmCleanup {
        return ask(app, pen, at, id.with("ask"));
    }
    let y = prefs::head(app, pen, id, at, tr!("settings-downloads"));
    let (y, change) = prefs::toggle(pen, y, id.with("likes"), tr!("settings-download-liked"), tr!("phone-set-offline-liked"), app.download_liked);
    if change {
        app.keep_downloaded(LIKED_MUSIC, !app.download_liked);
    }
    let (y, change) = prefs::toggle(pen, y, id.with("sync"), tr!("phone-set-offline-sync"), tr!("phone-set-offline-sync-why"), app.keep_downloaded_playlists);
    if change {
        app.keep_downloaded_playlists = !app.keep_downloaded_playlists;
    }
    if app.move_downloads.moving() || app.mobile.download_folder.moving() {
        return moving(pen, y);
    }
    if app.mobile.download_folder.cleanup.is_some() {
        let y = y + pen.lines(pos2(pen.left + M, y + 12.0), Align::Min, Role::Body, tr!("phone-set-offline-changing"), pen.look.ink3, pen.wide() - 2.0 * M, 3) + 32.0;
        return super::download_options::links(app, pen, y);
    }
    let enabled = crate::downloads::cleanup();
    let (y, change) = prefs::toggle(pen, y, id.with("cleanup"), tr!("phone-set-offline-clean"), tr!("phone-set-offline-clean-why"), enabled);
    if change {
        if enabled {
            cleanup(app, pen.ui.ctx(), false);
        } else {
            app.mobile.sub = Sub::ConfirmCleanup;
        }
    }
    super::download_options::links(app, pen, y + 10.0)
}

fn moving(pen: &Pen, y: f32) -> f32 {
    y + pen.lines(pos2(pen.left + M, y + 12.0), Align::Min, Role::Body, tr!("dialog-move-downloads-moving"), pen.look.ink3, pen.wide() - 2.0 * M, 3) + 24.0
}

fn cleanup(app: &mut App, ctx: &egui::Context, on: bool) {
    if app.mobile.download_folder.cleanup.is_some() {
        return;
    }
    let ctx = ctx.clone();
    let (send, receive) = mpsc::channel();
    let change = move || {
        let _ = send.send(crate::downloads::change_cleanup(on));
        if crate::platform::get().on_screen() {
            ctx.request_repaint();
        }
    };
    if std::thread::Builder::new().name("download cleanup".into()).spawn(change).is_err() {
        app.toast(tr!("phone-set-offline-failed"));
        return;
    }
    app.mobile.download_folder.cleanup = Some(receive);
}

pub(super) fn finish_cleanup(app: &mut App) {
    let Some(pending) = &app.mobile.download_folder.cleanup else { return };
    match pending.try_recv() {
        Err(mpsc::TryRecvError::Empty) => return,
        Ok(true) => {
            app.relist_kept();
            app.toast(tr!("settings-saved"));
        }
        _ => app.toast(tr!("phone-set-offline-failed")),
    }
    app.mobile.download_folder.cleanup = None;
}

fn ask(app: &mut App, pen: &mut Pen, at: f32, id: Id) -> f32 {
    let mut y = prefs::head(app, pen, id, at, tr!("phone-set-offline-ask"));
    if app.move_downloads.moving() || app.mobile.download_folder.moving() {
        return moving(pen, y);
    }
    let x = pen.left + M;
    y += pen.lines(pos2(x, y), Align::Min, Role::Artist, tr!("phone-set-offline-ask-why"), pen.look.ink2, pen.wide() - 2.0 * M, usize::MAX) + 24.0;
    let cancel = pen.pill(id.with("cancel"), x, y, tr!("ui-cancel"), true).0;
    let enable = tr!("phone-set-offline-enable");
    let w = pen.pill_width(enable).min(pen.wide() - 2.0 * M);
    if w + 10.0 + pen.pill_width(tr!("ui-cancel")) > pen.wide() - 2.0 * M {
        y += 58.0;
    }
    let yes = pen.pill(id.with("enable"), pen.right - M - w, y, enable, false).0;
    if yes {
        cleanup(app, pen.ui.ctx(), true);
    }
    if yes || cancel {
        nav::back(app, pen.ui.ctx());
    }
    y + 48.0
}

pub fn selected(app: &App) -> Option<&str> {
    if !app.settings_open && app.page == Page::Library(LibTab::Downloads) {
        app.offline_playlist.as_deref()
    } else {
        None
    }
}

fn select(app: &mut App, list: Option<String>) {
    app.offline_playlist = list;
    app.offline_play_pending = None;
    app.selection.clear();
}

pub fn back(app: &mut App) -> bool {
    if app.np_open || selected(app).is_none() {
        return false;
    }
    select(app, None);
    true
}

fn lists(app: &App) -> Option<&BTreeMap<String, Playlist>> {
    let scope = app.offline_playlist_scope.as_ref()?;
    if !app.logged_in || Some(scope) != app.backend.playlist_cache_scope().as_ref() {
        return None;
    }
    app.offline_playlists.for_scope(scope).filter(|lists| !lists.is_empty())
}

/// Above all downloads. Its width leaves a piece of the next cover in sight.
pub fn shelf(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    let Some(lists) = lists(app) else { return y };
    let id = Id::unique(("m-kept", &app.offline_playlist_scope));
    y = pen.heading(y + 8.0, id, tr!("nav-kept-playlists"), None, None).0;
    let side = ((pen.wide() - M) / 2.5 - 12.0).clamp(110.0, 152.0);
    let step = side + 12.0;
    let area = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), side + 54.0 * pen.look.text.max(1.0)));
    if pen.sees(area) {
        let len = lists.len() as f32 * step - 12.0 + 2.0 * M;
        let at = pen.touch.roll(pen.ui.ctx(), id, area, pen.layer, true, Some(len), step);
        let first = ((at - M) / step).floor().max(0.0) as usize;
        let mut chosen = None;
        for (i, (key, list)) in lists.iter().enumerate().skip(first) {
            let x = pen.left + M + step * i as f32 - at;
            if x > pen.right {
                break;
            }
            let rect = Rect::from_min_size(pos2(x, y), vec2(side, area.height()));
            let tap = pen.tap(id.with(key), rect);
            let pic = Rect::from_min_size(rect.min, vec2(side, side));
            pen.cover(pic.shrink(2.0 * tap.press), &list.thumbs, 20.0);
            let line = pic.bottom() + 17.0 * pen.look.text;
            pen.write(pos2(x, line), Align::Min, Role::Row, &list.title, pen.look.ink, side);
            let count = tr!("status-songs", count = list.tracks.len());
            pen.write(pos2(x, line + 20.0 * pen.look.text), Align::Min, Role::Body, &count, pen.look.ink3, side);
            if tap.tapped {
                chosen = Some(key.clone());
            }
        }
        if chosen.is_some() {
            select(app, chosen);
        }
    }
    pen.heading(area.bottom() + 12.0, id.with("all"), tr!("nav-all-downloads"), None, None).0 - 8.0
}

/// A missing copy should stay visible without letting a tap start a stream.
fn missing(pen: &Pen, rect: Rect, song: &Track) {
    let (x, mid) = (rect.left() + M, rect.center().y);
    widgets::paint_song_cover(pen.ui, Rect::from_min_size(pos2(x, mid - 24.0), vec2(48.0, 48.0)), song, 14.0);
    let width = rect.width() - 2.0 * M - 62.0;
    pen.write(pos2(x + 62.0, mid - 10.0), Align::Min, Role::Row, &song.title, pen.look.ink3, width);
    pen.write(pos2(x + 62.0, mid + 11.0), Align::Min, Role::Body, tr!("nav-offline-track-missing"), pen.look.ink3, width);
}

#[derive(Clone)]
struct View {
    revision: (u64, u64, bool, bool),
    indices: Arc<Vec<usize>>,
    // None until the header first becomes visible. Some(None) means all missing.
    first: Option<Option<usize>>,
}

impl View {
    fn has_playable(&mut self, in_view: bool, test: impl FnMut(&usize) -> bool) -> bool {
        in_view && self.first.get_or_insert_with(|| self.indices.iter().position(test)).is_some()
    }
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> Option<f32> {
    let key = selected(app)?.to_owned();
    let Some(list) = lists(app).and_then(|lists| lists.get(&key)) else {
        select(app, None);
        return None;
    };
    let id = Id::unique(("m-offline", &app.offline_playlist_scope, &key));
    let title = list.title.clone();
    let mut y = prefs::head(app, pen, id, at, &title);
    // The header can have just gone back.
    if selected(app).is_none() {
        return Some(y);
    }
    let list = lists(app)?.get(&key)?;
    let (allow_song, clean) = (app.allows_song_versions(), app.hide_explicit);
    let revision = (super::super::offline_playlists::revision(), crate::downloads::looks(), allow_song, clean);
    let mut view = pen.ui.data(|d| d.get_temp::<View>(id)).filter(|v| v.revision == revision).unwrap_or_else(|| {
        let indices = list.tracks.iter().enumerate().filter(|(_, t)| pen.shows(t)).map(|(i, _)| i).collect();
        View { revision, indices: Arc::new(indices), first: None }
    });
    let tracks = view.indices.clone();
    let track = |i: usize| &list.tracks[tracks[i]];
    let available = |t: &Track| crate::downloads::can_play(t, allow_song, clean);
    let checking = app.offline_play_pending.is_some();
    let cover = Rect::from_min_size(pos2(pen.left + M, y), vec2(72.0, 72.0));
    let (x, mid) = (cover.right() + 14.0, cover.center().y);
    pen.cover(cover, &list.thumbs, 18.0);
    let width = pen.right - M - x - 62.0;
    let count = tr!("status-songs", count = tracks.len());
    let label = if checking { tr!("phone-set-offline-check") } else { &count };
    pen.write(pos2(x, mid - 11.0), Align::Min, Role::Row, label, pen.look.ink, width);
    pen.write(pos2(x, mid + 12.0), Align::Min, Role::Body, &list.author, pen.look.ink3, width);
    let at = pos2(pen.right - M - 26.0, mid);
    let cancel = checking && pen.icon(id.with("cancel"), at, Icon::Glyph(icon::X), 21.0, pen.look.ink);
    let play = !checking && view.has_playable(pen.sees(cover), |&i| available(&list.tracks[i]))
        && pen.disc(id.with("play"), at, 25.0, false);
    pen.ui.data_mut(|d| d.insert_temp(id, view.clone()));
    y += 90.0;
    if tracks.is_empty() {
        pen.nothing(y, id, tr!("nav-empty"), "", None);
        return Some(y);
    }
    pen.mark_here = false;
    let first = ((pen.screen.top() - y) / ROW).floor().max(0.0) as usize;
    let mut picked = None;
    for i in first..tracks.len() {
        let song = track(i);
        let top = y + i as f32 * ROW;
        if top > pen.screen.bottom() {
            break;
        }
        let down = pen.rise(i - first);
        let row = Rect::from_min_size(pos2(pen.left, top + down), vec2(pen.wide(), ROW));
        if !available(song) {
            missing(pen, row, song);
        } else if pen.song(row, id.with((i, &song.id)), song, None) {
            picked = Some(i);
        }
    }
    pen.mark_here = true;
    pen.settle();
    let end = y + ROW * tracks.len() as f32;
    if cancel {
        app.offline_play_pending = None;
    } else if picked.is_some_and(|i| app.playing_song().is(&track(i).id)) && app.resume_at.is_none() && !app.click_replays() {
        app.offline_play_pending = None;
        pen.acts.push(Action::TogglePlay);
    } else if play || picked.is_some() {
        let songs = tracks.iter().map(|&i| list.tracks[i].clone()).collect();
        app.drop_pending_play();
        if let Some(media) = &app.media {
            media.set_direct(false);
        }
        let ready = app.backend.check_offline_playlist(songs, picked, allow_song, clean);
        app.offline_play_pending = Some(PendingPlay { generation: app.generation, allow_song, clean, guest: app.jam.guest(), ready });
    }
    Some(end)
}

#[cfg(test)]
pub(super) fn scenes(mut capture: impl FnMut(&str, &mut super::super::testing::Tested)) {
    let mut app = App::for_tests();
    app.backend.api().stage_session();
    app.logged_in = true;
    app.offline = true;
    app.page = Page::Library(LibTab::Downloads);
    let tracks: Vec<_> = [
        ("Long shadows", "June Harbour", 196),
        ("Salt air", "The North Quay", 240),
        ("After the last train", "Nell Grove", 223),
        ("Low tide", "Clay Field", 181),
        ("Orange sky", "Avery Vale", 237),
        ("Ferry lights", "June Harbour", 252),
        ("Sunday paper", "River Steps", 196),
        ("The old station", "The North Quay", 205),
        ("Back to the sea", "Nell Grove", 194),
    ].into_iter().enumerate().map(|(i, (song, artist, duration))| Track {
        id: format!("offline-{i}"), title: song.into(), duration: Some(duration),
        artists: vec![crate::model::Link { name: artist.into(), id: None }], ..Default::default()
    }).collect();
    let (login, channel) = app.backend.playlist_cache_scope().unwrap();
    app.offline_playlists = serde_json::from_value(serde_json::json!({
        "login": login, "channels": { (channel.clone()): {
            "PL1": { "title": "The coast road", "author": "Alex", "tracks": tracks },
            "PL2": { "title": "After hours", "author": "Robin", "tracks": &tracks[..4] },
            "PL3": { "title": "Before sunrise", "author": "Rae", "tracks": &tracks[2..] }
        }}
    })).unwrap();
    app.offline_playlist_scope = Some((login, channel));
    app.downloads = Some(tracks);
    assert_eq!(lists(&app).unwrap().len(), 3);
    capture("offline-downloads", &mut app);

    select(&mut app, Some("PL1".into()));
    capture("offline-kept", &mut app);
    let (_send, ready) = crossbeam_channel::bounded(1);
    app.offline_play_pending = Some(PendingPlay {
        generation: app.generation, allow_song: app.allows_song_versions(),
        clean: app.hide_explicit, guest: false, ready,
    });
    capture("offline-checking", &mut app);

    // Both playlist shortcuts and export also share space on the live playlist.
    select(&mut app, None);
    app.offline = false;
    let id = "PL1";
    let tracks = app.downloads.take().unwrap();
    let list = crate::backend::Collection {
        id: id.into(), is_album: false, save_id: None, mix: None, title: "The coast road".into(),
        subtitle: "Alex".into(), artists: vec![], description: None, thumbs: vec![],
        set_ids: vec![None; tracks.len()], count: Some(tracks.len() as u64), tracks,
        album_credit_videos: vec![], owned: true, sorts: vec![], suggestions_token: None,
    };
    app.transfer.set_test_rows(vec![crate::transfer::sync::Row {
        key: "coast".into(), name: list.title.clone(), art: None, liked: false,
        playlist: Some(id.into()), parts: vec![id.into()], account: app.offline_playlist_scope.clone().unwrap(),
        songs: list.tracks.len(), to_review: 2, last_checked: None, last_added: 0, last_removed: 0,
        remove: false, problem: None, error: None,
    }]);
    let start = app.lists.load(id, false, false).unwrap();
    app.lists.arrived(start.load, list, false, &[id]).unwrap();
    app.page = Page::Playlist(id.into());
    capture("offline-playlist-actions", &mut app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;
    use crate::backend::Req;

    #[test]
    fn signed_out_preferences_wait_for_a_sign_in_and_cleanup_asks() {
        let mut app = App::for_tests();
        let (size, mut now) = ([480.0, 1067.0], 0.0);
        let id = Id::unique("m-keep");
        (app.settings_open, app.mobile.sub) = (true, Sub::Downloads);
        assert!(!app.logged_in);
        tap(&mut app, &mut now, size, id.with("likes"));
        tap(&mut app, &mut now, size, id.with("sync"));
        assert!(app.download_liked && app.keep_downloaded_playlists);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::DownloadMany { .. })));
        tap(&mut app, &mut now, size, id.with("cleanup"));
        assert_eq!(app.mobile.sub, Sub::ConfirmCleanup);
        tap(&mut app, &mut now, size, id.with("ask").with("cancel"));
        assert_eq!(app.mobile.sub, Sub::Downloads);
        assert!(!crate::downloads::cleanup());
    }

    #[test]
    fn pause_cancels_a_ready_offline_play_before_dispatch() {
        for button in [souvlaki::MediaControlEvent::Pause, souvlaki::MediaControlEvent::Stop, souvlaki::MediaControlEvent::Toggle] {
            let mut app = App::for_tests();
            app.go(Page::Library(LibTab::Downloads));
            let (send, ready) = crossbeam_channel::bounded(1);
            app.offline_play_pending = Some(PendingPlay { generation: app.generation, allow_song: app.allows_song_versions(), clean: app.hide_explicit, guest: false, ready });
            app.press(button);
            let song = Track { id: "late".into(), duration: Some(200), ..Default::default() };
            send.send(crate::downloads::CheckedPlaylist { queue: Some((vec![song], 0)), ..Default::default() }).unwrap();
            app.frame([360.0, 640.0], 0.1);
            assert!(app.offline_play_pending.is_none());
            assert_ne!(app.current_id(), Some("late"));
        }
    }

    #[test]
    fn missing_tracks_are_checked_only_once_per_visible_revision() {
        let mut view = View { revision: (0, 0, true, false), indices: Arc::new((0..10_000).collect()), first: None };
        assert!(!view.has_playable(false, |_| panic!("hidden")));
        let mut calls = 0;
        for _ in 0..50 {
            assert!(!view.has_playable(true, |_| { calls += 1; false }));
        }
        assert_eq!(calls, 10_000);
        view.first = None;
        assert!(view.has_playable(true, |&i| i == 42));
        assert_eq!(view.first, Some(Some(42)));
    }

    #[test]
    fn back_cancels_validation_without_leaving_downloads() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        app.go(Page::Library(LibTab::Downloads));
        select(&mut app, Some("PL".into()));
        let (send, ready) = crossbeam_channel::bounded(1);
        app.offline_play_pending = Some(PendingPlay { generation: app.generation, allow_song: app.allows_song_versions(), clean: app.hide_explicit, guest: false, ready });
        app.settings_open = true;
        assert!(selected(&app).is_none());
        assert!(!back(&mut app));
        app.settings_open = false;
        assert_eq!(selected(&app), Some("PL"));
        assert!(nav::back(&mut app, &ctx));
        assert_eq!(app.page, Page::Library(LibTab::Downloads));
        assert!(selected(&app).is_none() && app.offline_play_pending.is_none());
        assert!(send.send(Default::default()).is_err());
    }

    #[test]
    fn signed_out_cannot_open_an_old_snapshot_or_queue_a_hidden_track() {
        let mut app = App::for_tests();
        app.page = Page::Library(LibTab::Downloads);
        app.offline_playlist_scope = Some(("login".into(), "channel".into()));
        app.offline_playlists = serde_json::from_str(r#"{"login":"login","channels":{"channel":{"PL":{"title":"Private","tracks":[]}}}}"#).unwrap();
        select(&mut app, Some("PL".into()));
        assert!(lists(&app).is_none());
        app.hide_explicit = true;
        let song = |id: &str, explicit| Track { id: id.into(), title: id.into(), explicit, duration: Some(200), ..Default::default() };
        app.downloads = Some(vec![song("hidden", true), song("shown", false)]);
        let (size, mut now) = ([360.0, 640.0], 0.0);
        tap(&mut app, &mut now, size, Id::unique("m-downloads").with("play"));
        app.frame(size, now + 0.1);
        assert_eq!(selected(&app), None);
        assert_eq!(app.current_id(), Some("shown"));
        assert_eq!(app.queue.entries.len(), 1);
    }
}
