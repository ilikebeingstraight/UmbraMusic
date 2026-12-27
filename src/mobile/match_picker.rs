//! A transfer's search only offers playable matches. Back leaves all the queries
//! for this one Spotify song together.

use std::collections::HashSet;
use std::time::Duration;

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, Page, pages};
use super::look::Role;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::transfer_review::{self, Hit};
use super::{content, language, nav, search};
use crate::backend::SearchSection;
use crate::model::{Target, Track};
use crate::theme::icon;
use crate::transfer::{Phase, spotify};
use crate::ytm::Scope;

pub fn open(app: &mut App, at: usize, source: &spotify::Track) {
    let query = match source.artists.first().filter(|a| !a.is_empty()) {
        Some(artist) => format!("{} {artist}", source.name),
        None => source.name.clone(),
    };
    app.xfer.picking = Some(at);
    app.xfer.focus = Some(at);
    app.xfer.pick = None;
    request(app, query);
}

fn request(app: &mut App, query: String) {
    // The transfer looks up public results, even if the same words were searched
    // in the account's own library before.
    app.xfer.signed_out_query = Some(query.clone());
    app.search_scope = Default::default();
    app.search = None;
    app.go(Page::Search(query));
}

pub fn leave(app: &mut App) {
    app.search_all = None;
    app.xfer.picking = None;
    app.xfer.signed_out_query = None;
    if let Some(at) = app.back.iter().rposition(|p| *p == Page::Transfer) {
        app.back.truncate(at);
        app.forward.clear();
        app.page = Page::Transfer;
        app.page_loaded();
    } else {
        app.go(Page::Transfer);
    }
}

pub fn draw(app: &mut App, pen: &mut Pen, q: &str, at: f32) -> f32 {
    let id = Id::unique("m-transfer-match");
    let mut y = pen.top + 10.0 - at;
    let Some(which) = app.xfer.picking else { return y };
    let source = {
        let guard = app.transfer.job.lock().unwrap();
        guard.as_ref().filter(|j| j.phase == Phase::Review)
            .and_then(|j| j.tracks.get(j.doubts.get(which)?.index)).map(|sp| sp.name.clone())
    };
    let Some(source) = source else {
        leave(app);
        return y;
    };
    let (x, w, look) = (pen.left + M, pen.wide() - 2.0 * M, pen.look.clone());
    if pen.icon(id.with("back"), pos2(pen.left + 28.0, y + 24.0), Icon::Glyph(icon::CHEVRON_LEFT), 24.0, look.ink) {
        pen.ui.memory_mut(|m| m.surrender_focus(search::field_id()));
        transfer_review::back(app);
        return y;
    }
    pen.write(pos2(pen.left + 56.0, y + 12.0), Align::Min, Role::Small, tr!("transfer-choosing-for"), look.ink3, w - 36.0);
    pen.write(pos2(pen.left + 56.0, y + 34.0), Align::Min, Role::Artist, &source, look.ink, w - 36.0);
    let field = search::field_id();
    let focused = pen.ui.memory(|m| m.has_focus(field));
    y = language::filter(pen, y + 60.0, field, &mut app.search_text, tr!("nav-search-music")) + 16.0;
    let query = app.search_text.trim();
    if query != q || query.is_empty() {
        if !query.is_empty() && (pen.pill(id.with("find"), x, y, tr!("settings-search"), true).0 || focused && pen.ui.input(|i| i.key_pressed(egui::Key::Enter))) {
            pen.ui.memory_mut(|m| m.surrender_focus(field));
            let query = query.to_owned();
            transfer_review::stop_preview(app);
            request(app, query);
        }
        return y + 50.0;
    }
    let Some(r) = pages::shown_results(&app.search, &app.scoped, q, Scope::Everywhere) else {
        return nav::placeholder(app, pen, y);
    };
    let mut used = HashSet::new();
    let top = r.top.as_ref().and_then(|card| match &card.target {
        Target::Song(t) => Some(t),
        _ => None,
    });
    let videos = r.videos.iter().filter(|_| !app.hide_search_videos);
    let tracks: Vec<&Track> = top.into_iter().chain(&r.tracks).chain(videos)
        .filter(|&t| !t.id.is_empty() && content::search_track(pen, t, app.hide_search_videos) && used.insert(t.id.as_str())).collect();
    let tip = if app.jam.active() { tr!("phone-set-review-pick") } else { tr!("phone-set-review-pick-preview") };
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, tip, look.ink3, w, 3) + 10.0;
    if transfer_review::previewing(app) {
        need(pen.ui.ctx(), Need::In(Duration::from_millis(220)), "transfer preview");
    }
    let mut hit = None;
    for t in &tracks {
        let row = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 80.0 * look.text.max(1.0)));
        if let Some(press) = transfer_review::candidate(app, pen, id.with(&t.id), row, t, t.has_video(), false, false) {
            hit = Some((press, (*t).clone()));
        }
        y = row.bottom();
    }
    let more = [
        (SearchSection::Songs, r.tracks_more.is_some(), r.tracks_more_loading, tr!("nav-songs")),
        (SearchSection::Videos, !app.hide_search_videos && r.videos_more.is_some(), r.videos_more_loading, tr!("nav-videos")),
    ];
    if tracks.is_empty() && !more.iter().any(|m| m.1) {
        y += pen.lines(pos2(x, y + 10.0), Align::Min, Role::Row, tr!("nav-no-results"), look.ink2, w, 4) + 20.0;
    }
    if let Some((press, track)) = hit {
        pen.ui.memory_mut(|m| m.surrender_focus(field));
        match press {
            Hit::Play => transfer_review::preview(app, track),
            Hit::Select => {
                app.xfer.decided_at = pen.now;
                transfer_review::manual(app, which, track);
            }
        }
        return y;
    }
    for (section, has_more, loading, label) in more {
        if !has_more {
            continue;
        }
        if loading {
            y = pen.waiting(y, 1);
        } else {
            let title = tr!("phone-set-review-more", kind = label);
            if pen.pill(id.with(label), x, y + 10.0, &title, false).0 {
                pages::search_more(app, q, Scope::Everywhere, section);
            }
            y += 58.0;
        }
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_match_search_returns_to_review_without_extra_back_steps() {
        let mut app = App::for_tests();
        app.go(Page::Transfer);
        let history = app.back.clone();
        let source = spotify::Track { name: "One".into(), artists: vec!["Two".into()], local: false, art: None, duration: None, uri: None };
        open(&mut app, 4, &source);
        assert_eq!(app.xfer.picking, Some(4));
        assert!(app.asked().iter().any(|r| matches!(r, crate::backend::Req::SearchSignedOut(q) if q == "One Two")));
        request(&mut app, "Two".into());
        assert!(transfer_review::back(&mut app));
        assert_eq!(app.page, Page::Transfer);
        assert!(app.back == history);
        assert_eq!(app.xfer.focus, Some(4));
        assert!(app.xfer.picking.is_none() && app.xfer.signed_out_query.is_none());
    }
}
