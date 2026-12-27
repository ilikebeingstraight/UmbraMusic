//! Song credits, collection notes and a closer look at the artwork.

use std::sync::Arc;

use egui::{Align, Color32, Galley, Id, Rect, Sense, TextureId, Vec2, pos2, vec2};

use super::super::{Action, App, Dialog, SongCredits, fmt_time, widgets};
use super::draw::{self, Horizon};
use super::look::{self, Role};
use super::motion::Feel;
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::{dock, layout};
use crate::model::Track;
use crate::platform;
use crate::theme::{self, icon};

const HEAD: f32 = 76.0;

#[derive(Default)]
pub(super) struct State {
    /// Once dismissed the dialog no longer holds up the next question.
    leaving: Option<Box<Dialog>>,
    shown: Option<Id>,
    zoom: bool,
    pull: f32,
}

pub(super) fn open(app: &App) -> bool {
    matches!(app.dialog, Some(Dialog::SongInfo { .. } | Dialog::Description { .. } | Dialog::AlbumCover(_)))
}

pub(super) fn back(app: &mut App) -> bool {
    if !open(app) {
        return false;
    }
    let state = &mut app.mobile.info;
    if !std::mem::take(&mut state.zoom) {
        state.leaving = app.dialog.take().map(Box::new);
    }
    state.pull = 0.0;
    true
}

/// Measured before the sheet rises. A role, a song title or an entire description can
/// take as many lines as needed. Keep the original reading order for the clipboard.
#[derive(Default)]
struct Body {
    lines: Vec<(Vec2, Arc<Galley>, Color32)>,
    links: Vec<Credit>,
    copy: String,
    high: f32,
    inset: f32,
    retry: bool,
}

struct Credit {
    y: f32,
    height: f32,
    words: Arc<Galley>,
    url: String,
}

impl Credit {
    fn paint(self, pen: &mut Pen, start: egui::Pos2, id: Id, visible: bool) {
        let r = Rect::from_min_size(start + vec2(0.0, self.y), vec2(pen.wide() - 2.0 * M, self.height));
        let hit = r.intersect(pen.ui.clip_rect());
        if !hit.is_positive() {
            return;
        }
        let resp = widgets::named(pen.ui.interact(hit, id, Sense::click()), self.words.text());
        let ink = pen.look.ink2;
        let at = r.left_center() - vec2(0.0, self.words.size().y / 2.0);
        pen.ui.painter().galley(at, self.words, ink);
        let arrow = Icon::Path("M7 17L17 7M7 7H17V17");
        pen.draw_icon(r.right_center() - vec2(14.0, 0.0), arrow, 21.0, ink);
        if visible && resp.clicked() && pen.touch.taps() {
            platform::get().open_url(&self.url);
        }
    }
}

impl Body {
    fn line(&mut self, pen: &Pen, role: Role, text: &str, color: Color32) {
        if text.is_empty() {
            return;
        }
        let width = pen.wide() - 2.0 * M - self.inset;
        let g = widgets::galley_wrapped(pen.ui, text, look::typed(role, pen.look.text).font, color, width, usize::MAX);
        let x = if crate::bidi::rtl_base(text) { width - g.size().x } else { 0.0 };
        let at = vec2(self.inset + x.max(0.0), self.high);
        self.high += g.size().y + 4.0;
        self.lines.push((at, g, color));
    }

    fn field(&mut self, pen: &Pen, title: &str, value: &str) {
        if value.is_empty() {
            return;
        }
        self.high += 18.0;
        self.line(pen, Role::Small, title, pen.look.ink3);
        self.line(pen, Role::Row, value, pen.look.ink);
        self.copy.push_str(&format!("\n\n{title}\n{value}"));
    }

