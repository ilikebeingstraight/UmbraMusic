//! A transfer waits for decisions. The last one releases the worker to write to
//! YouTube Music, so even a last pick from Search gets a separate confirmation.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use egui::{Align, Color32, Id, Rect, pos2, vec2};

use super::super::{App, Page, fmt_time, transfer};
use super::look::Role;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::{match_picker, settings};
use crate::audio::AudioCmd;
use crate::backend::Req;
use crate::model::Track;
use crate::theme::icon;
use crate::transfer::{Decision, Dest, Doubt, Job, Phase, Search};

enum Choice {
    Decide(usize, Decision),
    Manual(usize, Track),
    Rest,
}

struct Preview {
    song: String,
    seq: u64,
    asked: Instant,
    heard: bool,
}

#[derive(Default)]
pub struct State {
    epoch: Option<u64>,
    list: bool,
    confirm: Option<Choice>,
    preview: Option<Preview>,
}

pub fn screen(app: &App) -> u8 {
    if app.page != Page::Transfer || !app.xfer.reviewing {
        return 0;
    }
    let s = &app.mobile.transfer_review;
    if s.confirm.is_some() { 3 } else if s.list { 2 } else { 1 }
}

pub fn back(app: &mut App) -> bool {
    if app.settings_open || app.np_open {
        return false;
    }
    if app.xfer.picking.is_some() && matches!(app.page, Page::Search(_)) {
        stop_preview(app);
        match_picker::leave(app);
        return true;
    }
    if screen(app) == 0 {
        return false;
    }
    stop_preview(app);
    let s = &mut app.mobile.transfer_review;
    s.confirm.take().is_some() || std::mem::take(&mut s.list)
}

pub fn update(app: &mut App) {
    let picking = app.xfer.picking.is_some();
    if !app.xfer.reviewing && !picking && app.mobile.transfer_review.epoch.is_none() {
        return;
    }
    let epoch = app.backend.api().epoch();
    let changed = app.mobile.transfer_review.epoch.is_some_and(|e| e != epoch);
    if !app.logged_in || changed || !app.xfer.reviewing || app.xfer.seen != Some(Phase::Review) || app.mobile.stop_import {
        stop_preview(app);
        if picking {
            app.xfer.picking = None;
            app.xfer.signed_out_query = None;
        }
        app.mobile.transfer_review = State::default();
        app.xfer.reviewing = false;
        return;
    }
    if app.page != Page::Transfer && !(picking && matches!(app.page, Page::Search(_))) {
        stop_preview(app);
        app.xfer.picking = None;
        app.xfer.signed_out_query = None;
        app.xfer.reviewing = false;
        app.mobile.transfer_review = State::default();
        return;
    }
    let state = &mut app.mobile.transfer_review;
    state.epoch = Some(epoch);
    if let Some(p) = &mut state.preview {
        let playing = app.audio.status.previewing.load(Ordering::Relaxed)
            && app.audio.status.preview_audible.load(Ordering::Relaxed) == p.seq;
        let replaced = app.audio.status.preview_seq.load(Ordering::Relaxed) != p.seq;
        let failed = !playing && !p.heard && p.asked.elapsed() > Duration::from_secs(12);
        p.heard |= playing;
        if failed || replaced || p.heard && !playing || app.np_open || app.settings_open || app.jam.active() {
            stop_preview(app);
            if failed && !replaced {
                app.toast(tr!("phone-set-review-preview-failed"));
            }
        }
    }
}

pub fn stop_preview(app: &mut App) {
    let Some(p) = app.mobile.transfer_review.preview.take() else { return };
    if app.audio.status.preview_seq.compare_exchange(p.seq, p.seq.wrapping_add(1), Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        app.audio.send(AudioCmd::EndPreview);
    }
}

pub fn previewing(app: &App) -> bool {
    app.mobile.transfer_review.preview.is_some()
}

