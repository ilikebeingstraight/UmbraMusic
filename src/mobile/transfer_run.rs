//! The transfer can carry on while browsing. Only a deliberate stop forgets its progress.

use std::time::Duration;

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, Page, transfer::{self, Tab}, widgets};
use super::library;
use super::look::{self, Role};
use super::motion::Feel;
use super::pace::{self, Need};
use super::parts::{M, Pen};
use super::settings;
use crate::transfer::{Dest, Job, Phase, Search};

pub fn step(app: &App) -> u8 {
    if app.page != Page::Transfer {
        return 0;
    }
    match &app.xfer.seen {
        None => app.mobile.import.step(),
        Some(Phase::Review) if app.xfer.reviewing => 5,
        Some(Phase::Done | Phase::Failed(_)) => 6,
        _ if app.mobile.stop_import => 5,
        _ => 4,
    }
}

pub fn back(app: &mut App, ctx: &egui::Context) -> bool {
    if app.page != Page::Transfer || app.np_open || app.settings_open {
        return false;
    }
    if std::mem::take(&mut app.mobile.stop_import) || std::mem::take(&mut app.xfer.reviewing) {
        return true;
    }
    app.xfer.seen.is_none() && super::transfer_setup::back(app, ctx)
}

fn label(phase: &Phase) -> &'static str {
    match phase {
        Phase::Reading => tr!("transfer-reading-spotify"),
        Phase::Searching => tr!("transfer-search-youtube"),
        Phase::Checking => tr!("transfer-checking"),
        Phase::Review => tr!("transfer-review"),
        Phase::Saving => tr!("transfer-adding"),
        Phase::Done => tr!("transfer-complete"),
        Phase::Failed(_) => tr!("transfer-stopped"),
    }
}

/// Follow existing progress events only. No timer for a stopped screen, and
/// no foreground service while the job is waiting for the listener.
pub fn background(app: &mut App) {
    if !crate::platform::PHONE {
        return;
    }
    let next = {
        let Ok(guard) = app.transfer.job.try_lock() else { return };
        guard.as_ref().filter(|j| !j.paused && j.phase.running() && j.phase != Phase::Review)
            .map(|j| label(&j.phase))
    };
    let last = &mut app.mobile.transfer_status;
    match (next, *last) {
        (None, None) => return,
        (Some(title), Some((old, at))) if old == title && at.elapsed() < Duration::from_secs(60) => return,
        _ => {}
    }
    *last = next.map(|title| (title, std::time::Instant::now()));
    crate::platform::get().transfer_status(next.unwrap_or_default());
}

pub fn link(app: &App, pen: &mut Pen, y: f32) -> f32 {
    let transfer = app.transfer.job.lock().unwrap();
    let status = match transfer.as_ref() {
        Some(j) if j.paused => tr!("transfer-paused"),
        Some(j) => label(&j.phase),
        None => "",
    };
    drop(transfer);
    let title = if status.is_empty() { tr!("transfer-title") } else { tr!("transfer-short-title") };
    if library::fixed(pen, y, Id::unique("m-library-transfer"), title, status, |pen, at| {
        widgets::icon_at(pen.ui, at, crate::theme::icon::COPY, 23.0, pen.look.ink)
    }) {
        pen.acts.push(Action::Go(Page::Transfer));
    }
    y + library::ROW
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-transfer");
    let y = settings::head(app, pen, id, at, tr!("transfer-short-title"));
    if app.page != Page::Transfer {
        return y;
    }
    if !app.transfer.job_visible(&app.backend) {
        return pen.waiting(y, 2);
    }
    let phase = app.transfer.job.lock().unwrap().as_ref().map(|j| j.phase.clone());
    if !phase.as_ref().is_some_and(Phase::running) {
        app.mobile.stop_import = false;
    }
    match phase {
        None => super::transfer_setup::draw(app, pen, y),
        Some(Phase::Done) => super::transfer_results::draw(app, pen, y),
        Some(Phase::Failed(why)) => failed(app, pen, id, y, &why),
        _ if app.mobile.stop_import => stop(app, pen, id, y),
        Some(Phase::Review) if app.xfer.reviewing => super::transfer_review::draw(app, pen, y),
        Some(_) => running(app, pen, id, y),
    }
}

