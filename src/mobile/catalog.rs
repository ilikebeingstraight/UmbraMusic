//! YouTube Music's saved and liked songs, listening history, albums and artists.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, LIBRARY_SONGS, LIKED_MUSIC, LibTab, Page};
use super::look::Role;
use super::nav;
use super::parts::{Icon, M, Pen, ROW};
use crate::model::Card;
use crate::theme::icon;

pub fn draw(app: &mut App, pen: &mut Pen, y: f32, tab: LibTab) -> f32 {
    let key = Id::unique(("m-catalog", tab));
    match tab {
        LibTab::Albums | LibTab::Artists => {
            let Some(lib) = &app.library else { return nav::placeholder(app, pen, y) };
            let (cards, failed) = if tab == LibTab::Albums { (&lib.albums, lib.albums_failed) } else { (&lib.artists, lib.artists_failed) };
            if failed && cards.is_empty() {
                let (end, retry) = pen.card(y + 8.0, key, tr!("nav-load-failed"), "", tr!("ui-try-again"));
                if retry {
                    app.refresh();
                }
                return end;
            }
            if cards.is_empty() {
                return empty(pen, y, key, tab);
            }
            let y = if failed { retry(app, pen, key, y) } else { y };
            grid(app, pen, y + 10.0, key, cards)
        }
        LibTab::History => {
            songs(app, pen, y, key, tab, false)
        }
        LibTab::Songs | LibTab::Saved => {
            let id = if tab == LibTab::Songs { LIKED_MUSIC } else { LIBRARY_SONGS };
            let Some(o) = app.lists.get(id) else { return nav::placeholder(app, pen, y) };
            app.find.hold(&app.page, !o.complete);
            let more = !o.complete && app.lists.loading(id);
            let y = if !o.complete && !more { retry(app, pen, key, y) } else { y };
            if !o.complete && o.c.tracks.is_empty() && !more {
                return y;
            }
            songs(app, pen, y, key, tab, more)
        }
        _ => y,
    }
}

/// A failed refresh can still leave hundreds of playable songs or covers.
fn retry(app: &App, pen: &mut Pen, key: Id, y: f32) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 48.0));
    if pen.sees(rect) {
        let t = pen.tap(key.with("retry"), rect);
        pen.lit(rect, t.press);
        let mid = rect.center().y;
        let r = pen.write(pos2(pen.right - M, mid), Align::Max, Role::Row, tr!("ui-try-again"), pen.look.ink, rect.width() * 0.4);
        pen.write(pos2(pen.left + M, mid), Align::Min, Role::Body, tr!("phone-lib-refresh-failed"), pen.look.ink3, r.left() - pen.left - M - 12.0);
        if t.tapped {
            pen.acts.push(Action::Go(app.page.clone()));
        }
    }
    rect.bottom()
}

fn empty(pen: &mut Pen, y: f32, key: Id, tab: LibTab) -> f32 {
    let why = match tab {
        LibTab::Saved => tr!("phone-lib-empty-saved"),
        LibTab::Songs => tr!("phone-lib-empty-liked"),
        LibTab::History => tr!("phone-lib-empty-history"),
        LibTab::Artists => tr!("phone-lib-empty-artists"),
        LibTab::Albums => tr!("phone-lib-empty-albums"),
        _ => "",
    };
    let (end, tapped) = pen.nothing_end(y, key, tr!("nav-empty"), why, Some(tr!("settings-search")));
    if tapped {
        pen.acts.push(Action::Go(Page::Search(String::new())));
    }
    end
}

