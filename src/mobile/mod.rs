//! The phone's front end: screens of its own on the same `App` as the PC's, pushing the same
//! `Action`s. On a phone, and on the PC with `UMBRA_MOBILE=1`, to look at it there.
//!
//! Declared inside `ui` (`crate::ui::mobile`), so it sees everything of `App`'s.

mod accounts;
mod appearance;
mod share_options;
mod home_options;
mod launcher;
mod identify;
pub(super) mod themes;
mod comment_editor;
mod discussion;
mod related;
pub(super) mod scrobbling;
mod artists;
mod below;
pub(super) mod decodes;
mod browse;
mod catalog;
mod dock;
mod downloads;
mod draw;
mod haptic;
mod home;
pub mod homescreen;
mod layout;
mod library;
mod list;
mod list_tools;
mod list_order;
mod collaborate;
mod suggestions;
mod playlist_edit;
mod playlist_picker;
mod podcasts;
pub(super) mod uploads;
mod selection;
mod local_search;
mod look;
mod menu;
pub mod motion;
pub mod nav;
mod owner;
pub mod pace;
mod parts;
mod pins;
mod player;
pub mod prefs;
mod scopes;
mod search;
mod settings;
mod simple;
#[cfg(test)]
mod settings_shots;
#[cfg(test)]
mod transfer_shots;
mod preferences;
mod language;
mod content;
mod storage;
mod privacy;
mod offline;
mod download_options;
mod exports;
mod document_tree;
mod transfer_setup;
mod transfer_batch;
pub(super) mod transfer_run;
pub(super) mod transfer_review;
mod match_picker;
mod transfer_results;
mod sync_lists;
mod sync_options;
mod network;
mod sources;
mod about;
pub(super) mod backup;
pub(super) mod output;
mod speakers;
mod cast;
pub mod songpick;
mod sound;
mod touch;
mod upnext;
mod sheets;
mod track_info;
mod track_links;
mod queue_tools;
mod queue_options;
mod listening;
mod video_controls;
mod video_options;
pub(super) mod video_surface;
mod backgrounds;
pub(super) mod visualizer;
pub(super) mod motion_options;
mod text_options;
mod listeners;
mod jam_join;
mod jam_room;
mod jam_queue;
pub(super) mod lyrics_edit;
mod repeat;
mod timeline;
pub(super) mod art_options;
mod lyric_type;
mod lyric_timing;
mod lyric_sources;
mod lyric_languages;
mod lyric_options;
mod transitions;
mod play_options;
mod effects;
mod rating_options;
mod track_actions;
pub(super) mod preview;

use egui::{Align, Id, Rect, TextureHandle, Ui, pos2, vec2};

use super::{Action, App, dev_var};
use crate::model::Track;
use crate::platform::{self, Allowed, Event, Note, NoteId, Right};
use look::Role;
use parts::{M, Pen};

/// Whether the phone's front end is on for this run.
pub fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_ON.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| platform::PHONE || dev_var("UMBRA_MOBILE").is_some_and(|v| v == "1"))
}

/// Dev hook: `UMBRA_FIXTURE=<name>` shows made-up songs on the PC, but for `live`.
pub fn made_up() -> bool {
    !platform::PHONE && on() && dev_var("UMBRA_FIXTURE").is_some_and(|f| !f.is_empty() && f != "live")
}

