//! The widgets on the home screen and Umbra's own lock screen: how each looks, and the shadow
//! that passes when one of their buttons is pressed. They are drawn on the Java side
//! (`WidgetArt.java`), these pages' pictures of them too.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use egui::{Align, Color32, ColorImage, Context, Id, Rect, Shape, Stroke, TextureHandle, TextureId, TextureOptions, pos2, vec2};

use super::super::{App, Repeat, pages};
use super::look::Role;
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{M, Pen};
use super::prefs::Widgets;
use super::settings::{self, Sub};
use super::songpick;
use crate::audio::AudioStatus;
use crate::lyrics::{Line, Lyrics, Provider, Sync};
use crate::platform::{self, Haptic, WidgetRights};
use crate::theme;

/// What there is, by the names both sides know: its styles, the first being what it starts
/// with, and the size it's drawn for.
pub struct Sort {
    pub key: &'static str,
    pub styles: &'static [&'static str],
    size: (f32, f32),
}
pub const SORTS: [Sort; 6] = [
    Sort { key: "horizon", styles: &["card", "cover", "album", "lit", "poster", "verse"], size: (360.0, 168.0) },
    Sort { key: "eclipse", styles: &["cover", "album", "lit", "vinyl"], size: (176.0, 176.0) },
    Sort { key: "square", styles: &["cover", "album", "lit", "poster"], size: (176.0, 176.0) },
    Sort { key: "strip", styles: &["card", "album", "lit", "pill"], size: (360.0, 78.0) },
    // `off`: the phone's own, with its media card.
    Sort { key: "lock", styles: &["off", "album", "whole", "lit"], size: (400.0, 840.0) },
    // The same, at the camera of Xiaomi's phones.
    Sort { key: "bar", styles: &["off", "title", "ring", "glow"], size: (200.0, 44.0) },
];
const LOCK: usize = 4;
const BAR: usize = 5;
/// What's pressed, and the ways the shadow has to come for it.
pub const PRESSES: [(&str, &[&str]); 3] =
    [("skip", &["dissolve", "reach", "passing"]), ("pause", &["appears", "passes", "light"]), ("back", &["gather", "lean", "passing"])];
/// The slowest and the fastest he can be. As he is he takes `TIME` seconds.
pub const SPEED: std::ops::RangeInclusive<f32> = 0.5..=2.0;
const TIME: f64 = 0.42;
const FRAMES: usize = 9;

impl Widgets {
    /// As `Looks.java` reads it.
    pub fn told(&self) -> String {
        let styles = SORTS.iter().zip(self.style).map(|(s, i)| format!("{}={}", s.key, s.styles[i]));
        let presses = PRESSES.iter().zip(self.presses).map(|((key, ways), p)| format!("{key}={},{},{:.2}", u8::from(self.shadow && p.on), ways[p.way], p.speed));
        styles.chain(presses).collect::<Vec<_>>().join(";")
    }

    /// One of them shows the words as they're sung: the wide one in that look, or any of
    /// Umbra's lock screens.
    pub fn sings(&self) -> bool {
        (SORTS[0].styles[self.style[0]] == "verse" || self.style[LOCK] != 0) && platform::get().wants_words()
    }
}

fn style_name(sort: usize, style: &str) -> &'static str {
    match style {
        "card" => tr!("phone-style-card"),
        "cover" => tr!("phone-style-cover"),
        "album" => tr!("phone-style-album"),
        "lit" => tr!("phone-style-lit"),
        "poster" => tr!("phone-style-poster"),
        "verse" => tr!("phone-style-verse"),
        "vinyl" => tr!("phone-style-vinyl"),
        "pill" => tr!("phone-style-pill"),
        "whole" => tr!("phone-style-whole"),
        "title" => tr!("phone-style-title"),
        "ring" => tr!("phone-style-ring"),
        "glow" => tr!("phone-style-glow"),
        _ => {
            debug_assert!(sort >= LOCK);
            tr!("phone-style-off")
        }
    }
}

fn way_name(way: &str) -> &'static str {
    match way {
        "dissolve" => tr!("phone-shadow-dissolve"),
        "reach" => tr!("phone-shadow-reach"),
        "appears" => tr!("phone-shadow-appears"),
        "passes" => tr!("phone-shadow-passes"),
        "light" => tr!("phone-shadow-light"),
        "gather" => tr!("phone-shadow-gather"),
        "lean" => tr!("phone-shadow-lean"),
        _ => tr!("phone-shadow-passing"),
    }
}

// ---- What the Java side is told

/// What it was last told, so that it's told of changes only.
#[derive(Default)]
pub struct Told {
    looks: Option<Widgets>,
    /// The songs beside this one.
    beside: Option<[String; 2]>,
    /// What's repeated, and the song after this one.
    coming: Option<(Repeat, String)>,
    /// Whose words, from where and how far off, and for which song of `Platform::songs_told`.
    lines: Option<(String, Provider, i32, u64)>,
    pub(crate) words_changed: bool,
    song: u32,
    clock: bool,
    speed: f32,
    awaiting: Option<(u64, std::time::Instant)>,
}

/// A song is heard this long before its words are asked for with the app out of sight: one
/// skipped at once never asks. In sight `lyrics_ask` waits longer, there they aren't seen yet.
const SETTLE: Duration = Duration::from_millis(700);
/// Give the backend this long, including when playback resumed midway through a song.
const PATIENCE: Duration = Duration::from_secs(60);

