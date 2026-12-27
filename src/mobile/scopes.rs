//! Search has two choices: whose music to look through and which part of the answer to open.

use egui::{Align, Id, Rect, pos2, vec2};

use super::library;
use super::look::Role;
use super::motion::Feel;
use super::parts::{M, Pen};
use crate::backend::{SearchResults, SearchSection};
use crate::model::{Card, Track};
use crate::theme;
use crate::ytm::Scope;

pub const HEIGHT: f32 = 48.0;

/// Only offered on an actual search, and only while signed in. All three fit without a swipe.
pub fn tabs(pen: &mut Pen, y: f32, shown: Scope) -> Option<Scope> {
    let id = Id::unique("m-search-scope");
    let mut picked = None;
    let tabs = [(Scope::Everywhere, tr!("phone-lib-search-yt")), (Scope::Library, tr!("nav-library")), (Scope::Uploads, tr!("nav-uploads"))];
    let w = (pen.wide() - 2.0 * M) / tabs.len() as f32;
    let ctx = pen.ui.ctx().clone();
    let on = tabs.iter().position(|&(v, _)| shown == v).unwrap_or_default();
    let slide = pen.touch.glide(&ctx, id.with("where"), on as f32, Feel::QUICK);
    for (i, (scope, label)) in tabs.into_iter().enumerate() {
        let rect = Rect::from_min_size(pos2(pen.left + M + w * i as f32, y), vec2(w, HEIGHT));
        let tap = pen.tap(id.with(i), rect);
        if tap.tapped {
            picked = Some(scope);
        }
        let k = (1.0 - (slide - i as f32).abs()).max(tap.press).clamp(0.0, 1.0);
        let color = theme::lerp_color(pen.look.ink3, pen.look.ink, k);
        pen.write(rect.center(), Align::Center, Role::Row, label, color, w - 4.0);
    }
    let x = pen.left + M + (slide + 0.5) * w;
    pen.ui.painter().rect_filled(Rect::from_center_size(pos2(x, y + HEIGHT - 4.0), vec2(30.0, 3.0)), 1.5, pen.look.ink);
    picked
}

pub fn empty(scope: Scope) -> &'static str {
    match scope {
        Scope::Everywhere => tr!("nav-no-results"),
        Scope::Library => tr!("nav-no-library-results"),
        Scope::Uploads => tr!("nav-no-upload-results"),
    }
}

/// The service may rank a few cards for the first page, or give all of them at once.
pub enum Items<'a> {
    Cards { ranked: &'a [Card], all: &'a [Card] },
    Tracks { rows: &'a [Track], more: bool, loading: bool },
}

pub struct Section<'a> {
    pub kind: SearchSection,
    pub title: &'static str,
    pub items: Items<'a>,
}

pub fn sections<'a>(r: &'a SearchResults, pen: &Pen, hide_videos: bool) -> Vec<Section<'a>> {
    use SearchSection::*;
    let cards = |ranked: &'a [Card], all: &'a [Card]| Items::Cards { ranked, all };
    let songs = Items::Tracks { rows: &r.tracks, more: r.tracks_more.is_some(), loading: r.tracks_more_loading };
    let videos = Items::Tracks { rows: &r.videos, more: r.videos_more.is_some(), loading: r.videos_more_loading };
    [
        Section { kind: Songs, title: tr!("nav-songs"), items: songs },
        Section { kind: Artists, title: tr!("nav-artists"), items: cards(&r.artists, &r.all_artists) },
        Section { kind: Albums, title: tr!("nav-albums"), items: cards(&r.albums, &r.all_albums) },
        Section { kind: Videos, title: tr!("nav-videos"), items: videos },
        Section { kind: Playlists, title: tr!("nav-playlists"), items: cards(&r.playlists, &r.all_playlists) },
    ]
    .into_iter()
    .filter(|s| !(hide_videos && s.kind == Videos))
    .filter(|s| match &s.items {
        Items::Cards { ranked, all } => !ranked.is_empty() || !all.is_empty(),
        // Even a page full of hidden songs can lead to another page.
        Items::Tracks { rows, more, .. } => *more || rows.iter().any(|t| pen.shows(t)),
    })
    .collect()
}

/// No change, All, or a particular section.
pub fn categories(pen: &mut Pen, y: f32, id: Id, sections: &[Section], shown: Option<SearchSection>) -> Option<Option<SearchSection>> {
    let mut labels = vec![tr!("phone-lib-search-all")];
    labels.extend(sections.iter().map(|s| s.title));
    let on = sections.iter().position(|s| Some(s.kind) == shown).map_or(0, |i| i + 1);
    let picked = library::chips(pen, y, id, &labels, on)?;
    (picked != on).then(|| picked.checked_sub(1).map(|i| sections[i].kind))
}
