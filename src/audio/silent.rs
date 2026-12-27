//! A player with no sound card, for tests and made-up songs: a clock drives it instead of a
//! device. The app can't tell it from the real one: position and length move, and the same
//! events come at the same moments (`run` in `audio.rs`).
#![cfg_attr(target_os = "android", allow(dead_code))]

use std::sync::Mutex;

use super::*;

/// How far it goes at once: finer than anything that's timed to the end of a song.
const STEP: Duration = Duration::from_millis(100);
/// A song nobody knows the length of.
const LENGTH: Duration = Duration::from_secs(180);

/// The clock of a silent player, and the songs put into it.
#[derive(Clone)]
pub struct Silent(Arc<Mutex<Engine>>);

struct Engine {
    rx: Receiver<AudioCmd>,
    status: Arc<AudioStatus>,
    events: Sender<AudioEvent>,
    wake: Box<dyn Fn() + Send>,
    /// Generation of the song in the player, 0 for none, and how far it is.
    current: u64,
    pos: Duration,
    /// The song chained behind it for gapless: its generation and length.
    queued: Option<(u64, Duration)>,
    ending_sent: bool,
    prepare_sent: bool,
    /// The song and position last counted toward `listened_us`.
    counted: Option<(u64, Duration)>,
    /// Until the sleep timer pauses.
    sleep: Option<Duration>,
    /// Songs that came while they were held back (`Silent::hold`).
    held: Option<Vec<(u64, Duration)>>,
}

/// A player that makes no sound and opens no device. Nothing moves in it until its clock is
/// set ahead (`Silent::advance`) or left to run (`Silent::run`).
pub fn silent(volume: f32, events: Sender<AudioEvent>, wake: impl Fn() + Send + 'static) -> (AudioHandle, Silent) {
    let (tx, rx) = unbounded();
    let status = Arc::new(AudioStatus::default());
    status.volume.store(volume.to_bits(), Ordering::Relaxed);
    let engine = Engine {
        rx,
        status: status.clone(),
        events,
        wake: Box::new(wake),
        current: 0,
        pos: Duration::ZERO,
        queued: None,
        ending_sent: false,
        prepare_sent: false,
        counted: None,
        sleep: None,
        held: None,
    };
    (AudioHandle { tx, status }, Silent(Arc::new(Mutex::new(engine))))
}

impl Silent {
    /// Song `generation` has come, to play from `at`; its length is what the app last said.
    pub fn start(&self, generation: u64, at: Duration) {
        self.0.lock().unwrap().start(generation, at);
    }

    /// Songs asked for keep loading until `release`, as over a slow connection.
    #[cfg(test)]
    pub fn hold(&self) {
        self.0.lock().unwrap().held = Some(Vec::new());
    }

    /// The songs held back come now.
    #[cfg(test)]
    pub fn release(&self) {
        let mut e = self.0.lock().unwrap();
        for (generation, at) in e.held.take().unwrap_or_default() {
            e.start(generation, at);
        }
    }

    /// The next song has come, to chain behind `after`.
    pub fn stage(&self, after: u64, generation: u64, length: Duration) {
        let mut e = self.0.lock().unwrap();
        e.commands();
        if e.current == after && e.status.staged_gen.load(Ordering::Acquire) == generation {
            e.queued = Some((generation, if length.is_zero() { LENGTH } else { length }));
        }
    }

    /// `by` goes past, for the song too while it plays.
    pub fn advance(&self, by: Duration) {
        self.0.lock().unwrap().advance(by);
    }

    /// Lets it play in real time from now on.
    pub fn run(self) {
        let started = std::thread::Builder::new().name("silent audio".into()).spawn(move || {
            let mut last = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(50));
                let now = Instant::now();
                self.advance(now - last);
                last = now;
            }
        });
        if let Err(e) = started {
            log::warn!("no thread for the silent player: {e}");
        }
    }
}

impl Engine {
    fn tell(&self, event: AudioEvent) {
        let _ = self.events.send(event);
        (self.wake)();
    }

    fn unload(&mut self) {
        (self.current, self.queued) = (0, None);
        self.status.playing.store(false, Ordering::Relaxed);
    }

