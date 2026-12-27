//! Home, the feed filters, and the shelves hidden from it.

use std::sync::{Arc, Weak};

use egui::{Align, Id, Rect, Shape, Stroke, pos2, vec2};

use super::super::{Action, App, HomeFeed, Page, pages, reveal, widgets};
use super::look::Role;
use super::motion::Feel;
use super::parts::{CARD_H, Icon, M, Pen, ROW};
use super::{library, nav, settings};
use crate::model::{Shelf, ShelfKind, Target};
use crate::theme::{self, icon};
use crate::transfer::Feed;

/// Shelf order and item visibility are stable while a feed scrolls.
#[derive(Default)]
pub struct Layout {
    key: Option<Key>,
    hidden: Vec<String>,
    spotify: Option<Weak<Vec<Shelf>>>,
    rows: Vec<Section>,
    #[cfg(test)]
    builds: usize,
}

#[derive(PartialEq)]
struct Key {
    feed: HomeFeed,
    count: usize,
    more: bool,
    expanded: bool,
    hide_explicit: bool,
    videos: bool,
    wide: bool,
}

struct Section {
    id: Id,
    source: HomeFeed,
    index: usize,
    count: usize,
    filtered: Option<Box<[usize]>>,
    tiles: bool,
    wide: bool,
    quick: bool,
}

impl Section {
    fn at(&self, n: usize) -> usize {
        self.filtered.as_ref().map_or(n, |v| v[n])
    }

    fn last(&self, pen: &Pen, columns: usize) -> bool {
        columns > 1 && pen.touch.scrolled(self.id) >= (columns - 1) as f32 * (pen.wide() - 44.0) - 72.0
    }

    fn height(&self, pen: &Pen, shelf: &Shelf, over: bool, open: bool, quick: bool, busy: bool) -> f32 {
        let heading = if over { 58.0 } else { 40.0 } + if open { 104.0 } else { 0.0 };
        let body = match &shelf.kind {
            ShelfKind::Cards(_) if self.tiles => pen.wide() - 2.0 * M,
            ShelfKind::Cards(_) => CARD_H,
            ShelfKind::Songs { rows, .. } => {
                let rows = (*rows).clamp(1, 4);
                let columns = self.count.div_ceil(rows);
                let extra = if !quick { 0.0 } else if busy { 32.0 } else if columns == 1 || open || self.last(pen, columns) { 48.0 } else { 0.0 };
                2.0 + self.count.min(rows) as f32 * ROW + extra
            }
        };
        heading + body
    }
}

