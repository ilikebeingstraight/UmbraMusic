//! The song the pages about widgets show them with: the one played most in the last seven days,
//! or one the listener picks. The widgets themselves always show what plays.

use std::sync::mpsc::{self, TryRecvError};

use egui::{Align, Context, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::{App, find, lists, widgets};
use super::look::{self, Role};
use super::nav;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen, ROW};
use super::settings::{self, Sub};
use crate::backend::Req;
use crate::history;
use crate::model::Track;
use crate::platform::Haptic;
use crate::theme::icon;

const WEEK_MS: u64 = 7 * 24 * 3600 * 1000;
/// Typing has paused.
const PAUSE: f64 = 0.35;

#[derive(Default)]
struct Tops {
    /// The last seven days' most played, with how often each was.
    week: Vec<(Track, u32)>,
    ever: Vec<Track>,
}

#[derive(Default)]
pub struct Pick {
    coming: Option<mpsc::Receiver<Tops>>,
    filtered: bool,
    tops: Option<Tops>,
    typed: String,
    due: Option<f64>,
    asked: Option<String>,
    /// The listener's own songs with what's typed in them.
    own: Vec<Track>,
    /// What was searched for, and what there is; `None` when it couldn't be asked.
    found: Option<(String, Option<Vec<Track>>)>,
}

/// Why it's this one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why { Picked, Week(u32), Ever, Playing }

impl Pick {
    /// The history is read once, as the pages open, away from the screen's thread.
    pub fn load(&mut self, ctx: &Context, dir: &std::path::Path, filtered: bool) {
        if filtered != self.filtered {
            self.filtered = filtered;
            self.coming = None;
            self.tops = None;
        }
        if self.tops.is_some() {
            return;
        }
        let coming = self.coming.get_or_insert_with(|| {
            let (send, coming) = mpsc::channel();
            let (ctx, dir) = (ctx.clone(), dir.to_owned());
            let read = move || {
                let most = |since, n| history::ranking(&dir, since, n, filtered).inspect_err(|e| log::warn!("the most played songs: {e:#}")).unwrap_or_default();
                let week = most(crate::unix_ms().saturating_sub(WEEK_MS), 5).into_iter().map(|p| (p.song.track(), p.plays)).collect();
                let _ = send.send(Tops { week, ever: most(0, 20).into_iter().map(|p| p.song.track()).collect() });
                if crate::platform::get().on_screen() {
                    ctx.request_repaint();
                }
            };
            if let Err(e) = std::thread::Builder::new().name("most played".into()).spawn(read) {
                log::warn!("the most played songs: {e}");
            }
            coming
        });
        match coming.try_recv() {
            Ok(tops) => self.tops = Some(tops),
            Err(TryRecvError::Disconnected) => self.tops = Some(Tops::default()),
            Err(TryRecvError::Empty) => {}
        }
    }

    pub fn loaded(&self) -> bool {
        self.tops.is_some()
    }

    pub fn opened(&self) -> bool {
        self.coming.is_some()
    }
}

/// The song to show the widgets with. `None`: nothing was ever played or picked.
pub fn shown(app: &App) -> Option<(Track, Why)> {
    let visible = |t: &Track| !(app.hide_explicit && t.explicit);
    if let Some(t) = app.mobile.prefs.widget_song.as_ref().filter(|t| visible(t)) {
        return Some((t.clone(), Why::Picked));
    }
    let tops = app.mobile.pick.tops.as_ref()?;
    let week = tops.week.iter().find(|(t, _)| visible(t)).map(|(t, n)| (t.clone(), Why::Week(*n)));
    let ever = || tops.ever.iter().find(|t| visible(t)).map(|t| (t.clone(), Why::Ever));
    week.or_else(ever).or_else(|| app.current().filter(|t| visible(t)).map(|t| (t.clone(), Why::Playing)))
}

/// It as `Widget.preview` reads it, after the question: a line each.
pub fn told(t: &Track) -> String {
    let line = |s: &str| s.replace(['\n', '\r'], " ");
    let album = t.album.as_ref().map_or("", |a| a.name.as_str());
    let cover = super::super::playback::cover_source(t).unwrap_or_default();
    format!("\n{}\n{}\n{}\n{}\n{cover}", line(&t.title), line(&t.artist_line()), line(album), t.duration.unwrap_or(200))
}

/// The answer to `Req::FindSongs`.
pub fn found(app: &mut App, query: String, tracks: Option<Vec<Track>>) {
    if app.mobile.pick.asked.as_ref() == Some(&query) {
        app.mobile.pick.found = Some((query, tracks));
    }
}

