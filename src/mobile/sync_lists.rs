//! Spotify links, with the same controls from Settings and from the destination.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, TryRecvError};

use egui::{Align, Context, Id, Rect, pos2, vec2};

use super::super::{Action, App, Page, lists::LIKED_MUSIC, transfer, vector};
use super::look::Role;
use super::nav;
use super::parts::{Icon, M, Pen};
use super::settings::{self, Sub};
use crate::model::Target;
use crate::theme::icon;
use crate::transfer::Transfer;
use crate::transfer::sync::{Problem, Row};

#[derive(Default)]
pub struct State {
    key: String,
    shortcut: bool,
    question: Option<Question>,
    writing: Option<(Question, mpsc::Receiver<bool>)>,
    retry: Option<Question>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change { Check, Adopt, Remove(bool), Stop }

#[derive(Clone)]
struct Question {
    change: Change,
    row: Row,
    epoch: u64,
}

impl Question {
    fn valid(&self, row: &Row, epoch: u64, own: bool) -> bool {
        self.epoch == epoch && self.row.key == row.key && self.row.account == row.account
            && (row.key != "liked" || self.change == Change::Stop)
            && self.row.parts == row.parts && self.row.liked == row.liked && self.row.remove == row.remove
            && match self.change {
                Change::Check => own,
                Change::Adopt => !own,
                Change::Remove(on) => own && !row.liked && row.remove != on,
                Change::Stop => true,
            }
    }

    fn prompt(&self) -> (&'static str, String) {
        match self.change {
            Change::Check => {
                let mut why = if self.row.liked { tr!("phone-set-sync-check-liked") } else { tr!("phone-set-sync-check-ask") }.to_owned();
                if self.row.remove && !self.row.liked {
                    why.push(' ');
                    why.push_str(tr!("phone-set-sync-check-remove"));
                }
                (tr!("sync-check-now"), why)
            }
            Change::Adopt => (tr!("sync-use-sign-in"), tr!("phone-set-sync-adopt-ask").into()),
            Change::Remove(_) => (tr!("phone-set-sync-allow"), format!("{} {}", tr!("phone-set-sync-remove-ask"), tr!("phone-set-safe-remove"))),
            Change::Stop => (tr!("sync-stop"), tr!("phone-set-sync-stop-ask").into()),
        }
    }
}

fn shortcut() -> Id {
    Id::unique("m-sync-playlist")
}

pub fn playlist(app: &App, pen: &mut Pen, y: f32, id: &str) -> f32 {
    if !app.logged_in {
        return y;
    }
    let api = app.backend.api();
    let row = if id == LIKED_MUSIC {
        app.transfer.rows().into_iter().find(|r| r.liked && Transfer::own(r, &api))
    } else {
        app.transfer.row_for_playlist(id, &api)
    };
    let Some(row) = row else { return y };
    let more = if row.to_review > 0 { tr!("sync-to-review", count = row.to_review) } else { String::new() };
    if settings::row(pen, y, shortcut(), tr!("sync-tag"), &more) {
        pen.ui.data_mut(|d| d.insert_temp(shortcut(), row.key));
    }
    y + 56.0
}

/// After list.rs is finished borrowing the collection.
pub fn visit(app: &mut App, ctx: &Context) {
    if let Some(key) = ctx.data_mut(|d| d.remove_temp::<String>(shortcut())) {
        app.go(Page::Settings);
        open(app, key, true);
    }
}

fn open(app: &mut App, key: String, shortcut: bool) {
    let state = &mut app.mobile.sync_lists;
    (state.key, state.shortcut, state.question) = (key, shortcut, None);
    app.mobile.sub = Sub::SyncPlaylist;
}

pub fn back(app: &mut App) -> bool {
    let state = &mut app.mobile.sync_lists;
    match app.mobile.sub {
        Sub::SyncConfirm => {
            state.question = None;
            app.mobile.sub = Sub::SyncPlaylist;
        }
        Sub::SyncPlaylist if state.shortcut => {
            state.shortcut = false;
            app.settings_open = false;
            app.mobile.sub = Sub::None;
        }
        _ => return false,
    }
    true
}

fn status(row: &Row, own: bool, checking: bool) -> String {
    if checking {
        return tr!("sync-checking").into();
    }
    if row.key == "liked" {
        return tr!("phone-set-safe-liked").into();
    }
    if !own {
        return tr!("sync-other-sign-in").into();
    }
    if let Some(problem) = row.problem {
        return match problem {
            Problem::SpotifySignIn => tr!("sync-paused-sign-in"),
            Problem::Unreadable => tr!("sync-unreadable"),
            Problem::PlaylistGone => tr!("sync-playlist-gone"),
        }.into();
    }
    if let Some(error) = &row.error {
        return error.clone();
    }
    if row.to_review > 0 {
        return tr!("sync-to-review", count = row.to_review);
    }
    let mut notes = Vec::new();
    if row.last_added > 0 {
        notes.push(tr!("sync-added", count = row.last_added));
    }
    if row.last_removed > 0 {
        notes.push(tr!("sync-removed", count = row.last_removed));
    }
    if notes.is_empty() && row.last_checked.is_some() {
        notes.push(tr!("sync-up-to-date").to_owned());
    }
    notes.push(transfer::checked_ago(row.last_checked));
    notes.join(" · ")
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let page = app.mobile.sub;
    let id = Id::unique(("m-sync", page));
    if let Some((question, done)) = app.mobile.sync_lists.writing.take() {
        match done.try_recv() {
            Err(TryRecvError::Empty) => {
                app.mobile.sync_lists.writing = Some((question, done));
                let y = settings::head(app, pen, id, at, tr!("sync-title"));
                return note(pen, y, tr!("phone-set-safe-saving"));
            }
            Ok(true) => {
                app.mobile.sync_lists.retry = None;
                if question.change == Change::Stop && page == Sub::SyncPlaylist && app.mobile.sync_lists.key == question.row.key {
                    if !back(app) {
                        app.mobile.sub = Sub::Synced;
                    }
                    return pen.top;
                }
            }
            _ => {
                app.mobile.sync_lists.retry = Some(question);
                app.toast(tr!("phone-set-safe-link"));
            }
        }
    }
    if page == Sub::Synced {
        return index(app, pen, id, at);
    }
    let row = app.transfer.rows().into_iter().find(|r| r.key == app.mobile.sync_lists.key);
    let Some(row) = row.filter(|_| app.logged_in) else {
        let y = settings::head(app, pen, id, at, tr!("sync-title"));
        return note(pen, y, if app.logged_in { tr!("phone-set-sync-gone") } else { tr!("phone-set-sync-sign-in") });
    };
    if page == Sub::SyncConfirm {
        confirm(app, pen, id, at, &row)
    } else {
        controls(app, pen, id, at, &row)
    }
}

fn note(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink2, pen.wide() - 2.0 * M, 8) + 16.0
}

