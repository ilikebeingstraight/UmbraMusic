//! Sign-in on a phone, in place of `login.rs`: Android's own web page screen, behind
//! `Platform::sign_in`. Offers what the rest of the app calls: `Site`, `Outcome`, `spawn`
//! and `forget`.

use std::path::{Path, PathBuf};

use crate::platform::{self, SignIn, SignedIn};

/// Which sign-in.
#[derive(Clone, Copy)]
pub enum Site {
    /// youtube.com, for YouTube Music.
    Google,
    /// open.spotify.com, for the Spotify transfer.
    Spotify,
}

pub enum Outcome {
    /// Google: the `Cookie` header value for youtube.com. Spotify: the `sp_dc` cookie's value.
    Cookie(String),
    Cancelled,
    Failed(String),
}

impl Site {
    fn page(self) -> SignIn {
        let (title, start, home, cookies_of, cookie) = match self {
            Site::Google => (
                crate::tr!("login-youtube"),
                "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F",
                "https://music.youtube.com/",
                "https://www.youtube.com/",
                "SAPISID",
            ),
            Site::Spotify => (
                crate::tr!("transfer-sign-in-spotify"),
                "https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
                "https://open.spotify.com/",
                "https://open.spotify.com/",
                "sp_dc",
            ),
        };
        SignIn { title: title.into(), start: start.into(), home: home.into(), cookies_of: cookies_of.into(), cookie: cookie.into() }
    }

    /// What the app keeps of the page's cookies (`a=1; b=2`): Google's
    /// all, Spotify's one. Whether they are any good, the service says.
    fn keeps(self, header: &str) -> Option<String> {
        let kept = match self {
            Site::Google => header,
            Site::Spotify => header.split(';').find_map(|part| part.trim().strip_prefix("sp_dc=")).unwrap_or_default(),
        };
        Some(kept.trim()).filter(|c| !c.is_empty()).map(str::to_owned)
    }
}

/// Show the sign-in page; `done` is called exactly once, from another thread.
pub fn spawn(site: Site, _profile_dir: PathBuf, done: impl FnOnce(Outcome) + Send + 'static) {
    std::thread::Builder::new()
        .name("login".into())
        .spawn(move || {
            done(match platform::get().sign_in(site.page()) {
                SignedIn::Cookies(header) => match site.keeps(&header) {
                    Some(cookie) => Outcome::Cookie(cookie),
                    None => Outcome::Cancelled,
                },
                SignedIn::Closed => Outcome::Cancelled,
                SignedIn::Failed(e) => Outcome::Failed(e),
            });
        })
        .expect("spawn login thread");
}

/// Android keeps one set of web cookies for the app: they go, for the next sign-in to
/// start fresh. What the app itself signed in with is kept elsewhere.
pub fn forget(_profile_dir: &Path) {
    platform::get().sign_out();
}