pub(super) fn preview(app: &mut App, t: Track) {
    let same = app.mobile.transfer_review.preview.as_ref().is_some_and(|p| p.song == t.id);
    if same || app.jam.active() || app.hide_explicit && t.explicit {
        stop_preview(app);
        return;
    }
    let seq = app.audio.status.preview_seq.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    app.mobile.transfer_review.preview = Some(Preview { song: t.id.clone(), seq, asked: Instant::now(), heard: false });
    app.backend.request(Req::HookPreview { track: t, seq });
}

pub(super) enum Hit {
    Play,
    Select,
}

/// Keep the preview target separate from the choice. Neither replaces the queue.
pub(super) fn candidate(app: &App, pen: &mut Pen, id: Id, rect: Rect, t: &Track, video: bool, current: bool, chosen: bool) -> Option<Hit> {
    if !pen.sees(rect) {
        return None;
    }
    let (look, y) = (pen.look.clone(), rect.center().y);
    let art = Rect::from_min_size(pos2(rect.left() + M, y - 25.0), vec2(50.0, 50.0));
    let select = pen.tap(id, rect.with_min_x(art.right() + 6.0));
    pen.lit(rect, select.press);
    if chosen {
        pen.ui.painter().rect_filled(rect.shrink2(vec2(8.0, 1.0)), 18.0, look.raised);
    }
    pen.cover(art, &t.thumbs, 14.0);
    if !app.jam.active() && pen.shows(t) {
        let playing = app.mobile.transfer_review.preview.as_ref().is_some_and(|p| p.song == t.id && p.heard);
        let tap = pen.tap(id.with("preview"), art);
        pen.ui.painter().circle_filled(art.center(), 16.0 - tap.press, Color32::from_black_alpha(180));
        pen.play_glyph(art.center(), 6.0, playing, Color32::WHITE);
        if tap.tapped {
            return Some(Hit::Play);
        }
    }
    let (x, w) = (art.right() + 14.0, rect.right() - M - 32.0 - art.right() - 14.0);
    let mut meta = if video { tr!("ui-video") } else { tr!("ui-song") }.to_owned();
    if let Some(d) = t.duration {
        meta.push_str(&format!(" · {}", fmt_time(d)));
    }
    if current {
        meta.push_str(&format!(" · {}", tr!("transfer-current-pick")));
    }
    pen.write(pos2(x, y - 20.0 * look.text), Align::Min, Role::Row, &t.title, look.ink, w);
    pen.write(pos2(x, y), Align::Min, Role::Body, &t.artist_line(), look.ink2, w);
    pen.write(pos2(x, y + 20.0 * look.text), Align::Min, Role::Small, &meta, look.ink3, w);
    let glyph = if chosen { icon::CHECK } else { icon::CHEVRON_RIGHT };
    pen.draw_icon(pos2(rect.right() - M - 9.0, y), Icon::Glyph(glyph), 18.0, look.ink2);
    select.tapped.then_some(Hit::Select)
}

fn next_open(doubts: &[Doubt], at: usize) -> Option<usize> {
    (at + 1..doubts.len()).chain(0..at).find(|&k| doubts.get(k).is_some_and(|d| d.decision.is_none()))
}

/// A selection alone cannot release the final review.
fn submit(app: &mut App, choice: Choice, confirmed: bool) {
    stop_preview(app);
    let transfer = app.transfer.clone();
    let guard = transfer.job.lock().unwrap();
    let Some(job) = guard.as_ref().filter(|j| j.phase == Phase::Review) else { return };
    if !app.logged_in || app.mobile.transfer_review.epoch != Some(app.backend.api().epoch()) {
        return;
    }
    let next = match &choice {
        Choice::Decide(at, _) | Choice::Manual(at, _) if *at < job.doubts.len() => next_open(&job.doubts, *at),
        Choice::Rest => None,
        _ => return,
    };
    drop(guard);
    if !confirmed && next.is_none() {
        app.mobile.transfer_review.confirm = Some(choice);
        return;
    }
    app.xfer.focus = next;
    app.xfer.pick = None;
    match choice {
        Choice::Decide(at, decision) => transfer.decide(at, decision),
        Choice::Manual(at, t) => transfer.decide_with(at, t),
        Choice::Rest => transfer.finish_review(),
    }
    if next.is_none() {
        app.xfer.reviewing = false;
    }
}