fn index(app: &mut App, pen: &mut Pen, id: Id, at: f32) -> f32 {
    let y = settings::head(app, pen, id, at, tr!("sync-title"));
    let mut y = super::sync_options::draw(app, pen, y);
    if !app.logged_in {
        y = note(pen, y, tr!("phone-set-sync-sign-in"));
        if app.signing_in.load(Ordering::Relaxed) {
            return note(pen, y, tr!("ui-loading"));
        }
        if pen.pill(id.with("sign"), pen.left + M, y, tr!("settings-sign-in-with-google"), true).0 {
            app.start_sign_in(pen.ui.ctx());
        }
        return y + 48.0;
    }
    let api = app.backend.api();
    let rows = app.transfer.rows();
    let checking = app.transfer.checking();
    if rows.is_empty() {
        y = note(pen, y, tr!("phone-set-sync-empty"));
    }
    for row in rows {
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 72.0 * pen.look.text.max(1.0)));
        y = rect.bottom();
        if !pen.sees(rect) {
            continue;
        }
        let tapped = pen.tap(id.with(&row.key), rect);
        pen.lit(rect, tapped.press);
        let mid = rect.center().y;
        let cover = Rect::from_min_size(pos2(pen.left + M, mid - 24.0), vec2(48.0, 48.0));
        if row.key == "liked" {
            pen.raised(cover, 14.0, 0.0);
            vector::heart(pen.ui, cover.center(), 22.0, true, pen.look.ink);
        } else {
            pen.cover(cover, &transfer::spotify_thumbs(&row.art), 14.0);
        }
        let (x, w) = (cover.right() + 14.0, pen.right - cover.right() - 64.0);
        let text = if app.transfer.suspended(&row.key) {
            tr!("phone-set-safe-link").into()
        } else {
            status(&row, Transfer::own(&row, &api), checking.as_ref() == Some(&row.key))
        };
        pen.write(pos2(x, mid - 11.0 * pen.look.text), Align::Min, Role::Row, &row.name, pen.look.ink, w);
        pen.write(pos2(x, mid + 11.0 * pen.look.text), Align::Min, Role::Body, &text, pen.look.ink2, w);
        pen.draw_icon(pos2(pen.right - 28.0, mid), Icon::Glyph(icon::CHEVRON_RIGHT), 18.0, pen.look.ink3);
        if tapped.tapped {
            open(app, row.key, false);
        }
    }
    if pen.pill(id.with("transfer"), pen.left + M, y + 8.0, tr!("transfer-title"), true).0 {
        pen.acts.push(Action::Go(Page::Transfer));
    }
    y + 56.0
}

