//! Up next: the line has gone up, and under it are the songs to come. They're dragged into
//! another order by their handle and swiped out of the queue.

use std::collections::HashMap;

use egui::{Align, Color32, Id, Rect, Stroke, pos2, vec2};

use super::super::{Action, App, pages, queue, widgets};
use super::draw;
use super::layout::{AUTO, QUEUE_FOOT, QUEUE_HEAD};
use super::look::{ON, Role};
use super::motion::{Feel, Spring};
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{M, Pen, ROW};
use super::queue_tools;
use crate::model::Track;
use crate::platform::Haptic;
use crate::theme::{self, icon};

/// A song by its id, and which of its copies among those to come.
type Key = (String, usize);

#[derive(Default)]
pub struct Queue {
    remaining: Remaining,
    /// Where the rows are while something moves them; empty while they stand.
    moving: HashMap<Key, Spring>,
    held: Option<Held>,
    /// The copy that opened the song sheet, for Play next.
    pub(super) menu_entry: Option<(usize, queue::Entry)>,
    /// The song playing when the list was last drawn: with another it's back at its top.
    of: Option<String>,
}

#[cfg(test)]
impl Queue {
    pub fn still(&self) -> bool {
        self.moving.is_empty() && self.held.is_none()
    }
}

struct Held {
    /// Its place in the queue, and how far the list was scrolled when it was taken.
    i: usize,
    from: f32,
    /// The row it's over now.
    over: usize,
}

/// The header and the animation keys share one pass over the upcoming songs.
#[derive(Default)]
struct Remaining {
    stamp: Option<(u64, usize)>,
    seconds: u64,
    copies: Vec<usize>,
}

impl Remaining {
    fn refresh(&mut self, q: &mut queue::Queue, start: usize) -> bool {
        let stamp = Some((q.revision, start));
        if self.stamp == stamp && self.copies.len() == q.entries.len().saturating_sub(start) {
            return false;
        }
        self.stamp = stamp;
        self.seconds = 0;
        self.copies.clear();
        queue_tools::sync(q);
        let mut counts = HashMap::new();
        for entry in q.entries.iter().skip(start) {
            self.seconds += u64::from(entry.track.duration.unwrap_or_default());
            let count = counts.entry(entry.track.id.as_str()).or_insert(0);
            self.copies.push(*count);
            *count += 1;
        }
        true
    }

    fn key(&self, entries: &[queue::Entry], start: usize, i: usize) -> Key {
        (entries[i].track.id.clone(), self.copies[i - start])
    }
}

fn transport(app: &App) -> bool {
    !app.jam.active() || (super::jam_room::ready(&app.jam) && !app.jam.guest_without_control())
}

pub fn show(app: &mut App, pen: &mut Pen, song: &Track, line: f32) {
    let (id, look) = (Id::unique("m-upnext"), pen.look.clone());
    let (x, right) = (pen.left + M, pen.right - M);
    // What plays, on what's left of its cover.
    let w = pen.wide() - M - if super::dock::places(pen).compact { 222.0 } else { 124.0 };
    let role = if pen.text(Role::Title, &song.title, look.ink, f32::INFINITY).size().x <= w { Role::Title } else { Role::Heading };
    pen.write(pos2(x, line - 60.0), Align::Min, role, &song.title, look.ink, w);
    pen.write(pos2(x, line - 35.0), Align::Min, Role::Body, &song.artist_line(), look.ink2, w);
    let at = pos2(pen.right - 88.0, line - 48.0);
    let skip = at + vec2(54.0, 0.0);
    if transport(app) {
        let on = app.playing() || app.buffering;
        let go = pen.button(id.with("play"), Rect::from_center_size(at, vec2(52.0, 52.0)), false, super::parts::play_label(on));
        draw::halo(pen.ui.painter(), at, 30.0, 0.5 * go.press);
        pen.play_mark(id.with("play"), at, 11.0 * (1.0 - 0.1 * go.press), on, look.ink);
        if app.buffering {
            super::dock::ring(pen, at, 19.0);
        }
        if go.tapped {
            super::haptic::play(Haptic::On);
            super::dock::toggle(app);
        }
        if pen.skip(id.with("next"), skip, 8.5, true, look.ink) {
            app.next();
        }
    } else {
        pen.play_glyph(at, 11.0, app.playing(), look.ink3);
        widgets::icon_at(pen.ui, skip, icon::SKIP_FORWARD, 20.0, look.ink3);
    }

    let start = app.queue.index.map_or(0, |i| i + 1);
    let n = app.queue.entries.len().saturating_sub(start);
    if app.mobile.queue.remaining.refresh(&mut app.queue, start) {
        app.mobile.queue.held = None;
    }
    let mut info: Vec<String> = app.playing_from().map(|(_, name, _)| name).into_iter().collect();
    if n > 0 {
        info.push(tr!("status-songs", count = n));
        let secs = app.mobile.queue.remaining.seconds;
        if secs > 0 {
            info.push(pages::collection_duration(secs));
        }
    }
    let foot = pen.screen.bottom() - pen.bottom;
    let compact = super::dock::places(pen).compact;
    let end = if compact { pen.left + pen.wide() * 0.44 } else { right };
    let auto = Rect::from_min_size(pos2(x, foot - AUTO - 10.0), vec2(end - x, AUTO));
    let head = line + 48.0;
    // A window too short for the heading has its two buttons beside the song's.
    let beside = (compact && auto.top() < head + 42.0).then(|| pos2(pen.right - 144.0, line - 48.0));
    queue_tools::head(app, pen, id, Rect::from_x_y_ranges(x..=end, head..=head), beside, &info.join(" \u{2022} "));
    let view = if compact {
        Rect::from_min_max(pos2(end, line + 28.0), pos2(pen.right, foot))
    } else {
        Rect::from_min_max(pos2(pen.left, line + QUEUE_HEAD), pos2(pen.right, foot - QUEUE_FOOT))
    };
    if n == 0 {
        pen.write(view.center(), Align::Center, Role::Body, tr!("ui-empty-queue"), look.ink3, view.width() - 80.0);
    } else {
        list(app, pen, id, view, start, n);
    }
    queue_tools::foot(app, pen, id, auto);
}