impl Layout {
    /// App clears this on a replacement. A page append, an expanded Quick picks shelf
    /// or a new Spotify feed can also change the order without replacing Home.
    fn prepare(&mut self, key: Key, ours: &[Shelf], spotify: Option<&Arc<Vec<Shelf>>>, hidden: &[String], mood: Option<&str>, hl: &str) {
        if self.key.as_ref() == Some(&key) && self.hidden == hidden && self.spotify.as_ref().map(Weak::as_ptr) == spotify.map(Arc::as_ptr) {
            return;
        }
        #[cfg(test)]
        { self.builds += 1; }
        let theirs = spotify.map_or(&[][..], |v| v.as_slice());
        let picks = (!key.expanded).then(|| crate::model::quick_picks(ours, hl)).flatten();
        let mut tiles = true;
        self.rows.clear();
        for (source, index, s) in sections(ours, theirs, hidden, key.more) {
            let mut row = Section {
                id: Id::unique(("m-home", source, index, &s.title, mood)), source, index,
                count: 0, filtered: None, tiles: false, wide: false, quick: false,
            };
            match &s.kind {
                ShelfKind::Cards(cards) => {
                    if key.hide_explicit {
                        row.filtered = Some((0..cards.len()).filter(|&i| !matches!(&cards[i].target, Target::Song(t) if t.explicit)).collect());
                    }
                    row.count = row.filtered.as_ref().map_or(cards.len(), |v| v.len());
                    if row.count == 0 {
                        continue;
                    }
                    row.wide = source == HomeFeed::YouTube && key.videos && key.wide
                        && (0..row.count).any(|i| matches!(&cards[row.at(i)].target, Target::Song(t) if t.has_video()));
                    row.tiles = std::mem::take(&mut tiles) && !row.wide && row.count >= 6 && (0..row.count).all(|i| !cards[row.at(i)].round);
                }
                ShelfKind::Songs { tracks, episodes, .. } => {
                    if key.hide_explicit {
                        row.filtered = Some((0..tracks.len()).filter(|&i| !tracks[i].explicit).collect());
                    }
                    row.count = row.filtered.as_ref().map_or(tracks.len(), |v| v.len());
                    if row.count == 0 {
                        continue;
                    }
                    row.quick = source == HomeFeed::YouTube && picks == Some(index) && !*episodes;
                }
            }
            self.rows.push(row);
        }
        self.hidden = hidden.to_vec();
        self.spotify = spotify.map(Arc::downgrade);
        self.key = Some(key);
    }
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let mut y = pen.top - at;
    header(app, pen, y + 31.0);
    switch(app, pen, y + 60.0);
    y += 104.0;
    let mixed = app.home_feed == HomeFeed::Mixed;
    let spotify = app.home_feed == HomeFeed::Spotify;
    y = if spotify { y + 26.0 } else { filters(app, pen, y) };
    let feed = (app.home_feed != HomeFeed::YouTube).then(|| app.transfer.feed(&app.backend, false));
    if let Some(end) = feed.as_ref().and_then(|f| spotify_missing(app, pen, y, f, mixed)) {
        if !mixed {
            return end;
        }
        y = end;
    }
    let theirs = match &feed {
        Some(Feed::Ready(shelves)) => shelves.as_slice(),
        Some(Feed::Loading) if spotify => return pen.waiting(y, 7),
        _ => &[],
    };
    if !spotify && app.home.as_ref().is_none_or(|h| h.shelves.is_empty()) {
        if theirs.is_empty() && (app.home_loading || app.loading || app.load_failed || app.home.is_none()) {
            return nav::placeholder(app, pen, y);
        }
        if app.load_failed {
            let (end, retry) = pen.heading(y, Id::unique("m-yt-retry"), tr!("nav-load-failed"), None, Some(tr!("ui-try-again")));
            if retry {
                app.refresh();
            }
            y = end + 12.0;
        }
    }

