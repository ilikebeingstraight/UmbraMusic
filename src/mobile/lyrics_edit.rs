//! Search for a better match or bring in words for the recording being heard.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

use egui::{Align, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::{App, Dialog, dialogs::{ManualLyrics, import_lyrics}, karaoke, nowplaying, picking};
use super::listening;
use super::look::{self, Role};
use super::motion::Feel;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::sheets;
use crate::backend::Req;
use crate::lyrics::{self, Lyrics};
use crate::platform;
use crate::theme::{self, icon};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Search,
    Paste,
    Copy,
}

enum Change {
    Reset,
    Discard,
    Use(Lyrics),
    Draft(Lyrics, u64),
}

#[derive(Default)]
struct Draft {
    text: String,
    revision: u64,
    pending: Option<u64>,
    failed: bool,
}

impl Draft {
    fn changed(&mut self) {
        self.revision += 1;
        self.pending = None;
        self.failed = false;
    }
}

#[derive(Default)]
pub(super) struct State {
    tab: Tab,
    drafts: HashMap<String, Draft>,
    change: Option<Change>,
    /// The file dialog may return without a file. Wake once for either answer.
    importing: Option<Arc<AtomicBool>>,
    parsing: Option<u64>,
}

/// A response can arrive after a skip or while a newer draft is being edited.
pub fn saved(app: &mut App, song: &str, edit: u64, ok: bool) {
    let drafts = &mut app.mobile.edit.drafts;
    let Some(draft) = drafts.get_mut(song).filter(|draft| draft.pending == Some(edit)) else { return };
    if ok {
        drafts.remove(song);
    } else {
        draft.pending = None;
        draft.failed = true;
    }
}

/// Navigation can remove the entire stack while a question or picker is open.
pub(super) fn discard(app: &mut App) {
    if matches!(app.dialog, Some(Dialog::ManualLyrics(_))) {
        app.dialog = None;
    }
    if app.mobile.edit.change.is_some() {
        sheets::reset(&mut app.mobile.touch);
    }
    let mut drafts = std::mem::take(&mut app.mobile.edit.drafts);
    drafts.retain(|_, d| !d.text.is_empty());
    app.mobile.edit = State { drafts, ..Default::default() };
}

/// Keep the draft when only its confirmation was closed.
pub fn back(app: &mut App) -> bool {
    if app.mobile.edit.change.take().is_some() {
        sheets::reset(&mut app.mobile.touch);
        return true;
    }
    if app.mobile.edit.importing.take().is_some() {
        app.mobile.edit.parsing = None;
        if let Some(Dialog::ManualLyrics(d)) = &mut app.dialog {
            d.picked_import = Arc::default();
        }
        return true;
    }
    discard(app);
    false
}

fn read_file(path: &std::path::Path, song_ms: i32) -> Result<Lyrics, String> {
    // Android providers may label any file as generic binary data.
    if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("lrc") || e.eq_ignore_ascii_case("txt")) {
        return Err(tr!("phone-play-import-format").to_owned());
    }
    import_lyrics(path, song_ms)
}

fn preview(state: &mut State, d: &mut ManualLyrics, ctx: &egui::Context, paste: bool) {
    if state.importing.is_some() {
        return;
    }
    d.import_error = None;
    let text = if paste {
        let Some(draft) = state.drafts.get(&d.video_id) else { return };
        state.parsing = Some(draft.revision);
        Some(draft.text.clone())
    } else {
        state.parsing = None;
        None
    };
    // Every attempt has its own slot. A late file from an earlier picker or
    // another recording can never replace the result of the current attempt.
    d.picked_import = Arc::default();
    let (slot, song_ms, wake) = (d.picked_import.clone(), d.track_duration_ms, ctx.clone());
    let returned = Arc::new(AtomicBool::new(false));
    let signal = Arc::downgrade(&returned);
    let worker = std::thread::Builder::new().name("lyrics-import".into()).spawn(move || {
        let result = if let Some(text) = text {
            Some(super::super::dialogs::parse_import_lyrics(&text, song_ms))
        } else {
            let path = picking(|| platform::get().pick(platform::Pick::Lyrics, false).into_iter().next());
            if signal.strong_count() == 0 {
                return;
            }
            path.map(|file| read_file(&file, song_ms))
        };
        let Some(signal) = signal.upgrade() else { return };
        *slot.lock().unwrap() = result;
        signal.store(true, Ordering::Release);
        wake.request_repaint();
    });
    match worker {
        Ok(_) => state.importing = Some(returned),
        Err(e) => {
            state.parsing = None;
            d.import_error = Some(tr!("dialog-lyrics-import-failed", error = e.to_string()));
        }
    }
    need(ctx, Need::Next, "lyrics picker");
}