pub fn tell(app: &mut App) {
    #[cfg(target_os = "android")]
    {
        use super::{dock, layout};
        use platform::android::access::{self, State};
        // Pen's icon buttons and seek line have no text or value in egui's tree.
        let seek = access::state(|screen| {
            let i = platform::get().insets();
            let room = layout::Room { w: screen.width() - i.left - i.right, h: screen.height(), top: i.top, bottom: i.bottom };
            let line = layout::apex(&layout::places(room), 1.0, app.mobile.rise.x.clamp(0.0, 1.0), app.mobile.panel.x.clamp(-1.0, 1.0));
            let ready = (app.mobile.rise.x <= 0.0 || app.mobile.rise.x > 0.45) && app.current().is_some() && (!app.buffering || app.audio.status.loaded(app.generation));
            State {
                toggles: [app.heard_liked(), app.queue.shuffled(), app.queue.repeat != Repeat::Off],
                generation: app.generation, line, progress: if ready { dock::progress(app) } else { (0.0, 0.0) },
            }
        });
        if let Some(to) = seek {
            app.apply(super::super::Action::Seek(to));
        }
    }
    if !std::mem::replace(&mut app.mobile.told.clock, true) {
        let status = std::sync::Arc::downgrade(&app.audio.status);
        platform::get().clock(Box::new(move || status.upgrade().map_or(-1, |s| heard(&s))));
    }
    let speed = app.audio.status.speed();
    if speed != app.mobile.told.speed {
        app.mobile.told.speed = speed;
        platform::get().tempo(speed);
    }
    let pressed = platform::get().mark_pressed();
    if pressed {
        // It shows out there already, as if it had been done: next time it's told how it is.
        (app.mobile.marks_told, app.mobile.told.coming) = (None, None);
        platform::get().again(Duration::from_millis(60));
    }
    ask_words(app);
    if app.mobile.told.looks.as_ref() != Some(&app.mobile.prefs.widgets) {
        app.mobile.told.looks = Some(app.mobile.prefs.widgets.clone());
        platform::get().looks(&app.mobile.prefs.widgets.told());
    }
    // Their covers are fetched ahead, for a press to show the next song whole at once.
    let before = app.queue.index.and_then(|i| app.queue.entries.get(i.checked_sub(1)?)).map(|e| &e.track);
    let next = coming(app);
    let beside = [before, next];
    let same = |t: Option<&crate::model::Track>, told: &String| t.map_or("", |t| t.id.as_str()) == told;
    let new_beside = if app.current().is_some() && !app.mobile.told.beside.as_ref().is_some_and(|told| beside.iter().zip(told).all(|(t, told)| same(*t, told))) {
        let covers = beside.map(|t| t.and_then(super::super::playback::cover_source).unwrap_or_default());
        platform::get().beside(&covers[0], &covers[1]);
        Some(beside.map(|t| t.map(|t| t.id.clone()).unwrap_or_default()))
    } else {
        None
    };
    let song = platform::get().songs_told();
    let changed = app.mobile.told.song != song;
    let key = (app.queue.repeat, next.map_or("", |t| t.id.as_str()));
    if !pressed && app.current().is_some() && (changed || app.mobile.told.coming.as_ref().map(|(repeat, id)| (*repeat, id.as_str())) != Some(key)) {
        let repeat = match key.0 {
            Repeat::Off => 0,
            Repeat::All => 1,
            Repeat::One => 2,
        };
        platform::get().coming(repeat, next.map_or("", |t| &t.title), &next.map(|t| t.artist_line()).unwrap_or_default());
        app.mobile.told.coming = Some((key.0, key.1.to_owned()));
    }
    if new_beside.is_some() {
        app.mobile.told.beside = new_beside;
    }
    let words = if app.mobile.prefs.widgets.sings() { words(app) } else { None };
    let told = app.mobile.told.lines.as_ref().map(|(id, of, off, edit)| (id.as_str(), *of, *off, *edit));
    if app.mobile.told.words_changed || words.as_ref().map(|(key, _)| *key) != told || told.is_some() && changed {
        let new = words.map(|((id, of, off, edit), l)| ((id.to_owned(), of, off, edit), lines(l, off)));
        platform::get().lines(new.as_ref().map_or("", |(_, text)| text));
        app.mobile.told.lines = new.map(|(key, _)| key);
        app.mobile.told.words_changed = false;
    }
    app.mobile.told.song = song;
    // The pages are left: their pictures go.
    let here = app.settings_open && matches!(app.mobile.sub, Sub::Widgets | Sub::Shadow | Sub::Song);
    if !here && (app.mobile.shelf.work.is_some() || app.mobile.pick.opened()) {
        (app.mobile.shelf, app.mobile.pick) = Default::default();
    }
}

/// Where the song is, in ms, as the app's own lyrics have it: what's audible. -1 while it still
/// loads, when the player's position is the last song's.
fn heard(status: &AudioStatus) -> i64 {
    let generation = status.wanted_gen.load(Ordering::Acquire);
    if generation == 0 || !status.loaded(generation) {
        return -1;
    }
    status.position_smooth().saturating_sub(status.lyric_latency()).as_millis() as i64
}

/// The song the next press goes to, whatever is repeated.
fn coming(app: &App) -> Option<&crate::model::Track> {
    let queue = &app.queue;
    let i = queue.index.filter(|&i| i < queue.entries.len())?;
    let wrap = queue.repeat == Repeat::All && queue.fill.is_none();
    let first = if wrap { &queue.entries[..=i] } else { &[] };
    queue.entries[i + 1..].iter().chain(first).map(|e| &e.track).find(|t| {
        !(app.hidden_tracks.contains(&t.id) || queue.hide_explicit && t.explicit)
    })
}

/// Out of sight nothing draws, so nothing would ask for a song's words, or look again when
/// they've come, until something else wakes the app.
fn ask_words(app: &mut App) {
    if !app.window_hidden || !app.mobile.prefs.widgets.sings() || !app.playing() || app.buffering {
        return;
    }
    let at = app.audio.status.position();
    if app.lyrics_ask.waiting() && at >= SETTLE && let Some(track) = app.playing_track().cloned() {
        app.ask_lyrics_now(track);
    }
    // This pass reads replies after tell(). Make sure the next one hands the reply to Java.
    // The same goes for their times, once held against the song.
    if app.lyrics.as_ref().is_some_and(|(_, set)| app.lyrics_custom || !crate::lyric_timing::due(set)) {
        app.mobile.told.awaiting = None;
        return;
    }
    let pending = &mut app.mobile.told.awaiting;
    if pending.is_none_or(|(song, _)| song != app.generation) {
        *pending = Some((app.generation, std::time::Instant::now()));
    }
    if pending.is_some_and(|(_, since)| since.elapsed() < PATIENCE) {
        platform::get().again(SETTLE);
    }
}

