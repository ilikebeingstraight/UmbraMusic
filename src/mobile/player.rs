//! The full player: the cover melting into its own light, the line to seek on, the controls, and
//! what opens from it: the words, and the songs to come. `dock.rs` moves it (`t`: 0 the small
//! player, 1 all the way up; `u`: 0 the player itself, 1 the lyrics, -1 up next) and draws the line.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App, NpTab, fmt_time, nowplaying, queue::Repeat, shell, vector, widgets};
use super::below;
use super::dock::{TRACK, progress};
use super::draw::{self, Sky};
use super::layout::{self, Places};
use super::look::{ON, Role};
use super::motion::Feel;
use super::owner::Kind;
use super::parts::{Icon, M, Pen};
use super::upnext;
use crate::model::{Target, Track};
use crate::platform::Haptic;
use crate::theme::{self, icon};

/// A finger that takes the cover this far aside takes the song with it.
const FAR: f32 = 110.0;

/// What the player keeps of the song on its cover.
#[derive(Default)]
pub struct Covers {
    /// The song drawn last, and its place in the queue.
    shown: Option<(Track, Option<usize>)>,
    /// The one before it while its cover goes, and which way: 1 the next came, -1 the last.
    going: Option<(Track, f32)>,
    /// How far a finger had it when it let the song go.
    swiped: f32,
    pass: f32,
}

impl Covers {
    /// One pass for the mini player, the sleeve and both panels. A skip mid-pass
    /// starts with the more visible sleeve, without queuing an animation.
    pub fn update(&mut self, pen: &mut Pen, song: &Track, at: Option<usize>) {
        let id = Id::unique("m-cover").with("pass");
        if self.shown.as_ref().is_none_or(|(s, _)| s.id != song.id) {
            let was = self.shown.replace((song.clone(), at));
            let from = std::mem::take(&mut self.swiped);
            if let Some((old, i)) = was && !theme::anim_off() {
                let way = if from != 0.0 { from.signum() } else if at < i { -1.0 } else { 1.0 };
                if self.going.is_none() || self.pass >= 0.5 {
                    self.going = Some((old, way));
                    pen.touch.kick(id, from.abs());
                }
            }
        }
        if self.going.is_some() {
            self.pass = pen.touch.spring(pen.ui.ctx(), id, 1.0, 1.0, Feel::PASS).min(1.0);
            if self.pass >= 1.0 {
                self.going = None;
            }
        }
    }

    /// The small sleeve goes dark where the next one passes over it.
    pub fn small(&self, pen: &mut Pen, rect: Rect, song: &Track) {
        let Some((old, way)) = &self.going else {
            widgets::paint_song_cover(pen.ui, rect, song, 14.0);
            return;
        };
        let clip = pen.ui.clip_rect();
        let k = if *way > 0.0 { 1.0 - self.pass } else { self.pass };
        let x = rect.left() + rect.width() * k;
        for (t, side) in [(old, -*way), (song, *way)] {
            pen.ui.set_clip_rect(if side > 0.0 { clip.with_min_x(x) } else { clip.with_max_x(x) });
            widgets::paint_song_cover(pen.ui, rect, t, 14.0);
        }
        pen.ui.set_clip_rect(clip);
        let shade = (0.58 * (1.0 - (2.0 * k - 1.0).abs()) * 255.0) as u8;
        pen.ui.painter().rect_filled(rect, 14.0, egui::Color32::from_black_alpha(shade));
    }
}