fn stop(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let (end, cancel) = pen.card(y, id.with("ask"), tr!("phone-set-stop-title"), tr!("phone-set-stop-why"), tr!("phone-set-stop"));
    if cancel {
        app.mobile.stop_import = false;
        transfer::apply_controls(app, false, true, false);
    }
    if pen.pill(id.with("keep"), pen.left + M, end + 14.0, tr!("ui-cancel"), false).0 {
        app.mobile.stop_import = false;
    }
    end + 62.0
}

fn failed(app: &mut App, pen: &mut Pen, id: Id, y: f32, why: &str) -> f32 {
    let of = app.transfer.clone();
    let source = of.job.lock().unwrap().as_ref().map(|j| j.source.clone());
    let resume = of.recoveries(&app.backend).into_iter().find(|r| app.logged_in && !r.uncertain && Some(&r.source) == source.as_ref());
    let (mut y, close) = pen.card(y, id.with("failed"), tr!("transfer-stopped"), why, tr!("transfer-start-over"));
    if close {
        app.xfer.pending.clear();
        app.xfer.completed.clear();
        of.dismiss();
    } else if let Some(r) = resume {
        if pen.pill(id.with("retry"), pen.left + M, y + 14.0, tr!("transfer-resume"), true).0 {
            of.dismiss();
            app.xfer.seen = None;
            super::transfer_setup::retry(app, r);
        }
        y += 62.0;
    }
    y
}

/// Rebuilt once when the worker publishes new matches, never for scrolling.
pub(super) struct Index {
    key: (std::time::Instant, u64, usize),
    rows: [Vec<usize>; 4],
    searched: usize,
    duplicates: usize,
}

impl Index {
    pub(super) fn matched(&self) -> &[usize] {
        &self.rows[1]
    }

    fn build(key: (std::time::Instant, u64, usize), results: &[Search]) -> Self {
        let mut rows: [Vec<usize>; 4] = Default::default();
        let mut seen = std::collections::HashSet::new();
        let (mut searched, mut duplicates) = (0, 0);
        for (i, result) in results.iter().enumerate() {
            if *result != Search::Pending { searched += 1; }
            if result.track().is_some_and(|t| !seen.insert(t.id.as_str())) { duplicates += 1; }
            for (bucket, tab) in rows.iter_mut().zip([Tab::All, Tab::Matched, Tab::Look, Tab::Missing]) {
                if accepts(tab, result) { bucket.push(i); }
            }
        }
        Self { key, rows, searched, duplicates }
    }
}

pub(super) fn cached(app: &mut App, j: &Job) -> std::sync::Arc<Index> {
    let slot = &mut app.mobile.import.progress;
    let key = j.view_key();
    if let Some(idx) = slot && idx.key == key {
        return idx.clone();
    }
    let idx = std::sync::Arc::new(Index::build(key, &j.results));
    *slot = Some(idx.clone());
    idx
}

fn progress(j: &Job, searched: usize) -> (usize, usize, &'static str) {
    match j.phase {
        Phase::Reading => (j.read.0, j.read.1, label(&j.phase)),
        Phase::Saving if j.waiting => (0, 0, tr!("transfer-waiting-for-likes")),
        Phase::Saving if let Some((n, of)) = j.redo => (n, of, tr!("transfer-checking-liked")),
        Phase::Saving => (j.saving.0, j.saving.1, match j.dest {
            Dest::Liked => tr!("transfer-adding-liked"),
            Dest::Playlist(_) => tr!("transfer-creating-playlist"),
        }),
        _ => (searched, j.tracks.len(), label(&j.phase)),
    }
}

