//! The history on this phone, separate from a YouTube account's history.

use std::path::Path;
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, widgets};
use super::look::Role;
use super::pace::{Need, need};
use super::parts::{M, Pen, ROW};
use super::settings::{self, Sub};
use crate::history;
use crate::model::Track;

const WEEK: u64 = 7 * 24 * 3600 * 1000;

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-privacy");
    match app.mobile.sub {
        Sub::MostPlayed => return most(app, pen, at, id.with("top")),
        Sub::ClearHistory => {
            let (end, clear) = super::storage::confirm(app, pen, at, id.with("ask"), tr!("dialog-clear-history-title"), tr!("phone-set-privacy-forget"));
            if clear {
                app.mobile.top_songs = TopSongs::default();
                app.listening.clear();
            }
            return end;
        }
        _ => {}
    }

    let y = settings::head(app, pen, id, at, tr!("phone-set-privacy-title"));
    let y = pen.heading(y + 8.0, id, tr!("settings-history-data"), Some(tr!("phone-set-privacy-local")), None).0 - 8.0;
    let (mut y, tapped) = settings::toggle(pen, y, id.with("record"), tr!("settings-history"), tr!("phone-set-privacy-why"), app.listening_on);
    if tapped {
        app.listening_on = !app.listening_on;
        app.listening.set_on(app.listening_on && crate::backend::reports_plays());
    }
    if settings::row(pen, y, id.with("most"), tr!("phone-set-privacy-most"), "") {
        app.mobile.sub = Sub::MostPlayed;
    }
    y += 56.0;
    y = super::exports::history(app, pen, y);
    if settings::row(pen, y, id.with("clear"), tr!("settings-clear-history"), "") {
        app.mobile.sub = Sub::ClearHistory;
    }
    y += 64.0;
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("phone-set-privacy-scope"), pen.look.ink3, pen.wide() - 2.0 * M, 5)
}

type Songs = Vec<(Track, u32)>;

#[derive(Default)]
pub struct TopSongs {
    visit: Option<f64>,
    all_time: bool,
    hide_explicit: bool,
    reading: Option<mpsc::Receiver<anyhow::Result<Songs>>>,
    songs: Option<Songs>,
}

impl TopSongs {
    /// A snapshot for this visit. A new receiver leaves a late answer with its old page.
    fn read(&mut self, dir: &Path, visit: f64, all_time: bool, hide_explicit: bool) {
        let (send, receive) = mpsc::channel();
        *self = Self { visit: Some(visit), all_time, hide_explicit, reading: Some(receive), songs: None };
        let dir = dir.to_owned();
        let start = if all_time { 0 } else { crate::unix_ms().saturating_sub(WEEK) };
        let read = move || {
            let songs = history::ranking(&dir, start, 50, hide_explicit)
                .map(|plays| plays.into_iter().map(|p| (p.song.track(), p.plays)).collect());
            let _ = send.send(songs);
        };
        if let Err(e) = std::thread::Builder::new().name("listening history".into()).spawn(read) {
            self.reading = None;
            log::warn!("listening history: {e}");
        }
    }

    fn finish(&mut self) {
        let Some(rx) = &self.reading else { return };
        match rx.try_recv() {
            Ok(Ok(songs)) => self.songs = Some(songs),
            Ok(Err(e)) => log::warn!("listening history: {e:#}"),
            Err(TryRecvError::Disconnected) => {}
            Err(TryRecvError::Empty) => return,
        }
        self.reading = None;
    }
}

fn most(app: &mut App, pen: &mut Pen, at: f32, id: Id) -> f32 {
    let mut y = settings::head(app, pen, id, at, tr!("phone-set-privacy-most"));
    let top = &mut app.mobile.top_songs;
    let dir = app.backend.data_dir();
    let mut all_time = top.all_time;
    let mut x = pen.left + M;
    for (all, label) in [(false, tr!("phone-set-privacy-week")), (true, tr!("phone-set-privacy-ever"))] {
        let width = pen.pill_width(label);
        if x > pen.left + M && x + width > pen.right - M {
            (x, y) = (pen.left + M, y + 58.0);
        }
        if pen.pill(id.with(all), x, y, label, top.all_time == all).0 {
            all_time = all;
        }
        x += width + 10.0;
    }
    y += 66.0;
    if top.visit != Some(pen.since) || top.all_time != all_time || top.hide_explicit != pen.hide_explicit {
        top.read(dir, pen.since, all_time, pen.hide_explicit);
        pen.top_wanted = true;
        pen.came = None;
    }
    top.finish();
    if top.reading.is_some() {
        // Only a visible page asks for its answer. The worker never wakes the phone.
        need(pen.ui.ctx(), Need::In(Duration::from_millis(150)), "listening history");
        return pen.waiting(y, 3);
    }
    let Some(songs) = &top.songs else {
        let (end, retry) = pen.card(y, id, tr!("phone-set-privacy-error"), tr!("phone-set-privacy-read"), tr!("ui-try-again"));
        if retry {
            top.read(dir, pen.since, all_time, pen.hide_explicit);
        }
        return end;
    };
    let shown: Vec<_> = songs.iter().filter(|(t, _)| pen.shows(t)).collect();
    if shown.is_empty() {
        let why = if app.listening_on { tr!("phone-set-privacy-empty-why") } else { tr!("phone-set-privacy-off") };
        pen.nothing(y, id, tr!("phone-set-privacy-empty"), why, None);
        return y;
    }
    let h = ROW * pen.look.text.max(1.0);
    for (i, (song, plays)) in shown.iter().copied().enumerate() {
        let row = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), h));
        y += h;
        if !pen.sees(row) {
            continue;
        }
        let down = pen.rise(i);
        if played(pen, id.with(&song.id), row.translate(vec2(0.0, down)), song, *plays) {
            let tracks = shown.iter().map(|(song, _)| song.clone()).collect();
            pen.acts.push(Action::PlayFound(tracks, i));
        }
    }
    pen.settle();
    y
}