#[cfg(test)]
thread_local! {
    static TEST_ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// The phone's front end on or off for this test, whatever the others beside it do.
#[cfg(test)]
pub fn test_on(on: bool) {
    TEST_ON.set(Some(on));
}

/// Everything the phone's front end keeps. A screen's own state goes in a field named after it.
#[derive(Default)]
pub struct State {
    /// What only the phone has settings for.
    pub prefs: prefs::Prefs,
    /// The first frame is drawn, and what it had to wait for is asked for.
    pub drawn: bool,
    /// What the system told us that's for the screens: Back, typing, the network.
    pub events: Vec<Event>,
    /// The sleep timer went off during a call: the music doesn't go on after it.
    pub(super) slept: bool,
    /// The song and whether it played when the settings were last saved out of sight.
    pub saved_as: Option<(u64, bool)>,
    /// Library › Downloads being read from the disk (`App::read_downloads`).
    pub(super) reading: Option<std::sync::mpsc::Receiver<(usize, Vec<crate::model::Track>)>>,
    /// A message nobody saw, for when the app is back in sight.
    pub missed: Option<String>,
    pub(super) touch: touch::Touch,
    /// How far up the player is: 0 the small one, 1 the full one.
    pub(super) rise: motion::Spring,
    /// Between the full player and its panels: 1 the lyrics, -1 up next. And where it last stood.
    pub(super) panel: motion::Spring,
    pub(super) panel_was: super::NpTab,
    pub(super) covers: player::Covers,
    /// The song a finger holds the line in, where it last had it, where the player is on its way
    /// to and until when that's believed.
    pub(super) seeking: Option<String>,
    pub(super) sought: f32,
    pub(super) landing: Option<(Option<String>, f32, f64)>,
    pub(super) words: below::Words,
    pub(super) queue: upnext::Queue,
    info: track_info::State,
    pub(super) video_unavailable: bool,
    pub(super) end_jam: Option<(String, bool)>,
    pub(super) sign_out: Option<settings::SignOut>,
    edit: lyrics_edit::State,
    pub(super) preview: Option<preview::Preview>,
    pub(super) listening: listening::State,
    /// The page of the settings that's open.
    pub(super) sub: settings::Sub,
    /// A page opened from another than the one it belongs to, and that one: back leads there.
    pub(super) sub_from: Option<(settings::Sub, settings::Sub)>,
    /// The live session ended but its saved copy couldn't be removed.
    pub(super) retry_google_logout: bool,
    pub(super) retry_spotify_logout: bool,
    pub(super) top_songs: privacy::TopSongs,
    pub(super) download_folder: document_tree::State,
    pub(super) import: transfer_setup::Import,
    pub(super) stop_import: bool,
    pub(super) transfer_status: Option<(&'static str, std::time::Instant)>,
    pub(super) transfer_review: transfer_review::State,
    pub(super) sync_lists: sync_lists::State,
    pub(super) sources: sources::State,
    pub(super) proxy_save: Option<network::Saving>,
    pub(super) source_save: Option<sources::Saving>,
    pub(super) about: about::Checks,
    pub(super) backup: backup::State,
    pub(super) output: output::State,
    pub(super) output_from_player: Option<(bool, settings::Sub, bool)>,
    pub(super) cast: cast::State,
    /// The song whose menu is up or on its way down, and how far a finger has pulled it.
    pub(super) menu: Option<Track>,
    pub(super) menu_open: bool,
    pub(super) menu_pull: f32,
    /// What it shows and what it opened with, and how tall that makes it; none yet as it opens.
    pub(super) menu_part: menu::Part,
    pub(super) menu_first: menu::Part,
    pub(super) menu_high: Option<f32>,
    /// The name typed for a new playlist.
    pub(super) list_name: String,
    /// Last submitted name and song, for retry if the request fails.
    pub(super) draft: Option<(String, String, Id)>,
    pub(super) radio_notice: Option<(u64, String)>,
    pub(super) focus_name: bool,
    pub(super) visit: nav::Visit,
    pub(super) forget_search: Option<String>,
    local_search: local_search::State,
    launcher: launcher::State,
    identify: identify::State,
    themes: themes::State,
    pub(super) home_menu: Option<Id>,
    pub(super) home_layout: home::Layout,
    discussion: discussion::State,
    scrobbling: scrobbling::State,
    list_tools: list_tools::State,
    selection: selection::State,
    playlists: playlist_picker::State,
    order: Option<list_order::State>,
    pub(super) uploads: uploads::State,
    pub(super) collaborate: collaborate::State,
    /// What Android was last told about Back.
    pub(super) back_told: Option<bool>,
    pub(super) dark_icons: Option<bool>,
    /// And about the buttons beside its player's: liked, shuffled.
    pub(super) marks_told: Option<(Option<bool>, bool)>,
    pub(super) told: homescreen::Told,
    /// While the screen runs at its highest rate: when something last moved.
    pub(super) swift: Option<f64>,
    /// The pictures on the pages about widgets.
    pub(super) shelf: homescreen::Shelf,
    /// The song in them.
    pub(super) pick: songpick::Pick,
    /// The playing song's cover, blurred, as a picture to light things with, by the song's id.
    pub(super) light: Option<(String, TextureHandle)>,
    pub(super) light_changed: bool,
    /// The one before it, while it fades.
    pub(super) light_was: Option<TextureHandle>,
}

pub(super) fn playlist_origin(app: &App) -> Id {
    Id::unique((&app.page, app.settings_open, app.np_open, app.np_tab as u8, app.current_id()))
}

pub(super) fn forget_account(app: &mut App) {
    queue_tools::forget_account(app);
}

impl State {
    pub(super) fn with_prefs(prefs: prefs::Prefs) -> Self {
        Self { prefs, ..Self::default() }
    }
}

/// Draws the whole frame.
pub fn show(app: &mut App, ui: &mut Ui, now: f64) {
    if !platform::PHONE {
        dev_window(ui.ctx(), now);
    }
    let ctx = ui.ctx().clone();
    launcher::poll(app);
    haptic::set(app.mobile.prefs.haptics);
    app.downloads_read();
    document_tree::update(app);
    transfer_review::update(app);
    sources::update(app, &ctx);
    network::update(app);
    look::refresh(app, &ctx);
    light(app, &ctx);
    // A finger isn't as still as a mouse.
    ctx.options_mut(|o| o.input_options.max_click_dist = owner::SLOP);
    let mut touch = std::mem::take(&mut app.mobile.touch);
    touch.configure(app.smooth_scroll, app.rubber_band, app.mobile.prefs.motion);
    touch.begin(&ctx);
    // Up to the screen's edges, behind Android's bars.
    let screen = ctx.viewport_rect();
    let mut all = ui.new_child(egui::UiBuilder::new().max_rect(screen));
    all.set_clip_rect(screen);
    let bars = platform::get().insets();
    let safe = screen.with_min_x(screen.left() + bars.left).with_max_x(screen.right() - bars.right);
    let mut pen = Pen::new(app, &mut all, &mut touch, safe, now);
    pen.ui.painter().rect_filled(screen, 0.0, pen.look.canvas);
    pen.ui.set_clip_rect(safe);
    // Not under a player that covers it.
    if !listening::covers(app) {
        if app.mobile.rise.x < 1.0 {
            selection::sync(app);
            nav::page(app, &mut pen);
            selection::overlay(app, &mut pen);
        }
        dock::show(app, &mut pen);
        related::show(app, &mut pen);
        list_tools::overlay(app, &mut pen);
        list_order::overlay(app, &mut pen);
        collaborate::show(app, &mut pen);
        menu::show(app, &mut pen);
    }
    if !app.np_open || app.np_tab != super::NpTab::UpNext {
        app.queue.sel.clear();
    }
    listening::show(app, &mut pen);
    if app.mobile.preview.is_some() { preview::tick(app, &ctx); }
    art_options::settle(app, &pen);
    video_surface::settle(app, &pen);
    track_info::show(app, &mut pen);
    identify::show(app, &mut pen);
    playlist_picker::show(app, &mut pen);
    message(app, &mut pen);
    if !exports::question(app, &mut pen) {
        menu::question(app, &mut pen);
    }
    sheets::show(app, &mut pen);
    themes::show(app, &mut pen);
    jam_room::confirm(app, &mut pen);
    settings::sign_out(app, &mut pen);
    let acts = std::mem::take(&mut pen.acts);
    if !acts.is_empty() {
        // Done at the start of the next frame.
        pace::need(&ctx, pace::Need::Next, "action");
        app.actions.extend(acts);
    }
    app.mobile.touch = touch;
    nav::tell_back(app, &ctx);
}

/// Keeps `State::light` the playing song's.
fn light(app: &mut App, ctx: &egui::Context) {
    let Some(art) = app.cover_colours() else {
        if let Some((_, tex)) = app.mobile.light.take() {
            app.mobile.light_was = (app.mobile.rise.x > 0.5).then_some(tex);
            app.mobile.touch.kick(Id::unique("m-light"), 0.0);
        }
        return;
    };
    let Some(id) = app.current_id() else { return };
    if !app.mobile.light_changed && app.mobile.light.as_ref().is_some_and(|(of, _)| of == id) {
        return;
    }
    let side = (art.rgba.len() / 4).isqrt();
    let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &art.rgba);
    let new = (id.to_owned(), ctx.load_texture("m-light", image, egui::TextureOptions::LINEAR));
    app.mobile.light_changed = false;
    app.mobile.light_was = app.mobile.light.replace(new).map(|(_, tex)| tex).filter(|_| app.mobile.rise.x > 0.5);
    if app.mobile.light_was.is_some() {
        app.mobile.touch.kick(Id::unique("m-light"), 0.0);
    }
}

/// What the app has to say, over the line, with its Undo.
fn message(app: &mut App, pen: &mut Pen) {
    let Some((text, shown)) = app.toast.clone().filter(|(_, at)| *at >= 0.0) else { return };
    let (age, hold) = ((super::clock() - shown) as f32, app.toast_hold());
    let secs = |s: f64| crate::theme::secs(s) as f32;
    let shown = if crate::theme::anim_off() { 1.0 } else { crate::theme::ease_out(age / secs(0.22)) };
    let t = shown * (1.0 - ((age - hold) / secs(0.4)).clamp(0.0, 1.0));
    if age < secs(0.22) || age > hold {
        pace::need(pen.ui.ctx(), pace::Need::Next, "message");
    } else {
        pace::need(pen.ui.ctx(), pace::Need::In(std::time::Duration::from_secs_f32(hold - age)), "message");
    }
    let undo = app.undo.is_some().then(|| crate::tr!("ui-undo"));
    let look = pen.look.clone();
    let width = pen.wide() - 2.0 * M;
    let more = undo.map_or(0.0, |u| pen.text(Role::Row, u, look.ink, 120.0).size().x + 28.0);
    let g = super::widgets::galley_wrapped(pen.ui, &text, look::typed(Role::Body, look.text).font, look.ink, width - 36.0 - more, 3);
    let high = g.size().y + 30.0;
    let foot = pen.screen.bottom() - pen.bottom - if app.current().is_some() { 164.0 } else { 98.0 };
    // Over the cover rather than the buttons under it.
    let high_up = app.mobile.rise.x > 0.5 && app.np_tab != super::NpTab::UpNext;
    let y = if high_up { pen.top + 66.0 - 12.0 * (1.0 - shown) } else { foot - high + 12.0 * (1.0 - shown) };
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(width, high));
    pen.ui.set_opacity(t);
    pen.raised(rect, 22.0, 1.0);
    pen.ui.painter().galley(pos2(rect.left() + 18.0, rect.center().y - g.size().y / 2.0), g, look.ink);
    if let Some(undo) = undo {
        let at = Rect::from_min_max(pos2(rect.right() - more - 10.0, rect.top()), rect.max);
        pen.write(pos2(rect.right() - 18.0, rect.center().y), Align::Max, Role::Row, undo, look.ink, 120.0);
        if pen.tap(Id::unique("m-undo"), at).tapped {
            pen.acts.push(Action::Undo);
        }
    }
    pen.settle();
}

/// The phone in a window on the PC. Dev hooks: `YTM_SIZE=WxH` its size in dp, `UMBRA_SCALE`
/// how many pixels a dp has (the PC's own scale otherwise). With `YTM_SCREENSHOT` and no
/// script it closes once the picture is taken.
fn dev_window(ctx: &egui::Context, now: f64) {
    let number = |name: &str| dev_var(name).and_then(|v| v.parse::<f32>().ok());
    let native = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0);
    let zoom = number("UMBRA_SCALE").map_or(1.0, |scale| scale / native);
    if (ctx.zoom_factor() - zoom).abs() > 0.001 {
        // In use from the next frame on; the size below is in dp of that scale.
        ctx.set_zoom_factor(zoom);
        pace::need(ctx, pace::Need::Next, "dev window");
        return;
    }
    if let Some((w, h)) = dev_var("YTM_SIZE").and_then(|v| v.split_once('x')) {
        let size = egui::vec2(w.parse().unwrap_or(412.0), h.parse().unwrap_or(892.0));
        let sized = egui::Id::unique("m-dev-sized");
        if !ctx.data(|d| d.get_temp::<bool>(sized).unwrap_or(false)) {
            ctx.data_mut(|d| d.insert_temp(sized, true));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }
    }
    if dev_var("YTM_SCREENSHOT").is_some() && dev_var("YTM_SCRIPT").is_none_or(str::is_empty) {
        let end = f64::from(number("YTM_SCREENSHOT_AT").unwrap_or(8.0)) + 1.0;
        if now > end {
            platform::get().quit();
        } else {
            pace::need(ctx, pace::Need::In(std::time::Duration::from_secs_f64(end - now + 0.05)), "dev window");
        }
    }
}

/// What egui is told before each frame that a window can't tell it: the parts of the screen
/// under Android's bars and the keyboard.
pub fn input(raw: &mut egui::RawInput) {
    let i = platform::get().insets();
    raw.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 { left: i.left, right: i.right, top: i.top, bottom: i.bottom.max(i.keyboard) }));
}

/// Something the listener has to hear of, seen or not: a toast, out of sight a notification,
/// and where that isn't allowed a toast once the app is back.
pub fn notice(app: &mut App, id: NoteId, text: String) {
    let p = platform::get();
    if !app.window_hidden {
        app.toast(text);
    } else if p.allowed(Right::Notify) == Allowed::Yes {
        p.note(Note { id, title: "Umbra".to_owned(), text, done: None, link: None });
    } else {
        app.mobile.missed = Some(text);
    }
}