fn running(app: &mut App, pen: &mut Pen, id: Id, mut y: f32) -> f32 {
    let of = app.transfer.clone();
    let guard = of.job.lock().unwrap();
    let Some(j) = guard.as_ref().filter(|j| j.phase.running()) else { return y };
    let (x, w, look) = (pen.left + M, pen.wide() - 2.0 * M, pen.look.clone());
    let index = cached(app, j);
    let (done, total, state) = progress(j, index.searched);
    let review = j.phase == Phase::Review;
    let eta = (j.phase == Phase::Searching).then(|| j.eta_for(index.searched)).flatten();
    let (name, paused, storage_full) = (j.name.clone(), j.paused, j.storage_full);
    drop(guard);
    if !name.is_empty() {
        y += pen.lines(pos2(x, y), Align::Min, Role::Title, &name, look.ink, w, 2) + 10.0;
    }
    let status = if total > 0 { format!("{state} · {done} / {total}") } else { state.to_owned() };
    y += pen.lines(pos2(x, y), Align::Min, Role::Row, &status, look.ink2, w, 3) + 12.0;
    let bar = Rect::from_min_size(pos2(x, y), vec2(w, 6.0));
    let goal = (done as f32 / total.max(1) as f32).min(1.0);
    let fill = pen.touch.glide(pen.ui.ctx(), id.with("progress"), goal, Feel::QUICK).clamp(0.0, 1.0);
    pen.ui.painter().rect_filled(bar, 3.0, look.raised_hi);
    if fill > 0.0 {
        pen.ui.painter().rect_filled(bar.with_max_x(x + w * fill), 3.0, look::ON);
    }
    y += 20.0;
    let note = if storage_full {
        tr!("phone-set-safe-retry").to_owned()
    } else if review {
        tr!("transfer-review-ready").to_owned()
    } else if paused {
        tr!("transfer-paused").to_owned()
    } else if app.backend.api().limited() {
        pace::need(pen.ui.ctx(), Need::In(Duration::from_secs(1)), "transfer limit");
        tr!("transfer-rate-limited").to_owned()
    } else if let Some(s) = eta {
        tr!("transfer-remaining", time = transfer::fmt_secs(s))
    } else {
        tr!("phone-set-transfer-running").to_owned()
    };
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, &note, look.ink3, w, 5) + 12.0;
    if !app.xfer.pending.is_empty() {
        let queued = tr!("transfer-batch-pending", count = app.xfer.pending.len());
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, &queued, look.ink2, w, 3) + 12.0;
    }
    let primary = if review { tr!("transfer-review") } else if paused { tr!("transfer-resume") } else { tr!("ui-pause") };
    let (pressed, width) = pen.pill(id.with("action"), x, y, primary, true);
    let right = pen.right - M - pen.pill_width(tr!("ui-cancel")).min(w);
    if right < x + width + 10.0 {
        y += 58.0;
    }
    if pen.pill(id.with("stop"), right, y, tr!("ui-cancel"), false).0 {
        app.mobile.stop_import = true;
    }
    y += 72.0;
    if !index.rows[0].is_empty() {
        y = matches(app, pen, id, y, &index);
    }
    if pressed && review {
        app.xfer.reviewing = true;
    } else if pressed {
        transfer::apply_controls(app, true, false, paused);
    }
    y
}

fn accepts(tab: Tab, r: &Search) -> bool {
    match tab {
        Tab::All => true,
        Tab::Matched => matches!(r, Search::Found(_)),
        Tab::Look => matches!(r, Search::Unsure(_)),
        Tab::Missing => *r == Search::Missing,
    }
}

