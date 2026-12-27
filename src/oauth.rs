//! Signing in with the listener's own browser, where they're signed in already: the service's
//! page opens there, they pick an account and agree, and the browser is sent back to an
//! address on this computer that only waits for that (RFC 8252, with PKCE). The app gets
//! access to what was agreed to, never a password or the browser's cookies.

#[cfg(test)]
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Leave time for the token exchange before Android ends the short service.
const PATIENCE: Duration = Duration::from_secs(if cfg!(target_os = "android") { 120 } else { 15 * 60 });

/// Whom to ask, and for what.
pub struct Service {
    pub authorize: &'static str,
    pub token: &'static str,
    pub client: &'static str,
    pub scope: &'static str,
    /// Where the service may send the browser back to: `http://127.0.0.1:<any port><path>`.
    pub path: &'static str,
}

/// Access for a while, and what gets the next one.
#[derive(Debug, PartialEq)]
pub struct Grant {
    pub access: String,
    pub lasts: Duration,
    /// None keeps the one there is.
    pub renew: Option<String>,
}

/// The service no longer accepts what the app has: signed out there, or taken back.
#[derive(Debug)]
pub struct Refused;

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the sign-in has ended")
    }
}

impl std::error::Error for Refused {}

/// Check `wanted` just before opening. The caller cancels an active wait by dropping it.
pub async fn sign_in(http: &reqwest::Client, service: &Service, open: impl FnOnce(&str) -> Result<()>, wanted: impl Fn() -> bool) -> Result<Option<Grant>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let back = format!("http://127.0.0.1:{}{}", listener.local_addr()?.port(), service.path);
    // The answer has to carry `state`, and only who has `verifier` can use what's in it.
    let (state, verifier) = (random()?, random()?);
    let mut page = url::Url::parse(service.authorize)?;
    page.query_pairs_mut().extend_pairs([
        ("client_id", service.client),
        ("response_type", "code"),
        ("redirect_uri", &back),
        ("scope", service.scope),
        ("state", &state),
        ("code_challenge_method", "S256"),
        ("code_challenge", &URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier))),
    ]);
    if !wanted() {
        return Ok(None);
    }
    open(page.as_str())?;
    let Ok(result) = tokio::time::timeout(PATIENCE, callback(listener, service.path, &state)).await else { return Ok(None) };
    let Some(code) = result? else { return Ok(None) };
    grant(http, service, &[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &back), ("code_verifier", &verifier)]).await.map(Some)
}

async fn callback(listener: TcpListener, path: &str, state: &str) -> Result<Option<String>> {
    loop {
        let (visit, _) = listener.accept().await?;
        match answer(visit, path, state).await {
            Ok(Some(Ok(code))) => return Ok(Some(code)),
            Ok(Some(Err(no))) if no == "access_denied" => return Ok(None),
            Ok(Some(Err(no))) => bail!("{no}"),
            // Something else asked, a browser for the page's icon say.
            Ok(None) | Err(_) => {}
        }
    }
}

/// New access once the last one has run out.
pub async fn renew(http: &reqwest::Client, service: &Service, with: &str) -> Result<Grant> {
    grant(http, service, &[("grant_type", "refresh_token"), ("refresh_token", with)]).await
}

async fn grant(http: &reqwest::Client, service: &Service, form: &[(&str, &str)]) -> Result<Grant> {
    let mut form = form.to_vec();
    form.push(("client_id", service.client));
    let resp = http.post(service.token).form(&form).send().await?;
    let status = resp.status();
    // Never into an error or the log as it is: it holds the access.
    let body: Value = resp.json().await.unwrap_or_default();
    if body["error"] == "invalid_grant" {
        return Err(Refused.into());
    }
    ensure!(status.is_success(), "{status} {}", body["error"].as_str().unwrap_or_default());
    Ok(Grant {
        access: body["access_token"].as_str().context("no access came back")?.to_owned(),
        lasts: Duration::from_secs(body["expires_in"].as_u64().unwrap_or(3600)),
        renew: body["refresh_token"].as_str().map(str::to_owned),
    })
}

