//! Spotify's playlists opened and played like YouTube Music's own. Spotify gives the songs'
//! names; each is looked up on YouTube Music as the list comes in, and what was found is
//! kept, so a list opened again is there at once. Nothing is copied to either account.
//!
//! Such a list has an id of its own (see [`id`]), which `ytm::playlist_start` hands over
//! here: its page, Play, the queue and downloads don't know the difference.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use futures_util::{StreamExt, stream};

use super::spotify::{Client, Entry, Playlist, Source, Track};
use crate::backend::Collection;
use crate::model::{Card, Target, Thumb, Track as YtTrack};
use crate::ytmapi::Api;

const PREFIX: &str = "spotify-";
/// Songs looked up before a list first shows, and for each part after: few enough to start
/// playing within a few seconds.
const FIRST: usize = 16;
const NEXT: usize = 48;
/// A list read this lately isn't read again for the rest of its songs.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// Spotify's access token lasts an hour.
const CLIENT_LIFE: Duration = Duration::from_secs(45 * 60);
/// How often what was found is written while a long list comes in.
const SAVE_EVERY: Duration = Duration::from_secs(5);
const FOUND_FILE: &str = "spotify_songs.json";

/// The id a Spotify list goes by in the app.
pub fn id(source: &Source) -> String {
    format!("{PREFIX}{}", source.key())
}

pub fn is(id: &str) -> bool {
    id.starts_with(PREFIX)
}

fn source(id: &str) -> Option<Source> {
    match id.strip_prefix(PREFIX)? {
        "liked" => Some(Source::Liked),
        key => Some(Source::Playlist(key.to_owned())),
    }
}

/// Its page on Spotify. None for Liked Songs, which only its owner can open.
pub fn url(id: &str) -> Option<String> {
    match source(id)? {
        Source::Playlist(key) => Some(format!("https://open.spotify.com/playlist/{key}")),
        Source::Liked => None,
    }
}

/// The library's playlists as cards.
pub fn cards(library: &[Entry]) -> Vec<Card> {
    library
        .iter()
        .map(|e| {
            let songs = e.count.map(|n| crate::tr!("status-songs", count = n as u64));
            let owner = Some(e.owner.clone()).filter(|o| !o.is_empty());
            Card {
                title: e.name.clone(),
                subtitle: owner.into_iter().chain(songs).collect::<Vec<_>>().join(" • "),
                thumbs: thumbs(e.art.as_deref()),
                target: Target::Playlist(id(&e.source)),
                round: false,
                links: Vec::new(),
                album: None,
            }
        })
        .collect()
}

fn thumbs(art: Option<&str>) -> Vec<Thumb> {
    art.map(|url| Thumb { url: url.to_owned(), width: 300, height: 300 }).into_iter().collect()
}

/// What was found on YouTube Music, by [`key`].
#[derive(Default)]
struct Found {
    songs: BTreeMap<String, YtTrack>,
    /// Looked for this session and not there.
    missing: HashSet<String>,
    loaded: bool,
    unsaved: bool,
    saved_at: Option<Instant>,
}

struct Shelf {
    data_dir: PathBuf,
    lists: Mutex<HashMap<String, (Instant, Arc<Playlist>)>>,
    found: Mutex<Found>,
    /// Since when, and for which sign-in.
    client: tokio::sync::Mutex<Option<(Instant, u64, Arc<Client>)>>,
    /// Bumped at every sign-in and out: a list read before isn't the new account's.
    epoch: std::sync::atomic::AtomicU64,
}

static SHELF: OnceLock<Shelf> = OnceLock::new();

pub(super) fn init(data_dir: &std::path::Path) {
    SHELF.get_or_init(|| Shelf {
        data_dir: data_dir.to_owned(),
        lists: Default::default(),
        found: Default::default(),
        client: Default::default(),
        epoch: Default::default(),
    });
}

/// Someone else signed in to Spotify, or nobody is: the last account's lists are gone.
pub(super) fn forget() {
    let Some(shelf) = SHELF.get() else { return };
    shelf.epoch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    shelf.lists.lock().unwrap().clear();
}

/// What tells a song from another: Spotify's own name for it, or its title and artists.
fn key(t: &Track) -> String {
    t.uri.clone().unwrap_or_else(|| format!("{}|{}", t.name.to_lowercase(), t.artist_line().to_lowercase()))
}

impl Shelf {
    fn epoch(&self) -> u64 {
        self.epoch.load(std::sync::atomic::Ordering::SeqCst)
    }