/// The song's timed words, whose they are, and how far off, in ms.
#[expect(clippy::type_complexity)]
fn words(app: &App) -> Option<((&str, Provider, i32, u64), &Lyrics)> {
    let l = app.lyric_choice().filter(|l| l.sync != Sync::None)?;
    let id = app.lyrics.as_ref()?.0.as_str();
    if Some(id) != app.playing_id() {
        return None;
    }
    // As far ahead as the app shows them itself.
    let off = (app.lyric_prefs.offset(id, l.provider, l.sync == Sync::Word) - super::super::karaoke::lead(l.sync)) * 1000.0;
    // Saving custom words can keep the same song, provider and offset.
    Some(((id, l.provider, off.round() as i32, app.lyrics_extras_gen), l))
}

/// Where a break is long enough for it, the note that fills up until somebody sings again.
const NOTE: &str = "\u{266a}";
/// It fills in pieces of about this long, in ms.
const SIP: i32 = 500;
/// A line without times of its words lights them this long after each other, in ms, as the app does.
const WAVE: i32 = 60;

/// A line each, as `Words.java` reads it: when it begins, its text (none, or the note, where
/// nobody sings) and its pieces, `from:till:letters` with a space between them, all with tabs between.
fn lines(l: &Lyrics, off: i32) -> String {
    let mut all: Vec<_> = l.lines.iter().collect();
    all.sort_by_key(|l| l.start);
    let at = |ms: i32| ms.saturating_add(off).max(0);
    let one = |(i, l): (usize, &&Line)| {
        let until = all.get(i + 1).map(|l| l.start);
        let (text, pieces) = if l.instrumental { note(l, until) } else { pieces(l, until) };
        let pieces: Vec<_> = pieces.iter().map(|(from, till, letters)| format!("{}:{}:{letters}", at(*from), at(*till))).collect();
        format!("{}\t{text}\t{}", at(l.start), pieces.join(" "))
    };
    all.iter().enumerate().map(one).collect::<Vec<_>>().join("\n")
}

/// When a piece of a line begins and ends, and how many letters of the line are sung by its end.
/// Spaces don't count, and a letter is what Java counts as one.
type Piece = (i32, i32, usize);

fn letters(text: &str) -> usize {
    text.split_whitespace().flat_map(str::encode_utf16).count()
}

/// The line's text and its pieces: words or syllables where the lyrics time them. Else they are
/// shared out over the line by how long each word is. `until`: when the next line begins.
fn pieces(l: &Line, until: Option<i32>) -> (String, Vec<Piece>) {
    let squeeze = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let parts: Vec<_> = l.parts.iter().filter(|p| !p.bg && letters(&p.text) > 0).collect();
    let mut timed = Vec::new();
    if parts.iter().any(|p| p.dur > 0) || parts.windows(2).any(|p| p[0].start < p[1].start) {
        let text = squeeze(&l.parts.iter().filter(|p| !p.bg).map(|p| p.text.as_str()).collect::<String>());
        for (i, p) in parts.iter().enumerate() {
            let end = parts.get(i + 1).map(|next| next.start).or(until);
            let span = duration(p.start, p.dur, end, letters(&p.text));
            // Some sources timestamp a group of words together.
            spread(&mut timed, p.start, span, p.text.split_whitespace().map(letters));
        }
        return (text, timed);
    }
    let text = squeeze(&l.text);
    let words: Vec<_> = text.split_whitespace().flat_map(shares).collect();
    let span = duration(l.start, l.dur, until, letters(&text)).min(WAVE * words.len() as i32);
    spread(&mut timed, l.start, span, words.into_iter());
    (text, timed)
}

/// A break: the note, in equal pieces.
fn note(l: &Line, until: Option<i32>) -> (String, Vec<Piece>) {
    let span = until.map_or(l.dur, |n| n - l.start);
    if span < SIP {
        return Default::default();
    }
    let mut timed = Vec::new();
    spread(&mut timed, l.start, span, std::iter::repeat_n(1, (span / SIP) as usize));
    (NOTE.to_owned(), timed)
}

/// Respect explicit ends and the next start. A last line may have no end at all.
fn duration(start: i32, dur: i32, next: Option<i32>, letters: usize) -> i32 {
    let gap = next.map(|n| n.saturating_sub(start)).filter(|&n| n > 0);
    let span = (dur > 0).then_some(dur).into_iter().chain(gap).min();
    span.filter(|&n| n <= 10_000).unwrap_or_else(|| (400 + 170 * letters as i32).min(10_000))
}

fn spread(timed: &mut Vec<Piece>, start: i32, span: i32, lengths: impl Iterator<Item = usize>) {
    let lengths: Vec<_> = lengths.filter(|&n| n != 0).collect();
    let total: usize = lengths.iter().sum();
    let base = timed.last().map_or(0, |p| p.2);
    let (mut from, mut done) = (start, 0);
    for n in lengths {
        done += n;
        let till = start.saturating_add((i64::from(span) * done as i64 / total as i64) as i32);
        timed.push((from, till, base + done));
        from = till;
    }
}

/// The letters of a word; of one in a writing without spaces, two by two.
fn shares(word: &str) -> Vec<usize> {
    let n = letters(word);
    let spaceless = |c: char| matches!(c, '\u{0e00}'..='\u{0eff}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}');
    if n < 4 || !word.chars().any(spaceless) {
        return if n == 0 { vec![] } else { vec![n] };
    }
    (0..n.div_ceil(2)).map(|i| (n - 2 * i).min(2)).collect()
}

// ---- Pictures of them

/// What these pages have drawn for them, away from the screen's thread.
#[derive(Default)]
pub struct Shelf {
    work: Option<(mpsc::Sender<(String, String)>, mpsc::Receiver<(String, Option<ColorImage>)>)>,
    /// By what was asked; `None` where there can't be one, as on a PC.
    held: HashMap<String, Option<TextureHandle>>,
    asked: HashSet<String>,
    /// The song they're drawn with, and what's told of it; `None` until it's known, empty for
    /// what plays or played last.
    song: Option<(String, String)>,
    rights: WidgetRights,
    /// The one the phone was last asked to put on the home screen.
    pinned: Option<usize>,
    looked: f64,
    /// Until when it's looked at again by itself.
    watch: f64,
    trial: Option<Trial>,
    /// What a tap on the picture shows again.
    last: usize,
}

/// The shadow shown on this page: what was pressed, and since when, once its pictures are here.
#[derive(Clone, Copy)]
struct Trial { press: usize, since: Option<f64> }