    fn song(pen: &Pen, app: &App, track: &Track, credits: &SongCredits, side: f32) -> Self {
        let l = &pen.look;
        let artist = track.artist_line();
        let mut b = Self { inset: side + 16.0, copy: track.title.clone(), ..Self::default() };
        b.line(pen, Role::Title, &track.title, l.ink);
        b.line(pen, Role::Artist, &artist, l.ink2);
        if !artist.is_empty() {
            b.copy.push_str(&format!("\n{artist}"));
        }
        if let Some(duration) = track.duration {
            let time = fmt_time(duration);
            b.line(pen, Role::Body, &time, l.ink3);
            b.copy.push_str(&format!("\n{time}"));
        }
        b.inset = 0.0;
        b.high = b.high.max(side) + 4.0;
        if let Some(album) = &track.album {
            b.field(pen, tr!("ui-album"), &album.name);
        }
        if let Some(audio) = app.stream_info_for(&track.id) {
            let origin = audio.origin_label();
            let value = audio.full().map(|what| format!("{what}\n{origin}")).unwrap_or(origin);
            b.field(pen, tr!("ui-audio-quality"), &value);
        }
        if !matches!(credits, SongCredits::None) {
            b.high += 22.0;
            b.line(pen, Role::Heading, tr!("phone-play-info-credits"), l.ink);
        }
        match credits {
            SongCredits::None => {}
            SongCredits::Loading => b.line(pen, Role::Body, tr!("ui-loading"), l.ink3),
            SongCredits::Failed => {
                b.line(pen, Role::Body, tr!("dialog-credits-failed"), l.ink2);
                b.retry = true;
            }
            SongCredits::Loaded(list) if list.is_empty() => b.line(pen, Role::Body, tr!("phone-play-no-credits"), l.ink2),
            SongCredits::Loaded(list) => {
                for c in list {
                    b.field(pen, &c.role, &c.names.join("\n"));
                }
            }
        }
        b
    }

    fn notes(pen: &Pen, title: &str, text: &str) -> Self {
        let mut b = Self { copy: text.to_owned(), ..Self::default() };
        b.line(pen, Role::Title, title, pen.look.ink);
        b.high += 14.0;
        let (body, credit) = widgets::split_credit(text);
        b.line(pen, Role::Artist, body, pen.look.ink2);
        if !credit.is_empty() {
            b.high += 12.0;
        }
        for (words, url) in credit {
            if let Some(url) = url {
                let words = if words.is_empty() { url } else { words };
                let font = look::typed(Role::Body, pen.look.text).font;
                let words = widgets::galley_wrapped(pen.ui, words, font, pen.look.ink2, pen.wide() - 2.0 * M - 38.0, usize::MAX);
                let height = (words.size().y + 20.0).max(48.0);
                b.links.push(Credit { y: b.high, height, words, url: url.to_owned() });
                b.high += height;
            } else if words.chars().any(char::is_alphanumeric) {
                b.line(pen, Role::Body, words, pen.look.ink3);
            }
        }
        if text.trim().is_empty() {
            b.line(pen, Role::Body, tr!("phone-play-info-no-notes"), pen.look.ink3);
        }
        b
    }
}

/// The picture grows from the one pressed. Hold on to that version until the larger
/// one arrives, including when a download is the only copy.
fn preview(pen: &mut Pen, id: Id, k: f32, from: Option<Rect>, picture: Option<(TextureId, Rect)>) -> bool {
    let screen = pen.screen;
    let area = Rect::from_min_max(screen.min + vec2(M, pen.top + 52.0), screen.max - vec2(M, pen.bottom + 52.0));
    let side = area.width().min(area.height()).clamp(24.0, 800.0);
    let alpha = if from.is_none() { k } else { 1.0 };
    let from = from.unwrap_or_else(|| Rect::from_center_size(area.center() - vec2(0.0, side * 0.15), Vec2::splat(side * 0.8)));
    let rect = Rect::from_center_size(from.center() + (area.center() - from.center()) * k, Vec2::splat(egui::lerp(from.width()..=side, k)));
    pen.touch.zone(id, screen, 4, Kind::Pull { up: false, down: true });
    let tapped = pen.tap(id.with("dismiss"), screen).tapped;
    let p = pen.ui.painter();
    p.rect_filled(screen, 0.0, theme::with_alpha(Color32::BLACK, k * 0.93));
    if let Some((tex, uv)) = picture {
        p.image(tex, rect, uv, Color32::WHITE.gamma_multiply(alpha));
    } else {
        pen.write(rect.center(), Align::Center, Role::Row, tr!("phone-play-info-no-art"), pen.look.ink2, rect.width());
    }
    pen.draw_icon(pos2(rect.center().x, rect.bottom() + 32.0), Icon::Glyph(icon::X), 22.0, theme::with_alpha(pen.look.ink, k));
    tapped
}

