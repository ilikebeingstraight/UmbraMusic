//! One receiver at a time. A pair or group advertised as a single receiver
//! keeps its own id. The audio engine handles transient AirPlay pairing.

use egui::{Align, Id, Rect, Stroke, pos2, vec2};

use super::super::{App, widgets};
use super::look::{self, Role};
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::{haptic, owner};
use crate::audio::{AudioCmd, RemoteState};
use crate::destination::{self, Destination, Kind, Receiver};
use crate::platform::Haptic;
use crate::theme::{self, icon};

pub(super) fn receivers(_app: &App) -> Vec<Receiver> {
    #[cfg(test)]
    if let Some(found) = &_app.mobile.output.found {
        return found.clone();
    }
    destination::receivers()
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    if !app.local_network {
        return y;
    }
    let y = super::cast::prompt(app, pen, y);
    let mut found = receivers(app);
    // A comma separates members in the saved destination. A single advertised
    // receiver must still be a single receiver next time the app starts.
    found.retain(|r| !r.id.trim().is_empty() && !r.id.contains(','));
    let state = app.audio.remote_state();
    let looking = super::output::searching(app);
    rows(app, pen, y, &found, &state, looking)
}

fn name(label: &str, kind: Kind) -> &str {
    if label.trim().is_empty() { kind.label() } else { label.trim() }
}

fn select(app: &mut App, receiver: &Receiver) {
    if !app.local_network {
        return;
    }
    app.mobile.output.retry = None;
    match receiver.best() {
        Kind::AirPlay => {
            super::cast::cancel(app);
            app.set_destination(Destination::speaker(receiver), name(&receiver.name, Kind::AirPlay).to_owned());
        }
        Kind::Chromecast => super::cast::select(app, receiver),
    }
}

fn retry(app: &mut App, receiver: &Receiver) {
    select(app, receiver);
    // Cast waits for the user to confirm the certificate before resuming.
    if receiver.best() == Kind::AirPlay {
        resume(app);
    }
}

/// Never infer a selection from the display name. Two rooms can have the same
/// name, and a speaker can disappear between a failed handoff and a retry.
fn selected<'a>(to: &Destination, found: &'a [Receiver]) -> Option<&'a Receiver> {
    let Destination::Remote { kind, members } = to else { return None };
    let [id] = members.as_slice() else { return None };
    found.iter().find(|r| r.id == *id && r.best() == *kind)
}

fn rows(app: &mut App, pen: &mut Pen, mut y: f32, found: &[Receiver], state: &RemoteState, looking: bool) -> f32 {
    let id = Id::unique("m-speakers");
    let start = y;
    let current = selected(&app.destination, found);
    let failed = matches!(state, RemoteState::Failed(_));
    if let Some(wanted) = app.mobile.output.retry.take()
        && failed && looking && wanted == app.destination
    {
        if let Some(receiver) = current {
            retry(app, receiver);
        } else {
            app.mobile.output.retry = Some(wanted);
        }
    }
    if let Some(kind) = app.destination.kind() {
        let label = current.map_or(app.destination_name.as_str(), |r| r.name.as_str());
        let detail = match state {
            RemoteState::Connecting => tr!("phone-set-speaker-connecting"),
            RemoteState::Playing => tr!("phone-set-speaker-connected"),
            RemoteState::Failed(_) => tr!("phone-set-speaker-failed"),
            RemoteState::Idle if current.is_none() => tr!("phone-set-speaker-away"),
            RemoteState::Idle => tr!("phone-set-speaker-ready"),
        };
        y = device(pen, y, id.with("picked"), name(label, kind), kind, Some(detail)).0 + 10.0;
        if let RemoteState::Failed(why) = state {
            let reason = if why == tr!("cast-unreachable") { tr!("phone-set-speaker-cast-network") } else { why.as_str() };
            y = note(pen, y, reason);
        } else if *state == RemoteState::Playing && let Some(level) = app.audio.speaker_volume() {
            y = volume(app, pen, y, id.with("volume"), level);
        }
        let x = pen.left + M;
        let disconnect = if failed { tr!("phone-set-speaker-phone") } else { tr!("settings-disconnect") };
        if pen.pill(id.with("disconnect"), x, y, disconnect, false).0 {
            app.mobile.output.retry = None;
            super::cast::cancel(app);
            app.set_destination(Destination::default(), String::new());
            if failed {
                resume(app);
            }
        }
        if failed && app.mobile.output.retry.is_none() && !app.mobile.cast.pending() {
            let again = tr!("ui-try-again");
            let mut left = x + pen.pill_width(disconnect) + 10.0;
            if left + pen.pill_width(again) > pen.right - M {
                (left, y) = (x, y + 58.0);
            }
            if pen.pill(id.with("retry"), left, y, again, true).0 {
                if let Some(receiver) = current {
                    retry(app, receiver);
                } else {
                    app.mobile.output.retry = Some(app.destination.clone());
                    super::output::refresh(app);
                }
            }
        }
        y += 68.0;
    }
    for r in found {
        if current.is_some_and(|c| c.id == r.id) {
            continue;
        }
        let kind = r.best();
        let (end, tapped) = device(pen, y, id.with((&r.id, kind)), name(&r.name, kind), kind, None);
        if tapped {
            select(app, r);
            // A confirmation or the connection status appears above the list.
            if start < pen.top {
                pen.top_wanted = true;
            }
        }
        y = end;
    }
    if found.is_empty() && !looking && !matches!(state, RemoteState::Playing | RemoteState::Connecting | RemoteState::Failed(_)) {
        if !app.destination.is_remote() {
            y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Row, tr!("settings-speakers-none"), pen.look.ink, pen.wide() - 2.0 * M, 3) + 8.0;
        }
        y = note(pen, y, tr!("phone-set-speaker-help"));
    }
    y
}

