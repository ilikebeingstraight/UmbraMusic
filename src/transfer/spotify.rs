//! Spotify the way open.spotify.com's web player reads it (from spot2ytm, after SpotAPI's
//! `PublicPlaylist`): a TOTP-gated access token, a client token, and persisted GraphQL
//! queries.
//!
//! Anonymously it reads public playlists. Signed in it reads as that user: their library,
//! Liked Songs and private playlists, without a developer app or Premium. A sign-in is kept
//! as one line: what their own browser brought back (`APP`, see oauth.rs), or the `sp_dc`
//! cookie of the sign-in window.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::Engine;
use futures_util::{StreamExt, TryStreamExt, stream};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha1::Sha1;

use crate::oauth;
use crate::ytmapi::between;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const SECRETS_URL: &str = "https://code.thetadev.de/ThetaDev/spotify-secrets/raw/branch/main/secrets/secretDict.json";
/// Used when the secrets list can't be fetched (SpotAPI's fallback, version 61).
const FALLBACK_SECRET: (u32, &[u8]) = (
    61,
    &[44, 55, 47, 42, 70, 40, 34, 114, 76, 74, 50, 111, 120, 97, 75, 76, 94, 102, 43, 69, 49, 120, 118, 80, 64, 78],
);
/// Before what a sign-in with the listener's own browser is renewed with.
const APP: &str = "app:";
/// That sign-in, as Spotify's own desktop app and the open-source players do it.
const SIGN_IN: oauth::Service = oauth::Service {
    authorize: "https://accounts.spotify.com/authorize",
    token: "https://accounts.spotify.com/api/token",
    client: "65b708073fc0480ea92a077233ca87bd",
    scope: "user-read-private playlist-read-private playlist-read-collaborative user-library-read",
    path: "/login",
};
static ACCESS: std::sync::LazyLock<oauth::Keeper> = std::sync::LazyLock::new(Default::default);
/// The largest playlist page the pathfinder API serves.
const PAGE: usize = 343;
/// Liked Songs and the library come in smaller pages.
const LIBRARY_PAGE: usize = 50;
const CDN: &str = "https://open.spotifycdn.com/cdn/build/web-player/";
/// The persisted queries this reads, found in the web player's bundle.
const OPERATIONS: [&str; 7] = ["fetchPlaylist", "fetchLibraryTracks", "libraryV3", "profileAttributes", "home", "getAlbum", "queryArtistOverview"];
/// Where the query hashes are cached, so a new bundle (several MB) is read once per web-player release.
const HASH_CACHE: &str = "spotify_queries.json";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub name: String,
    pub artists: Vec<String>,
    /// A file from someone's computer, not a Spotify song: just a title and an artist.
    #[serde(default)]
    pub local: bool,
    /// Album art, about 64 px.
    #[serde(default)]
    pub art: Option<String>,
    /// Length in seconds, when Spotify gives one.
    #[serde(default)]
    pub duration: Option<u32>,
    /// `spotify:track:…` (`spotify:local:…` for a file), which tells one song from another
    /// when a synced playlist is read again.
    #[serde(default)]
    pub uri: Option<String>,
}

impl Track {
    pub fn artist_line(&self) -> String {
        self.artists.join(", ")
    }
}

pub struct Playlist {
    pub name: String,
    /// The cover, about 300 px (none for Liked Songs).
    pub art: Option<String>,
    pub tracks: Vec<Track>,
    /// Removed songs, podcast episodes and other items with no title or artist.
    pub skipped: usize,
    /// Of those, the ones that may be songs which couldn't be read; `None` when Spotify
    /// didn't send as many entries as it says there are.
    pub unread: Option<usize>,
}

/// What to transfer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Source {
    Playlist(String),
    /// The signed-in user's Liked Songs.
    Liked,
}

impl Source {
    /// An open.spotify.com playlist link, a `spotify:playlist:` URI, or a bare id.
    pub fn parse(link: &str) -> Result<Self> {
        let link = link.trim();
        if link.ends_with("/collection/tracks") {
            return Ok(Self::Liked);
        }
        let id = if let Some(rest) = link.strip_prefix("spotify:playlist:") {
            rest
        } else if let Some((_, rest)) = link.split_once("://") {
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            ensure!(matches!(host, "open.spotify.com" | "www.open.spotify.com"), crate::tr!("transfer-error-not-spotify-link"));
            let path = path.split(['?', '#']).next().unwrap_or("");
            let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty() && !p.starts_with("intl-")).collect();
            match parts[..] {
                ["playlist", id] => id,
                _ => bail!(crate::tr!("transfer-error-not-playlist-link")),
            }
        } else {
            link
        };
        ensure!(id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()), crate::tr!("transfer-error-not-spotify-playlist"));
        Ok(Self::Playlist(id.to_owned()))
    }

    /// The key saved progress is filed under.
    pub fn key(&self) -> &str {
        match self {
            Self::Playlist(id) => id,
            Self::Liked => "liked",
        }
    }
}

/// A playlist in the user's library, as the source list shows it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub source: Source,
    pub name: String,
    pub owner: String,
    pub count: Option<usize>,
    pub art: Option<String>,
}

/// The signed-in user: their name and library.
pub struct Account {
    pub name: String,
    pub library: Vec<Entry>,
}

pub struct Client {
    http: reqwest::Client,
    access_token: String,
    /// Signed in with the listener's browser: what the web player's queries refuse is asked of
    /// the Web API.
    app: bool,
    client_token: String,
    client_version: String,
    /// Spotify's name for this browser, which it wants with the home feed.
    device_id: String,
    hashes: Hashes,
}

/// One shelf of the home feed.
pub struct Section {
    /// None for the ones Spotify shows without a heading.
    pub title: Option<String>,
    pub items: Vec<Item>,
}

