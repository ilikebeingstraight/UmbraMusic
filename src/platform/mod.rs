//! What Umbra asks of the system it runs on. One trait, an Android body (JNI) and a desktop
//! stub. Nothing outside this folder names a Java class or checks which system it is on.
//!
//! The trait and the events are whole from the start, so the phone's modules can be written
//! before the Android side answers: what nothing calls yet isn't a mistake.
#![allow(dead_code)]

#[cfg(target_os = "android")]
pub mod android;
#[cfg(not(target_os = "android"))]
pub mod desktop;

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// Dp. `bottom` is the navigation bar alone; `keyboard` is counted from the screen's bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets { pub left: f32, pub top: f32, pub right: f32, pub bottom: f32, pub keyboard: f32, pub back_edge: f32 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Net { pub online: bool, pub metered: bool }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Power { pub saver: bool, pub hot: bool }
#[derive(Clone, Debug)]
pub struct Folders {
    pub files: PathBuf, pub cache: PathBuf, pub music: PathBuf, pub free: u64,
    /// The app's own folder on the SD card, while there is one in the phone.
    pub card: Option<PathBuf>,
}

/// Named for the moment, not the feeling: section 2.6 of the spec says which is used where.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Haptic { On, Off, Confirm, Reject, Past, Back, Hold, Lift, Step, Stop }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextKind { Plain, Search, Name, Url, Code, Secret, Lines }
/// Places are counted in characters, as egui does; the Android side converts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextState { pub text: String, pub sel: Range<usize>, pub composing: Option<Range<usize>> }

#[derive(Clone, Debug)]
pub enum Share { Text(String), File { path: PathBuf, mime: String } }
/// `Save` returns an Android staging path until `filepick::finish`, or the chosen path on desktop.
#[derive(Clone, Debug)]
pub enum Pick { Audio, Picture, Lyrics, Json, Font, Save { name: String } }
/// This phone's own sound, one channel, as `Platform::record_output` sends it.
#[derive(Clone, Debug)]
pub struct Sound { pub rate: u32, pub samples: Vec<f32> }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Right { Notify, Microphone, ReadMusic, WriteMusic }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Allowed { Yes, No, Never }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SystemPage { ThisApp, OpenLinks, Notifications }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteId { Downloads, Upload, Transfer, Problem, SignedOut }
/// A plain notification. `done`: a bar, 0 to 1. `link`: what a tap opens, as `deeplink` reads it.
#[derive(Clone, Debug)]
pub struct Note { pub id: NoteId, pub title: String, pub text: String, pub done: Option<f32>, pub link: Option<String> }