    async fn client(&self, epoch: u64) -> Result<Arc<Client>> {
        let mut kept = self.client.lock().await;
        if let Some((_, _, c)) = kept.as_ref().filter(|(at, of, _)| at.elapsed() < CLIENT_LIFE && *of == epoch) {
            return Ok(c.clone());
        }
        let cookie = crate::vault::get(super::VAULT, &self.data_dir).and_then(|b| String::from_utf8(b).ok());
        let client = Arc::new(Client::connect(cookie.as_deref(), &self.data_dir).await?);
        *kept = Some((Instant::now(), epoch, client.clone()));
        Ok(client)
    }

    /// The list as Spotify has it: read again, or as read a moment ago with `kept`.
    async fn read(&self, id: &str, kept: bool) -> Result<Arc<Playlist>> {
        if kept && let Some((_, list)) = self.lists.lock().unwrap().get(id).filter(|(at, _)| at.elapsed() < FRESH) {
            return Ok(list.clone());
        }
        let epoch = self.epoch();
        let client = self.client(epoch).await?;
        let list = match source(id).context("not a Spotify list")? {
            Source::Liked => client.liked(|_, _| {}).await?,
            Source::Playlist(key) => client.playlist(&key, |_, _| {}).await?,
        };
        let list = Arc::new(list);
        if self.epoch() == epoch {
            let mut lists = self.lists.lock().unwrap();
            lists.retain(|_, (at, _)| at.elapsed() < FRESH);
            lists.insert(id.to_owned(), (Instant::now(), list.clone()));
        }
        Ok(list)
    }

    fn with_found<T>(&self, f: impl FnOnce(&mut Found) -> T) -> T {
        let mut found = self.found.lock().unwrap();
        if !found.loaded {
            found.loaded = true;
            let kept = std::fs::read(self.data_dir.join(FOUND_FILE)).ok();
            found.songs = kept.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        }
        f(&mut found)
    }

    /// Writes what was found, when there's something new and (unless it's the `last` part) a
    /// moment has passed since.
    fn save(&self, last: bool) {
        let json = self.with_found(|f| {
            let due = f.unsaved && (last || f.saved_at.is_none_or(|at| at.elapsed() > SAVE_EVERY));
            if !due {
                return None;
            }
            (f.unsaved, f.saved_at) = (false, Some(Instant::now()));
            serde_json::to_vec(&f.songs).ok()
        });
        let Some(json) = json else { return };
        let (path, part) = (self.data_dir.join(FOUND_FILE), self.data_dir.join(format!("{FOUND_FILE}.part")));
        if let Err(e) = std::fs::write(&part, json).and_then(|()| std::fs::rename(&part, &path)) {
            log::warn!("spotify songs not saved: {e}");
        }
    }

    /// The songs of `list` from `from` on, up to `most` looked up at a time until some are
    /// found, and where the next part starts (None at the end). A song YouTube Music surely
    /// doesn't have is left out rather than swapped for one that only looks like it.
    async fn part(&self, api: &Api, list: &Playlist, mut from: usize, most: usize) -> Result<(Vec<YtTrack>, Option<usize>)> {
        let mut out = Vec::new();
        while out.is_empty() && from < list.tracks.len() {
            let songs = &list.tracks[from..(from + most).min(list.tracks.len())];
            let asks: Vec<_> = songs.iter().map(|t| self.find(api, t)).collect();
            let looked: Vec<Result<Option<YtTrack>>> = stream::iter(asks).buffered(super::CONCURRENCY).collect().await;
            // One refused is only left out for now; all of them, and there's no connection.
            if looked.iter().all(Result::is_err)
                && let Some(Err(e)) = looked.into_iter().next()
            {
                return Err(e);
            }
            out = self.matched(songs);
            from += songs.len();
        }
        let next = (from < list.tracks.len()).then_some(from);
        self.save(next.is_none());
        Ok((out, next))
    }

    fn matched(&self, songs: &[Track]) -> Vec<YtTrack> {
        self.with_found(|f| songs.iter().filter_map(|t| f.songs.get(&key(t)).cloned()).collect())
    }

    async fn find(&self, api: &Api, t: &Track) -> Result<Option<YtTrack>> {
        let key = key(t);
        let known = self.with_found(|f| f.songs.get(&key).cloned().map(Some).or_else(|| f.missing.contains(&key).then_some(None)));
        if let Some(known) = known {
            return Ok(known);
        }
        let song = super::search_song(api, t).await.inspect_err(|e| log::debug!("spotify song not looked up: {e:#}"))?.filter(|(_, sure)| *sure).map(|(song, _)| song);
        self.with_found(|f| match &song {
            Some(song) => {
                f.songs.insert(key, song.clone());
                f.unsaved = true;
            }
            None => {
                f.missing.insert(key);
            }
        });
        Ok(song)
    }
}

fn shelf() -> Result<&'static Shelf> {
    SHELF.get().context("Spotify isn't set up")
}

