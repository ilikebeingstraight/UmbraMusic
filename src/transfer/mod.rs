//! Copy a Spotify playlist, or Liked Songs, into YouTube Music (spot2ytm, built in).
//!
//! A transfer runs on the network runtime while the app keeps playing: read the
//! Spotify playlist, search YouTube Music for every song a few at a time, search the
//! doubtful ones again, let the user review what's still doubtful, then create a
//! private playlist or like the songs. The UI reads the shared [`Job`] each frame.
//! Progress is saved as it goes, so quitting or losing the connection never repeats work.

pub mod listen;
pub mod spotify;
pub mod sync;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures_util::{StreamExt, stream};

use crate::model::Track as YtTrack;
use crate::ytm;
use crate::ytmapi::Api;
use spotify::{Source, Track};

/// Doubtful songs looked up at once for review (two signed-in searches each). More gets
/// the account rate limited on long lists.
const CONCURRENCY: usize = 8;
/// Songs matched at once. Their searches are signed out (see `search_song`), so they
/// don't count against the account; YouTube refuses some in short bursts, and more at
/// once keeps the rest going meanwhile (16 matched about a third faster than 8).
const SEARCHES: usize = 16;
/// The most songs a YouTube Music playlist holds; longer lists are split into parts.
const PLAYLIST_MAX: usize = 5000;
/// How often progress is written while searching or liking.
const SAVE_EVERY: Duration = Duration::from_secs(5);
/// The old name also holds browser sign-ins, so existing sessions still work.
const VAULT: &str = "spotify sp_dc";
/// Independent of the secret. An OAuth refresh retains it, a new sign-in rotates it.
const LOGIN: &str = "spotify transfer identity";
/// Serializes a rotating refresh token with replacing or removing the session.
static SESSION: Mutex<()> = Mutex::new(());

/// How a song came out of the search.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Search {
    Pending,
    Found(YtTrack),
    /// A result whose title or artist doesn't match; offered for review.
    Unsure(YtTrack),
    Missing,
    /// Left out during the review.
    Skipped,
}

impl Search {
    pub fn track(&self) -> Option<&YtTrack> {
        match self {
            Search::Found(t) | Search::Unsure(t) => Some(t),
            _ => None,
        }
    }
}

/// Where the songs go.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Dest {
    /// A new private playlist with this name.
    Playlist(String),
    /// The account's Liked Music.
    Liked,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Phase {
    Reading,
    Searching,
    /// Searching the doubtful songs again, with videos.
    Checking,
    /// Waiting for the user to go through `doubts`.
    Review,
    Saving,
    Done,
    Failed(String),
}

impl Phase {
    pub fn running(&self) -> bool {
        !matches!(self, Phase::Done | Phase::Failed(_))
    }
}

/// A song the user picks for: the alternatives found for it and what they chose.
pub struct Doubt {
    pub index: usize,
    pub candidates: Vec<YtTrack>,
    /// Which candidates are videos rather than songs.
    pub videos: Vec<bool>,
    pub decision: Option<Decision>,
    /// A matched song opened for a change: its alternatives are still being searched.
    pub loading: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Decision {
    Keep,
    Pick(usize),
    Skip,
}

#[derive(Clone)]
pub struct Summary {
    pub added: usize,
    /// Songs that matched the same YouTube Music song as an earlier one.
    pub duplicates: usize,
    /// Liked Music only: songs that were liked already.
    pub already: usize,
    pub playlists: Vec<String>,
    pub elapsed: Duration,
}

pub struct Job {
    /// Adding to Liked Music waits for likes or unlikes the app is still sending.
    pub waiting: bool,
    pub source: Source,
    pub name: String,
    pub dest: Dest,
    pub phase: Phase,
    /// Spotify songs read, of the total.
    pub read: (usize, usize),
    pub read_secs: Option<f32>,
    pub tracks: Vec<Track>,
    pub results: Vec<Search>,
    /// Removed songs and podcast episodes in the Spotify playlist.
    pub not_songs: usize,
    /// When the current search pass started, and how many songs it had left then.
    search_started: Option<(Instant, usize)>,
    pub doubts: Vec<Doubt>,
    /// Liking or adding: done, of the total.
    pub saving: (usize, usize),
    /// Liking again the songs YouTube Music dropped: done, of how many.
    pub redo: Option<(usize, usize)>,
    pub summary: Option<Summary>,
    pub paused: bool,
    started: Instant,
    /// Playlists already created, so a resumed transfer doesn't make them twice.
    created: Vec<String>,
    /// Songs added to those playlists so far (a batch at a time).
    added: usize,
    /// Songs this transfer has liked so far.
    liked: usize,
    /// The review is done; a resumed transfer goes straight to adding.
    reviewed: bool,
    /// The Spotify playlist's cover.
    art: Option<String>,
    /// Keep the playlist in sync once it's made (see [`sync`]).
    pub sync: bool,
    /// A review of a synced playlist's doubtful songs, not a transfer: the songs are
    /// these places in its link, and go into the playlist it has.
    pub review: bool,
    link_songs: Vec<usize>,
    owner: Owner,
    file: String,
    remaining: Vec<(String, Dest)>,
    confirmed: Vec<usize>,
    pending_create: bool,
    pub storage_full: bool,
    pub revision: u64,
}

impl Job {
    pub fn searched(&self) -> usize {
        self.results.iter().filter(|r| **r != Search::Pending).count()
    }

    pub fn count(&self, f: impl Fn(&Search) -> bool) -> usize {
        self.results.iter().filter(|r| f(r)).count()
    }

    /// Seconds left in the search, from the pace so far.
    pub fn eta(&self) -> Option<u64> {
        self.eta_for(self.searched())
    }

    pub fn view_key(&self) -> (Instant, u64, usize) {
        (self.started, self.revision, self.results.len())
    }

    pub fn eta_for(&self, searched: usize) -> Option<u64> {
        let (at, left_then) = self.search_started?;
        let left = self.results.len().saturating_sub(searched);
        let done = left_then.saturating_sub(left);
        let secs = at.elapsed().as_secs_f64();
        (done >= 8 && secs > 1.0).then(|| (left as f64 * secs / done as f64).ceil() as u64)
    }

    /// The doubt shown now: the first without a decision.
    pub fn current_doubt(&self) -> Option<usize> {
        self.doubts.iter().position(|d| d.decision.is_none())
    }
}

/// Whether a Spotify playlist is someone's liked songs under another name, which the
/// transfer offers to add to Liked Music instead of a playlist.
pub fn is_likes(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    matches!(n.as_str(), "liked songs" | "likes")
}

/// The Spotify side: the signed-in account and its library.
#[derive(Clone)]
pub enum Account {
    /// Signed in, not read yet (read when the transfer page or Settings first shows it).
    Unknown,
    SignedOut,
    Loading,
    SignedIn { name: String, library: Vec<spotify::Entry> },
    Failed(String),
}

/// The signed-in account's playlists, as the sidebar and the library list them.
pub enum Lists {
    /// Nobody is signed in to Spotify.
    None,
    Loading,
    Ready(Arc<Vec<crate::model::Card>>),
    /// What went wrong, in words to show.
    Failed(String),
}

/// Spotify's home feed, as Home shows it.
pub enum Feed {
    SignedOut,
    Loading,
    Ready(Arc<Vec<crate::model::Shelf>>),
    /// What went wrong, in words to show.
    Failed(String),
}

#[derive(Default)]
struct FeedState {
    shelves: Option<Arc<Vec<crate::model::Shelf>>>,
    error: Option<String>,
    loading: bool,
    /// When it was last asked for.
    at: Option<Instant>,
}

/// A feed older than this is read again when Home shows it: it changes through the day.
const FEED_LIFE: Duration = Duration::from_secs(30 * 60);

/// A transfer that stopped part way, from an earlier run.
#[derive(Clone)]
pub struct Resumable {
    pub source: Source,
    pub name: String,
    pub dest: Dest,
    pub searched: usize,
    pub total: usize,
    pub remaining: Vec<(String, Dest)>,
    pub sync: bool,
    pub uncertain: bool,
    owner: Owner,
    file: String,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct Owner {
    youtube: (String, String),
    spotify: Option<String>,
}

impl Resumable {
    #[cfg(test)]
    pub(crate) fn sample() -> Self {
        Self {
            source: Source::Liked, name: "Songs".into(), dest: Dest::Liked, searched: 12, total: 40,
            remaining: vec![], sync: false, uncertain: false, file: "test".into(),
            owner: Owner { youtube: ("account".into(), "channel".into()), spotify: Some("session".into()) },
        }
    }

    pub fn contains(&self, source: &Source) -> bool {
        &self.source == source || self.remaining.iter().any(|(key, _)| key == source.key())
    }

    pub fn queue(&self) -> std::collections::VecDeque<(Source, Dest)> {
        self.remaining.iter().map(|(key, dest)| (Source::parse_key(key), dest.clone())).collect()
    }
}

/// A pasted playlist link and what it turned out to be (`None` while it's looked up).
pub type Lookup = (String, Option<Result<spotify::Entry, String>>);

pub struct Transfer {
    pub job: Mutex<Option<Job>>,
    sync_state: sync::State,
    pub account: Mutex<Account>,
    /// Its playlists as cards, made once: they're drawn every frame.
    cards: Mutex<Arc<Vec<crate::model::Card>>>,
    feed: Mutex<FeedState>,
    saved: Mutex<Vec<Resumable>>,
    files: Mutex<()>,
    login: Mutex<Option<String>>,
    pub lookup: Mutex<Option<Lookup>>,
    /// Playlists kept in sync with Spotify, and each as its row shows it.
    links: Mutex<Vec<sync::Link>>,
    rows: Mutex<Vec<sync::Row>>,
    /// When they're checked without being asked ([`sync::Auto`]), and whether that's started.
    auto: std::sync::atomic::AtomicU8,
    scheduled: AtomicBool,
    /// What checks have to tell the user, for the next frame to show.
    notices: Mutex<Vec<String>>,
    /// The one being checked now (its Spotify key).
    checking: Mutex<Option<String>>,
    /// Signing in, either in the browser or in the app.
    pub signing_in: AtomicBool,
    /// The sign-in with the listener's own browser, when one is under way.
    turn: crate::oauth::Turn,
    pub in_browser: AtomicBool,
    /// Bumped on every sign-in or sign-out, so a slow account read can't undo a newer one.
    account_gen: std::sync::atomic::AtomicU64,
    cancel: AtomicBool,
    /// The YouTube Music sign-in and channel the running job goes to (`Api::epoch`).
    pinned: Mutex<Option<(Arc<Api>, u64)>>,
    review_done: tokio::sync::Notify,
    /// A paused transfer goes on, or is stopped.
    resumed: tokio::sync::Notify,
    data_dir: PathBuf,
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// The progress file: everything needed to pick a transfer up again.
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    version: u32,
    key: String,
    name: String,
    dest: Dest,
    tracks: Vec<Track>,
    results: Vec<Search>,
    not_songs: usize,
    created: Vec<String>,
    #[serde(default)]
    added: usize,
    #[serde(default)]
    liked: usize,
    #[serde(default)]
    reviewed: bool,
    #[serde(default)]
    sync: bool,
    owner: Owner,
    remaining: Vec<(String, Dest)>,
    confirmed: Vec<usize>,
    pending_create: bool,
}

const SAVED_VERSION: u32 = 2;

impl Saved {
    fn write_to(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("json.tmp");
        let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        serde_json::to_writer(&mut out, self)?;
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(tmp, path)?;
        #[cfg(unix)]
        std::fs::File::open(path.parent().context("missing checkpoint directory")?)?.sync_all()?;
        Ok(())
    }

    fn next(owner: Owner, sync: bool, queue: &[(String, Dest)]) -> Option<Self> {
        let ((key, dest), rest) = queue.split_first()?;
        Some(Self {
            version: SAVED_VERSION, key: key.clone(), dest: dest.clone(), name: destination(dest),
            owner, sync: sync && key != "liked", remaining: rest.to_vec(),
            tracks: vec![], results: vec![], confirmed: vec![], created: vec![],
            not_songs: 0, added: 0, liked: 0, reviewed: false, pending_create: false,
        })
    }

    fn summary(&self, file: &str) -> Resumable {
        Resumable {
            file: file.into(),
            owner: self.owner.clone(),
            source: Source::parse_key(&self.key),
            name: self.name.clone(),
            dest: self.dest.clone(),
            searched: self.results.iter().filter(|r| **r != Search::Pending).count(),
            total: self.tracks.len(),
            remaining: self.remaining.clone(),
            sync: self.sync,
            uncertain: self.pending_create,
        }
    }

