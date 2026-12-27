//! Listening controls can open over the player or Settings. Keep the queue, song sheet
//! and scroll position where they were when the listener goes back.

use egui::{Align, Id, Rect, Sense, pos2, vec2};

use super::super::App;
use super::look::Role;
use super::motion::Feel;
use super::owner::Kind;
use super::parts::{Icon, M, Pen};
use super::{queue_options, settings};
use crate::theme::{self, icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Video,
    Background,
    Motion,
    Text,
    Edit,
    Repeat,
    Art,
    Type,
    Timing,
    Lyrics,
    Sources,
    Languages,
    TranslateInto,
    SkipLanguages,
    Playback,
    Queue,
    Effects,
    Ratings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Queue => tr!("phone-play-queue-options"),
            Self::Video => tr!("settings-music-videos"),
            Self::Background => tr!("phone-play-bg-title"),
            Self::Motion => tr!("phone-play-motion-title"),
            Self::Text => tr!("phone-play-motion-text"),
            Self::Edit => tr!("phone-play-edit-title"),
            Self::Repeat => tr!("phone-play-edit-repeat"),
            Self::Art => tr!("phone-play-art-title"),
            Self::Type => tr!("phone-play-type-text"),
            Self::Timing => tr!("phone-play-type-timing"),
            Self::Lyrics => tr!("settings-lyrics"),
            Self::Sources => tr!("settings-lyrics-sources"),
            Self::Languages => tr!("phone-play-sources-languages"),
            Self::TranslateInto => tr!("settings-translate-into"),
            Self::SkipLanguages => tr!("phone-play-sources-except"),
            Self::Playback => tr!("phone-play-flow-title"),
            Self::Effects => tr!("phone-play-fx-title"),
            Self::Ratings => tr!("settings-song-ratings"),
        }
    }

    fn draw(self, app: &mut App, pen: &mut Pen, y: f32) -> f32 {
        match self {
            Self::Queue => queue_options::draw(app, pen, y),
            Self::Video => super::video_options::draw(app, pen, y),
            Self::Background => super::backgrounds::draw(app, pen, y),
            Self::Motion => super::motion_options::draw(app, pen, y),
            Self::Text => super::text_options::draw(app, pen, y),
            Self::Edit => super::lyrics_edit::draw(app, pen, y),
            Self::Repeat => super::repeat::draw(app, pen, y),
            Self::Art => super::art_options::draw(app, pen, y),
            Self::Type => super::lyric_type::draw(app, pen, y),
            Self::Timing => super::lyric_timing::draw(app, pen, y),
            Self::Lyrics => super::lyric_options::draw(app, pen, y),
            Self::Sources => super::lyric_sources::draw(app, pen, y),
            Self::Languages => super::lyric_languages::draw(app, pen, y),
            Self::TranslateInto => super::lyric_languages::picker(app, pen, y, false),
            Self::SkipLanguages => super::lyric_languages::picker(app, pen, y, true),
            Self::Playback => super::play_options::draw(app, pen, y),
            Self::Effects => super::effects::draw(app, pen, y),
            Self::Ratings => super::rating_options::draw(app, pen, y),
        }
    }
}

#[derive(Default)]
pub struct State {
    pub(super) lyric_preview: super::super::karaoke::View,
    stack: Vec<Page>,
    showing: Option<Page>,
    depth: usize,
    slide: f32,
    covered: bool,
}

pub fn covers(app: &App) -> bool {
    active(app) && app.mobile.listening.covered
}

pub fn active(app: &App) -> bool {
    !app.mobile.listening.stack.is_empty()
}

pub fn open(app: &mut App, page: Page) {
    let stack = &mut app.mobile.listening.stack;
    if stack.last() != Some(&page) {
        stack.push(page);
    }
}

pub fn back(app: &mut App) -> bool {
    if app.mobile.listening.stack.last() == Some(&Page::Edit) && super::lyrics_edit::back(app) {
        return true;
    }
    app.mobile.listening.stack.pop().is_some()
}

pub fn link(app: &mut App, pen: &mut Pen, y: f32, page: Page) -> f32 {
    if settings::row(pen, y, Id::unique(("m-listen-link", page)), page.title(), "") {
        open(app, page);
    }
    y + 56.0
}

pub fn settings_links(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    for page in [Page::Queue, Page::Effects, Page::Ratings, Page::Playback, Page::Lyrics, Page::Art, Page::Motion, Page::Text, Page::Background, Page::Video] {
        y = link(app, pen, y, page);
    }
    y
}

