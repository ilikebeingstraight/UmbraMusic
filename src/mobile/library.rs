//! The account library, with playlists from both services and downloads always in reach.

use std::sync::Arc;

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, LibTab, Page, lists::LIKED_MUSIC, vector, widgets};
use super::look::Role;
use super::motion::Feel;
use super::parts::{M, Pen};
use crate::model::{Card, Target};
use crate::theme::{self, icon};
use crate::transfer::Lists;

/// A playlist's row.
pub(super) const ROW: f32 = 72.0;

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let Page::Library(tab) = app.page else { return pen.top };
    let mut y = header(pen, pen.top - at, app.logged_in);
    if !app.logged_in {
        let y = links(app, pen, y);
        let end = sign_in(app, pen, y);
        return spotify(app, pen, end + 26.0);
    }

    // Liked songs normally opens as a full playlist. It can also be the start page.
    let mut tabs = vec![LibTab::Playlists, LibTab::Saved, LibTab::Albums, LibTab::Artists, LibTab::History];
    if app.show_podcasts {
        tabs.push(LibTab::Podcasts);
    }
    tabs.push(LibTab::Uploads);
    if tab == LibTab::Songs {
        tabs.insert(1, tab);
    }
    let labels: Vec<_> = tabs.iter().map(|t| if *t == LibTab::Saved { tr!("phone-lib-saved") } else { t.label() }).collect();
    let on = tabs.iter().position(|t| *t == tab).unwrap_or(0);
    let picked = chips(pen, y, Id::unique("m-library-tabs"), &labels, on);
    y += 58.0;
    let held = app.page_list().and_then(|id| app.lists.get(id)).is_some_and(|o| !o.complete);
    app.find.hold(&app.page, held);
    y = super::list_tools::tools(app, pen, y, Id::unique(("m-library", tab))) + 4.0;
    let end = match tab {
        LibTab::Uploads => super::uploads::draw(app, pen, y),
        LibTab::Podcasts if app.show_podcasts => super::podcasts::draw(app, pen, y),
        LibTab::Saved | LibTab::Songs | LibTab::Artists | LibTab::Albums | LibTab::History => super::catalog::draw(app, pen, y, tab),
        _ => {
            let y = links(app, pen, y);
            let end = youtube(app, pen, y);
            spotify(app, pen, end + 30.0)
        }
    };
    if let Some(i) = picked {
        select(app, tabs[i]);
    }
    end
}

/// What isn't a list of the account's: a room with others, and the lists of another service.
fn links(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let y = super::jam_room::entry(app, pen, y);
    super::transfer_run::link(app, pen, y) + 18.0
}

/// Back leaves the filters in one step even after browsing several of them.
fn select(app: &mut App, tab: LibTab) {
    let root = Page::Library(LibTab::Playlists);
    let next = Page::Library(tab);
    if app.page == next {
        return;
    }
    if app.page == root {
        app.back.push(root);
    } else if next == root && app.back.last() == Some(&root) {
        app.back.pop();
    }
    app.page = next;
    app.forward.clear();
    // One response contains all three grids. Swiping between them shouldn't fetch
    // the same account again before the previous visit has even settled.
    let fresh = app.library_requested.elapsed().as_secs() < 30 && app.library.as_ref().is_some_and(|l| match tab {
        LibTab::Albums => !l.albums_failed,
        LibTab::Artists => !l.artists_failed,
        LibTab::Playlists => !l.playlists_failed,
        _ => false,
    });
    if fresh {
        app.page_changed = -1.0;
        app.loading = false;
        app.load_failed = false;
        app.offline = false;
        app.online_check = None;
        app.page_load = app.next_load();
    } else {
        app.page_loaded();
    }
}

