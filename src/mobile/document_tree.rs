//! Download storage. A song is played and retagged in place, so only volumes that
//! give Umbra a real Music directory can hold these files.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::App;
use super::look::{self, Role};
use super::nav;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::settings::{self, Sub};
use crate::downloads::{self, relocate};
use crate::model::Track;
use crate::theme::icon;

#[derive(Clone)]
struct Volume {
    path: PathBuf,
    title: String,
    free: Option<u64>,
    outside: usize,
}

fn choices(internal: PathBuf, mounted: Vec<(PathBuf, bool, u64)>) -> Vec<Volume> {
    let mut list = vec![Volume { path: internal, title: tr!("phone-set-folder-internal").into(), free: None, outside: 0 }];
    for (path, removable, free) in mounted {
        if !path.is_absolute() || list.iter().any(|v| v.path == path) {
            continue;
        }
        let label = if removable { tr!("phone-set-folder-card") } else { tr!("phone-set-folder-external") };
        let n = list.iter().filter(|v| v.title.starts_with(label)).count();
        let title = if n == 0 { label.to_owned() } else { format!("{label} {}", n + 1) };
        list.push(Volume { path, title, free: Some(free), outside: 0 });
    }
    list
}

struct Loaded {
    volumes: Vec<Volume>,
    songs: Vec<Track>,
    seen: usize,
    result: Option<anyhow::Result<relocate::Report>>,
}

struct Job {
    cancel: Arc<AtomicBool>,
    moving: bool,
    receive: mpsc::Receiver<Loaded>,
}

#[derive(Default)]
pub struct State {
    visit: Option<f64>,
    volumes: Vec<Volume>,
    choice: Option<Volume>,
    existing: bool,
    job: Option<Job>,
    pub(super) cleanup: Option<mpsc::Receiver<bool>>,
    note: Option<String>,
}

impl State {
    pub fn moving(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.moving)
    }

    /// The mount check and download index both touch storage. Do both off the UI thread.
    fn start(&mut self, to: Option<PathBuf>, ctx: &egui::Context) {
        let ctx = ctx.clone();
        let (send, receive) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let existing = self.existing;
        if to.is_some() {
            self.note = None;
        }
        self.job = Some(Job { cancel, moving: to.is_some() && existing, receive });
        let run = move || {
            if to.is_none() {
                relocate::recheck();
            }
            let result = to.map(|path| relocate::change(&path, existing, &stop));
            let mut volumes = choices(downloads::default_folder(), crate::platform::get().download_volumes());
            for v in &mut volumes {
                v.outside = relocate::outside(&v.path);
            }
            let seen = downloads::saves();
            let songs = downloads::all();
            let _ = send.send(Loaded { volumes, songs, seen, result });
            if crate::platform::get().on_screen() {
                ctx.request_repaint();
            }
        };
        if std::thread::Builder::new().name("download storage".into()).spawn(run).is_err() {
            self.job = None;
            self.note = Some(tr!("phone-set-folder-failed").into());
        }
    }
}

