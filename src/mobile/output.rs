//! Android chooses the headphones or speakers for local playback. The separate
//! network permission belongs to Umbra, and survives closing this page.

use std::time::{Duration, Instant};

use egui::Id;

use super::super::App;
use super::network;
use super::pace::{Need, need};
use super::parts::Pen;
use super::settings::{self, Sub};
use crate::audio::{AudioCmd, RemoteState};
use crate::destination::{self, Destination};
use crate::platform;

#[derive(Default)]
pub struct State {
    watching: bool,
    // At startup a saved speaker may have started a listener in the audio engine already.
    listening: Option<bool>,
    speaker: Option<(Destination, u8)>,
    turn: i64,
    pub(super) retry: Option<Destination>,
    #[cfg(test)]
    pub(super) found: Option<Vec<destination::Receiver>>,
}

impl State {
    /// A new session gets a new token even when reconnecting to the same speaker.
    fn level(&mut self, to: &Destination, percent: Option<u8>) -> Option<(i64, i32)> {
        let Some(percent) = percent else {
            return self.speaker.take().map(|_| (0, 0));
        };
        if let Some((route, old)) = &mut self.speaker && route == to {
            if *old == percent {
                return None;
            }
            *old = percent;
        } else {
            self.turn += 1;
            self.speaker = Some((to.clone(), percent));
        }
        Some((self.turn, i32::from(percent)))
    }

    fn requested(&self, turn: i64) -> bool {
        self.speaker.is_some() && self.turn == turn
    }
}

fn sync_volume(app: &mut App, playing: bool) {
    if !platform::PHONE {
        return;
    }
    let percent = if playing && app.local_network {
        app.audio.speaker_volume().map(|level| (100.0 * level).round() as u8)
    } else {
        None
    };
    let state = &mut app.mobile.output;
    let phone = platform::get();
    if let Some((turn, level)) = state.level(&app.destination, percent) {
        phone.speaker_level(turn, level);
    }
    if let Some((turn, level)) = phone.take_speaker_level() && state.requested(turn) {
        app.audio.send(AudioCmd::SpeakerVolume(app.destination.clone(), f32::from(level) / 100.0));
    }
}

fn live() -> bool {
    !cfg!(test) && !super::made_up()
}

/// Never replace the saved consent with a temporary stop. A connected stream
/// keeps playing when the listener is stopped and the screen sleeps.
fn listen(app: &mut App, on: bool) {
    if app.mobile.output.listening.replace(on) == Some(on) {
        return;
    }
    app.speakers_wanted = on.then(Instant::now);
    if live() {
        platform::get().multicast(on);
        if on || !app.local_network {
            app.set_local_network();
        } else {
            // Also stop a queued SetDestination from restarting discovery off screen.
            destination::rest();
        }
    } else if !app.local_network && app.destination.is_remote() {
        app.set_destination(Destination::default(), String::new());
    }
}

fn watch(app: &mut App, on: bool) {
    if app.mobile.output.watching != on {
        app.mobile.output.watching = on;
        if !on {
            app.mobile.output.retry = None;
            super::cast::cancel(app);
        }
        if live() {
            platform::get().routes(i32::from(on));
        }
        if on && app.local_network {
            app.speakers_wanted = Some(Instant::now());
        }
    }
}

pub fn stop(app: &mut App) {
    watch(app, false);
    listen(app, false);
}

/// Runs from the shared app logic, including a pass without a window.
pub fn update(app: &mut App) {
    let state = app.destination.is_remote().then(|| app.audio.remote_state());
    sync_volume(app, matches!(state, Some(RemoteState::Playing)));
    if app.window_hidden || !platform::get().on_screen() {
        stop(app);
        return;
    }
    let open = app.settings_open && app.mobile.sub == Sub::Output && !app.np_open;
    watch(app, open);
    let connecting = matches!(state, Some(RemoteState::Connecting))
        || matches!(state, Some(RemoteState::Idle)) && (app.playing() || app.buffering);
    let active = app.local_network && (open || connecting);
    listen(app, active);
}

pub(super) fn searching(app: &App) -> bool {
    app.speakers_wanted.is_some_and(|t| t.elapsed() < Duration::from_secs(8))
}

pub(super) fn refresh(app: &mut App) {
    if !app.local_network || !app.mobile.output.watching {
        return;
    }
    app.speakers_wanted = Some(Instant::now());
    if live() {
        destination::stop_looking();
        destination::discover();
    }
}

