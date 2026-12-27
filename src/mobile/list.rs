//! An album, a playlist (Spotify's too) or an artist's songs: the cover melting into the page,
//! the name, Play, Shuffle, the songs.

use egui::{Align, Color32, Id, Rect, pos2, vec2};

use super::super::{Action, App, LibTab, Page, pages, shell, widgets};
use super::draw::{self, Sky};
use super::look::{self, Role};
use super::motion::Feel;
use super::{list_tools, nav, selection};
use super::parts::{Icon, M, Pen, ROW};
use crate::model::{Target, Thumb};
use crate::platform::Haptic;
use crate::theme::{self, icon};
use crate::transfer::listen;

/// An album's rows have no covers and stand closer.
const LINE: f32 = 54.0;

struct Head<'a> {
    thumbs: &'a [Thumb],
    kind: &'a str,
    title: &'a str,
    /// Whose it is, and how much there is of it.
    by: &'a str,
    info: &'a str,
    /// The page `by` opens.
    owner: Option<&'a str>,
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let page = app.page.clone();
    match &page {
        Page::Artist(id) => artist(app, pen, id, at),
        Page::Album(id) | Page::Playlist(id) => collection(app, pen, id, at),
        _ => pen.top,
    }
}

fn collection(app: &mut App, pen: &mut Pen, id: &str, at: f32) -> f32 {
    if app.opened(id).is_none() {
        return waiting(app, pen, at);
    }
    let view = app.collection_view(id);
    let all_here = view.downloaded;
    let Some(o) = app.lists.get(id) else { return pen.top };
    app.find.hold(&app.page, !o.complete);
    let (c, more) = (&o.c, app.receiving(id));
    let tracks = &c.tracks;
    let kind = if c.is_album {
        tr!("ui-album")
    } else if c.is_show() {
        tr!("ui-podcast")
    } else {
        match listen::kind(id) {
            Some(listen::Kind::Album(_)) => tr!("nav-spotify-album"),
            Some(listen::Kind::Artist(_)) => tr!("nav-spotify-artist"),
            Some(_) => tr!("nav-spotify-playlist"),
            None => tr!("transfer-playlist"),
        }
    };
    // An album says "Single \u{2022} Someone \u{2022} 2020": what it is goes over its name.
    let (kind, by) = match c.subtitle.split_once(" \u{2022} ") {
        Some((what, rest)) if c.is_album && !c.artists.iter().any(|a| a.name == what) => (what, rest),
        _ => (kind, c.subtitle.as_str()),
    };
    let duration = &mut app.mobile.list_tools.duration;
    let secs = if let Some((_, _, secs)) = duration.as_ref().filter(|(list, rev, _)| list == id && *rev == app.lists.revision) {
        *secs
    } else {
        let secs = tracks.iter().filter_map(|t| t.duration).map(u64::from).sum();
        *duration = Some((id.to_owned(), app.lists.revision, secs));
        secs
    };
    let mut info = if tracks.is_empty() { String::new() } else { c.item_count(tracks.len() as u64) };
    if secs > 0 && !more {
        info = format!("{info} \u{2022} {}", pages::collection_duration(secs));
    }
    let head = Head { thumbs: &c.thumbs, kind, title: &c.title, by, info: &info, owner: c.artists.iter().find_map(|a| a.id.as_deref()) };
    let target = if c.is_album { Target::Album(id.to_owned()) } else { Target::Playlist(id.to_owned()) };
    let key = Id::unique(("m-list", id));
    let foot = header(pen, key, at, &head, &target, tracks.first().map(|_| ()), |shuffle| {
        if shuffle { Action::Shuffle(tracks.clone()) } else { pages::play_all(&app.find, &app.page, tracks) }
    });
    let mut y = super::track_links::collection(pen, key, foot, &c.title, c.description.as_deref());
    if !c.is_show() && id != "SE" {
        y = super::queue_options::resume(pen, y, key, &target, tracks, view.resume_at);
    }
    let art = Rect::from_min_max(pos2(pen.left, pen.top + 52.0), pos2(pen.right, foot - 86.0));
    let edit = super::list_order::editable(app, id) && !listen::is(id) && !crate::ytm::library_artist(id);
    if art.height() >= 48.0 && (edit || !c.thumbs.is_empty()) && pen.tap(key.with("cover"), art).tapped {
        pen.acts.push(if edit { Action::EditPlaylist } else { Action::PreviewAlbumCover(c.thumbs.clone()) });
    }
    if !c.is_album && !c.is_show() && !listen::is(id) && !crate::ytm::library_artist(id) {
        y = super::sync_lists::playlist(app, pen, y, id);
    }
    y = list_tools::tools(app, pen, y, key);
    y = super::podcasts::resume(app, pen, id, y);
    let Some(o) = app.lists.get(id) else { return y };
    let c = &o.c;
    let tracks = &c.tracks;
    let shown = app.find.mobile_rows(&app.page, tracks, app.lists.revision);
    let n = shown.as_ref().map_or(tracks.len(), |rows| rows.len());
    let high = if c.is_album { LINE } else { ROW };
    let mut pressed = None;
    // Only the rows on the screen, however long the list.
    let first = ((pen.screen.top() - y) / high).floor().max(0.0) as usize;
    for k in first..n {
        let top = y + k as f32 * high;
        if top > pen.screen.bottom() {
            break;
        }
        let i = shown.as_ref().map_or(k, |s| s[k]);
        let t = &tracks[i];
        let number = c.is_album.then(|| t.track_nr.map_or(i + 1, usize::from));
        let down = pen.rise(k - first + 1);
        let rect = Rect::from_min_size(pos2(pen.left, top + down), vec2(pen.wide(), high));
        if selection::song(&mut app.mobile.selection, pen, rect, key.with((i, &t.id)), t, i, number) {
            pressed = Some((k, i));
        }
    }
    pen.settle();
    if let Some((k, i)) = pressed {
        pen.acts.push(match &shown {
            Some(s) if app.find.searching(&app.page) || app.find.reordered(&app.page) => Action::PlayFound(s.iter().map(|&r| tracks[r].clone()).collect(), k),
            _ => Action::Play(tracks.clone(), i),
        });
    }
    y += n as f32 * high;
    // Spotify's songs are only known once all of them have been found.
    let get = (!tracks.is_empty() && (o.complete || !listen::is(id))).then(|| {
        let run = app.download_runs.iter().find(|r| r.key == id);
        match run {
            Some(r) if r.cancelled => Get::Stopping,
            Some(r) => Get::Running(r.done as f32 / r.total.max(1) as f32),
            None if all_here => Get::Done,
            None => Get::Not,
        }
    });
    if more {
        y = if y <= pen.screen.bottom() { pen.waiting(y, 3) } else { y + ROW * 3.0 };
    } else if !o.complete && !app.lists.loading(id) {
        let (end, retry) = pen.card(y + 8.0, key, tr!("phone-lib-refresh-failed"), "", tr!("ui-try-again"));
        if retry {
            pen.acts.push(Action::Go(app.page.clone()));
        }
        y = end;
    } else if n == 0 && !(app.show_podcasts && (c.is_show() || id == "SE") && tracks.is_empty() && o.complete) {
        let text = if app.find.searching(&app.page) { tr!("nav-no-results") } else if tracks.is_empty() { tr!("nav-empty") } else { tr!("status-no-clean-tracks") };
        pen.write(pos2(pen.left + M, y + 32.0), Align::Min, Role::Body, text, pen.look.ink3, pen.wide() - 2.0 * M);
        y += ROW;
    }
    super::sync_lists::visit(app, pen.ui.ctx());
    y = super::suggestions::draw(app, pen, id, y);
    bar(app, pen, key, at, &head_title(app, id), get.map(|g| (id, g)));
    y
}

