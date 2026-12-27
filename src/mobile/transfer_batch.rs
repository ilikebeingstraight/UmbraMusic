//! Pick from a Spotify library in the order the transfers should run.

use egui::{Align, Id, Rect, Stroke, pos2, vec2};

use super::super::{App, find, transfer, vector};
use super::language;
use super::look::Role;
use super::parts::{M, Pen, ROW};
use crate::transfer::Dest;
use crate::transfer::spotify::{Entry, Source};

pub fn filter_id() -> Id {
    Id::unique("m-transfer-filter")
}

pub fn picker(app: &mut App, pen: &mut Pen, y: f32, library: &[Entry]) -> f32 {
    let id = Id::unique("m-transfer-pick");
    let query = &mut app.mobile.import.filter;
    let mut y = language::filter(pen, y, filter_id(), query, tr!("settings-search")) + 12.0;
    let query = find::fold(query);
    let selected = &mut app.xfer.picked;
    let done = tr!("transfer-numbered-label", label = tr!("ui-done"), count = selected.len().to_string());
    if pen.pill(id.with("done"), pen.left + M, y, &done, true).0 {
        pen.ui.memory_mut(|m| m.surrender_focus(filter_id()));
        app.mobile.import = Default::default();
    }
    y += 58.0;
    let words: Vec<_> = query.split_whitespace().collect();
    let mut shown = 0;
    let high = ROW * pen.look.text.max(1.0);
    for entry in library {
        if !words.is_empty() {
            let label = find::fold(&format!("{} {}", entry.name, entry.owner));
            if !words.iter().all(|word| label.contains(word)) {
                continue;
            }
        }
        let row = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), high));
        shown += 1;
        y += high;
        if !pen.sees(row) {
            continue;
        }
        let tap = pen.tap(id.with(entry.source.key()), row);
        pen.lit(row, tap.press);
        let rank = selected.iter().position(|s| s == &entry.source);
        let center = pos2(row.right() - M - 14.0, row.center().y);
        if let Some(i) = rank {
            pen.ui.painter().circle_filled(center, 14.0, pen.look.ink);
            pen.write(center, Align::Center, Role::Small, &(i + 1).to_string(), pen.look.canvas, 26.0);
        } else {
            pen.ui.painter().circle_stroke(center, 13.0, Stroke::new(1.5, pen.look.ink3));
        }
        source(pen, row, entry);
        if tap.tapped {
            transfer::toggle_source(selected, &entry.source);
            app.xfer.link.clear();
        }
    }
    if shown == 0 {
        pen.nothing(y, id, tr!("phone-set-transfer-none"), "", None);
    }
    y
}

pub fn source(pen: &Pen, rect: Rect, entry: &Entry) {
    let mid = rect.center().y;
    let cover = Rect::from_min_size(pos2(rect.left() + M, mid - 24.0), vec2(48.0, 48.0));
    if entry.source == Source::Liked {
        pen.raised(cover, 14.0, 0.0);
        vector::heart(pen.ui, cover.center(), 22.0, true, pen.look.ink);
    } else {
        pen.cover(cover, &transfer::spotify_thumbs(&entry.art), 14.0);
    }
    let x = cover.right() + 14.0;
    let room = rect.right() - M - 44.0 - x;
    let detail = match (entry.count, entry.owner.is_empty()) {
        (Some(n), false) => format!("{} · {}", entry.owner, tr!("status-songs", count = n)),
        (Some(n), true) => tr!("status-songs", count = n),
        (None, false) => entry.owner.clone(),
        (None, true) => "Spotify".to_owned(),
    };
    pen.write(pos2(x, mid - 10.0 * pen.look.text), Align::Min, Role::Row, &entry.name, pen.look.ink, room);
    pen.write(pos2(x, mid + 11.0 * pen.look.text), Align::Min, Role::Body, &detail, pen.look.ink3, room);
}

/// Never quietly run just part of a stale selection after an account change.
pub fn resolve<'a>(library: &'a [Entry], picked: &[Source]) -> Option<Vec<&'a Entry>> {
    picked.iter().map(|s| library.iter().find(|e| e.source == *s)).collect()
}

pub fn jobs(sources: &[&Entry], liked: bool, name: &str) -> Vec<(Source, Dest)> {
    if let [entry] = sources {
        let dest = if liked && offers_likes(entry) { Dest::Liked } else { Dest::Playlist(name.trim().to_owned()) };
        vec![(entry.source.clone(), dest)]
    } else {
        sources.iter().map(|entry| transfer::batch_transfer(entry)).collect()
    }
}

pub fn offers_likes(entry: &Entry) -> bool {
    entry.source == Source::Liked || crate::transfer::is_likes(&entry.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(source: Source, name: &str) -> Entry {
        Entry { source, name: name.into(), owner: String::new(), count: Some(12), art: None }
    }

    #[test]
    fn batches_preserve_order_and_only_like_the_actual_likes() {
        let set = Source::Playlist("set".into());
        let lists = [example(set.clone(), "Likes"), example(Source::Liked, "Liked Songs")];
        let chosen = resolve(&lists, &[Source::Liked, set.clone()]).unwrap();
        let jobs = jobs(&chosen, true, "");
        assert_eq!(jobs[0], (Source::Liked, Dest::Liked));
        assert_eq!(jobs[1].0, set);
        assert!(matches!(jobs[1].1, Dest::Playlist(_)));
        assert!(resolve(&lists[1..], &[Source::Liked, set]).is_none());
    }

    #[test]
    fn a_private_playlist_uses_the_edited_name() {
        let entry = example(Source::Playlist("a".into()), "Mix");
        assert_eq!(jobs(&[&entry], true, "  Rain  "), [(entry.source.clone(), Dest::Playlist("Rain".into()))]);
    }
}