/// On the page of the widgets: the song they're shown with, and the way to another.
pub fn card(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    // The next visit starts afresh.
    let pick = &mut app.mobile.pick;
    if !pick.typed.is_empty() {
        pick.typed.clear();
        (pick.due, pick.asked, pick.found) = (None, None, None);
        pick.own.clear();
    }
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 76.0));
    if !pen.sees(rect) || !app.mobile.pick.loaded() {
        return rect.bottom();
    }
    let tap = pen.tap(id, rect);
    let look = pen.look.clone();
    let rect = rect.shrink(1.5 * tap.press);
    pen.raised(rect, 24.0, tap.press);
    let mid = rect.center().y;
    let mut x = rect.left() + 20.0;
    let (title, why) = match shown(app) {
        Some((t, why)) => {
            widgets::paint_song_cover(pen.ui, Rect::from_min_size(pos2(rect.left() + 14.0, mid - 24.0), vec2(48.0, 48.0)), &t, 14.0);
            x = rect.left() + 76.0;
            let why = match why {
                Why::Picked => tr!("phone-song-picked").to_owned(),
                Why::Week(n) => tr!("phone-song-week", count = n),
                Why::Ever => tr!("phone-song-ever").to_owned(),
                Why::Playing => tr!("phone-song-playing").to_owned(),
            };
            (t.title, why)
        }
        None => (tr!("phone-song-none").to_owned(), tr!("phone-song-none-why").to_owned()),
    };
    let w = rect.right() - 46.0 - x;
    pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, &title, look.ink, w);
    pen.write(pos2(x, mid + 11.0), Align::Min, Role::Body, &why, look.ink3, w);
    widgets::icon_at(pen.ui, pos2(rect.right() - 26.0, mid), icon::CHEVRON_RIGHT, 18.0, look.ink3);
    if tap.tapped {
        app.mobile.sub = Sub::Song;
    }
    y + 76.0
}

// ---- The page to pick one on

/// What a tap on it says: a song, or the week's most played again.
type Picked = Option<Option<Track>>;

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-song");
    let ctx = pen.ui.ctx().clone();
    let dir = app.backend.data_dir().to_owned();
    app.mobile.pick.load(&ctx, &dir, app.hide_explicit);
    let mut y = settings::head(app, pen, id, at, tr!("phone-song"));
    y += pen.lines(pos2(pen.left + M, y + 2.0), Align::Min, Role::Body, tr!("phone-song-why"), pen.look.ink3, pen.wide() - 2.0 * M, 3) + 16.0;
    y = field(app, pen, y, id.with("field")) + 18.0;
    let (end, picked) = if app.mobile.pick.typed.trim().is_empty() { own_songs(app, pen, y, id) } else { results(app, pen, y, id) };
    if let Some(song) = picked {
        super::haptic::play(Haptic::Confirm);
        app.mobile.prefs.widget_song = song;
        nav::back(app, &ctx);
    }
    end
}