pub(super) fn manual(app: &mut App, at: usize, t: Track) {
    match_picker::leave(app);
    submit(app, Choice::Manual(at, t), false);
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let transfer = app.transfer.clone();
    let guard = transfer.job.lock().unwrap();
    let Some(job) = guard.as_ref().filter(|j| j.phase == Phase::Review) else { return y };
    let id = Id::unique("m-transfer-review");
    if app.mobile.transfer_review.preview.is_some() {
        need(pen.ui.ctx(), Need::In(Duration::from_millis(220)), "transfer preview");
    }
    if let Some(choice) = &app.mobile.transfer_review.confirm {
        let (end, yes, cancel) = confirm(pen, y, id.with("confirm"), job, choice);
        drop(guard);
        if cancel {
            app.mobile.transfer_review.confirm = None;
        } else if yes && pen.now - app.xfer.decided_at >= 0.4 && let Some(choice) = app.mobile.transfer_review.confirm.take() {
            submit(app, choice, true);
        }
        return end;
    }
    if app.mobile.transfer_review.list {
        drop(guard);
        let (end, chosen) = list(app, pen, y, id.with("list"));
        if let Some(index) = chosen {
            app.xfer.focus = if app.xfer.show_matched { transfer.edit_match(&app.backend, index) } else { Some(index) };
            app.xfer.pick = None;
            app.mobile.transfer_review.list = false;
            pen.top_wanted = true;
        }
        return end;
    }
    let Some(at) = app.xfer.focus.filter(|&k| k < job.doubts.len()).or_else(|| job.current_doubt()) else {
        app.xfer.reviewing = false;
        return y;
    };
    let (end, choice) = song(app, pen, y, id.with(at), job, at);
    drop(guard);
    if let Some(choice) = choice && pen.now - app.xfer.decided_at >= 0.4 {
        app.xfer.decided_at = pen.now;
        submit(app, choice, false);
        pen.top_wanted = true;
    }
    end
}

fn confirm(pen: &mut Pen, mut y: f32, id: Id, job: &Job, choice: &Choice) -> (f32, bool, bool) {
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let title = match choice {
        Choice::Rest => tr!("transfer-keep-rest"),
        Choice::Decide(_, Decision::Skip) => tr!("phone-set-review-last-skip"),
        _ => tr!("phone-set-review-last"),
    };
    y += pen.lines(pos2(x, y), Align::Min, Role::Heading, title, pen.look.ink, w, 3) + 18.0;
    let song = match choice {
        Choice::Manual(_, t) => Some(t),
        Choice::Decide(at, Decision::Pick(k)) => job.doubts.get(*at).and_then(|d| d.candidates.get(*k)),
        Choice::Decide(at, Decision::Keep) => job.doubts.get(*at).and_then(|d| job.results.get(d.index)?.track()),
        _ => None,
    };
    if let Some(t) = song {
        let label = format!("{} · {}", t.title, t.artist_line());
        y += pen.lines(pos2(x, y), Align::Min, Role::Artist, &label, pen.look.ink2, w, 4) + 14.0;
    }
    let target = match &job.dest {
        _ if job.review => tr!("phone-set-review-synced").to_owned(),
        Dest::Liked => tr!("phone-set-review-like").to_owned(),
        Dest::Playlist(name) => tr!("phone-set-review-create", name = if name.is_empty() { job.name.as_str() } else { name.as_str() }),
    };
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, &target, pen.look.ink2, w, 6) + 24.0;
    let yes = pen.pill(id.with("yes"), x, y, tr!("phone-set-review-finish"), true).0;
    let cancel = pen.pill(id.with("cancel"), x, y + 60.0, tr!("ui-cancel"), false).0;
    (y + 108.0, yes, cancel)
}

