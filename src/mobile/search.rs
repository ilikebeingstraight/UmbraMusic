//! Search: the field, suggestions and link previews, and YouTube Music's results.

use egui::{Align, Color32, Id, Margin, Rect, RichText, Shape, Stroke, pos2, vec2};

use super::super::{Action, App, Page, pages, shell, vector, widgets};
use super::{content, draw};
use super::look::{self, Role};
use super::nav;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen, ROW};
use super::scopes::{self, Items};
use crate::backend::{Req, SearchSection};
use crate::link::{self, Link};
use crate::model::{Card, Target, Track};
use crate::theme::{self, icon};
use crate::ytm::Spelling;

const FIELD: f32 = 52.0;
const PREVIEW: usize = 5;

pub fn field_id() -> Id {
    Id::unique("m-search-field")
}

pub fn draw(app: &mut App, pen: &mut Pen, q: &str, at: f32) -> f32 {
    if app.xfer.picking.is_some() {
        return super::match_picker::draw(app, pen, q, at);
    }
    if app.mobile.local_search.open {
        return super::local_search::draw(app, pen, at);
    }
    // Rows passing behind the field can't answer a tap there.
    let screen = pen.screen;
    let clip = pen.ui.clip_rect();
    let top = pen.top + 10.0 + FIELD;
    pen.screen = screen.with_min_y(top);
    pen.ui.set_clip_rect(clip.intersect(pen.screen));
    let mut y = top + 8.0 - at;
    let editing = q.is_empty() || app.search_text.trim() != q || pen.ui.memory(|m| m.has_focus(field_id()));
    let terms = app.search_text.trim() == app.suggestions.0
        && (!app.suggestions.1.is_empty() || app.suggestions.2.iter().any(|c| content::search_card(pen, c, app.hide_search_videos)));
    let link = editing.then(|| link::parse(&app.search_text)).flatten();
    if (q.is_empty() || app.search_text.trim() != q) && app.mobile.forget_search.is_none() && link.is_none() {
        y = super::local_search::entry(app, pen, y);
    }
    let end = if let Some(token) = app.mobile.forget_search.take() {
        confirm_forget(app, pen, top + 20.0, token)
    } else if let Some(link) = link {
        preview(app, pen, y + 10.0, link)
    } else if editing && terms {
        suggestions(app, pen, y)
    } else if q.is_empty() || app.search_text.trim() != q {
        if app.search_text.trim().is_empty() {
            pen.nothing(y, Id::unique("m-search-empty"), tr!("phone-search-empty"), "", None);
            y
        } else {
            // Search remains possible even without suggestions or a keyboard action button.
            let (end, tapped) = term(pen, y, Id::unique("m-submit"), app.search_text.trim(), false);
            if tapped.0 {
                submit(app, pen);
            }
            end
        }
    } else {
        results(app, pen, y, q)
    };
    pen.screen = screen;
    pen.ui.set_clip_rect(clip);
    field(app, pen);
    end
}

/// Back can discard an edit without losing the results it was made over.
pub fn cancel(app: &mut App, ctx: &egui::Context) -> bool {
    if app.mobile.local_search.open {
        app.mobile.local_search.close();
        ctx.memory_mut(|m| m.surrender_focus(field_id()));
        return true;
    }
    if app.mobile.forget_search.take().is_some() {
        ctx.memory_mut(|m| m.request_focus(field_id()));
        return true;
    }
    if matches!(&app.page, Page::Search(q) if app.search_text.trim() != q) {
        app.reset_search();
        app.suggest_due = None;
        return true;
    }
    false
}

fn submit(app: &mut App, pen: &mut Pen) {
    app.mobile.forget_search = None;
    pen.ui.memory_mut(|m| m.surrender_focus(field_id()));
    if let Some(link) = link::parse(&app.search_text) {
        pen.acts.push(Action::OpenLink(link, false));
    } else {
        app.submit_search();
    }
    need(pen.ui.ctx(), Need::Next, "search");
}