/// How it stands with a list's download.
enum Get {
    Not,
    Running(f32),
    Stopping,
    Done,
}

/// The button for it, at the top right: gets the list, shows how far that is and stops it.
fn download(app: &App, pen: &mut Pen, id: Id, at: egui::Pos2, list: &str, get: Get) {
    let look = pen.look.clone();
    match get {
        Get::Not => {
            if pen.icon(id, at, Icon::Glyph(icon::DOWNLOAD), 22.0, look.ink) && let Some(o) = app.lists.get(list) {
                super::haptic::play(Haptic::Confirm);
                let target = if o.c.is_album { Target::Album(list.into()) } else { Target::Playlist(list.into()) };
                pen.acts.push(Action::DownloadMany(Some(target), o.c.title.clone(), o.complete.then(|| o.c.tracks.clone())));
            }
        }
        Get::Running(done) => {
            let tapped = pen.icon(id, at, Icon::Glyph(icon::X), 14.0, look.ink);
            arc(pen, at, 1.0, look.rule);
            arc(pen, at, done.clamp(0.02, 1.0), look.ink);
            if tapped {
                pen.acts.push(Action::CancelDownload(list.to_owned()));
            }
        }
        Get::Stopping => arc(pen, at, 1.0, look.rule),
        Get::Done => {
            // Says so when it's pressed; songs are removed one by one.
            if pen.icon(id, at, Icon::Glyph(icon::CHECK), 22.0, if look.light { look.ink } else { look::ON }) {
                pen.acts.push(Action::Go(Page::Library(LibTab::Downloads)));
            }
        }
    }
}