/// What stands in the home feed.
#[derive(Debug, PartialEq)]
pub enum Item {
    Liked,
    /// Their id, name, a line about them (who made it, what's in it) and picture.
    Playlist { id: String, name: String, line: String, art: Option<String> },
    Album { id: String, name: String, line: String, art: Option<String> },
    Artist { id: String, name: String, art: Option<String> },
    Song(Track),
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Hashes {
    /// The bundle they were read from.
    bundle: String,
    ops: std::collections::BTreeMap<String, String>,
    /// How many were looked for: an older version knew fewer.
    #[serde(default)]
    asked: usize,
}

impl Client {
    /// `session` signs in as the user it belongs to; `None` is anonymous.
    pub async fn connect(session: Option<&str>, data_dir: &Path) -> Result<Self> {
        let http = http()?;
        let app = match session.and_then(|s| s.strip_prefix(APP)) {
            Some(renew) => Some(app_access(&http, renew, data_dir).await?),
            None => None,
        };
        let sp_dc = session.filter(|_| app.is_none());

        let resp = http.get("https://open.spotify.com").send().await?.error_for_status()?;
        let device_id = resp
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok()?.strip_prefix("sp_t=")?.split(';').next().map(str::to_owned))
            .next()
            .unwrap_or_default();
        let html = resp.text().await?;

        let config = between(&html, r#"<script id="appServerConfig" type="text/plain">"#, "</script>")
            .context("open.spotify.com is missing appServerConfig")?;
        let config: Value = serde_json::from_slice(&base64::engine::general_purpose::STANDARD.decode(config.trim())?)?;
        let client_version = config["clientVersion"].as_str().context("appServerConfig has no clientVersion")?.to_owned();
        let bundle = script_srcs(&html)
            .find(|s| s.contains("web-player/web-player") && s.ends_with(".js"))
            .context("open.spotify.com has no web-player bundle")?
            .to_owned();

        // The access token, client token and query hashes don't depend on each other.
        let (token, hashes) = tokio::try_join!(access_token(&http, sp_dc, &device_id), query_hashes(&http, &bundle, data_dir))?;
        let (access_token, client_id) = token;
        let client_token = client_token(&http, &client_version, &client_id, &device_id).await?;
        Ok(Self { http, app: app.is_some(), access_token: app.unwrap_or(access_token), client_token, client_version, device_id, hashes })
    }

    fn hash(&self, operation: &str) -> Result<&str> {
        self.hashes.ops.get(operation).map(String::as_str).ok_or_else(|| anyhow!("couldn't find Spotify's {operation} query"))
    }

    /// One persisted GraphQL query, retried on server errors and rate limits.
    async fn query(&self, operation: &str, variables: Value) -> Result<Value> {
        let extensions = json!({"persistedQuery": {"version": 1, "sha256Hash": self.hash(operation)?}});
        let mut tries = 0;
        loop {
            let resp = self
                .http
                .post("https://api-partner.spotify.com/pathfinder/v1/query")
                .query(&[("operationName", operation), ("variables", &variables.to_string()), ("extensions", &extensions.to_string())])
                .bearer_auth(&self.access_token)
                .header("Client-Token", &self.client_token)
                .header("Spotify-App-Version", &self.client_version)
                .header("Accept-Language", "en")
                .header("Content-Length", "0")
                .send()
                .await;
            tries += 1;
            match resp.and_then(|r| r.error_for_status()) {
                Ok(r) => return Ok(r.json().await?),
                Err(e) if tries < 3 && e.status().is_none_or(|s| s.is_server_error() || s.as_u16() == 429) => {
                    tokio::time::sleep(std::time::Duration::from_millis(500 * tries)).await;
                }
                Err(e) => return Err(e).with_context(|| format!("Spotify's {operation} query failed")),
            }
        }
    }

    /// The signed-in user's name and their playlists, Liked Songs first.
    pub async fn account(&self) -> Result<Account> {
        let (profile, library) = tokio::join!(self.query("profileAttributes", json!({})), self.library());
        let mut name = profile.ok().and_then(|p| p["data"]["me"]["profile"]["name"].as_str().map(str::to_owned)).unwrap_or_default();
        if name.is_empty() && self.app {
            name = self.web_api("https://api.spotify.com/v1/me").await?["display_name"].as_str().unwrap_or_default().to_owned();
        }
        // The Web API lists the same playlists if the library query ever changes shape.
        let mut library = match library {
            Ok(l) if !l.is_empty() => l,
            other => {
                if let Err(e) = &other {
                    log::warn!("spotify libraryV3: {e:#}; trying the Web API");
                }
                match self.web_api_playlists().await {
                    Ok(l) => l,
                    Err(e) => {
                        log::warn!("spotify /me/playlists: {e:#}");
                        other?
                    }
                }
            }
        };
        if !library.iter().any(|e| e.source == Source::Liked) {
            let count = self
                .query("fetchLibraryTracks", json!({"offset": 0, "limit": 1}))
                .await
                .ok()
                .and_then(|b| b["data"]["me"]["library"]["tracks"]["totalCount"].as_u64());
            let count = match count {
                None if self.app => self.web_api("https://api.spotify.com/v1/me/tracks?limit=1").await.ok().and_then(|p| p["total"].as_u64()),
                count => count,
            }
            .map(|c| c as usize);
            library.insert(0, Entry { source: Source::Liked, name: crate::tr!("transfer-liked-songs").to_owned(), owner: String::new(), count, art: None });
        }
        Ok(Account { name, library })
    }

    async fn web_api_playlists(&self) -> Result<Vec<Entry>> {
        let mut out = Vec::new();
        let mut url = Some("https://api.spotify.com/v1/me/playlists?limit=50".to_owned());
        while let Some(u) = url.take() {
            let page = self.web_api(&u).await?;
            for p in page["items"].as_array().into_iter().flatten() {
                let (Some(id), Some(name)) = (p["id"].as_str(), p["name"].as_str()) else { continue };
                out.push(Entry {
                    source: Source::Playlist(id.to_owned()),
                    name: name.trim().to_owned(),
                    owner: p["owner"]["display_name"].as_str().unwrap_or_default().to_owned(),
                    count: p["tracks"]["total"].as_u64().or(p["items"]["total"].as_u64()).map(|c| c as usize),
                    art: p["images"].as_array().and_then(|i| i.get(1).or(i.first())).and_then(|i| i["url"].as_str()).map(str::to_owned),
                });
            }
            url = page["next"].as_str().map(str::to_owned);
        }
        Ok(out)
    }

