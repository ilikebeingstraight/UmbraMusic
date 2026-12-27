//! The line and what goes by it: the small player and the tabs, and the way up to the full
//! player. All of it is worked out from one number, `rise`, so a pull, a tap and Back agree.

use egui::{Align, Id, Rect, Stroke, pos2, vec2};

use super::super::{Action, App, NpTab, fmt_time, shell, widgets};
use super::draw::{self, Horizon};
use super::layout::{self, Places, Room, SAG};
use super::look::Role;
use super::motion::{Feel, Spring};
use super::nav::{self, Tab};
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{M, Pen};
use super::player;
use crate::platform::Haptic;
use crate::theme::{self, icon};

/// Seek track's distance from the sides.
pub const TRACK: f32 = 28.0;
pub fn places(pen: &Pen) -> Places {
    layout::places(room(pen))
}

pub fn room(pen: &Pen) -> Room {
    Room { w: pen.screen.width(), h: pen.screen.height(), top: pen.top, bottom: pen.bottom }
}

/// How far the song is, and how long it is, in seconds.
pub fn progress(app: &App) -> (f32, f32) {
    let status = &app.audio.status;
    let total = status.duration().map(|d| d.as_secs_f32()).filter(|d| *d > 0.0).or(app.current().and_then(|t| t.duration).map(|d| d as f32)).unwrap_or(0.0);
    let at = app.seek_drag.or(app.mobile.landing.as_ref().map(|(_, to, _)| *to)).unwrap_or_else(|| heard(app));
    (at.clamp(0.0, total.max(0.0)), total)
}

fn heard(app: &App) -> f32 {
    app.audio.status.position_smooth().as_secs_f32()
}

/// One step of `s` towards `to`, unless a finger has it. Whether it's there.
fn follow(s: &mut Spring, to: f32, pen: &Pen) -> bool {
    if s.x != to || s.v != 0.0 {
        if theme::anim_off() {
            *s = Spring { x: to, v: 0.0 };
        } else {
            s.step(to, Feel::LINE, pen.ui.input(|i| i.stable_dt) * theme::anim_speed());
            if !s.rest(to, 0.001) {
                need(pen.ui.ctx(), Need::Next, "rise");
                return false;
            }
        }
    }
    true
}

/// Moves the line between the full player and its panels, by the finger or on its own: up for
/// the songs to come, down for the lyrics.
fn panel(app: &mut App, pen: &mut Pen, p: &Places, t: f32) -> f32 {
    let (lift, fold) = (Id::unique("m-lift"), Id::unique("m-fold"));
    let to = match app.np_tab {
        NpTab::Lyrics => 1.0,
        NpTab::UpNext => -1.0,
        _ => 0.0,
    };
    let s = &mut app.mobile.panel;
    if let Some(d) = pen.touch.drag(lift).or(pen.touch.drag(fold)) {
        // From the lyrics it comes up to the player; from there on up to the queue.
        let (way, side, tab) = if to > 0.0 { (p.lyrics - p.player, 1.0, NpTab::Lyrics) } else { (p.player - p.queue, -1.0, NpTab::UpNext) };
        let way = way.max(64.0);
        s.x = side * (side * (s.x + d.by.y / way)).clamp(0.0, 1.0);
        if let Some(v) = d.let_go {
            need(pen.ui.ctx(), Need::Next, "panel");
            s.v = v.y / way;
            let tab = if layout::stop(side * s.x, side * s.v) > 0.5 { tab } else { NpTab::Art };
            if tab != app.np_tab && !pen.touch.taken {
                super::haptic::play(Haptic::Past);
                app.np_tab = tab;
            }
        }
    } else if follow(s, to, pen) {
        app.mobile.panel_was = app.np_tab;
    }
    if t >= 0.98 {
        match app.np_tab {
            NpTab::UpNext => pen.touch.zone(fold, pen.screen, 1, Kind::Pull { up: false, down: true }),
            _ => pen.touch.zone(lift, pen.screen, 1, Kind::Pull { up: true, down: false }),
        }
    }
    app.mobile.panel.x
}

