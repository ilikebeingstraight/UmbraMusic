//! What can be done with a song: the dark side rises over the page, lit by the song's own cover.
//! The choices some of that has (the sleep timer, the sound, the playlists) are further parts of
//! the same sheet. And the questions the player may have to ask.

use std::time::{Duration, Instant};

use egui::{Align, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::{Action, App, Dialog, Sleep, dialogs::{self, Tick}, flow::{Backup, Question}, widgets};
use super::below::{self, MOON, SOUND};
use super::draw::{self, Horizon};
use super::layout::{self, GUEST, KEYS, LINE, LIST, NAME, QUICK, SMALL_HEAD};
use super::look::{self, Role};
use super::motion::Feel;
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{Icon, M, PLAY_NEXT, Pen};
use super::sound;
use crate::backend::Req;
use crate::model::{Card, Target, Track};
use crate::platform::Haptic;
use crate::theme::{self, icon};

/// What the sheet shows: what can be done with the song, or the choices one of those has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Part {
    #[default]
    Song,
    Sleep,
    /// How fast songs play, and the equalizer.
    Sound,
    /// The playlists to put it in, and the name of a new one.
    Save,
    Name,
}

impl Part {
    /// The part Back leads to from here, when the sheet was opened with `first`.
    pub fn up(self, first: Self) -> Option<Self> {
        match self {
            _ if self == first => None,
            Self::Name => Some(Self::Save),
            _ => Some(first),
        }
    }
}

enum Does {
    Output,
    Act(Action),
    Preview(Track),
    Listen(super::listening::Page),
    Panel(super::super::NpTab),
    Show(Part),
    Sleep(Option<Sleep>),
}

struct Row {
    mark: Option<Icon>,
    label: String,
    /// What it's set to, at the right.
    now: String,
    does: Does,
}

fn row(mark: Icon, label: &str, act: Action) -> Row {
    Row { mark: Some(mark), label: label.to_owned(), now: String::new(), does: Does::Act(act) }
}

/// A choice, with a tick when it's the one.
fn choice(label: impl Into<String>, on: bool, does: Does) -> Row {
    Row { mark: on.then_some(Icon::Glyph(icon::CHECK)), label: label.into(), now: String::new(), does }
}

/// The sheet for `song`, open on `part`.
pub fn open(app: &mut App, song: &Track, part: Part) {
    if part == Part::Sleep && app.jam.active() {
        app.toast(tr!("phone-play-jam-sleep"));
        return;
    }
    let m = &mut app.mobile;
    (m.menu, m.menu_open, m.menu_pull) = (Some(song.clone()), true, 0.0);
    (m.menu_first, m.menu_high) = (part, None);
    turn(app, part);
}

pub(super) fn turn(app: &mut App, part: Part) {
    app.mobile.menu_part = part;
    match part {
        // YouTube Music is asked which of them have it already.
        Part::Save if app.logged_in && !matches!(app.dialog, Some(Dialog::PickPlaylist { .. })) => {
            if app.library.is_none() {
                app.request_library();
            }
            if let Some(t) = app.mobile.menu.clone() {
                app.apply(Action::AddToPlaylist(vec![t]));
            }
        }
        Part::Name => {
            app.mobile.list_name = app.mobile.draft.as_ref()
                .filter(|(id, ..)| app.mobile.menu.as_ref().is_some_and(|t| t.id == *id))
                .map(|(_, title, _)| title.clone()).unwrap_or_default();
            app.mobile.focus_name = true;
        }
        _ => {}
    }
}

