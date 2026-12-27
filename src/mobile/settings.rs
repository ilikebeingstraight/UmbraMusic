//! The phone's settings: the two sign-ins, how music sounds and goes on, and what Umbra is made from.

use std::sync::{Arc, atomic::Ordering};

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, reveal, widgets};
use super::look::{self, Role};
use super::nav;
use super::parts::{Icon, M, Pen};
use crate::backend::Req;
use crate::theme::icon;
use crate::transfer::Account;

#[path = "notices.rs"]
mod notices;
use notices::NOTICES;

const SITE: &str = "https://github.com/ilikebeingstraight/UmbraMusic";

/// Which page of the settings is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sub {
    #[default]
    None,
    EasySound,
    EasyLyrics,
    EasyLook,
    EasyHome,
    EasyDownloads,
    /// The list of those with everything on them.
    Advanced,
    Playback,
    Accounts,
    Language,
    Interface,
    MusicLanguage,
    Country,
    Content,
    Storage,
    ClearCache,
    Privacy,
    ClearHistory,
    MostPlayed,
    ExportHistory,
    Downloads,
    ConfirmCleanup,
    DownloadOptions,
    DownloadFolder,
    MoveFiles,
    Synced,
    SyncPlaylist,
    SyncConfirm,
    Sources,
    ConfirmSource,
    Network,
    Output,
    Backup,
    BackupExport,
    BackupImport,
    About,
    Equalizer,
    Widgets,
    /// The shadow of a press on them; its way back leads to them.
    Shadow,
    /// The song they're shown with there; back to them, too.
    Song,
    Licences,
    Notice(usize),
    HiddenHome,
    HomeOptions,
    Appearance,
    Launcher,
    Themes,
    Channels,
    Connections,
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-settings");
    match app.mobile.sub {
        Sub::None | Sub::Advanced => return super::preferences::draw(app, pen, at),
        Sub::EasySound | Sub::EasyLyrics | Sub::EasyLook | Sub::EasyHome | Sub::EasyDownloads => return super::simple::draw(app, pen, at),
        Sub::Language | Sub::Interface | Sub::MusicLanguage | Sub::Country => return super::language::draw(app, pen, at),
        Sub::Content => return super::content::draw(app, pen, at),
        Sub::HomeOptions => return super::home_options::draw(app, pen, at),
        Sub::HiddenHome => return super::home::hidden(app, pen, at),
        Sub::Appearance => return super::appearance::draw(app, pen, at),
        Sub::Launcher => return super::launcher::draw(app, pen, at),
        Sub::Themes => return super::themes::draw(app, pen, at),
        Sub::Channels => return super::accounts::draw(app, pen, at),
        Sub::Connections => return super::scrobbling::draw(app, pen, at),
        Sub::Storage | Sub::ClearCache => return super::storage::draw(app, pen, at),
        Sub::Privacy | Sub::ClearHistory | Sub::MostPlayed => return super::privacy::draw(app, pen, at),
        Sub::ExportHistory => return super::exports::confirm(app, pen, at),
        Sub::Downloads | Sub::ConfirmCleanup => return super::offline::settings(app, pen, at),
        Sub::DownloadOptions => return super::download_options::draw(app, pen, at),
        Sub::DownloadFolder | Sub::MoveFiles => return super::document_tree::draw(app, pen, at),
        Sub::Synced | Sub::SyncPlaylist | Sub::SyncConfirm => return super::sync_lists::draw(app, pen, at),
        Sub::Sources | Sub::ConfirmSource => return super::sources::draw(app, pen, at),
        Sub::Backup | Sub::BackupImport | Sub::BackupExport => return super::backup::draw(app, pen, at),
        Sub::Output => return super::output::draw(app, pen, at),
        Sub::Network => return super::network::draw(app, pen, at),
        Sub::Accounts | Sub::Playback | Sub::About => {}
        Sub::Equalizer => return super::sound::draw(app, pen, at),
        Sub::Widgets => return super::homescreen::draw(app, pen, at),
        Sub::Shadow => return super::homescreen::shadow(app, pen, at),
        Sub::Song => return super::songpick::draw(app, pen, at),
        Sub::Licences => return licences(app, pen, id.with("licences"), at),
        Sub::Notice(i) => return notice(app, pen, id.with("notice"), at, i),
    }
    let sub = app.mobile.sub;
    let y = head(app, pen, id, at, super::preferences::title(sub));
    if sub == Sub::Accounts {
        return accounts(app, pen, id, y);
    }
    if sub == Sub::Playback {
        return playback(app, pen, id, y);
    }
    about(app, pen, y)
}