    fn valid(&self) -> bool {
        let source = |key: &str| key == "liked" || matches!(Source::parse(key), Ok(Source::Playlist(id)) if id == key);
        self.version == SAVED_VERSION && self.results.len() == self.tracks.len() && source(&self.key)
            && self.remaining.iter().all(|(key, _)| source(key))
            && self.confirmed.iter().all(|&i| i < self.tracks.len())
            && (self.owner.spotify.is_some() || self.key != "liked" && self.remaining.iter().all(|(key, _)| key != "liked"))
    }
}

/// A Keep decision on a missing or unsure result also counts as reviewed.
fn apply_decisions(results: &mut [Search], confirmed: &mut Vec<usize>, doubts: &[Doubt]) {
    for d in doubts {
        let Some(decision) = d.decision else { continue };
        let Some(result) = results.get_mut(d.index) else { continue };
        match decision {
            Decision::Pick(k) => {
                let Some(t) = d.candidates.get(k) else { continue };
                *result = Search::Found(t.clone());
            }
            Decision::Skip => *result = Search::Skipped,
            Decision::Keep => {}
        }
        confirmed.push(d.index);
    }
    confirmed.sort_unstable();
    confirmed.dedup();
}

impl Transfer {
    pub fn new(data_dir: &Path, wake: Arc<dyn Fn() + Send + Sync>) -> Arc<Self> {
        listen::init(data_dir);
        let this = Arc::new(Self {
            job: Mutex::new(None),
            sync_state: sync::State::default(),
            account: Mutex::new(if crate::vault::get(VAULT, data_dir).is_some() { Account::Unknown } else { Account::SignedOut }),
            cards: Default::default(),
            feed: Default::default(),
            lookup: Mutex::new(None),
            saved: Default::default(),
            files: Default::default(),
            login: Mutex::new(Self::existing_login(data_dir)),
            links: Mutex::new(Vec::new()),
            rows: Mutex::new(Vec::new()),
            auto: Default::default(),
            scheduled: AtomicBool::new(false),
            notices: Mutex::new(Vec::new()),
            checking: Mutex::new(None),
            signing_in: AtomicBool::new(false),
            turn: Default::default(),
            in_browser: AtomicBool::new(false),
            account_gen: Default::default(),
            cancel: AtomicBool::new(false),
            pinned: Mutex::new(None),
            review_done: tokio::sync::Notify::new(),
            resumed: tokio::sync::Notify::new(),
            data_dir: data_dir.to_owned(),
            wake,
        });
        *this.saved.lock().unwrap() = this.scan();
        let links = this.load_links();
        *this.links.lock().unwrap() = links;
        this
    }

    fn dir(&self) -> PathBuf {
        self.data_dir.join("transfers")
    }

    fn existing_login(dir: &Path) -> Option<String> {
        let _one = SESSION.lock().unwrap();
        crate::vault::get(VAULT, dir)?;
        if let Some(key) = crate::vault::get(LOGIN, dir).and_then(|b| String::from_utf8(b).ok())
            && uuid::Uuid::parse_str(&key).is_ok()
        {
            return Some(key);
        }
        let key = uuid::Uuid::new_v4().to_string();
        crate::vault::set(LOGIN, dir, key.as_bytes()).ok()?;
        Some(key)
    }

    pub fn spotify_scope(&self) -> Option<String> {
        self.login.lock().unwrap().clone()
    }

    fn owner(&self, api: &Api) -> Option<Owner> {
        let account = api.account()?;
        let youtube = (account.cache_id().to_owned(), account.channel().unwrap_or_default().to_owned());
        Some(Owner { youtube, spotify: self.spotify_scope() })
    }

    pub fn recoveries(&self, rt: &crate::backend::Backend) -> Vec<Resumable> {
        let Some(owner) = self.owner(&rt.api()) else { return Vec::new() };
        self.saved.lock().unwrap().iter().filter(|r| r.owner == owner).cloned().collect()
    }

    pub fn owns(&self, rt: &crate::backend::Backend, row: &Resumable) -> bool {
        self.owner(&rt.api()).as_ref() == Some(&row.owner)
            && self.saved.lock().unwrap().iter().any(|r| r.file == row.file && r.owner == row.owner && r.source == row.source && r.dest == row.dest)
    }

    pub fn leave_account(&self) {
        self.review_done.notify_one();
        self.dismiss();
    }

    pub fn job_visible(&self, rt: &crate::backend::Backend) -> bool {
        let guard = self.job.lock().unwrap();
        let Some(j) = guard.as_ref() else { return true };
        let owner = j.owner.clone();
        drop(guard);
        self.owner(&rt.api()).as_ref() == Some(&owner)
    }

    fn scan(&self) -> Vec<Resumable> {
        let Ok(entries) = std::fs::read_dir(self.dir()) else { return Vec::new() };
        // Old, unscoped files remain untouched. Only our UUID files can be resumed.
        let mut files: Vec<_> = entries.flatten().filter_map(|entry| {
            let path = entry.path();
            let id = path.file_stem()?.to_str()?.to_owned();
            if path.extension()? != "json" || uuid::Uuid::parse_str(&id).is_err() || !entry.file_type().ok()?.is_file() {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, id))
        }).collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        files.into_iter().filter_map(|(_, id)| self.read(&id).ok().map(|s| s.summary(&id))).collect()
    }

    fn wake(&self) {
        (self.wake)()
    }

    pub fn running(&self) -> bool {
        self.job.lock().unwrap().as_ref().is_some_and(|j| j.phase.running())
    }

    /// Sign the Spotify side in or out; `None` signs out.
    pub fn set_cookie(self: &Arc<Self>, session: Option<String>, rt: &crate::backend::Backend) {
        if session.is_none() {
            self.call_off_sign_in();
        }
        self.review_done.notify_one();
        listen::forget();
        *self.feed.lock().unwrap() = FeedState::default();
        match session {
            Some(c) => {
                let saved = {
                    let _one = SESSION.lock().unwrap();
                    let key = uuid::Uuid::new_v4().to_string();
                    *self.login.lock().unwrap() = None;
                    crate::vault::set(LOGIN, &self.data_dir, key.as_bytes())
                        .and_then(|_| crate::vault::set(VAULT, &self.data_dir, c.as_bytes()))
                        .map(|_| *self.login.lock().unwrap() = Some(key))
                };
                if let Err(e) = saved {
                    *self.account.lock().unwrap() = Account::Failed(crate::tr!("transfer-error-save-sign-in", error = e.to_string()));
                    return;
                }
                self.spotify_signed_in();
                self.load_account(rt);
            }
            None => {
                self.account_gen.fetch_add(1, Ordering::Relaxed);
                {
                    let _one = SESSION.lock().unwrap();
                    *self.login.lock().unwrap() = None;
                    crate::vault::delete(LOGIN, &self.data_dir);
                    crate::vault::delete(VAULT, &self.data_dir);
                }
                crate::login::forget(&self.spotify_profile());
                *self.account.lock().unwrap() = Account::SignedOut;
            }
        }
    }

    /// Nothing pending goes on disk. A process started afresh can sign in straight away.
    pub fn sign_in_with_browser(self: &Arc<Self>, rt: &crate::backend::Backend) {
        if self.signing_in.swap(true, Ordering::AcqRel) {
            return;
        }
        let turn = self.turn.next();
        self.in_browser.store(true, Ordering::Release);
        let (this, backend) = (self.clone(), rt.clone());
        rt.spawn(async move {
            #[cfg(target_os = "android")]
            let (browser, launch) = crate::platform::android::Browser::new(turn);
            #[cfg(target_os = "android")]
            let open = |page: &str| browser.open(page);
            #[cfg(not(target_os = "android"))]
            let open = |page: &str| Ok(crate::open::browser(page)?);
            #[cfg(not(target_os = "android"))]
            let launch = std::future::pending::<anyhow::Error>();
            let res = tokio::select! {
                biased;
                _ = this.turn.cancelled(turn) => return,
                error = launch => Err(error),
                res = spotify::sign_in(open, || this.turn.is(turn)) => res,
            };
            this.turn.finish(turn, || {
                match res {
                    Ok(Some(session)) => this.set_cookie(Some(session), &backend),
                    Ok(None) => {}
                    Err(e) => backend.report_error(crate::tr!("login-spotify-failed", error = format!("{e:#}"))),
                }
                this.in_browser.store(false, Ordering::Release);
                this.signing_in.store(false, Ordering::Release);
                this.wake();
            });
        });
    }

    pub fn call_off_sign_in(&self) {
        if self.in_browser.load(Ordering::Acquire) {
            self.turn.next();
            self.in_browser.store(false, Ordering::Release);
            self.signing_in.store(false, Ordering::Release);
            self.wake();
        }
    }

    /// Where the Spotify sign-in window keeps its browser profile.
    pub fn spotify_profile(&self) -> PathBuf {
        self.data_dir.join("webview-spotify")
    }

    fn cookie(&self) -> Option<String> {
        crate::vault::get(VAULT, &self.data_dir).and_then(|b| String::from_utf8(b).ok())
    }

    /// Read the signed-in Spotify account and its playlists.
    pub fn load_account(self: &Arc<Self>, rt: &crate::backend::Backend) {
        let Some(cookie) = self.cookie() else {
            *self.account.lock().unwrap() = Account::SignedOut;
            return;
        };
        *self.account.lock().unwrap() = Account::Loading;
        let generation = self.account_gen.fetch_add(1, Ordering::Relaxed) + 1;
        let this = self.clone();
        rt.spawn(async move {
            let res = async {
                let client = spotify::Client::connect(Some(&cookie), &this.data_dir).await?;
                client.account().await
            }
            .await;
            let mut account = this.account.lock().unwrap();
            if this.account_gen.load(Ordering::Relaxed) != generation {
                return; // signed out or in again meanwhile
            }
            *account = match res {
                Ok(a) => {
                    *this.cards.lock().unwrap() = Arc::new(listen::cards(&a.library));
                    Account::SignedIn { name: a.name, library: a.library }
                }
                Err(e) if e.is::<spotify::SignedOut>() => {
                    let _one = SESSION.lock().unwrap();
                    if this.cookie().as_deref() == Some(cookie.as_str()) {
                        *this.login.lock().unwrap() = None;
                        crate::vault::delete(LOGIN, &this.data_dir);
                        crate::vault::delete(VAULT, &this.data_dir);
                    }
                    Account::Failed(e.to_string())
                }
                Err(e) => {
                    log::warn!("spotify account: {e:#}");
                    Account::Failed(crate::tr!("transfer-error-read-library", error = e.to_string()))
                }
            };
            drop(account);
            this.wake();
        });
    }

    /// Read the account the first time something shows it.
    pub fn ensure_account(self: &Arc<Self>, rt: &crate::backend::Backend) {
        if matches!(*self.account.lock().unwrap(), Account::Unknown) {
            self.load_account(rt);
        }
    }

    /// Spotify's home feed. Asked for the first time it's shown, when it's old, and `again`
    /// when the listener refreshes it; the last one stays until the new one is here.
    pub fn feed(self: &Arc<Self>, rt: &crate::backend::Backend, again: bool) -> Feed {
        if matches!(*self.account.lock().unwrap(), Account::SignedOut) {
            return Feed::SignedOut;
        }
        let mut f = self.feed.lock().unwrap();
        let due = again || f.at.is_none_or(|at| at.elapsed() > FEED_LIFE);
        if due && !f.loading {
            (f.loading, f.at, f.error) = (true, Some(Instant::now()), None);
            let (this, api) = (self.clone(), rt.api());
            let generation = self.account_gen.load(Ordering::Relaxed);
            rt.spawn(async move {
                let got = listen::feed(&api).await;
                // Signed out, or in as someone else, meanwhile: that one asks for its own.
                if this.account_gen.load(Ordering::Relaxed) == generation {
                    let mut f = this.feed.lock().unwrap();
                    f.loading = false;
                    match got {
                        Ok(shelves) => f.shelves = Some(Arc::new(shelves)),
                        Err(e) => {
                            log::warn!("spotify home: {e:#}");
                            f.error = Some(if e.is::<spotify::SignedOut>() { e.to_string() } else { crate::tr!("nav-spotify-feed-failed").to_owned() });
                        }
                    }
                }
                this.wake();
            });
        }
        match (&f.shelves, &f.error) {
            (Some(shelves), _) => Feed::Ready(shelves.clone()),
            (None, Some(e)) if !f.loading => Feed::Failed(e.clone()),
            _ => Feed::Loading,
        }
    }

    /// The signed-in account's playlists.
    pub fn lists(&self) -> Lists {
        match &*self.account.lock().unwrap() {
            Account::SignedOut => Lists::None,
            Account::Unknown | Account::Loading => Lists::Loading,
            Account::SignedIn { .. } => Lists::Ready(self.cards.lock().unwrap().clone()),
            Account::Failed(e) => Lists::Failed(e.clone()),
        }
    }

    /// Dev hook: signed in to Spotify with these public playlists (`name=id,…`), for a look
    /// at them without an account. Returns them as cards.
    pub fn pretend(&self, lists: &str) -> Vec<crate::model::Card> {
        let entry = |source, name: &str, owner: &str, count| spotify::Entry { source, name: name.to_owned(), owner: owner.to_owned(), count, art: None };
        let mut library = vec![entry(Source::Liked, crate::tr!("transfer-liked-songs"), "", Some(214))];
        library.extend(lists.split(',').filter_map(|l| l.split_once('=')).map(|(name, id)| entry(Source::Playlist(id.to_owned()), name, "Spotify", Some(50))));
        let cards = listen::cards(&library);
        *self.cards.lock().unwrap() = Arc::new(cards.clone());
        *self.account.lock().unwrap() = Account::SignedIn { name: "Test".into(), library };
        cards
    }