pub(super) fn resume(app: &App) {
    if !app.playing() && app.current_id().is_some() {
        app.audio.send(AudioCmd::Resume);
    }
}

fn button_name(pen: &Pen, id: Id, label: &str) {
    if let Some(response) = pen.ui.ctx().read_response(id) {
        let _ = widgets::named(response, label);
    }
}

/// Only for a receiver that reported its level. Horizontal drags adjust it,
/// leaving vertical swipes for the list. The ends give precise 1% steps.
fn volume(app: &App, pen: &mut Pen, y: f32, id: Id, level: f32) -> f32 {
    let look = pen.look.clone();
    let mid = y + 46.0;
    let area = Rect::from_min_max(pos2(pen.left + 60.0, mid - 24.0), pos2(pen.right - 60.0, mid + 24.0));
    let (left, right) = (area.left() + 10.0, area.right() - 10.0);
    let mut now = level;
    for (up, x, path, label) in [
        (false, pen.left + 36.0, "M5 12h14", tr!("window-keyboard-volume-down")),
        (true, pen.right - 36.0, "M5 12h14M12 5v14", tr!("window-keyboard-volume-up")),
    ] {
        let at = pos2(x, mid);
        let next = (level + if up { 0.01 } else { -0.01 }).clamp(0.0, 1.0);
        if next == level {
            pen.draw_icon(at, Icon::Path(path), 21.0, look.ink3);
        } else {
            if pen.icon(id.with(up), at, Icon::Path(path), 21.0, look.ink) {
                now = next;
                haptic::play(Haptic::Step);
            }
            button_name(pen, id.with(up), label);
        }
    }
    pen.touch.zone(id, area, pen.layer, owner::Kind::Shelf);
    let tapped = pen.tap(id, area).tapped;
    if !pen.touch.taken {
        if let Some(d) = pen.touch.drag(id) {
            now = ((d.at.x - left) / (right - left)).clamp(0.0, 1.0);
        } else if tapped && let Some(at) = pen.ui.input(|i| i.pointer.interact_pos()) {
            now = ((at.x - left) / (right - left)).clamp(0.0, 1.0);
        }
    }
    if now != level {
        app.audio.send(AudioCmd::SpeakerVolume(app.destination.clone(), now));
        need(pen.ui.ctx(), Need::Next, "speaker volume");
    }
    let percent = (now * 100.0).round() as u32;
    if let Some(response) = pen.ui.ctx().read_response(id) {
        response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(percent), tr!("phone-set-speaker-volume")));
    }
    pen.write(pos2((left + right) * 0.5, y + 14.0), Align::Center, Role::Body, &tr!("player-volume-level", percent = percent), look.ink2, pen.wide() - 2.0 * M);
    let x = egui::lerp(left..=right, now);
    let p = pen.ui.painter();
    p.line_segment([pos2(left, mid), pos2(right, mid)], Stroke::new(3.0, theme::with_alpha(look.ink, 0.2)));
    p.line_segment([pos2(left, mid), pos2(x, mid)], Stroke::new(3.0, look.ink));
    p.circle_filled(pos2(x, mid), 9.0, look.ink);
    mid + 24.0
}

fn note(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink2, pen.wide() - 2.0 * M, usize::MAX) + 14.0
}

fn device(pen: &mut Pen, y: f32, id: Id, title: &str, kind: Kind, status: Option<&str>) -> (f32, bool) {
    let look = pen.look.clone();
    let active = status.is_some();
    let x = pen.left + M + 54.0;
    let w = pen.right - M - x - 30.0;
    let title = widgets::galley_wrapped(pen.ui, title, look::typed(Role::Row, look.text).font, look.ink, w, 2);
    let detail = status.map_or_else(|| kind.label().to_owned(), |s| format!("{} · {s}", kind.label()));
    let detail = widgets::galley_wrapped(pen.ui, &detail, look::typed(Role::Body, look.text).font, look.ink2, w, 3);
    let text_height = title.size().y + 4.0 + detail.size().y;
    let row = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), (text_height + 28.0).max(72.0)));
    if !pen.sees(row) {
        return (row.bottom(), false);
    }
    let tap = if active { Default::default() } else { pen.tap(id, row) };
    if active {
        pen.raised(row.shrink2(vec2(8.0, 0.0)), 24.0, 0.0);
    } else {
        pen.lit(row, tap.press);
        pen.draw_icon(pos2(pen.right - 30.0, row.center().y), Icon::Glyph(icon::CHEVRON_RIGHT), 18.0, look.ink3);
    }
    let glyph = pos2(pen.left + M + 19.0, row.center().y);
    pen.ui.painter().circle_filled(glyph, 19.0, if active { look.raised_hi } else { look.raised });
    pen.draw_icon(glyph, Icon::Glyph(kind.icon()), 20.0, look.ink);
    let top = row.center().y - text_height * 0.5;
    pen.ui.painter().galley(pos2(x, top + title.size().y + 4.0), detail, look.ink2);
    pen.ui.painter().galley(pos2(x, top), title, look.ink);
    (row.bottom(), tap.tapped)
}