fn accounts(app: &mut App, pen: &mut Pen, id: Id, mut y: f32) -> f32 {
    y = youtube(app, pen, y, id.with("yt")) + 12.0;
    y = super::accounts::entry(app, pen, y);
    spotify(app, pen, y, id.with("sp"))
}

fn playback(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let (next, tapped) = toggle(pen, y, id.with("hq"), tr!("settings-high-quality-audio"), tr!("settings-high-quality-audio-desc"), app.high_quality);
    if tapped {
        app.high_quality = !app.high_quality;
        app.backend.set_high_quality(app.high_quality);
    }
    let (next, tapped) = toggle(pen, next, id.with("auto"), tr!("settings-autoplay"), tr!("settings-autoplay-desc"), app.autoplay);
    if tapped {
        app.autoplay = !app.autoplay;
    }
    let sound = if app.eq_on { super::sound::preset(app) } else { tr!("player-sleep-off") };
    if row(pen, next, id.with("eq"), tr!("settings-equalizer"), sound) {
        app.mobile.sub = Sub::Equalizer;
    }
    let mut y = super::listening::settings_links(app, pen, next + 56.0) + 26.0;
    // A Xiaomi holds apps that aren't on its list at 60, unless this was run once.
    let held = crate::platform::get().held_at();
    if held > 0 {
        let (end, tapped) = pen.card(y - 12.0, id.with("held"), &tr!("phone-rate-held", rate = held), tr!("phone-rate-held-why"), tr!("phone-rate-copy"));
        if tapped {
            crate::platform::get().copy("adb shell pm grant music.umbra.app android.permission.WRITE_SECURE_SETTINGS");
            app.toast(tr!("phone-rate-copied"));
        }
        y = end + 26.0;
    }

    y
}

fn about(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    // What it is, on its own cloth.
    let cloth = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 148.0));
    if pen.sees(cloth) {
        pen.folds(cloth, 0.85);
        let mid = cloth.center();
        reveal::wordmark(pen.ui.painter(), pos2(mid.x, mid.y - 18.0), 148.0);
        let version = tr!("settings-version", version = crate::update::build_version());
        pen.write(pos2(mid.x, mid.y + 20.0), Align::Center, Role::Body, version.trim_end_matches('.'), pen.look.ink2, 260.0);
        pen.write(pos2(mid.x, mid.y + 42.0), Align::Center, Role::Body, tr!("phone-set-about-origin"), pen.look.ink3, pen.wide() - 40.0);
    }
    super::about::draw(app, pen, cloth.bottom())
}

/// Back, and the page's name.
pub fn head(app: &mut App, pen: &mut Pen, id: Id, at: f32, title: &str) -> f32 {
    let y = pen.top + 30.0 - at;
    if pen.icon(id.with("back"), pos2(pen.left + 28.0, y), Icon::Glyph(icon::CHEVRON_LEFT), 26.0, pen.look.ink) {
        nav::back(app, pen.ui.ctx());
    }
    pen.write(pos2(pen.left + 54.0, y), Align::Min, Role::Title, title, pen.look.ink, pen.wide() - 80.0);
    y + 44.0
}

fn youtube(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let busy = app.signing_in.load(Ordering::Relaxed);
    let retry = app.mobile.retry_google_logout;
    let name = if retry {
        tr!("ui-try-again")
    } else if app.logged_in {
        app.account_name.as_deref().unwrap_or_else(|| tr!("status-signed-in"))
    } else {
        tr!("settings-not-signed-in")
    };
    let (end, tapped) = account(pen, y, id, "YouTube Music", name, app.logged_in || retry, busy);
    if tapped && retry {
        leave_youtube(app);
    } else if tapped && app.logged_in {
        app.mobile.sign_out = Some(SignOut::YouTube);
    } else if tapped {
        app.start_sign_in(pen.ui.ctx());
    }
    end
}

/// The account to sign out of, asked about over the page: a tap too many would end a sign-in
/// that takes a while to get back.
#[derive(Clone, Copy, PartialEq)]
pub enum SignOut {
    YouTube,
    Spotify,
}