/// It stays at the top; the page goes under it.
fn field(app: &mut App, pen: &mut Pen) {
    let (look, now) = (pen.look.clone(), pen.now);
    let rect = Rect::from_min_size(pos2(pen.left + M, pen.top + 10.0), vec2(pen.wide() - 2.0 * M, FIELD));
    let p = pen.ui.painter().clone();
    let under = Rect::from_min_max(pen.screen.min, pos2(pen.screen.right(), rect.bottom()));
    p.rect_filled(under, 0.0, look.canvas);
    shell::smooth_vgradient(&p, Rect::from_min_max(under.left_bottom(), pos2(under.right(), rect.bottom() + 18.0)), look.canvas, theme::with_alpha(look.canvas, 0.0));
    let id = field_id();
    let focused = pen.ui.memory(|m| m.has_focus(id));
    pen.raised(rect, 24.0, if focused { 1.0 } else { 0.3 });
    let back = app.search_all_shown().is_some() && !focused;
    let glyph = if back { icon::CHEVRON_LEFT } else { icon::SEARCH };
    let at = pos2(rect.left() + 25.0, rect.center().y);
    if pen.icon(id.with("go"), at, Icon::Glyph(glyph), 20.0, if focused || back { look.ink } else { look.ink3 }) {
        if back {
            app.show_search_all(None);
        } else if app.search_text.trim().is_empty() {
            pen.ui.memory_mut(|m| m.request_focus(id));
        } else {
            submit(app, pen);
        }
    }
    let inner = Rect::from_min_max(pos2(rect.left() + 50.0, rect.top()), pos2(rect.right() - 48.0, rect.bottom()));
    let tap = pen.tap(id.with("box"), inner);
    let font = look::typed(Role::Artist, look.text).font;
    let mut inside = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    inside.set_clip_rect(inner);
    let edit = egui::TextEdit::singleline(&mut app.search_text)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(Margin::ZERO)
        .font(font.clone())
        .text_color(look.ink)
        .hint_text(RichText::new(tr!("nav-search-music")).font(font).color(look.ink3))
        .desired_width(inner.width());
    let resp = inside.add(edit);
    // After the field: a tap beside its words counts as one elsewhere there.
    if tap.tapped {
        resp.request_focus();
    }
    if resp.gained_focus() && app.search_text.is_empty() && app.suggestions.1.is_empty() {
        // What was searched for before.
        app.search_cleared(now);
    }
    if resp.changed() {
        app.mobile.forget_search = None;
        app.search_edited(now);
        pen.top_wanted = true;
    }
    if app.suggest_due.is_some() {
        need(pen.ui.ctx(), Need::In(std::time::Duration::from_millis(230)), "suggest");
    }
    if resp.lost_focus() && pen.ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        submit(app, pen);
    }
    if app.search_text.is_empty() {
        super::identify::button(app, pen, pos2(rect.right() - 26.0, rect.center().y));
    } else if pen.icon(id.with("clear"), pos2(rect.right() - 26.0, rect.center().y), Icon::Glyph(icon::X), 18.0, look.ink2) {
        app.mobile.forget_search = None;
        app.search_cleared(now);
        pen.top_wanted = true;
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
}

fn term(pen: &mut Pen, y: f32, id: Id, text: &str, recent: bool) -> (f32, (bool, bool)) {
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 52.0));
    let right = if recent { rect.right() - M - 48.0 } else { rect.right() - M };
    let tap = pen.tap(id, rect.with_max_x(right));
    pen.lit(rect, tap.press);
    let glyph = if recent { icon::HISTORY } else { icon::SEARCH };
    let mid = rect.center().y;
    widgets::icon_at(pen.ui, pos2(rect.left() + M + 24.0, mid), glyph, 19.0, pen.look.ink3);
    let x = rect.left() + M + 62.0;
    pen.write(pos2(x, mid), Align::Min, Role::Row, text, pen.look.ink, right - x);
    let forget = recent && pen.icon(id.with("forget"), pos2(right + 24.0, mid), Icon::Glyph(icon::TRASH_2), 18.0, pen.look.ink3);
    (rect.bottom(), (tap.tapped, forget))
}

fn suggestions(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    let id = Id::unique(("m-suggest", &app.suggestions.0));
    let mut picked = None;
    for (i, s) in app.suggestions.1.iter().enumerate() {
        let (end, (search, remove)) = term(pen, y, id.with(("term", i, &s.text)), &s.text, app.logged_in && s.forget.is_some());
        if remove {
            app.mobile.forget_search.clone_from(&s.forget);
        } else if search {
            picked = Some(s.text.clone());
        }
        y = end;
    }
    y += 8.0;
    for (i, c) in app.suggestions.2.iter().enumerate() {
        if !content::search_card(pen, c, app.hide_search_videos) {
            continue;
        }
        pen.entry(Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), ROW)), id.with(("hit", i)), c);
        y += ROW;
    }
    if app.mobile.forget_search.is_some() || !pen.acts.is_empty() || pen.menu.is_some() {
        pen.ui.memory_mut(|m| m.surrender_focus(field_id()));
    }
    if let Some(text) = picked {
        app.search_text = text;
        submit(app, pen);
    }
    y
}