#[cfg(test)]
pub(super) fn scenes(mut capture: impl FnMut(&str, &mut super::super::testing::Tested)) {
    let mut app = App::for_tests();
    app.settings_open = true;
    app.mobile.sub = super::settings::Sub::Output;
    app.local_network = true;
    app.destination = Destination::parse("remote:airplay:lounge");
    app.destination_name = "Living room".into();
    app.mobile.output.found = Some(Vec::new());
    app.audio.fake_remote(RemoteState::Playing, Some(0.42));
    capture("speakers-connected", &mut app);
    app.destination = Destination::parse("remote:chromecast:lounge");
    app.audio.fake_remote(RemoteState::Failed(tr!("cast-unreachable").to_owned()), None);
    capture("speakers-disconnected", &mut app);
    app.destination = Destination::default();
    app.destination_name.clear();
    app.audio.fake_remote(RemoteState::Idle, None);
    super::cast::confirmation_scene(&mut app);
    capture("speakers-cast-confirm", &mut app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::super::testing::Tested;
    use super::super::touch::Touch;
    use egui::{Event, PointerButton, Pos2, RawInput};

    // Empty ways give the default AirPlay kind without a socket or discovery.
    fn speaker(id: &str, title: &str) -> Receiver {
        Receiver { id: id.into(), name: title.into(), ways: Vec::new() }
    }

    #[test]
    fn selecting_requires_consent_and_identifies_one_receiver_even_for_a_group() {
        let mut app = App::for_tests();
        let found = [speaker("left", "Studio"), speaker("stereo", "Studio")];
        app.local_network = false;
        select(&mut app, &found[1]);
        assert_eq!(app.destination, Destination::default());
        app.local_network = true;
        select(&mut app, &found[1]);
        assert_eq!(app.destination.key(), "remote:airplay:stereo");
        assert_eq!(selected(&app.destination, &found), Some(&found[1]));
        assert!(selected(&app.destination, &found[..1]).is_none());
        assert!(selected(&Destination::parse("remote:airplay:left,stereo"), &found).is_none());
        assert!(selected(&Destination::parse("remote:chromecast:stereo"), &found).is_none());
    }

    fn tap(app: &mut Tested, size: [f32; 2], found: &[Receiver], state: &RemoteState, id: Id) {
        let ctx = app.ctx.clone();
        let mut touch = Touch::default();
        let screen = Rect::from_min_size(Pos2::ZERO, size.into());
        let mut time = ctx.input(|i| i.time);
        let mut frame = |events| {
            time += 1.0 / 30.0;
            let raw = RawInput { screen_rect: Some(screen), time: Some(time), focused: true, events, ..Default::default() };
            ctx.run_ui(raw, |ui| {
                touch.begin(&ctx);
                let mut pen = Pen::new(app, ui, &mut touch, screen, time);
                rows(app, &mut pen, 60.0, found, state, false);
            }).textures_delta.clear();
        };
        frame(Vec::new());
        let button = ctx.read_response(id).expect("a reachable control").rect;
        assert!(screen.contains_rect(button));
        let pos = button.center();
        for pressed in [true, false] {
            let ev = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            frame(vec![Event::PointerMoved(pos), ev]);
        }
    }

    #[test]
    fn a_failed_speaker_can_retry_and_a_missing_one_can_disconnect() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = App::for_tests();
            app.local_network = true;
            let id = Id::unique("m-speakers");
            let mut found = [speaker("one", &"Long living room name ".repeat(9))];
            tap(&mut app, size, &found, &RemoteState::Idle, id.with((&found[0].id, Kind::AirPlay)));
            assert_eq!(app.destination, Destination::speaker(&found[0]));
            found[0].name = "Studio".into();
            let failed = RemoteState::Failed(tr!("airplay-pairing-refused").to_owned());
            tap(&mut app, size, &found, &failed, id.with("retry"));
            assert_eq!(app.destination_name, "Studio");
            tap(&mut app, size, &[], &failed, id.with("disconnect"));
            assert!(app.destination_name.is_empty());
            assert_eq!(app.destination, Destination::default());
        }
    }
}