fn header(pen: &mut Pen, y: f32, signed_in: bool) -> f32 {
    let id = Id::unique("m-lib-down");
    let label = tr!("settings-downloads");
    let mut width = pen.wide() - 2.0 * M;
    let tapped = if signed_in {
        let ink = pen.look.ink2;
        let g = pen.text(Role::Body, label, ink, width * 0.48 - 46.0);
        let area = Rect::from_min_size(pos2(pen.right - M - g.size().x - 46.0, y + 14.0), vec2(g.size().x + 46.0, 48.0));
        let tap = pen.tap(id, area);
        pen.raised(area.shrink2(vec2(0.0, 6.0)).shrink(tap.press), 18.0, tap.press);
        widgets::icon_at(pen.ui, pos2(area.left() + 20.0, area.center().y), icon::DOWNLOAD, 17.0, ink);
        pen.ui.painter().galley(pos2(area.left() + 34.0, area.center().y - g.size().y / 2.0), g, ink);
        width -= area.width() + 8.0;
        tap.tapped
    } else {
        fixed(pen, y + 76.0, id, label, "", |pen, at| widgets::icon_at(pen.ui, at, icon::DOWNLOAD, 23.0, pen.look.ink))
    };
    pen.write(pos2(pen.left + M, y + 38.0), Align::Min, Role::Page, tr!("nav-library"), pen.look.ink, width);
    if tapped {
        pen.acts.push(Action::Go(Page::Library(LibTab::Downloads)));
    }
    y + if signed_in { 72.0 } else { 76.0 + ROW }
}

/// A swipeable row of filters with a 48 dp hit target. A change from outside this
/// row (such as Back) reveals the selection. Swiping alone doesn't change it.
pub(super) fn chips(pen: &mut Pen, y: f32, id: Id, labels: &[&str], on: usize) -> Option<usize> {
    const GAP: f32 = 8.0;
    let view = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 48.0));
    if !pen.sees(view) || labels.is_empty() {
        return None;
    }
    let look = pen.look.clone();
    let ctx = pen.ui.ctx().clone();
    let mut x = M;
    let items: Vec<_> = labels.iter().enumerate().map(|(i, label)| {
        let k = pen.touch.glide(&ctx, id.with((i, "on")), if on == i { 1.0 } else { 0.0 }, Feel::QUICK).clamp(0.0, 1.0);
        let ink = if k < 0.42 { look.ink } else { look.canvas };
        let g = pen.text(Role::Body, label, ink, view.width() - 2.0 * M - 30.0);
        let w = (g.size().x + 30.0).max(48.0);
        let r = Rect::from_min_size(pos2(x, y), vec2(w, 48.0));
        x += w + GAP;
        (r, g, ink, k)
    }).collect();
    let len = x - GAP + M;
    let mut at = pen.touch.roll(&ctx, id, view, pen.layer, true, Some(len), 0.0);
    if let Some((r, ..)) = items.get(on) {
        let key = id.with("selection");
        let here = (on, r.left(), r.right(), view.width());
        if ctx.data(|d| d.get_temp::<(usize, f32, f32, f32)>(key) != Some(here)) {
            ctx.data_mut(|d| d.insert_temp(key, here));
            let target = at.max(r.right() + M - view.width()).min(r.left() - M);
            at = pen.touch.nudge(id, target - at, view.width());
        }
    }
    let mut picked = None;
    for (i, (r, g, ink, k)) in items.into_iter().enumerate() {
        let r = r.translate(vec2(view.left() - at, 0.0));
        if !r.intersects(view) {
            continue;
        }
        let tap = pen.tap(id.with(i), r);
        let bg = theme::lerp_color(look.raised, look.raised_hi, tap.press);
        let fill = theme::lerp_color(bg, look.ink, k);
        pen.ui.painter().rect_filled(r.shrink2(vec2(0.0, 6.0)).shrink(1.5 * tap.press), 18.0, fill);
        pen.ui.painter().galley(r.center() - g.size() * 0.5, g, ink);
        if tap.tapped && i != on {
            picked = Some(i);
        }
    }
    picked
}

fn sign_in(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let busy = app.signing_in.load(std::sync::atomic::Ordering::Relaxed);
    let button = if busy { tr!("ui-loading") } else { tr!("settings-sign-in-with-google") };
    let (end, tapped) = pen.card(y, Id::unique("m-lib-yt"), "YouTube Music", tr!("nav-library-sign-in"), button);
    if tapped && !busy {
        app.start_sign_in(pen.ui.ctx());
    }
    end
}

fn youtube(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-lib-yt");
    let (heading, create) = pen.heading(y, id, "YouTube Music", None, Some(tr!("ui-new-playlist")));
    if create {
        pen.acts.push(Action::NewPlaylist(Vec::new()));
    }
    let mut y = heading - 4.0;
    if fixed(pen, y, id.with("liked"), tr!("nav-liked-songs"), "", |pen, at| vector::heart(pen.ui, at, 24.0, true, pen.look.ink)) {
        pen.acts.push(Action::Open(Target::Playlist(LIKED_MUSIC.to_owned())));
    }
    y += ROW;
    let failed = app.load_failed || app.library.as_ref().is_some_and(|l| l.playlists_failed);
    if failed {
        let (end, tapped) = pen.heading(y + 12.0, id.with("retry"), tr!("nav-playlists-failed"), None, Some(tr!("ui-try-again")));
        if tapped {
            app.refresh();
        }
        y = end;
    }
    // Last launch's, until this one's are here.
    let cards = app.library.as_ref().map(|l| &l.playlists).or(app.sidebar_cache.as_ref());
    match cards {
        Some(cards) => rows(app, pen, y, id, cards, None),
        None if failed => y,
        None => pen.waiting(y, 6),
    }
}

