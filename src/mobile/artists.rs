//! An artist's catalog. The release rows open in place and keep the listener's spot.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, Page, actions, pages, widgets};
use super::look::Role;
use super::parts::{ICON_SHARE, Icon, M, Pen, ROW};
use crate::backend::{ArtistPage, ArtistReleaseLoad, ArtistReleaseShelf};
use crate::model::{Card, Target, Track};
use crate::theme::icon;

/// A channel without a Top songs list can have playable videos instead.
pub fn songs<'a>(pen: &Pen, a: &'a ArtistPage) -> (Vec<&'a Track>, bool) {
    let mut songs: Vec<_> = a.top.iter().filter(|t| pen.shows(t)).collect();
    let videos = songs.is_empty();
    if videos {
        songs.extend(a.videos.iter().filter_map(|c| match &c.target {
            Target::Song(t) if pen.shows(t) => Some(t),
            _ => None,
        }));
    }
    (songs, videos)
}

pub fn body(app: &App, pen: &mut Pen, mut y: f32, key: Id, a: &ArtistPage, songs: &[&Track], videos: bool) -> (f32, Option<usize>) {
    let target = Target::Artist(a.id.clone());
    let mut right = pen.right - M + 6.0;
    let mid = y + 24.0;
    if actions::shareable(&target) {
        if pen.icon(key.with("share"), pos2(right - 24.0, mid), ICON_SHARE, 20.0, pen.look.ink2) {
            pen.acts.push(Action::Share(target));
        }
        right -= 48.0;
    }
    if let Some(first) = songs.first() {
        if pen.icon(key.with("radio"), pos2(right - 24.0, mid), Icon::Glyph(icon::RADIO), 23.0, pen.look.ink2) {
            pen.acts.push(pages::radio(first, &a.mix));
        }
        right -= 48.0;
    }
    if a.channel_id.is_some() {
        let label = if !app.logged_in { tr!("nav-sign-in") } else if a.subscribed { tr!("ui-subscribed") } else { tr!("ui-subscribe") };
        let wide = (right - pen.left - M - 8.0).min(pen.pill_width(label));
        let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(wide, 48.0));
        let busy = app.subscriptions.busy();
        let tap = if busy { Default::default() } else { pen.tap(key.with("sub"), rect) };
        pen.raised(rect.shrink(1.5 * tap.press), 22.0, tap.press);
        let label = if busy { tr!("ui-loading") } else { label };
        pen.write(rect.center(), Align::Center, Role::Row, label, if busy { pen.look.ink3 } else { pen.look.ink }, wide - 20.0);
        if tap.tapped {
            pen.acts.push(if app.logged_in { Action::Subscribe(!a.subscribed) } else { Action::Go(Page::Settings) });
        }
    }
    if a.channel_id.is_some() || right < pen.right - M {
        y += 68.0;
    }
    let start = y;
    if videos {
        y = shelf(pen, y, key.with("videos"), tr!("nav-videos"), &a.videos);
    } else {
        let uploaded = crate::ytm::uploaded(&a.id);
        let title = if uploaded { tr!("nav-songs") } else { tr!("nav-top-songs") };
        let (end, open) = pen.heading(y, key, title, None, a.top_playlist.as_ref().map(|_| tr!("nav-show-all")));
        if open && let Some(id) = &a.top_playlist {
            pen.acts.push(Action::Open(Target::Playlist(id.clone())));
        }
        y = end - 6.0;
        let n = if uploaded || a.top_playlist.is_none() { songs.len() } else { songs.len().min(5) };
        let first = ((pen.screen.top() - y) / ROW).floor().max(0.0) as usize;
        for (i, t) in songs.iter().take(n).enumerate().skip(first) {
            let top = y + i as f32 * ROW;
            if top > pen.screen.bottom() {
                break;
            }
            let down = pen.rise(i - first + 1);
            let rect = Rect::from_min_size(pos2(pen.left, top + down), vec2(pen.wide(), ROW));
            if pen.song(rect, key.with((i, &t.id)), t, None) {
                pen.acts.push(Action::Play(songs.iter().copied().cloned().collect(), i));
            }
        }
        pen.settle();
        y += n as f32 * ROW + 24.0;
    }
    let mut request = None;
    for (i, s) in a.releases.iter().enumerate() {
        let (end, more) = releases(app, pen, y, key.with(("releases", i)), s);
        if more {
            request = Some(i);
        }
        y = end;
    }
    if app.logged_in {
        y = library(pen, y, key.with("library"), a);
    }
    y = shelf(pen, y, key.with("featured"), tr!("nav-featured-on"), &a.playlists);
    y = shelf(pen, y, key.with("similar"), tr!("nav-similar-artists"), &a.similar);
    if let Some(d) = a.description.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let (body, _) = widgets::split_credit(d);
        let (top, more) = pen.heading(y, key.with("about"), tr!("settings-about"), None, Some(tr!("player-more")));
        let h = pen.lines(pos2(pen.left + M, top), Align::Min, Role::Body, body, pen.look.ink2, pen.wide() - M * 2.0, 5);
        let area = Rect::from_min_size(pos2(pen.left + M, top), vec2(pen.wide() - 2.0 * M, h));
        if more || pen.tap(key.with("bio"), area).tapped {
            pen.acts.push(Action::Description(a.name.clone(), d.into()));
        }
        y = top + h;
    }
    if y == start {
        pen.write(pos2(pen.left + M, y + 24.0), Align::Min, Role::Body, tr!("nav-empty"), pen.look.ink3, pen.wide() - 2.0 * M);
        y += 56.0;
    }
    (y, request)
}

