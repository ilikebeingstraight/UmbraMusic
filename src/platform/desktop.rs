//! The PC as a phone, for `UMBRA_MOBILE=1` and the tests: harmless answers, and a line in the
//! log for whatever was asked for, so a test or a look at the log can say what a phone would do.
//!
//! What the phone is like comes from the environment: `UMBRA_INSETS=top,bottom[,keyboard]`,
//! `UMBRA_NET=offline|metered|wifi`, `UMBRA_POWER=saver|hot`, `UMBRA_CARD=<folder>`,
//! `UMBRA_PICTURES=<folder>` with a phone's pictures of the widgets, `<sort>_<style>.png`.

use super::*;

pub struct Desktop {
    /// The window, once there is one: closing and copying go through it.
    window: OnceLock<egui::Context>,
}

pub static DESKTOP: Desktop = Desktop { window: OnceLock::new() };

/// The window is up.
pub fn attach(ctx: &egui::Context) {
    let _ = DESKTOP.window.set(ctx.clone());
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// `top,bottom[,keyboard]`, in dp.
fn insets(text: &str) -> Insets {
    let mut sides = text.split(',').map(|n| n.trim().parse().unwrap_or(0.0));
    let mut side = || sides.next().unwrap_or(0.0);
    let (top, bottom, keyboard) = (side(), side(), side());
    Insets { top, bottom, keyboard, ..Default::default() }
}

fn net(text: &str) -> Net {
    Net { online: text != "offline", metered: text == "metered" }
}

impl Platform for Desktop {
    fn insets(&self) -> Insets {
        // Asked for every frame.
        static INSETS: OnceLock<Insets> = OnceLock::new();
        *INSETS.get_or_init(|| insets(&var("UMBRA_INSETS").unwrap_or_default()))
    }

    fn font_scale(&self) -> f32 {
        1.0
    }

    fn dark(&self) -> Option<bool> {
        None
    }

    fn accent(&self) -> Option<u32> {
        None
    }

    fn no_animations(&self) -> bool {
        false
    }

    fn on_screen(&self) -> bool {
        true
    }

    fn bars(&self, dark_icons: bool, hidden: bool) {
        log::info!("platform: bars dark_icons={dark_icons} hidden={hidden}");
    }

    fn take_back(&self, on: bool) {
        log::info!("platform: take_back {on}");
    }

    fn leave(&self) {
        log::info!("platform: leave");
    }

    fn quit(&self) {
        log::info!("platform: quit");
        if let Some(window) = self.window.get() {
            window.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
        }
    }

    fn restart(&self) {
        log::info!("platform: restart");
    }

    fn drawn(&self) {
        log::info!("platform: drawn");
    }

    fn keep_screen_on(&self, on: bool) {
        log::info!("platform: keep_screen_on {on}");
    }

    fn swift(&self, on: bool) {
        log::info!("platform: swift {on}");
    }

    fn pip(&self, wanted: bool, width: u32, height: u32) -> bool {
        log::info!("platform: pip {wanted} {width}x{height}");
        false
    }

    fn net(&self) -> Net {
        static NET: OnceLock<Net> = OnceLock::new();
        *NET.get_or_init(|| net(&var("UMBRA_NET").unwrap_or_default()))
    }

    fn power(&self) -> Power {
        static POWER: OnceLock<Power> = OnceLock::new();
        *POWER.get_or_init(|| {
            let power = var("UMBRA_POWER").unwrap_or_default();
            Power { saver: power == "saver", hot: power == "hot" }
        })
    }

    fn folders(&self) -> Folders {
        let files = crate::data_dir();
        Folders { cache: files.join("cache"), files, music: crate::downloads::folder(), free: 64 << 30, card: var("UMBRA_CARD").map(Into::into) }
    }

    fn memory_mb(&self) -> u32 {
        512
    }

    fn proxy(&self) -> Option<String> {
        None
    }

    fn languages(&self) -> Vec<String> {
        sys_locale::get_locales().collect()
    }

    fn set_language(&self, tag: &str) {
        log::info!("platform: set_language {tag:?}");
    }

    fn haptic(&self, h: Haptic) {
        log::info!("platform: haptic {h:?}");
    }

    // The words typed stay out of the log.
    fn text_begin(&self, id: u64, _: &TextState, kind: TextKind) {
        log::info!("platform: text_begin {id} {kind:?}");
    }

    fn text_set(&self, id: u64, _: &TextState) {
        log::debug!("platform: text_set {id}");
    }

    fn text_end(&self, id: u64) {
        log::info!("platform: text_end {id}");
    }

    fn copy(&self, text: &str) {
        log::info!("platform: copy {} characters", text.chars().count());
        if let Some(window) = self.window.get() {
            window.copy_text(text.to_owned());
        }
    }

    fn paste(&self) -> Option<String> {
        None
    }

    fn share(&self, what: Share) {
        match what {
            Share::Text(text) => {
                log::info!("platform: share text");
                self.copy(&text);
            }
            Share::File { path, mime } => log::info!("platform: share {} {mime}", path.display()),
        }
    }

    fn open_url(&self, url: &str) {
        log::info!("platform: open_url {url}");
        if let Some(window) = self.window.get() {
            window.open_url(egui::OpenUrl::new_tab(url));
        }
    }

    fn open_file(&self, path: &Path) {
        log::info!("platform: open_file {}", path.display());
    }

    fn open_folder(&self, path: &Path) -> bool {
        log::info!("platform: open_folder {}", path.display());
        false
    }

    fn added_file(&self, path: &Path) {
        log::info!("platform: added_file {}", path.display());
    }

    fn save_picture(&self, jpeg: &[u8], name: &str) -> bool {
        log::info!("platform: save_picture {name:?}, {} bytes", jpeg.len());
        false
    }

    fn system_page(&self, page: SystemPage) {
        log::info!("platform: system_page {page:?}");
    }

    fn set_icon(&self, id: &str) {
        log::info!("platform: set_icon {id}");
    }

    fn pin_to_home(&self, label: &str, link: &str, _: Option<&Path>) -> bool {
        log::info!("platform: pin_to_home {label:?} {link}");
        false
    }

    fn output_chooser(&self) -> bool {
        log::info!("platform: output_chooser");
        false
    }

    fn output_name(&self) -> Option<String> {
        None
    }

    fn note(&self, n: Note) {
        log::info!("platform: note {:?} {:?} {:?}", n.id, n.title, n.done);
    }

    fn note_off(&self, id: NoteId) {
        log::info!("platform: note_off {id:?}");
    }

    fn allowed(&self, _: Right) -> Allowed {
        Allowed::Yes
    }

    fn ask(&self, r: Right) {
        log::info!("platform: ask {r:?}");
        tell(Event::Right(r, true));
    }

    fn media(&self, m: Option<&Media>) {
        log::info!("platform: media {:?}", m.map(|m| (&m.title, m.playing)));
    }

    fn awake(&self, playing: bool, fetching: bool) {
        log::info!("platform: awake playing={playing} fetching={fetching}");
    }

    fn work(&self, on: bool) {
        log::info!("platform: work {on}");
    }

    fn looks(&self, all: &str) {
        log::info!("platform: looks {all}");
    }

    fn widget_rights(&self) -> WidgetRights {
        WidgetRights { pin: true, bar: true, ..Default::default() }
    }

    fn pin_widget(&self, sort: usize) {
        log::info!("platform: pin_widget {sort}");
    }

    fn ask_lock_screen(&self, makers: bool) {
        log::info!("platform: ask_lock_screen makers={makers}");
    }

    fn widget_picture(&self, ask: &str) -> Option<(usize, usize, Vec<u8>)> {
        let mut of = ask.split('|');
        let file = Path::new(&var("UMBRA_PICTURES")?).join(format!("{}_{}.png", of.next()?, of.next()?));
        let picture = image::open(file).ok()?.to_rgba8();
        Some((picture.width() as usize, picture.height() as usize, picture.into_raw()))
    }

    fn multicast(&self, on: bool) {
        log::info!("platform: multicast {on}");
    }

    fn seal(&self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn unseal(&self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn sign_in(&self, site: SignIn) -> SignedIn {
        log::info!("platform: sign_in {}", site.title);
        SignedIn::Closed
    }

    fn sign_out(&self) {
        log::info!("platform: sign_out");
    }

    fn pick(&self, what: Pick, many: bool) -> Vec<PathBuf> {
        log::info!("platform: pick {what:?} many={many}");
        let dialog = rfd::FileDialog::new();
        let endings: &[&str] = match &what {
            Pick::Save { name } => return dialog.set_file_name(name).save_file().into_iter().collect(),
            Pick::Audio => &["mp3", "m4a", "ogg", "opus", "flac", "wav", "wma"],
            Pick::Picture => &["jpg", "jpeg", "png", "webp"],
            Pick::Lyrics => &["lrc", "ttml", "txt"],
            Pick::Json => &["json"],
            Pick::Font => &["ttf", "otf"],
        };
        let dialog = dialog.add_filter("", endings);
        if many { dialog.pick_files().unwrap_or_default() } else { dialog.pick_file().into_iter().collect() }
    }

    fn record_output(&self, to: Option<std::sync::mpsc::Sender<Sound>>) -> bool {
        log::info!("platform: record_output {}", to.is_some());
        false
    }

    fn reader_on(&self) -> bool {
        false
    }

    fn nodes(&self, _: Arc<Vec<Node>>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phones_edges_and_network_come_from_the_environment() {
        assert_eq!(insets("40,24"), Insets { top: 40.0, bottom: 24.0, ..Default::default() });
        assert_eq!(insets("40, 24, 300").keyboard, 300.0);
        assert_eq!(insets(""), Insets::default());
        assert_eq!(net("offline"), Net { online: false, metered: false });
        assert_eq!(net("metered"), Net { online: true, metered: true });
        assert_eq!(net(""), Net { online: true, metered: false });
    }
}
