//! The host's switches go through the same room and queue as a desktop jam.
//! A guest sees just what the host allows, updated as permissions change.

use egui::{Align, Id, Rect, Shape, Stroke, pos2, vec2};

use super::super::{App, jam::{self, Order}, widgets};
use super::look::Role;
use super::motion::Feel;
use super::parts::{M, Pen};
use super::settings::toggle;
use crate::jam::GuestCap;
use crate::platform::Haptic;
use crate::theme;

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-jam-queue");
    if !super::jam_room::ready(&app.jam) {
        return y;
    }
    if app.jam.guest() {
        let y = pen.heading(y, id, tr!("jam-follow-host"), None, None).0;
        return detail(pen, y - 4.0, &permissions(&app.jam)) + 8.0;
    }
    let y = pen.heading(y, id, tr!("phone-play-jamq-guests"), None, None).0 - 8.0;
    let (control, add) = (app.jam.control, app.jam.queue);
    let (y, tapped) = toggle(pen, y, id.with("control"), tr!("phone-play-jamq-control"), tr!("jam-allow-control-desc"), control);
    if tapped {
        jam::set_control(app, !control, add);
    }
    let (y, tapped) = toggle(pen, y, id.with("add"), tr!("phone-play-jamq-add"), tr!("phone-play-jamq-add-why"), add);
    if tapped {
        let control = app.jam.control;
        jam::set_control(app, control, !add);
    }
    let y = extras(app, pen, y, id) + 22.0;
    let from = app.queue.index.map_or(0, |i| i + 1);
    let shuffle = (app.queue.entries.len().saturating_sub(from) > 1).then_some(tr!("jam-shuffle-once"));
    let (y, once) = pen.heading(y, id.with("order"), tr!("ui-queue"), None, shuffle);
    if once {
        jam::shuffle_once(app);
        super::haptic::play(Haptic::Confirm);
    }
    let modes = [(Order::Added, tr!("jam-order-added")), (Order::ByListener, tr!("jam-order-by-listener"))];
    if let Some(order) = choose(pen, y, id.with("order"), app.jam.order, modes, 1.0) {
        jam::set_order(app, order);
    }
    let text = match app.jam.order {
        Order::Added => tr!("jam-order-added-desc"),
        Order::ByListener => tr!("jam-order-by-listener-desc"),
    };
    detail(pen, y + 64.0, text) + 8.0
}

fn detail(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink3, pen.wide() - 2.0 * M, 8)
}

fn permissions(room: &jam::Session) -> String {
    let can = match (room.queue, room.control, room.play_now) {
        (false, false, _) => tr!("jam-host-controls"),
        (false, true, _) => tr!("jam-guest-can-control"),
        (true, false, false) => tr!("jam-guest-can-add"),
        (true, false, true) => tr!("phone-play-jamq-guest-now"),
        (true, true, _) => tr!("jam-guest-can-do-both"),
    };
    let mut lines = vec![can.to_owned()];
    if room.queue {
        if room.play_now && room.control {
            lines.push(tr!("phone-play-jamq-now-why").to_owned());
        }
        lines.push(match room.guest_waiting.limit() {
            Some(count) => tr!("phone-play-jamq-limit", count = count),
            None => tr!("phone-play-jamq-no-limit").to_owned(),
        });
    }
    lines.join(" ")
}

/// Fold the related settings together. Turning off adding also turns off immediate play.
fn extras(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let ctx = pen.ui.ctx().clone();
    let k = pen.touch.glide(&ctx, id.with("show"), if app.jam.queue { 1.0 } else { 0.0 }, Feel::LINE).clamp(0.0, 1.0);
    if k <= 0.0 {
        return y;
    }
    let (clip, alpha) = (pen.ui.clip_rect(), pen.ui.opacity());
    let h = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(230.0);
    pen.ui.set_clip_rect(clip.intersect(Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), h * k))));
    pen.ui.set_opacity(alpha * k);
    let (next, tap) = toggle(pen, y, id.with("now"), tr!("phone-play-jamq-now"), tr!("phone-play-jamq-now-why"), app.jam.play_now);
    if tap && app.jam.queue {
        app.jam.play_now = !app.jam.play_now;
    }
    pen.write(pos2(pen.left + M, next + 20.0), Align::Min, Role::Row, tr!("jam-guest-waiting"), pen.look.ink, pen.wide() - 2.0 * M);
    let next = detail(pen, next + 34.0, tr!("jam-guest-waiting-desc")) + 12.0;
    let caps = [
        (GuestCap::songs(5), "5"), (GuestCap::songs(10), "10"), (GuestCap::songs(20), "20"),
        (GuestCap::UNLIMITED, tr!("jam-guest-waiting-unlimited")),
    ];
    if let Some(cap) = choose(pen, next, id.with("cap"), app.jam.guest_waiting, caps, 2.0) && app.jam.queue {
        app.jam.guest_waiting = cap;
    }
    pen.ui.set_clip_rect(clip);
    pen.ui.set_opacity(alpha);
    let height = next + 52.0 - y;
    ctx.data_mut(|d| d.insert_temp(id, height));
    y + height * k
}

