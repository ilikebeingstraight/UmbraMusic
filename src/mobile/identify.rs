//! Identify another app's playback. Only the consent button can start a run;
//! the Android worker still has to get the system's permission each time.

use std::time::{Duration, Instant};

use egui::{Align, Id, Pos2, Rect, pos2, vec2};

use super::super::{Action, App, Page, recognize, widgets};
use super::look::{self, Role};
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::{playlist_picker, search};
use crate::model::Track;
use crate::recognize::{BARS, Phase, Problem};
use crate::theme::{self, icon};

#[derive(Default)]
pub struct State {
    open: bool,
    authorized: bool,
    #[cfg(test)]
    simulated: Option<Phase>,
}

fn available() -> bool {
    #[cfg(all(target_os = "android", not(test)))]
    {
        // Only the Android version matters here. Consent itself is never kept.
        static SDK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        return *SDK.get_or_init(crate::platform::android::can_capture);
    }
    #[cfg(any(not(target_os = "android"), test))]
    return cfg!(test);
}

pub(super) fn active(app: &App) -> bool {
    app.mobile.identify.open
}

pub(super) fn back(app: &mut App) -> bool {
    if !active(app) {
        return false;
    }
    if app.mobile.identify.authorized {
        app.recognize.close();
    }
    app.mobile.identify = State::default();
    true
}

pub(super) fn button(app: &mut App, pen: &mut Pen, at: Pos2) {
    if !available() {
        return;
    }
    let wave = Icon::Path("M2 9v6M7 5v14M12 2v20M17 7v10M22 9v6");
    if pen.icon(Id::unique("m-recognize"), at, wave, 22.0, pen.look.ink) && !active(app) {
        pen.ui.memory_mut(|m| m.surrender_focus(search::field_id()));
        pen.touch.kick(Id::unique("m-consent").with("rise"), 0.0);
        app.mobile.identify.open = true;
        need(pen.ui.ctx(), Need::Next, "identify");
    }
}

fn authorize(app: &mut App) {
    if !available() || app.window_hidden || !active(app) || app.mobile.identify.authorized || app.recognize.busy() {
        return;
    }
    app.mobile.identify.authorized = true;
    #[cfg(any(target_os = "android", test))]
    recognize::start_phone(app);
    #[cfg(test)]
    {
        app.mobile.identify.simulated = Some(Phase::Listening { hearing: false });
    }
}

fn phase(app: &App) -> Option<Phase> {
    #[cfg(test)]
    return app.mobile.identify.simulated.clone();
    #[cfg(not(test))]
    return app.recognize.phase();
}

enum Choice {
    Wait,
    Close,
    Start,
    Retry,
    Play,
    Save,
    Search,
}

pub(super) fn show(app: &mut App, pen: &mut Pen) {
    if !active(app) || app.window_hidden {
        return;
    }
    let status = phase(app);
    let choice = if !app.mobile.identify.authorized {
        consent(pen, app.playing() && !app.jam.active())
    } else {
        match &status {
            Some(Phase::Listening { hearing }) => busy(app, pen, Some(*hearing)),
            Some(Phase::Identifying) => busy(app, pen, None),
            Some(Phase::Found(track)) if pen.shows(track) => result(pen, &track.title, &track.artist_line(), Some(track), app.logged_in),
            Some(Phase::Unsure(h)) => result(pen, &h.title, &h.artist, None, false),
            Some(Phase::Failed(problem)) => failed(pen, Some(problem)),
            Some(Phase::NoMatch | Phase::Found(_)) => failed(pen, None),
            None => Choice::Close,
        }
    };
    if !matches!(choice, Choice::Wait) {
        act(app, choice, status.as_ref());
        need(pen.ui.ctx(), Need::Next, "identify action");
    }
}

fn act(app: &mut App, choice: Choice, status: Option<&Phase>) {
    if !active(app) {
        return;
    }
    match choice {
        Choice::Wait => return,
        Choice::Start => return authorize(app),
        Choice::Retry => {
            back(app);
            app.mobile.identify.open = true;
            return;
        }
        Choice::Close => {}
        _ if !app.mobile.identify.authorized => return,
        Choice::Play | Choice::Save | Choice::Search => {
            let action = match status {
                Some(Phase::Found(t)) if !app.hide_explicit || !t.explicit => match choice {
                    Choice::Play => Action::Play(vec![(**t).clone()], 0),
                    Choice::Save if app.logged_in => Action::AddToPlaylist(vec![(**t).clone()]),
                    Choice::Search => Action::Go(Page::Search(format!("{} {}", t.title, t.artist_line()))),
                    _ => return,
                },
                Some(Phase::Unsure(h)) if matches!(choice, Choice::Search) => Action::Go(Page::Search(format!("{} {}", h.title, h.artist))),
                _ => return,
            };
            app.actions.push(action);
        }
    }
    back(app);
}

