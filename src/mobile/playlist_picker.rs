//! Pick several playlists in one visit. A check stays local until Done, even across a search.

use std::hash::{DefaultHasher, Hash, Hasher};

use egui::{Align, Context, Id, Rect, pos2, vec2};

use super::super::{App, Dialog, NewCover, dialogs::{Membership, Tick, Ticks}, widgets};
use super::draw::Horizon;
use super::layout::{self, LIST};
use super::look::Role;
use super::motion::Feel;
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::playlist_edit;
use crate::backend::PlaylistSave;
use crate::model::{Card, Target, Track};
use crate::platform::{self, Haptic};
use crate::theme::{self, icon};

#[derive(Default)]
pub(super) struct State {
    epoch: Option<u64>,
    showing: Option<Id>,
    /// Making a new playlist over the picker keeps its query and ticks on Back.
    name: Option<String>,
    review: Option<(Vec<String>, Vec<String>)>,
    found: Option<(u64, Vec<Card>)>,
    saving: Option<Pending>,
    saved_details: Option<Details>,
    failed: bool,
}

#[derive(PartialEq)]
struct Details {
    id: String,
    title: String,
    description: String,
    privacy: Option<String>,
}

struct Pending {
    answer: crossbeam_channel::Receiver<PlaylistSave>,
    details: Option<Details>,
}

pub(super) fn failure(app: &App) -> Option<&'static str> {
    let s = &app.mobile.playlists;
    s.failed.then(|| if s.saved_details.is_some() { tr!("phone-lib-picture-failed") } else { tr!("phone-lib-save-failed") })
}

pub(super) fn save(app: &mut App, pen: &Pen, key: Id, req: crate::backend::Req) {
    let state = &mut app.mobile.playlists;
    if state.saving.is_some() || !app.logged_in || state.epoch != Some(app.backend.api().epoch()) {
        return;
    }
    let details = match &req {
        crate::backend::Req::EditPlaylist { id, title, description, privacy, .. } => Some(Details {
            id: id.clone(), title: title.clone(), description: description.clone(), privacy: privacy.clone(),
        }),
        _ => None,
    };
    let cover_only = details.is_some() && details == state.saved_details;
    let answer = app.backend.save_playlist(req, cover_only);
    state.saving = Some(Pending { answer, details });
    state.failed = false;
    blur(pen.ui.ctx(), key);
    need(pen.ui.ctx(), Need::Next, "saving playlist");
}

/// This request already reached the backend. Back or Close dismisses the sheet.
fn saving(app: &mut App, pen: &mut Pen) -> bool {
    let state = &mut app.mobile.playlists;
    let Some(pending) = state.saving.take() else { return false };
    // A reply from the previous editor mustn't dismiss a new question or a different list.
    let same = match (&pending.details, &app.dialog) {
        (Some(details), Some(Dialog::EditPlaylist { id, .. })) => &details.id == id,
        (None, Some(Dialog::NewPlaylist { .. })) => true,
        (None, Some(Dialog::PickPlaylist { .. })) => state.name.is_some(),
        _ => false,
    };
    if !same {
        state.failed = false;
        state.saved_details = None;
        return false;
    }
    match pending.answer.try_recv() {
        Ok(PlaylistSave::Saved) => {
            super::haptic::play(Haptic::Confirm);
            if state.name.is_some() && matches!(&app.dialog, Some(Dialog::PickPlaylist { ticks, .. }) if ticks.on != ticks.initial) {
                back(app, pen.ui.ctx());
            } else {
                close(app, pen.ui.ctx());
            }
        }
        Err(crossbeam_channel::TryRecvError::Empty) => {
            state.saving = Some(pending);
            let key = Id::unique("m-saving");
            let screen = pen.screen;
            pen.layer = 2;
            pen.touch.zone(key, screen, 2, Kind::Pull { up: false, down: false });
            pen.ui.interact(screen, key, egui::Sense::click());
            pen.ui.painter().rect_filled(screen, 0.0, theme::with_alpha(egui::Color32::BLACK, 0.65));
            let area = Rect::from_center_size(screen.center(), vec2(pen.wide() - 2.0 * M, 88.0));
            pen.raised(area, 24.0, 0.0);
            let text = tr!("ui-close");
            let x = area.right() - 16.0 - pen.pill_width(text);
            pen.write(area.left_center() + vec2(M, 0.0), Align::Min, Role::Row, tr!("ui-loading"), pen.look.ink, x - area.left() - M - 10.0);
            if pen.pill(key.with("close"), x, area.center().y - 24.0, text, false).0 {
                back(app, pen.ui.ctx());
            }
        }
        failed => {
            state.failed = true;
            state.saved_details = if matches!(failed, Ok(PlaylistSave::CoverFailed)) { pending.details } else { None };
            return false;
        }
    }
    true
}