pub fn sign_out(app: &mut App, pen: &mut Pen) {
    let Some(of) = app.mobile.sign_out else { return };
    if !app.settings_open || app.mobile.sub != Sub::Accounts || app.np_open {
        app.mobile.sign_out = None;
        return;
    }
    if super::sheets::active(app) || app.dialog.is_some() {
        return;
    }
    let (id, name) = (Id::unique("m-sign-out"), if of == SignOut::YouTube { "YouTube Music" } else { "Spotify" });
    let Some(yes) = super::sheets::confirm(pen, id.with(name), tr!("settings-sign-out"), &tr!("phone-set-sign-out-why", name = name), tr!("settings-sign-out"), false) else { return };
    app.mobile.sign_out = None;
    match of {
        _ if !yes => {}
        SignOut::YouTube if app.logged_in => leave_youtube(app),
        SignOut::YouTube => {}
        SignOut::Spotify => leave_spotify(app),
    }
}

fn leave_youtube(app: &mut App) {
    app.settle_now();
    app.backend.request(Req::Logout);
}

fn leave_spotify(app: &mut App) {
    app.xfer.pending.clear();
    app.transfer.set_cookie(None, &app.backend);
    app.xfer.picked.clear();
    app.mobile.retry_spotify_logout = cfg!(target_os = "android") && !crate::backend::android_logout_complete(app.backend.data_dir(), true);
    if app.mobile.retry_spotify_logout {
        app.toast(tr!("backend-error", operation = tr!("settings-sign-out"), error = tr!("ui-try-again")));
    }
}

fn spotify(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let of = app.transfer.clone();
    of.ensure_account(&app.backend);
    let who = of.account.lock().unwrap().clone();
    let busy = of.signing_in.load(Ordering::Relaxed) || matches!(who, Account::Unknown | Account::Loading);
    let (text, signed_in) = match who {
        Account::SignedIn { name, .. } if !name.is_empty() => (name, true),
        Account::SignedIn { .. } => (tr!("status-signed-in").to_owned(), true),
        Account::Unknown | Account::Loading => (tr!("transfer-checking-sign-in").to_owned(), true),
        Account::SignedOut if app.mobile.retry_spotify_logout => (tr!("ui-try-again").to_owned(), true),
        Account::SignedOut => (tr!("settings-not-signed-in").to_owned(), false),
        Account::Failed(why) => (why, false),
    };
    let (end, tapped) = account(pen, y, id, "Spotify", &text, signed_in, busy);
    if tapped && app.mobile.retry_spotify_logout {
        leave_spotify(app);
    } else if tapped && signed_in {
        app.mobile.sign_out = Some(SignOut::Spotify);
    } else if tapped {
        app.start_spotify_sign_in(pen.ui.ctx());
    }
    end
}

#[test]
fn signing_out_is_asked_about_and_back_keeps_the_account() {
    use super::privacy::tests::tap;
    let mut app = App::for_tests();
    let (size, mut now) = ([360.0, 640.0], 0.0);
    let ctx = app.ctx.clone();
    (app.logged_in, app.settings_open, app.mobile.sub) = (true, true, Sub::Accounts);
    let button = Id::unique("m-settings").with("yt");
    let left = |app: &crate::ui::testing::Tested| app.asked().iter().filter(|r| matches!(r, Req::Logout)).count();
    tap(&mut app, &mut now, size, button);
    assert!(app.mobile.sign_out.is_some());
    assert!(nav::back(&mut app, &ctx));
    assert!(app.mobile.sign_out.is_none() && app.settings_open && app.mobile.sub == Sub::Accounts);
    assert_eq!(left(&app), 0);
    tap(&mut app, &mut now, size, button);
    tap(&mut app, &mut now, size, Id::unique("m-sign-out").with("YouTube Music").with("yes"));
    assert_eq!(left(&app), 1);
}