/// The rows a song has, each with what it does.
fn song_rows(app: &mut App, t: &Track) -> Vec<Row> {
    let mut all = Vec::new();
    // What's about the music rather than the song, with the one that plays.
    if app.playing_song().is(&t.id) {
        let sleep = sleep_left(app).unwrap_or_default();
        if !app.jam.active() {
            all.push(Row { mark: Some(Icon::Path(MOON)), label: tr!("player-sleep-timer").to_owned(), now: sleep, does: Does::Show(Part::Sleep) });
        }
        all.push(Row { mark: Some(Icon::Path(SOUND)), label: tr!("phone-sound").to_owned(), now: sound::now(app), does: Does::Show(Part::Sound) });
        if !app.jam.guest() {
            all.push(Row { mark: Some(Icon::Glyph(icon::REPEAT)), label: tr!("phone-play-edit-repeat").to_owned(), now: String::new(), does: Does::Listen(super::listening::Page::Repeat) });
        }
        let now = if app.destination.is_remote() { app.destination_name.clone() } else { String::new() };
        all.push(Row { mark: Some(Icon::Glyph(icon::AIRPLAY)), label: tr!("settings-output-device").to_owned(), now, does: Does::Output });
    }
    if let Some(label) = super::preview::label(app, t) {
        all.push(Row { mark: Some(Icon::Glyph(icon::HEADPHONES)), label: label.to_owned(), now: String::new(), does: Does::Preview(t.clone()) });
    }
    if let Some((label, action)) = super::video_controls::action(app, t) {
        all.push(row(Icon::Path("M3 4H21V20H3ZM10 9L15 12L10 15Z"), label, action));
    }
    if !app.jam.active() || (app.jam.welcomed && !app.jam.reconnecting && (app.jam.is_host() || app.jam.queue)) {
        if let Some(action) = super::queue_tools::next(app, t) {
            all.push(row(Icon::Path(PLAY_NEXT), tr!("player-play-next"), action));
        }
        all.push(row(Icon::Glyph(icon::LIST_MUSIC), tr!("ui-add-queue"), Action::Enqueue(t.clone())));
        if !app.jam.guest() {
            all.push(row(Icon::Glyph(icon::RADIO), tr!("player-start-radio"), Action::Radio(t.clone())));
        }
    }
    if app.np_open && app.current_id() == Some(t.id.as_str()) && app.playing_id().is_some() {
        all.push(Row { mark: Some(Icon::Glyph(icon::COMPASS)), label: tr!("player-related").into(), now: String::new(), does: Does::Panel(super::super::NpTab::Related) });
        if app.show_comments {
            all.push(Row { mark: Some(Icon::Path("M3 4h18v13H9l-6 4z M7 9h10 M7 13h6")), label: tr!("player-comments").into(), now: String::new(), does: Does::Panel(super::super::NpTab::Comments) });
        }
    }
    if let Some(id) = widgets::go_to_album(t, None) {
        all.push(row(Icon::Glyph(icon::DISC_3), tr!("player-go-to-album"), Action::Open(Target::Album(id))));
    }
    if let Some(id) = t.first_artist_id() {
        let label = if crate::ytm::is_show(id) { tr!("phone-lib-podcasts-go-show") } else { tr!("player-go-to-artist") };
        all.push(row(Icon::Glyph(icon::USER), label, Action::Open(Target::Artist(id.to_owned()))));
    }
    if let Some((mark, label, action)) = super::pins::speed(app, &Target::Song(t.clone())) {
        all.push(row(mark, label, action));
    }
    // Only songs YouTube Music said it of, signed in.
    if let Some(saved) = super::super::saved::song(&t.id) {
        let label = if saved { tr!("ui-remove-library") } else { tr!("ui-save-library") };
        all.push(row(Icon::Glyph(icon::LIBRARY), label, Action::SaveToLibrary(Target::Song(t.clone()), !saved)));
    }
    if super::uploads::can_delete(app, t) {
        all.push(row(Icon::Glyph(icon::TRASH_2), tr!("dialog-delete-upload"), Action::DeleteUpload(t.clone())));
    }
    if crate::downloads::indexed(&t.id) && crate::downloads::is_listed(t) {
        all.push(row(Icon::Glyph(icon::TRASH_2), tr!("phone-remove-download"), Action::DeleteDownload(t.clone())));
    }
    if let Some((mark, label, act)) = super::track_actions::hide(app, t) {
        all.push(row(mark, label, act));
    }
    all
}

fn minutes(m: u64) -> String {
    tr!("player-sleep-minutes", minutes = m)
}

/// How long the sleep timer still lets the music play; `None` while it's off.
pub fn sleep_left(app: &App) -> Option<String> {
    Some(match app.sleep? {
        Sleep::SongEnd => tr!("player-sleep-song-end").to_owned(),
        Sleep::At(at) => minutes(at.saturating_duration_since(Instant::now()).as_secs().div_ceil(60)),
    })
}

/// How fast songs play, 1 as they are.
pub fn speed(app: &App) -> f32 {
    if app.tempo_on && !app.jam.active() { app.speed } else { 1.0 }
}