fn local(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let mut name = platform::get().output_name();
    // Routes.java gives back a single newline once if all the system panels failed.
    if name.as_deref() == Some("\n") {
        app.toast(tr!("phone-set-output-unavailable"));
        name = platform::get().output_name();
    }
    let title = name.as_deref().unwrap_or_else(|| tr!("settings-system-default"));
    if app.destination.is_remote() || !cfg!(target_os = "android") {
        return pen.heading(y, id, title, Some(tr!("phone-set-output-local")), None).0;
    }
    let (end, open) = pen.card(y, id, title, tr!("phone-set-output-choose-why"), tr!("phone-set-output-choose"));
    if open && !platform::get().output_chooser() {
        app.toast(tr!("phone-set-output-unavailable"));
    }
    end
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-output");
    let y = settings::head(app, pen, id, at, tr!("settings-output-device"));
    if app.mobile.sub != Sub::Output {
        stop(app);
        return y;
    }
    let y = local(app, pen, id.with("local"), y);
    let more = (app.local_network && !searching(app)).then(|| tr!("ui-suggested-refresh"));
    let (y, again) = pen.heading(y + 26.0, id, tr!("settings-on-your-network"), None, more);
    if again {
        refresh(app);
    }
    let (mut y, tapped) = settings::toggle(pen, y - 10.0, id.with("consent"), tr!("phone-set-output-find"), tr!("phone-set-output-consent"), app.local_network);
    if tapped {
        app.local_network = !app.local_network;
        if !app.local_network {
            app.mobile.output.retry = None;
            super::cast::cancel(app);
        }
        update(app);
    }
    if !app.local_network {
        return y;
    }
    let looking = searching(app);
    if looking {
        let more = !super::speakers::receivers(app).is_empty();
        y = network::note(pen, y + 8.0, if more { tr!("settings-speakers-searching-more") } else { tr!("settings-airplay-searching") });
    }
    // Receivers are announced on a worker without UI callbacks.
    if app.mobile.output.watching {
        need(pen.ui.ctx(), Need::In(Duration::from_millis(if looking { 350 } else { 1000 })), "nearby speakers");
    }
    super::speakers::draw(app, pen, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;
    use super::super::super::testing::Memory;
    use crate::destination::Kind;

    #[test]
    fn hardware_volume_follows_only_the_live_receiver() {
        let a = Destination::parse("remote:airplay:one");
        let b = Destination::parse("remote:chromecast:two");
        let mut state = State::default();
        assert_eq!(state.level(&a, None), None);
        assert_eq!(state.level(&a, Some(40)), Some((1, 40)));
        assert_eq!(state.level(&a, Some(40)), None);
        assert_eq!(state.level(&a, Some(38)), Some((1, 38)));
        assert!(state.requested(1));
        assert_eq!(state.level(&b, Some(38)), Some((2, 38)));
        assert!(!state.requested(1));
        assert!(state.requested(2));
        assert_eq!(state.level(&b, None), Some((0, 0)));
        assert!(!state.requested(2));
        assert_eq!(state.level(&b, Some(30)), Some((3, 30)));
        assert!(!state.requested(2));
    }

    #[test]
    fn permission_survives_sleep_but_listeners_do_not() {
        let mut app = App::for_tests();
        (app.settings_open, app.mobile.sub) = (true, Sub::Output);
        update(&mut app);
        assert!(app.mobile.output.watching && !app.local_network && !searching(&app));
        let mut now = 0.0;
        let consent = Id::unique("m-output").with("consent");
        tap(&mut app, &mut now, [360.0, 640.0], consent);
        assert!(app.local_network && searching(&app));
        let mut saved = Memory::default();
        app.save_settings(&mut saved);
        assert_eq!(saved.0["local_network"], "1");
        app.window_hidden = true;
        update(&mut app);
        assert!(!app.mobile.output.watching && !searching(&app) && app.local_network);
        refresh(&mut app);
        assert!(!searching(&app));
        app.window_hidden = false;
        update(&mut app);
        assert!(searching(&app));
        app.mobile.sub = Sub::None;
        update(&mut app);
        assert!(!app.mobile.output.watching && !searching(&app) && app.local_network);
    }

    #[test]
    fn revoking_access_returns_music_to_the_system() {
        let mut app = App::for_tests();
        (app.settings_open, app.mobile.sub, app.local_network) = (true, Sub::Output, true);
        app.destination = Destination::Remote { kind: Kind::AirPlay, members: vec!["speaker".into()] };
        update(&mut app);
        assert!(searching(&app));
        app.local_network = false;
        update(&mut app);
        assert_eq!(app.destination, Destination::default());
        assert!(app.destination_name.is_empty() && !searching(&app));
    }
}
