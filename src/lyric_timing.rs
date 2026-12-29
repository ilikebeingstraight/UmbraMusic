//! Whether timed lyrics go with the song that plays. A source can have them timed for
//! another version (a slowed one, one with a longer start), a second late throughout, or
//! with single lines far off, and the first source in the listener's order isn't always the
//! one that's right.
//!
//! So they're held against the song itself. Where a line starts, a voice comes in: the
//! middle of the picture gets louder in the bands voices are in, in one step (`Rise`). The
//! lines of a version that fits fall on such steps far more often than the same lines moved
//! about do (`hear`); that also says how late the version is. The version that fits best is
//! the one the others are measured by: they're lined up with it, their stray lines moved to
//! where it has them, and the ones that don't go with it are marked (`LyricsSet::astray`)
//! and only shown when picked by hand.
//!
//! In some songs no voice stands out. There the sources are only held against each other:
//! one is out when two others that aren't copies of each other agree against it.

use std::collections::HashMap;
use std::sync::Arc;

use realfft::RealFftPlanner;

use crate::lyrics::{Line, Lyrics, LyricsSet, Provider, Sync};

/// Raised when the check changes enough that songs checked before should be checked again.
pub const CHECKED: u8 = 1;
/// The longest song that's checked: past it, it's a mix, and no line list is for it.
pub const LONGEST_MS: u64 = 15 * 60 * 1000;

/// The rises are measured every 10 ms.
const PER_SEC: f32 = 100.0;
const WINDOW: usize = 1024;
const BANDS: usize = 32;
/// The bands a voice coming in shows in, about 280 Hz to 5 kHz.
const VOICE: std::ops::Range<usize> = 4..30;
/// A version's own delay is looked for this far either way, in 10 ms steps, and further
/// out only when the lines fit much better there.
const NEAR: i32 = 80;
const FAR: i32 = 300;
/// How far a version's lines have to stand out from the same lines moved about (in standard
/// deviations of those) to go by it.
const SURE: f32 = 5.0;
/// Lines this far apart (ms) are at different places in the song.
const APART: i32 = 800;
/// The fewest lines two versions have to share to be compared.
const FEW: usize = 4;

/// How strongly a voice comes in, every 10 ms of the song (mean 0, standard deviation 1).
pub struct Rise(Vec<f32>);

impl Rise {
    /// Over a whole song's interleaved `samples`. `None`: too short or silent.
    pub fn of(samples: impl Iterator<Item = f32>, channels: usize, rate: u32) -> Option<Self> {
        let step = (rate as usize / 16_000).max(1);
        let rate = rate as f32 / step as f32;
        let hop = (rate / PER_SEC).round() as usize;
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(WINDOW);
        let window: Vec<f32> = (0..WINDOW).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos()).collect();
        // Which band each bin is in: evenly spaced by ear from 180 Hz to 6.5 kHz.
        let bin_band: Vec<Option<usize>> = (0..=WINDOW / 2)
            .map(|b| {
                let hz = b as f32 * rate / WINDOW as f32;
                let at = (hz / 180.0).ln() / (6500.0f32 / 180.0).ln() * BANDS as f32;
                (hz >= 180.0 && at < BANDS as f32).then_some(at as usize)
            })
            .collect();
        let mut in_band = [0f32; BANDS];
        bin_band.iter().flatten().for_each(|&b| in_band[b] += 1.0);