fn list(app: &mut App, pen: &mut Pen, id: Id, view: Rect, start: usize, n: usize) {
    let (ctx, look) = (pen.ui.ctx().clone(), pen.look.clone());
    let mut q = std::mem::take(&mut app.mobile.queue);
    let playing = app.current_id().map(str::to_owned);
    if q.of != playing {
        if q.of.is_some() {
            pen.touch.to_top(id);
        }
        q.of = playing;
    }
    let mut at = pen.touch.roll(&ctx, id, view, 1, false, Some(n as f32 * ROW + 6.0), 0.0);
    let opacity = pen.ui.opacity();
    let whole = pen.ui.clip_rect();
    pen.ui.set_clip_rect(view.intersect(whole));

    // The row in the finger: where it is, and which one it would be.
    let rows = id.with((app.queue.revision, start));
    let grip = |i: usize| rows.with(("grip", i));
    let row = |i: usize| rows.with(("row", i));
    let mut action = None;
    let mut dropped = false;
    let first = (at / ROW).floor().max(0.0) as usize;
    let last = (((at + view.height()) / ROW).ceil().max(0.0) as usize).min(n);
    let entries = &app.queue.entries;
    let picking = app.queue.sel.on;
    let movable = !picking && queue_tools::editable(app);
    let can_jump = transport(app);
    if !movable {
        q.held = None;
    } else if q.held.is_none() && let Some(j) = (first..last).find(|j| pen.touch.drag(grip(start + j)).is_some()) {
        super::haptic::play(Haptic::Lift);
        q.held = Some(Held { i: start + j, from: at, over: j });
    }
    let mut lifted = None;
    if let Some(h) = &mut q.held {
        // The song playing ended meanwhile, and the queue with it moved on.
        match pen.touch.drag(grip(h.i)).filter(|_| h.i >= start && h.i < start + n) {
            None => q.held = None,
            Some(d) => {
                // At the ends of the view the list goes by under it.
                let dt = ctx.input(|i| i.stable_dt).min(0.1);
                let past = (d.at.y - view.bottom() + 50.0).max(0.0) - (view.top() + 50.0 - d.at.y).max(0.0);
                let before = at;
                at = pen.touch.nudge(id, past.clamp(-60.0, 60.0) * 12.0 * dt, view.height());
                if at != before {
                    need(&ctx, Need::Next, "queue");
                }
                let y = ((h.i - start) as f32 * ROW + d.moved.y + at - h.from).clamp(-0.3 * ROW, (n as f32 - 0.7) * ROW);
                let over = ((y / ROW).round().max(0.0) as usize).min(n - 1);
                if std::mem::replace(&mut h.over, over) != over {
                    super::haptic::play(Haptic::Step);
                }
                lifted = Some((h.i, y));
                dropped = d.let_go.is_some();
            }
        }
    }
    let over = q.held.as_ref().map(|h| h.over);
    let swiped = (first..last).any(|j| pen.touch.drag(row(start + j)).is_some());
    let active = lifted.is_some() || swiped || !q.moving.is_empty();
    let mut still = true;
    let dt = ctx.input(|i| i.stable_dt) * theme::anim_speed();
    for j in first..last {
        let i = start + j;
        if lifted.is_some_and(|(held, _)| held == i) {
            continue;
        }
        let mut y = j as f32 * ROW;
        // They make way for the one in the finger.
        if let (Some((held, _)), Some(over)) = (lifted, over) {
            let held = held - start;
            y += if held < j && j <= over { -ROW } else if over <= j && j < held { ROW } else { 0.0 };
        }
        if active {
            let s = q.moving.entry(q.remaining.key(entries, start, i)).or_insert(Spring { x: y, v: 0.0 });
            if theme::anim_off() {
                *s = Spring { x: y, v: 0.0 };
            } else if s.x != y {
                s.step(y, Feel::LINE, dt);
                still &= s.rest(y, 0.4);
            }
            y = s.x;
        }
        let rect = Rect::from_min_size(pos2(view.left(), view.top() + y - at), vec2(view.width(), ROW));
        let track = &entries[i].track;
        // To the left it leaves the queue.
        let mut aside = 0.0;
        if movable && let Some(d) = pen.touch.drag(row(i)) {
            aside = if d.moved.x < 0.0 { d.moved.x } else { d.moved.x * 0.15 };
            if let Some(v) = d.let_go {
                need(&ctx, Need::Next, "row");
                if !pen.touch.taken && aside + v.x * 0.12 < -0.38 * view.width() {
                    super::haptic::play(Haptic::Reject);
                    action = Some(Action::QueueRemove(i));
                } else {
                    pen.touch.kick(row(i).with("aside"), aside);
                }
            }
        } else {
            aside += pen.touch.spring(&ctx, row(i).with("aside"), 0.0, 0.0, Feel::QUICK);
        }
        if aside < 0.0 {
            let k = (-aside / (0.38 * view.width())).clamp(0.0, 1.0);
            pen.ui.painter().rect_filled(rect.shrink2(vec2(0.0, 1.0)), 0.0, theme::lerp_color(look.ground, Color32::from_rgb(0x4a, 0x16, 0x1c), k));
            let mark = theme::lerp_color(look.ink3, look.ink, k);
            widgets::icon_at(pen.ui, pos2(rect.right() - 30.0, rect.center().y), icon::X, 20.0, mark);
            if aside < -150.0 {
                pen.write(pos2(rect.right() - 52.0, rect.center().y), Align::Max, Role::Small, tr!("ui-remove"), mark, 90.0);
            }
            pen.ui.painter().rect_filled(rect.translate(vec2(aside, 0.0)), 0.0, look.ground);
        }
        let moved = rect.translate(vec2(aside, 0.0));
        let target = if movable { rect.with_max_x(rect.right() - 60.0) } else { rect };
        let tap = pen.press(row(i).with(("tap", picking, &track.id)), target, !picking);
        if movable {
            pen.touch.zone(row(i), rect.intersect(view), 1, Kind::Swipe);
            pen.touch.zone(grip(i), rect.with_min_x(rect.right() - 56.0).intersect(view), 1, Kind::Handle);
        }
        pen.lit(moved, tap.press);
        if picking && tap.tapped {
            app.queue.sel.pick(i, false);
            super::haptic::play(Haptic::Step);
        } else if tap.tapped && can_jump {
            action = Some(Action::QueueJump(i));
        } else if tap.held {
            q.menu_entry = Some((i, entries[i].clone()));
            pen.menu = Some(track.clone());
        }
        one(pen, moved, &entries[i], app.queue.is_mixed(&track.id), movable);
        if picking {
            queue_tools::check(pen, pos2(moved.right() - 30.0, moved.center().y), app.queue.sel.rows.contains(&i), tap.press);
        }
    }
    if let Some((i, y)) = lifted {
        let up = pen.touch.spring(&ctx, id.with("lift"), if dropped { 0.0 } else { 1.0 }, 0.0, Feel::QUICK);
        let rect = Rect::from_min_size(pos2(view.left(), view.top() + y - at), vec2(view.width(), ROW));
        let card = rect.shrink2(vec2(8.0, 1.0));
        let fill = theme::lerp_color(look.ground, look.raised_hi, up);
        pen.ui.painter().add(egui::Shape::convex_polygon(widgets::squircle(card, 20.0), fill, Stroke::new(1.0, theme::with_alpha(Color32::WHITE, 0.14 * up))));
        one(pen, rect, &entries[i], app.queue.is_mixed(&entries[i].track.id), true);
        if dropped && let Some(h) = q.held.take() {
            let (from, e) = (i - start, &entries[i]);
            q.moving.insert(q.remaining.key(entries, start, i), Spring { x: y, v: 0.0 });
            if h.over != from && !pen.touch.taken {
                let gap = start + h.over + usize::from(h.over > from);
                action = Some(Action::QueueMove { from: i, gap, id: e.track.id.clone(), entry: e.jam_id().map(str::to_owned) });
            }
            need(&ctx, Need::Next, "queue");
        }
    } else if active {
        if still && !swiped {
            q.moving.clear();
        }
        pen.touch.spring(&ctx, id.with("lift"), 0.0, 0.0, Feel::QUICK);
    }
    if !still {
        need(&ctx, Need::Next, "queue");
    }
    pen.ui.set_clip_rect(whole);
    // The rows go into the dark at both ends.
    let p = pen.ui.painter();
    let none = theme::with_alpha(look.ground, 0.0);
    super::super::shell::smooth_vgradient(p, view.with_max_y(view.top() + 14.0), theme::with_alpha(look.ground, (at / 14.0).clamp(0.0, 1.0)), none);
    super::super::shell::smooth_vgradient(p, view.with_min_y(view.bottom() - 30.0), none, look.ground);
    pen.ui.set_opacity(opacity);
    app.mobile.queue = q;
    if let Some(action) = action {
        app.apply(action);
        need(&ctx, Need::Next, "queue");
    }
}