    let h = app.home.as_ref().filter(|_| !spotify);
    let mood = h.and_then(|h| h.chips.iter().find(|c| c.selected)).map(|c| c.title.as_str());
    let loading = h.is_some_and(|h| h.loading_more.is_some());
    let more = h.is_some_and(|h| h.continuation.is_some()) || loading;
    let ours = h.map_or(&[][..], |h| h.shelves.as_slice());
    let spotify = if let Some(Feed::Ready(v)) = &feed { Some(v) } else { None };
    let key = Key {
        feed: app.home_feed, count: ours.len(), more, expanded: h.is_some_and(|h| h.picks_expanded),
        hide_explicit: app.hide_explicit, videos: app.home_videos, wide: app.home_video_widescreen,
    };
    app.mobile.home_layout.prepare(key, ours, spotify, &app.hidden_home, mood, app.locale.hl);
    let start = y;
    let mut edit = Edit { menu: app.mobile.home_menu, ..Default::default() };
    let mut menu_here = false;
    for (i, row) in app.mobile.home_layout.rows.iter().enumerate() {
        let id = row.id;
        let s = if row.source == HomeFeed::YouTube { &ours[row.index] } else { &theirs[row.index] };
        let over = if mixed { Some(row.source.label()) } else if s.own { None } else { s.strapline.as_deref() };
        let quick = row.quick && !app.home_loading;
        let busy = quick && h.is_some_and(|h| h.picks_loading);
        let open = edit.menu == Some(id);
        let high = row.height(pen, s, over.is_some(), open, quick, busy);
        // Allow for the entry animation and touch targets around a heading.
        if y + high + 14.0 < pen.screen.top() || y - 14.0 > pen.screen.bottom() {
            y += high + 30.0;
            menu_here |= open;
            continue;
        }
        let title = pages::home_label(&s.title);
        let down = pen.rise(i);
        match &s.kind {
            ShelfKind::Cards(cards) => {
                let card = |i| &cards[row.at(i)];
                y = edit.heading(pen, y + down, id, title, over, false).0 - down;
                if row.wide {
                    y = pen.video_cards(y + down, id, row.count, card) - down;
                } else if row.tiles {
                    y = pen.tiles(y + down, id, row.count, card) - down;
                } else {
                    y = pen.card_row(y + down, id, row.count, card) - down;
                }
            }
            ShelfKind::Songs { tracks, rows, episodes } => {
                let song = |i| &tracks[row.at(i)];
                let (next, all) = edit.heading(pen, y + down, id, title, over, !*episodes);
                if all {
                    pen.acts.push(Action::PlayAll((0..row.count).map(|i| song(i).clone()).collect()));
                }
                let rows = (*rows).clamp(1, 4);
                y = pen.song_columns(next + 2.0, id, row.count, rows, song) - down;
                if quick {
                    let n = row.count.div_ceil(rows);
                    // Ask once on the last swipe. A failed request waits for another
                    // swipe or tap instead of trying again on every frame.
                    let last = row.last(pen, n);
                    let was = pen.ui.ctx().data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(id.with("last")), last));
                    if last && !was && !busy {
                        edit.more = true;
                    } else if busy {
                        pen.write(pos2(pen.left + M, y + 16.0), Align::Min, Role::Body, tr!("ui-loading"), pen.look.ink3, pen.wide() - 2.0 * M);
                        y += 32.0;
                    } else if last || n == 1 || edit.menu == Some(id) {
                        if option(pen, y, id.with("more-picks"), tr!("nav-more-songs"), "") {
                            edit.more = true;
                        }
                        y += 48.0;
                    }
                }
            }
        }
        if edit.hide {
            edit.title = Some(s.title.clone());
            edit.hide = false;
        }
        menu_here |= edit.menu == Some(id);
        y += 30.0;
    }
    pen.settle();
    app.mobile.home_menu = edit.menu.filter(|_| menu_here);
    if y == start {
        if more || matches!(feed, Some(Feed::Loading)) {
            return pen.waiting(y, 3);
        }
        let show = (!app.hidden_home.is_empty()).then(|| tr!("settings-hidden-home"));
        if pen.nothing(y, Id::unique("m-home-empty"), tr!("nav-empty"), "", show) {
            manage(app);
        }
        return y + 220.0;
    }
    if let Some(title) = edit.title {
        app.hidden_home.push(title);
        app.toast(tr!("phone-lib-home-hidden"));
        app.mobile.home_menu = None;
    } else if edit.manage {
        manage(app);
    } else if edit.more {
        app.more_quick_picks();
    }
    if loading {
        y = pen.waiting(y, 3);
    }
    y
}

/// Keep the rest of Spotify for the end, so each new YouTube page doesn't move it down.
fn sections<'a>(ours: &'a [Shelf], theirs: &'a [Shelf], hidden: &[String], more: bool) -> Vec<(HomeFeed, usize, &'a Shelf)> {
    let visible = |s: &Shelf| !hidden.iter().any(|t| pages::same_home_section(t, &s.title));
    let mut theirs = theirs.iter().enumerate().filter(|(_, s)| visible(s)).map(|(i, s)| (HomeFeed::Spotify, i, s));
    let mut all = Vec::new();
    for (i, s) in ours.iter().enumerate().filter(|(_, s)| visible(s)) {
        all.push((HomeFeed::YouTube, i, s));
        all.extend(theirs.next());
    }
    if !more {
        all.extend(theirs);
    }
    all
}