/// Equal touch targets, including at the largest text size.
fn pair(pen: &mut Pen, id: Id, y: f32, labels: [&str; 2]) -> Option<usize> {
    let w = (pen.wide() - 2.0 * M - 10.0) / 2.0;
    let mut picked = None;
    for (i, label) in labels.into_iter().enumerate() {
        let rect = Rect::from_min_size(pos2(pen.left + M + i as f32 * (w + 10.0), y), vec2(w, 48.0));
        let tap = pen.tap(id.with(i), rect);
        let rect = rect.shrink(1.5 * tap.press);
        let ink = if i == 0 {
            pen.ui.painter().rect_filled(rect, 24.0, theme::lerp_color(pen.look.ink, pen.look.ink2, tap.press));
            pen.look.canvas
        } else {
            pen.raised(rect, 22.0, tap.press);
            pen.look.ink
        };
        pen.write(rect.center(), Align::Center, Role::Row, label, ink, w - 20.0);
        if tap.tapped {
            picked = Some(i);
        }
    }
    picked
}

/// The token must still belong to this account and the suggestions on display.
fn confirm_forget(app: &mut App, pen: &mut Pen, y: f32, token: String) -> f32 {
    let item = app.suggestions.1.iter().find(|s| s.forget.as_ref() == Some(&token));
    let Some(s) = item.filter(|_| app.logged_in && app.search_text.trim() == app.suggestions.0) else { return y };
    let id = Id::unique(("m-remove-term", &token));
    let w = pen.wide() - 2.0 * M;
    let x = pen.left + M;
    let y = y + pen.lines(pos2(x, y), Align::Min, Role::Heading, tr!("nav-remove-recent-search"), pen.look.ink, w, 2) + 10.0;
    let y = y + pen.lines(pos2(x, y), Align::Min, Role::Artist, &s.text, pen.look.ink2, w, 3) + 20.0;
    match pair(pen, id, y, [tr!("ui-cancel"), tr!("ui-remove")]) {
        Some(i) => {
            if i == 1 {
                app.suggestions.1.retain(|s| s.forget.as_ref() != Some(&token));
                app.suggest_sel = None;
                app.suggest_round += 1;
                app.forgets_pending += 1;
                app.backend.request(Req::ForgetSearch(token));
            }
            pen.ui.memory_mut(|m| m.request_focus(field_id()));
        }
        None => app.mobile.forget_search = Some(token),
    }
    y + 48.0
}

fn link_label(link: &Link) -> &'static str {
    match link {
        Link::Song { .. } | Link::Page(Target::Song(_)) => tr!("link-play-song"),
        Link::Page(Target::Album(_)) => tr!("link-open-album"),
        Link::Page(Target::Playlist(_)) => tr!("link-open-playlist"),
        Link::Page(Target::Artist(_)) | Link::SongArtist { .. } => tr!("link-open-artist"),
        Link::Resolve(_) | Link::Elsewhere(crate::elsewhere::Item::Short(_)) => tr!("link-open"),
        Link::Jam(_) => tr!("nav-listen-together"),
        Link::Theme(_) => tr!("themes-link-install"),
        Link::Elsewhere(item) if item.album() => tr!("link-find-album"),
        Link::Elsewhere(_) => tr!("link-find-song"),
        Link::SpotifyPlaylist(_) => tr!("link-transfer-playlist"),
    }
}

