//! Themes from outside the app: installed from where they're shared (a link, or a card in
//! Settings › Themes) or from a file, and removed again.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{App, Dialog};
use crate::preset::{self, InstallError};
use crate::themes_site::{self, Card, FetchError};

/// The list in Settings is asked for again after this long, while it's on show; sooner
/// when the last answer was none.
const TOP_FOR: Duration = Duration::from_secs(10 * 60);
const TOP_RETRY: Duration = Duration::from_secs(60);

/// How long until the list is asked for again: `asked` is how long ago it last was (never,
/// if `None`) and `failed` whether that got no answer. Zero when it's due.
fn top_due_in(asked: Option<Duration>, failed: bool) -> Duration {
    let every = if failed { TOP_RETRY } else { TOP_FOR };
    asked.map_or(Duration::ZERO, |ago| every.saturating_sub(ago))
}

/// What came back from a thread or the backend.
enum Event {
    /// A theme's file from the site. `show`: it came by a link, so Settings opens on it.
    Downloaded { slug: String, file: Result<String, FetchError>, show: bool, choice: u64 },
    /// The most downloaded themes.
    Top(Result<Vec<Card>, FetchError>),
    /// A theme file picked in Settings.
    Picked(Result<(Option<String>, String), Failure>),
    Installed { id: String, preset: Result<&'static preset::Preset, Failure>, choice: u64 },
    Removed { id: String, name: String, ok: bool },
    Image { id: String, image: Option<String> },
}

/// One queue per phone session. The files and their image notes must stay in order
/// even if a download finishes during an import or a removal.
enum Files {
    Install { id: String, json: String, image: Option<String>, choice: u64 },
    Remove { id: String, name: String },
    Image { id: String, update: Option<String> },
    #[cfg(test)]
    Pause(crossbeam_channel::Receiver<()>),
}

impl Files {
    fn run(self, dir: &Path) -> Option<Event> {
        Some(match self {
            Files::Install { id, json, image, choice } => {
                let preset = if json.len() > preset::MAX_THEME_BYTES || id_in(&json).as_deref() != Some(id.as_str()) {
                    Err(Failure::Invalid)
                } else {
                    match preset::install(dir, &json) {
                        Ok(p) => {
                            if let Some(image) = image {
                                note_image(dir, &id, &image);
                            }
                            Ok(p)
                        }
                        Err(InstallError::BuiltIn) => Ok(preset::get(&id)),
                        Err(e) => Err(Failure::of(&e).unwrap_or(Failure::Invalid)),
                    }
                };
                Event::Installed { id, preset, choice }
            }
            Files::Remove { id, name } => {
                let ok = preset::remove(dir, &id);
                if ok {
                    let _ = std::fs::remove_file(image_note(dir, &id));
                }
                Event::Removed { id, name, ok }
            }
            Files::Image { id, update } => {
                if !preset::is_installed(&id) || !preset::valid_id(&id) {
                    return None;
                }
                let old = noted_image(dir, &id);
                if let Some(image) = &update && old.as_ref() != Some(image) {
                    note_image(dir, &id, image);
                }
                Event::Image { id, image: update.or(old) }
            }
            #[cfg(test)]
            Files::Pause(resume) => {
                let _ = resume.recv();
                return None;
            }
        })
    }
}

pub(super) struct Themes {
    tx: crossbeam_channel::Sender<Event>,
    rx: crossbeam_channel::Receiver<Event>,
    /// Being downloaded: asked for again meanwhile, a theme isn't fetched twice.
    installing: HashSet<String>,
    files: Option<crossbeam_channel::Sender<Files>>,
    /// A later selection wins, including over downloads still in flight.
    choice: u64,
    /// The most downloaded themes, as last heard, when they were asked for, whether the
    /// answer is still to come, and whether the last one was none.
    top: Vec<Card>,
    top_asked: Option<Instant>,
    top_loading: bool,
    top_failed: bool,
    /// Each installed theme's picture on the site, read once from beside its file.
    images: HashMap<String, Option<String>>,
    /// The theme of a link still to be asked about, once nothing else is open.
    link: Option<String>,
}

impl Themes {
    fn next_choice(&mut self) -> u64 {
        self.choice = self.choice.wrapping_add(1);
        self.choice
    }