fn waiting(state: &mut State, d: &mut ManualLyrics) -> bool {
    let Some(returned) = &state.importing else { return false };
    if !returned.load(Ordering::Acquire) {
        return true;
    }
    state.importing = None;
    let answer = d.picked_import.lock().unwrap().take();
    let revision = state.parsing.take();
    if let Some(v) = revision && state.drafts.get(&d.video_id).is_none_or(|draft| draft.revision != v) {
        return false;
    }
    match answer {
        Some(Ok(lyrics)) => state.change = Some(match revision {
            Some(v) => Change::Draft(lyrics, v),
            None => Change::Use(lyrics),
        }),
        Some(Err(error)) => d.import_error = Some(error),
        None => {}
    }
    false
}

/// Plain transcripts may be one long line. Borrow those, and only join timed parts.
fn words(line: &lyrics::Line) -> Cow<'_, str> {
    if line.parts.is_empty() { Cow::Borrowed(line.text.trim()) } else { Cow::Owned(lyrics::line_words(line)) }
}

fn excerpt(line: &str) -> Cow<'_, str> {
    match line.char_indices().nth(140) {
        Some((end, _)) => Cow::Owned(format!("{}…", &line[..end])),
        None => Cow::Borrowed(line),
    }
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    if !listening::active(app) {
        return y;
    }
    if app.dialog.is_none() {
        app.open_manual_lyrics_dialog();
        if app.playing_id().is_some_and(|id| app.mobile.edit.drafts.contains_key(id)) {
            app.mobile.edit.tab = Tab::Paste;
        }
    }
    if !matches!(app.dialog, Some(Dialog::ManualLyrics(_))) {
        return note(pen, y, tr!("player-nothing-playing"));
    }
    let Some(Dialog::ManualLyrics(mut d)) = app.dialog.take() else { unreachable!() };
    if app.playing_id() != Some(d.video_id.as_str()) {
        discard(app);
        listening::back(app);
        return y;
    }
    let id = Id::unique(("m-edit", &d.video_id));
    if waiting(&mut app.mobile.edit, &mut d) {
        let y = note(pen, y.max(pen.ui.clip_rect().top() + 10.0), tr!("ui-loading")) + 16.0;
        if pen.pill(id.with("stop-import"), pen.left + M, y, tr!("ui-cancel"), false).0 {
            app.mobile.edit.importing = None;
            app.mobile.edit.parsing = None;
            d.picked_import = Arc::default();
            need(pen.ui.ctx(), Need::Next, "lyrics picker");
        }
        app.dialog = Some(Dialog::ManualLyrics(d));
        return y + 60.0;
    }
    let mut width = pen.wide() - 2.0 * M;
    if app.lyrics_custom {
        let label = tr!("phone-play-edit-reset");
        let w = pen.pill_width(label).min(width * 0.5);
        if pen.pill(id.with("reset"), pen.right - M - w, y, label, false).0 {
            app.mobile.edit.change = Some(Change::Reset);
        }
        width -= w + 12.0;
    }
    let title = app.playing_track().map_or("", |t| t.title.as_str());
    pen.write(pos2(pen.left + M, y + 24.0), Align::Min, Role::Row, title, pen.look.ink, width);
    let can_copy = app.lyric_choice().is_some_and(|l| l.lines.iter().any(|line| !line.instrumental && (!line.text.trim().is_empty() || !line.parts.is_empty())));
    let y = tabs(pen, id, y + 60.0, &mut app.mobile.edit.tab, can_copy);
    let end = match app.mobile.edit.tab {
        Tab::Search => search(app, pen, id, y, &mut d),
        Tab::Paste => paste(app, pen, id, y, &mut d),
        Tab::Copy => copy(app, pen, id, y),
    };
    if let Some(change) = &app.mobile.edit.change {
        let (heading, body, yes, reset) = match change {
            Change::Reset => (tr!("player-reset-lyrics"), tr!("phone-play-edit-reset-why").to_owned(), tr!("phone-play-edit-reset"), true),
            Change::Discard => (tr!("phone-play-edit-discard"), tr!("phone-play-edit-discard-why").to_owned(), tr!("phone-play-edit-discard"), true),
            Change::Use(l) | Change::Draft(l, _) => {
                // A plain file can be a single very long line. Bound only the preview.
                let preview = l.lines.iter().filter(|l| !l.instrumental).map(words).filter(|s| !s.is_empty())
                    .take(4).map(|line| excerpt(&line).into_owned()).collect::<Vec<_>>().join("\n");
                let body = if app.lyrics_custom { format!("{}\n\n{preview}", tr!("phone-play-edit-replace")) } else { preview };
                (tr!("phone-play-edit-confirm"), body, tr!("phone-play-edit-use"), false)
            }
        };
        let clip = pen.ui.clip_rect();
        pen.ui.set_clip_rect(pen.screen);
        let answer = sheets::confirm(pen, id.with(("confirm", std::mem::discriminant(change))), heading, &body, yes, reset);
        pen.ui.set_clip_rect(clip);
        if let Some(accept) = answer && let Some(change) = app.mobile.edit.change.take() && accept {
            apply(app, &d.video_id, change);
            listening::back(app);
            return end;
        }
    }
    app.dialog = Some(Dialog::ManualLyrics(d));
    end
}