        let (mut left, mut right) = (Vec::with_capacity(WINDOW + hop), Vec::with_capacity(WINDOW + hop));
        let mut bands: Vec<[f32; BANDS]> = Vec::new();
        let (mut buf, mut scratch) = (fft.make_input_vec(), fft.make_scratch_vec());
        let (mut a, mut b) = (fft.make_output_vec(), fft.make_output_vec());
        let mut samples = samples;
        let channels = channels.max(1);
        'song: loop {
            while left.len() < WINDOW {
                // Averaged down to about 16 kHz, where all that's measured is.
                let (mut l, mut r) = (0.0, 0.0);
                for _ in 0..step {
                    for c in 0..channels {
                        let Some(s) = samples.next() else { break 'song };
                        match c {
                            0 => l += s,
                            1 => r += s,
                            _ => {}
                        }
                    }
                }
                left.push(l);
                right.push(if channels == 1 { l } else { r });
            }
            for (side, out) in [(&left, &mut a), (&right, &mut b)] {
                buf.iter_mut().zip(side.iter().zip(&window)).for_each(|(x, (s, w))| *x = s * w);
                fft.process_with_scratch(&mut buf, out, &mut scratch).ok()?;
            }
            // What's the same on both sides, less what isn't: a lead voice is in the middle.
            let mut row = [0f32; BANDS];
            for ((l, r), band) in a.iter().zip(&b).zip(&bin_band) {
                if let Some(band) = band {
                    row[*band] += ((l + r).norm() - (l - r).norm()).max(0.0) / 2.0;
                }
            }
            row.iter_mut().zip(&in_band).for_each(|(x, n)| *x /= n.max(1.0));
            bands.push(row);
            left.drain(..hop);
            right.drain(..hop);
        }
        Self::from_bands(bands)
    }

    fn from_bands(mut bands: Vec<[f32; BANDS]>) -> Option<Self> {
        let loudest = bands.iter().flatten().fold(0f32, |m, x| m.max(*x));
        if bands.len() < 20 * PER_SEC as usize || loudest <= 0.0 {
            return None;
        }
        bands.iter_mut().flatten().for_each(|x| *x = (*x + loudest * 1e-3).ln());
        let mut sums = vec![[0f64; BANDS]; bands.len() + 1];
        for (i, row) in bands.iter().enumerate() {
            for (k, x) in row.iter().enumerate() {
                sums[i + 1][k] = sums[i][k] + *x as f64;
            }
        }
        // How much louder the next moment is than the last one, at two lengths.
        let steps = |w: usize| -> Vec<f32> {
            let n = bands.len();
            let mut out: Vec<f32> = (0..n)
                .map(|t| {
                    let (from, to) = (t.saturating_sub(w), (t + w).min(n));
                    let mean = |a: usize, b: usize, k: usize| (sums[b][k] - sums[a][k]) / (b - a).max(1) as f64;
                    VOICE.map(|k| (mean(t, to, k) - mean(from, t, k)).max(0.0) as f32).sum::<f32>()
                })
                .collect();
            normalize(&mut out);
            out
        };
        let mut rise: Vec<f32> = steps(20).iter().zip(steps(40)).map(|(a, b)| a + b).collect();
        normalize(&mut rise);
        // A window says what's in its middle, 32 ms after its start.
        rise.splice(0..0, [0.0; 3]);
        Some(Self(rise))
    }

    fn at(&self, i: i32) -> f32 {
        usize::try_from(i).ok().and_then(|i| self.0.get(i)).copied().unwrap_or(0.0)
    }

    fn length_ms(&self) -> i32 {
        self.0.len() as i32 * 10
    }

    /// How well lines starting at `starts` (10 ms) fall on voices coming in, at the delay
    /// up to `span` that suits them best: that and the delay.
    fn fit(&self, starts: &[i32], span: i32) -> (f32, i32) {
        let score = |d: i32| starts.iter().map(|s| self.at(s + d)).sum::<f32>() / (starts.len() as f32).sqrt();
        (-span..=span).map(|d| (score(d), d)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or_default()
    }
}

fn normalize(x: &mut [f32]) {
    let (mean, sd) = spread(x);
    x.iter_mut().for_each(|v| *v = (*v - mean) / sd.max(1e-9));
}

fn spread(x: &[f32]) -> (f32, f32) {
    let n = x.len().max(1) as f32;
    let mean = x.iter().sum::<f32>() / n;
    (mean, (x.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n).sqrt())
}

/// How a version sounds against the song.
#[derive(Clone, Copy, Debug)]
struct Heard {
    /// How far it stands out from the same lines moved about.
    lead: f32,
    /// Better than every one of those too: gone by.
    sure: bool,
    /// How much later than its times its lines are sung (ms).
    late: i32,
}

