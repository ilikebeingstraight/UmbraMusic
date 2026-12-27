//! What the pages are put together from: text, buttons, song rows, cards, shelves. Everything
//! stands where its page says, so a list only draws the rows that show.

use std::sync::Arc;

use egui::{Align, Align2, Color32, Galley, Id, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

use super::super::{Action, App, reveal, shell, vector, widgets};
use super::draw;
use super::look::{self, Look, Role};
use super::motion::Feel;
use super::pace::{Need, need};
use super::touch::Touch;
use crate::model::{Card, Target, Thumb, Track};
use crate::platform::Haptic;
use crate::theme;

/// Margin at both sides, and the height of a song's row.
pub const M: f32 = 20.0;
pub const ROW: f32 = 64.0;
/// A card in a shelf, and with its two lines of text.
const CARD: f32 = 148.0;
pub(super) const CARD_H: f32 = CARD + 50.0;
const GAP: f32 = 12.0;
/// A finger down this long asks for the menu.
const HOLD: f64 = 0.42;

const SHARE: &str = "M12 2v13M16 6l-4-4-4 4M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8";
pub const PLAY_NEXT: &str = "M16 5H3M11 12H3M16 19H3M21 11V6M18 9l3-3 3 3";

/// What a page draws with: egui's, the finger, the colours, and what the listener asked for.
pub struct Pen<'a> {
    pub ui: &'a mut Ui,
    pub touch: &'a mut Touch,
    pub look: Arc<Look>,
    pub now: f64,
    pub screen: Rect,
    /// Under Android's bars, at the top and bottom.
    pub top: f32,
    pub bottom: f32,
    /// The page's sides; they move while it slides in.
    pub left: f32,
    pub right: f32,
    /// How far the page has faded in, when it was opened, and when what it shows came.
    pub fade: f32,
    pub since: f64,
    pub came: Option<f64>,
    /// The page wants to be back at its top.
    pub top_wanted: bool,
    /// 0 the page, 1 the player and the tabs, 2 a sheet.
    pub layer: u8,
    song: widgets::PlayingSong,
    playing: bool,
    pub hide_explicit: bool,
    /// Songs that are downloaded say so; needless where all of them are.
    pub mark_here: bool,
    pub acts: Vec<Action>,
    /// The song whose menu was asked for.
    pub menu: Option<Track>,
    pub card_menu: Option<Card>,
}

#[derive(Clone, Copy, Default)]
pub struct Tap {
    pub tapped: bool,
    pub held: bool,
    /// How far it's pressed in, 0 to 1.
    pub press: f32,
}

/// From the icon font, or an outline it hasn't got.
#[derive(Clone, Copy)]
pub enum Icon {
    Glyph(char),
    Path(&'static str),
    /// The heart, full.
    Loved,
}
pub const ICON_SHARE: Icon = Icon::Path(SHARE);

impl Icon {
    /// What a screen reader calls a button with nothing but this on it.
    fn name(self) -> Option<&'static str> {
        use theme::icon::*;
        let Icon::Glyph(glyph) = self else { return matches!(self, Icon::Path(SHARE)).then(|| tr!("ui-share")) };
        Some(match glyph {
            X => tr!("ui-close"),
            CHEVRON_LEFT => tr!("nav-back"),
            SHUFFLE => tr!("ui-shuffle"),
            SETTINGS => tr!("settings-title"),
            SEARCH => tr!("settings-search"),
            TRASH_2 => tr!("ui-remove"),
            DOWNLOAD => tr!("settings-download"),
            LIST_MUSIC => tr!("ui-queue"),
            LIST_PLUS => tr!("ui-add-playlist"),
            LIST_CHECKS => tr!("ui-select-songs"),
            USERS => tr!("nav-listen-together"),
            _ => return None,
        })
    }
}

pub fn play_label(playing: bool) -> &'static str {
    if playing { tr!("ui-pause") } else { tr!("ui-play") }
}

impl<'a> Pen<'a> {
    pub fn new(app: &App, ui: &'a mut Ui, touch: &'a mut Touch, screen: Rect, now: f64) -> Self {
        let i = crate::platform::get().insets();
        let look = look::get(ui.ctx());
        Self {
            ui, touch, look, now, screen,
            top: i.top,
            bottom: i.bottom,
            left: screen.left(),
            right: screen.right(),
            fade: 1.0,
            since: 0.0,
            came: None,
            top_wanted: false,
            layer: 0,
            song: app.playing_song(),
            playing: app.playing(),
            hide_explicit: app.hide_explicit,
            mark_here: true,
            acts: Vec::new(),
            menu: None,
            card_menu: None,
        }
    }

    pub fn wide(&self) -> f32 {
        self.right - self.left
    }

    pub fn shows(&self, t: &Track) -> bool {
        !(self.hide_explicit && t.explicit) && !widgets::song_hidden(self.ui.ctx(), &t.id)
    }

    /// Whether any of `rect` is on the screen.
    pub fn sees(&self, rect: Rect) -> bool {
        rect.intersects(self.screen)
    }

