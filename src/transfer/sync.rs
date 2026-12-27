//! Keeping a transferred playlist in step with Spotify.
//!
//! A finished transfer can leave a [`Link`]: this Spotify playlist feeds that YouTube
//! Music playlist. A check reads the Spotify playlist again, matches the songs that are
//! new since the last one, and adds the sure matches; doubtful ones wait for a review
//! and hold nothing up. Songs already seen are never added again, so one removed on the
//! YouTube Music side stays removed.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::Instant;

use anyhow::{Context, Result};
use futures_util::{StreamExt, stream};

use super::spotify::{self, Source, Track};
use super::{CONCURRENCY, Dest, PLAYLIST_MAX, Search, Transfer, best, candidates, retry, search_song, signed_out};
use crate::ytm;
use crate::ytmapi::Api;

const LINK_VERSION: u32 = 1;
const HOUR: u64 = 3600;

#[derive(Default)]
pub(super) struct State {
    changed: tokio::sync::Notify,
    active: AtomicBool,
    epoch: AtomicU64,
    attempts: Mutex<HashMap<String, Instant>>,
    suspended: Mutex<HashSet<String>>,
    files: Mutex<()>,
    schedule: Mutex<Save>,
}

#[derive(Default)]
struct Save {
    pending: Option<Auto>,
    failed: Option<Auto>,
}

fn flush_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// One writer per file. Never truncate a working link or frequency setting in place.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("missing parent")?;
    std::fs::create_dir_all(parent)?;
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(tmp, path)?;
    flush_dir(parent)
}

fn read_auto(path: &Path) -> Auto {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    Auto::ALL.into_iter().find(|a| a.key() == text.trim()).unwrap_or(Auto::Off)
}

fn safe_key(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

struct Access<'a> {
    key: &'a str,
    epoch: u64,
    spotify: u64,
    scheduled: bool,
}

/// When synced playlists are checked without being asked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Auto {
    Off,
    /// Once each time the app starts.
    Start,
    /// At the start, then every six hours while the app stays open.
    Hours,
}

impl Auto {
    pub const ALL: [Auto; 3] = [Auto::Off, Auto::Start, Auto::Hours];

    fn key(self) -> &'static str {
        match self {
            Auto::Off => "off",
            Auto::Start => "start",
            Auto::Hours => "6h",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Auto::Off => crate::tr!("sync-auto-off"),
            Auto::Start => crate::tr!("sync-auto-start"),
            Auto::Hours => crate::tr!("sync-auto-hours"),
        }
    }
}

/// Why a link's checks fail, when it's for the user to put right.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Problem {
    /// The Spotify sign-in is gone or expired, and this playlist needs one.
    SpotifySignIn,
    /// Spotify no longer has the playlist, or it was made private.
    Unreadable,
    /// The YouTube Music playlist was deleted.
    PlaylistGone,
}

/// A link as its row shows it, without its songs.
#[derive(Clone)]
pub struct Row {
    pub key: String,
    pub name: String,
    pub art: Option<String>,
    pub liked: bool,
    /// The playlist to open (its newest part), when it goes to one; and every part.
    pub playlist: Option<String>,
    pub parts: Vec<String>,
    pub account: (String, String),
    pub songs: usize,
    pub to_review: usize,
    pub last_checked: Option<u64>,
    pub last_added: usize,
    pub last_removed: usize,
    /// Songs removed on Spotify are removed here too.
    pub remove: bool,
    pub problem: Option<Problem>,
    /// Shown once checks have failed three times running.
    pub error: Option<String>,
}

/// Where a link's songs go.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum LinkDest {
    /// The playlist's name, and its parts' IDs (more than one past 5,000 songs).
    Playlists { title: String, ids: Vec<String> },
    Liked,
}

/// One song of the Spotify playlist, as of the last check.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct LinkSong {
    pub track: Track,
    /// `Pending`: not searched yet (the search failed; the next check tries again).
    pub result: Search,
    /// Seen in the destination. A duplicate skipped by YouTube also counts.
    #[serde(default)]
    pub added: Option<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Insertion {
    playlist: String,
    set: String,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Link {
    version: u32,
    /// Spotify playlist ID, or "liked".
    pub key: String,
    /// The Spotify playlist's name when last read.
    pub name: String,
    #[serde(default)]
    pub art: Option<String>,
    pub dest: LinkDest,
    /// The YouTube Music sign-in and channel the destination belongs to.
    pub account: (String, String),
    pub songs: Vec<LinkSong>,
    /// Only a creation receipt proves ownership. Older links have no receipts.
    #[serde(default)]
    inserted: HashMap<String, Insertion>,
    /// Entries of the Spotify playlist that couldn't be read when no song was missing.
    #[serde(default)]
    unread: usize,
    /// Unix seconds.
    #[serde(default)]
    pub last_checked: Option<u64>,
    /// Songs the last check added.
    #[serde(default)]
    pub last_added: usize,
    /// Why the last check failed.
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub problem: Option<Problem>,
    /// Take a song out of the playlist once it's gone from the Spotify one. Only songs
    /// this link added, and never from Liked Music.
    #[serde(default)]
    pub remove: bool,
    /// Songs the last check removed.
    #[serde(default)]
    pub last_removed: usize,
    /// Checks failed in a row.
    #[serde(default)]
    failures: u32,
    /// When a check last ran, whether or not it worked (Unix seconds).
    #[serde(default)]
    last_tried: Option<u64>,
}

impl Link {
    pub fn source(&self) -> Source {
        Source::parse_key(&self.key)
    }

    /// Songs with a doubtful match, waiting for a review.
    pub fn to_review(&self) -> usize {
        self.songs.iter().filter(|s| matches!(s.result, Search::Unsure(_)) && s.added.is_none()).count()
    }

    /// The playlist to open (its newest part), when it goes to one.
    pub fn playlist(&self) -> Option<&str> {
        match &self.dest {
            LinkDest::Playlists { ids, .. } => ids.last().map(String::as_str),
            LinkDest::Liked => None,
        }
    }

    fn row(&self) -> Row {
        Row {
            key: self.key.clone(),
            name: self.name.clone(),
            art: self.art.clone(),
            liked: self.dest == LinkDest::Liked,
            playlist: self.playlist().map(str::to_owned),
            parts: match &self.dest {
                LinkDest::Playlists { ids, .. } => ids.clone(),
                LinkDest::Liked => Vec::new(),
            },
            account: self.account.clone(),
            songs: self.songs.len(),
            to_review: self.to_review(),
            last_checked: self.last_checked,
            last_added: self.last_added,
            last_removed: self.last_removed,
            remove: self.remove,
            problem: self.problem,
            error: self.error.clone().filter(|_| self.failures >= 3),
        }
    }

    /// Whether a check is due without being asked for. A check that failed is tried
    /// again after an hour, then six, then once a day; one that needs the user (the
    /// playlist is gone on either side) waits for them.
    fn delay(&self, auto: Auto, wall: u64, attempt: Option<Duration>, uptime: Duration) -> Option<Duration> {
        if auto == Auto::Off || self.source() == Source::Liked || matches!(self.problem, Some(Problem::Unreadable | Problem::PlaylistGone)) {
            return None;
        }
        if self.failures == 0 && auto == Auto::Start {
            return attempt.is_none().then_some(Duration::ZERO);
        }
        let hours = match self.failures { 0 | 2 => 6, 1 => 1, _ => 24 };
        let interval = Duration::from_secs(hours * HOUR);
        // Only use wall time for a previous run. A clock set back must neither
        // postpone a check indefinitely nor keep retrying every few seconds.
        let elapsed = attempt.unwrap_or_else(|| match self.last_tried.or(self.last_checked) {
            Some(last) if last <= wall => Duration::from_secs(wall - last),
            Some(_) if self.failures > 0 => uptime,
            _ => interval,
        });
        Some(interval.saturating_sub(elapsed))
    }
}

/// What a failed check says about the link, if it's for the user to put right.
fn problem(e: &anyhow::Error) -> Option<Problem> {
    e.chain().find_map(|c| {
        if c.is::<spotify::SignedOut>() {
            Some(Problem::SpotifySignIn)
        } else if c.is::<spotify::NotFound>() {
            Some(Problem::Unreadable)
        } else if c.is::<PlaylistGone>() {
            Some(Problem::PlaylistGone)
        } else {
            None
        }
    })
}

/// The YouTube Music playlist a link adds to is no longer there.
#[derive(Debug)]
struct PlaylistGone;

impl std::fmt::Display for PlaylistGone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::tr!("sync-playlist-gone"))
    }
}