/// Moves the player by the finger or on its own. 0 the small one, 1 the full one.
fn rise(app: &mut App, pen: &mut Pen, p: &Places) -> f32 {
    let song = app.current().is_some();
    if !song && app.np_open {
        app.np_open = false;
    }
    let (up, down) = (Id::unique("m-up"), Id::unique("m-down"));
    let way = (p.dock - p.player).max(64.0);
    let now = app.mobile.rise.x;
    let drag = pen.touch.drag(up).or(pen.touch.drag(down));
    let s = &mut app.mobile.rise;
    if let Some(d) = drag {
        s.x = (s.x - d.by.y / way).clamp(0.0, 1.0);
        if let Some(v) = d.let_go {
            need(pen.ui.ctx(), Need::Next, "rise");
            s.v = -v.y / way;
            let open = if pen.touch.taken { app.np_open } else { layout::stop(s.x, s.v) > 0.5 };
            if open != app.np_open {
                super::haptic::play(Haptic::Past);
            }
            app.set_np_open(open);
        }
    } else if follow(s, f32::from(u8::from(app.np_open)), pen) && !app.np_open {
        // The next time it opens on its cover.
        (app.np_tab, app.mobile.panel_was, app.mobile.panel) = (NpTab::Art, NpTab::Art, Spring::default());
    }
    let t = app.mobile.rise.x;
    // Where a finger may take it. The page under it gets none of what lands here.
    pen.layer = 1;
    let line = layout::apex(p, f32::from(u8::from(song)), t, 0.0);
    let under = if now > 0.02 { pen.screen } else { Rect::from_min_max(pos2(pen.screen.left(), line + if song { 0.0 } else { 14.0 }), pen.screen.max) };
    pen.ui.interact(under, Id::unique("m-dock"), egui::Sense::click());
    if now > 0.02 {
        // Up next is folded away first.
        if t < 0.98 || app.np_tab != NpTab::UpNext {
            pen.touch.zone(down, under, 1, Kind::Pull { up: t < 0.98, down: true });
        }
    } else {
        pen.touch.zone(up, under, 1, Kind::Pull { up: song, down: false });
    }
    t
}

pub fn show(app: &mut App, pen: &mut Pen) {
    let p = places(pen);
    let song = app.playing_track().cloned();
    let ctx = pen.ui.ctx().clone();
    if let Some(t) = &song {
        app.mobile.covers.update(pen, t, app.queue.index);
    } else {
        app.mobile.covers = player::Covers::default();
    }
    let t = rise(app, pen, &p).clamp(0.0, 1.0);
    let u = if t > 0.0 { panel(app, pen, &p, t).clamp(-1.0, 1.0) } else { 0.0 };
    let lit = pen.touch.glide(&ctx, Id::unique("m-lit"), if song.is_some() { 1.0 } else { 0.0 }, Feel::LINE);
    let y = pen.screen.top() + layout::apex(&p, lit, t, u);
    seek(app, pen, y, t);
    let look = pen.look.clone();
    let full = pen.screen;
    let painter = pen.ui.painter().clone();
    // The page sinks into the dark before the line, so no row is cut by it.
    let sink = Rect::from_min_max(pos2(full.left(), y - 110.0), pos2(full.right(), y + SAG));
    shell::smooth_vgradient(&painter, sink, theme::with_alpha(look.ground, 0.0), theme::with_alpha(look.ground, 0.86));
    if t > 0.0 {
        player::sky(app, pen, y, t, u);
    }
    let playing = app.playing();
    let glow = pen.touch.glide(&ctx, Id::unique("m-glow"), if playing { 0.78 } else { 0.34 }, Feel::SOFT);
    let (at, total) = progress(app);
    let (left, right) = (full.left() + TRACK, full.right() - TRACK);
    let shine = app.mobile.light.as_ref().filter(|_| song.is_some() && !app.flat_bg).map(|(_, tex)| (tex.id(), Rect::from_min_max(pos2(0.0, 0.55), pos2(1.0, 0.95)), glow * (1.0 - 0.9 * t)));
    let grab = pen.touch.spring(&ctx, Id::unique("m-grab"), if app.seek_drag.is_some() { 1.0 } else { 0.0 }, 0.0, Feel::QUICK);
    let line = Horizon {
        y,
        sag: SAG,
        track: song.as_ref().map(|_| (left, right, if total > 0.0 { at / total } else { 0.0 })),
        glow: shine,
        lift: 112.0,
        line: egui::lerp(1.6..=2.2, t) + 1.2 * grab,
        sun: egui::lerp(3.0..=4.6, (glow - 0.34) / 0.44) + 1.2 * t + 4.4 * if app.seek_knob_always && total > 0.0 { 1.0 } else { grab },
        ground: look.ground,
    };
    line.paint(&painter, full);
    super::repeat::markers(app, pen, &line, total);
    if let Some(song) = &song {
        // The next pixel of the line, or the next second under it.
        if playing && total > 0.0 && app.seek_drag.is_none() {
            let step = (total / (right - left) / app.audio.status.speed().max(0.1)).clamp(0.25, 1.0);
            need(&ctx, Need::In(std::time::Duration::from_secs_f32(if t > 0.5 { step.min(0.5) } else { step })), "line");
        }
        small(app, pen, song, y, t);
    }
    tabs(app, pen, &p, t);
    if t > 0.0 {
        player::front(app, pen, &p, y, t, u);
    }
    // Up next has the line out of sight.
    if song.is_some() && u > -0.5 {
        super::visualizer::paint(app, pen, &line, t, u, grab);
        super::timeline::paint(app, pen, &line, total, t, u, grab);
        time(app, pen, &line, total);
    }
}