pub(super) enum Outcome { Stay, Done, Cancel }

pub(super) fn active(app: &App) -> bool {
    match &app.dialog {
        // The small song sheet has its own one-tap path. Both use the same membership answer.
        Some(Dialog::PickPlaylist { .. }) => app.mobile.menu.is_none(),
        Some(Dialog::NewPlaylist { .. } | Dialog::EditPlaylist { .. }) => true,
        _ => false,
    }
}

pub(super) fn more(app: &mut App, pen: &mut Pen, id: Id, y: f32) {
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), LIST));
    if !pen.sees(rect) {
        return;
    }
    let tap = pen.tap(id, rect);
    pen.lit(rect, tap.press);
    let mid = rect.center().y;
    let x = pen.left + M;
    widgets::icon_at(pen.ui, pos2(x + 23.0, mid), icon::SEARCH, 21.0, pen.look.ink);
    pen.write(pos2(x + 60.0, mid), Align::Min, Role::Row, tr!("phone-lib-picker-more"), pen.look.ink, pen.wide() - 2.0 * M - 84.0);
    widgets::icon_at(pen.ui, pos2(pen.right - M - 10.0, mid), icon::CHEVRON_RIGHT, 18.0, pen.look.ink3);
    if tap.tapped && app.mobile.menu_open && matches!(app.dialog, Some(Dialog::PickPlaylist { .. })) {
        app.mobile.menu = None;
        app.mobile.menu_open = false;
        pen.touch.kick(Id::unique("m-menu"), 0.0);
        need(pen.ui.ctx(), Need::Next, "playlists");
    }
}

fn blur(ctx: &Context, key: Id) {
    ctx.memory_mut(|m| {
        for field in ["title", "about", "query"] {
            m.surrender_focus(key.with(field));
        }
    });
}

fn close(app: &mut App, ctx: &Context) {
    if let Some(key) = app.mobile.playlists.showing {
        blur(ctx, key);
    }
    if let Some(Dialog::EditPlaylist { cover: Some(NewCover::Picked(uri, _)), .. }) = &app.dialog {
        ctx.forget_image(uri);
    }
    app.mobile.playlists = State::default();
    app.dialog = None;
    need(ctx, Need::Next, "playlist close");
}

pub(super) fn back(app: &mut App, ctx: &Context) -> bool {
    if !active(app) {
        return false;
    }
    let state = &mut app.mobile.playlists;
    if state.name.take().is_some() || state.review.take().is_some() {
        state.saving = None;
        state.failed = false;
        state.saved_details = None;
        if let Some(key) = state.showing.take() {
            blur(ctx, key);
        }
        need(ctx, Need::Next, "playlist back");
    } else {
        close(app, ctx);
    }
    true
}

