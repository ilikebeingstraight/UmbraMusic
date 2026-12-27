//! A new candidate may replace one still audible. Only an interruption silences
//! every clip at once, including clips fading out and decoders still on the way.

use super::{Arc, AtomicU64, AudioStatus, Ordering};
#[cfg(any(target_os = "android", test))]
use super::{Fading, Player, Preview, Shared, drop_previews};

#[derive(Clone)]
pub(super) struct Permit {
    epoch: Arc<AtomicU64>,
    at: u64,
}

impl Permit {
    pub(super) fn take(status: &AudioStatus) -> Self {
        Self { epoch: status.preview_epoch.clone(), at: status.preview_epoch.load(Ordering::Acquire) }
    }

    pub(super) fn valid(&self) -> bool {
        self.epoch.load(Ordering::Acquire) == self.at
    }
}

impl AudioStatus {
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn interrupt_preview(&self) {
        self.preview_epoch.fetch_add(1, Ordering::AcqRel);
        self.preview_seq.fetch_add(1, Ordering::AcqRel);
    }

    #[cfg(any(target_os = "android", test))]
    pub(super) fn denied_preview(&self, seq: u64) -> bool {
        if self.preview_seq.compare_exchange(seq, seq.wrapping_add(1), Ordering::AcqRel, Ordering::Relaxed).is_err() {
            return false;
        }
        self.preview_epoch.fetch_add(1, Ordering::AcqRel);
        true
    }
}

#[cfg(any(target_os = "android", test))]
pub(super) fn interrupt(
    status: &AudioStatus, preview: &mut Option<Preview>, leaving: &mut Vec<(Player, Arc<Shared>)>, player: &Player, fading: &[Fading],
) {
    drop_previews(preview, leaving, status);
    status.hushed.store(true, Ordering::Relaxed);
    status.silence();
    player.pause();
    fading.iter().for_each(|f| f.player.pause());
    status.playing.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unplug_invalidates_audible_fading_and_pending_clips() {
        let status = AudioStatus::default();
        let fading = Permit::take(&status);
        let active = Permit::take(&status);
        status.preview_seq.store(3, Ordering::Release);
        status.interrupt_preview();
        assert!(!fading.valid() && !active.valid());
        assert_ne!(status.preview_seq.load(Ordering::Acquire), 3);
        assert!(Permit::take(&status).valid());
        assert!(!active.valid());
    }

    #[test]
    fn denial_never_cancels_the_next_request() {
        let status = AudioStatus::default();
        status.preview_seq.store(9, Ordering::Release);
        let clip = Permit::take(&status);
        assert!(!status.denied_preview(8));
        assert_eq!(status.preview_seq.load(Ordering::Acquire), 9);
        assert!(clip.valid());
        assert!(status.denied_preview(9));
        assert!(!clip.valid());
        assert_ne!(status.preview_seq.load(Ordering::Acquire), 9);
    }

    #[test]
    fn focus_denial_and_unplug_leave_both_players_silent() {
        use std::num::NonZero;
        for (song, unplug) in [(false, false), (true, false), (false, true), (true, true)] {
            let (channels, rate) = (NonZero::new(1).unwrap(), NonZero::new(48_000).unwrap());
            let (mixer, mut samples) = rodio::mixer::mixer(channels, rate);
            let status = AudioStatus::default();
            let play = |on| {
                let player = Player::connect_new(&mixer);
                if on {
                    player.append(rodio::buffer::SamplesBuffer::new(channels, rate, vec![0.25; 4096]));
                    player.play();
                }
                player
            };
            let original = play(song);
            status.playing.store(song, Ordering::Relaxed);
            let shared = Shared::new(1, 0, None, true, false);
            let mut preview = unplug.then(|| Preview {
                player: play(true), permit: Permit::take(&status), stop: Default::default(), gain: Default::default(),
                shared: shared.clone(), paused_song: song,
            });
            let mut leaving = Vec::new();
            if unplug {
                status.previewing.store(true, Ordering::Release);
                leaving.push((play(true), Shared::new(1, 0, None, true, false)));
                status.interrupt_preview();
            } else {
                assert!(status.denied_preview(0));
            }
            interrupt(&status, &mut preview, &mut leaving, &original, &[]);
            assert!(preview.is_none() && leaving.is_empty() && original.is_paused());
            assert!(!status.previewing.load(Ordering::Acquire) && !status.playing.load(Ordering::Acquire));
            assert!(!unplug || shared.cancelled());
            assert!(samples.by_ref().take(2048).skip(1024).all(|s| s == 0.0));
        }
    }
}