    /// A link to the theme `slug` came, with `showing` open: the newest is the one asked
    /// about, after the one on screen. That one again changes nothing.
    fn ask_link(&mut self, slug: String, showing: Option<&Dialog>) {
        if !matches!(showing, Some(Dialog::ConfirmTheme(shown)) if *shown == slug) {
            self.link = Some(slug);
        }
    }

    pub(super) fn link_waits(&self) -> bool {
        self.link.is_some()
    }

    /// The waiting link's question, unless something else is `open`.
    pub(super) fn next_question(&mut self, open: bool) -> Option<Dialog> {
        if open { None } else { self.link.take().map(Dialog::ConfirmTheme) }
    }
}

impl Default for Themes {
    fn default() -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        Self { tx, rx, installing: HashSet::new(), files: None, choice: 0, top: Vec::new(), top_asked: None, top_loading: false, top_failed: false, images: HashMap::new(), link: None }
    }
}

/// Why a theme wasn't installed, as it's told: one message each (`say`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Failure {
    Unreachable,
    NotFound,
    Newer,
    Invalid,
    Save,
    /// The site has no address yet, so there's nowhere to download from.
    NoSite,
}

impl From<FetchError> for Failure {
    fn from(e: FetchError) -> Self {
        match e {
            FetchError::Unreachable => Failure::Unreachable,
            FetchError::NotFound => Failure::NotFound,
            FetchError::TooLarge => Failure::Invalid,
            FetchError::NoSite => Failure::NoSite,
        }
    }
}

impl Failure {
    /// `None` for a built-in theme's id: that one is picked instead, which is no failure.
    fn of(e: &InstallError) -> Option<Failure> {
        match e {
            InstallError::NewerFormat => Some(Failure::Newer),
            InstallError::TooLarge | InstallError::Invalid(_) => Some(Failure::Invalid),
            InstallError::Io(_) => Some(Failure::Save),
            InstallError::BuiltIn => None,
        }
    }

    fn say(self) -> &'static str {
        match self {
            Failure::Unreachable => crate::tr!("themes-failed-unreachable"),
            Failure::NotFound => crate::tr!("themes-failed-not-found"),
            Failure::Newer => crate::tr!("themes-failed-newer"),
            Failure::Invalid => crate::tr!("themes-failed-invalid"),
            Failure::Save => crate::tr!("themes-failed-save"),
            Failure::NoSite => crate::tr!("themes-failed-no-site"),
        }
    }
}

/// The id a theme file gives itself, if it's a file with one.
pub(super) fn id_in(json: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Named {
        id: String,
    }
    serde_json::from_str::<Named>(json).ok().map(|n| n.id)
}

/// What a theme link asks before anything is downloaded or changed: its title, its text
/// and its button. `builtin` names the app's own theme of that id, `installed` the
/// installed one the download would replace.
fn link_question(slug: &str, builtin: Option<&str>, installed: Option<&str>) -> (&'static str, String, &'static str) {
    if let Some(name) = builtin {
        return (crate::tr!("dialog-theme-switch-title"), crate::tr!("dialog-theme-switch-body", name = name), crate::tr!("dialog-theme-switch"));
    }
    let mut body = crate::tr!("dialog-theme-link-body", id = slug);
    if let Some(name) = installed {
        body.push_str("\n\n");
        body.push_str(&crate::tr!("dialog-theme-link-replace", name = name));
    }
    (crate::tr!("dialog-theme-link-title"), body, crate::tr!("dialog-theme-link-install"))
}

/// The question for a link to the theme `slug`, by the themes here now.
pub(super) fn theme_link_question(slug: &str) -> (&'static str, String, &'static str) {
    let name = || preset::get(slug).name.as_str();
    link_question(slug, preset::is_builtin(slug).then(name), preset::is_installed(slug).then(name))
}

/// Where an installed theme's picture is noted: not `.json`, which is a theme's own file.
fn image_note(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.meta"))
}

/// The picture noted for an installed theme, if it's one of the site's.
fn noted_image(dir: &Path, id: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Note {
        image: String,
    }
    let note = image_note(dir, id);
    // A note is one short line: anything longer isn't one.
    if std::fs::metadata(&note).ok()?.len() > 1024 {
        return None;
    }
    let image = serde_json::from_str::<Note>(&std::fs::read_to_string(note).ok()?).ok()?.image;
    themes_site::valid_image(&image).then_some(image)
}

