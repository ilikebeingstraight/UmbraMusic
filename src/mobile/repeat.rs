//! A–B repeat for practice. The shared player owns the loop and the clock.

use egui::{Align, Id, Rect, Shape, Stroke, pos2, vec2};

use super::super::{Action, App, ab_loop::MIN_LEN, fmt_time, widgets};
use super::draw::Horizon;
use super::look::{ON, Role};
use super::owner::{Kind, SLOP};
use super::pace::{Need, need};
use super::parts::{M, Pen};
use crate::platform::Haptic;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
enum Point { A, B }

#[derive(Clone, Copy)]
struct Marks {
    a: Option<f64>,
    b: Option<f64>,
    last: f64,
}

impl Marks {
    fn of(app: &App, total: f32) -> Self {
        let last = (total as f64).min(app.loop_latest().unwrap_or(f64::INFINITY));
        Self { a: app.ab_loop().map(|l| l.start), b: app.ab_stretch().map(|(_, b)| b), last }
    }

    fn value(self, point: Point) -> Option<f64> {
        match point { Point::A => self.a, Point::B => self.b }
    }

    /// Round inward when the audio clock has more precision than a seek. A nudge
    /// against a limit mustn't accidentally clear the other end of the loop.
    fn fit(self, point: Point, at: f64) -> Option<f32> {
        let (lo, hi) = match point {
            Point::A => (0.0, self.b.unwrap_or(self.last) - MIN_LEN),
            Point::B => (self.a.unwrap_or(0.0) + MIN_LEN, self.last),
        };
        if hi < lo {
            return None;
        }
        let mut v = at.clamp(lo, hi) as f32;
        if f64::from(v) > hi { v = v.next_down(); }
        if f64::from(v) < lo { v = v.next_up(); }
        (f64::from(v) <= hi).then_some(v)
    }