    /// One page of the Web API, waiting as long as Spotify asks when there were too many.
    async fn web_api(&self, url: &str) -> Result<Value> {
        // Pagination links come from a response. Keep authorization on Spotify.
        ensure!(url.starts_with("https://api.spotify.com/v1/"), "unexpected Spotify page");
        let mut tries = 0;
        loop {
            let resp = self.http.get(url).bearer_auth(&self.access_token).send().await?;
            let wait = resp.headers().get("Retry-After").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
            tries += 1;
            match (resp.status().as_u16(), wait.unwrap_or(1)) {
                (429, wait) if tries < 4 && wait <= 15 => tokio::time::sleep(std::time::Duration::from_secs(wait)).await,
                (404, _) => bail!(NotFound),
                _ => return Ok(resp.error_for_status().map_err(|e| e.without_url())?.json().await?),
            }
        }
    }

    /// Every song of a list in the Web API, from its first page on.
    async fn web_api_songs(&self, first: Value, on_progress: impl Fn(usize, usize)) -> Result<Vec<Value>> {
        let total = first["total"].as_u64().unwrap_or(0) as usize;
        let (mut songs, mut page) = (Vec::new(), first);
        loop {
            if let Value::Array(items) = page["items"].take() {
                songs.extend(items);
            }
            on_progress(songs.len(), total.max(songs.len()));
            let Some(next) = page["next"].as_str().map(str::to_owned) else { return Ok(songs) };
            page = self.web_api(&next).await?;
        }
    }

    async fn library(&self) -> Result<Vec<Entry>> {
        let page = |offset: usize| async move {
            let variables = json!({
                "filters": ["Playlists"], "order": null, "textFilter": null, "features": ["LIKED_SONGS"],
                "limit": LIBRARY_PAGE, "offset": offset, "flatten": true, "folderUri": null,
                "includeFoldersWhenFlattening": true,
            });
            let body = self.query("libraryV3", variables).await?;
            let lib = body["data"]["me"]["libraryV3"].clone();
            ensure!(lib.is_object(), crate::tr!("transfer-error-library-sign-in"));
            Ok::<_, anyhow::Error>(lib)
        };
        let first = page(0).await?;
        let total = first["totalCount"].as_u64().unwrap_or(0) as usize;
        let mut items: Vec<Value> = first["items"].as_array().cloned().unwrap_or_default();
        let rest: Vec<Value> = stream::iter((LIBRARY_PAGE..total).step_by(LIBRARY_PAGE)).map(page).buffered(4).try_collect().await?;
        for mut p in rest {
            if let Value::Array(more) = p["items"].take() {
                items.extend(more);
            }
        }
        Ok(items.iter().filter_map(|i| library_entry(&i["item"])).collect())
    }

    async fn page(&self, id: &str, offset: usize, limit: usize) -> Result<Value> {
        let variables = json!({"uri": format!("spotify:playlist:{id}"), "offset": offset, "limit": limit, "enableWatchFeedEntrypoint": false});
        let body = self.query("fetchPlaylist", variables).await?;
        let playlist = &body["data"]["playlistV2"];
        if playlist.is_null() || playlist["__typename"] == "NotFound" {
            return Err(anyhow::Error::new(NotFound));
        }
        Ok(playlist.clone())
    }

    /// A playlist's name, owner, size and cover, from its first page.
    pub async fn playlist_info(&self, id: &str) -> Result<Entry> {
        let p = self.page(id, 0, 1).await?;
        let art = p["images"]["items"].as_array().and_then(|i| i.first()).and_then(|i| cover(&i["sources"]));
        Ok(Entry {
            source: Source::Playlist(id.to_owned()),
            name: p["name"].as_str().unwrap_or_default().trim().to_owned(),
            owner: p["ownerV2"]["data"]["name"].as_str().unwrap_or_default().to_owned(),
            count: p["content"]["totalCount"].as_u64().map(|c| c as usize),
            art,
        })
    }

    /// The home feed: the account's own, or Spotify's for everyone signed out.
    pub async fn home(&self, time_zone: &str) -> Result<Vec<Section>> {
        let variables = json!({
            "homeEndUserIntegration": "INTEGRATION_WEB_PLAYER", "timeZone": time_zone, "sp_t": self.device_id,
            "facet": "", "sectionItemsLimit": 20, "includeEpisodeContentRatingsV2": false,
        });
        let body = self.query("home", variables).await?;
        let home = &body["data"]["home"];
        ensure!(home["sectionContainer"]["sections"]["items"].is_array(), crate::tr!("nav-spotify-feed-failed"));
        Ok(sections(home))
    }

    /// An album's songs, as a list.
    pub async fn album(&self, id: &str) -> Result<(Playlist, String)> {
        const ALBUM_PAGE: usize = 50;
        let page = |offset: usize| async move {
            let body = self.query("getAlbum", json!({"uri": format!("spotify:album:{id}"), "locale": "", "offset": offset, "limit": ALBUM_PAGE})).await?;
            let album = body["data"]["albumUnion"].clone();
            if album["__typename"] != "Album" {
                return Err(anyhow::Error::new(NotFound));
            }
            Ok(album)
        };
        let first = page(0).await?;
        let mut items: Vec<Value> = first["tracksV2"]["items"].as_array().cloned().unwrap_or_default();
        let total = first["tracksV2"]["totalCount"].as_u64().unwrap_or(0) as usize;
        while items.len() < total {
            let more = page(items.len()).await?["tracksV2"]["items"].as_array().cloned().unwrap_or_default();
            if more.is_empty() {
                break;
            }
            items.extend(more);
        }
        let name = first["name"].as_str().unwrap_or_default().trim().to_owned();
        Ok((to_playlist(name, cover(&first["coverArt"]["sources"]), &items)?, names(&first["artists"])))
    }

    /// An artist's best known songs, as a list.
    pub async fn artist(&self, id: &str) -> Result<Playlist> {
        let body = self.query("queryArtistOverview", json!({"uri": format!("spotify:artist:{id}"), "locale": "", "includePrerelease": false, "preReleaseV2": false})).await?;
        let artist = &body["data"]["artistUnion"];
        if artist["__typename"] != "Artist" {
            return Err(anyhow::Error::new(NotFound));
        }
        let items = artist["discography"]["topTracks"]["items"].as_array().cloned().unwrap_or_default();
        to_playlist(artist["profile"]["name"].as_str().unwrap_or_default().trim().to_owned(), cover(&artist["visuals"]["avatarImage"]["sources"]), &items)
    }

