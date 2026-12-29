//! Pick a source for the recording playing now, or change the order for all songs.

use egui::{Align, Id, Rect, Sense, pos2, vec2};

use super::super::{App, nowplaying, widgets};
use super::listening::Page;
use super::look::Role;
use super::motion::Feel;
use super::owner::{Kind, SLOP};
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::haptic;
use crate::lyrics::Provider;
use crate::platform::Haptic;
use crate::theme::icon;

const ROW: f32 = 68.0;

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-lyric-sources");
    let y = current(app, pen, y, id.with("song"));
    let y = pen.heading(y + 8.0, id, tr!("phone-play-sources-order"), None, None).0;
    let y = note(pen, y - 5.0, tr!("phone-play-sources-order-why"));
    let end = priority(app, pen, y + 10.0, id.with("order"));
    note(pen, end + 12.0, tr!("settings-netease-source-desc"))
}

fn note(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink3, pen.wide() - 2.0 * M, usize::MAX)
}

fn current(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let Some(track) = app.playing_track() else { return y };
    let l = pen.look.clone();
    let pic = Rect::from_min_size(pos2(pen.left + M, y + 4.0), vec2(56.0, 56.0));
    widgets::paint_song_cover(pen.ui, pic, track, 14.0);
    let x = pic.right() + 14.0;
    pen.write(pos2(x, pic.center().y - 11.0), Align::Min, Role::Row, &track.title, l.ink, pen.right - M - x);
    pen.write(pos2(x, pic.center().y + 12.0), Align::Min, Role::Body, &track.artist_line(), l.ink3, pen.right - M - x);
    let y = pic.bottom() + 16.0;
    let Some((song, set)) = app.lyrics.as_ref().filter(|(song, _)| *song == track.id) else {
        if app.lyrics_ask.waiting() {
            app.ask_lyrics_now(track.clone());
        }
        return note(pen, y, tr!("player-loading-lyrics")) + 20.0;
    };
    let mut available = app.lyric_prefs.available(set);
    let shown = app.lyric_choice().map(|l| l.provider);
    // A manually picked source still shows when its provider has since been disabled.
    if available.is_empty() && let Some(p) = shown {
        available.push(p);
    }
    if available.is_empty() {
        let empty = set.sources.is_empty();
        let y = note(pen, y, if empty { tr!("player-no-lyrics") } else { tr!("phone-play-sources-disabled") });
        if empty && !app.offline {
            if pen.pill(id.with("retry"), pen.left + M, y + 12.0, tr!("ui-try-again"), false).0 {
                let track = track.clone();
                app.lyrics = None;
                app.ask_lyrics_now(track);
            }
            return y + 82.0;
        }
        return y + 20.0;
    }
    let pinned = app.lyric_prefs.pins.contains_key(song);
    let reset = pinned.then(|| tr!("phone-play-sources-auto"));
    let (mut y, clear) = pen.heading(y + 4.0, id, tr!("phone-play-sources-this"), None, reset);
    let mut picked = None;
    for p in available {
        let row = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 60.0));
        y += 64.0;
        if !pen.sees(row) {
            continue;
        }
        let active = Some(p) == shown;
        let tap = pen.tap(id.with((song, p)), row);
        if active || tap.press > 0.0 {
            pen.raised(row, 20.0, tap.press);
        }
        let mid = row.center().y;
        let left = row.left() + 34.0;
        pen.ui.painter().circle_filled(pos2(row.left() + 17.0, mid), 4.0, nowplaying::sync_color(p.sync()));
        pen.write(pos2(left, mid - 11.0), Align::Min, Role::Row, p.name(), l.ink, row.width() - 80.0);
        pen.write(pos2(left, mid + 11.0), Align::Min, Role::Small, nowplaying::sync_label(p.sync()), l.ink3, row.width() - 80.0);
        if active {
            pen.draw_icon(pos2(row.right() - 25.0, mid), Icon::Glyph(icon::CHECK), 20.0, l.ink);
        }
        if tap.tapped && !active {
            picked = Some(p);
        }
    }
    if clear || picked.is_some() {
        if let Some(p) = picked {
            app.lyric_prefs.pick(song, set, p);
        } else {
            app.lyric_prefs.pins.remove(song);
            app.lyric_prefs.share();
        }
        crate::downloads::lyrics_picked(song);
        app.lyric_view.reset();
        haptic::play(Haptic::Confirm);
    }
    y + 18.0
}

/// Other rows make room as the finger passes, without committing before release.
fn place(i: usize, from: usize, to: usize) -> usize {
    if i == from { to } else if from < i && i <= to { i - 1 } else if to <= i && i < from { i + 1 } else { i }
}