fn preview(app: &mut App, pen: &mut Pen, y: f32, link: Link) -> f32 {
    let id = Id::unique(("m-link", app.search_text.trim()));
    let song = matches!(link, Link::Song { .. });
    let x = pen.left + M;
    let (end, picked) = if song {
        let pic = Rect::from_min_size(pos2(x, y), vec2(68.0, 68.0));
        let (title, line) = match app.link_preview.as_ref().filter(|(l, _)| l == &link).map(|(_, r)| r) {
            Some(Ok(t)) if !pen.shows(t) => {
                pen.write(pos2(x, y + 24.0), Align::Min, Role::Row, tr!("status-no-clean-tracks"), pen.look.ink, pen.wide() - 2.0 * M);
                return y + 48.0;
            }
            Some(Ok(t)) => {
                widgets::paint_song_cover(pen.ui, pic, t, 16.0);
                (t.title.as_str(), t.artist_line())
            }
            other => {
                pen.raised(pic, 16.0, 0.0);
                widgets::icon_at(pen.ui, pic.center(), icon::MUSIC, 26.0, pen.look.ink2);
                (link_label(&link), other.and_then(|r| r.as_ref().err()).map_or_else(|| tr!("ui-loading").to_owned(), Clone::clone))
            }
        };
        let x = pic.right() + 16.0;
        let w = pen.right - M - x;
        pen.write(pos2(x, y + 21.0), Align::Min, Role::Heading, title, pen.look.ink, w);
        pen.write(pos2(x, y + 48.0), Align::Min, Role::Body, &line, pen.look.ink2, w);
        (y + 136.0, pair(pen, id, y + 88.0, [tr!("ui-play"), tr!("ui-add-queue")]))
    } else {
        (y + 48.0, pen.pill(id, x, y, link_label(&link), true).0.then_some(0))
    };
    if let Some(i) = picked {
        pen.ui.memory_mut(|m| m.surrender_focus(field_id()));
        pen.acts.push(Action::OpenLink(link, i == 1));
    }
    end
}

fn results(app: &mut App, pen: &mut Pen, mut y: f32, q: &str) -> f32 {
    let scope = app.scope_for(q);
    let id = Id::unique(("m-found", q, scope as u8));
    if app.logged_in {
        if let Some(picked) = scopes::tabs(pen, y, scope) {
            app.search_all = None;
            app.set_search_scope(picked);
            need(pen.ui.ctx(), Need::Next, "search scope");
        }
        y += scopes::HEIGHT + 4.0;
    }
    let Some(r) = pages::shown_results(&app.search, &app.scoped, q, scope) else {
        return nav::placeholder(app, pen, y);
    };
    let shown = app.search_all_shown();
    let sections = scopes::sections(r, pen, app.hide_search_videos);
    if !sections.is_empty() {
        if let Some(picked) = scopes::categories(pen, y, id.with("categories"), &sections, shown) {
            app.show_search_all(picked);
            need(pen.ui.ctx(), Need::Next, "search section");
            return y + scopes::HEIGHT;
        }
        y += scopes::HEIGHT + 12.0;
    }
    if let Some(kind) = shown {
        let Some(section) = sections.iter().find(|s| s.kind == kind) else {
            // The refresh or a change to the filters left no matches in this section.
            app.show_search_all(None);
            need(pen.ui.ctx(), Need::Next, "search section");
            return y;
        };
        let (end, next_page) = expanded(app, pen, y, id.with(kind), section);
        if next_page {
            pages::search_more(app, q, scope, kind);
        }
        return end;
    }

    y = spelling(pen, y, id, r.spelling.as_ref());
    let top = r.top.as_ref().filter(|c| !matches!(&c.target, Target::Song(t) if !pen.shows(t) || (app.hide_search_videos && t.video)))
        .or_else(|| r.artists.first().filter(|a| a.title.eq_ignore_ascii_case(q)));
    let mut n = 0;
    if let Some(top) = top {
        let down = pen.rise(n);
        y = top_result(pen, y + down, id.with("top"), top) - down + 24.0;
        n += 1;
    }
    let mut picked = None;
    for section in &sections {
        let down = pen.rise(n);
        let (end, all) = summary(app, pen, y + down, id.with(section.kind), section);
        if all {
            picked = Some(section.kind);
        }
        y = end - down + 24.0;
        n += 1;
    }
    for (name, cards, show) in [(tr!("nav-community-playlists"), &r.community, true), (tr!("nav-podcasts"), &r.podcasts, app.show_podcasts)] {
        if !show || cards.is_empty() {
            continue;
        }
        let down = pen.rise(n);
        let next = pen.heading(y + down, id.with(name), name, None, None).0;
        y = pen.cards(next, id.with((name, "row")), &cards.iter().collect::<Vec<_>>()) - down + 24.0;
        n += 1;
    }
    if app.show_podcasts && r.episodes.iter().any(|t| pen.shows(t)) {
        let down = pen.rise(n);
        let id = id.with("episodes");
        let next = pen.heading(y + down, id, tr!("nav-episodes"), None, None).0 - 4.0;
        y = tracks(app, pen, next, id, &r.episodes, Rows::Episodes) - down;
        n += 1;
    }
    pen.settle();
    if n == 0 {
        pen.nothing(y, id, scopes::empty(scope), "", None);
    }
    if picked.is_some() {
        app.show_search_all(picked);
        need(pen.ui.ctx(), Need::Next, "show all");
    }
    y
}

