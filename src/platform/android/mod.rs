//! Umbra on Android: where it starts, and what it asks of the system through the small Java
//! shell in `android/`. Learned and in parts adapted from Enormeer (Zyd93/enormeer-ytm-rs),
//! GPL-3.0, as are the changes to eframe, winit and android-activity in `vendor/` that keep
//! the music going without a window.
//!
//! What the light version leaves out keeps the answers `Platform` has of its own.

pub(crate) mod access;
mod bridge;
mod capture;
pub(crate) mod documents;
pub mod media;
mod typing;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use android_activity::AndroidApp;

use super::{BackPhase, Clock, Event, Folders, Haptic, Insets, Platform, Share, SignIn, SignedIn, WidgetRights, tell};
use bridge::Arg;

static FILES: OnceLock<PathBuf> = OnceLock::new();
static CTX: OnceLock<egui::Context> = OnceLock::new();
static ON_SCREEN: AtomicBool = AtomicBool::new(true);
static POWER: Mutex<super::Power> = Mutex::new(super::Power { saver: false, hot: false });
static NET: Mutex<super::Net> = Mutex::new(super::Net { online: false, metered: true });
static SPEAKER_LEVEL: Mutex<Option<(i64, u8)>> = Mutex::new(None);

fn speaker_changed(turn: i64, percent: i32) {
    if turn > 0 && (0..=100).contains(&percent) {
        *SPEAKER_LEVEL.lock().unwrap() = Some((turn, percent as u8));
        wake();
    }
}

/// One browser handoff. Its service ends on success, error, timeout or cancellation.
pub struct Browser(u64);

type Launch = tokio::sync::oneshot::Sender<()>;
static OPENING: Mutex<Option<(u64, Launch)>> = Mutex::new(None);

fn take_launch(slot: &Mutex<Option<(u64, Launch)>>, turn: u64) -> Option<Launch> {
    let mut slot = slot.lock().unwrap();
    if slot.as_ref()?.0 != turn {
        return None;
    }
    slot.take().map(|(_, sender)| sender)
}

impl Browser {
    /// JNI posting the request doesn't mean Android let the browser start.
    pub fn new(turn: u64) -> (Self, impl std::future::Future<Output = anyhow::Error>) {
        let (send, failed) = tokio::sync::oneshot::channel();
        let mut slot = OPENING.lock().unwrap();
        if slot.as_ref().is_none_or(|(id, _)| turn > *id) {
            *slot = Some((turn, send));
        }
        (Self(turn), async move {
            if failed.await.is_err() {
                return std::future::pending().await;
            }
            anyhow::anyhow!(crate::tr!("phone-set-browser-unavailable"))
        })
    }

    fn failed(turn: u64) {
        if let Some(send) = take_launch(&OPENING, turn) {
            let _ = send.send(());
        }
    }

    pub fn open(&self, page: &str) -> anyhow::Result<()> {
        let launched = bridge::run("spotifyBrowser", &[Arg::Long(self.0 as i64), Arg::Text(page)]);
        anyhow::ensure!(launched, crate::tr!("phone-set-browser-unavailable"));
        Ok(())
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        drop(take_launch(&OPENING, self.0));
        bridge::run("spotifyBrowser", &[Arg::Long(self.0 as i64), Arg::Text("")]);
    }
}

#[test]
fn late_browser_failure_cannot_end_a_new_sign_in() {
    let (send, mut receive) = tokio::sync::oneshot::channel();
    let slot = Mutex::new(Some((3, send)));
    assert!(take_launch(&slot, 1).is_none());
    assert!(receive.try_recv().is_err());
    take_launch(&slot, 3).unwrap().send(()).unwrap();
    receive.try_recv().unwrap();
    assert!(take_launch(&slot, 3).is_none());
}

/// The screen as `MainActivity.java` last told it.
struct Screen {
    /// Pixels: left, top, right, bottom, keyboard, back's edge.
    insets: [f32; 6],
    density: f32,
    font_scale: f32,
    no_animations: bool,
}

static SCREEN: Mutex<Screen> = Mutex::new(Screen { insets: [0.0; 6], density: 1.0, font_scale: 1.0, no_animations: false });

/// The app's private folder: settings, sign-ins, history. `None` before `android_main`.
pub fn files_dir() -> Option<PathBuf> {
    FILES.get().cloned()
}

pub fn can_capture() -> bool {
    bridge::text("canCapture").as_deref() == Some("yes")
}

pub fn launcher_icon() -> Option<String> {
    bridge::text("launcherIcon")
}

/// `Europe/Lisbon`.
pub fn time_zone() -> Option<String> {
    bridge::text("timeZone")
}

pub(crate) fn system_proxy(origin: &str) -> Option<String> {
    String::from_utf8(bridge::bytes("systemProxy", origin.as_bytes())?).ok()
}