pub(super) fn show(app: &mut App, pen: &mut Pen) {
    if !active(app) {
        if let Some(key) = app.mobile.playlists.showing {
            blur(pen.ui.ctx(), key);
            app.mobile.playlists = State::default();
        }
        return;
    }
    let epoch = app.backend.api().epoch();
    if !app.logged_in || app.mobile.playlists.epoch.is_some_and(|was| was != epoch) {
        close(app, pen.ui.ctx());
        return;
    }
    if saving(app, pen) {
        return;
    }
    let mut dialog = app.dialog.take().unwrap();
    let state = &mut app.mobile.playlists;
    let first = state.epoch.replace(epoch).is_none();
    let key = Id::unique(("m-playlist-sheet", std::mem::discriminant(&dialog), state.name.is_some(), state.review.is_some()));
    let opening = state.showing != Some(key);
    if opening {
        if let Some(previous) = state.showing.replace(key) {
            blur(pen.ui.ctx(), previous);
        }
        pen.touch.kick(key.with("rise"), 0.0);
        pen.touch.nudge(key.with("list"), -f32::MAX, 0.0);
    }
    let result = match &mut dialog {
        Dialog::PickPlaylist { tracks, query, ticks } => {
            if first && app.library.is_none() {
                app.request_library();
            }
            if let Some(mut name) = app.mobile.playlists.name.take() {
                let result = playlist_edit::create(pen, app, key, &mut name, tracks, opening);
                app.mobile.playlists.name = Some(name);
                result
            } else if app.mobile.playlists.review.is_some() {
                review(app, pen, key, tracks, ticks)
            } else {
                picker(app, pen, key, tracks, query, ticks)
            }
        }
        Dialog::NewPlaylist { title, tracks } => playlist_edit::create(pen, app, key, title, tracks, opening),
        Dialog::EditPlaylist { id, .. } if !owned(app, id) => Outcome::Cancel,
        Dialog::EditPlaylist { .. } => playlist_edit::edit(app, pen, key, &mut dialog),
        _ => unreachable!(),
    };
    app.dialog = Some(dialog);
    match result {
        Outcome::Stay => {}
        Outcome::Done => {
            super::haptic::play(Haptic::Confirm);
            close(app, pen.ui.ctx());
        }
        Outcome::Cancel => { back(app, pen.ui.ctx()); }
    }
}

fn owned(app: &App, id: &str) -> bool {
    app.page_list() == Some(id) && app.lists.get(id).is_some_and(|o| o.c.owned && !o.c.is_album) && !matches!(id, "LM" | "SE")
}

pub(super) struct Sheet {
    pub view: Rect,
    pub cancel: bool,
    pub submit: bool,
}

/// Keep both actions in reach when the keyboard appears. Only the middle can scroll.
pub(super) fn panel(pen: &mut Pen, key: Id, title: &str, subtitle: &str, len: f32, action: &str, enabled: bool) -> Sheet {
    let ctx = pen.ui.ctx().clone();
    let space = layout::sheet(super::dock::room(pen), platform::get().insets().keyboard);
    let room = space.most - space.foot;
    let head = if room < 228.0 { 14.0 } else if room < 310.0 { 54.0 } else if subtitle.is_empty() { 70.0 } else { 88.0 };
    let bottom = pen.screen.bottom() - space.foot;
    let high = (head + len + 66.0).min((space.most - space.foot).max(0.0));
    let k = pen.touch.glide(&ctx, key.with("rise"), 1.0, Feel::LINE).clamp(0.0, 1.0);
    let y = bottom - high + (1.0 - k) * 32.0;
    pen.layer = 2;
    let screen = pen.screen;
    pen.touch.zone(key, screen, 2, Kind::Pull { up: false, down: false });
    let outside = pen.tap(key.with("outside"), screen).tapped;
    let sheet = Rect::from_min_max(pos2(pen.left, y), screen.max);
    pen.ui.interact(sheet, key.with("surface"), egui::Sense::click());
    let look = pen.look.clone();
    pen.ui.painter().rect_filled(screen, 0.0, theme::with_alpha(egui::Color32::BLACK, 0.65 * k));
    Horizon { y, sag: layout::SAG, track: None, glow: None, lift: 130.0, line: 1.4, sun: 0.0, ground: look.ground }.paint(pen.ui.painter(), screen);
    let x = pen.left + M;
    let w = pen.wide() - 2.0 * M;
    if head > 14.0 {
        pen.write(pos2(x, y + if head < 70.0 { 30.0 } else { 39.0 }), Align::Min, Role::Heading, title, look.ink, w);
    }
    if head > 70.0 {
        pen.write(pos2(x, y + 65.0), Align::Min, Role::Body, subtitle, look.ink2, w);
    }
    let foot = bottom - 48.0;
    let cancel = Rect::from_min_size(pos2(x, foot), vec2(w * 0.38, 48.0));
    let ok = Rect::from_min_max(pos2(cancel.right() + 8.0, foot), pos2(pen.right - M, bottom));
    let tap = pen.tap(key.with("cancel"), cancel);
    pen.lit(cancel, tap.press);
    pen.write(cancel.center(), Align::Center, Role::Row, tr!("ui-cancel"), look.ink2, cancel.width() - 8.0);
    let yes = if enabled { pen.tap(key.with("apply"), ok) } else { Default::default() };
    pen.ui.painter().rect_filled(ok.shrink(1.5 * yes.press), 24.0, if enabled { look.ink } else { look.raised_hi });
    pen.write(ok.center(), Align::Center, Role::Row, action, if enabled { look.canvas } else { look.ink3 }, ok.width() - 20.0);
    let view = Rect::from_min_max(pos2(pen.left, (y + head).min(foot - 10.0)), pos2(pen.right, foot - 10.0));
    Sheet { view, cancel: outside || tap.tapped, submit: yes.tapped }
}