pub(super) fn show(app: &mut App, pen: &mut Pen) {
    let visible = open(app);
    if visible || app.dialog.is_some() {
        app.mobile.info.leaving = None;
    }
    let Some(dialog) = app.dialog.as_ref().or(app.mobile.info.leaving.as_deref()) else { return };
    let ctx = pen.ui.ctx().clone();
    let screen = pen.screen;
    let side = (screen.width() * 0.23).clamp(80.0, 112.0);
    let (key, title, body, track) = match dialog {
        Dialog::SongInfo { track, credits } => (Id::unique(("song", &track.id)), tr!("ui-song-info"), Body::song(pen, app, track, credits, side), Some(track)),
        Dialog::Description { title, text } => (Id::unique(("description", title, text)), tr!("dialog-description"), Body::notes(pen, title, text), None),
        Dialog::AlbumCover(_) => (Id::unique("album"), "", Body::default(), None),
        _ => return,
    };
    let id = Id::unique("m-track-info");
    let roll = id.with("roll");
    let shown = &mut app.mobile.info.shown;
    let zoom = &mut app.mobile.info.zoom;
    let pull = &mut app.mobile.info.pull;
    let space = layout::sheet(dock::room(pen), platform::get().insets().keyboard);
    let len = body.high + if body.retry { 62.0 } else { 0.0 } + space.foot + 12.0;
    let to = (HEAD + len).min(space.most);
    if *shown != Some(key) {
        *shown = Some(key);
        *zoom = false;
        *pull = 0.0;
        pen.touch.nudge(roll, f32::MIN, 0.0);
        pen.touch.kick(id.with("height"), to);
    }
    let high = pen.touch.glide(&ctx, id.with("height"), to, Feel::LINE).max(HEAD + 1.0);
    let mut up = pen.touch.spring(&ctx, id, if visible { 1.0 } else { 0.0 }, 0.0, Feel::LINE).clamp(0.0, 1.0);
    if !visible && up <= 0.0 {
        app.mobile.info = State::default();
        return;
    }
    let mut close = false;
    let album = matches!(dialog, Dialog::AlbumCover(_));
    if let Some(d) = pen.touch.drag(id).filter(|_| visible) {
        let distance = if album { screen.height() / 2.0 } else { high };
        *pull = (*pull + d.by.y).clamp(0.0, distance);
        up = (up - *pull / distance).max(0.0);
        if let Some(v) = d.let_go {
            close = !pen.touch.taken && *pull + 0.2 * v.y > distance * 0.4;
            pen.touch.release(id, up, -v.y / distance);
            *pull = 0.0;
            need(&ctx, Need::Next, "info");
        }
    }
    let px = ((screen.width() - 2.0 * M).min(800.0) * ctx.pixels_per_point()) as u32;
    if let Dialog::AlbumCover(cover) = dialog {
        close |= preview(pen, id, up, None, widgets::cover_texture(&ctx, &cover.thumbs, px));
        if close && visible {
            back(app);
        }
        return;
    }
    let l = pen.look.clone();
    let y = screen.bottom() - up * high;
    let p = pen.ui.painter().clone();
    p.rect_filled(screen, 0.0, theme::with_alpha(Color32::BLACK, up * 0.74));
    pen.touch.zone(id, screen, 3, Kind::Pull { up: false, down: true });
    close |= pen.tap(id.with("outside"), screen).tapped;
    pen.ui.interact(Rect::from_min_max(pos2(screen.left(), y), screen.max), id.with("inside"), Sense::click());
    let small_px = (side * ctx.pixels_per_point()) as u32;
    let small = track.and_then(|t| widgets::song_texture(pen.ui, t, small_px));
    let glow = small.map(|(tex, uv)| (tex, draw::colours(uv), up * 0.75));
    Horizon { y, sag: layout::SAG, track: None, glow, lift: 162.0, line: 1.6, sun: 0.0, ground: l.ground }.paint(&p, screen);
    let mid = y + 39.0;
    close |= pen.icon(id.with("down"), pos2(screen.left() + 30.0, mid), Icon::Glyph(icon::CHEVRON_DOWN), 24.0, l.ink);
    pen.write(pos2(screen.center().x, mid), Align::Center, Role::Row, title, l.ink2, screen.width() - 120.0);
    let copy = !body.copy.trim().is_empty() && pen.icon(id.with("copy"), pos2(screen.right() - 30.0, mid), Icon::Glyph(icon::COPY), 19.0, l.ink);
    let view = Rect::from_min_size(pos2(screen.left(), y + HEAD), vec2(screen.width(), high - HEAD));
    let at = pen.touch.roll(&ctx, roll, view, 3, false, Some(len), 0.0);
    let clip = pen.ui.clip_rect();
    pen.ui.set_clip_rect(view.intersect(clip));
    let start = view.min + vec2(M, -at);
    let pic = Rect::from_min_size(start, Vec2::splat(side));
    if let Some(track) = track {
        widgets::paint_song_cover_px(pen.ui, pic, track, 18.0, small_px);
        if small.is_some() && pen.tap(id.with("zoom"), pic).tapped && visible {
            *zoom = true;
        }
    }
    for (offset, g, color) in body.lines {
        pen.ui.painter().galley(start + offset, g, color);
    }
    for (i, link) in body.links.into_iter().enumerate() {
        link.paint(pen, start, key.with(("credit", i)), visible);
    }
    let retry = body.retry && pen.pill(id.with("retry"), start.x, start.y + body.high + 14.0, tr!("ui-try-again"), false).0;
    pen.ui.set_clip_rect(clip);
    if let Some(t) = track {
        let art = id.with("art");
        let k = pen.touch.spring(&ctx, art, if *zoom { 1.0 } else { 0.0 }, 0.0, Feel::LINE).clamp(0.0, 1.0);
        if k > 0.0 {
            close |= preview(pen, art, k, Some(pic), widgets::song_texture(pen.ui, t, px).or(small));
            if let Some(d) = pen.touch.drag(art) && let Some(v) = d.let_go {
                close |= !pen.touch.taken && d.moved.y + 0.2 * v.y > 80.0;
            }
        }
        if visible && retry {
            pen.acts.push(Action::SongInfo(t.clone()));
        }
    }
    if visible && copy {
        platform::get().copy(&body.copy);
        if !platform::PHONE { app.toast(tr!("phone-play-info-copied")); }
    }
    if visible && close {
        back(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;
    use crate::ui::mobile::nav;

    #[test]
    fn source_and_licence_keep_their_addresses_and_original_copy_text() {
        let app = App::for_tests();
        let mut touch = super::super::touch::Touch::default();
        let text = "Bio\n\nFrom Wikipedia (https://en.wikipedia.org/wiki/Prince_(musician)) under CC (http://creativecommons.org/licenses/by-sa/3.0/legalcode).\n";
        app.ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 640.0));
            let pen = Pen::new(&app, ui, &mut touch, rect, 0.0);
            let b = Body::notes(&pen, "Biography", text);
            assert_eq!(b.copy, text);
            assert_eq!(b.links.len(), 2);
            assert_eq!(b.links[0].url, "https://en.wikipedia.org/wiki/Prince_(musician)");
            assert_eq!(b.links[1].url, "http://creativecommons.org/licenses/by-sa/3.0/legalcode");
            assert!(b.links[0].y + 48.0 <= b.links[1].y);
        }).textures_delta.clear();
    }

    #[test]
    fn signed_out_credits_and_back_leave_the_song_alone() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let song = Track { id: "01234567890".into(), title: "title ".repeat(24), duration: Some(81), ..Default::default() };
        app.play_loose(vec![song.clone()], 0);
        app.set_np_open(true);
        app.apply(Action::SongInfo(song.clone()));
        assert!(app.asked().iter().any(|r| matches!(r, Req::Credits(t) if t.id == song.id)));
        app.frame([360.0, 640.0], 0.1);
        app.dialog = Some(Dialog::SongInfo { track: song, credits: SongCredits::Failed });
        app.frame([360.0, 640.0], 0.2);
        app.mobile.info.zoom = true;
        assert!(nav::back(&mut app, &ctx) && open(&app) && !app.mobile.info.zoom);
        assert!(nav::back(&mut app, &ctx) && !open(&app) && app.np_open);
        assert_eq!(app.current_id(), Some("01234567890"));
    }

    #[test]
    fn long_notes_scroll_and_an_album_preview_can_interrupt_the_exit() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let size = [480.0, 1067.0];
        app.apply(Action::Description("A record".into(), "Words and music\n".repeat(120)));
        for i in 1..=15 {
            app.frame(size, i as f64 / 30.0);
        }
        let id = Id::unique("m-track-info").with("roll");
        assert_eq!(app.mobile.touch.nudge(id, 250.0, size[1]), 250.0);
        assert!(nav::back(&mut app, &ctx));
        app.apply(Action::PreviewAlbumCover(Vec::new()));
        app.frame(size, 0.6);
        assert!(open(&app) && app.mobile.info.leaving.is_none());
        assert!(nav::back(&mut app, &ctx) && app.dialog.is_none());
        for i in 20..=42 {
            app.frame(size, i as f64 / 30.0);
        }
        assert!(app.mobile.info.leaving.is_none());
    }
}