impl Shelf {
    /// What may be done here, asked for once a second while it may change: the listener may be
    /// back from the phone's settings. With another song or cover everything is drawn again.
    fn look(app: &mut App, ctx: &Context, now: f64) {
        let dir = app.backend.data_dir().to_owned();
        app.mobile.pick.load(ctx, &dir, app.hide_explicit);
        let song = songpick::shown(app).map(|(t, _)| t);
        let known = song.is_some() || app.mobile.pick.loaded();
        let this = &mut app.mobile.shelf;
        let id = song.as_ref().map_or("", |t| t.id.as_str());
        if known && this.song.as_ref().is_none_or(|(of, _)| of != id) {
            this.song = Some((id.to_owned(), song.as_ref().map(songpick::told).unwrap_or_default()));
            this.asked.clear();
        }
        this.catch_up(ctx, now);
        if app.playing() || now < app.mobile.shelf.watch {
            need(ctx, Need::In(Duration::from_secs(1)), "widgets");
        }
    }

    fn catch_up(&mut self, ctx: &Context, now: f64) {
        if self.looked == 0.0 || now - self.looked > 1.0 {
            // Just opened, or something woke a page that stood still.
            if self.looked == 0.0 || now - self.looked > 2.0 {
                self.watch = now + 4.0;
            }
            let rights = platform::get().widget_rights();
            if rights.song != self.rights.song && self.song.as_ref().is_some_and(|(id, _)| id.is_empty()) {
                self.asked.clear();
            }
            (self.rights, self.looked) = (rights, now);
        }
        let Some((_, done)) = &self.work else { return };
        while let Ok((ask, picture)) = done.try_recv() {
            if self.asked.contains(&ask) {
                let picture = picture.map(|p| ctx.load_texture("widget", p, TextureOptions::LINEAR));
                self.held.insert(ask, picture);
            }
        }
    }

    /// Of the shadow only the pictures of the way that's tried now stay: 2 MB each.
    fn keep_frames(&mut self, frames: &[String]) {
        let stays = |ask: &String| !is_him(ask) || frames.contains(ask);
        self.held.retain(|ask, _| stays(ask));
        self.asked.retain(stays);
    }

    fn show(&mut self, press: usize) {
        (self.trial, self.last) = (Some(Trial { press, since: None }), press);
    }

    /// `None` until it's here, then what came of it. The one before stays while a new one is drawn.
    fn picture(&mut self, ctx: &Context, ask: String) -> Option<Option<TextureId>> {
        let Some((_, song)) = &self.song else { return None };
        if !self.asked.contains(&ask) {
            let (send, _) = self.work.get_or_insert_with(|| {
                let (send, asks) = mpsc::channel::<(String, String)>();
                let (answer, done) = mpsc::channel();
                let ctx = ctx.clone();
                let work = move || {
                    for (ask, song) in asks {
                        let picture = platform::get().widget_picture(&format!("{ask}{song}")).map(|(w, h, rgba)| ColorImage::from_rgba_premultiplied([w, h], &rgba));
                        if answer.send((ask, picture)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                };
                if let Err(e) = std::thread::Builder::new().name("widget pictures".into()).spawn(work) {
                    log::warn!("no pictures of the widgets: {e}");
                }
                (send, done)
            });
            let _ = send.send((ask.clone(), song.clone()));
            self.asked.insert(ask.clone());
        }
        self.held.get(&ask).map(|p| p.as_ref().map(TextureHandle::id))
    }
}

/// Behind the shadow, before it, or the whole.
const BEHIND: u8 = 1;
const BEFORE: u8 = 2;
const WHOLE: u8 = 3;

/// `Widget.preview`'s question for a picture `wide` dp across.
fn ask(sort: usize, style: usize, wide: f32, ppp: f32, layers: u8) -> String {
    let (w, h) = SORTS[sort].size;
    format!("{sort}|{}|{w}|{h}|{:.3}|{layers}", SORTS[sort].styles[style], wide / w * ppp)
}

/// And for him alone, small, `frame` of `FRAMES`.
fn ask_him(style: usize, press: usize, way: usize, frame: usize) -> String {
    let u = (frame as f32 + 0.6) / FRAMES as f32;
    format!("{}|{press}|{}|{u:.3}", ask(0, style, 360.0, 1.0, 0), PRESSES[press].1[way])
}

fn is_him(ask: &str) -> bool {
    ask.split('|').nth(5) == Some("0")
}

fn paint(pen: &Pen, rect: Rect, r: f32, tex: TextureId, k: f32) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    pen.ui.painter().add(egui::epaint::RectShape::filled(rect, r, Color32::from_white_alpha((255.0 * k) as u8)).with_texture(tex, uv));
}

// ---- The page

const GAP: f32 = 12.0;

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-widgets");
    let ctx = pen.ui.ctx().clone();
    Shelf::look(app, &ctx, pen.now);
    let (x, wide) = (pen.left + M, pen.wide() - 2.0 * M);
    let mut y = settings::head(app, pen, id, at, tr!("phone-widgets"));
    y += pen.lines(pos2(x, y + 2.0), Align::Min, Role::Body, tr!("phone-widgets-why"), pen.look.ink3, wide, 4) + 16.0;
    y = songpick::card(app, pen, y, id.with("song")) + 10.0;
    let now = if app.mobile.prefs.widgets.shadow { tr!("phone-on") } else { tr!("player-sleep-off") };
    if settings::row(pen, y, id.with("shadow"), tr!("phone-shadow"), now) {
        app.mobile.sub = Sub::Shadow;
    }
    y += 56.0 + 22.0;
    let names = [tr!("phone-widget-horizon"), tr!("phone-widget-eclipse"), tr!("phone-widget-square"), tr!("phone-widget-strip"), tr!("phone-lock-screen"), tr!("phone-camera-bar")];
    for (sort, name) in names.into_iter().enumerate() {
        if sort == BAR && !app.mobile.shelf.rights.bar {
            break;
        }
        let id = id.with(sort);
        y = pen.heading(y, id, name, None, None).0;
        if sort >= LOCK {
            let why = if sort == LOCK { tr!("phone-lock-screen-why") } else { tr!("phone-camera-bar-why") };
            y += pen.lines(pos2(x, y - 4.0), Align::Min, Role::Body, why, pen.look.ink3, wide, 4) + 12.0;
        }
        y = styles(app, pen, y, id, sort) + 6.0;
        if sort == LOCK {
            y = rights(app, pen, y, id);
        } else if sort == BAR {
            if app.mobile.prefs.widgets.style[BAR] != 0 && !app.mobile.shelf.rights.notes {
                let (end, tapped) = pen.card(y + 4.0, id.with("notes"), tr!("phone-camera-bar-allow"), tr!("phone-camera-bar-allow-why"), tr!("phone-allow"));
                if tapped {
                    platform::get().ask_notifications();
                }
                y = end;
            }
        } else if app.mobile.shelf.rights.pin {
            if pen.pill(id.with("pin"), x, y, tr!("phone-widget-add"), false).0 {
                super::haptic::play(Haptic::Confirm);
                platform::get().pin_widget(sort);
                (app.mobile.shelf.pinned, app.mobile.shelf.watch) = (Some(sort), pen.now + 5.0);
            }
            y += 48.0;
            let rights = &app.mobile.shelf.rights;
            if rights.refused && rights.maker && app.mobile.shelf.pinned == Some(sort) {
                let (end, tapped) = pen.card(y + 14.0, id.with("refused"), tr!("phone-widget-refused"), tr!("phone-widget-refused-why"), tr!("phone-open-settings"));
                if tapped {
                    platform::get().ask_lock_screen(true);
                }
                y = end;
            }
        }
        y += 28.0;
    }
    y
}