fn rows(app: &mut App, part: Part, t: &Track) -> Vec<Row> {
    match part {
        Part::Song => song_rows(app, t),
        Part::Sleep => {
            let mut all = vec![choice(tr!("player-sleep-off"), app.sleep.is_none(), Does::Sleep(None))];
            for m in [15, 30, 45, 60, 90] {
                all.push(choice(minutes(m), false, Does::Sleep(Some(Sleep::At(Instant::now() + Duration::from_secs(m * 60))))));
            }
            all.push(choice(tr!("player-sleep-song-end"), app.sleep == Some(Sleep::SongEnd), Does::Sleep(Some(Sleep::SongEnd))));
            all
        }
        _ => Vec::new(),
    }
}

/// A row of the sheet was tapped. Whether the sheet is done with.
fn press(app: &mut App, pen: &mut Pen, does: Does) -> bool {
    match does {
        Does::Listen(page) => {
            super::listening::open(app, page);
            return false;
        }
        Does::Preview(t) => {
            super::preview::toggle(app, t, pen.now);
            need(pen.ui.ctx(), Need::Next, "preview");
            return false;
        }
        Does::Output => {
            app.mobile.output_from_player = Some((app.settings_open, app.mobile.sub, app.np_open));
            app.set_np_open(false);
            app.settings_open = true;
            app.mobile.sub = super::settings::Sub::Output;
        }
        Does::Act(act @ Action::QueueNext(_)) => {
            app.apply(act);
            need(pen.ui.ctx(), Need::Next, "queue");
        }
        Does::Act(Action::Radio(t)) => below::radio(app, &t),
        Does::Act(Action::Hide(id, hide)) => super::track_actions::set_hidden(app, pen, id, hide),
        Does::Act(act) => pen.acts.push(act),
        Does::Panel(tab) => super::related::open(app, pen, tab),
        Does::Show(part) => {
            turn(app, part);
            return false;
        }
        Does::Sleep(sleep) => {
            super::haptic::play(Haptic::Confirm);
            app.set_sleep(sleep);
            match sleep {
                Some(Sleep::At(at)) => app.toast(tr!("phone-sleep-in", minutes = at.saturating_duration_since(Instant::now()).as_secs().div_ceil(60))),
                Some(Sleep::SongEnd) => app.toast(tr!("phone-sleep-after-song")),
                None => {}
            }
        }
    }
    true
}