fn played(pen: &mut Pen, id: Id, row: Rect, song: &Track, plays: u32) -> bool {
    let tap = pen.press(id, row, true);
    pen.lit(row, tap.press);
    let (x, mid, look) = (row.left() + M, row.center().y, pen.look.clone());
    widgets::paint_song_cover(pen.ui, Rect::from_min_size(pos2(x, mid - 24.0), vec2(48.0, 48.0)), song, 14.0);
    let text = tr!("phone-song-plays", count = plays);
    let count = pen.write(pos2(row.right() - M, mid), Align::Max, Role::Body, &text, look.ink2, row.width() * 0.26);
    let x = x + 62.0;
    let width = count.left() - x - 12.0;
    pen.write(pos2(x, mid - 10.0 * look.text), Align::Min, Role::Row, &song.title, look.ink, width);
    pen.write(pos2(x, mid + 11.0 * look.text), Align::Min, Role::Body, &song.artist_line(), look.ink3, width);
    if tap.held {
        pen.menu = Some(song.clone());
    }
    tap.tapped
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use super::super::super::testing::{Memory, Tested};
    use egui::{Event, PointerButton};

    pub(in super::super) fn tap(app: &mut Tested, now: &mut f64, size: [f32; 2], id: Id) {
        for _ in 0..15 {
            *now += 1.0 / 30.0;
            app.frame(size, *now);
        }
        let pos = app.ctx.read_response(id).expect("visible control").rect.center();
        for pressed in [true, false] {
            *now += 1.0 / 30.0;
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, *now, vec![Event::PointerMoved(pos), button]);
        }
    }

    #[test]
    fn opt_out_persists_and_clear_can_be_cancelled() {
        let mut app = App::for_tests();
        let (size, id, mut now) = ([360.0, 640.0], Id::unique("m-privacy"), 0.0);
        (app.settings_open, app.mobile.sub) = (true, Sub::Privacy);
        tap(&mut app, &mut now, size, id.with("record"));
        assert!(!app.listening_on);
        let mut saved = Memory::default();
        app.save_settings(&mut saved);
        assert_eq!(saved.0["listening_history"], "0");
        tap(&mut app, &mut now, size, id.with("clear"));
        assert_eq!(app.mobile.sub, Sub::ClearHistory);
        tap(&mut app, &mut now, size, id.with("ask").with("cancel"));
        assert_eq!(app.mobile.sub, Sub::Privacy);
        assert!(!app.listening_on);
    }

    #[test]
    fn local_chart_plays_the_tapped_song_and_back_returns_to_privacy() {
        let mut app = App::for_tests();
        let (size, id, mut now) = ([480.0, 1067.0], Id::unique("m-privacy"), 0.0);
        (app.settings_open, app.mobile.sub) = (true, Sub::Privacy);
        tap(&mut app, &mut now, size, id.with("most"));
        assert_eq!(app.mobile.sub, Sub::MostPlayed);
        tap(&mut app, &mut now, size, id.with("top").with(true));
        let top = &mut app.mobile.top_songs;
        assert!(top.all_time);
        top.reading = None;
        let track = |name: &str| Track { title: name.repeat(30), id: name.into(), duration: Some(200), ..Default::default() };
        top.songs = Some(vec![(track("first"), 24), (track("second"), 1)]);
        tap(&mut app, &mut now, size, id.with("top").with("second"));
        app.frame(size, now + 0.1);
        assert_eq!(app.current_id(), Some("second"));
        let ctx = app.ctx.clone();
        assert!(super::super::nav::back(&mut app, &ctx));
        assert_eq!(app.mobile.sub, Sub::Privacy);
    }
}