fn spelling(pen: &mut Pen, y: f32, id: Id, spelling: Option<&Spelling>) -> f32 {
    let Some(spelling) = spelling else { return y };
    let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 48.0));
    let (line, ink) = match spelling {
        Spelling::ShowingFor(words) => (tr!("nav-showing-results-for", query = words.as_str()), pen.look.ink3),
        Spelling::DidYouMean(words) => {
            if pen.tap(id.with("meant"), rect).tapped {
                pen.acts.push(Action::Go(Page::Search(words.clone())));
            }
            (tr!("nav-did-you-mean", query = words.as_str()), pen.look.ink)
        }
    };
    pen.write(pos2(pen.left + M, rect.center().y), Align::Min, Role::Body, &line, ink, pen.wide() - 2.0 * M);
    rect.bottom() + 4.0
}

fn summary(app: &App, pen: &mut Pen, y: f32, id: Id, section: &scopes::Section) -> (f32, bool) {
    match &section.items {
        Items::Cards { ranked, all } => {
            let cards = if ranked.is_empty() { all } else { ranked };
            let more = !all.is_empty() || cards.len() > PREVIEW;
            let (y, tapped) = pen.heading(y, id, section.title, None, more.then(|| tr!("nav-show-all")));
            (pen.cards(y, id.with("row"), &cards.iter().take(PREVIEW).collect::<Vec<_>>()), tapped)
        }
        Items::Tracks { rows, more, .. } => {
            let show_all = *more || rows.iter().filter(|t| pen.shows(t)).nth(PREVIEW).is_some();
            let play = section.kind == SearchSection::Songs && app.xfer.picking.is_none();
            let button = if show_all { Some(tr!("nav-show-all")) } else { play.then(|| tr!("ui-play-all")) };
            let (y, tapped) = pen.heading(y, id, section.title, None, button);
            if tapped && !show_all {
                let queue = rows.iter().filter(|t| pen.shows(t)).cloned().collect();
                pen.acts.push(Action::PlayAll(queue));
            }
            let end = tracks(app, pen, y - 4.0, id, rows, Rows::Preview);
            (end, tapped && show_all)
        }
    }
}

/// A full category keeps only its visible rows in the UI. A continuation belongs to its
/// own section and the shared request code also checks the query and scope.
fn expanded(app: &App, pen: &mut Pen, y: f32, id: Id, section: &scopes::Section) -> (f32, bool) {
    match &section.items {
        Items::Cards { ranked, all } => {
            let cards = if all.is_empty() { ranked } else { all };
            (super::catalog::grid(app, pen, y, id, cards), false)
        }
        Items::Tracks { rows, more, loading } => {
            let play = section.kind == SearchSection::Songs && app.xfer.picking.is_none() && rows.iter().any(|t| pen.shows(t));
            let (y, tapped) = pen.heading(y, id, section.title, None, play.then(|| tr!("ui-play-all")));
            if tapped {
                let queue = rows.iter().filter(|t| pen.shows(t)).cloned().collect();
                pen.acts.push(Action::PlayAll(queue));
            }
            let end = tracks(app, pen, y - 4.0, id, rows, Rows::All);
            if *more {
                let load = !*loading && end <= pen.screen.bottom() + 600.0;
                let end = if end < pen.screen.bottom() { pen.waiting(end, 2) } else { end + 2.0 * ROW };
                (end, load)
            } else {
                (end, false)
            }
        }
    }
}

fn visible(screen: Rect, y: f32, len: usize) -> std::ops::Range<usize> {
    let first = ((screen.top() - y) / ROW).floor() as usize;
    let end = ((screen.bottom() - y) / ROW).ceil() as usize;
    first.min(len)..end.min(len)
}