/// One visit to the address: the code or the refusal it brings, if it's the answer waited for.
async fn answer(mut visit: TcpStream, path: &str, state: &str) -> Result<Option<Result<String, String>>> {
    let mut asked = Vec::new();
    let read = async {
        while !asked.windows(2).any(|w| w == b"\r\n") && asked.len() < 16 * 1024 {
            let mut part = [0; 2048];
            match visit.read(&mut part).await? {
                0 => break,
                n => asked.extend_from_slice(&part[..n]),
            }
        }
        anyhow::Ok(())
    };
    tokio::time::timeout(Duration::from_secs(3), read).await??;
    let line = String::from_utf8_lossy(&asked);
    let found = line.strip_prefix("GET ").and_then(|l| l.split(' ').next()).and_then(|to| in_answer(to, path, state));
    let (status, text) = match &found {
        Some(Ok(_)) => ("200 OK", crate::tr!("login-browser-done")),
        Some(Err(_)) => ("200 OK", crate::tr!("login-browser-not-done")),
        None => ("404 Not Found", ""),
    };
    let page = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>Umbra</title><style>body{{margin:0;min-height:100svh;display:grid;place-items:center;background:#0a0b0e;color:#eee;text-align:center;font:18px/1.5 system-ui}}p{{max-width:22em;padding:24px}}</style><p>{text}</p>"
    );
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n", page.len());
    // The answer counts even if the browser doesn't wait for the page.
    let _ = visit.write_all((head + &page).as_bytes()).await;
    let _ = visit.shutdown().await;
    Ok(found)
}

fn in_answer(to: &str, path: &str, state: &str) -> Option<Result<String, String>> {
    let (_, query) = to.split_once('?').filter(|(at, _)| *at == path)?;
    let (mut sent, mut code, mut error) = (None, None, None);
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        let slot = match key.as_ref() {
            "state" => &mut sent,
            "code" => &mut code,
            "error" => &mut error,
            _ => continue,
        };
        if value.is_empty() || slot.replace(value.into_owned()).is_some() {
            return None;
        }
    }
    if sent.as_deref() != Some(state) {
        return None;
    }
    match (code, error) {
        (Some(code), None) => Some(Ok(code)),
        (None, Some(error)) => Some(Err(error)),
        _ => None,
    }
}

