//! Find, sort and select in a collection. Opening the sheet does not leave the list.

use std::sync::Arc;

use egui::{Align, Context, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::{Action, App, Page, actions, find::Sort, pages, widgets};
use super::draw::Horizon;
use super::layout;
use super::look::{self, Role};
use super::motion::Feel;
use super::owner::Kind;
use super::parts::{ICON_SHARE, Icon, M, PLAY_NEXT, Pen};
use super::{nav, selection};
use crate::model::{Card, Target};
use crate::playlist_export::Format;
use crate::theme::{self, icon};
use crate::transfer::listen;

const SORT: &str = "M8 20V4m-4 4 4-4 4 4m4-4v16m-4-4 4 4 4-4";
const DESCRIPTION: &str = "M5 5h14M5 10h14M5 15h14M5 20h8";

#[derive(Default)]
pub struct State {
    sheet: Option<Sheet>,
    typing: Option<Page>,
    keyboard: bool,
    /// Open collection id, song revision, total seconds.
    pub(super) duration: Option<(String, u64, u64)>,
}

struct Sheet {
    page: Page,
    panel: Panel,
    closing: bool,
    pull: f32,
}

enum Panel {
    More,
    Card(Card),
    Sort,
    Export,
    Save(String, serde_json::Value),
}

fn field_id() -> Id {
    Id::unique("m-find-list")
}

pub fn active(app: &App) -> bool {
    let s = &app.mobile.list_tools;
    !app.settings_open && !app.np_open && (
        s.sheet.as_ref().is_some_and(|s| !s.closing && s.page == app.page)
        || s.typing.as_ref() == Some(&app.page)
        || app.find.searching(&app.page)
    )
}

pub fn back(app: &mut App, ctx: &Context) -> bool {
    if !active(app) {
        return false;
    }
    if let Some(s) = &mut app.mobile.list_tools.sheet && !s.closing && s.page == app.page {
        if matches!(s.panel, Panel::Save(..)) {
            s.panel = Panel::Sort;
        } else if matches!(s.panel, Panel::Export) {
            s.panel = Panel::More;
        } else {
            s.closing = true;
        }
    } else {
        ctx.memory_mut(|m| m.surrender_focus(field_id()));
        app.mobile.list_tools.typing = None;
        app.find.clear_query();
    }
    true
}

pub fn cards(app: &App, cards: &[Card]) -> Arc<[usize]> {
    app.find.mobile_cards(&app.page, cards, None, None)
}

/// Reserve room for Clear even while the field is empty, so typing cannot move it.
fn tool_offset(width: f32, text: f32, buttons: usize) -> f32 {
    let remaining = width - 2.0 * M - buttons as f32 * 48.0;
    if buttons > 0 && remaining < 39.0 + 48.0 + 100.0 * text { 50.0 } else { 0.0 }
}

fn edit_area(rect: Rect, clear: bool) -> Rect {
    let left = if rect.width() < 185.0 { 14.0 } else { 39.0 };
    let x = rect.left() + left;
    let end = rect.right() - if clear { 48.0 } else { 12.0 };
    Rect::from_min_max(pos2(x, rect.top()), pos2(end.max(x + 1.0), rect.bottom()))
}

/// Above a grid or a song list. Selection has its own toolbar in the same place.
pub fn tools(app: &mut App, pen: &mut Pen, y: f32, key: Id) -> f32 {
    if let Some(end) = selection::tools(app, pen, y, key) {
        return end;
    }
    let key = key.with("tools");
    let collection = matches!(app.page, Page::Album(_) | Page::Playlist(_));
    let selectable = pages::selectable(app, &app.page).is_some_and(|(tracks, _)| !tracks.is_empty());
    let sortable = !matches!(app.page, Page::Album(_)) && !app.find.holding(&app.page);
    let buttons = usize::from(collection) + usize::from(selectable) + usize::from(sortable);
    let offset = if !collection || selectable { tool_offset(pen.wide(), pen.look.text, buttons) } else { 0.0 };
    let mid = y + 26.0 + offset;
    let mut edge = pen.right - M + 8.0;
    if collection {
        let Some(o) = app.page_list().and_then(|id| app.lists.get(id)) else { return y };
        let c = &o.c;
        let target = if c.is_album { Target::Album(c.id.clone()) } else { Target::Playlist(c.id.clone()) };
        if selectable || !c.thumbs.is_empty() || c.description.as_ref().is_some_and(|d| !d.trim().is_empty()) || actions::shareable(&target) || (app.logged_in && c.owned) {
            more(app, pen, key.with("more"), pos2(edge - 24.0, mid));
            edge -= 48.0;
        }
        if !selectable {
            return if edge < pen.right - M { y + 58.0 } else { y };
        }
    }
    if selectable {
        if pen.icon(key.with("select"), pos2(edge - 24.0, mid), Icon::Glyph(icon::LIST_CHECKS), 21.0, pen.look.ink2) {
            selection::start(app);
        }
        edge -= 48.0;
    }
    if sortable {
        let at = pos2(edge - 24.0, mid);
        let mut sorted = app.find.reordered(&app.page);
        let mut busy = false;
        if let Page::Playlist(id) = &app.page && let Some(o) = app.lists.get(id).filter(|o| !o.c.sorts.is_empty()) {
            if sorted {
                app.find.set_sort(&app.page, Sort::Default);
            }
            sorted = o.c.sorts.iter().any(|s| s.on && !s.manual);
            busy = app.sorting.contains_key(id) || app.lists.loading(id) || app.lists.moving(id);
        }
        if busy {
            pen.draw_icon(at, Icon::Path(SORT), 20.0, pen.look.ink3);
        } else if pen.icon(key.with("sort"), at, Icon::Path(SORT), 20.0, pen.look.ink2) {
            open(app, pen, Panel::Sort);
        }
        if sorted {
            pen.ui.painter().circle_filled(at + vec2(11.0, -11.0), 2.5, pen.look.ink);
        }
        edge -= 48.0;
    }
    let right = if offset > 0.0 { pen.right - M } else { edge - 8.0 };
    let rect = Rect::from_min_max(pos2(pen.left + M, y + 2.0), pos2(right, y + 50.0));
    if pen.sees(rect) || pen.ui.memory(|m| m.has_focus(field_id())) {
        field(app, pen, rect, selectable);
    }
    y + 58.0 + offset
}

fn field(app: &mut App, pen: &mut Pen, rect: Rect, songs: bool) {
    let id = field_id();
    let look = pen.look.clone();
    let clear = !app.find.query(&app.page).is_empty();
    let tap = pen.tap(id.with("box"), rect);
    pen.raised(rect.shrink2(vec2(0.0, 3.0)), 21.0, tap.press);
    if rect.width() >= 185.0 {
        widgets::icon_at(pen.ui, rect.left_center() + vec2(21.0, 0.0), icon::SEARCH, 17.0, look.ink3);
    }
    let inner = edit_area(rect, clear);
    let mut ui = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    ui.set_clip_rect(inner.intersect(pen.ui.clip_rect()));
    let font = look::typed(Role::Body, look.text).font;
    let hint = if songs { tr!("ui-find-list") } else { tr!("phone-lib-find") };
    let edit = egui::TextEdit::singleline(app.find.query_mut(&app.page))
        .id(id).frame(egui::Frame::NONE).margin(Margin::ZERO)
        .font(font.clone()).text_color(look.ink)
        .hint_text(RichText::new(hint).font(font).color(look.ink3))
        .desired_width(inner.width());
    let response = ui.add(edit);
    // After the field: a tap beside its words counts as one elsewhere there.
    if tap.tapped {
        response.request_focus();
    }
    if clear && pen.icon(id.with("x"), rect.right_center() - vec2(24.0, 0.0), Icon::Glyph(icon::X), 15.0, look.ink2) {
        app.find.clear_query();
        response.request_focus();
    }
    let focused = response.has_focus();
    let keyboard = crate::platform::get().insets().keyboard > 0.0;
    if focused && (response.gained_focus() || (keyboard && !app.mobile.list_tools.keyboard)) {
        // Make room for the first few matches above the keyboard.
        let by = rect.top() - pen.top - 58.0;
        if by > 0.0 {
            pen.touch.nudge(nav::page_id(app), by, pen.screen.height());
        }
    }
    app.mobile.list_tools.typing = focused.then(|| app.page.clone());
    app.mobile.list_tools.keyboard = keyboard;
}

pub fn more(app: &mut App, pen: &mut Pen, id: Id, at: egui::Pos2) {
    if pen.dots(id, at) {
        open(app, pen, Panel::More);
    }
}

fn open(app: &mut App, pen: &mut Pen, panel: Panel) {
    pen.ui.memory_mut(|m| m.surrender_focus(field_id()));
    app.mobile.list_tools.typing = None;
    app.mobile.list_tools.sheet = Some(Sheet { page: app.page.clone(), panel, closing: false, pull: 0.0 });
    pen.touch.to_top(Id::unique("m-list-choices"));
}

enum Choice {
    Apply(Action),
    EditTracks,
    Collaborate,
    Export,
    Sort(Sort),
    Order(usize),
    Confirm,
    Cancel,
    Current,
}

struct Row {
    icon: Option<Icon>,
    title: String,
    choice: Choice,
}

fn row(icon: Icon, title: &str, action: Action) -> Row {
    Row { icon: Some(icon), title: title.into(), choice: Choice::Apply(action) }
}

fn option(title: &str, on: bool, choice: Choice) -> Row {
    Row { icon: on.then_some(Icon::Glyph(icon::CHECK)), title: title.into(), choice: if on { Choice::Current } else { choice } }
}

fn actions_for(app: &mut App) -> Vec<Row> {
    let Some(id) = app.page_list().map(str::to_owned) else { return Vec::new() };
    let view = app.collection_view(&id);
    let Some(o) = app.lists.get(&id) else { return Vec::new() };
    let c = &o.c;
    let target = if c.is_album { Target::Album(id.clone()) } else { Target::Playlist(id.clone()) };
    let mut rows = Vec::new();
    if let Some(first) = c.tracks.iter().find(|t| !(app.hide_explicit && t.explicit)) {
        if o.complete || !listen::is(&id) {
            rows.push(row(Icon::Path(PLAY_NEXT), tr!("player-play-next"), Action::QueueCollection(target.clone(), true)));
            rows.push(row(Icon::Glyph(icon::LIST_MUSIC), tr!("ui-add-queue"), Action::QueueCollection(target.clone(), false)));
        }
        if !c.is_show() {
            rows.push(row(Icon::Glyph(icon::RADIO), tr!("player-start-radio"), pages::radio(first, &c.mix)));
        }
    }
    if let Some(save) = view.save_id {
        let name = if view.saved { tr!("ui-remove-library") } else { tr!("ui-save-library") };
        rows.push(row(Icon::Glyph(icon::LIBRARY), name, Action::SaveToLibrary(Target::Playlist(save), !view.saved)));
    }
    let manage = view.own && super::list_order::editable(app, &id);
    if manage {
        rows.push(row(Icon::Glyph(icon::SETTINGS), tr!("dialog-edit-playlist"), Action::EditPlaylist));
        if !c.tracks.is_empty() {
            rows.push(Row { icon: Some(Icon::Glyph(icon::LIST_CHECKS)), title: tr!("phone-lib-edit-tracks").into(), choice: Choice::EditTracks });
        }
        if super::collaborate::available(app) {
            rows.push(Row { icon: Some(Icon::Glyph(icon::USERS)), title: tr!("ui-collaborate").into(), choice: Choice::Collaborate });
        }
    }
    if let Some(kept) = view.kept {
        rows.push(row(Icon::Glyph(if kept { icon::CHECK } else { icon::DOWNLOAD }), tr!("ui-keep-downloaded"), Action::KeepDownloaded(id.clone(), !kept)));
    }
    if !c.is_album && let Some((i, label, action)) = super::pins::playlist(app, &id) {
        rows.push(row(i, label, action));
    }
    if actions::shareable(&target) {
        rows.push(row(ICON_SHARE, tr!("ui-share"), Action::Share(target)));
    }
    if exports_of(app, &id) {
        rows.push(Row { icon: Some(Icon::Glyph(icon::UPLOAD)), title: tr!("dialog-export-playlist").into(), choice: Choice::Export });
    }
    if let Some(description) = c.description.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        rows.push(row(Icon::Path(DESCRIPTION), tr!("dialog-description"), Action::Description(c.title.clone(), description.into())));
    }
    if !c.thumbs.is_empty() {
        rows.push(row(Icon::Glyph(icon::EXPAND), tr!("phone-lib-cover"), Action::PreviewAlbumCover(c.thumbs.clone())));
    }
    if manage {
        rows.push(row(Icon::Glyph(icon::TRASH_2), tr!("ui-delete"), Action::DeletePlaylist));
    }
    rows
}