/// Part of a ring, from its top on.
pub fn arc(pen: &Pen, at: egui::Pos2, part: f32, color: Color32) {
    let steps = (48.0 * part).ceil().max(1.0) as usize;
    let points = (0..=steps).map(|i| at + 14.0 * egui::Vec2::angled((i as f32 / steps as f32 * part - 0.25) * std::f32::consts::TAU)).collect();
    pen.ui.painter().add(egui::Shape::line(points, egui::Stroke::new(2.2, color)));
}

fn head_title(app: &App, id: &str) -> String {
    app.lists.get(id).map(|o| o.c.title.clone()).unwrap_or_default()
}

fn artist(app: &mut App, pen: &mut Pen, id: &str, at: f32) -> f32 {
    if app.artist.as_ref().is_none_or(|a| a.id != id) {
        return waiting(app, pen, at);
    }
    let Some(a) = &app.artist else { return pen.top };
    let (songs, videos) = super::artists::songs(pen, a);
    let audience = a.monthly_audience.map(|m| tr!("status-monthly-audience", count = m, shown = crate::i18n::count(m))).unwrap_or_default();
    let subscribers = a.subscribers.map(|s| tr!("status-subscribers", count = s, shown = crate::i18n::count(s))).unwrap_or_default();
    let head = Head { thumbs: &a.banner, kind: tr!("ui-artist"), title: &a.name, by: &audience, info: &subscribers, owner: None };
    let key = Id::unique(("m-artist", id));
    let y = header(pen, key, at, &head, &Target::Artist(id.to_owned()), songs.first().map(|_| ()), |shuffle| {
        let queue = songs.iter().copied().cloned().collect();
        if shuffle { Action::Shuffle(queue) } else { Action::Play(queue, 0) }
    });
    let (y, more) = super::artists::body(app, pen, y, key, a, &songs, videos);
    let name = a.name.clone();
    if let Some(i) = more {
        app.more_releases(i);
    }
    bar(app, pen, key, at, &name, None);
    y
}

/// How much of the screen the picture takes.
fn picture_height(pen: &Pen) -> f32 {
    pen.wide().min(pen.screen.height() * 0.46)
}

fn waiting(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let y = pen.screen.top() + picture_height(pen) + 78.0 - at;
    let end = nav::placeholder(app, pen, y);
    bar(app, pen, Id::unique("m-list-none"), 0.0, "", None);
    end
}

