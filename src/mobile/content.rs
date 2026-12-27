//! Which songs and videos reach the phone, and how Home shows their covers.

use egui::Id;

use super::super::App;
use super::parts::Pen;
use super::settings::{head, toggle};
use crate::model::{Card, Target, Track};

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-content");
    let y = head(app, pen, id, at, tr!("settings-content"));
    let y = pen.heading(y, id.with("songs"), tr!("nav-songs"), None, None).0 - 6.0;
    let (mut y, tapped) = toggle(pen, y, id.with("explicit"), tr!("settings-hide-explicit-songs"), tr!("settings-hide-explicit-songs-desc"), app.hide_explicit);
    if tapped {
        app.hide_explicit = !app.hide_explicit;
        app.set_hide_explicit();
    }
    // Both child choices are kept while their parent is off, as on the desktop.
    if app.hide_explicit {
        let (end, tapped) = toggle(pen, y, id.with("restricted"), tr!("phone-set-content-restricted"), tr!("phone-set-content-restricted-why"), app.restricted_mode);
        if tapped {
            app.restricted_mode = !app.restricted_mode;
            app.set_hide_explicit();
        }
        y = end;
    }

    y = pen.heading(y + 20.0, id.with("videos"), tr!("settings-music-videos"), None, None).0 - 6.0;
    let (y, tapped) = toggle(pen, y, id.with("search"), tr!("settings-hide-videos-in-search"), tr!("phone-set-content-search-why"), app.hide_search_videos);
    if tapped {
        app.hide_search_videos = !app.hide_search_videos;
    }
    let (mut y, tapped) = toggle(pen, y, id.with("home"), tr!("phone-set-content-home"), tr!("phone-set-content-home-why"), app.home_videos);
    if tapped {
        app.home_videos = !app.home_videos;
        app.set_home_videos();
    }
    if app.home_videos {
        let (end, tapped) = toggle(pen, y, id.with("wide"), tr!("phone-set-content-wide"), tr!("phone-set-content-wide-why"), app.home_video_widescreen);
        if tapped {
            app.home_video_widescreen = !app.home_video_widescreen;
        }
        y = end;
    }
    y = super::podcasts::setting(app, pen, y + 20.0);
    y = super::suggestions::setting(app, pen, y);
    y = super::related::setting(app, pen, y);
    super::share_options::draw(app, pen, y)
}

pub(super) fn search_track(pen: &Pen, t: &Track, hide_videos: bool) -> bool {
    pen.shows(t) && !(hide_videos && t.has_video())
}

pub(super) fn search_card(pen: &Pen, c: &Card, hide_videos: bool) -> bool {
    !matches!(&c.target, Target::Song(t) if !search_track(pen, t, hide_videos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;
    use crate::ui::Page;
    use crate::ui::mobile::{nav, settings::Sub};

    #[test]
    fn content_switches_reach_the_queue_and_home_and_remember_child_choices() {
        let mut app = App::for_tests();
        app.go(Page::Settings);
        app.mobile.sub = Sub::Content;
        let mut time = 0.0;
        let size = [480.0, 1067.0];
        app.frame(size, time);
        let mut tap = |app: &mut crate::ui::testing::Tested, title: &str| {
            time += 0.5;
            let frame = app.frame(size, time);
            let pos = frame.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == title => Some(t.pos + t.galley.size() / 2.0),
                _ => None,
            }).unwrap_or_else(|| panic!("missing switch {title}"));
            for pressed in [true, false] {
                time += 1.0 / 30.0;
                let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                app.frame_with(size, time, vec![egui::Event::PointerMoved(pos), button]);
            }
        };
        tap(&mut app, tr!("settings-hide-explicit-songs"));
        assert!(app.hide_explicit && app.queue.hide_explicit && app.find.hide_explicit);
        tap(&mut app, tr!("phone-set-content-restricted"));
        assert!(app.restricted_mode && app.home_stale);
        tap(&mut app, tr!("settings-hide-explicit-songs"));
        assert!(!app.queue.hide_explicit && !app.find.hide_explicit && app.restricted_mode);
        tap(&mut app, tr!("settings-hide-videos-in-search"));
        assert!(app.hide_search_videos);
        tap(&mut app, tr!("phone-set-content-home"));
        assert!(app.asked().iter().any(|r| matches!(r, Req::Home(None, true))));
        tap(&mut app, tr!("phone-set-content-wide"));
        tap(&mut app, tr!("phone-set-content-home"));
        assert!(!app.home_videos && app.home_video_widescreen);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Home(None, false))));
        app.screen_off(2.0, |_| {});
        app.frame([360.0, 640.0], time + 2.0);
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx) && app.settings_open && app.mobile.sub == Sub::Advanced);
    }
}