fn exports_of(app: &App, id: &str) -> bool {
    app.lists.get(id).is_some_and(|o| !o.c.is_album && !o.c.is_show()) && !listen::is(id) && !crate::ytm::library_artist(id)
}

/// The file's kinds. Where it goes is asked by Android.
fn exports(app: &App) -> Vec<Row> {
    let Some(id) = app.page_list().filter(|id| exports_of(app, id)) else { return Vec::new() };
    let title = app.lists.get(id).map(|o| o.c.title.clone()).unwrap_or_default();
    [(Format::Csv, tr!("dialog-export-csv")), (Format::Json, tr!("dialog-export-json"))].into_iter()
        .map(|(format, name)| row(Icon::Glyph(icon::UPLOAD), name, Action::ExportPlaylist { id: id.to_owned(), title: title.clone(), format }))
        .collect()
}

fn sorts(app: &App) -> Vec<Row> {
    if app.find.holding(&app.page) {
        return Vec::new();
    }
    if let Page::Playlist(id) = &app.page && let Some(o) = app.lists.get(id).filter(|o| !o.c.sorts.is_empty()) {
        if !app.logged_in || app.sorting.contains_key(id) || app.lists.loading(id) || app.lists.moving(id) {
            return Vec::new();
        }
        return o.c.sorts.iter().enumerate().map(|(i, s)| option(&s.name, s.on, Choice::Order(i))).collect();
    }
    let now = app.find.sort(&app.page);
    pages::sort_options(&app.page).into_iter().map(|(s, name)| option(name, now == s, Choice::Sort(s))).collect()
}