    /// Reads the account again after it failed. False when its sign-in is gone.
    pub fn retry(self: &Arc<Self>, rt: &crate::backend::Backend) -> bool {
        let there = self.cookie().is_some();
        if there {
            self.load_account(rt);
        }
        there
    }

    /// Look up a pasted playlist link (once per link), so the page can show what it is.
    pub fn look_up(self: &Arc<Self>, rt: &crate::backend::Backend, link: &str) {
        let link = link.trim().to_owned();
        {
            let mut slot = self.lookup.lock().unwrap();
            if slot.as_ref().is_some_and(|(l, _)| *l == link) {
                return;
            }
            let source = match Source::parse(&link) {
                Ok(s) => s,
                Err(e) => {
                    *slot = (!link.is_empty()).then(|| (link, Some(Err(e.to_string()))));
                    return;
                }
            };
            if source == Source::Liked {
                let entry = spotify::Entry { source, name: crate::tr!("transfer-liked-songs").into(), owner: String::new(), count: None, art: None };
                *slot = Some((link, Some(Ok(entry))));
                return;
            }
            *slot = Some((link.clone(), None));
        }
        let this = self.clone();
        rt.spawn(async move {
            let res = async {
                let Source::Playlist(id) = Source::parse(&link)? else { unreachable!() };
                let client = spotify::Client::connect(this.cookie().as_deref(), &this.data_dir).await?;
                client.playlist_info(&id).await
            }
            .await
            .map_err(|e| e.to_string());
            let mut slot = this.lookup.lock().unwrap();
            if slot.as_ref().is_some_and(|(l, _)| *l == link) {
                *slot = Some((link, Some(res)));
            }
            drop(slot);
            this.wake();
        });
    }

    pub fn set_paused(&self, paused: bool) {
        if let Some(j) = self.job.lock().unwrap().as_mut() {
            j.paused = paused;
        }
        self.resumed.notify_waiters();
    }

    /// Stop the transfer and forget its progress.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.review_done.notify_one();
        self.resumed.notify_waiters();
    }

    /// Close a finished or failed transfer, back to the start screen.
    pub fn dismiss(&self) {
        let mut job = self.job.lock().unwrap();
        if job.as_ref().is_some_and(|j| !j.phase.running()) {
            *job = None;
        }
    }

    /// Record a review decision for the current doubt.
    pub fn decide(&self, doubt: usize, decision: Decision) {
        let mut guard = self.job.lock().unwrap();
        let Some(job) = guard.as_mut().filter(|j| j.phase == Phase::Review) else { return };
        if let Some(d) = job.doubts.get_mut(doubt) {
            d.decision = Some(decision);
            self.review_done.notify_one();
        }
    }

    /// Decide a doubt with a song found by hand (a search outside the candidates): it joins
    /// the candidates and is picked.
    pub fn decide_with(&self, doubt: usize, track: YtTrack) {
        {
            let mut guard = self.job.lock().unwrap();
            let Some(job) = guard.as_mut().filter(|j| j.phase == Phase::Review) else { return };
            let Some(d) = job.doubts.get_mut(doubt) else { return };
            let k = match d.candidates.iter().position(|c| c.id == track.id) {
                Some(k) => k,
                None => {
                    // Search results without an album are videos.
                    d.videos.push(track.album.is_none());
                    d.candidates.push(track);
                    d.candidates.len() - 1
                }
            };
            d.loading = false;
            d.decision = Some(Decision::Pick(k));
            self.review_done.notify_one();
        }
        self.wake();
    }

    /// Open a song that matched for a change: it joins the review (its current match is
    /// kept unless another is picked) and its alternatives are searched. Returns its place
    /// in the review.
    pub fn edit_match(self: &Arc<Self>, rt: &crate::backend::Backend, index: usize) -> Option<usize> {
        let (track, started, position) = {
            let mut guard = self.job.lock().unwrap();
            let job = guard.as_mut().filter(|j| j.phase == Phase::Review)?;
            if let Some(k) = job.doubts.iter().position(|d| d.index == index) {
                return Some(k);
            }
            job.doubts.push(Doubt { index, candidates: Vec::new(), videos: Vec::new(), decision: None, loading: true });
            (job.tracks.get(index)?.clone(), job.started, job.doubts.len() - 1)
        };
        let (this, api) = (self.clone(), rt.api());
        rt.spawn(async move {
            let found = candidates(&api, &track).await.unwrap_or_default();
            if let Some(job) = this.job.lock().unwrap().as_mut()
                && job.started == started && job.phase == Phase::Review
                && let Some(d) = job.doubts.iter_mut().find(|d| d.index == index && d.loading && d.decision.is_none())
            {
                (d.candidates, d.videos) = found.into_iter().unzip();
                d.loading = false;
            }
            this.wake();
        });
        Some(position)
    }

    /// Keep the current picks for every song not reviewed yet.
    pub fn finish_review(&self) {
        let mut guard = self.job.lock().unwrap();
        let Some(job) = guard.as_mut() else { return };
        for d in &mut job.doubts {
            d.decision.get_or_insert(Decision::Keep);
        }
        self.review_done.notify_one();
    }

    /// Start a transfer; `resume` picks up the saved progress for the same source and
    /// destination, otherwise it starts over.
    /// `sync`: keep the new playlist in sync with Spotify afterwards (a resumed transfer
    /// keeps what it was started with).
    pub fn start(self: &Arc<Self>, rt: &crate::backend::Backend, source: Source, dest: Dest, resume: bool, sync: bool) {
        self.start_with(rt, source, dest, resume, sync, false);
    }

    fn start_with(self: &Arc<Self>, rt: &crate::backend::Backend, source: Source, dest: Dest, resume: bool, sync: bool, review: bool) {
        self.launch(rt, source, dest, resume, sync, review, Vec::new());
    }

    pub fn start_batch(self: &Arc<Self>, rt: &crate::backend::Backend, source: Source, dest: Dest, sync: bool, pending: &std::collections::VecDeque<(Source, Dest)>) -> bool {
        let remaining = pending.iter().map(|(s, d)| (s.key().to_owned(), d.clone())).collect();
        self.launch(rt, source, dest, false, sync, false, remaining)
    }

    fn launch(self: &Arc<Self>, rt: &crate::backend::Backend, source: Source, dest: Dest, resume: bool, sync: bool, review: bool, remaining: Vec<(String, Dest)>) -> bool {
        let (this, api) = (self.clone(), rt.api());
        let epoch = api.epoch();
        let Some(owner) = self.owner(&api) else { return false };
        if self.running() || self.checking.lock().unwrap().is_some() || api.epoch() != epoch {
            return false;
        }
        let existing = self.recoveries(rt);
        let file = if resume {
            let Some(found) = existing.iter().find(|r| r.source == source && r.dest == dest && r.owner == owner && !r.uncertain) else {
                return false;
            };
            found.file.clone()
        } else {
            if !review && existing.iter().any(|r| r.contains(&source) || remaining.iter().any(|(key, _)| r.contains(&Source::parse_key(key)))) {
                self.notices.lock().unwrap().push(crate::tr!("phone-set-safe-existing").into());
                return false;
            }
            uuid::Uuid::new_v4().to_string()
        };
        let has_liked = source == Source::Liked || remaining.iter().any(|(key, _)| key == "liked");
        if has_liked && owner.spotify.is_none() {
            self.notices.lock().unwrap().push(crate::tr!("transfer-error-liked-signed-out").into());
            return false;
        }
        let sync = sync && !has_liked;
        self.cancel.store(false, Ordering::Relaxed);
        *self.job.lock().unwrap() = Some(Job {
            name: String::new(),
            source: source.clone(),
            dest,
            phase: Phase::Reading,
            read: (0, 0),
            read_secs: None,
            tracks: Vec::new(),
            results: Vec::new(),
            not_songs: 0,
            search_started: None,
            doubts: Vec::new(),
            saving: (0, 0),
            redo: None,
            waiting: false,
            summary: None,
            paused: false,
            started: Instant::now(),
            created: Vec::new(),
            added: 0,
            liked: 0,
            reviewed: false,
            art: None,
            sync,
            review,
            link_songs: Vec::new(),
            owner,
            file,
            remaining,
            confirmed: Vec::new(),
            pending_create: false,
            storage_full: false,
            revision: 0,
        });
        *self.pinned.lock().unwrap() = Some((api.clone(), epoch));
        rt.spawn(async move {
            let res = this.run(&api, resume).await;
            // Keep the job in Saving until the link and the next checkpoint are safe.
            // Neither Another nor the next batch item can replace it before this point.
            let cancelled = this.cancel.load(Ordering::Acquire);
            let result = if cancelled {
                this.finish_file(false)
            } else {
                res.and_then(|_| this.finish_file(true))
            };
            {
                let mut guard = this.job.lock().unwrap();
                match result {
                    Ok(()) if cancelled => *guard = None,
                    Ok(()) => {
                        if let Some(j) = guard.as_mut() {
                            j.phase = Phase::Done;
                        }
                    }
                    Err(e) => {
                        log::warn!("spotify transfer: {e:#}");
                        if let Some(j) = guard.as_mut() {
                            let saved = !j.tracks.is_empty() && !j.review;
                            j.phase = Phase::Failed(if saved { crate::tr!("transfer-error-progress-saved", error = e.to_string()) } else { e.to_string() });
                        }
                    }
                }
            }
            this.wake();
        });
        true
    }

    fn path(&self, file: &str) -> PathBuf {
        self.dir().join(format!("{file}.json"))
    }

    fn read(&self, file: &str) -> Result<Saved> {
        anyhow::ensure!(uuid::Uuid::parse_str(file).is_ok(), "invalid transfer id");
        let s: Saved = serde_json::from_slice(&std::fs::read(self.path(file))?)?;
        anyhow::ensure!(s.valid(), "invalid saved transfer");
        Ok(s)
    }

    /// The file and the in-memory summary change together on a worker.
    fn persist(&self, file: &str, saved: &Saved) -> Result<()> {
        let _one = self.files.lock().unwrap();
        std::fs::create_dir_all(self.dir())?;
        saved.write_to(&self.path(file))?;
        let row = saved.summary(file);
        let mut list = self.saved.lock().unwrap();
        list.retain(|r| r.file != file);
        list.insert(0, row);
        Ok(())
    }