fn apply(app: &mut App, id: &str, change: Change) {
    let Some(track) = app.playing_track().filter(|t| t.id == id).cloned() else { return };
    if matches!(change, Change::Discard) {
        app.mobile.edit.drafts.remove(id);
        return;
    }
    let draft = app.mobile.edit.drafts.get_mut(id);
    if let Change::Draft(_, v) = &change && draft.as_ref().is_none_or(|d| d.revision != *v) {
        return;
    }
    let edit = app.lyric_edits.begin(id);
    if let Some(draft) = draft {
        draft.pending = matches!(change, Change::Draft(..)).then_some(edit);
        draft.failed = false;
    }
    match change {
        Change::Discard => unreachable!(),
        Change::Use(lyrics) | Change::Draft(lyrics, _) => app.backend.request(Req::SaveCustomLyrics { video_id: track.id, lyrics, edit }),
        Change::Reset => {
            app.lyrics = None;
            app.lyrics_custom = false;
            app.lyrics_extras = None;
            app.extras_asked = None;
            app.lyrics_extras_gen += 1;
            app.lyric_view.reset();
            app.lyrics_ask.asked_elsewhere(id, std::time::Instant::now());
            app.backend.request(Req::ClearCustomLyrics { track, edit });
        }
    }
}

fn note(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink2, pen.wide() - 2.0 * M, 5)
}

fn tabs(pen: &mut Pen, id: Id, y: f32, tab: &mut Tab, can_copy: bool) -> f32 {
    if !can_copy && *tab == Tab::Copy {
        *tab = Tab::Search;
    }
    let full = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 50.0));
    let width = full.width() / if can_copy { 3.0 } else { 2.0 };
    let ctx = pen.ui.ctx();
    let at = pen.touch.glide(ctx, id.with("choice"), *tab as u8 as f32, Feel::LINE);
    let part = |i| Rect::from_min_size(full.min + vec2(width * i, 0.0), vec2(width, full.height()));
    pen.raised(full, 24.0, 0.0);
    pen.ui.painter().rect_filled(part(at).shrink(4.0), 21.0, pen.look.ink);
    for (next, label) in [(Tab::Search, tr!("dialog-lyrics-search")), (Tab::Paste, tr!("phone-play-edit-paste")), (Tab::Copy, tr!("phone-play-edit-copy"))] {
        if next == Tab::Copy && !can_copy {
            break;
        }
        let i = next as u8;
        let rect = part(i as f32);
        let k = (1.0 - (at - i as f32).abs()).max(0.0);
        pen.write(rect.center(), Align::Center, Role::Row, label, theme::lerp_color(pen.look.ink2, pen.look.canvas, k), width - 10.0);
        if pen.tap(id.with(i), rect).tapped {
            *tab = next;
            need(pen.ui.ctx(), Need::Next, "lyrics tools");
        }
    }
    full.bottom() + 22.0
}