/// All the media card, the lock screen, the widget and the car need. Sent on a change only.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub title: String, pub artist: String, pub album: String,
    /// A file on this phone, at most 512 px.
    pub cover: Option<PathBuf>,
    pub length: Option<Duration>, pub at: Duration, pub speed: f32,
    pub playing: bool, pub loading: bool,
    pub shuffle: bool, pub repeat: u8, pub liked: bool,
    /// Volume of a network speaker, 0 to 1: the volume keys then turn that.
    pub speaker_volume: Option<f32>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaCmd { Play, Pause, Toggle, Next, Prev, Stop, Seek(Duration), Step(i64), Shuffle, Repeat, Like, Volume(f32) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed { Recognize, Resume, Like, Shuffle }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackPhase { Start, Progress(f32), Cancel, Commit }

/// For TalkBack: section 2.12.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind { Button, Toggle(bool), Tab(bool), Slider { now: i32, of: i32 }, Text, Heading, Field, Item }
#[derive(Clone, Debug, PartialEq)]
pub struct Node { pub id: u64, pub rect: [f32; 4], pub kind: NodeKind, pub label: String, pub value: String }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeAct { Tap, Hold, More, Less, ScrollForward, ScrollBack }

/// What the system tells the app. Taken once a pass, at the start of `App::engine_tick`.
#[derive(Clone, Debug)]
pub enum Event {
    Back(BackPhase),
    /// A link opened with, or shared to, the app; or `umbramusic://search`, `liked`, `downloads`.
    Link(String),
    /// Our own tile, widget or icon shortcut was pressed. Never sent for a link (5.5).
    Pressed(Pressed),
    /// Audio files shared to the app, already copied to the cache folder.
    Files(Vec<PathBuf>),
    Text { id: u64, state: TextState },
    /// The keyboard's own button: search, done, next.
    TextDone { id: u64 },
    Right(Right, bool),
    Net(Net), Power(Power),
    /// System audio interruptions are local, even when a guest can control the room.
    AudioInterrupted { transient: bool },
    AudioFocusGained,
    /// Font size, dark mode, language, refresh rate or fold changed: read them again.
    Config,
    /// The app went out of sight: save, settle what waits for Undo, drop pictures.
    Stopped,
    Started,
    /// Another activity took over the running app: send it bars, back and keep-awake again.
    NewScreen,
    /// Pulled off the list of recent apps. The process goes on until `quit`.
    Swiped,
    /// Android's `onTrimMemory` level.
    Trim(i32),
    /// The SD card came or went: `folders()` has changed.
    Card(bool),
    Pip(bool),
    Node(u64, NodeAct),
}

/// In ms, as it's heard; under 0 while a song still loads.
pub type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

/// What this phone lets widgets do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WidgetRights {
    /// They can be put on the home screen from the app.
    pub pin: bool,
    /// Umbra may stand over the lock screen.
    pub lock: bool,
    /// The phone's maker has switches of its own for that.
    pub maker: bool,
    /// It has stood there before, so they are on.
    pub lock_seen: bool,
    /// One that was asked for hasn't come: Xiaomi refuses without a word.
    pub refused: bool,
    /// The bar at the camera can have a look of ours, and notifications are allowed for it.
    pub bar: bool,
    pub notes: bool,
    /// Another one means that the song or its cover has changed.
    pub song: String,
}

/// What has an answer here isn't in the phone app yet: it is what a system without it says.
pub trait Platform: Send + Sync {
    // The screen
    fn insets(&self) -> Insets;
    /// 1.0 on Android: there egui's zoom follows the text size setting, the whole app with it.
    fn font_scale(&self) -> f32 {
        1.0
    }
    fn dark(&self) -> Option<bool> {
        None
    }
    /// Android's wallpaper colour (12 and later), as 0xRRGGBB.
    fn accent(&self) -> Option<u32> {
        None
    }
    fn no_animations(&self) -> bool;
    fn on_screen(&self) -> bool;
    fn bars(&self, dark_icons: bool, hidden: bool);
    /// Whether Back does something in the app. Off: Android's own back-to-home.
    fn take_back(&self, on: bool);
    /// To the home screen; the app goes on. `quit` ends it: saved first, then the process.
    fn leave(&self);
    fn quit(&self);
    fn restart(&self) {}
    /// The first frame is up: Android's splash may go.
    fn drawn(&self) {}
    fn keep_screen_on(&self, on: bool);
    /// Something moves: the screen is to show as many pictures a second as it can.
    fn swift(&self, _on: bool) {}
    /// How many it shows now. Cheap to ask, but a moment behind.
    fn hertz(&self) -> f32 {
        60.0
    }
    /// How many the phone holds us at although its screen could do more; 0 when it doesn't.
    fn held_at(&self) -> u32 {
        0
    }
    fn pip(&self, _wanted: bool, _width: u32, _height: u32) -> bool {
        false
    }

    // The phone
    fn net(&self) -> Net {
        // Until Android has a network signal, optional artwork must respect mobile data limits.
        Net { online: true, metered: PHONE }
    }
    fn power(&self) -> Power {
        Power::default()
    }
    fn folders(&self) -> Folders;
    /// App-specific music directories, removable media and available bytes.
    fn download_volumes(&self) -> Vec<(PathBuf, bool, u64)> {
        Vec::new()
    }
    /// What Android lets one app use, in MB: sizes the picture budgets.
    fn memory_mb(&self) -> u32 {
        256
    }
    /// The proxy of the network in use, as `proxy.rs` reads one.
    fn proxy(&self) -> Option<String> {
        None
    }
    fn languages(&self) -> Vec<String>;
    /// Our language, told to Android's own settings. Empty: as the phone.
    fn set_language(&self, _tag: &str) {}
    fn haptic(&self, h: Haptic);

