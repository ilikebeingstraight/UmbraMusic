//! Personal audio on YouTube Music. Both the picker and its answer belong to the
//! account and page that asked. Only the review's explicit action can send files.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use crossbeam_channel::{Receiver, Sender, TryRecvError};
use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, Dialog, LibTab, Page, account::UPLOAD_EXTS, picking, widgets};
use super::look::{self, Role};
use super::owner::Kind;
use super::parts::{Icon, M, Pen};
use super::{nav, pace};
use crate::backend::Req;
use crate::model::Track;
use crate::platform::{self, Haptic};
use crate::theme::icon;

#[derive(Default)]
pub(in super::super) struct State {
    picker: Option<(u64, Receiver<Vec<PathBuf>>)>,
    review: Option<Review>,
    deleting: Option<(u64, String)>,
    /// The account and number of the songs being sent, until all of them are, or it's stopped.
    sending: Option<(u64, usize)>,
}

impl State {
    pub(in super::super) fn sent(&mut self) {
        self.sending = None;
    }

    pub(in super::super) fn settled(&mut self) {
        self.deleting = None;
    }

    pub(in super::super) fn refreshed(&mut self, tracks: &[Track]) {
        if self.deleting.as_ref().is_some_and(|(_, id)| !tracks.iter().any(|t| &t.id == id)) {
            self.settled();
        }
    }
}

struct Review {
    epoch: u64,
    page: Page,
    since: Option<f64>,
    choice: Choice,
}

enum Choice {
    Upload { files: Vec<PathBuf>, skipped: usize },
    Delete { id: String, entity: String, title: String, artist: String },
}

fn ready(app: &App) -> bool {
    app.logged_in && !app.offline && app.switching_to.is_none() && !app.signing_in.load(Ordering::Relaxed)
}

fn name(pen: &Pen, key: Id, label: &str) {
    if let Some(response) = pen.ui.ctx().read_response(key) {
        let _ = widgets::named(response, label);
    }
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    collect(app);
    let key = Id::unique("m-uploads");
    let rtl = crate::i18n::rtl();
    let (align, dx, start) = if rtl { (Align::Max, -1.0, pen.right) } else { (Align::Min, 1.0, pen.left) };
    if app.switching_to.is_some() {
        return pen.waiting(y, 5);
    }
    if app.offline || app.load_failed {
        if app.uploads.is_none() {
            return nav::placeholder(app, pen, y);
        }
        let title = if app.offline { tr!("nav-offline") } else { tr!("nav-load-failed") };
        let why = if app.offline { super::super::offline_text(false) } else { "" };
        let (end, tapped) = pen.card(y, key, title, why, tr!("ui-try-again"));
        name(pen, key.with("card"), tr!("ui-try-again"));
        if tapped {
            app.refresh();
        }
        y = end;
    } else if let Some((_, count)) = app.mobile.uploads.sending.filter(|(epoch, _)| *epoch == app.backend.api().epoch()) {
        let (end, stop) = pen.card(y, key.with("sending"), &tr!("status-uploading", count = count), "", tr!("ui-cancel"));
        if stop {
            app.backend.stop_uploads();
        }
        y = end + 10.0;
    } else if platform::get().can_pick_files() {
        let busy = app.mobile.uploads.picker.is_some() || !ready(app);
        let label = if busy { tr!("ui-loading") } else { tr!("nav-upload-music") };
        let width = pen.wide() - 2.0 * M - 76.0;
        let formats = widgets::galley_wrapped(pen.ui, tr!("phone-lib-uploads-formats"), look::typed(Role::Body, pen.look.text).font, pen.look.ink3, width, 3);
        let band = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 60.0 + formats.size().y));
        if pen.sees(band) {
            let tap = if busy { Default::default() } else { pen.tap(key.with("choose"), band) };
            if !busy {
                name(pen, key.with("choose"), label);
            }
            pen.raised(band.shrink(1.5 * tap.press), 24.0, tap.press);
            let mid = band.center().y;
            pen.draw_icon(pos2(start + (M + 32.0) * dx, mid), Icon::Glyph(icon::UPLOAD), 22.0, pen.look.ink);
            let x = start + (M + 60.0) * dx;
            pen.write(pos2(x, y + 28.0), align, Role::Row, label, pen.look.ink, width);
            pen.ui.painter().galley(pos2(if rtl { x - formats.size().x } else { x }, y + 43.0), formats, pen.look.ink3);
            if tap.tapped {
                choose(app, pen.ui.ctx());
            }
        }
        y = band.bottom() + 10.0;
    }
    if app.uploads.as_ref().is_some_and(Vec::is_empty) {
        let why = if platform::get().can_pick_files() { tr!("phone-lib-uploads-empty") } else { "" };
        let (end, tapped) = pen.nothing_end(y, key, tr!("nav-no-uploads"), why, Some(tr!("nav-refresh")));
        if tapped {
            app.refresh();
        }
        name(pen, key.with("button"), tr!("nav-refresh"));
        return end;
    }
    super::catalog::songs(app, pen, y, key, LibTab::Uploads, false)
}