/// Song sections have a preview or the whole list. Episodes are their own queue.
enum Rows { Preview, All, Episodes }

fn tracks(app: &App, pen: &mut Pen, y: f32, id: Id, found: &[Track], mode: Rows) -> f32 {
    let limit = if matches!(mode, Rows::Preview) { PREVIEW.min(found.len()) } else { found.len() };
    let range = visible(pen.screen, y, limit);
    let row = |pen: &mut Pen, i: usize, t: &Track| {
        let rect = Rect::from_min_size(pos2(pen.left, y + i as f32 * ROW), vec2(pen.wide(), ROW));
        if pen.song(rect, id.with((i, &t.id)), t, None) {
            let act = pages::search_play(t, app.xfer.picking.is_some(), &app.playing_song());
            pen.acts.push(match act {
                Action::Open(Target::Song(t)) if matches!(mode, Rows::Episodes) => Action::Play(vec![t], 0),
                other => other,
            });
        }
    };
    if !pen.hide_explicit {
        for i in range {
            row(pen, i, &found[i]);
        }
        return y + limit as f32 * ROW;
    }
    let mut count = 0;
    for (i, t) in found.iter().filter(|t| !t.explicit).take(limit).enumerate() {
        if range.contains(&i) {
            row(pen, i, t);
        }
        count += 1;
    }
    y + count as f32 * ROW
}

/// What the words most likely mean, in its own cover's light.
fn top_result(pen: &mut Pen, y: f32, id: Id, c: &Card) -> f32 {
    const H: f32 = 132.0;
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, H));
    if !pen.sees(rect) {
        return rect.bottom();
    }
    let tap = pen.press(id, rect, true);
    let look = pen.look.clone();
    let shown = rect.shrink(1.5 * tap.press);
    pen.raised(shown, 28.0, tap.press);
    // A few points of the cover stretched over all of it: its colours, and no picture.
    if let Some((tex, uv)) = widgets::cover_texture(pen.ui.ctx(), &c.thumbs, 120) {
        widgets::paint_squircle_image(pen.ui.painter(), tex, shown.shrink(0.5), 28.0, draw::colours(uv), Color32::from_white_alpha(120));
        pen.ui.painter().add(Shape::convex_polygon(widgets::squircle(shown, 28.0), theme::with_alpha(look.canvas, 0.42), Stroke::NONE));
    }
    let pic = Rect::from_min_size(rect.min + vec2(14.0, 14.0), vec2(H - 28.0, H - 28.0));
    pen.picture(pic, c, 20.0);
    let (x, w) = (pic.right() + 16.0, rect.right() - pic.right() - 32.0);
    let song = matches!(c.target, Target::Song(_));
    pen.write(pos2(x, rect.top() + 28.0), Align::Min, Role::Small, tr!("nav-top-result"), look.ink2, w);
    let title = if w < 185.0 || look.text > 1.15 { Role::Heading } else { Role::Title };
    pen.write(pos2(x, rect.top() + 54.0), Align::Min, title, &c.title, look.ink, w);
    pen.write(pos2(x, rect.top() + 81.0), Align::Min, Role::Body, &c.subtitle, look.ink2, w - 42.0);
    let at = pos2(rect.right() - 36.0, rect.bottom() - 34.0);
    if song {
        draw::disc(pen.ui.painter(), at, 20.0);
        pen.play_glyph(at, 6.5, false, Color32::from_rgb(10, 11, 14));
    } else {
        vector::lucide(pen.ui, "M9 18l6-6-6-6", at, 20.0, look.ink2);
    }
    pen.pressed_card(tap, c);
    rect.bottom()
}