/// Over the page and under the line: the page goes dark, the cover's light fills the sky.
pub fn sky(app: &mut App, pen: &mut Pen, line: f32, t: f32, u: f32) {
    let k = draw::smooth(0.0, 0.7, t);
    let (p, ctx) = (pen.ui.painter().clone(), pen.ui.ctx().clone());
    let above = Rect::from_min_max(pen.screen.min, pos2(pen.screen.right(), line + 14.0));
    p.rect_filled(above, 0.0, theme::with_alpha(pen.look.ground, k));
    let shade = k * pen.touch.glide(&ctx, Id::unique("m-shade"), super::backgrounds::shade(app), Feel::SOFT);
    // One song's light turns into the next one's.
    let new = pen.touch.spring(&ctx, Id::unique("m-light"), 1.0, 1.0, Feel::SOFT).clamp(0.0, 1.0);
    if new >= 1.0 {
        app.mobile.light_was = None;
    }
    let light = super::backgrounds::light(app, pen);
    let was = app.mobile.light_was.as_ref().map(|tex| (tex, 1.0 - new));
    for (tex, a) in was.into_iter().chain(app.mobile.light.as_ref().map(|(_, tex)| (tex, new))) {
        light.paint(&p, tex.id(), above, shade * a);
    }
    // Words want it darker, most of all where they've been sung.
    if u > 0.0 {
        let dark = |a: f32| theme::with_alpha(pen.look.ground, a * u * k);
        shell::smooth_vgradient(&p, above, dark(0.72), dark(0.18));
    }
}

/// Over the line: the cover on its way from the small player to the top, and the controls.
pub fn front(app: &mut App, pen: &mut Pen, p: &Places, line: f32, t: f32, u: f32) {
    let Some(song) = app.playing_track().cloned() else { return };
    let aside = cover(app, pen, p, &song, line, t, u);
    let k = draw::smooth(0.30, 0.96, t);
    if k <= 0.0 {
        return;
    }
    times(app, pen, p, line, k, u);
    // From one panel to the other the player between them stays dark.
    let across = app.np_tab != NpTab::Art && app.mobile.panel_was != NpTab::Art && app.np_tab != app.mobile.panel_was;
    let own = if across { 0.0 } else { k * (1.0 - draw::smooth(0.0, 0.62, u.abs())) };
    if own > 0.0 {
        pen.ui.set_opacity(own);
        controls(app, pen, p, &song, line, own, aside);
    }
    let panel = k * draw::smooth(0.34, 1.0, u.abs());
    if panel > 0.0 {
        pen.ui.set_opacity(panel);
        if u > 0.0 { lyrics(app, pen, &song, line) } else { upnext::show(app, pen, &song, line) }
    }
    pen.settle();
}

/// The song a swipe brings: 1 the next, -1 the one before.
pub(super) fn neighbour(app: &App, way: f32) -> Option<&Track> {
    let at = app.queue.neighbour(way > 0.0, &app.hidden_tracks)?;
    app.queue.entries.get(at).map(|e| &e.track)
}