fn field(pen: &mut Pen, id: Id, rect: Rect, label: &str, hint: &str, text: &mut String) -> egui::Response {
    let look = pen.look.clone();
    pen.write(rect.left_top() + vec2(0.0, 8.0), Align::Min, Role::Small, label, look.ink2, rect.width());
    let rect = rect.with_min_y(rect.top() + 22.0);
    let focused = pen.ui.memory(|m| m.has_focus(id));
    pen.raised(rect, 20.0, if focused { 1.0 } else { 0.25 });
    if pen.tap(id.with("box"), rect).tapped {
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    let inner = rect.shrink2(vec2(14.0, 0.0));
    let mut inside = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    inside.shrink_clip_rect(inner);
    let font = look::typed(Role::Row, look.text).font;
    inside.add(egui::TextEdit::singleline(text).id(id).frame(egui::Frame::NONE).margin(Margin::ZERO)
        .font(font.clone()).text_color(look.ink).hint_text(RichText::new(hint).font(font).color(look.ink3)).desired_width(inner.width()))
}

fn ask(app: &mut App, d: &mut ManualLyrics) {
    app.manual_lyrics_gen += 1;
    d.generation = app.manual_lyrics_gen;
    d.searching = true;
    d.results = None;
    let album = d.album.trim();
    app.backend.request(Req::ManualLyricsSearch {
        video_id: d.video_id.clone(),
        title: d.title.trim().to_owned(),
        artist: d.artist.trim().to_owned(),
        album: (!album.is_empty()).then(|| album.to_owned()),
        duration: lyrics::parse_duration_input(&d.duration),
        generation: d.generation,
    });
}

fn search(app: &mut App, pen: &mut Pen, id: Id, y: f32, d: &mut ManualLyrics) -> f32 {
    let (left, wide) = (pen.left + M, pen.wide() - 2.0 * M);
    let duration = (wide * 0.34).min(136.0);
    let row = |x, y, w| Rect::from_min_size(pos2(x, y), vec2(w, 70.0));
    let fields = [
        field(pen, id.with("title"), row(left, y, wide), tr!("dialog-lyrics-field-title"), tr!("dialog-lyrics-hint-title"), &mut d.title),
        field(pen, id.with("artist"), row(left, y + 84.0, wide), tr!("dialog-lyrics-field-artist"), tr!("dialog-lyrics-hint-artist"), &mut d.artist),
        field(pen, id.with("album"), row(left, y + 168.0, wide - duration - 12.0), tr!("dialog-lyrics-field-album"), tr!("dialog-lyrics-hint-album"), &mut d.album),
        field(pen, id.with("duration"), row(left + wide - duration, y + 168.0, duration), tr!("dialog-lyrics-field-duration"), tr!("dialog-lyrics-hint-duration"), &mut d.duration),
    ];
    let enter = fields.iter().any(egui::Response::lost_focus) && pen.ui.input(|i| i.key_pressed(egui::Key::Enter));
    if fields.iter().any(egui::Response::changed) {
        // A late answer must not be offered for the new query.
        d.searching = false;
        d.generation = 0;
        d.results = None;
    }
    let y = y + 260.0;
    if d.title.trim().is_empty() {
        return note(pen, y, tr!("phone-play-edit-need-title"));
    }
    if !d.duration.trim().is_empty() && lyrics::parse_duration_input(&d.duration).is_none() {
        return note(pen, y, tr!("phone-play-edit-duration"));
    }
    if d.searching {
        if pen.pill(id.with("cancel"), left, y, tr!("ui-cancel"), false).0 {
            d.generation = 0;
            d.searching = false;
        }
        return note(pen, y + 64.0, tr!("dialog-lyrics-searching"));
    }
    if pen.pill(id.with("search"), left, y, tr!("dialog-lyrics-search"), true).0 || enter {
        ask(app, d);
        pen.ui.memory_mut(|m| fields.iter().for_each(|f| m.surrender_focus(f.id)));
        need(pen.ui.ctx(), Need::Next, "lyrics search");
    }
    let mut y = y + 66.0;
    let results = match &d.results {
        Some(Ok(set)) if !set.sources.is_empty() => &set.sources,
        Some(Ok(_)) => return note(pen, y, tr!("phone-play-edit-empty")),
        Some(Err(message)) => return note(pen, y, message),
        None => return y,
    };
    for (i, l) in results.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(left, y), vec2(wide, 104.0));
        y += 116.0;
        y = credits(pen, id.with(("credits", d.generation, i)), y, l);
        if !pen.sees(rect) {
            continue;
        }
        let tap = pen.tap(id.with((d.generation, i)), rect);
        pen.raised(rect, 20.0, tap.press);
        let lines = || l.lines.iter().filter(|line| !line.instrumental && (!line.text.trim().is_empty() || !line.parts.is_empty()));
        let sync = l.provider.sync();
        let color = nowplaying::sync_color(sync);
        let meta = format!("{} · {}", nowplaying::sync_label(sync), tr!("dialog-lyrics-lines", count = lines().count()));
        let x = left + 16.0;
        pen.write(pos2(x, rect.top() + 19.0), Align::Min, Role::Row, l.provider.name(), pen.look.ink, wide - 62.0);
        pen.write(pos2(x, rect.top() + 42.0), Align::Min, Role::Small, &meta, color, wide - 62.0);
        pen.draw_icon(pos2(rect.right() - 22.0, rect.top() + 28.0), Icon::Glyph(icon::CHEVRON_RIGHT), 18.0, pen.look.ink3);
        for (j, line) in lines().take(2).enumerate() {
            pen.write(pos2(x, rect.top() + 65.0 + j as f32 * 20.0), Align::Min, Role::Body, &excerpt(&words(line)), pen.look.ink2, wide - 32.0);
        }
        if tap.tapped {
            app.mobile.edit.change = Some(Change::Use(l.clone()));
        }
    }
    y
}