/// The field gets the keyboard as the tab opens, when there's nothing in it yet.
pub fn opened(app: &mut App, ctx: &egui::Context) {
    if app.search_text.is_empty() {
        ctx.memory_mut(|m| m.request_focus(field_id()));
        app.search_cleared(ctx.input(|i| i.time));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::SearchResults;
    use crate::ui::testing::Tested;
    use crate::ytm::{Scope, Suggestion};
    use egui::{Event, FullOutput, PointerButton, Pos2};

    const SMALL: [f32; 2] = [360.0, 640.0];
    const TALL: [f32; 2] = [480.0, 1067.0];

    fn track(name: &str) -> Track {
        Track { id: name.into(), title: name.into(), duration: Some(200), ..Default::default() }
    }

    fn answer(scope: Scope) -> SearchResults {
        SearchResults {
            query: "rain".into(), scope, top: None, spelling: None,
            tracks: vec![], tracks_more: None, tracks_more_loading: false,
            videos: vec![], videos_more: None, videos_more_loading: false,
            albums: vec![], artists: vec![], playlists: vec![], all_artists: vec![], all_albums: vec![], all_playlists: vec![],
            community: vec![], podcasts: vec![], episodes: vec![],
        }
    }

    fn label(frame: &FullOutput, text: &str) -> Option<Pos2> {
        frame.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
    }

    fn tap(app: &mut Tested, size: [f32; 2], pos: Pos2, at: f64) {
        for (now, pressed) in [(at, true), (at + 0.05, false)] {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![Event::PointerMoved(pos), button]);
        }
        app.frame(size, at + 0.1);
    }

    #[test]
    fn scope_switches_and_the_selected_section_pages_once() {
        for size in [SMALL, TALL] {
            let mut app = App::for_tests();
            app.logged_in = true;
            app.hide_search_videos = false;
            app.go(Page::Search("rain".into()));
            let mut r = answer(Scope::Everywhere);
            r.tracks_more = Some("songs".into());
            r.videos_more = Some("videos".into());
            r.videos.push(track("Live"));
            app.search = Some(r);
            app.frame(size, 0.1);
            let out = app.frame(size, 1.0);
            let all = nav::page_id(&app);
            tap(&mut app, size, label(&out, tr!("nav-videos")).unwrap(), 1.1);
            app.frame(size, 1.5);
            assert_eq!(app.search_all_shown(), Some(SearchSection::Videos));
            let more: Vec<_> = app.asked().into_iter().filter_map(|req| match req {
                Req::SearchMore { section, token, .. } => Some((section, token)),
                _ => None,
            }).collect();
            assert_eq!(more, [(SearchSection::Videos, "videos".to_owned())]);
            assert_ne!(nav::page_id(&app), all);
            let ctx = app.ctx.clone();
            assert!(nav::back(&mut app, &ctx));
            assert_eq!(nav::page_id(&app), all);
            app.frame(size, 2.0);
            let out = app.frame(size, 2.5);
            tap(&mut app, size, label(&out, tr!("nav-library")).unwrap(), 2.6);
            assert_eq!(app.scope_for("rain"), Scope::Library);
            assert!(app.asked().iter().any(|r| matches!(r, Req::SearchIn { query, scope: Scope::Library } if query == "rain")));
            app.scoped.push(answer(Scope::Library));
            let out = app.frame(size, 3.2);
            assert!(label(&out, "Live").is_none());
            tap(&mut app, size, label(&out, tr!("nav-uploads")).unwrap(), 3.3);
            assert_eq!(app.scope_for("rain"), Scope::Uploads);
            app.logged_in = false;
            app.hide_search_videos = true;
            app.frame(size, 3.5);
            let out = app.frame(size, 4.2);
            assert!(label(&out, tr!("nav-uploads")).is_none() && label(&out, tr!("nav-videos")).is_none());
            assert_eq!(app.scope_for("rain"), Scope::Everywhere);
        }
    }

    #[test]
    fn play_all_replaces_the_queue_even_when_the_first_result_is_playing() {
        for expanded in [false, true] {
            let mut app = App::for_tests();
            app.go(Page::Search("rain".into()));
            app.play_loose(vec![track("A"), track("B")], 0);
            let mut results = answer(Scope::Everywhere);
            results.tracks = vec![track("A"), track("C")];
            app.search = Some(results);
            if expanded {
                app.show_search_all(Some(SearchSection::Songs));
            }
            app.frame(SMALL, 0.1);
            let out = app.frame(SMALL, 1.0);
            tap(&mut app, SMALL, label(&out, tr!("ui-play-all")).unwrap(), 1.1);
            assert_eq!(app.current_id(), Some("A"));
            assert_eq!(app.queue.entries.iter().map(|e| e.track.id.as_str()).collect::<Vec<_>>(), ["A", "C"]);
        }
    }

    #[test]
    fn recent_search_removal_requires_a_current_token_and_confirmation() {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.go(Page::Search(String::new()));
        app.suggestions.1.push(Suggestion { text: "night".into(), forget: Some("one".into()) });
        app.frame(SMALL, 0.1);
        let out = app.frame(SMALL, 1.0);
        let remove = pos2(SMALL[0] - M - 24.0, label(&out, "night").unwrap().y);
        tap(&mut app, SMALL, remove, 1.1);
        assert_eq!(app.mobile.forget_search.as_deref(), Some("one"));
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx));
        app.frame(SMALL, 1.4);
        assert!(app.mobile.forget_search.is_none());
        assert!(!app.asked().iter().any(|r| matches!(r, Req::ForgetSearch(_))));
        tap(&mut app, SMALL, remove, 1.5);
        let out = app.frame(SMALL, 1.8);
        tap(&mut app, SMALL, label(&out, tr!("ui-remove")).unwrap(), 1.9);
        assert!(app.suggestions.1.is_empty());
        assert!(app.asked().iter().any(|r| matches!(r, Req::ForgetSearch(token) if token == "one")));
        app.mobile.forget_search = Some("one".into());
        assert!(label(&app.frame(SMALL, 2.3), tr!("ui-remove")).is_none());
        assert!(app.mobile.forget_search.is_none());
    }

    #[test]
    fn jam_and_playlist_links_open_their_pages_from_both_submit_paths() {
        for (text, page) in [
            ("umbramusic://jam/ABC234", Page::Jam),
            ("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc", Page::Transfer),
        ] {
            for keyboard in [false, true] {
                let mut app = App::for_tests();
                app.go(Page::Search(String::new()));
                app.search_text = text.to_owned();
                let link = link::parse(text).unwrap();
                app.frame(SMALL, 0.1);
                app.ctx.memory_mut(|m| m.request_focus(field_id()));
                let out = app.frame(SMALL, 1.0);
                if keyboard {
                    let enter = Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
                    app.frame_with(SMALL, 1.1, vec![enter]);
                } else {
                    tap(&mut app, SMALL, label(&out, link_label(&link)).unwrap(), 1.1);
                }
                app.frame(SMALL, 1.5);
                app.frame(SMALL, 1.6);
                assert_eq!(app.page, page);
                assert!(!app.jam.active());
            }
        }
    }

    #[test]
    fn pasted_song_queues_behind_the_one_playing() {
        let mut app = App::for_tests();
        app.go(Page::Search(String::new()));
        app.play_loose(vec![track("First")], 0);
        app.search_text = "https://youtu.be/0123456789A".into();
        app.link_preview = Some((link::parse(&app.search_text).unwrap(), Ok(track("Second"))));
        app.frame(SMALL, 0.1);
        let out = app.frame(SMALL, 1.0);
        assert!(label(&out, "Second").is_some());
        tap(&mut app, SMALL, label(&out, tr!("ui-add-queue")).unwrap(), 1.1);
        assert_eq!(app.current_id(), Some("First"));
        assert_eq!(app.queue.entries.last().unwrap().track.id, "Second");
        assert!(app.search_text.is_empty());
    }

    #[test]
    fn all_cards_open_and_episodes_play_alone() {
        let mut app = App::for_tests();
        app.go(Page::Search("rain".into()));
        let mut r = answer(Scope::Everywhere);
        r.all_albums = (0..1000).map(|i| Card {
            target: Target::Album(i.to_string()), title: format!("Record {i}"), subtitle: "Long artist ".repeat(20),
            thumbs: vec![], round: false, links: vec![], album: None,
        }).collect();
        app.search = Some(r);
        app.show_search_all(Some(SearchSection::Albums));
        app.frame(TALL, 0.1);
        let out = app.frame(TALL, 1.0);
        assert!(label(&out, "Record 999").is_none());
        tap(&mut app, TALL, label(&out, "Record 2").unwrap(), 1.1);
        assert_eq!(app.page, Page::Album("2".into()));
        app.go(Page::Search("rain".into()));
        app.show_podcasts = true;
        let mut r = answer(Scope::Everywhere);
        r.episodes.push(track("Episode"));
        app.search = Some(r);
        app.frame(TALL, 1.4);
        let out = app.frame(TALL, 2.3);
        tap(&mut app, TALL, label(&out, "Episode").unwrap(), 2.4);
        assert_eq!(app.current_id(), Some("Episode"));
        assert_eq!(app.queue.entries.len(), 1);
        assert_eq!(app.radio_pending, app.radio_top_up, "only autoplay can request a radio");
    }
}