    // Typing. Android needs none of these: any `egui::TextEdit` with the focus brings up the
    // keyboard and is typed into (android/typing.rs). `id` is the egui id's value of the field
    // that has the focus.
    fn text_begin(&self, _id: u64, _state: &TextState, _kind: TextKind) {}
    fn text_set(&self, _id: u64, _state: &TextState) {}
    fn text_end(&self, _id: u64) {}
    fn copy(&self, text: &str);

    /// For links granting access. Android can conceal their clipboard preview.
    fn copy_sensitive(&self, text: &str) {
        self.copy(text);
    }
    fn paste(&self) -> Option<String>;

    // Out of the app
    fn share(&self, what: Share);
    fn open_url(&self, url: &str);
    fn open_file(&self, _path: &Path) {}
    /// Shows a folder of the shared storage in the phone's file manager. False: none answered.
    fn open_folder(&self, _path: &Path) -> bool {
        false
    }
    /// A new or moved file in the shared storage: other players and Files should see it.
    fn added_file(&self, _path: &Path) {}
    fn save_picture(&self, _jpeg: &[u8], _name: &str) -> bool {
        false
    }
    fn system_page(&self, _page: SystemPage) {}
    fn set_icon(&self, _id: &str) {}
    /// A shortcut of its own on the home screen, for a playlist or an album.
    fn pin_to_home(&self, _label: &str, _link: &str, _cover: Option<&Path>) -> bool {
        false
    }
    /// Android's own chooser for headphones and Bluetooth, and the name of what's in use.
    fn output_chooser(&self) -> bool {
        false
    }
    /// Stop (0) or start (1) route callbacks, or open the system chooser (2).
    fn routes(&self, _action: i32) {}
    /// Publish a receiver's confirmed level. Turn zero restores local volume keys.
    fn speaker_level(&self, _turn: i64, _percent: i32) {}
    /// Latest absolute request from the system, tagged with the route it came from.
    fn take_speaker_level(&self) -> Option<(i64, u8)> {
        None
    }
    fn output_name(&self) -> Option<String> {
        None
    }
    fn note(&self, _n: Note) {}
    fn note_off(&self, _id: NoteId) {}

    // Rights. `ask` answers with `Event::Right`.
    fn allowed(&self, _r: Right) -> Allowed {
        Allowed::No
    }
    fn ask(&self, r: Right) {
        tell(Event::Right(r, false));
    }

    // While music plays
    fn media(&self, _m: Option<&Media>) {}
    /// For the player's extra buttons outside the app: whether its song is liked (`None`: it
    /// can't be, signed out), and shuffle.
    fn marks(&self, _liked: Option<bool>, _shuffled: bool) {}
    /// How fast songs play, 1 as they are.
    fn tempo(&self, _speed: f32) {}
    /// How the widgets and the lock screen look (`Looks.java`).
    fn looks(&self, _all: &str) {}
    /// The song's timed words, a line each (`homescreen::lines`).
    fn lines(&self, _all: &str) {}
    /// A screen is on and there is a widget or lock screen for these words.
    fn wants_words(&self) -> bool {
        true
    }
    /// Where the song is, for what is drawn outside the app: asked at any time, from any thread.
    fn clock(&self, _of: Clock) {}
    /// What comes after this song, and what is repeated: 0 nothing, 1 all, 2 this song.
    fn coming(&self, _repeat: u8, _title: &str, _artist: &str) {}
    /// How many songs the player outside was told of. It drops the words with each.
    fn songs_told(&self) -> u32 {
        0
    }
    /// Whether like, shuffle or repeat was pressed out there since the last time this was asked.
    fn mark_pressed(&self) -> bool {
        false
    }
    /// One more pass about this long from now, with a window or without.
    fn again(&self, _wait: Duration) {}
    /// The covers of the songs before and after the one that plays, as `cover_source` has them.
    fn beside(&self, _before: &str, _after: &str) {}
    fn widget_rights(&self) -> WidgetRights {
        WidgetRights::default()
    }
    fn pin_widget(&self, _sort: usize) {}
    /// Opens the phone's switch for the lock screen, or its maker's.
    fn ask_lock_screen(&self, _makers: bool) {}
    /// Android's question whether notifications may be shown.
    fn ask_notifications(&self) {}
    /// A picture of a widget (`Widget.preview`; the song follows, `songpick::told`), its width, height and RGBA. Takes a moment.
    fn widget_picture(&self, _ask: &str) -> Option<(usize, usize, Vec<u8>)> {
        None
    }
    /// Holds the processor, and Wi-Fi while something downloads. Released when both are false.
    fn awake(&self, _playing: bool, _fetching: bool) {}
    /// Downloads, uploads or a transfer run: keeps the process alive for them, music or not (5.5).
    fn work(&self, _on: bool) {}
    /// The transfer has its own lifetime, independent of concurrent downloads.
    fn transfer_status(&self, _title: &str) {}
    fn multicast(&self, _on: bool) {}