fn hear(rise: &Rise, lines: &[Sung]) -> Heard {
    let mut starts: Vec<i32> = lines.iter().map(|l| l.at / 10).collect();
    starts.dedup();
    let near = rise.fit(&starts, NEAR);
    let far = rise.fit(&starts, FAR);
    let (fit, late) = if far.0 > (near.0 * 1.4).max(near.0 + 2.5) { far } else { near };
    let end = rise.0.len() as f32;
    let mut moved = Vec::new();
    for speed in [0.015f32, 0.03, 0.05, 0.08, 0.12] {
        for speed in [1.0 + speed, 1.0 - speed] {
            for by in [230.0f32, -230.0, 510.0, -510.0, 770.0, -770.0] {
                let there: Vec<i32> = starts.iter().map(|s| *s as f32 * speed + by).filter(|s| *s > 50.0 && *s < end - 50.0).map(|s| s as i32).collect();
                if there.len() >= FEW.max(starts.len() / 2) {
                    moved.push(rise.fit(&there, NEAR).0);
                }
            }
        }
    }
    let (mean, sd) = spread(&moved);
    let best = moved.iter().fold(f32::MIN, |m, x| m.max(*x));
    let lead = if moved.len() < 10 { 0.0 } else { (fit - mean) / sd.max(1e-3) };
    Heard { lead, sure: lead >= SURE && fit > best, late: late * 10 }
}

/// A sung line: when it starts, its letters alone, and which of the lyrics' lines it is.
struct Sung {
    at: i32,
    text: String,
    line: usize,
}

fn sung(l: &Lyrics) -> Vec<Sung> {
    let letters = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let mut out: Vec<Sung> = l
        .lines
        .iter()
        .enumerate()
        .filter(|(_, x)| !x.instrumental)
        .map(|(line, x)| Sung { at: x.start, text: letters(&x.text), line })
        .filter(|s| !s.text.is_empty())
        .collect();
    out.sort_by_key(|s| s.at);
    out
}

