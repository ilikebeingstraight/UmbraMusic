//! What the full player has under its controls: what can be done with the song, the line being
//! sung now, and the next songs. `layout.rs` says where, and whether there's room for the last two.

use std::sync::Arc;
use std::time::Duration;

use egui::{Align, Color32, Galley, Id, Rect, pos2, vec2};

use super::super::{Action, App, LibTab, NpTab, Page, pages, widgets};
use super::layout::{KEYS, NEXT, Places, SONG, WORDS};
use super::list::arc;
use super::look::{self, Role};
use super::menu::{self, Part};
use super::motion::Feel;
use super::pace::{self, Need, need};
use super::parts::{ICON_SHARE, Icon, M, Pen};
use crate::lyrics::{Line, Sync};
use crate::model::Track;
use crate::platform::Haptic;
use crate::theme::{self, icon};

pub const MOON: &str = "M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z";
/// Three sliders.
pub const SOUND: &str = "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4";
const MORE: &str = "M5 12h.01M12 12h.01M19 12h.01";

/// A line nobody follows for this long is over: what comes next shows, still dark.
const OVER: f64 = 1.5;

/// What the strip with the words shows, to pass from one line to the next.
#[derive(Default)]
pub struct Words {
    /// The line that's there and which one it is, and the one before it while it goes.
    now: Option<(usize, String)>,
    was: Option<String>,
}

/// How it stands with a song's download.
pub enum Got {
    Not,
    /// On its way, by the run's key.
    Coming(String),
    Stopping,
    Here,
}

pub fn got(app: &App, t: &Track) -> Got {
    if crate::downloads::is_listed(t) {
        return Got::Here;
    }
    match app.download_runs.iter().find(|r| r.single_id.as_ref() == Some(&t.id)) {
        Some(r) if r.cancelled => Got::Stopping,
        Some(r) => Got::Coming(r.key.clone()),
        None => Got::Not,
    }
}

fn download_name(t: &Track) -> String {
    if t.artists.is_empty() { t.title.clone() } else { format!("{} · {}", t.title, t.artist_line()) }
}

/// Gets one song. As a run like a playlist's: it shows how that stands, can be stopped, and the
/// phone stays awake for it.
pub fn get(t: &Track) -> Action {
    Action::DownloadMany(None, download_name(t), Some(vec![t.clone()]))
}

/// One of a row of things to do: an icon with its word under it. `lit`: it's on.
pub fn key(pen: &mut Pen, id: Id, at: egui::Pos2, wide: f32, mark: Icon, label: &str, lit: bool) -> bool {
    let tap = pen.tap(id, Rect::from_center_size(at, vec2(wide, KEYS)));
    let (color, ink) = if lit { (look::ON, pen.look.ink) } else { (pen.look.ink, pen.look.ink2) };
    let top = at - vec2(0.0, 11.0);
    super::draw::halo(pen.ui.painter(), top, 28.0, 0.5 * tap.press);
    pen.draw_icon(top, mark, 23.0 * (1.0 - 0.1 * tap.press), color);
    pen.write(pos2(at.x, at.y + 17.0), Align::Center, Role::Label, label, ink, wide - 2.0);
    tap.tapped
}

/// The download's key, for the player and for a song's menu. True: nothing more to show here.
pub fn get_key(app: &App, pen: &mut Pen, id: Id, at: egui::Pos2, wide: f32, t: &Track) -> bool {
    match got(app, t) {
        Got::Not => {
            if key(pen, id, at, wide, Icon::Glyph(icon::DOWNLOAD), tr!("settings-download"), false) {
                super::haptic::play(Haptic::Confirm);
                pen.acts.push(get(t));
            }
        }
        Got::Coming(run) => {
            super::dock::ring(pen, at - vec2(0.0, 11.0), 13.0);
            if key(pen, id, at, wide, Icon::Path("M8 8l8 8M16 8l-8 8"), tr!("ui-cancel"), false) {
                pen.acts.push(Action::CancelDownload(run));
            }
        }
        Got::Stopping => {
            arc(pen, at - vec2(0.0, 11.0), 1.0, pen.look.rule);
            key(pen, id, at, wide, Icon::Path(""), tr!("ui-stopping"), false);
        }
        Got::Here => {
            // It's one of those on that page; there it can be removed, too.
            if key(pen, id, at, wide, Icon::Glyph(icon::CHECK), tr!("phone-key-downloaded"), true) {
                pen.acts.push(Action::Go(Page::Library(LibTab::Downloads)));
                return true;
            }
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq)]
enum Do { Save, Get, Radio, Sleep, Sound, More }

/// On narrow screens the radio is in More.
fn wanted(wide: f32) -> &'static [Do] {
    const ALL: [Do; 6] = [Do::Save, Do::Get, Do::Radio, Do::Sleep, Do::Sound, Do::More];
    const FEW: [Do; 5] = [Do::Save, Do::Get, Do::Sleep, Do::Sound, Do::More];
    if wide / 6.0 >= 62.0 { &ALL } else { &FEW }
}