    fn remove(&self, file: &str) -> Result<()> {
        match std::fs::remove_file(self.path(file)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        self.saved.lock().unwrap().retain(|r| r.file != file);
        Ok(())
    }

    pub fn discard_saved(self: &Arc<Self>, rt: &crate::backend::Backend, row: &Resumable) {
        let (this, row, backend) = (self.clone(), row.clone(), rt.clone());
        rt.spawn(async move {
            let result = (|| -> Result<()> {
                let _one = this.files.lock().unwrap();
                anyhow::ensure!(this.owns(&backend, &row) && !this.running(), "transfer changed");
                let saved = this.read(&row.file)?;
                anyhow::ensure!(saved.owner == row.owner && saved.key == row.source.key() && this.owns(&backend, &row) && !this.running(), "account changed");
                this.remove(&row.file)
            })();
            if result.is_err() {
                this.notices.lock().unwrap().push(crate::tr!("phone-set-safe-delete").into());
            }
            this.wake();
        });
    }

    fn save(&self) -> Result<()> {
        let (file, saved) = {
            let guard = self.job.lock().unwrap();
            let Some(j) = guard.as_ref() else { return Ok(()) };
            if j.review {
                let picked = j.doubts.iter().filter_map(|d| match d.decision? {
                    Decision::Pick(k) => Some((*j.link_songs.get(d.index)?, d.candidates.get(k)?.clone())),
                    _ => None,
                }).collect();
                let key = j.source.key().to_owned();
                drop(guard);
                return self.keep_picks(&key, picked);
            }
            let mut results = j.results.clone();
            let mut confirmed = j.confirmed.clone();
            apply_decisions(&mut results, &mut confirmed, &j.doubts);
            (j.file.clone(), Saved {
                version: SAVED_VERSION,
                key: j.source.key().to_owned(),
                name: if j.name.is_empty() { destination(&j.dest) } else { j.name.clone() },
                dest: j.dest.clone(),
                tracks: j.tracks.clone(),
                results,
                not_songs: j.not_songs,
                created: j.created.clone(),
                added: j.added,
                liked: j.liked,
                reviewed: j.reviewed,
                sync: j.sync,
                owner: j.owner.clone(),
                pending_create: j.pending_create,
                confirmed,
                remaining: j.remaining.clone(),
            })
        };
        self.persist(&file, &saved).context(crate::tr!("phone-set-safe-storage"))
    }

    /// Replace the completed item with the next plan in one atomic rename.
    fn finish_file(&self, advance: bool) -> Result<()> {
        let (review, file, remaining, owner, sync) = self.with_job(|j| (j.review, j.file.clone(), j.remaining.clone(), j.owner.clone(), j.sync));
        if review {
            return Ok(());
        }
        if advance && let Some(next) = Saved::next(owner, sync, &remaining) {
            return self.persist(&file, &next).context(crate::tr!("phone-set-safe-storage"));
        }
        let _one = self.files.lock().unwrap();
        self.remove(&file).context(crate::tr!("phone-set-safe-delete"))
    }

    fn with_job<R>(&self, f: impl FnOnce(&mut Job) -> R) -> R {
        f(self.job.lock().unwrap().as_mut().expect("transfer job"))
    }

    /// Cancelled: stop. Paused: wait here.
    async fn checkpoint(&self) -> Result<()> {
        loop {
            // Listened for before it's looked at, so a change in between isn't missed.
            let resumed = self.resumed.notified();
            tokio::pin!(resumed);
            resumed.as_mut().enable();
            if self.cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            // The rest would go to another account or channel than the part done.
            if self.pinned.lock().unwrap().as_ref().is_some_and(|(api, epoch)| api.epoch() != *epoch) {
                bail!(crate::tr!("transfer-error-account-changed"));
            }
            let login = self.spotify_scope();
            if self.with_job(|j| j.owner.spotify != login) {
                bail!(crate::tr!("transfer-error-account-changed"));
            }
            if !self.with_job(|j| j.paused) {
                return Ok(());
            }
            // (Another sign-in is only seen by looking.)
            let _ = tokio::time::timeout(Duration::from_secs(20), resumed).await;
        }
    }

    async fn run(&self, api: &Api, resume: bool) -> Result<()> {
        self.checkpoint().await?;
        anyhow::ensure!(api.account().is_some(), crate::tr!("transfer-youtube-sign-in"));
        let source = self.with_job(|j| j.source.clone());

        // ---- read the Spotify side, or pick up saved progress (for the same destination)
        let dest = self.with_job(|j| j.dest.clone());
        let review = self.with_job(|j| j.review);
        let loaded = if resume {
            let file = self.with_job(|j| j.file.clone());
            let saved = {
                let _one = self.files.lock().unwrap();
                self.read(&file).context(crate::tr!("phone-set-safe-storage"))?
            };
            anyhow::ensure!(self.owner(api).as_ref() == Some(&saved.owner) && saved.key == source.key() && saved.dest == dest,
                crate::tr!("transfer-error-account-changed"));
            anyhow::ensure!(!saved.pending_create, crate::tr!("phone-set-safe-uncertain"));
            self.with_job(|j| {
                j.remaining = saved.remaining.clone();
                j.sync = saved.sync && source != Source::Liked;
            });
            (!saved.tracks.is_empty()).then_some(saved)
        } else {
            self.save()?;
            None
        };
        match loaded {
            // A review: the link's doubtful songs, into the playlist it has.
            _ if review => {
                let (link, at) = self.review_songs(source.key())?;
                self.with_job(|j| {
                    j.name = link.name.clone();
                    j.art = link.art.clone();
                    j.tracks = at.iter().map(|&i| link.songs[i].track.clone()).collect();
                    j.results = at.iter().map(|&i| link.songs[i].result.clone()).collect();
                    j.read = (at.len(), at.len());
                    j.created = link.playlist().map(str::to_owned).into_iter().collect();
                    j.link_songs = at;
                });
            }
            Some(s) => self.with_job(|j| {
                j.confirmed = s.confirmed;
                j.read = (s.tracks.len(), s.tracks.len());
                j.name = s.name;
                j.tracks = s.tracks;
                j.results = s.results;
                j.not_songs = s.not_songs;
                j.created = s.created;
                j.added = s.added;
                j.liked = s.liked;
                j.reviewed = s.reviewed;
            }),
            None => {
                let t = Instant::now();
                let cookie = self.cookie();
                self.checkpoint().await?;
                anyhow::ensure!(cookie.is_none() || self.spotify_scope().is_some(), crate::tr!("phone-set-safe-storage"));
                anyhow::ensure!(cookie.is_some() || source != Source::Liked, crate::tr!("transfer-error-liked-signed-out"));
                let client = spotify::Client::connect(cookie.as_deref(), &self.data_dir).await?;
                let progress = |done: usize, total: usize| {
                    self.with_job(|j| j.read = (done, total));
                    self.wake();
                };
                let playlist = match &source {
                    Source::Playlist(id) => client.playlist(id, progress).await?,
                    Source::Liked => client.liked(progress).await?,
                };
                self.checkpoint().await?;
                let mut playlist = playlist;
                // Dev hook: YTM_TRANSFER_LIMIT=<n> keeps the first n songs.
                if let Some(n) = std::env::var("YTM_TRANSFER_LIMIT").ok().and_then(|n| n.parse().ok()) {
                    playlist.tracks.truncate(n);
                }
                self.with_job(|j| {
                    j.read_secs = Some(t.elapsed().as_secs_f32());
                    j.read = (playlist.tracks.len(), playlist.tracks.len());
                    j.results = vec![Search::Pending; playlist.tracks.len()];
                    j.name = playlist.name;
                    j.art = playlist.art;
                    j.tracks = playlist.tracks;
                    j.not_songs = playlist.skipped;
                });
                self.save()?;
            }
        }

        // ---- search YouTube Music; a pass that hits network trouble leaves songs pending for the next
        self.with_job(|j| j.phase = Phase::Searching);
        self.wake();
        for pass in 0..3 {
            if pass > 0 {
                tokio::time::sleep(Duration::from_secs(3 * pass)).await;
            }
            if self.search_pass(api).await? == 0 {
                break;
            }
        }
        let pending = self.with_job(|j| j.count(|r| *r == Search::Pending));
        anyhow::ensure!(pending == 0, crate::tr!("transfer-error-not-searched", count = pending));

        // ---- search the doubtful songs again, with videos, for the review
        let doubtful: Vec<usize> = self.with_job(|j| {
            j.phase = Phase::Checking;
            if j.reviewed {
                return Vec::new();
            }
            (0..j.results.len()).filter(|&i| j.confirmed.binary_search(&i).is_err() && matches!(j.results[i], Search::Unsure(_) | Search::Missing)).collect()
        });
        self.wake();
        let tracks: Vec<Track> = self.with_job(|j| doubtful.iter().map(|&i| j.tracks[i].clone()).collect());
        let mut found: Vec<(usize, Vec<(YtTrack, bool)>)> = stream::iter(doubtful.iter().copied().zip(tracks))
            .map(|(i, t)| async move {
                if self.checkpoint().await.is_err() {
                    return (i, Vec::new());
                }
                (i, candidates(api, &t).await.unwrap_or_default())
            })
            .buffer_unordered(CONCURRENCY)
            .collect()
            .await;
        self.checkpoint().await?;
        found.sort_by_key(|(i, _)| *i);
        self.with_job(|j| {
            j.revision += 1;
            for (i, cands) in found {
                // YouTube's results vary between searches, so the second one often has the exact song,
                // or at least a likelier pick than the first.
                let t = &j.tracks[i];
                let songs: Vec<YtTrack> = cands.iter().filter(|(_, video)| !video).map(|(h, _)| h.clone()).collect();
                if let Some((hit, sure)) = best(&songs, t) {
                    if sure {
                        j.results[i] = Search::Found(hit);
                        continue;
                    }
                    if j.results[i].track().is_none_or(|cur| score(&hit, t) > score(cur, t)) {
                        j.results[i] = Search::Unsure(hit);
                    }
                }
                let (candidates, videos) = cands.into_iter().unzip();
                j.doubts.push(Doubt { index: i, candidates, videos, decision: None, loading: false });
            }
        });
        self.save()?;

        // ---- the user goes through what's still doubtful
        if self.with_job(|j| !j.doubts.is_empty()) {
            self.with_job(|j| j.phase = Phase::Review);
            self.wake();
            loop {
                self.checkpoint().await?;
                if self.with_job(|j| {
                    if j.current_doubt().is_some() {
                        return false;
                    }
                    let doubts = std::mem::take(&mut j.doubts);
                    apply_decisions(&mut j.results, &mut j.confirmed, &doubts);
                    j.revision += 1;
                    j.phase = Phase::Saving;
                    true
                }) {
                    break;
                }
                self.review_done.notified().await;
                self.checkpoint().await?;
                self.save()?;
            }
        }
        self.with_job(|j| j.reviewed = true);
        self.save()?;

        // ---- add them
        self.with_job(|j| j.phase = Phase::Saving);
        self.wake();
        let (ids, picked, dest) = self.with_job(|j| {
            if j.dest == Dest::Playlist(String::new()) {
                j.dest = Dest::Playlist(crate::tr!("transfer-from-spotify", name = j.name.as_str()));
            }
            let mut seen = HashSet::new();
            let ids: Vec<String> = j.results.iter().filter_map(Search::track).filter(|t| seen.insert(t.id.clone())).map(|t| t.id.clone()).collect();
            (ids, j.results.iter().filter(|r| r.track().is_some()).count(), j.dest.clone())
        });
        anyhow::ensure!(!ids.is_empty() || review, crate::tr!("transfer-error-none-found"));
        let duplicates = picked - ids.len();
        // Dev hook: YTM_TRANSFER_DRY=1 does everything but add the songs.
        let dry = std::env::var_os("YTM_TRANSFER_DRY").is_some();
        let (playlists, already) = match &dest {
            _ if dry || ids.is_empty() => (Vec::new(), 0),
            Dest::Playlist(title) => (self.create_playlists(api, title, &ids).await?, 0),
            Dest::Liked => (Vec::new(), self.like_all(api, &ids).await?),
        };

        let elapsed = self.with_job(|j| j.started.elapsed());
        self.with_job(|j| {
            let added = if dest == Dest::Liked && !dry { j.liked } else { ids.len() };
            j.summary = Some(Summary { added, duplicates, already, playlists, elapsed });
        });
        if review {
            if !dry {
                self.checkpoint().await?;
                self.settle_review(source.key())?;
            }
            return Ok(());
        }
        if self.with_job(|j| j.sync) {
            self.checkpoint().await?;
            self.link_job(api)?;
        }
        Ok(())
    }

    /// One pass over the pending songs; returns how many are still pending (failed).
    async fn search_pass(&self, api: &Api) -> Result<usize> {
        let todo: Vec<(usize, Track)> = self.with_job(|j| {
            let todo: Vec<(usize, Track)> = (0..j.tracks.len()).filter(|&i| j.results[i] == Search::Pending).map(|i| (i, j.tracks[i].clone())).collect();
            j.search_started = Some((Instant::now(), todo.len()));
            todo
        });
        let mut results = stream::iter(todo)
            .map(|(i, t)| async move {
                if let Err(e) = self.checkpoint().await {
                    return (i, Err(e));
                }
                (i, search_song(api, &t).await)
            })
            .buffer_unordered(SEARCHES);
        let (mut failed, mut last_save, mut last_wake) = (0, Instant::now(), Instant::now());
        while let Some((i, res)) = results.next().await {
            self.checkpoint().await?;
            let result = match res {
                Ok(Some((t, true))) => Search::Found(t),
                Ok(Some((t, false))) => Search::Unsure(t),
                Ok(None) => Search::Missing,
                Err(e) if signed_out(&e) => return Err(e.context(crate::tr!("transfer-error-signed-out"))),
                Err(e) => {
                    log::debug!("transfer search: {e:#}");
                    failed += 1;
                    Search::Pending
                }
            };
            self.with_job(|j| { j.results[i] = result; j.revision += 1; });
            if last_save.elapsed() > SAVE_EVERY {
                self.save()?;
                last_save = Instant::now();
            }
            // Repaint about 8 times a second, not once a song.
            if last_wake.elapsed() > Duration::from_millis(120) {
                self.wake();
                last_wake = Instant::now();
            }
        }
        self.save()?;
        self.wake();
        Ok(failed)
    }

    /// Create the playlist (parts of 5,000 for longer lists) and add the songs a batch at
    /// a time. Progress is saved after each step, so a retry never makes a second
    /// playlist or adds a batch twice.
    async fn create_playlists(&self, api: &Api, title: &str, ids: &[String]) -> Result<Vec<String>> {
        const BATCH: usize = 200;
        let parts: Vec<&[String]> = ids.chunks(PLAYLIST_MAX).collect();
        self.with_job(|j| j.saving = (j.added.min(ids.len()), ids.len()));
        for (n, part) in parts.iter().enumerate() {
            let base = n * PLAYLIST_MAX;
            let id = match self.with_job(|j| j.created.get(n).cloned()) {
                Some(id) => id,
                None => {
                    self.checkpoint().await?;
                    let part_title = if parts.len() > 1 { format!("{title} ({})", n + 1) } else { title.to_owned() };
                    let first = &part[..part.len().min(BATCH)];
                    // Not retried here: one that timed out may still have made the playlist.
                    self.with_job(|j| j.pending_create = true);
                    self.save()?;
                    self.checkpoint().await?;
                    let epoch = self.pinned.lock().unwrap().as_ref().map_or_else(|| api.epoch(), |(_, epoch)| *epoch);
                    let id = ytm::create_playlist_with(api, epoch, &part_title, first).await.context(crate::tr!("transfer-error-create"))?;
                    self.with_job(|j| {
                        j.pending_create = false;
                        j.created.push(id.clone());
                        j.added = base + first.len();
                        j.saving.0 = j.added;
                    });
                    // Never send another request until the returned ID is safe.
                    // Retry the local write only. A crash leaves a pending marker.
                    while self.save().is_err() {
                        self.with_job(|j| {
                            j.storage_full = true;
                            j.paused = true;
                        });
                        self.wake();
                        self.checkpoint().await?;
                    }
                    self.with_job(|j| j.storage_full = false);
                    self.wake();
                    id
                }
            };
            loop {
                let done = self.with_job(|j| j.added.saturating_sub(base)).min(part.len());
                if done == part.len() {
                    break;
                }
                self.checkpoint().await?;
                let batch = &part[done..(done + BATCH).min(part.len())];
                // Adding skips songs already in the playlist, so a repeated batch is harmless.
                retry(|| async {
                    // Stopped, paused or signed in as someone else while the last try waited.
                    self.checkpoint().await?;
                    ytm::add_videos(api, &id, batch, ytm::Duplicates::Skip).await
                }).await.context(crate::tr!("transfer-error-add"))?;
                self.with_job(|j| {
                    j.added = base + done + batch.len();
                    j.saving.0 = j.added;
                });
                self.save()?;
                self.wake();
            }
        }
        Ok(self.with_job(|j| j.created.clone()))
    }

    /// Like every song that isn't liked yet, oldest first, so Liked Music ends up in
    /// Spotify's order (newest at the top). Returns how many were liked before the
    /// transfer. Resuming skips what's liked by then, this transfer's likes included.
    async fn like_all(&self, api: &Api, ids: &[String]) -> Result<usize> {
        // Not beside likes or unlikes of a selection in the app: they'd undo each other.
        let _turn = match crate::backend::LIKES.try_lock() {
            Ok(turn) => turn,
            Err(_) => {
                self.with_job(|j| j.waiting = true);
                self.wake();
                let turn = crate::backend::LIKES.lock().await;
                self.with_job(|j| j.waiting = false);
                turn
            }
        };
        let read_liked = || async {
            let lm = retry(|| ytm::playlist(api, "LM", true, Some(20_000))).await.context(crate::tr!("transfer-error-read-liked"))?;
            anyhow::Ok(lm.tracks.into_iter().map(|t| t.id).collect::<HashSet<String>>())
        };
        let liked = read_liked().await?;
        let todo: Vec<&String> = ids.iter().rev().filter(|id| !liked.contains(*id)).collect();
        log::debug!("transfer: {} matched, Liked Music lists {}, {} of the matched already in it, {} to like", ids.len(), liked.len(), ids.len() - todo.len(), todo.len());
        let earlier = self.with_job(|j| {
            j.saving = (j.liked, j.liked + todo.len());
            j.liked
        });
        let mut last_save = Instant::now();
        for id in &todo {
            self.like_one(api, id, true).await?;
            tokio::time::sleep(crate::backend::LIKE_GAP).await;
            if last_save.elapsed() > SAVE_EVERY {
                self.save()?;
                last_save = Instant::now();
            }
        }
        // Look again: YouTube Music drops some likes it answered as taken, and songs unliked
        // just before were skipped above as liked. Like what's missing once more. (Songs
        // that can't be played are liked but never listed; liking them again is harmless.)
        // Again while that gets anywhere (unplayable songs stay missing).
        let (mut gone, mut before) = (0, usize::MAX);
        for round in 0..3 {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let now = read_liked().await?;
            let missing: Vec<&String> = ids.iter().rev().filter(|id| !now.contains(*id)).collect();
            if round == 0 {
                // Of those, the ones skipped as liked count as liked by this transfer now.
                gone = missing.iter().filter(|id| liked.contains(**id)).count();
                self.with_job(|j| j.saving.1 += gone);
            }
            log::debug!("transfer: re-check {round}: Liked Music lists {}, {} missing ({gone} skipped as liked)", now.len(), missing.len());
            if missing.is_empty() || missing.len() >= before {
                break;
            }
            before = missing.len();
            self.with_job(|j| j.redo = Some((0, missing.len())));
            self.wake();
            for (i, id) in missing.iter().enumerate() {
                self.like_one(api, id, round == 0 && liked.contains(*id)).await?;
                self.with_job(|j| j.redo = Some((i + 1, missing.len())));
                tokio::time::sleep(crate::backend::LIKE_GAP).await;
            }
        }
        self.with_job(|j| j.redo = None);
        self.save()?;
        Ok((ids.len() - todo.len() - gone).saturating_sub(earlier))
    }

    /// Like one song; `count`: it adds to the transfer's liked songs (not when it's one
    /// liked once already that YouTube Music dropped).
    async fn like_one(&self, api: &Api, id: &str, count: bool) -> Result<()> {
        let (mut tries, mut hung) = (0, 0);
        loop {
            // Before each try: it may have been stopped, or the account changed, meanwhile.
            self.checkpoint().await?;
            // Refusals are held seconds before they're answered: send a slow one again
            // right away (it isn't a refusal yet, so no pause).
            let Ok(sent) = tokio::time::timeout(crate::backend::LIKE_WAIT, ytm::set_like(api, id, true)).await else {
                log::debug!("like {id}: no answer in {:?}; sending it again", crate::backend::LIKE_WAIT);
                hung += 1;
                if hung == 10 {
                    bail!(crate::tr!("transfer-error-not-answering"));
                }
                continue;
            };
            tries += 1;
            match sent {
                Ok(()) => break,
                Err(e) if signed_out(&e) => return Err(e.context(crate::tr!("transfer-error-signed-out"))),
                Err(e) if tries < 4 => {
                    log::debug!("like {id}: {e:#}");
                    tokio::time::sleep(Duration::from_millis(800 * tries)).await;
                }
                Err(e) => return Err(e.context(crate::tr!("transfer-error-like"))),
            }
        }
        if count {
            self.with_job(|j| {
                j.liked += 1;
                j.saving.0 = j.liked;
            });
        }
        self.wake();
        let n = self.with_job(|j| j.liked);
        if count && n.is_multiple_of(25) {
            log::debug!("transfer: {n} liked");
        }
        Ok(())
    }
}

fn destination(dest: &Dest) -> String {
    match dest {
        Dest::Playlist(name) => name.clone(),
        Dest::Liked => crate::tr!("nav-liked-songs").into(),
    }
}

impl Source {
    fn parse_key(key: &str) -> Self {
        if key == "liked" { Source::Liked } else { Source::Playlist(key.to_owned()) }
    }
}

/// A signed-in request, tried up to three times: YouTube Music now and then refuses one
/// (a 403 or a timeout) and takes the same request a moment later.
async fn retry<T, F: std::future::Future<Output = Result<T>>>(mut f: impl FnMut() -> F) -> Result<T> {
    let mut tries = 0;
    loop {
        tries += 1;
        match f().await {
            Err(e) if tries < 3 && !signed_out(&e) => {
                log::debug!("transfer: {e:#}; retrying");
                tokio::time::sleep(Duration::from_millis(1000 * tries)).await;
            }
            r => return r,
        }
    }
}

fn signed_out(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.downcast_ref::<crate::ytmapi::ApiError>().is_some_and(|a| a.status == 401))
}

