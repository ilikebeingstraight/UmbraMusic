//! Saved shows open as collections. Episode playback and its position are shared
//! with the desktop player.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, LibTab, Page, fmt_time, widgets};
use super::look::Role;
use super::parts::{M, Pen};
use super::{catalog, nav, settings};
use crate::model::{ShelfKind, Target, Track};
use crate::theme::icon;
use crate::{i18n, ytm};

pub(super) fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let key = Id::unique("m-podcasts");
    let Some(library) = &app.library else { return nav::placeholder(app, pen, y) };
    if library.podcasts.is_empty() {
        if pen.nothing(y, key, tr!("nav-empty"), tr!("phone-lib-empty-podcasts"), Some(tr!("settings-search"))) {
            nav::open(app, pen.touch, pen.ui.ctx(), nav::Tab::Search);
        }
        return y + 200.0;
    }
    catalog::grid(app, pen, y + 10.0, key, &library.podcasts)
}

fn name(pen: &Pen, id: Id, label: &str) {
    if let Some(response) = pen.ui.ctx().read_response(id) {
        let _ = widgets::named(response, label);
    }
}

pub(super) fn setting(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-podcasts-visible");
    let (end, tapped) = settings::toggle(pen, y, id, tr!("settings-show-podcasts"), tr!("phone-lib-podcasts-visibility"), app.show_podcasts);
    if let Some(response) = pen.ui.ctx().read_response(id) {
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, app.show_podcasts, tr!("settings-show-podcasts")));
    }
    if tapped {
        toggle(app);
    }
    end
}

pub(super) fn toggle(app: &mut App) {
    app.show_podcasts = !app.show_podcasts;
    app.set_show_podcasts();
    // Settings can sit over a search. Its old results have just been dropped.
    app.scoped.clear();
    // A draft has no submitted search to refresh. Reject old replies even if
    // the same words are still in the music field when it reappears.
    app.suggest_round += 1;
    app.suggestions = Default::default();
    app.suggest_sel = None;
    app.suggest_due = None;
    app.mobile.forget_search = None;
    if matches!(&app.page, Page::Search(q) if !q.is_empty()) {
        let draft = std::mem::take(&mut app.search_text);
        app.refresh();
        app.search_text = draft;
    }
    if app.show_podcasts {
        return;
    }
    // Offline, the refresh can leave yesterday's episode rows in view.
    if let Some(home) = &mut app.home {
        home.shelves.retain_mut(|s| match &mut s.kind {
            ShelfKind::Songs { episodes, .. } => !*episodes,
            ShelfKind::Cards(cards) => {
                cards.retain(|c| !matches!(&c.target, Target::Playlist(id) if ytm::is_show(id)));
                !cards.is_empty()
            }
        });
    }
    app.mobile.home_layout = Default::default();
    app.mobile.home_menu = None;
    super::super::HomeCache::store(app.backend.data_dir(), None);
    let visible = |p: &Page| !matches!(p, Page::Library(LibTab::Podcasts));
    app.back.retain(visible);
    app.forward.retain(visible);
    if app.page == Page::Library(LibTab::Playlists) && app.back.last() == Some(&app.page) {
        app.back.pop();
    }
}

/// A show link stands where the artist usually does. These rows start a single
/// episode instead of using a music video as the seed of a radio.
pub(super) fn play_episode(pen: &mut Pen, t: &Track) -> bool {
    if !t.first_artist_id().is_some_and(ytm::is_show) {
        return false;
    }
    if pen.shows(t) {
        pen.acts.push(Action::Play(vec![t.clone()], 0));
    }
    true
}

/// A first episode left partway still has a useful place to come back to.
fn place(app: &App, id: &str, tracks: &[Track]) -> Option<(usize, Option<u32>)> {
    let index = match app.left_lists.at(id) {
        Some(episode) => tracks.iter().position(|t| t.id == episode)?,
        None => 0,
    };
    let t = tracks.get(index)?;
    let at = app.resume.at(&t.id).map(|d| d.as_secs() as u32);
    (index != 0 || at.is_some()).then_some((index, at))
}

