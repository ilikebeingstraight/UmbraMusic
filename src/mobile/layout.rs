//! Where the line stands, and what goes by it, from the room there is. Pure arithmetic, tested below.
//! All values in dp from the top left of the screen.

/// The room: the whole screen, the status bar and the navigation bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room { pub w: f32, pub h: f32, pub top: f32, pub bottom: f32 }

/// Tabs and the player's own row are both this tall, in the same place.
pub const ROW: f32 = 60.0;
/// Under a page: half the seek band, the drop at the ends, and the small player's centre.
pub const REACH: f32 = 20.0;
pub const SAG: f32 = 13.0;
pub const SMALL: f32 = 55.0;
pub const DOCK: f32 = 148.0;
pub const KEYS: f32 = 64.0;
pub const WORDS: f32 = 68.0;
const GAP: f32 = 4.0;
pub const NEXT: f32 = 48.0;
pub const SONG: f32 = 60.0;
pub const LYRICS_HEAD: f32 = 66.0;
pub const LYRICS_PLAY: f32 = 74.0;
pub const QUEUE_HEAD: f32 = 92.0;
pub const AUTO: f32 = 68.0;
pub const QUEUE_FOOT: f32 = AUTO + 18.0;

/// The sheet's fixed head and its scrollable rows. The keyboard takes the bar's place.
pub const LINE: f32 = 52.0;
pub const HEAD: f32 = 112.0;
pub const SMALL_HEAD: f32 = 82.0;
pub const QUICK: f32 = KEYS + 12.0;
pub const LIST: f32 = 62.0;
pub const NAME: f32 = 52.0 + 36.0 + 48.0 + 6.0;
pub const GUEST: f32 = 134.0;
pub const SPEED: f32 = 90.0;
pub const SWITCH: f32 = 66.0;
pub const PRESETS: f32 = 58.0;
pub const BANDS: f32 = 250.0;

pub struct Sheet {
    pub foot: f32,
    pub most: f32,
    pub bands: f32,
}

impl Sheet {
    /// Keep seven actions above the three-button bar, even on a short phone.
    /// Longer lists scroll, keeping the song in view.
    pub fn song(&self, rows: usize) -> (f32, f32) {
        let room = self.most - self.foot - QUICK;
        let row = ((room - HEAD) / rows.max(1) as f32).clamp(48.0, LINE);
        ((room - rows as f32 * row).clamp(98.0, HEAD), row)
    }

    pub fn sound(&self, eq: bool) -> f32 {
        SPEED + 2.0 * SWITCH + if eq { PRESETS + self.bands + 10.0 } else { 0.0 }
    }
}

