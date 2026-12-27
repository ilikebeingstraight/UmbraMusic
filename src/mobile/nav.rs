//! Getting about on the phone: the three tabs, Back, and the page on show.

use egui::{Context, Id, Rect, pos2};

use super::super::{App, LibTab, NpTab, Page, clock, offline_text, shell};
use super::parts::Pen;
use super::touch::Touch;
use super::{downloads, home, library, list, search, settings};
use crate::platform::{self, BackPhase, Event};
use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Home,
    Search,
    Library,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Home, Self::Search, Self::Library];

    fn of(page: &Page) -> Option<Self> {
        match page {
            Page::Home => Some(Self::Home),
            Page::Search(_) => Some(Self::Search),
            // A page of its own, that the library leads to.
            Page::Library(LibTab::Downloads) => None,
            Page::Library(_) => Some(Self::Library),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => tr!("settings-home"),
            Self::Search => tr!("settings-search"),
            Self::Library => tr!("nav-library"),
        }
    }
}

/// The page on show, and how it came.
#[derive(Default)]
pub struct Visit {
    id: Option<Id>,
    depth: usize,
    root: bool,
    /// 1 from the right, -1 back from the left, 0 in place.
    way: f32,
    since: f64,
    came: Option<f64>,
    /// The words last searched for, to come back to with the tab.
    searched: String,
}

/// The tab the page belongs to: the last one gone through.
pub fn tab(app: &App) -> Tab {
    std::iter::once(&app.page).chain(app.back.iter().rev()).find_map(Tab::of).unwrap_or(Tab::Home)
}

pub(super) fn page_id(app: &App) -> Id {
    let sub = app.settings_open.then_some(match app.mobile.sub { settings::Sub::ExportHistory => settings::Sub::Privacy, sub => sub });
    let scope = if let Page::Search(q) = &app.page { app.scope_for(q) as u8 } else { 0 };
    Id::unique(("m-page", &app.page, app.search_all_shown(), scope, app.mobile.local_search.open, app.settings_open, sub,
        super::offline::selected(app), super::transfer_run::step(app), super::transfer_review::screen(app)))
}

/// A tab pressed. The one shown goes back to its first page, then to its top, then loads again.
pub fn open(app: &mut App, touch: &mut Touch, ctx: &Context, to: Tab) {
    if std::mem::take(&mut app.settings_open) && Tab::of(&app.page) == Some(to) {
        return;
    }
    let id = page_id(app);
    if Tab::of(&app.page) == Some(to) && app.search_all_shown().is_none() {
        if touch.scrolled(id) > 1.0 {
            touch.to_top(id);
        } else if to == Tab::Search {
            ctx.memory_mut(|m| m.request_focus(search::field_id()));
        } else {
            app.refresh();
        }
        return;
    }
    app.search_all = None;
    app.page = match to {
        Tab::Home => Page::Home,
        Tab::Search => Page::Search(app.mobile.visit.searched.clone()),
        Tab::Library => Page::Library(LibTab::Playlists),
    };
    // Back from a tab goes to Home, and from there out of the app.
    app.back = if to == Tab::Home { Vec::new() } else { vec![Page::Home] };
    app.forward.clear();
    app.page_loaded();
    if to == Tab::Search {
        search::opened(app, ctx);
    }
}

