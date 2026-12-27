//! A second view of the song that's playing. The tab stays open as songs change,
//! but every song and account gets its own request and scroll position.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, NpTab, pages, related::Load};
use super::look::Role;
use super::motion::Feel;
use super::owner::Kind;
use super::parts::{Icon, M, Pen, ROW};
use super::{library, nav, settings};
use crate::model::{ShelfKind, Target};
use crate::theme::icon;

pub(super) fn setting(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let (end, tapped) = settings::toggle(pen, y, Id::unique("m-comments-on"), tr!("settings-show-comments"), tr!("phone-lib-comments-help"), app.show_comments);
    if tapped {
        app.show_comments = !app.show_comments;
        if !app.show_comments && app.np_tab == NpTab::Comments {
            app.np_tab = NpTab::Art;
        }
    }
    end
}

pub(super) fn open(app: &mut App, pen: &mut Pen, tab: NpTab) {
    app.np_tab = tab;
    pen.touch.kick(Id::unique("m-related-rise"), 0.0);
    super::pace::need(pen.ui.ctx(), super::pace::Need::Next, "related");
}

pub(super) fn show(app: &mut App, pen: &mut Pen) {
    super::discussion::sync(app, pen.ui.ctx());
    if !app.np_open || !matches!(app.np_tab, NpTab::Related | NpTab::Comments) {
        return;
    }
    if app.np_tab == NpTab::Comments && !app.show_comments {
        app.np_tab = NpTab::Related;
    }
    let Some(video) = app.playing_id().map(str::to_owned) else {
        app.np_tab = NpTab::Art;
        return;
    };
    let ctx = pen.ui.ctx().clone();
    let full = pen.screen;
    let key = Id::unique(("m-listen", &video, app.backend.api().epoch()));
    let up = pen.touch.spring(&ctx, Id::unique("m-related-rise"), 1.0, 0.0, Feel::LINE).clamp(0.0, 1.0);
    let at = pen.top + (1.0 - up) * 42.0;
    pen.layer = 2;
    pen.ui.interact(full, key, egui::Sense::click());
    pen.touch.zone(key, full, 2, Kind::Pull { up: false, down: false });
    pen.ui.set_opacity(up);
    pen.ui.painter().rect_filled(full, 0.0, pen.look.canvas);
    if let Some(song) = app.current() {
        let pic = Rect::from_min_size(pos2(pen.left + 58.0, at + 10.0), vec2(44.0, 44.0));
        pen.cover(pic, &song.thumbs, 13.0);
        let x = pic.right() + 14.0;
        pen.write(pos2(x, at + 22.0), Align::Min, Role::Row, &song.title, pen.look.ink, pen.right - x - M);
        pen.write(pos2(x, at + 44.0), Align::Min, Role::Body, &song.artist_line(), pen.look.ink2, pen.right - x - M);
    }
    if pen.icon(key.with("back"), pos2(pen.left + 28.0, at + 32.0), Icon::Glyph(icon::CHEVRON_LEFT), 24.0, pen.look.ink) {
        nav::back(app, &ctx);
        pen.settle();
        return;
    }
    let start = if app.show_comments {
        let labels = [tr!("player-related"), tr!("player-comments")];
        if let Some(i) = library::chips(pen, at + 70.0, key.with("tabs"), &labels, usize::from(app.np_tab == NpTab::Comments)) {
            app.np_tab = if i == 0 { NpTab::Related } else { NpTab::Comments };
        }
        at + 134.0
    } else {
        pen.heading(at + 80.0, key, tr!("player-related"), None, None).0
    };
    let bottom = full.bottom() - pen.bottom.max(crate::platform::get().insets().keyboard);
    let view = full.with_min_y(start).with_max_y(bottom.max(start + 1.0));
    let scroll = key.with(app.np_tab == NpTab::Comments);
    let offset = pen.touch.roll(&ctx, scroll, view, 2, false, None, 0.0);
    let y = start - offset;
    let clip = pen.ui.clip_rect();
    pen.ui.set_clip_rect(clip.intersect(view));
    pen.screen = view;
    let end = if app.np_tab == NpTab::Comments {
        super::discussion::draw(app, pen, y)
    } else {
        shelves(app, pen, &video, key, y)
    };
    pen.touch.roll_len(scroll, end - y + 20.0);
    pen.screen = full;
    pen.ui.set_clip_rect(clip);
    pen.settle();
}

fn shelves(app: &mut App, pen: &mut Pen, video: &str, key: Id, mut y: f32) -> f32 {
    app.related.sync_account(app.backend.api().epoch());
    if app.related.video.as_deref() != Some(video) {
        app.backend.request(app.related.request(video.to_owned()));
    }
    match app.related.load {
        Load::Loading => return pen.waiting(y, 6),
        Load::Failed => {
            if pen.nothing(y, key, tr!("player-related-load-failed"), "", Some(tr!("ui-try-again"))) {
                app.backend.request(app.related.request(video.to_owned()));
            }
            return y + 240.0;
        }
        Load::Empty | Load::Ready => {}
    }
    let first = y;
    for (i, shelf) in app.related.shelves.iter().enumerate() {
        let id = key.with(i);
        let title = pages::browse_label(&shelf.title);
        let over = shelf.strapline.as_deref();
        match &shelf.kind {
            ShelfKind::Songs { tracks, .. } => {
                let shown: Vec<_> = tracks.iter().filter(|t| pen.shows(t)).collect();
                if shown.is_empty() {
                    continue;
                }
                y = pen.heading(y, id, title, over, None).0 - 4.0;
                for (j, t) in shown.into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), ROW));
                    if pen.song(r, id.with((j, &t.id)), t, None) {
                        pen.play_found(t);
                    }
                    y += ROW;
                }
            }
            ShelfKind::Cards(list) => {
                let cards: Vec<_> = list.iter().filter(|c| !matches!(&c.target, Target::Song(t) if !pen.shows(t))).collect();
                if cards.is_empty() {
                    continue;
                }
                let next = pen.heading(y, id, title, over, None).0;
                y = pen.cards(next, id, &cards);
            }
        }
        y += 24.0;
    }
    if y == first {
        pen.nothing(y, key, tr!("player-no-related"), "", None);
        y += 200.0;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backend::Req, model::Track};

    #[test]
    fn one_request_per_song_and_back_leaves_the_player_open() {
        let mut app = App::for_tests();
        app.play_loose(vec![Track { id: "song".into(), duration: Some(200), ..Default::default() }], 0);
        app.pass(0.3);
        app.set_np_open(true);
        app.np_tab = NpTab::Related;
        for i in 1..18 {
            app.frame([360.0, 640.0], i as f64 / 15.0);
        }
        assert_eq!(app.asked().iter().filter(|r| matches!(r, Req::Related { .. })).count(), 1);
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx));
        assert!(app.np_open && app.np_tab == NpTab::Art);
    }
}