/// The list's header and first songs, and the token for the rest.
pub async fn start(api: &Api, id: &str, most: Option<usize>) -> Result<(Collection, Option<String>, usize)> {
    let shelf = shelf()?;
    let list = shelf.read(id, false).await?;
    let (tracks, next) = shelf.part(api, &list, 0, FIRST).await?;
    let c = Collection {
        id: id.to_owned(),
        is_album: false,
        save_id: None,
        mix: None,
        title: list.name.clone(),
        subtitle: "Spotify".to_owned(),
        artists: Vec::new(),
        description: None,
        thumbs: thumbs(list.art.as_deref()),
        album_credit_videos: Vec::new(),
        set_ids: vec![None; tracks.len()],
        count: Some(list.tracks.len() as u64),
        tracks,
        owned: false,
        sorts: Vec::new(),
        suggestions_token: None,
    };
    Ok((c, next.map(|n| token(id, n)), most.unwrap_or(usize::MAX)))
}

/// The next songs, for a token from [`start`] or from here.
pub async fn more(api: &Api, token: &str) -> Result<(Vec<YtTrack>, Vec<Option<String>>, Option<String>)> {
    let (id, from) = at(token).context("not a Spotify list")?;
    let shelf = shelf()?;
    let list = shelf.read(id, true).await?;
    let (tracks, next) = shelf.part(api, &list, from, NEXT).await?;
    Ok((tracks.clone(), vec![None; tracks.len()], next.map(|n| self::token(id, n))))
}

fn token(id: &str, from: usize) -> String {
    format!("{id}@{from}")
}

fn at(token: &str) -> Option<(&str, usize)> {
    let (id, from) = token.rsplit_once('@').filter(|(id, _)| is(id))?;
    Some((id, from.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(source: Source, owner: &str, count: Option<usize>) -> Entry {
        Entry { source, name: "Mix".into(), owner: owner.into(), count, art: Some("https://i.scdn.co/image/x".into()) }
    }

    #[test]
    fn a_list_keeps_its_name_in_the_app() {
        let key = "37i9dQZF1DXcBWIGoYBM5M";
        let list = Source::Playlist(key.into());
        assert_eq!(source(&id(&list)), Some(list.clone()));
        assert_eq!(source(&id(&Source::Liked)), Some(Source::Liked));
        assert_eq!(url(&id(&list)).as_deref(), Some("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"));
        assert_eq!(url(&id(&Source::Liked)), None);
        // YouTube Music's own aren't Spotify's.
        for yt in ["LM", "PLabc", "RDCLAK5uy_x", "VLPLabc", "MPLAUC123"] {
            assert!(!is(yt), "{yt}");
            assert_eq!(source(yt), None);
        }
        // Lists are kept in files by their id.
        assert!(!id(&list).contains([':', '/', '\\', '*', '?', '"', '<', '>', '|']));
    }

    #[test]
    fn the_rest_of_a_list_is_asked_for_where_it_stopped() {
        let id = id(&Source::Liked);
        assert_eq!(at(&token(&id, 64)), Some((id.as_str(), 64)));
        assert_eq!(at("4qmFsgLhARIkVkxQTA@12"), None);
        assert_eq!(at("spotify-liked"), None);
    }

    #[test]
    fn the_librarys_playlists_are_cards_that_open() {
        let cards = cards(&[entry(Source::Liked, "", Some(12)), entry(Source::Playlist("a".into()), "Mara", None)]);
        assert_eq!(cards[0].target, Target::Playlist("spotify-liked".into()));
        assert_eq!(cards[0].subtitle, crate::tr!("status-songs", count = 12u64));
        assert_eq!(cards[1].subtitle, "Mara");
        assert_eq!(cards[1].thumbs.len(), 1);
    }

    /// Reads a public list and plays it from YouTube Music, signed out of both.
    #[tokio::test]
    #[ignore = "asks Spotify and YouTube Music"]
    async fn a_public_list_live() {
        let dir = std::env::temp_dir().join(format!("umbra-music-listen-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        init(&dir);
        let api = Api::new(&dir);
        let id = id(&Source::Playlist("37i9dQZF1DXcBWIGoYBM5M".into()));
        let t0 = Instant::now();
        let (c, next, _) = start(&api, &id, None).await.unwrap();
        println!("{} ({:?} songs): first {} of {FIRST} in {:?}", c.title, c.count, c.tracks.len(), t0.elapsed());
        assert!(c.tracks.len() * 10 >= FIRST * 7, "too few found");
        let (more, _, _) = more(&api, &next.unwrap()).await.unwrap();
        println!("then {} of {NEXT} in {:?}", more.len(), t0.elapsed());
        let t1 = Instant::now();
        let (again, ..) = start(&api, &id, None).await.unwrap();
        println!("again: {} in {:?}", again.tracks.len(), t1.elapsed());
        assert_eq!(again.tracks.len(), c.tracks.len());
        std::fs::remove_dir_all(&dir).ok();
    }
}