fn seek_id() -> Id {
    Id::unique("m-seek")
}

/// The line seeks wherever it stands. On the player it's a finger's from the moment it's touched;
/// under a page the finger has to go along it, rest on it or tap it, for rows end above it and the
/// small player begins below.
fn seek(app: &mut App, pen: &mut Pen, y: f32, t: f32) {
    let (id, full) = (seek_id(), pen.screen);
    let (_, total) = progress(app);
    let band = |over: f32, under: f32| Rect::from_min_max(pos2(full.left(), y - over), pos2(full.right(), y + under));
    let ready = total > 0.0 && app.current().is_some() && (!app.buffering || app.audio.status.loaded(app.generation));
    if ready && t <= 0.0 {
        pen.touch.zone(id, band(layout::REACH, layout::REACH), 1, Kind::Rail { sag: SAG });
    } else if ready && t > 0.45 {
        // Keep the duration toggle clear of the seek handle on short screens.
        let edge = full.right() - 96.0;
        pen.touch.zone(id, band(24.0, 26.0).with_max_x(edge), 1, Kind::Handle);
        pen.touch.zone(id, band(24.0, 18.0).with_min_x(edge), 1, Kind::Handle);
    }
    // The player takes a moment to get there: the sun waits for it where it was let go.
    if app.mobile.landing.as_ref().is_some_and(|(of, to, until)| of.as_deref() != app.current_id() || pen.now > *until || (heard(app) - to).abs() < 1.0) {
        app.mobile.landing = None;
    }
    let Some(d) = pen.touch.drag(id) else {
        app.seek_drag = None;
        if !pen.touch.waiting_on_rail() {
            app.mobile.seeking = None;
        } else if app.mobile.seeking.is_none() {
            app.mobile.seeking = app.current_id().map(str::to_owned);
        }
        return;
    };
    if app.mobile.seeking.is_none() && !pen.touch.taken {
        app.mobile.seeking = app.current_id().map(str::to_owned);
    }
    // A track change can briefly leave the duration unknown. Keep the original id until lift.
    let same = app.mobile.seeking.as_deref() == app.current_id();
    let to = (same && ready && !pen.touch.taken).then(|| part(pen, d.at.x) * total);
    if to.is_some() && app.seek_drag.is_none() {
        super::haptic::play(Haptic::Step);
    }
    app.seek_drag = to.filter(|_| d.let_go.is_none());
    if let Some(to) = to {
        app.mobile.sought = to;
        if d.let_go.is_some() {
            seek_to(app, pen, to);
        }
    }
    if d.let_go.is_some() {
        app.mobile.seeking = None;
    }
}

fn seek_to(app: &mut App, pen: &mut Pen, to: f32) {
    if app.jam.guest_without_control() {
        app.toast(tr!("jam-host-only-playback"));
        return;
    }
    pen.touch.kick(Id::unique("m-grab"), 1.0);
    app.mobile.landing = Some((app.current_id().map(str::to_owned), to, pen.now + 0.8));
    need(pen.ui.ctx(), Need::In(std::time::Duration::from_millis(850)), "landing");
    // Commit before a track change in the next frame can redirect it.
    app.apply(Action::Seek(to));
}