pub fn sheet(r: Room, keyboard: f32) -> Sheet {
    let foot = 14.0 + r.bottom.max(keyboard);
    let most = r.h - r.top - 28.0;
    let room = most - foot - SMALL_HEAD - SPEED - 2.0 * SWITCH - PRESETS - 10.0;
    Sheet { foot, most, bands: room.clamp(136.0, BANDS) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    /// The line's highest point at each stop.
    pub unlit: f32, pub dock: f32, pub player: f32,
    /// And with a panel open: low for the lyrics, high for the songs to come.
    pub lyrics: f32, pub queue: f32,
    /// On a very short window the song name takes the place of the source.
    pub compact: bool,
    /// Height of the picture at the top. As wide as the screen; square unless the screen is short.
    pub sky: f32,
    /// Middles of the title and artist lines.
    pub title: f32, pub artist: f32,
    /// Player: middles of the times and the play disc, how big that is, and the middle of the keys.
    pub times: f32, pub transport: f32, pub disc: f32, pub keys: f32,
    /// Under the keys: whether the words and the next songs fit there, and where they start.
    /// Without them two buttons lead there, in the tabs' place.
    pub roomy: bool, pub below: f32,
    /// Where all of it ends, over Android's bar.
    pub foot: f32,
    /// Middle of the tabs, and of the player's own row in the same place.
    pub row: f32,
}

impl Places {
    /// The heading over the next songs. `words`: how much of the line being sung is there, 0 to 1.
    pub fn next(&self, words: f32) -> f32 {
        self.below + (WORDS + GAP) * words
    }
}

pub fn places(r: Room) -> Places {
    let foot = r.h - r.bottom;
    // Keep the square sleeve where possible. Trade a little sky for one whole song,
    // or fold the previews into two shortcuts on a short screen.
    const NAMES: f32 = 66.0;
    const CONTROLS: f32 = 39.0 + 66.0 + 5.0 + KEYS + 4.0;
    const PREVIEW: f32 = WORDS + GAP + NEXT + SONG;
    let compact = foot - r.top < 400.0;
    let available = foot - NAMES - CONTROLS;
    let roomy = !compact && available - PREVIEW >= 0.80 * r.w;
    let tail = if roomy { PREVIEW } else { ROW };
    let sky = (available - tail).min(r.w).max(0.0);
    let player = if compact { (foot - CONTROLS).max(r.top + 84.0) } else { sky + NAMES };
    let title = if compact { r.top + 18.0 } else { (player - 115.0).max(r.top + 80.0).min(player - 100.0) };
    // Grow the controls together. A second whole song comes before extra padding.
    let spare = available - sky - tail;
    let air = if roomy && spare >= SONG + 24.0 { spare - SONG } else { spare };
    let k = (air / 48.0).clamp(0.0, 1.0);
    let times = player + 28.0 + 5.0 * k;
    let disc = if compact { ((foot - player - 78.0) / 2.0).clamp(22.0, 33.0) } else { 33.0 + 8.0 * k };
    let transport = if compact { player + (foot - player - 44.0) * 0.58 } else { times + 11.0 + 7.0 * k + disc };
    let keys = if compact { foot - 26.0 } else { transport + disc + 5.0 + 10.0 * k + KEYS / 2.0 };
    Places {
        unlit: foot - 82.0,
        dock: foot - DOCK,
        player,
        lyrics: foot - if compact { 102.0 } else { 126.0 },
        queue: r.top + if compact { 82.0 } else { 108.0 },
        compact,
        sky: if compact { player } else { sky },
        title,
        artist: title + if compact { 26.0 } else { 50.0 },
        times,
        transport,
        disc,
        keys,
        roomy,
        below: keys + KEYS / 2.0 + 4.0 + 10.0 * k,
        foot,
        row: foot - ROW / 2.0,
    }
}

/// The line's highest point. `lit`: 0 nothing to play, 1 a song. `t`: 0 docked, 1 the player.
/// `u`: 0 the player itself, 1 its lyrics, -1 the songs to come.
pub fn apex(p: &Places, lit: f32, t: f32, u: f32) -> f32 {
    let dock = p.unlit + (p.dock - p.unlit) * lit;
    let up = p.player + if u > 0.0 { p.lyrics - p.player } else { p.player - p.queue } * u;
    dock + (up - dock) * t
}

/// Where a pull ends: the stop nearest to where the finger's speed would carry it.
/// `x` and `v` in parts of the whole way (0 to 1) and parts a second.
pub fn stop(x: f32, v: f32) -> f32 { if x + v * 0.2 >= 0.5 { 1.0 } else { 0.0 } }

#[cfg(test)]
mod tests {
    use super::*;
    const PHONES: [(f32, f32, f32, f32); 12] = [
        (360.0, 640.0, 24.0, 48.0), (360.0, 640.0, 40.0, 48.0), (360.0, 740.0, 28.0, 24.0), (360.0, 800.0, 32.0, 48.0), (384.0, 832.0, 36.0, 24.0), (393.0, 852.0, 40.0, 24.0),
        (412.0, 892.0, 40.0, 24.0), (412.0, 915.0, 40.0, 24.0), (412.0, 915.0, 40.0, 48.0), (448.0, 998.0, 40.0, 24.0), (480.0, 1040.0, 40.0, 24.0),
        // The owner's, with three buttons.
        (480.0, 1067.0, 40.0, 48.0),
    ];

    #[test]
    fn nothing_touches_on_any_phone() {
        for (w, h, top, bottom) in PHONES {
            let p = places(Room { w, h, top, bottom });
            assert!(p.title - 76.0 >= top + 56.0, "the title is clear of the head: {w}x{h}");
            assert!(p.title + 24.0 <= p.artist - 24.0 && p.artist + 24.0 <= p.player - 24.0, "the artist is clear of the seek line's 48");
            assert!(p.times + 8.0 <= p.transport - p.disc - 1.0, "times over the disc: {w}x{h}");
            assert!(p.transport + p.disc + 4.0 <= p.keys - KEYS / 2.0, "the disc is clear of the keys: {w}x{h}");
            assert!(p.sky <= w && p.sky >= 0.8 * w, "{w}x{h}: {}", p.sky);
            assert!(p.times - 12.0 >= p.player + SAG, "time under the curve");
            assert!(p.dock + SAG + REACH <= p.dock + SMALL - 22.0);
            assert!(p.dock + SMALL + 28.0 <= p.row - ROW / 2.0);
            assert!(p.queue + QUEUE_HEAD + 4.0 * 64.0 <= p.foot - QUEUE_FOOT);
            assert!(top + LYRICS_HEAD + 300.0 < p.lyrics - 24.0);
            assert!(p.lyrics + LYRICS_PLAY + 33.0 <= p.foot);
            let keys = p.keys + KEYS / 2.0;
            if p.roomy {
                assert!(keys <= p.below);
                for words in [0.0, 1.0] {
                    assert!(p.next(words) + NEXT + SONG <= p.foot + 0.01, "a next song shows whole: {w}x{h}");
                }
                assert!(p.below + WORDS <= p.next(1.0));
            } else {
                assert!(keys <= p.row - ROW / 2.0, "the keys are clear of the row under them: {w}x{h}");
            }
        }
    }

    #[test]
    fn sheet_rows_and_the_equalizer_fit_above_the_bar() {
        for (w, h, top, bottom) in PHONES {
            let r = Room { w, h, top, bottom };
            let s = sheet(r, 0.0);
            assert_eq!(h - s.most, top + 28.0);
            for len in [7.0 * LINE, LIST, GUEST, s.sound(false), s.sound(true)] {
                assert!(SMALL_HEAD + len + s.foot <= s.most, "{w}x{h}: {len}");
            }
            let (head, line) = s.song(7);
            assert!(line >= 48.0 && head + QUICK + 7.0 * line + s.foot <= s.most + 0.01);
            assert!(s.bands >= 136.0 && (w - 48.0) / 6.0 >= 48.0);
            let typing = sheet(r, 0.45 * h);
            assert!(SMALL_HEAD + NAME + typing.foot <= typing.most);
        }
    }

    #[test]
    fn short_windows_leave_space_for_the_player_and_a_queue_row() {
        for (w, h, top, bottom) in [(640.0, 360.0, 48.0, 48.0), (800.0, 428.0, 34.0, 48.0), (1024.0, 768.0, 48.0, 48.0),
            (360.0 / 1.3, 640.0 / 1.3, 48.0 / 1.3, 48.0 / 1.3)] {
            let p = places(Room { w, h, top, bottom });
            assert!(p.title >= top + 16.0 && p.artist + 36.0 <= p.player, "{p:?}");
            assert!(p.player > p.queue && p.player < p.lyrics && p.player < p.dock);
            if p.compact {
                assert!(p.transport + p.disc <= p.keys - 24.0);
                assert!(p.foot - p.queue - 28.0 >= 64.0);
            } else {
                assert!(p.title - 24.0 >= top + 56.0);
                assert!(p.queue + QUEUE_HEAD + 64.0 <= p.foot - QUEUE_FOOT);
            }
        }
    }

    #[test]
    fn a_tall_phone_is_filled_to_its_end() {
        let p = places(Room { w: 480.0, h: 1067.0, top: 40.0, bottom: 48.0 });
        assert!(p.roomy && p.sky == 480.0 && p.disc == 41.0, "the whole cover, the largest controls: {p:?}");
        assert!((p.foot - p.next(1.0) - NEXT) / SONG >= 2.0, "and two songs under the words: {p:?}");
        assert!(!places(Room { w: 360.0, h: 640.0, top: 24.0, bottom: 48.0 }).roomy);
    }

    #[test]
    fn the_drawing_is_what_the_formula_gives() {
        let p = places(Room { w: 412.0, h: 892.0, top: 40.0, bottom: 24.0 });
        assert_eq!((p.unlit, p.dock, p.player, p.sky), (786.0, 720.0, 478.0, 412.0));
        assert_eq!((p.foot, p.row, p.roomy), (868.0, 838.0, true));
    }

    #[test]
    fn a_flick_goes_on_and_a_nudge_goes_back() {
        assert_eq!((stop(0.2, 0.0), stop(0.6, 0.0), stop(0.2, 2.0), stop(0.8, -2.0)), (0.0, 1.0, 1.0, 0.0));
    }
}