/// What to search for, best first: the plain title and the main artist, the way a
/// person types it ("GO The Kid LAROI"), then everything Spotify lists. YouTube Music
/// answers a query full of "(feat. ...)" and every featured artist with the featured
/// artist's other songs, not the song.
pub(crate) fn queries(t: &Track) -> Vec<String> {
    let title = plain_title(&t.name);
    let first = t.artists.first().map(String::as_str).unwrap_or_default();
    let mut out = vec![format!("{title} {first}").trim().to_owned()];
    let full = format!("{} {}", t.name, t.artists.join(" ")).trim().to_owned();
    if !out.contains(&full) {
        out.push(full);
    }
    out
}

/// The title without "(feat. ...)", "[Remastered]" or " - 2011 Remaster".
fn plain_title(s: &str) -> &str {
    let cut = s.find(['(', '[']).into_iter().chain(s.find(" - ")).min().unwrap_or(s.len());
    match s[..cut].trim() {
        "" => s.trim(),
        t => t,
    }
}

/// The best song result for a Spotify track, and whether it's surely the same song.
/// YouTube's top hit is sometimes another song by the same artist or someone's cover,
/// so the first five of each search are ranked by title and artist and the top hit only
/// wins ties. The fuller query runs only when the plain one finds nothing sure.
///
/// Searched signed out first: YouTube refuses far fewer of those (about 1 in 20 against
/// a quarter or more of an account's when it's busy), and a refusal costs only that
/// search. Signed-out results miss some major-label releases, so a song still not
/// found surely gets one signed-in search before settling.
pub(crate) async fn search_song(api: &Api, t: &Track) -> Result<Option<(YtTrack, bool)>> {
    let mut hits: Vec<YtTrack> = Vec::new();
    let add = |hits: &mut Vec<YtTrack>, found: Vec<YtTrack>| {
        let new: Vec<YtTrack> = found.into_iter().take(5).filter(|h| !hits.iter().any(|x| x.id == h.id)).collect();
        hits.extend(new);
    };
    let queries = queries(t);
    for q in &queries {
        let found = match ytm::search_songs_in_english(api, q, false).await {
            Ok(found) => found,
            // Refused even after retries: the account's search may still answer.
            Err(e) => {
                log::debug!("transfer: signed-out search refused ({e:#}); searching signed in");
                ytm::search_songs_in_english(api, q, true).await?
            }
        };
        add(&mut hits, found);
        if let Some(b) = best(&hits, t).filter(|(_, sure)| *sure) {
            return Ok(Some(b));
        }
    }
    if api.account().is_some() {
        match ytm::search_songs_in_english(api, &queries[0], true).await {
            Ok(found) => add(&mut hits, found),
            Err(e) if hits.is_empty() => return Err(e),
            Err(e) => log::debug!("transfer: signed-in search: {e:#}"),
        }
    }
    Ok(best(&hits, t))
}

fn best(hits: &[YtTrack], t: &Track) -> Option<(YtTrack, bool)> {
    // max_by_key keeps the last of equal scores, so walk from the bottom up.
    let hit = hits.iter().rev().max_by_key(|h| score(h, t))?;
    Some((hit.clone(), matches(hit, t)))
}

/// What to offer for a doubtful song: the top songs, likeliest first, then videos.
/// Songs from a signed-out search too: the account's search sometimes leaves the song
/// out entirely ("People-Vultures King Gizzard & The Lizard Wizard" lists only the
/// band's other songs), where a signed-out one has it first.
async fn candidates(api: &Api, t: &Track) -> Result<Vec<(YtTrack, bool)>> {
    let q = queries(t).swap_remove(0);
    let (songs, videos, signed_out) = tokio::join!(
        ytm::search_songs_in_english(api, &q, true),
        ytm::search_tracks_signed_in(api, &q, ytm::Filter::Videos),
        ytm::search_songs_in_english(api, &q, false)
    );
    let (songs, videos) = (songs?, videos?);
    let songs = songs.into_iter().take(5).chain(signed_out.unwrap_or_default().into_iter().take(5));
    let mut out: Vec<(YtTrack, bool)> = Vec::new();
    for (hit, video) in songs.map(|s| (s, false)).chain(videos.into_iter().take(3).map(|v| (v, true))) {
        // The same song is often listed twice, from the album and a single.
        let label = |t: &YtTrack| (t.title.to_lowercase(), t.artist_line().to_lowercase());
        if !out.iter().any(|(h, _)| h.id == hit.id || (!video && label(h) == label(&hit))) {
            out.push((hit, video));
        }
    }
    // Likeliest songs first; videos stay last, in YouTube's order.
    out.sort_by_key(|(h, video)| (*video, if *video { 0 } else { -score(h, t) }));
    // Five songs, as one search gave: the two searches mostly agree.
    let mut songs = 0;
    out.retain(|(_, video)| {
        songs += usize::from(!video);
        *video || songs <= 5
    });
    Ok(out)
}

/// Whether a result is surely the track: its title, one of its artists (or, when YouTube
/// writes the artist in another script, the same length to a few seconds), and not a
/// recording of a very different length.
fn matches(hit: &YtTrack, t: &Track) -> bool {
    let same_length = gap(hit, t).is_some_and(|g| g <= 3);
    title_matches(hit, t) && !too_long_or_short(hit, t) && (artist_matches(hit, t) || (same_length && other_script(hit, t)))
}

fn title_matches(hit: &YtTrack, t: &Track) -> bool {
    title_score(hit, t) > 0
}