fn spotify(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-lib-sp");
    app.transfer.clone().ensure_account(&app.backend);
    match app.transfer.lists() {
        Lists::Ready(cards) => {
            let y = pen.heading(y, id, "Spotify", None, None).0 - 4.0;
            rows(app, pen, y, id, &cards, Some(&cards))
        }
        Lists::Loading => {
            let y = pen.heading(y, id, "Spotify", None, None).0 - 4.0;
            pen.waiting(y, 4)
        }
        Lists::None => {
            let mut y = pen.heading(y, id, "Spotify", None, None).0 - 4.0;
            let left = pen.left + M;
            y += pen.lines(pos2(left, y), egui::Align::Min, Role::Body, tr!("phone-spotify-lists"), pen.look.ink2, pen.wide() - 2.0 * M, 4) + 18.0;
            let busy = app.transfer.signing_in.load(std::sync::atomic::Ordering::Relaxed);
            let button = if busy { tr!("ui-loading") } else { tr!("transfer-sign-in-spotify") };
            if pen.pill(id.with("card"), left, y, button, false).0 && !busy {
                app.start_spotify_sign_in(pen.ui.ctx());
            }
            y + 48.0
        }
        Lists::Failed(why) => {
            let (end, tapped) = pen.card(y, id, "Spotify", &why, tr!("ui-try-again"));
            // Without a sign-in that still counts there's nothing to try again with.
            if tapped && !app.transfer.retry(&app.backend) {
                app.start_spotify_sign_in(pen.ui.ctx());
            }
            end
        }
    }
}

fn rows(app: &App, pen: &mut Pen, y: f32, id: Id, cards: &[Card], spotify: Option<&Arc<Vec<Card>>>) -> f32 {
    let order = app.find.mobile_cards(&app.page, cards, Some(&app.pinned), spotify);
    let first = ((pen.screen.top() - y - 14.0) / ROW).floor().max(0.0) as usize;
    for (k, &i) in order.iter().enumerate().skip(first) {
        let at = y + k as f32 * ROW;
        if at > pen.screen.bottom() {
            break;
        }
        let down = pen.rise(k - first);
        pen.entry(Rect::from_min_size(pos2(pen.left, at + down), vec2(pen.wide(), ROW)), id.with(i), &cards[i]);
    }
    pen.settle();
    y + order.len() as f32 * ROW
}