fn visible<'a>(pen: &Pen, cards: &'a [Card]) -> Vec<&'a Card> {
    cards.iter().filter(|c| !matches!(&c.target, Target::Song(t) if !pen.shows(t))).collect()
}

fn shelf(pen: &mut Pen, y: f32, key: Id, title: &str, cards: &[Card]) -> f32 {
    let cards = visible(pen, cards);
    if cards.is_empty() {
        return y;
    }
    let top = pen.heading(y, key, title, None, None).0;
    pen.cards(top, key, &cards) + 26.0
}

fn releases(app: &App, pen: &mut Pen, y: f32, key: Id, shelf: &ArtistReleaseShelf) -> (f32, bool) {
    let title = if shelf.title.is_empty() { tr!("nav-albums-singles") } else { &shelf.title };
    let expanded = key.with("expanded");
    let mut grid = pen.ui.data(|d| d.get_temp::<bool>(expanded)).unwrap_or(false);
    let label = match shelf.load {
        _ if grid => Some(tr!("player-less")),
        ArtistReleaseLoad::Ready(_) => Some(tr!("nav-more-releases")),
        ArtistReleaseLoad::Failed(_) => Some(tr!("ui-try-again")),
        ArtistReleaseLoad::Exhausted if shelf.cards.is_empty() => return (y, false),
        ArtistReleaseLoad::Exhausted if shelf.cards.len() > 3 => Some(tr!("nav-show-all")),
        _ => None,
    };
    let (top, toggle) = pen.heading(y, key, title, None, label);
    if toggle {
        grid = !grid;
        pen.ui.data_mut(|d| d.insert_temp(expanded, grid));
    }
    if !grid {
        let cards: Vec<_> = shelf.cards.iter().collect();
        return (pen.cards(top, key, &cards) + 26.0, false);
    }
    let mut y = super::catalog::grid(app, pen, top, key.with("grid"), &shelf.cards);
    let mut request = false;
    match shelf.load {
        ArtistReleaseLoad::Ready(_) | ArtistReleaseLoad::Failed(_) => {
            let label = if matches!(shelf.load, ArtistReleaseLoad::Failed(_)) { tr!("ui-try-again") } else { tr!("nav-more-releases") };
            request = toggle || pen.pill(key.with("next"), pen.left + M, y, label, false).0;
            y += 56.0;
        }
        ArtistReleaseLoad::Loading(_) => {
            pen.write(pos2(pen.left + M, y + 22.0), Align::Min, Role::Body, tr!("ui-loading"), pen.look.ink3, pen.wide() - 2.0 * M);
            y += 48.0;
        }
        ArtistReleaseLoad::Exhausted => {}
    }
    (y + 22.0, request)
}