pub(super) fn resume(app: &App, pen: &mut Pen, id: &str, y: f32) -> f32 {
    if !(ytm::is_show(id) || id == "SE") || !app.show_podcasts || app.mobile.selection.active() || app.find.searching(&app.page) {
        return y;
    }
    let Some(opened) = app.lists.get(id) else { return y };
    let tracks = &opened.c.tracks;
    let key = Id::unique(("m-episode", id));
    if tracks.is_empty() && opened.complete {
        let (end, tapped) = pen.card(y, key, tr!("phone-lib-podcasts-no-episodes"), "", tr!("nav-refresh"));
        name(pen, key.with("card"), tr!("nav-refresh"));
        if tapped {
            pen.acts.push(Action::Go(Page::Playlist(id.to_owned())));
        }
        return end;
    }
    if app.jam.active() || matches!(&app.queue_source, Some(Target::Playlist(p)) if p == id) {
        return y;
    }
    let Some((i, seconds)) = place(app, id, tracks) else { return y };
    let t = &tracks[i];
    if !pen.shows(t) {
        return y;
    }
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 80.0));
    if pen.sees(rect) {
        let clip = pen.ui.clip_rect();
        pen.ui.set_clip_rect(clip.intersect(pen.screen.with_min_y(pen.top + 52.0)));
        let tap = pen.tap(key.with(&t.id), rect);
        pen.raised(rect.shrink(tap.press), 22.0, tap.press);
        let history = pos2(rect.left() + 30.0, rect.center().y);
        widgets::icon_at(pen.ui, history, icon::HISTORY, 22.0, pen.look.ink2);
        let start = history + vec2(24.0, -13.0);
        let width = rect.width() - 102.0;
        let label = match seconds {
            Some(s) => tr!("phone-lib-podcasts-resume", time = fmt_time(s)),
            None => tr!("ui-resume").to_owned(),
        };
        let (text, align) = if i18n::rtl() { (start + vec2(width, 0.0), Align::Max) } else { (start, Align::Min) };
        pen.write(text, align, Role::Small, &label, pen.look.ink2, width);
        pen.write(text + vec2(0.0, 22.0), align, Role::Row, &t.title, pen.look.ink, width);
        name(pen, key.with(&t.id), &tr!("ui-resume-from", title = t.title.as_str()));
        pen.play_glyph(rect.right_center() - vec2(26.0, 0.0), 7.0, false, pen.look.ink);
        if let (Some(s), Some(total)) = (seconds, t.duration.filter(|&d| d > 0)) {
            let line = Rect::from_min_size(pos2(start.x, rect.bottom() - 13.0), vec2(width, 2.0));
            pen.ui.painter().rect_filled(line, 1.0, pen.look.rule);
            let end = line.left() + width * (s as f32 / total as f32).min(1.0);
            pen.ui.painter().rect_filled(line.with_max_x(end), 1.0, pen.look.ink2);
        }
        if tap.tapped {
            pen.acts.push(Action::Play(tracks.clone(), i));
        }
        pen.ui.set_clip_rect(clip);
    }
    rect.bottom() + 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{Collection, Library, Req, Resp};
    use crate::model::{Card, Link, Shelf};
    use crate::ui::{HomeFeed, HomeState, find::Sort, testing::Tested};
    use egui::{Event, FullOutput, PointerButton, Pos2};

    const SMALL: [f32; 2] = [360.0, 640.0];
    const TALL: [f32; 2] = [480.0, 1067.0];
    const SHOW: &str = "MPSPPLtest";

    fn card(id: &str, title: &str) -> Card {
        Card {
            title: title.into(), subtitle: "Take your time ".repeat(20), thumbs: vec![], target: Target::Playlist(id.into()),
            round: false, links: vec![], album: None,
        }
    }

    fn episode(id: &str) -> Track {
        let show = Link { name: "Arches".into(), id: Some(SHOW.into()) };
        Track { id: id.into(), title: id.into(), artists: vec![show], duration: Some(3600), ..Default::default() }
    }

    fn library(cards: Vec<Card>) -> Tested {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.autoplay = false;
        app.show_podcasts = true;
        app.library = Some(Library {
            playlists: vec![], podcasts: cards, artists: vec![], albums: vec![],
            albums_failed: false, artists_failed: false, playlists_failed: false,
        });
        app.go(Page::Library(LibTab::Podcasts));
        app
    }

    fn label(frame: &FullOutput, text: &str) -> Option<Pos2> {
        frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
    }

    fn tap(app: &mut Tested, size: [f32; 2], text: &str, start: f64) {
        app.frame(size, start);
        let pos = label(&app.frame(size, start + 0.8), text).unwrap_or_else(|| panic!("missing {text}"));
        for (now, pressed) in [(start + 0.85, true), (start + 0.9, false)] {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![Event::PointerMoved(pos), button]);
        }
        app.frame(size, start + 1.0);
    }

    #[test]
    fn saved_shows_sort_open_and_resume_at_the_right_episode_and_time() {
        for size in [SMALL, TALL] {
            let mut app = library(vec![card("SE", "For later"), card(SHOW, "Arches")]);
            app.find.set_sort(&Page::Library(LibTab::Podcasts), Sort::Title);
            app.frame(size, 0.0);
            assert_eq!(app.find.sort(&app.page), Sort::Title);
            let out = app.frame(size, 1.2);
            assert!(label(&out, "Arches").unwrap().x < label(&out, "For later").unwrap().x);
            tap(&mut app, size, "Arches", 1.3);
            assert_eq!(app.page, Page::Playlist(SHOW.into()));
            let load = app.asked().iter().find_map(|r| match r {
                Req::Playlist { id, load, .. } if id == SHOW => Some(*load),
                _ => None,
            }).unwrap();
            let c = Collection {
                id: SHOW.into(), title: "Arches".into(), subtitle: String::new(), tracks: vec![episode("One"), episode("Two")],
                count: Some(3), thumbs: vec![], artists: vec![], set_ids: vec![None; 2], is_album: false, save_id: None,
                description: None, album_credit_videos: vec![], owned: false, sorts: vec![], suggestions_token: None, mix: None,
            };
            app.collection_in(load, c, true);
            app.left_lists.note(SHOW, "Two");
            app.resume.note("Two", 155, 3600);
            let resume = tr!("phone-lib-podcasts-resume", time = fmt_time(155));
            tap(&mut app, size, &resume, 2.4);
            assert!(app.asked().iter().any(|r| matches!(r, Req::Play { video_id, at, .. } if video_id == "Two" && at.as_secs() == 155)));
            assert_eq!(app.queue_source, Some(Target::Playlist(SHOW.into())));
            app.collection_more(SHOW.into(), load, vec![episode("Three")], vec![None], false, false);
            assert_eq!(app.queue.entries[2].track.id, "Three");
            assert!(label(&app.frame(size, 3.8), &resume).is_none());
            let ctx = app.ctx.clone();
            assert!(nav::back(&mut app, &ctx));
            assert_eq!(app.page, Page::Library(LibTab::Podcasts));
        }
    }

    #[test]
    fn a_missing_episode_never_resumes_a_different_one() {
        let mut app = App::for_tests();
        let episodes = [episode("First"), episode("Second")];
        assert_eq!(place(&app, SHOW, &episodes), None);
        app.resume.note("First", 100, 3600);
        assert_eq!(place(&app, SHOW, &episodes), Some((0, Some(100))));
        app.left_lists.note(SHOW, "Second");
        assert_eq!(place(&app, SHOW, &episodes), Some((1, None)));
        assert_eq!(place(&app, SHOW, &episodes[..1]), None);
        assert_eq!(place(&app, SHOW, &[]), None);
    }

    fn episode_feed() -> HomeState {
        HomeState {
            chips: vec![], continuation: None, loading_more: None, picks_loading: false, picks_expanded: false,
            shelves: vec![Shelf {
                title: "On the air".into(), own: false, speed_dial: false, strapline: None, strap_thumb: None,
                kind: ShelfKind::Songs { tracks: vec![episode("One"), episode("Two")], rows: 2, episodes: true },
            }],
        }
    }

    #[test]
    fn opting_out_drops_episode_shelves_and_does_not_leave_a_hidden_tab_on_back() {
        let mut app = library(vec![]);
        app.home = Some(episode_feed());
        app.back.push(Page::Library(LibTab::Playlists));
        app.forward.push(Page::Library(LibTab::Podcasts));
        app.asked();
        toggle(&mut app);
        assert!(!app.show_podcasts && app.home.as_ref().unwrap().shelves.is_empty());
        assert_eq!(app.page, Page::Library(LibTab::Playlists));
        assert_ne!(app.back.last(), Some(&app.page));
        assert!(app.forward.is_empty());
        let asked = app.asked();
        assert!(asked.iter().any(|r| matches!(r, Req::Library)));
        assert!(asked.iter().any(|r| matches!(r, Req::Home(None, _))));
    }

    #[test]
    fn opting_out_forgets_suggestions_and_rejects_late_hits() {
        let mut app = App::for_tests();
        app.show_podcasts = true;
        app.go(Page::Search(String::new()));
        app.frame(SMALL, 0.1);
        let query = "podcasts";
        app.search_text = query.into();
        let (tx, rx) = crossbeam_channel::unbounded();
        app.ch.resp_rx = rx;
        let old = app.suggest_round;
        let reply = || Resp::Suggest { query: query.into(), round: old, terms: vec![], hits: vec![card(SHOW, "Arches")] };
        assert!(tx.send(reply()).is_ok());
        app.frame(SMALL, 0.6);
        assert_eq!(app.suggestions.2.len(), 1);
        app.suggest_sel = Some(0);
        toggle(&mut app);
        assert!(!app.show_podcasts && app.suggest_sel.is_none() && app.suggestions.2.is_empty());
        assert_ne!(old, app.suggest_round);
        assert!(tx.send(reply()).is_ok());
        app.frame(SMALL, 1.0);
        assert_eq!(app.search_text, query);
        assert!(app.suggestions.2.is_empty());
    }

    #[test]
    fn home_episode_starts_on_its_own_and_remembers_its_position() {
        let mut app = App::for_tests();
        app.show_podcasts = true;
        app.autoplay = false;
        app.home_feed = HomeFeed::YouTube;
        app.home = Some(episode_feed());
        app.resume.note("Two", 100, 3600);
        tap(&mut app, TALL, "Two", 0.0);
        assert_eq!(app.queue.entries.len(), 1);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Play { video_id, at, .. } if video_id == "Two" && at.as_secs() == 100)));
    }
}