fn header(app: &mut App, pen: &mut Pen, y: f32) {
    if pen.look.light {
        pen.write(pos2(pen.left + M, y), Align::Min, Role::Heading, "UMBRA", pen.look.ink, 112.0);
    } else {
        reveal::wordmark(pen.ui.painter(), pos2(pen.left + M + 56.0, y), 112.0);
    }
    let ink = pen.look.ink2;
    let label = pen.text(Role::Body, tr!("nav-explore"), ink, (pen.wide() - 250.0).max(44.0));
    let at = pos2(pen.right - 68.0 - label.size().x, y);
    let hit = Rect::from_min_max(pos2(at.x - 34.0, y - 24.0), pos2(pen.right - 56.0, y + 24.0));
    let tap = pen.tap(Id::unique("m-explore"), hit);
    pen.lit(hit, tap.press);
    widgets::icon_at(pen.ui, at - vec2(16.0, 0.0), icon::COMPASS, 19.0, ink);
    pen.ui.painter().galley(at - vec2(0.0, label.size().y / 2.0), label, ink);
    if tap.tapped {
        pen.acts.push(Action::Go(Page::Explore));
    }
    if app.jam.active() && pen.icon(Id::unique("m-room"), pos2(hit.left() - 24.0, y), Icon::Glyph(icon::USERS), 22.0, ink) {
        app.go(Page::Jam);
    }
    if pen.icon(Id::unique("m-gear"), pos2(pen.right - 32.0, y), Icon::Glyph(icon::SETTINGS), 22.0, ink) {
        app.mobile.home_menu = None;
        app.go(Page::Settings);
    }
}

fn filters(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let Some(h) = app.home.as_ref().filter(|h| !h.chips.is_empty()) else { return y + 26.0 };
    let chips: Vec<_> = h.chips.iter().filter(|c| c.params.is_some() || c.selected).collect();
    if chips.is_empty() {
        return y + 26.0;
    }
    let id = Id::unique("m-home-filter");
    let mut labels = vec![tr!("phone-lib-search-all")];
    labels.extend(chips.iter().map(|c| pages::browse_label(&c.title)));
    // A selected chip's command clears the filter. "All" does that even when the
    // service omits the selected chip on its next page.
    let on = chips.iter().position(|c| c.selected).map_or(if app.home_mood { usize::MAX } else { 0 }, |i| i + 1);
    if let Some(i) = library::chips(pen, y + 10.0, id, &labels, on) {
        let params = i.checked_sub(1).and_then(|k| chips[k].params.clone());
        pen.acts.push(Action::HomeChip(params));
        app.mobile.home_menu = None;
        app.load_failed = false;
        if let Some(h) = &mut app.home {
            h.continuation = None;
            h.loading_more = None;
        }
        pen.came = None;
        pen.top_wanted = true;
    }
    y + 76.0
}

pub fn near_end(app: &mut App, left: f32, now: f64) {
    if app.home_feed != HomeFeed::Spotify && !app.home_loading {
        app.home_near_end(left, now);
    }
}

#[derive(Default)]
struct Edit {
    menu: Option<Id>,
    hide: bool,
    title: Option<String>,
    manage: bool,
    more: bool,
}

impl Edit {
    fn heading(&mut self, pen: &mut Pen, y: f32, id: Id, title: &str, over: Option<&str>, play: bool) -> (f32, bool) {
        let mid = y + if over.is_some() { 31.0 } else { 13.0 };
        pen.right -= 52.0;
        let (mut end, all) = pen.heading(y, id, title, over, play.then(|| tr!("ui-play-all")));
        pen.right += 52.0;
        let open = self.menu == Some(id);
        let sign = if open { icon::X } else { icon::ELLIPSIS_VERTICAL };
        if pen.sees(Rect::from_center_size(pos2(pen.right - 32.0, mid), vec2(48.0, 48.0)))
            && pen.icon(id.with("edit"), pos2(pen.right - 32.0, mid), Icon::Glyph(sign), 20.0, pen.look.ink2)
        {
            self.menu = (!open).then_some(id);
        }
        if self.menu == Some(id) {
            self.hide = option(pen, end, id.with("hide"), tr!("home-hide-section"), "");
            self.manage = option(pen, end + 48.0, id.with("restore"), tr!("settings-hidden-home"), "");
            end += 104.0;
        }
        (end, all)
    }
}

