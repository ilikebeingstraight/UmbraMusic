//! The finger: what it moves, how that goes on when it lifts, and the springs of whatever
//! answers it. One of these, in `State`.

use std::collections::HashMap;

use egui::{Context, Id, Pos2, Rect, Vec2};

use super::motion::{Feel, Level, Spring};
use super::owner::{self, Kind, Verdict, Zone};
use super::pace::{Need, need};
use crate::theme;

/// How far in from the sides Android listens for its own back gesture.
const EDGE: f32 = 20.0;
/// A deliberate hold can start scrubbing without first going sideways.
const REST: f64 = 0.18;
/// How long a list let go at speed runs on, as the time constant of its slowing down.
const RUN_ON: f32 = 0.34;

#[derive(Default)]
pub struct Touch {
    stop_on_release: bool,
    hard_edges: bool,
    motion: Level,
    /// This frame's, and the last one's: a touch is decided by what was drawn when it came.
    zones: Vec<Zone>,
    before: Vec<Zone>,
    verdict: Verdict,
    /// When and where the finger came down; `None` with none on the screen.
    start: Option<(f64, Pos2)>,
    last: Pos2,
    trail: Vec<(f64, Pos2)>,
    by: Vec2,
    let_go: Option<Vec2>,
    over: bool,
    /// Android took the finger away rather than it lifting.
    pub taken: bool,
    cancel: bool,
    /// This touch has done something already (stopped a list, opened a menu): lifting is no tap.
    pub spent: bool,
    rolls: HashMap<Id, Roll>,
    springs: HashMap<Id, Spring>,
}

/// What a finger does to the zone it belongs to.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    /// Since the last frame, and in all.
    pub by: Vec2,
    pub moved: Vec2,
    pub at: Pos2,
    /// It lifted, this fast (dp a second).
    pub let_go: Option<Vec2>,
}

#[derive(Clone, Copy, Default)]
struct Roll {
    at: f32,
    to: f32,
    /// How fast `at` closes in on `to`.
    slow: f32,
    len: f32,
}

impl Touch {
    pub fn configure(&mut self, smooth: bool, rubber: bool, motion: Level) {
        self.motion = motion;
        self.stop_on_release = !smooth || theme::anim_off();
        self.hard_edges = !rubber || theme::anim_off();
    }

    /// Once a frame, before anything is drawn.
    pub fn begin(&mut self, ctx: &Context) {
        std::mem::swap(&mut self.before, &mut self.zones);
        self.zones.clear();
        (self.by, self.let_go) = (Vec2::ZERO, None);
        if std::mem::take(&mut self.over) {
            (self.start, self.verdict) = (None, Verdict::Nobody);
        }
        // Android takes the finger away for a gesture of its own: whatever it moved is let go.
        let (from, down, at, now, width) = ctx.input(|i| {
            use egui::{Event, PointerButton, TouchPhase};
            let mut from = None;
            let mut lift = None;
            self.taken = std::mem::take(&mut self.cancel);
            for e in &i.events {
                match e {
                    Event::PointerButton { pos, button: PointerButton::Primary, pressed, .. } => {
                        if *pressed {
                            from = Some(*pos);
                            lift = None;
                        } else {
                            lift = Some(*pos);
                        }
                    }
                    Event::Touch { phase: TouchPhase::Cancel, .. } | Event::WindowFocused(false) => self.taken = true,
                    Event::PointerGone if lift.is_none() => self.taken = true,
                    _ => {}
                }
            }
            // Another finger may have moved after the primary one lifted in this frame.
            (from, i.pointer.primary_down(), lift.or(i.pointer.interact_pos()), i.time, i.viewport_rect().width())
        });
        let taken = self.taken;
        if let Some(from) = from {
            self.start = Some((now, from));
            self.last = from;
            self.trail.clear();
            (self.verdict, self.spent) = (Verdict::Wait, false);
        }
        let Some((since, from)) = self.start else { return };
        let at = if taken { self.last } else { at.unwrap_or(self.last) };
        let step = at - std::mem::replace(&mut self.last, at);
        self.trail.retain(|(t, _)| now - t < 0.1);
        self.trail.push((now, at));
        if self.verdict == Verdict::Wait {
            let moved = at - from;
            let origin = (from.x, from.y);
            self.verdict = owner::owner(&self.before, origin, (moved.x, moved.y), width, EDGE);
            if self.verdict == Verdict::Wait && !taken && let Some(id) = owner::rail(&self.before, origin) {
                let left = REST - (now - since);
                if !down || left <= 0.0 {
                    self.verdict = Verdict::Owner(id);
                } else {
                    need(ctx, Need::In(std::time::Duration::from_secs_f64(left)), "hold line");
                }
            }
        }
        if matches!(self.verdict, Verdict::Owner(_)) {
            self.by = step;
        }
        if taken {
            (self.let_go, self.spent, self.over) = (Some(Vec2::ZERO), true, true);
        } else if !down {
            let first = self.trail[0];
            let secs = (now - first.0) as f32;
            self.let_go = Some(if secs > 0.004 { (at - first.1) / secs } else { Vec2::ZERO });
            self.over = true;
        }
    }

