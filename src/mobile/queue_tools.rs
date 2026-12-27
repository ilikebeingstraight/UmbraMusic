//! Edit Up next in place. The queue keeps the picks on the same occurrences
//! as songs arrive or leave, and only the ones still ahead are in this list.

use egui::{Align, Id, Pos2, Rect, pos2, vec2};

use super::super::{Action, App, Dialog, NpTab, Page, queue::Queue};
use super::look::{ON, Role};
use super::menu::{self, Part};
use super::motion::Feel;
use super::pace::{Need, need};
use super::parts::{Icon, PLAY_NEXT, Pen};
use crate::model::Track;
use crate::platform::Haptic;
use crate::theme::icon;

pub(super) fn back(app: &mut App) -> bool {
    if app.np_open && app.np_tab == NpTab::UpNext && app.queue.sel.on {
        app.queue.sel.clear();
        return true;
    }
    false
}

/// The shared account reset drops the old playlist choices. Close their sheet
/// too, including a picker whose opening action is still waiting for a frame.
pub(super) fn forget_account(app: &mut App) {
    let m = &mut app.mobile;
    m.list_name.clear();
    m.focus_name = false;
    if matches!(m.menu_part, Part::Save | Part::Name) {
        m.menu_open = false;
        m.menu_pull = 0.0;
        app.dialog.take_if(|d| matches!(d, Dialog::PickPlaylist { .. }));
    }
}

fn upcoming(q: &Queue) -> std::ops::Range<usize> {
    q.index.map_or(0, |i| i + 1)..q.entries.len()
}

pub(super) fn sync(q: &mut Queue) {
    let rows = upcoming(q);
    q.sel.rows.retain(|i| rows.contains(i));
}

fn all(q: &mut Queue) {
    let rows = upcoming(q);
    if q.sel.rows.len() == rows.len() {
        q.sel.start();
    } else {
        q.sel.rows = rows.collect();
    }
}

/// When the held row starts playing or leaves, the action goes away with it.
/// Only jam and playlist rows have an identity we can follow to another index.
pub(super) fn next(app: &App, song: &Track) -> Option<Action> {
    if (app.jam.active() && !super::jam_room::ready(&app.jam)) || (app.jam.guest() && !app.jam.queue) {
        return None;
    }
    let held = app.mobile.queue.menu_entry.as_ref().filter(|(_, entry)| {
        app.np_open && app.np_tab == NpTab::UpNext && entry.track.id == song.id
    });
    let Some((i, held)) = held else { return Some(Action::PlayNext(song.clone())) };
    if app.jam.guest() {
        return None;
    }
    let mut rows = upcoming(&app.queue);
    let same = |j: usize| {
        let e = &app.queue.entries[j];
        e.track.id == held.track.id && e.jam_id() == held.jam_id() && e.row == held.row
    };
    if rows.contains(i) && same(*i) {
        return Some(Action::QueueNext(*i));
    }
    if held.row.is_some() || held.jam_id().is_some() {
        return rows.find(|&j| same(j)).map(Action::QueueNext);
    }
    None
}

/// Freeze the list for the picker. While it's open, playback can move on.
fn save(app: &mut App) {
    let q = &app.queue;
    let tracks = if q.sel.rows.is_empty() {
        q.songs_once()
    } else {
        let rows = upcoming(q);
        q.sel.rows.iter().filter(|&&i| rows.contains(&i)).map(|&i| q.entries[i].track.clone()).collect()
    };
    let Some(first) = tracks.first().cloned() else { return };
    if app.library.is_none() {
        app.request_library();
    }
    app.apply(Action::AddToPlaylist(tracks));
    menu::open(app, &first, Part::Save);
}

pub(super) fn batch_size(app: &App) -> usize {
    match &app.dialog {
        Some(Dialog::PickPlaylist { tracks, .. }) => tracks.len(),
        _ => 0,
    }
}

pub(super) fn take_tracks(app: &mut App, song: &Track) -> Vec<Track> {
    let picker = app.dialog.take_if(|d| matches!(d, Dialog::PickPlaylist { .. }));
    match picker {
        Some(Dialog::PickPlaylist { tracks, .. }) if !tracks.is_empty() => tracks,
        _ => vec![song.clone()],
    }
}

