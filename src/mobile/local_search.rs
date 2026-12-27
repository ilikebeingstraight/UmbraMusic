//! Search in Umbra. These words belong to this field alone and never ask for suggestions.

use std::cmp::Reverse;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Weak};

use egui::{Align, Id, Key, Rect, pos2, vec2};

use super::super::{Action, App, LibTab, NpTab, Page, Repeat, collections, palette, widgets};
use super::look::Role;
use super::pace::{Need, need};
use super::parts::{ICON_SHARE, Icon, M, Pen, ROW};
use super::{below, menu, nav, playlist_edit, search, settings::Sub};
use crate::model::{Card, Target, Thumb};
use crate::theme::icon;

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    query: String,
    focus: bool,
    cursor: Option<usize>,
    recent: Vec<Id>,
    matches: Option<(u64, Vec<Entry>)>,
    // Keep an old allocation distinguishable even if the Spotify library is replaced.
    spotify: Option<Weak<Vec<Card>>>,
}

impl State {
    pub fn close(&mut self) {
        self.open = false;
        self.focus = false;
        self.query.clear();
        self.cursor = None;
        self.matches = None;
        self.spotify = None;
    }
}

pub(super) fn entry(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 54.0));
    if pen.sees(rect) {
        let tap = pen.tap(Id::unique("m-in-umbra"), rect);
        pen.lit(rect, tap.press);
        let mid = rect.center().y;
        let left = rect.left() + 50.0;
        let w = rect.right() - left - 36.0;
        widgets::icon_at(pen.ui, pos2(rect.left() + 24.0, mid), icon::COMPASS, 20.0, pen.look.ink2);
        pen.write(pos2(left, mid - 10.0), Align::Min, Role::Row, tr!("phone-lib-in-umbra"), pen.look.ink, w);
        pen.write(pos2(left, mid + 12.0), Align::Min, Role::Body, tr!("phone-lib-local-hint"), pen.look.ink3, w);
        widgets::icon_at(pen.ui, pos2(rect.right() - 22.0, mid), icon::CHEVRON_RIGHT, 18.0, pen.look.ink3);
        if tap.tapped {
            let s = &mut app.mobile.local_search;
            s.query.clone_from(&app.search_text);
            s.open = true;
            s.focus = true;
            app.suggest_due = None;
            pen.ui.memory_mut(|m| m.surrender_focus(search::field_id()));
            need(pen.ui.ctx(), Need::Next, "local search");
        }
    }
    rect.bottom() + 6.0
}

#[derive(Clone)]
enum Command {
    Go(Page),
    Settings(Sub),
    Open(Target),
    Player(NpTab),
    Menu(menu::Part),
    New,
    Toggle,
    Next,
    Previous,
    Shuffle,
    Repeat,
    Add,
    Share,
    Radio,
    Download,
}

impl Command {
    /// An approximate match mustn't change playback or download anything on Enter.
    fn needs_tap(&self) -> bool {
        matches!(self, Self::Toggle | Self::Next | Self::Previous | Self::Shuffle | Self::Repeat | Self::Radio | Self::Download | Self::Share)
    }

    fn run(self, app: &mut App, pen: &mut Pen) {
        match self {
            Self::Go(page) => pen.acts.push(Action::Go(page)),
            Self::Settings(sub) => {
                app.go(Page::Settings);
                if sub == Sub::Launcher {
                    super::launcher::open(app);
                } else {
                    app.mobile.sub = sub;
                }
            }
            Self::Open(target) => pen.acts.push(Action::Open(target)),
            Self::Player(tab) => {
                app.set_np_open(true);
                app.np_tab = tab;
            }
            Self::New => pen.acts.push(Action::NewPlaylist(Vec::new())),
            Self::Toggle => pen.acts.push(Action::TogglePlay),
            Self::Next => app.next(),
            Self::Previous => app.prev(),
            Self::Shuffle => app.toggle_shuffle(),
            Self::Repeat => app.queue.repeat = app.queue.repeat.next(),
            other => {
                let Some(t) = app.playing_track().cloned() else { return };
                match other {
                    Self::Menu(part) => menu::open(app, &t, part),
                    Self::Add => pen.acts.push(Action::AddToPlaylist(vec![t])),
                    Self::Share => pen.acts.push(Action::Share(Target::Song(t))),
                    Self::Radio => below::radio(app, &t),
                    Self::Download => pen.acts.push(Action::Download(t)),
                    _ => unreachable!(),
                }
            }
        }
    }
}

