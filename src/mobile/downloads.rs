//! The songs that are on the phone, and those on their way. They play without the net and
//! without a sign-in.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, pages};
use super::list::arc;
use super::look::Role;
use super::parts::{Icon, M, Pen, ROW};
use super::{offline, settings};
use crate::theme::icon;

/// A list that's being downloaded.
const RUN: f32 = 72.0;

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    if let Some(end) = offline::draw(app, pen, at) {
        return end;
    }
    let (id, look) = (Id::unique("m-downloads"), pen.look.clone());
    let mut y = settings::head(app, pen, id, at, tr!("settings-downloads"));
    for (i, r) in app.download_runs.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), RUN));
        y += RUN;
        if !pen.sees(rect) {
            continue;
        }
        let mid = rect.center().y;
        let pic = Rect::from_min_size(pos2(rect.left() + M, mid - 28.0), vec2(56.0, 56.0));
        pen.cover(pic, pages::run_thumbs(app, &r.key), 16.0);
        let (x, w) = (pic.right() + 14.0, rect.width() - 56.0 - 14.0 - 2.0 * M - 44.0);
        let title = if r.title.is_empty() { tr!("ui-selected-songs") } else { &r.title };
        let how = if r.cancelled { tr!("ui-stopping").to_owned() } else { tr!("ui-download-count-progress", done = r.done, total = r.total) };
        pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, title, look.ink, w);
        pen.write(pos2(x, mid + 11.0), Align::Min, Role::Body, &how, look.ink3, w);
        let at = pos2(rect.right() - 36.0, mid);
        arc(pen, at, 1.0, look.rule);
        if !r.cancelled {
            arc(pen, at, (r.done as f32 / r.total.max(1) as f32).clamp(0.02, 1.0), look.ink);
            if pen.icon(id.with(("stop", i)), at, Icon::Glyph(icon::X), 14.0, look.ink) {
                pen.acts.push(Action::CancelDownload(r.key.clone()));
            }
        }
    }
    y = offline::shelf(app, pen, y);
    let songs: Vec<_> = app.downloads.iter().flatten().filter(|t| pen.shows(t)).collect();
    if songs.is_empty() {
        if app.downloads.is_none() && app.mobile.reading.is_some() {
            return pen.waiting(y, 3);
        }
        if app.download_runs.is_empty() {
            pen.nothing(y, id, tr!("phone-no-downloads"), tr!("phone-no-downloads-why"), None);
            y += 200.0;
        }
        return y;
    }
    let queue = || songs.iter().copied().cloned().collect();
    let secs: u64 = songs.iter().filter_map(|t| t.duration).map(u64::from).sum();
    let count = tr!("status-songs", count = songs.len());
    let info = if secs > 0 { format!("{count} \u{2022} {}", pages::collection_duration(secs)) } else { count };
    let mid = y + 30.0;
    pen.write(pos2(pen.left + M, mid), Align::Min, Role::Body, &info, look.ink3, pen.wide() - 170.0);
    let disc = pos2(pen.right - M - 26.0, mid);
    if pen.disc(id.with("play"), disc, 25.0, false) {
        pen.acts.push(Action::Play(queue(), 0));
    }
    if pen.icon(id.with("shuffle"), disc - vec2(60.0, 0.0), Icon::Glyph(icon::SHUFFLE), 22.0, look.ink) {
        pen.acts.push(Action::Shuffle(queue()));
    }
    y += 70.0;
    pen.mark_here = false;
    // Only the rows on the screen, however many there are.
    let first = ((pen.screen.top() - y) / ROW).floor().max(0.0) as usize;
    for (i, t) in songs.iter().enumerate().skip(first) {
        let top = y + i as f32 * ROW;
        if top > pen.screen.bottom() {
            break;
        }
        let down = pen.rise(i - first);
        if pen.song(Rect::from_min_size(pos2(pen.left, top + down), vec2(pen.wide(), ROW)), id.with((i, &t.id)), t, None) {
            pen.acts.push(Action::Play(queue(), i));
        }
    }
    pen.settle();
    pen.mark_here = true;
    y + songs.len() as f32 * ROW
}