    /// The `i`th thing of a page that just came moves up into its place, one after the other.
    /// How far down it still is; it fades with it, until `settle`.
    pub fn rise(&mut self, i: usize) -> f32 {
        if theme::anim_off() {
            return 0.0;
        }
        let gone = self.now - *self.came.get_or_insert(self.now) - i.min(8) as f64 * 0.035;
        let t = theme::ease_out((gone / theme::secs(0.3)) as f32);
        if t < 1.0 {
            need(self.ui.ctx(), Need::Next, "arriving");
        }
        self.ui.set_opacity(self.fade * t);
        14.0 * (1.0 - t)
    }

    pub fn settle(&mut self) {
        self.ui.set_opacity(self.fade);
    }

    // ---- text

    /// One line, cut short with "…" at `width`.
    pub fn text(&self, role: Role, s: &str, color: Color32, width: f32) -> Arc<Galley> {
        let t = look::typed(role, self.look.text);
        if crate::bidi::has_rtl(s) {
            return widgets::galley(self.ui, s, t.font, color, width);
        }
        let format = egui::TextFormat { extra_letter_spacing: t.track, ..egui::TextFormat::simple(t.font, color) };
        let mut job = egui::text::LayoutJob::single_section(s.replace('\n', " "), format);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(10.0));
        self.ui.fonts_mut(|f| f.layout_job(job))
    }

    /// Writes one line with its middle at `at.y`, and says where it went.
    pub fn write(&self, at: Pos2, align: Align, role: Role, s: &str, color: Color32, width: f32) -> Rect {
        let g = self.text(role, s, color, width);
        let r = Align2([align, Align::Center]).anchor_size(at, g.size());
        self.ui.painter().galley(r.min, g, color);
        r
    }

    /// Up to `rows` lines from `at` down; returns their height.
    pub fn lines(&self, at: Pos2, align: Align, role: Role, s: &str, color: Color32, width: f32, rows: usize) -> f32 {
        let g = widgets::galley_wrapped(self.ui, s, look::typed(role, self.look.text).font, color, width, rows);
        let h = g.size().y;
        let mut y = at.y;
        // Line by line, so that each is centred by itself.
        if align == Align::Center && g.rows.len() > 1 {
            for row in &g.rows {
                let text = row.text();
                let r = self.write(pos2(at.x, y + row.height() / 2.0), align, role, text.trim(), color, width);
                y += r.height();
            }
        } else {
            let r = Align2([align, Align::Min]).anchor_size(at, g.size());
            self.ui.painter().galley(r.min, g, color);
        }
        h
    }

    // ---- pressing

    pub fn tap(&mut self, id: Id, rect: Rect) -> Tap {
        self.press(id, rect, false)
    }

    /// `hold`: a finger that stays asks for a menu.
    pub fn press(&mut self, id: Id, rect: Rect, hold: bool) -> Tap {
        self.control(id, rect, hold, None)
    }

    pub fn button(&mut self, id: Id, rect: Rect, hold: bool, label: &str) -> Tap {
        self.control(id, rect, hold, Some((label, egui::Role::Button, None)))
    }

    pub fn control(&mut self, id: Id, rect: Rect, hold: bool, info: Option<(&str, egui::Role, Option<bool>)>) -> Tap {
        let resp = self.ui.interact(rect.intersect(self.screen), id, Sense::click());
        if let Some((name, role, selected)) = info {
            resp.widget_info(|| match selected {
                Some(on) => egui::WidgetInfo::selected(role, resp.enabled(), on, name),
                None => egui::WidgetInfo::labeled(role, resp.enabled(), name),
            });
        }
        let ctx = self.ui.ctx().clone();
        let (mut held, mut down) = (false, false);
        if resp.is_pointer_button_down_on() && let Some(rest) = self.touch.resting(self.now) {
            // Not at once: a finger that goes on to scroll would flash every row it lands on.
            down = rest > 0.06;
            if !down {
                need(&ctx, Need::In(std::time::Duration::from_millis(30)), "press");
            } else if hold && rest >= HOLD {
                (held, self.touch.spent) = (true, true);
                super::haptic::play(Haptic::Hold);
            } else if hold {
                need(&ctx, Need::In(std::time::Duration::from_secs_f64(HOLD - rest)), "hold");
            }
        }
        let tapped = resp.clicked() && self.touch.taps();
        let at = id.with("press");
        if tapped {
            self.touch.kick(at, 0.9);
        }
        let press = self.touch.spring(&ctx, at, f32::from(u8::from(down)), 0.0, Feel::QUICK).clamp(0.0, 1.0);
        Tap { tapped, held, press }
    }

    pub fn draw_icon(&self, at: Pos2, i: Icon, size: f32, color: Color32) {
        match i {
            Icon::Glyph(g) => widgets::icon_at(self.ui, at, g, size, color),
            Icon::Path(d) => vector::lucide(self.ui, d, at, size, color),
            Icon::Loved => vector::heart(self.ui, at, size, true, color),
        }
    }

    /// An icon in a 48 dp target.
    pub fn icon(&mut self, id: Id, at: Pos2, i: Icon, size: f32, color: Color32) -> bool {
        let t = self.control(id, Rect::from_center_size(at, vec2(48.0, 48.0)), false, i.name().map(|name| (name, egui::Role::Button, None)));
        draw::halo(self.ui.painter(), at, 30.0, 0.5 * t.press);
        self.draw_icon(at, i, size * (1.0 - 0.1 * t.press), color);
        t.tapped
    }

    /// The white round play button.
    pub fn disc(&mut self, id: Id, at: Pos2, r: f32, playing: bool) -> bool {
        let t = self.button(id, Rect::from_center_size(at, egui::Vec2::splat(2.0 * r + 8.0)), false, play_label(playing));
        let p = self.ui.painter().clone();
        draw::halo(&p, at, r * 1.75, if playing { 0.5 } else { 0.32 } + 0.4 * t.press);
        let r = r * (1.0 - 0.06 * t.press);
        let glyph = if let Some(fill) = self.look.control.or_else(|| self.look.light.then_some(self.look.ink)) {
            p.circle_filled(at, r, fill);
            theme::on_fill(fill)
        } else {
            draw::disc(&p, at, r);
            Color32::from_rgb(10, 11, 14)
        };
        self.play_mark(id, at, r * 0.31, playing, glyph);
        t.tapped
    }

    /// One triangle splits down its middle into the two pause bars.
    pub fn play_mark(&mut self, id: Id, at: Pos2, r: f32, playing: bool, color: Color32) {
        let ctx = self.ui.ctx().clone();
        let k = self.touch.glide(&ctx, id.with("mark"), f32::from(u8::from(playing)), Feel::MARK);
        if k <= 0.0 || k >= 1.0 {
            self.play_glyph(at, r, k >= 1.0, color);
            return;
        }
        let r = r * (1.0 + 0.09 * (4.0 * k * (1.0 - k)).max(0.0));
        let between = |a, b| egui::lerp(a..=b, k);
        let soft = r * 0.14;
        let r = r - soft / 2.0;
        let half = |x: f32, h: f32| vec2(r * x, r * h);
        let bar = |a: Vec2, b: Vec2| {
            let points = vec![at + vec2(a.x, -a.y), at + vec2(b.x, -b.y), at + b, at + a];
            let p = self.ui.painter();
            for point in &points {
                p.circle_filled(*point, soft, color);
            }
            p.add(Shape::convex_polygon(points, color, Stroke::new(2.0 * soft, color)));
        };
        let h = between(0.5, 0.8);
        bar(half(between(-0.55, -0.6), between(1.0, 0.8)), half(between(0.25, -0.33), h));
        bar(half(between(0.25, 0.33), h), half(between(1.05, 0.6), (0.8 * k).max(0.001)));
    }

    /// Two bars or a triangle with soft corners, `r` tall each way.
    pub fn play_glyph(&self, at: Pos2, r: f32, playing: bool, color: Color32) {
        if playing {
            widgets::pause_bars(self.ui, at, r, color);
        } else {
            let soft = r * 0.16;
            let r = r - soft / 2.0;
            let corners = vec![at + vec2(-0.55 * r, -r), at + vec2(1.05 * r, 0.0), at + vec2(-0.55 * r, r)];
            for c in &corners {
                self.ui.painter().circle_filled(*c, soft, color);
            }
            self.ui.painter().add(Shape::convex_polygon(corners, color, Stroke::new(2.0 * soft, color)));
        }
    }

    /// The song before or after: the same triangle against a bar.
    pub fn skip(&mut self, id: Id, at: Pos2, r: f32, forward: bool, color: Color32) -> bool {
        let t = self.button(id, Rect::from_center_size(at, vec2(52.0, 56.0)), false, if forward { tr!("ui-next") } else { tr!("ui-previous") });
        draw::halo(self.ui.painter(), at, 30.0, 0.5 * t.press);
        let r = r * (1.0 - 0.1 * t.press);
        let way = if forward { 1.0 } else { -1.0 };
        let soft = r * 0.16;
        let k = r - soft / 2.0;
        let corners = vec![at + vec2(-0.95 * k * way, -k), at + vec2(0.55 * k * way, 0.0), at + vec2(-0.95 * k * way, k)];
        for c in &corners {
            self.ui.painter().circle_filled(*c, soft, color);
        }
        self.ui.painter().add(Shape::convex_polygon(corners, color, Stroke::new(2.0 * soft, color)));
        let bar = Rect::from_center_size(at + vec2(0.92 * r * way, 0.0), vec2(0.30 * r, 2.0 * r + soft));
        self.ui.painter().rect_filled(bar, 0.12 * r, color);
        t.tapped
    }

    /// A box just above the page.
    pub fn raised(&self, rect: Rect, r: f32, press: f32) {
        let fill = theme::lerp_color(self.look.raised, self.look.raised_hi, press);
        self.ui.painter().add(Shape::convex_polygon(widgets::squircle(rect, r), fill, Stroke::new(1.0, self.look.rule)));
    }

    /// A button with a word on it, `x` at its left; returns whether it was tapped, and its width.
    pub fn pill(&mut self, id: Id, x: f32, y: f32, label: &str, filled: bool) -> (bool, f32) {
        self.pill_in(id, x, y, label, filled, self.wide() - 2.0 * M)
    }

    pub fn pill_in(&mut self, id: Id, x: f32, y: f32, label: &str, filled: bool, width: f32) -> (bool, f32) {
        let color = if filled { self.look.canvas } else { self.look.ink };
        let g = self.text(Role::Row, label, color, width - 44.0);
        let rect = Rect::from_min_size(pos2(x, y), vec2(g.size().x + 44.0, 48.0));
        let t = self.button(id, rect, false, label);
        let rect = rect.shrink(1.5 * t.press);
        if filled {
            self.ui.painter().add(Shape::convex_polygon(widgets::squircle(rect, 22.0), theme::lerp_color(self.look.ink, self.look.ink2, t.press), Stroke::NONE));
        } else {
            self.raised(rect, 22.0, t.press);
        }
        self.ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
        (t.tapped, rect.width())
    }

    /// An icon with its word beside it, around `at`: a way to another part of the player.
    pub fn word(&mut self, id: Id, at: Pos2, glyph: char, label: &str) -> bool {
        let g = self.text(Role::Row, label, self.look.ink2, self.wide() * 0.45 - 63.0);
        let wide = g.size().x + 27.0;
        let rect = Rect::from_center_size(at, vec2(wide + 36.0, 48.0));
        let t = self.button(id, rect, false, label);
        self.raised(rect.shrink2(vec2(0.0, 3.0)).shrink(1.5 * t.press), 21.0, t.press);
        let left = at.x - wide / 2.0;
        widgets::icon_at(self.ui, pos2(left + 9.0, at.y), glyph, 18.0, self.look.ink2);
        self.ui.painter().galley(pos2(left + 27.0, at.y - g.size().y / 2.0), g, self.look.ink2);
        t.tapped
    }

    /// Two single lines for the fixed-height rows in Sound and Up Next.
    pub fn switch(&mut self, id: Id, rect: Rect, pad: f32, title: &str, why: &str, on: bool) -> bool {
        let w = rect.width() - 2.0 * pad - 76.0;
        let title = self.text(Role::Row, title, self.look.ink, w);
        let why = self.text(Role::Body, why, self.look.ink3, w);
        self.switch_row(id, rect, pad, title, why, on)
    }

    /// Settings can wrap both labels and size the row to them. Paint the
    /// measured text directly so each label is laid out just once.
    pub(super) fn switch_row(&mut self, id: Id, rect: Rect, pad: f32, title: Arc<Galley>, why: Arc<Galley>, on: bool) -> bool {
        let t = self.control(id, rect, false, Some((title.text(), egui::Role::Switch, Some(on))));
        let look = self.look.clone();
        self.lit(rect, t.press);
        let x = rect.left() + pad;
        let offset = title.size().y + 3.0;
        let top = rect.center().y - (offset + why.size().y) / 2.0;
        self.ui.painter().galley(pos2(x, top), title, look.ink);
        self.ui.painter().galley(pos2(x, top + offset), why, look.ink3);
        let ctx = self.ui.ctx().clone();
        let k = self.touch.glide(&ctx, id.with("on"), f32::from(u8::from(on)), Feel::QUICK);
        let track = Rect::from_center_size(pos2(rect.right() - pad - 24.0, rect.center().y), vec2(48.0, 28.0));
        let c = k.clamp(0.0, 1.0);
        self.ui.painter().rect(track, 14.0, theme::lerp_color(look.raised_hi, look.ink, c), Stroke::new(1.0, theme::lerp_color(look.rule, look.ink, c)), egui::StrokeKind::Inside);
        let knob = pos2(egui::lerp(track.left() + 14.0..=track.right() - 14.0, k), track.center().y);
        self.ui.painter().circle_filled(knob, 9.0 + 1.5 * c + t.press, theme::lerp_color(look.ink3, look.canvas, c));
        if t.tapped {
            super::haptic::play(if on { Haptic::Off } else { Haptic::On });
        }
        t.tapped
    }

    pub fn pill_width(&self, label: &str) -> f32 {
        self.text(Role::Row, label, Color32::WHITE, f32::INFINITY).size().x + 44.0
    }

    // ---- covers

    pub fn cover(&self, rect: Rect, thumbs: &[Thumb], r: f32) {
        widgets::paint_cover(self.ui, rect, thumbs, r, 1.0);
    }

    /// Its hairline, that keeps a dark cover off the page.
    fn edge(&self, rect: Rect, r: f32) {
        self.ui.painter().add(Shape::closed_line(widgets::squircle(rect.shrink(0.5), r), Stroke::new(1.0, Color32::from_white_alpha(16))));
    }

    /// Three bars that stand still: what plays.
    fn bars(&self, at: Pos2, color: Color32) {
        let tall = if self.playing { [9.0, 15.0, 12.0] } else { [5.0, 5.0, 5.0] };
        for (i, h) in tall.into_iter().enumerate() {
            let x = at.x - 7.0 + i as f32 * 5.5;
            self.ui.painter().rect_filled(Rect::from_min_max(pos2(x, at.y + 7.5 - h), pos2(x + 3.5, at.y + 7.5)), 1.2, color);
        }
    }

    // ---- rows

    /// A song over the whole width, with its cover or its number. Its dots and a finger that
    /// stays open its menu; true when it was tapped.
    pub fn song(&mut self, rect: Rect, id: Id, t: &Track, number: Option<usize>) -> bool {
        self.song_row(rect, id, t, number, None)
    }

    pub(super) fn song_row(&mut self, rect: Rect, id: Id, t: &Track, number: Option<usize>, picked: Option<bool>) -> bool {
        if !self.sees(rect) {
            return false;
        }
        let tap = self.button(id, rect, true, &t.title);
        let look = self.look.clone();
        self.lit(rect, tap.press);
        let mid = rect.center().y;
        let on = self.song.is(&t.id);
        let mut x = rect.left() + M;
        match number {
            Some(n) => {
                let at = pos2(x + 8.0, mid);
                if on { self.bars(at, look.ink) } else { self.write(at, Align::Center, Role::Body, &n.to_string(), look.ink3, 40.0); }
                x += 40.0;
            }
            None => {
                let c = Rect::from_min_size(pos2(x, mid - 24.0), vec2(48.0, 48.0));
                widgets::paint_song_cover(self.ui, c, t, 14.0);
                if on {
                    self.ui.painter().add(Shape::convex_polygon(widgets::squircle(c, 14.0), Color32::from_black_alpha(150), Stroke::NONE));
                    self.bars(c.center(), Color32::WHITE);
                }
                x += 62.0;
            }
        }
        let opacity = self.ui.opacity();
        let mut end = super::track_actions::mark(self, t, rect);
        if number.is_some() && let Some(d) = t.duration {
            let r = self.write(pos2(end, mid), Align::Max, Role::Body, &super::super::fmt_time(d), look.ink3, 80.0);
            end = r.left() - 10.0;
        }
        let artist = t.artist_line();
        let here = self.mark_here && crate::downloads::is_listed(t);
        // On an album's page everyone knows whose it is.
        if number.is_some() || artist.is_empty() {
            if here {
                widgets::icon_at(self.ui, pos2(end - 8.0, mid), theme::icon::DOWNLOAD, 13.0, look::ON);
                end -= 22.0;
            }
            self.write(pos2(x, mid), Align::Min, Role::Row, &t.title, look.ink, end - x);
        } else {
            self.write(pos2(x, mid - 10.0), Align::Min, Role::Row, &t.title, look.ink, end - x);
            if here {
                widgets::icon_at(self.ui, pos2(x + 6.0, mid + 11.0), theme::icon::DOWNLOAD, 13.0, look::ON);
                x += 18.0;
            }
            self.write(pos2(x, mid + 11.0), Align::Min, Role::Body, &artist, look.ink3, end - x);
        }
        self.ui.set_opacity(opacity);
        if let Some(on) = picked {
            let at = pos2(rect.right() - 30.0, mid);
            if on {
                self.ui.painter().circle_filled(at, 11.0, look.ink);
                self.draw_icon(at, Icon::Glyph(theme::icon::CHECK), 14.0, look.canvas);
            } else {
                self.ui.painter().circle_stroke(at, 10.0, Stroke::new(1.5, look.ink3));
            }
            return tap.tapped || tap.held;
        }
        let dots = self.dots(id.with("dots"), pos2(rect.right() - 30.0, mid));
        if tap.held || dots {
            self.menu = Some(t.clone());
        }
        tap.tapped && !dots
    }

    /// The glow of a pressed row.
    pub fn lit(&self, rect: Rect, press: f32) {
        if press > 0.0 {
            self.ui.painter().add(Shape::convex_polygon(widgets::squircle(rect.shrink2(vec2(8.0, 1.0)), 18.0), Color32::from_white_alpha((14.0 * press) as u8), Stroke::NONE));
        }
    }

    pub fn dots(&mut self, id: Id, at: Pos2) -> bool {
        let t = self.button(id, Rect::from_center_size(at, vec2(48.0, 56.0)), false, tr!("ui-more-options"));
        for dy in [-5.0, 0.0, 5.0] {
            self.ui.painter().circle_filled(at + vec2(0.0, dy), 1.4, theme::lerp_color(self.look.ink3, self.look.ink, t.press));
        }
        t.tapped
    }

    /// Anything else in a list: a picture, a name and a line under it.
    pub fn entry(&mut self, rect: Rect, id: Id, c: &Card) {
        if !self.sees(rect) {
            return;
        }
        let tap = self.button(id, rect, true, &c.title);
        self.lit(rect, tap.press);
        let side = rect.height() - 16.0;
        let pic = Rect::from_min_size(pos2(rect.left() + M, rect.center().y - side / 2.0), vec2(side, side));
        self.picture(pic, c, 16.0);
        let (x, width) = (pic.right() + 14.0, rect.right() - pic.right() - 14.0 - M);
        let (ink, ink3) = (self.look.ink, self.look.ink3);
        if c.subtitle.is_empty() {
            self.write(pos2(x, rect.center().y), Align::Min, Role::Row, &c.title, ink, width);
        } else {
            self.write(pos2(x, rect.center().y - 10.0), Align::Min, Role::Row, &c.title, ink, width);
            self.write(pos2(x, rect.center().y + 11.0), Align::Min, Role::Body, &c.subtitle, ink3, width);
        }
        self.pressed_card(tap, c);
    }

    pub fn pressed_card(&mut self, tap: Tap, c: &Card) {
        match &c.target {
            Target::Song(t) if tap.held => self.menu = Some(t.clone()),
            Target::Song(t) if tap.tapped => self.play_found(t),
            _ if tap.held => self.card_menu = Some(c.clone()),
            other if tap.tapped => self.acts.push(Action::Open(other.clone())),
            _ => {}
        }
    }

    /// A song by itself: it starts, with others like it after it.
    pub fn play_found(&mut self, t: &Track) {
        if super::podcasts::play_episode(self, t) {
            return;
        }
        let act = super::super::pages::search_play(t, false, &self.song);
        self.acts.push(act);
    }

    // ---- shelves

    /// A shelf's name. `more`: a word at the right to tap.
    pub fn heading(&mut self, y: f32, id: Id, title: &str, over: Option<&str>, more: Option<&str>) -> (f32, bool) {
        let (x, end) = (self.left + M, self.right - M);
        let mut y = y;
        let look = self.look.clone();
        if let Some(over) = over {
            if self.sees(Rect::from_min_max(pos2(x, y), pos2(end, y + 16.0))) {
                self.write(pos2(x, y + 7.0), Align::Min, Role::Small, over, look.ink3, end - x);
            }
            y += 18.0;
        }
        let line = Rect::from_min_max(pos2(x, y), pos2(end, y + 26.0));
        let mut tapped = false;
        if self.sees(line) {
            let mut width = line.width();
            if let Some(more) = more {
                let g = self.text(Role::Body, more, look.ink2, 160.0);
                let r = Align2::RIGHT_CENTER.anchor_size(line.right_center(), g.size());
                let t = self.tap(id.with("more"), r.expand2(vec2(14.0, 14.0)));
                self.ui.painter().galley(r.min, g, look.ink2);
                width = r.left() - x - 12.0;
                tapped = t.tapped;
            }
            self.write(line.left_center(), Align::Min, Role::Heading, title, look.ink, width);
        }
        (y + 40.0, tapped)
    }

    /// `n` things side by side, `step` apart, that move with the finger.
    fn shelf(&mut self, y: f32, id: Id, high: f32, step: f32, n: usize, len: f32, mut one: impl FnMut(&mut Self, usize, f32)) -> f32 {
        let view = Rect::from_min_max(pos2(self.left, y), pos2(self.right, y + high));
        if self.sees(view) {
            let ctx = self.ui.ctx().clone();
            let at = self.touch.roll(&ctx, id, view, self.layer, true, Some(len + 2.0 * M), step);
            let first = ((at - M) / step).floor().max(0.0) as usize;
            for i in first..n {
                let x = self.left + M + i as f32 * step - at;
                if x > self.right {
                    break;
                }
                one(self, i, x);
            }
        }
        view.bottom()
    }

    pub fn cards(&mut self, y: f32, id: Id, cards: &[&Card]) -> f32 {
        self.card_row(y, id, cards.len(), |i| cards[i])
    }

    pub(super) fn card_row<'b>(&mut self, y: f32, id: Id, n: usize, card: impl Fn(usize) -> &'b Card) -> f32 {
        let step = CARD + GAP;
        self.shelf(y, id, CARD_H, step, n, n as f32 * step - GAP, |pen, i, x| {
            let pic = Rect::from_min_size(pos2(x, y), vec2(CARD, CARD));
            pen.shelf_card(id.with(i), pic, card(i), false);
        })
    }

    /// A YouTube Music shelf can mix videos with square covers. Only videos get the
    /// extra width. This shelf scrolls freely because the steps are different.
    pub fn video_cards<'b>(&mut self, y: f32, id: Id, n: usize, card: impl Fn(usize) -> &'b Card) -> f32 {
        let view = Rect::from_min_max(pos2(self.left, y), pos2(self.right, y + CARD_H));
        if !self.sees(view) {
            return view.bottom();
        }
        let video = (CARD * 16.0 / 9.0).min(self.wide() - 2.0 * M);
        let size = |c: &Card| match &c.target {
            Target::Song(t) if t.has_video() => vec2(video, video * 9.0 / 16.0),
            _ => Vec2::splat(CARD),
        };
        let len = (0..n).map(|i| size(card(i)).x + GAP).sum::<f32>() + 2.0 * M - GAP;
        let at = self.touch.roll(self.ui.ctx(), id, view, self.layer, true, Some(len), 0.0);
        let mut x = self.left + M - at;
        for i in 0..n {
            if x > self.right {
                break;
            }
            let c = card(i);
            let size = size(c);
            if x + size.x >= self.left {
                let pic = Rect::from_min_size(pos2(x, y + CARD - size.y), size);
                self.shelf_card(id.with(i), pic, c, size.x != size.y);
            }
            x += size.x + GAP;
        }
        view.bottom()
    }

    fn shelf_card(&mut self, id: Id, pic: Rect, c: &Card, wide: bool) {
        let tap = self.press(id, pic.with_max_y(pic.bottom() + CARD_H - CARD), true);
        let shown = pic.shrink(2.5 * tap.press);
        if wide {
            widgets::paint_cover_wide(self.ui, shown, &c.thumbs, 22.0, 1.0);
        } else {
            self.picture(shown, c, 22.0);
        }
        if !c.round {
            self.edge(shown, 22.0);
        }
        let (at, align) = if c.round { (pic.center().x, Align::Center) } else { (pic.left(), Align::Min) };
        self.write(pos2(at, pic.bottom() + 18.0), align, Role::Row, &c.title, self.look.ink, pic.width());
        self.write(pos2(at, pic.bottom() + 37.0), align, Role::Body, &c.subtitle, self.look.ink3, pic.width());
        self.pressed_card(tap, c);
    }

    /// A card's cover in its own shape.
    pub fn picture(&self, rect: Rect, c: &Card, r: f32) {
        if c.thumbs.is_empty() && matches!(&c.target, Target::Playlist(id) if crate::transfer::listen::liked(id)) {
            self.ui.painter().add(Shape::convex_polygon(widgets::squircle(rect, r), self.look.raised, Stroke::NONE));
            super::super::vector::heart(self.ui, rect.center(), rect.width() * 0.4, true, self.look.ink);
        } else if c.round {
            self.cover_round(rect, &c.thumbs);
        } else {
            self.cover(rect, &c.thumbs, r);
        }
    }

    fn cover_round(&self, rect: Rect, thumbs: &[Thumb]) {
        // A squircle can't be a circle: egui's own corners are.
        let px = (rect.width() * self.ui.ctx().pixels_per_point()) as u32;
        match widgets::cover_texture(self.ui.ctx(), thumbs, px) {
            Some((tex, uv)) => {
                self.ui.painter().add(egui::epaint::RectShape::filled(rect, rect.width() / 2.0, Color32::WHITE).with_texture(tex, uv));
            }
            None => {
                self.ui.painter().circle_filled(rect.center(), rect.width() / 2.0, self.look.raised);
            }
        }
    }

    /// Six covers a page, the first one large, their names on them.
    pub fn tiles<'b>(&mut self, y: f32, id: Id, n: usize, card: impl Fn(usize) -> &'b Card) -> f32 {
        const G: f32 = 8.0;
        let side = self.wide() - 2.0 * M;
        let c = (side - 2.0 * G) / 3.0;
        let big = 2.0 * c + G;
        let pages = n.div_ceil(6);
        self.shelf(y, id, side, side + G, pages, pages as f32 * (side + G) - G, |pen, page, x| {
            for k in 0..6 {
                let place = match k {
                    0 => Rect::from_min_size(pos2(0.0, 0.0), vec2(big, big)),
                    1 | 2 => Rect::from_min_size(pos2(big + G, (k - 1) as f32 * (c + G)), vec2(c, c)),
                    _ => Rect::from_min_size(pos2((k - 3) as f32 * (c + G), big + G), vec2(c, c)),
                };
                let rect = place.translate(vec2(x, y));
                let i = page * 6 + k;
                if i >= n {
                    break;
                }
                let card = card(i);
                let tap = pen.button(id.with((page, k)), rect, true, &card.title);
                pen.tile(rect.shrink(2.0 * tap.press), card, k == 0);
                pen.pressed_card(tap, card);
            }
        })
    }

    fn tile(&self, rect: Rect, c: &Card, big: bool) {
        let r = if big { 32.0 } else { 22.0 };
        self.cover(rect, &c.thumbs, r);
        self.edge(rect, r);
        // YouTube Music's own lists have their name in the picture.
        if matches!(&c.target, Target::Playlist(id) if id.contains("RDCLAK")) {
            return;
        }
        // Most others do too: too much for a small one.
        if !big && matches!(c.target, Target::Playlist(_)) {
            return;
        }
        // The shade its name stands on: nothing in the middle, dark at the bottom edge.
        let pts = widgets::squircle(rect, r);
        let mut m = egui::Mesh::default();
        m.colored_vertex(rect.center() + vec2(0.0, rect.height() * 0.05), Color32::TRANSPARENT);
        for p in &pts {
            let k = draw::smooth(0.5, 1.0, (p.y - rect.top()) / rect.height());
            m.colored_vertex(*p, Color32::from_black_alpha((215.0 * k) as u8));
        }
        let n = pts.len() as u32;
        for i in 0..n {
            m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        self.ui.painter().add(Shape::mesh(m));
        let pad = if big { 16.0 } else { 11.0 };
        let (x, width) = (rect.left() + pad, rect.width() - 2.0 * pad);
        if big {
            self.write(pos2(x, rect.bottom() - 42.0), Align::Min, Role::Heading, &c.title, Color32::WHITE, width);
            self.write(pos2(x, rect.bottom() - 20.0), Align::Min, Role::Body, &c.subtitle, Color32::from_white_alpha(215), width);
        } else {
            self.write(pos2(x, rect.bottom() - 16.0), Align::Min, Role::Small, &c.title, Color32::WHITE, width);
        }
    }

    /// Songs in columns of `rows`, a column to a page with the next one showing.
    pub fn songs(&mut self, y: f32, id: Id, tracks: &[&Track], rows: usize) -> f32 {
        self.song_columns(y, id, tracks.len(), rows, |i| tracks[i])
    }

    pub(super) fn song_columns<'b>(&mut self, y: f32, id: Id, n: usize, rows: usize, song: impl Fn(usize) -> &'b Track) -> f32 {
        let columns = n.div_ceil(rows);
        let one = if columns > 1 { self.wide() - 44.0 } else { self.wide() };
        let high = n.min(rows) as f32 * ROW;
        self.shelf(y, id, high, one, columns, columns as f32 * one - 2.0 * M + if columns > 1 { 44.0 - M } else { 0.0 }, |pen, col, x| {
            for k in 0..rows.min(n - col * rows) {
                let t = song(col * rows + k);
                let rect = Rect::from_min_size(pos2(x - M, y + k as f32 * ROW), vec2(one, ROW));
                if pen.song(rect, id.with((col, k, &t.id)), t, None) {
                    pen.play_found(t);
                }
            }
        })
    }

    // ---- nothing there

    /// Shapes of what's on its way. They breathe for a few seconds, then hold still.
    pub fn waiting(&self, y: f32, rows: usize) -> f32 {
        let end = y + rows as f32 * ROW;
        if y >= self.screen.bottom() || end <= self.screen.top() {
            return end;
        }
        let gone = self.now - self.since;
        let k = if gone < 6.0 && !theme::anim_off() {
            need(self.ui.ctx(), Need::In(std::time::Duration::from_millis(40)), "waiting");
            0.045 + 0.02 * (gone * 3.0).sin() as f32
        } else {
            0.045
        };
        let c = theme::with_alpha(self.look.ink, k);
        for i in 0..rows {
            let mid = y + (i as f32 + 0.5) * ROW;
            let (x, p) = (self.left + M, self.ui.painter());
            widgets::fill_rounded(self.ui, Rect::from_min_size(pos2(x, mid - 24.0), vec2(48.0, 48.0)), 14.0, c);
            let w = self.wide() - 82.0 - M;
            p.rect_filled(Rect::from_min_size(pos2(x + 62.0, mid - 15.0), vec2(w * (0.68 - 0.09 * (i % 3) as f32), 11.0)), 5.5, c);
            p.rect_filled(Rect::from_min_size(pos2(x + 62.0, mid + 5.0), vec2(w * 0.40, 9.0)), 4.5, c);
        }
        y + rows as f32 * ROW
    }

    /// Umbra's fabric over the page, dark where it meets it.
    pub fn folds(&self, area: Rect, k: f32) {
        // It stays inside, whatever is over it.
        let p = &self.ui.painter().with_clip_rect(area.intersect(self.ui.clip_rect()));
        reveal::folds(p, area, 0.0, if self.look.light { 0.07 * k } else { k }, 0.0);
        let none = theme::with_alpha(self.look.canvas, 0.0);
        shell::smooth_vgradient(p, area.with_max_y(area.top() + area.height() * 0.35), self.look.canvas, none);
        shell::smooth_vgradient(p, area.with_min_y(area.bottom() - area.height() * 0.35), none, self.look.canvas);
    }

    /// A box that says what's missing, with the button that brings it. Returns its end.
    pub fn card(&mut self, y: f32, id: Id, title: &str, why: &str, button: &str) -> (f32, bool) {
        let look = self.look.clone();
        let (left, width) = (self.left + M, self.wide() - 2.0 * M);
        let text = widgets::galley_wrapped(self.ui, why, look::typed(Role::Body, look.text).font, look.ink2, width - 40.0, 4);
        let high = 20.0 + 26.0 + 8.0 + text.size().y + 18.0 + 48.0 + 20.0;
        let rect = Rect::from_min_size(pos2(left, y), vec2(width, high));
        if !self.sees(rect) {
            return (rect.bottom(), false);
        }
        self.raised(rect, 28.0, 0.0);
        self.write(pos2(left + 20.0, y + 33.0), Align::Min, Role::Heading, title, look.ink, width - 40.0);
        self.ui.painter().galley(pos2(left + 20.0, y + 54.0), text, look.ink2);
        let tapped = self.pill(id.with("card"), left + 20.0, rect.bottom() - 68.0, button, true).0;
        (rect.bottom(), tapped)
    }

    /// A page with nothing on it from `y` down: a sentence, a reason, a way on.
    pub fn nothing(&mut self, y: f32, id: Id, title: &str, why: &str, button: Option<&str>) -> bool {
        self.nothing_end(y, id, title, why, button).1
    }

    /// Keep a retry or Search button reachable even above a very tall dock.
    pub fn nothing_end(&mut self, y: f32, id: Id, title: &str, why: &str, button: Option<&str>) -> (f32, bool) {
        let area = Rect::from_min_max(pos2(self.left, y), pos2(self.right, (self.screen.bottom() - self.bottom - 90.0).max(y + 200.0)));
        self.folds(area, 0.85);
        let (mid, w) = (area.center(), self.wide() - 80.0);
        let look = self.look.clone();
        let mut y = mid.y - 56.0;
        y += self.lines(pos2(mid.x, y), Align::Center, Role::Title, title, look.ink, w, 2) + 10.0;
        if !why.is_empty() {
            y += self.lines(pos2(mid.x, y), Align::Center, Role::Body, why, look.ink2, w, 3);
        }
        let end = (area.top() + 200.0).max(y);
        let Some(label) = button else { return (end, false) };
        let x = mid.x - self.pill_width(label) / 2.0;
        (end.max(y + 68.0), self.pill(id.with("button"), x, y + 20.0, label, true).0)
    }
}