fn random() -> Result<String> {
    let mut bytes = [0u8; 48];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Access kept for as long as it lasts, one ask at a time: a service may take each `renew`
/// only once and give a new one with it.
#[derive(Default)]
pub struct Keeper(tokio::sync::Mutex<Option<Kept>>);

struct Kept {
    access: String,
    until: Instant,
    /// What it was got with, and what gets the next.
    from: String,
    renew: String,
}

impl Keeper {
    /// Use the access that just came back without immediately spending its refresh token.
    pub async fn keep(&self, grant: Grant) -> Option<String> {
        let renew = grant.renew.filter(|s| !s.is_empty())?;
        let until = Instant::now() + grant.lasts.saturating_sub(Duration::from_secs(120));
        *self.0.lock().await = Some(Kept { access: grant.access, until, from: renew.clone(), renew: renew.clone() });
        Some(renew)
    }

    /// Access for whoever has `renew`. `changed` is told when the next one needs something new.
    pub async fn access(&self, http: &reqwest::Client, service: &Service, renew: &str, changed: impl FnOnce(&str, &str)) -> Result<String> {
        let mut kept = self.0.lock().await;
        // Someone who read it before the last change still has the old one.
        let mine = kept.as_ref().filter(|k| k.from == renew || k.renew == renew);
        if let Some(k) = mine.filter(|k| k.until > Instant::now()) {
            return Ok(k.access.clone());
        }
        let with = mine.map_or(renew, |k| &k.renew).to_owned();
        let grant = self::renew(http, service, &with).await?;
        let next = grant.renew.unwrap_or_else(|| with.clone());
        if next != with {
            changed(&with, &next);
        }
        *kept = Some(Kept { access: grant.access.clone(), until: Instant::now() + grant.lasts.saturating_sub(Duration::from_secs(120)), from: with, renew: next });
        Ok(grant.access)
    }
}

/// Which sign-in is under way: a new one, or calling it off, ends the one before.
#[derive(Default)]
pub struct Turn(tokio::sync::watch::Sender<u64>);

impl Turn {
    pub fn next(&self) -> u64 {
        let mut turn = 0;
        self.0.send_modify(|n| {
            *n += 1;
            turn = *n;
        });
        turn
    }

    pub fn is(&self, turn: u64) -> bool {
        *self.0.borrow() == turn
    }

    /// Cancellation wakes a blocked accept, read or token exchange without polling.
    pub async fn cancelled(&self, turn: u64) {
        let _ = self.0.subscribe().wait_for(|n| *n != turn).await;
    }

    /// A late answer must never save over a new sign-in, or clear its busy flag.
    pub fn finish(&self, turn: u64, save: impl FnOnce()) {
        let current = self.0.borrow();
        if *current == turn {
            save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Arc;

    /// A service that takes each code and each `renew` once, on an address of its own.
    async fn service(asked: Arc<Mutex<Vec<HashMap<String, String>>>>) -> &'static Service {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let token = format!("http://{}/token", listener.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut visit, _) = listener.accept().await.unwrap();
                let mut got = String::new();
                let form = loop {
                    let mut part = [0; 4096];
                    let n = visit.read(&mut part).await.unwrap();
                    got.push_str(std::str::from_utf8(&part[..n]).unwrap());
                    let Some((head, body)) = got.split_once("\r\n\r\n") else { continue };
                    let length: usize = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length: ").map(|l| l.parse().unwrap())).unwrap();
                    if body.len() >= length {
                        break url::form_urlencoded::parse(body.as_bytes()).into_owned().collect::<HashMap<_, _>>();
                    }
                };
                let (status, body) = {
                    let mut asked = asked.lock().unwrap();
                    let with = form.get("code").or(form.get("refresh_token")).unwrap().clone();
                    let again = asked.iter().any(|f| f.get("code").or(f.get("refresh_token")) == Some(&with));
                    asked.push(form);
                    if again || with == "old" {
                        ("400 Bad Request", r#"{"error":"invalid_grant"}"#.to_owned())
                    } else {
                        ("200 OK", format!(r#"{{"access_token":"access{0}","expires_in":3600,"refresh_token":"renew{0}"}}"#, asked.len()))
                    }
                };
                let _ = visit.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            }
        });
        Box::leak(Box::new(Service { authorize: "https://service.example/authorize", token: token.leak(), client: "umbra", scope: "a b", path: "/login" }))
    }

    async fn visit(address: &str) -> (u16, String) {
        let resp = reqwest::Client::builder().no_proxy().build().unwrap().get(address).send().await.unwrap();
        (resp.status().as_u16(), resp.text().await.unwrap())
    }

    #[tokio::test]
    async fn a_browser_brings_the_answer_back() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let service = service(asked.clone()).await;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<String>();
        let browser = async {
            let page = url::Url::parse(&rx.await.unwrap()).unwrap();
            let q: HashMap<String, String> = page.query_pairs().into_owned().collect();
            assert_eq!((q["client_id"].as_str(), q["scope"].as_str(), q["response_type"].as_str()), ("umbra", "a b", "code"));
            let back = &q["redirect_uri"];
            assert!(back.starts_with("http://127.0.0.1:") && back.ends_with("/login"));
            // Neither the page's icon nor someone else's answer ends the wait.
            assert_eq!(visit(&back.replace("/login", "/favicon.ico")).await.0, 404);
            assert_eq!(visit(&format!("{back}?code=theirs&state=wrong")).await.0, 404);
            let (status, text) = visit(&format!("{back}?code=ours&state={}", q["state"])).await;
            assert!(status == 200 && text.contains("Umbra"), "{text}");
            q["code_challenge"].clone()
        };
        let opened = |page: &str| tx.send(page.to_owned()).map_err(|_| anyhow::anyhow!("gone"));
        let (grant, challenge) = tokio::join!(sign_in(&http, service, opened, || true), browser);
        assert_eq!(grant.unwrap().unwrap(), Grant { access: "access1".into(), lasts: Duration::from_secs(3600), renew: Some("renew1".into()) });
        let asked = asked.lock().unwrap();
        assert_eq!(asked[0]["code"], "ours");
        assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(&asked[0]["code_verifier"])), challenge);
    }

    #[tokio::test]
    async fn a_no_or_a_change_of_mind_ends_it() {
        let service = service(Default::default()).await;
        let http = reqwest::Client::new();
        let refuse = |page: &str| {
            let page = url::Url::parse(page).unwrap();
            let q: HashMap<String, String> = page.query_pairs().into_owned().collect();
            tokio::spawn(async move { visit(&format!("{}?error=access_denied&state={}", q["redirect_uri"], q["state"])).await });
            Ok(())
        };
        assert_eq!(sign_in(&http, service, refuse, || true).await.unwrap(), None);
        let turn = Turn::default();
        let mine = turn.next();
        assert!(turn.is(mine));
        turn.next();
        assert_eq!(sign_in(&http, service, |_| Ok(()), || turn.is(mine)).await.unwrap(), None);
    }

    #[tokio::test]
    async fn access_is_kept_and_each_renewal_used_once() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let service = service(asked.clone()).await;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let keeper = Keeper::default();
        let changed = Mutex::new(Vec::new());
        let ask = |with: &'static str| keeper.access(&http, service, with, |old, new| changed.lock().unwrap().push((old.to_owned(), new.to_owned())));
        // Two at once, and one who hasn't heard of the change.
        let (a, b) = tokio::join!(ask("first"), ask("first"));
        assert_eq!((a.unwrap(), b.unwrap()), ("access1".to_owned(), "access1".to_owned()));
        assert_eq!(ask("renew1").await.unwrap(), "access1");
        assert_eq!((asked.lock().unwrap().len(), changed.lock().unwrap().clone()), (1, vec![("first".to_owned(), "renew1".to_owned())]));
        // Run out: the newest is used, whoever asks.
        keeper.0.lock().await.as_mut().unwrap().until = Instant::now();
        assert_eq!(ask("first").await.unwrap(), "access2");
        assert_eq!(asked.lock().unwrap()[1]["refresh_token"], "renew1");
        assert_eq!(changed.lock().unwrap()[1], ("renew1".to_owned(), "renew2".to_owned()));
        // Someone else signs in, with something that's no longer taken.
        assert!(ask("old").await.unwrap_err().is::<Refused>());
    }

    #[test]
    fn only_a_single_unambiguous_answer_for_this_path_counts() {
        let parse = |s| in_answer(s, "/login", "ours");
        assert_eq!(parse("/login?state=ours&code=a%2Bb"), Some(Ok("a+b".into())));
        for target in [
            "//elsewhere/login?state=ours&code=a",
            "/other?state=ours&code=a",
            "/login?code=a",
            "/login?state=ours&code=",
            "/login?state=ours&state=other&code=a",
            "/login?state=ours&code=a&code=b",
            "/login?state=ours&code=a&error=access_denied",
        ] {
            assert_eq!(parse(target), None, "{target}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn leaving_the_browser_open_times_out_and_releases_the_port() {
        let service = service(Default::default()).await;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut port = 0;
        let opened = |page: &str| {
            let page = url::Url::parse(page)?;
            let back = page.query_pairs().find(|(k, _)| k == "redirect_uri").unwrap().1;
            port = url::Url::parse(&back)?.port().unwrap();
            Ok(())
        };
        let start = tokio::time::Instant::now();
        assert_eq!(sign_in(&http, service, opened, || true).await.unwrap(), None);
        assert!(start.elapsed() >= PATIENCE);
        assert!(port > 0 && TcpStream::connect(("127.0.0.1", port)).await.is_err());
    }

    #[tokio::test]
    async fn cancellation_wakes_the_listener_and_a_late_result_cannot_win() {
        let turn = Turn::default();
        let current = turn.next();
        let service = service(Default::default()).await;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let (opened, ready) = tokio::sync::oneshot::channel();
        let wait = async {
            tokio::select! {
                _ = turn.cancelled(current) => {}
                _ = sign_in(&http, service, |_| { opened.send(()).unwrap(); Ok(()) }, || true) => panic!("unexpected answer"),
            }
        };
        let cancel = async {
            ready.await.unwrap();
            let next = turn.next();
            turn.finish(current, || panic!("stale result"));
            assert!(turn.is(next));
        };
        tokio::time::timeout(Duration::from_secs(2), async { tokio::join!(wait, cancel) }).await.unwrap();
    }

    #[tokio::test]
    async fn a_broken_opener_or_an_already_cancelled_request_never_waits() {
        let service = service(Default::default()).await;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let failed = sign_in(&http, service, |_| bail!("no browser"), || true).await.unwrap_err();
        assert_eq!(failed.to_string(), "no browser");
        assert_eq!(sign_in(&http, service, |_| panic!("cancelled"), || false).await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_first_access_needs_no_refresh() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let service = service(asked.clone()).await;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let keeper = Keeper::default();
        let grant = Grant { access: "first".into(), lasts: Duration::from_secs(3600), renew: Some("next".into()) };
        let renew = keeper.keep(grant).await.unwrap();
        assert_eq!(keeper.access(&http, service, &renew, |_, _| panic!()).await.unwrap(), "first");
        assert!(asked.lock().unwrap().is_empty());
    }
}