fn adjacent(i: usize, n: usize, up: bool) -> Option<usize> {
    if up { i.checked_sub(1) } else { (i + 1 < n).then_some(i + 1) }
}

/// Keep the provider's name and the same handle. In place of the switch there are
/// two 48 dp targets, so ordering needs neither a held finger nor a precise drop.
fn arrows(pen: &mut Pen, id: Id, r: Rect, p: Provider, i: usize, n: usize) -> Option<usize> {
    let l = pen.look.clone();
    let x = r.right() - 54.0;
    let mid = r.center().y;
    let width = x - 104.0 - r.left() - M;
    pen.write(pos2(r.left() + M, mid - 11.0), Align::Min, Role::Row, p.name(), l.ink, width);
    pen.write(pos2(r.left() + M, mid + 12.0), Align::Min, Role::Body, nowplaying::sync_label(p.sync()), l.ink3, width);
    for (up, at, glyph) in [(true, x - 72.0, icon::CHEVRON_UP), (false, x - 24.0, icon::CHEVRON_DOWN)] {
        let to = adjacent(i, n, up);
        let at = pos2(at, mid);
        let target = Rect::from_center_size(at, vec2(48.0, 48.0));
        let label = if up { tr!("phone-play-sources-up", name = p.name()) } else { tr!("phone-play-sources-down", name = p.name()) };
        let resp = pen.ui.interact(target, id.with(up), if to.is_some() { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, to.is_some(), &label));
        let k = pen.touch.glide(pen.ui.ctx(), id.with(("press", up)), if resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, Feel::QUICK);
        pen.ui.painter().circle_filled(at, 19.0 - 2.0 * k, l.raised_hi);
        pen.draw_icon(at, Icon::Glyph(glyph), 22.0, if to.is_some() { l.ink } else { l.rule });
        if to.is_some() && resp.clicked() && pen.touch.taps() {
            return to;
        }
    }
    None
}

fn priority(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let ctx = pen.ui.ctx().clone();
    let view = pen.ui.clip_rect();
    let order = &app.lyric_prefs.order;
    let n = order.len();
    let grip = |p: Provider| id.with(("handle", p));
    let edit = id.with("buttons");
    let mut editing = ctx.data(|d| d.get_temp::<Provider>(edit));
    let (left, wide) = (pen.left, pen.wide());
    let row = |top: f32| Rect::from_min_size(pos2(left, y + top), vec2(wide, ROW));
    let mut held = None;
    let mut drop = None;
    if let Some((i, d)) = order.iter().enumerate().find_map(|(i, (p, _))| pen.touch.drag(grip(*p)).map(|d| (i, d)))
        && (d.moved.length() > SLOP || ctx.data(|data| data.get_temp::<(f32, usize)>(id.with("lift"))).is_some())
    {
        editing = None;
        ctx.data_mut(|d| d.remove::<Provider>(edit));
        let data = id.with("lift");
        let (offset, was) = ctx.data(|d| d.get_temp::<(f32, usize)>(data)).unwrap_or_else(|| {
            haptic::play(Haptic::Lift);
            (d.at.y - d.moved.y - y - ROW * i as f32, i)
        });
        let top = (d.at.y - offset - y).clamp(-8.0, (n - 1) as f32 * ROW + 8.0);
        let over = (top / ROW).round() as usize;
        held = Some((i, over, top));
        if over != was {
            haptic::play(Haptic::Step);
        }
        if d.let_go.is_some() {
            if !pen.touch.taken && over != i {
                drop = Some((i, over));
            }
            ctx.data_mut(|d| d.remove::<(f32, usize)>(data));
            need(&ctx, Need::Next, "source dropped");
        } else {
            ctx.data_mut(|d| d.insert_temp(data, (offset, over)));
            let past = (d.at.y - view.bottom() + pen.bottom + 50.0).max(0.0) - (view.top() + 50.0 - d.at.y).max(0.0);
            if past != 0.0 {
                let roll = Id::unique("m-listening").with(Page::Sources);
                let before = pen.touch.scrolled(roll);
                let step = past.clamp(-60.0, 60.0) * 12.0 * ctx.input(|i| i.stable_dt.min(0.1));
                if pen.touch.nudge(roll, step, view.height()) != before {
                    need(&ctx, Need::Next, "source order");
                }
            }
        }
    } else {
        ctx.data_mut(|d| d.remove::<(f32, usize)>(id.with("lift")));
    }
    let mut toggle = None;
    for (i, &(p, enabled)) in order.iter().enumerate() {
        let target = held.map_or(i, |(from, to, _)| place(i, from, to));
        if let Some((from, _, top)) = held && i == from {
            pen.touch.kick(id.with(p), top);
            continue;
        }
        let top = pen.touch.glide(&ctx, id.with(p), target as f32 * ROW, Feel::LINE);
        let r = row(top);
        if r.intersects(view) {
            let handle = r.with_min_x(r.right() - 54.0).intersect(view);
            let shown = editing == Some(p);
            if !shown {
                pen.touch.zone(grip(p), handle, pen.layer, Kind::Handle);
            }
            let label = if shown { tr!("ui-done").to_owned() } else { tr!("phone-play-sources-move", name = p.name()) };
            let tap = widgets::named(pen.ui.interact(handle, grip(p), Sense::click()), &label);
            // Handle owns a finger immediately, before the usual tap recognizer.
            if tap.clicked() && !pen.touch.taken && held.is_none() && (!shown || pen.touch.taps()) {
                ctx.data_mut(|d| if shown { d.remove::<Provider>(edit) } else { d.insert_temp(edit, p); });
                need(&ctx, Need::Next, "source arrows");
                haptic::play(Haptic::Step);
            }
            if shown {
                pen.draw_icon(handle.center(), Icon::Glyph(icon::X), 18.0, pen.look.ink2);
                if let Some(to) = arrows(pen, id.with(p), r, p, i, n) {
                    drop = Some((i, to));
                    haptic::play(Haptic::Step);
                    let r = row(to as f32 * ROW);
                    let dy = (r.bottom() - view.bottom() + pen.bottom).max(0.0) + (r.top() - view.top()).min(0.0);
                    pen.touch.nudge(Id::unique("m-listening").with(Page::Sources), dy, view.height());
                    need(&ctx, Need::Next, "source moved");
                }
            } else if provider(pen, id.with(p), r, p, enabled) {
                toggle = Some(i);
            }
        }
    }
    if let Some((i, _, top)) = held {
        let (p, enabled) = order[i];
        let r = row(top);
        pen.raised(r.shrink2(vec2(6.0, 0.0)), 20.0, 0.65);
        provider(pen, id.with(p), r, p, enabled);
    }
    if let Some((from, to)) = drop {
        let entry = app.lyric_prefs.order.remove(from);
        app.lyric_prefs.order.insert(to, entry);
    }
    if let Some(i) = toggle {
        let (p, on) = &mut app.lyric_prefs.order[i];
        *on = !*on;
        let fetch = *on && p.is_netease();
        app.lyric_prefs.share();
        if fetch && let Some(track) = app.playing_track().cloned() {
            app.ask_lyrics_now(track);
        }
    } else if drop.is_some() {
        app.lyric_prefs.share();
    }
    if toggle.is_some() || drop.is_some() {
        app.lyric_view.reset();
    }
    y + n as f32 * ROW
}