fn controls(app: &mut App, pen: &mut Pen, id: Id, at: f32, row: &Row) -> f32 {
    let mut y = settings::head(app, pen, id, at, tr!("sync-tag"));
    let api = app.backend.api();
    let own = Transfer::own(row, &api);
    let checking = app.transfer.checking();
    let x = pen.left + M;
    y += pen.lines(pos2(x, y), Align::Min, Role::Heading, &row.name, pen.look.ink, pen.wide() - 2.0 * M, 4) + 8.0;
    let suspended = app.transfer.suspended(&row.key);
    let status = if suspended { tr!("phone-set-safe-link").into() } else { status(row, own, checking.as_ref() == Some(&row.key)) };
    y = note(pen, y, &format!("{} · {status}", tr!("status-songs", count = row.songs)));
    if own && !app.mobile.sync_lists.shortcut && row.problem != Some(Problem::PlaylistGone) {
        let target = if row.liked { Some(LIKED_MUSIC) } else { row.playlist.as_deref() };
        if let Some(target) = target {
            let label = if row.liked { tr!("transfer-open-liked") } else { tr!("sync-open-playlist") };
            if settings::row(pen, y, id.with("open"), label, "") {
                pen.acts.push(Action::Open(Target::Playlist(target.to_owned())));
            }
            y += 62.0;
        }
    }
    if checking.is_some() || app.transfer.running() || !app.xfer.pending.is_empty() {
        return note(pen, y, tr!("phone-set-sync-busy"));
    }
    let mut change = None;
    if suspended {
        if let Some(question) = app.mobile.sync_lists.retry.clone().filter(|q| q.valid(row, api.epoch(), own)) {
            if pen.pill(id.with("retry"), x, y, tr!("ui-try-again"), true).0 {
                apply(app, pen.ui.ctx(), question);
            }
            y += 60.0;
        }
    } else if row.key == "liked" {
        // Existing links can be stopped. No Spotify identity is available to resume them.
    } else if !own {
        if pen.pill(id.with("adopt"), x, y, tr!("sync-use-sign-in"), true).0 {
            change = Some(Change::Adopt);
        }
        y += 60.0;
    } else {
        if app.offline {
            y = note(pen, y, tr!("nav-offline"));
        }
        if row.to_review > 0 && row.problem != Some(Problem::PlaylistGone) {
            if pen.pill(id.with("review"), x, y, tr!("sync-review"), true).0 {
                review(app, pen, row);
            }
            y += 60.0;
        }
        if row.problem == Some(Problem::SpotifySignIn) {
            if pen.pill(id.with("spotify"), x, y, tr!("transfer-sign-in-spotify"), true).0 {
                app.start_spotify_sign_in(pen.ui.ctx());
            }
            y += 60.0;
        } else if row.problem != Some(Problem::PlaylistGone) {
            if pen.pill(id.with("check"), x, y, tr!("sync-check-now"), row.to_review == 0).0 {
                change = Some(Change::Check);
            }
            y += 60.0;
        }
        if !row.liked && row.problem != Some(Problem::PlaylistGone) {
            let (end, tapped) = settings::toggle(pen, y, id.with("remove"), tr!("phone-set-sync-remove"), tr!("phone-set-sync-remove-why"), row.remove);
            if tapped {
                change = Some(Change::Remove(!row.remove));
            }
            y = end + 12.0;
        }
    }
    if pen.pill(id.with("stop"), x, y, tr!("sync-stop"), false).0 {
        change = Some(Change::Stop);
    }
    if let Some(change) = change {
        let question = Question { change, row: row.clone(), epoch: api.epoch() };
        if change == Change::Remove(false) {
            apply(app, pen.ui.ctx(), question);
        } else {
            app.mobile.sync_lists.question = Some(question);
            app.mobile.sub = Sub::SyncConfirm;
        }
    }
    y + 48.0
}

