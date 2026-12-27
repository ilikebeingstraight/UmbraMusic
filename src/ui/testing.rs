//! What the tests of the whole app use: an `App` that touches neither the network nor the
//! sound card, in a folder of its own, and settings kept in memory.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::{Sender, unbounded};
use souvlaki::MediaControlEvent;

use super::{App, Channels, clock, mobile};
use crate::audio::{self, Silent};
use crate::backend::{Backend, Offline, Req};

thread_local! {
    /// How far this test has set `clock` ahead, in seconds.
    pub static AHEAD: Cell<f64> = const { Cell::new(0.0) };
}

/// Settings kept in memory.
#[derive(Default)]
pub struct Memory(pub BTreeMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

/// The phone's `App` with everything outside it played by the test. Used as the `App` itself.
pub struct Tested {
    app: App,
    pub ctx: egui::Context,
    /// Turns the songs.
    pub silent: Silent,
    asked: Arc<Offline>,
    media: Sender<MediaControlEvent>,
    /// The player or the backend has news, which wakes the real app.
    woken: Arc<AtomicBool>,
    dir: PathBuf,
}

impl App {
    pub(super) fn for_tests() -> Tested {
        Self::for_tests_with(&Memory::default())
    }

    /// One that starts with these settings.
    pub(super) fn for_tests_with(settings: &Memory) -> Tested {
        mobile::test_on(true);
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("umbra-app-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        let (audio_tx, audio_rx) = unbounded();
        let (resp_tx, resp_rx) = unbounded();
        let (media, media_rx) = unbounded();
        let woken = Arc::new(AtomicBool::new(false));
        let wake = || {
            let woken = woken.clone();
            move || woken.store(true, Ordering::Relaxed)
        };
        let (audio, silent) = audio::silent(1.0, audio_tx, wake());
        let (backend, asked) = Backend::offline(dir.clone(), resp_tx, audio.clone(), silent.clone(), Arc::new(wake())).unwrap();
        let ctx = egui::Context::default();
        crate::theme::install_style(&ctx);
        crate::theme::install_fonts(&ctx, "inter", &[]);
        let mut app = App::new(backend, audio, Channels { resp_rx, audio_rx, media_rx }, None, None, Some(settings), None);
        // It would keep this computer awake while a song "plays".
        app.awake = None;
        Tested { app, ctx, silent, asked, media, woken, dir }
    }
}

impl Tested {
    /// What was asked of YouTube Music and the others since the last call.
    pub fn asked(&self) -> Vec<Req> {
        self.asked.take().into_iter().map(|(req, _)| req).collect()
    }

    /// `secs` go past with no window: the songs play, and the app does its work ten times a
    /// second. egui's time stands still, as it does then.
    pub fn pass(&mut self, secs: f64) {
        const STEP: f64 = 0.1;
        for _ in 0..(secs / STEP).round().max(1.0) as usize {
            AHEAD.set(AHEAD.get() + STEP);
            self.silent.advance(Duration::from_secs_f64(STEP));
            let ctx = self.ctx.clone();
            let now = ctx.input(|i| i.time);
            self.app.engine_tick(&ctx, now, clock());
        }
    }

    /// A button in the notification, on the lock screen or on the headphones.
    pub fn press(&self, button: MediaControlEvent) {
        let _ = self.media.send(button);
        self.woken.store(true, Ordering::Relaxed);
    }

    /// `secs` go past with the screen off, as Android has it: the app works only when it asked
    /// to or something woke it, and `each` looks at it after every such pass. This is what
    /// eframe does without a window (`run_logic_without_window` and `ytm_android` in
    /// vendor/eframe). Gives how many passes it took.
    pub fn screen_off(&mut self, secs: f64, mut each: impl FnMut(&App)) -> usize {
        use eframe::App as _;
        const STEP: f64 = 0.1;
        let slowest = eframe::ytm_android::TICK_MS.load(Ordering::Relaxed) as f64 / 1000.0;
        let hidden = egui::RawInput {
            viewports: std::iter::once((egui::ViewportId::ROOT, egui::ViewportInfo { minimized: Some(true), ..Default::default() })).collect(),
            ..Default::default()
        };
        let asked = Arc::new(Mutex::new(None::<Duration>));
        self.ctx.set_request_repaint_callback({
            let asked = asked.clone();
            move |info| {
                let mut soonest = asked.lock().unwrap();
                *soonest = Some(soonest.map_or(info.delay, |s| s.min(info.delay)));
            }
        });
        // One pass as the window goes.
        let (mut passes, mut due) = (0, 0.0);
        for step in 1..=(secs / STEP).round() as usize {
            let now = step as f64 * STEP;
            AHEAD.set(AHEAD.get() + STEP);
            self.silent.advance(Duration::from_secs_f64(STEP));
            if self.woken.swap(false, Ordering::Relaxed) || due <= now {
                due = f64::INFINITY;
                let (ctx, mut frame) = (self.ctx.clone(), eframe::Frame::_new_kittest());
                let _ = ctx.run_logic(&hidden, |ctx| self.app.logic(ctx, &mut frame));
                passes += 1;
                each(&self.app);
            }
            if let Some(wait) = asked.lock().unwrap().take() {
                due = due.min(now + wait.as_secs_f64().max(slowest));
            }
        }
        self.ctx.set_request_repaint_callback(|_| {});
        passes
    }

    /// One frame on a screen of `size`, drawn as the phone draws it, at `time` on egui's clock.
    pub fn frame(&mut self, size: [f32; 2], time: f64) -> egui::FullOutput {
        self.frame_with(size, time, Vec::new())
    }

    /// [`Self::frame`] with what the finger or a key did.
    pub fn frame_with(&mut self, size: [f32; 2], time: f64, events: Vec<egui::Event>) -> egui::FullOutput {
        use eframe::App as _;
        let mut raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())), time: Some(time), focused: true, events, ..Default::default() };
        let (ctx, mut frame) = (self.ctx.clone(), eframe::Frame::_new_kittest());
        self.app.raw_input_hook(&ctx, &mut raw);
        let mut out = ctx.run_ui(raw, |ui| {
            self.app.logic(&ctx, &mut frame);
            self.app.ui(ui, &mut frame);
        });
        // There's no graphics card to hand the pictures to.
        out.textures_delta.clear();
        out
    }
}