/// The unlimited option gets two places so all four fit across a small phone.
fn choose<T: Copy + Eq, const N: usize>(pen: &mut Pen, y: f32, id: Id, current: T, items: [(T, &str); N], last: f32) -> Option<T> {
    let r = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 52.0));
    if !pen.sees(r) {
        return None;
    }
    pen.raised(r, 24.0, 0.0);
    let l = pen.look.clone();
    let step = (r.width() - 8.0) / (N as f32 - 1.0 + last);
    let cell = |i: usize| Rect::from_min_size(r.min + vec2(4.0 + step * i as f32, 0.0), vec2(step * if i + 1 == N { last } else { 1.0 }, r.height()));
    let active = items.iter().position(|&(v, _)| v == current);
    if let Some(i) = active {
        let ctx = pen.ui.ctx();
        let left = pen.touch.glide(ctx, id.with("left"), i as f32, Feel::LINE);
        let width = pen.touch.glide(ctx, id.with("width"), cell(i).width() / step, Feel::LINE);
        let mark = Rect::from_min_size(r.min + vec2(4.0 + left * step, 4.0), vec2(width * step, 44.0));
        pen.ui.painter().add(Shape::convex_polygon(widgets::squircle(mark, 20.0), l.ink, Stroke::NONE));
    }
    let mut next = None;
    for (i, (v, name)) in items.into_iter().enumerate() {
        let key = cell(i);
        let k = pen.touch.glide(pen.ui.ctx(), id.with(("ink", i)), if v == current { 1.0 } else { 0.0 }, Feel::LINE);
        pen.write(key.center(), Align::Center, Role::Small, name, theme::lerp_color(l.ink2, l.canvas, k), key.width() - 8.0);
        if pen.tap(id.with(i), key).tapped && v != current {
            super::haptic::play(Haptic::Step);
            next = Some(v);
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jam::{Jam, QueueEntry};
    use crate::model::Track;
    use crate::ui::{Action, Page, queue::Entry};
    use egui::{Event, PointerButton};

    #[test]
    fn host_switch_and_guest_limit_reach_the_room() {
        let mut app = App::for_tests();
        let (conn, mut sent) = Jam::test_connection();
        app.go(Page::Jam);
        app.jam.conn = Some(conn);
        app.jam.welcomed = true;
        app.jam.you = "a".into();
        app.jam.host = "a".into();
        app.jam.queue = true;
        let size = [480.0, 1067.0];
        for i in 1..24 {
            app.frame(size, i as f64 / 30.0);
        }
        sent();
        let pos = pos2(110.0, crate::platform::get().insets().top + 372.0);
        for (now, pressed) in [(0.8, true), (0.84, false)] {
            let tap = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![Event::PointerMoved(pos), tap]);
        }
        assert!(sent().iter().any(|m| m["t"] == "control" && m["on"] == true && m["queue"] == true));
        app.jam.play_now = true;
        app.jam.guest_waiting = GuestCap::songs(20);
        jam::tick(&mut app);
        assert!(sent().iter().any(|m| m["t"] == "state" && m["play_now"] == true && m["guest_waiting"] == 20));
        jam::set_control(&mut app, true, false);
        assert!(!app.jam.play_now);
        assert_eq!(permissions(&app.jam), tr!("jam-guest-can-control"));
    }

    #[test]
    fn guest_requests_and_status_change_together() {
        let mut app = App::for_tests();
        let (conn, mut sent) = Jam::test_connection();
        app.jam.conn = Some(conn);
        app.jam.welcomed = true;
        app.jam.you = "b".into();
        app.jam.host = "a".into();
        app.apply(Action::QueueJump(2));
        assert!(sent().is_empty());
        assert_eq!(permissions(&app.jam), tr!("jam-host-controls"));
        app.jam.control = true;
        app.apply(Action::QueueJump(2));
        assert!(sent().iter().any(|m| m["t"] == "req" && m["cmd"]["k"] == "jump" && m["cmd"]["index"] == 2));
        app.jam.queue = true;
        app.jam.guest_waiting = GuestCap::songs(10);
        assert!(permissions(&app.jam).contains("10"));
        app.jam.reconnecting = true;
        let track = Track { id: "another".into(), ..Default::default() };
        assert!(super::super::queue_tools::next(&app, &track).is_none());
        app.apply(Action::Enqueue(track));
        app.apply(Action::QueueJump(2));
        assert!(sent().is_empty());
    }

    #[test]
    fn listener_turns_and_shuffle_leave_the_current_song_in_place() {
        let mut app = App::for_tests();
        app.jam.conn = Some(Jam::test_connection().0);
        app.jam.welcomed = true;
        for (id, owner) in [("now", "a"), ("a1", "a"), ("a2", "a"), ("b1", "b"), ("b2", "b")] {
            let song = Track { id: id.into(), ..Default::default() };
            app.queue.enqueue(Entry::new(song, Some(QueueEntry::new(owner.into(), None))));
        }
        jam::set_order(&mut app, Order::ByListener);
        assert!(app.queue.entries.iter().map(|e| e.track.id.as_str()).eq(["now", "b1", "a1", "b2", "a2"]));
        jam::shuffle_once(&mut app);
        assert_eq!(app.queue.entries[0].track.id, "now");
        assert_eq!(app.jam.order, Order::Added);
    }
}