fn field(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let look = pen.look.clone();
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 52.0));
    let focused = pen.ui.memory(|m| m.has_focus(id));
    pen.raised(rect, 24.0, if focused { 1.0 } else { 0.3 });
    widgets::icon_at(pen.ui, pos2(rect.left() + 25.0, rect.center().y), icon::SEARCH, 20.0, if focused { look.ink } else { look.ink3 });
    if pen.tap(id.with("box"), rect).tapped {
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    let inner = Rect::from_min_max(pos2(rect.left() + 50.0, rect.top()), pos2(rect.right() - 48.0, rect.bottom()));
    let font = look::typed(Role::Artist, look.text).font;
    let mut inside = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    inside.shrink_clip_rect(inner);
    let edit = egui::TextEdit::singleline(&mut app.mobile.pick.typed)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(Margin::ZERO)
        .font(font.clone())
        .text_color(look.ink)
        .hint_text(RichText::new(tr!("phone-song-type")).font(font).color(look.ink3))
        .desired_width(inner.width());
    let resp = inside.add(edit);
    let clear = !app.mobile.pick.typed.is_empty() && pen.icon(id.with("clear"), pos2(rect.right() - 26.0, rect.center().y), Icon::Glyph(icon::X), 18.0, look.ink2);
    if clear {
        app.mobile.pick.typed.clear();
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    if resp.changed() || clear {
        let own = matching(app, &app.mobile.pick.typed);
        let pick = &mut app.mobile.pick;
        pick.own = own;
        pick.due = (!pick.typed.trim().is_empty()).then_some(pen.now + PAUSE);
    }
    if resp.lost_focus() && pen.ui.input(|i| i.key_pressed(egui::Key::Enter)) && app.mobile.pick.due.is_some() {
        app.mobile.pick.due = Some(pen.now);
    }
    if let Some(due) = app.mobile.pick.due {
        if pen.now >= due {
            app.mobile.pick.due = None;
            let query = app.mobile.pick.typed.trim().to_owned();
            if app.mobile.pick.asked.as_ref() != Some(&query) || matches!(app.mobile.pick.found, Some((_, None))) {
                (app.mobile.pick.asked, app.mobile.pick.found) = (Some(query.clone()), None);
                app.backend.request(Req::FindSongs(query));
            }
        } else {
            need(pen.ui.ctx(), Need::In(std::time::Duration::from_secs_f64(due - pen.now)), "songs");
        }
    }
    rect.bottom()
}

/// Liked Music, as far as it's loaded.
fn liked(app: &App) -> &[Track] {
    app.lists.get(lists::LIKED_MUSIC).map_or(&[], |o| &o.c.tracks)
}

/// The listener's own songs with every word of `typed` in the title or the artist: there at
/// once, and without internet.
fn matching(app: &App, typed: &str) -> Vec<Track> {
    let typed = find::fold(typed);
    let words: Vec<&str> = typed.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let tops = app.mobile.pick.tops.as_ref();
    let tops = tops.into_iter().flat_map(|t| t.week.iter().map(|(t, _)| t).chain(&t.ever));
    let mut all: Vec<Track> = Vec::new();
    for t in tops.chain(liked(app)) {
        let of = find::fold(&format!("{} {}", t.title, t.artist_line()));
        if words.iter().all(|w| of.contains(w)) && all.iter().all(|o| o.id != t.id) {
            all.push(t.clone());
            if all.len() == 4 {
                break;
            }
        }
    }
    all
}

/// The week's most played, and the ones that stay loved.
fn own_songs(app: &App, pen: &mut Pen, mut y: f32, id: Id) -> (f32, Picked) {
    let mut picked = None;
    let on = app.mobile.prefs.widget_song.as_ref().map(|t| t.id.as_str());
    let Some(tops) = &app.mobile.pick.tops else { return (y, None) };
    // Back to it, whichever it is by then.
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), ROW));
    if pen.sees(rect) {
        let (tap, look, mid) = (pen.tap(id.with("auto"), rect), pen.look.clone(), rect.center().y);
        pen.lit(rect, tap.press);
        let w = pen.wide() - 2.0 * M - 40.0;
        pen.write(pos2(pen.left + M, mid - 10.0), Align::Min, Role::Row, tr!("phone-song-auto"), look.ink, w);
        pen.write(pos2(pen.left + M, mid + 11.0), Align::Min, Role::Body, tr!("phone-song-auto-why"), look.ink3, w);
        if on.is_none() {
            widgets::icon_at(pen.ui, pos2(pen.right - 30.0, mid), icon::CHECK, 20.0, look.ink);
        }
        if tap.tapped {
            picked = Some(None);
        }
    }
    y += ROW + 18.0;
    let mut list = |pen: &mut Pen, y: &mut f32, name: &str, songs: Vec<(&Track, String)>| {
        if songs.is_empty() {
            return;
        }
        *y = pen.heading(*y, id.with(name), name, None, None).0 - 6.0;
        for (t, note) in songs {
            if row(pen, *y, id.with((name, &t.id)), t, &note, on == Some(t.id.as_str())) {
                picked = Some(Some(t.clone()));
            }
            *y += ROW;
        }
        *y += 18.0;
    };
    let week = tops.week.iter().filter(|(t, _)| pen.shows(t)).map(|(t, n)| (t, tr!("phone-song-plays", count = *n))).collect();
    list(pen, &mut y, tr!("phone-songs-week"), week);
    let mut loved: Vec<(&Track, String)> = Vec::new();
    // Up to ten by plays, then likes.
    for (most, songs) in [(10, &tops.ever[..]), (25, liked(app))] {
        for t in songs {
            if loved.len() < most && pen.shows(t) && tops.week.iter().all(|(w, _)| w.id != t.id) && loved.iter().all(|(o, _)| o.id != t.id) {
                loved.push((t, String::new()));
            }
        }
    }
    list(pen, &mut y, tr!("phone-songs-loved"), loved);
    (y, picked)
}

/// The same song, also as another upload of it.
fn same(a: &Track, b: &Track) -> bool {
    a.id == b.id || (a.title == b.title && a.artist_line() == b.artist_line())
}