/// The cover, wherever it is between the small player, the top of the screen and the lyrics'
/// head. A swipe, and a song that ends, send a shadow over it with the next cover behind.
/// Returns how far aside its words are, and how much of them shows.
fn cover(app: &mut App, pen: &mut Pen, p: &Places, song: &Track, line: f32, t: f32, u: f32) -> (f32, f32) {
    let (ctx, screen, id) = (pen.ui.ctx().clone(), pen.screen, Id::unique("m-cover"));
    // A finger that takes it aside.
    let high = p.sky.min(line - screen.top() + 14.0);
    let mut aside = 0.0;
    if t >= 1.0 && u == 0.0 {
        let zone = Rect::from_min_max(pos2(screen.left(), pen.top + 56.0), pos2(screen.right(), line - 26.0));
        pen.touch.zone(id, zone, 1, Kind::Swipe);
    }
    if let Some(d) = pen.touch.drag(id) {
        aside = d.moved.x;
        app.mobile.covers.going = None;
        if let Some(v) = d.let_go {
            let (way, far) = (-aside.signum(), aside + v.x * 0.12);
            if !pen.touch.taken && far.abs() > FAR && far.signum() == aside.signum() && neighbour(app, way).is_some() {
                super::haptic::play(Haptic::Past);
                app.mobile.covers.swiped = way * (aside.abs() / screen.width()).min(1.0);
                // Not `prev`, which would start this one again: the cover of the one before is there already.
                if way > 0.0 { app.next() } else if let Some(i) = app.queue.neighbour(false, &app.hidden_tracks) {
                    app.apply(Action::QueueJump(i));
                }
            } else {
                pen.touch.release(id.with("aside"), aside, v.x);
            }
        }
    } else {
        aside += pen.touch.spring(&ctx, id.with("aside"), 0.0, 0.0, Feel::QUICK);
    }
    // The two covers, how far the shadow is over them, and which way it goes.
    let (mut old, mut new, mut way, mut f) = (None, Some(song.clone()), 1.0, 1.0);
    let mut words = (0.0, 1.0);
    if let Some((was, side)) = app.mobile.covers.going.clone() {
        f = app.mobile.covers.pass;
        (old, way) = (Some(was), side);
        words = (way * (1.0 - f) * 60.0, draw::smooth(0.25, 1.0, f));
    } else if aside != 0.0 {
        way = -aside.signum();
        let next = neighbour(app, way).cloned();
        f = aside.abs() / screen.width() * if next.is_some() { 1.0 } else { 0.25 };
        (old, new) = (Some(song.clone()), next);
        words = (aside * 0.5, 1.0 - draw::smooth(0.0, 0.5, f));
    }

    let small = Rect::from_center_size(pos2(screen.left() + M + 23.0, line + layout::SMALL), vec2(46.0, 46.0));
    let large = Rect::from_min_size(screen.min, vec2(screen.width(), high));
    let head = Rect::from_min_size(pos2(screen.left() + M, pen.top + 10.0), vec2(46.0, 46.0));
    let mix = |a: Rect, b: Rect, k: f32| Rect::from_min_max(a.min.lerp(b.min, k), a.max.lerp(b.max, k));
    let rect = mix(small, mix(large, head, draw::smooth(0.0, 1.0, u)), draw::smooth(0.0, 1.0, t));
    let px = (screen.width() * ctx.pixels_per_point()) as u32;
    // A square while it's small, edge to edge and melting once it's up.
    let melt = draw::smooth(0.35, 0.9, t) * (1.0 - draw::smooth(0.0, 0.6, u));
    if melt == 0.0 && app.mobile.covers.going.is_some() {
        app.mobile.covers.small(pen, rect, song);
        return words;
    }
    let band = 0.29 * rect.width();
    // Up next writes over it.
    let tint = 1.0 - (0.40 + 0.28 * app.art_brightness) * (-u).max(0.0);
    for (track, side) in [(old, -way), (new, way)] {
        let Some(track) = track else { continue };
        let Some((tex, uv)) = widgets::song_texture(pen.ui, &track, px) else { continue };
        let uv = Rect::from_center_size(uv.center(), vec2(uv.width(), uv.height() * (rect.height() / rect.width()).min(1.0)));
        if melt <= 0.0 {
            if track.id == song.id {
                let r = 14.0 * (1.0 - t / 0.35).max(draw::smooth(0.6, 1.0, u));
                widgets::paint_squircle_image(pen.ui.painter(), tex, rect, r, uv, egui::Color32::WHITE);
            }
            continue;
        }
        let from = egui::lerp(rect.bottom()..=rect.top() + rect.height() * 0.48, melt);
        let edge = if f < 1.0 {
            let (a, b) = if way > 0.0 { (rect.right() + band, rect.left() - band) } else { (rect.left() - band, rect.right() + band) };
            (egui::lerp(a..=b, f), side, band)
        } else {
            (0.0, 0.0, 1.0)
        };
        draw::sky(pen.ui.painter(), Sky { tex, uv, rect, tint, solid: 1.0, melt: (from, rect.bottom() + 0.5), shade: ((0.5 + 0.38 * app.art_brightness) * melt, 150.0), edge });
    }
    super::art_options::cover(app, pen, song, rect, t, u, f);
    super::video_surface::cover(app, pen, rect, t, u, f);
    // The next one's is here before the finger asks for it.
    if t >= 1.0 && let Some(next) = neighbour(app, 1.0) {
        widgets::song_texture(pen.ui, next, px);
    }
    words
}