/// The looks one of them has, each a picture of it with the song that plays.
fn styles(app: &mut App, pen: &mut Pen, y: f32, id: Id, sort: usize) -> f32 {
    let (Sort { styles, size: (w, h), .. }, look) = (&SORTS[sort], pen.look.clone());
    let room = pen.wide() - 2.0 * M;
    let least = if w / h > 1.8 { 150.0 } else { 66.0 };
    let n = (((room + GAP) / (least + GAP)) as usize).clamp(1, 4);
    // Four in two lines of two, not three and one left over.
    let n = if n == 3 && styles.len() == 4 { 2 } else { n };
    let side = (room - GAP * (n - 1) as f32) / n as f32;
    let high = side * h / w;
    let r = match SORTS[sort].key {
        "eclipse" => side / 2.0,
        "lock" => 14.0,
        "strip" => 28.0 * side / w,
        "bar" => high / 2.0,
        _ => 30.0 * side / w,
    };
    let line = high + 36.0;
    let ppp = pen.ui.ctx().pixels_per_point();
    let ctx = pen.ui.ctx().clone();
    for (i, style) in styles.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(pen.left + M + (i % n) as f32 * (side + GAP), y + (i / n) as f32 * line), vec2(side, high));
        if !pen.sees(rect.with_max_y(rect.bottom() + 36.0)) {
            continue;
        }
        let tap = pen.tap(id.with(("style", i)), rect.with_max_y(rect.bottom() + 28.0));
        let on = app.mobile.prefs.widgets.style[sort] == i;
        if tap.tapped && !on {
            super::haptic::play(Haptic::Confirm);
            app.mobile.prefs.widgets.style[sort] = i;
        }
        let shown = rect.shrink(1.5 * tap.press);
        let r = if *style == "pill" { high / 2.0 } else { r };
        if sort == LOCK && i == 0 {
            phones_own(pen, shown, r);
        } else {
            match app.mobile.shelf.picture(&ctx, ask(sort, i, side, ppp, WHOLE)) {
                Some(Some(tex)) => paint(pen, shown, if sort == LOCK { r } else { 0.0 }, tex, 1.0),
                _ => pen.raised(shown, r, 0.0),
            }
        }
        if on {
            pen.ui.painter().rect_stroke(shown.expand(4.0), r + 4.0, Stroke::new(2.0, look.ink), egui::StrokeKind::Middle);
        }
        pen.write(pos2(rect.center().x, rect.bottom() + 17.0), Align::Center, Role::Body, style_name(sort, style), if on { look.ink } else { look.ink3 }, side + GAP - 2.0);
    }
    y + styles.len().div_ceil(n) as f32 * line
}

/// The lock screen a phone comes with: a clock, and its card for what plays.
fn phones_own(pen: &Pen, rect: Rect, r: f32) {
    let (look, p) = (&pen.look, pen.ui.painter());
    p.rect(rect, r, look.raised, Stroke::new(1.0, look.rule), egui::StrokeKind::Inside);
    let k = rect.width() / 100.0;
    let bar = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        p.rect_filled(Rect::from_min_size(rect.min + vec2(x, y) * k, vec2(w, h) * k), h * k / 2.0, c);
    };
    bar(30.0, 30.0, 40.0, 10.0, theme::with_alpha(look.ink, 0.5));
    bar(38.0, 46.0, 24.0, 4.0, look.ink3);
    let card = Rect::from_min_size(rect.min + vec2(9.0, 128.0) * k, vec2(82.0, 44.0) * k);
    p.rect_filled(card, 9.0 * k, look.raised_hi);
    p.rect_filled(Rect::from_min_size(card.min + vec2(6.0, 6.0) * k, vec2(16.0, 16.0) * k), 4.0 * k, look.ink3);
    bar(36.0, 136.0, 34.0, 4.0, look.ink2);
    bar(36.0, 144.0, 22.0, 3.0, look.ink3);
    bar(15.0, 162.0, 70.0, 2.0, look.ink3);
}

/// What the phone still has to allow for Umbra's lock screen. Only the listener can.
fn rights(app: &App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let rights = &app.mobile.shelf.rights;
    if app.mobile.prefs.widgets.style[LOCK] == 0 {
        return y;
    }
    let (title, why, makers) = match (rights.lock, rights.maker) {
        // The maker's page has that one too, and is Umbra's alone.
        (false, true) => (tr!("phone-lock-allow-maker"), tr!("phone-lock-allow-maker-why"), true),
        (false, false) => (tr!("phone-lock-allow"), tr!("phone-lock-allow-why"), false),
        // It can't be asked whether these are on.
        (true, true) if !rights.lock_seen => (tr!("phone-lock-maker"), tr!("phone-lock-maker-why"), true),
        _ => return y,
    };
    let (end, tapped) = pen.card(y + 4.0, id.with("allow"), title, why, tr!("phone-open-settings"));
    if tapped {
        platform::get().ask_lock_screen(makers);
    }
    end
}

// ---- The shadow

