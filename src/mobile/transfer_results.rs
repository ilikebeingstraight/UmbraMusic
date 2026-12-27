//! Keep the outcome of every playlist in a batch, including separate lists of
//! unmatched and deliberately skipped songs.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::lists::LIKED_MUSIC;
use super::super::transfer::{self, CompletedTransfer, NotAdded};
use super::super::{Action, App, Page, vector};
use super::look::Role;
use super::parts::{Icon, M, Pen, ROW};
use super::settings;
use crate::model::Target;
use crate::theme::icon;
use crate::transfer::Dest;
use crate::transfer::spotify::Track;

pub fn draw(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    let id = Id::unique("m-transfer-results");
    // The engine collects the final summary at the start of a frame.
    if app.xfer.completed.is_empty() {
        return pen.waiting(y, 2);
    }
    let batch = app.xfer.completed.len() > 1;
    let heading = if batch { tr!("transfer-batch-complete") } else { tr!("transfer-complete") };
    y = pen.heading(y + 8.0, id, heading, None, None).0;
    if pen.pill(id.with("another"), pen.left + M, y, tr!("transfer-another"), false).0 {
        app.transfer.dismiss();
        app.xfer.completed.clear();
        app.xfer.pending.clear();
        app.xfer.picked.clear();
        app.xfer.name_for = None;
        app.mobile.import = Default::default();
        return y + 48.0;
    }
    y += 72.0;
    for (i, result) in app.xfer.completed.iter().enumerate() {
        let id = id.with(i);
        y = summary(pen, y, result);
        if result.dest == Dest::Liked {
            if settings::row(pen, y, id.with("liked"), tr!("transfer-open-liked"), "") {
                pen.acts.push(Action::Open(Target::Playlist(LIKED_MUSIC.to_owned())));
            }
            y += 56.0;
        } else {
            let lists = &result.summary.playlists;
            for (part, key) in lists.iter().enumerate() {
                let label = if lists.len() == 1 { tr!("transfer-open-playlist").to_owned() } else { tr!("transfer-open-playlist-part", part = part + 1) };
                if settings::row(pen, y, id.with(("part", part)), &label, "") {
                    pen.acts.push(Action::Open(Target::Playlist(key.clone())));
                }
                y += 56.0;
            }
        }
        if !result.missed.is_empty() {
            let (end, copy) = pen.heading(y + 14.0, id.with("missing"), tr!("transfer-not-added"), None, Some(tr!("transfer-copy-list")));
            if copy {
                let parts = split(&copy_list(&result.missed));
                if parts.len() == 1 {
                    crate::platform::get().copy(&parts[0]);
                } else {
                    app.mobile.import.copies = Some((i, parts));
                }
            }
            y = end;
            if let Some((at, parts)) = &app.mobile.import.copies && *at == i {
                for (n, part) in parts.iter().enumerate() {
                    let label = tr!("phone-set-safe-copy", current = n + 1, total = parts.len());
                    if settings::row(pen, y, id.with(("copy", n)), &label, "") {
                        crate::platform::get().copy(part);
                    }
                    y += 56.0;
                }
            }
            let height = (ROW + 12.0) * pen.look.text.max(1.0);
            let first = ((pen.screen.top() - y) / height).floor().max(0.0) as usize;
            for (index, (song, why)) in result.missed.iter().enumerate().skip(first) {
                let rect = Rect::from_min_size(pos2(pen.left, y + height * index as f32), vec2(pen.wide(), height));
                if rect.top() > pen.screen.bottom() {
                    break;
                }
                if missed(pen, rect, id.with(("missed", index)), song, *why) {
                    let query = search(song);
                    app.xfer.signed_out_query = Some(query.clone());
                    pen.acts.push(Action::Go(Page::Search(query)));
                }
            }
            y += height * result.missed.len() as f32;
        }
        y += 28.0;
    }
    y
}