/// How far the song is and how long, under the line's ends.
fn times(app: &mut App, pen: &mut Pen, p: &Places, line: f32, k: f32, u: f32) {
    let look = pen.look.clone();
    let (left, right) = (pen.left + TRACK, pen.right - TRACK);
    let (at, total) = progress(app);
    let k = k * (1.0 - draw::smooth(0.0, 0.5, -u));
    if k > 0.0 {
        pen.ui.set_opacity(k);
        let y = line + egui::lerp(p.times - p.player..=34.0, u.max(0.0));
        pen.write(pos2(left, y), Align::Min, Role::Small, &fmt_time(at as u32), look.ink2, 80.0);
        super::play_options::end(app, pen, right, y, at, total);
    }
}

/// The song before, play or pause, the next song.
fn transport(app: &mut App, pen: &mut Pen, id: Id, mid: egui::Pos2, r: f32, step: f32) {
    let ink = pen.look.ink;
    if pen.disc(id.with("play"), mid, r, app.playing() || app.buffering) {
        super::haptic::play(Haptic::On);
        super::dock::toggle(app);
    }
    if app.buffering {
        super::dock::ring(pen, mid, r + 8.0);
    }
    if pen.skip(id.with("prev"), mid - vec2(step, 0.0), r * 0.31, false, ink) {
        app.prev();
    }
    if pen.skip(id.with("next"), mid + vec2(step, 0.0), r * 0.31, true, ink) {
        app.next();
    }
}