fn choose(app: &mut App, pen: &mut Pen, sheet: &mut Sheet, choice: Choice) {
    sheet.closing = true;
    match choice {
        Choice::Apply(a) => pen.acts.push(a),
        Choice::EditTracks => super::list_order::open(app),
        Choice::Collaborate => super::collaborate::open(app),
        Choice::Export => {
            sheet.panel = Panel::Export;
            sheet.closing = false;
            pen.touch.to_top(Id::unique("m-list-choices"));
        }
        Choice::Sort(sort) => app.find.set_sort(&app.page, sort),
        Choice::Order(i) => {
            if let Some(s) = app.page_list().and_then(|id| app.lists.get(id)).and_then(|o| o.c.sorts.get(i)) {
                sheet.panel = Panel::Save(s.name.clone(), s.actions.clone());
                sheet.closing = false;
                pen.touch.to_top(Id::unique("m-list-choices"));
            }
        }
        Choice::Confirm => {
            if let Panel::Save(name, actions) = &sheet.panel && let Page::Playlist(id) = &app.page
                && app.logged_in && !app.sorting.contains_key(id) && !app.lists.loading(id) && !app.lists.moving(id)
                && app.lists.get(id).is_some_and(|o| o.c.owned && o.c.sorts.iter().any(|s| !s.on && s.name == *name && s.actions == *actions))
            {
                pen.acts.push(Action::SortPlaylist(id.clone(), actions.clone()));
            }
        }
        Choice::Cancel | Choice::Current => {}
    }
}