fn keys(app: &mut App, pen: &mut Pen, song: &Track, mid: f32) {
    let id = Id::unique("m-keys");
    let (left, room) = (pen.left + 12.0, pen.wide() - 24.0);
    let all = wanted(room);
    let wide = room / all.len() as f32;
    for (i, what) in all.iter().enumerate() {
        let (at, id) = (pos2(left + wide * (i as f32 + 0.5), mid), id.with(*what as u8));
        match what {
            Do::Save => {
                if key(pen, id, at, wide, Icon::Glyph(icon::LIST_PLUS), tr!("phone-key-playlist"), false) {
                    menu::open(app, song, Part::Save);
                }
            }
            Do::Get => {
                get_key(app, pen, id, at, wide, song);
            }
            Do::Radio => {
                if key(pen, id, at, wide, Icon::Glyph(icon::RADIO), tr!("ui-radio"), false) {
                    radio(app, song);
                }
            }
            Do::Sleep => {
                let left = if app.sleep == Some(super::super::Sleep::SongEnd) { Some(tr!("phone-key-end").to_owned()) } else { menu::sleep_left(app) };
                if key(pen, id, at, wide, Icon::Path(MOON), left.as_deref().unwrap_or(tr!("phone-key-sleep")), left.is_some()) {
                    menu::open(app, song, Part::Sleep);
                }
            }
            Do::Sound => {
                let speed = menu::speed(app);
                let label = if speed == 1.0 { tr!("phone-key-sound").to_owned() } else { pages::times(speed) };
                if key(pen, id, at, wide, Icon::Path(SOUND), &label, speed != 1.0 || app.eq_on) {
                    menu::open(app, song, Part::Sound);
                }
            }
            Do::More => {
                if key(pen, id, at, wide, Icon::Path(MORE), tr!("player-more"), false) {
                    menu::open(app, song, Part::Song);
                }
            }
        }
    }
}

/// Others like it, after it: it goes on playing.
pub fn radio(app: &mut App, t: &Track) {
    if app.jam.guest() {
        app.toast(tr!("jam-host-only"));
        return;
    }
    super::haptic::play(Haptic::Confirm);
    let before = app.radio_asks;
    app.apply(Action::Radio(t.clone()));
    if app.radio_asks != before {
        app.mobile.radio_notice = Some((app.radio_asks, t.title.clone()));
    }
}

/// `by`: how far all of it is from its place while the line moves; `k`: how much of it shows.
pub fn show(app: &mut App, pen: &mut Pen, p: &Places, song: &Track, by: f32, k: f32) {
    let top = pen.screen.top() + by;
    if p.compact {
        let y = top + p.keys;
        let x = pen.screen.center().x;
        if pen.dots(Id::unique("m-compact-more"), pos2(x, y)) {
            menu::open(app, song, Part::Song);
        }
        for (i, glyph, tab) in [(-1.0, icon::MIC_VOCAL, NpTab::Lyrics), (1.0, icon::LIST_MUSIC, NpTab::UpNext)] {
            if pen.icon(Id::unique(("m-compact", glyph)), pos2(x + i * pen.wide() * 0.29, y), Icon::Glyph(glyph), 23.0, pen.look.ink) {
                app.np_tab = tab;
            }
        }
        return;
    }
    keys(app, pen, song, top + p.keys);
    if !p.roomy {
        // What opens from here, where the tabs were.
        let row = pen.screen.top() + p.row + by.max(0.0);
        for (i, (glyph, label, tab)) in [(icon::MIC_VOCAL, tr!("settings-lyrics"), NpTab::Lyrics), (icon::LIST_MUSIC, tr!("ui-up-next"), NpTab::UpNext)].into_iter().enumerate() {
            let at = pos2(pen.screen.left() + pen.wide() * (0.27 + 0.46 * i as f32), row);
            if pen.word(Id::unique(("m-panel", i)), at, glyph, label) {
                app.np_tab = tab;
            }
        }
        return;
    }
    let words = words(app, pen, top + p.below, k);
    next_songs(app, pen, song, top + p.next(words), top + p.foot);
}