fn controls(app: &mut App, pen: &mut Pen, p: &Places, song: &Track, line: f32, k: f32, (aside, shown): (f32, f32)) {
    let id = Id::unique("m-player");
    let (look, top) = (pen.look.clone(), pen.screen.top());
    let (left, right) = (pen.left + TRACK, pen.right - TRACK);
    // Everything goes with the line, but for the head.
    let by = line - (top + p.player);
    let y = pen.top + 28.0;
    let (close, share) = (pos2(pen.left + 32.0, y), pos2(pen.right - 32.0, y));
    // Both marks have to read on a white sleeve too.
    for at in [close, share] {
        pen.ui.painter().circle_filled(at, 19.0, egui::Color32::from_black_alpha(75));
    }
    if pen.icon(id.with("close"), close, Icon::Glyph(icon::CHEVRON_DOWN), 26.0, look.ink) {
        app.set_np_open(false);
    }
    if !p.compact && let Some((label, name, target)) = app.playing_from() {
        let w = pen.wide() - 116.0;
        let mid = pen.screen.center().x;
        pen.write(pos2(mid, y - 10.0), Align::Center, Role::Label, label, look.ink2, w);
        pen.write(pos2(mid, y + 9.0), Align::Center, Role::Body, &name, look.ink, w);
        if pen.tap(id.with("from"), Rect::from_center_size(pos2(mid, y), vec2(w, 48.0))).tapped {
            pen.acts.push(Action::Open(target));
        }
    }
    if pen.icon(id.with("share"), share, super::parts::ICON_SHARE, 21.0, look.ink) {
        pen.acts.push(Action::Share(Target::Song(song.clone())));
    }

    // The time over the finger takes their place while it seeks.
    let ctx = pen.ui.ctx().clone();
    let names = 1.0 - 0.85 * pen.touch.spring(&ctx, id.with("names"), if app.seek_drag.is_some() { 1.0 } else { 0.0 }, 0.0, Feel::QUICK).clamp(0.0, 1.0);
    let heart = if p.compact { pos2(right - 54.0, y) } else { pos2(right - 8.0, top + p.title + by) };
    let text_left = if p.compact { left + 34.0 } else { left };
    let (x, width) = (text_left + aside, heart.x - text_left - 40.0);
    let whole = pen.ui.clip_rect();
    pen.ui.set_clip_rect(whole.with_max_x(heart.x - 26.0));
    pen.ui.set_opacity(k * shown * names);
    let title = pen.text(Role::Song, &song.title, look.ink, f32::INFINITY);
    let g = if p.compact {
        pen.text(Role::Heading, &song.title, look.ink, width)
    } else if p.title - 76.0 < pen.top + 56.0 {
        pen.text(Role::Title, &song.title, look.ink, width)
    } else if title.size().x <= width {
        title
    } else {
        // Anchor the second line in the same place as a short title.
        let font = super::look::typed(Role::Title, look.text).font;
        widgets::galley_wrapped(pen.ui, &song.title, font, look.ink, width, 2)
    };
    let title_mid = top + p.title + by;
    let title_y = title_mid - (g.size().y / 2.0).max(g.size().y - 21.0);
    pen.ui.painter().galley(pos2(x, title_y), g, look.ink);
    let artist_y = top + p.artist + by;
    let half = if p.compact { 13.0 } else { 24.0 };
    let target = |y| Rect::from_min_size(pos2(text_left, y - half), vec2(width, 2.0 * half));
    if let Some(album) = widgets::go_to_album(song, None) && pen.tap(id.with("album"), target(title_mid).with_min_y(title_y.min(title_mid - half))).tapped {
        pen.acts.push(Action::Open(Target::Album(album)));
    }
    pen.write(pos2(x, artist_y), Align::Min, Role::Artist, &song.artist_line(), look.ink2, width);
    if let Some(artist) = song.first_artist_id() && pen.tap(id.with("artist"), target(artist_y)).tapped {
        pen.acts.push(Action::Open(Target::Artist(artist.to_owned())));
    }
    pen.ui.set_clip_rect(whole);
    pen.ui.set_opacity(k);
    let liked = app.heard_liked();
    let tap = super::track_actions::heart(app, pen, id.with("like"), heart, liked);
    let fill = pen.touch.glide(&ctx, id.with("heart"), f32::from(u8::from(liked)), Feel::MARK).clamp(0.0, 1.0);
    let size = 28.0 * (1.0 - 0.12 * tap.press + 0.6 * fill * (1.0 - fill));
    vector::heart(pen.ui, heart, size, false, look.ink);
    if fill > 0.0 {
        vector::heart(pen.ui, heart, size * fill, true, look.ink);
    }
    if tap.tapped {
        super::haptic::play(Haptic::Confirm);
        pen.acts.extend(app.heard_like_action(!liked));
    }

    super::track_actions::dislike(app, pen, id.with("dislike"), pos2(heart.x, artist_y));
    let mid = pos2(pen.screen.center().x, top + p.transport + by);
    let step = ((right - left) * 0.235).max(p.disc + 30.0).min(pen.wide() / 2.0 - 74.0);
    transport(app, pen, id, mid, p.disc.min(step - 30.0).max(20.0), step);
    let edge = (pen.wide() / 2.0 - step - 50.0).min(TRACK + 10.0);
    let on = |pen: &Pen, at: egui::Pos2| {
        pen.ui.painter().circle_filled(at + vec2(0.0, 21.0), 2.0, ON);
    };
    let (shuffled, at) = (app.queue.shuffled(), pos2(pen.left + edge, mid.y));
    if pen.icon(id.with("shuffle"), at, Icon::Glyph(icon::SHUFFLE), 23.0, if shuffled { look.ink } else { look.ink3 }) {
        super::haptic::play(if shuffled { Haptic::Off } else { Haptic::On });
        app.toggle_shuffle();
    }
    if shuffled {
        on(pen, at);
    }
    let (repeat, at) = (app.queue.repeat, pos2(pen.right - edge, mid.y));
    let glyph = if repeat == Repeat::One { icon::REPEAT_1 } else { icon::REPEAT };
    let button = pen.press(id.with("repeat"), Rect::from_center_size(at, vec2(48.0, 48.0)), !app.jam.guest());
    draw::halo(pen.ui.painter(), at, 30.0, 0.5 * button.press);
    pen.draw_icon(at, Icon::Glyph(glyph), 23.0 * (1.0 - 0.1 * button.press), if repeat == Repeat::Off { look.ink3 } else { look.ink });
    if button.held {
        super::listening::open(app, super::listening::Page::Repeat);
    } else if button.tapped {
        super::haptic::play(if repeat == Repeat::One { Haptic::Off } else { Haptic::On });
        if app.jam.guest() {
            app.toast(tr!("jam-host-only-queue"));
        } else {
            app.queue.repeat = repeat.next();
        }
    }
    if repeat != Repeat::Off {
        on(pen, at);
    }
    below::show(app, pen, p, song, by, k);
}