    /// The signed-in user's Liked Songs: the first page for the total, then the rest at once.
    pub async fn liked(&self, on_progress: impl Fn(usize, usize)) -> Result<Playlist> {
        match self.liked_there(&on_progress).await {
            Err(e) if self.app => {
                log::warn!("spotify fetchLibraryTracks: {e:#}; trying the Web API");
                let songs = self.web_api_songs(self.web_api("https://api.spotify.com/v1/me/tracks?limit=50").await?, on_progress).await?;
                to_playlist(crate::tr!("transfer-liked-songs").to_owned(), None, &songs)
            }
            res => res,
        }
    }

    async fn liked_there(&self, on_progress: impl Fn(usize, usize)) -> Result<Playlist> {
        let page = |offset: usize| async move {
            let body = self.query("fetchLibraryTracks", json!({"offset": offset, "limit": LIBRARY_PAGE})).await?;
            let tracks = &body["data"]["me"]["library"]["tracks"];
            ensure!(tracks.is_object(), crate::tr!("transfer-error-liked-sign-in"));
            Ok::<_, anyhow::Error>((offset, tracks.clone()))
        };
        let (_, first) = page(0).await?;
        let mut items: Vec<Value> = first["items"].as_array().cloned().unwrap_or_default();
        let total = (first["totalCount"].as_u64().unwrap_or(0) as usize).max(items.len());
        let done = std::sync::atomic::AtomicUsize::new(items.len());
        on_progress(items.len(), total);

        let mut pages: Vec<(usize, Value)> = stream::iter((LIBRARY_PAGE..total).step_by(LIBRARY_PAGE))
            .map(page)
            .buffer_unordered(6)
            .inspect_ok(|(_, p)| {
                let n = p["items"].as_array().map_or(0, Vec::len);
                on_progress(done.fetch_add(n, std::sync::atomic::Ordering::Relaxed) + n, total)
            })
            .try_collect()
            .await?;
        pages.sort_by_key(|(offset, _)| *offset);
        for (_, mut p) in pages {
            if let Value::Array(page) = p["items"].take() {
                items.extend(page);
            }
        }
        to_playlist(crate::tr!("transfer-liked-songs").to_owned(), None, &items)
    }