pub fn show(app: &mut App, pen: &mut Pen) {
    let id = Id::unique("m-menu");
    if let Some(t) = pen.menu.take() {
        open(app, &t, Part::Song);
    }
    let Some(song) = app.mobile.menu.clone() else { return };
    let ctx = pen.ui.ctx().clone();
    let named = id.with("name");
    if !(app.mobile.menu_open && app.mobile.menu_part == Part::Name) && ctx.memory(|m| m.has_focus(named)) {
        ctx.memory_mut(|m| m.surrender_focus(named));
    }
    let mut up = pen.touch.spring(&ctx, id, if app.mobile.menu_open { 1.0 } else { 0.0 }, 0.0, Feel::LINE).clamp(0.0, 1.0);
    if up <= 0.0 && !app.mobile.menu_open {
        app.mobile.menu = None;
        if matches!(app.dialog, Some(Dialog::PickPlaylist { .. })) {
            app.dialog = None;
        }
        return;
    }
    let part = app.mobile.menu_part;
    if part == Part::Song && matches!(app.dialog, Some(Dialog::PickPlaylist { .. })) {
        app.dialog = None;
    }
    let rows = rows(app, part, &song);
    let space = layout::sheet(super::dock::room(pen), crate::platform::get().insets().keyboard);
    let (head, row) = if part == Part::Song { space.song(rows.len()) } else { (SMALL_HEAD, LINE) };
    let lists = if part == Part::Save && app.logged_in { app.playlists_to_add_to("") } else { Vec::new() };
    let len = match part {
        Part::Song => QUICK + rows.len() as f32 * row,
        Part::Sleep => rows.len() as f32 * row,
        Part::Sound => space.sound(app.eq_on),
        Part::Save => lists_high(app, lists.len()),
        Part::Name => NAME,
    };
    // Over the keyboard while a name is typed.
    let (foot, most) = if part == Part::Name && head + len + space.foot > space.most {
        (space.foot - 6.0, space.most + 28.0)
    } else {
        (space.foot, space.most)
    };
    let to = (head + len + foot).min(most);
    // From one part to another the sheet's edge glides.
    if app.mobile.menu_high.is_none() {
        pen.touch.kick(id.with("high"), to);
    }
    app.mobile.menu_high = Some(to);
    let high = pen.touch.glide(&ctx, id.with("high"), to, Feel::LINE);
    pen.layer = 2;
    // Down closes it, from anywhere on it.
    if let Some(d) = pen.touch.drag(id) {
        app.mobile.menu_pull = (app.mobile.menu_pull + d.by.y).clamp(0.0, high);
        if let Some(v) = d.let_go {
            if !pen.touch.taken && app.mobile.menu_pull + v.y * 0.2 > high * 0.4 {
                app.mobile.menu_open = false;
            }
            // Paint this frame at the release point too.
            up = (up - app.mobile.menu_pull / high).max(0.0);
            pen.touch.release(id, up, -v.y / high);
            app.mobile.menu_pull = 0.0;
            need(&ctx, Need::Next, "menu");
        }
    }
    let y = pen.screen.bottom() - high * up + app.mobile.menu_pull;
    let full = pen.screen;
    let k = (up - app.mobile.menu_pull / high).clamp(0.0, 1.0);
    let painter = pen.ui.painter().clone();
    painter.rect_filled(full, 0.0, theme::with_alpha(egui::Color32::BLACK, 0.62 * k));
    // Let the sheet's line take the place of the seek line when they meet.
    let shade = Rect::from_min_max(pos2(full.left(), y - 94.0), pos2(full.right(), y + layout::SAG));
    super::super::shell::smooth_vgradient(&painter, shade, theme::with_alpha(pen.look.ground, 0.0), theme::with_alpha(pen.look.ground, k));
    if pen.tap(id.with("out"), full).tapped && app.mobile.menu_open {
        app.mobile.menu_open = false;
    }
    // Over the page's shades, or the tap beside it would land on them.
    let sheet = Rect::from_min_max(pos2(full.left(), y), full.max);
    pen.ui.interact(sheet, id.with("sheet"), egui::Sense::click());
    pen.touch.zone(id, full, 2, Kind::Pull { up: false, down: true });
    // The size its row has here already.
    let px = (48.0 * ctx.pixels_per_point()) as u32;
    // The song that plays has its light already.
    let light = app.mobile.light.as_ref().filter(|(of, _)| *of == song.id).map(|(_, tex)| (tex.id(), Rect::from_min_max(pos2(0.0, 0.55), pos2(1.0, 0.95)), 0.6 * k));
    let glow = light.or_else(|| widgets::cover_texture(&ctx, &song.thumbs, px).map(|(tex, uv)| (tex, draw::colours(uv), 0.8 * k)));
    Horizon { y, sag: layout::SAG, track: None, glow, lift: 170.0, line: 1.6, sun: 0.0, ground: pen.look.ground }.paint(&painter, full);
    top(app, pen, id, y, part, &song);
    // What doesn't fit is scrolled, under the head.
    let view = Rect::from_min_max(pos2(full.left(), y + head), full.max);
    let whole = pen.ui.clip_rect();
    let mut at = 0.0;
    if head + len + foot > most + 0.5 {
        let shown = Rect::from_min_size(view.min, vec2(view.width(), most - head));
        at = pen.touch.roll(&ctx, id.with(("roll", part)), shown, 2, false, Some(len + foot), 0.0);
        pen.ui.set_clip_rect(view.intersect(whole));
    }
    let mut y = view.top() - at;
    let done = match part {
        Part::Sound => sound::sheet(app, pen, y, space.bands),
        Part::Save => playlists(app, pen, id.with("lists"), y, &song, lists),
        Part::Name => name(app, pen, named, y, &song),
        Part::Song | Part::Sleep => {
            let mut done = false;
            if part == Part::Song {
                done = quick(app, pen, id.with("quick"), y + KEYS / 2.0, &song);
                y += QUICK;
            }
            for (i, r) in rows.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(full.left(), y + i as f32 * row), vec2(full.width(), row));
                if let Some(does) = line(pen, id.with(("row", part, i, &r.label)), rect, r) && app.mobile.menu_open {
                    done |= press(app, pen, does);
                }
            }
            done
        }
    };
    if at > 0.0 {
        let edge = Rect::from_min_size(view.min, vec2(view.width(), 16.0));
        super::super::shell::smooth_vgradient(pen.ui.painter(), edge, theme::with_alpha(pen.look.ground, (at / 16.0).min(1.0)), theme::with_alpha(pen.look.ground, 0.0));
    }
    pen.ui.set_clip_rect(whole);
    if done {
        app.mobile.menu_open = false;
    }
}