/// A row that's always there, with a sign for a cover. Whether it was tapped.
pub(super) fn fixed(pen: &mut Pen, y: f32, id: Id, label: &str, detail: &str, sign: impl FnOnce(&mut Pen, egui::Pos2)) -> bool {
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), ROW));
    if !pen.sees(rect) {
        return false;
    }
    let tap = pen.tap(id, rect);
    pen.lit(rect, tap.press);
    let pic = Rect::from_min_size(pos2(rect.left() + M, y + 8.0), vec2(56.0, 56.0));
    pen.raised(pic, 16.0, 1.0);
    super::draw::halo(pen.ui.painter(), pic.center(), 34.0, 0.45);
    sign(pen, pic.center());
    let x = pic.right() + 14.0;
    let width = rect.right() - 46.0 - x;
    let mid = rect.center().y;
    let offset = if detail.is_empty() { 0.0 } else { 11.0 };
    pen.write(pos2(x, mid - offset), Align::Min, Role::Row, label, pen.look.ink, width);
    if !detail.is_empty() {
        pen.write(pos2(x, mid + offset), Align::Min, Role::Body, detail, pen.look.ink2, width);
    }
    widgets::icon_at(pen.ui, pos2(rect.right() - 30.0, rect.center().y), icon::CHEVRON_RIGHT, 18.0, pen.look.ink3);
    tap.tapped
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;
    use crate::backend::Req;

    #[test]
    fn transfer_row_opens_sign_in_from_the_library() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = App::for_tests();
            *app.transfer.account.lock().unwrap() = crate::transfer::Account::SignedOut;
            app.go(Page::Library(LibTab::Playlists));
            let mut now = 0.0;
            tap(&mut app, &mut now, size, Id::unique("m-library-transfer"));
            app.frame(size, now + 1.0 / 30.0);
            assert_eq!(app.page, Page::Transfer);
            assert!(app.ctx.read_response(Id::unique("m-transfer-setup").with("card")).is_some());
            assert!(app.transfer.job.lock().unwrap().is_none());
        }
    }

    #[test]
    fn filters_follow_the_account_and_back_returns_to_playlists() {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.go(Page::Library(LibTab::Playlists));
        app.asked();
        select(&mut app, LibTab::Albums);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Library)));
        select(&mut app, LibTab::Artists);
        select(&mut app, LibTab::History);
        assert!(app.asked().iter().any(|r| matches!(r, Req::History)));
        app.frame([360.0, 640.0], 0.1);
        let row = Id::unique("m-library-tabs");
        assert!(app.mobile.touch.scrolled(row) > 0.0, "the last filter comes into view");
        let ctx = app.ctx.clone();
        assert!(super::super::nav::back(&mut app, &ctx));
        assert_eq!(app.page, Page::Library(LibTab::Playlists));
        app.frame([360.0, 640.0], 0.2);
        assert_eq!(app.mobile.touch.scrolled(row), 0.0);
        select(&mut app, LibTab::Saved);
        select(&mut app, LibTab::Playlists);
        assert_ne!(app.back.last(), Some(&app.page));
    }

    #[test]
    fn both_sorted_libraries_reuse_their_orders_until_a_rename_or_pin_change() {
        let mut app = App::for_tests();
        app.logged_in = true;
        let page = Page::Library(LibTab::Playlists);
        app.go(page.clone());
        app.find.set_sort(&page, crate::ui::find::Sort::Title);
        let lists = |source: &str| (0..2048).map(|i| Card {
            title: format!("{source} {i:04}"), subtitle: String::new(), thumbs: vec![], target: Target::Playlist(format!("{source}{i}")),
            round: false, links: vec![], album: None,
        }).collect::<Vec<_>>();
        app.sidebar_cache = Some(lists("PL"));
        let spotify = Arc::new(lists("SP"));
        let youtube_order = |app: &App| app.find.mobile_cards(&page, app.sidebar_cache.as_deref().unwrap(), Some(&app.pinned), None);
        let spotify_order = |app: &App| app.find.mobile_cards(&page, &spotify, Some(&app.pinned), Some(&spotify));
        let a = youtube_order(&app);
        let b = spotify_order(&app);
        for _ in 0..10 {
            assert!(Arc::ptr_eq(&a, &youtube_order(&app)));
            assert!(Arc::ptr_eq(&b, &spotify_order(&app)));
        }
        app.playlist_cards().unwrap()[17].title = "Aardvark".into();
        let renamed = youtube_order(&app);
        assert_eq!(renamed[0], 17);
        assert!(Arc::ptr_eq(&b, &spotify_order(&app)));
        assert!(Arc::ptr_eq(&renamed, &youtube_order(&app)));
        app.pinned.push("PL25".into());
        assert_eq!(&youtube_order(&app)[..2], &[25, 17]);
    }

    #[test]
    fn cached_playlists_open_pins_first_and_liked_songs_only_once() {
        let mut app = App::for_tests();
        app.logged_in = true;
        let card = |id: &str| Card {
            title: id.into(), subtitle: String::new(), thumbs: vec![], target: Target::Playlist(id.into()), round: false, links: vec![], album: None,
        };
        app.sidebar_cache = Some(vec![card(LIKED_MUSIC), card("PLother"), card("PLpin")]);
        app.pinned = vec![LIKED_MUSIC.into(), "PLpin".into()];
        app.go(Page::Library(LibTab::Playlists));
        let size = [480.0, 1067.0];
        app.frame(size, 0.1);
        app.frame(size, 1.0);
        let pos = pos2(170.0, crate::platform::get().insets().top + 336.0 + 2.0 * ROW + 18.0);
        for (now, pressed) in [(1.05, true), (1.1, false)] {
            let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![egui::Event::PointerMoved(pos), button]);
        }
        app.frame(size, 1.15);
        assert_eq!(app.page, Page::Playlist("PLpin".into()));
    }
}
