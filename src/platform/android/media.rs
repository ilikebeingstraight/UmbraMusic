//! The media notification, the lock screen, and headphones' buttons: `PlaybackService.java`,
//! with souvlaki's names, so `media.rs` is the same on every system.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use souvlaki::{LoopStatus, MediaControlEvent, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};

use super::bridge::{self, Arg};

type Heard = Box<dyn Fn(MediaControlEvent) + Send>;
static HEARD: Mutex<Option<Heard>> = Mutex::new(None);

/// A preview can be the only sound, with an empty queue and no media session.
pub(crate) static AUDIO: OnceLock<crate::audio::AudioHandle> = OnceLock::new();

pub(crate) fn preview_focus() -> bool {
    bridge::text("previewFocus").as_deref() == Some("yes")
}

pub(crate) fn end_preview_focus(playing: bool) {
    bridge::run("endPreviewFocus", &[Arg::Flag(playing)]);
}

/// Where the song is (`Platform::clock`).
pub static CLOCK: OnceLock<crate::platform::Clock> = OnceLock::new();
pub static WORDS: AtomicBool = AtomicBool::new(false);
/// See `Platform::songs_told` and `Platform::mark_pressed`.
pub static SONGS: AtomicU32 = AtomicU32::new(0);
pub static MARKED: AtomicBool = AtomicBool::new(false);

/// How long a press outside or a new song takes to show in what the app tells of itself.
const SETTLED: Duration = Duration::from_millis(60);

pub fn position() -> i64 {
    if eframe::ytm_android::QUIT.load(Ordering::Relaxed) {
        return -1;
    }
    CLOCK.get().map_or(-1, |clock| clock())
}

pub struct MediaControls;

impl MediaControls {
    pub fn new(_: PlatformConfig) -> Result<Self, std::convert::Infallible> {
        Ok(Self)
    }

    pub fn attach(&mut self, heard: impl Fn(MediaControlEvent) + Send + 'static) -> Result<(), std::convert::Infallible> {
        *HEARD.lock().unwrap() = Some(Box::new(heard));
        Ok(())
    }

    pub fn detach(&mut self) -> Result<(), std::convert::Infallible> {
        *HEARD.lock().unwrap() = None;
        Ok(())
    }

    pub fn set_playback(&mut self, playback: MediaPlayback) -> Result<(), std::convert::Infallible> {
        let (state, at) = match playback {
            MediaPlayback::Stopped => (0, None),
            MediaPlayback::Paused { progress } => (1, progress),
            MediaPlayback::Playing { progress } => (2, progress),
        };
        bridge::run("playback", &[Arg::Int(state), Arg::Long(at.map_or(0, |at| at.0.as_millis() as i64))]);
        Ok(())
    }

    pub fn set_metadata(&mut self, song: MediaMetadata) -> Result<(), std::convert::Infallible> {
        bridge::run("song", &[
            Arg::Text(song.title.unwrap_or_default()),
            Arg::Text(song.artist.unwrap_or_default()),
            Arg::Text(song.album.unwrap_or_default()),
            Arg::Text(song.cover_url.unwrap_or_default()),
            Arg::Long(song.duration.map_or(0, |d| d.as_millis() as i64)),
        ]);
        // Its words, and what comes after it, are told at the start of a pass.
        SONGS.fetch_add(1, Ordering::Relaxed);
        super::again(SETTLED);
        Ok(())
    }
}

/// A button there, a headset's, or the system pausing us, as `PlaybackService.java` names them.
pub fn pressed(what: i32, ms: u64) {
    use crate::platform::{Event, Pressed, tell};
    if matches!(what, 1 | 12..=15) && let Some(audio) = AUDIO.get() {
        // Silence the output before waiting for a pass of the UI, including a guest's.
        audio.status.interrupt_preview();
        if matches!(what, 12 | 14 | 15) || audio.status.previewing.load(Ordering::Acquire) {
            audio.send(crate::audio::AudioCmd::InterruptPreview);
        }
    }
    let time = Duration::from_millis(ms);
    if matches!(what, 8 | 9 | 11) {
        MARKED.store(true, Ordering::Relaxed);
    }
    let event = match what {
        0 => MediaControlEvent::Play,
        1 => MediaControlEvent::Pause,
        2 => MediaControlEvent::Toggle,
        3 => MediaControlEvent::Next,
        4 => MediaControlEvent::Previous,
        5 => MediaControlEvent::SetPosition(MediaPosition(time)),
        6 => MediaControlEvent::SeekBy(SeekDirection::Forward, time),
        7 => MediaControlEvent::SeekBy(SeekDirection::Backward, time),
        8 => return tell(Event::Pressed(Pressed::Like)),
        9 => return tell(Event::Pressed(Pressed::Shuffle)),
        10 => return tell(Event::Pressed(Pressed::Resume)),
        // As it is to be now, in place of a time.
        11 => MediaControlEvent::SetLoopStatus([LoopStatus::None, LoopStatus::Playlist, LoopStatus::Track][ms.min(2) as usize]),
        14 | 15 => return tell(Event::AudioInterrupted { transient: what == 15 }),
        16 => return tell(Event::AudioFocusGained),
        _ => return,
    };
    if let Some(heard) = HEARD.lock().unwrap().as_ref() {
        heard(event);
    }
}