/// The song's cover and name; on the other parts what they're about, with the way back.
fn top(app: &mut App, pen: &mut Pen, id: Id, y: f32, part: Part, song: &Track) {
    let (look, full) = (pen.look.clone(), pen.screen);
    if part == Part::Song {
        let pic = Rect::from_min_size(pos2(full.left() + M, y + 26.0), vec2(68.0, 68.0));
        widgets::paint_song_cover(pen.ui, pic, song, 18.0);
        let (x, w) = (pic.right() + 16.0, full.right() - pic.right() - 16.0 - M - 38.0);
        super::track_links::song(app, pen, id, pic, song);
        pen.write(pos2(x, pic.center().y - 13.0), Align::Min, Role::Heading, &song.title, look.ink, w);
        pen.write(pos2(x, pic.center().y + 13.0), Align::Min, Role::Body, &song.artist_line(), look.ink3, w);
        return;
    }
    let title = match part {
        Part::Sleep => tr!("player-sleep-timer"),
        Part::Sound => tr!("phone-sound"),
        Part::Save => tr!("ui-add-playlist"),
        Part::Name | Part::Song => tr!("ui-new-playlist"),
    };
    let under = match (part, sleep_left(app)) {
        (Part::Sleep, Some(left)) if app.sleep != Some(Sleep::SongEnd) => tr!("phone-sleep-left", left = left),
        (Part::Sleep, Some(_)) => tr!("phone-sleep-after-song").to_owned(),
        (Part::Sleep, None) => tr!("phone-sleep-why").to_owned(),
        (Part::Sound, _) => tr!("phone-sound-why").to_owned(),
        (Part::Save | Part::Name, _) if super::queue_tools::batch_size(app) > 1 => tr!("status-songs", count = super::queue_tools::batch_size(app)),
        _ => format!("{} \u{2022} {}", song.title, song.artist_line()),
    };
    let mut x = full.left() + M;
    if let Some(up) = part.up(app.mobile.menu_first) {
        if pen.icon(id.with("up"), pos2(full.left() + 26.0, y + 38.0), Icon::Glyph(icon::CHEVRON_LEFT), 24.0, look.ink) {
            turn(app, up);
        }
        x += 30.0;
    }
    let end = if part == Part::Sound {
        let label = tr!("phone-play-fx-title");
        let left = full.right() - M - pen.pill_width(label).min(pen.wide() * 0.45);
        if pen.pill(id.with("effects"), left, y + 14.0, label, false).0 {
            super::listening::open(app, super::listening::Page::Effects);
        }
        left - 8.0
    } else { full.right() - M };
    pen.write(pos2(x, y + 38.0), Align::Min, Role::Heading, title, look.ink, end - x);
    pen.write(pos2(x, y + 61.0), Align::Min, Role::Body, &under, look.ink3, end - x);
}

/// One row; what it does when it's tapped.
fn line(pen: &mut Pen, id: Id, rect: Rect, Row { mark, label, now, does }: Row) -> Option<Does> {
    let tap = pen.button(id, rect, false, &label);
    let look = pen.look.clone();
    pen.lit(rect, tap.press);
    if let Some(mark) = mark {
        pen.draw_icon(pos2(rect.left() + M + 14.0, rect.center().y), mark, 21.0, look.ink2);
    }
    let mut room = rect.width() - 100.0;
    if !now.is_empty() {
        room -= pen.write(pos2(rect.right() - M - 6.0, rect.center().y), Align::Max, Role::Body, &now, look.ink3, 140.0).width() + 12.0;
    }
    pen.write(pos2(rect.left() + M + 48.0, rect.center().y), Align::Min, Role::Row, &label, look.ink, room);
    tap.tapped.then_some(does)
}