pub(super) fn scroll(pen: &mut Pen, key: Id, view: Rect, len: f32, draw: impl FnOnce(&mut Pen, f32)) {
    let clip = pen.ui.clip_rect();
    let screen = pen.screen;
    let at = pen.touch.roll(pen.ui.ctx(), key.with("list"), view, 2, false, Some(len), 0.0);
    pen.ui.set_clip_rect(clip.intersect(view));
    pen.screen = screen.intersect(view);
    draw(pen, view.top() - at);
    pen.screen = screen;
    pen.ui.set_clip_rect(clip);
}

/// Reuse the shared filter and pinned order. A long list of cards and artwork needn't
/// be cloned on every frame of a swipe.
fn found<'a>(app: &'a mut App, query: &str) -> &'a [Card] {
    let mut hash = DefaultHasher::new();
    query.hash(&mut hash);
    app.find.revision().hash(&mut hash);
    app.backend.api().epoch().hash(&mut hash);
    app.pinned.hash(&mut hash);
    app.library.as_ref().map(|l| (l.playlists.as_ptr(), l.playlists.len())).hash(&mut hash);
    let stamp = hash.finish();
    if app.mobile.playlists.found.as_ref().is_none_or(|(was, _)| *was != stamp) {
        let lists = app.playlists_to_add_to(query);
        app.mobile.playlists.found = Some((stamp, lists));
    }
    &app.mobile.playlists.found.as_ref().unwrap().1
}