/// Each picker has its own reply channel. Cancel, Back and a change of account
/// discard it, even if Android returns the files much later.
fn choose(app: &mut App, ctx: &egui::Context) {
    launch_picker(app, |send| {
        let ctx = ctx.clone();
        std::thread::Builder::new().name("upload-picker".into()).spawn(move || {
            let files = picking(|| crate::filepick::FileDialog::new().set_title(tr!("nav-upload-music")).add_filter("Audio", UPLOAD_EXTS).pick_files());
            if send.send(files.unwrap_or_default()).is_ok() && crate::platform::get().on_screen() {
                ctx.request_repaint();
            }
        }).map(|_| ())
    });
}

fn launch_picker(app: &mut App, launch: impl FnOnce(Sender<Vec<PathBuf>>) -> std::io::Result<()>) {
    if asking(app) || !ready(app) {
        return;
    }
    let epoch = app.backend.api().epoch();
    let (send, receive) = crossbeam_channel::bounded(1);
    match launch(send) {
        Ok(()) => app.mobile.uploads.picker = Some((epoch, receive)),
        Err(e) => {
            log::warn!("upload picker could not start: {e}");
            app.toast(tr!("phone-lib-uploads-picker-failed"));
        }
    }
}

fn collect(app: &mut App) {
    let Some((epoch, receive)) = &app.mobile.uploads.picker else { return };
    if !ready(app) || *epoch != app.backend.api().epoch() || app.page != Page::Library(LibTab::Uploads) || app.settings_open || app.np_open {
        app.mobile.uploads.picker = None;
        return;
    }
    let files = match receive.try_recv() {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => {
            app.mobile.uploads.picker = None;
            app.toast(tr!("phone-lib-uploads-picker-failed"));
            return;
        }
        Ok(files) => files,
    };
    let from = *epoch;
    app.mobile.uploads.picker = None;
    review_files(app, files, from);
}

/// Files shared with Umbra go through the same review as a document selection.
pub(crate) fn picked(app: &mut App, files: Vec<PathBuf>) {
    let epoch = app.backend.api().epoch();
    review_files(app, files, epoch);
}

fn review_files(app: &mut App, mut files: Vec<PathBuf>, epoch: u64) {
    if files.is_empty() {
        return;
    }
    if !ready(app) || epoch != app.backend.api().epoch() {
        app.toast(if app.offline { tr!("nav-offline") } else { tr!("status-sign-in-upload") });
        return;
    }
    if asking(app) {
        app.toast(tr!("phone-lib-uploads-busy"));
        return;
    }
    let count = files.len();
    files.retain(|f| f.extension().and_then(|e| e.to_str()).is_some_and(|e| UPLOAD_EXTS.iter().any(|ext| e.eq_ignore_ascii_case(ext))));
    if files.is_empty() {
        app.toast(tr!("status-upload-formats"));
        return;
    }
    let choice = Choice::Upload { skipped: count - files.len(), files };
    app.mobile.uploads.review = Some(Review { epoch, page: app.page.clone(), since: None, choice });
}

/// The service's entity cache is shared across sign-ins. Only the current
/// account's actual list can authorize deleting an upload.
pub(super) fn can_delete(app: &App, t: &Track) -> bool {
    ready(app) && app.mobile.uploads.deleting.is_none() && crate::ytm::upload_entity(&t.id).is_some_and(|e| !e.is_empty())
        && app.uploads.as_ref().is_some_and(|songs| songs.iter().any(|s| s.id == t.id && s.title == t.title))
}