/// Has the app look at what's new now, with a window or without.
fn wake() {
    eframe::ytm_android::URGENT.store(true, Ordering::Relaxed);
    if let Some(ctx) = CTX.get() {
        // Not `request_repaint`: see `lib.rs`.
        ctx.request_repaint_after(Duration::from_nanos(1));
    }
}

/// One more pass, but not at once. Without a window it would else come at the timer's own pace.
fn again(wait: Duration) {
    eframe::ytm_android::URGENT.store(true, Ordering::Relaxed);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint_after(wait);
    }
}

/// NativeActivity's thread for the app: the phone's `main`.
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let files = app.internal_data_path().unwrap_or_else(|| "/data/data/music.umbra.app/files".into());
    let cache = files.parent().unwrap_or(&files).join("cache");
    for dir in [&files, &cache] {
        let _ = std::fs::create_dir_all(dir);
    }
    // SAFETY: nothing of the app runs yet that reads them. There is no home folder on Android,
    // and its own temporary one can't be written to.
    unsafe {
        std::env::set_var("HOME", &files);
        std::env::set_var("TMPDIR", &cache);
    }
    let _ = FILES.set(files.clone());
    let _ = std::thread::Builder::new().name("documents".into()).spawn(documents::start);
    crate::init_logging();
    log::info!("Umbra {} on Android {}", env!("CARGO_PKG_VERSION"), AndroidApp::sdk_version());

    crate::vault::seal_old(&crate::data_dir());

    // As the PC starts (`desktop_main`).
    crate::stream::init_dev_hooks();
    crate::proxy::init(&files);
    let _ = std::thread::Builder::new().spawn(|| drop(crate::sources::load(&crate::data_dir())));
    let _ = std::thread::Builder::new().spawn(|| crate::backend::sweep_own_parts(&crate::data_dir()));
    crate::preset::load_installed(&crate::preset::themes_dir(&files));

    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        persistence_path: Some(files.join("app.ron")),
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };
    let run = eframe::run_native(
        "umbra-music",
        options,
        Box::new(|cc| {
            let _ = CTX.set(cc.egui_ctx.clone());
            cc.egui_ctx.add_plugin(typing::Typing::default());
            cc.egui_ctx.add_plugin(access::Access::default());
            cc.egui_ctx.set_zoom_factor(1.0);
            crate::create_app(cc)
        }),
    );
    if let Err(e) = run {
        log::error!("stopped: {e}");
    }
    log::logger().flush();
    // The app and its music are one process: nothing of it stays. At once, without the C++
    // side's clearing up, which would take things from under Java's threads.
    // SAFETY: everything is saved, and it takes no pointers.
    unsafe { libc::_exit(0) };
}

fn set_insets(insets: [f32; 6], density: f32) {
    let mut screen = SCREEN.lock().unwrap();
    (screen.insets, screen.density) = (insets, density.max(0.5));
    drop(screen);
    wake();
}

fn set_config(font_scale: f32, no_animations: bool) {
    let mut screen = SCREEN.lock().unwrap();
    (screen.font_scale, screen.no_animations) = (font_scale, no_animations);
    drop(screen);
    tell(Event::Config);
}

fn set_visible(on: bool) {
    ON_SCREEN.store(on, Ordering::Relaxed);
    tell(if on { Event::Started } else { Event::Stopped });
}

fn set_net(net: super::Net) {
    let previous = std::mem::replace(&mut *NET.lock().unwrap(), net);
    if previous != net && ON_SCREEN.load(Ordering::Relaxed) {
        tell(Event::Net(net));
    }
}

fn set_power(power: super::Power) {
    let previous = std::mem::replace(&mut *POWER.lock().unwrap(), power);
    // On a return from the background the new snapshot arrives before Started.
    if previous != power && ON_SCREEN.load(Ordering::Relaxed) {
        tell(Event::Power(power));
    }
}

fn set_back(phase: i32, progress: f32) {
    tell(Event::Back(match phase {
        0 => BackPhase::Start,
        1 => BackPhase::Progress(progress),
        2 => BackPhase::Cancel,
        _ => BackPhase::Commit,
    }));
}

/// The screen is gone and nothing plays, or the listener quits: saves, then the process ends.
fn end() {
    eframe::ytm_android::QUIT.store(true, Ordering::Relaxed);
    wake();
}

/// Who waits for the sign-in page's answer. One page at a time: a new one closes the last.
static SIGNING_IN: Mutex<Option<Sender<SignedIn>>> = Mutex::new(None);

fn signed_in(how: i32, text: String) {
    let answer = match how {
        0 => SignedIn::Cookies(text),
        1 => SignedIn::Closed,
        _ => SignedIn::Failed(text),
    };
    if let Some(waiting) = SIGNING_IN.lock().unwrap().take() {
        let _ = waiting.send(answer);
    }
}