/// What's done most often, side by side. Whether the sheet is done with.
fn quick(app: &mut App, pen: &mut Pen, id: Id, mid: f32, t: &Track) -> bool {
    let wide = (pen.screen.width() - 24.0) / 5.0;
    let at = |i: usize| pos2(pen.screen.left() + 12.0 + wide * (i as f32 + 0.5), mid);
    let at = [at(0), at(1), at(2), at(3), at(4)];
    let mut done = false;
    super::track_actions::quick(app, pen, id, [at[0], at[1]], wide, t);
    if below::key(pen, id.with(2), at[2], wide, Icon::Glyph(icon::LIST_PLUS), tr!("phone-key-playlist"), false) {
        turn(app, Part::Save);
    }
    done |= below::get_key(app, pen, id.with(3), at[3], wide, t);
    done |= below::share_key(pen, id.with(4), at[4], wide, t);
    done
}

// ---- the playlists

fn lists_high(app: &App, count: usize) -> f32 {
    if !app.logged_in {
        return GUEST;
    }
    // While they're on their way it stays as tall as a few of them.
    let n = match &app.library {
        None => 4,
        Some(l) => count + if l.playlists_failed { 2 } else { 0 },
    };
    (n + 2) as f32 * LIST
}

/// The listener's playlists, those that have the song ticked: a tap puts it in, or takes it out.
fn playlists(app: &mut App, pen: &mut Pen, id: Id, mut y: f32, song: &Track, lists: Vec<Card>) -> bool {
    let look = pen.look.clone();
    if !app.logged_in {
        pen.lines(pos2(pen.left + M, y + 4.0), Align::Min, Role::Body, tr!("phone-lists-sign-in"), look.ink2, pen.wide() - 2.0 * M, 3);
        if pen.pill(id.with("in"), pen.left + M, y + 62.0, tr!("nav-sign-in"), true).0 {
            app.start_sign_in(pen.ui.ctx());
            return true;
        }
        return false;
    }
    super::playlist_picker::more(app, pen, id.with("more"), y);
    y += LIST;
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), LIST));
    let tap = pen.button(id.with("new"), rect, false, tr!("ui-new-playlist"));
    pen.lit(rect, tap.press);
    let pic = Rect::from_center_size(pos2(rect.left() + M + 23.0, rect.center().y), vec2(46.0, 46.0));
    pen.raised(pic, 14.0, 0.6);
    widgets::icon_at(pen.ui, pic.center(), icon::LIST_PLUS, 21.0, look.ink);
    pen.write(pos2(pic.right() + 14.0, rect.center().y), Align::Min, Role::Row, tr!("ui-new-playlist"), look.ink, pen.wide() - 120.0);
    if tap.tapped {
        turn(app, Part::Name);
        return false;
    }
    y += LIST;
    if app.library.is_none() && let Some(left) = Duration::from_secs(20).checked_sub(app.library_requested.elapsed()) {
        pen.waiting(y, 3);
        need(pen.ui.ctx(), Need::In(left), "playlists");
        return false;
    }
    if app.library.as_ref().is_none_or(|l| l.playlists_failed) {
        pen.write(pos2(pen.left + M, y + 23.0), Align::Min, Role::Body, tr!("nav-playlists-failed"), look.ink2, pen.wide() - 2.0 * M);
        if pen.pill(id.with("retry"), pen.left + M, y + 47.0, tr!("ui-try-again"), false).0 {
            app.request_library();
        }
        y += 2.0 * LIST;
    }
    let mut picked = None;
    for card in lists {
        let Target::Playlist(list) = &card.target else { continue };
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), LIST));
        y += LIST;
        if !pen.sees(rect) {
            continue;
        }
        let tick = match &app.dialog {
            Some(Dialog::PickPlaylist { ticks, .. }) => ticks.tick(list),
            _ => Tick::Unknown,
        };
        // A late tick must never turn a press on Add into a release on Remove.
        let tap = pen.control(id.with((list, tick == Tick::On)), rect, false, Some((&card.title, egui::Role::CheckBox, Some(tick == Tick::On))));
        pen.lit(rect, tap.press);
        let mid = rect.center().y;
        let pic = Rect::from_center_size(pos2(rect.left() + M + 23.0, mid), vec2(46.0, 46.0));
        pen.cover(pic, &card.thumbs, 14.0);
        let (x, w) = (pic.right() + 14.0, rect.right() - pic.right() - 14.0 - 60.0);
        if card.subtitle.is_empty() {
            pen.write(pos2(x, mid), Align::Min, Role::Row, &card.title, look.ink, w);
        } else {
            pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, &card.title, look.ink, w);
            pen.write(pos2(x, mid + 11.0), Align::Min, Role::Body, &card.subtitle, look.ink3, w);
        }
        if tick == Tick::On {
            widgets::icon_at(pen.ui, pos2(rect.right() - M - 12.0, mid), icon::CHECK, 21.0, look::ON);
        }
        if tap.tapped && app.mobile.menu_open {
            picked = Some((list.clone(), card.title.clone(), tick));
        }
    }
    let Some((list, title, tick)) = picked else { return false };
    super::haptic::play(Haptic::Confirm);
    let tracks = super::queue_tools::take_tracks(app, song);
    if tick == Tick::On {
        app.commit_playlist_picks(&tracks, Vec::new(), vec![list]);
    } else {
        app.commit_playlist_picks(&tracks, vec![list], Vec::new());
        app.toast(tr!("phone-added-to", title = title.as_str()));
    }
    true
}