/// 4 for the same title, 3 for one a letter or so off ("Mais Que Nada" for "Mas Que
/// Nada"), 2 when one holds the other. YouTube writes Japanese and other titles as
/// "はつこい - Hatsukoi": either half may be the Spotify title.
fn title_score(hit: &YtTrack, t: &Track) -> i32 {
    let want = base_title(&t.name);
    let parts = std::iter::once(hit.title.as_str()).chain(hit.title.split(" - "));
    parts
        .map(base_title)
        .map(|got| match () {
            _ if want.is_empty() || got.is_empty() => 0,
            _ if want == got => 4,
            _ if similar(&want, &got) => 3,
            _ if want.contains(&got) || got.contains(&want) => 2,
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

/// At most one edit per seven letters, for titles of six letters or more.
fn similar(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if a.len().min(b.len()) < 6 || a.len().abs_diff(b.len()) * 7 > longest {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (diag + (ca != cb) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            diag = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()] * 7 <= longest
}

fn artist_matches(hit: &YtTrack, t: &Track) -> bool {
    t.artists.iter().any(|a| same_artist(hit, a))
}

/// Whether a result credits this artist: by name, give or take "The" and a typo, or as
/// part of a group ("The Miracles" for "Smokey Robinson & The Miracles").
fn same_artist(hit: &YtTrack, artist: &str) -> bool {
    let name = |s: &str| {
        let s = s.trim();
        norm(s.get(..4).filter(|p| p.eq_ignore_ascii_case("the ")).map_or(s, |_| &s[4..]))
    };
    let (want, line) = (name(artist), norm(&hit.artist_line()));
    let members: Vec<String> = artist.split(" & ").flat_map(|p| p.split(" and ")).flat_map(|p| p.split(", ")).map(name).collect();
    !want.is_empty()
        && (line.contains(&want)
            || hit.artists.iter().map(|a| name(&a.name)).any(|got| similar(&want, &got) || (members.len() > 1 && members.contains(&got))))
}

/// One side names the artist in Latin letters and the other doesn't ("Junko Yagami" and
/// "八神純子"), so the names can't be compared.
fn other_script(hit: &YtTrack, t: &Track) -> bool {
    let latin = |s: &str| s.chars().any(|c| c.is_ascii_alphabetic());
    latin(&t.artist_line()) != latin(&hit.artist_line())
}

/// How many seconds apart the two lengths are, when both are known.
fn gap(hit: &YtTrack, t: &Track) -> Option<u32> {
    Some(hit.duration?.abs_diff(t.duration?))
}

/// A different recording (a live take, an extended mix), not just another master.
fn too_long_or_short(hit: &YtTrack, t: &Track) -> bool {
    gap(hit, t).is_some_and(|g| g > 30.max(t.duration.unwrap_or(0) / 5))
}

/// Lowercase alphanumerics, with "(feat. ...)" / " - Remastered" style suffixes cut off.
/// A title that starts with brackets keeps them: "(Sittin' On) the Dock of the Bay".
fn base_title(s: &str) -> String {
    let s = s.trim();
    let from = if s.starts_with(['(', '[']) { s.find([')', ']']).map_or(s.len(), |i| i + 1) } else { 0 };
    let rest = &s[from..];
    let cut = rest.find(['(', '[']).into_iter().chain(rest.find(" - ")).min().map_or(s.len(), |i| from + i);
    norm(&s[..cut])
}

/// Lowercase letters and digits, with accents dropped ("RŮDE" is "rude") and full-width
/// forms made plain. Japanese voicing marks stay: they change the word.
pub(crate) fn norm(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.replace('&', "and").nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c) && c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Versions that aren't the original recording unless the Spotify title says so.
pub(crate) const VARIANTS: &[&str] = &[
    "remix", "edit", "mix", "live", "karaoke", "instrumental", "cover", "sped up", "slowed", "acoustic", "version", "made famous", "originally performed", "in the style of", "tribute", "tv size",
];

fn score(hit: &YtTrack, t: &Track) -> i32 {
    let title = title_score(hit, t);
    let mut score = title;
    for (i, artist) in t.artists.iter().enumerate() {
        if same_artist(hit, artist) {
            score += if i == 0 { 3 } else { 1 };
        }
    }
    // The length only says something about a song with the title (or the title in another script).
    score += match gap(hit, t) {
        Some(0..=3) if title > 0 => 3,
        Some(4..=10) if title > 0 => 1,
        _ if too_long_or_short(hit, t) => -3,
        _ => 0,
    };
    // A remix on Spotify should find that remix, and an original shouldn't find one.
    let (spotify, youtube) = (t.name.to_lowercase(), hit.title.to_lowercase());
    for v in VARIANTS {
        score += match (youtube.contains(v), spotify.contains(v)) {
            (true, false) => -1,
            (true, true) => 1,
            _ => 0,
        };
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    fn hit(title: &str, artists: &str) -> YtTrack {
        YtTrack {
            id: title.into(),
            title: title.into(),
            artists: vec![Link { name: artists.into(), id: None }],
            ..Default::default()
        }
    }

    fn track(name: &str, artists: &[&str]) -> Track {
        Track { name: name.into(), artists: artists.iter().map(|a| a.to_string()).collect(), local: false, art: None, duration: None, uri: None }
    }

    fn sample_plan() -> Saved {
        let owner = Owner { youtube: ("account".into(), "channel".into()), spotify: Some("session".into()) };
        let queue = [
            ("A".repeat(22), Dest::Playlist("First".into())),
            ("B".repeat(22), Dest::Playlist("Second".into())),
            ("liked".to_owned(), Dest::Liked),
        ];
        Saved::next(owner, false, &queue).unwrap()
    }

    fn round_trip(s: &Saved) -> Saved {
        let s: Saved = serde_json::from_slice(&serde_json::to_vec(s).unwrap()).unwrap();
        assert!(s.valid());
        s
    }

    #[test]
    fn transfer_plan_survives_each_handoff_and_rejects_unscoped_files() {
        let plan = round_trip(&sample_plan());
        assert_eq!(plan.remaining.len(), 2);
        let mut old = serde_json::to_value(&plan).unwrap();
        old.as_object_mut().unwrap().remove("owner");
        assert!(serde_json::from_value::<Saved>(old).is_err());
        let row = plan.summary("job");
        assert!(row.contains(&Source::Playlist("A".repeat(22))));
        assert!(row.contains(&Source::Playlist("B".repeat(22))));
        assert!(row.contains(&Source::Liked));
        assert!(!row.contains(&Source::Playlist("C".repeat(22))));
        let mut other = row.owner.clone();
        other.youtube.1 = "another channel".into();
        assert_ne!(other, row.owner);
        other = row.owner.clone();
        other.spotify = None;
        assert_ne!(other, row.owner);
        let second = round_trip(&Saved::next(plan.owner, false, &plan.remaining).unwrap());
        assert_eq!(second.key, "B".repeat(22));
        assert_eq!(second.remaining.len(), 1);
        let last = round_trip(&Saved::next(second.owner, false, &second.remaining).unwrap());
        assert_eq!(last.key, "liked");
        assert!(Saved::next(last.owner, false, &last.remaining).is_none());
    }

    #[test]
    fn a_partial_review_keeps_manual_skipped_and_unresolved_choices_separate() {
        let mut saved = sample_plan();
        saved.tracks = vec![track("song", &["artist"]); 3];
        saved.results = vec![Search::Missing; 3];
        let doubts = [Some(Decision::Pick(0)), Some(Decision::Skip), None].into_iter().enumerate()
            .map(|(index, decision)| Doubt {
                index, decision, candidates: vec![hit("Manual", "Artist")], videos: vec![false], loading: false,
            }).collect::<Vec<_>>();
        apply_decisions(&mut saved.results, &mut saved.confirmed, &doubts);
        let resumed = round_trip(&saved);
        assert!(!resumed.reviewed);
        assert_eq!(resumed.confirmed, [0, 1]);
        assert_eq!(resumed.results[0].track().unwrap().title, "Manual");
        assert!(matches!(resumed.results[1], Search::Skipped));
        assert!(matches!(resumed.results[2], Search::Missing));
    }

    #[test]
    fn failed_checkpoint_after_creation_keeps_an_uncertain_marker_until_retry() {
        let dir = std::env::temp_dir().join(format!("umbra-transfer-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.json");
        let mut s = sample_plan();
        s.pending_create = true;
        s.write_to(&path).unwrap();
        s.pending_create = false;
        s.created.push("original-id".into());
        let blocked = path.with_extension("json.tmp");
        std::fs::create_dir(&blocked).unwrap();
        assert!(s.write_to(&path).is_err());
        let load = || serde_json::from_slice::<Saved>(&std::fs::read(&path).unwrap()).unwrap();
        assert!(load().summary("test").uncertain);
        std::fs::remove_dir(blocked).unwrap();
        s.write_to(&path).unwrap();
        let resumed = load();
        assert!(!resumed.pending_create);
        assert_eq!(resumed.created, ["original-id"]);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn ranking() {
        let pick = |t: &Track, hits: Vec<YtTrack>| best(&hits, t).unwrap().0.id;
        // Another song by the same artist on top.
        let t = track("One Dance", &["Drake", "Wizkid", "Kyla"]);
        assert_eq!(pick(&t, vec![hit("Passionfruit", "Drake"), hit("One Dance", "Drake, Wizkid & Kyla")]), "One Dance");
        // A cover or edit by someone else.
        let t = track("No Lie", &["Sean Paul", "Dua Lipa"]);
        assert_eq!(pick(&t, vec![hit("No Lie (Relax Edit)", "Release"), hit("No Lie", "Sean Paul & Dua Lipa")]), "No Lie");
        // Ties go to YouTube's own order.
        let t = track("Numb", &["Linkin Park"]);
        let (a, mut b) = (hit("Numb", "Linkin Park"), hit("Numb", "Linkin Park"));
        b.id = "second".into();
        assert_eq!(pick(&t, vec![a, b]), "Numb");
        // Only a different song by the same artist: picked, but flagged for review.
        let t = track("Chimp", &["Juice WRLD"]);
        assert!(!best(&[hit("Lucid Dreams", "Juice WRLD")], &t).unwrap().1);
        assert!(best(&[hit("Chimp", "Juice WRLD")], &t).unwrap().1);
        // Original-script titles with the romanized one after a dash, and "&" for "and".
        assert!(best(&[hit("死ぬのがいいわ - Shinunoga E-Wa", "Fujii Kaze")], &track("Shinunoga E-Wa", &["Fujii Kaze"])).unwrap().1);
        let t = track("Silk & Cologne (EI8HT & Offset) - Spider-Verse Remix", &["EI8HT", "Offset"]);
        assert!(best(&[hit("Silk and Cologne (Spider-Verse Remix)", "EI8HT & Offset")], &t).unwrap().1);
    }

    fn timed(mut h: YtTrack, id: &str, secs: u32) -> YtTrack {
        h.id = id.into();
        h.duration = Some(secs);
        h
    }

    fn track_of(name: &str, artists: &[&str], secs: u32) -> Track {
        Track { duration: Some(secs), ..track(name, artists) }
    }

    #[test]
    fn ranking_with_lengths() {
        let pick = |t: &Track, hits: Vec<YtTrack>| best(&hits, t).map(|(h, sure)| (h.id, sure)).unwrap();
        // The 1967 single, not a 4:35 compilation recording or a smooth-jazz cover.
        let t = track_of("Respect", &["Aretha Franklin"], 147);
        let hits = vec![timed(hit("Respect", "Aretha Franklin"), "long", 275), timed(hit("Respect", "Smooth Jazz All Stars"), "cover", 180), timed(hit("Respect (Mono)", "Aretha Franklin"), "mono", 146)];
        assert_eq!(pick(&t, hits), ("mono".into(), true));
        // Only a recording of a very different length: picked, but flagged.
        assert!(!best(&[timed(hit("Respect", "Aretha Franklin"), "long", 275)], &t).unwrap().1);
        // A spelling a letter off by the right artist beats the exact title by someone else.
        let t = track_of("Mas Que Nada", &["Sergio Mendes & Brasil '66"], 159);
        let hits = vec![timed(hit("Mas Que Nada", "Styline, Raul Mendes"), "styline", 275), timed(hit("Mais Que Nada", "Sergio Mendes & Brasil '66"), "real", 159)];
        assert_eq!(pick(&t, hits), ("real".into(), true));
        // Accents: "RŮDE" is "Rude.".
        assert!(best(&[hit("Loneliness", "Rude.")], &track("Loneliness", &["RŮDE"])).unwrap().1);
        // The artist in another script, with the same length.
        let t = track_of("夜空のイヤリング", &["Junko Yagami"], 238);
        assert_eq!(pick(&t, vec![timed(hit("夜空のイヤリング", "八神純子"), "a", 239)]), ("a".into(), true));
        // ...but not someone else's song of the same name and length in the same script.
        let t = track_of("Come To Me", &["ITSA THEIS"], 250);
        assert!(!pick(&t, vec![timed(hit("Come To Me", "itsnottheis"), "a", 251)]).1);
        // A cover with the English title vs the artist's own "原題 - English title".
        let t = track_of("Fleeting Lullaby", &["Ado"], 173);
        let hits = vec![timed(hit("Fleeting Lullaby (from \"One Piece Film: Red\")", "AmaLee"), "cover", 173), timed(hit("ウタカタララバイ - Fleeting Lullaby", "Ado"), "ado", 174)];
        assert_eq!(pick(&t, hits), ("ado".into(), true));
        // The remix Spotify names, not the original.
        let t = track_of("You're My Angel - Hypnose Remix Edit", &["Styles & Breeze", "Hypnose"], 170);
        let hits = vec![timed(hit("You're My Angel", "Styles & Breeze"), "orig", 315), timed(hit("You're My Angel (Hypnose Remix Edit)", "Styles & Breeze"), "remix", 171)];
        assert_eq!(pick(&t, hits), ("remix".into(), true));
        // A length alone doesn't make an unrelated song likelier than the artist's others.
        let t = track_of("Friends Die", &["F1guss"], 205);
        let hits = vec![timed(hit("Burn", "F1guss"), "same artist", 218), timed(hit("Stolen", "ABress"), "same length", 205)];
        assert_eq!(pick(&t, hits), ("same artist".into(), false));
    }

    #[test]
    fn bracketed_titles_and_groups() {
        assert_eq!(base_title("(Sittin' On) the Dock of the Bay"), "sittinonthedockofthebay");
        assert_eq!(base_title("(Love Is Like A) Heat Wave (Mono) - 2005 Remaster"), "loveislikeaheatwave");
        assert_eq!(base_title("Respect (Mono)"), "respect");
        assert!(best(&[hit("I Left My Heart in San Francisco", "Tony Bennett")], &track("(I Left My Heart) In San Francisco", &["Tony Bennett"])).unwrap().1);
        assert!(best(&[hit("Wonderful World", "Sam Cooke")], &track("(What A) Wonderful World", &["Sam Cooke"])).unwrap().1);
        assert!(best(&[hit("Who's Lovin' You", "Jackson 5")], &track("Who's Lovin' You", &["The Jackson 5"])).unwrap().1);
        assert!(best(&[hit("The Tracks of My Tears", "The Miracles")], &track("The Tracks Of My Tears", &["Smokey Robinson & The Miracles"])).unwrap().1);
        assert!(best(&[hit("A Natural Woman", "Aretha Frankiln")], &track("A Natural Woman", &["Aretha Franklin"])).unwrap().1);
        // Someone else whose name is in the group's isn't the group.
        assert!(!best(&[hit("Black Magic Woman", "Madeaux")], &track("Black Magic Woman", &["Santana"])).unwrap().1);
        assert!(!best(&[hit("Found a Way", "Drake")], &track("Found a Way", &["Drake Bell"])).unwrap().1);
    }

    #[test]
    fn near_titles() {
        assert!(similar("masquenada", "maisquenada"));
        assert!(!similar("loveme", "loveyou"));
        assert!(!similar("numb", "numa"));
    }

    #[test]
    fn plain_queries() {
        assert_eq!(queries(&track("GO (feat. Juice WRLD)", &["The Kid LAROI", "Juice WRLD"]))[0], "GO The Kid LAROI");
        assert_eq!(queries(&track("Drunk And Nasty (feat. Sharc)", &["Pi'erre Bourne", "Sharc"]))[0], "Drunk And Nasty Pi'erre Bourne");
        assert_eq!(queries(&track("Numb", &["Linkin Park"])), vec!["Numb Linkin Park"]);
        assert_eq!(plain_title("Wonderwall - Remastered"), "Wonderwall");
        assert_eq!(plain_title("(What's the Story) Morning Glory?"), "(What's the Story) Morning Glory?");
    }

    #[test]
    fn likes_playlists() {
        for name in ["Liked Songs", "likes", " Likes ", "LIKED SONGS"] {
            assert!(is_likes(name), "{name}");
        }
        for name in ["Liked Songs 2", "Vibe", "My likes mix", "Liked Music"] {
            assert!(!is_likes(name), "{name}");
        }
    }
}

#[cfg(test)]
mod live {
    /// A signed-in session's health: the validity check the app signs out on, a signed-in
    /// request, a cookie rotation, then both again.
    /// `YTM_DATA_DIR=<profile> cargo test --release -- --ignored session_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn session_live() {
        let dir = std::path::PathBuf::from(std::env::var("YTM_DATA_DIR").unwrap());
        let api = crate::ytmapi::Api::new(&dir);
        let a = api.account().expect("no session in the vault");
        let names = |c: &str| c.split(';').filter_map(|kv| kv.trim().split_once('=').map(|(k, _)| k.to_owned())).collect::<Vec<_>>().join(",");
        println!("cookies: {}", names(&a.cookie));
        for round in 0..2 {
            let a = api.account().unwrap();
            match api.session_from_cookie(&a.cookie).await {
                Ok(_) => println!("[{round}] youtube.com check: signed in"),
                Err(e) => println!("[{round}] youtube.com check: {e:#}"),
            }
            match api.call("browse", serde_json::json!({"browseId": "FEmusic_liked_playlists"}), true).await {
                Ok(v) => println!("[{round}] signed-in browse: logged_out={}", crate::ytmapi::logged_out(&v)),
                Err(e) => println!("[{round}] signed-in browse: {e:#}"),
            }
            if round == 0 {
                match api.rotate().await {
                    Ok(()) => println!("rotate: ok; cookies now {}", names(&api.account().unwrap().cookie)),
                    Err(e) => println!("rotate: {e:#}"),
                }
            }
        }
    }

    /// The bulk paths end to end on a test account: searches the way a transfer does,
    /// likes everything found the way a selection or transfer does, then unlikes it all,
    /// checking Liked Music after each and timing them.
    /// `YTM_DATA_DIR=<test profile> cargo test --release -- --ignored bulk_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn bulk_live() {
        use futures_util::{StreamExt, stream};
        use std::time::Instant;
        let _ = env_logger::builder().filter_level(log::LevelFilter::Warn).filter_module("umbra_music::ytmapi", log::LevelFilter::Info).try_init();
        let dir = std::path::PathBuf::from(std::env::var("YTM_DATA_DIR").unwrap());
        let api = crate::ytmapi::Api::new(&dir);
        assert!(api.account().is_some(), "no session in the vault");
        let n: usize = std::env::var("YTM_BULK_N").ok().and_then(|v| v.parse().ok()).unwrap_or(150);
        async fn listed(api: &crate::ytmapi::Api) -> std::collections::HashSet<String> {
            crate::ytm::playlist(api, "LM", true, None).await.map(|p| p.tracks.into_iter().map(|t| t.id).collect()).unwrap_or_default()
        }

        // Songs to work with, from a few searches.
        let mut tracks: Vec<super::Track> = Vec::new();
        for q in ["drake", "taylor swift", "the weeknd", "kendrick lamar", "billie eilish", "travis scott", "sza", "bad bunny", "doja cat", "post malone", "ariana grande", "frank ocean", "tyler the creator", "lana del rey", "j cole"] {
            for t in crate::ytm::search_songs(&api, q, false).await.unwrap_or_default() {
                if tracks.len() < n && !tracks.iter().any(|x| x.name == t.title) {
                    tracks.push(super::Track { name: t.title.clone(), artists: t.artists.iter().map(|a| a.name.clone()).collect(), local: false, art: None, duration: None, uri: None });
                }
            }
        }
        println!("{} songs to search", tracks.len());

        // Search as a transfer does: SEARCHES songs at once.
        let t = Instant::now();
        let found: Vec<String> = stream::iter(tracks.iter())
            .map(|tr| super::search_song(&api, tr))
            .buffer_unordered(super::SEARCHES)
            .filter_map(|r| async move { r.ok().flatten().map(|(t, _)| t.id) })
            .collect()
            .await;
        let mut ids: Vec<String> = Vec::new();
        for id in found {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        println!("search: {} found of {} in {:.1}s ({:.2} s/song), paused now: {}", ids.len(), tracks.len(), t.elapsed().as_secs_f32(), t.elapsed().as_secs_f32() / tracks.len().max(1) as f32, api.limited());

        let before = listed(&api).await.len();
        let t = Instant::now();
        let (done, failed, _) = crate::backend::like_many(&api, ids.clone(), true, api.epoch(), &Default::default(), |_, _| {}).await;
        let now = listed(&api).await;
        let have = ids.iter().filter(|id| now.contains(*id)).count();
        println!("like: {} taken, {} refused in {:.1}s ({:.2} s/song); Liked Music {} -> {}, {have} of {} listed", done.len(), failed.len(), t.elapsed().as_secs_f32(), t.elapsed().as_secs_f32() / ids.len().max(1) as f32, before, now.len(), ids.len());

        let t = Instant::now();
        let (done, failed, _) = crate::backend::like_many(&api, ids.clone(), false, api.epoch(), &Default::default(), |_, _| {}).await;
        let now = listed(&api).await;
        let left = ids.iter().filter(|id| now.contains(*id)).count();
        println!("unlike: {} taken, {} refused in {:.1}s ({:.2} s/song); Liked Music now {}, {left} of {} still listed", done.len(), failed.len(), t.elapsed().as_secs_f32(), t.elapsed().as_secs_f32() / ids.len().max(1) as f32, now.len(), ids.len());
    }

    /// Unlikes everything in Liked Music the way a selection does, and checks.
    /// `YTM_DATA_DIR=<test profile> cargo test --release -- --ignored unlike_all_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn unlike_all_live() {
        let dir = std::path::PathBuf::from(std::env::var("YTM_DATA_DIR").unwrap());
        let api = crate::ytmapi::Api::new(&dir);
        let ids: Vec<String> = crate::ytm::playlist(&api, "LM", true, None).await.unwrap().tracks.into_iter().map(|t| t.id).collect();
        let t = std::time::Instant::now();
        let (done, failed, _) = crate::backend::like_many(&api, ids.clone(), false, api.epoch(), &Default::default(), |_, _| {}).await;
        let left = crate::ytm::playlist(&api, "LM", true, None).await.map(|p| p.tracks.len()).unwrap_or(usize::MAX);
        println!("unlike all: {} listed, {} taken, {} refused in {:.1}s; Liked Music now lists {left}", ids.len(), done.len(), failed.len(), t.elapsed().as_secs_f32());
    }

    /// Read-only, signed out: how often YouTube Music refuses searches sent as the app sends
    /// them against ones with a browser's headers, alternating, from this connection.
    /// `cargo test --release -- --ignored refusals_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn refusals_live() {
        let dir = std::env::temp_dir().join("umbra-music-refusals-test");
        let api = crate::ytmapi::Api::new(&dir);
        let visitor = api.visitor_data(false).await.unwrap();
        let http = crate::proxy::http();
        let queries = ["drake", "sza", "adele", "queen", "abba", "eminem", "rihanna", "beyonce", "coldplay", "muse"];
        let (mut ours, mut browser) = ((0, 0), (0, 0));
        for i in 0..40 {
            let q = format!("{} {}", queries[i % queries.len()], i);
            let body = serde_json::json!({"query": q, "context": {"client": {"clientName": "WEB_REMIX", "clientVersion": "1.20261027.10.00", "hl": "en", "gl": "US", "visitorData": visitor}}});
            let as_app = i % 2 == 0;
            let mut req = http.post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false").json(&body).header("Origin", "https://music.youtube.com").header("X-Goog-Visitor-Id", &visitor);
            req = if as_app {
                req.header("User-Agent", crate::webmusic::UA).header("X-Origin", "https://music.youtube.com").header("Referer", "https://music.youtube.com").header("X-YouTube-Client-Name", "67").header("X-YouTube-Client-Version", "1.20261027.10.00").header("Cookie", "SOCS=CAISAiAD")
            } else {
                req.header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0")
                    .header("Accept-Language", "en-US,en;q=0.5")
                    .header("Referer", "https://music.youtube.com/")
                    .header("X-Goog-Api-Format-Version", "1")
                    .header("X-YouTube-Client-Name", "67")
                    .header("X-YouTube-Client-Version", "1.20261027.10.00")
                    .header("Cookie", "SOCS=CAISAiAD")
            };
            let status = req.send().await.map(|r| r.status().as_u16()).unwrap_or(0);
            let slot = if as_app { &mut ours } else { &mut browser };
            slot.0 += 1;
            if status == 403 {
                slot.1 += 1;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        println!("as the app: {} of {} refused; as a browser: {} of {} refused", ours.1, ours.0, browser.1, browser.0);
    }

    /// Read-only, signed out: matches songs from a saved transfer the way a transfer's
    /// first pass does, and times it. `YTM_MATCH_N` songs (200) after `YTM_MATCH_SKIP` (0),
    /// `YTM_CONC` at once (`SEARCHES`).
    /// `YTM_SAVED=<transfers/x.json> cargo test --release -- --ignored match_speed_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn match_speed_live() {
        use futures_util::{StreamExt, stream};
        let file = std::env::var("YTM_SAVED").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let n: usize = std::env::var("YTM_MATCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
        let tracks: Vec<super::Track> = serde_json::from_value(v["tracks"].clone()).unwrap();
        let tracks: Vec<super::Track> = tracks.into_iter().filter(|t| !t.local).skip(std::env::var("YTM_MATCH_SKIP").ok().and_then(|v| v.parse().ok()).unwrap_or(0)).take(n).collect();
        let _ = env_logger::builder().filter_level(log::LevelFilter::Warn).filter_module("umbra_music::ytmapi", log::LevelFilter::Info).is_test(false).try_init();
        let api = crate::ytmapi::Api::new(&std::env::temp_dir().join("umbra-music-match-speed"));
        assert!(api.account().is_none());
        let t0 = std::time::Instant::now();
        let results: Vec<_> = stream::iter(tracks.iter()).map(|t| super::search_song(&api, t)).buffer_unordered(std::env::var("YTM_CONC").ok().and_then(|v| v.parse().ok()).unwrap_or(super::SEARCHES)).collect().await;
        let sure = results.iter().filter(|r| matches!(r, Ok(Some((_, true))))).count();
        let unsure = results.iter().filter(|r| matches!(r, Ok(Some((_, false))) | Ok(None))).count();
        let failed = results.iter().filter(|r| r.is_err()).count();
        let secs = t0.elapsed().as_secs_f32();
        println!("{} songs in {secs:.1}s ({:.2} s/song): {sure} sure, {unsure} not sure (these get one signed-in search), {failed} failed", tracks.len(), secs / tracks.len() as f32);
    }

    /// Read-only, signed out: artist thumbnail links from a search.
    /// `cargo test --release -- --ignored artist_thumbs_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn artist_thumbs_live() {
        let dir = std::env::temp_dir().join("umbra-music-thumbs-test");
        let api = crate::ytmapi::Api::new(&dir);
        for c in crate::ytm::search_cards(&api, "drake", crate::ytm::Filter::Artists, false).await.unwrap().iter().take(5) {
            println!("{}: {:?}", c.title, c.thumbs.iter().map(|t| format!("{}x{} {}", t.width, t.height, t.url)).collect::<Vec<_>>());
        }
    }

    /// Read-only: what music.youtube.com does from a Liked Music row's menu and like button.
    /// `YTM_DATA_DIR=<profile> cargo test --release -- --ignored liked_menu_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn liked_menu_live() {
        let dir = std::path::PathBuf::from(std::env::var("YTM_DATA_DIR").unwrap());
        let api = crate::ytmapi::Api::new(&dir);
        assert!(api.account().is_some(), "no session in the vault");
        let v = api.call("browse", serde_json::json!({ "browseId": "VLLM" }), true).await.unwrap();
        let shelf = &v["contents"]["twoColumnBrowseResultsRenderer"]["secondaryContents"]["sectionListRenderer"]["contents"][0];
        let shelf = if shelf["musicPlaylistShelfRenderer"].is_null() { &shelf["musicShelfRenderer"] } else { &shelf["musicPlaylistShelfRenderer"] };
        let row = &shelf["contents"][0]["musicResponsiveListItemRenderer"];
        println!("playlistItemData: {}", row["playlistItemData"]);
        for item in row["menu"]["menuRenderer"]["items"].as_array().into_iter().flatten() {
            let (kind, r) = item.as_object().and_then(|o| o.iter().next()).unwrap();
            let text = r["text"]["runs"][0]["text"].as_str().unwrap_or("?");
            let ep = if r["serviceEndpoint"].is_null() { &r["navigationEndpoint"] } else { &r["serviceEndpoint"] };
            println!("{kind} {text:?}: {}", serde_json::to_string(ep).unwrap().chars().take(400).collect::<String>());
        }
        for b in row["menu"]["menuRenderer"]["topLevelButtons"].as_array().into_iter().flatten() {
            println!("top button: {}", serde_json::to_string(b).unwrap().chars().take(600).collect::<String>());
        }
    }

    /// On a test account: likes songs from a radio, then takes them out of Liked Music three
    /// ways, 20 each (fast unlikes, one playlist edit, unlikes 400 ms apart), and watches
    /// what Liked Music lists after each.
    /// `YTM_DATA_DIR=<test profile> cargo test --release -- --ignored removal_methods_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn removal_methods_live() {
        use std::time::{Duration, Instant};
        let dir = std::path::PathBuf::from(std::env::var("YTM_DATA_DIR").unwrap());
        let api = crate::ytmapi::Api::new(&dir);
        assert!(api.account().is_some(), "no session in the vault");
        async fn liked(api: &crate::ytmapi::Api) -> crate::backend::Collection {
            crate::ytm::playlist(api, "LM", true, None).await.unwrap()
        }
        async fn watch(api: &crate::ytmapi::Api, ids: &[String], t: Instant) {
            for _ in 0..8 {
                tokio::time::sleep(Duration::from_secs(4)).await;
                let now: Vec<String> = liked(api).await.tracks.into_iter().map(|t| t.id).collect();
                let left = ids.iter().filter(|id| now.contains(id)).count();
                println!("  {:>5.1}s: {left} of {} still listed (Liked Music lists {})", t.elapsed().as_secs_f32(), ids.len(), now.len());
                if left == 0 {
                    return;
                }
            }
        }
        let mut songs: Vec<String> = Vec::new();
        for q in ["drake", "taylor swift", "the weeknd", "kendrick lamar", "billie eilish", "travis scott"] {
            for t in crate::ytm::search_songs(&api, q, true).await.unwrap() {
                if !songs.contains(&t.id) {
                    songs.push(t.id);
                }
            }
        }
        songs.truncate(60);
        println!("liking {} songs, 500 ms apart", songs.len());
        for id in songs.iter().rev() {
            crate::ytm::set_like(&api, id, true).await.unwrap();
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let t = Instant::now();
        watch(&api, &[], t).await;
        for _ in 0..8 {
            let now: Vec<String> = liked(&api).await.tracks.into_iter().map(|t| t.id).collect();
            let have = songs.iter().filter(|id| now.contains(id)).count();
            println!("  {:>5.1}s: {have} of {} liked songs listed", t.elapsed().as_secs_f32(), songs.len());
            if have == songs.len() {
                break;
            }
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
        let lm = liked(&api).await;
        let set_of = |id: &str| lm.tracks.iter().position(|t| t.id == id).and_then(|i| lm.set_ids[i].clone());
        let (a, rest) = songs.split_at(20.min(songs.len()));
        let (b, c) = rest.split_at(20.min(rest.len()));

        println!("A: {} unlikes, no gap", a.len());
        let t = Instant::now();
        for id in a {
            if let Err(e) = crate::ytm::set_like(&api, id, false).await {
                println!("  unlike {id}: {e:#}");
            }
        }
        println!("  sent in {:.1}s", t.elapsed().as_secs_f32());
        watch(&api, a, t).await;

        let items: Vec<(String, String)> = b.iter().filter_map(|id| Some((id.clone(), set_of(id)?))).collect();
        println!("B: one Liked Music edit removing {} ({} had entry ids)", b.len(), items.len());
        let t = Instant::now();
        match crate::ytm::remove_videos(&api, "LM", &items).await {
            Ok(()) => println!("  edit taken in {:.1}s", t.elapsed().as_secs_f32()),
            Err(e) => println!("  edit: {e:#}"),
        }
        watch(&api, b, t).await;

        println!("C: {} unlikes, 400 ms apart", c.len());
        let t = Instant::now();
        for id in c {
            if let Err(e) = crate::ytm::set_like(&api, id, false).await {
                println!("  unlike {id}: {e:#}");
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        println!("  sent in {:.1}s", t.elapsed().as_secs_f32());
        watch(&api, c, t).await;
    }

    /// How YouTube Music takes a run of unlikes: unlikes the newest `YTM_LAG_N` liked songs
    /// `YTM_LAG_GAP` ms apart, watches Liked Music, then likes them again oldest first so
    /// the order is as before.
    /// `YTM_DATA_DIR=<profile> cargo test --release -- --ignored unlike_lag_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn unlike_lag_live() {
        use std::time::{Duration, Instant};
        let dir = std::path::PathBuf::from(std::env::var("YTM_DATA_DIR").unwrap());
        let api = crate::ytmapi::Api::new(&dir);
        assert!(api.account().is_some(), "no session in the vault");
        let n: usize = std::env::var("YTM_LAG_N").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
        let gap = Duration::from_millis(std::env::var("YTM_LAG_GAP").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
        async fn listed(api: &crate::ytmapi::Api) -> anyhow::Result<Vec<String>> {
            Ok(crate::ytm::playlist(api, "LM", true, None).await?.tracks.into_iter().map(|t| t.id).collect())
        }
        // YTM_LAG_MODE=edit: one edit of the Liked Music playlist taking the entries out.
        let edit = std::env::var("YTM_LAG_MODE").is_ok_and(|m| m == "edit");
        let lm = crate::ytm::playlist(&api, "LM", true, None).await.unwrap();
        let before: Vec<String> = lm.tracks.iter().map(|t| t.id.clone()).collect();
        let pick: Vec<String> = before.iter().take(n).cloned().collect();
        let sets: Vec<(String, String)> = lm.tracks.iter().zip(&lm.set_ids).take(n).filter_map(|(t, s)| Some((t.id.clone(), s.clone()?))).collect();
        println!("Liked Music lists {}; {} of the newest {n} have entry ids", before.len(), sets.len());
        let t = Instant::now();
        if edit {
            println!("one playlist edit removing {}", sets.len());
            if let Err(e) = crate::ytm::remove_videos(&api, "LM", &sets).await {
                println!("edit: {e:#}");
            }
        } else {
            println!("unliking one by one, {gap:?} apart");
            for id in &pick {
                if let Err(e) = crate::ytm::set_like(&api, id, false).await {
                    println!("unlike {id}: {e:#}");
                }
                tokio::time::sleep(gap).await;
            }
        }
        println!("{:?}: all sent", t.elapsed());
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_secs(5)).await;
            match listed(&api).await {
                Ok(now) => {
                    let left = pick.iter().filter(|id| now.contains(id)).count();
                    println!("{:?}: Liked Music lists {}, {left} of the {n} still in it", t.elapsed(), now.len());
                    if left == 0 {
                        break;
                    }
                }
                Err(e) => println!("{:?}: reading Liked Music: {e:#}", t.elapsed()),
            }
        }
        // Back as they were: oldest first, so the newest ends up on top again.
        for id in pick.iter().rev() {
            if let Err(e) = crate::ytm::set_like(&api, id, true).await {
                println!("like {id}: {e:#}");
            }
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if let Ok(now) = listed(&api).await {
                let top: Vec<String> = now.iter().take(n).cloned().collect();
                println!("restore: top {n} match before: {}, listed {}", top == pick, now.len());
                if top == pick {
                    break;
                }
            }
        }
    }

    /// The songs that came back doubtful with the old query: `cargo test --release -- --ignored matching_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn matching_live() {
        let dir = directories::ProjectDirs::from("", "", "umbra-music").unwrap().data_dir().to_path_buf();
        let api = crate::ytmapi::Api::new(&dir);
        assert!(api.account().is_some(), "not signed in");
        let songs: &[(&str, &[&str])] = &[
            ("GO (feat. Juice WRLD)", &["The Kid LAROI", "Juice WRLD"]),
            ("Drunk And Nasty (feat. Sharc)", &["Pi'erre Bourne", "Sharc"]),
            ("Miss The Rage (feat. Playboi Carti)", &["Trippie Redd", "Playboi Carti"]),
            ("Nuketown (feat. Juice WRLD)", &["Ski Mask The Slump God", "Juice WRLD"]),
            ("One Dance", &["Drake", "Wizkid", "Kyla"]),
            ("Shinunoga E-Wa", &["Fujii Kaze"]),
        ];
        let mut sure = 0;
        for (name, artists) in songs {
            let t = super::Track { name: name.to_string(), artists: artists.iter().map(|a| a.to_string()).collect(), local: false, art: None, duration: None, uri: None };
            let r = super::search_song(&api, &t).await.unwrap();
            println!("{name} -> {:?}", r.as_ref().map(|(h, s)| (h.title.clone(), h.artist_line(), *s)));
            sure += r.is_some_and(|(_, s)| s) as usize;
        }
        assert_eq!(sure, songs.len());
    }

    /// `YTM_DATA_DIR=<profile> cargo test --release -- --ignored liked_music_live --nocapture`
    #[tokio::test]
    #[ignore]
    async fn liked_music_live() {
        let dir = std::path::PathBuf::from(std::env::var("YTM_DATA_DIR").unwrap());
        let api = crate::ytmapi::Api::new(&dir);
        assert!(api.account().is_some(), "no session in the vault");
        for limit in [100, 1000, 20_000] {
            let t = std::time::Instant::now();
            match crate::ytm::playlist(&api, "LM", true, Some(limit)).await {
                Ok(p) => println!("limit {limit}: {} tracks in {:?}", p.tracks.len(), t.elapsed()),
                Err(e) => println!("limit {limit}: {e:#}"),
            }
        }
    }
}

#[cfg(test)]
impl Transfer {
    /// An offline checkpoint for rendering the recovery prompts without touching a file.
    pub(crate) fn stage_checkpoint(&self, api: &Api, entry: &spotify::Entry) -> Resumable {
        let row = Resumable {
            source: entry.source.clone(), name: entry.name.clone(), dest: Dest::Playlist(entry.name.clone()),
            searched: 5, total: entry.count.unwrap(), sync: true, owner: self.owner(api).unwrap(),
            ..Resumable::sample()
        };
        *self.saved.lock().unwrap() = vec![row.clone()];
        row
    }
}

#[cfg(test)]
impl Job {
    /// The same state the worker publishes, without starting a worker or writing progress.
    pub(crate) fn staged(row: &Resumable, tracks: Vec<Track>, results: Vec<Search>) -> Self {
        assert_eq!(row.total, tracks.len());
        assert_eq!(row.total, results.len());
        Self {
            source: row.source.clone(), name: row.name.clone(), dest: row.dest.clone(),
            phase: Phase::Searching, read: (row.total, row.total), read_secs: None,
            tracks, results, not_songs: 0, search_started: None, doubts: vec![], saving: (0, 0),
            redo: None, waiting: false, summary: None, paused: false, started: Instant::now(),
            created: vec![], added: 0, liked: 0, reviewed: false, art: None, sync: row.sync,
            review: false, link_songs: vec![], owner: row.owner.clone(), file: row.file.clone(),
            remaining: vec![], confirmed: vec![], pending_create: false, storage_full: false, revision: 0,
        }
    }
}