fn clipboard(text: &str, sensitive: bool) {
    let failed = crate::tr!("phone-play-queue-copy-failed");
    let copied = crate::tr!("phone-play-info-copied");
    bridge::run("copy", &[Arg::Text(text), Arg::Flag(sensitive), Arg::Text(failed), Arg::Text(copied)]);
}

pub struct Android;

pub static ANDROID: Android = Android;

impl Platform for Android {
    fn insets(&self) -> Insets {
        let screen = SCREEN.lock().unwrap();
        let points = 1.0 / screen.density;
        let [left, top, right, bottom, keyboard, back_edge] = screen.insets.map(|px| px * points);
        Insets { left, top, right, bottom, keyboard, back_edge }
    }

    fn font_scale(&self) -> f32 {
        SCREEN.lock().unwrap().font_scale.clamp(0.85, 1.3)
    }

    fn no_animations(&self) -> bool {
        SCREEN.lock().unwrap().no_animations
    }

    fn net(&self) -> super::Net {
        *NET.lock().unwrap()
    }

    fn power(&self) -> super::Power {
        *POWER.lock().unwrap()
    }

    fn on_screen(&self) -> bool {
        ON_SCREEN.load(Ordering::Relaxed)
    }

    fn set_icon(&self, id: &str) {
        bridge::run("setIcon", &[Arg::Text(id)]);
    }

    fn bars(&self, dark_icons: bool, hidden: bool) {
        bridge::run("bars", &[Arg::Flag(dark_icons), Arg::Flag(hidden)]);
    }

    fn take_back(&self, on: bool) {
        bridge::run("takeBack", &[Arg::Flag(on)]);
    }

    fn leave(&self) {
        bridge::run("leave", &[]);
    }

    fn quit(&self) {
        bridge::run("close", &[]);
        end();
    }

    fn keep_screen_on(&self, on: bool) {
        bridge::run("keepScreenOn", &[Arg::Flag(on)]);
    }

    fn swift(&self, on: bool) {
        bridge::run("swift", &[Arg::Flag(on)]);
    }

    fn hertz(&self) -> f32 {
        static KNOWN: Mutex<Option<(Instant, f32)>> = Mutex::new(None);
        let mut known = KNOWN.lock().unwrap();
        match *known {
            Some((at, hz)) if at.elapsed() < Duration::from_secs(1) => hz,
            _ => {
                let hz = bridge::text("hertz").and_then(|hz| hz.parse().ok()).filter(|hz| (20.0..1000.0).contains(hz)).unwrap_or(60.0);
                *known = Some((Instant::now(), hz));
                hz
            }
        }
    }

    fn held_at(&self) -> u32 {
        static KNOWN: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
        let mut known = KNOWN.lock().unwrap();
        match *known {
            Some((at, rate)) if at.elapsed() < Duration::from_secs(2) => rate,
            _ => {
                let rate = bridge::text("heldAt").and_then(|rate| rate.parse().ok()).unwrap_or(0);
                *known = Some((Instant::now(), rate));
                rate
            }
        }
    }

    fn marks(&self, liked: Option<bool>, shuffled: bool) {
        bridge::run("marks", &[Arg::Int(liked.map_or(0, |on| 1 + i32::from(on))), Arg::Flag(shuffled)]);
    }

    fn tempo(&self, speed: f32) {
        bridge::run("tempo", &[Arg::Int((speed * 1000.0).round() as i32)]);
    }

    fn looks(&self, all: &str) {
        bridge::run("looks", &[Arg::Text(all)]);
    }

    fn lines(&self, all: &str) {
        bridge::run("lines", &[Arg::Text(all)]);
    }

    fn wants_words(&self) -> bool {
        media::WORDS.load(Ordering::Relaxed)
    }

    fn clock(&self, of: Clock) {
        let _ = media::CLOCK.set(of);
    }

    fn coming(&self, repeat: u8, title: &str, artist: &str) {
        bridge::run("coming", &[Arg::Int(repeat.into()), Arg::Text(title), Arg::Text(artist)]);
    }

    fn songs_told(&self) -> u32 {
        media::SONGS.load(Ordering::Relaxed)
    }

    fn mark_pressed(&self) -> bool {
        media::MARKED.swap(false, Ordering::Relaxed)
    }

    fn again(&self, wait: Duration) {
        again(wait);
    }

    fn beside(&self, before: &str, after: &str) {
        bridge::run("beside", &[Arg::Text(before), Arg::Text(after)]);
    }

    fn widget_rights(&self) -> WidgetRights {
        let all = bridge::text("rights").unwrap_or_default();
        let (rights, song) = all.split_once(' ').unwrap_or_default();
        WidgetRights { pin: rights.contains('p'), lock: rights.contains('l'), maker: rights.contains('m'), lock_seen: rights.contains('s'), refused: rights.contains('n'), bar: rights.contains('i'), notes: rights.contains('b'), song: song.into() }
    }