/// Settings a phone has no use for, and what they are on one. What was saved stays as it is
/// (`Kept`), so it still goes to a PC with the settings file.
const FIXED: [(&str, &str); 10] = [
    ("double_click_to_play", "0"),
    ("close_to_tray", "0"),
    ("autostart", ""),
    ("song_notifications", "0"),
    ("remote_enabled", "0"),
    ("discord_enabled", "0"),
    ("glass_on", "0"),
    ("np_art", "1"),
    ("media_controls", "1"),
    // The phone's own keys are the volume.
    ("volume", "1"),
];

/// What a phone has for `key` whatever is saved; `None` when the saved one counts.
pub fn fixed(key: &str) -> Option<&'static str> {
    FIXED.iter().find(|(k, _)| on() && *k == key).map(|(_, v)| *v)
}

/// The settings' storage, leaving alone the ones a phone doesn't go by.
pub struct Kept<'a>(pub &'a mut dyn eframe::Storage);

impl eframe::Storage for Kept<'_> {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get_string(key)
    }

    fn set_string(&mut self, key: &str, value: String) {
        if fixed(key).is_none() {
            self.0.set_string(key, value);
        }
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove_string(key);
    }

    fn flush(&mut self) {
        self.0.flush();
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event as Input, PointerButton, Pos2, pos2};

    use super::super::testing::Tested;
    use super::super::{App, NpTab, Page};
    use super::nav::{self, Tab};
    use super::{dock, layout, menu, settings};
    use crate::model::Track;

    const SIZE: [f32; 2] = [412.0, 892.0];

    /// Draws until `secs` have passed; what the last frame asked for.
    fn run(app: &mut Tested, time: &mut f64, secs: f64) -> egui::FullOutput {
        let end = *time + secs;
        loop {
            *time += 1.0 / 30.0;
            let out = app.frame(SIZE, *time);
            if *time >= end {
                return out;
            }
        }
    }

    fn finger(app: &mut Tested, time: &mut f64, at: Pos2, pressed: bool) {
        *time += 1.0 / 30.0;
        let button = Input::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        app.frame_with(SIZE, *time, vec![Input::PointerMoved(at), button]);
    }

    fn tap(app: &mut Tested, time: &mut f64, at: Pos2) {
        run(app, time, 0.1);
        finger(app, time, at, true);
        finger(app, time, at, false);
        run(app, time, 0.1);
    }

    fn songs(n: usize) -> Vec<Track> {
        (0..n).map(|i| Track { id: format!("song{i}"), title: format!("Song {i}"), duration: Some(200), ..Default::default() }).collect()
    }

    /// Where things stand on this screen.
    fn places() -> layout::Places {
        let i = crate::platform::get().insets();
        layout::places(layout::Room { w: SIZE[0], h: SIZE[1], top: i.top, bottom: i.bottom })
    }

    fn wait(out: &egui::FullOutput) -> std::time::Duration {
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    #[test]
    fn tabs_and_back_go_home_and_then_out() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        run(&mut app, &mut time, 0.5);
        tap(&mut app, &mut time, pos2(343.0, 838.0));
        assert!(matches!(app.page, Page::Library(_)));
        app.go(Page::Playlist("a".into()));
        assert_eq!(nav::tab(&app), Tab::Library, "what's opened from a tab stays in it");
        app.go(Page::Album("b".into()));
        tap(&mut app, &mut time, pos2(206.0, 838.0));
        assert_eq!((app.page.clone(), app.back.len()), (Page::Search(String::new()), 1));
        app.play_loose(songs(3), 0);
        app.set_np_open(true);
        app.mobile.menu_open = true;
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx) && !app.mobile.menu_open && app.np_open);
        assert!(nav::back(&mut app, &ctx) && !app.np_open);
        assert!(nav::back(&mut app, &ctx) && app.page == Page::Home);
        assert!(!nav::back(&mut app, &ctx), "nothing left: Android's own back");
    }

    #[test]
    fn the_player_goes_up_with_the_finger_and_comes_down_again() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(3), 0);
        run(&mut app, &mut time, 1.0);
        let pull = |app: &mut Tested, time: &mut f64, from: f32, to: f32| {
            finger(app, time, pos2(150.0, from), true);
            for i in 1..=8 {
                *time += 1.0 / 60.0;
                app.frame_with(SIZE, *time, vec![Input::PointerMoved(pos2(150.0, from + (to - from) * i as f32 / 8.0))]);
            }
            finger(app, time, pos2(150.0, to), false);
            run(app, time, 1.0);
        };
        pull(&mut app, &mut time, 762.0, 600.0);
        assert!(app.np_open && app.mobile.rise.x == 1.0);
        assert!(app.mobile.menu.is_none(), "a pull is no long press");
        pull(&mut app, &mut time, 300.0, 520.0);
        assert!(!app.np_open && app.mobile.rise.x == 0.0);
    }

    /// The finger from one place to another in `frames`, and up.
    fn pull(app: &mut Tested, time: &mut f64, from: Pos2, to: Pos2, frames: usize) {
        finger(app, time, from, true);
        for i in 1..=frames {
            *time += 1.0 / 60.0;
            app.frame_with(SIZE, *time, vec![Input::PointerMoved(from + (to - from) * i as f32 / frames as f32)]);
        }
        finger(app, time, to, false);
        run(app, time, 1.2);
    }

    fn top() -> f32 {
        crate::platform::get().insets().top
    }

    fn queued(app: &Tested) -> Vec<String> {
        app.queue.entries.iter().map(|e| e.track.id.clone()).collect()
    }

    #[test]
    fn the_panels_open_from_the_player_and_back_folds_them() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(12), 0);
        app.set_np_open(true);
        run(&mut app, &mut time, 1.0);
        // The words' own strip leads to all of them.
        tap(&mut app, &mut time, pos2(206.0, places().below + 33.0));
        run(&mut app, &mut time, 1.0);
        assert!(app.np_tab == NpTab::Lyrics && app.mobile.panel.x == 1.0);
        // On the words a finger scrolls them, and nothing else goes with it.
        pull(&mut app, &mut time, pos2(200.0, 300.0), pos2(200.0, 600.0), 8);
        assert!(app.np_open && app.np_tab == NpTab::Lyrics);
        // From under them it brings the player back.
        pull(&mut app, &mut time, pos2(60.0, 860.0), pos2(60.0, 700.0), 8);
        assert!(app.np_open && app.np_tab == NpTab::Art && app.mobile.panel.x == 0.0);
        // Further up it's the queue, and down again from the top of that.
        pull(&mut app, &mut time, pos2(206.0, 760.0), pos2(206.0, 460.0), 8);
        assert!(app.np_tab == NpTab::UpNext && app.mobile.panel.x == -1.0);
        pull(&mut app, &mut time, pos2(150.0, 300.0), pos2(150.0, 600.0), 8);
        assert!(app.np_open && app.np_tab == NpTab::Art);
        app.np_tab = NpTab::UpNext;
        run(&mut app, &mut time, 1.0);
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx) && app.np_open && app.np_tab == NpTab::Art);
        run(&mut app, &mut time, 1.0);
        app.np_tab = NpTab::UpNext;
        app.set_np_open(false);
        run(&mut app, &mut time, 1.0);
        assert!(app.np_tab == NpTab::Art, "it opens on its cover the next time");
    }

    #[test]
    fn a_swipe_over_the_cover_changes_the_song() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(3), 0);
        app.set_np_open(true);
        run(&mut app, &mut time, 1.0);
        let mut side = |app: &mut Tested, by: f32| pull(app, &mut time, pos2(206.0, 250.0), pos2(206.0 + by, 255.0), 8);
        side(&mut app, 160.0);
        assert_eq!(app.queue.index, Some(0), "there's none before it");
        side(&mut app, -160.0);
        side(&mut app, -160.0);
        assert_eq!(app.queue.index, Some(2));
        side(&mut app, -160.0);
        assert_eq!(app.queue.index, Some(2), "nor after the last");
        side(&mut app, 160.0);
        assert_eq!(app.queue.index, Some(1));
        side(&mut app, -40.0);
        assert!(app.queue.index == Some(1) && app.np_open);
    }

    #[test]
    fn songs_to_come_are_dragged_and_swiped_away() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(9), 1);
        app.set_np_open(true);
        app.np_tab = NpTab::UpNext;
        run(&mut app, &mut time, 1.0);
        // The first of them, song 2, starts 92 under the line.
        let row = |j: f32| top() + 108.0 + 92.0 + (j + 0.5) * 64.0;
        pull(&mut app, &mut time, pos2(384.0, row(0.0)), pos2(384.0, row(2.0)), 12);
        assert_eq!(queued(&app)[..6], ["song0", "song1", "song3", "song4", "song2", "song5"]);
        pull(&mut app, &mut time, pos2(384.0, row(3.0)), pos2(384.0, row(1.0)), 12);
        assert_eq!(queued(&app)[..6], ["song0", "song1", "song3", "song5", "song4", "song2"]);
        assert!(app.mobile.queue.still(), "the rows stand again");
        pull(&mut app, &mut time, pos2(300.0, row(0.0)), pos2(90.0, row(0.0)), 12);
        assert_eq!(queued(&app)[..5], ["song0", "song1", "song5", "song4", "song2"]);
        tap(&mut app, &mut time, pos2(150.0, row(1.0)));
        assert_eq!(app.current_id(), Some("song4"));
        assert!(app.np_open && app.np_tab == NpTab::UpNext);
    }

    #[test]
    fn a_finger_scrolls_lyrics_without_times() {
        use crate::lyrics::{Line, Lyrics, LyricsSet, Provider, Sync};
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(1), 0);
        let lines = (0..60).map(|i| Line { text: format!("line {i}"), ..Default::default() }).collect();
        app.lyrics = Some(("song0".into(), LyricsSet { sources: vec![Lyrics { lines, sync: Sync::None, provider: Provider::BLyricsRich, language: None, songwriters: vec![], unison: None }], ..Default::default() }));
        app.set_np_open(true);
        app.np_tab = NpTab::Lyrics;
        run(&mut app, &mut time, 1.0);
        // The first line that shows.
        let first = |out: &egui::FullOutput| {
            let line = |s: &egui::epaint::ClippedShape| match &s.shape {
                egui::Shape::Text(t) if s.clip_rect.top() > 50.0 && t.pos.y > s.clip_rect.top() => t.galley.text().strip_prefix("line ")?.parse::<usize>().ok(),
                _ => None,
            };
            out.shapes.iter().filter_map(line).min()
        };
        assert_eq!(first(&run(&mut app, &mut time, 0.1)), Some(0));
        let touch = |phase, y: f32| Input::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase, pos: pos2(200.0, y), force: None };
        let button = |y: f32, pressed| Input::PointerButton { pos: pos2(200.0, y), button: PointerButton::Primary, pressed, modifiers: Default::default() };
        // One before, as every phone has had by now: egui learns from it that there's a touch screen.
        app.frame_with(SIZE, time + 0.01, vec![touch(egui::TouchPhase::Start, 860.0), touch(egui::TouchPhase::End, 860.0)]);
        run(&mut app, &mut time, 0.1);
        time += 0.02;
        app.frame_with(SIZE, time, vec![touch(egui::TouchPhase::Start, 600.0), Input::PointerMoved(pos2(200.0, 600.0)), button(600.0, true)]);
        for i in 1..=10 {
            let y = 600.0 - 30.0 * i as f32;
            time += 0.02;
            app.frame_with(SIZE, time, vec![touch(egui::TouchPhase::Move, y), Input::PointerMoved(pos2(200.0, y))]);
        }
        time += 0.02;
        app.frame_with(SIZE, time, vec![touch(egui::TouchPhase::End, 300.0), button(300.0, false), Input::PointerGone]);
        let now = first(&run(&mut app, &mut time, 0.1));
        assert!(now > Some(3), "{now:?}");
        assert!(app.np_open && app.np_tab == NpTab::Lyrics);
    }

    #[test]
    fn settings_open_over_home_and_back_leaves_them() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        run(&mut app, &mut time, 0.5);
        tap(&mut app, &mut time, pos2(380.0, top() + 31.0));
        assert!(app.settings_open);
        run(&mut app, &mut time, 0.5);
        let (on, hq) = (app.autoplay, app.high_quality);
        tap(&mut app, &mut time, pos2(100.0, top() + 170.0));
        assert_eq!(app.mobile.sub, settings::Sub::Accounts, "the first row");
        app.mobile.sub = settings::Sub::Playback;
        run(&mut app, &mut time, 0.4);
        for y in [100.0, 190.0] {
            tap(&mut app, &mut time, pos2(100.0, top() + y));
        }
        assert!(app.autoplay != on && app.high_quality != hq, "both switches answer");
        run(&mut app, &mut time, 0.5);
        let ctx = app.ctx.clone();
        for up in [settings::Sub::Advanced, settings::Sub::None] {
            assert!(nav::back(&mut app, &ctx) && app.settings_open && app.mobile.sub == up);
        }
        assert!(nav::back(&mut app, &ctx) && !app.settings_open);
        assert!(!nav::back(&mut app, &ctx));
        app.go(Page::Settings);
        run(&mut app, &mut time, 0.5);
        tap(&mut app, &mut time, pos2(68.0, 838.0));
        assert!(!app.settings_open && app.page == Page::Home);
    }

    /// The middle of the `k`th of `n` rows in the sheet.
    fn row(n: usize, k: usize) -> Pos2 {
        let bottom = crate::platform::get().insets().bottom;
        pos2(200.0, SIZE[1] - bottom - 14.0 - (n - k) as f32 * 52.0 + 26.0)
    }

    #[test]
    fn the_playing_songs_menu_has_the_sleep_timer_and_the_sound() {
        use super::super::Sleep;
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(3), 0);
        let open = |app: &mut Tested, time: &mut f64, t: &Track| {
            menu::open(app, t, menu::Part::Song);
            run(app, time, 1.0);
        };
        // The current song also has the timer, sound and output controls.
        open(&mut app, &mut time, &songs(1)[0]);
        tap(&mut app, &mut time, row(8, 0));
        assert!(app.mobile.menu_open && app.mobile.menu_part == menu::Part::Sleep);
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx) && app.mobile.menu_open && app.mobile.menu_part == menu::Part::Song);
        run(&mut app, &mut time, 1.0);
        tap(&mut app, &mut time, row(8, 0));
        run(&mut app, &mut time, 1.0);
        // Off, 15, 30, 45, 60, 90, the end of the song.
        tap(&mut app, &mut time, row(7, 2));
        let Some(Sleep::At(at)) = app.sleep else { panic!("no timer") };
        let left = at.saturating_duration_since(std::time::Instant::now()).as_secs();
        assert!(!app.mobile.menu_open && (29 * 60..=30 * 60).contains(&left), "{left}");
        run(&mut app, &mut time, 1.0);
        open(&mut app, &mut time, &songs(1)[0]);
        tap(&mut app, &mut time, row(8, 1));
        run(&mut app, &mut time, 1.0);
        // The speeds, the pitch and the equalizer: heard at once, so it stays open.
        let foot = SIZE[1] - crate::platform::get().insets().bottom - 14.0;
        let speed = |i: usize| pos2(24.0 + (SIZE[0] - 48.0) / 6.0 * (i as f32 + 0.5), foot - 222.0 + 54.0);
        tap(&mut app, &mut time, speed(3));
        assert!(app.tempo_on && app.speed == 1.25 && app.mobile.menu_open);
        tap(&mut app, &mut time, speed(2));
        assert!(!app.tempo_on, "as it was");
        tap(&mut app, &mut time, pos2(200.0, foot - 33.0));
        assert!(app.eq_on && app.mobile.menu_open);
        app.mobile.menu_open = false;
        run(&mut app, &mut time, 1.0);
        open(&mut app, &mut time, &songs(1)[0]);
        tap(&mut app, &mut time, row(8, 3));
        assert!(app.settings_open && app.mobile.sub == settings::Sub::Output);
        assert!(nav::back(&mut app, &ctx) && !app.settings_open);
        run(&mut app, &mut time, 1.0);
        // Another song has none of the player controls.
        open(&mut app, &mut time, &songs(3)[2]);
        tap(&mut app, &mut time, row(4, 1));
        assert!(!app.mobile.menu_open && app.mobile.menu_part == menu::Part::Song);
        assert_eq!(queued(&app), ["song0", "song1", "song2", "song2"]);
    }

    #[test]
    fn the_line_over_the_tabs_seeks_and_leaves_the_rest_alone() {
        use super::super::LibTab;
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.go(Page::Library(LibTab::Downloads));
        app.downloads = Some(songs(40));
        app.play_loose(songs(3), 0);
        app.pass(1.0);
        run(&mut app, &mut time, 1.0);
        let line = places().dock;
        let heard = |app: &Tested| dock::progress(app).0;
        // How far a song of 200 seconds is over there.
        let part = |x: f32| (x - dock::TRACK) / (SIZE[0] - 2.0 * dock::TRACK) * 200.0;
        let near = |a: f32, b: f32| (a - b).abs() < 2.0;
        // The sun goes along with the finger, and the song once that lifts.
        finger(&mut app, &mut time, pos2(206.0, line - 10.0), true);
        for x in [220.0, 250.0, 300.0] {
            time += 1.0 / 60.0;
            app.frame_with(SIZE, time, vec![Input::PointerMoved(pos2(x, line - 14.0))]);
        }
        assert!(app.seek_drag.is_some_and(|s| near(s, part(300.0))), "{:?}", app.seek_drag);
        assert!(app.audio.status.position_smooth().as_secs() < 5);
        finger(&mut app, &mut time, pos2(300.0, line - 14.0), false);
        run(&mut app, &mut time, 0.2);
        app.pass(0.2);
        assert!(app.seek_drag.is_none() && near(app.audio.status.position_smooth().as_secs_f32(), part(300.0)));
        // A tap on it, and a finger that rests there.
        tap(&mut app, &mut time, pos2(120.0, line + 2.0));
        app.pass(0.2);
        run(&mut app, &mut time, 1.0);
        assert!(near(heard(&app), part(120.0)), "{}", heard(&app));
        finger(&mut app, &mut time, pos2(206.0, line + 4.0), true);
        run(&mut app, &mut time, 0.6);
        assert!(app.seek_drag.is_some_and(|s| near(s, 100.0)), "{:?}", app.seek_drag);
        finger(&mut app, &mut time, pos2(206.0, line + 4.0), false);
        run(&mut app, &mut time, 0.2);
        app.pass(0.2);
        run(&mut app, &mut time, 1.0);
        assert!(near(heard(&app), 100.0));
        assert!(!app.np_open && app.mobile.menu.is_none() && app.current_id() == Some("song0"));
        // The page scrolls by a finger that starts on it.
        let first = |out: &egui::FullOutput| {
            let row = |s: &egui::epaint::ClippedShape| match &s.shape {
                egui::Shape::Text(t) if t.pos.y > 80.0 => t.galley.text().strip_prefix("Song ")?.parse::<usize>().ok(),
                _ => None,
            };
            out.shapes.iter().filter_map(row).min()
        };
        app.play_loose(songs(9), 8);
        app.pass(1.0);
        pull(&mut app, &mut time, pos2(206.0, line - 12.0), pos2(200.0, line - 400.0), 8);
        let top = first(&run(&mut app, &mut time, 0.5));
        assert!(top > Some(3), "{top:?}");
        assert!(heard(&app) < 5.0 && !app.np_open);
        // The player comes up from it, and beside it a swipe is for the next song.
        pull(&mut app, &mut time, pos2(206.0, line + 12.0), pos2(210.0, line - 260.0), 8);
        assert!(app.np_open && heard(&app) < 5.0);
        app.set_np_open(false);
        run(&mut app, &mut time, 1.0);
        pull(&mut app, &mut time, pos2(160.0, line + 42.0), pos2(330.0, line + 44.0), 8);
        assert!(app.current_id() == Some("song7") && !app.np_open, "{:?}", app.current_id());
        // A row right over it is still a row, and the small player opens by a tap.
        tap(&mut app, &mut time, pos2(150.0, line - 24.0));
        assert_eq!(app.queue.entries.len(), 40);
        run(&mut app, &mut time, 1.0);
        tap(&mut app, &mut time, pos2(150.0, line + 42.0));
        assert!(app.np_open);
    }

    #[test]
    fn a_coasting_page_cannot_take_a_tab_or_the_player() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.go(Page::Library(super::super::LibTab::Downloads));
        app.downloads = Some(songs(120));
        app.play_loose(songs(3), 1);
        app.pass(6.0);
        run(&mut app, &mut time, 1.0);
        let y = places().dock + layout::SMALL;
        pull(&mut app, &mut time, pos2(100.0, y), pos2(270.0, y), 6);
        assert_eq!(app.current_id(), Some("song0"));
        let flick = |app: &mut Tested, time: &mut f64| {
            finger(app, time, pos2(180.0, 550.0), true);
            *time += 0.02;
            app.frame_with(SIZE, *time, vec![Input::PointerMoved(pos2(180.0, 430.0))]);
            finger(app, time, pos2(180.0, 310.0), false);
        };
        flick(&mut app, &mut time);
        tap(&mut app, &mut time, pos2(120.0, y));
        assert!(app.np_open);
        app.set_np_open(false);
        run(&mut app, &mut time, 1.0);
        flick(&mut app, &mut time);
        tap(&mut app, &mut time, pos2(68.0, places().row));
        assert_eq!(app.page, Page::Home);
    }

    #[test]
    fn the_seek_uses_the_first_fingers_song_and_release_position() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(3), 0);
        app.pass(0.1);
        run(&mut app, &mut time, 1.0);
        let at = pos2(206.0, places().dock);
        finger(&mut app, &mut time, at, true);
        app.next();
        app.pass(0.1);
        finger(&mut app, &mut time, at, false);
        app.pass(0.1);
        assert!(dock::progress(&app).0 < 2.0);
        finger(&mut app, &mut time, at, true);
        run(&mut app, &mut time, 0.4);
        time += 0.01;
        app.frame_with(SIZE, time, vec![Input::PointerGone]);
        run(&mut app, &mut time, 0.4);
        assert!(app.seek_drag.is_none() && dock::progress(&app).0 < 2.0);
        finger(&mut app, &mut time, at, true);
        run(&mut app, &mut time, 0.4);
        time += 0.01;
        let up = Input::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Default::default() };
        app.frame_with(SIZE, time, vec![up, Input::PointerGone, Input::PointerMoved(pos2(360.0, 180.0))]);
        app.pass(0.1);
        assert!((dock::progress(&app).0 - 100.0).abs() < 2.0);
    }

    #[test]
    fn both_sides_of_the_curve_seek_on_each_page() {
        use super::super::LibTab;
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(3), 0);
        app.pass(1.0);
        let line = places().dock;
        for page in [Page::Home, Page::Search(String::new()), Page::Library(LibTab::Playlists),
            Page::Album("a".into()), Page::Artist("b".into()), Page::Playlist("c".into()), Page::Settings] {
            app.go(page.clone());
            run(&mut app, &mut time, 0.8);
            // 19 dp below the edge, 19 dp above the middle.
            tap(&mut app, &mut time, pos2(60.0, line + 25.0));
            app.pass(0.1);
            let at = app.audio.status.position_smooth().as_secs_f32();
            assert!((at - 18.0).abs() < 1.0, "{page:?}: {at}");
            pull(&mut app, &mut time, pos2(206.0, line - 19.0), pos2(295.0, line + 12.0), 8);
            app.pass(0.1);
            let at = app.audio.status.position_smooth().as_secs_f32();
            assert!((at - 150.0).abs() < 1.0, "{page:?}: {at}");
            assert!(app.current_id() == Some("song0") && !app.np_open && !app.mobile.menu_open);
        }
    }

    #[test]
    fn a_seek_belongs_to_the_song_and_ends_on_cancel() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(3), 0);
        app.pass(1.0);
        let at = pos2(206.0, places().dock);
        for cancel in [false, true] {
            run(&mut app, &mut time, 0.8);
            finger(&mut app, &mut time, at, true);
            let held = run(&mut app, &mut time, 0.45);
            assert_eq!(app.seek_drag, Some(100.0));
            assert!(held.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.text() == "1:40" && t.pos.y < at.y - 36.0 && t.galley.size().y >= 22.0)));
            if cancel {
                let taken = Input::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase: egui::TouchPhase::Cancel, pos: at, force: None };
                time += 0.01;
                app.frame_with(SIZE, time, vec![taken, Input::PointerGone]);
            } else {
                app.next();
                app.pass(0.1);
                finger(&mut app, &mut time, at, false);
            }
            run(&mut app, &mut time, 0.3);
            app.pass(0.1);
            assert!(app.seek_drag.is_none() && app.mobile.seeking.is_none());
            assert!(dock::progress(&app).0 < 2.0 && app.current_id() == Some("song1"));
        }
    }

    #[test]
    fn a_sheet_keeps_the_dock_and_the_page_out_of_reach() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(2), 0);
        app.pass(0.3);
        menu::open(&mut app, &songs(1)[0], menu::Part::Sleep);
        run(&mut app, &mut time, 0.7);
        let y = places().dock;
        pull(&mut app, &mut time, pos2(100.0, y), pos2(310.0, y), 7);
        app.pass(0.2);
        assert!(app.mobile.menu_open && !app.np_open && dock::progress(&app).0 < 2.0);
        pull(&mut app, &mut time, pos2(60.0, y - 180.0), pos2(60.0, y + 100.0), 8);
        assert!(!app.mobile.menu_open && app.mobile.menu.is_none() && app.sleep.is_none());
    }

    #[test]
    fn short_screens_keep_the_song_links_and_both_panels() {
        use crate::model::Link;
        let (mut app, mut time) = (App::for_tests(), 0.0);
        let mut tracks = songs(2);
        tracks[0].title = "夜明けの水平線 — Across the water toward the northern lights (Live in Berlin)".into();
        tracks[0].artists = vec![Link { name: "ليلة في المدينة".into(), id: Some("UCabc".into()) }];
        tracks[0].album = Some(Link { name: "Frost".into(), id: Some("MPREabc".into()) });
        app.play_loose(tracks, 0);
        app.pass(0.1);
        let size = [360.0, 640.0];
        let p = layout::places(layout::Room { w: size[0], h: size[1], top: top(), bottom: crate::platform::get().insets().bottom });
        let mut press = |app: &mut Tested, x, y| {
            let at = pos2(x, y);
            for _ in 0..40 {
                time += 1.0 / 60.0;
                app.frame(size, time);
            }
            for pressed in [true, false] {
                time += 1.0 / 60.0;
                let button = Input::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
                app.frame_with(size, time, vec![Input::PointerMoved(at), button]);
            }
            time += 1.0 / 60.0;
            app.frame(size, time);
        };
        app.set_np_open(true);
        assert!(!p.roomy);
        press(&mut app, 98.0, p.row);
        assert!(app.np_tab == NpTab::Lyrics);
        app.np_tab = NpTab::Art;
        press(&mut app, 262.0, p.row);
        assert!(app.np_tab == NpTab::UpNext);
        app.np_tab = NpTab::Art;
        press(&mut app, 150.0, p.artist);
        assert_eq!(app.page, Page::Artist("UCabc".into()));
        app.set_np_open(true);
        press(&mut app, 150.0, p.title);
        assert_eq!(app.page, Page::Album("MPREabc".into()));
    }

    #[test]
    fn what_stands_under_the_controls_does_what_it_says() {
        use crate::backend::Req;
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(6), 0);
        app.set_np_open(true);
        run(&mut app, &mut time, 1.0);
        let (p, ctx) = (places(), app.ctx.clone());
        // Playlist, download, radio, sleep, sound, more.
        let key = |i: usize| pos2(12.0 + (SIZE[0] - 24.0) / 6.0 * (i as f32 + 0.5), p.keys);
        for (i, part) in [(0, menu::Part::Save), (3, menu::Part::Sleep), (4, menu::Part::Sound), (5, menu::Part::Song)] {
            tap(&mut app, &mut time, key(i));
            assert!(app.mobile.menu_open && app.mobile.menu_part == part, "{part:?}");
            assert!(nav::back(&mut app, &ctx) && !app.mobile.menu_open && app.np_open, "one step back, to the player");
            run(&mut app, &mut time, 1.0);
        }
        app.asked();
        tap(&mut app, &mut time, key(1));
        assert!(app.asked().iter().any(|r| matches!(r, Req::DownloadMany { tracks: Some(t), .. } if t.len() == 1 && t[0].id == "song0")));
        // The next songs: one of them, and all of them.
        let next = p.next(1.0);
        tap(&mut app, &mut time, pos2(150.0, next + layout::NEXT + layout::SONG * 0.5));
        run(&mut app, &mut time, 0.5);
        assert!(app.current_id() == Some("song1") && app.np_open && app.np_tab == NpTab::Art);
        tap(&mut app, &mut time, key(2));
        run(&mut app, &mut time, 0.3);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Radio { seed, .. } if seed == "song1")));
        assert_eq!(queued(&app).last().map(String::as_str), Some("song1"), "it goes on, and the radio follows");
        tap(&mut app, &mut time, pos2(150.0, next + 22.0));
        assert!(app.np_tab == NpTab::UpNext);
    }

    #[test]
    fn a_song_goes_into_a_playlist_and_into_a_new_one() {
        use crate::backend::{Library, Req};
        use crate::model::{Card, Target};
        let (mut app, mut time) = (App::for_tests(), 0.0);
        let song = songs(1).remove(0);
        app.logged_in = true;
        let list = Card { title: "Night".into(), subtitle: String::new(), thumbs: Vec::new(), target: Target::Playlist("PLnight".into()), round: false, links: Vec::new(), album: None };
        app.library = Some(Library { playlists: vec![list], albums: Vec::new(), podcasts: Vec::new(), artists: Vec::new(), playlists_failed: false, albums_failed: false, artists_failed: false });
        run(&mut app, &mut time, 0.3);
        // A new one stands over those there are, 62 each.
        let foot = SIZE[1] - crate::platform::get().insets().bottom - 14.0;
        menu::open(&mut app, &song, menu::Part::Save);
        run(&mut app, &mut time, 1.0);
        app.asked();
        tap(&mut app, &mut time, pos2(150.0, foot - 31.0));
        assert!(!app.mobile.menu_open);
        assert!(app.asked().iter().any(|r| matches!(r, Req::AddToPlaylist { playlist_id, tracks, .. } if playlist_id == "PLnight" && tracks[0].id == "song0")));
        run(&mut app, &mut time, 1.0);
        assert!(app.mobile.menu.is_none() && app.dialog.is_none());
        // With no playlists the only row still creates the first one.
        app.library.as_mut().unwrap().playlists.clear();
        menu::open(&mut app, &song, menu::Part::Save);
        run(&mut app, &mut time, 1.0);
        tap(&mut app, &mut time, pos2(150.0, foot - 31.0));
        run(&mut app, &mut time, 1.0);
        assert_eq!(app.mobile.menu_part, menu::Part::Name);
        time += 0.02;
        app.frame_with(SIZE, time, vec![Input::Text("Mine".into())]);
        app.asked();
        tap(&mut app, &mut time, pos2(60.0, foot - 36.0));
        assert!(!app.mobile.menu_open);
        assert!(app.asked().iter().any(|r| matches!(r, Req::CreatePlaylist { title, video_ids } if title == "Mine" && video_ids[0] == "song0")));
    }

    #[test]
    fn a_sheet_row_cannot_turn_into_a_different_action_under_the_finger() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(3), 0);
        menu::open(&mut app, &songs(1)[0], menu::Part::Song);
        run(&mut app, &mut time, 1.0);
        let at = row(5, 0);
        finger(&mut app, &mut time, at, true);
        app.next();
        finger(&mut app, &mut time, at, false);
        run(&mut app, &mut time, 1.0);
        assert!(app.mobile.menu_open && app.mobile.menu_part == menu::Part::Song);
        assert_eq!(queued(&app), ["song0", "song1", "song2"]);
    }

    #[test]
    fn the_playlist_sheet_offers_retry_and_keeps_a_failed_name_for_that_song() {
        use crate::backend::Req;
        let (mut app, mut time) = (App::for_tests(), 0.0);
        let song = &songs(2)[0];
        app.logged_in = true;
        menu::open(&mut app, song, menu::Part::Save);
        app.library_requested = std::time::Instant::now() - std::time::Duration::from_secs(30);
        let out = run(&mut app, &mut time, 1.0);
        let retry = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == tr!("ui-try-again") => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        }).unwrap();
        app.asked();
        tap(&mut app, &mut time, retry);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Library)));
        menu::turn(&mut app, menu::Part::Name);
        run(&mut app, &mut time, 1.0);
        app.mobile.list_name = "My offline draft".into();
        let bottom = SIZE[1] - crate::platform::get().insets().bottom;
        tap(&mut app, &mut time, pos2(60.0, bottom - 50.0));
        assert!(app.asked().iter().any(|r| matches!(r, Req::CreatePlaylist { title, .. } if title == "My offline draft")));
        run(&mut app, &mut time, 1.0);
        menu::open(&mut app, song, menu::Part::Name);
        assert_eq!(app.mobile.list_name, "My offline draft");
        menu::open(&mut app, &songs(2)[1], menu::Part::Name);
        assert!(app.mobile.list_name.is_empty());
    }

    #[test]
    fn a_late_tick_cannot_turn_an_add_into_a_removal() {
        use crate::backend::{Library, Req, Resp};
        use crate::model::{Card, Target};
        let (mut app, mut time) = (App::for_tests(), 0.0);
        let (tx, rx) = crossbeam_channel::unbounded();
        app.ch.resp_rx = rx;
        app.logged_in = true;
        let playlists = (0..200).map(|i| Card {
            title: "Long name ".repeat(30), subtitle: String::new(), thumbs: Vec::new(),
            target: Target::Playlist(format!("PL{i}")), round: false, links: Vec::new(), album: None,
        }).collect();
        app.library = Some(Library { playlists, albums: Vec::new(), podcasts: Vec::new(), artists: Vec::new(), playlists_failed: false, albums_failed: false, artists_failed: false });
        menu::open(&mut app, &songs(1)[0], menu::Part::Save);
        run(&mut app, &mut time, 1.0);
        app.asked();
        let at = pos2(115.0, top() + 28.0 + layout::SMALL_HEAD + 2.5 * layout::LIST);
        tx.send(Resp::PlaylistsWith { video_id: "song0".into(), ids: Some(["PL0".to_owned()].into()) }).unwrap();
        finger(&mut app, &mut time, at, true);
        finger(&mut app, &mut time, at, false);
        assert!(app.mobile.menu_open && app.undo.is_none());
        assert!(!app.asked().iter().any(|r| matches!(r, Req::AddToPlaylist { .. })));
        tap(&mut app, &mut time, at);
        assert!(!app.mobile.menu_open && app.undo.is_some());
    }

    #[test]
    fn a_replaced_queues_radio_cannot_follow_a_playlist_containing_its_seed() {
        use crate::backend::{Req, Resp};
        let mut app = App::for_tests();
        let (tx, rx) = crossbeam_channel::unbounded();
        app.ch.resp_rx = rx;
        app.autoplay = true;
        app.start_radio(songs(1).remove(0), None);
        let ask = app.radio_pending.unwrap();
        app.asked();
        app.play_list(songs(2), 1);
        assert!(app.asked().iter().any(|r| matches!(r, Req::Radio { seed, mix: None, .. } if seed == "song1")));
        tx.send(Resp::Radio { seed: "song0".into(), tracks: songs(4), more: None, smart: false, ask }).unwrap();
        app.pass(0.1);
        assert_eq!(queued(&app), ["song0", "song1"]);
        let ask = app.radio_pending.unwrap();
        let more = Some(crate::ytm::RadioMore { token: "same station".into(), auth: true });
        tx.send(Resp::Radio { seed: "song1".into(), tracks: songs(51), more, smart: false, ask }).unwrap();
        app.pass(0.1);
        assert_eq!(queued(&app).len(), 51);
        app.apply(super::Action::QueueJump(50));
        assert!(app.asked().iter().any(|r| matches!(r, Req::Radio { seed, mix: None, more: Some(page), .. } if seed == "song50" && page.auth && page.token == "same station")));
    }

    #[test]
    fn a_widgets_buttons_reach_the_music() {
        use crate::platform::Pressed;
        let mut app = App::for_tests();
        app.pressed_outside(Pressed::Resume);
        app.pressed_outside(Pressed::Like);
        assert!(!app.playing(), "with nothing to play it's no trouble");
        app.play_loose(songs(9), 0);
        app.pass(1.0);
        assert!(app.playing());
        app.pressed_outside(Pressed::Resume);
        assert!(app.playing(), "it only ever starts");
        app.toggle();
        app.pass(0.5);
        assert!(!app.playing());
        app.pressed_outside(Pressed::Resume);
        app.pass(0.5);
        assert!(app.playing());
        app.pressed_outside(Pressed::Shuffle);
        assert!(app.queue.shuffled());
        app.pass(0.5);
        assert_eq!(app.mobile.marks_told, Some((None, true)), "signed out there's no like to show");
    }

    #[test]
    fn pause_while_loading_works_from_all_three_players() {
        let p = places();
        for (tab, at) in [(None, pos2(SIZE[0] - 92.0, p.dock + layout::SMALL)),
            (Some(NpTab::Art), pos2(206.0, p.transport)), (Some(NpTab::UpNext), pos2(SIZE[0] - 88.0, p.queue - 48.0))] {
            let (mut app, mut time) = (App::for_tests(), 0.0);
            app.silent.hold();
            app.play_loose(songs(3), 0);
            app.pass(0.5);
            app.set_np_open(tab.is_some());
            app.np_tab = tab.unwrap_or_default();
            run(&mut app, &mut time, 1.0);
            assert!(app.buffering && !app.playing());
            tap(&mut app, &mut time, at);
            app.silent.release();
            app.pass(1.0);
            assert!(!app.buffering && !app.playing() && app.resume_at.is_some());
        }
    }

    #[test]
    fn a_headsets_pause_counts_while_a_song_still_loads() {
        use souvlaki::MediaControlEvent as Press;
        for pause in [Press::Pause, Press::Toggle] {
            let mut app = App::for_tests();
            app.silent.hold();
            app.play_loose(songs(3), 0);
            app.pass(0.5);
            assert!(app.buffering && !app.playing());
            app.press(pause);
            app.pass(0.5);
            app.silent.release();
            app.pass(2.0);
            assert!(!app.playing() && !app.buffering, "it doesn't start by itself");
            assert_eq!(app.resume_at, Some(std::time::Duration::ZERO));
            app.press(Press::Play);
            app.pass(2.0);
            assert!(app.playing() && app.current_id() == Some("song0"));
            app.press(Press::Pause);
            app.pass(0.5);
            assert!(!app.playing() && app.resume_at.is_none(), "once it plays the player pauses it");
            app.press(Press::Play);
            app.pass(0.5);
            assert!(app.playing());
        }
    }

    #[test]
    fn downloads_are_a_page_the_library_leads_to() {
        use super::super::LibTab;
        let (mut app, mut time) = (App::for_tests(), 0.0);
        run(&mut app, &mut time, 0.5);
        tap(&mut app, &mut time, pos2(343.0, 838.0));
        tap(&mut app, &mut time, pos2(150.0, top() + 76.0 + 36.0));
        assert_eq!(app.page, Page::Library(LibTab::Downloads), "there signed out, too");
        assert_eq!(nav::tab(&app), Tab::Library);
        app.downloads = Some(songs(40));
        run(&mut app, &mut time, 1.0);
        tap(&mut app, &mut time, pos2(150.0, top() + 74.0 + 70.0 + 64.0 + 32.0));
        assert_eq!((app.current_id(), app.queue.entries.len()), (Some("song1"), 40));
        run(&mut app, &mut time, 1.0);
        tap(&mut app, &mut time, pos2(343.0, 838.0));
        assert_eq!(app.page, Page::Library(LibTab::Playlists), "the tab leads back");
    }

    #[test]
    fn very_many_downloads_are_asked_about_first() {
        use super::super::dialogs::DownloadConfirmation;
        use crate::model::Target;
        // From above a finger comes to Download first, from below to Cancel.
        let down: Vec<f32> = (0..40).map(|i| 300.0 + 10.0 * i as f32).collect();
        for (places, sent) in [(down.clone(), 1), (down.into_iter().rev().collect(), 0)] {
            let (mut app, mut time) = (App::for_tests(), 0.0);
            run(&mut app, &mut time, 0.3);
            app.download_confirmations.push(DownloadConfirmation { target: Some(Target::Playlist("PL".into())), title: "Mix".into(), tracks: songs(120), count: 120, kept: false, manual: true });
            let ctx = app.ctx.clone();
            app.asked();
            for y in places {
                if app.next_question(&ctx).is_some() {
                    tap(&mut app, &mut time, pos2(70.0, y));
                }
            }
            let asked = app.asked().into_iter().filter(|r| matches!(r, crate::backend::Req::DownloadMany { confirmed: true, .. })).count();
            assert!(app.next_question(&ctx).is_none());
            assert_eq!(asked, sent);
        }
    }

    #[test]
    fn a_finger_draws_the_equalizers_curve() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        run(&mut app, &mut time, 0.3);
        (app.settings_open, app.mobile.sub, app.eq_on) = (true, settings::Sub::Equalizer, true);
        run(&mut app, &mut time, 0.6);
        pull(&mut app, &mut time, pos2(50.0, top() + 230.0), pos2(200.0, top() + 230.0), 3);
        let g = app.eq_gains;
        assert!(g[..4].iter().all(|v| *v > 0.0 && *v == g[0]), "each band it went over: {g:?}");
        assert!(g[6..].iter().all(|v| *v == 0.0), "and no other: {g:?}");
        app.eq_on = false;
        pull(&mut app, &mut time, pos2(50.0, top() + 330.0), pos2(200.0, top() + 330.0), 3);
        assert_eq!(app.eq_gains, g, "switched off it stays as it is");
    }

    #[test]
    fn widgets_and_their_shadow_are_set_in_the_settings() {
        use settings::Sub;
        let (mut app, mut time) = (App::for_tests(), 0.0);
        run(&mut app, &mut time, 0.3);
        (app.settings_open, app.mobile.sub) = (true, Sub::Widgets);
        run(&mut app, &mut time, 0.6);
        // Use the rendered labels: the preview changes height, and the choices wrap.
        let find = |app: &mut Tested, time: &mut f64, label: &str| {
            let frame = run(app, time, 0.6);
            frame.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
                _ => None,
            }).unwrap_or_else(|| panic!("missing {label}"))
        };
        let row = find(&mut app, &mut time, tr!("phone-shadow"));
        tap(&mut app, &mut time, row);
        assert!(app.mobile.sub == Sub::Shadow);
        assert_eq!(app.mobile.prefs.widgets, Default::default());
        let all = find(&mut app, &mut time, tr!("phone-shadow-all"));
        tap(&mut app, &mut time, all);
        assert!(!app.mobile.prefs.widgets.shadow);
        tap(&mut app, &mut time, all);
        assert!(app.mobile.prefs.widgets.shadow);
        let way = find(&mut app, &mut time, tr!("phone-shadow-reach"));
        tap(&mut app, &mut time, way);
        assert_eq!(app.mobile.prefs.widgets.presses[0].way, 1);
        let line = find(&mut app, &mut time, tr!("settings-speed")).y + 32.0;
        pull(&mut app, &mut time, pos2(206.0, line), pos2(400.0, line), 5);
        let p = app.mobile.prefs.widgets.presses;
        assert_eq!((p[0].on, p[0].speed), (true, 2.0), "to the end of the line");
        assert_eq!(p[1..], super::prefs::Widgets::default().presses[1..], "each has its own");
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx) && app.mobile.sub == Sub::Widgets, "back to where it was opened from");
        run(&mut app, &mut time, 0.6);
        let cover = find(&mut app, &mut time, tr!("phone-style-cover"));
        tap(&mut app, &mut time, cover);
        assert_eq!(app.mobile.prefs.widgets.style, [1, 0, 0, 0, 0, 0], "the second of the wide ones");
        assert!(nav::back(&mut app, &ctx) && app.mobile.sub == Sub::None && app.settings_open);
    }

    fn label_center(out: &egui::FullOutput, label: &str) -> Option<Pos2> {
        out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0).filter(|p| s.clip_rect.contains(*p)),
            _ => None,
        })
    }

    #[test]
    fn an_invite_shows_the_code_and_waits_for_join() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.go(Page::Search(String::new()));
        app.search_text = "https://aerimusic.app/jam/?c=abc234".into();
        app.submit_search();
        let out = run(&mut app, &mut time, 0.5);
        assert_eq!(app.page, Page::Jam);
        assert!(label_center(&out, "ABC234").is_some());
        assert!(label_center(&out, tr!("jam-join-button")).is_some());
        let ctx = app.ctx.clone();
        assert!(nav::back(&mut app, &ctx));
        assert!(matches!(app.page, Page::Search(_)) && !app.jam.active());
    }

    #[test]
    fn a_theme_waits_for_acceptance_and_leaves_the_next_question_reachable() {
        use super::super::{dialogs::DownloadConfirmation, flow::Question};
        let (mut app, mut time) = (App::for_tests(), 0.0);
        let ctx = app.ctx.clone();
        let original = app.theme_id.clone();
        for back in [false, true] {
            app.search_text = "https://themes.example/theme/midnight-drive".into();
            app.submit_search();
            let out = run(&mut app, &mut time, 0.3);
            assert!(label_center(&out, tr!("dialog-theme-link-install")).is_some());
            app.download_confirmations.push(DownloadConfirmation { target: None, title: "Mix".into(), tracks: songs(120), count: 120, kept: false, manual: true });
            if back {
                assert!(nav::back(&mut app, &ctx));
            } else {
                tap(&mut app, &mut time, label_center(&out, tr!("ui-cancel")).unwrap());
            }
            assert_eq!(menu::pending(&mut app, &ctx), Some(Question::LargeDownload));
            assert!(nav::back(&mut app, &ctx));
            assert_eq!(app.theme_id, original);
            assert!(menu::pending(&mut app, &ctx).is_none());
        }
        // A built-in one needs no network.
        let other = if original == "classic" { "umbra" } else { "classic" };
        app.search_text = format!("umbramusic://theme/{other}");
        app.submit_search();
        let out = run(&mut app, &mut time, 0.3);
        assert_eq!(app.theme_id, original);
        let at = label_center(&out, tr!("dialog-theme-switch")).unwrap();
        finger(&mut app, &mut time, at, true);
        finger(&mut app, &mut time, at, false);
        assert_eq!(app.theme_id, other);
    }

    #[test]
    fn a_long_download_question_scrolls_to_cancel_in_a_short_window() {
        use super::super::dialogs::DownloadConfirmation;
        let mut app = App::for_tests();
        let size = [360.0, 240.0];
        app.go(Page::Playlist("PL".into()));
        app.download_confirmations.push(DownloadConfirmation { target: None, title: "Long title ".repeat(24), tracks: songs(120), count: 120, kept: false, manual: true });
        let button = |pos, pressed| Input::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        let out = app.frame(size, 0.1);
        assert!(label_center(&out, tr!("ui-cancel")).is_none());
        let from = pos2(180.0, 180.0);
        let to = pos2(180.0, 60.0);
        app.frame_with(size, 0.2, vec![Input::PointerMoved(from), button(from, true)]);
        app.frame_with(size, 0.22, vec![Input::PointerMoved(to)]);
        app.frame_with(size, 0.24, vec![button(to, false)]);
        for i in 1..60 {
            app.frame(size, 0.24 + i as f64 / 15.0);
        }
        let at = label_center(&app.frame(size, 4.3), tr!("ui-cancel")).unwrap();
        app.frame_with(size, 4.4, vec![Input::PointerMoved(at), button(at, true)]);
        app.frame_with(size, 4.5, vec![button(at, false)]);
        assert!(app.download_confirmations.is_empty());
        assert_eq!(app.page, Page::Playlist("PL".into()));
        assert!(!app.asked().iter().any(|r| matches!(r, crate::backend::Req::DownloadMany { .. })));
    }

    #[test]
    fn back_dismisses_the_question_before_the_player() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(2), 0);
        app.set_np_open(true);
        run(&mut app, &mut time, 1.0);
        let ctx = app.ctx.clone();
        assert!(app.offer_backup_stream(std::time::Duration::from_secs(5)));
        assert!(nav::back(&mut app, &ctx));
        assert!(app.np_open && !app.backup_stream && app.next_question(&ctx).is_none());
    }

    #[test]
    fn the_question_that_stops_the_music_can_be_answered() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(1), 0);
        run(&mut app, &mut time, 0.3);
        assert!(app.offer_backup_stream(std::time::Duration::from_secs(5)));
        let ctx = app.ctx.clone();
        for y in (300..700).step_by(20) {
            tap(&mut app, &mut time, pos2(70.0, y as f32));
        }
        assert!(app.next_question(&ctx).is_none() && app.backup_stream);
    }

    #[test]
    fn a_finger_android_takes_away_leaves_nothing_halfway() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(3), 0);
        run(&mut app, &mut time, 1.0);
        finger(&mut app, &mut time, pos2(150.0, 762.0), true);
        for y in [740.0, 720.0, 700.0] {
            time += 1.0 / 60.0;
            app.frame_with(SIZE, time, vec![Input::PointerMoved(pos2(150.0, y))]);
        }
        assert!(app.mobile.rise.x > 0.0);
        let gone = Input::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase: egui::TouchPhase::Cancel, pos: pos2(150.0, 700.0), force: None };
        time += 1.0 / 60.0;
        app.frame_with(SIZE, time, vec![gone, Input::PointerGone]);
        run(&mut app, &mut time, 1.0);
        assert!(!app.np_open && app.mobile.rise.x == 0.0);
    }

    #[test]
    fn a_stationary_queue_handle_needs_no_animation_frames() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        app.play_loose(songs(12), 0);
        app.pass(1.0);
        app.toggle();
        app.pass(0.5);
        app.set_np_open(true);
        app.np_tab = NpTab::UpNext;
        run(&mut app, &mut time, 1.0);
        let at = pos2(384.0, places().queue + layout::QUEUE_HEAD + 96.0);
        finger(&mut app, &mut time, at, true);
        let out = run(&mut app, &mut time, 2.0);
        assert!(!app.mobile.queue.still());
        assert!(wait(&out) >= std::time::Duration::from_secs(1), "{:?}", wait(&out));
        finger(&mut app, &mut time, at, false);
    }

    #[test]
    fn nothing_is_drawn_while_nothing_moves() {
        let (mut app, mut time) = (App::for_tests(), 0.0);
        for page in [Page::Home, Page::Search("a".into()), Page::Library(super::super::LibTab::Playlists), Page::Album("a".into())] {
            app.page = page.clone();
            app.page_loaded();
            let out = run(&mut app, &mut time, 9.0);
            assert!(wait(&out) > std::time::Duration::from_secs(5), "{page:?}: {:?}", wait(&out));
        }
        // A song that plays moves the line, a pixel at a time.
        app.play_loose(songs(1), 0);
        app.pass(1.0);
        let out = run(&mut app, &mut time, 3.0);
        assert!(app.playing());
        assert!(wait(&out) >= std::time::Duration::from_millis(200), "{:?}", wait(&out));
        app.toggle();
        let lines = (0..30).map(|i| crate::lyrics::Line { start: i * 4000, dur: 3900, text: format!("line {i}"), ..Default::default() }).collect();
        let lyrics = crate::lyrics::Lyrics { lines, sync: crate::lyrics::Sync::Line, provider: crate::lyrics::Provider::BLyricsRich, language: None, songwriters: vec![], unison: None };
        app.lyrics = Some(("song0".into(), crate::lyrics::LyricsSet { sources: vec![lyrics], ..Default::default() }));
        app.set_np_open(true);
        for tab in [NpTab::Art, NpTab::Lyrics, NpTab::UpNext] {
            app.np_tab = tab;
            app.pass(1.0);
            // The screen's high rate is let go of a little after the last movement.
            let out = run(&mut app, &mut time, 8.0);
            assert!(!app.no_lyrics() && app.lyrics.is_some());
            assert!(wait(&out) > std::time::Duration::from_secs(5), "paused, player: {:?}", wait(&out));
        }
        app.set_np_open(false);
        app.pass(1.0);
        let out = run(&mut app, &mut time, 8.0);
        assert!(app.mobile.swift.is_none());
        assert!(wait(&out) > std::time::Duration::from_secs(5), "paused: {:?}", wait(&out));
    }
}