/// The cover from edge to edge, sinking as the page is scrolled, and what stands on it.
/// Returns where the songs start.
fn header(pen: &mut Pen, id: Id, at: f32, h: &Head, target: &Target, songs: Option<()>, play: impl Fn(bool) -> Action) -> f32 {
    let (look, ctx) = (pen.look.clone(), pen.ui.ctx().clone());
    let high = picture_height(pen);
    let base = pen.screen.top() + high - at;
    if base + 76.0 <= pen.screen.top() {
        return base + 76.0;
    }
    if base > 0.0 {
        // Pulled down past the top it grows; scrolled, it goes at half the speed.
        let grown = 1.0 + (-at).max(0.0) / high;
        let size = vec2(pen.wide(), high) * grown;
        let rect = Rect::from_min_size(pos2(pen.screen.center().x - size.x / 2.0 + (pen.left - pen.screen.left()), pen.screen.top() - at.max(0.0) * 0.5), size);
        let px = (pen.wide() * ctx.pixels_per_point()) as u32;
        let pic = widgets::cover_texture(&ctx, h.thumbs, px.min(720));
        let solid = pen.touch.spring(&ctx, id.with("pic"), if pic.is_some() { 1.0 } else { 0.0 }, 0.0, Feel::SOFT);
        if let Some((tex, uv)) = pic {
            // The middle of the picture where there's no room for all of it.
            let part = (high / pen.wide()).min(1.0);
            let uv = Rect::from_center_size(uv.center(), vec2(uv.width(), uv.height() * part));
            let end = base.min(rect.bottom());
            let shade = if look.light { 0.0 } else { 0.45 };
            draw::sky(pen.ui.painter(), Sky { tex, uv, rect, tint: 0.94, solid: solid.clamp(0.0, 1.0), melt: (end - rect.height() * 0.72, end), shade: (shade, pen.top + 70.0), edge: (0.0, 0.0, 1.0) });
        }
    }
    // The name, one line or two, with its last at the picture's end.
    let right = pen.right - M;
    let width = right - pen.left - M;
    let name = widgets::galley_wrapped(pen.ui, h.title, super::look::typed(Role::Page, look.text).font, look.ink, width, 2);
    let foot = base - 6.0;
    if look.light && base > pen.screen.top() {
        // Dark ink needs a light field over the cover, including behind Android's icons.
        let p = pen.ui.painter();
        let band = |a, b| Rect::from_min_max(pos2(pen.left, a), pos2(pen.right, b));
        let light = theme::with_alpha(look.canvas, 0.88);
        let top = pen.top + 50.0;
        p.rect_filled(band(pen.screen.top(), top), 0.0, light);
        shell::smooth_vgradient(p, band(top, top + 44.0), light, Color32::TRANSPARENT);
        let words = foot - name.size().y - 22.0;
        shell::smooth_vgradient(p, band(words - 54.0, words), Color32::TRANSPARENT, light);
        p.rect_filled(band(words, base), 0.0, light);
    }
    pen.ui.painter().galley(pos2(pen.left + M, foot - name.size().y), name.clone(), look.ink);
    pen.write(pos2(pen.left + M, foot - name.size().y - 10.0), Align::Min, Role::Small, h.kind, look.ink2, width);
    let disc = pos2(right - 32.0, base + 30.0);
    let words = width - if songs.is_some() { 136.0 } else { 0.0 };
    if !h.by.is_empty() {
        let r = pen.write(pos2(pen.left + M, base + 14.0), Align::Min, Role::Row, h.by, look.ink2, words);
        let link = Rect::from_center_size(r.center(), vec2((r.width() + 16.0).max(48.0), 48.0));
        if let Some(owner) = h.owner && pen.tap(id.with("by"), link).tapped {
            pen.acts.push(Action::Open(Target::Artist(owner.to_owned())));
        }
    }
    let line = if h.by.is_empty() { 14.0 } else { 37.0 };
    pen.write(pos2(pen.left + M, base + line), Align::Min, Role::Body, h.info, look.ink3, words);
    if songs.is_some() {
        let active = widgets::active_state(pen.ui, target);
        if pen.disc(id.with("play"), disc, 31.0, active == Some(true)) {
            pen.acts.push(if active.is_some() { Action::TogglePlay } else { play(false) });
        }
        if pen.icon(id.with("shuffle"), disc - vec2(66.0, 0.0), Icon::Glyph(icon::SHUFFLE), 22.0, look.ink) {
            pen.acts.push(play(true));
        }
    }
    base + 76.0
}

/// Back, the name once the large one has gone under it, and the download of the list `get` is of.
fn bar(app: &mut App, pen: &mut Pen, id: Id, at: f32, title: &str, get: Option<(&str, Get)>) {
    let look = pen.look.clone();
    let high = picture_height(pen);
    let k = draw::smooth(high - 130.0, high - 70.0, at);
    let foot = pen.top + 52.0;
    if k > 0.0 {
        let p = pen.ui.painter();
        let solid = theme::with_alpha(look.canvas, k);
        p.rect_filled(Rect::from_min_max(pen.screen.min, pos2(pen.screen.right(), foot - 14.0)), 0.0, solid);
        shell::smooth_vgradient(p, Rect::from_min_max(pos2(pen.screen.left(), foot - 14.0), pos2(pen.screen.right(), foot + 14.0)), solid, Color32::TRANSPARENT);
        pen.write(pos2(pen.screen.center().x, foot - 26.0), Align::Center, Role::Row, title, theme::with_alpha(look.ink, k), pen.wide() - 120.0);
    }
    if pen.icon(id.with("back"), pos2(pen.left + 28.0, foot - 26.0), Icon::Glyph(icon::CHEVRON_LEFT), 26.0, look.ink) {
        nav::back(app, pen.ui.ctx());
    }
    if let Some((list, get)) = get {
        download(app, pen, id.with("get"), pos2(pen.right - 28.0, foot - 26.0), list, get);
    }
}