    /// The whole playlist: one page for the name and total, then every other page at once.
    pub async fn playlist(&self, id: &str, on_progress: impl Fn(usize, usize)) -> Result<Playlist> {
        match self.playlist_there(id, &on_progress).await {
            Err(e) if self.app => {
                log::warn!("spotify fetchPlaylist: {e:#}; trying the Web API");
                let list = self.web_api(&format!("https://api.spotify.com/v1/playlists/{id}")).await?;
                let name = list["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).context("Spotify returned no playlist name")?.to_owned();
                let first = if list["tracks"].is_object() { &list["tracks"] } else { &list["items"] };
                let total = first["total"].as_u64().unwrap_or(0) as usize;
                counted(name, cover(&list["images"]), &self.web_api_songs(first.clone(), on_progress).await?, total)
            }
            res => res,
        }
    }

    async fn playlist_there(&self, id: &str, on_progress: impl Fn(usize, usize)) -> Result<Playlist> {
        let first = self.page(id, 0, PAGE).await?;
        let name = first["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).context("Spotify returned no playlist name")?.to_owned();
        let cover = first["images"]["items"].as_array().and_then(|i| i.first()).and_then(|i| cover(&i["sources"]));
        let total = first["content"]["totalCount"].as_u64().unwrap_or(0) as usize;
        let mut items: Vec<Value> = first["content"]["items"].as_array().cloned().unwrap_or_default();
        let total = total.max(items.len());
        let done = std::sync::atomic::AtomicUsize::new(items.len());
        on_progress(items.len(), total);

        let offsets: Vec<usize> = (PAGE..total).step_by(PAGE).collect();
        let mut pages: Vec<(usize, Vec<Value>)> = stream::iter(offsets)
            .map(|offset| async move {
                let page = self.page(id, offset, PAGE).await?;
                Ok::<_, anyhow::Error>((offset, page["content"]["items"].as_array().cloned().unwrap_or_default()))
            })
            .buffer_unordered(6)
            .inspect_ok(|(_, page)| on_progress(done.fetch_add(page.len(), std::sync::atomic::Ordering::Relaxed) + page.len(), total))
            .try_collect()
            .await?;
        pages.sort_by_key(|(offset, _)| *offset);
        items.extend(pages.into_iter().flat_map(|(_, page)| page));
        counted(name, cover, &items, total)
    }
}

/// Who's named in a list of artists.
fn names(artists: &Value) -> String {
    let names = artists["items"].as_array().into_iter().flatten().filter_map(|a| a["profile"]["name"].as_str());
    names.collect::<Vec<_>>().join(", ")
}

/// The feed's shelves with something in them this can open. Podcasts, audiobooks and what
/// Spotify adds later are left out.
fn sections(home: &Value) -> Vec<Section> {
    let label = |v: &Value| v["transformedLabel"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    let all = home["sectionContainer"]["sections"]["items"].as_array().into_iter().flatten();
    all.filter_map(|s| {
        let kind = s["data"]["__typename"].as_str().unwrap_or_default();
        let title = label(&s["data"]["title"]).or_else(|| match kind {
            "HomeRecentlyPlayedSectionData" => Some(crate::tr!("nav-spotify-recent").to_owned()),
            "HomeShortsSectionData" => label(&home["greeting"]),
            _ => None,
        });
        let items: Vec<Item> = s["sectionItems"]["items"].as_array().into_iter().flatten().filter_map(home_item).collect();
        if items.is_empty() {
            log::debug!("spotify home: nothing to open in a {kind}");
        }
        (!items.is_empty()).then_some(Section { title, items })
    })
    .collect()
}

fn home_item(item: &Value) -> Option<Item> {
    let data = &item["content"]["data"];
    let uri = data["uri"].as_str().or(item["uri"].as_str())?;
    if uri.ends_with(":collection") {
        return Some(Item::Liked);
    }
    let name = |v: &Value| v.as_str().map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned);
    let (kind, id) = uri.strip_prefix("spotify:")?.split_once(':')?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let id = id.to_owned();
    Some(match kind {
        "playlist" => Item::Playlist {
            id,
            name: name(&data["name"])?,
            line: name(&data["description"]).map(|d| plain(&d)).filter(|d| !d.is_empty()).or_else(|| name(&data["ownerV2"]["data"]["name"])).unwrap_or_default(),
            art: cover(&data["images"]["items"][0]["sources"]),
        },
        "album" => Item::Album { id, name: name(&data["name"])?, line: names(&data["artists"]), art: cover(&data["coverArt"]["sources"]) },
        "artist" => Item::Artist { id, name: name(&data["profile"]["name"])?, art: cover(&data["visuals"]["avatarImage"]["sources"]) },
        "track" => Item::Song(parse_track(data)?),
        _ => return None,
    })
}

/// A playlist's description without its links: Spotify writes them as HTML.
fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#x27;", "'").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">");
    out.trim().to_owned()
}

fn library_entry(item: &Value) -> Option<Entry> {
    let data = if item["data"].is_object() { &item["data"] } else { item };
    match data["__typename"].as_str()? {
        "PseudoPlaylist" if data["uri"].as_str().is_some_and(|u| u.ends_with(":collection")) || data["name"] == "Liked Songs" => Some(Entry {
            source: Source::Liked,
            name: crate::tr!("transfer-liked-songs").to_owned(),
            owner: String::new(),
            count: data["count"].as_u64().map(|c| c as usize),
            art: None,
        }),
        "Playlist" => {
            let id = data["uri"].as_str()?.strip_prefix("spotify:playlist:")?.to_owned();
            let name = data["name"].as_str()?.trim().to_owned();
            let owner = data["ownerV2"]["data"]["name"].as_str().unwrap_or_default().to_owned();
            let art = data["images"]["items"].as_array().and_then(|i| i.first()).and_then(|i| cover(&i["sources"]));
            Some(Entry { source: Source::Playlist(id), name, owner, count: None, art })
        }
        _ => None,
    }
}

/// A song's picture, beside its name.
fn art(sources: &Value) -> Option<String> {
    picture(sources, 60)
}

/// A playlist's own, as large as a card shows it.
fn cover(sources: &Value) -> Option<String> {
    picture(sources, 250)
}

/// The smallest image at least `least` px wide (Spotify lists 64, 300 and 640), or the
/// first: a playlist's own cover comes in one size, without saying which.
fn picture(sources: &Value, least: u64) -> Option<String> {
    let list = sources.as_array()?;
    let width = |s: &Value| s["width"].as_u64().unwrap_or(0);
    list.iter()
        .filter(|s| width(s) >= least)
        .min_by_key(|s| width(s))
        .or_else(|| list.first())
        .and_then(|s| s["url"].as_str())
        .map(str::to_owned)
}

fn to_playlist(name: String, art: Option<String>, items: &[Value]) -> Result<Playlist> {
    counted(name, art, items, items.len())
}

/// `total`: how many Spotify says there are.
fn counted(name: String, art: Option<String>, items: &[Value], total: usize) -> Result<Playlist> {
    let mut tracks = Vec::with_capacity(items.len());
    let (mut skipped, mut unread) = (0, 0);
    for item in items {
        match parse_track(item) {
            Some(t) => tracks.push(t),
            None => {
                skipped += 1;
                unread += usize::from(!episode(item));
            }
        }
    }
    ensure!(!tracks.is_empty(), crate::tr!("transfer-error-no-songs"));
    Ok(Playlist { name, art, tracks, skipped, unread: (items.len() >= total).then_some(unread) })
}

/// A podcast's episode, which a playlist can hold beside its songs.
fn episode(item: &Value) -> bool {
    let inner = ["itemV2", "item", "track"].iter().map(|k| &item[k]).find(|v| v.is_object()).unwrap_or(item);
    [inner, &inner["data"]].into_iter().any(|v| {
        v["type"] == "episode" || v["__typename"].as_str().is_some_and(|t| t.starts_with("Episode")) || v["uri"].as_str().is_some_and(|u| u.starts_with("spotify:episode:"))
    })
}

fn parse_track(item: &Value) -> Option<Track> {
    let mut track = ["itemV2", "item", "track"].iter().map(|k| &item[k]).find(|v| v.is_object()).unwrap_or(item);
    if track["data"].is_object() {
        track = &track["data"];
    }
    let name = track["name"].as_str()?.trim();
    let uri = track["uri"].as_str().filter(|u| !u.is_empty()).map(str::to_owned);
    if track["__typename"] == "LocalTrack" || track["is_local"] == true {
        let artists = split_artists(track["artistName"].as_str().or(track["artists"][0]["name"].as_str()).unwrap_or_default());
        return (!name.is_empty()).then(|| Track { name: name.to_owned(), artists, local: true, art: None, duration: None, uri });
    }
    let artists = track["artists"]["items"].as_array().or(track["artists"].as_array())?;
    let artists: Vec<String> = artists
        .iter()
        .filter_map(|a| a["profile"]["name"].as_str().or(a["name"].as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let art = art(&track["albumOfTrack"]["coverArt"]["sources"]).or_else(|| art(&track["album"]["images"]));
    let duration = [&track["trackDuration"]["totalMilliseconds"], &track["duration"]["totalMilliseconds"], &track["duration_ms"]]
        .into_iter()
        .find_map(Value::as_u64)
        .map(|ms| ((ms + 500) / 1000) as u32);
    (!name.is_empty() && !artists.is_empty()).then(|| Track { name: name.to_owned(), artists, local: false, art, duration, uri })
}

/// A local file's artist field, which lists every artist in one string.
fn split_artists(s: &str) -> Vec<String> {
    s.split([',', ';']).map(str::trim).filter(|a| !a.is_empty()).map(str::to_owned).collect()
}

fn http() -> Result<reqwest::Client> {
    Ok(crate::proxy::apply(reqwest::Client::builder())
        .user_agent(UA)
        .connect_timeout(crate::proxy::CONNECT)
        .timeout(std::time::Duration::from_secs(20))
        .build()?)
}

/// Signs in with the listener's own browser. What comes back is kept like an `sp_dc` cookie.
pub async fn sign_in(open: impl FnOnce(&str) -> Result<()>, wanted: impl Fn() -> bool) -> Result<Option<String>> {
    let Some(grant) = oauth::sign_in(&http()?, &SIGN_IN, open, wanted).await? else { return Ok(None) };
    let renew = ACCESS.keep(grant).await.context("Spotify gave nothing to stay signed in with")?;
    Ok(Some(format!("{APP}{renew}")))
}

async fn app_access(http: &reqwest::Client, renew: &str, data_dir: &Path) -> Result<String> {
    let changed = |used: &str, new: &str| {
        let _one = super::SESSION.lock().unwrap();
        // Compare with the token actually exchanged, even for an older caller.
        if crate::vault::get(super::VAULT, data_dir).is_some_and(|b| b == format!("{APP}{used}").as_bytes())
            && let Err(e) = crate::vault::set(super::VAULT, data_dir, format!("{APP}{new}").as_bytes())
        {
            log::warn!("couldn't keep the Spotify sign-in: {e:#}");
        }
    };
    ACCESS.access(http, &SIGN_IN, renew, changed).await.map_err(|e| if e.is::<oauth::Refused>() { SignedOut.into() } else { e.context("Spotify refused access") })
}

async fn access_token(http: &reqwest::Client, sp_dc: Option<&str>, device_id: &str) -> Result<(String, String)> {
    let ((version, secret), now) = tokio::join!(totp_secret(http), server_time(http));
    let totp = totp(&secret, now);
    let version = version.to_string();
    let mut cookie = format!("sp_t={device_id}");
    if let Some(sp_dc) = sp_dc {
        cookie.push_str(&format!("; sp_dc={sp_dc}"));
    }
    let resp: Value = http
        .get("https://open.spotify.com/api/token")
        .query(&[("reason", "init"), ("productType", "web-player"), ("totp", &totp), ("totpServer", &totp), ("totpVer", &version)])
        .header("Cookie", cookie)
        .send()
        .await?
        .error_for_status()
        .context("Spotify refused an access token")?
        .json()
        .await?;
    if sp_dc.is_some() && resp["isAnonymous"] != false {
        bail!(SignedOut);
    }
    let token = resp["accessToken"].as_str().context("Spotify returned no access token")?;
    let client_id = resp["clientId"].as_str().context("Spotify returned no client id")?;
    Ok((token.to_owned(), client_id.to_owned()))
}

/// The saved Spotify sign-in has expired or was signed out elsewhere.
#[derive(Debug)]
pub struct SignedOut;

impl std::fmt::Display for SignedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::tr!("transfer-error-expired"))
    }
}

impl std::error::Error for SignedOut {}

/// Spotify has no such playlist, or it's private and this isn't its owner.
#[derive(Debug)]
pub struct NotFound;

impl std::fmt::Display for NotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::tr!("transfer-error-playlist-not-found"))
    }
}