fn option(pen: &mut Pen, y: f32, id: Id, label: &str, value: &str) -> bool {
    let area = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 48.0));
    if !pen.sees(area) {
        return false;
    }
    let tap = pen.tap(id, area);
    pen.raised(area.shrink2(vec2(0.0, 2.0)), 16.0, tap.press);
    let at = area.center().y;
    let end = pen.write(pos2(area.right() - 16.0, at), Align::Max, Role::Body, value, pen.look.ink2, area.width() * 0.35);
    pen.write(pos2(area.left() + 16.0, at), Align::Min, Role::Row, label, pen.look.ink, end.left() - area.left() - 30.0);
    tap.tapped
}

fn manage(app: &mut App) {
    app.mobile.home_menu = None;
    app.go(Page::Settings);
    app.mobile.sub = settings::Sub::HiddenHome;
}

pub fn hidden(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-hidden-home");
    let mut y = settings::head(app, pen, id, at, tr!("settings-hidden-home"));
    if app.hidden_home.is_empty() {
        return y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("settings-hidden-home-none"), pen.look.ink2, pen.wide() - 2.0 * M, 6);
    }
    let mut show = None;
    for (i, title) in app.hidden_home.iter().enumerate() {
        if option(pen, y, id.with(i), pages::home_label(title), tr!("settings-hidden-home-show")) {
            show = Some(i);
        }
        y += 54.0;
    }
    if let Some(i) = show {
        let title = app.hidden_home.remove(i);
        app.hidden_home.retain(|t| !pages::same_home_section(t, &title));
    }
    y
}

/// The switch: YouTube Music's feed, Spotify's, or both.
pub(super) fn switch(app: &mut App, pen: &mut Pen, y: f32) {
    let id = Id::unique("m-feed");
    let rect = Rect::from_min_max(pos2(pen.left + M, y), pos2(pen.right - M, y + 44.0));
    pen.raised(rect, 22.0, 0.0);
    // YouTube Music's name is longer than the others.
    let widths = [0.42, 0.29, 0.29].map(|k| (rect.width() - 8.0) * k);
    let left = |i: usize| rect.left() + 4.0 + widths[..i].iter().sum::<f32>();
    let on = HomeFeed::ALL.iter().position(|f| *f == app.home_feed).unwrap_or(0);
    let ctx = pen.ui.ctx().clone();
    let at = pen.touch.glide(&ctx, id.with("x"), left(on) - rect.left(), Feel::LINE).max(4.0);
    let w = pen.touch.glide(&ctx, id.with("w"), widths[on], Feel::LINE);
    let lit = Rect::from_min_size(pos2(rect.left() + at, rect.top() + 4.0), vec2(w, 36.0));
    pen.ui.painter().add(Shape::convex_polygon(widgets::squircle(lit, 18.0), pen.look.ink, Stroke::NONE));
    for (i, feed) in HomeFeed::ALL.into_iter().enumerate() {
        let part = Rect::from_min_size(pos2(left(i), rect.top()), vec2(widths[i], rect.height()));
        // The words turn dark as the white slides under them.
        let k = 1.0 - ((lit.center().x - part.center().x).abs() / part.width()).clamp(0.0, 1.0);
        let color = theme::lerp_color(pen.look.ink2, pen.look.canvas, k);
        pen.write(part.center(), Align::Center, Role::Body, feed.label(), color, part.width() - 8.0);
        if pen.tap(id.with(i), part.expand2(vec2(0.0, 2.0))).tapped && feed != app.home_feed {
            app.home_feed = feed;
            app.mobile.home_menu = None;
            // The other feed's shelves come in like a new page's.
            if !app.settings_open {
                pen.came = None;
                pen.top_wanted = true;
            }
        }
    }
}