fn consent(pen: &mut Pen, pauses: bool) -> Choice {
    let key = Id::unique("m-consent");
    let mut body = format!("{}\n\n{}", tr!("phone-lib-recognize-consent"), tr!("phone-lib-recognize-permissions"));
    if pauses {
        body.push_str("\n\n");
        body.push_str(tr!("phone-lib-recognize-paused"));
    }
    match question(pen, key, tr!("recognize-song"), tr!("recognize-experimental"), &body, tr!("phone-lib-recognize-start"), true) {
        Some(true) => Choice::Start,
        Some(false) => Choice::Close,
        None => Choice::Wait,
    }
}

fn failed(pen: &mut Pen, problem: Option<&Problem>) -> Choice {
    let (title, mut again) = (if problem.is_some() { tr!("recognize-failed") } else { tr!("recognize-no-match") }, true);
    let why = match problem {
        Some(Problem::Unsupported | Problem::NoDevice) => tr!("phone-lib-recognize-denied").to_owned(),
        Some(Problem::NothingPlaying) => tr!("phone-lib-recognize-quiet").to_owned(),
        Some(p @ Problem::RateLimited(until)) => {
            let left = until.saturating_duration_since(Instant::now());
            again = left.is_zero();
            if again {
                tr!("ui-try-again").to_owned()
            } else {
                need(pen.ui.ctx(), Need::In(left.min(Duration::from_secs(1))), "identify retry");
                recognize::problem(p)
            }
        }
        Some(p) => recognize::problem(p),
        None => tr!("recognize-no-match-line").to_owned(),
    };
    match question(pen, Id::unique("m-identify-retry"), title, "", &why, tr!("ui-try-again"), again) {
        Some(true) => Choice::Retry,
        Some(false) => Choice::Close,
        None => Choice::Wait,
    }
}

fn question(pen: &mut Pen, key: Id, title: &str, subtitle: &str, body: &str, yes: &str, enabled: bool) -> Option<bool> {
    let width = pen.wide() - 2.0 * M;
    let font = look::typed(Role::Artist, pen.look.text).font;
    let text = widgets::galley_wrapped(pen.ui, body, font, pen.look.ink2, width, usize::MAX);
    let len = text.size().y + 22.0;
    let sheet = playlist_picker::panel(pen, key, title, subtitle, len, yes, enabled);
    playlist_picker::scroll(pen, key, sheet.view, len, |pen, y| {
        pen.ui.painter().galley(pos2(pen.left + M, y), text, pen.look.ink2);
    });
    (sheet.cancel || sheet.submit).then_some(!sheet.cancel)
}

/// A single, stationary Stop control stays under the thumb while the meter changes.
fn busy(app: &App, pen: &mut Pen, hearing: Option<bool>) -> Choice {
    let (title, line) = match hearing {
        Some(true) => (tr!("recognize-listening"), tr!("recognize-listening-line")),
        Some(false) => (tr!("recognize-waiting"), tr!("recognize-waiting-line")),
        None => (tr!("recognize-identifying"), tr!("recognize-identifying-line")),
    };
    let key = Id::unique("m-identify-stop");
    let screen = pen.screen;
    let look = pen.look.clone();
    pen.layer = 2;
    pen.touch.zone(key, screen, 2, super::owner::Kind::Pull { up: false, down: false });
    let outside = pen.tap(key.with("outside"), screen).tapped;
    let w = pen.wide() - 2.0 * M;
    let r = Rect::from_min_size(pos2(pen.left + M, screen.bottom() - pen.bottom - 270.0), vec2(w, 252.0));
    pen.ui.interact(r, key.with("panel"), egui::Sense::click());
    pen.ui.painter().rect_filled(screen, 0.0, egui::Color32::from_black_alpha(165));
    pen.ui.painter().rect_filled(r, 28.0, look.ground);
    let at = r.center_top();
    let bars = if hearing.is_some() {
        // Phase changes during recording don't wake the UI. Sample the live
        // meter at its own rate, then rely on the answer's wake.
        let ms = if hearing == Some(true) { 40 } else { 200 };
        need(pen.ui.ctx(), Need::In(Duration::from_millis(ms)), "identify meter");
        app.recognize.bars()
    } else {
        [0.0; BARS]
    };
    let painter = pen.ui.painter();
    let dx = (w - 62.0) / BARS as f32;
    for (i, v) in bars.iter().enumerate() {
        let x = r.left() + 31.0 + dx * (i as f32 + 0.5);
        let bar = Rect::from_center_size(pos2(x, at.y + 52.0), vec2(dx * 0.48, 5.0 + 55.0 * v.clamp(0.0, 1.0)));
        painter.rect_filled(bar, 5.0, theme::lerp_color(look.ink3, look.accent, v.clamp(0.0, 1.0)));
    }
    pen.write(at + vec2(0.0, 107.0), Align::Center, Role::Title, title, look.ink, w - 24.0);
    pen.lines(at + vec2(0.0, 129.0), Align::Center, Role::Body, line, look.ink2, w - 28.0, 2);
    let stop = Rect::from_min_size(r.left_bottom() + vec2(18.0, -68.0), vec2(w - 36.0, 48.0));
    let tap = pen.tap(key, stop);
    pen.ui.painter().rect_filled(stop.shrink(2.0 * tap.press), 24.0, look.ink);
    pen.write(stop.center(), Align::Center, Role::Row, tr!("phone-lib-recognize-stop"), look.canvas, stop.width() - 12.0);
    if tap.tapped || outside { Choice::Close } else { Choice::Wait }
}