/// The name of a new playlist, that starts with the song.
fn name(app: &mut App, pen: &mut Pen, id: Id, y: f32, song: &Track) -> bool {
    let look = pen.look.clone();
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 52.0));
    pen.raised(rect, 24.0, 1.0);
    // The keyboard comes with it.
    let tapped = pen.tap(id.with("box"), rect).tapped;
    if app.mobile.menu_open && (std::mem::take(&mut app.mobile.focus_name) || tapped) {
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    let inner = rect.shrink2(vec2(20.0, 0.0));
    let font = look::typed(Role::Artist, look.text).font;
    let mut inside = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    inside.shrink_clip_rect(inner);
    let edit = egui::TextEdit::singleline(&mut app.mobile.list_name)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(Margin::ZERO)
        .font(font.clone())
        .text_color(look.ink)
        .hint_text(RichText::new(tr!("dialog-my-playlist")).font(font).color(look.ink3))
        .desired_width(inner.width());
    let resp = inside.add(edit);
    let enter = resp.lost_focus() && pen.ui.input(|i| i.key_pressed(egui::Key::Enter));
    pen.write(pos2(rect.left() + 4.0, rect.bottom() + 17.0), Align::Min, Role::Body, tr!("dialog-private-desc"), look.ink3, rect.width());
    let title = app.mobile.list_name.trim().to_owned();
    let make = pen.pill(id.with("make"), rect.left(), rect.bottom() + 36.0, tr!("ui-create"), !title.is_empty()).0;
    if !app.mobile.menu_open || !(make || enter) || title.is_empty()
        || app.logged_in && !matches!(app.dialog, Some(Dialog::PickPlaylist { .. })) {
        return false;
    }
    super::haptic::play(Haptic::Confirm);
    if !app.logged_in {
        turn(app, Part::Save);
        return false;
    }
    app.mobile.draft = Some((song.id.clone(), title.clone(), super::playlist_origin(app)));
    let video_ids = super::queue_tools::take_tracks(app, song).into_iter().map(|t| t.id).collect();
    app.backend.request(Req::CreatePlaylist { title, video_ids });
    true
}

pub(super) fn pending(app: &mut App, ctx: &egui::Context) -> Option<Question> {
    app.next_question(ctx).filter(|q| *q != Question::Dialog || matches!(app.dialog, Some(Dialog::ConfirmAddDuplicates { .. })))
}