/// Why there's nothing from Spotify, and the way to change that. In the mix it's a card over
/// the other feed; alone it's the page. Returns where it ends.
fn spotify_missing(app: &mut App, pen: &mut Pen, y: f32, feed: &Feed, mixed: bool) -> Option<f32> {
    let (why, sign_in) = match feed {
        Feed::SignedOut => (tr!("nav-spotify-feed-sign-in"), true),
        Feed::Failed(e) => (e.as_str(), false),
        Feed::Loading | Feed::Ready(_) => return None,
    };
    let button = if sign_in { tr!("nav-sign-in") } else { tr!("ui-try-again") };
    let id = Id::unique("m-spotify");
    let (end, tapped) = if mixed {
        let (end, tapped) = pen.card(y, id, "Spotify", why, button);
        (end + 28.0, tapped)
    } else {
        (y, pen.nothing(y, id, why, "", Some(button)))
    };
    if tapped {
        if sign_in || !app.transfer.retry(&app.backend) {
            app.start_spotify_sign_in(pen.ui.ctx());
        } else {
            app.transfer.feed(&app.backend, true);
        }
    }
    Some(end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;
    use crate::model::{Card, Chip, Track};
    use crate::ui::{HomeState, testing::Tested};

    fn shelf(title: &str) -> Shelf {
        let tracks = vec![Track { id: "seed".into(), title: "Song".into(), ..Default::default() }];
        Shelf {
            title: title.into(), strapline: None, strap_thumb: None, own: false, speed_dial: false,
            kind: ShelfKind::Songs { tracks, rows: 4, episodes: false },
        }
    }

    #[test]
    fn mixed_filters_hidden_shelves_before_interleaving_and_keeps_spotify_tail() {
        let ours = [shelf("Speed dial"), shelf("Quick picks"), shelf("Your mixes")];
        let theirs = [shelf("First"), shelf("Second"), shelf("Third"), shelf("Fourth")];
        let hidden = ["Listen again".to_owned(), "Second".to_owned()];
        let titles = |more| sections(&ours, &theirs, &hidden, more).into_iter().map(|(_, _, s)| s.title.as_str()).collect::<Vec<_>>();
        assert_eq!(titles(true), ["Quick picks", "First", "Your mixes", "Third"]);
        assert_eq!(titles(false), ["Quick picks", "First", "Your mixes", "Third", "Fourth"]);
    }

    fn home(chips: Vec<Chip>) -> Tested {
        let mut app = App::for_tests();
        app.home = Some(HomeState {
            chips, shelves: vec![shelf("Quick picks")], continuation: None, loading_more: None, picks_loading: false, picks_expanded: false,
        });
        app.home_loading = false;
        app.home_stale = false;
        app.loading = false;
        app
    }

    fn tap(app: &mut Tested, size: [f32; 2], now: f64, x: f32, y: f32) {
        app.frame(size, now);
        app.frame(size, now + 0.6);
        let pos = pos2(x, crate::platform::get().insets().top + y);
        for (dt, pressed) in [(0.65, true), (0.7, false)] {
            let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now + dt, vec![egui::Event::PointerMoved(pos), button]);
        }
        app.frame(size, now + 0.75);
    }

    #[test]
    fn long_home_reuses_the_layout_while_scrolling_and_tracks_visibility_changes() {
        let mut app = home(Vec::new());
        app.home.as_mut().unwrap().shelves = (0..100).map(|i| {
            let mut s = shelf(&format!("Set {i}"));
            if let ShelfKind::Songs { tracks, .. } = &mut s.kind {
                *tracks = (0..20).map(|j| Track {
                    id: format!("{i}-{j}"), title: format!("Tune {i}/{j}"), explicit: j % 2 == 0, ..Default::default()
                }).collect();
            }
            s
        }).collect();
        let size = [360.0, 640.0];
        app.frame(size, 0.0);
        let id = nav::page_id(&app);
        for i in 1..=12 {
            app.mobile.touch.nudge(id, 180.0, size[1]);
            app.frame(size, 0.8 + f64::from(i) / 30.0);
        }
        let layout = &app.mobile.home_layout;
        assert_eq!(layout.builds, 1);
        assert_eq!(layout.rows.len(), 100);
        assert!(layout.rows.iter().all(|r| r.filtered.is_none() && r.count == 20));
        app.home.as_mut().unwrap().shelves.push(shelf("New"));
        app.frame(size, 1.4);
        assert_eq!(app.mobile.home_layout.rows.len(), 101);
        app.hidden_home.push("Set 0".into());
        app.frame(size, 1.5);
        assert_eq!(app.mobile.home_layout.rows[0].index, 1);
        app.hide_explicit = true;
        app.set_hide_explicit();
        app.frame(size, 1.6);
        let layout = &app.mobile.home_layout;
        assert_eq!(layout.builds, 4);
        assert_eq!(layout.rows[0].count, 10);
        assert_eq!(layout.rows[0].at(0), 1);
    }

    #[test]
    fn wide_thumbnails_only_expand_the_video_in_a_mixed_shelf() {
        let mut app = home(Vec::new());
        app.home_videos = true;
        let card = |title: &str, target| Card {
            title: title.into(), subtitle: String::new(), target, thumbs: vec![], links: vec![], round: false, album: None,
        };
        let video = Track { video: true, id: "v".into(), ..Default::default() };
        app.home.as_mut().unwrap().shelves[0].kind = ShelfKind::Cards(vec![card("Video", Target::Song(video)), card("Square", Target::Album("a".into()))]);
        let size = [480.0, 1067.0];
        let x = |frame: &egui::FullOutput| frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Square" => Some(t.pos.x),
            _ => None,
        }).unwrap();
        app.frame(size, 0.0);
        let normal = x(&app.frame(size, 1.0));
        app.home_video_widescreen = true;
        let wide = x(&app.frame(size, 1.1));
        assert!((wide - normal - 148.0 * 7.0 / 9.0).abs() < 1.0);
    }

    #[test]
    fn more_picks_and_a_mood_request_the_chosen_seed_and_params() {
        let mut app = home(vec![Chip { title: "Focus".into(), params: Some("study".into()), selected: false }]);
        let size = [480.0, 1067.0];
        tap(&mut app, size, 0.1, 100.0, 310.0);
        assert!(app.asked().iter().any(|r| matches!(r, Req::MoreQuickPicks(seed) if seed == "seed")));
        tap(&mut app, size, 1.1, 106.0, 138.0);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Home(Some(params), _) if params == "study")));
        tap(&mut app, size, 2.1, 42.0, 138.0);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Home(None, _))));
    }

    #[test]
    fn menu_cancels_hides_and_restores_on_a_short_screen() {
        let mut app = home(vec![]);
        let ctx = app.ctx.clone();
        let size = [360.0, 640.0];
        tap(&mut app, size, 0.1, 328.0, 143.0);
        assert!(app.mobile.home_menu.is_some());
        assert!(nav::back(&mut app, &ctx));
        assert!(app.mobile.home_menu.is_none() && app.hidden_home.is_empty());
        tap(&mut app, size, 1.1, 328.0, 143.0);
        tap(&mut app, size, 2.1, 100.0, 194.0);
        assert_eq!(app.hidden_home, ["Quick picks"]);
        manage(&mut app);
        tap(&mut app, size, 3.1, 280.0, 98.0);
        assert!(app.hidden_home.is_empty());
        while app.settings_open {
            assert!(nav::back(&mut app, &ctx));
        }
        tap(&mut app, size, 4.1, 254.0, 31.0);
        assert_eq!(app.page, Page::Explore);
    }
}