pub(super) fn editable(app: &App) -> bool {
    !app.jam.active() || (app.jam.is_host() && super::jam_room::ready(&app.jam))
}

fn can_clear(app: &App) -> bool {
    editable(app) && (app.queue.entries.len() > usize::from(app.queue.index.is_some()) || app.queue.fill.is_some())
}

pub(super) fn head(app: &mut App, pen: &mut Pen, id: Id, line: Rect, beside: Option<Pos2>, info: &str) {
    if !app.mobile.menu_open {
        app.mobile.queue.menu_entry = None;
    }
    let edit = app.logged_in || can_clear(app);
    let q = &mut app.queue;
    if q.sel.on && (!edit || !app.np_open || app.np_tab != NpTab::UpNext) {
        q.sel.clear();
    }
    let look = pen.look.clone();
    let (x, y) = (line.left(), line.top());
    let at = beside.unwrap_or(pos2(line.right() - 12.0, y + 8.0));
    let room = line.right() - 12.0 - x - if edit && !q.sel.on { 80.0 } else { 32.0 };
    let picked = q.sel.rows.len();
    let title = match (q.sel.on, picked) {
        (false, _) => tr!("ui-up-next").to_owned(),
        (true, 0) if upcoming(q).is_empty() => tr!("ui-queue").to_owned(),
        (true, 0) => tr!("ui-select-songs").to_owned(),
        _ => tr!("phone-play-selected", count = picked),
    };
    if beside.is_none() {
        pen.write(pos2(x, y), Align::Min, Role::Title, &title, look.ink, room);
        pen.write(pos2(x, y + 24.0), Align::Min, Role::Body, info, look.ink3, room);
    }
    if q.sel.on {
        if pen.icon(id.with("done"), at, Icon::Glyph(icon::X), 22.0, look.ink) {
            q.sel.clear();
        }
    } else {
        if edit && pen.icon(id.with("edit"), at - vec2(48.0, 0.0), Icon::Glyph(icon::LIST_CHECKS), 22.0, look.ink2) {
            q.sel.start();
        }
        if pen.icon(id.with("close"), at, Icon::Glyph(icon::CHEVRON_DOWN), 24.0, look.ink2) {
            app.np_tab = NpTab::Art;
        }
    }
}