    // Secrets: a key in Android's Keystore. `None` when there is none to use.
    fn seal(&self, _plain: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn unseal(&self, _sealed: &[u8]) -> Option<Vec<u8>> {
        None
    }

    /// Whether there's a picker for files at all: a phone can be without a files app.
    fn can_pick_files(&self) -> bool { !PHONE }
    /// Block until answered: never call these on the UI thread.
    fn sign_in(&self, site: SignIn) -> SignedIn;
    fn sign_out(&self);
    fn pick(&self, _what: Pick, _many: bool) -> Vec<PathBuf> {
        Vec::new()
    }
    /// This phone's own sound, for Recognize; `None` stops it. False: refused, or before Android 10.
    fn record_output(&self, _to: Option<std::sync::mpsc::Sender<Sound>>) -> bool {
        false
    }

    // TalkBack
    fn reader_on(&self) -> bool {
        false
    }
    fn nodes(&self, _all: Arc<Vec<Node>>) {}
}

/// Mirrors `login::Site` and `login::Outcome`, so this folder needs nothing of the app's.
#[derive(Clone, Debug)]
pub struct SignIn {
    pub title: String,
    pub start: String,
    pub home: String,
    pub cookies_of: String,
    /// The one only a signed-in session has.
    pub cookie: String,
}
#[derive(Clone, Debug)]
pub enum SignedIn { Cookies(String), Closed, Failed(String) }

/// This build is for a phone: Android, or iOS one day.
pub const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

static SET: OnceLock<&'static dyn Platform> = OnceLock::new();
static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());
type Wake = Arc<dyn Fn() + Send + Sync>;
static WAKE: Mutex<Option<Wake>> = Mutex::new(None);

/// The system's own, unless another was set.
pub fn get() -> &'static dyn Platform {
    #[cfg(target_os = "android")]
    let own = &android::ANDROID;
    #[cfg(not(target_os = "android"))]
    let own = &desktop::DESKTOP;
    SET.get().copied().unwrap_or(own)
}

pub fn set(p: &'static dyn Platform) {
    if SET.set(p).is_err() {
        log::warn!("platform: set twice");
    }
}

/// Any thread. Wakes the app, with or without a window.
pub fn tell(e: Event) {
    EVENTS.lock().unwrap().push(e);
    // Not called with the lock held: waking may run the app's logic, which takes the events.
    let wake = WAKE.lock().unwrap().clone();
    if let Some(wake) = wake {
        wake();
    }
}

pub fn take() -> Vec<Event> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