/// The words, in the sky over a line that has gone down for them.
fn lyrics(app: &mut App, pen: &mut Pen, song: &Track, line: f32) {
    let (id, look) = (Id::unique("m-lyrics"), pen.look.clone());
    let y = pen.top + 33.0;
    let (x, w) = (pen.left + M + 60.0, pen.wide() - 2.0 * M - 148.0);
    if pen.icon(id.with("options"), pos2(pen.right - 76.0, y), Icon::Glyph(icon::SETTINGS), 21.0, look.ink) {
        super::listening::open(app, super::listening::Page::Lyrics);
    }
    pen.write(pos2(x, y - 10.0), Align::Min, Role::Row, &song.title, look.ink, w);
    pen.write(pos2(x, y + 11.0), Align::Min, Role::Body, &song.artist_line(), look.ink2, w);
    if pen.dots(id.with("dots"), pos2(pen.right - 28.0, y)) {
        pen.menu = Some(song.clone());
    }
    let area = Rect::from_min_max(pos2(pen.left + 12.0, pen.top + layout::LYRICS_HEAD), pos2(pen.right - 12.0, line - 24.0));
    // Nothing but a break counts as no words, as on the PC.
    let only_breaks = app.lyric_prefs.style(app.look()).hide_instrumental_only && app.lyric_choice().is_some_and(|l| l.lines.iter().all(|x| x.instrumental));
    if app.shown_video().is_some() {
        super::video_controls::lyrics(app, pen, area);
    } else if app.lyrics.is_none() || app.no_lyrics() || only_breaks {
        let text = if app.lyrics.is_none() { tr!("player-loading-lyrics") } else { tr!("player-no-lyrics") };
        pen.lines(pos2(area.center().x, area.center().y - 14.0), Align::Center, Role::Heading, text, look.ink2, area.width() - 60.0, 2);
        if app.lyrics.is_some() {
            let label = tr!("phone-play-edit-title");
            if pen.pill(id.with("edit"), area.center().x - pen.pill_width(label) / 2.0, area.center().y + 40.0, label, false).0 {
                super::listening::open(app, super::listening::Page::Edit);
            }
        } else {
            pen.touch.zone(id, area, 1, Kind::Handle);
        }
    } else {
        // Theirs altogether: they scroll by the finger and a tap jumps to a line.
        pen.touch.zone(id, area, 1, Kind::Handle);
        let mut ui = pen.ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(area));
        ui.set_clip_rect(area);
        // Without times they're plain text, that needs the margin the others have of their own.
        let plain = app.lyric_choice().is_some_and(|l| l.sync == crate::lyrics::Sync::None);
        nowplaying::lyrics_panel(app, &mut ui, if plain { area.shrink2(vec2(8.0, 0.0)) } else { area }, pen.now, false);
    }
    let mid = pos2(pen.screen.center().x, line + if super::dock::places(pen).compact { 60.0 } else { layout::LYRICS_PLAY });
    let step = (pen.wide() / 2.0 - 74.0).min(68.0);
    let edge = (pen.wide() / 2.0 - step - 50.0).min(TRACK + 8.0);
    transport(app, pen, id, mid, 29.0, step);
    if pen.icon(id.with("close"), pos2(pen.left + edge, mid.y + 8.0), Icon::Glyph(icon::CHEVRON_DOWN), 24.0, look.ink2) {
        app.np_tab = NpTab::Art;
    }
    if pen.icon(id.with("queue"), pos2(pen.right - edge, mid.y + 8.0), Icon::Glyph(icon::LIST_MUSIC), 21.0, look.ink2) {
        app.np_tab = NpTab::UpNext;
    }
}