pub(super) fn songs(app: &mut App, pen: &mut Pen, y: f32, key: Id, tab: LibTab, more: bool) -> f32 {
    let tracks = match tab {
        LibTab::History => app.history.as_deref(),
        LibTab::Uploads => app.uploads.as_deref(),
        _ => app.page_list().and_then(|id| app.lists.get(id)).map(|o| o.c.tracks.as_slice()),
    };
    let Some(tracks) = tracks else { return nav::placeholder(app, pen, y) };
    let order = app.find.mobile_rows(&app.page, tracks, app.lists.revision);
    let n = order.as_ref().map_or(tracks.len(), |rows| rows.len());
    if n == 0 {
        if more {
            return pen.waiting(y, 5);
        }
        if !tracks.is_empty() {
            let why = if app.find.searching(&app.page) { tr!("nav-no-results") } else { tr!("status-no-clean-tracks") };
            return pen.nothing_end(y, key, why, "", None).0;
        }
        return empty(pen, y, key, tab);
    }
    let row = |k: usize| order.as_ref().map_or(k, |rows| rows[k]);
    // Keep an unsorted list attached to the load. The queue grows as the next pages come in.
    let play = |k: usize| match &order {
        Some(rows) if app.find.searching(&app.page) || app.find.reordered(&app.page) => Action::PlayFound(rows.iter().map(|&i| tracks[i].clone()).collect(), k),
        _ => Action::Play(tracks.to_vec(), row(k)),
    };
    let mid = y + 31.0;
    if pen.sees(Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 68.0))) {
        let count = tr!("status-songs", count = n);
        let w = pen.wide() - 166.0;
        let x = pen.left + M;
        if !app.find.reordered(&app.page) {
            let what = match tab {
                LibTab::History => tr!("ui-recently-played"),
                LibTab::Songs => tr!("ui-recently-liked"),
                _ => tr!("ui-recently-added"),
            };
            pen.write(pos2(x, mid - 11.0), Align::Min, Role::Row, what, pen.look.ink, w);
            pen.write(pos2(x, mid + 12.0), Align::Min, Role::Body, &count, pen.look.ink3, w);
        } else {
            pen.write(pos2(x, mid), Align::Min, Role::Row, &count, pen.look.ink, w);
        }
        let filtered = app.find.searching(&app.page);
        let on = app.current().is_some() && app.queue_list == app.page_queue_list() && !filtered;
        let disc = pos2(pen.right - M - 26.0, mid);
        if pen.disc(key.with("play"), disc, 25.0, on && app.playing()) {
            // A filtered Play replaces the queue, even when its first song is already playing.
            pen.acts.push(if filtered {
                Action::PlayAll((0..n).map(|k| tracks[row(k)].clone()).collect())
            } else if on {
                Action::TogglePlay
            } else {
                play(0)
            });
        }
        if pen.icon(key.with("shuffle"), disc - vec2(60.0, 0.0), Icon::Glyph(icon::SHUFFLE), 22.0, pen.look.ink) {
            let shuffled = if filtered { (0..n).map(|k| tracks[row(k)].clone()).collect() } else { tracks.to_vec() };
            pen.acts.push(Action::Shuffle(shuffled));
        }
    }
    let y = y + 68.0;
    let first = first_row(pen, y, ROW);
    for k in first..n {
        let top = y + k as f32 * ROW;
        if top > pen.screen.bottom() {
            break;
        }
        let i = row(k);
        let t = &tracks[i];
        let down = pen.rise(k - first);
        let rect = Rect::from_min_size(pos2(pen.left, top + down), vec2(pen.wide(), ROW));
        if super::selection::song(&mut app.mobile.selection, pen, rect, key.with((i, &t.id)), t, i, None) {
            pen.acts.push(play(k));
        }
    }
    pen.settle();
    let end = y + n as f32 * ROW;
    if more { pen.waiting(end, 3) } else { end }
}

fn first_row(pen: &Pen, y: f32, step: f32) -> usize {
    ((pen.screen.top() - y) / step).floor().max(0.0) as usize
}