fn list(app: &mut App, pen: &mut Pen, mut y: f32, id: Id) -> (f32, Option<usize>) {
    let mut x = pen.left + M;
    let mut selected = None;
    for (matched, label) in [(false, tr!("transfer-needs-review")), (true, tr!("transfer-matched"))] {
        if x > pen.left + M && x + pen.pill_width(label) > pen.right - M {
            (x, y) = (pen.left + M, y + 56.0);
        }
        let (tap, width) = pen.pill(id.with(matched), x, y, label, app.xfer.show_matched == matched);
        if tap {
            app.xfer.show_matched = matched;
            pen.top_wanted = true;
        }
        x += width + 10.0;
    }
    y += 64.0;
    let matched = app.xfer.show_matched;
    let height = 66.0 * pen.look.text.max(1.0);
    let first = ((pen.screen.top() - y) / height).floor().max(0.0) as usize;
    let count = (pen.screen.height() / height).ceil() as usize + 1;
    let transfer = app.transfer.clone();
    let (total, entries) = {
        let guard = transfer.job.lock().unwrap();
        let Some(j) = guard.as_ref().filter(|j| j.phase == Phase::Review) else { return (y, None) };
        let idx = super::transfer_run::cached(app, j);
        let total = if matched { idx.matched().len() } else { j.doubts.len() };
        let entries = (first..total).take(count).filter_map(|row| {
            let (i, track, choice) = if matched {
                let i = idx.matched()[row];
                (i, i, None)
            } else {
                let d = &j.doubts[row];
                (row, d.index, d.decision)
            };
            Some((row, i, choice, j.tracks.get(track)?.clone()))
        }).collect::<Vec<_>>();
        (total, entries)
    };
    if total == 0 {
        y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("phone-set-review-no-matches"), pen.look.ink3, pen.wide() - 2.0 * M, 3);
    }
    for (line, i, decision, sp) in entries {
        let row = Rect::from_min_size(pos2(pen.left, y + height * line as f32), vec2(pen.wide(), height));
        if !pen.sees(row) {
            continue;
        }
        let tap = pen.tap(id.with((matched, i)), row);
        pen.lit(row, tap.press);
        let mid = row.center().y;
        let img = Rect::from_min_size(pos2(pen.left + M, mid - 24.0), vec2(48.0, 48.0));
        pen.cover(img, &transfer::spotify_thumbs(&sp.art), 14.0);
        let x = img.right() + 14.0;
        let w = pen.right - x - M - 32.0;
        let glyph = match decision { Some(Decision::Skip) => icon::X, Some(_) => icon::CHECK, None => icon::CHEVRON_RIGHT };
        pen.draw_icon(pos2(pen.right - M - 10.0, mid), Icon::Glyph(glyph), 18.0, pen.look.ink2);
        pen.write(pos2(x, mid - 11.0 * pen.look.text), Align::Min, Role::Row, &sp.name, pen.look.ink, w);
        pen.write(pos2(x, mid + 11.0 * pen.look.text), Align::Min, Role::Body, &sp.artist_line(), pen.look.ink3, w);
        if tap.tapped {
            selected = Some(i);
        }
    }
    (y + height * total as f32, selected)
}