#[test]
fn a_failed_logout_is_retryable_until_the_last_copy_is_gone() {
    use crate::backend::{Resp, android_logout_complete};
    let mut app = App::for_tests();
    let dir = app.backend.data_dir();
    let legacy = dir.join("rustypipe_cache.json");
    std::fs::write(&legacy, r#"{"auth_cookie":{}}"#).unwrap();
    assert!(!android_logout_complete(dir, false));
    std::fs::write(&legacy, r#"{"clients":{}}"#).unwrap();
    assert!(android_logout_complete(dir, false));
    std::fs::create_dir(dir.join("spotify_sp_dc.secret")).unwrap();
    assert!(!android_logout_complete(dir, true));
    let (tx, rx) = crossbeam_channel::unbounded();
    app.ch.resp_rx = rx;
    app.logged_in = true;
    tx.send(Resp::LogoutFailed).unwrap();
    app.pass(0.1);
    assert!(!app.logged_in && app.mobile.retry_google_logout);
    tx.send(Resp::LoggedIn(false)).unwrap();
    app.pass(0.1);
    assert!(!app.mobile.retry_google_logout);
}

/// Whose account it is, with the button that signs in or out.
fn account(pen: &mut Pen, y: f32, id: Id, title: &str, who: &str, signed_in: bool, busy: bool) -> (f32, bool) {
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 84.0));
    if !pen.sees(rect) {
        return (rect.bottom(), false);
    }
    let look = pen.look.clone();
    pen.raised(rect, 28.0, 0.0);
    let label = if busy { tr!("ui-loading") } else if signed_in { tr!("settings-sign-out") } else { tr!("settings-sign-in") };
    let w = pen.pill_width(label);
    let (x, room) = (rect.left() + 20.0, rect.width() - w - 20.0 - 18.0 - 14.0);
    pen.write(pos2(x, rect.center().y - 11.0), Align::Min, Role::Row, title, look.ink, room);
    pen.write(pos2(x, rect.center().y + 11.0), Align::Min, Role::Body, who, look.ink3, room);
    let tapped = pen.pill(id, rect.right() - 18.0 - w, rect.center().y - 24.0, label, !signed_in && !busy).0;
    (rect.bottom(), tapped && !busy)
}

/// A setting that's on or off, as tall as its words need. Returns its end.
pub fn toggle(pen: &mut Pen, y: f32, id: Id, title: &str, why: &str, on: bool) -> (f32, bool) {
    let w = pen.wide() - 2.0 * M - 76.0;
    let label = widgets::galley_wrapped(pen.ui, title, look::typed(Role::Row, pen.look.text).font, pen.look.ink, w, 4);
    let g = widgets::galley_wrapped(pen.ui, why, look::typed(Role::Body, pen.look.text).font, pen.look.ink3, w, 12);
    let height = (label.size().y + g.size().y + 28.0).max(64.0);
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), height));
    (rect.bottom(), pen.sees(rect) && pen.switch_row(id, rect, M, label, g, on))
}

/// A line that leads somewhere. `now`: what's chosen there.
pub fn row(pen: &mut Pen, y: f32, id: Id, title: &str, now: &str) -> bool {
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 56.0));
    if !pen.sees(rect) {
        return false;
    }
    let tap = pen.button(id, rect, false, title);
    pen.lit(rect, tap.press);
    let (x, mid, w) = (rect.left() + M, rect.center().y, rect.width() - M - 46.0);
    let stack = !now.is_empty() && pen.text(Role::Row, title, pen.look.ink, f32::INFINITY).size().x
        + pen.text(Role::Body, now, pen.look.ink3, f32::INFINITY).size().x + 12.0 > w;
    if stack {
        pen.write(pos2(x, mid - 11.0), Align::Min, Role::Row, title, pen.look.ink, w);
        pen.write(pos2(x, mid + 11.0), Align::Min, Role::Body, now, pen.look.ink3, w);
    } else {
        let said = pen.write(pos2(x + w, mid), Align::Max, Role::Body, now, pen.look.ink3, w);
        pen.write(pos2(x, mid), Align::Min, Role::Row, title, pen.look.ink, said.left() - x - 10.0);
    }
    widgets::icon_at(pen.ui, pos2(rect.right() - 30.0, rect.center().y), icon::CHEVRON_RIGHT, 18.0, pen.look.ink3);
    tap.tapped
}