pub fn overlay(app: &mut App, pen: &mut Pen) {
    if let Some(card) = pen.card_menu.take() {
        open(app, pen, Panel::Card(card));
    }
    let Some(mut sheet) = app.mobile.list_tools.sheet.take() else { return };
    if sheet.page != app.page || app.settings_open || (app.np_open && !matches!(sheet.panel, Panel::Card(_))) || app.mobile.menu_open {
        return;
    }
    let id = Id::unique("m-list-sheet");
    let ctx = pen.ui.ctx().clone();
    let mut up = pen.touch.spring(&ctx, id, if sheet.closing { 0.0 } else { 1.0 }, 0.0, Feel::LINE).clamp(0.0, 1.0);
    if up == 0.0 && sheet.closing {
        return;
    }
    let (title, rows) = match &sheet.panel {
        Panel::More => (tr!("ui-more-options"), actions_for(app)),
        Panel::Card(card) => (tr!("ui-more-options"), super::pins::choices(app, card).into_iter().map(|(i, label, action)| row(i, label, action)).collect()),
        Panel::Sort => (tr!("ui-sort"), sorts(app)),
        Panel::Export => (tr!("dialog-export-playlist"), exports(app)),
        Panel::Save(..) => (tr!("phone-lib-sort-save"), vec![
            option(tr!("phone-lib-sort-confirm"), false, Choice::Confirm),
            option(tr!("ui-cancel"), false, Choice::Cancel),
        ]),
    };
    if rows.is_empty() {
        return;
    }
    let name = match &sheet.panel {
        Panel::Card(card) => card.title.as_str(),
        Panel::Save(name, _) => name.as_str(),
        _ => app.page_list().and_then(|id| app.lists.get(id)).map(|o| o.c.title.as_str()).unwrap_or(""),
    };
    let head = if matches!(sheet.panel, Panel::Save(..)) { 114.0 } else if name.is_empty() { 68.0 } else { 86.0 };
    let space = layout::sheet(super::dock::room(pen), crate::platform::get().insets().keyboard);
    let len = rows.len() as f32 * layout::LINE + space.foot;
    let high = (head + len).min(space.most);
    if let Some(d) = pen.touch.drag(id) {
        sheet.pull = (sheet.pull + d.by.y).clamp(0.0, high);
        if let Some(v) = d.let_go {
            sheet.closing |= !pen.touch.taken && sheet.pull + v.y * 0.2 > high * 0.4;
            up = (up - sheet.pull / high).max(0.0);
            pen.touch.release(id, up, -v.y / high);
            sheet.pull = 0.0;
            super::pace::need(&ctx, super::pace::Need::Next, "list sheet");
        }
    }
    let full = pen.screen;
    let y = full.bottom() - high * up + sheet.pull;
    let p = pen.ui.painter().clone();
    p.rect_filled(full, 0.0, theme::with_alpha(egui::Color32::BLACK, 0.6 * (up - sheet.pull / high).max(0.0)));
    Horizon { y, sag: layout::SAG, track: None, glow: None, lift: 120.0, line: 1.4, sun: 0.0, ground: pen.look.ground }.paint(&p, full);
    if pen.tap(id.with("outside"), full).tapped {
        sheet.closing = true;
    }
    pen.ui.interact(full.with_min_y(y), id.with("inside"), egui::Sense::click());
    pen.touch.zone(id, full, 2, Kind::Pull { up: false, down: true });
    let w = full.width() - 2.0 * M - 44.0;
    let x = full.left() + M;
    pen.lines(pos2(x, y + 22.0), Align::Min, Role::Heading, title, pen.look.ink, w, 2);
    pen.write(pos2(x, y + head - 23.0), Align::Min, Role::Body, name, pen.look.ink3, w);
    if pen.icon(id.with("close"), pos2(full.right() - 32.0, y + 38.0), Icon::Glyph(icon::X), 17.0, pen.look.ink2) {
        sheet.closing = true;
    }
    let view = Rect::from_min_size(pos2(full.left(), y + head), vec2(full.width(), high - head));
    let at = pen.touch.roll(&ctx, Id::unique("m-list-choices"), view, 2, false, Some(len), 0.0);
    let clip = pen.ui.clip_rect();
    pen.ui.set_clip_rect(clip.intersect(view));
    for (i, row) in rows.into_iter().enumerate() {
        let rect = Rect::from_min_size(view.min + vec2(0.0, i as f32 * layout::LINE - at), vec2(full.width(), layout::LINE));
        if !view.intersects(rect) {
            continue;
        }
        let tap = pen.tap(id.with(("row", &row.title, i)), rect.intersect(view));
        pen.lit(rect, tap.press);
        if let Some(icon) = row.icon {
            pen.draw_icon(pos2(x + 13.0, rect.center().y), icon, 21.0, pen.look.ink2);
        }
        pen.write(pos2(x + 48.0, rect.center().y), Align::Min, Role::Row, &row.title, pen.look.ink, w - 4.0);
        if tap.tapped && !sheet.closing {
            choose(app, pen, &mut sheet, row.choice);
        }
    }
    pen.ui.set_clip_rect(clip);
    app.mobile.list_tools.sheet = Some(sheet);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{Collection, PlaylistSort, Req};
    use crate::model::Track;
    use crate::ui::{LibTab, testing::Tested};

    #[test]
    fn card_find_uses_artist_title_and_current_order_then_back_clears() {
        let mut app = App::for_tests();
        let page = Page::Library(LibTab::Albums);
        app.logged_in = true;
        app.go(page.clone());
        let card = |s: &str| Card {
            title: s.into(), subtitle: "Björk".into(), target: Target::Album(s.into()), thumbs: vec![], links: vec![], round: false, album: None,
        };
        let mut list = [card("Zéro"), card("Blue"), card("Aéro")];
        *app.find.query_mut(&page) = "bjork ero".into();
        assert_eq!(cards(&app, &list).as_ref(), [0, 2]);
        app.find.set_sort(&page, Sort::Title);
        assert_eq!(cards(&app, &list).as_ref(), [2, 0]);
        list[2].subtitle = "Other".into();
        app.find.invalidate();
        assert_eq!(cards(&app, &list).as_ref(), [0]);
        let ctx = app.ctx.clone();
        assert!(back(&mut app, &ctx));
        assert!(!active(&app));
        assert_eq!(cards(&app, &list).as_ref(), [2, 1, 0]);
    }

    fn playlist(owned: bool) -> Tested {
        described(owned, Some("Whole description"))
    }

    fn described(owned: bool, description: Option<&str>) -> Tested {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.go(Page::Playlist("PLtest".into()));
        let load = app.asked().iter().find_map(|r| match r {
            Req::Playlist { id, load, .. } if id == "PLtest" => Some(*load),
            _ => None,
        }).unwrap();
        let sorts = if owned {
            vec![PlaylistSort { name: "Latest first".into(), on: false, manual: false, actions: serde_json::json!([{"x":1}]) }]
        } else {
            Vec::new()
        };
        let c = Collection {
            id: "PLtest".into(), title: "Test list".into(), subtitle: String::new(), tracks: vec![Track { id: "A".into(), title: "Song A".into(), ..Default::default() }],
            count: Some(1), thumbs: vec![], artists: vec![], set_ids: vec![None], is_album: false, save_id: None, description: description.map(Into::into),
            album_credit_videos: vec![], owned, sorts, suggestions_token: None, mix: Some("RDtest".into()),
        };
        app.collection_in(load, c, false);
        app
    }

    #[test]
    fn narrow_find_keeps_text_focus_and_clear_after_typing() {
        for width in [260.0, 360.0] {
            // Android's 130% text zoom reduces the whole logical viewport.
            let size = [width / 1.3, 640.0 / 1.3];
            assert!(tool_offset(size[0], 1.0, 3) >= 48.0);
            let mut app = described(false, None);
            app.frame(size, 0.0);
            app.frame(size, 0.6);
            let touch = |app: &mut Tested, pos: egui::Pos2, time: f64| {
                for (time, pressed) in [(time, true), (time + 0.05, false)] {
                    let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                    app.frame_with(size, time, vec![egui::Event::PointerMoved(pos), button]);
                }
            };
            let mid = size[0].min(size[1] * 0.46) + 76.0 + 26.0;
            touch(&mut app, pos2(M + 10.0, mid), 0.65);
            app.frame_with(size, 0.8, vec![egui::Event::Text("Alpha".into())]);
            let frame = app.frame(size, 0.95);
            assert!(app.ctx.memory(|m| m.has_focus(field_id())));
            let (r, clip) = frame.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Alpha" => Some((Rect::from_min_size(t.pos, t.galley.size()), s.clip_rect)),
                _ => None,
            }).unwrap();
            assert!(clip.expand(1.0).contains_rect(r));
            let clear = pos2(size[0] - M - 24.0, r.center().y);
            assert!(clear.x - 24.0 > r.right());
            touch(&mut app, clear, 1.0);
            assert!(app.find.query(&app.page).is_empty());
        }
    }

    #[test]
    fn list_actions_use_the_mix_and_the_collection_not_the_find_results() {
        let mut app = playlist(false);
        let rows = actions_for(&mut app);
        assert!(rows.iter().any(|r| matches!(&r.choice, Choice::Apply(Action::Mix(t, id)) if t.id == "A" && id == "RDtest")));
        assert!(rows.iter().any(|r| matches!(&r.choice, Choice::Apply(Action::QueueCollection(Target::Playlist(id), false)) if id == "PLtest")));
        assert!(rows.iter().any(|r| matches!(&r.choice, Choice::Apply(Action::SaveToLibrary(Target::Playlist(id), true)) if id == "PLtest")));
        assert!(rows.iter().any(|r| matches!(&r.choice, Choice::Apply(Action::Description(_, s)) if s == "Whole description")));
        app.logged_in = false;
        assert!(!actions_for(&mut app).iter().any(|r| matches!(&r.choice, Choice::Apply(Action::SaveToLibrary(..) | Action::KeepDownloaded(..)))));
    }

    fn tap(app: &mut Tested, time: &mut f64, text: &str) {
        let size = [360.0, 640.0];
        for _ in 0..24 {
            *time += 1.0 / 30.0;
            app.frame(size, *time);
        }
        *time += 1.0 / 30.0;
        let frame = app.frame(size, *time);
        let pos = frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {text}"));
        for pressed in [true, false] {
            *time += 1.0 / 30.0;
            let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, *time, vec![egui::Event::PointerMoved(pos), button]);
        }
        *time += 1.0 / 30.0;
        app.frame(size, *time);
    }

    #[test]
    fn account_order_waits_for_confirmation_and_back_cancels() {
        let (mut app, mut time) = (playlist(true), 0.0);
        app.mobile.list_tools.sheet = Some(Sheet { page: app.page.clone(), panel: Panel::Sort, closing: false, pull: 0.0 });
        tap(&mut app, &mut time, "Latest first");
        let ctx = app.ctx.clone();
        assert!(back(&mut app, &ctx));
        assert!(!app.asked().iter().any(|r| matches!(r, Req::SortPlaylist { .. })));
        tap(&mut app, &mut time, "Latest first");
        tap(&mut app, &mut time, tr!("phone-lib-sort-confirm"));
        assert!(app.asked().iter().any(|r| matches!(r, Req::SortPlaylist { id, .. } if id == "PLtest")));
    }
}