fn provider(pen: &mut Pen, id: Id, r: Rect, p: Provider, on: bool) -> bool {
    let x = r.right() - 34.0;
    for d in [-5.0, 0.0, 5.0] {
        pen.ui.painter().line_segment([pos2(x - 9.0, r.center().y + d), pos2(x + 9.0, r.center().y + d)], egui::Stroke::new(1.7, pen.look.ink3));
    }
    pen.switch(id, r.with_max_x(r.right() - 54.0), M, p.name(), nowplaying::sync_label(p.sync()), on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::{LyricsSet, from_local_file};

    #[test]
    fn taps_reach_every_priority_without_wrapping() {
        let n = Provider::ALL.len();
        for i in 0..n {
            assert_eq!(adjacent(i, n, true), (0..i).next_back());
            assert_eq!(adjacent(i, n, false), (i + 1..n).next());
        }
    }

    #[test]
    fn held_providers_show_exactly_the_order_the_drop_will_save() {
        let n = Provider::ALL.len();
        for from in 0..n {
            for to in 0..n {
                let mut expected = (0..n).collect::<Vec<_>>();
                let item = expected.remove(from);
                expected.insert(to, item);
                for (i, original) in expected.into_iter().enumerate() {
                    assert_eq!(place(original, from, to), i);
                }
            }
        }
    }

    #[test]
    fn source_page_opens_without_a_song_and_with_downloaded_lyrics() {
        let mut app = App::for_tests();
        super::super::listening::open(&mut app, Page::Sources);
        app.frame([360.0, 640.0], 0.1);
        app.play_loose(vec![crate::model::Track { id: "local".into(), ..Default::default() }], 0);
        let text = from_local_file("One line\nTwo lines", 30_000).unwrap();
        app.lyrics = Some(("local".into(), LyricsSet { sources: vec![text], ..Default::default() }));
        app.frame([480.0, 1067.0], 0.2);
        assert_eq!(app.lyric_choice().unwrap().provider, Provider::LocalPlain);
    }
}