pub(super) fn foot(app: &mut App, pen: &mut Pen, id: Id, rect: Rect) {
    let editing = app.queue.sel.on;
    let to = if editing { 1.0 } else { 0.0 };
    let k = pen.touch.spring(pen.ui.ctx(), id.with("tools"), to, 0.0, Feel::QUICK);
    let rect = rect.translate(vec2(0.0, 10.0 * (to - k)));
    pen.raised(rect, 22.0, 0.0);
    if !editing && !editable(app) {
        let tap = pen.tap(id.with("room"), rect);
        pen.lit(rect, tap.press);
        let mid = rect.center().y;
        let (x, w) = (rect.left() + 52.0, rect.width() - 96.0);
        let status = if app.jam.reconnecting { tr!("jam-reconnecting") }
            else if !app.jam.welcomed { tr!("jam-connecting") } else { tr!("jam-follow-host") };
        let host = super::listeners::host_name(&app.jam).unwrap_or(tr!("nav-listen-together"));
        pen.draw_icon(pos2(rect.left() + 26.0, mid), Icon::Glyph(icon::USERS), 21.0, ON);
        pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, status, pen.look.ink, w);
        pen.write(pos2(x, mid + 12.0), Align::Min, Role::Body, host, pen.look.ink3, w);
        pen.draw_icon(pos2(rect.right() - 23.0, mid), Icon::Glyph(icon::CHEVRON_RIGHT), 18.0, pen.look.ink3);
        if tap.tapped {
            pen.acts.push(Action::Go(Page::Jam));
        }
        return;
    }
    if !editing {
        if pen.switch(id.with("auto"), rect, 16.0, tr!("settings-autoplay"), tr!("settings-autoplay-desc"), app.autoplay) {
            app.autoplay = !app.autoplay;
            if app.autoplay {
                app.top_up();
            }
        }
        return;
    }
    let rows = upcoming(&app.queue);
    let n = app.queue.sel.rows.len();
    let move_next = app.queue.sel.rows.first().copied().filter(|&i| n == 1 && i > rows.start && i < rows.end && editable(app));
    let remove = can_clear(app);
    let buttons = usize::from(!rows.is_empty()) + usize::from(app.logged_in) + usize::from(move_next.is_some()) + usize::from(remove);
    let wide = rect.width() / buttons.max(1) as f32;
    let mut x = rect.left() + wide * 0.5;
    let tools = id.with((app.queue.revision, rows.start, n));
    let mut key = |which: &str, mark, label: &str, on| {
        let at = pos2(x, rect.center().y);
        x += wide;
        super::below::key(pen, tools.with(which), at, wide, mark, label, on)
    };
    let full = n == rows.len();
    let toggle = if full { tr!("ui-select-none") } else { tr!("ui-select-all") };
    if !rows.is_empty() && key("all", Icon::Glyph(icon::LIST_CHECKS), toggle, full) {
        all(&mut app.queue);
        super::haptic::play(Haptic::Step);
    }
    let label = if n == 0 { tr!("phone-play-queue-save") } else { tr!("phone-key-playlist") };
    if app.logged_in && key(if n == 0 { "save" } else { "add" }, Icon::Glyph(icon::LIST_PLUS), label, false) {
        save(app);
    }
    if let Some(i) = move_next && key("next", Icon::Path(PLAY_NEXT), tr!("player-play-next"), false) {
        app.queue.sel.clear();
        app.apply(Action::QueueNext(i));
        need(pen.ui.ctx(), Need::Next, "queue");
        return;
    }
    let label = if n == 0 { tr!("ui-clear-queue") } else { tr!("ui-remove") };
    if remove && key(if n == 0 { "clear" } else { "remove" }, Icon::Glyph(icon::TRASH_2), label, false) {
        super::haptic::play(Haptic::Reject);
        // Consume these indices now, before a transport key can reorder the queue.
        let action = if n == 0 {
            Action::QueueClear
        } else {
            Action::QueueRemoveMany(app.queue.sel.rows.iter().copied().filter(|i| rows.contains(i)).collect())
        };
        app.queue.sel.clear();
        app.apply(action);
        need(pen.ui.ctx(), Need::Next, "queue");
    }
}