pub fn shadow(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-shadow");
    let ctx = pen.ui.ctx().clone();
    Shelf::look(app, &ctx, pen.now);
    let y = settings::head(app, pen, id, at, tr!("phone-shadow")) + 4.0;
    let w = pen.wide() - 2.0 * M;
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(w, w * SORTS[0].size.1 / SORTS[0].size.0));
    let end = presses(app, pen, rect.bottom() + 14.0, id, pen.top + 12.0 + rect.height());
    // Drawn last: it stays at the top while the rest goes on under it, to be seen from each switch.
    let stuck = rect.translate(vec2(0.0, (pen.top + 12.0 - rect.top()).max(0.0)));
    if stuck != rect {
        let (p, canvas) = (pen.ui.painter(), pen.look.canvas);
        let edge = stuck.bottom() + 8.0;
        p.rect_filled(Rect::from_min_max(pos2(pen.left, pen.screen.top()), pos2(pen.right, edge)), 0.0, canvas);
        super::super::shell::smooth_vgradient(p, Rect::from_min_max(pos2(pen.left, edge), pos2(pen.right, edge + 18.0)), canvas, theme::with_alpha(canvas, 0.0));
    }
    stage(app, pen, id.with("stage"), stuck);
    end
}

/// The switch for all of it, and what each press does. `under`: how far down the picture covers it.
fn presses(app: &mut App, pen: &mut Pen, mut y: f32, id: Id, under: f32) -> f32 {
    let all = &mut app.mobile.prefs.widgets.shadow;
    let (next, tapped) = settings::toggle(pen, y, id.with("all"), tr!("phone-shadow-all"), tr!("phone-shadow-all-why"), *all);
    if tapped {
        *all = !*all;
    }
    y = next + 14.0;
    if !app.mobile.prefs.widgets.shadow {
        return y;
    }
    let names = [tr!("phone-shadow-skip"), tr!("phone-shadow-pause"), tr!("phone-shadow-back")];
    let whys = [tr!("phone-shadow-skip-why"), tr!("phone-shadow-pause-why"), tr!("phone-shadow-back-why")];
    for (i, (_, ways)) in PRESSES.iter().enumerate() {
        let id = id.with(i);
        let p = app.mobile.prefs.widgets.presses[i];
        let (next, tapped) = settings::toggle(pen, y, id.with("on"), names[i], whys[i], p.on);
        if tapped {
            app.mobile.prefs.widgets.presses[i].on = !p.on;
        }
        y = next + 4.0;
        if p.on {
            // Tried as it's picked.
            let mut x = pen.left + M;
            for (k, way) in ways.iter().enumerate() {
                let (label, r) = (way_name(way), pen.right - M);
                let wide = pen.pill_width(label);
                if x + wide > r && x > pen.left + M {
                    (x, y) = (pen.left + M, y + 58.0);
                }
                if pen.pill(id.with(("way", k)), x, y, label, p.way == k).0 {
                    super::haptic::play(Haptic::Confirm);
                    app.mobile.prefs.widgets.presses[i].way = k;
                    app.mobile.shelf.show(i);
                }
                x += wide + 10.0;
            }
            y = speed(app, pen, y + 48.0 + 10.0, id.with("speed"), i, under);
        }
        y += 18.0;
    }
    y
}

/// The widget in the listener's own style, for the shadow to be seen on. A tap shows it again.
fn stage(app: &mut App, pen: &mut Pen, id: Id, rect: Rect) {
    let ctx = pen.ui.ctx().clone();
    let (prefs, shelf) = (&app.mobile.prefs.widgets, &mut app.mobile.shelf);
    let style = prefs.style[0];
    let tap = pen.tap(id, rect);
    if tap.tapped && prefs.shadow {
        if let Some(press) = [shelf.last, 0, 1, 2].into_iter().find(|i| prefs.presses[*i].on) {
            shelf.show(press);
        }
    }
    let him = shelf.trial.and_then(|t| {
        let p = prefs.presses[t.press];
        let asks: Vec<_> = (0..FRAMES).map(|i| ask_him(style, t.press, p.way, i)).collect();
        if t.since.is_none() {
            shelf.keep_frames(&asks);
        }
        let frames: Vec<_> = asks.into_iter().filter_map(|ask| shelf.picture(&ctx, ask)).collect();
        // All of them first, so that he's as fast as on the home screen.
        if frames.len() < FRAMES {
            return None;
        }
        let since = *shelf.trial.as_mut()?.since.get_or_insert(pen.now);
        let u = (pen.now - since) / (TIME / f64::from(p.speed));
        need(&ctx, Need::Next, "shadow");
        frames.get((u * FRAMES as f64) as usize).copied()
    });
    if him.is_none() && shelf.trial.is_some_and(|t| t.since.is_some()) {
        shelf.trial = None;
    }
    if !pen.sees(rect) {
        return;
    }
    let shown = rect.shrink(1.5 * tap.press);
    let ppp = ctx.pixels_per_point();
    let r = 30.0 * rect.width() / SORTS[0].size.0;
    let behind = shelf.picture(&ctx, ask(0, style, rect.width(), ppp, BEHIND));
    let before = shelf.picture(&ctx, ask(0, style, rect.width(), ppp, BEFORE));
    match behind {
        Some(Some(tex)) => paint(pen, shown, 0.0, tex, 1.0),
        _ => pen.raised(shown, r, 0.0),
    }
    for tex in [him, before].into_iter().flatten().flatten() {
        paint(pen, shown, 0.0, tex, 1.0);
    }
}