/// The time it would be, over the finger that has the line.
fn time(app: &App, pen: &mut Pen, line: &Horizon, total: f32) {
    let ctx = pen.ui.ctx().clone();
    let k = pen.touch.spring(&ctx, seek_id().with("time"), if app.seek_drag.is_some() { 1.0 } else { 0.0 }, 0.0, Feel::QUICK).clamp(0.0, 1.0);
    if k <= 0.0 {
        return;
    }
    let (full, look, to) = (pen.screen, pen.look.clone(), app.mobile.sought);
    let now = pen.text(Role::Title, &fmt_time(to as u32), look.ink, 160.0);
    let of = pen.text(Role::Body, &format!("/ {}", fmt_time(total as u32)), look.ink2, 100.0);
    let size = vec2(now.size().x + of.size().x + 8.0 + 36.0, 46.0);
    let x = egui::lerp(full.left() + TRACK..=full.right() - TRACK, if total > 0.0 { to / total } else { 0.0 });
    let half = (size.x / 2.0 + 12.0).min(full.width() / 2.0);
    let mid = pos2(x.min(full.right() - half).max(full.left() + half), line.at(full, x) - 62.0 + 10.0 * (1.0 - k));
    let rect = Rect::from_center_size(mid, size);
    pen.ui.set_opacity(k);
    pen.raised(rect, 21.0, 1.0);
    let (x, foot) = (rect.left() + 18.0, mid.y + now.size().y / 2.0);
    // The small one stands on the same line as the large one.
    pen.ui.painter().galley(pos2(x + now.size().x + 8.0, foot - 4.0 - of.size().y), of, look.ink3);
    pen.ui.painter().galley(pos2(x, mid.y - now.size().y / 2.0), now, look.ink);
    pen.settle();
}

/// How far along the line `x` is, 0 to 1.
fn part(pen: &Pen, x: f32) -> f32 {
    let (left, right) = (pen.screen.left() + TRACK, pen.screen.right() - TRACK);
    ((x - left) / (right - left)).clamp(0.0, 1.0)
}

/// The small player: tap or pull it up for the full one, sideways for the song before or after.
fn small(app: &mut App, pen: &mut Pen, song: &crate::model::Track, line: f32, t: f32) {
    let k = 1.0 - draw::smooth(0.0, 0.43, t);
    let mid = line + layout::SMALL;
    let cover = Rect::from_center_size(pos2(pen.screen.left() + M + 23.0, mid), vec2(46.0, 46.0));
    if k <= 0.0 {
        return;
    }
    let look = pen.look.clone();
    let id = Id::unique("m-small");
    let area = Rect::from_min_max(pos2(pen.screen.left(), line + 6.0), pos2(pen.screen.right(), line + layout::DOCK - layout::ROW));
    let (play, next) = (pos2(pen.screen.right() - 92.0, mid), pos2(pen.screen.right() - 40.0, mid));
    let tap = pen.button(id, area, true, &song.title);
    pen.touch.zone(id, area, 1, Kind::Swipe);
    // Sideways its words go with the finger; far or fast enough, so does the song.
    let mut aside = 0.0;
    if let Some(d) = pen.touch.drag(id) {
        aside = d.moved.x;
        if let Some(v) = d.let_go {
            let far = aside + v.x * 0.12;
            if far.abs() > 90.0 && !pen.touch.taken && player::neighbour(app, -far.signum()).is_some() {
                super::haptic::play(Haptic::Past);
                if far < 0.0 { app.next() } else if let Some(i) = app.queue.neighbour(false, &app.hidden_tracks) { app.apply(Action::QueueJump(i)) }
                pen.touch.kick(id.with("aside"), -far.signum() * 145.0);
            } else {
                pen.touch.release(id.with("aside"), aside, v.x);
            }
        }
    } else {
        let ctx = pen.ui.ctx().clone();
        aside += pen.touch.spring(&ctx, id.with("aside"), 0.0, 0.0, Feel::QUICK);
    }
    let words = Rect::from_min_max(pos2(cover.right() + 14.0, area.top()), pos2(play.x - 28.0, area.bottom()));
    let gone = k * (1.0 - aside.abs() / 170.0).clamp(0.0, 1.0);
    pen.ui.set_opacity(gone);
    let whole = pen.ui.clip_rect();
    pen.ui.set_clip_rect(words.expand2(vec2(6.0, 0.0)));
    let (x, w) = (words.left() + aside * 0.6, words.width());
    pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, &song.title, look.ink, w);
    pen.write(pos2(x, mid + 11.0), Align::Min, Role::Body, &song.artist_line(), look.ink3, w);
    pen.ui.set_clip_rect(whole);
    pen.ui.set_opacity(k);
    // Once it's on its way up the player draws the cover.
    if t <= 0.0 {
        app.mobile.covers.small(pen, cover.shrink(1.5 * tap.press), song);
    }
    let go = pen.button(id.with("play"), Rect::from_center_size(play, vec2(52.0, 48.0)), false, super::parts::play_label(app.playing() || app.buffering));
    draw::halo(pen.ui.painter(), play, 30.0, 0.5 * go.press);
    pen.play_mark(id.with("play"), play, 10.5 * (1.0 - 0.1 * go.press), app.playing() || app.buffering, look.ink);
    if app.buffering {
        ring(pen, play, 19.0);
    }
    let skip = pen.skip(id.with("next"), next, 8.0, true, look.ink2);
    pen.settle();
    if go.tapped {
        super::haptic::play(Haptic::On);
        toggle(app);
    } else if skip {
        app.next();
    } else if tap.tapped {
        app.set_np_open(true);
    } else if tap.held {
        pen.menu = Some(song.clone());
    }
}