/// What has to be asked before it goes on. YouTube wants proof of a person: whether to play from
/// the other stream, and until it's answered the music waits. Or it's a great many songs to download.
pub fn question(app: &mut App, pen: &mut Pen) {
    if super::playlist_picker::active(app) || super::uploads::question(app, pen) {
        return;
    }
    let ctx = pen.ui.ctx().clone();
    let Some(question) = pending(app, &ctx) else { return };
    let (title, body, yes, no) = match question {
        Question::Backup => (
            tr!("settings-backup-stream-prompt-title"),
            tr!("settings-backup-stream-prompt-body").to_owned(),
            tr!("settings-backup-stream-prompt-enable"),
            tr!("settings-backup-stream-prompt-dismiss"),
        ),
        Question::LargeDownload => {
            let Some((name, count)) = app.download_confirmations.first() else { return };
            (tr!("phone-many-downloads"), tr!("phone-many-downloads-why", title = name, count = count), tr!("settings-download"), tr!("ui-cancel"))
        }
        Question::Dialog => match &app.dialog {
            Some(Dialog::ConfirmAddDuplicates { playlist_title, duplicates, .. }) => {
                (tr!("dialog-add-duplicates-title"), dialogs::duplicates_body(playlist_title, duplicates), tr!("dialog-add-anyway"), tr!("ui-cancel"))
            }
            _ => return,
        },
    };
    let (id, look) = (Id::unique(("m-question", title, &body)), pen.look.clone());
    pen.layer = 5;
    if let Some(field) = ctx.memory(|m| m.focused()) && (field == super::search::field_id() || field == Id::unique("m-menu").with("name")) {
        ctx.memory_mut(|m| m.surrender_focus(field));
    }
    pen.ui.interact(pen.screen, id, egui::Sense::click());
    pen.touch.zone(id, pen.screen, pen.layer, Kind::Pull { up: false, down: false });
    pen.ui.painter().rect_filled(pen.screen, 0.0, theme::with_alpha(egui::Color32::BLACK, 0.7));
    let safe = pen.screen.with_min_y(pen.top).with_max_y(pen.screen.bottom() - pen.bottom.max(crate::platform::get().insets().keyboard));
    let width = (pen.wide() - 2.0 * M).min(460.0);
    let title = widgets::galley_wrapped(pen.ui, title, look::typed(Role::Heading, look.text).font, look.ink, width - 44.0, 4);
    let body = widgets::galley_wrapped(pen.ui, &body, look::typed(Role::Body, look.text).font, look.ink2, width - 44.0, 32);
    let batch = question == Question::Dialog && matches!(&app.dialog, Some(Dialog::ConfirmAddDuplicates { tracks, .. }) if tracks.len() > 1);
    let extra = if batch { 58.0 } else { 0.0 };
    let high = 28.0 + title.size().y + 14.0 + body.size().y + 26.0 + 48.0 + 10.0 + 48.0 + 22.0 + extra;
    let rect = Rect::from_center_size(safe.center(), vec2(width, high.min(safe.height().max(1.0))));
    pen.raised(rect, 32.0, 0.6);
    // In a short window scroll the entire question, including both answers.
    let scroll = if high > rect.height() {
        pen.touch.roll(&ctx, id.with("roll"), rect, pen.layer, false, Some(high), 0.0)
    } else { 0.0 };
    let clip = pen.ui.clip_rect();
    pen.ui.shrink_clip_rect(rect);
    let left = rect.left() + 22.0;
    let top = rect.top() + 28.0 - scroll;
    let text = top + title.size().y + 14.0;
    let foot = text + body.size().y + 26.0;
    pen.ui.painter().galley(pos2(left, top), title, look.ink);
    pen.ui.painter().galley(pos2(left, text), body, look.ink2);
    let on = pen.pill_in(id.with("on"), left, foot, yes, true, width - 44.0).0;
    let skip = batch && pen.pill_in(id.with("skip"), left, foot + 58.0, tr!("dialog-skip-duplicates"), false, width - 44.0).0;
    let off = pen.pill_in(id.with("no"), left, foot + 58.0 + extra, no, false, width - 44.0).0;
    pen.ui.set_clip_rect(clip);
    if !on && !skip && !off {
        return;
    }
    match question {
        Question::LargeDownload => app.answer_large_download(on),
        Question::Dialog => match app.dialog.take() {
            Some(Dialog::ConfirmAddDuplicates { playlist_id, tracks, .. }) if on || skip => {
                let mode = if skip { crate::ytm::Duplicates::Skip } else { crate::ytm::Duplicates::Add };
                app.add_to_playlist(playlist_id, &tracks, mode, false);
            }
            _ => {}
        },
        Question::Backup => app.answer_backup(if on { Backup::TurnOn } else { Backup::NotNow }),
    }
    need(&ctx, Need::Next, "question");
}