impl Deref for Tested {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl DerefMut for Tested {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

impl Drop for Tested {
    fn drop(&mut self) {
        // Its history file is open until then.
        self.app.listening.quit();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

mod tests {
    use super::*;
    use crate::model::Track;
    use crate::ui::{Page, Repeat};

    fn songs(n: usize) -> Vec<Track> {
        (0..n).map(|i| Track { id: format!("song{i}"), title: format!("Song {i}"), duration: Some(30), ..Default::default() }).collect()
    }

    fn playing(app: &Tested) -> Option<&str> {
        app.current().filter(|_| app.playing()).map(|t| t.id.as_str())
    }

    #[test]
    fn songs_follow_each_other_with_no_window_network_or_sound_card() {
        // Twice in one process, as a phone may build it again.
        for gapless in ["1", "0"] {
            let mut settings = Memory::default();
            settings.0.insert("gapless".into(), gapless.into());
            settings.0.insert("autoplay".into(), "0".into());
            let mut app = App::for_tests_with(&settings);
            app.asked();
            app.play_list(songs(3), 0);
            app.pass(1.0);
            assert_eq!(playing(&app), Some("song0"), "gapless {gapless}");
            assert!(app.asked().iter().any(|r| matches!(r, Req::Play { video_id, .. } if video_id == "song0")));
            app.pass(30.0);
            assert_eq!(playing(&app), Some("song1"), "gapless {gapless}");
            let staged = app.asked().iter().any(|r| matches!(r, Req::StageNext { video_id, .. } if video_id == "song1"));
            assert_eq!(staged, gapless == "1");
            app.pass(62.0);
            assert_eq!(playing(&app), None, "the queue is over");
            app.queue.repeat = Repeat::All;
            app.play_list(songs(2), 1);
            app.pass(33.0);
            assert_eq!(playing(&app), Some("song0"), "gapless {gapless}");
        }
    }

    #[test]
    fn three_songs_play_on_with_the_screen_off() {
        for gapless in ["1", "0"] {
            let mut settings = Memory::default();
            settings.0.insert("gapless".into(), gapless.into());
            settings.0.insert("autoplay".into(), "0".into());
            let mut app = App::for_tests_with(&settings);
            app.play_list(songs(3), 0);
            app.frame([412.0, 892.0], 0.0);
            let mut heard = Vec::new();
            let mut held = true;
            let passes = app.screen_off(88.0, |app| {
                // What the service is told: silent for a moment between two songs, it would
                // let the processor sleep, and the next song would never start.
                held &= app.playing() || app.buffering;
                let song = app.current().map(|t| t.id.clone()).unwrap_or_default();
                if heard.last() != Some(&song) {
                    heard.push(song);
                }
            });
            assert_eq!(heard, ["song0", "song1", "song2"], "gapless {gapless}");
            assert!(held && app.playing(), "gapless {gapless}");
            assert!(passes < 60, "{passes} passes in a minute and a half: a battery drain");
            app.screen_off(5.0, |_| {});
            assert_eq!(playing(&app), None, "the queue is over");
        }
    }

    #[test]
    fn the_notifications_buttons_work_with_the_screen_off() {
        let mut app = App::for_tests();
        app.play_list(songs(3), 0);
        app.frame([412.0, 892.0], 0.0);
        app.screen_off(5.0, |_| {});
        app.press(MediaControlEvent::Pause);
        app.screen_off(1.0, |_| {});
        assert_eq!(playing(&app), None);
        // Paused, nothing keeps the app at work, and it still hears the next button.
        let idle = app.screen_off(60.0, |_| {});
        assert!(idle < 10, "{idle} passes in a minute of silence");
        app.press(MediaControlEvent::Next);
        app.screen_off(1.0, |_| {});
        assert_eq!(playing(&app), Some("song1"));
        app.press(MediaControlEvent::Previous);
        app.screen_off(1.0, |_| {});
        assert_eq!(playing(&app), Some("song0"));
    }

    #[test]
    fn an_interruption_immediately_after_next_holds_the_new_song() {
        let mut app = App::for_tests();
        app.play_list(songs(2), 0);
        app.pass(1.0);
        assert_eq!(playing(&app), Some("song0"));
        app.silent.hold();
        app.next();
        app.press(MediaControlEvent::Pause);
        app.pass(0.1);
        app.silent.release();
        app.pass(0.5);
        assert!(!app.playing() && !app.buffering);
        assert_eq!(app.resume_at, Some(Duration::ZERO));
        app.press(MediaControlEvent::Play);
        app.pass(0.5);
        assert_eq!(playing(&app), Some("song1"));
    }

    #[test]
    fn an_interruption_beats_a_shared_song_even_in_the_same_pass() {
        use crate::backend::{LinkTo, LinkUse, Resp};
        use crate::link::Link;
        use crate::ui::Action;
        let mut app = App::for_tests();
        app.play_list(songs(2), 0);
        app.pass(1.0);
        let (tx, rx) = unbounded();
        app.ch.resp_rx = rx;
        let link = Link::Song { id: "song1".into(), list: None, start: None };
        let reply = |ask| Resp::Link { link: link.clone(), to: LinkUse::Open(ask), found: Ok(LinkTo::Song(songs(2).remove(1))) };
        app.apply(Action::OpenLink(link.clone(), false));
        let first = app.link_asks;
        app.press(MediaControlEvent::Pause);
        tx.send(reply(first)).unwrap();
        app.pass(0.5);
        assert!(app.link_pending.is_none() && !app.playing());
        assert_eq!(app.current_id(), Some("song0"));

        app.apply(Action::OpenLink(link.clone(), false));
        tx.send(reply(first)).unwrap();
        app.pass(0.5);
        assert!(app.link_pending.is_some() && !app.playing());
        tx.send(reply(app.link_asks)).unwrap();
        app.pass(0.5);
        assert_eq!(playing(&app), Some("song1"));

        let artist = Link::Resolve("https://music.youtube.com/@artist".into());
        app.apply(Action::OpenLink(artist.clone(), false));
        app.press(MediaControlEvent::Stop);
        app.pass(0.5);
        assert_eq!(app.link_pending, Some(artist));
    }

    #[test]
    fn the_first_requests_wait_for_the_first_frame() {
        let mut app = App::for_tests();
        app.pass(0.5);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::Home(..))));
        app.frame([412.0, 892.0], 0.0);
        assert_eq!(app.asked().iter().filter(|r| matches!(r, Req::Home(..))).count(), 1);
        app.frame([412.0, 892.0], 0.1);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::Home(..))));
    }

    #[test]
    fn a_phone_goes_by_its_own_settings_and_leaves_the_pcs_as_they_were() {
        let mut settings = Memory::default();
        for (k, v) in [("discord_enabled", "1"), ("close_to_tray", "1"), ("np_art", "0"), ("volume", "0.3"), ("phone_haptics", "0")] {
            settings.0.insert(k.into(), v.into());
        }
        let mut app = App::for_tests_with(&settings);
        assert!(!app.discord_enabled && !app.close_to_tray && !app.mobile.prefs.haptics);
        app.mobile.prefs.grid = true;
        app.save_to(&mut settings);
        let saved = |k: &str| settings.0.get(k).map(String::as_str);
        assert_eq!((saved("discord_enabled"), saved("close_to_tray"), saved("np_art")), (Some("1"), Some("1"), Some("0")));
        assert_eq!((saved("volume"), saved("smooth_scroll")), (Some("0.3"), Some("1")));
        assert_eq!((saved("phone_haptics"), saved("phone_grid"), saved("gapless")), (Some("0"), Some("1"), Some("1")));
    }

    #[test]
    fn an_offline_page_is_tried_again_by_the_clock_that_never_stops() {
        let mut app = App::for_tests();
        app.asked();
        let ctx = app.ctx.clone();
        let reached = |app: &Tested| app.asked().iter().filter(|r| matches!(r, Req::Reachable)).count();
        app.poll_online(&ctx, 0.0);
        assert_eq!(reached(&app), 0);
        app.poll_online(&ctx, 1000.0);
        app.poll_online(&ctx, 1000.1);
        assert_eq!(reached(&app), 1);
    }

    #[test]
    fn a_list_from_a_sheet_plays_without_a_source() {
        let mut app = App::for_tests();
        app.page = Page::Album("album".into());
        app.play_loose(songs(2), 1);
        app.pass(1.0);
        assert_eq!((playing(&app), app.queue_source.is_none()), (Some("song1"), true));
        // The song that plays: a press pauses it.
        app.play_loose(songs(2), 1);
        app.pass(0.5);
        assert_eq!(playing(&app), None);
    }
}