/// One step back. False when there's none left: Android's own back then leaves the app.
pub fn back(app: &mut App, ctx: &Context) -> bool {
    app.mobile.touch.cancel();
    let field = search::field_id();
    if ctx.memory(|m| m.has_focus(field)) {
        ctx.memory_mut(|m| m.surrender_focus(field));
    }
    // What lies on top goes first, in the order `show` draws them.
    if super::sheets::back(app, ctx) || app.mobile.end_jam.take().is_some() || app.mobile.sign_out.take().is_some() || super::themes::back(app) || super::uploads::back(app)
        || super::playlist_picker::back(app, ctx) || super::identify::back(app) || super::track_info::back(app) || super::listening::back(app)
        || super::collaborate::back(app) || super::list_order::back(app)
    {
        return true;
    } else if app.mobile.menu_open && let Some(up) = app.mobile.menu_part.up(app.mobile.menu_first) {
        super::menu::turn(app, up);
    } else if app.mobile.menu_open {
        app.mobile.menu_open = false;
    } else if super::queue_tools::back(app) || super::discussion::back(app, ctx) || super::scrobbling::back(app, ctx) {
        return true;
    } else if app.np_open && app.np_tab != NpTab::Art {
        app.np_tab = NpTab::Art;
    } else if !app.np_open && app.settings_open && super::preferences::back(app, ctx) {
        return true;
    } else if !app.np_open && !app.settings_open && app.mobile.selection.close() {
        return true;
    } else if super::list_tools::back(app, ctx) {
        return true;
    } else if !app.np_open && !app.settings_open && app.page == Page::Home && app.mobile.home_menu.take().is_some() {
        return true;
    } else if super::offline::back(app) || super::transfer_review::back(app) || super::transfer_run::back(app, ctx) {
        return true;
    } else if !app.np_open && !app.settings_open && matches!(app.page, Page::Search(_)) && search::cancel(app, ctx) {
        return true;
    } else if goes_back(app) {
        app.nav_back(ctx);
    } else {
        return false;
    }
    true
}

fn goes_back(app: &App) -> bool {
    app.mobile.end_jam.is_some() || app.mobile.sign_out.is_some() || super::sheets::active(app) || super::themes::active(app) || super::uploads::asking(app)
        || super::playlist_picker::active(app) || super::identify::active(app) || super::track_info::open(app) || super::listening::active(app)
        || app.mobile.collaborate.active() || app.mobile.order.is_some() || app.mobile.menu_open || app.np_open || app.settings_open
        || app.mobile.selection.active() || super::list_tools::active(app) || app.mobile.home_menu.is_some() || super::offline::selected(app).is_some()
        || app.mobile.forget_search.is_some() || app.mobile.local_search.open || app.search_all_shown().is_some() || !app.back.is_empty()
}

/// Back, from Android and from a keyboard, in place of the PC's shortcuts.
pub fn keys(app: &mut App, ctx: &Context) {
    let mut wanted = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) || i.consume_key(egui::Modifiers::NONE, egui::Key::BrowserBack));
    for event in std::mem::take(&mut app.mobile.events) {
        wanted |= matches!(event, Event::Back(BackPhase::Commit));
    }
    if wanted && !back(app, ctx) {
        platform::get().leave();
    }
}

/// Pages were taken out of the way back: what lay on them goes too.
pub fn clip(app: &mut App) {
    super::collaborate::close(app);
    app.mobile.menu_open = false;
    (app.mobile.end_jam, app.mobile.sign_out) = (None, None);
    super::lyrics_edit::discard(app);
    app.mobile.listening = Default::default();
}

/// Tells Android whether Back does something here, when that changes.
pub fn tell_back(app: &mut App, ctx: &Context) {
    let on = goes_back(app) || super::menu::pending(app, ctx).is_some();
    if app.mobile.back_told != Some(on) {
        app.mobile.back_told = Some(on);
        platform::get().take_back(on);
    }
}