fn note_image(dir: &Path, id: &str, image: &str) {
    if let Err(e) = std::fs::write(image_note(dir, id), serde_json::json!({ "image": image }).to_string()) {
        log::warn!("theme {id}: its picture wasn't noted: {e}");
    }
}

/// A theme file picked from disk, read if it's no larger than a theme may be.
fn read_theme_file(path: &Path) -> Result<String, Failure> {
    let unread = |e: std::io::Error| {
        log::warn!("theme file {}: {e}", path.display());
        Failure::Invalid
    };
    if std::fs::metadata(path).map_err(unread)?.len() > preset::MAX_THEME_BYTES as u64 {
        log::warn!("theme file {}: too large", path.display());
        return Err(Failure::Invalid);
    }
    std::fs::read_to_string(path).map(|text| text.trim_start_matches('\u{feff}').to_owned()).map_err(unread)
}

impl App {
    fn themes_dir(&self) -> PathBuf {
        preset::themes_dir(self.backend.data_dir())
    }

    fn theme_files(&mut self, work: Files) -> bool {
        if self.themes.files.is_none() {
            let (send, jobs) = crossbeam_channel::unbounded::<Files>();
            let (events, dir, backend) = (self.themes.tx.clone(), self.themes_dir(), self.backend.clone());
            let worker = std::thread::Builder::new().name("theme files".into()).spawn(move || {
                for work in jobs {
                    if let Some(event) = work.run(&dir) {
                        if events.send(event).is_err() {
                            break;
                        }
                        backend.wake();
                    }
                }
            });
            if worker.is_err() {
                return false;
            }
            self.themes.files = Some(send);
        }
        self.themes.files.as_ref().is_some_and(|tx| tx.send(work).is_ok())
    }

    #[cfg(test)]
    pub(super) fn hold_theme_files(&mut self) -> crossbeam_channel::Sender<()> {
        let (resume, wait) = crossbeam_channel::bounded(1);
        assert!(self.theme_files(Files::Pause(wait)));
        resume
    }

    /// The id was reserved when the download or import was confirmed.
    fn write_theme(&mut self, id: String, json: String, choice: u64) {
        let image = self.themes.top.iter().find(|c| c.slug == id).and_then(|c| c.image.clone());
        if !self.theme_files(Files::Install { id: id.clone(), json, image, choice }) {
            self.themes.installing.remove(&id);
            self.toast(Failure::Save.say());
        }
    }

    /// Changes the theme, as a click on its card in Settings does.
    pub(super) fn set_theme(&mut self, id: &str) {
        self.themes.next_choice();
        self.apply_theme(id);
    }

    fn apply_theme(&mut self, id: &str) {
        let id = preset::current_id(id);
        if self.theme_id == id {
            return;
        }
        self.theme_id = id.to_owned();
        // The blur is baked into the art when it arrives: the same song needs it again.
        self.art_key = None;
        self.request_art();
    }

    /// Settings › Themes, for a theme that came by a link. Not over the full-screen player.
    fn show_themes(&mut self) {
        if self.fullscreen {
            return;
        }
        self.go(super::Page::Settings);
        self.settings_tab = super::pages::SettingsTab::Themes;
        self.settings_page = true;
    }

    /// Installs the shared theme `slug` and changes to it: downloaded again if it's here
    /// already, which is how a newer version of it arrives. A built-in theme's id only
    /// picks that theme. `show`: asked for by a link, not from Settings.
    pub(super) fn install_theme(&mut self, slug: String, show: bool) {
        if preset::is_builtin(&slug) {
            self.set_theme(&slug);
            self.toast(crate::tr!("themes-applied", name = preset::get(&slug).name.as_str()));
            if show {
                self.show_themes();
            }
            return;
        }
        // Nowhere to download it from: said, and nothing is asked.
        if themes_site::base().is_none() {
            self.toast(Failure::NoSite.say());
            return;
        }
        if !self.themes.installing.insert(slug.clone()) {
            return;
        }
        log::info!("themes: installing {slug}");
        let choice = self.themes.next_choice();
        let (tx, backend) = (self.themes.tx.clone(), self.backend.clone());
        self.backend.spawn(async move {
            let file = themes_site::download(&slug).await;
            let _ = tx.send(Event::Downloaded { slug, file, show, choice });
            backend.wake();
        });
    }

