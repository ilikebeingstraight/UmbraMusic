//! Signing in with a browser that's installed, the default one first. It opens the service's
//! own page in a profile made for this sign-in, and once that is through, its cookies are
//! read and the profile is deleted. The browser's own profiles are never touched.
//!
//! Chrome, Edge and the others made of Chromium are asked over their debugging port (which
//! only this computer reaches, and only while the window is open). Firefox and its kin keep
//! the profile's cookies in a database that can be read meanwhile.

use std::collections::BTreeSet;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
use windows::Win32::UI::Shell::{ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::{Outcome, Site};
use crate::proxy::Setting;

/// How long a browser may take until it can be asked for its cookies.
const START: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(1);
/// A sign-in sets its cookies over a few pages: it's through once no new kind of cookie came
/// for this many looks. Firefox can't tell which page it is on: there it takes longer, and
/// much longer without the cookie that YouTube itself sets last.
const SETTLED: u32 = 2;
const SETTLED_BLIND: u32 = 4;
const SETTLED_EARLY: u32 = 30;

/// Shows the sign-in and waits until it's through or its window is closed.
pub fn sign_in(site: Site, profile: &Path) -> Outcome {
    let mut failed = None;
    for (exe, kind) in installed() {
        // What an earlier one left, had the app been closed meanwhile.
        super::delete(profile);
        let res = Window::open(site, &exe, kind, profile).and_then(|window| {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
            rt.block_on(async {
                match kind {
                    Kind::Chromium { port } => chromium(site, &window, port).await,
                    Kind::Gecko => gecko(site, &window, profile).await,
                }
            })
        });
        // The browser is gone by now, `window` with it.
        super::delete(profile);
        match res {
            Ok(outcome) => return outcome,
            // This one can't be used: the next.
            Err(e) => {
                log::warn!("signing in with {}: {e:#}", exe.display());
                failed = Some(e);
            }
        }
    }
    Outcome::Failed(match failed {
        Some(e) => crate::tr!("login-browser-failed", error = format!("{e:#}")),
        None => crate::tr!("login-no-browser").to_owned(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Chromium { port: u16 },
    Gecko,
}

/// The browsers here that can be used, the default one first. Those that greet a new profile
/// with pages of their own, before or over the sign-in, come after all others.
fn installed() -> Vec<(PathBuf, Kind)> {
    let mut found: Vec<(PathBuf, Kind)> = Vec::new();
    for exe in default_browser().into_iter().chain(registered(HKEY_CURRENT_USER)).chain(registered(HKEY_LOCAL_MACHINE)) {
        if !found.iter().any(|(f, _)| f.as_os_str().eq_ignore_ascii_case(&exe))
            && let Some(kind) = kind(&exe)
        {
            found.push((exe, kind));
        }
    }
    found.sort_by_key(|(exe, _)| greets(exe));
    found
}

fn greets(exe: &Path) -> bool {
    let name = exe.file_stem().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    ["phi", "arc", "dia", "comet", "vivaldi", "opera", "launcher"].contains(&name.as_str())
}

/// What a browser is made of, by the files beside it (Chromium's are often in a folder named
/// after the version).
fn kind(exe: &Path) -> Option<Kind> {
    fn holds(dir: &Path, name: &str, depth: u8) -> bool {
        dir.join(name).is_file()
            || depth > 0 && std::fs::read_dir(dir).is_ok_and(|d| d.flatten().any(|e| e.file_type().is_ok_and(|t| t.is_dir()) && holds(&e.path(), name, depth - 1)))
    }
    let dir = exe.parent().filter(|_| exe.is_file())?;
    // A stand-in for an app from the store, or Internet Explorer's.
    if std::env::var_os("SystemRoot").is_some_and(|w| dir.starts_with(w)) {
        return None;
    }
    if dir.join("xul.dll").is_file() {
        return Some(Kind::Gecko);
    }
    if !holds(dir, "icudtl.dat", 2) || forbidden(exe) {
        return None;
    }
    // One that's free now. Asked to pick its own (0), Chromium tells every page that a
    // program drives it, and Google then lets nobody sign in.
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).and_then(|l| l.local_addr()).ok()?.port();
    Some(Kind::Chromium { port })
}

/// Whether a company's policy keeps this browser from being asked: its window would open all
/// the same, and be closed again on someone typing.
fn forbidden(exe: &Path) -> bool {
    let vendor = match exe.file_stem().map(|n| n.to_string_lossy().to_ascii_lowercase()).as_deref() {
        Some("chrome") => r"Google\Chrome",
        Some("msedge") => r"Microsoft\Edge",
        Some("brave") => r"BraveSoftware\Brave",
        _ => return false,
    };
    let key = HSTRING::from(format!(r"SOFTWARE\Policies\{vendor}"));
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().any(|root| {
        let (mut allowed, mut size) = (1u32, 4u32);
        // SAFETY: an out-number of the size given.
        let res = unsafe { RegGetValueW(root, &key, w!("RemoteDebuggingAllowed"), RRF_RT_REG_DWORD, None, Some((&raw mut allowed).cast()), Some(&mut size)) };
        res.is_ok() && allowed == 0
    })
}

fn default_browser() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: an out-buffer of the length passed.
    let res = unsafe { AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, w!("https"), w!("open"), Some(PWSTR(buf.as_mut_ptr())), &mut len) };
    res.is_ok().then(|| PathBuf::from(text(&buf)))
}

/// The browsers that Windows offers as the default one.
fn registered(root: HKEY) -> Vec<PathBuf> {
    const LIST: &str = r"SOFTWARE\Clients\StartMenuInternet";
    let mut found = Vec::new();
    let mut list = HKEY::default();
    // SAFETY: a key opened for reading and closed below; every buffer has the length passed.
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(LIST), None, KEY_READ, &mut list).is_err() {
            return found;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(list, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            let mut command = [0u16; 1024];
            let mut size = size_of_val(&command) as u32;
            let key = HSTRING::from(format!(r"{}\shell\open\command", text(&name)));
            if RegGetValueW(list, &key, PCWSTR::null(), RRF_RT_REG_SZ, None, Some(command.as_mut_ptr().cast()), Some(&mut size)).is_ok() {
                found.push(program(&text(&command)));
            }
        }
        let _ = RegCloseKey(list);
    }
    found
}

fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

/// The program in a command line, which may be in quotes.
fn program(command: &str) -> PathBuf {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default().into(),
        None => {
            let end = command.to_ascii_lowercase().find(".exe").map_or(command.len(), |i| i + 4);
            command[..end].into()
        }
    }
}

/// The browser opened for the sign-in, with every process it starts. They end with it, and
/// with the app.
struct Window {
    job: HANDLE,
    /// Chromium's sign that it runs on the profile made for this. A company's policy can send
    /// it to the listener's own instead, which is then neither read nor closed.
    lock: Option<PathBuf>,
}

impl Window {
    fn open(site: Site, exe: &Path, kind: Kind, profile: &Path) -> Result<Self> {
        std::fs::create_dir_all(profile)?;
        let mut cmd = Command::new(exe);
        match kind {
            Kind::Chromium { port } => {
                // The profile goes afterwards, so nothing asks to keep the password in it.
                std::fs::create_dir_all(profile.join("Default"))?;
                std::fs::write(profile.join("Default").join("Preferences"), r#"{"credentials_enable_service":false,"profile":{"password_manager_enabled":false}}"#)?;
                cmd.arg(format!("--user-data-dir={}", profile.display()))
                    .arg(format!("--remote-debugging-port={port}"))
                    .args(["--no-first-run", "--no-default-browser-check", "--disable-background-mode", "--allow-browser-signin=false", "--do-not-de-elevate"])
                    // Google binds a sign-in from a browser that offers device-bound sessions to
                    // a key only that browser holds, so the copy the app takes would stop working
                    // after some hours. Without them it signs in the way it does with Firefox.
                    .arg("--disable-features=DeviceBoundSessions,EnableBoundSessionCredentials")
                    .args(chromium_proxy(&crate::proxy::for_window()));
            }
            Kind::Gecko => {
                std::fs::write(profile.join("user.js"), gecko_prefs(&crate::proxy::for_window()))?;
                // A waiting update isn't put in now: it would make the listener's own windows restart.
                cmd.env("MOZ_DISABLE_UPDATE_PROCESSING", "1");
                cmd.arg("-profile").arg(profile).args(["-no-remote", "-new-instance", "--wait-for-browser"]);
            }
        }
        // SAFETY: a new job object, which `Window` closes.
        let window = unsafe {
            let window = Self { job: CreateJobObjectW(None, PCWSTR::null())?, lock: matches!(kind, Kind::Chromium { .. }).then(|| profile.join("lockfile")) };
            window.ends_with_app(true)?;
            window
        };
        let mut child = cmd.arg(site.start()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        // SAFETY: both handles are open.
        if let Err(e) = unsafe { AssignProcessToJobObject(window.job, HANDLE(child.as_raw_handle())) } {
            let _ = child.kill();
            return Err(e.into());
        }
        Ok(window)
    }

    fn ends_with_app(&self, yes: bool) -> windows::core::Result<()> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        if yes {
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        }
        // SAFETY: the job's handle and a struct of the size given.
        unsafe { SetInformationJobObject(self.job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32) }
    }

    /// Whether the browser is on the profile made for this sign-in.
    fn is_ours(&self) -> bool {
        self.lock.as_ref().is_none_or(|l| l.exists())
    }

    /// Whether any of its processes still runs. The first one may only have started the rest.
    fn is_open(&self) -> bool {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: an out-struct of the size given.
        let res = unsafe { QueryInformationJobObject(Some(self.job), JobObjectBasicAccountingInformation, (&raw mut info).cast(), size_of_val(&info) as u32, None) };
        res.is_ok() && info.ActiveProcesses > 0
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the job's own handle, closed only here.
        unsafe {
            if !self.is_ours() && self.is_open() && self.ends_with_app(false).is_ok() {
                let _ = CloseHandle(self.job);
                return;
            }
            let _ = TerminateJobObject(self.job, 0);
            // Their files are free to delete once they're gone.
            for _ in 0..60 {
                if !self.is_open() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = CloseHandle(self.job);
        }
    }
}

/// Browsers follow Windows' proxy by themselves: only one set in the app, or none at all,
/// needs saying.
fn chromium_proxy(setting: &Setting) -> Option<String> {
    match (setting, setting.resolve()) {
        (Setting::Off, _) => Some("--no-proxy-server".into()),
        (Setting::Custom(_), Some(p)) => {
            let scheme = if p.scheme().starts_with("socks") { "socks5" } else { p.scheme() };
            Some(format!("--proxy-server={scheme}://{}:{}", p.host_str().unwrap_or_default(), p.port_or_known_default().unwrap_or(8080)))
        }
        _ => None,
    }
}

/// The new profile's settings: the page asked for comes up without questions, and the cookies
/// can be read while the browser runs.
fn gecko_prefs(proxy: &Setting) -> String {
    let mut prefs: Vec<(&str, Value)> = vec![
        ("storage.sqlite.exclusiveLock.enabled", false.into()),
        // Private windows keep cookies in memory only.
        ("browser.privatebrowsing.autostart", false.into()),
        // Mullvad's, which files cookies under the page's address.
        ("privacy.firstparty.isolate", false.into()),
        ("browser.aboutwelcome.enabled", false.into()),
        ("zen.welcome-screen.seen", true.into()),
        ("browser.shell.checkDefaultBrowser", false.into()),
        ("browser.startup.homepage_override.mstone", "ignore".into()),
        ("signon.rememberSignons", false.into()),
    ];
    match (proxy, proxy.resolve()) {
        (Setting::Off, _) => prefs.push(("network.proxy.type", 0.into())),
        (Setting::Custom(_), Some(p)) => {
            let (host, port) = (p.host_str().unwrap_or_default().to_owned(), p.port_or_known_default().unwrap_or(8080));
            prefs.push(("network.proxy.type", 1.into()));
            if p.scheme().starts_with("socks") {
                prefs.extend([("network.proxy.socks", host.into()), ("network.proxy.socks_port", port.into()), ("network.proxy.socks_remote_dns", true.into())]);
            } else {
                prefs.extend([("network.proxy.http", host.clone().into()), ("network.proxy.http_port", port.into()), ("network.proxy.ssl", host.into()), ("network.proxy.ssl_port", port.into())]);
            }
        }
        _ => {}
    }
    prefs.iter().map(|(name, value)| format!("user_pref(\"{name}\", {value});\n")).collect()
}

struct Cookie {
    /// `.youtube.com` for its subdomains too, `music.youtube.com` for that host alone.
    domain: String,
    path: String,
    name: String,
    value: String,
}

/// Notices when a sign-in is through.
#[derive(Default)]
struct Watch {
    names: BTreeSet<String>,
    same: u32,
}

impl Watch {
    /// The session in `cookies`, once they've settled.
    fn look(&mut self, site: Site, cookies: &[Cookie], settled: u32) -> Option<String> {
        let host = site.home().trim_start_matches("https://").trim_end_matches('/');
        let sent: Vec<&Cookie> = cookies
            .iter()
            .filter(|c| c.path == "/" && c.domain.strip_prefix('.').map_or(c.domain == host, |d| host == d || host.ends_with(&c.domain)))
            .collect();
        let session = sent.iter().find(|c| c.name == site.session_cookie() && !c.value.is_empty())?;
        let names: BTreeSet<String> = sent.iter().map(|c| c.name.clone()).collect();
        self.same = if names == self.names { self.same + 1 } else { 0 };
        self.names = names;
        (self.same >= settled).then(|| match site {
            Site::Spotify => session.value.clone(),
            Site::Google => sent.iter().map(|c| format!("{}={}", c.name, c.value)).collect::<Vec<_>>().join("; "),
        })
    }
}

/// An error means that this browser can't be used.
async fn chromium(site: Site, window: &Window, port: u16) -> Result<Outcome> {
    let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(2)).build()?;
    let started = Instant::now();
    let address = loop {
        if let Ok(res) = http.get(format!("http://127.0.0.1:{port}/json/version")).send().await
            && let Ok(about) = res.text().await.map_err(anyhow::Error::from).and_then(|t| Ok(serde_json::from_str::<Value>(&t)?))
            && let Some(address) = about["webSocketDebuggerUrl"].as_str()
            && address.starts_with(&format!("ws://127.0.0.1:{port}/"))
        {
            break address.to_owned();
        }
        if !window.is_open() {
            bail!("the browser closed again");
        }
        if started.elapsed() > START {
            bail!("the browser didn't answer");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    if !window.is_ours() {
        bail!("the browser is set to always use its own profile");
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(address).await?;
    let mut asked = 0;
    // The browser itself is asked, never a page: those are the listener's and the service's.
    let mut ask = async |method: &str| -> Result<Value> {
        asked += 1;
        socket.send(Message::text(json!({ "id": asked, "method": method }).to_string())).await?;
        tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(message) = socket.next().await {
                if let Message::Text(t) = message?
                    && let Ok(mut v) = serde_json::from_str::<Value>(&t)
                    && v["id"] == asked
                {
                    if let Some(e) = v["error"]["message"].as_str() {
                        bail!("{method}: {e}");
                    }
                    return Ok(v["result"].take());
                }
            }
            bail!("the browser hung up")
        })
        .await
        .context("the browser stopped answering")?
    };
    let (mut watch, mut empty) = (Watch::default(), 0);
    loop {
        tokio::time::sleep(EVERY).await;
        let looked = async {
            let targets = ask("Target.getTargets").await?;
            let pages: Vec<&str> = targets["targetInfos"].as_array().into_iter().flatten().filter(|t| t["type"] == "page").filter_map(|t| t["url"].as_str()).collect();
            // Its window closed, though the browser itself goes on.
            empty = if pages.is_empty() { empty + 1 } else { 0 };
            if !pages.iter().any(|u| u.starts_with(site.home())) {
                return Ok(None);
            }
            let found = ask("Storage.getCookies").await?;
            anyhow::Ok(watch.look(site, &chromium_cookies(site, &found), SETTLED))
        }
        .await;
        match looked {
            Ok(Some(session)) => return Ok(Outcome::Cookie(session)),
            Ok(None) if empty > 2 => return Ok(Outcome::Cancelled),
            Ok(None) => {}
            Err(e) => {
                // Closing the window ends the browser, and with it the connection.
                for _ in 0..5 {
                    tokio::time::sleep(EVERY).await;
                    if !window.is_open() {
                        return Ok(Outcome::Cancelled);
                    }
                }
                return Ok(Outcome::Failed(crate::tr!("login-browser-failed", error = format!("{e:#}"))));
            }
        }
    }
}

/// Some cookies are kept apart by the site whose page set them (a partition): this one's own
/// go along, those from inside other sites' pages don't.
fn partition(site: Site) -> &'static str {
    match site {
        Site::Google => "youtube.com",
        Site::Spotify => "spotify.com",
    }
}

fn chromium_cookies(site: Site, found: &Value) -> Vec<Cookie> {
    let text = |c: &Value, key: &str| c[key].as_str().unwrap_or_default().to_owned();
    let own = format!("https://{}", partition(site));
    let own = found["cookies"].as_array().into_iter().flatten().filter(|c| {
        let key = &c["partitionKey"];
        key.is_null() || key["topLevelSite"] == own && key["hasCrossSiteAncestor"] != true
    });
    own.map(|c| Cookie { domain: text(c, "domain"), path: text(c, "path"), name: text(c, "name"), value: text(c, "value") }).collect()
}

/// An error means that this browser can't be used.
async fn gecko(site: Site, window: &Window, profile: &Path) -> Result<Outcome> {
    let started = Instant::now();
    let (mut watch, mut read) = (Watch::default(), false);
    loop {
        tokio::time::sleep(EVERY).await;
        let cookies = gecko_cookies(site, &profile.join("cookies.sqlite"));
        read |= cookies.is_ok();
        match cookies {
            Ok(cookies) => {
                let arrived = !matches!(site, Site::Google) || cookies.iter().any(|c| c.name == "LOGIN_INFO");
                if let Some(session) = watch.look(site, &cookies, if arrived { SETTLED_BLIND } else { SETTLED_EARLY }) {
                    return Ok(Outcome::Cookie(session));
                }
            }
            Err(e) if !read && started.elapsed() > START => return Err(e.context("the browser's cookies can't be read")),
            // Not there yet, or being written.
            Err(_) => {}
        }
        if !window.is_open() {
            if !read {
                bail!("the browser closed again");
            }
            return Ok(Outcome::Cancelled);
        }
    }
}

fn gecko_cookies(site: Site, file: &Path) -> Result<Vec<Cookie>> {
    use rusqlite::{Connection, OpenFlags};
    let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.busy_timeout(Duration::from_millis(500))?;
    let own = format!("^partitionKey=%28https%2C{}%29", partition(site));
    let mut rows = db.prepare("SELECT host, path, name, value FROM moz_cookies WHERE originAttributes IN ('', ?1)")?;
    let cookies = rows.query_map([own], |r| Ok(Cookie { domain: r.get(0)?, path: r.get(1)?, name: r.get(2)?, value: r.get(3)? }))?;
    Ok(cookies.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(domain: &str, name: &str, value: &str) -> Cookie {
        Cookie { domain: domain.into(), path: "/".into(), name: name.into(), value: value.into() }
    }

    #[test]
    fn a_browser_with_a_welcome_of_its_own_comes_last() {
        let mut all = [r"C:\Program Files\Phi Browser\Phi.exe", r"C:\Edge\msedge.exe", r"C:\Program Files\LibreWolf\librewolf.exe"].map(Path::new);
        all.sort_by_key(|exe| greets(exe));
        assert_eq!(all.map(|exe| exe.file_name().unwrap().to_str().unwrap()), ["msedge.exe", "librewolf.exe", "Phi.exe"]);
    }

    #[test]
    fn a_program_is_found_in_its_command() {
        for (command, exe) in [
            (r#""C:\Program Files\Mozilla Firefox\firefox.exe" -osint -url "%1""#, r"C:\Program Files\Mozilla Firefox\firefox.exe"),
            (r"C:\Program Files\LibreWolf\librewolf.exe", r"C:\Program Files\LibreWolf\librewolf.exe"),
            (r"C:\Opera\Launcher.EXE --single-argument %1", r"C:\Opera\Launcher.EXE"),
            ("", ""),
        ] {
            assert_eq!(program(command), PathBuf::from(exe));
        }
    }

    #[test]
    fn a_sign_in_is_through_once_its_cookies_settle() {
        let mut watch = Watch::default();
        let mut cookies = vec![cookie("accounts.google.com", "SID", "google's"), cookie(".youtube.com", "VISITOR", "v")];
        for _ in 0..5 {
            assert_eq!(watch.look(Site::Google, &cookies, 2), None, "signed out");
        }
        cookies.push(cookie(".youtube.com", "SAPISID", "s"));
        assert_eq!(watch.look(Site::Google, &cookies, 2), None);
        assert_eq!(watch.look(Site::Google, &cookies, 2), None);
        cookies.push(cookie("music.youtube.com", "HOST", "h"));
        // Another host's, one that isn't this host's own, and one of another path.
        cookies.push(cookie("youtube.com", "OTHER", "o"));
        cookies.push(cookie(".evilyoutube.com", "EVIL", "e"));
        cookies.push(Cookie { path: "/youtubei".into(), ..cookie(".youtube.com", "DEEP", "d") });
        assert_eq!(watch.look(Site::Google, &cookies, 2), None, "one more came");
        // A value may change at any time.
        cookies[1].value = "w".into();
        assert_eq!(watch.look(Site::Google, &cookies, 2), None);
        assert_eq!(watch.look(Site::Google, &cookies, 2).as_deref(), Some("VISITOR=w; SAPISID=s; HOST=h"));

        let spotify = [cookie(".spotify.com", "sp_dc", "token"), cookie(".spotify.com", "sp_t", "t")];
        let mut watch = Watch::default();
        assert_eq!((0..3).map(|_| watch.look(Site::Spotify, &spotify, 2)).collect::<Vec<_>>(), [None, None, Some("token".into())]);
    }

    #[test]
    fn chromiums_answer_is_read_without_other_sites_cookies() {
        let answer = json!({ "cookies": [
            { "domain": ".youtube.com", "path": "/", "name": "SAPISID", "value": "s" },
            { "domain": ".youtube.com", "path": "/", "name": "YSC", "value": "y", "partitionKey": { "topLevelSite": "https://youtube.com", "hasCrossSiteAncestor": false } },
            { "domain": ".youtube.com", "path": "/", "name": "PART", "value": "p", "partitionKey": { "topLevelSite": "https://a.example", "hasCrossSiteAncestor": true } },
        ]});
        let cookies = chromium_cookies(Site::Google, &answer);
        assert_eq!(cookies.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["SAPISID", "YSC"]);
        assert!(chromium_cookies(Site::Google, &json!({})).is_empty());
    }

    #[test]
    fn firefoxs_cookies_are_read_while_it_writes_them() {
        let dir = std::env::temp_dir().join(format!("umbra-gecko-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("cookies.sqlite");
        assert!(gecko_cookies(Site::Spotify, &file).is_err(), "not there yet");
        let db = rusqlite::Connection::open(&file).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode = WAL; CREATE TABLE moz_cookies (id INTEGER PRIMARY KEY, originAttributes TEXT NOT NULL DEFAULT '', name TEXT, value TEXT, host TEXT, path TEXT);
             INSERT INTO moz_cookies (name, value, host, path) VALUES ('sp_dc', 'token', '.spotify.com', '/');
             INSERT INTO moz_cookies (originAttributes, name, value, host, path) VALUES ('^partitionKey=%28https%2Ca.example%29', 'sp_dc', 'other', '.spotify.com', '/');
             INSERT INTO moz_cookies (originAttributes, name, value, host, path) VALUES ('^partitionKey=%28https%2Cspotify.com%29', 'own', 'too', '.spotify.com', '/');",
        )
        .unwrap();
        let cookies = gecko_cookies(Site::Spotify, &file).unwrap();
        assert_eq!(cookies.iter().map(|c| (c.domain.as_str(), c.value.as_str())).collect::<Vec<_>>(), [(".spotify.com", "token"), (".spotify.com", "too")]);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_proxy_set_in_the_app_is_told_to_the_browser() {
        assert_eq!(chromium_proxy(&Setting::System), None);
        assert_eq!(chromium_proxy(&Setting::Off).as_deref(), Some("--no-proxy-server"));
        assert_eq!(chromium_proxy(&Setting::Custom("socks5://user:pw@10.0.0.1:1080".into())).as_deref(), Some("--proxy-server=socks5://10.0.0.1:1080"));
        assert!(!gecko_prefs(&Setting::System).contains("network.proxy"));
        assert!(gecko_prefs(&Setting::Off).contains("user_pref(\"network.proxy.type\", 0);\n"));
        let http = gecko_prefs(&Setting::Custom("http://10.0.0.1:3128".into()));
        assert!(http.contains("user_pref(\"network.proxy.ssl\", \"10.0.0.1\");\n") && http.contains("user_pref(\"network.proxy.ssl_port\", 3128);\n"), "{http}");
    }

    /// Opens every browser that's installed, each with a profile of its own, and gives that
    /// a made-up session. `cargo test -- --ignored a_real_browser`.
    #[test]
    #[ignore = "opens the browsers that are installed"]
    fn a_real_browser_gives_the_session_and_leaves_nothing() {
        let found = installed();
        assert!(!found.is_empty());
        for (n, (exe, kind)) in found.into_iter().enumerate() {
            let profile = std::env::temp_dir().join(format!("umbra-sign-in-{}-{n}", std::process::id()));
            let window = Window::open(Site::Google, &exe, kind, &profile).unwrap();
            let started = Instant::now();
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let outcome = rt.block_on(async {
                let (plant, watch) = match kind {
                    Kind::Chromium { port } => (tokio::spawn(plant_in_chromium(port)), chromium(Site::Google, &window, port).await),
                    Kind::Gecko => (tokio::task::spawn_blocking({ let p = profile.clone(); move || plant_in_gecko(&p) }), gecko(Site::Google, &window, &profile).await),
                };
                plant.await.unwrap();
                watch.unwrap()
            });
            let Outcome::Cookie(header) = outcome else { panic!("{}: no session", exe.display()) };
            assert!(header.split("; ").any(|c| c == "SAPISID=made-up"), "{}", exe.display());
            drop(window);
            super::super::delete(&profile);
            assert!(!profile.exists(), "{}: its profile is still there", exe.display());
            println!("{} ({kind:?}): {:?}, {} cookies", exe.display(), started.elapsed(), header.split("; ").count());
        }
    }

    /// The home page itself asks someone signed out about cookies, on another address.
    async fn plant_in_chromium(port: u16) {
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let about = loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if let Ok(res) = http.get(format!("http://127.0.0.1:{port}/json/version")).send().await {
                break serde_json::from_str::<Value>(&res.text().await.unwrap()).unwrap();
            }
        };
        tokio::time::sleep(Duration::from_secs(3)).await;
        let (mut socket, _) = tokio_tungstenite::connect_async(about["webSocketDebuggerUrl"].as_str().unwrap()).await.unwrap();
        let set = json!({ "id": 1, "method": "Storage.setCookies", "params": { "cookies": [{ "domain": ".youtube.com", "path": "/", "name": "SAPISID", "value": "made-up", "secure": true }] } });
        let go = json!({ "id": 2, "method": "Target.createTarget", "params": { "url": format!("{}robots.txt", Site::Google.home()) } });
        for message in [set, go] {
            socket.send(Message::text(message.to_string())).await.unwrap();
            socket.next().await.unwrap().unwrap();
        }
    }

    fn plant_in_gecko(profile: &Path) {
        let file = profile.join("cookies.sqlite");
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(500));
            if gecko_cookies(Site::Google, &file).is_ok_and(|c| !c.is_empty()) {
                break;
            }
        }
        let db = rusqlite::Connection::open(&file).unwrap();
        db.busy_timeout(Duration::from_secs(5)).unwrap();
        db.execute(
            "INSERT INTO moz_cookies (originAttributes, name, value, host, path, expiry, lastAccessed, creationTime, isSecure, isHttpOnly) VALUES
             ('', 'SAPISID', 'made-up', '.youtube.com', '/', 4000000000, 0, 0, 1, 0), ('', 'LOGIN_INFO', 'made-up', '.youtube.com', '/', 4000000000, 0, 1, 1, 0)",
            [],
        )
        .unwrap();
    }
}