    pub fn zone(&mut self, id: Id, rect: Rect, layer: u8, kind: Kind) {
        self.zones.push(Zone { id: id.value(), layer, min: (rect.min.x, rect.min.y), max: (rect.max.x, rect.max.y), kind });
    }

    /// The finger, while it belongs to `id`.
    pub fn drag(&self, id: Id) -> Option<Drag> {
        let (_, from) = self.start?;
        (self.verdict == Verdict::Owner(id.value())).then_some(Drag { by: self.by, moved: self.last - from, at: self.last, let_go: self.let_go })
    }

    pub fn waiting_on_rail(&self) -> bool {
        self.verdict == Verdict::Wait && !self.taken && self.start.is_some_and(|(_, p)| owner::rail(&self.before, (p.x, p.y)).is_some())
    }

    pub fn cancel(&mut self) {
        self.cancel = self.down();
    }

    pub fn down(&self) -> bool {
        self.start.is_some() && !self.over
    }

    /// How long the finger has been down without going anywhere, when it may still be a tap.
    pub fn resting(&self, now: f64) -> Option<f64> {
        let (at, _) = self.start.filter(|_| self.verdict == Verdict::Wait && !self.spent)?;
        Some(now - at)
    }

    /// Whether lifting the finger is a tap: it went nowhere and did nothing yet.
    pub fn taps(&self) -> bool {
        !self.spent && !matches!(self.verdict, Verdict::Owner(_))
    }

    /// How far `id` is scrolled, moved by the finger or running on. `len`: of all that's in it,
    /// `None` when it's said afterwards (`roll_len`). `snap`: it comes to rest on multiples of this.
    pub fn roll(&mut self, ctx: &Context, id: Id, view: Rect, layer: u8, sideways: bool, len: Option<f32>, snap: f32) -> f32 {
        let along = |v: Vec2| if sideways { v.x } else { v.y };
        let side = along(view.size());
        let drag = self.drag(id);
        let landed = self.verdict == Verdict::Wait && self.start.is_some_and(|(_, p)| view.contains(p) && !owner::covered(&self.before, layer, (p.x, p.y)));
        let r = self.rolls.entry(id).or_default();
        if let Some(len) = len {
            r.len = len;
        }
        let most = (r.len - side).max(0.0);
        let mut still = true;
        if let Some(d) = drag {
            let mut by = -along(d.by);
            // Past its ends it gives less and less.
            let past = (-r.at).max(r.at - most).max(0.0);
            if past > 0.0 && (by < 0.0) == (r.at < 0.0) {
                by *= 0.5 * (1.0 - past / (side * 0.4)).max(0.0);
            }
            r.at += by;
            if self.hard_edges {
                r.at = r.at.clamp(0.0, most);
            }
            r.to = r.at;
            if let Some(v) = d.let_go {
                let v = if self.stop_on_release { 0.0 } else { -along(v) };
                let mut to = r.at + v * RUN_ON;
                if snap > 0.0 {
                    to = (to / snap).round() * snap;
                }
                r.to = to.clamp(0.0, most);
                let ahead = (r.to - r.at) / if v.abs() < 40.0 { 0.0 } else { v };
                r.slow = if ahead.is_finite() && ahead > 0.0 { ahead.clamp(0.07, RUN_ON) } else { 0.1 };
                still = false;
            }
        } else {
            let left = r.to - r.at;
            if landed && left.abs() > 4.0 {
                // A finger on a running list stops it.
                r.to = r.at;
                self.spent = true;
            }
            if !(0.0..=most).contains(&r.to) {
                (r.to, r.slow) = (r.to.clamp(0.0, most), 0.1);
            }
            // A mouse, on the PC or plugged into a phone.
            let wheel = ctx.input(|i| if i.pointer.hover_pos().is_some_and(|p| view.contains(p)) { along(i.smooth_scroll_delta()) } else { 0.0 });
            if wheel != 0.0 {
                r.at = (r.at - wheel).clamp(0.0, most);
                r.to = r.at;
            }
            let left = r.to - r.at;
            if left.abs() > 0.2 && !theme::anim_off() {
                let dt = ctx.input(|i| i.stable_dt).min(0.1);
                let next = r.at + left * (1.0 - (-dt / r.slow.max(0.01)).exp());
                // Far down a long list a step can be smaller than one float increment.
                still = next == r.at && dt > 0.0;
                r.at = if still { r.to } else { next };
            } else {
                r.at = r.to;
            }
        }
        let at = r.at;
        self.zone(id, view, layer, if sideways { Kind::Shelf } else { Kind::List { at_top: at <= 0.5 } });
        if !still {
            need(ctx, Need::Next, "roll");
        }
        at
    }