fn library(pen: &mut Pen, y: f32, key: Id, a: &ArtistPage) -> f32 {
    let cards = visible(pen, &a.library);
    if cards.is_empty() {
        return y;
    }
    let label = a.library_list.as_ref().map(|_| tr!("nav-show-all"));
    let (top, open) = pen.heading(y, key, tr!("nav-from-library"), None, label);
    if open && let Some(id) = &a.library_list {
        pen.acts.push(Action::Open(Target::Playlist(id.clone())));
    }
    let end = pen.cards(top, key, &cards);
    if !cards.iter().any(|c| matches!(c.target, Target::Song(_))) {
        return end + 26.0;
    }
    let play = pen.word(key.with("play"), pos2(pen.left + pen.wide() * 0.26, end + 28.0), icon::PLAY, tr!("ui-play"));
    let shuffle = pen.word(key.with("shuffle"), pos2(pen.left + pen.wide() * 0.74, end + 28.0), icon::SHUFFLE, tr!("ui-shuffle"));
    if play || shuffle {
        if let Some(id) = &a.library_list {
            pen.acts.push(Action::PlayCollection(Target::Playlist(id.clone()), shuffle));
        } else {
            let songs = cards.iter().filter_map(|c| match &c.target { Target::Song(t) => Some(t.clone()), _ => None }).collect();
            pen.acts.push(if shuffle { Action::Shuffle(songs) } else { Action::Play(songs, 0) });
        }
    }
    end + 78.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{ArtistReleaseSource, Req};
    use crate::ui::testing::Tested;

    fn artist() -> Tested {
        let mut app = App::for_tests();
        let id = String::from("UCartist");
        app.logged_in = true;
        app.go(Page::Artist(id.clone()));
        app.artist = Some(ArtistPage {
            id, name: "Very long artist name ".repeat(10), banner: vec![], subscribers: Some(11), monthly_audience: Some(21),
            subscribed: false, channel_id: Some("UCchannel".into()), mix: None, asked: std::time::Instant::now(),
            description: Some("Biography".into()), top: vec![], top_playlist: None, videos: vec![], playlists: vec![],
            library: vec![], library_list: None, similar: vec![], releases: vec![ArtistReleaseShelf {
                title: "Albums".into(), cards: vec![],
                load: ArtistReleaseLoad::Ready(ArtistReleaseSource { browse_id: "UCartist".into(), params: "albums".into(), continuation: None, single: false }),
            }],
        });
        app
    }

    fn tap(app: &mut Tested, size: [f32; 2], label: &str) {
        app.frame(size, 0.1);
        let frame = app.frame(size, 0.9);
        let pos = frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {label}"));
        for (now, pressed) in [(0.95, true), (1.0, false)] {
            let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![egui::Event::PointerMoved(pos), button]);
        }
        app.frame(size, 1.1);
    }

    #[test]
    fn subscribe_uses_the_channel_not_the_browse_page() {
        let mut app = artist();
        tap(&mut app, [360.0, 640.0], tr!("ui-subscribe"));
        assert!(app.asked().iter().any(|r| matches!(r, Req::Subscribe { channel_id, on: true } if channel_id == "UCchannel")));
        assert!(app.subscriptions.busy());
    }

    #[test]
    fn expanding_releases_requests_the_shelf_once_and_keeps_back() {
        let mut app = artist();
        tap(&mut app, [480.0, 1067.0], tr!("nav-more-releases"));
        assert!(app.asked().iter().any(|r| matches!(r, Req::ArtistReleases { id, shelf: 0, source, .. } if id == "UCartist" && source.params == "albums")));
        assert!(!app.more_releases(0));
        let ctx = app.ctx.clone();
        assert!(super::super::nav::back(&mut app, &ctx));
        assert_eq!(app.page, Page::Home);
    }
}