/// A move may finish after Back. Only a visible frame handles its answer.
pub fn update(app: &mut App) {
    super::offline::finish_cleanup(app);
    let state = &mut app.mobile.download_folder;
    let Some(job) = &state.job else { return };
    match job.receive.try_recv() {
        Err(mpsc::TryRecvError::Empty) => return,
        Err(mpsc::TryRecvError::Disconnected) => state.note = Some(tr!("phone-set-folder-failed").into()),
        Ok(done) => {
            state.volumes = done.volumes;
            if let Some(result) = done.result {
                state.note = Some(match result {
                    Ok(report) if report.left > 0 => tr!("phone-set-folder-partial", moved = report.moved, left = report.left),
                    Ok(report) if report.moved > 0 => tr!("phone-set-folder-moved", count = report.moved),
                    Ok(_) => tr!("phone-set-folder-changed").to_owned(),
                    Err(_) if job.cancel.load(Ordering::Relaxed) => tr!("phone-set-folder-stopped").to_owned(),
                    Err(_) => tr!("phone-set-folder-failed").to_owned(),
                });
            }
            app.all_downloaded.clear();
            if app.downloads.is_some() && done.seen == downloads::saves() {
                app.downloads_seen = done.seen;
                app.downloads = Some(done.songs);
            }
        }
    }
    state.job = None;
    if (!app.settings_open || app.mobile.sub != Sub::DownloadFolder) && let Some(message) = state.note.take() {
        app.toast(message);
    }
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-download-folder");
    if app.mobile.sub == Sub::MoveFiles {
        return confirm(app, pen, at, id.with("ask"));
    }
    let mut y = settings::head(app, pen, id, at, tr!("settings-download-folder"));
    let state = &mut app.mobile.download_folder;
    if state.visit != Some(pen.since) {
        state.visit = Some(pen.since);
        if state.job.is_none() {
            state.start(None, pen.ui.ctx());
        }
    }
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    if let Some(job) = &state.job {
        let stopping = job.cancel.load(Ordering::Relaxed);
        if job.moving && !stopping {
            let (end, cancel) = pen.card(y, id.with("moving"), tr!("dialog-move-downloads-moving"), tr!("phone-set-folder-wait"), tr!("ui-cancel"));
            if cancel {
                job.cancel.store(true, Ordering::Relaxed);
            }
            return end;
        }
        let message = if stopping { tr!("ui-stopping") } else { tr!("ui-loading") };
        return y + pen.lines(pos2(x, y), Align::Min, Role::Row, message, pen.look.ink2, w, 2);
    }
    let current = downloads::folder();
    if let Some(note) = &state.note {
        y += pen.lines(pos2(x, y), Align::Min, Role::Row, note, pen.look.ink, w, 5) + 18.0;
    }
    if !state.volumes.is_empty() && !state.volumes.iter().any(|v| v.path == current) {
        y += pen.lines(pos2(x, y), Align::Min, Role::Row, tr!("phone-set-folder-missing"), pen.look.ink, w, 5) + 16.0;
    }
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("phone-set-folder-private"), pen.look.ink3, w, 5) + 18.0;
    for v in &state.volumes {
        let (end, tapped) = volume(pen, id.with(&v.path), y, v, &current);
        if tapped {
            state.choice = Some(v.clone());
            state.existing = v.path == current;
            app.mobile.sub = Sub::MoveFiles;
        }
        y = end;
    }
    if pen.pill(id.with("refresh"), x, y + 18.0, tr!("phone-set-folder-refresh"), false).0 {
        state.note = None;
        state.start(None, pen.ui.ctx());
    }
    y + 66.0
}

fn volume(pen: &mut Pen, id: Id, y: f32, v: &Volume, current: &Path) -> (f32, bool) {
    let selected = v.path == current;
    let detail = match (selected, v.outside, v.free) {
        (true, n, _) if n > 0 => Some(tr!("phone-set-folder-gather").to_owned()),
        (_, _, Some(bytes)) => Some(tr!("phone-set-folder-free", size = crate::cache::size_text(bytes))),
        _ => None,
    };
    let height = if detail.is_some() { 68.0 } else { 52.0 };
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), height * pen.look.text.max(1.0)));
    if !pen.sees(rect) {
        return (rect.bottom(), false);
    }
    let tap = if !selected || v.outside > 0 { pen.tap(id, rect) } else { Default::default() };
    let (mid, look) = (rect.center().y, pen.look.clone());
    pen.lit(rect, tap.press);
    let (x, align, end) = if crate::i18n::rtl() {
        (pen.right - M, Align::Max, pen.left + M + 10.0)
    } else {
        (pen.left + M, Align::Min, pen.right - M - 10.0)
    };
    let w = pen.wide() - 2.0 * M - 38.0;
    let (glyph, color) = if selected { (icon::CHECK, look::ON) } else { (icon::CHEVRON_RIGHT, look.ink2) };
    pen.draw_icon(pos2(end, mid), Icon::Glyph(glyph), 20.0, color);
    let offset = if detail.is_some() { 12.0 * look.text } else { 0.0 };
    pen.write(pos2(x, mid - offset), align, Role::Row, &v.title, look.ink, w);
    if let Some(text) = detail {
        pen.write(pos2(x, mid + offset), align, Role::Body, &text, look.ink2, w);
    }
    (rect.bottom(), tap.tapped)
}

#[cfg(test)]
pub(super) fn stage_picker(app: &mut App) {
    let state = &mut app.mobile.download_folder;
    state.visit = Some(0.0);
    state.volumes = choices(downloads::folder(), Vec::new());
    state.volumes.push(Volume {
        path: PathBuf::from("fixture-sd-card/Music"),
        title: tr!("phone-set-folder-card").into(),
        free: Some(4_000_000_000),
        outside: 3,
    });
}