impl std::error::Error for PlaylistGone {}

fn not_found(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.downcast_ref::<crate::ytmapi::ApiError>().is_some_and(|a| a.status == 404))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What tells one Spotify song from another: its URI, or for a song saved before those
/// were kept, its title, artists and length.
fn label(t: &Track) -> String {
    format!("{}|{}|{}", t.name.to_lowercase(), t.artist_line().to_lowercase(), t.duration.unwrap_or(0))
}

/// The link's songs after reading the playlist again, in Spotify's order: songs seen
/// before keep what's known about them (each copy of a song listed twice keeps its
/// own), new ones are `Pending`. Songs no longer on Spotify are left out.
fn carry_over(old: Vec<LinkSong>, read: Vec<Track>) -> (Vec<LinkSong>, Vec<LinkSong>) {
    let mut by_uri: HashMap<String, VecDeque<LinkSong>> = HashMap::new();
    let mut by_label: HashMap<String, VecDeque<LinkSong>> = HashMap::new();
    for song in old {
        match song.track.uri.clone() {
            Some(uri) => by_uri.entry(uri).or_default().push_back(song),
            None => by_label.entry(label(&song.track)).or_default().push_back(song),
        }
    }
    let songs = read
        .into_iter()
        .map(|track| {
            let seen = track.uri.as_ref().and_then(|u| by_uri.get_mut(u)?.pop_front()).or_else(|| by_label.get_mut(&label(&track))?.pop_front());
            match seen {
                Some(song) => LinkSong { track, ..song },
                None => LinkSong { track, result: Search::Pending, added: None },
            }
        })
        .collect();
    let gone = by_uri.into_values().chain(by_label.into_values()).flatten().collect();
    (songs, gone)
}

/// Whether the `gone` songs may still be on Spotify: not all of the playlist came, or more
/// of it than `before` couldn't be read (some playlists always have an entry like that).
fn hides_songs(unread: Option<usize>, before: usize, gone: usize) -> bool {
    gone > 0 && unread.is_none_or(|n| n > before)
}

/// The songs to take out of the playlist: the ones this link added that are gone from
/// Spotify, unless a song still there goes to the same one.
fn to_remove(songs: &[LinkSong], gone: &[LinkSong]) -> HashSet<String> {
    let keep: HashSet<&str> = songs.iter().filter_map(|s| s.added.as_deref()).collect();
    gone.iter().filter_map(|s| s.added.clone()).filter(|id| !keep.contains(id.as_str())).collect()
}

fn receipts(part: &str, requested: &[String], answer: &serde_json::Value) -> HashMap<String, Insertion> {
    let mut inserted = HashMap::new();
    if answer["status"] != "STATUS_SUCCEEDED" {
        return inserted;
    }
    for edit in answer["playlistEditResults"].as_array().into_iter().flatten() {
        let add = &edit["playlistEditVideoAddedResultData"];
        if let (Some(video), Some(set)) = (add["videoId"].as_str(), add["setVideoId"].as_str())
            && !set.trim().is_empty() && requested.iter().any(|id| id == video)
        {
            inserted.insert(video.to_owned(), Insertion { playlist: part.to_owned(), set: set.to_owned() });
        }
    }
    inserted
}

fn owned(entries: &HashMap<String, Insertion>, part: &str, id: &str, set: Option<&str>) -> bool {
    entries.get(id).is_some_and(|entry| entry.playlist == part && !entry.set.trim().is_empty() && Some(entry.set.as_str()) == set)
}

impl Transfer {
    fn links_dir(&self) -> PathBuf {
        self.dir().join("links")
    }