fn song(app: &mut App, pen: &mut Pen, mut y: f32, id: Id, job: &Job, at: usize) -> (f32, Option<Choice>) {
    let d = &job.doubts[at];
    let Some(sp) = job.tracks.get(d.index) else { return (y, None) };
    let left = job.doubts.iter().filter(|d| d.decision.is_none()).count();
    let label = tr!("transfer-check-count", count = left);
    let (end, list) = pen.heading(y, id, &label, None, Some(tr!("transfer-all-songs")));
    if list {
        stop_preview(app);
        app.mobile.transfer_review.list = true;
        app.xfer.show_matched = false;
        pen.top_wanted = true;
    }
    let (x, w, look) = (pen.left + M, pen.wide() - 2.0 * M, pen.look.clone());
    let rect = Rect::from_min_size(pos2(x, end), vec2(w, 100.0 * look.text.max(1.0)));
    if pen.sees(rect) {
        pen.raised(rect, 24.0, 0.0);
        let mid = rect.center().y;
        let img = Rect::from_min_size(pos2(x + 14.0, mid - 32.0), vec2(64.0, 64.0));
        pen.cover(img, &transfer::spotify_thumbs(&sp.art), 16.0);
        let (x, room) = (img.right() + 14.0, rect.right() - img.right() - 28.0);
        let mut line = tr!("transfer-on-spotify-index", current = at + 1, total = job.doubts.len());
        if sp.local {
            line.push_str(&format!(" · {}", tr!("transfer-local-file")));
        }
        let mut artist = sp.artist_line();
        if let Some(duration) = sp.duration {
            artist.push_str(&format!(" · {}", fmt_time(duration)));
        }
        pen.write(pos2(x, mid - 24.0 * look.text), Align::Min, Role::Small, &line, look.ink3, room);
        pen.write(pos2(x, mid), Align::Min, Role::Artist, &sp.name, look.ink, room);
        pen.write(pos2(x, mid + 23.0 * look.text), Align::Min, Role::Body, &artist, look.ink2, room);
    }
    y = rect.bottom() + 14.0;
    let original = job.results.get(d.index).and_then(Search::track);
    let current = original.map(|t| d.candidates.iter().position(|c| c.id == t.id).unwrap_or(d.candidates.len()));
    let selected = app.xfer.pick.filter(|(which, _)| *which == at).map(|(_, i)| i)
        .or(match d.decision { Some(Decision::Pick(i)) => Some(i), _ => current });
    if d.loading {
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("transfer-searching-versions"), look.ink2, w, 2) + 10.0;
    } else {
        let mut choice = None;
        let mut buttons = vec![(tr!("transfer-skip-song"), Decision::Skip)];
        match selected {
            Some(k) if Some(k) != current && k < d.candidates.len() => buttons.push((tr!("transfer-use-selected"), Decision::Pick(k))),
            _ if current.is_some() => buttons.push((tr!("transfer-keep-current"), Decision::Keep)),
            _ => {}
        }
        let mut left = x;
        for (i, (name, decision)) in buttons.into_iter().enumerate() {
            if left > x && left + pen.pill_width(name) > pen.right - M {
                (left, y) = (x, y + 56.0);
            }
            let (tapped, width) = pen.pill(id.with(("decide", i)), left, y, name, i != 0);
            if tapped {
                choice = Some(Choice::Decide(at, decision));
            }
            left += width + 10.0;
        }
        y += 62.0;
        if choice.is_some() {
            return (y, choice);
        }
        if settings::row(pen, y, id.with("search"), tr!("transfer-search-youtube"), "") {
            stop_preview(app);
            match_picker::open(app, at, sp);
            return (y, None);
        }
        y += 58.0;
    }
    let original_extra = original.filter(|_| current == Some(d.candidates.len()));
    if d.candidates.is_empty() && original_extra.is_none() && !d.loading {
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("transfer-no-match"), look.ink3, w, 4) + 12.0;
    }
    let choices = original_extra.map(|t| (d.candidates.len(), t)).into_iter().chain(d.candidates.iter().enumerate());
    for (i, t) in choices {
        let row = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 80.0 * look.text.max(1.0)));
        let video = d.videos.get(i).copied().unwrap_or(t.has_video());
        match candidate(app, pen, id.with(("version", i)), row, t, video, current == Some(i), selected == Some(i)) {
            Some(Hit::Play) => preview(app, t.clone()),
            Some(Hit::Select) if !d.loading => {
                app.xfer.pick = Some((at, i));
                pen.top_wanted = true;
            }
            _ => {}
        }
        y = row.bottom();
    }
    let (tap, _) = pen.pill(id.with("rest"), x, y + 18.0, tr!("transfer-keep-rest"), false);
    (y + 66.0, tap.then_some(Choice::Rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doubt(decision: Option<Decision>) -> Doubt {
        Doubt { index: 0, candidates: Vec::new(), videos: Vec::new(), decision, loading: false }
    }

    #[test]
    fn advancing_wraps_and_the_last_pick_needs_confirmation() {
        let mut d = vec![doubt(None), doubt(Some(Decision::Skip)), doubt(None)];
        assert_eq!(next_open(&d, 0), Some(2));
        assert_eq!(next_open(&d, 2), Some(0));
        d[0].decision = Some(Decision::Keep);
        assert_eq!(next_open(&d, 2), None);
    }

    #[test]
    fn back_cancels_the_finish_without_triggering_a_transfer() {
        let mut app = App::for_tests();
        app.go(Page::Transfer);
        app.xfer.reviewing = true;
        app.mobile.transfer_review.confirm = Some(Choice::Rest);
        assert_eq!(screen(&app), 3);
        assert!(back(&mut app));
        assert_eq!(screen(&app), 1);
        assert!(!app.transfer.running());
    }

    #[test]
    fn account_change_drops_the_pending_decision_and_its_preview() {
        let mut app = App::for_tests();
        app.go(Page::Transfer);
        app.logged_in = true;
        app.xfer.seen = Some(Phase::Review);
        app.xfer.reviewing = true;
        app.mobile.transfer_review.epoch = Some(app.backend.api().epoch().wrapping_add(1));
        app.mobile.transfer_review.confirm = Some(Choice::Rest);
        preview(&mut app, Track { id: "two".into(), ..Default::default() });
        update(&mut app);
        assert!(app.mobile.transfer_review.confirm.is_none());
        assert!(!previewing(&app) && !app.xfer.reviewing);
    }

    #[test]
    fn switching_preview_does_not_invalidate_the_next_sequence() {
        let mut app = App::for_tests();
        preview(&mut app, Track { id: "first".into(), ..Default::default() });
        let old = app.audio.status.preview_seq.load(Ordering::Relaxed);
        app.audio.status.preview_audible.store(old, Ordering::Relaxed);
        app.audio.status.previewing.store(true, Ordering::Relaxed);
        preview(&mut app, Track { id: "second".into(), ..Default::default() });
        let next = app.mobile.transfer_review.preview.as_ref().unwrap();
        assert_eq!(next.seq, old.wrapping_add(1));
        assert!(!next.heard);
        stop_preview(&mut app);
    }

    #[test]
    fn a_preview_does_not_replace_the_queue_and_stopping_invalidates_it() {
        let mut app = App::for_tests();
        let t = Track { id: "one".into(), ..Default::default() };
        preview(&mut app, t.clone());
        let seq = app.audio.status.preview_seq.load(Ordering::Relaxed);
        assert!(app.asked().iter().any(|r| matches!(r, Req::HookPreview { track, .. } if track.id == t.id)));
        stop_preview(&mut app);
        assert_ne!(seq, app.audio.status.preview_seq.load(Ordering::Relaxed));
        assert!(app.current().is_none());
    }
}

#[cfg(test)]
impl State {
    pub(super) fn list() -> Self {
        Self { list: true, ..Default::default() }
    }

    pub(super) fn last_pick() -> Self {
        Self { confirm: Some(Choice::Decide(0, Decision::Pick(1))), ..Default::default() }
    }
}