/// What's in Umbra and whose it is.
fn licences(app: &mut App, pen: &mut Pen, id: Id, at: f32) -> f32 {
    let mut y = head(app, pen, id, at, tr!("phone-licenses"));
    let (x, w, look) = (pen.left + M, pen.wide() - 2.0 * M, pen.look.clone());
    for (title, text) in [
        ("Umbra", tr!("phone-set-about-credits")),
        (tr!("recognize-song"), tr!("phone-lib-recognition-credit")),
        (tr!("settings-lyrics"), tr!("settings-about-lyrics-sources")),
        (tr!("settings-background"), tr!("settings-about-background-credit")),
        (tr!("settings-fonts-and-icons"), tr!("phone-set-about-fonts")),
    ] {
        pen.write(pos2(x, y + 12.0), Align::Min, Role::Row, title, look.ink, w);
        y += 28.0 + pen.lines(pos2(x, y + 26.0), Align::Min, Role::Body, text, look.ink3, w, usize::MAX) + 18.0;
    }
    if row(pen, y, id.with("source"), tr!("phone-source-code"), "") {
        pen.ui.ctx().open_url(egui::OpenUrl::new_tab(SITE));
    }
    y += 66.0;
    for (i, &(title, _)) in NOTICES.iter().enumerate() {
        if row(pen, y, id.with(i), title, "") {
            app.mobile.sub = Sub::Notice(i);
        }
        y += 56.0;
    }
    y
}

fn notice(app: &mut App, pen: &mut Pen, id: Id, at: f32, i: usize) -> f32 {
    let (name, text) = NOTICES[i];
    let mut y = head(app, pen, id.with(i), at, name);
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let font = look::typed(Role::Body, pen.look.text).font;
    let line = |s: &str| widgets::galley_wrapped(pen.ui, s, font.clone(), pen.look.ink2, w, usize::MAX);
    // Measure once. While scrolling, only copy and lay out the lines in view.
    let key = id.with((i, &font, w.to_bits(), pen.ui.ctx().pixels_per_point().to_bits()));
    let cached = pen.ui.ctx().data(|d| d.get_temp::<(Id, Arc<Vec<f32>>)>(id));
    let heights = cached.filter(|(k, _)| *k == key).map(|(_, h)| h).unwrap_or_else(|| {
        let h = Arc::new(text.lines().map(|s| if s.is_empty() { 10.0 } else { line(s).size().y }).collect::<Vec<_>>());
        pen.ui.ctx().data_mut(|d| d.insert_temp(id, (key, h.clone())));
        h
    });
    for (s, &high) in text.lines().zip(heights.iter()) {
        if !s.is_empty() && pen.sees(Rect::from_min_size(pos2(x, y), vec2(w, high))) {
            pen.ui.painter().galley(pos2(x, y), line(s), pen.look.ink2);
        }
        y += high;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;

    #[test]
    fn notices_open_offline_and_back_returns_to_the_list() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        app.offline = true;
        app.settings_open = true;
        for (i, &(title, text)) in NOTICES.iter().enumerate() {
            app.mobile.sub = Sub::Notice(i);
            app.frame([360.0, 640.0], i as f64 + 0.1);
            let id = Id::unique("m-settings").with("notice");
            let (_, heights) = ctx.data(|d| d.get_temp::<(Id, Arc<Vec<f32>>)>(id)).unwrap();
            assert_eq!(heights.len(), text.lines().count(), "{title}");
            assert!(heights.iter().all(|&h| h > 0.0 && h.is_finite()), "{title}");
            assert!(nav::back(&mut app, &ctx) && app.mobile.sub == Sub::Licences);
        }
    }

    #[test]
    fn offline_notices_include_the_attributions_and_terms() {
        for author in [
            "Lucide Icons", "Cole Bemis", "Canonical Ltd.", "Google Inc.", "Source Foundry",
            "John Slegers", "Fabrice Bellard", "Cisco Systems", "Ralf Biedert",
            "2025 Better Lyrics", "2026 Better Lyrics",
        ] {
            assert!(NOTICES.iter().any(|(_, text)| text.contains(author)), "{author}");
        }
    }

    #[test]
    fn licences_return_to_about_with_the_search_intact() {
        let mut app = App::for_tests();
        let mut time = 0.0;
        let size = [480.0, 1067.0];
        (app.settings_open, app.mobile.sub) = (true, Sub::About);
        app.settings_query = "Lucide".into();
        let id = Id::unique("m-settings").with("licences");
        tap(&mut app, &mut time, size, id);
        assert_eq!(app.mobile.sub, Sub::Licences);
        tap(&mut app, &mut time, size, id.with(1usize));
        assert_eq!(app.mobile.sub, Sub::Notice(1));
        app.frame(size, time + 0.1);
        let ctx = app.ctx.clone();
        for expected in [Sub::Licences, Sub::About, Sub::None] {
            assert!(nav::back(&mut app, &ctx));
            assert_eq!(app.mobile.sub, expected);
            assert_eq!(app.settings_query, "Lucide");
        }
    }
}