fn picker(app: &mut App, pen: &mut Pen, key: Id, tracks: &[Track], query: &mut String, ticks: &mut Ticks) -> Outcome {
    if tracks.is_empty() {
        return Outcome::Cancel;
    }
    let subtitle = match tracks {
        [t] => t.title.clone(),
        _ => tr!("ui-selected-count", count = tracks.len()),
    };
    let n = app.library.as_ref().map_or(5, |l| l.playlists.len().clamp(3, 10));
    let sheet = panel(pen, key, tr!("ui-add-playlist"), &subtitle, 62.0 + (1 + n) as f32 * LIST, tr!("ui-done"), true);
    if sheet.cancel {
        return Outcome::Cancel;
    }
    let id = key.with("query");
    let rect = sheet.view.shrink2(vec2(M, 0.0)).with_max_y(sheet.view.top() + 48.0);
    let clear = !query.is_empty();
    let field = if clear { rect.with_max_x(rect.right() - 48.0) } else { rect };
    let changed = playlist_edit::input(pen, id, field, query, tr!("phone-lib-picker-search"), false).changed();
    let reset = clear && pen.icon(id.with("clear"), rect.right_center() - vec2(24.0, 0.0), Icon::Glyph(icon::X), 17.0, pen.look.ink2);
    if reset {
        query.clear();
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    if changed || reset {
        pen.touch.nudge(key.with("list"), -f32::MAX, 0.0);
    }
    let down = pen.ui.input(|i| i.pointer.any_down());
    if ticks.known == Membership::Asking {
        ticks.held = down;
    }
    let missing = app.library.is_none();
    let failed = app.library.as_ref().is_some_and(|l| l.playlists_failed) || (missing && app.load_failed);
    let cards = found(app, query);
    let view = sheet.view.with_min_y(rect.bottom() + 10.0);
    let mut create = false;
    let mut retry = false;
    let len = (1 + cards.len().max(1) + usize::from(failed)) as f32 * LIST;
    scroll(pen, key, view, len, |pen, mut y| {
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), LIST));
        let tap = pen.tap(key.with("new"), rect);
        create = tap.tapped;
        pen.lit(rect, tap.press);
        let x = pen.left + M;
        let art = Rect::from_center_size(pos2(x + 23.0, rect.center().y), vec2(46.0, 46.0));
        pen.raised(art, 14.0, 0.6);
        widgets::icon_at(pen.ui, art.center(), icon::LIST_PLUS, 21.0, pen.look.ink);
        let empty = cards.is_empty() && query.is_empty() && !missing && !failed;
        let title = if empty { tr!("phone-lib-picker-empty") } else { tr!("ui-new-playlist") };
        pen.write(pos2(x + 60.0, art.center().y), Align::Min, Role::Row, title, pen.look.ink, pen.wide() - 2.0 * M - 60.0);
        y += LIST;
        if failed || missing {
            let title = if failed { tr!("nav-playlists-failed") } else { tr!("ui-loading") };
            retry = pen.heading(y + 14.0, key.with("retry"), title, None, Some(tr!("ui-try-again"))).1;
            y += LIST;
        } else if cards.is_empty() && !query.trim().is_empty() {
            pen.write(pos2(x, y + 22.0), Align::Min, Role::Artist, tr!("nav-no-results"), pen.look.ink3, pen.wide() - 2.0 * M);
        }
        let first = ((view.top() - y) / LIST).floor() as usize;
        for (i, card) in cards.iter().enumerate().skip(first) {
            let top = y + i as f32 * LIST;
            if top > view.bottom() {
                break;
            }
            if let Target::Playlist(id) = &card.target {
                let rect = Rect::from_min_size(pos2(pen.left, top), vec2(pen.wide(), LIST));
                if list(pen, rect, key.with(id), card, ticks.tick(id)) {
                    ticks.toggle(id);
                }
            }
        }
    });
    ticks.held &= down;
    if retry {
        app.request_library();
    }
    if create {
        app.mobile.playlists.name = Some(String::new());
        need(pen.ui.ctx(), Need::Next, "new playlist");
    }
    if sheet.submit {
        let (added, removed) = ticks.diff();
        // A single untick gets Undo. Combined changes send removals immediately.
        if !removed.is_empty() && (!added.is_empty() || removed.len() > 1) {
            app.mobile.playlists.review = Some((added, removed));
            need(pen.ui.ctx(), Need::Next, "playlist review");
        } else {
            app.commit_playlist_picks(tracks, added, removed);
            return Outcome::Done;
        }
    }
    Outcome::Stay
}

