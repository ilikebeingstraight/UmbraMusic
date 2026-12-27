//! Explore, its new releases and the pages behind Moods & genres.

use egui::{Align, Color32, Id, Rect, pos2, vec2};

use super::super::{Action, App, Page, pages};
use super::look::Role;
use super::parts::{Icon, M, Pen};
use super::nav;
use crate::model::{Card, ShelfKind, Target};
use crate::theme::{self, icon};

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let key = Id::unique(("m-browse", &app.page));
    let title = match &app.page {
        Page::NewReleases => tr!("nav-new-albums-singles"),
        Page::Mood(p) => app.mood.as_ref().filter(|m| &m.params == p)
            .map_or(tr!("nav-mood-genres"), |m| pages::browse_label(&m.title)),
        _ => tr!("nav-explore"),
    };
    let top = pen.top - at;
    let back = pen.icon(key.with("back"), pos2(pen.left + 28.0, top + 32.0), Icon::Glyph(icon::CHEVRON_LEFT), 26.0, pen.look.ink);
    pen.write(pos2(pen.left + 54.0, top + 32.0), Align::Min, Role::Title, title, pen.look.ink, pen.wide() - 72.0);
    if back && !nav::back(app, pen.ui.ctx()) {
        nav::open(app, pen.touch, pen.ui.ctx(), nav::Tab::Home);
    }
    let y = top + 76.0;
    let end = match &app.page {
        Page::Mood(p) => {
            let Some(m) = app.mood.as_ref().filter(|m| &m.params == p) else { return nav::placeholder(app, pen, y) };
            let mut end = y;
            for (i, shelf) in m.shelves.iter().enumerate() {
                let id = key.with(i);
                let over = shelf.strapline.as_deref();
                match &shelf.kind {
                    ShelfKind::Cards(list) => end = cards(pen, end, id, &shelf.title, over, list, false),
                    ShelfKind::Songs { tracks, rows, episodes } => {
                        end = songs(pen, end, id, &shelf.title, over, tracks, *rows, *episodes);
                    }
                }
            }
            end
        }
        Page::NewReleases => {
            let Some(e) = &app.explore else { return nav::placeholder(app, pen, y) };
            super::catalog::grid(app, pen, y, key, &e.new_all)
        }
        _ => {
            let Some(e) = &app.explore else { return nav::placeholder(app, pen, y) };
            let title = if app.logged_in { tr!("nav-new-releases-for-you") } else { tr!("nav-new-releases") };
            let first = if e.new_albums.is_empty() { &e.new_all } else { &e.new_albums };
            let mut end = cards(pen, y, key.with("new"), title, None, first, e.new_all.len() > first.len());
            end = songs(pen, end, key.with("top"), tr!("nav-top-songs"), None, &e.top, 4, false);
            end = cards(pen, end, key.with("charts"), tr!("nav-charts"), None, &e.charts, false);
            for (i, group) in e.moods.iter().enumerate() {
                end = moods(pen, end, key.with(i), group);
            }
            end
        }
    };
    pen.settle();
    if end == y && pen.nothing(y, key.with("empty"), tr!("nav-empty"), "", Some(tr!("ui-try-again"))) {
        if matches!(app.page, Page::Mood(_)) { app.mood = None } else { app.explore = None }
        app.refresh();
    }
    end
}

fn cards(pen: &mut Pen, y: f32, id: Id, title: &str, over: Option<&str>, list: &[Card], more: bool) -> f32 {
    let shown: Vec<_> = list.iter().filter(|c| !matches!(&c.target, Target::Song(t) if !pen.shows(t))).collect();
    if shown.is_empty() {
        return y;
    }
    let (next, all) = pen.heading(y, id, title, over, more.then(|| tr!("nav-show-all")));
    if all {
        pen.acts.push(Action::Go(Page::NewReleases));
    }
    pen.cards(next, id, &shown) + 26.0
}

fn songs(pen: &mut Pen, y: f32, id: Id, title: &str, over: Option<&str>, list: &[crate::model::Track], rows: usize, episodes: bool) -> f32 {
    let shown: Vec<_> = list.iter().filter(|t| pen.shows(t)).collect();
    if shown.is_empty() {
        return y;
    }
    let (next, all) = pen.heading(y, id, title, over, (!episodes).then(|| tr!("ui-play-all")));
    if all {
        pen.acts.push(Action::PlayAll(shown.iter().copied().cloned().collect()));
    }
    pen.songs(next - 6.0, id, &shown, rows.clamp(1, 4)) + 26.0
}

fn moods(pen: &mut Pen, y: f32, id: Id, group: &crate::ytm::MoodGroup) -> f32 {
    if group.moods.is_empty() {
        return y;
    }
    let y = pen.heading(y, id, pages::browse_label(&group.title), None, None).0;
    let width = pen.wide() - 2.0 * M;
    let cols = ((width + 10.0) / (152.0 * pen.look.text.max(1.0))).floor().max(1.0) as usize;
    let step = (width + 10.0) / cols as f32;
    for (i, mood) in group.moods.iter().enumerate() {
        let x = pen.left + M + (i % cols) as f32 * step;
        let top = y + (i / cols) as f32 * 66.0;
        let rect = Rect::from_min_size(pos2(x, top), vec2(step - 10.0, 56.0));
        if !pen.sees(rect) {
            continue;
        }
        let tap = pen.tap(id.with(i), rect);
        let [_, r, g, b] = mood.color.to_be_bytes();
        let color = Color32::from_rgb(r, g, b);
        let fill = theme::lerp_color(pen.look.raised, color, 0.13 + tap.press * 0.14);
        pen.ui.painter().rect_filled(rect.shrink(tap.press), 16.0, fill);
        pen.ui.painter().rect_filled(Rect::from_center_size(pos2(x + 14.0, top + 28.0), vec2(4.0, 23.0)), 2.0, color);
        pen.write(pos2(x + 26.0, top + 28.0), Align::Min, Role::Row, pages::browse_label(&mood.title), pen.look.ink, rect.width() - 34.0);
        if tap.tapped {
            pen.acts.push(Action::Go(Page::Mood(mood.params.clone())));
        }
    }
    y + group.moods.len().div_ceil(cols) as f32 * 66.0 + 20.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;

    #[test]
    fn explore_and_mood_have_separate_requests_and_back_paths() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        app.go(Page::Explore);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Explore(_))));
        app.explore = Some(crate::backend::Explore { new_albums: vec![], new_all: vec![], charts: vec![], top: vec![], moods: vec![] });
        app.go(Page::NewReleases);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::Explore(_))));
        assert!(nav::back(&mut app, &ctx));
        assert_eq!(app.page, Page::Explore);
        app.go(Page::Mood("params".into()));
        assert!(app.asked().iter().any(|r| matches!(r, Req::Mood(p) if p == "params")));
        app.frame([360.0, 640.0], 0.3);
        app.screen_off(1.0, |_| {});
        app.frame([480.0, 1067.0], 0.5);
        assert!(nav::back(&mut app, &ctx));
        assert!(nav::back(&mut app, &ctx));
        assert_eq!(app.page, Page::Home);
    }
}