fn result(pen: &mut Pen, title: &str, artist: &str, track: Option<&Track>, signed_in: bool) -> Choice {
    let key = Id::unique(("m-recognized", title, artist));
    let play = track.is_some();
    let yes = if play { tr!("recognize-play") } else { tr!("settings-search") };
    let len = if !play { 120.0 } else if signed_in { 226.0 } else { 172.0 };
    let sheet = playlist_picker::panel(pen, key, tr!("recognize-song"), "", len, yes, true);
    let mut choice = Choice::Wait;
    playlist_picker::scroll(pen, key, sheet.view, len, |pen, y| {
        let x = pen.left + M;
        let art = Rect::from_min_size(pos2(x, y), vec2(88.0, 88.0));
        if let Some(track) = track {
            pen.cover(art, &track.thumbs, 18.0);
        } else {
            pen.raised(art, 18.0, 0.3);
            pen.draw_icon(art.center(), Icon::Glyph(icon::MUSIC), 31.0, pen.look.ink);
        }
        let x = art.right() + 16.0;
        let w = pen.right - M - x;
        let h = pen.lines(pos2(x, y + 5.0), Align::Min, Role::Row, title, pen.look.ink, w, 2);
        pen.lines(pos2(x, y + 11.0 + h), Align::Min, Role::Body, artist, pen.look.ink2, w, 2);
        if play && super::settings::row(pen, y + 102.0, key.with("search"), tr!("settings-search"), "") {
            choice = Choice::Search;
        }
        if play && signed_in && super::settings::row(pen, y + 158.0, key.with("save"), tr!("recognize-playlist"), "") {
            choice = Choice::Save;
        }
    });
    if sheet.cancel {
        Choice::Close
    } else if sheet.submit {
        if play { Choice::Play } else { Choice::Search }
    } else {
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recognize::Heard;

    #[test]
    fn consent_is_required_on_every_attempt_and_back_stops_the_run() {
        let mut app = App::for_tests();
        app.asked();
        authorize(&mut app);
        assert!(phase(&app).is_none());
        app.mobile.identify.open = true;
        assert!(phase(&app).is_none());
        authorize(&mut app);
        assert!(matches!(phase(&app), Some(Phase::Listening { hearing: false })));
        assert!(!app.recognize.busy());
        act(&mut app, Choice::Retry, Some(&Phase::NoMatch));
        assert!(active(&app) && !app.mobile.identify.authorized && phase(&app).is_none());
        authorize(&mut app);
        assert!(back(&mut app));
        assert!(!active(&app) && phase(&app).is_none());
        assert!(app.asked().is_empty());
    }

    #[test]
    fn stopping_after_a_headset_pause_requires_manual_play() {
        use souvlaki::MediaControlEvent;
        let mut app = App::for_tests();
        let song = Track { id: "heard".into(), title: "Test".into(), duration: Some(30), ..Default::default() };
        app.play_loose(vec![song], 0);
        app.pass(1.0);
        assert!(app.playing());
        app.mobile.identify.open = true;
        authorize(&mut app);
        app.pass(0.5);
        assert!(!app.playing());
        app.press(MediaControlEvent::Pause);
        app.pass(0.5);
        assert!(back(&mut app));
        app.pass(1.0);
        assert!(!app.playing());
        app.press(MediaControlEvent::Play);
        app.pass(0.5);
        assert!(app.playing());
    }

    #[test]
    fn a_guess_can_only_search_and_a_hidden_result_cannot_play() {
        let mut app = App::for_tests();
        app.actions.clear();
        app.mobile.identify.open = true;
        authorize(&mut app);
        let guess = Phase::Unsure(Heard { title: "Day".into(), artist: "Sky".into() });
        act(&mut app, Choice::Play, Some(&guess));
        let hidden = Phase::Found(Box::new(Track { id: "x".into(), explicit: true, ..Default::default() }));
        app.hide_explicit = true;
        act(&mut app, Choice::Play, Some(&hidden));
        assert!(app.actions.is_empty());
        act(&mut app, Choice::Search, Some(&guess));
        assert!(matches!(app.actions.as_slice(), [Action::Go(Page::Search(q))] if q == "Day Sky"));
        assert!(!active(&app));
    }

    #[test]
    fn a_sure_match_adds_only_after_a_signed_in_save() {
        let mut app = App::for_tests();
        app.actions.clear();
        app.mobile.identify.open = true;
        authorize(&mut app);
        let hit = Phase::Found(Box::new(Track { id: "yes".into(), ..Default::default() }));
        app.logged_in = false;
        act(&mut app, Choice::Save, Some(&hit));
        assert!(app.actions.is_empty());
        app.logged_in = true;
        act(&mut app, Choice::Save, Some(&hit));
        assert!(matches!(app.actions.as_slice(), [Action::AddToPlaylist(t)] if t.len() == 1 && t[0].id == "yes"));
    }
}