struct Entry {
    id: Id,
    label: String,
    detail: String,
    glyph: Icon,
    cover: Vec<Thumb>,
    command: Command,
}

fn playlists(app: &App) -> &[Card] {
    if !app.logged_in {
        return &[];
    }
    app.library.as_ref().map(|l| l.playlists.as_slice()).or(app.sidebar_cache.as_deref()).unwrap_or_default()
}

/// Keep the expensive fuzzy matches for a swipe. Recheck account, labels and the playing
/// song before dispatch so a changed playlist or track can't be chosen by an old press.
fn stamp(app: &App, s: &State, spotify: Option<&Arc<Vec<Card>>>) -> u64 {
    let mut hash = DefaultHasher::new();
    s.query.hash(&mut hash);
    crate::i18n::current().hash(&mut hash);
    app.backend.api().epoch().hash(&mut hash);
    app.logged_in.hash(&mut hash);
    app.show_podcasts.hash(&mut hash);
    app.playing().hash(&mut hash);
    app.buffering.hash(&mut hash);
    app.queue.shuffled().hash(&mut hash);
    app.queue.at_end().hash(&mut hash);
    (app.queue.repeat as u8).hash(&mut hash);
    if let Some(t) = app.playing_track() {
        t.id.hash(&mut hash);
        t.title.hash(&mut hash);
        t.first_artist_id().hash(&mut hash);
        t.album.as_ref().and_then(|a| a.id.as_deref()).hash(&mut hash);
        crate::downloads::is_listed(t).hash(&mut hash);
    }
    app.pinned.hash(&mut hash);
    let cards = playlists(app);
    (app.find.revision(), cards.as_ptr(), cards.len()).hash(&mut hash);
    spotify.map(Arc::as_ptr).hash(&mut hash);
    hash.finish()
}