impl std::error::Error for NotFound {}

/// Spotify's clock, as the web player reads it: the code is refused once this computer's
/// clock is a minute or so off. Falls back to this computer's clock.
async fn server_time(http: &reqwest::Client) -> u64 {
    let fetched = async {
        let body: Value = http
            .get("https://open.spotify.com/api/server-time")
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        body["serverTime"].as_u64().context("no serverTime")
    };
    match fetched.await {
        Ok(t) => t,
        Err(e) => {
            log::warn!("spotify server-time: {e:#}; using this computer's clock");
            SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
        }
    }
}

/// The newest web-player TOTP secret, falling back to a known one.
async fn totp_secret(http: &reqwest::Client) -> (u32, Vec<u8>) {
    let fetched = async {
        let secrets: serde_json::Map<String, Value> =
            http.get(SECRETS_URL).timeout(std::time::Duration::from_secs(5)).send().await?.error_for_status()?.json().await?;
        let (version, list) = secrets
            .iter()
            .filter_map(|(k, v)| Some((k.parse::<u32>().ok()?, v.as_array()?)))
            .max_by_key(|(k, _)| *k)
            .ok_or_else(|| anyhow!("empty secrets list"))?;
        let bytes = list.iter().map(|n| n.as_u64().map(|n| n as u8)).collect::<Option<Vec<u8>>>().context("bad secret")?;
        Ok::<_, anyhow::Error>((version, bytes))
    };
    fetched.await.unwrap_or_else(|_: anyhow::Error| (FALLBACK_SECRET.0, FALLBACK_SECRET.1.to_vec()))
}