/// What's typed, in the listener's own songs and on YouTube Music.
fn results(app: &App, pen: &mut Pen, mut y: f32, id: Id) -> (f32, Picked) {
    let (pick, mut picked) = (&app.mobile.pick, None);
    let on = app.mobile.prefs.widget_song.as_ref().map(|t| t.id.as_str());
    let answer = pick.found.as_ref().filter(|(q, _)| q == pick.typed.trim()).map(|(_, tracks)| tracks);
    // While more is typed what was found before stays.
    let tracks = pick.found.as_ref().and_then(|(_, tracks)| tracks.as_deref()).unwrap_or_default();
    let all: Vec<&Track> = pick.own.iter().chain(tracks.iter().filter(|t| !pick.own.iter().any(|o| same(o, t)))).filter(|t| pen.shows(t)).collect();
    for t in &all {
        if row(pen, y, id.with(("found", &t.id)), t, "", on == Some(t.id.as_str())) {
            picked = Some(Some((*t).clone()));
        }
        y += ROW;
    }
    let say = match answer {
        None if tracks.is_empty() => {
            return (pen.waiting(y, 3), picked);
        }
        Some(None) => tr!("phone-song-failed"),
        Some(Some(_)) if all.is_empty() => tr!("phone-song-nothing"),
        _ => return (y, picked),
    };
    y += 20.0 + pen.lines(pos2(pen.left + M, y + 10.0), Align::Min, Role::Body, say, pen.look.ink3, pen.wide() - 2.0 * M, 3);
    (y, picked)
}

/// A song that's picked, not played, by a tap. `note`: at the right.
fn row(pen: &mut Pen, y: f32, id: Id, t: &Track, note: &str, on: bool) -> bool {
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), ROW));
    if !pen.sees(rect) {
        return false;
    }
    let (tap, look, mid) = (pen.tap(id, rect), pen.look.clone(), rect.center().y);
    pen.lit(rect, tap.press);
    let x = rect.left() + M;
    widgets::paint_song_cover(pen.ui, Rect::from_min_size(pos2(x, mid - 24.0), vec2(48.0, 48.0)), t, 14.0);
    let end = if on {
        widgets::icon_at(pen.ui, pos2(rect.right() - 30.0, mid), icon::CHECK, 20.0, look.ink);
        rect.right() - 50.0
    } else {
        pen.write(pos2(rect.right() - M, mid), Align::Max, Role::Body, note, look.ink3, 90.0).left() - 10.0
    };
    let x = x + 62.0;
    pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, &t.title, look.ink, end - x);
    pen.write(pos2(x, mid + 11.0), Align::Min, Role::Body, &t.artist_line(), look.ink3, end - x);
    tap.tapped
}

#[cfg(test)]
mod tests {
    use egui::{Event as Input, PointerButton, Pos2};

    use super::super::super::testing::Tested;
    use super::*;
    use crate::model::{Link, Thumb};

    const SIZE: [f32; 2] = [412.0, 892.0];

    fn song(id: &str) -> Track {
        let by = Link { name: format!("Artist {id}"), id: None };
        Track { id: id.into(), title: format!("Song {id}"), artists: vec![by], duration: Some(180), ..Default::default() }
    }

    fn run(app: &mut Tested, time: &mut f64, secs: f64) {
        for _ in 0..(secs * 30.0) as usize {
            *time += 1.0 / 30.0;
            app.frame(SIZE, *time);
        }
    }

    fn tap(app: &mut Tested, time: &mut f64, at: Pos2) {
        for pressed in [true, false] {
            *time += 1.0 / 30.0;
            let button = Input::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(SIZE, *time, vec![Input::PointerMoved(at), button]);
        }
        run(app, time, 0.2);
    }

    /// The page to pick one on, with a history.
    fn opened(week: &[(&str, u32)], ever: &[&str]) -> (Tested, f64) {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        run(&mut app, &mut time, 0.3);
        (app.settings_open, app.mobile.sub) = (true, Sub::Song);
        app.mobile.pick.tops = Some(Tops { week: week.iter().map(|(id, n)| (song(id), *n)).collect(), ever: ever.iter().map(|id| song(id)).collect() });
        run(&mut app, &mut time, 0.6);
        (app, time)
    }

    /// Down the page until a tap does what's waited for.
    fn down(app: &mut Tested, time: &mut f64, from: usize, done: impl Fn(&App) -> bool) -> f32 {
        let top = crate::platform::get().insets().top;
        let y = (from..800).step_by(20).find(|y| {
            tap(app, time, pos2(150.0, top + *y as f32));
            done(app)
        });
        y.expect("somewhere on the page") as f32 + top
    }