    fn pin_widget(&self, sort: usize) {
        bridge::run("pin", &[Arg::Int(sort as i32)]);
    }

    fn ask_lock_screen(&self, makers: bool) {
        bridge::run("askLock", &[Arg::Flag(makers)]);
    }

    fn ask_notifications(&self) {
        bridge::run("askNotes", &[]);
    }

    fn widget_picture(&self, ask: &str) -> Option<(usize, usize, Vec<u8>)> {
        let mut all = bridge::bytes("picture", ask.as_bytes())?;
        let side = |i: usize| Some(u32::from_be_bytes(all.get(i..i + 4)?.try_into().ok()?) as usize);
        let (w, h) = (side(0)?, side(4)?);
        all.drain(..8);
        (all.len() == w * h * 4).then_some((w, h, all))
    }

    fn transfer_status(&self, title: &str) {
        bridge::run("transferStatus", &[Arg::Text(title)]);
    }

    fn work(&self, on: bool) {
        bridge::run("working", &[Arg::Flag(on)]);
    }

    fn output_chooser(&self) -> bool {
        bridge::run("routes", &[Arg::Int(2)])
    }

    fn output_name(&self) -> Option<String> {
        bridge::text("route").filter(|s| !s.is_empty())
    }

    fn routes(&self, action: i32) {
        bridge::run("routes", &[Arg::Int(action)]);
    }

    fn speaker_level(&self, turn: i64, percent: i32) {
        bridge::run("speakerLevel", &[Arg::Long(turn), Arg::Int(percent)]);
    }

    fn take_speaker_level(&self) -> Option<(i64, u8)> {
        SPEAKER_LEVEL.lock().unwrap().take()
    }

    fn multicast(&self, on: bool) {
        bridge::run("multicast", &[Arg::Flag(on)]);
    }

    fn download_volumes(&self) -> Vec<(PathBuf, bool, u64)> {
        bridge::text("downloadVolumes").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn folders(&self) -> Folders {
        let files = crate::data_dir();
        Folders { cache: std::env::temp_dir(), files, music: crate::downloads::folder(), free: 0, card: None }
    }

    fn languages(&self) -> Vec<String> {
        bridge::text("languages").map(|all| all.split(',').map(str::to_owned).collect()).unwrap_or_default()
    }

    fn haptic(&self, h: Haptic) {
        bridge::run(
            "haptic",
            &[Arg::Int(match h {
                Haptic::On => 21,
                Haptic::Off => 22,
                Haptic::Confirm => 16,
                Haptic::Reject => 17,
                Haptic::Past => 23,
                Haptic::Back => 24,
                Haptic::Hold => 0,
                Haptic::Lift => 25,
                Haptic::Step => 26,
                Haptic::Stop => 13,
            })],
        );
    }

    fn copy(&self, text: &str) {
        clipboard(text, false);
    }

    fn copy_sensitive(&self, text: &str) {
        clipboard(text, true);
    }

    fn paste(&self) -> Option<String> {
        bridge::text("paste")
    }

    fn can_pick_files(&self) -> bool {
        documents::available()
    }

    fn share(&self, what: Share) {
        match what {
            Share::Text(text) => {
                bridge::run("share", &[Arg::Text(&text)]);
            }
            Share::File { .. } => log::info!("files aren't shared yet"),
        }
    }

    fn open_url(&self, url: &str) {
        bridge::run("openUrl", &[Arg::Text(url)]);
    }

    fn seal(&self, plain: &[u8]) -> Option<Vec<u8>> {
        bridge::bytes("seal", plain)
    }

    fn unseal(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        bridge::bytes("unseal", sealed)
    }

    fn pick(&self, what: super::Pick, many: bool) -> Vec<PathBuf> {
        documents::pick(what, many)
    }

    fn sign_in(&self, site: SignIn) -> SignedIn {
        let (answer, waiting) = channel();
        *SIGNING_IN.lock().unwrap() = Some(answer);
        let page = [Arg::Text(&site.title), Arg::Text(&site.start), Arg::Text(&site.home), Arg::Text(&site.cookies_of), Arg::Text(&site.cookie)];
        if !bridge::run("signIn", &page) {
            return SignedIn::Failed("the sign-in page didn't open".into());
        }
        // The page answers as it closes, whichever way; this is only for one Android lost.
        waiting.recv_timeout(Duration::from_secs(20 * 60)).unwrap_or(SignedIn::Closed)
    }

    fn record_output(&self, to: Option<Sender<super::Sound>>) -> bool {
        capture::record(to)
    }

    fn sign_out(&self) {
        bridge::run("signOut", &[]);
    }
}