    pub(super) fn load_links(&self) -> Vec<Link> {
        self.auto.store(read_auto(&self.dir().join("sync")) as u8, Ordering::Release);
        let Ok(dir) = std::fs::read_dir(self.links_dir()) else { return Vec::new() };
        let mut links: Vec<Link> = dir
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| serde_json::from_slice::<Link>(&std::fs::read(e.path()).ok()?).ok())
            .filter(|l| l.version == LINK_VERSION && safe_key(&l.key))
            .collect();
        links.sort_by_key(|l| l.name.to_lowercase());
        *self.rows.lock().unwrap() = links.iter().map(Link::row).collect();
        links
    }

    pub fn auto(&self) -> Auto {
        Auto::ALL[self.auto.load(Ordering::Acquire) as usize % 3]
    }

    pub fn auto_save(&self) -> (Option<Auto>, Option<Auto>) {
        let state = self.sync_state.schedule.lock().unwrap();
        (state.pending, state.failed)
    }

    /// Suspend dispatch as soon as the user requests a change. One worker
    /// serializes even several taps while the first file is still being flushed.
    pub fn set_auto(self: &Arc<Self>, auto: Auto) {
        let mut state = self.sync_state.schedule.lock().unwrap();
        state.failed = None;
        if state.pending.replace(auto).is_some() {
            return;
        }
        drop(state);
        self.sync_state.changed.notify_one();
        let this = self.clone();
        let save = move || loop {
            let Some(choice) = this.auto_save().0 else { break };
            let result = replace(&this.dir().join("sync"), choice.key().as_bytes());
            let mut state = this.sync_state.schedule.lock().unwrap();
            if result.is_ok() {
                this.auto.store(choice as u8, Ordering::Release);
            }
            if state.pending != Some(choice) {
                continue;
            }
            state.pending = None;
            state.failed = result.is_err().then_some(choice);
            drop(state);
            this.sync_state.changed.notify_one();
            this.wake();
            break;
        };
        if std::thread::Builder::new().name("save schedule".into()).spawn(save).is_err() {
            let mut state = self.sync_state.schedule.lock().unwrap();
            state.failed = state.pending.take();
        }
    }

    /// Populate the phone's test screens without starting a transfer or saving a link.
    #[cfg(test)]
    pub(crate) fn set_test_rows(&self, rows: Vec<Row>) {
        *self.rows.lock().unwrap() = rows;
    }

    /// The links as their rows show them.
    pub fn rows(&self) -> Vec<Row> {
        self.rows.lock().unwrap().clone()
    }

    /// The first link of this account's that needs the user: songs to review, or a
    /// problem only they can put right.
    pub fn needs_you(&self, api: &Api) -> Option<Row> {
        let scope = Self::scope(api)?;
        self.rows.lock().unwrap().iter().find(|r| r.account == scope && (r.to_review > 0 || r.problem.is_some())).cloned()
    }

    /// "Added 4 songs to Road Trip", from checks that ran on their own; and why a check
    /// that was asked for failed.
    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut self.notices.lock().unwrap())
    }

    /// Keep `link` (in place of the one for the same Spotify playlist) and write it.
    fn put_link(&self, link: Link) -> Result<()> {
        anyhow::ensure!(safe_key(&link.key), "invalid sync key");
        let _one = self.sync_state.files.lock().unwrap();
        let path = self.links_dir().join(format!("{}.json", link.key));
        let write = serde_json::to_vec(&link).map_err(anyhow::Error::from).and_then(|bytes| replace(&path, &bytes));
        if let Err(e) = write {
            self.suspend_link(&link.key);
            self.notices.lock().unwrap().push(crate::tr!("phone-set-safe-link").into());
            return Err(e.context(crate::tr!("phone-set-safe-link")));
        }
        let mut links = self.links.lock().unwrap();
        match links.iter_mut().find(|l| l.key == link.key) {
            Some(l) => *l = link,
            None => {
                links.push(link);
                links.sort_by_key(|l| l.name.to_lowercase());
            }
        }
        *self.rows.lock().unwrap() = links.iter().map(Link::row).collect();
        self.sync_state.changed.notify_one();
        Ok(())
    }

    pub fn suspend_link(&self, key: &str) {
        self.sync_state.suspended.lock().unwrap().insert(key.to_owned());
        self.sync_state.changed.notify_one();
    }

    pub fn suspended(&self, key: &str) -> bool {
        self.sync_state.suspended.lock().unwrap().contains(key)
    }

    /// Reserve the same slot as a network check. A late reply cannot overwrite
    /// a stopped link, or bring back removals just switched off.
    fn edit(&self, key: &str, save: impl FnOnce(Link) -> Result<()>) -> Result<()> {
        anyhow::ensure!(safe_key(key), "invalid sync key");
        anyhow::ensure!(!self.running(), crate::tr!("phone-set-sync-busy"));
        {
            let mut checking = self.checking.lock().unwrap();
            anyhow::ensure!(checking.is_none(), crate::tr!("phone-set-sync-busy"));
            *checking = Some(key.to_owned());
        }
        let result = self.link(key).context("missing link").and_then(save);
        if result.is_ok() {
            self.sync_state.suspended.lock().unwrap().remove(key);
        } else {
            self.suspend_link(key);
        }
        *self.checking.lock().unwrap() = None;
        self.sync_state.changed.notify_one();
        self.wake();
        result
    }

    pub fn link(&self, key: &str) -> Option<Link> {
        self.links.lock().unwrap().iter().find(|l| l.key == key).cloned()
    }

    /// The Spotify playlist being checked now.
    pub fn checking(&self) -> Option<String> {
        self.checking.lock().unwrap().clone()
    }

    /// Stop syncing: the YouTube Music playlist stays as it is.
    pub fn unlink(&self, key: &str) -> Result<()> {
        self.suspend_link(key);
        self.edit(key, |_| {
            let _one = self.sync_state.files.lock().unwrap();
            let dir = self.links_dir();
            match std::fs::remove_file(dir.join(format!("{key}.json"))) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                other => other?,
            }
            flush_dir(&dir)?;
            self.links.lock().unwrap().retain(|l| l.key != key);
            self.rows.lock().unwrap().retain(|r| r.key != key);
            self.sync_state.attempts.lock().unwrap().remove(key);
            Ok(())
        })
    }

    /// Whether songs removed on Spotify are removed from the link's playlist too. From
    /// the next check on: what's gone already stays.
    pub fn set_remove(&self, key: &str, on: bool) -> Result<()> {
        self.suspend_link(key);
        self.edit(key, |mut link| {
            anyhow::ensure!(!on || (link.source() != Source::Liked && link.dest != LinkDest::Liked), crate::tr!("phone-set-safe-liked"));
            link.remove = on;
            self.put_link(link)
        })
    }

    /// The link that adds to this playlist, when it's this account's.
    pub fn row_for_playlist(&self, id: &str, api: &Api) -> Option<Row> {
        let scope = Self::scope(api)?;
        self.rows.lock().unwrap().iter().find(|r| r.account == scope && r.parts.iter().any(|p| p == id)).cloned()
    }

    /// Signed in to Spotify again: the links that were waiting for it are due at once.
    pub(super) fn spotify_signed_in(&self) {
        let waiting: Vec<_> = self.rows().into_iter().filter(|r| r.problem == Some(Problem::SpotifySignIn)).collect();
        for row in waiting {
            if self.suspended(&row.key) || row.key == Source::Liked.key() {
                continue;
            }
            let _ = self.edit(&row.key, |mut link| {
                if link.problem == Some(Problem::SpotifySignIn) {
                    (link.problem, link.error, link.failures, link.last_tried) = (None, None, 0, None);
                    self.sync_state.attempts.lock().unwrap().remove(&link.key);
                    self.put_link(link)?;
                }
                Ok(())
            });
        }
    }

    /// Which sign-in and channel a link made now would belong to.
    pub(super) fn scope(api: &Api) -> Option<(String, String)> {
        let account = api.account()?;
        Some((account.cache_id().to_owned(), account.channel().unwrap_or_default().to_owned()))
    }

    /// The link is for the account signed in now.
    fn own_link(&self, link: &Link, api: &Api) -> bool {
        Self::scope(api).is_some_and(|s| s == link.account)
    }

    /// The row's link is for the account signed in now.
    pub fn own(row: &Row, api: &Api) -> bool {
        Self::scope(api).is_some_and(|s| s == row.account)
    }

    /// Take a link made with another sign-in over to this one (the same account signed
    /// in again gets a new sign-in ID).
    pub fn adopt_link(&self, key: &str, api: &Api) -> Result<()> {
        self.edit(key, |mut link| {
            anyhow::ensure!(link.source() != Source::Liked, crate::tr!("phone-set-safe-liked"));
            link.account = Self::scope(api).context(crate::tr!("sync-error-other-account"))?;
            link.remove = false;
            link.inserted.clear();
            (link.problem, link.error, link.failures) = (None, None, 0);
            self.put_link(link)
        })
    }

    /// A finished transfer becomes a link.
    pub(super) fn link_job(&self, api: &Api) -> Result<()> {
        let account = Self::scope(api).context(crate::tr!("sync-error-other-account"))?;
        let link = self.with_job(|j| {
            let dest = match &j.dest {
                Dest::Playlist(title) => LinkDest::Playlists { title: title.clone(), ids: j.created.clone() },
                Dest::Liked => LinkDest::Liked,
            };
            let songs = j.tracks.iter().zip(&j.results).map(|(t, r)| LinkSong { track: t.clone(), result: r.clone(), added: r.track().map(|t| t.id.clone()) }).collect();
            Link { version: LINK_VERSION, key: j.source.key().to_owned(), name: j.name.clone(), art: j.art.clone(), dest, account, songs, inserted: Default::default(), unread: j.not_songs, last_checked: Some(now()), last_added: 0, error: None, problem: None, remove: false, last_removed: 0, failures: 0, last_tried: None }
        });
        anyhow::ensure!(link.source() != Source::Liked, crate::tr!("phone-set-safe-liked"));
        self.sync_state.attempts.lock().unwrap().insert(link.key.clone(), Instant::now());
        let key = link.key.clone();
        self.put_link(link)?;
        self.sync_state.suspended.lock().unwrap().remove(&key);
        Ok(())
    }

    /// What's picked in a review so far, by its place in the link, as the likeliest match:
    /// the app closing before the last song doesn't lose the picks.
    pub(super) fn keep_picks(&self, key: &str, picked: Vec<(usize, crate::model::Track)>) -> Result<()> {
        let Some(mut link) = self.link(key).filter(|_| !picked.is_empty()) else { return Ok(()) };
        let mut changed = false;
        for (i, pick) in picked {
            if let Some(song) = link.songs.get_mut(i)
                && song.added.is_none()
                && matches!(&song.result, Search::Unsure(t) if t.id != pick.id)
            {
                song.result = Search::Unsure(pick);
                changed = true;
            }
        }
        if changed { self.put_link(link) } else { Ok(()) }
    }

    /// A review of a link's doubtful songs is done: keep what was decided.
    pub(super) fn settle_review(&self, key: &str) -> Result<()> {
        let mut link = self.link(key).context("missing link")?;
        anyhow::ensure!(link.source() != Source::Liked && !self.suspended(key), crate::tr!("phone-set-safe-link"));
        let decided: Vec<(usize, Search)> = self.with_job(|j| j.link_songs.iter().copied().zip(j.results.iter().cloned()).collect());
        for (i, result) in decided {
            let Some(song) = link.songs.get_mut(i) else { continue };
            match result {
                // "Keep current pick" leaves it Unsure, and it was added.
                Search::Found(t) | Search::Unsure(t) => {
                    song.added = Some(t.id.clone());
                    song.result = Search::Found(t);
                }
                other => song.result = other,
            }
        }
        self.put_link(link)
    }

    /// Read the Spotify playlist again and add what's new. Runs on its own, beside
    /// whatever is playing; the link's row shows how it went.
    pub fn check_link(self: &Arc<Self>, rt: &crate::backend::Backend, key: &str) {
        if self.suspended(key) || key == Source::Liked.key() {
            return;
        }
        let (this, api, key) = (self.clone(), rt.api(), key.to_owned());
        rt.spawn(async move { this.run_check(&api, &key, false).await });
    }

    /// One check, and what it leaves on the link. `asked`: the user pressed Check now;
    /// otherwise it's the schedule's, which says what it added and keeps quiet about a
    /// failure until it has failed three times.
    async fn run_check(&self, api: &Api, key: &str, scheduled: bool) {
        let access = Access { key, epoch: api.epoch(), spotify: self.account_gen.load(Ordering::Acquire), scheduled };
        if self.running() || self.guard(api, &access).is_err() {
            return;
        }
        {
            // One at a time.
            let mut checking = self.checking.lock().unwrap();
            if checking.is_some() {
                return;
            }
            *checking = Some(key.to_owned());
        }
        self.wake();
        let (snapshot, res) = match self.check(api, &access).await {
            Ok(link) => (Some(link), Ok(())),
            Err(error) => (self.link(key), Err(error)),
        };
        if self.guard(api, &access).is_ok() && let Some(mut link) = snapshot && self.own_link(&link, api) {
            self.sync_state.attempts.lock().unwrap().insert(key.to_owned(), Instant::now());
            link.last_tried = Some(now());
            match res {
                Ok(()) => {
                    (link.problem, link.error, link.failures) = (None, None, 0);
                    let to = match &link.dest {
                        LinkDest::Playlists { title, .. } => title.clone(),
                        LinkDest::Liked => crate::tr!("transfer-liked-songs").to_owned(),
                    };
                    if scheduled && link.last_added > 0 {
                        self.notices.lock().unwrap().push(crate::tr!("sync-notice", count = link.last_added, name = to.as_str()));
                    }
                    if scheduled && link.last_removed > 0 {
                        self.notices.lock().unwrap().push(crate::tr!("sync-notice-removed", count = link.last_removed, name = to.as_str()));
                    }
                }
                Err(e) => {
                    log::warn!("spotify sync: {e:#}");
                    link.problem = problem(&e);
                    link.failures = link.failures.saturating_add(1);
                    link.error = Some(e.to_string());
                    if !scheduled && link.problem.is_none() {
                        self.notices.lock().unwrap().push(e.to_string());
                    }
                }
            }
            let _ = self.put_link(link);
        }
        *self.checking.lock().unwrap() = None;
        self.sync_state.changed.notify_one();
        self.wake();
    }

    fn enabled(&self) -> bool {
        self.sync_state.active.load(Ordering::Acquire) && self.auto() != Auto::Off && self.auto_save() == (None, None)
    }

    fn guard(&self, api: &Api, access: &Access<'_>) -> Result<()> {
        // The Spotify service gives us a display name, not a stable account
        // identifier for Liked Songs. An old link can only be stopped.
        anyhow::ensure!(access.key != Source::Liked.key(), crate::tr!("phone-set-safe-liked"));
        anyhow::ensure!(api.epoch() == access.epoch && self.account_gen.load(Ordering::Acquire) == access.spotify,
            crate::tr!("transfer-error-account-changed"));
        anyhow::ensure!(!self.suspended(access.key) && (!access.scheduled || self.enabled()), crate::tr!("phone-set-safe-link"));
        Ok(())
    }

    fn next_check(&self, api: &Api, uptime: Duration) -> Option<(Duration, String)> {
        if !self.enabled() || self.checking().is_some() || self.running() {
            return None;
        }
        let scope = Self::scope(api)?;
        let (auto, wall) = (self.auto(), now());
        let links = self.links.lock().unwrap();
        let attempts = self.sync_state.attempts.lock().unwrap();
        let paused = self.sync_state.suspended.lock().unwrap();
        links.iter().filter(|l| l.account == scope && !paused.contains(&l.key))
            .filter_map(|l| l.delay(auto, wall, attempts.get(&l.key).map(|t| t.elapsed()), uptime).map(|d| (d, l)))
            .min_by_key(|(wait, _)| *wait)
            .map(|(wait, link)| (wait, link.key.clone()))
    }

    /// A dormant scheduler has no timer. A change to the account, visibility,
    /// settings, links or current job wakes it to choose the next deadline.
    pub fn ensure_schedule(self: &Arc<Self>, rt: &crate::backend::Backend, foreground: bool) {
        let active = foreground && !self.running() && !self.signing_in.load(Ordering::Relaxed);
        let epoch = rt.api().epoch();
        let changed = self.sync_state.epoch.swap(epoch, Ordering::AcqRel) != epoch;
        if self.sync_state.active.swap(active, Ordering::AcqRel) != active || changed {
            self.sync_state.changed.notify_one();
        }
        if !active || self.scheduled.swap(true, Ordering::Relaxed) {
            return;
        }
        let (this, api, started) = (self.clone(), rt.api(), Instant::now());
        // Dev hook: YTM_SYNC_AFTER=<secs> is the wait before the first check.
        let first: u64 = std::env::var("YTM_SYNC_AFTER").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
        rt.spawn(async move {
            let mut earliest = started + Duration::from_secs(first.min(24 * HOUR));
            loop {
                let changed = this.sync_state.changed.notified();
                let Some((delay, key)) = this.next_check(&api, started.elapsed()) else {
                    changed.await;
                    continue;
                };
                let wait = delay.max(earliest.saturating_duration_since(Instant::now()));
                if !wait.is_zero() {
                    tokio::select! {
                        _ = changed => {}
                        _ = tokio::time::sleep(wait) => {}
                    }
                    continue;
                }
                this.run_check(&api, &key, true).await;
                earliest = Instant::now() + Duration::from_secs(5);
            }
        });
    }

    async fn check(&self, api: &Api, access: &Access<'_>) -> Result<Link> {
        let mut link = self.link(access.key).context("no such synced playlist")?;
        self.guard(api, access)?;
        anyhow::ensure!(self.own_link(&link, api), crate::tr!("sync-error-other-account"));
        let Source::Playlist(id) = link.source() else { anyhow::bail!(crate::tr!("phone-set-safe-liked")) };
        let cookie = self.cookie();
        let client = spotify::Client::connect(cookie.as_deref(), &self.data_dir).await?;
        let playlist = client.playlist(&id, |_, _| {}).await?;
        self.guard(api, access)?;
        link.name = playlist.name;
        if playlist.art.is_some() {
            link.art = playlist.art;
        }
        // An empty answer for a playlist that had songs is more likely Spotify's mistake
        // than the user's doing, and would empty the playlist here.
        anyhow::ensure!(!(link.remove && playlist.tracks.is_empty() && !link.songs.is_empty()), crate::tr!("sync-error-empty"));
        let (songs, mut gone) = carry_over(std::mem::take(&mut link.songs), playlist.tracks);
        link.songs = songs;
        if hides_songs(playlist.unread, link.unread, gone.len()) {
            // Kept as they are, for a check that reads them all.
            link.songs.append(&mut gone);
        } else if let Some(n) = playlist.unread {
            link.unread = n;
        }
        let dry = std::env::var_os("YTM_TRANSFER_DRY").is_some();

        // ---- take out what's gone from Spotify, first: if this fails, the link isn't
        // saved, and the next check finds the same songs gone
        let mut removed = 0;
        let gone = to_remove(&link.songs, &gone);
        if link.remove && let LinkDest::Playlists { ids: parts, .. } = &link.dest {
            let mut drop: HashSet<_> = gone.iter().filter(|id| link.inserted.contains_key(*id)).cloned().collect();
            if dry {
                removed = drop.len();
            } else if !drop.is_empty() {
                for part in parts {
                    if !drop.iter().any(|id| link.inserted.get(id).is_some_and(|r| r.playlist == *part)) {
                        continue;
                    }
                    self.guard(api, access)?;
                    let there = match retry(|| ytm::playlist(api, part, true, Some(PLAYLIST_MAX))).await {
                        Ok(there) => there,
                        Err(e) if not_found(&e) => return Err(anyhow::Error::new(PlaylistGone)),
                        Err(e) => return Err(e.context(crate::tr!("sync-error-remove"))),
                    };
                    // Never pass an empty set id. That API removes every copy.
                    let entries: Vec<(String, String)> = there
                        .tracks
                        .iter()
                        .zip(&there.set_ids)
                        .filter_map(|(t, set)| {
                            let set = set.as_ref()?;
                            (owned(&link.inserted, part, &t.id, Some(set)) && drop.remove(&t.id)).then(|| (t.id.clone(), set.clone()))
                        })
                        .collect();
                    for batch in entries.chunks(200) {
                        retry(|| async {
                            self.guard(api, access)?;
                            ytm::remove_videos(api, part, batch).await
                        }).await.context(crate::tr!("sync-error-remove"))?;
                    }
                    removed += entries.len();
                }
            }
        }
        // Entries left behind with removals off never become ours again later.
        link.inserted.retain(|video, _| !gone.contains(video));

        // ---- match the new songs; the doubtful ones a second time, as a transfer does
        let todo: Vec<(usize, Track)> = link.songs.iter().enumerate().filter(|(_, s)| s.result == Search::Pending).map(|(i, s)| (i, s.track.clone())).collect();
        let found: Vec<(usize, Result<Search>)> = stream::iter(todo)
            .map(|(i, t)| async move {
                if let Err(e) = self.guard(api, access) {
                    return (i, Err(e));
                }
                let first = match search_song(api, &t).await {
                    Ok(Some((hit, true))) => return (i, Ok(Search::Found(hit))),
                    Ok(Some((hit, false))) => Search::Unsure(hit),
                    Ok(None) => Search::Missing,
                    Err(e) => return (i, Err(e)),
                };
                let songs: Vec<_> = candidates(api, &t).await.unwrap_or_default().into_iter().filter(|(_, video)| !video).map(|(h, _)| h).collect();
                (i, Ok(match best(&songs, &t) {
                    Some((hit, true)) => Search::Found(hit),
                    Some((hit, false)) if first == Search::Missing => Search::Unsure(hit),
                    _ => first,
                }))
            })
            .buffer_unordered(CONCURRENCY)
            .collect()
            .await;
        for (i, res) in found {
            match res {
                Ok(result) => link.songs[i].result = result,
                Err(e) if signed_out(&e) => return Err(e.context(crate::tr!("transfer-error-signed-out"))),
                // Stays pending: the next check searches it again.
                Err(e) => log::debug!("spotify sync search: {e:#}"),
            }
        }

        // ---- add the sure matches this link hasn't added yet
        let mut have: HashSet<String> = link.songs.iter().filter_map(|s| s.added.clone()).collect();
        let new: Vec<(usize, String)> = link
            .songs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.added.is_none())
            .filter_map(|(i, s)| match &s.result {
                Search::Found(t) => Some((i, t.id.clone())),
                _ => None,
            })
            .collect();
        // A second copy of a song that's there already counts as added, as in a transfer.
        let ids: Vec<String> = new.iter().map(|(_, id)| id.clone()).filter(|id| have.insert(id.clone())).collect();
        let note = |songs: &mut [LinkSong], batch: &[String]| {
            for (i, id) in new.iter().filter(|(_, id)| batch.contains(id)) {
                songs[*i].added = Some(id.clone());
            }
        };
        self.guard(api, access)?;
        let mut added = 0;
        if !ids.is_empty() && !dry {
            let mut dest = link.dest.clone();
            match &mut dest {
                LinkDest::Playlists { title, ids: parts } => {
                    let mut room = (PLAYLIST_MAX * parts.len()).saturating_sub(have.len() - ids.len());
                    for batch in ids.chunks(200) {
                        let (fits, over) = batch.split_at(room.min(batch.len()));
                        if let (false, Some(part)) = (fits.is_empty(), parts.last()) {
                            let answer = retry(|| async {
                                self.guard(api, access)?;
                                ytm::add_videos_response(api, part, fits, ytm::Duplicates::Skip).await
                            }).await.map_err(|e| if not_found(&e) { anyhow::Error::new(PlaylistGone) } else { e.context(crate::tr!("transfer-error-add")) })?;
                            let confirmed = receipts(part, fits, &answer);
                            added += confirmed.len();
                            link.inserted.extend(confirmed);
                            note(&mut link.songs, fits);
                        }
                        room -= fits.len();
                        if !over.is_empty() {
                            self.guard(api, access)?;
                            let part_title = if parts.is_empty() { title.clone() } else { format!("{title} ({})", parts.len() + 1) };
                            parts.push(ytm::create_playlist_with(api, access.epoch, &part_title, over).await.context(crate::tr!("transfer-error-create"))?);
                            added += over.len();
                            room = PLAYLIST_MAX - over.len();
                            note(&mut link.songs, over);
                            // Kept at once: were the check to fail further on, the next one
                            // would make this part a second time.
                            link.dest = LinkDest::Playlists { title: title.clone(), ids: parts.clone() };
                            self.put_link(link.clone())?;
                        }
                    }
                }
                LinkDest::Liked => {
                    let _turn = crate::backend::LIKES.lock().await;
                    let liked = retry(|| ytm::playlist(api, "LM", true, Some(20_000))).await.context(crate::tr!("transfer-error-read-liked"))?;
                    let liked: HashSet<String> = liked.tracks.into_iter().map(|t| t.id).collect();
                    // Oldest first, so Liked Music ends up in Spotify's order.
                    for id in ids.iter().rev().filter(|id| !liked.contains(*id)) {
                        retry(|| async {
                            self.guard(api, access)?;
                            ytm::set_like(api, id, true).await
                        }).await.context(crate::tr!("transfer-error-like"))?;
                        added += 1;
                        tokio::time::sleep(crate::backend::LIKE_GAP).await;
                    }
                }
            }
        }
        if !dry {
            for (i, id) in new {
                link.songs[i].added = Some(id);
            }
        }
        self.guard(api, access)?;
        link.last_added = if dry { ids.len() } else { added };
        link.last_removed = removed;
        link.last_checked = Some(now());
        Ok(link)
    }

    /// Go through a link's doubtful songs in the transfer's review; the ones picked are
    /// added to its playlist.
    pub fn review_link(self: &Arc<Self>, rt: &crate::backend::Backend, key: &str) {
        let Some(link) = self.link(key) else { return };
        if self.checking().is_some() || !self.own_link(&link, &rt.api()) || link.source() == Source::Liked || self.suspended(key) {
            return;
        }
        let dest = match &link.dest {
            LinkDest::Playlists { title, .. } => Dest::Playlist(title.clone()),
            LinkDest::Liked => Dest::Liked,
        };
        self.start_with(rt, link.source(), dest, false, false, true);
    }

    /// A review job's songs: the link's doubtful ones, and where each sits in the link.
    pub(super) fn review_songs(&self, key: &str) -> Result<(Link, Vec<usize>)> {
        let link = self.link(key).context("no such synced playlist")?;
        anyhow::ensure!(link.source() != Source::Liked && !self.suspended(key), crate::tr!("phone-set-safe-liked"));
        let at: Vec<usize> = link.songs.iter().enumerate().filter(|(_, s)| matches!(s.result, Search::Unsure(_)) && s.added.is_none()).map(|(i, _)| i).collect();
        anyhow::ensure!(!at.is_empty(), crate::tr!("sync-nothing-to-review"));
        Ok((link, at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track as YtTrack;

    fn track(name: &str, uri: Option<&str>) -> Track {
        Track { name: name.into(), artists: vec!["Artist".into()], local: false, art: None, duration: Some(200), uri: uri.map(str::to_owned) }
    }

    fn added(name: &str, uri: Option<&str>, id: &str) -> LinkSong {
        LinkSong { track: track(name, uri), result: Search::Found(YtTrack { id: id.into(), ..Default::default() }), added: Some(id.into()) }
    }

    #[test]
    fn carry_over_keeps_seen_songs_and_marks_new_ones() {
        let old = vec![added("One", Some("spotify:track:1"), "a"), added("Two", Some("spotify:track:2"), "b"), added("Gone", Some("spotify:track:9"), "z")];
        let read = vec![track("New", Some("spotify:track:3")), track("Two (Remastered)", Some("spotify:track:2")), track("One", Some("spotify:track:1"))];
        let (songs, gone) = carry_over(old, read);
        assert_eq!(songs.len(), 3, "the song gone from Spotify is left out");
        assert_eq!(gone.iter().map(|s| s.track.name.as_str()).collect::<Vec<_>>(), ["Gone"]);
        assert_eq!(to_remove(&songs, &gone), HashSet::from(["z".to_owned()]));
        assert!(songs[0].result == Search::Pending && songs[0].added.is_none());
        assert_eq!(songs[1].added.as_deref(), Some("b"));
        assert_eq!(songs[1].track.name, "Two (Remastered)", "the fresh read replaces the saved song");
        assert_eq!(songs[2].added.as_deref(), Some("a"));
    }

    #[test]
    fn a_pick_in_a_review_outlives_the_app_closing() {
        let dir = std::env::temp_dir().join(format!("umbra-review-{}", uuid::Uuid::new_v4()));
        let open = || Transfer::new(&dir, Arc::new(|| {}));
        let song = |id: &str| YtTrack { id: id.into(), ..Default::default() };
        let of = open();
        of.put_link(Link { songs: vec![LinkSong { track: track("One", None), result: Search::Unsure(song("guess")), added: None }], ..link() }).unwrap();
        of.keep_picks("k", vec![(0, song("mine")), (7, song("nowhere"))]).unwrap();
        let read = open().load_links();
        assert!(matches!(&read[0].songs[0].result, Search::Unsure(t) if t.id == "mine"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_song_that_could_not_be_read_is_not_taken_for_gone() {
        assert!(!hides_songs(Some(0), 0, 2) && !hides_songs(Some(1), 1, 2), "read as well as ever: they're gone");
        assert!(hides_songs(Some(1), 0, 1) && hides_songs(None, 5, 1));
        assert!(!hides_songs(None, 0, 0));
    }

    #[test]
    fn carry_over_counts_copies_and_matches_songs_saved_without_an_id() {
        // Saved before IDs were kept: matched by title, artist and length, then given its ID.
        let old = vec![added("Old", None, "a"), added("Twice", Some("spotify:track:2"), "b")];
        let read = vec![track("Old", Some("spotify:track:1")), track("Twice", Some("spotify:track:2")), track("Twice", Some("spotify:track:2"))];
        let (songs, gone) = carry_over(old, read);
        assert!(gone.is_empty());
        assert_eq!(songs[0].added.as_deref(), Some("a"));
        assert_eq!(songs[0].track.uri.as_deref(), Some("spotify:track:1"));
        assert_eq!(songs[1].added.as_deref(), Some("b"));
        assert!(songs[2].result == Search::Pending, "a second copy added on Spotify is new");
    }

    #[test]
    fn only_songs_the_link_added_and_nothing_still_wanted_are_removed() {
        // Two Spotify songs went to the same YouTube Music song "a"; one of them is gone.
        let old = vec![added("Single", Some("spotify:track:1"), "a"), added("Album cut", Some("spotify:track:2"), "a"), added("Gone", Some("spotify:track:3"), "g")];
        let mut never = added("Never added", Some("spotify:track:4"), "n");
        never.added = None;
        let old = old.into_iter().chain([never]).collect();
        let (songs, gone) = carry_over(old, vec![track("Single", Some("spotify:track:1"))]);
        assert_eq!(gone.len(), 3);
        assert_eq!(to_remove(&songs, &gone), HashSet::from(["g".to_owned()]), "\"a\" is still wanted, and \"n\" was never added");
    }

    fn link() -> Link {
        Link { version: LINK_VERSION, key: "k".into(), name: "n".into(), art: None, dest: LinkDest::Liked, account: Default::default(), songs: Vec::new(), inserted: Default::default(), unread: 0, last_checked: None, last_added: 0, error: None, problem: None, remove: false, last_removed: 0, failures: 0, last_tried: None }
    }

    #[test]
    fn a_check_is_due_by_the_setting_and_backs_off_after_failures() {
        let now = 1_000_000;
        let mut l = link();
        l.last_checked = Some(now - 10);
        let d = Duration::from_secs;
        assert_eq!(l.delay(Auto::Off, now, None, d(0)), None);
        assert_eq!(l.delay(Auto::Start, now, None, d(0)), Some(d(0)));
        assert_eq!(l.delay(Auto::Hours, now, None, d(0)), Some(d(6 * HOUR - 10)));
        for (failures, hours) in [(1, 1), (2, 6), (7, 24)] {
            l.failures = failures;
            assert_eq!(l.delay(Auto::Start, now, Some(d(hours * HOUR - 1)), d(0)), Some(d(1)));
            assert_eq!(l.delay(Auto::Hours, now, Some(d(hours * HOUR)), d(0)), Some(d(0)));
            assert_eq!(l.delay(Auto::Off, now, Some(d(99 * HOUR)), d(0)), None);
        }
    }

    #[test]
    fn clock_reversal_gets_one_catch_up_and_start_is_once_per_link() {
        let d = Duration::from_secs;
        let mut l = link();
        l.last_tried = Some(8 * 24 * HOUR);
        let wall = 24 * HOUR;
        assert_eq!(l.delay(Auto::Hours, wall, None, d(10)), Some(d(0)));
        assert_eq!(l.delay(Auto::Hours, wall, Some(d(5)), d(15)), Some(d(6 * HOUR - 5)));
        assert_eq!(l.delay(Auto::Hours, wall, Some(d(6 * HOUR)), d(6 * HOUR)), Some(d(0)));
        for key in ["road", "work"] {
            l.key = key.into();
            assert_eq!(l.delay(Auto::Start, wall, None, d(10)), Some(d(0)));
            assert_eq!(l.delay(Auto::Start, wall, Some(d(300)), d(310)), None);
        }
        l.failures = 1;
        assert_eq!(l.delay(Auto::Hours, wall, None, d(10)), Some(d(HOUR - 10)));
    }

    #[test]
    fn unidentifiable_likes_are_never_scheduled() {
        let mut l = link();
        l.key = "liked".into();
        l.dest = LinkDest::Playlists { title: "Work".into(), ids: vec!["list".into()] };
        l.remove = true;
        for auto in Auto::ALL {
            assert_eq!(l.delay(auto, u64::MAX, None, Duration::ZERO), None);
        }
    }

    #[test]
    fn only_a_confirmed_insertion_can_be_removed() {
        let requested = vec!["new".into(), "already".into(), "missing".into()];
        let answer = serde_json::json!({"status":"STATUS_SUCCEEDED","playlistEditResults":[
            {"playlistEditVideoAddedResultData":{"videoId":"new","setVideoId":"mine"}},
            {"playlistEditVideoAddedResultData":{"videoId":"missing","setVideoId":""}},
            {"playlistEditVideoAddedResultData":{"videoId":"other","setVideoId":"theirs"}}
        ]});
        let proof = receipts("PL", &requested, &answer);
        assert_eq!(proof.len(), 1);
        assert!(!owned(&proof, "PL", "already", Some("existing")));
        assert!(!owned(&proof, "PL", "new", None));
        assert!(!owned(&proof, "other", "new", Some("mine")));
        let removed: Vec<_> = ["before", "mine", "after"].into_iter().filter(|set| owned(&proof, "PL", "new", Some(set))).collect();
        assert_eq!(removed, ["mine"]);
        let mut legacy = serde_json::to_value(link()).unwrap();
        legacy.as_object_mut().unwrap().remove("inserted");
        assert!(serde_json::from_value::<Link>(legacy).unwrap().inserted.is_empty());
    }

    #[test]
    fn schedule_is_independent_of_links_and_an_interrupted_save_cannot_truncate_it() {
        let dir = std::env::temp_dir().join(format!("umbra-schedule-{}-{}", std::process::id(), now()));
        std::fs::create_dir(&dir).unwrap();
        let sync = dir.join("sync");
        assert_eq!(read_auto(&sync), Auto::Off);
        replace(&sync, b"sta").unwrap();
        assert_eq!(read_auto(&sync), Auto::Off);
        for choice in Auto::ALL {
            replace(&sync, choice.key().as_bytes()).unwrap();
            assert_eq!(read_auto(&sync), choice);
            assert!(!dir.join("links").exists());
        }
        std::fs::create_dir(sync.with_extension("tmp")).unwrap();
        assert!(replace(&sync, b"off").is_err());
        assert_eq!(read_auto(&sync), Auto::Hours);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_playlist_gone_on_either_side_waits_for_the_user() {
        let mut l = link();
        for p in [Problem::Unreadable, Problem::PlaylistGone] {
            l.problem = Some(p);
            assert_eq!(l.delay(Auto::Hours, u64::MAX / 2, None, Duration::ZERO), None);
        }
        l.problem = Some(Problem::SpotifySignIn);
        assert_eq!(l.delay(Auto::Hours, u64::MAX / 2, None, Duration::ZERO), Some(Duration::ZERO));
        assert_eq!(problem(&anyhow::Error::new(spotify::SignedOut).context("reading")), Some(Problem::SpotifySignIn));
        assert_eq!(problem(&anyhow::Error::new(spotify::NotFound)), Some(Problem::Unreadable));
        assert_eq!(problem(&anyhow::anyhow!("no connection")), None);
    }

    #[test]
    fn an_error_shows_on_the_row_after_three_failures() {
        let mut l = link();
        l.error = Some("no connection".into());
        l.failures = 2;
        assert!(l.row().error.is_none());
        l.failures = 3;
        assert_eq!(l.row().error.as_deref(), Some("no connection"));
    }

    #[test]
    fn to_review_counts_only_doubtful_songs_not_added() {
        let mut link = link();
        link.songs.push(added("One", None, "a"));
        link.songs.push(LinkSong { track: track("Two", None), result: Search::Unsure(YtTrack::default()), added: None });
        link.songs.push(LinkSong { track: track("Three", None), result: Search::Missing, added: None });
        assert_eq!(link.to_review(), 1);
    }
}