/// The page on show, scrolled by the finger and arriving from where it lies.
pub fn page(app: &mut App, pen: &mut Pen) {
    let id = page_id(app);
    if !matches!(app.page, Page::Search(_)) {
        app.mobile.forget_search = None;
        app.mobile.local_search.close();
    }
    if app.page != Page::Home {
        app.mobile.home_menu = None;
    }
    if !app.settings_open {
        app.mobile.output_from_player = None;
        app.mobile.sub = settings::Sub::None;
    }
    let root = Tab::of(&app.page).is_some() && app.search_all_shown().is_none() && !app.settings_open;
    let over = [app.search_all_shown().is_some(), app.settings_open, app.mobile.sub != settings::Sub::None, super::preferences::parent(app.mobile.sub) != settings::Sub::None, super::offline::selected(app).is_some()];
    let extra = super::transfer_run::step(app) as usize + super::transfer_review::screen(app) as usize
        + usize::from(matches!(app.mobile.sub, settings::Sub::MoveFiles | settings::Sub::SyncConfirm | settings::Sub::Notice(_)));
    let (depth, now) = (app.back.len() + over.into_iter().filter(|o| *o).count() + extra, pen.now);
    let v = &mut app.mobile.visit;
    if v.id != Some(id) {
        v.way = if v.id.is_none() || (root && v.root) { 0.0 } else if depth < v.depth { -1.0 } else { 1.0 };
        v.since = now;
        // Coming back, everything is where it was.
        v.came = (v.way < 0.0).then_some(f64::NEG_INFINITY);
        (v.id, v.root) = (Some(id), root);
    }
    v.depth = depth;
    if let Page::Search(q) = &app.page {
        app.mobile.visit.searched.clone_from(q);
    }
    let v = &app.mobile.visit;
    (pen.since, pen.came) = (v.since, v.came);
    let t = if theme::anim_off() { 1.0 } else { theme::ease_out(((now - v.since) / theme::secs(0.26)) as f32) };
    if t < 1.0 {
        super::pace::need(pen.ui.ctx(), super::pace::Need::Next, "page");
    }
    let aside = v.way * 28.0 * (1.0 - t);
    (pen.left, pen.right) = (pen.screen.left() + aside, pen.screen.right() + aside);
    pen.fade = t;
    pen.settle();
    let ctx = pen.ui.ctx().clone();
    let at = pen.touch.roll(&ctx, id, pen.screen, 0, false, None, 0.0);
    let end = match app.page.clone() {
        _ if app.settings_open => settings::draw(app, pen, at),
        Page::Search(q) => search::draw(app, pen, &q, at),
        Page::Jam => super::jam_room::draw(app, pen, at),
        Page::Transfer => super::transfer_run::draw(app, pen, at),
        Page::Explore | Page::NewReleases | Page::Mood(_) => super::browse::draw(app, pen, at),
        Page::Library(LibTab::Downloads) => downloads::draw(app, pen, at),
        Page::Library(_) => library::draw(app, pen, at),
        Page::Album(_) | Page::Playlist(_) | Page::Artist(_) => list::draw(app, pen, at),
        // Home, and whatever the phone has no page for.
        _ => home::draw(app, pen, at),
    };
    // Room under the last of it for the small player and the tabs, or the keyboard over them.
    let len = end + at - pen.screen.top() + 172.0 + pen.bottom.max(platform::get().insets().keyboard);
    pen.touch.roll_len(id, len);
    if app.page == Page::Jam && !app.settings_open {
        let view = pen.screen;
        super::listening::reveal_field(pen, id, view, platform::get().insets().keyboard);
    }
    if app.page == Page::Home && !app.settings_open {
        home::near_end(app, len - at - pen.screen.height(), now);
    }
    if std::mem::take(&mut pen.top_wanted) {
        pen.touch.to_top(id);
    }
    // Android's clock and signs stay readable over what's scrolled under them.
    if app.settings_open || matches!(app.page, Page::Home | Page::Library(_) | Page::Jam | Page::Transfer | Page::Explore | Page::NewReleases | Page::Mood(_)) {
        let bar = Rect::from_min_max(pen.screen.min, pos2(pen.screen.right(), pen.top + 14.0));
        let k = (at / 24.0).clamp(0.0, 1.0);
        shell::smooth_vgradient(pen.ui.painter(), bar, theme::with_alpha(pen.look.canvas, 0.94 * k), theme::with_alpha(pen.look.canvas, 0.0));
    }
    app.mobile.visit.came = pen.came;
    (pen.left, pen.right, pen.fade) = (pen.screen.left(), pen.screen.right(), 1.0);
    pen.settle();
}

/// What's shown while a page's data isn't here: its shapes, or why it didn't come.
pub fn placeholder(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    if !app.load_failed {
        return pen.waiting(y, 7);
    }
    let title = if app.offline { tr!("nav-offline") } else { tr!("nav-load-failed") };
    let why = if app.offline { offline_text(false) } else { "" };
    if app.offline {
        app.poll_online(pen.ui.ctx(), clock());
    }
    if pen.nothing(y.max(pen.top), Id::unique("m-failed"), title, why, Some(tr!("ui-try-again"))) {
        app.refresh();
    }
    y
}