/// How fast he is, on a line from half as fast to twice.
fn speed(app: &mut App, pen: &mut Pen, y: f32, id: Id, i: usize, under: f32) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 66.0));
    if !pen.sees(rect) || rect.bottom() < under {
        return rect.bottom();
    }
    let look = pen.look.clone();
    let (left, right, line) = (pen.left + M + 8.0, pen.right - M - 8.0, y + 46.0);
    let grip = Rect::from_min_max(pos2(pen.left, (line - 22.0).max(under)), pos2(pen.right, line + 22.0));
    pen.touch.zone(id, grip, pen.layer, Kind::Handle);
    if let Some(d) = pen.touch.drag(id) {
        let was = app.mobile.prefs.widgets.presses[i].speed;
        let new = at_line((d.at.x - left) / (right - left));
        app.mobile.prefs.widgets.presses[i].speed = new;
        if was != new && new == 1.0 {
            super::haptic::play(Haptic::Past);
        }
        if d.let_go.is_some() {
            app.mobile.shelf.show(i);
        }
        need(pen.ui.ctx(), Need::Next, "shadow speed");
    }
    let now = app.mobile.prefs.widgets.presses[i].speed;
    pen.write(pos2(pen.left + M, y + 14.0), Align::Min, Role::Body, tr!("settings-speed"), look.ink2, 200.0);
    pen.write(pos2(pen.right - M, y + 14.0), Align::Max, Role::Body, &pages::times(now), look.ink2, 100.0);
    let at = egui::lerp(left..=right, on_line(now));
    let p = pen.ui.painter();
    p.line_segment([pos2(left, line), pos2(right, line)], Stroke::new(3.0, theme::with_alpha(look.ink, 0.2)));
    p.line_segment([pos2(left, line), pos2(at, line)], Stroke::new(3.0, look.ink));
    // As he is, unless told otherwise.
    p.add(Shape::circle_filled(pos2((left + right) / 2.0, line), 3.0, look.ink3));
    p.circle_filled(pos2(at, line), 9.0, look.ink);
    rect.bottom()
}

/// Once as fast is in the middle. In steps of a twentieth.
fn at_line(k: f32) -> f32 {
    let v = SPEED.start() * (SPEED.end() / SPEED.start()).powf(k.clamp(0.0, 1.0));
    let v = (v * 20.0).round() / 20.0;
    if (v - 1.0).abs() < 0.06 { 1.0 } else { v }
}