/// Tap for one step. A resting finger repeats, stopping as soon as the list moves.
pub fn adjust(pen: &mut Pen, y: f32, id: Id, label: &str, value: &str, can_less: bool, can_more: bool) -> (f32, i32) {
    let l = pen.look.clone();
    let buttons = pen.right - M - 96.0;
    let w = buttons - pen.left - M - 10.0;
    let height = pen.lines(pos2(pen.left + M, y + 9.0), Align::Min, Role::Row, label, l.ink, w, 3);
    let mid = y + (height + 40.0) / 2.0;
    pen.write(pos2(pen.left + M, y + height + 21.0), Align::Min, Role::Body, value, l.ink2, w);
    let ctx = pen.ui.ctx().clone();
    let mut delta = 0;
    for (i, enabled, step) in [(0, can_less, -1), (1, can_more, 1)] {
        let at = pos2(buttons + 24.0 + 48.0 * i as f32, mid);
        let key = id.with(step);
        let rect = Rect::from_center_size(at, vec2(48.0, 48.0));
        if !pen.sees(rect) { continue; }
        let tap = pen.tap(key, rect);
        pen.ui.painter().circle_filled(at, 20.0 - 1.5 * tap.press, l.raised_hi);
        let mark = if step == 1 { "M5 12h14M12 5v14" } else { "M5 12h14" };
        pen.draw_icon(at, Icon::Path(mark), 21.0, if enabled { l.ink } else { l.ink3 });
        let last = key.with("repeat");
        if !enabled {
            ctx.data_mut(|d| d.remove::<f64>(last));
            continue;
        }
        let due = ctx.data(|d| d.get_temp::<f64>(last));
        let held = ctx.input(|i| i.pointer.primary_down()) && ctx.read_response(key).is_some_and(|r| {
            r.is_pointer_button_down_on() || due.is_some() && r.contains_pointer()
        });
        if held && let Some(age) = pen.touch.resting(pen.now) {
            let next = due.unwrap_or(pen.now - age + 0.43);
            let wait = if pen.now >= next {
                delta = step;
                let gap = if age > 1.4 { 0.06 } else { 0.13 };
                ctx.data_mut(|d| d.insert_temp(last, pen.now + gap));
                gap
            } else {
                ctx.data_mut(|d| d.insert_temp(last, next));
                next - pen.now
            };
            super::pace::need(&ctx, super::pace::Need::In(std::time::Duration::from_secs_f64(wait)), "adjust");
        } else {
            ctx.data_mut(|d| d.remove::<f64>(last));
            if tap.tapped && pen.touch.resting(pen.now).is_some_and(|age| age < 0.43) {
                delta = step;
                super::haptic::play(crate::platform::Haptic::Step);
            }
        }
    }
    (y + height + 40.0, delta)
}

/// Move once when the keyboard opens or focus changes. Don't undo a manual scroll.
pub(super) fn reveal_field(pen: &mut Pen, roll: Id, view: Rect, keyboard: f32) {
    let ctx = pen.ui.ctx();
    let key = roll.with("show-typing");
    let field = ctx.memory(|m| m.focused()).filter(|_| keyboard > 0.0);
    let Some(field) = field else {
        ctx.data_mut(|d| d.remove::<(Id, i32)>(key));
        return;
    };
    let mark = (field, keyboard.round() as i32);
    if ctx.data(|d| d.get_temp::<(Id, i32)>(key)) == Some(mark) { return; }
    let Some(response) = ctx.read_response(field) else { return };
    let rect = response.rect.intersect(view);
    if !rect.is_positive() { return; }
    ctx.data_mut(|d| d.insert_temp(key, mark));
    let dy = (rect.bottom() + 16.0 - view.bottom() + keyboard).min(rect.top() - view.top() - 8.0);
    if dy > 0.0 {
        pen.touch.nudge(roll, dy, view.height());
        super::pace::need(ctx, super::pace::Need::Next, "keyboard");
    }
}

pub fn show(app: &mut App, pen: &mut Pen) {
    let state = &mut app.mobile.listening;
    let Some(page) = state.stack.last().copied().or(state.showing) else { return };
    let ctx = pen.ui.ctx().clone();
    let id = Id::unique("m-listening");
    let depth = state.stack.len();
    let up = pen.touch.spring(&ctx, id, if depth == 0 { 0.0 } else { 1.0 }, 0.0, Feel::LINE).clamp(0.0, 1.0);
    if depth == 0 && up <= 0.0 {
        *state = State::default();
        return;
    }
    state.covered = up >= 1.0;
    let roll = id.with(page);
    if state.showing != Some(page) {
        state.slide = if state.showing.is_none() { 0.0 } else if depth > state.depth { 1.0 } else { -1.0 };
        if depth > state.depth {
            pen.touch.nudge(roll, f32::MIN, 0.0);
        }
        pen.touch.kick(id.with("step"), state.slide);
        state.showing = Some(page);
        state.depth = depth;
    }
    let shift = pen.touch.spring(&ctx, id.with("step"), 0.0, 0.0, Feel::LINE);
    let look = pen.look.clone();
    let screen = pen.screen;
    let clip = pen.ui.clip_rect();
    let top = pen.top + 34.0 + (1.0 - up) * 52.0;
    let view = Rect::from_min_max(pos2(screen.left(), top + 34.0), screen.max);
    pen.layer = 3;
    pen.touch.zone(id, screen, 3, Kind::Pull { up: false, down: false });
    pen.ui.interact(screen, id, Sense::click());
    pen.ui.painter().rect_filled(screen, 0.0, theme::with_alpha(look.canvas, up));
    pen.fade = up * (1.0 - shift.abs()).clamp(0.0, 1.0);
    pen.settle();
    (pen.left, pen.right) = (screen.left() + shift * 32.0, screen.right() + shift * 32.0);
    let close = pen.icon(id.with("back"), pos2(pen.left + 28.0, top), Icon::Glyph(icon::CHEVRON_LEFT), 26.0, look.ink);
    pen.write(pos2(pen.left + 56.0, top), Align::Min, Role::Title, page.title(), look.ink, pen.wide() - 72.0);
    let at = pen.touch.roll(&ctx, roll, view, 3, false, None, 0.0);
    pen.ui.set_clip_rect(clip.intersect(view));
    let y = view.top() + 10.0 - at;
    let end = if depth > 0 { page.draw(app, pen, y) } else { y };
    let keyboard = crate::platform::get().insets().keyboard;
    let bottom = pen.bottom.max(keyboard);
    if depth > 0 {
        pen.touch.roll_len(roll, end - y + 34.0 + bottom);
        if page == Page::Edit {
            reveal_field(pen, roll, view, keyboard);
        }
    }
    pen.ui.set_clip_rect(clip);
    (pen.left, pen.right, pen.fade) = (screen.left(), screen.right(), 1.0);
    pen.settle();
    if close && depth > 0 {
        back(app);
    }
}