// ---- the line being sung

/// The strip that has it. How much of the strip is there, 0 to 1: a song without words has none.
fn words(app: &mut App, pen: &mut Pen, y: f32, k: f32) -> f32 {
    if app.shown_video().is_some() { return 0.0; }
    let id = Id::unique("m-words");
    let ctx = pen.ui.ctx().clone();
    let none = app.lyrics.is_some() && app.lyric_choice().is_none_or(|l| l.lines.iter().all(|l| l.instrumental || l.text.trim().is_empty()));
    let there = pen.touch.glide(&ctx, id.with("there"), if none { 0.0 } else { 1.0 }, Feel::LINE).clamp(0.0, 1.0);
    if there <= 0.0 {
        return 0.0;
    }
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, WORDS));
    let tap = pen.tap(id, rect);
    let shown = rect.shrink(1.5 * tap.press);
    pen.ui.set_opacity(k * there);
    pen.raised(shown, 22.0, tap.press);
    let look = pen.look.clone();
    widgets::icon_at(pen.ui, pos2(rect.left() + 26.0, rect.center().y), icon::MIC_VOCAL, 19.0, look.ink3);
    widgets::icon_at(pen.ui, pos2(rect.right() - 24.0, rect.center().y), icon::CHEVRON_RIGHT, 18.0, look.ink3);
    let (x, wide) = (rect.left() + 50.0, rect.width() - 50.0 - 42.0);
    let line = sung(app, pen, wide);
    // From one line to the next they move on by a row.
    let new = line.as_ref().map(|(i, g)| (*i, g.text()));
    let w = &mut app.mobile.words;
    if new != w.now.as_ref().map(|(i, s)| (*i, s.as_str())) {
        w.was = std::mem::replace(&mut w.now, new.map(|(i, s)| (i, s.to_owned()))).map(|(_, text)| text);
        if theme::anim_off() || app.seek_drag.is_some() {
            w.was = None;
            pen.touch.kick(id.with("turn"), 1.0);
        } else {
            pen.touch.kick(id.with("turn"), 0.0);
        }
    }
    let f = pen.touch.spring(&ctx, id.with("turn"), 1.0, 1.0, Feel::PASS).clamp(0.0, 1.0);
    if f >= 1.0 {
        app.mobile.words.was = None;
    }
    let whole = pen.ui.clip_rect();
    pen.ui.set_clip_rect(shown.shrink2(vec2(0.0, 4.0)).intersect(whole));
    if let Some(was) = &app.mobile.words.was {
        let g = laid(pen, was, wide, &[], look.ink);
        pen.ui.set_opacity(k * there * (1.0 - f / 0.42).max(0.0));
        pen.ui.painter().galley(pos2(x, rect.center().y - g.size().y / 2.0 - 16.0 * f), g, look.ink);
    }
    pen.ui.set_opacity(k * there * ((f - 0.42) / 0.58).clamp(0.0, 1.0));
    let mid = rect.center().y + 16.0 * (1.0 - f);
    match line {
        Some((_, g)) => {
            pen.ui.painter().galley(pos2(x, mid - g.size().y / 2.0), g, look.ink);
        }
        // Not timed, or not here yet.
        None => {
            pen.write(pos2(x, mid), Align::Min, Role::Row, tr!("settings-lyrics"), look.ink3, wide);
        }
    }
    pen.ui.set_clip_rect(whole);
    pen.ui.set_opacity(k);
    if tap.tapped {
        app.np_tab = NpTab::Lyrics;
    }
    there
}