pub(super) fn check(pen: &Pen, at: egui::Pos2, picked: bool, press: f32) {
    let k = 1.0 - 0.18 * press;
    let p = pen.ui.painter();
    if picked {
        p.circle_filled(at, 11.0 * k, ON);
        pen.draw_icon(at, Icon::Glyph(icon::CHECK), 16.0 * k, pen.look.ground);
    } else {
        p.circle_stroke(at, 10.5 * k, egui::Stroke::new(1.5, pen.look.ink3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{layout, nav};
    use crate::backend::{Library, Req};
    use crate::model::{Card, Target};
    use crate::ui::testing::Tested;
    use egui::{Event, PointerButton};

    fn songs(names: &[&str]) -> Vec<Track> {
        names.iter().map(|&name| Track { id: name.into(), title: name.into(), duration: Some(200), ..Default::default() }).collect()
    }

    fn ids(app: &App) -> Vec<&str> {
        app.queue.entries.iter().map(|e| e.track.id.as_str()).collect()
    }

    #[test]
    fn picks_follow_insertions_and_stop_at_the_song_that_started() {
        let mut app = App::for_tests();
        app.play_loose(songs(&["a", "b", "c", "d", "e"]), 1);
        let q = &mut app.queue;
        q.sel.start();
        all(q);
        assert_eq!(q.sel.rows, [2, 3, 4].into());
        all(q);
        assert!(q.sel.rows.is_empty() && q.sel.on);
        q.sel.pick(2, false);
        q.sel.pick(4, false);
        q.play_next(songs(&["new"]).remove(0));
        assert_eq!(q.sel.rows, [3, 5].into());
        q.index = Some(3);
        sync(q);
        assert_eq!(q.sel.rows, [5].into());
        let rows = q.sel.rows.iter().copied().collect();
        app.apply(Action::QueueRemoveMany(rows));
        assert_eq!(ids(&app), ["a", "b", "new", "c", "d"]);
        app.apply(Action::Undo);
        assert_eq!(ids(&app), ["a", "b", "new", "c", "d", "e"]);
    }

    #[test]
    fn play_next_moves_the_held_copy_without_adding_a_song() {
        let mut app = App::for_tests();
        app.play_loose(songs(&["a", "b", "c", "b", "d"]), 0);
        app.set_np_open(true);
        app.np_tab = NpTab::UpNext;
        let held = app.queue.entries[3].clone();
        app.mobile.queue.menu_entry = Some((3, held.clone()));
        let action = next(&app, &held.track).unwrap();
        assert!(matches!(action, Action::QueueNext(3)));
        app.apply(action);
        assert_eq!(ids(&app), ["a", "b", "b", "c", "d"]);
        app.np_tab = NpTab::Art;
        assert!(matches!(next(&app, &held.track), Some(Action::PlayNext(_))));
    }

    #[test]
    fn a_held_song_that_starts_or_leaves_cannot_be_queued_again() {
        let mut app = App::for_tests();
        app.play_loose(songs(&["a", "b", "c", "b", "d"]), 0);
        app.set_np_open(true);
        app.np_tab = NpTab::UpNext;
        let first = app.queue.entries[1].clone();
        app.mobile.queue.menu_entry = Some((1, first.clone()));
        app.queue.index = Some(1);
        assert!(next(&app, &first.track).is_none());
        let row = crate::ui::queue::Entry::listed(first.track, "PL1", Some("row-2".into()));
        app.queue.entries[3] = row.clone();
        app.mobile.queue.menu_entry = Some((3, row.clone()));
        app.queue.play_next(songs(&["new"]).remove(0));
        assert!(matches!(next(&app, &row.track), Some(Action::QueueNext(4))));
        assert!(app.queue.remove(4).is_some());
        assert!(next(&app, &row.track).is_none());
    }

    #[test]
    fn changing_channels_ends_the_old_picker_and_draft() {
        let mut app = App::for_tests();
        app.logged_in = true;
        let track = songs(&["a"]).remove(0);
        for part in [Part::Save, Part::Name] {
            menu::open(&mut app, &track, Part::Save);
            assert!(matches!(app.dialog, Some(Dialog::PickPlaylist { .. })));
            app.mobile.menu_part = part;
            app.mobile.list_name = "Old list".into();
            app.mobile.focus_name = true;
            forget_account(&mut app);
            assert!(!app.mobile.menu_open && !app.mobile.focus_name && app.mobile.list_name.is_empty());
            assert!(app.dialog.is_none());
        }
        menu::open(&mut app, &track, Part::Song);
        forget_account(&mut app);
        assert!(app.mobile.menu_open);
    }

    fn run(app: &mut Tested, size: [f32; 2], time: &mut f64) {
        for _ in 0..24 {
            *time += 1.0 / 30.0;
            app.frame(size, *time);
        }
    }

    fn release(app: &mut Tested, size: [f32; 2], time: &mut f64, x: f32, y: f32) {
        let pos = pos2(x, y);
        for pressed in [true, false] {
            *time += 1.0 / 30.0;
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, *time, vec![Event::PointerMoved(pos), button]);
        }
    }

    fn tap(app: &mut Tested, size: [f32; 2], time: &mut f64, x: f32, y: f32) {
        release(app, size, time, x, y);
        run(app, size, time);
    }

    #[test]
    fn footer_edits_finish_on_release_before_an_external_reorder() {
        let size = [360.0, 640.0];
        for (picked, x, expected) in [(1, 260.0, vec!["a", "c"]), (2, 180.0, vec!["a", "c", "b"])] {
            let (mut app, mut time) = (App::for_tests(), 0.0);
            app.play_loose(songs(&["a", "b", "c"]), 0);
            app.set_np_open(true);
            app.np_tab = NpTab::UpNext;
            run(&mut app, size, &mut time);
            app.queue.sel.start();
            app.queue.sel.pick(picked, false);
            run(&mut app, size, &mut time);
            release(&mut app, size, &mut time, x, size[1] - crate::platform::get().insets().bottom - 44.0);
            assert_eq!(ids(&app), expected);
            assert!(!app.actions.iter().any(|a| matches!(a, Action::QueueRemoveMany(_) | Action::QueueNext(_))));
            app.queue.enqueue(songs(&["new"]).remove(0));
            assert!(app.queue.move_track(2, 1));
            app.frame(size, time + 0.05);
            assert!(ids(&app).contains(&"c"));
        }
    }

    #[test]
    fn select_back_clear_and_undo_on_a_short_screen() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        let size = [360.0, 640.0];
        app.play_loose(songs(&["a", "b", "c", "d"]), 1);
        app.set_np_open(true);
        app.np_tab = NpTab::UpNext;
        run(&mut app, size, &mut time);
        let bars = crate::platform::get().insets();
        let y = bars.top + 108.0;
        tap(&mut app, size, &mut time, size[0] - 80.0, y + 56.0);
        assert!(app.queue.sel.on);
        tap(&mut app, size, &mut time, 150.0, y + layout::QUEUE_HEAD + 32.0);
        assert_eq!(app.queue.sel.rows, [2].into());
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx));
        assert!(app.np_tab == NpTab::UpNext && !app.queue.sel.on);
        run(&mut app, size, &mut time);
        tap(&mut app, size, &mut time, size[0] - 80.0, y + 56.0);
        tap(&mut app, size, &mut time, 270.0, size[1] - bars.bottom - 44.0);
        assert_eq!(ids(&app), ["b"]);
        app.apply(Action::Undo);
        assert_eq!(ids(&app), ["a", "b", "c", "d"]);
    }

    #[test]
    fn guest_footer_opens_the_room_without_touching_autoplay() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        let size = [360.0, 640.0];
        let before = app.autoplay;
        app.play_loose(songs(&["a", "b"]), 0);
        app.jam.conn = Some(crate::jam::Jam::test_connection().0);
        app.jam.welcomed = true;
        app.jam.you = "guest".into();
        app.jam.host = "host".into();
        app.set_np_open(true);
        app.np_tab = NpTab::UpNext;
        run(&mut app, size, &mut time);
        tap(&mut app, size, &mut time, 150.0, size[1] - crate::platform::get().insets().bottom - 44.0);
        assert_eq!(app.page, Page::Jam);
        assert_eq!(app.autoplay, before);
        assert!(!app.np_open);
    }

    #[test]
    fn playlist_receives_the_snapshot_even_after_a_skip() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        let size = [480.0, 1067.0];
        app.play_loose(songs(&["a", "b", "a", "c"]), 0);
        app.logged_in = true;
        let list = Card { title: "Night".into(), subtitle: String::new(), thumbs: Vec::new(), target: Target::Playlist("PLnight".into()), round: false, links: Vec::new(), album: None };
        app.library = Some(Library { playlists: vec![list], albums: Vec::new(), podcasts: Vec::new(), artists: Vec::new(), playlists_failed: false, albums_failed: false, artists_failed: false });
        app.set_np_open(true);
        app.np_tab = NpTab::UpNext;
        run(&mut app, size, &mut time);
        save(&mut app);
        assert_eq!(batch_size(&app), 3);
        app.queue.index = Some(1);
        app.queue.enqueue(songs(&["later"]).remove(0));
        run(&mut app, size, &mut time);
        app.asked();
        let foot = size[1] - crate::platform::get().insets().bottom - 14.0;
        tap(&mut app, size, &mut time, 150.0, foot - 31.0);
        assert!(app.asked().iter().any(|r| matches!(r, Req::AddToPlaylist { playlist_id, tracks, .. }
            if playlist_id == "PLnight" && tracks.iter().map(|t| t.id.as_str()).eq(["a", "b", "c"]))));
        app.queue.sel.start();
        app.queue.sel.pick(4, false);
        app.queue.sel.pick(2, false);
        save(&mut app);
        let tracks = take_tracks(&mut app, &Track::default());
        assert!(tracks.iter().map(|t| t.id.as_str()).eq(["a", "later"]));
    }
}