#[cfg(test)]
pub(super) fn stage_move(app: &mut App) {
    app.mobile.download_folder.choice = Some(Volume {
        path: PathBuf::from("fixture-sd-card/Music"),
        title: tr!("phone-set-folder-card").into(),
        free: Some(4_000_000_000),
        outside: 3,
    });
    app.mobile.download_folder.existing = true;
    (app.settings_open, app.mobile.sub) = (true, Sub::MoveFiles);
}

fn confirm(app: &mut App, pen: &mut Pen, at: f32, id: Id) -> f32 {
    let mut y = settings::head(app, pen, id, at, tr!("settings-download-folder"));
    let Some(v) = &app.mobile.download_folder.choice else {
        app.mobile.sub = Sub::DownloadFolder;
        need(pen.ui.ctx(), Need::Next, "download storage");
        return y;
    };
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let same = v.path == downloads::folder();
    y += pen.lines(pos2(x, y), Align::Min, Role::Heading, &v.title, pen.look.ink, w, 3) + 14.0;
    let why = if same { tr!("phone-set-folder-gather-why") } else { tr!("phone-set-folder-new") };
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, why, pen.look.ink2, w, 5) + 10.0;
    let moving = &mut app.mobile.download_folder.existing;
    if v.outside > 0 && !same {
        let (end, change) = settings::toggle(pen, y, id.with("include"), tr!("phone-set-folder-move"), tr!("phone-set-folder-move-why"), *moving);
        if change {
            *moving = !*moving;
        }
        y = end;
    }
    if *moving {
        let text = tr!("phone-set-folder-count", count = v.outside);
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, &text, pen.look.ink2, w, 6) + 10.0;
    }
    y += 14.0;
    let cancel = pen.pill(id.with("cancel"), x, y, tr!("ui-cancel"), false).0;
    let label = if *moving { tr!("phone-set-folder-confirm") } else { tr!("phone-set-folder-use") };
    let width = pen.pill_width(label).min(w);
    if pen.pill_width(tr!("ui-cancel")) + 12.0 + width > w {
        y += 60.0;
    }
    let yes = pen.pill(id.with("yes"), pen.right - M - width, y, label, true).0;
    if yes && app.mobile.sub == Sub::MoveFiles {
        let to = v.path.clone();
        app.mobile.download_folder.start(Some(to), pen.ui.ctx());
    }
    if (cancel || yes) && app.mobile.sub == Sub::MoveFiles {
        nav::back(app, pen.ui.ctx());
    }
    y + 48.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;

    #[test]
    fn storage_choices_keep_internal_even_after_a_card_disappears() {
        let internal = std::env::temp_dir().join("internal");
        let card = std::env::temp_dir().join("card");
        let mounted = vec![(card.clone(), true, 123), (card.clone(), true, 321), ("relative".into(), false, 0)];
        let options = choices(internal.clone(), mounted);
        assert_eq!(options.len(), 2);
        assert_eq!(options[1].path, card);
        assert_eq!(options[1].free, Some(123));
        assert_eq!(options[1].title, tr!("phone-set-folder-card"));
        let options = choices(internal.clone(), Vec::new());
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].path, internal);
    }

    #[test]
    fn moving_songs_requires_confirmation_and_cancel_leaves_the_folder_alone() {
        let mut app = App::for_tests();
        let before = downloads::folder();
        let mut target = choices(before.join("other"), Vec::new()).remove(0);
        target.outside = 2;
        app.mobile.download_folder.choice = Some(target);
        (app.settings_open, app.mobile.sub) = (true, Sub::MoveFiles);
        let id = Id::unique("m-download-folder").with("ask");
        let mut now = 0.0;
        tap(&mut app, &mut now, [360.0, 640.0], id.with("include"));
        assert!(app.mobile.download_folder.existing);
        assert!(app.mobile.download_folder.job.is_none());
        tap(&mut app, &mut now, [480.0, 1067.0], id.with("cancel"));
        assert_eq!(app.mobile.sub, Sub::DownloadFolder);
        assert!(app.mobile.download_folder.job.is_none());
        assert_eq!(downloads::folder(), before);
    }
}