/// What `tell` calls after queueing. The same closure `create_app` gives the audio thread, the
/// backend and the media controls: `ctx.request_repaint()`, and on Android eframe's URGENT flag.
pub fn set_wake(f: impl Fn() + Send + Sync + 'static) {
    *WAKE.lock().unwrap() = Some(Arc::new(f));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// What a Java method takes, as JNI writes it: `(int a, String b)` is `ILjava/lang/String;`.
    fn takes(params: &str) -> String {
        let kinds = params.split(',').map(str::trim).filter(|p| !p.is_empty()).map(|p| match p.split(' ').next().unwrap() {
            "int" => "I",
            "long" => "J",
            "float" => "F",
            "boolean" => "Z",
            "String" => "Ljava/lang/String;",
            "byte[]" => "[B",
            other => panic!("the bridge passes no {other}"),
        });
        kinds.collect()
    }

    /// A name or a type that differs between the two sides ends the app as it starts, on a
    /// phone only: neither compiler sees the other's.
    #[test]
    fn java_and_rust_agree_on_the_bridge() {
        let java = include_str!("../../android/app/src/main/java/music/umbra/app/Bridge.java");
        let rust = include_str!("android/bridge.rs");
        let natives: Vec<_> = java.lines().filter_map(|l| l.trim().strip_prefix("static native ")).collect();
        assert_eq!(natives.len(), rust.matches("native(\"").count());
        for native in natives {
            let (returns, native) = native.split_once(' ').unwrap();
            let returns = match returns {
                "void" => "V",
                "long" => "J",
                "boolean" => "Z",
                other => panic!("no native method returns {other} yet"),
            };
            let (name, params) = native.trim_end_matches(");").split_once('(').unwrap();
            let entry = format!("native(\"{name}\", \"({}){returns}\"", takes(params));
            assert!(rust.contains(&entry), "{entry}");
        }
        // The other way: each call finds a method that takes what it sends.
        let mut calls = 0;
        for file in [include_str!("android/mod.rs"), include_str!("android/media.rs"), include_str!("android/typing.rs"), include_str!("android/documents.rs"), include_str!("android/capture.rs")] {
            for (returns, call) in [("void", "bridge::run(\""), ("String", "bridge::text(\""), ("byte[]", "bridge::bytes(\"")] {
                for (at, _) in file.match_indices(call) {
                    let (name, rest) = file[at + call.len()..].split_once('"').unwrap();
                    let method = format!("    static {returns} {name}(");
                    let (_, params) = java.split_once(&method).unwrap_or_else(|| panic!("Bridge.java has no {name}"));
                    // `signIn` and `documents` prepare the arguments before the call.
                    let args = match rest {
                        _ if returns == "String" => "",
                        _ if returns == "byte[]" => "Arg::Bytes(",
                        _ if rest.starts_with(", &args") => file[..at].rsplit_once("let args").unwrap().1,
                        _ if rest.starts_with(", &page") => file[..at].rsplit_once("let page").unwrap().1,
                        _ if rest.starts_with(", &[") => rest.split_once("])").unwrap().0,
                        _ => rest.split_once(");").unwrap().0,
                    };
                    let sent = args.split("Arg::").skip(1).map(|arg| match arg.split('(').next().unwrap() {
                        "Text" => "Ljava/lang/String;",
                        "Flag" => "Z",
                        "Int" => "I",
                        "Long" => "J",
                        "Bytes" => "[B",
                        other => panic!("{other}"),
                    });
                    assert_eq!(sent.collect::<String>(), takes(params.split_once(')').unwrap().0), "{name}");
                    calls += 1;
                }
            }
        }
        assert!(calls > 15, "{calls}");
    }

    /// The one test of the queue: it belongs to the whole process.
    #[test]
    fn what_is_told_wakes_the_app_and_is_taken_once_in_order() {
        static WOKEN: AtomicUsize = AtomicUsize::new(0);
        take();
        tell(Event::Started);
        set_wake(|| {
            WOKEN.fetch_add(1, Ordering::Relaxed);
        });
        std::thread::spawn(|| tell(Event::Back(BackPhase::Commit))).join().unwrap();
        assert_eq!(WOKEN.load(Ordering::Relaxed), 1);
        let told = take();
        assert!(matches!(told[..], [Event::Started, Event::Back(BackPhase::Commit)]), "{told:?}");
        assert!(take().is_empty());
        *WAKE.lock().unwrap() = None;
    }
}