    fn nearest(self, x: f32, screen_x: impl Fn(f64) -> f32) -> Option<Point> {
        [Point::A, Point::B].into_iter()
            .filter_map(|p| Some((p, (x - screen_x(self.value(p)?)).abs())))
            .filter(|(_, dx)| *dx < 24.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    }
}

/// Two stops on the player's own curved line. Never take the finger from it.
pub(super) fn markers(app: &App, pen: &Pen, line: &Horizon, total: f32) {
    let Some(l) = app.ab_loop().filter(|_| total > 0.0 && !app.jam.guest()) else { return };
    let Some((left, right, _)) = line.track else { return };
    let x = |v: f64| egui::lerp(left..=right, (v as f32 / total).clamp(0.0, 1.0));
    let at = |x| pos2(x, line.at(pen.screen, x));
    let painter = pen.ui.painter();
    let tick = |x| {
        let r = Rect::from_center_size(at(x), vec2(3.0, 12.0));
        painter.rect_filled(r.expand(1.0), 2.0, line.ground);
        painter.rect_filled(r, 1.5, ON);
    };
    let a = x(l.start);
    if let Some((_, end)) = app.ab_stretch() {
        let b = x(end);
        let path = (0..=24).map(|i| at(egui::lerp(a..=b, i as f32 / 24.0))).collect();
        painter.add(Shape::line(path, Stroke::new(line.line, theme::with_alpha(ON, 0.75))));
        tick(b);
    }
    tick(a);
}

fn stamp(time: f64) -> String {
    let tenths = (time * 10.0).round() as u32;
    crate::i18n::decimal(&format!("{}.{}", fmt_time(tenths / 10), tenths % 10))
}

/// Apply now. The track may have advanced when deferred actions are drained.
fn commit(app: &mut App, pen: &Pen, action: Action) {
    let feedback = match action {
        Action::Seek(_) => Haptic::Step,
        Action::LoopClear => Haptic::Off,
        _ => Haptic::Confirm,
    };
    app.apply(action);
    super::haptic::play(feedback);
    need(pen.ui.ctx(), Need::Next, "loop");
}

fn set(point: Point, at: f32) -> Action {
    match point { Point::A => Action::LoopStart(at), Point::B => Action::LoopEnd(at) }
}

fn named(pen: &Pen, id: Id, label: &str) {
    if let Some(response) = pen.ui.ctx().read_response(id) {
        widgets::named(response, label);
    }
}

fn rail(app: &mut App, pen: &mut Pen, id: Id, rect: Rect, at: f32, total: f32, marks: &mut Marks) -> f32 {
    let look = pen.look.clone();
    let y = rect.center().y;
    let line = rect.shrink2(vec2(8.0, 0.0));
    let x = |v: f64| egui::lerp(line.left()..=line.right(), (v as f32 / total).clamp(0.0, 1.0));
    let mut heard = at;
    // Let a vertical swipe scroll the sheet. A tap seeks and a sideways
    // drag that began on a marker owns that marker all the way back.
    pen.touch.zone(id, rect.intersect(pen.ui.clip_rect()), pen.layer, Kind::Shelf);
    let drag = pen.touch.drag(id).filter(|_| !pen.touch.taken);
    let tap = pen.tap(id.with("tap"), rect);
    if let Some(response) = pen.ui.ctx().read_response(id.with("tap")) {
        response.widget_info(|| egui::WidgetInfo::slider(true, at.into(), tr!("ui-seek")));
    }
    let time = |x: f32| ((x - line.left()) / line.width()).clamp(0.0, 1.0) * total;
    if tap.tapped && let Some(p) = pen.ui.input(|i| i.pointer.interact_pos()) {
        heard = time(p.x);
        commit(app, pen, Action::Seek(heard));
    } else if let Some(d) = drag {
        if let Some(point) = marks.nearest(d.at.x - d.moved.x, x) {
            // Move relative to the finger's landing, so grabbing just beside a
            // marker doesn't send it several seconds sideways.
            let v = marks.value(point).unwrap_or_default() + f64::from(d.moved.x / line.width() * total);
            if d.moved.x.abs() > SLOP && let Some(v) = marks.fit(point, v) {
                match point { Point::A => marks.a = Some(v.into()), Point::B => marks.b = Some(v.into()) }
                if d.let_go.is_some() {
                    commit(app, pen, set(point, v));
                }
            }
        } else {
            heard = time(d.at.x);
            if d.let_go.is_some() {
                commit(app, pen, Action::Seek(heard));
            }
        }
    }
    let p = pen.ui.painter();
    let span = |a, b, h, color| {
        if b > a {
            p.rect_filled(Rect::from_min_max(pos2(a, y - h), pos2(b, y + h)), h, color);
        }
    };
    let play = pos2(x(heard.into()), y);
    span(line.left(), line.right(), 2.0, look.rule);
    span(line.left(), play.x, 2.0, look.ink2);
    if let Some(a) = marks.a {
        if let Some(b) = marks.b {
            span(x(a), x(b), 10.0, theme::with_alpha(ON, 0.17));
            span(x(a), x(b), 2.5, ON);
        }
        for mark in [Some(a), marks.b].into_iter().flatten() {
            span(x(mark) - 2.5, x(mark) + 2.5, 12.0, ON);
        }
    }
    p.circle_filled(play, if drag.is_some() { 9.0 } else { 6.0 }, look.ink);
    let w = line.width() / 3.0;
    pen.write(pos2(line.left(), y + 30.0), Align::Min, Role::Small, &stamp(heard.into()), look.ink, w);
    pen.write(pos2(line.right(), y + 30.0), Align::Max, Role::Small, &fmt_time(total as u32), look.ink3, w);
    if let (Some(a), Some(b)) = (marks.a, marks.b) {
        pen.write(pos2(line.center().x, y + 30.0), Align::Center, Role::Small, &stamp(b - a), ON, w);
    }
    heard
}

fn row(pen: &mut Pen, id: Id, r: Rect, point: Point, marks: Marks, at: f32) -> Option<f32> {
    let (letter, label) = match point {
        Point::A => ("A", tr!("phone-play-repeat-start")),
        Point::B => ("B", tr!("phone-play-repeat-end")),
    };
    let (look, y, value) = (pen.look.clone(), r.top() + 34.0, marks.value(point));
    let here = marks.fit(point, at.into()).filter(|v| (*v - at).abs() < 0.001);
    let stacked = r.height() > 68.0;
    let target = if stacked { r.with_max_y(r.top() + 68.0) } else if value.is_some() { r.with_max_x(r.right() - 112.0) } else { r };
    let tap = if here.is_some() { pen.tap(id, target) } else { Default::default() };
    if here.is_some() {
        named(pen, id, label);
    }
    pen.raised(r, 22.0, tap.press);
    let center = pos2(r.left() + 30.0, y);
    let color = if here.is_some() { look.ink } else { look.ink3 };
    pen.ui.painter().circle_filled(center, 16.0 - tap.press, if value.is_some() { ON } else { look.raised_hi });
    pen.write(center, Align::Center, Role::Row, letter, if value.is_some() { look.canvas } else { color }, 28.0);
    let (left, wide) = (r.left() + 56.0, target.width() - 68.0);
    let (x, align) = if crate::i18n::rtl() { (left + wide, Align::Max) } else { (left, Align::Min) };
    if let Some(v) = value {
        pen.write(pos2(x, y - 11.0), align, Role::Small, label, color, wide);
        pen.write(pos2(x, y + 11.0), align, Role::Row, &stamp(v), look.ink, wide);
        for (i, glyph, delta) in [(0, "−", -0.1), (1, "+", 0.1)] {
            let c = if stacked { pos2(r.center().x + (i as f32 - 0.5) * 70.0, r.bottom() - 28.0) } else { pos2(target.right() + 26.0 + 50.0 * i as f32, y) };
            let to = marks.fit(point, v + delta).filter(|n| (f64::from(*n) - v) * delta > 0.00001);
            let step = if to.is_some() {
                let button = pen.tap(id.with(i), Rect::from_center_size(c, vec2(48.0, 56.0)));
                let direction = if delta < 0.0 { tr!("settings-earlier") } else { tr!("settings-later") };
                named(pen, id.with(i), &format!("{letter} · {direction} · {}", stamp(v)));
                button
            } else {
                Default::default()
            };
            pen.ui.painter().circle_filled(c, 19.0 - step.press, look.raised_hi);
            pen.write(c, Align::Center, Role::Heading, glyph, if to.is_some() { look.ink } else { look.ink3 }, 32.0);
            if step.tapped && let Some(n) = to {
                return Some(n);
            }
        }
    } else {
        pen.write(pos2(x, y), align, Role::Row, label, color, wide);
    }
    here.filter(|_| tap.tapped)
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let (left, w, look) = (pen.left + M, pen.wide() - 2.0 * M, pen.look.clone());
    let (x, align) = if crate::i18n::rtl() { (left + w, Align::Max) } else { (left, Align::Min) };
    let message = |text| y + pen.lines(pos2(x, y), align, Role::Body, text, look.ink2, w, 5);
    let Some(song) = app.playing_track() else { return message(tr!("phone-play-repeat-none")) };
    if app.jam.guest() {
        return message(tr!("phone-play-repeat-guest"));
    }
    // A skip, including switching uploads, cancels a drag mid-gesture.
    let id = Id::unique("m-repeat-section").with((&song.id, app.generation));
    let cover = Rect::from_min_size(pos2(left, y + 6.0), vec2(48.0, 48.0));
    widgets::paint_song_cover(pen.ui, cover, song, 14.0);
    let start = if crate::i18n::rtl() { left + w - 64.0 } else { left + 62.0 };
    pen.write(pos2(start, y + 19.0), align, Role::Row, &song.title, look.ink, w - 126.0);
    pen.write(pos2(start, y + 42.0), align, Role::Body, &song.artist_line(), look.ink3, w - 126.0);
    let play = pos2(left + w - 28.0, y + 30.0);
    if pen.disc(id.with("play"), play, 24.0, app.playing()) {
        super::haptic::play(Haptic::On);
        app.toggle();
    }
    named(pen, id.with("play"), if app.playing() { tr!("ui-pause") } else { tr!("ui-play") });
    if app.buffering && app.playing() && pen.ui.clip_rect().expand(30.0).contains(play) {
        super::dock::ring(pen, play, 29.0);
    }
    let (at, total) = super::dock::progress(app);
    let mut marks = Marks::of(app, total);
    let mut next = y + 80.0;
    let hint = if total <= 0.0 {
        tr!("phone-play-repeat-unknown")
    } else if marks.last < MIN_LEN {
        tr!("phone-play-repeat-short-track")
    } else {
        let track = Rect::from_min_size(pos2(left, y + 68.0), vec2(w, 52.0));
        if track.intersects(pen.ui.clip_rect()) && app.playing() && !app.buffering {
            need(pen.ui.ctx(), Need::In(std::time::Duration::from_secs_f32(0.1 / app.audio.status.speed().max(0.1))), "loop time");
        }
        let at = rail(app, pen, id.with("rail"), track, at, total, &mut marks);
        next = y + 154.0;
        for point in [Point::A, Point::B] {
            let high = if marks.value(point).is_some() && w < 282.0 { 124.0 } else { 68.0 };
            let rect = Rect::from_min_size(pos2(left, next), vec2(w, high));
            if let Some(v) = row(pen, id.with(point), rect, point, marks, at) {
                commit(app, pen, set(point, v));
            }
            next = rect.bottom() + 10.0;
        }
        next += 6.0;
        if marks.b.is_some() {
            tr!("phone-play-repeat-active")
        } else if f64::from(at) > marks.last || marks.a.unwrap_or(at.into()) + MIN_LEN > marks.last {
            tr!("phone-play-repeat-late")
        } else if marks.a.is_some() {
            tr!("phone-play-repeat-next")
        } else {
            tr!("phone-play-repeat-first")
        }
    };
    if let Some(a) = marks.a {
        let back = tr!("phone-play-repeat-back");
        let clear = tr!("phone-play-repeat-clear");
        let (bw, cw) = (pen.pill_width(back), pen.pill_width(clear));
        if pen.pill(id.with("back"), left, next, back, false).0 {
            commit(app, pen, Action::Seek(a as f32));
        }
        named(pen, id.with("back"), back);
        let x = if bw + cw + 10.0 > w { next += 58.0; left } else { left + bw + 10.0 };
        if pen.pill(id.with("clear"), x, next, clear, false).0 {
            commit(app, pen, Action::LoopClear);
        }
        named(pen, id.with("clear"), clear);
        next += 66.0;
    }
    next + pen.lines(pos2(x, next), align, Role::Body, hint, look.ink2, w, 5)
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::Tested;
    use super::super::{layout, listening, nav};
    use super::*;
    use crate::model::Track;
    use egui::{Event, PointerButton, Pos2};

    #[test]
    fn nudging_into_the_other_marker_keeps_both_and_respects_the_fade() {
        let marks = Marks { a: Some(1.7_f32.into()), b: Some(12.1_f32.into()), last: 18.37 };
        let a = marks.fit(Point::A, 25.0).unwrap();
        let b = marks.fit(Point::B, 0.0).unwrap();
        assert!(f64::from(a) + MIN_LEN <= marks.b.unwrap());
        assert!(f64::from(b) >= marks.a.unwrap() + MIN_LEN);
        assert!(f64::from(marks.fit(Point::B, 20.0).unwrap()) <= marks.last);
        assert_eq!(marks.fit(Point::A, -1.0), Some(0.0));
        assert_eq!(Marks { last: 1.0, ..marks }.fit(Point::B, 2.0), None);
        assert_eq!(marks.nearest(2.0, |t| t as f32), Some(Point::A));
        assert_eq!(marks.nearest(11.0, |t| t as f32), Some(Point::B));
        assert_eq!(marks.nearest(80.0, |t| t as f32), None);
    }

    #[test]
    fn set_seek_end_adjust_and_clear_on_a_small_screen() {
        let mut app = App::for_tests();
        let tracks = ["practice", "other"].map(|id| Track { id: id.into(), duration: Some(180), ..Default::default() });
        app.play_loose(tracks.to_vec(), 0);
        app.pass(1.0);
        app.toggle();
        app.pass(0.1);
        app.set_np_open(true);
        let size = [360.0, 640.0];
        let i = crate::platform::get().insets();
        let p = layout::places(layout::Room { w: size[0], h: size[1], top: i.top, bottom: i.bottom });
        let mut t = 0.0;
        let mut frame = |app: &mut Tested, events| {
            t += 1.0 / 30.0;
            app.frame_with(size, t, events);
        };
        let button = |pos, pressed| {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            vec![Event::PointerMoved(pos), button]
        };
        let repeat = pos2(size[0] - 38.0, p.transport);
        for _ in 0..30 { frame(&mut app, vec![]); }
        frame(&mut app, button(repeat, true));
        for _ in 0..30 { frame(&mut app, vec![]); }
        frame(&mut app, button(repeat, false));
        assert!(listening::active(&app));
        let origin = vec2(0.0, i.top + 78.0);
        let mut tap = |app: &mut Tested, pos: Pos2| {
            frame(app, vec![]);
            frame(app, button(pos + origin, true));
            frame(app, button(pos + origin, false));
        };
        tap(&mut app, pos2(110.0, 188.0));
        assert!(app.ab_loop().is_some() && app.ab_stretch().is_none());
        tap(&mut app, pos2(110.0, 266.0));
        assert!(app.ab_stretch().is_none(), "an end too close can't displace A");
        tap(&mut app, pos2(180.0, 94.0));
        app.silent.advance(std::time::Duration::ZERO);
        tap(&mut app, pos2(110.0, 266.0));
        let (a, b) = app.ab_stretch().unwrap();
        assert_eq!(b, 90.0);
        tap(&mut app, pos2(304.0, 266.0));
        let (same, later) = app.ab_stretch().unwrap();
        assert_eq!(same, a);
        assert!((later - b - 0.1).abs() < 0.001);
        tap(&mut app, pos2(185.0, 340.0));
        assert!(app.ab_loop().is_none());
        let at = pos2(180.0, 94.0) + origin;
        frame(&mut app, button(at, true));
        frame(&mut app, vec![Event::PointerMoved(at + vec2(50.0, 0.0))]);
        app.next();
        app.pass(0.1);
        frame(&mut app, button(at + vec2(50.0, 0.0), false));
        app.pass(0.1);
        assert_eq!(app.current_id(), Some("other"));
        assert!(app.audio.status.position().as_secs() < 2, "a drag doesn't seek a replacement track");
        app.apply(Action::LoopStart(90.0));
        frame(&mut app, vec![]);
        frame(&mut app, button(at, true));
        let to = at + vec2(55.0, 0.0);
        frame(&mut app, vec![Event::PointerMoved(to)]);
        let cancel = Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase: egui::TouchPhase::Cancel, pos: to, force: None };
        frame(&mut app, vec![cancel, Event::PointerGone]);
        assert_eq!(app.ab_loop().unwrap().start, 90.0);
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx) && !listening::active(&app) && app.np_open);
    }
}