fn list(pen: &mut Pen, rect: Rect, key: Id, card: &Card, tick: Tick) -> bool {
    let tap = pen.tap(key, rect);
    pen.lit(rect, tap.press);
    let mid = rect.center().y;
    let pic = Rect::from_center_size(pos2(rect.left() + M + 23.0, mid), vec2(46.0, 46.0));
    pen.cover(pic, &card.thumbs, 14.0);
    let at = pos2(pen.right - M - 12.0, mid);
    let x = pic.right() + 14.0;
    let w = at.x - x - 24.0;
    let has_line = !card.subtitle.is_empty();
    pen.write(pos2(x, if has_line { mid - 11.0 } else { mid }), Align::Min, Role::Row, &card.title, pen.look.ink, w);
    if has_line {
        pen.write(pos2(x, mid + 12.0), Align::Min, Role::Body, &card.subtitle, pen.look.ink3, w);
    }
    if tick == Tick::On {
        pen.ui.painter().circle_filled(at, 12.0, pen.look.ink);
        widgets::icon_at(pen.ui, at, icon::CHECK, 16.0, pen.look.canvas);
    } else {
        pen.ui.painter().circle_stroke(at, 11.0, egui::Stroke::new(1.4, pen.look.ink3));
        if tick == Tick::Unknown {
            pen.ui.painter().circle_filled(at, 2.0, pen.look.ink3);
        }
    }
    tap.tapped
}