/// RFC 6238 TOTP (SHA-1, 30 s, 6 digits) over Spotify's obfuscated secret.
fn totp(secret: &[u8], unix: u64) -> String {
    // The key is the decimal digits of each XOR-ed byte, joined, as ASCII.
    let key: String = secret.iter().enumerate().map(|(i, b)| (b ^ ((i % 33) as u8 + 9)).to_string()).collect();
    let mut mac = Hmac::<Sha1>::new_from_slice(key.as_bytes()).expect("HMAC takes any key length");
    mac.update(&(unix / 30).to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = (hash[19] & 0xf) as usize;
    let code = u32::from_be_bytes(hash[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff;
    format!("{:06}", code % 1_000_000)
}

async fn client_token(http: &reqwest::Client, client_version: &str, client_id: &str, device_id: &str) -> Result<String> {
    let body = json!({"client_data": {
        "client_version": client_version,
        "client_id": client_id,
        "js_sdk_data": {"device_brand": "unknown", "device_model": "unknown", "os": "windows", "os_version": "NT 10.0", "device_id": device_id, "device_type": "computer"},
    }});
    let resp: Value = http
        .post("https://clienttoken.spotify.com/v1/clienttoken")
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await?
        .error_for_status()
        .context("Spotify refused a client token")?
        .json()
        .await?;
    ensure!(resp["response_type"] == "RESPONSE_GRANTED_TOKEN_RESPONSE", "Spotify refused a client token: {}", resp["response_type"]);
    Ok(resp["granted_token"]["token"].as_str().context("no client token")?.to_owned())
}

/// The persisted-query hashes, from the cache when the bundle hasn't changed. They live in
/// the main bundle; older builds kept them in lazy chunks, so those are searched as a fallback.
async fn query_hashes(http: &reqwest::Client, bundle: &str, data_dir: &Path) -> Result<Hashes> {
    let cache = data_dir.join(HASH_CACHE);
    if let Some(h) = std::fs::read(&cache).ok().and_then(|b| serde_json::from_slice::<Hashes>(&b).ok())
        && h.bundle == bundle
        && h.ops.contains_key("fetchPlaylist")
        && h.asked == OPERATIONS.len()
    {
        return Ok(h);
    }
    let js = http.get(bundle).send().await?.error_for_status()?.text().await?;
    let mut ops = std::collections::BTreeMap::new();
    let scan = |ops: &mut std::collections::BTreeMap<String, String>, text: &str| {
        for op in OPERATIONS {
            if !ops.contains_key(op)
                && let Some(h) = find_hash(text, op)
            {
                ops.insert(op.to_owned(), h);
            }
        }
    };
    scan(&mut ops, &js);
    if ops.len() < OPERATIONS.len() {
        let mut chunks = stream::iter(chunk_urls(&js)).map(|url| async move { http.get(url).send().await.ok()?.text().await.ok() }).buffer_unordered(8);
        while let Some(chunk) = chunks.next().await {
            if let Some(chunk) = chunk {
                scan(&mut ops, &chunk);
            }
            if ops.len() == OPERATIONS.len() {
                break;
            }
        }
    }
    ensure!(ops.contains_key("fetchPlaylist"), "couldn't find Spotify's fetchPlaylist query");
    let hashes = Hashes { bundle: bundle.to_owned(), ops, asked: OPERATIONS.len() };
    let _ = std::fs::write(&cache, serde_json::to_vec(&hashes).unwrap_or_default());
    Ok(hashes)
}

fn find_hash(js: &str, operation: &str) -> Option<String> {
    let hash = between(js, &format!(r#""{operation}","query",""#), "\"")?;
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_owned())
}

/// Lazy chunk file names, from the bundle's `{id:"name"}` and `{id:"hash"}` maps.
fn chunk_urls(js: &str) -> Vec<String> {
    let maps: Vec<Vec<(&str, &str)>> = js.match_indices('{').filter_map(|(i, _)| parse_id_map(&js[i..])).collect();
    let is_hash = |v: &str| v.len() == 8 && v.bytes().all(|b| b.is_ascii_hexdigit());
    let mut urls = Vec::new();
    for names in maps.iter().filter(|m| m.iter().any(|(_, v)| !is_hash(v))) {
        for hashes in maps.iter().filter(|m| m.iter().all(|(_, v)| is_hash(v))) {
            for (id, name) in names {
                if let Some((_, hash)) = hashes.iter().find(|(k, _)| k == id) {
                    urls.push(format!("{CDN}{name}.{hash}.js"));
                }
            }
        }
    }
    urls.sort();
    urls.dedup();
    urls
}

/// Parse a `{12:"a",34:"b"}` literal at the start of `s`.
fn parse_id_map(s: &str) -> Option<Vec<(&str, &str)>> {
    let body = &s[1..s.find('}')?];
    let mut out = Vec::new();
    for entry in body.split(',') {
        let (id, value) = entry.split_once(':')?;
        let value = value.strip_prefix('"')?.strip_suffix('"')?;
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || value.is_empty() || value.contains('"') {
            return None;
        }
        out.push((id, value));
    }
    (out.len() > 1).then_some(out)
}

fn script_srcs(html: &str) -> impl Iterator<Item = &str> {
    html.split("<script").skip(1).filter_map(|tag| between(tag.split('>').next()?, "src=\"", "\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources() {
        let id = Source::Playlist("37i9dQZF1DXcBWIGoYBM5M".into());
        for link in [
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc",
            "https://open.spotify.com/intl-de/playlist/37i9dQZF1DXcBWIGoYBM5M",
            "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M",
            "37i9dQZF1DXcBWIGoYBM5M",
        ] {
            assert!(Source::parse(link).unwrap() == id, "{link}");
        }
        assert!(Source::parse("https://open.spotify.com/collection/tracks").unwrap() == Source::Liked);
        assert!(Source::parse("https://evil.com/playlist/37i9dQZF1DXcBWIGoYBM5M").is_err());
        assert!(Source::parse("https://open.spotify.com/album/37i9dQZF1DXcBWIGoYBM5M").is_err());
    }

    #[test]
    fn a_home_feed_keeps_what_can_be_opened() {
        let item = |uri: &str, data: Value| json!({"uri": uri, "content": {"data": data}});
        let art = json!([{"url": "big", "width": 640}, {"url": "mid", "width": 300}, {"url": "small", "width": 64}]);
        let home = json!({
            "greeting": {"transformedLabel": "Good evening"},
            "sectionContainer": {"sections": {"items": [
                {"data": {"__typename": "HomeShortsSectionData"}, "sectionItems": {"items": [
                    item("spotify:user:me:collection", json!({"name": "Liked Songs"})),
                    item("spotify:playlist:abc", json!({"uri": "spotify:playlist:abc", "name": " Daily Mix 1 ", "description": "With <a href=\"x\">Baby Jane</a> &amp; more",
                        "images": {"items": [{"sources": art}]}, "ownerV2": {"data": {"name": "Spotify"}}})),
                    item("spotify:playlist:def", json!({"name": "Mine", "description": "", "ownerV2": {"data": {"name": "otka"}}})),
                ]}},
                {"data": {"__typename": "HomeRecentlyPlayedSectionData", "title": null}, "sectionItems": {"items": [
                    item("spotify:album:alb", json!({"name": "6 Kiss", "artists": {"items": [{"profile": {"name": "Lil B"}}]}, "coverArt": {"sources": art}})),
                    item("spotify:artist:art", json!({"profile": {"name": "Lil B"}, "visuals": {"avatarImage": {"sources": art}}})),
                ]}},
                {"data": {"__typename": "HomeGenericSectionData", "title": {"transformedLabel": "Trending songs"}}, "sectionItems": {"items": [
                    item("spotify:track:trk", json!({"uri": "spotify:track:trk", "name": "B.O.R.", "artists": {"items": [{"profile": {"name": "Lil B"}}]}, "albumOfTrack": {"coverArt": {"sources": art}}})),
                ]}},
                // Nothing here to open: a podcast, and something without a name.
                {"data": {"__typename": "HomeGenericSectionData", "title": {"transformedLabel": "Shows to try"}}, "sectionItems": {"items": [
                    item("spotify:show:pod", json!({"name": "A podcast"})),
                    item("spotify:playlist:ghi", json!({"__typename": "NotFound"})),
                ]}},
            ]}},
        });
        let got = sections(&home);
        let titles: Vec<_> = got.iter().map(|s| s.title.clone().unwrap_or_default()).collect();
        assert_eq!(titles, ["Good evening", crate::tr!("nav-spotify-recent"), "Trending songs"]);
        assert_eq!(got[0].items[0], Item::Liked);
        assert_eq!(got[0].items[1], Item::Playlist { id: "abc".into(), name: "Daily Mix 1".into(), line: "With Baby Jane & more".into(), art: Some("mid".into()) });
        assert!(matches!(&got[0].items[2], Item::Playlist { line, art: None, .. } if line == "otka"));
        assert!(matches!(&got[1].items[0], Item::Album { line, .. } if line == "Lil B"));
        assert!(matches!(&got[1].items[1], Item::Artist { name, .. } if name == "Lil B"));
        assert!(matches!(&got[2].items[0], Item::Song(t) if t.name == "B.O.R."));
    }

    #[test]
    fn the_web_apis_songs_read_like_the_web_players() {
        let items = [
            json!({"added_at": "2026-01-01", "track": {"name": "Song", "uri": "spotify:track:1", "duration_ms": 61_600, "is_local": false,
                "artists": [{"name": "One"}, {"name": "Two"}], "album": {"images": [{"url": "https://i/640", "height": 640, "width": 640}, {"url": "https://i/64", "height": 64, "width": 64}]}}}),
            json!({"track": {"name": "File", "uri": "spotify:local:x", "is_local": true, "artists": [{"name": "One, Two"}], "album": {"images": []}}}),
            json!({"track": null}),
        ];
        let list = to_playlist("List".into(), None, &items).unwrap();
        assert_eq!((list.tracks.len(), list.skipped, list.unread), (2, 1, Some(1)));
        let episode = json!({"itemV2": {"__typename": "EpisodeOrChapterResponseWrapper", "data": {"__typename": "Episode"}}});
        assert_eq!(counted("List".into(), None, &[items[0].clone(), episode.clone()], 2).unwrap().unread, Some(0));
        assert_eq!(counted("List".into(), None, &[items[0].clone(), episode], 3).unwrap().unread, None, "a page came back short");
        let (song, file) = (&list.tracks[0], &list.tracks[1]);
        assert_eq!((song.artist_line().as_str(), song.duration, song.art.as_deref()), ("One, Two", Some(62), Some("https://i/64")));
        assert!(file.local && file.artists == ["One", "Two"]);
    }

    #[tokio::test]
    async fn a_pagination_link_cannot_send_access_outside_spotify() {
        let client = Client {
            http: reqwest::Client::builder().no_proxy().build().unwrap(), app: true,
            access_token: "test".into(), client_token: String::new(), client_version: String::new(),
            device_id: String::new(), hashes: Hashes::default(),
        };
        let page = json!({"total": 2, "items": [{}], "next": "https://api.spotify.com.example/v1/me/tracks"});
        let error = client.web_api_songs(page, |now, total| assert_eq!((now, total), (1, 2))).await.unwrap_err();
        assert_eq!(error.to_string(), "unexpected Spotify page");
    }

    #[test]
    fn totp_matches_reference() {
        // Computed independently with Python's hmac, the way pyotp derives it.
        assert_eq!(totp(FALLBACK_SECRET.1, 1_699_999_980), "371599");
        assert_eq!(totp(FALLBACK_SECRET.1, 1_700_000_009), "371599");
    }

    #[test]
    fn id_maps() {
        let js = r#"x={1:"a",2:"b"};y={1:"0123abcd",2:"deadbeef"};"#;
        assert_eq!(chunk_urls(js), vec![format!("{CDN}a.0123abcd.js"), format!("{CDN}b.deadbeef.js")]);
    }

    /// Live: reads a public playlist anonymously (`cargo test -- --ignored spotify_live`).
    #[tokio::test]
    #[ignore]
    async fn spotify_live() {
        let dir = std::env::temp_dir().join("umbra-music-spotify-test");
        std::fs::create_dir_all(&dir).unwrap();
        let c = Client::connect(None, &dir).await.unwrap();
        let p = c.playlist("37i9dQZF1DXcBWIGoYBM5M", |_, _| {}).await.unwrap();
        println!("{}: {} songs, first {} by {:?} art {:?}", p.name, p.tracks.len(), p.tracks[0].name, p.tracks[0].artists, p.tracks[0].art);
        assert!(p.tracks.len() > 20);
        assert!(p.tracks[0].art.is_some());
        assert!(p.tracks.iter().all(|t| t.duration.is_some()), "every song has a length");
        assert!(p.tracks.iter().all(|t| t.uri.as_deref().is_some_and(|u| u.starts_with("spotify:track:"))), "every song has its id: {:?}", p.tracks[0].uri);
    }
}

#[cfg(test)]
mod library_live {
    /// `cargo test --release -- --ignored library_live --nocapture` (uses the saved Spotify sign-in)
    #[tokio::test]
    #[ignore]
    async fn library_live() {
        let dir = directories::ProjectDirs::from("", "", "umbra-music").unwrap().data_dir().to_path_buf();
        let cookie = String::from_utf8(crate::vault::get("spotify sp_dc", &dir).expect("signed in")).unwrap();
        let c = super::Client::connect(Some(&cookie), &dir).await.unwrap();
        let body = c
            .query("libraryV3", serde_json::json!({"filters": ["Playlists"], "order": null, "textFilter": null, "features": ["LIKED_SONGS"], "limit": 50, "offset": 0, "flatten": true, "folderUri": null, "includeFoldersWhenFlattening": true}))
            .await
            .unwrap();
        let lib = &body["data"]["me"]["libraryV3"];
        println!("typename {} total {} keys {:?}", lib["__typename"], lib["totalCount"], lib.as_object().map(|o| o.keys().collect::<Vec<_>>()));
        for it in lib["items"].as_array().into_iter().flatten().take(6) {
            let s = it.to_string();
            println!("ITEM {}", &s[..s.len().min(600)]);
        }
        let acc = c.account().await.unwrap();
        println!("parsed {} entries: {:?}", acc.library.len(), acc.library.iter().take(8).map(|e| &e.name).collect::<Vec<_>>());
    }
}