fn matches(app: &App, s: &State, spotify: &[Card]) -> Vec<Entry> {
    let query = s.query.trim();
    let mut entries = Vec::new();
    let mut add = |command: Command, label: &str, detail: &str, glyph: Icon, cover: &[Thumb]| {
        let (fit, mut score) = if query.is_empty() {
            (palette::Fit::Close, 0)
        } else if let Some(rank) = palette::fuzzy_score(query, label) {
            rank
        } else {
            let Some(rank) = palette::fuzzy_score(query, &format!("{label} {detail}")) else { return };
            (rank.0, rank.1 - 10)
        };
        if label.eq_ignore_ascii_case(query) {
            score += 40;
        }
        let target = match &command {
            Command::Open(Target::Playlist(id) | Target::Album(id) | Target::Artist(id)) => Some(id.as_str()),
            _ => None,
        };
        let id = Id::unique(("m-local-entry", std::mem::discriminant(&command), label, detail, target));
        if let Some(i) = s.recent.iter().position(|&was| was == id) {
            score += 16 - i as i32 * 2;
        }
        entries.push((Reverse((fit, score)), Entry { id, label: label.to_owned(), detail: detail.to_owned(), glyph, cover: cover.to_vec(), command }));
    };
    let page = tr!("palette-pages");
    let settings = tr!("settings-title");
    let actions = tr!("palette-actions");
    for (go, label, glyph) in [
        (Page::Home, tr!("settings-home"), icon::HOUSE),
        (Page::Explore, tr!("nav-explore"), icon::COMPASS),
        (Page::NewReleases, tr!("nav-new-releases"), icon::DISC_3),
        (Page::Library(LibTab::Downloads), tr!("settings-downloads"), icon::DOWNLOAD),
    ] {
        add(Command::Go(go), label, page, Icon::Glyph(glyph), &[]);
    }
    let deeper = [
        (Sub::Equalizer, tr!("settings-equalizer")),
        (Sub::Themes, tr!("settings-themes")),
        (Sub::Launcher, tr!("settings-app-icon")),
        (Sub::HiddenHome, tr!("settings-hidden-home")),
        (Sub::DownloadFolder, tr!("settings-download-folder")),
        (Sub::Licences, tr!("phone-licenses")),
    ];
    for (sub, label) in std::iter::once((Sub::None, settings)).chain(super::preferences::pages()).chain(deeper) {
        add(Command::Settings(sub), label, if sub == Sub::None { page } else { settings }, Icon::Glyph(icon::SETTINGS), &[]);
    }
    if app.logged_in {
        add(Command::Settings(Sub::Channels), tr!("settings-channel"), settings, Icon::Glyph(icon::SETTINGS), &[]);
        add(Command::New, tr!("ui-new-playlist"), actions, Icon::Glyph(icon::LIST_PLUS), &[]);
        for tab in LibTab::ALL {
            if tab != LibTab::Downloads && (tab != LibTab::Podcasts || app.show_podcasts) {
                let label = if tab == LibTab::Saved { tr!("phone-lib-saved") } else { tab.label() };
                add(Command::Go(Page::Library(tab)), label, tr!("nav-library"), Icon::Glyph(icon::LIBRARY), &[]);
            }
        }
    }
    if let Some(t) = app.playing_track() {
        let (toggle, glyph) = if app.buffering || app.playing() { (tr!("ui-pause"), icon::PAUSE) } else { (tr!("ui-play"), icon::PLAY) };
        let shuffle = if app.queue.shuffled() { tr!("player-shuffle-off") } else { tr!("player-shuffle-on") };
        let (repeat, repeat_icon) = match app.queue.repeat.next() {
            Repeat::Off => (tr!("player-repeat-off"), icon::REPEAT),
            Repeat::All => (tr!("player-repeat-all"), icon::REPEAT),
            Repeat::One => (tr!("player-repeat-one"), icon::REPEAT_1),
        };
        for (command, label, glyph) in [
            (Command::Player(NpTab::Art), tr!("ui-now-playing"), Icon::Glyph(icon::MUSIC)),
            (Command::Player(NpTab::Lyrics), tr!("settings-lyrics"), Icon::Glyph(icon::MIC_VOCAL)),
            (Command::Player(NpTab::UpNext), tr!("ui-up-next"), Icon::Glyph(icon::LIST_MUSIC)),
            (Command::Menu(menu::Part::Song), tr!("ui-song-options"), Icon::Glyph(icon::MUSIC)),
            (Command::Menu(menu::Part::Sleep), tr!("player-sleep-timer"), Icon::Path(below::MOON)),
            (Command::Menu(menu::Part::Sound), tr!("phone-sound"), Icon::Path(below::SOUND)),
            (Command::Toggle, toggle, Icon::Glyph(glyph)),
            (Command::Previous, tr!("player-previous-song"), Icon::Glyph(icon::SKIP_BACK)),
            (Command::Shuffle, shuffle, Icon::Glyph(icon::SHUFFLE)),
            (Command::Repeat, repeat, Icon::Glyph(repeat_icon)),
        ] {
            add(command, label, &t.title, glyph, &[]);
        }
        if !app.queue.at_end() || app.queue.repeat == Repeat::All {
            add(Command::Next, tr!("player-next-song"), &t.title, Icon::Glyph(icon::SKIP_FORWARD), &[]);
        }
        if let Some(id) = widgets::go_to_album(t, None) {
            add(Command::Open(Target::Album(id)), tr!("player-go-to-album"), &t.title, Icon::Glyph(icon::DISC_3), &[]);
        }
        if let Some(id) = t.first_artist_id() {
            add(Command::Open(Target::Artist(id.into())), tr!("player-go-to-artist"), &t.title, Icon::Glyph(icon::USER), &[]);
        }
        if crate::jam::is_video_id(&t.id) {
            if app.logged_in {
                add(Command::Add, tr!("ui-add-playlist"), &t.title, Icon::Glyph(icon::LIST_PLUS), &[]);
            }
            add(Command::Share, tr!("ui-share"), &t.title, ICON_SHARE, &[]);
            add(Command::Radio, tr!("player-start-radio"), &t.title, Icon::Glyph(icon::RADIO), &[]);
            if !crate::downloads::is_listed(t) {
                add(Command::Download, tr!("settings-download"), &t.title, Icon::Glyph(icon::DOWNLOAD), &[]);
            }
        }
    }
    let cards = playlists(app);
    let order = collections::pinned_first(&app.pinned, cards, 0..cards.len());
    for (c, service) in order.into_iter().map(|i| (&cards[i], "YouTube Music")).chain(spotify.iter().map(|c| (c, "Spotify"))) {
        if matches!(c.target, Target::Playlist(_)) {
            add(Command::Open(c.target.clone()), &c.title, service, Icon::Glyph(icon::LIST_MUSIC), &c.thumbs);
        }
    }
    entries.sort_by_key(|(score, _)| *score);
    entries.into_iter().map(|(_, e)| e).collect()
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let page = nav::page_id(app);
    let mut s = std::mem::take(&mut app.mobile.local_search);
    let id = Id::unique("m-umbra-search");
    let field = search::field_id();
    let mid = pen.top + 26.0;
    let back = pen.icon(id.with("back"), pos2(pen.left + 28.0, mid), Icon::Glyph(icon::CHEVRON_LEFT), 24.0, pen.look.ink);
    pen.write(pos2(pen.left + 56.0, mid), Align::Min, Role::Title, tr!("phone-lib-in-umbra"), pen.look.ink, pen.wide() - 2.0 * M - 36.0);
    let rect = Rect::from_min_size(pos2(pen.left + M, mid + 28.0), vec2(pen.wide() - 2.0 * M, 50.0));
    if std::mem::take(&mut s.focus) {
        pen.ui.memory_mut(|m| m.request_focus(field));
    }
    let (up, down) = pen.ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)));
    let clear = !s.query.is_empty();
    let input = if clear { rect.with_max_x(rect.right() - 48.0) } else { rect };
    let resp = playlist_edit::input(pen, field, input, &mut s.query, tr!("phone-lib-local-hint"), false);
    let enter = resp.lost_focus() && pen.ui.input(|i| i.key_pressed(Key::Enter));
    let reset = clear && pen.icon(id.with("clear"), rect.right_center() - vec2(24.0, 0.0), Icon::Glyph(icon::X), 18.0, pen.look.ink2);
    if reset {
        s.query.clear();
        resp.request_focus();
    }
    let spotify = match app.transfer.lists() {
        crate::transfer::Lists::Ready(cards) => Some(cards),
        _ => None,
    };
    let key = stamp(app, &s, spotify.as_ref());
    if s.matches.as_ref().is_none_or(|(was, _)| *was != key) {
        s.spotify = spotify.as_ref().map(Arc::downgrade);
        s.matches = Some((key, matches(app, &s, spotify.as_deref().map_or(&[][..], Vec::as_slice))));
        s.cursor = None;
    }
    let rows = &s.matches.as_ref().unwrap().1;
    let mut at = at;
    if resp.changed() || reset {
        at = pen.touch.nudge(page, -f32::MAX, pen.screen.height());
    }
    let top = rect.bottom() + 8.0;
    if (up || down) && !rows.is_empty() {
        let last = rows.len() - 1;
        let next = match s.cursor {
            None if up => last,
            None => 0,
            Some(i) if up => i.saturating_sub(1),
            Some(i) => (i + 1).min(last),
        };
        s.cursor = Some(next);
        let bottom = pen.screen.bottom() - (pen.bottom + 166.0).max(crate::platform::get().insets().keyboard);
        let y = top + next as f32 * ROW - at;
        let by = (y + ROW - bottom).max(0.0) + (y - top).min(0.0);
        at = pen.touch.nudge(page, by, pen.screen.height());
    }
    let clip = pen.ui.clip_rect();
    let view = pen.screen.with_min_y(top);
    pen.ui.set_clip_rect(clip.intersect(view));
    let mut chosen = None;
    if rows.is_empty() {
        pen.write(pos2(pen.left + M, top + 36.0), Align::Min, Role::Heading, tr!("nav-no-results"), pen.look.ink2, pen.wide() - 2.0 * M);
    }
    for (i, entry) in rows.iter().enumerate().skip((at / ROW).floor() as usize) {
        let y = top + i as f32 * ROW - at;
        if y >= view.bottom() {
            break;
        }
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), ROW));
        if row(pen, rect, entry, s.cursor == Some(i)) {
            chosen = Some(entry);
        }
    }
    pen.ui.set_clip_rect(clip);
    let end = top - at + rows.len().max(1) as f32 * ROW;
    if enter && (s.cursor.is_some() || !s.query.trim().is_empty()) {
        chosen = rows.get(s.cursor.unwrap_or(0)).filter(|e| !e.command.needs_tap() || e.label.eq_ignore_ascii_case(s.query.trim()));
    }
    if back || chosen.is_some() {
        pen.ui.memory_mut(|m| m.surrender_focus(field));
        if let Some(e) = chosen.filter(|_| !back) {
            s.recent.retain(|&id| id != e.id);
            s.recent.insert(0, e.id);
            s.recent.truncate(8);
            e.command.clone().run(app, pen);
        }
        s.close();
        need(pen.ui.ctx(), Need::Next, "local result");
    }
    app.mobile.local_search = s;
    end
}