fn on_line(speed: f32) -> f32 {
    (speed / SPEED.start()).ln() / (SPEED.end() / SPEED.start()).ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_knows_every_style_and_way() {
        let art = include_str!("../../android/app/src/main/java/music/umbra/app/WidgetArt.java");
        let looks = include_str!("../../android/app/src/main/java/music/umbra/app/Looks.java");
        let list = |all: &[&str]| all.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ");
        for sort in &SORTS {
            let own: Vec<_> = sort.styles.iter().copied().filter(|s| *s != "off").collect();
            assert!(art.contains(&format!("{{{}}},", list(&own))), "{}", sort.key);
        }
        assert!(looks.contains(&format!("TYPES = {{{}}}", list(&SORTS.each_ref().map(|s| s.key)))));
        assert!(looks.contains(&format!("PRESSES = {{{}}}", list(&PRESSES.map(|p| p.0)))));
        for (_, ways) in PRESSES {
            // The first is what it falls back to.
            for way in &ways[1..] {
                assert!(art.contains(&format!("case \"{way}\":")), "{way}");
            }
        }
    }

    #[test]
    fn the_widgets_are_told_how_to_look() {
        let mut w = Widgets::default();
        assert_eq!(w.told(), "horizon=card;eclipse=cover;square=cover;strip=card;lock=off;bar=off;skip=1,dissolve,1.00;pause=1,appears,1.00;back=1,gather,1.00");
        assert!(!w.sings());
        w.style = [5, 3, 1, 2, 3, 2];
        w.presses[1].on = false;
        (w.presses[2].way, w.presses[2].speed) = (2, 1.5);
        assert_eq!(w.told(), "horizon=verse;eclipse=vinyl;square=album;strip=lit;lock=lit;bar=ring;skip=1,dissolve,1.00;pause=0,appears,1.00;back=1,passing,1.50");
        assert!(w.sings());
        w.shadow = false;
        assert!(w.told().ends_with("skip=0,dissolve,1.00;pause=0,appears,1.00;back=0,passing,1.50"), "switched off as a whole each keeps what it had");
    }

    #[test]
    fn only_the_shadow_being_tried_keeps_its_pictures() {
        let whole = ask(0, 1, 360.0, 3.0, WHOLE);
        let way = |way| (0..FRAMES).map(|i| ask_him(1, 0, way, i)).collect::<Vec<_>>();
        let mut shelf = Shelf::default();
        for one in [vec![whole.clone()], way(0), way(1)].concat() {
            shelf.held.insert(one.clone(), None);
            shelf.asked.insert(one);
        }
        shelf.keep_frames(&way(1));
        assert_eq!((shelf.held.len(), shelf.asked.len()), (1 + FRAMES, 1 + FRAMES));
        assert!(shelf.held.contains_key(&whole) && shelf.asked.contains(&way(1)[0]));
    }

    #[test]
    fn the_speed_line_goes_from_half_to_twice() {
        assert_eq!([at_line(-1.0), at_line(0.0), at_line(0.5), at_line(1.0), at_line(3.0)], [0.5, 0.5, 1.0, 2.0, 2.0]);
        for v in [0.5, 0.75, 1.0, 1.5, 2.0] {
            assert_eq!(at_line(on_line(v)), v);
        }
    }

    #[test]
    fn words_go_out_in_order_and_on_time() {
        let line = |start, text: &str, instrumental| Line { start, text: text.into(), instrumental, ..Default::default() };
        let l = lyrics(vec![line(4000, "second\tone", false), line(100, " first ", false), line(9000, "x", true), line(12_000, "last", false)]);
        // Only the lines have times: their words light up one soon after the other. A break has the note.
        assert_eq!(lines(&l, -200), "0\tfirst\t0:0:5\n3800\tsecond one\t3800:3880:6 3880:3920:9\n8800\t\u{266a}\t8800:9300:1 9300:9800:2 9800:10300:3 10300:10800:4 10800:11300:5 11300:11800:6\n11800\tlast\t11800:11860:4");
        assert_eq!(lines(&l, 0).lines().map(|l| l.split('\t').count()).max(), Some(3));
    }

    fn lyrics(lines: Vec<Line>) -> Lyrics {
        Lyrics { lines, sync: Sync::Line, provider: Provider::ALL[0], language: None, songwriters: vec![], unison: None }
    }

    #[test]
    fn each_word_goes_out_with_its_own_time() {
        let part = |start, dur, text: &str, bg| crate::lyrics::Part { start, dur, text: text.into(), bg };
        let parts = vec![part(1000, 300, "Hold ", false), part(1300, 200, "to", false), part(1500, 9000, "night", false), part(1700, 400, "(ooh)", true)];
        let mut l = lyrics(vec![Line { start: 1000, dur: 9500, text: "Hold tonight (ooh)".into(), parts, ..Default::default() }]);
        l.sync = Sync::Word;
        // Syllables keep their own times. Background voices don't affect the count.
        assert_eq!(lines(&l, 500), "1500\tHold tonight\t1500:1800:4 1800:2000:6 2000:11000:11");
    }

    #[test]
    fn a_line_without_words_times_lights_up_in_a_wave() {
        let line = |start, dur, text: &str| Line { start, dur, text: text.into(), ..Default::default() };
        // One word after the other, with no gaps, however long the line is.
        let (_, quick) = pieces(&line(0, 0, "one two three"), Some(1000));
        assert_eq!(quick.last().map(|p| (p.1, p.2)), Some((180, 11)));
        assert!(quick.windows(2).all(|p| p[0].1 == p[1].0 && p[0].2 < p[1].2), "{quick:?}");
        let slow = pieces(&line(0, 60_000, "one two three"), None).1;
        assert_eq!(slow.last().unwrap().1, 180);
        assert_eq!(pieces(&line(0, 90, "one two three"), None).1.last().unwrap().1, 90);
        assert_eq!(pieces(&line(5, 0, "\u{591c}\u{306b}\u{99c6}\u{3051}\u{308b}"), Some(1005)).1.iter().map(|p| p.2).collect::<Vec<_>>(), [2, 4, 5]);
        // What Java counts: one outside the first plane is two.
        assert_eq!(letters(" a \u{1f3b5} b"), 4);
        assert_eq!(pieces(&line(0, 0, " "), None), (String::new(), vec![]));
    }

    #[test]
    fn groups_and_lines_share_only_the_time_they_have() {
        let line = Line { start: 900, dur: 2000, text: "A new moon".into(), ..Default::default() };
        assert_eq!(pieces(&line, Some(8000)).1, [(900, 922, 1), (922, 990, 4), (990, 1080, 8)]);
        let part = |start, dur, text: &str| crate::lyrics::Part { start, dur, text: text.into(), bg: false };
        let group = Line { parts: vec![part(1000, 800, "A new "), part(2300, 1000, "moon")], ..line };
        assert_eq!(pieces(&group, Some(3000)).1, [(1000, 1200, 1), (1200, 1800, 4), (2300, 3000, 8)]);
        assert_eq!(heard(&AudioStatus::default()), -1);
    }

    #[test]
    fn the_clock_is_the_players_own_and_waits_while_a_song_loads() {
        let mut app = App::for_tests();
        app.play_loose(songs(3), 0);
        app.pass(5.0);
        let at = heard(&app.audio.status);
        assert!((3000..=5200).contains(&at), "{at}");
        app.silent.hold();
        app.next();
        app.pass(0.5);
        assert_eq!(heard(&app.audio.status), -1, "not where the last song was");
        app.silent.release();
        app.pass(1.0);
        assert!((0..=1100).contains(&heard(&app.audio.status)));
    }

    fn songs(n: usize) -> Vec<crate::model::Track> {
        (0..n).map(|i| crate::model::Track { id: format!("song{i}"), title: format!("Song {i}"), duration: Some(200), ..Default::default() }).collect()
    }

    #[test]
    fn edits_refresh_the_same_source_and_a_skip_rejects_the_old_words() {
        let mut app = App::for_tests();
        app.play_loose(songs(2), 0);
        app.pass(1.0);
        app.mobile.prefs.widgets.style[0] = 5;
        let lines = lyrics(vec![Line { text: "One".into(), ..Default::default() }]);
        app.lyrics_custom = true;
        app.lyrics = Some(("song0".into(), crate::lyrics::LyricsSet { sources: vec![lines], ..Default::default() }));
        tell(&mut app);
        let before = app.mobile.told.lines.clone().unwrap();
        app.lyrics.as_mut().unwrap().1.sources[0].lines[0].text = "Two".into();
        app.lyrics_extras_gen += 1;
        tell(&mut app);
        assert_ne!(app.mobile.told.lines.as_ref(), Some(&before));
        // Held against the song, the same words can have other times.
        let told = app.mobile.told.lines.clone();
        let (id, mut set) = app.lyrics.clone().unwrap();
        (set.sources[0].lines[0].start, set.checked) = (700, 1);
        app.take_checked_lyrics(id, set);
        assert!(app.mobile.told.words_changed);
        tell(&mut app);
        assert!(!app.mobile.told.words_changed && app.mobile.told.lines == told);
        app.lyrics.as_mut().unwrap().0 = "previous".into();
        tell(&mut app);
        assert!(app.mobile.told.lines.is_none());
    }

    #[test]
    fn with_the_app_hidden_each_song_asks_for_its_words_soon() {
        use crate::backend::Req;
        let mut app = App::for_tests();
        app.mobile.prefs.widgets.style[0] = 5;
        app.play_loose(songs(3), 0);
        app.pass(1.0);
        app.asked();
        app.screen_off(4.0, |_| {});
        let whose = |app: &super::super::super::testing::Tested| {
            app.asked().into_iter().filter_map(|r| if let Req::Lyrics { track, .. } = r { Some(track.id) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(whose(&app), ["song0"]);
        app.next();
        app.screen_off(3.0, |_| {});
        assert_eq!(whose(&app), ["song1"], "asked once");
        assert!(app.mobile.told.lines.is_none());
    }

    #[test]
    fn what_comes_next_is_the_next_song_whatever_repeats() {
        let mut app = App::for_tests();
        assert!(coming(&app).is_none());
        app.play_loose(songs(2), 0);
        std::sync::Arc::make_mut(&mut app.hidden_tracks).insert("song1".into());
        assert!(coming(&app).is_none());
        std::sync::Arc::make_mut(&mut app.hidden_tracks).clear();
        app.queue.repeat = Repeat::One;
        assert_eq!(coming(&app).map(|t| t.id.as_str()), Some("song1"));
        app.next();
        app.pass(0.5);
        let told = |app: &App| app.mobile.told.coming.clone();
        app.queue.repeat = Repeat::Off;
        app.pass(0.2);
        assert!(told(&app) == Some((Repeat::Off, String::new())));
        app.queue.repeat = Repeat::All;
        app.pass(0.2);
        assert!(told(&app) == Some((Repeat::All, "song0".into())));
    }
}