/// Two across on a small phone, three on a wide one. Only the visible covers ask for art.
pub(super) fn grid(app: &App, pen: &mut Pen, y: f32, key: Id, cards: &[Card]) -> f32 {
    const GAP: f32 = 14.0;
    let width = pen.wide() - 2.0 * M;
    let cols = ((width + GAP) / (136.0 + GAP)).floor().max(1.0) as usize;
    let side = (width + GAP) / cols as f32 - GAP;
    let step = side + 62.0 * pen.look.text.clamp(1.0, 1.3);
    let order = (app.find.searching(&app.page) || app.find.reordered(&app.page)).then(|| super::list_tools::cards(app, cards));
    let n = order.as_ref().map_or(cards.len(), |rows| rows.len());
    if n == 0 && !cards.is_empty() {
        return pen.nothing_end(y, key, tr!("nav-no-results"), "", None).0;
    }
    let first = first_row(pen, y, step) * cols;
    for k in first..n {
        let top = y + (k / cols) as f32 * step;
        if top > pen.screen.bottom() {
            break;
        }
        let i = order.as_ref().map_or(k, |o| o[k]);
        let c = &cards[i];
        let x = pen.left + M + (k % cols) as f32 * (side + GAP);
        let down = pen.rise(k - first);
        let pic = Rect::from_min_size(pos2(x, top + down), vec2(side, side));
        let tap = pen.press(key.with(i), Rect::from_min_size(pic.min, vec2(side, step - 8.0)), true);
        pen.picture(pic.shrink(2.5 * tap.press), c, 22.0);
        let (left, align) = if c.round { (pic.center().x, Align::Center) } else { (x, Align::Min) };
        let line = (step - side) / 3.0;
        pen.write(pos2(left, pic.bottom() + line), align, Role::Row, &c.title, pen.look.ink, side);
        pen.write(pos2(left, pic.bottom() + 2.0 * line), align, Role::Body, &c.subtitle, pen.look.ink3, side);
        pen.pressed_card(tap, c);
    }
    pen.settle();
    y + n.div_ceil(cols) as f32 * step
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{Collection, Library, Req};
    use crate::model::{Target, Track};
    use crate::ui::testing::Tested;
    use egui::{Event, FullOutput, PointerButton, Pos2};

    const SMALL: [f32; 2] = [360.0, 640.0];
    const TALL: [f32; 2] = [480.0, 1067.0];

    fn label(frame: &FullOutput, text: &str) -> Option<Pos2> {
        frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
    }

    fn tap(app: &mut Tested, size: [f32; 2], text: &str, start: f64) {
        app.frame(size, start);
        let pos = label(&app.frame(size, start + 0.8), text).unwrap_or_else(|| panic!("missing {text}"));
        tap_at(app, size, pos, start);
    }

    fn tap_at(app: &mut Tested, size: [f32; 2], pos: Pos2, start: f64) {
        for (now, pressed) in [(start + 0.85, true), (start + 0.90, false)] {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![Event::PointerMoved(pos), button]);
        }
        app.frame(size, start + 1.0);
    }

    fn track(s: &str) -> Track {
        Track { id: s.into(), title: s.into(), duration: Some(200), ..Default::default() }
    }

    #[test]
    fn saved_songs_queue_grows_as_the_remaining_pages_arrive() {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.go(Page::Library(LibTab::Saved));
        let load = app.asked().iter().find_map(|r| match r {
            Req::Playlist { id, load, stream: true } if id == LIBRARY_SONGS => Some(*load),
            _ => None,
        }).unwrap();
        let c = Collection {
            id: LIBRARY_SONGS.into(), title: String::new(), subtitle: String::new(), tracks: vec![track("First"), track("Second")],
            count: Some(3), thumbs: vec![], artists: vec![], set_ids: vec![None; 2], is_album: false, save_id: None, description: None,
            album_credit_videos: vec![], owned: false, sorts: vec![], suggestions_token: None, mix: None,
        };
        app.collection_in(load, c, true);
        tap(&mut app, SMALL, "Second", 0.0);
        assert_eq!(app.current().unwrap().id, "Second");
        app.collection_more(LIBRARY_SONGS.into(), load, vec![track("Third")], vec![None], false, false);
        assert_eq!(app.queue.entries[2].track.id, "Third");
    }

    #[test]
    fn account_history_uses_the_shown_order_and_skips_hidden_explicit_songs() {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.go(Page::Library(LibTab::History));
        assert!(app.asked().iter().any(|r| matches!(r, Req::History)));
        app.hide_explicit = true;
        app.set_hide_explicit();
        app.find.set_sort(&Page::Library(LibTab::History), crate::ui::find::Sort::Title);
        app.history = Some(vec![track("Zulu"), Track { explicit: true, ..track("Echo") }, track("Alpha")]);
        tap(&mut app, TALL, "Zulu", 0.0);
        assert_eq!(app.current().unwrap().id, "Zulu");
        assert_eq!(app.queue.entries.iter().map(|e| e.track.id.as_str()).collect::<Vec<_>>(), ["Alpha", "Zulu"]);
    }

    #[test]
    fn playing_filtered_history_replaces_a_queue_starting_with_the_same_song() {
        let mut app = App::for_tests();
        app.logged_in = true;
        let page = Page::Library(LibTab::History);
        app.go(page.clone());
        let songs = vec![track("Alpha"), track("Beta"), track("Alphaville")];
        app.history = Some(songs.clone());
        app.apply(Action::Play(songs, 0));
        app.pass(0.5);
        assert!(app.playing());
        assert_eq!(app.queue.entries.len(), 3);
        *app.find.query_mut(&page) = "alpha".into();
        app.frame(SMALL, 0.0);
        let out = app.frame(SMALL, 0.8);
        let count = label(&out, &tr!("status-songs", count = 2usize)).unwrap();
        tap_at(&mut app, SMALL, pos2(SMALL[0] - M - 26.0, count.y - 12.0), 0.0);
        app.pass(0.5);
        assert!(app.playing());
        assert_eq!(app.current().unwrap().id, "Alpha");
        assert_eq!(app.queue.entries.iter().map(|e| e.track.id.as_str()).collect::<Vec<_>>(), ["Alpha", "Alphaville"]);
    }

    #[test]
    fn empty_history_can_scroll_search_above_the_mini_player_in_a_short_window() {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.go(Page::Library(LibTab::History));
        app.history = Some(Vec::new());
        app.play_list(vec![track("Now playing")], 0);
        app.pass(0.5);
        // A 320 dp window with 48 dp occupied by the system navigation bar.
        let size = [360.0, 320.0 - 48.0 + crate::platform::get().insets().bottom];
        app.frame(size, 0.0);
        let id = nav::page_id(&app);
        for i in 1..=12 {
            app.mobile.touch.nudge(id, 1000.0, size[1]);
            app.frame(size, f64::from(i) / 10.0);
        }
        let pos = label(&app.frame(size, 1.8), tr!("settings-search")).unwrap();
        assert!(pos.y >= 24.0 && pos.y + 24.0 <= 272.0 - super::super::layout::DOCK, "{pos:?}");
        tap_at(&mut app, size, pos, 1.0);
        assert!(matches!(app.page, Page::Search(_)));
    }

    #[test]
    fn failed_grid_can_retry_and_cached_covers_still_open() {
        for size in [SMALL, TALL] {
            let mut app = App::for_tests();
            app.logged_in = true;
            app.go(Page::Library(LibTab::Albums));
            app.asked();
            app.library = Some(Library {
                playlists: vec![], podcasts: vec![], artists: vec![], albums: vec![],
                albums_failed: true, artists_failed: false, playlists_failed: false,
            });
            tap(&mut app, size, tr!("ui-try-again"), 0.0);
            assert!(app.asked().iter().any(|r| matches!(r, Req::Library)));
            let lib = app.library.as_mut().unwrap();
            lib.albums = (0..1000).map(|i| Card {
                title: format!("Record {i}"), subtitle: "A long artist name ".repeat(10), thumbs: vec![], target: Target::Album(i.to_string()),
                round: false, links: vec![], album: None,
            }).collect();
            app.frame(size, 1.2);
            let out = app.frame(size, 2.0);
            assert!(label(&out, "Record 0").is_some());
            assert!(label(&out, "Record 999").is_none());
            assert!(label(&out, tr!("ui-try-again")).is_some());
            tap(&mut app, size, "Record 0", 2.1);
            assert_eq!(app.page, Page::Album("0".into()));
        }
    }
}