    fn go_to(&mut self, at: Duration) {
        self.pos = at;
        (self.ending_sent, self.prepare_sent) = (false, false);
        self.status.set_position(at.as_millis() as u64);
    }

    fn commands(&mut self) {
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                AudioCmd::Pause => self.status.playing.store(false, Ordering::Relaxed),
                AudioCmd::Resume => self.status.playing.store(self.current != 0, Ordering::Relaxed),
                AudioCmd::Stop | AudioCmd::Handoff => self.unload(),
                AudioCmd::Seek(at) if self.current != 0 => self.go_to(at),
                AudioCmd::SeekLive { pos, at } if self.current != 0 => self.go_to(pos + at.elapsed()),
                AudioCmd::ClearNext => (self.queued, self.prepare_sent) = (None, false),
                AudioCmd::SleepAt(at) => self.sleep = at.map(|at| at.saturating_duration_since(Instant::now())),
                // What only changes how it sounds, or where.
                _ => {}
            }
        }
    }

    /// `generation` is in the player from here on.
    fn load(&mut self, generation: u64, at: Duration, length: Duration) {
        self.current = generation;
        self.go_to(at);
        let ms = length.as_millis() as u64;
        self.status.duration_ms.store(ms, Ordering::Relaxed);
        self.status.stream_ms.store(ms, Ordering::Relaxed);
        self.status.mark_listen(generation);
        self.status.started_gen.store(generation, Ordering::Release);
        self.status.playing.store(true, Ordering::Relaxed);
    }

    fn start(&mut self, generation: u64, at: Duration) {
        if let Some(held) = &mut self.held {
            held.push((generation, at));
            return;
        }
        self.commands();
        // Another song was asked for meanwhile.
        if self.status.wanted_gen.load(Ordering::Relaxed) != generation {
            return;
        }
        self.queued = None;
        self.load(generation, at, self.status.duration().unwrap_or(LENGTH));
        self.tell(AudioEvent::Started { generation });
    }

    fn advance(&mut self, by: Duration) {
        self.commands();
        let mut left = by;
        while !left.is_zero() {
            let step = left.min(STEP);
            left -= step;
            if let Some(sleep) = &mut self.sleep {
                *sleep = sleep.saturating_sub(step);
                if sleep.is_zero() {
                    self.sleep = None;
                    self.status.playing.store(false, Ordering::Relaxed);
                }
            }
            if self.current != 0 && self.status.playing.load(Ordering::Relaxed) {
                self.play(step.mul_f32(self.status.speed()));
            }
        }
    }

    /// `step` of the song played.
    fn play(&mut self, step: Duration) {
        let Some(length) = self.status.duration() else { return };
        let status = self.status.clone();
        self.pos = (self.pos + step).min(length);
        status.count_listened(self.current, self.pos, &mut self.counted);
        status.set_position(self.pos.as_millis() as u64);
        let on = |b: &AtomicBool| b.load(Ordering::Relaxed);
        let crossfade = Duration::from_millis(status.crossfade_ms.load(Ordering::Relaxed).into()).mul_f32(status.speed());
        if !self.ending_sent && !crossfade.is_zero() && !on(&status.stop_at_end) && length > crossfade * 2 && self.pos + crossfade >= length {
            self.ending_sent = true;
            self.tell(AudioEvent::Ending { generation: self.current });
        }
        let stage_before = GAPLESS_STAGE_BEFORE.mul_f32(status.speed());
        if !self.prepare_sent && self.queued.is_none() && crossfade.is_zero() && on(&status.gapless) && !on(&status.stop_at_end) && self.pos + stage_before >= length {
            self.prepare_sent = true;
            self.tell(AudioEvent::PrepareNext { generation: self.current });
        }
        if self.pos >= length {
            self.end();
        }
    }

    /// The song is over: the one chained behind it goes on, if there is one.
    fn end(&mut self) {
        let was = self.current;
        if let Some((next, length)) = self.queued.take()
            && self.status.staged_gen.compare_exchange(next, 0, Ordering::AcqRel, Ordering::Relaxed).is_ok()
        {
            // Unless another song was asked for just now.
            if self.status.wanted_gen.compare_exchange(was, next, Ordering::AcqRel, Ordering::Relaxed).is_err() {
                self.unload();
                return;
            }
            self.load(next, Duration::ZERO, length);
            self.tell(AudioEvent::GaplessAdvanced { generation: next });
            return;
        }
        self.unload();
        self.tell(AudioEvent::Finished { generation: was });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(rx: &Receiver<AudioEvent>) -> Vec<&'static str> {
        rx.try_iter()
            .map(|e| match e {
                AudioEvent::Started { .. } => "started",
                AudioEvent::PrepareNext { .. } => "prepare",
                AudioEvent::Ending { .. } => "ending",
                AudioEvent::GaplessAdvanced { .. } => "next",
                AudioEvent::Finished { .. } => "finished",
                _ => "other",
            })
            .collect()
    }

    fn asked(audio: &AudioHandle, generation: u64, secs: u64) {
        audio.status.wanted_gen.store(generation, Ordering::Relaxed);
        audio.status.duration_ms.store(secs * 1000, Ordering::Relaxed);
    }

    #[test]
    fn a_song_plays_to_its_end_as_the_clock_goes() {
        let (tx, rx) = unbounded();
        let (audio, silent) = silent(0.5, tx, || {});
        audio.set_gapless(true);
        asked(&audio, 1, 60);
        silent.start(1, Duration::ZERO);
        assert_eq!(heard(&rx), ["started"]);
        silent.advance(Duration::from_secs(20));
        assert_eq!(audio.status.position(), Duration::from_secs(20));
        assert_eq!(audio.status.listened_us(), 19_900_000, "from the first look at it on");
        audio.send(AudioCmd::Pause);
        silent.advance(Duration::from_secs(20));
        assert_eq!((audio.status.position(), heard(&rx)), (Duration::from_secs(20), vec![]));
        audio.send(AudioCmd::Resume);
        audio.send(AudioCmd::Seek(Duration::from_secs(45)));
        silent.advance(Duration::from_secs(4));
        assert_eq!(heard(&rx), Vec::<&str>::new());
        silent.advance(Duration::from_secs(1));
        assert_eq!(heard(&rx), ["prepare"], "ten seconds before the end");
        silent.advance(Duration::from_secs(30));
        assert_eq!(heard(&rx), ["finished"]);
        assert!(!audio.status.playing.load(Ordering::Relaxed));
    }

    #[test]
    fn a_staged_song_follows_without_a_gap_and_a_crossfade_comes_early() {
        let (tx, rx) = unbounded();
        let (audio, silent) = silent(0.5, tx, || {});
        audio.set_gapless(true);
        asked(&audio, 1, 60);
        silent.start(1, Duration::from_secs(55));
        audio.status.staged_gen.store(2, Ordering::Release);
        silent.stage(1, 2, Duration::from_secs(90));
        silent.advance(Duration::from_secs(6));
        assert_eq!(heard(&rx), ["started", "next"]);
        assert_eq!((audio.status.position(), audio.status.duration()), (Duration::from_secs(1), Some(Duration::from_secs(90))));
        audio.set_crossfade(5);
        audio.send(AudioCmd::Seek(Duration::from_secs(80)));
        silent.advance(Duration::from_secs(5));
        assert_eq!(heard(&rx), ["ending"]);
        // A song that came too late, for one no longer wanted.
        silent.start(1, Duration::ZERO);
        assert_eq!(heard(&rx), Vec::<&str>::new());
    }

    #[test]
    fn the_sleep_timer_pauses_it() {
        let (tx, _rx) = unbounded();
        let (audio, silent) = silent(0.5, tx, || {});
        asked(&audio, 1, 600);
        silent.start(1, Duration::ZERO);
        audio.send(AudioCmd::SleepAt(Some(Instant::now() + Duration::from_secs(60))));
        silent.advance(Duration::from_secs(300));
        assert!(audio.status.position() <= Duration::from_secs(60) && !audio.status.playing.load(Ordering::Relaxed));
    }
}