fn review(app: &mut App, pen: &mut Pen, row: &Row) {
    if !app.transfer.recoveries(&app.backend).is_empty() {
        pen.acts.push(Action::Go(Page::Transfer));
        app.toast(tr!("phone-set-sync-busy"));
        return;
    }
    app.transfer.review_link(&app.backend, &row.key);
    if app.transfer.job.lock().unwrap().as_ref().is_some_and(|job| job.review && job.source.key() == row.key) {
        app.xfer.completed.clear();
        transfer::reset_run(app);
        pen.acts.push(Action::Go(Page::Transfer));
    } else {
        app.toast(tr!("phone-set-sync-busy"));
    }
}

fn confirm(app: &mut App, pen: &mut Pen, id: Id, at: f32, row: &Row) -> f32 {
    let Some(question) = app.mobile.sync_lists.question.clone() else {
        app.mobile.sub = Sub::SyncPlaylist;
        return pen.top;
    };
    let (label, why) = question.prompt();
    let mut y = settings::head(app, pen, id, at, label);
    let api = app.backend.api();
    if !question.valid(row, api.epoch(), Transfer::own(row, &api)) {
        return note(pen, y, tr!("transfer-error-account-changed"));
    }
    let (x, width) = (pen.left + M, pen.wide() - 2.0 * M);
    y += pen.lines(pos2(x, y), Align::Min, Role::Heading, &row.name, pen.look.ink, width, 5) + 12.0;
    y = note(pen, y, &why);
    let cancel = pen.pill(id.with("cancel"), x, y, tr!("ui-cancel"), true).0;
    let w = pen.pill_width(label).min(width);
    if w + 12.0 + pen.pill_width(tr!("ui-cancel")) > width {
        y += 60.0;
    }
    let yes = pen.pill(id.with("yes"), pen.right - M - w, y, label, false).0;
    if cancel || yes {
        nav::back(app, pen.ui.ctx());
    }
    if yes {
        apply(app, pen.ui.ctx(), question);
    }
    y + 48.0
}

/// Serializing a large link reads and writes every one of its songs.
fn apply(app: &mut App, ctx: &Context, question: Question) {
    let transfer = app.transfer.clone();
    if transfer.running() || transfer.checking().is_some() || !app.xfer.pending.is_empty() {
        app.toast(tr!("phone-set-sync-busy"));
        return;
    }
    if question.change == Change::Check {
        transfer.check_link(&app.backend, &question.row.key);
        return;
    }
    transfer.suspend_link(&question.row.key);
    let saving = question.clone();
    let (send, receive) = mpsc::channel();
    let (api, ctx) = (app.backend.api(), ctx.clone());
    let save = move || {
        let key = &question.row.key;
        let row = transfer.rows().into_iter().find(|r| r.key == *key);
        let valid = row.is_some_and(|r| question.valid(&r, api.epoch(), Transfer::own(&r, &api)));
        let ready = valid && !transfer.running() && transfer.checking().is_none();
        let saved = ready && {
            match question.change {
                Change::Adopt => transfer.adopt_link(key, &api),
                Change::Remove(on) => transfer.set_remove(key, on),
                Change::Stop => transfer.unlink(key),
                Change::Check => unreachable!(),
            }.is_ok()
        };
        let _ = send.send(saved);
        if crate::platform::get().on_screen() {
            ctx.request_repaint();
        }
    };
    if std::thread::Builder::new().name("playlist sync".into()).spawn(save).is_err() {
        app.mobile.sync_lists.retry = Some(saving);
        app.toast(tr!("phone-set-safe-link"));
        return;
    }
    app.mobile.sync_lists.writing = Some((saving, receive));
}