fn review(app: &mut App, pen: &mut Pen, key: Id, tracks: &[Track], ticks: &Ticks) -> Outcome {
    let changes = ticks.diff();
    if app.mobile.playlists.review.as_ref() != Some(&changes) {
        return Outcome::Cancel;
    }
    let (added, removed) = changes;
    let names = removed.iter().map(|list| {
        app.library.as_ref().and_then(|l| l.playlists.iter().find(|c| matches!(&c.target, Target::Playlist(id) if id == list)))
            .map_or(list.as_str(), |c| c.title.as_str())
    }).collect::<Vec<_>>().join("\n");
    let body = format!("{}\n\n{}", tr!("phone-lib-picker-confirm"), names);
    match super::sheets::confirm(pen, key, tr!("ui-remove-playlist"), &body, tr!("ui-remove"), true) {
        Some(true) => {
            app.commit_playlist_picks(tracks, added, removed);
            Outcome::Done
        }
        Some(false) => Outcome::Cancel,
        None => Outcome::Stay,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{Collection, CoverChange, Library, Req};
    use crate::ui::{Action, Page, testing::Tested};
    use crate::ytm::Duplicates;
    use egui::{Event, FullOutput, PointerButton, Pos2, Shape};

    const SMALL: [f32; 2] = [360.0, 640.0];
    const TALL: [f32; 2] = [480.0, 1067.0];

    fn label(frame: &FullOutput, text: &str) -> Option<Pos2> {
        frame.shapes.iter().rev().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
    }

    fn press(app: &mut Tested, size: [f32; 2], text: &str, at: f64) {
        for i in 0..15 {
            app.frame(size, at + i as f64 / 30.0);
        }
        let pos = label(&app.frame(size, at + 0.5), text).unwrap_or_else(|| panic!("missing {text}"));
        for (now, pressed) in [(at + 0.55, true), (at + 0.6, false)] {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![Event::PointerMoved(pos), button]);
        }
    }

    fn tap(app: &mut Tested, size: [f32; 2], text: &str, at: f64) {
        press(app, size, text, at);
        app.frame(size, at + 0.7);
    }

    fn receipt(app: &mut App) -> crossbeam_channel::Sender<PlaylistSave> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        app.mobile.playlists.saving.as_mut().expect("submitted").answer = rx;
        tx
    }

    fn signed_in() -> Tested {
        let mut app = App::for_tests();
        app.logged_in = true;
        let card = |id: &str, title: &str| Card {
            title: title.into(), subtitle: String::new(), thumbs: vec![], target: Target::Playlist(id.into()), round: false, links: vec![], album: None,
        };
        app.library = Some(Library {
            playlists: vec![card("LM", "Likes"), card("PLnight", "Night"), card("PLday", "Morning")], albums: vec![], podcasts: vec![], artists: vec![],
            playlists_failed: false, albums_failed: false, artists_failed: false,
        });
        app
    }

    fn song(id: &str) -> Track {
        Track { id: id.into(), title: id.into(), ..Default::default() }
    }

    #[test]
    fn a_private_playlist_can_start_empty_but_needs_a_name() {
        let mut app = signed_in();
        app.apply(Action::NewPlaylist(vec![]));
        tap(&mut app, SMALL, tr!("ui-create"), 0.1);
        assert!(active(&app));
        assert!(!app.asked().iter().any(|r| matches!(r, Req::CreatePlaylist { .. })));
        tap(&mut app, SMALL, tr!("dialog-my-playlist"), 1.0);
        app.frame_with(SMALL, 1.8, vec![Event::Text("  For the road  ".into())]);
        press(&mut app, SMALL, tr!("ui-create"), 2.0);
        let reply = receipt(&mut app);
        app.frame(SMALL, 2.7);
        assert!(active(&app));
        assert!(app.asked().iter().any(|r| matches!(r, Req::CreatePlaylist { title, video_ids } if title == "For the road" && video_ids.is_empty())));
        reply.send(PlaylistSave::Failed).unwrap();
        app.frame(SMALL, 2.8);
        assert!(matches!(&app.dialog, Some(Dialog::NewPlaylist {title, ..}) if title.trim() == "For the road"));
        assert!(failure(&app).is_some());
        press(&mut app, SMALL, tr!("ui-create"), 3.0);
        receipt(&mut app).send(PlaylistSave::Saved).unwrap();
        app.frame(SMALL, 3.7);
        assert!(!active(&app));
    }

    #[test]
    fn playlist_cache_reuses_one_scan_then_rebuilds_on_title_and_pin_changes() {
        let mut app = signed_in();
        let library = app.library.as_mut().unwrap();
        library.playlists.extend((0..4000).map(|i| Card {
            title: i.to_string(), subtitle: String::new(), thumbs: vec![], target: Target::Playlist(format!("PL{i}")), round: false, links: vec![], album: None,
        }));
        let address = found(&mut app, "").as_ptr();
        for _ in 0..100 {
            assert_eq!(found(&mut app, "").as_ptr(), address);
        }
        app.library.as_mut().unwrap().playlists[1].title = "Renamed".into();
        app.find.invalidate();
        assert!(found(&mut app, "").iter().any(|card| card.title == "Renamed"));
        app.pinned.push("PLday".into());
        assert_eq!(found(&mut app, "")[0].title, "Morning");
    }

    #[test]
    fn filtered_ticks_are_kept_and_done_commits_both_lists_once() {
        let mut app = signed_in();
        let songs = vec![song("A"), song("B")];
        app.apply(Action::AddToPlaylist(songs.clone()));
        assert_eq!(found(&mut app, "").len(), 2);
        tap(&mut app, SMALL, "Night", 0.1);
        tap(&mut app, SMALL, tr!("phone-lib-picker-search"), 1.0);
        app.frame_with(SMALL, 1.8, vec![Event::Text("mor".into())]);
        let out = app.frame(SMALL, 1.9);
        assert!(label(&out, "Night").is_none());
        tap(&mut app, SMALL, "Morning", 2.0);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::AddToPlaylist { .. })));
        tap(&mut app, SMALL, tr!("ui-done"), 3.0);
        let added: Vec<_> = app.asked().into_iter().filter_map(|r| match r {
            Req::AddToPlaylist { playlist_id, tracks, duplicates: Duplicates::Ask, done: true } if tracks == songs => Some(playlist_id),
            _ => None,
        }).collect();
        assert_eq!(added, ["PLday", "PLnight"]);
        assert!(app.dialog.is_none());
    }

    #[test]
    fn a_mixed_removal_asks_first_and_back_discards_the_picks() {
        let mut app = signed_in();
        let ctx = app.ctx.clone();
        app.apply(Action::AddToPlaylist(vec![song("A")]));
        assert!(app.asked().iter().any(|r| matches!(r, Req::PlaylistsWith(id) if id == "A")));
        let Some(Dialog::PickPlaylist { ticks, .. }) = &mut app.dialog else { panic!() };
        ticks.answered(Some(["PLday".to_owned()].into_iter().collect()));
        tap(&mut app, TALL, "Night", 0.1);
        tap(&mut app, TALL, "Morning", 1.0);
        tap(&mut app, TALL, tr!("ui-done"), 2.0);
        assert!(app.mobile.playlists.review.is_some());
        assert!(back(&mut app, &ctx) && active(&app));
        assert!(back(&mut app, &ctx) && !active(&app));
        assert!(!app.asked().iter().any(|r| matches!(r, Req::AddToPlaylist { .. } | Req::RemoveFromPlaylist { .. })));
    }

    #[test]
    fn editing_save_and_delete_are_separate_and_delete_can_be_undone() {
        let mut app = signed_in();
        app.go(Page::Playlist("PLnight".into()));
        let load = app.asked().iter().find_map(|r| match r { Req::Playlist { load, .. } => Some(*load), _ => None }).unwrap();
        let c = Collection {
            id: "PLnight".into(), title: "Night".into(), subtitle: String::new(), tracks: vec![], count: Some(0), thumbs: vec![], artists: vec![], set_ids: vec![],
            is_album: false, save_id: None, description: None, album_credit_videos: vec![], owned: true, sorts: vec![], suggestions_token: None, mix: None,
        };
        app.collection_in(load, c, false);
        app.apply(Action::EditPlaylist);
        let Some(Dialog::EditPlaylist { title, description, cover, .. }) = &mut app.dialog else { panic!() };
        *title = "  Midnight  ".into();
        *description = "Late shifts".into();
        *cover = Some(NewCover::Removed);
        tap(&mut app, TALL, tr!("dialog-unlisted"), 0.1);
        press(&mut app, TALL, tr!("settings-save"), 1.0);
        let reply = receipt(&mut app);
        app.frame(TALL, 1.7);
        assert!(app.asked().iter().any(|r| matches!(r, Req::EditPlaylist { id, title, description, privacy: Some(privacy), cover: Some(CoverChange::Remove) }
            if id == "PLnight" && title == "Midnight" && description == "Late shifts" && privacy == "UNLISTED")));
        reply.send(PlaylistSave::Failed).unwrap();
        app.frame(TALL, 1.8);
        assert!(active(&app) && app.mobile.playlists.saved_details.is_none());
        assert!(matches!(&app.dialog, Some(Dialog::EditPlaylist { description, cover: Some(NewCover::Removed), .. }) if description == "Late shifts"));
        press(&mut app, TALL, tr!("settings-save"), 2.0);
        receipt(&mut app).send(PlaylistSave::CoverFailed).unwrap();
        app.frame(TALL, 2.7);
        assert_eq!(failure(&app), Some(tr!("phone-lib-picture-failed")));
        assert!(matches!(&app.dialog, Some(Dialog::EditPlaylist { title, privacy: Some(p), cover: Some(NewCover::Removed), .. }) if title.trim() == "Midnight" && p == "UNLISTED"));
        press(&mut app, TALL, tr!("settings-save"), 3.0);
        let state = &app.mobile.playlists;
        assert!(state.saved_details.is_some() && state.saving.as_ref().unwrap().details == state.saved_details);
        receipt(&mut app).send(PlaylistSave::Saved).unwrap();
        app.frame(TALL, 3.7);
        assert!(!active(&app));
        app.apply(Action::DeletePlaylist);
        tap(&mut app, SMALL, tr!("ui-cancel"), 4.0);
        assert!(app.undo.is_none() && !active(&app));
        app.apply(Action::DeletePlaylist);
        tap(&mut app, SMALL, tr!("ui-delete"), 5.0);
        assert!(app.undo.is_some());
        app.undo();
        assert!(!app.asked().iter().any(|r| matches!(r, Req::DeletePlaylist(_))));
    }

    #[test]
    fn a_sign_out_cancels_the_draft() {
        let mut app = signed_in();
        app.apply(Action::NewPlaylist(vec![song("Draft")]));
        app.frame(TALL, 0.2);
        app.logged_in = false;
        app.frame(TALL, 0.4);
        assert!(app.dialog.is_none() && app.mobile.playlists.epoch.is_none());
        assert!(!app.asked().iter().any(|r| matches!(r, Req::CreatePlaylist { .. })));
    }
}