// Keep the interactive text galley small. Longer transcripts can be imported directly.
const EDIT_CHARS: usize = 32 * 1024;
const COPY_UNITS: usize = 64 * 1024;

fn fits(text: &str, room: usize) -> bool {
    text.len() <= room || text.chars().nth(room).is_none()
}

/// Reject an oversized paste as a whole, before TextEdit would replace a selection
/// and silently truncate the input to char_limit.
fn limit(pen: &Pen, field: Id, text: &str) -> bool {
    if !pen.ui.memory(|m| m.has_focus(field)) {
        return false;
    }
    let mut room = EDIT_CHARS.saturating_sub(text.chars().count());
    pen.ui.input_mut(|input| {
        let mut rejected = false;
        input.events.retain(|event| {
            let s = match event {
                egui::Event::Text(s) | egui::Event::Paste(s) | egui::Event::Ime(egui::ImeEvent::Commit(s)) => s,
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => text,
                _ => return true,
            };
            if fits(s, room) {
                room -= s.chars().count();
                true
            } else {
                rejected = true;
                false
            }
        });
        rejected
    })
}

fn paste(app: &mut App, pen: &mut Pen, id: Id, y: f32, d: &mut ManualLyrics) -> f32 {
    let left = pen.left + M;
    let field = id.with("pasted");
    let mut y = y;
    if platform::get().can_pick_files() {
        if pen.pill(id.with("import"), left, y, tr!("dialog-lyrics-import"), false).0 {
            pen.ui.memory_mut(|m| m.surrender_focus(field));
            preview(&mut app.mobile.edit, d, pen.ui.ctx(), false);
        }
        y += 62.0;
    }
    let draft = app.mobile.edit.drafts.entry(d.video_id.clone()).or_default();
    if limit(pen, field, &draft.text) {
        d.import_error = Some(tr!("phone-play-edit-paste-limit").to_owned());
    }
    if let Some(error) = &d.import_error {
        y = note(pen, y, error) + 10.0;
    }
    if draft.failed {
        y = note(pen, y, tr!("phone-play-edit-retry")) + 10.0;
    }
    let y = note(pen, y, tr!("phone-play-edit-paste-why")) + 16.0;
    let rect = Rect::from_min_size(pos2(left, y), vec2(pen.wide() - 2.0 * M, 182.0));
    pen.raised(rect, 20.0, 0.4);
    let inner = rect.shrink(14.0);
    pen.touch.zone(field, inner.intersect(pen.ui.clip_rect()), 3, super::owner::Kind::Handle);
    let mut inside = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner));
    inside.shrink_clip_rect(inner);
    let edit = egui::TextEdit::multiline(&mut draft.text).id(field).char_limit(EDIT_CHARS).frame(egui::Frame::NONE).margin(Margin::ZERO)
        .font(look::typed(Role::Row, pen.look.text).font).text_color(pen.look.ink).hint_text(tr!("phone-play-edit-paste-hint"))
        .desired_rows(7).desired_width(inner.width());
    let response = egui::ScrollArea::vertical().id_salt(field).max_height(inner.height()).show(&mut inside, |ui| ui.add(edit)).inner;
    if response.has_focus() {
        // The keyboard's Return makes a new line here (src/platform/android/typing.rs).
        pen.ui.ctx().data_mut(|d| d.insert_temp(response.id.with("phone-editor"), true));
    }
    if response.changed() {
        draft.changed();
        d.import_error = None;
    }
    let mut y = rect.bottom() + 18.0;
    if draft.pending.is_some() {
        return note(pen, y, tr!("phone-play-edit-saving"));
    }
    let mut parse = false;
    let mut next = left;
    if !draft.text.trim().is_empty() {
        let label = tr!("phone-play-edit-preview");
        parse = pen.pill(id.with("preview"), left, y, label, true).0;
        next += pen.pill_width(label) + 12.0;
    }
    if !draft.text.is_empty() {
        let label = tr!("phone-play-edit-discard");
        if next + pen.pill_width(label) > pen.right - M {
            next = left;
            y += 60.0;
        }
        if pen.pill(id.with("discard"), next, y, label, false).0 {
            pen.ui.memory_mut(|m| m.surrender_focus(field));
            app.mobile.edit.change = Some(Change::Discard);
        }
        y += 60.0;
    }
    if parse {
        pen.ui.memory_mut(|m| m.surrender_focus(field));
        preview(&mut app.mobile.edit, d, pen.ui.ctx(), true);
    }
    y
}