pub(super) fn review_delete(app: &mut App, resolve: fn(&str) -> Option<String>) {
    let Some(Dialog::ConfirmDeleteUpload { entity, title }) = app.dialog.take() else { return };
    if !ready(app) || asking(app) || entity.is_empty() || app.mobile.uploads.deleting.is_some() {
        return;
    }
    let epoch = app.backend.api().epoch();
    let Some(t) = app.uploads.iter().flatten().find(|t| t.title == title && resolve(&t.id).as_ref() == Some(&entity)) else {
        app.toast(tr!("phone-lib-uploads-changed"));
        return;
    };
    let choice = Choice::Delete { id: t.id.clone(), entity, title, artist: t.artist_line() };
    app.mobile.uploads.review = Some(Review { epoch, page: app.page.clone(), since: None, choice });
}

pub(super) fn asking(app: &App) -> bool {
    app.mobile.uploads.review.is_some() || app.mobile.uploads.picker.is_some() || matches!(app.dialog, Some(Dialog::ConfirmDeleteUpload { .. }))
}

pub(super) fn back(app: &mut App) -> bool {
    if matches!(app.dialog, Some(Dialog::ConfirmDeleteUpload { .. })) {
        app.dialog = None;
        return true;
    }
    if app.mobile.menu_open || app.dialog.is_some() {
        return false;
    }
    app.mobile.uploads.review.take().is_some() || app.mobile.uploads.picker.take().is_some()
}

fn current(app: &App, review: &Review) -> bool {
    ready(app) && review.page == app.page && review.epoch == app.backend.api().epoch()
}

fn answer(app: &mut App, yes: bool, resolve: fn(&str) -> Option<String>) {
    let Some(review) = app.mobile.uploads.review.take() else { return };
    if !yes || !current(app, &review) {
        return;
    }
    match review.choice {
        Choice::Upload { files, .. } => {
            super::haptic::play(Haptic::Confirm);
            app.mobile.uploads.sending = Some((review.epoch, files.len()));
            app.upload_files(files);
        }
        Choice::Delete { id, entity, title, .. } => {
            if app.mobile.uploads.deleting.is_none() && app.uploads.iter().flatten().any(|t| t.id == id && t.title == title)
                && resolve(&id).as_ref() == Some(&entity) && review.epoch == app.backend.api().epoch()
            {
                app.mobile.uploads.deleting = Some((review.epoch, id));
                super::haptic::play(Haptic::Reject);
                app.backend.request(Req::DeleteUpload { entity, title });
            } else {
                app.toast(tr!("phone-lib-uploads-changed"));
            }
        }
    }
}

pub(super) fn question(app: &mut App, pen: &mut Pen) -> bool {
    if app.mobile.uploads.deleting.as_ref().is_some_and(|(epoch, _)| !app.logged_in || *epoch != app.backend.api().epoch()) {
        app.mobile.uploads.settled();
    }
    if app.mobile.uploads.picker.is_some() && (app.page != Page::Library(LibTab::Uploads) || app.np_open || app.settings_open) {
        app.mobile.uploads.picker = None;
    }
    if matches!(app.dialog, Some(Dialog::ConfirmDeleteUpload { .. })) {
        review_delete(app, crate::ytm::upload_entity);
    }
    let Some(review) = &app.mobile.uploads.review else { return false };
    if !current(app, review) {
        app.mobile.uploads.review = None;
        return false;
    }
    if app.dialog.is_some() || app.mobile.menu_open {
        return false;
    }
    if let Some(id) = pen.ui.memory(|m| m.focused()) {
        pen.ui.memory_mut(|m| m.surrender_focus(id));
    }
    let Some(review) = &mut app.mobile.uploads.review else { return false };
    if let Some(yes) = confirm(pen, review, app.account_name.as_deref()) {
        answer(app, yes, crate::ytm::upload_entity);
        pace::need(pen.ui.ctx(), pace::Need::Next, "uploads");
    }
    true
}