/// The lines two versions have in common, in order, by their words. A chorus comes more
/// than once: of the ways to pair them up, the one with the pairs closest in time.
fn pairs(a: &[Sung], b: &[Sung]) -> Vec<(usize, usize)> {
    let worth = |i: usize, j: usize| (a[i].text == b[j].text).then(|| 1.0 + (1.0 - (a[i].at - b[j].at).abs() as f32 / 20_000.0).max(0.0));
    let (n, m) = (a.len(), b.len());
    let mut best = vec![0f32; (n + 1) * (m + 1)];
    let k = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let skip = best[k(i + 1, j)].max(best[k(i, j + 1)]);
            best[k(i, j)] = worth(i, j).map_or(skip, |w| skip.max(w + best[k(i + 1, j + 1)]));
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if worth(i, j).is_some_and(|w| w + best[k(i + 1, j + 1)] >= best[k(i, j)]) {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[k(i + 1, j)] >= best[k(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn median(mut x: Vec<i32>) -> i32 {
    x.sort_unstable();
    x.get(x.len() / 2).copied().unwrap_or(0)
}

/// How one version's times stand to another's.
struct Apart {
    pairs: Vec<(usize, usize)>,
    /// How much later the other has most lines.
    later: i32,
    /// The share of the lines that are at the same place, that apart.
    same: f32,
    /// The same times but for rounding: one was taken from the other, so it says nothing more.
    copy: bool,
}

/// `None`: too few lines in common to say.
fn apart(a: &[Sung], b: &[Sung]) -> Option<Apart> {
    let pairs = pairs(a, b);
    if pairs.len() < FEW.max(a.len().min(b.len()) * 3 / 10) {
        return None;
    }
    let by: Vec<i32> = pairs.iter().map(|&(i, j)| b[j].at - a[i].at).collect();
    let share = |ok: &dyn Fn(i32) -> bool| by.iter().filter(|d| ok(**d)).count() as f32 / by.len() as f32;
    let later = median(by.clone());
    let same = share(&|d| (d - later).abs() <= APART);
    Some(Apart { later, same, copy: share(&|d| (d - later).abs() <= 60) >= 0.9, pairs })
}

/// Who made a source's times: two that take them from the same place count once.
fn maker(p: Provider) -> u8 {
    match p {
        Provider::PortatoRich | Provider::LegatoSynced => 0,
        Provider::BLyricsRich | Provider::BLyricsSynced => 1,
        Provider::BinimumRich | Provider::BinimumSynced => 2,
        Provider::UnisonRich | Provider::UnisonWord | Provider::UnisonSynced => 3,
        Provider::NeteaseWord | Provider::NeteaseSynced => 4,
        _ => 5,
    }
}

struct Version<'a> {
    lyrics: &'a Lyrics,
    /// Where it is in the set; `None`: another upload, looked up for this.
    source: Option<usize>,
    lines: Vec<Sung>,
    heard: Heard,
}

/// Whether there's anything to check: timed lyrics not checked before.
pub fn due(set: &LyricsSet) -> bool {
    set.checked < CHECKED && set.sources.iter().any(checkable)
}

fn checkable(l: &Lyrics) -> bool {
    // (What a file of the user's own says stands.)
    l.sync != Sync::None && !matches!(l.provider, Provider::LocalSynced | Provider::LocalPlain | Provider::MusixmatchSaved) && sung(l).len() >= FEW
}

pub struct Checked {
    pub set: LyricsSet,
    /// A version was heard to fit the song.
    pub sure: bool,
    /// What was found, for the log.
    pub said: String,
}

/// Holds `set`'s timed lyrics, and `more` uploads of them from LRCLib, against the song.
pub fn check(set: &LyricsSet, more: &[Lyrics], rise: &Rise) -> Checked {
    let sources = set.sources.iter().enumerate().map(|(i, l)| (Some(i), l));
    let versions: Vec<Version> = sources
        .chain(more.iter().map(|l| (None, l)))
        .filter(|(_, l)| checkable(l))
        .map(|(source, lyrics)| {
            let lines = sung(lyrics);
            Version { lyrics, source, heard: hear(rise, &lines), lines }
        })
        .collect();
    let mut out = set.clone();
    out.astray.clear();
    out.checked = CHECKED;
    let best = versions.iter().filter(|v| v.heard.sure).max_by(|a, b| a.heard.lead.total_cmp(&b.heard.lead));
    let found: Vec<(usize, Verdict)> = match best {
        Some(best) => {
            let settled = outvoted(best, &witnesses(best, &versions));
            versions.iter().filter_map(|v| Some((v.source?, against(v, best, &settled, &versions)))).collect()
        }
        None => versions.iter().filter_map(|v| Some((v.source?, by_vote(v, &versions)))).collect(),
    };
    let mut said = Vec::new();
    for (i, verdict) in found {
        let l = &mut out.sources[i];
        let lead = versions.iter().find(|v| v.source == Some(i)).map_or(0.0, |v| v.heard.lead);
        match verdict {
            Verdict::Astray => {
                out.astray.push(l.provider);
                said.push(format!("{} doesn't go with it ({lead:.1})", l.provider.key()));
            }
            Verdict::Fits { later, moved } => {
                said.push(format!("{} {:+.2} s, {} lines moved ({lead:.1})", l.provider.key(), later as f32 / 1000.0, moved.len()));
                retime(l, later, &moved, rise.length_ms());
            }
        }
    }
    // Another upload fits where none of the song's own was heard to: it takes LRCLib's place.
    if let Some(best) = best.filter(|b| b.source.is_none()) {
        let mut l = best.lyrics.clone();
        retime(&mut l, best.heard.late, &HashMap::new(), rise.length_ms());
        out.astray.retain(|p| *p != l.provider);
        said.push(format!("taking another upload, {:+.2} s ({:.1})", best.heard.late as f32 / 1000.0, best.heard.lead));
        match out.sources.iter_mut().find(|x| x.provider == l.provider) {
            Some(at) => *at = l,
            None => out.sources.push(l),
        }
    }
    Checked { set: out, sure: best.is_some(), said: said.join("; ") }
}

enum Verdict {
    Astray,
    /// Its lines are sung `later` than it has them, but for `moved`: where those start (ms).
    Fits { later: i32, moved: HashMap<usize, i32> },
}

/// The other versions of the song, once for each maker, and one of those that are copies
/// of each other. (A copy of `v` still counts where it was changed.)
fn witnesses<'a, 'b>(v: &Version, all: &'a [Version<'b>]) -> Vec<(&'a Version<'b>, Apart)> {
    let mut out: Vec<(&Version, Apart)> = Vec::new();
    for o in all.iter().filter(|o| o.source.is_some() && !std::ptr::eq(*o, v) && maker(o.lyrics.provider) != maker(v.lyrics.provider)) {
        let Some(a) = apart(&v.lines, &o.lines) else { continue };
        if !out.iter().any(|(x, _)| maker(x.lyrics.provider) == maker(o.lyrics.provider) || apart(&x.lines, &o.lines).is_some_and(|a| a.copy)) {
            out.push((o, a));
        }
    }
    out
}

/// The lines of `v` that two others or more have at one other place, and where (on `v`'s clock).
fn outvoted(v: &Version, witnesses: &[(&Version, Apart)]) -> HashMap<usize, i32> {
    let mut out = HashMap::new();
    for (i, line) in v.lines.iter().enumerate() {
        let there: Vec<i32> = witnesses.iter().filter(|(_, a)| a.same >= 0.6).filter_map(|(o, a)| a.pairs.iter().find(|p| p.0 == i).map(|p| o.lines[p.1].at - a.later)).collect();
        let to = median(there.clone());
        if there.len() >= 2 && there.iter().all(|t| (t - to).abs() <= 500 && (t - line.at).abs() > APART) {
            out.insert(line.line, to);
        }
    }
    out
}

/// `v` against `best`, the version heard to fit the song best, with its own stray lines at
/// the places in `settled`.
fn against(v: &Version, best: &Version, settled: &HashMap<usize, i32>, all: &[Version]) -> Verdict {
    let own = Verdict::Fits { later: v.heard.late, moved: HashMap::new() };
    if std::ptr::eq(v, best) {
        return Verdict::Fits { later: v.heard.late, moved: settled.iter().map(|(i, at)| (*i, at + v.heard.late)).collect() };
    }
    let Some(a) = apart(&v.lines, &best.lines) else {
        // Hardly a line in common (another script, say): only what's heard of it counts.
        return if v.heard.sure {
            own
        } else if v.heard.lead < 2.0 {
            Verdict::Astray
        } else {
            Verdict::Fits { later: 0, moved: HashMap::new() }
        };
    };
    let later = a.later + best.heard.late;
    // One with its words timed is worth mending; lines alone the best one has as well.
    let enough = if v.lyrics.sync == Sync::Word || v.heard.sure { 0.6 } else { 0.85 };
    if a.same < enough || later.abs() > FAR * 10 {
        return if v.heard.sure { own } else { Verdict::Astray };
    }
    // Lines one of the two has wrong: whichever the other versions have them nearer to.
    let others: Vec<(&Version, Apart, i32)> = all
        .iter()
        .filter(|o| !std::ptr::eq(*o, v) && !std::ptr::eq(*o, best))
        .filter_map(|o| {
            let to_best = apart(&o.lines, &best.lines)?;
            let to_v = apart(&v.lines, &o.lines)?;
            (!to_best.copy && !to_v.copy && to_best.same >= 0.6).then(|| (o, to_v, to_best.later + best.heard.late))
        })
        .collect();
    let mut moved = HashMap::new();
    for &(i, j) in &a.pairs {
        let there = settled.get(&best.lines[j].line).copied().unwrap_or(best.lines[j].at) + best.heard.late;
        let here = v.lines[i].at + later;
        if (here - there).abs() <= if v.heard.sure { APART } else { 500 } {
            continue;
        }
        let mut votes = HashMap::new();
        for (o, to_v, late) in &others {
            if let Some(&(_, k)) = to_v.pairs.iter().find(|p| p.0 == i) {
                let at = o.lines[k].at + late;
                let (to_here, to_there) = ((at - here).abs(), (at - there).abs());
                if to_here.min(to_there) <= 2000 && (to_here - to_there).abs() > APART / 2 {
                    *votes.entry(maker(o.lyrics.provider)).or_insert(0) += (to_there < to_here) as i32 * 2 - 1;
                }
            }
        }
        let votes: i32 = votes.values().map(|v| v.signum()).sum();
        // The best one's word counts, `v`'s own too if it was heard to fit as well.
        if votes + 1 - (v.heard.sure as i32) > 0 {
            moved.insert(v.lines[i].line, there);
        }
    }
    Verdict::Fits { later, moved }
}

/// `v` against the others, where no voice could be made out. Its delay isn't known then.
fn by_vote(v: &Version, all: &[Version]) -> Verdict {
    let others = witnesses(v, all);
    let agree = |a: &Apart| a.same >= 0.85 && a.later.abs() <= 1500 && !a.copy;
    let backed = others.iter().any(|(_, a)| agree(a));
    let against: Vec<&Version> = others.iter().filter(|(_, a)| a.same < 0.6 || a.later.abs() > 1500).map(|(o, _)| *o).collect();
    let alone = against.iter().enumerate().any(|(i, x)| against[..i].iter().any(|y| apart(&x.lines, &y.lines).is_some_and(|a| agree(&a))));
    if !backed && alone {
        return Verdict::Astray;
    }
    Verdict::Fits { later: 0, moved: outvoted(v, &others) }
}

/// Moves `l`'s lines `later`, and those in `moved` to where that says. A line left between
/// two that moved differently goes along by how near it is to each, so the order holds.
fn retime(l: &mut Lyrics, later: i32, moved: &HashMap<usize, i32>, song_ms: i32) {
    if later == 0 && moved.is_empty() {
        return;
    }
    let anchors: Vec<(i32, i32)> = {
        let mut a: Vec<(i32, i32)> = l
            .lines
            .iter()
            .enumerate()
            .filter(|(_, x)| !x.instrumental)
            .map(|(i, x)| (x.start, moved.get(&i).copied().unwrap_or(x.start + later)))
            .collect();
        a.sort_unstable();
        a.dedup_by_key(|x| x.0);
        a
    };
    let to = |at: i32| anchors.binary_search_by_key(&at, |a| a.0).map_or(at + later, |i| anchors[i].1).max(0);
    let mut lines: Vec<Line> = l.lines.iter().filter(|x| !x.instrumental).cloned().collect();
    // A line without timed words lasts to the next one: it still does after the move.
    let next: Vec<Option<i32>> = lines.iter().enumerate().map(|(i, x)| lines.get(i + 1).filter(|n| x.parts.is_empty() && (n.start - x.end()).abs() <= 20).map(|n| n.start)).collect();
    for (x, next) in lines.iter_mut().zip(next) {
        let by = to(x.start) - x.start;
        x.start += by;
        x.parts.iter_mut().chain(&mut x.timed_roman).for_each(|p| p.start += by);
        if let Some(n) = next {
            x.dur = (to(n) - x.start).max(0);
        }
    }
    lines.sort_by_key(|x| x.start);
    l.lines = crate::lyrics::insert_instrumentals(lines, song_ms);
}

/// The rises of the song in `shared`, all of which is in memory.
pub fn listen(shared: Arc<crate::stream::Shared>) -> Option<Rise> {
    let d = crate::stream::decoder_in_memory(shared).inspect_err(|e| log::info!("lyrics timing: {e:#}")).ok()?;
    let (channels, rate) = (rodio::Source::channels(&d).get() as usize, rodio::Source::sample_rate(&d).get());
    Rise::of(d, channels, rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 16_000;

    /// A minute and a half of beat and wide chords with a voice coming in at `at` (ms),
    /// for a second and a half each time.
    fn song(at: &[i32]) -> Rise {
        let n = RATE as usize * 90;
        let mut seed = 1u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
        };
        let mut out = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let beat = noise() * 0.3 * (-(t % 0.5) * 30.0).exp();
            let chord = (t * 330.0 * std::f32::consts::TAU).sin() * 0.1;
            let ms = (t * 1000.0) as i32;
            let voice: f32 = if at.iter().any(|a| (*a..a + 1500).contains(&ms)) { (2..12).map(|h| (t * 210.0 * h as f32 * std::f32::consts::TAU).sin()).sum::<f32>() * 0.04 } else { 0.0 };
            out.extend([beat + chord + voice, beat - chord + voice]);
        }
        Rise::of(out.into_iter(), 2, RATE).unwrap()
    }

    /// Starts as sung: uneven, as lines are.
    fn starts() -> Vec<i32> {
        let mut at = 4300;
        (0..20)
            .map(|i| {
                at += 2900 + (i * i * 577) % 2300;
                at
            })
            .collect()
    }

    fn lyrics(provider: Provider, at: impl IntoIterator<Item = i32>) -> Lyrics {
        let at: Vec<i32> = at.into_iter().collect();
        let line = |(i, s): (usize, &i32)| Line { start: *s, dur: at.get(i + 1).map_or(2000, |n| n - s), text: format!("line {i}"), ..Default::default() };
        Lyrics { lines: at.iter().enumerate().map(line).collect(), sync: Sync::Line, provider, language: None, songwriters: vec![], unison: None }
    }

    fn set(sources: Vec<Lyrics>) -> LyricsSet {
        LyricsSet { sources, ..Default::default() }
    }

    fn times(set: &LyricsSet, p: Provider) -> Vec<i32> {
        set.get(p).unwrap().lines.iter().filter(|l| !l.instrumental).map(|l| l.start).collect()
    }

    fn close(a: &[i32], b: &[i32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 120)
    }

    /// One timed for another speed, which falls behind line by line, isn't shown; the ones
    /// that go with the song are, even outnumbered by copies of it, and lose their delay.
    #[test]
    fn a_version_that_falls_behind_is_left_out() {
        let at = starts();
        let slow = || at.iter().map(|s| s * 107 / 100);
        let s = set(vec![lyrics(Provider::PortatoRich, slow()), lyrics(Provider::BLyricsSynced, slow()), lyrics(Provider::BinimumSynced, slow()), lyrics(Provider::LrclibSynced, at.iter().map(|s| s - 600))]);
        let c = check(&s, &[], &song(&at));
        assert!(c.sure, "{}", c.said);
        assert_eq!(c.set.astray, [Provider::PortatoRich, Provider::BLyricsSynced, Provider::BinimumSynced]);
        assert!(close(&times(&c.set, Provider::LrclibSynced), &at), "{}", c.said);
        let order: Vec<_> = Provider::ALL.iter().map(|p| (*p, true)).collect();
        assert_eq!(crate::lyrics::choose(&order, &HashMap::new(), "v", &c.set), Some(Provider::LrclibSynced));
        assert!(!due(&c.set));
    }

    #[test]
    fn single_lines_far_off_go_where_they_are_sung() {
        let at = starts();
        let mut wrong = at.clone();
        wrong[7] += 2500;
        wrong[8] += 1900;
        let s = set(vec![lyrics(Provider::PortatoRich, wrong.clone()), lyrics(Provider::BinimumSynced, at.clone()), lyrics(Provider::LrclibSynced, at.iter().enumerate().map(|(i, s)| s + 100 + (i as i32 % 3) * 90))]);
        let c = check(&s, &[], &song(&at));
        assert!(c.sure && c.set.astray.is_empty(), "{}", c.said);
        assert!(close(&times(&c.set, Provider::PortatoRich), &at), "{}", c.said);
        // Where nothing can be heard, by what two others say.
        let quiet = check(&s, &[], &song(&[]));
        assert!(!quiet.sure, "{}", quiet.said);
        assert_eq!(times(&quiet.set, Provider::PortatoRich).iter().zip(&at).filter(|(a, b)| (**a - **b).abs() > 400).count(), 0, "{}", quiet.said);
    }

    #[test]
    fn another_upload_is_taken_when_the_songs_own_is_wrong() {
        let at = starts();
        let s = set(vec![lyrics(Provider::LrclibSynced, at.iter().map(|s| s * 9 / 10 + 3100))]);
        let more = [lyrics(Provider::LrclibSynced, at.iter().map(|s| s * 11 / 10)), lyrics(Provider::LrclibSynced, at.iter().map(|s| s + 300))];
        let c = check(&s, &more, &song(&at));
        assert!(c.sure && c.set.astray.is_empty() && c.set.sources.len() == 1, "{}", c.said);
        assert!(close(&times(&c.set, Provider::LrclibSynced), &at), "{}", c.said);
    }

    /// Nothing to go by: nothing is touched.
    #[test]
    fn one_source_and_no_voice_stays_as_it_is() {
        let at = starts();
        let s = set(vec![lyrics(Provider::LrclibSynced, at.clone()), lyrics(Provider::BinimumSynced, at.iter().map(|s| s * 12 / 10))]);
        let c = check(&s, &[], &song(&[]));
        assert!(!c.sure && c.set.astray.is_empty(), "{}", c.said);
        assert_eq!(times(&c.set, Provider::LrclibSynced), at);
    }

    #[test]
    fn moved_lines_keep_their_words_with_them_and_their_breaks() {
        let mut l = lyrics(Provider::PortatoRich, [1000, 4000, 20_000]);
        l.lines[1].parts = vec![crate::lyrics::Part { start: 4000, dur: 500, text: "la".into(), bg: false }];
        l.lines[1].dur = 500;
        retime(&mut l, 500, &HashMap::from([(1, 6000)]), 30_000);
        let sung: Vec<_> = l.lines.iter().filter(|x| !x.instrumental).collect();
        assert_eq!(sung.iter().map(|x| x.start).collect::<Vec<_>>(), [1500, 6000, 20_500]);
        assert_eq!((sung[0].dur, sung[1].parts[0].start), (4500, 6000));
        assert!(l.lines.iter().any(|x| x.instrumental && x.start == 6500));
    }
}