    /// A theme by a link, from outside the app or pasted in search: asked about first, as it
    /// downloads a theme and changes to it. Whatever is open stays, and the question waits
    /// for it to close (`draw_dialog`). With nowhere to download from, that's said and
    /// nothing is asked.
    pub(super) fn ask_theme_link(&mut self, slug: String) {
        if !preset::is_builtin(&slug) && themes_site::base().is_none() {
            return self.install_theme(slug, true);
        }
        self.themes.ask_link(slug, self.dialog.as_ref());
    }

    /// Removes an installed theme; the app's own takes its place if it was in use.
    pub(super) fn remove_theme(&mut self, id: &str) {
        let name = preset::get(id).name.clone();
        if super::mobile::on() {
            if self.themes.installing.insert(id.into()) && !self.theme_files(Files::Remove { id: id.into(), name: name.clone() }) {
                self.themes.installing.remove(id);
                self.toast(crate::tr!("themes-remove-failed", name = name));
            }
            return;
        }
        let dir = self.themes_dir();
        if !preset::remove(&dir, id) {
            self.toast(crate::tr!("themes-remove-failed", name = name));
            return;
        }
        let _ = std::fs::remove_file(image_note(&dir, id));
        self.themes.images.remove(id);
        if self.theme_id == id {
            self.set_theme(preset::DEFAULT_ID);
        }
        self.toast(crate::tr!("themes-removed", name = name));
    }