/// A song's row with its handle.
fn one(pen: &Pen, rect: Rect, entry: &queue::Entry, mixed: bool, grip: bool) {
    let t = &entry.track;
    let (look, mid) = (&pen.look, rect.center().y);
    let pic = Rect::from_min_size(pos2(rect.left() + M, mid - 24.0), vec2(48.0, 48.0));
    widgets::paint_song_cover(pen.ui, pic, t, 14.0);
    let (x, w) = (pic.right() + 14.0, rect.width() - 48.0 - 14.0 - M - 60.0);
    pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, &t.title, look.ink, w);
    let added = match entry.jam.as_ref().and_then(|j| j.by.as_deref()) {
        Some(name) => Some(tr!("player-added-by", name = name)),
        None => mixed.then(|| tr!("settings-smart-shuffle").to_owned()),
    };
    let label = added.map_or(0.0, |label| {
        pen.write(pos2(x, mid + 11.0), Align::Min, Role::Small, &label, ON, w * 0.6).width() + 8.0
    });
    pen.write(pos2(x + label, mid + 11.0), Align::Min, Role::Body, &t.artist_line(), look.ink3, w - label);
    if !grip {
        return;
    }
    let at = pos2(rect.right() - 30.0, mid);
    for dy in [-3.5, 3.5] {
        pen.ui.painter().hline(at.x - 9.0..=at.x + 9.0, at.y + dy, Stroke::new(1.6, look.ink3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_thousand_rows_are_scanned_once_per_order_or_position() {
        let mut q = queue::Queue::new(queue::Repeat::Off);
        let tracks: Vec<Track> = (0..10_000).map(|i| Track {
            id: (i % 2).to_string(), duration: Some(60), ..Default::default()
        }).collect();
        let fill = queue::QueueFill { id: "list".into(), load: 1, ran_out: false };
        assert!(q.replace(tracks, 0, Some(fill)));
        let mut cache = Remaining::default();
        assert!(cache.refresh(&mut q, 1));
        assert_eq!(cache.seconds, 9_999 * 60);
        q.sel.start();
        q.sel.rows = (1..10_000).collect();
        for _ in 0..60 {
            assert!(!cache.refresh(&mut q, 1));
            assert_eq!(cache.key(&q.entries, 1, 9_999), ("1".into(), 4_999));
        }
        assert!(q.move_track(9_998, 1));
        assert!(cache.refresh(&mut q, 1));
        assert_eq!(cache.key(&q.entries, 1, 1), ("0".into(), 0));
        let more = Track { id: "2".into(), duration: Some(90), ..Default::default() };
        assert!(q.fill_from("list", 1, vec![more], false, true).is_some());
        assert!(cache.refresh(&mut q, 1));
        assert_eq!(cache.seconds, 9_999 * 60 + 90);
        assert!(q.advance());
        assert!(cache.refresh(&mut q, 2));
        assert!(!q.sel.rows.contains(&1));
        assert_eq!(cache.seconds, 9_998 * 60 + 90);
        q.toggle_shuffle();
        assert!(cache.refresh(&mut q, 1));
    }
}