fn row(pen: &mut Pen, rect: Rect, e: &Entry, selected: bool) -> bool {
    let tap = pen.tap(e.id, rect);
    pen.lit(rect, if selected { 1.0 } else { tap.press });
    let mid = rect.center().y;
    let art = Rect::from_center_size(pos2(pen.left + M + 22.0, mid), vec2(44.0, 44.0));
    if e.cover.is_empty() {
        pen.raised(art, 14.0, tap.press);
        pen.draw_icon(art.center(), e.glyph, 20.0, pen.look.ink2);
    } else {
        pen.cover(art, &e.cover, 14.0);
    }
    let x = art.right() + 14.0;
    let w = pen.right - M - x;
    pen.write(pos2(x, mid - 11.0), Align::Min, Role::Row, &e.label, pen.look.ink, w);
    pen.write(pos2(x, mid + 12.0), Align::Min, Role::Body, &e.detail, pen.look.ink3, w);
    tap.tapped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;
    use crate::model::Track;
    use crate::ui::testing::Tested;
    use egui::{Event, FullOutput, PointerButton, Pos2, Shape};

    fn label(frame: &FullOutput, text: &str) -> Option<Pos2> {
        frame.shapes.iter().rev().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
    }

    fn tap(app: &mut Tested, size: [f32; 2], pos: Pos2, time: f64) {
        for (now, pressed) in [(time, true), (time + 0.05, false)] {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![Event::PointerMoved(pos), button]);
        }
        app.frame(size, time + 0.1);
    }

    #[test]
    fn search_settings_locally_back_and_return_to_music_without_a_suggestion_request() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = App::for_tests();
            let ctx = app.ctx.clone();
            app.go(Page::Search(String::new()));
            app.frame(size, 0.1);
            let out = app.frame(size, 1.0);
            tap(&mut app, size, label(&out, tr!("phone-lib-in-umbra")).unwrap(), 1.1);
            assert!(app.mobile.local_search.open);
            app.asked();
            app.frame(size, 1.4);
            app.frame_with(size, 1.5, vec![Event::Text(tr!("settings-equalizer").into())]);
            let out = app.frame(size, 2.0);
            assert!(app.search_text.is_empty());
            assert!(!app.asked().iter().any(|r| matches!(r, Req::Suggest { .. } | Req::Search(_))));
            tap(&mut app, size, label(&out, tr!("settings-equalizer")).unwrap(), 2.1);
            assert!(app.settings_open && app.mobile.sub == Sub::Equalizer);
            for sub in [Sub::Playback, Sub::Advanced, Sub::None] {
                assert!(nav::back(&mut app, &ctx) && app.settings_open && app.mobile.sub == sub);
            }
            assert!(nav::back(&mut app, &ctx) && !app.settings_open);
            assert!(matches!(app.page, Page::Search(_)) && !app.mobile.local_search.open);
        }
    }

    #[test]
    fn search_pause_parks_a_loading_song_until_explicit_play() {
        let mut app = App::for_tests();
        let size = [360.0, 640.0];
        app.go(Page::Search(String::new()));
        app.silent.hold();
        app.play_loose(vec![Track { id: "slow".into(), duration: Some(180), ..Default::default() }], 0);
        app.pass(0.5);
        assert!(app.buffering && !app.playing());
        app.mobile.local_search = State { open: true, query: tr!("ui-pause").into(), ..Default::default() };
        let loading = stamp(&app, &app.mobile.local_search, None);
        app.frame(size, 0.1);
        let out = app.frame(size, 1.0);
        tap(&mut app, size, label(&out, tr!("ui-pause")).unwrap(), 1.1);
        app.silent.release();
        app.pass(2.0);
        assert!(!app.playing() && !app.buffering);
        assert_eq!(app.resume_at, Some(std::time::Duration::ZERO));
        app.mobile.local_search.query = tr!("ui-pause").into();
        assert_ne!(stamp(&app, &app.mobile.local_search, None), loading);
        app.toggle();
        app.pass(2.0);
        assert!(app.playing() && app.current_id() == Some("slow"));
    }

    #[test]
    fn swiping_reuses_the_playlist_scan_until_a_change() {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.sidebar_cache = Some((0..4000).map(|i| Card {
            title: i.to_string(), subtitle: String::new(), thumbs: vec![], target: Target::Playlist(i.to_string()), round: false, links: vec![], album: None,
        }).collect());
        let s = State::default();
        let spotify = Arc::new(Vec::new());
        let key = stamp(&app, &s, Some(&spotify));
        for _ in 0..100 {
            assert_eq!(key, stamp(&app, &s, Some(&spotify)));
        }
        assert_ne!(key, stamp(&app, &s, Some(&Arc::new(Vec::new()))));
        app.sidebar_cache.as_mut().unwrap()[35].title = "Renamed".into();
        app.find.invalidate();
        let renamed = stamp(&app, &s, Some(&spotify));
        assert_ne!(renamed, key);
        app.pinned.push("35".into());
        assert_ne!(renamed, stamp(&app, &s, Some(&spotify)));
    }

    #[test]
    fn cached_playlists_sort_pins_first_and_never_appear_signed_out() {
        let mut app = App::for_tests();
        let card = |id: &str, title: &str| Card {
            title: title.into(), subtitle: String::new(), thumbs: vec![], target: Target::Playlist(id.into()), round: false, links: vec![], album: None,
        };
        app.sidebar_cache = Some(vec![card("PLa", "Björk"), card("PLb", "Björk")]);
        app.pinned.push("PLb".into());
        let state = State { query: "bjork".into(), ..Default::default() };
        app.logged_in = false;
        assert!(matches(&app, &state, &[]).is_empty());
        app.logged_in = true;
        let rows = matches(&app, &state, &[]);
        assert!(matches!(&rows[0].command, Command::Open(Target::Playlist(id)) if id == "PLb"));
        assert_ne!(rows[0].id, rows[1].id);
    }

    #[test]
    fn back_clears_the_local_query_only_and_a_typo_does_not_skip() {
        let mut app = App::for_tests();
        app.go(Page::Search("music".into()));
        app.play_loose(vec![Track { id: "one".into(), ..Default::default() }, Track { id: "two".into(), ..Default::default() }], 0);
        app.mobile.local_search = State { open: true, query: "nxet song".into(), focus: true, ..Default::default() };
        let ctx = app.ctx.clone();
        let size = [360.0, 640.0];
        app.frame(size, 0.1);
        app.frame(size, 1.0);
        let key = Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        app.frame_with(size, 1.1, vec![key]);
        assert_eq!(app.current_id(), Some("one"));
        assert!(app.mobile.local_search.open && nav::back(&mut app, &ctx));
        assert!(!app.mobile.local_search.open && app.mobile.local_search.query.is_empty());
        assert_eq!(app.search_text, "music");
    }
}