/// Which line it is at `t` seconds, and whether anyone sings it: the one begun last, and once
/// that's long over the one to come.
fn at(lines: &[Line], t: f64) -> Option<(usize, bool)> {
    let said = |l: &Line| !l.instrumental && !l.text.trim().is_empty();
    let begun = lines.iter().rposition(|l| f64::from(l.start) / 1000.0 <= t);
    let next = lines.iter().enumerate().skip(begun.map_or(0, |i| i + 1)).find(|(_, l)| said(l)).map(|(i, _)| i);
    match begun {
        Some(i) if said(&lines[i]) && (next.is_none() || t < f64::from(lines[i].end()) / 1000.0 + OVER) => Some((i, true)),
        _ => next.map(|i| (i, false)),
    }
}

/// It, laid out with its words as light as they've been sung. Asks for the frame that changes it.
fn sung(app: &App, pen: &Pen, wide: f32) -> Option<(usize, Arc<Galley>)> {
    let (song, _) = app.lyrics.as_ref()?;
    let l = app.lyric_choice().filter(|l| l.sync != Sync::None)?;
    // As the lyrics' own page has it. While the line is dragged it's what's sung there.
    let status = &app.audio.status;
    let heard = || status.position_smooth().as_secs_f64() - status.lyric_latency().as_secs_f64();
    let t = app.seek_drag.or_else(|| app.mobile.landing.as_ref().map(|(_, at, _)| *at)).map_or_else(heard, f64::from) - app.lyric_prefs.offset(song, l.provider, l.sync == Sync::Word)
        + super::super::karaoke::lead(l.sync);
    let (i, on) = at(&l.lines, t)?;
    let line = &l.lines[i];
    let look = &pen.look;
    let lit = |start: i32, dur: i32| ((t - f64::from(start) / 1000.0) / (f64::from(dur) / 1000.0).max(0.12)).clamp(0.0, 1.0) as f32;
    let words: Vec<(&str, Color32)> = if on && l.sync == Sync::Word && !theme::anim_off() && !crate::bidi::has_rtl(&line.text) {
        line.parts.iter().filter(|p| !p.bg).map(|p| (p.text.as_str(), theme::lerp_color(look.ink3, look.ink, lit(p.start, p.dur)))).collect()
    } else {
        Vec::new()
    };
    if app.playing() && app.seek_drag.is_none() {
        let speed = f64::from(status.speed().max(0.1));
        // Each frame while words fill, else when the next line begins or this one is over.
        let parts = line.parts.iter().filter(|p| !p.bg && !words.is_empty());
        let filling = !theme::anim_off() && parts.clone().any(|p| (0.0..1.0).contains(&lit(p.start, p.dur)) && t >= f64::from(p.start) / 1000.0);
        let starts = parts.map(|p| f64::from(p.start) / 1000.0);
        let next = l.lines.iter().map(|l| f64::from(l.start) / 1000.0).chain(starts).chain([f64::from(line.end()) / 1000.0 + OVER]).filter(|s| *s > t).fold(f64::INFINITY, f64::min);
        if filling && app.lyrics_full_rate {
            need(pen.ui.ctx(), Need::Next, "words");
        } else if filling {
            pace::flow(pen.ui.ctx(), "words");
        } else if next.is_finite() {
            need(pen.ui.ctx(), Need::In(Duration::from_secs_f64((next - t) / speed + 0.005)), "words");
        }
    }
    Some((i, laid(pen, line.text.trim(), wide, &words, if on { look.ink } else { look.ink3 })))
}

/// Up to two lines of text; `words`: its pieces, each in its own colour.
fn laid(pen: &Pen, text: &str, wide: f32, words: &[(&str, Color32)], color: Color32) -> Arc<Galley> {
    let font = |role| look::typed(role, pen.look.text.min(1.12)).font;
    // A long one a little smaller, so that all of it is there.
    let role = if pen.text(Role::Heading, text, color, f32::INFINITY).size().x > 1.9 * wide { Role::Row } else { Role::Heading };
    if words.is_empty() {
        return widgets::galley_wrapped(pen.ui, text, font(role), color, wide, 2);
    }
    let mut job = egui::text::LayoutJob::default();
    for (i, (word, color)) in words.iter().enumerate() {
        let word = if i == 0 { word.trim_start() } else { word };
        let word = if i + 1 == words.len() { word.trim_end() } else { word };
        job.append(word, 0.0, egui::TextFormat::simple(font(role), *color));
    }
    job.wrap = egui::text::TextWrapping { max_width: wide, max_rows: 2, break_anywhere: false, overflow_character: Some('\u{2026}') };
    pen.ui.fonts_mut(|f| f.layout_job(job))
}