fn summary(pen: &Pen, y: f32, result: &CompletedTransfer) -> f32 {
    let sum = &result.summary;
    let liked = result.dest == Dest::Liked;
    let title = match &result.dest {
        Dest::Playlist(name) if !name.is_empty() => name.as_str(),
        Dest::Playlist(_) => &result.name,
        Dest::Liked => tr!("nav-liked-songs"),
    };
    let x = pen.left + M;
    let w = pen.wide() - 2.0 * M;
    let cover = Rect::from_min_size(pos2(x, y), vec2(64.0, 64.0));
    if pen.sees(cover) {
        if liked {
            pen.raised(cover, 16.0, 0.0);
            vector::heart(pen.ui, cover.center(), 28.0, true, pen.look.ink);
        } else {
            pen.cover(cover, &result.cover, 16.0);
        }
    }
    let mut end = y + pen.lines(pos2(x + 78.0, y), Align::Min, Role::Heading, title, pen.look.ink, w - 78.0, 3) + 4.0;
    if title != result.name {
        end += pen.lines(pos2(x + 78.0, end), Align::Min, Role::Body, &result.name, pen.look.ink3, w - 78.0, 2) + 4.0;
    }
    let time = tr!("transfer-finished-time", time = transfer::fmt_secs(sum.elapsed.as_secs()));
    end += pen.lines(pos2(x + 78.0, end), Align::Min, Role::Body, &time, pen.look.ink3, w - 78.0, 2);
    let mut y = end.max(cover.bottom()) + 14.0;
    let missing = result.missed.iter().filter(|(_, why)| *why == NotAdded::Missing).count();
    let counts = [
        (tr!("transfer-matched"), result.matched),
        (if liked { tr!("transfer-liked") } else { tr!("transfer-added") }, sum.added),
        (tr!("transfer-already-liked"), sum.already),
        (tr!("transfer-duplicates"), sum.duplicates),
        (tr!("transfer-skipped-review"), result.missed.len() - missing),
        (tr!("transfer-not-found"), missing),
    ];
    let stats = counts.iter().enumerate().filter(|(i, (_, n))| *i < 2 || *n > 0)
        .map(|(_, (label, n))| tr!("transfer-numbered-label", label = *label, count = n.to_string())).collect::<Vec<_>>().join(" · ");
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, &stats, pen.look.ink2, w, usize::MAX) + 6.0;
    y
}

fn missed(pen: &mut Pen, rect: Rect, id: Id, song: &Track, why: NotAdded) -> bool {
    let tap = pen.tap(id, rect);
    pen.lit(rect, tap.press);
    let (mid, look) = (rect.center().y, pen.look.clone());
    let pic = Rect::from_min_size(pos2(rect.left() + M, mid - 24.0), vec2(48.0, 48.0));
    pen.cover(pic, &transfer::spotify_thumbs(&song.art), 14.0);
    let x = pic.right() + 14.0;
    let w = rect.right() - x - 60.0;
    let why = match why {
        NotAdded::Skipped => tr!("transfer-skipped-review"),
        NotAdded::Missing => tr!("transfer-not-on-youtube"),
    };
    pen.write(pos2(x, mid - 20.0 * look.text), Align::Min, Role::Row, &song.name, look.ink, w);
    pen.write(pos2(x, mid), Align::Min, Role::Body, &song.artist_line(), look.ink2, w);
    pen.write(pos2(x, mid + 19.0 * look.text), Align::Min, Role::Small, why, look.ink3, w);
    pen.draw_icon(pos2(rect.right() - 32.0, mid), Icon::Glyph(icon::SEARCH), 19.0, look.ink2);
    tap.tapped
}

/// Bound even an ASCII list to 128 KiB of UTF-16 text per clipboard call.
const LIMIT: usize = 64 * 1024;

fn split(mut text: &str) -> Vec<String> {
    let mut out = Vec::new();
    while text.len() > LIMIT {
        let mut end = LIMIT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let end = text[..end].rfind('\n').map_or(end, |i| i + 1);
        out.push(text[..end].to_owned());
        text = &text[end..];
    }
    out.push(text.to_owned());
    out
}

fn copy_list(missed: &[(Track, NotAdded)]) -> String {
    missed.iter().map(|(t, _)| format!("{} - {}", t.name, t.artist_line())).collect::<Vec<_>>().join("\n")
}

fn search(song: &Track) -> String {
    format!("{} {}", song.name, song.artist_line()).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_clipboard_parts_reassemble_without_splitting_characters() {
        let list = format!("{}\n", "a".repeat(110)).repeat(11_000);
        let text = list + &"\u{1f3b5}".repeat(LIMIT);
        let parts = split(&text);
        assert!(parts.iter().all(|p| !p.is_empty() && p.len() <= LIMIT));
        assert_eq!(parts.concat(), text);
    }

    fn song(name: &str) -> Track {
        Track { name: name.into(), artists: vec!["One".into(), "Two".into()], local: false, art: None, duration: None, uri: None }
    }

    #[test]
    fn copy_and_search_keep_all_the_artists_and_the_original_order() {
        let missed = [(song("Second"), NotAdded::Skipped), (song("First"), NotAdded::Missing)];
        assert_eq!(copy_list(&missed), "Second - One, Two\nFirst - One, Two");
        assert_eq!(search(&missed[1].0), "First One, Two");
    }
}