#[cfg(test)]
pub(super) fn scenes(mut capture: impl FnMut(&str, &mut super::super::testing::Tested)) {
    let mut app = App::for_tests();
    (app.settings_open, app.mobile.sub) = (true, Sub::Synced);
    capture("sync-signed-out", &mut app);

    let api = app.backend.api();
    api.stage_session();
    app.logged_in = true;
    capture("sync-empty", &mut app);

    let row = Row {
        key: "coast".into(), name: "The coast road".into(), art: None, liked: false,
        playlist: Some("PLcoast".into()), parts: vec!["PLcoast".into()],
        account: app.backend.playlist_cache_scope().unwrap(), songs: 34, to_review: 0,
        last_checked: None, last_added: 0, last_removed: 0, remove: false, problem: None, error: None,
    };
    let review = Row {
        key: "train".into(), name: "Last train home".into(), to_review: 3, songs: 21, remove: true,
        playlist: Some("PLtrain".into()), parts: vec!["PLtrain".into()], ..row.clone()
    };
    let liked = Row {
        key: "piano".into(), name: "Quiet piano".into(), liked: true,
        playlist: None, parts: Vec::new(), songs: 48, ..row.clone()
    };
    let other = Row {
        key: "radio".into(), name: "Sunday radio".into(), account: ("old".into(), String::new()),
        playlist: Some("PLradio".into()), parts: vec!["PLradio".into()], songs: 17, ..row.clone()
    };
    app.transfer.set_test_rows(vec![row.clone(), review.clone(), liked.clone(), other.clone()]);
    capture("sync-index", &mut app);
    for (name, link) in [("sync-controls", &row), ("sync-review", &review), ("sync-liked", &liked), ("sync-adopt", &other)] {
        open(&mut app, link.key.clone(), false);
        capture(name, &mut app);
    }
    for (name, link, change) in [
        ("sync-ask-check", &row, Change::Check),
        ("sync-ask-check-remove", &review, Change::Check),
        ("sync-ask-check-liked", &liked, Change::Check),
        ("sync-ask-remove", &row, Change::Remove(true)),
        ("sync-ask-adopt", &other, Change::Adopt),
        ("sync-ask-stop", &row, Change::Stop),
    ] {
        open(&mut app, link.key.clone(), false);
        let question = Question { change, row: link.clone(), epoch: api.epoch() };
        assert!(question.valid(link, api.epoch(), Transfer::own(link, &api)));
        app.mobile.sync_lists.question = Some(question);
        app.mobile.sub = Sub::SyncConfirm;
        capture(name, &mut app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Row {
        Row {
            key: "spotify".into(), name: "Mix".into(), art: None, liked: false,
            playlist: Some("PL".into()), parts: vec!["PL".into()], account: ("account".into(), "channel".into()),
            songs: 7, to_review: 0, last_checked: None, last_added: 0, last_removed: 0, remove: false, problem: None, error: None,
        }
    }

    #[test]
    fn permissions_and_confirmation_follow_the_exact_link() {
        let mut row = example();
        let ask = Question { row: row.clone(), epoch: 8, change: Change::Remove(true) };
        assert!(ask.valid(&row, 8, true));
        assert!(!ask.valid(&row, 9, true));
        assert!(!ask.valid(&row, 8, false));
        row.parts.push("PL2".into());
        assert!(!ask.valid(&row, 8, true));
        row.parts.pop();
        row.account.1 = "another".into();
        assert!(!ask.valid(&row, 8, true));
        row.liked = true;
        let likes = Question { row: row.clone(), ..ask };
        assert!(!likes.valid(&row, 8, true), "Liked Music never loses a song");
        let adopt = Question { change: Change::Adopt, ..likes };
        assert!(adopt.valid(&row, 8, false));
        assert!(!adopt.valid(&row, 8, true));
    }

    #[test]
    fn review_errors_and_in_flight_checks_take_priority() {
        let mut row = example();
        assert_eq!(status(&row, true, false), tr!("sync-never-checked"));
        row.to_review = 3;
        assert_eq!(status(&row, true, false), tr!("sync-to-review", count = 3));
        row.problem = Some(Problem::SpotifySignIn);
        assert_eq!(status(&row, true, false), tr!("sync-paused-sign-in"));
        assert_eq!(status(&row, false, false), tr!("sync-other-sign-in"));
        assert_eq!(status(&row, true, true), tr!("sync-checking"));
    }

    #[test]
    fn back_cancels_then_returns_to_the_playlist() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        app.page = Page::Playlist("PL".into());
        ctx.data_mut(|d| d.insert_temp(shortcut(), "spotify".to_owned()));
        visit(&mut app, &ctx);
        assert!(app.settings_open && app.mobile.sub == Sub::SyncPlaylist);
        app.mobile.sync_lists.question = Some(Question { change: Change::Stop, row: example(), epoch: 1 });
        app.mobile.sub = Sub::SyncConfirm;
        app.asked();
        assert!(nav::back(&mut app, &ctx));
        assert!(app.mobile.sync_lists.question.is_none() && app.mobile.sub == Sub::SyncPlaylist);
        assert!(nav::back(&mut app, &ctx));
        assert!(!app.settings_open && app.page == Page::Playlist("PL".into()));
        assert!(app.asked().is_empty());
    }
}