// ---- the next songs

fn next_songs(app: &mut App, pen: &mut Pen, song: &Track, y: f32, foot: f32) {
    let (id, look) = (Id::unique("m-next"), pen.look.clone());
    let start = app.queue.index.map_or(0, |i| i + 1);
    let n = app.queue.entries.len().saturating_sub(start);
    let head = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), NEXT));
    let tap = pen.tap(id.with("all"), head);
    pen.lit(head, tap.press);
    let mid = head.center().y + 2.0;
    widgets::icon_at(pen.ui, pos2(pen.right - M - 9.0, mid), icon::CHEVRON_UP, 20.0, look.ink2);
    let count = if n > 0 { tr!("status-songs", count = n) } else { String::new() };
    let r = pen.write(pos2(pen.right - M - 28.0, mid), Align::Max, Role::Body, &count, look.ink3, 120.0);
    pen.write(pos2(pen.left + M, mid), Align::Min, Role::Heading, tr!("ui-up-next"), look.ink, r.left() - pen.left - M - 12.0);
    if tap.tapped {
        app.np_tab = NpTab::UpNext;
    }
    let y = head.bottom();
    let mut pressed = None;
    for (j, e) in app.queue.entries.iter().enumerate().skip(start) {
        let rect = Rect::from_min_size(pos2(pen.left, y + (j - start) as f32 * SONG), vec2(pen.wide(), SONG));
        if rect.bottom() > foot + 0.01 {
            break;
        }
        if pen.song(rect, id.with((j, &e.track.id)), &e.track, None) {
            pressed = Some(j);
        }
    }
    if let Some(j) = pressed {
        pen.acts.push(Action::QueueJump(j));
    }
    if n == 0 {
        if app.radio_pending.is_some() {
            pen.waiting(y, if foot - y >= 128.0 { 2 } else { 1 });
        } else {
            last(app, pen, song, y, id.with("radio"));
        }
    }
}

/// Nothing comes after the song: a way on from it.
fn last(app: &mut App, pen: &mut Pen, song: &Track, y: f32, id: Id) {
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), SONG));
    let (tap, look, mid) = (pen.tap(id, rect), pen.look.clone(), rect.center().y);
    pen.lit(rect, tap.press);
    let pic = Rect::from_center_size(pos2(rect.left() + M + 24.0, mid), vec2(48.0, 48.0));
    pen.raised(pic, 14.0, tap.press);
    widgets::icon_at(pen.ui, pic.center(), icon::RADIO, 21.0, look.ink2);
    let (x, w) = (pic.right() + 14.0, rect.right() - pic.right() - 14.0 - M);
    pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, tr!("player-start-radio"), look.ink, w);
    pen.write(pos2(x, mid + 11.0), Align::Min, Role::Body, tr!("phone-radio-why"), look.ink3, w);
    if tap.tapped {
        radio(app, song);
    }
}

/// The share key of a song's menu.
pub fn share_key(pen: &mut Pen, id: Id, at: egui::Pos2, wide: f32, t: &Track) -> bool {
    let tapped = key(pen, id, at, wide, ICON_SHARE, tr!("ui-share"), false);
    if tapped {
        pen.acts.push(Action::Share(crate::model::Target::Song(t.clone())));
    }
    tapped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: i32, dur: i32, text: &str) -> Line {
        Line { start, dur, text: text.into(), instrumental: text.is_empty(), ..Default::default() }
    }

    #[test]
    fn the_line_that_shows_is_the_one_being_sung() {
        let song = [line(4000, 2000, "one"), line(6000, 2000, "two"), line(8000, 9000, ""), line(17000, 2000, "three")];
        for (t, want) in [(0.0, Some((0, false))), (4.0, Some((0, true))), (6.5, Some((1, true))), (7.9, Some((1, true))), (12.0, Some((3, false))), (17.5, Some((3, true))), (60.0, Some((3, true)))] {
            assert_eq!(at(&song, t), want, "{t}");
        }
        // No break marked: once it's long over the next one is there, dark.
        let song = [line(1000, 1000, "one"), line(9000, 1000, "two")];
        assert_eq!((at(&song, 3.0), at(&song, 4.0)), (Some((0, true)), Some((1, false))));
        assert_eq!(at(&[], 1.0), None);
    }
}