/// Pausing before the decoder is ready has to stop the pending play too.
pub fn toggle(app: &mut App) {
    if app.jam.guest() || !app.call_off_loading() {
        app.toggle();
    }
}

/// Turns while the song is on its way.
pub fn ring(pen: &Pen, at: egui::Pos2, r: f32) {
    let turn = if theme::anim_off() { 0.0 } else { (pen.now * 4.0) as f32 };
    let points = (0..=20).map(|i| at + r * egui::Vec2::angled(turn + i as f32 / 20.0 * 4.2)).collect();
    pen.ui.painter().add(egui::Shape::line(points, Stroke::new(2.2, pen.look.ink)));
    if !theme::anim_off() {
        super::pace::flow(pen.ui.ctx(), "ring");
    }
}

fn tabs(app: &mut App, pen: &mut Pen, p: &Places, t: f32) {
    let k = 1.0 - draw::smooth(0.0, 0.43, t);
    if k <= 0.0 {
        return;
    }
    let ctx = pen.ui.ctx().clone();
    let third = pen.screen.width() / 3.0;
    let x = |i: usize| pen.screen.left() + third * (i as f32 + 0.5);
    let places = [x(0), x(1), x(2)];
    let mid = pen.screen.top() + p.row + 30.0 * t;
    let now = nav::tab(app);
    let on = Tab::ALL.iter().position(|tab| *tab == now).unwrap_or(0);
    pen.ui.set_opacity(k);
    // The light stands under the tab that's open, and goes with it.
    let at = pen.touch.glide(&ctx, Id::unique("m-pool"), on as f32, Feel::QUICK);
    draw::pool(pen.ui.painter(), pos2(places[0] + at * third, mid - 2.0), vec2(62.0, 40.0), 0.30);
    for (i, tab) in Tab::ALL.into_iter().enumerate() {
        let rect = Rect::from_center_size(pos2(places[i], mid), vec2(third, layout::ROW));
        let tap = pen.control(Id::unique(("m-tab", i)), rect, false, Some((tab.label(), egui::Role::Tab, Some(i == on))));
        let near = (1.0 - (at - i as f32).abs()).clamp(0.0, 1.0).max(tap.press * 0.6);
        let color = theme::lerp_color(pen.look.ink3, pen.look.control.unwrap_or(pen.look.ink), near);
        let glyph = [icon::HOUSE, icon::SEARCH, icon::LIBRARY][i];
        widgets::icon_at(pen.ui, pos2(places[i], mid - 11.0), glyph, 23.0 * (1.0 - 0.08 * tap.press), color);
        pen.write(pos2(places[i], mid + 13.0), Align::Center, Role::Label, tab.label(), color, third - 8.0);
        if tap.tapped {
            nav::open(app, pen.touch, &ctx, tab);
        }
    }
    pen.settle();
}
