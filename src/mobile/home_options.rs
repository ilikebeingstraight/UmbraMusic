//! Home's feed and video shelves, and the page that opens on the next launch.

use egui::{Align, Id, Rect, Shape, Stroke, pos2, vec2};

use super::super::{App, LibTab, Page, START_PAGES, widgets};
use super::look::Role;
use super::parts::{M, Pen};
use super::{home, settings};
use crate::theme;

pub(super) fn label(page: &Page) -> &'static str {
    match page {
        Page::Explore => tr!("nav-explore"),
        Page::Library(LibTab::Saved) => tr!("phone-lib-saved"),
        Page::Library(t) => t.label(),
        _ => tr!("settings-home"),
    }
}

/// Keep a saved Podcasts choice visible even when the tab is hidden for now.
fn starts(app: &App) -> impl Iterator<Item = Page> + '_ {
    START_PAGES.into_iter().map(|(_, p)| p).filter(|p| {
        *p != Page::Library(LibTab::Podcasts) || app.show_podcasts || app.start_page == *p
    })
}

fn pages(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let gap = 8.0;
    let width = pen.wide() - 2.0 * M;
    let cols = ((width + gap) / (126.0 * pen.look.text + gap)).floor().clamp(1.0, 3.0) as usize;
    let step = (width + gap) / cols as f32;
    let mut count = 0usize;
    let mut next = None;
    for (i, page) in starts(app).enumerate() {
        count += 1;
        let x = pen.left + M + step * (i % cols) as f32;
        let rect = Rect::from_min_size(pos2(x, y + 56.0 * (i / cols) as f32), vec2(step - gap, 48.0));
        if !pen.sees(rect) {
            continue;
        }
        let tap = pen.tap(id.with(&page), rect);
        let body = rect.shrink(1.5 * tap.press);
        let color = if app.start_page == page {
            let fill = theme::lerp_color(pen.look.ink, pen.look.ink2, tap.press);
            pen.ui.painter().add(Shape::convex_polygon(widgets::squircle(body, 19.0), fill, Stroke::NONE));
            pen.look.canvas
        } else {
            pen.raised(body, 19.0, tap.press);
            pen.look.ink
        };
        pen.write(body.center(), Align::Center, Role::Body, label(&page), color, body.width() - 12.0);
        if tap.tapped {
            next = Some(page);
        }
    }
    if let Some(page) = next {
        app.start_page = page;
    }
    let mut y = y + count.div_ceil(cols) as f32 * 56.0;
    let help = if !app.show_podcasts && app.start_page == Page::Library(LibTab::Podcasts) {
        tr!("phone-lib-home-podcasts")
    } else if !app.logged_in {
        tr!("settings-open-on-desc")
    } else {
        return y;
    };
    y += 6.0;
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, help, pen.look.ink3, width, 7)
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-home-options");
    let mut y = settings::head(app, pen, id, at, tr!("phone-lib-home-options"));
    y = pen.heading(y, id.with("feed"), tr!("nav-feed-switch"), None, None).0;
    home::switch(app, pen, y + 2.0);
    y = pen.heading(y + 76.0, id.with("start"), tr!("settings-open-on"), None, None).0;
    y = pages(app, pen, y, id);
    if settings::row(pen, y + 12.0, id.with("hidden"), tr!("settings-hidden-home"), "") {
        app.mobile.sub = settings::Sub::HiddenHome;
    }
    y + 68.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{HomeFeed, mobile::nav, start_page, testing::{Memory, Tested}};
    use egui::{Event, PointerButton};

    fn tap(app: &mut Tested, size: [f32; 2], time: f64, text: &str) {
        app.frame(size, time);
        let frame = app.frame(size, time + 0.6);
        let pos = frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {text}"));
        for (dt, pressed) in [(0.65, true), (0.7, false)] {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, time + dt, vec![Event::PointerMoved(pos), button]);
        }
        app.frame(size, time + 0.8);
    }

    #[test]
    fn feed_and_start_survive_back_and_a_signed_out_launch() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = App::for_tests();
            app.logged_in = true;
            app.settings_open = true;
            app.mobile.sub = settings::Sub::HomeOptions;
            tap(&mut app, size, 0.0, tr!("nav-feed-mixed"));
            tap(&mut app, size, 1.0, tr!("phone-lib-saved"));
            assert_eq!(app.home_feed, HomeFeed::Mixed);
            assert_eq!(app.start_page, Page::Library(LibTab::Saved));
            let ctx = app.ctx.clone();
            assert!(nav::back(&mut app, &ctx));
            assert_eq!(app.mobile.sub, settings::Sub::Advanced);
            let mut settings = Memory::default();
            app.save_to(&mut settings);
            let restored = App::for_tests_with(&settings);
            assert_eq!(restored.home_feed, HomeFeed::Mixed);
            assert_eq!(restored.start_page, app.start_page);
            assert_eq!(restored.page, Page::Home);
            assert_eq!(start_page(&restored.start_page, true, false), app.start_page);
        }
    }

    #[test]
    fn a_guest_can_choose_downloads_and_start_there_without_signing_in() {
        let mut app = App::for_tests();
        assert!(!app.logged_in);
        app.settings_open = true;
        app.mobile.sub = settings::Sub::HomeOptions;
        tap(&mut app, [480.0, 1067.0], 0.0, tr!("settings-downloads"));
        let mut settings = Memory::default();
        app.save_to(&mut settings);
        assert_eq!(App::for_tests_with(&settings).page, Page::Library(LibTab::Downloads));
    }

    #[test]
    fn hidden_podcasts_keep_the_saved_choice() {
        let mut app = App::for_tests();
        let podcasts = Page::Library(LibTab::Podcasts);
        assert!(!starts(&app).any(|p| p == podcasts));
        app.start_page = podcasts.clone();
        assert!(starts(&app).any(|p| p == podcasts));
        assert_eq!(start_page(&app.start_page, true, false), Page::Home);
    }
}