/// Keep the verb and Cancel in reach even with long names or a whole album.
fn confirm(pen: &mut Pen, review: &mut Review, account: Option<&str>) -> Option<bool> {
    let (title, body, yes, glyph) = match &review.choice {
        Choice::Delete { title, .. } => (
            tr!("dialog-delete-upload-title"), tr!("dialog-delete-upload-body", title = title.as_str()), tr!("ui-delete"), icon::TRASH_2,
        ),
        Choice::Upload { files, skipped } => {
            let mut body = tr!("phone-lib-uploads-review", count = files.len());
            if *skipped > 0 {
                body.push(' ');
                body.push_str(&tr!("phone-lib-uploads-skipped", count = *skipped));
            }
            (tr!("nav-upload-music"), body, tr!("phone-lib-uploads-send"), icon::UPLOAD)
        }
    };
    let key = Id::unique(("m-upload-review", glyph));
    let look = pen.look.clone();
    let width = pen.wide() - 2.0 * M;
    let w = width - 44.0;
    // The warning often follows the title. Even on a small screen it must
    // remain in the scrollable text, however long that title is.
    let text = widgets::galley_wrapped_based(pen.ui, &body, look::typed(Role::Body, look.text).font, look.ink2, w, usize::MAX, Some(crate::i18n::rtl()));
    let song = match &review.choice {
        Choice::Delete { artist, .. } if !artist.is_empty() => {
            Some(widgets::galley_wrapped(pen.ui, artist, look::typed(Role::Row, look.text).font, look.ink, w, 64))
        }
        _ => None,
    };
    let details = match &review.choice {
        Choice::Upload { files, .. } => files.len() as f32 * 42.0,
        Choice::Delete { .. } => song.as_ref().map_or(0.0, |g| g.size().y),
    };
    let len = text.size().y + 14.0 + details;
    let bottom = pen.bottom.max(crate::platform::get().insets().keyboard);
    let safe = pen.screen.height() - pen.top - bottom - 24.0;
    let view = len.min(256.0).min((safe - 226.0).max(28.0));
    let high = 76.0 + view + 22.0 + 48.0 + 10.0 + 48.0 + 22.0;
    if review.since.is_none() {
        pen.touch.nudge(key.with("names"), -f32::MAX, view);
    }
    let since = *review.since.get_or_insert(pen.now);
    let k = if crate::theme::anim_off() { 1.0 } else { crate::theme::ease_out(((pen.now - since) / crate::theme::secs(0.18)) as f32) };
    if k < 1.0 {
        pace::need(pen.ui.ctx(), pace::Need::Next, "upload review");
    }
    let center = pen.screen.center() + vec2(0.0, (pen.top - bottom) / 2.0 + 12.0 * (1.0 - k));
    let card = Rect::from_center_size(center, vec2(width, high));
    pen.touch.zone(key, pen.screen, 3, Kind::Pull { up: false, down: false });
    pen.ui.interact(pen.screen, key, egui::Sense::click());
    pen.ui.painter().rect_filled(pen.screen, 0.0, crate::theme::with_alpha(egui::Color32::BLACK, 0.7 * k));
    pen.raised(card, 32.0, 0.6);
    let (x, y) = (card.left() + 22.0, card.top());
    let rtl = crate::i18n::rtl();
    let align = if rtl { Align::Max } else { Align::Min };
    let start = if rtl { x + w } else { x };
    pen.write(pos2(start, y + 29.0), align, Role::Heading, title, look.ink, w);
    pen.write(pos2(start, y + 54.0), align, Role::Body, account.unwrap_or("YouTube Music"), look.ink3, w);
    let area = Rect::from_min_size(pos2(x, y + 76.0), vec2(w, view));
    let top = if view < len {
        let ctx = pen.ui.ctx().clone();
        pen.touch.roll(&ctx, key.with("names"), area, 3, false, Some(len), 0.0)
    } else {
        0.0
    };
    let clip = pen.ui.clip_rect();
    pen.ui.set_clip_rect(area.intersect(clip));
    let at = area.top() - top;
    let y = at + text.size().y + 14.0;
    pen.ui.painter().galley(pos2(if rtl { start - text.size().x } else { x }, at), text, look.ink2);
    if let Some(song) = song {
        pen.ui.painter().galley(pos2(if rtl { start - song.size().x } else { x }, y), song, look.ink);
    } else if let Choice::Upload { files, .. } = &review.choice {
        let first = ((area.top() - y) / 42.0).max(0.0) as usize;
        for (i, f) in files.iter().enumerate().skip(first) {
            let mid = y + i as f32 * 42.0 + 21.0;
            if mid - 21.0 >= area.bottom() {
                break;
            }
            let dx = if rtl { -1.0 } else { 1.0 };
            pen.draw_icon(pos2(start + 10.0 * dx, mid), Icon::Glyph(icon::MUSIC), 16.0, look.ink3);
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            pen.write(pos2(start + 30.0 * dx, mid), align, Role::Row, &name, look.ink, w - 30.0);
        }
    }
    pen.ui.set_clip_rect(clip);
    let edge = |pen: &Pen, label| if rtl { start - pen.pill_width(label).min(w) } else { x };
    let foot = area.bottom() + 22.0;
    let ok = pen.pill(key.with("yes"), edge(pen, yes), foot, yes, true).0;
    let cancel = pen.pill(key.with("no"), edge(pen, tr!("ui-cancel")), foot + 58.0, tr!("ui-cancel"), false).0;
    name(pen, key.with("yes"), yes);
    name(pen, key.with("no"), tr!("ui-cancel"));
    (ok || cancel).then_some(ok && !cancel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::testing::Tested;
    use egui::{Event, PointerButton};

    fn library() -> Tested {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.go(Page::Library(LibTab::Uploads));
        assert!(app.asked().iter().any(|r| matches!(r, Req::Uploads)));
        app.uploads = Some(vec![
            Track { id: "one".into(), title: "Morning".into(), ..Default::default() },
            Track { id: "two".into(), title: "Morning".into(), ..Default::default() },
        ]);
        app
    }

    fn writes(app: &Tested) -> Vec<Req> {
        app.asked().into_iter().filter(|r| matches!(r, Req::Upload(_) | Req::DeleteUpload { .. })).collect()
    }

    fn entity(id: &str) -> Option<String> {
        Some(format!("entity-{id}"))
    }

    fn delete_second(app: &mut App) {
        app.dialog = Some(Dialog::ConfirmDeleteUpload { entity: "entity-two".into(), title: "Morning".into() });
        review_delete(app, entity);
    }

    #[test]
    fn deletion_requires_the_same_song_and_entity_even_with_equal_titles() {
        let mut app = library();
        delete_second(&mut app);
        assert!(asking(&app) && writes(&app).is_empty());
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx));
        assert!(!asking(&app) && writes(&app).is_empty());
        delete_second(&mut app);
        answer(&mut app, true, |_| Some("different".into()));
        assert!(writes(&app).is_empty());
        delete_second(&mut app);
        app.uploads.as_mut().unwrap().reverse();
        answer(&mut app, true, entity);
        assert!(matches!(writes(&app).as_slice(), [Req::DeleteUpload { entity, .. }] if entity == "entity-two"));
        let songs = app.uploads.clone().unwrap();
        app.mobile.uploads.refreshed(&songs);
        delete_second(&mut app);
        assert!(!asking(&app));
        app.mobile.uploads.settled();
        delete_second(&mut app);
        app.uploads.as_mut().unwrap().remove(0);
        answer(&mut app, true, entity);
        assert!(writes(&app).is_empty());
    }

    #[test]
    fn songs_on_their_way_keep_a_second_batch_out_until_they_are_up() {
        let mut app = library();
        let epoch = app.backend.api().epoch();
        review_files(&mut app, vec!["a.mp3".into(), "b.mp3".into()], epoch);
        answer(&mut app, true, entity);
        assert_eq!(app.mobile.uploads.sending, Some((epoch, 2)));
        for i in 1..20 {
            app.frame([360.0, 640.0], f64::from(i) / 30.0);
        }
        let shown = |app: &mut Tested, id: &str| app.ctx.read_response(Id::unique("m-uploads").with(id)).is_some_and(|r| r.rect.is_positive());
        assert!(!shown(&mut app, "choose"), "the picker waits for them");
        let (tx, rx) = crossbeam_channel::unbounded();
        app.ch.resp_rx = rx;
        tx.send(crate::backend::Resp::Uploaded { epoch, done: 0, failed: Vec::new() }).unwrap();
        app.pass(0.1);
        assert!(app.mobile.uploads.sending.is_none());
    }

    #[test]
    fn picker_launch_failure_keeps_playback_and_allows_another_attempt() {
        let mut app = library();
        app.play_list(vec![Track { id: "playing".into(), duration: Some(200), ..Default::default() }], 0);
        app.pass(0.5);
        assert!(app.playing());
        launch_picker(&mut app, |_| Err(std::io::ErrorKind::WouldBlock.into()));
        assert!(!asking(&app));
        assert_eq!(app.toast.as_ref().map(|(s, _)| s.as_str()), Some(tr!("phone-lib-uploads-picker-failed")));
        assert!(app.playing() && writes(&app).is_empty());
        launch_picker(&mut app, |send| {
            send.send(vec!["retry.mp3".into()]).unwrap();
            Ok(())
        });
        collect(&mut app);
        assert!(app.mobile.uploads.review.is_some());
        assert!(app.playing() && writes(&app).is_empty());
    }

    #[test]
    fn a_long_title_keeps_the_complete_localized_deletion_warning() {
        let mut app = library();
        let title = "Winter morning ".repeat(50);
        app.uploads.as_mut().unwrap()[1].title.clone_from(&title);
        app.dialog = Some(Dialog::ConfirmDeleteUpload { entity: "entity-two".into(), title: title.clone() });
        review_delete(&mut app, entity);
        let warning = tr!("dialog-delete-upload-body", title = title.as_str());
        app.frame([360.0, 640.0], 0.0);
        let out = app.frame([360.0, 640.0], 0.6);
        assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == warning && t.galley.rows.len() > 9)));
        assert!(back(&mut app) && writes(&app).is_empty());
    }

    #[test]
    fn cancelled_picker_and_stale_answers_never_upload() {
        let mut app = library();
        let epoch = app.backend.api().epoch();
        let (send, receive) = crossbeam_channel::bounded(1);
        app.mobile.uploads.picker = Some((epoch, receive));
        assert!(back(&mut app));
        assert!(send.send(vec!["late.mp3".into()]).is_err());
        let (send, receive) = crossbeam_channel::bounded(1);
        app.mobile.uploads.picker = Some((epoch, receive));
        send.send(Vec::new()).unwrap();
        collect(&mut app);
        assert!(!asking(&app));
        review_files(&mut app, vec!["old.flac".into()], epoch.wrapping_add(1));
        assert!(!asking(&app));
        picked(&mut app, vec!["sent.ogg".into()]);
        app.mobile.uploads.review.as_mut().unwrap().epoch = epoch.wrapping_add(1);
        answer(&mut app, true, entity);
        picked(&mut app, vec!["sent.ogg".into()]);
        app.offline = true;
        answer(&mut app, true, entity);
        app.offline = false;
        delete_second(&mut app);
        app.logged_in = false;
        answer(&mut app, true, entity);
        picked(&mut app, vec!["signed-out.mp3".into()]);
        assert!(!asking(&app) && writes(&app).is_empty());
    }

    fn tap(app: &mut Tested, size: [f32; 2], label: &str, time: f64) {
        app.frame(size, time);
        let frame = app.frame(size, time + 0.6);
        let pos = frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {label}"));
        assert!(pos.y > 0.0 && pos.y < size[1]);
        for (now, pressed) in [(time + 0.65, true), (time + 0.70, false)] {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![Event::PointerMoved(pos), button]);
        }
        app.frame(size, time + 0.8);
    }

    #[test]
    fn shared_files_require_review_and_send_only_supported_audio_once() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = library();
            *app.picked_uploads.lock().unwrap() = Some((0..40).map(|i| PathBuf::from(format!("track {i}.flac"))).collect());
            app.frame(size, 0.0);
            assert!(asking(&app) && writes(&app).is_empty());
            tap(&mut app, size, tr!("ui-cancel"), 0.1);
            assert!(!asking(&app) && writes(&app).is_empty());
            picked(&mut app, vec!["song.MP3".into(), "one.txt".into(), "موسيقى.m4a".into()]);
            tap(&mut app, size, tr!("phone-lib-uploads-send"), 1.0);
            assert!(matches!(writes(&app).as_slice(), [Req::Upload(files)] if files == &vec![PathBuf::from("song.MP3"), PathBuf::from("موسيقى.m4a")]));
            assert!(!asking(&app));
        }
    }

    #[test]
    fn a_tap_plays_the_visible_uploads_in_order_and_back_leaves_the_list() {
        let mut app = library();
        let songs = app.uploads.as_mut().unwrap();
        songs[0].explicit = true;
        songs[1].title = "Second song".into();
        app.hide_explicit = true;
        app.set_hide_explicit();
        tap(&mut app, [360.0, 640.0], "Second song", 0.0);
        assert_eq!(app.current_id(), Some("two"));
        assert_eq!(app.queue.entries.len(), 1);
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx));
        assert_eq!(app.page, Page::Home);
    }
}