    /// Settings › Themes › Import theme file: picked and read on its own thread.
    pub(super) fn pick_theme_file(&self, ctx: &egui::Context) {
        let (tx, ctx) = (self.themes.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let dialog = crate::filepick::FileDialog::new().set_title(crate::tr!("themes-import")).add_filter("JSON", &["json"]);
            if let Some(path) = super::picking(|| dialog.pick_file()) {
                let _ = tx.send(Event::Picked(read_theme_file(&path).map(|json| (id_in(&json), json))));
                ctx.request_repaint();
            }
        });
    }

    /// A theme file that arrived: installed and changed to, or said why not. `slug`: the
    /// id it was asked for by, which the file must be for.
    fn install_theme_file(&mut self, json: &str, slug: Option<&str>) -> bool {
        if slug.is_some_and(|slug| id_in(json).as_deref() != Some(slug)) {
            log::warn!("themes: the file for {} is not that theme's", slug.unwrap_or_default());
            self.toast(Failure::Invalid.say());
            return false;
        }
        let dir = self.themes_dir();
        match preset::install(&dir, json) {
            Ok(p) => {
                log::info!("themes: installed {}", p.id);
                // Its picture, where the list has it; one noted before stays otherwise.
                if let Some(image) = self.themes.top.iter().find(|c| c.slug == p.id).and_then(|c| c.image.clone()) {
                    note_image(&dir, &p.id, &image);
                }
                self.themes.images.remove(&p.id);
                // In use already, it's a newer version of itself: `set_theme` sees no change,
                // and the cover's blur is baked into the art as the old one had it.
                if self.theme_id == p.id {
                    self.art_key = None;
                    self.request_art();
                }
                self.set_theme(&p.id);
                self.toast(crate::tr!("themes-installed-toast", name = p.name.as_str()));
                true
            }
            Err(e) => {
                log::warn!("themes: not installed: {e:?}");
                match Failure::of(&e) {
                    Some(failure) => self.toast(failure.say()),
                    // A built-in theme's file: that theme is here already.
                    None => {
                        let id = id_in(json).unwrap_or_default();
                        self.set_theme(&id);
                        self.toast(crate::tr!("themes-already-included", name = preset::get(&id).name.as_str()));
                    }
                }
                false
            }
        }
    }

    /// Every frame: what the downloads and the file picker handed over.
    pub(super) fn themes_poll(&mut self) {
        while let Ok(event) = self.themes.rx.try_recv() {
            match event {
                Event::Downloaded { slug, file: Ok(json), choice, .. } if super::mobile::on() => {
                    self.write_theme(slug, json, choice);
                }
                Event::Downloaded { slug, file, show, .. } => {
                    self.themes.installing.remove(&slug);
                    match file {
                        Ok(json) => {
                            if self.install_theme_file(&json, Some(&slug)) && show {
                                self.show_themes();
                            }
                        }
                        Err(e) => {
                            log::warn!("themes: {slug} not downloaded: {e:?}");
                            self.toast(Failure::from(e).say());
                        }
                    }
                }
                Event::Top(top) => {
                    self.themes.top_loading = false;
                    self.themes.top_failed = top.is_err();
                    match top {
                        Ok(cards) => {
                            // A theme that came by a link has its picture here.
                            let dir = self.themes_dir();
                            for (c, image) in cards.iter().filter_map(|c| Some((c, c.image.as_deref()?))) {
                                if !preset::is_installed(&c.slug) {
                                    continue;
                                }
                                if super::mobile::on() {
                                    self.theme_files(Files::Image { id: c.slug.clone(), update: Some(image.to_owned()) });
                                } else if noted_image(&dir, &c.slug).as_deref() != Some(image) {
                                    note_image(&dir, &c.slug, image);
                                    self.themes.images.remove(&c.slug);
                                }
                            }
                            self.themes.top = cards;
                        }
                        // What was listed before stays; with nothing, the section is only its link.
                        Err(e) => log::warn!("themes: no list: {e:?}"),
                    }
                }
                Event::Picked(Ok((id, json))) if super::mobile::on() => super::mobile::themes::picked(self, id, json),
                Event::Picked(Ok((_, json))) => {
                    self.install_theme_file(&json, None);
                }
                Event::Picked(Err(failure)) => self.toast(failure.say()),
                Event::Installed { id, preset, choice } => {
                    self.themes.installing.remove(&id);
                    match preset {
                        Err(failure) => self.toast(failure.say()),
                        Ok(p) => {
                            self.themes.images.remove(&id);
                            if self.theme_id == id {
                                self.art_key = None;
                                self.request_art();
                            }
                            if choice == self.themes.choice {
                                self.apply_theme(&p.id);
                            }
                            if preset::is_builtin(&id) {
                                self.toast(crate::tr!("themes-already-included", name = p.name.as_str()));
                            } else {
                                self.toast(crate::tr!("themes-installed-toast", name = p.name.as_str()));
                            }
                        }
                    }
                }
                Event::Removed { id, name, ok } => {
                    self.themes.installing.remove(&id);
                    if !ok {
                        self.toast(crate::tr!("themes-remove-failed", name = name));
                        continue;
                    }
                    self.themes.images.remove(&id);
                    if self.theme_id == id {
                        self.apply_theme(preset::DEFAULT_ID);
                    }
                    self.toast(crate::tr!("themes-removed", name = name));
                }
                Event::Image { id, image } => {
                    if preset::is_installed(&id) {
                        self.themes.images.insert(id, image);
                    }
                }
            }
        }
    }

    /// The most downloaded themes, for Settings › Themes while it's on show: asked for the
    /// first time it is, and again every so often, sooner after no answer.
    pub(super) fn top_themes(&mut self, ctx: &egui::Context) -> Vec<Card> {
        let due_in = |t: &Themes| top_due_in(t.top_asked.map(|at| at.elapsed()), t.top_failed);
        if due_in(&self.themes).is_zero() && !self.themes.top_loading {
            self.themes.top_loading = true;
            self.themes.top_asked = Some(Instant::now());
            let (tx, backend) = (self.themes.tx.clone(), self.backend.clone());
            self.backend.spawn(async move {
                let _ = tx.send(Event::Top(themes_site::top().await));
                backend.wake();
            });
        }
        // Left open and idle, it still asks again when that's due.
        if !self.themes.top_loading && !super::mobile::on() {
            ctx.request_repaint_after(due_in(&self.themes) + Duration::from_secs(1));
        }
        self.themes.top.clone()
    }

    /// The phone checks freshness when the gallery is visible, without setting an idle timer.
    pub(super) fn phone_gallery(&mut self, ctx: &egui::Context, retry: bool) -> (Vec<Card>, bool, bool) {
        if retry && !self.themes.top_loading {
            self.themes.top_asked = None;
        }
        let cards = if cfg!(test) { self.top_themes_known() } else { self.top_themes(ctx) };
        (cards, self.themes.top_loading, self.themes.top_failed)
    }

    pub(super) fn theme_installing(&self, id: &str) -> bool {
        self.themes.installing.contains(id)
    }

    /// Recheck the file against the id in the phone's confirmation before writing it.
    pub(super) fn import_theme(&mut self, id: String, json: String) {
        if self.themes.installing.insert(id.clone()) {
            let choice = self.themes.next_choice();
            self.write_theme(id, json, choice);
        }
    }

    /// The most downloaded themes as last heard, without asking.
    pub(super) fn top_themes_known(&self) -> Vec<Card> {
        self.themes.top.clone()
    }

    /// The address of an installed theme's picture, if one was noted for it.
    pub(super) fn theme_image(&mut self, id: &str) -> Option<String> {
        if !self.themes.images.contains_key(id) {
            let image = if super::mobile::on() {
                self.theme_files(Files::Image { id: id.into(), update: None });
                None
            } else {
                noted_image(&self.themes_dir(), id)
            };
            self.themes.images.insert(id.to_owned(), image);
        }
        self.themes.images[id].as_deref().and_then(themes_site::image_url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_has_its_own_message() {
        let all = [Failure::Unreachable, Failure::NotFound, Failure::Newer, Failure::Invalid, Failure::Save, Failure::NoSite];
        let said: HashSet<&str> = all.iter().map(|f| f.say()).collect();
        assert_eq!(said.len(), all.len());
        assert!(said.iter().all(|s| !s.is_empty()));
    }

    #[test]
    fn a_theme_link_says_what_it_will_do() {
        let (title, body, button) = link_question("midnight-drive", None, None);
        assert!(body.contains("midnight-drive"), "{body}");
        assert!(!title.is_empty() && !button.is_empty());
        // One installed by that id: said that it goes, and which one.
        let (_, replacing, _) = link_question("midnight-drive", None, Some("Midnight Drive"));
        assert!(replacing.starts_with(&body) && replacing.contains("Midnight Drive"), "{replacing}");
        assert!(!body.contains("Midnight Drive"));
        // The app's own: only picked, nothing downloaded.
        let (switch_title, switch, switch_button) = link_question("classic", Some("Classic"), None);
        assert!(switch.contains("Classic"), "{switch}");
        assert_ne!((switch_title, switch_button), (title, button));
    }

    fn asked_about(dialog: Option<Dialog>) -> Option<String> {
        match dialog? {
            Dialog::ConfirmTheme(slug) => Some(slug),
            _ => None,
        }
    }

    #[test]
    fn a_theme_link_waits_for_what_is_open() {
        let mut themes = Themes::default();
        assert!(!themes.link_waits() && themes.next_question(false).is_none());
        // Nothing open: asked at once, and once.
        themes.ask_link("midnight-drive".into(), None);
        assert_eq!(asked_about(themes.next_question(false)).as_deref(), Some("midnight-drive"));
        assert!(!themes.link_waits() && themes.next_question(false).is_none());
        // Over a dialog: not until it's closed.
        let editing = Dialog::NewPlaylist { title: "Half typed".into(), tracks: Vec::new() };
        themes.ask_link("midnight-drive".into(), Some(&editing));
        assert!(themes.next_question(true).is_none() && themes.link_waits());
        assert_eq!(asked_about(themes.next_question(false)).as_deref(), Some("midnight-drive"));
    }

    #[test]
    fn the_newest_waiting_theme_link_is_asked_about() {
        let mut themes = Themes::default();
        let open = Dialog::Description { title: "t".into(), text: "x".into() };
        themes.ask_link("first".into(), Some(&open));
        themes.ask_link("second".into(), Some(&open));
        assert_eq!(asked_about(themes.next_question(false)).as_deref(), Some("second"));
        assert!(!themes.link_waits());
    }

    #[test]
    fn a_theme_link_waits_for_the_theme_question_showing() {
        let mut themes = Themes::default();
        let showing = Dialog::ConfirmTheme("first".into());
        // The one showing again: nothing more to ask.
        themes.ask_link("first".into(), Some(&showing));
        assert!(!themes.link_waits());
        // Another: after it, and the one showing again doesn't take its place.
        themes.ask_link("second".into(), Some(&showing));
        themes.ask_link("first".into(), Some(&showing));
        assert!(themes.next_question(true).is_none());
        assert_eq!(asked_about(themes.next_question(false)).as_deref(), Some("second"));
    }

    #[test]
    fn failures_by_what_went_wrong() {
        assert_eq!(Failure::from(FetchError::Unreachable), Failure::Unreachable);
        assert_eq!(Failure::from(FetchError::NotFound), Failure::NotFound);
        assert_eq!(Failure::from(FetchError::TooLarge), Failure::Invalid);
        assert_eq!(Failure::from(FetchError::NoSite), Failure::NoSite);
        assert_eq!(Failure::of(&InstallError::NewerFormat), Some(Failure::Newer));
        assert_eq!(Failure::of(&InstallError::TooLarge), Some(Failure::Invalid));
        assert_eq!(Failure::of(&InstallError::Invalid("id".into())), Some(Failure::Invalid));
        assert_eq!(Failure::of(&InstallError::Io("denied".into())), Some(Failure::Save));
        // Not a failure: the built-in theme of that id is picked.
        assert_eq!(Failure::of(&InstallError::BuiltIn), None);
    }

    #[test]
    fn the_list_is_asked_for_again_sooner_after_no_answer() {
        let secs = Duration::from_secs;
        // Never asked: now.
        assert_eq!(top_due_in(None, false), Duration::ZERO);
        assert_eq!(top_due_in(None, true), Duration::ZERO);
        // Answered: ten minutes on.
        assert_eq!(top_due_in(Some(secs(0)), false), TOP_FOR);
        assert_eq!(top_due_in(Some(secs(90)), false), secs(510));
        assert_eq!(top_due_in(Some(secs(600)), false), Duration::ZERO);
        // No answer: a minute on, not ten, and not at once.
        assert_eq!(top_due_in(Some(secs(0)), true), TOP_RETRY);
        assert_eq!(top_due_in(Some(secs(20)), true), secs(40));
        assert_eq!(top_due_in(Some(secs(90)), true), Duration::ZERO);
    }

    #[test]
    fn a_files_own_id() {
        assert_eq!(id_in(r##"{ "id": "midnight-drive", "name": "Midnight Drive", "accent": "#00aaff" }"##).as_deref(), Some("midnight-drive"));
        for bad in ["", "[]", "{}", r#"{ "id": 7 }"#, r#"{ "name": "x" }"#] {
            assert_eq!(id_in(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_pictures_note_is_kept_beside_the_theme_and_checked() {
        let dir = std::env::temp_dir().join(format!("umbra-music-theme-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(noted_image(&dir, "midnight-drive"), None);
        note_image(&dir, "midnight-drive", "/media/0123456789abcdef0123456789abcdef.webp");
        assert_eq!(noted_image(&dir, "midnight-drive").as_deref(), Some("/media/0123456789abcdef0123456789abcdef.webp"));
        // Not a file the installed themes are read from.
        assert!(image_note(&dir, "midnight-drive").extension().is_some_and(|x| x != "json"));
        // One written by something else is no address to ask.
        for bad in [r#"{ "image": "https://evil.example/x.png" }"#, r#"{ "image": "/media/../x.png" }"#, "{}", "not json"] {
            std::fs::write(image_note(&dir, "midnight-drive"), bad).unwrap();
            assert_eq!(noted_image(&dir, "midnight-drive"), None, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_theme_file_too_large_is_not_read() {
        let dir = std::env::temp_dir().join(format!("umbra-music-theme-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (fine, large) = (dir.join("fine.json"), dir.join("large.json"));
        std::fs::write(&fine, "\u{feff}{ \"id\": \"abc\" }").unwrap();
        std::fs::write(&large, " ".repeat(preset::MAX_THEME_BYTES + 1)).unwrap();
        assert_eq!(read_theme_file(&fine).as_deref(), Ok("{ \"id\": \"abc\" }"));
        assert_eq!(read_theme_file(&large), Err(Failure::Invalid));
        assert_eq!(read_theme_file(&dir.join("none.json")), Err(Failure::Invalid));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