    pub fn roll_len(&mut self, id: Id, len: f32) {
        self.rolls.entry(id).or_default().len = len;
    }

    pub fn scrolled(&self, id: Id) -> f32 {
        self.rolls.get(&id).map_or(0.0, |r| r.at)
    }

    /// Moves a list by itself, under something held at its end. Returns where it is.
    pub fn nudge(&mut self, id: Id, by: f32, side: f32) -> f32 {
        let r = self.rolls.entry(id).or_default();
        r.at = (r.at + by).clamp(0.0, (r.len - side).max(0.0));
        r.to = r.at;
        r.at
    }

    /// Glides back to the start.
    pub fn to_top(&mut self, id: Id) {
        if let Some(r) = self.rolls.get_mut(&id) {
            (r.to, r.slow) = (0.0, 0.12);
        }
    }

    /// A value on its way to `to`. `from`: where it is when it's first asked for, and where
    /// it's forgotten again once it rests there.
    pub fn spring(&mut self, ctx: &Context, id: Id, to: f32, from: f32, feel: Feel) -> f32 {
        if to == from && !self.springs.contains_key(&id) {
            return to;
        }
        let s = self.springs.entry(id).or_insert(Spring { x: from, v: 0.0 });
        if theme::anim_off() {
            *s = Spring { x: to, v: 0.0 };
        } else {
            let feel = match self.motion {
                Level::Calm => Feel(1.0, feel.1),
                Level::Full => Feel((feel.0 * 0.8).max(0.65), feel.1),
                _ => feel,
            };
            s.step(to, feel, ctx.input(|i| i.stable_dt) * theme::anim_speed());
        }
        let (done, x) = (s.rest(to, 0.002), s.x);
        if !done {
            need(ctx, Need::Next, "spring");
        } else if to == from {
            self.springs.remove(&id);
        }
        x
    }

    /// [`Touch::spring`] for what's always there: the first time it's where it should be.
    pub fn glide(&mut self, ctx: &Context, id: Id, to: f32, feel: Feel) -> f32 {
        self.springs.entry(id).or_insert(Spring { x: to, v: 0.0 });
        self.spring(ctx, id, to, f32::NAN, feel)
    }

    /// Puts a spring somewhere, for the next `spring` to go on from.
    pub fn kick(&mut self, id: Id, x: f32) {
        self.release(id, x, 0.0);
    }

    pub fn release(&mut self, id: Id, x: f32, v: f32) {
        self.springs.insert(id, Spring { x, v });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn momentum_comes_to_rest_far_down_a_long_list() {
        let (ctx, id) = (Context::default(), Id::unique("list"));
        let mut touch = Touch::default();
        touch.rolls.insert(id, Roll { at: 131500.0, to: 132000.0, slow: RUN_ON, len: 150000.0 });
        ctx.input_mut(|i| i.stable_dt = 1.0 / 165.0);
        for _ in 0..600 {
            touch.roll(&ctx, id, Rect::from_min_size(Pos2::ZERO, Vec2::splat(500.0)), 0, false, None, 0.0);
        }
        assert_eq!(touch.scrolled(id), 132000.0);
    }
}
