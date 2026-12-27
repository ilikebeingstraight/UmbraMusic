//! Picking songs in a collection. A pick is one occurrence, including in a sorted view.

use std::collections::BTreeMap;

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, LibTab, Page};
use super::look::Role;
use super::parts::{Icon, M, Pen};
use super::library;
use crate::model::Track;
use crate::theme::icon;

#[derive(Default)]
pub(super) struct State {
    page: Option<Page>,
    picked: BTreeMap<usize, String>,
}

impl State {
    pub fn active(&self) -> bool {
        self.page.is_some()
    }

    pub fn close(&mut self) -> bool {
        self.picked.clear();
        self.page.take().is_some()
    }

    pub(super) fn toggle(&mut self, i: usize, t: &Track) {
        if self.picked.remove(&i).is_none_or(|id| id != t.id) {
            self.picked.insert(i, t.id.clone());
        }
    }

    fn has(&self, i: usize, t: &Track) -> bool {
        self.picked.get(&i) == Some(&t.id)
    }
}

pub(super) fn start(app: &mut App) {
    app.mobile.selection = State { page: Some(app.page.clone()), ..Default::default() };
}

/// A page change cancels a pick, even when coming back to the same album later.
pub(super) fn sync(app: &mut App) {
    if app.mobile.selection.page.as_ref().is_some_and(|p| p != &app.page || app.settings_open) {
        app.mobile.selection.close();
    }
}

pub(super) fn song(state: &mut State, pen: &mut Pen, rect: Rect, key: Id, track: &Track, i: usize, number: Option<usize>) -> bool {
    if !state.active() {
        return pen.song(rect, key, track, number);
    }
    let on = state.has(i, track);
    if pen.song_row(rect, key, track, number, Some(on)) {
        state.toggle(i, track);
    }
    false
}

fn rows(app: &App) -> Option<&[Track]> {
    match app.page {
        Page::Library(LibTab::History) => app.history.as_deref(),
        Page::Library(LibTab::Uploads) => app.uploads.as_deref(),
        Page::Library(LibTab::Downloads) => app.downloads.as_deref(),
        _ => Some(&app.lists.get(app.page_list()?)?.c.tracks),
    }
}

#[derive(Clone, Copy)]
enum Batch {
    Queue,
    Playlist,
    Like,
    Download,
}

impl Batch {
    fn label(self) -> &'static str {
        match self {
            Self::Queue => tr!("ui-add-queue"),
            Self::Playlist => tr!("ui-add-playlist"),
            Self::Like => tr!("ui-like"),
            Self::Download => tr!("settings-download"),
        }
    }

    fn apply(self, app: &mut App, pen: &mut Pen, tracks: Vec<Track>) {
        if tracks.is_empty() { return; }
        match self {
            Self::Queue => pen.acts.extend(tracks.into_iter().map(Action::Enqueue)),
            Self::Like => pen.acts.push(Action::LikeMany(tracks, true)),
            Self::Playlist => app.apply(Action::AddToPlaylist(tracks)),
            Self::Download => pen.acts.push(Action::DownloadMany(None, tr!("ui-selected-songs").into(), Some(tracks))),
        }
    }
}

pub(super) fn tools(app: &mut App, _pen: &mut Pen, y: f32, _key: Id) -> Option<f32> {
    app.mobile.selection.active().then_some(y + 50.0)
}

/// The choices stay at the top even thousands of songs down. Resolve the visible order
/// on a batch tap, avoiding a second sort or a clone of the songs while scrolling.
pub(super) fn overlay(app: &mut App, pen: &mut Pen) {
    if !app.mobile.selection.active() || app.np_open || app.settings_open {
        return;
    }
    let Some(list) = rows(app) else {
        app.mobile.selection.close();
        return;
    };
    let id = Id::unique("m-pick-tracks");
    let state = &app.mobile.selection;
    let n = state.picked.len();
    let top = pen.top;
    let foot = top + if n == 0 { 52.0 } else { 102.0 };
    let panel = Rect::from_min_max(pen.screen.min, pos2(pen.screen.right(), foot));
    pen.ui.painter().rect_filled(panel, 0.0, pen.look.ground);
    pen.tap(id.with("panel"), panel);
    let mid = top + 26.0;
    let title = tr!("ui-selected-count", count = n);
    let toggle = if n == 0 { tr!("ui-select-all") } else { tr!("ui-select-none") };
    let tail = pen.write(pos2(pen.right - M, mid), Align::Max, Role::Body, toggle, pen.look.ink, pen.wide() * 0.36);
    pen.write(pos2(pen.left + 54.0, mid), Align::Min, Role::Row, &title, pen.look.ink, tail.left() - pen.left - 66.0);
    if pen.icon(id.with("close"), pos2(pen.left + 26.0, mid), Icon::Glyph(icon::X), 18.0, pen.look.ink) {
        app.mobile.selection.close();
        return;
    }
    let all = pen.tap(id.with("all"), tail.expand2(vec2(10.0, 14.0))).tapped;
    let batch = if n == 0 {
        None
    } else {
        let mut actions = vec![Batch::Queue];
        if app.logged_in && !matches!(app.page, Page::Library(LibTab::Uploads)) {
            actions.extend([Batch::Playlist, Batch::Like]);
        }
        actions.push(Batch::Download);
        let labels: Vec<_> = actions.iter().map(|b| b.label()).collect();
        library::chips(pen, top + 48.0, id.with("batch"), &labels, usize::MAX).map(|i| actions[i])
    };
    if all && n > 0 {
        app.mobile.selection.picked.clear();
    } else if all || batch.is_some() {
        let order = app.find.rows(&app.page, list).unwrap_or_else(|| (0..list.len()).collect());
        if let Some(action) = batch {
            let tracks: Vec<_> = order.into_iter().filter(|&i| state.has(i, &list[i])).map(|i| list[i].clone()).collect();
            app.mobile.selection.close();
            if tracks.len() == n {
                action.apply(app, pen, tracks);
            } else {
                app.toast(tr!("status-playlist-reload"));
            }
        } else {
            app.mobile.selection.picked = order.into_iter().map(|i| (i, list[i].id.clone())).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_occurrences_and_refreshes_do_not_redirect_a_pick() {
        let mut app = App::for_tests();
        app.go(Page::Library(LibTab::History));
        start(&mut app);
        let a = Track { id: "A".into(), ..Default::default() };
        let b = Track { id: "B".into(), ..Default::default() };
        let state = &mut app.mobile.selection;
        state.toggle(3, &a);
        state.toggle(7, &a);
        state.toggle(3, &a);
        assert!(!state.has(3, &a) && state.has(7, &a) && !state.has(7, &b));
        app.go(Page::Home);
        sync(&mut app);
        assert!(!app.mobile.selection.active());
    }
}