    #[test]
    fn the_weeks_most_played_goes_before_the_one_of_all_time() {
        let mut app = App::for_tests();
        assert_eq!(shown(&app), None, "the history isn't read yet");
        app.mobile.pick.tops = Some(Tops::default());
        assert_eq!(shown(&app), None);
        app.play_loose(vec![song("now")], 0);
        assert_eq!(shown(&app), Some((song("now"), Why::Playing)));
        app.mobile.pick.tops = Some(Tops { week: vec![], ever: vec![song("ever")] });
        assert_eq!(shown(&app), Some((song("ever"), Why::Ever)));
        app.mobile.pick.tops = Some(Tops { week: vec![(song("week"), 4), (song("b"), 2)], ever: vec![song("ever")] });
        assert_eq!(shown(&app), Some((song("week"), Why::Week(4))));
        app.mobile.prefs.widget_song = Some(song("mine"));
        assert_eq!(shown(&app), Some((song("mine"), Why::Picked)));
    }

    #[test]
    fn java_is_told_of_a_song_in_six_lines() {
        let t = Track { title: "Two\nlines | a bar".into(), thumbs: vec![Thumb { url: "https://x.test/a".into(), width: 120, height: 120 }], ..song("zz-not-here") };
        let told = format!("0|card{}", told(&t));
        let lines: Vec<_> = told.splitn(6, '\n').collect();
        assert_eq!(lines[..5], ["0|card", "Two lines | a bar", "Artist zz-not-here", "", "180"]);
        assert!(lines[5].starts_with("https://x.test/a"), "{}", lines[5]);
        let java = include_str!("../../android/app/src/main/java/music/umbra/app/Widget.java");
        assert!(java.contains(r#".split("\n", 6)"#));
    }

    #[test]
    fn a_tap_picks_one_and_the_way_back_to_the_weeks_is_first() {
        let (mut app, mut time) = opened(&[("a", 7), ("b", 3)], &["a", "c"]);
        // Past the field and the first row.
        down(&mut app, &mut time, 280, |app| app.mobile.sub == Sub::Widgets);
        assert_eq!(app.mobile.prefs.widget_song, Some(song("a")), "picked, and back at the widgets");
        assert!(!app.playing() && app.current().is_none(), "it isn't played");
        app.mobile.sub = Sub::Song;
        run(&mut app, &mut time, 0.6);
        // Down to the list by the field: a tap into it is no pick.
        down(&mut app, &mut time, 215, |app| app.mobile.sub == Sub::Widgets);
        assert_eq!(app.mobile.prefs.widget_song, None);
    }

    #[test]
    fn any_song_can_be_typed() {
        let (mut app, mut time) = opened(&[("night", 7)], &["day"]);
        let ctx = app.ctx.clone();
        down(&mut app, &mut time, 100, |_| ctx.memory(|m| m.has_focus(Id::unique("m-song").with("field"))));
        app.asked();
        time += 0.03;
        app.frame_with(SIZE, time, vec![Input::Text("Artist nig".into())]);
        assert_eq!(app.mobile.pick.own, [song("night")], "one's own are there at once");
        assert!(app.asked().is_empty(), "nobody is asked while it's typed");
        run(&mut app, &mut time, 0.6);
        let asked = app.asked();
        assert!(matches!(&asked[..], [Req::FindSongs(q)] if q == "Artist nig"), "once");
        found(&mut app, "an older one".into(), Some(vec![song("x")]));
        assert!(app.mobile.pick.found.is_none(), "too late");
        assert!(same(&song("night"), &Track { id: "other".into(), ..song("night") }) && !same(&song("night"), &song("nightfall")));
        found(&mut app, "Artist nig".into(), Some(vec![Track { id: "other".into(), ..song("night") }, song("nightfall")]));
        run(&mut app, &mut time, 0.2);
        // The second row: the first is its own, and isn't listed twice.
        let first = down(&mut app, &mut time, 215, |app| app.mobile.sub == Sub::Widgets);
        assert_eq!(app.mobile.prefs.widget_song, Some(song("night")));
        app.mobile.sub = Sub::Song;
        run(&mut app, &mut time, 0.6);
        assert!(app.mobile.pick.typed.is_empty() && app.mobile.pick.found.is_none(), "it starts afresh");
        app.mobile.pick.typed = "night".into();
        (app.mobile.pick.asked, app.mobile.pick.found) = (Some("night".into()), Some(("night".into(), Some(vec![song("a"), song("nightfall")]))));
        run(&mut app, &mut time, 0.2);
        tap(&mut app, &mut time, pos2(150.0, first + ROW));
        assert_eq!(app.mobile.prefs.widget_song, Some(song("nightfall")));
    }
}