fn matches(app: &mut App, pen: &mut Pen, id: Id, mut y: f32, index: &Index) -> f32 {
    let mut x = pen.left + M;
    for (i, (tab, text)) in [(Tab::All, tr!("transfer-all")), (Tab::Matched, tr!("transfer-matched")),
        (Tab::Look, tr!("transfer-needs-review")), (Tab::Missing, tr!("transfer-not-found"))].into_iter().enumerate() {
        let title = tr!("transfer-numbered-label", label = text, count = index.rows[i].len());
        if x > pen.left + M && x + pen.pill_width(&title) > pen.right - M {
            (x, y) = (pen.left + M, y + 56.0);
        }
        let (tap, width) = pen.pill(id.with(("tab", i)), x, y, &title, app.xfer.tab == tab);
        if tap { app.xfer.tab = tab; }
        x += width + 8.0;
    }
    y += 64.0;
    let duplicates = index.duplicates;
    if duplicates > 0 {
        let info = tr!("transfer-numbered-label", label = tr!("transfer-duplicates"), count = duplicates);
        y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, &info, pen.look.ink3, pen.wide() - M * 2.0, 2) + 10.0;
    }
    let rows = &index.rows[match app.xfer.tab { Tab::All => 0, Tab::Matched => 1, Tab::Look => 2, Tab::Missing => 3 }];
    let first = ((pen.screen.top() - y) / 64.0).floor().max(0.0) as usize;
    let count = (pen.screen.height() / 64.0).ceil() as usize + 1;
    let visible: Vec<_> = {
        let guard = app.transfer.job.lock().unwrap();
        let Some(j) = guard.as_ref().filter(|j| j.view_key().0 == index.key.0) else { return y };
        rows.iter().skip(first).take(count).filter_map(|&i| Some((i, j.tracks.get(i)?.clone(), j.results.get(i)?.clone()))).collect()
    };
    for (n, (i, song, found)) in visible.iter().enumerate() {
        let row = Rect::from_min_size(pos2(pen.left, y + (n + first) as f32 * 64.0), vec2(pen.wide(), 64.0));
        if !pen.sees(row) { continue; }
        let (x, w, mid) = (pen.left + M, pen.wide() - 2.0 * M, row.center().y);
        let state = match found {
            Search::Found(_) => tr!("transfer-matched"),
            Search::Unsure(_) => tr!("transfer-needs-review"),
            Search::Missing => tr!("transfer-not-found"),
            Search::Pending => tr!("transfer-searching"),
            Search::Skipped => tr!("transfer-skipped"),
        };
        let right = pen.write(pos2(x + w, mid), Align::Max, Role::Body, state, pen.look.ink2, w * 0.38);
        pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, &song.name, pen.look.ink, right.left() - x - 12.0);
        let by = found.track().map_or_else(|| song.artist_line(), |t| format!("{} · {}", t.title, t.artist_line()));
        pen.write(pos2(x, mid + 12.0), Align::Min, Role::Body, &by, pen.look.ink3, right.left() - x - 12.0);
        if let Some(t) = found.track().filter(|t| pen.shows(t)) {
            let tap = pen.tap(id.with(("song", *i)), row);
            pen.lit(row, tap.press);
            if tap.tapped { pen.acts.push(Action::Play(vec![t.clone()], 0)); }
        }
    }
    y += 64.0 * rows.len() as f32;
    if rows.is_empty() {
        y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("nav-empty"), pen.look.ink3, pen.wide() - 2.0 * M, 2);
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_index_preserves_tab_positions_and_counts() {
        let mut results = vec![Search::Pending; 10_000];
        results[1] = Search::Missing;
        results[42] = Search::Unsure(Default::default());
        results[9999] = Search::Found(Default::default());
        let index = Index::build((std::time::Instant::now(), 1, results.len()), &results);
        assert_eq!(index.matched(), &[9999]);
        assert_eq!((index.searched, index.duplicates), (3, 1));
        assert_eq!(index.rows[0].len(), 10_000);
        assert_eq!(index.rows[2], [42]);
        assert_eq!(index.rows[3], [1]);
    }

    #[test]
    fn in_progress_is_distinct_from_missing() {
        assert!(accepts(Tab::All, &Search::Pending));
        assert!(!accepts(Tab::Missing, &Search::Pending));
        assert!(accepts(Tab::Missing, &Search::Missing));
        assert!(!accepts(Tab::Look, &Search::Skipped));
        assert!(accepts(Tab::Look, &Search::Unsure(Default::default())));
    }
}