fn credits(pen: &mut Pen, id: Id, mut y: f32, lyrics: &Lyrics) -> f32 {
    let Some(credit) = &lyrics.unison else { return y };
    for (i, (text, link)) in karaoke::unison_parts(credit).into_iter().enumerate() {
        let Some(link) = link else { continue };
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 48.0));
        y = rect.bottom();
        if !pen.sees(rect) {
            continue;
        }
        let tap = pen.tap(id.with(i), rect);
        pen.lit(rect, tap.press);
        pen.write(pos2(pen.left + M, rect.center().y), Align::Min, Role::Body, &text, pen.look.ink2, pen.wide() - 2.0 * M - 32.0);
        pen.draw_icon(pos2(pen.right - M - 12.0, rect.center().y), Icon::Path("M6 18 18 6M6 6h12v12"), 18.0, pen.look.ink2);
        if tap.tapped {
            platform::get().open_url(&link);
        }
    }
    y
}

/// Android parcels clipboard strings as UTF-16. Leave room for metadata and other
/// transfers, including on the single-line path for an unbroken transcript.
fn clipboard(text: &str, success: &'static str) -> Option<&'static str> {
    if text.encode_utf16().nth(COPY_UNITS).is_some() {
        return Some(tr!("phone-play-edit-copy-limit"));
    }
    platform::get().copy(text);
    // On Android the clipboard call is asynchronous. Let the system acknowledge it.
    (!platform::PHONE).then_some(success)
}

fn copy(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let Some(l) = app.lyric_choice() else { return y };
    let mut message = None;
    if pen.pill(id.with("all"), pen.left + M, y, tr!("player-copy-lyrics"), true).0 {
        message = clipboard(&lyrics::copy_text(l), tr!("player-lyrics-copied"));
    }
    let mut y = note(pen, y + 66.0, tr!("phone-play-edit-copy-why")) + 12.0;
    for (i, line) in l.lines.iter().enumerate().filter(|(_, line)| !line.instrumental) {
        if line.text.trim().is_empty() && line.parts.is_empty() {
            continue;
        }
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 56.0));
        y = rect.bottom();
        if !pen.sees(rect) {
            continue;
        }
        let text = words(line);
        let tap = pen.tap(id.with(("line", l.provider, i)), rect);
        pen.lit(rect, tap.press);
        pen.write(pos2(pen.left + M, rect.center().y), Align::Min, Role::Row, &excerpt(&text), pen.look.ink, rect.width() - 2.0 * M - 42.0);
        pen.draw_icon(pos2(pen.right - M - 12.0, rect.center().y), Icon::Glyph(icon::COPY), 18.0, pen.look.ink3);
        if tap.tapped {
            message = clipboard(&text, tr!("player-lyric-line-copied"));
        }
    }
    y = credits(pen, id.with("credits"), y, l);
    if let Some(message) = message {
        app.toast(message);
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::nav;
    use crate::model::Track;

    fn song(id: &str) -> Track {
        Track { id: id.into(), title: "Short track".into(), duration: Some(125), ..Default::default() }
    }

    #[test]
    fn a_cancelled_picker_cannot_replace_the_draft_or_the_next_file() {
        let mut app = App::for_tests();
        let size = [360.0, 640.0];
        let ctx = app.ctx.clone();
        app.play_loose(vec![song("a")], 0);
        listening::open(&mut app, listening::Page::Edit);
        app.mobile.edit.tab = Tab::Paste;
        app.mobile.edit.drafts.entry("a".into()).or_default().text = "My draft".into();
        app.frame(size, 0.1);
        let Some(Dialog::ManualLyrics(d)) = &app.dialog else { panic!("editor") };
        let old = d.picked_import.clone();
        app.mobile.edit.importing = Some(Arc::new(AtomicBool::new(false)));
        app.frame(size, 0.2);
        assert!(nav::back(&mut app, &ctx));
        assert!(listening::active(&app) && app.mobile.edit.importing.is_none());
        *old.lock().unwrap() = Some(Ok(lyrics::from_local_file("Earlier file", 125000).unwrap()));
        // Android's Cancel returns without a file.
        app.mobile.edit.importing = Some(Arc::new(AtomicBool::new(true)));
        app.frame(size, 0.3);
        assert!(app.mobile.edit.change.is_none() && app.mobile.edit.importing.is_none());
        assert_eq!(app.mobile.edit.drafts["a"].text, "My draft");
        let Some(Dialog::ManualLyrics(d)) = &app.dialog else { panic!("editor") };
        let file = std::env::temp_dir().join(format!("umbra-{}.LRC", uuid::Uuid::new_v4()));
        std::fs::write(&file, "[00:01.00]New file\n[00:04.25]Another line").unwrap();
        let picked = read_file(&file, 125000);
        std::fs::remove_file(file).unwrap();
        *d.picked_import.lock().unwrap() = Some(picked);
        app.mobile.edit.importing = Some(Arc::new(AtomicBool::new(true)));
        app.frame(size, 0.4);
        let Some(Change::Use(lyrics)) = &app.mobile.edit.change else { panic!("import confirmation") };
        assert_eq!(lyrics.lines[0].text, "New file");
        assert_eq!(lyrics.lines[1].start, 4250);
        nav::clip(&mut app);
        assert!(app.dialog.is_none() && !listening::active(&app) && app.mobile.edit.change.is_none());
        assert_eq!(app.mobile.edit.drafts["a"].text, "My draft");
        assert!(!app.asked().iter().any(|r| matches!(r, Req::SaveCustomLyrics { .. })));
    }

    #[test]
    fn only_a_focused_lyrics_draft_requests_a_multiline_keyboard() {
        let mut app = App::for_tests();
        let size = [480.0, 1067.0];
        let ctx = app.ctx.clone();
        let lines = || ctx.memory(|m| m.focused()).filter(|id| ctx.data(|d| d.get_temp::<bool>(id.with("phone-editor"))) == Some(true));
        app.play_loose(vec![song("a")], 0);
        listening::open(&mut app, listening::Page::Edit);
        app.mobile.edit.tab = Tab::Paste;
        app.frame(size, 0.1);
        assert_eq!(lines(), None);
        let id = Id::unique(("m-edit", "a"));
        let paste = id.with("pasted");
        ctx.memory_mut(|m| m.request_focus(paste));
        let enter = |pressed| egui::Event::Key {
            key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE,
        };
        app.frame_with(size, 0.2, vec![egui::Event::Text("one".into()), enter(true), enter(false), egui::Event::Text("two".into())]);
        assert_eq!(lines(), Some(paste));
        assert_eq!(app.mobile.edit.drafts["a"].text, "one\ntwo");
        app.mobile.edit.tab = Tab::Search;
        ctx.memory_mut(|m| m.request_focus(id.with("title")));
        app.frame(size, 0.3);
        assert!(ctx.memory(|m| m.has_focus(id.with("title"))));
        assert_eq!(lines(), None);
    }

    #[test]
    fn unsupported_files_never_go_to_the_plain_text_parser() {
        assert_eq!(read_file(std::path::Path::new("unrelated.json"), 8000).unwrap_err(), tr!("phone-play-import-format"));
    }

    #[test]
    fn oversized_pastes_and_clipboard_parcels_are_rejected_whole() {
        let text = "🎵".repeat(EDIT_CHARS);
        assert!(fits(&text, EDIT_CHARS));
        assert!(!fits(&text, EDIT_CHARS - 1));
        assert_eq!(clipboard(&(text + "a"), "unused"), Some(tr!("phone-play-edit-copy-limit")));
        assert_eq!(clipboard(&"a".repeat(1_100_000), "unused"), Some(tr!("phone-play-edit-copy-limit")));
    }

    #[test]
    fn only_unison_has_a_service_and_submitter_link() {
        let app = App::for_tests();
        let mut touch = super::super::touch::Touch::default();
        app.ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 640.0));
            let mut pen = Pen::new(&app, ui, &mut touch, rect, 0.0);
            let id = Id::unique("credits");
            let mut l = lyrics::from_local_file("Sample", 8000).unwrap();
            assert_eq!(credits(&mut pen, id, 100.0, &l), 100.0);
            l.unison = Some(lyrics::UnisonCredit { video_id: "song1".into(), submitter: Some(("Sam".into(), "test".into())) });
            assert_eq!(credits(&mut pen, id, 100.0, &l), 196.0);
        }).textures_delta.clear();
    }

    #[test]
    fn only_a_matching_success_releases_a_draft() {
        let mut app = App::for_tests();
        app.play_loose(vec![song("a"), song("b")], 0);
        let words = || lyrics::from_local_file("My draft", 125000).unwrap();
        app.mobile.edit.drafts.entry("a".into()).or_default().text = "My draft".into();
        apply(&mut app, "a", Change::Draft(words(), 0));
        let first = app.lyric_edits.of("a");
        assert_eq!(app.mobile.edit.drafts["a"].pending, Some(first));
        saved(&mut app, "a", first, false);
        let draft = app.mobile.edit.drafts.get_mut("a").unwrap();
        assert!(draft.failed && draft.pending.is_none() && draft.text == "My draft");
        draft.changed();
        apply(&mut app, "a", Change::Draft(words(), 1));
        let retry = app.lyric_edits.of("a");
        saved(&mut app, "a", first, true);
        assert_eq!(app.mobile.edit.drafts["a"].pending, Some(retry));
        let draft = app.mobile.edit.drafts.get_mut("a").unwrap();
        draft.text = "Edited again".into();
        draft.changed();
        saved(&mut app, "a", retry, true);
        assert_eq!(app.mobile.edit.drafts["a"].text, "Edited again");
        let updated = lyrics::from_local_file("Edited again", 125000).unwrap();
        apply(&mut app, "a", Change::Draft(updated, 2));
        let last = app.lyric_edits.of("a");
        app.next();
        app.pass(0.1);
        app.mobile.edit.drafts.entry("b".into()).or_default().text = "Second song".into();
        saved(&mut app, "a", last, true);
        assert!(!app.mobile.edit.drafts.contains_key("a"));
        assert_eq!(app.mobile.edit.drafts["b"].text, "Second song");
        apply(&mut app, "b", Change::Discard);
        assert!(app.mobile.edit.drafts.is_empty());
    }

    #[test]
    fn an_edit_stays_with_its_recording_even_across_a_screen_off_skip() {
        let mut app = App::for_tests();
        let size = [360.0, 640.0];
        app.play_loose(vec![song("a"), song("b")], 0);
        listening::open(&mut app, listening::Page::Edit);
        app.frame(size, 0.1);
        let Some(Dialog::ManualLyrics(mut d)) = app.dialog.take() else { panic!("editor") };
        d.title = "  New title  ".into();
        ask(&mut app, &mut d);
        assert!(app.asked().iter().any(|r| matches!(r, Req::ManualLyricsSearch { video_id, generation, title, duration: Some(125), .. }
            if video_id == "a" && *generation == d.generation && title == "New title")));
        app.dialog = Some(Dialog::ManualLyrics(d));
        app.mobile.edit.drafts.entry("a".into()).or_default().text = "Remember this".into();
        app.screen_off(1.0, |_| {});
        app.next();
        app.frame(size, 1.2);
        assert!(app.dialog.is_none() && !listening::active(&app));
        assert_eq!(app.mobile.edit.drafts["a"].text, "Remember this");
        apply(&mut app, "a", Change::Reset);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::ClearCustomLyrics { .. })));
    }

    #[test]
    fn preview_and_back_keep_the_draft_and_reset_needs_its_own_answer() {
        let mut app = App::for_tests();
        let size = [480.0, 1067.0];
        let ctx = app.ctx.clone();
        app.play_loose(vec![song("a")], 0);
        listening::open(&mut app, listening::Page::Edit);
        app.mobile.edit.tab = Tab::Paste;
        app.mobile.edit.drafts.entry("a".into()).or_default().text = "[00:01.00]First test line\n[00:03.00]Second test line".into();
        for i in 1..16 {
            app.frame(size, i as f64 / 30.0);
        }
        let out = app.frame(size, 0.55);
        let pos = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == tr!("phone-play-edit-preview") => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        }).expect("Preview");
        for (time, pressed) in [(0.6, true), (0.65, false)] {
            let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, time, vec![egui::Event::PointerMoved(pos), button]);
        }
        for i in 1..=100 {
            if app.mobile.edit.importing.is_none() { break; }
            std::thread::sleep(std::time::Duration::from_millis(2));
            app.frame(size, 0.65 + i as f64 / 60.0);
        }
        assert!(matches!(app.mobile.edit.change, Some(Change::Draft(_, 0))));
        assert!(nav::back(&mut app, &ctx));
        assert!(app.mobile.edit.change.is_none() && !app.mobile.edit.drafts["a"].text.is_empty() && listening::active(&app));
        assert!(!app.asked().iter().any(|r| matches!(r, Req::SaveCustomLyrics { .. })));
        let words = lyrics::from_local_file(&app.mobile.edit.drafts["a"].text, 125000).unwrap();
        assert_eq!(lyrics::copy_text(&words), "First test line\nSecond test line");
        apply(&mut app, "a", Change::Use(words));
        assert!(app.asked().iter().any(|r| matches!(r, Req::SaveCustomLyrics { video_id, .. } if video_id == "a")));
        app.lyrics_custom = true;
        app.mobile.edit.change = Some(Change::Reset);
        assert!(nav::back(&mut app, &ctx) && app.lyrics_custom);
        apply(&mut app, "a", Change::Reset);
        assert!(app.asked().iter().any(|r| matches!(r, Req::ClearCustomLyrics { track, .. } if track.id == "a")));
        assert!(!app.lyrics_custom);
        assert!(nav::back(&mut app, &ctx) && app.dialog.is_none());
    }
}
