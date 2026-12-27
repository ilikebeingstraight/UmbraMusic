//! A short index of the settings available on this phone: the simple pages, and under Advanced
//! those with everything on them. Search looks through both, and keeps the query while the
//! listener looks inside.

use egui::{Align, Context, Id, Rect, pos2, vec2};

use super::super::{App, pages};
use super::look::Role;
use super::parts::{Icon, M, Pen};
use super::settings::{self, Sub};
use crate::theme::icon;

pub fn parent(sub: Sub) -> Sub {
    match sub {
        Sub::Shadow | Sub::Song => Sub::Widgets,
        Sub::Interface | Sub::MusicLanguage | Sub::Country => Sub::Language,
        Sub::Equalizer => Sub::Playback,
        Sub::Notice(_) => Sub::Licences,
        Sub::Licences => Sub::About,
        Sub::Launcher | Sub::Themes => Sub::Appearance,
        Sub::HiddenHome => Sub::HomeOptions,
        Sub::Channels => Sub::Accounts,
        Sub::ClearCache => Sub::Storage,
        Sub::ClearHistory | Sub::MostPlayed | Sub::ExportHistory => Sub::Privacy,
        Sub::ConfirmCleanup | Sub::DownloadOptions | Sub::DownloadFolder => Sub::Downloads,
        Sub::MoveFiles => Sub::DownloadFolder,
        Sub::SyncConfirm => Sub::SyncPlaylist,
        Sub::SyncPlaylist => Sub::Synced,
        Sub::ConfirmSource => Sub::Sources,
        Sub::BackupImport | Sub::BackupExport => Sub::Backup,
        Sub::Playback | Sub::Appearance | Sub::HomeOptions | Sub::Content | Sub::Downloads | Sub::Storage | Sub::Privacy
        | Sub::Connections | Sub::Synced | Sub::Sources | Sub::Network | Sub::Backup => Sub::Advanced,
        _ => Sub::None,
    }
}

fn field() -> Id {
    Id::unique("m-settings-search")
}

pub fn back(app: &mut App, ctx: &Context) -> bool {
    if app.mobile.sub == Sub::Output {
        if app.mobile.cast.pending() {
            super::cast::cancel(app);
            return true;
        }
        if let Some((settings, sub, player)) = app.mobile.output_from_player.take() {
            app.settings_open = settings;
            app.mobile.sub = sub;
            app.set_np_open(player);
            return true;
        }
    }
    super::backup::back(app);
    if super::sync_lists::back(app) {
        return true;
    }
    if app.mobile.sub != Sub::None {
        let from = app.mobile.sub_from.take_if(|(to, _)| *to == app.mobile.sub);
        // Found by a search, it leads back to what was found.
        let up = match parent(app.mobile.sub) {
            Sub::Advanced if !app.settings_query.is_empty() => Sub::None,
            up => up,
        };
        app.mobile.sub = from.map_or(up, |(_, from)| from);
        return true;
    }
    ctx.memory_mut(|m| m.surrender_focus(field()));
    if app.settings_query.is_empty() {
        return false;
    }
    app.settings_query.clear();
    true
}

pub fn title(sub: Sub) -> &'static str {
    match sub {
        Sub::EasySound => tr!("simple-sound"),
        Sub::EasyLyrics => tr!("settings-lyrics"),
        Sub::EasyLook => tr!("simple-look"),
        Sub::EasyHome => tr!("simple-home"),
        Sub::EasyDownloads => tr!("settings-downloads"),
        Sub::Advanced => tr!("settings-advanced"),
        Sub::Accounts => tr!("settings-account"),
        Sub::Content => tr!("settings-content"),
        Sub::HomeOptions => tr!("phone-lib-home-options"),
        Sub::Appearance => tr!("settings-appearance"),
        Sub::Connections => tr!("settings-connections"),
        Sub::Language => tr!("settings-language"),
        Sub::Playback => tr!("settings-playback"),
        Sub::Widgets => tr!("phone-widgets"),
        Sub::Storage => tr!("settings-storage"),
        Sub::Downloads => tr!("settings-downloads"),
        Sub::Synced => tr!("sync-title"),
        Sub::Sources => tr!("settings-sources"),
        Sub::Network => tr!("settings-network"),
        Sub::Privacy => tr!("phone-set-privacy-title"),
        Sub::Output => tr!("settings-output-device"),
        Sub::Backup => tr!("phone-set-backup-title"),
        Sub::About => tr!("settings-about"),
        _ => tr!("settings-title"),
    }
}

struct Section {
    sub: Sub,
    icon: Icon,
    detail: String,
    terms: Vec<&'static str>,
}

impl Section {
    fn new(sub: Sub, icon: Icon, detail: impl Into<String>, terms: &[&'static str]) -> Self {
        Self { sub, icon, detail: detail.into(), terms: terms.to_vec() }
    }

    fn detail(&self, words: &[String]) -> Option<&str> {
        let label = title(self.sub);
        if words.is_empty() || pages::words_match(words, label, &self.detail) {
            Some(&self.detail)
        } else {
            self.terms.iter().copied().find(|t| pages::words_match(words, label, t))
        }
    }
}

const PALETTE: &str = "M12 3a9 9 0 1 0 0 18c1.7 0 2-1.2 1.4-2.3-.9-1.6.2-3.2 2-3.2H18a3 3 0 0 0 3-3C21 7 17 3 12 3ZM7.5 11.5h.01M10.5 7.5h.01M15 7.8h.01";

/// The simple pages, and the one the others are behind.
fn simple() -> Vec<Section> {
    use Icon::{Glyph, Path};
    vec![
        Section::new(Sub::Accounts, Glyph(icon::CIRCLE_USER), "YouTube Music · Spotify", &[
            tr!("settings-sign-in"), tr!("settings-sign-out"), tr!("settings-channel"),
        ]),
        Section::new(Sub::EasySound, Glyph(icon::HEADPHONES), tr!("phone-simple-sound"), &[
            tr!("simple-tone"), tr!("simple-between"), tr!("settings-volume-normalization"),
        ]),
        Section::new(Sub::EasyLyrics, Glyph(icon::MIC_VOCAL), tr!("phone-simple-lyrics"), &[
            tr!("settings-text-size"), tr!("simple-timing"), tr!("settings-translation"), tr!("settings-romanization"),
        ]),
        Section::new(Sub::EasyLook, Path(PALETTE), tr!("phone-simple-look"), &[
            tr!("settings-mode"), tr!("simple-movement"), tr!("phone-simple-colors"),
        ]),
        Section::new(Sub::Widgets, Path("M3 3H10V10H3ZM14 3H21V10H14ZM3 14H10V21H3ZM14 14H21V21H14Z"), tr!("phone-set-surfaces"), &[
            tr!("phone-home-screen"), tr!("phone-lock-screen"), tr!("phone-shadow"), tr!("phone-camera-bar"), tr!("phone-song"),
        ]),
        Section::new(Sub::EasyHome, Glyph(icon::HOUSE), tr!("phone-simple-home"), &[tr!("settings-open-on")]),
        Section::new(Sub::EasyDownloads, Glyph(icon::DOWNLOAD), tr!("phone-simple-downloads"), &[tr!("settings-download-liked")]),
        Section::new(Sub::Language, Path("M3 5H15M9 3V5M12 5C11 11 8 15 3 17M6 9C7 12 9 14 12 15M12 21L17 9L22 21M14 17H20"), tr!("phone-set-region"), &[
            tr!("settings-language-desc"), tr!("settings-song-info-language"), tr!("settings-song-info-country"),
        ]),
        Section::new(Sub::Output, Glyph(icon::AIRPLAY), tr!("phone-set-output-find"), &[
            tr!("settings-local-network"), "Bluetooth", "AirPlay", "Chromecast",
        ]),
        Section::new(Sub::About, Glyph(icon::DISC_3), tr!("settings-version", version = crate::update::build_version()), &[
            tr!("phone-licenses"), tr!("phone-source-code"), tr!("settings-fonts-and-icons"),
            "GPL-3.0", "Aeri", "Enormeer", "Feather", "Braccato", "QuickJS", "OpenH264", "Kawarp", tr!("settings-about-lyrics-sources"),
            tr!("settings-about-background-credit"), tr!("phone-set-about-fonts"),
            tr!("phone-set-about-copy"), tr!("settings-updates"), tr!("settings-whats-new"), tr!("settings-check-now"),
        ]),
        Section::new(Sub::Advanced, Glyph(icon::SETTINGS), tr!("phone-simple-advanced"), &[]),
    ]
}

/// Those with everything on them.
fn advanced() -> Vec<Section> {
    use Icon::{Glyph, Path};
    vec![
        Section::new(Sub::Playback, Glyph(icon::HEADPHONES), tr!("phone-set-audio"), &[
            tr!("settings-high-quality-audio"), tr!("settings-autoplay"), tr!("phone-play-type-rate"),
            tr!("settings-equalizer"), tr!("phone-rate-held-why"), tr!("phone-play-queue-options"), tr!("phone-play-fx-title"),
            tr!("settings-song-ratings"), tr!("phone-play-flow-title"), tr!("settings-lyrics"), tr!("phone-play-art-title"),
            tr!("phone-play-motion-title"), tr!("phone-play-motion-text"), tr!("phone-play-bg-title"), tr!("settings-music-videos"),
        ]),
        Section::new(Sub::Appearance, Path(PALETTE), tr!("phone-set-look"), &[
            tr!("settings-themes"),
            tr!("settings-accent-colour"), tr!("settings-accent-coloured-controls"), tr!("phone-lib-themes"), tr!("settings-app-icon"),
        ]),
        Section::new(Sub::HomeOptions, Glyph(icon::HOUSE), tr!("phone-set-home"), &[
            tr!("settings-open-on"), tr!("nav-feed-switch"), tr!("settings-hidden-home"),
        ]),
        Section::new(Sub::Content, Glyph(icon::LIST_CHECKS), tr!("phone-set-filters"), &[
            tr!("settings-hide-explicit-songs"), tr!("settings-use-youtubes-restricted-mode"),
            tr!("settings-hide-videos-in-search"), tr!("settings-home-music-videos"), tr!("settings-widescreen-home-videos"),
            tr!("phone-set-content-wide"), tr!("phone-set-content-home"), tr!("phone-set-content-restricted"),
            tr!("settings-show-podcasts"), tr!("ui-suggested-songs"), tr!("settings-show-comments"), tr!("settings-youtube-links"),
        ]),
        Section::new(Sub::Downloads, Glyph(icon::DOWNLOAD), tr!("phone-set-offline-summary"), &[
            tr!("settings-download-liked"), tr!("settings-keep-downloaded-playlists"), tr!("settings-kept-cleanup"),
            tr!("phone-set-files"), tr!("phone-set-file-list"), tr!("phone-set-file-artist"), tr!("phone-set-offline-clean"), tr!("phone-set-offline-sync"),
            tr!("settings-folder-per-list"), tr!("settings-folder-per-artist"), tr!("settings-file-format"),
            tr!("settings-file-lyrics"), tr!("settings-file-format-aac"), tr!("settings-file-format-opus"), tr!("settings-file-format-mp3"),
            tr!("settings-download-folder"), tr!("phone-set-folder-card"), tr!("phone-set-folder-move"),
        ]),
        Section::new(Sub::Storage, Glyph(icon::FOLDER_OPEN), tr!("settings-audio-cache-limit"), &[
            tr!("settings-cache"), tr!("phone-set-keep-audio"), tr!("settings-audio-cache"), tr!("settings-clear-cache"),
        ]),
        Section::new(Sub::Privacy, Glyph(icon::HISTORY), tr!("settings-history-data"), &[
            tr!("settings-history"), tr!("settings-clear-history"), tr!("phone-set-privacy-most"), tr!("settings-export-history"),
        ]),
        Section::new(Sub::Connections, Glyph(icon::USERS), tr!("phone-lib-connections"), &["Last.fm", "ListenBrainz"]),
        Section::new(Sub::Synced, Glyph(icon::LINK), tr!("sync-auto"), &[
            tr!("sync-keep"), tr!("sync-check-now"), tr!("sync-stop"),
        ]),
        Section::new(Sub::Sources, Glyph(icon::MUSIC), tr!("settings-source-address"), &[
            tr!("settings-sources-downloads"), tr!("phone-set-src-check"),
        ]),
        Section::new(Sub::Network, Glyph(icon::RADIO), tr!("phone-set-connect"), &[
            tr!("settings-proxy-address"), tr!("settings-test-connection"), tr!("settings-backup-stream"),
        ]),
        Section::new(Sub::Backup, Glyph(icon::UPLOAD), tr!("phone-set-backup-summary"), &[
            tr!("settings-import-settings-title"), tr!("settings-export-settings-title"),
        ]),
    ]
}

/// The pages the settings open on, for the search over all of Umbra.
pub(super) fn pages() -> impl Iterator<Item = (Sub, &'static str)> {
    // A name that's in both lists is the simple page's.
    let easy: Vec<_> = simple().into_iter().map(|s| (s.sub, title(s.sub))).collect();
    let more = advanced().into_iter().map(|s| (s.sub, title(s.sub))).filter(|(_, t)| !easy.iter().any(|(_, e)| e == t)).collect::<Vec<_>>();
    easy.into_iter().chain(more)
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-preferences").with(app.mobile.sub);
    if app.mobile.sub == Sub::Advanced {
        let y = settings::head(app, pen, id, at, tr!("settings-advanced"));
        return list(app, pen, id, y, advanced(), &[]).0;
    }
    let y = settings::head(app, pen, id, at, tr!("settings-title"));
    let mut y = super::language::filter(pen, y, field(), &mut app.settings_query, tr!("settings-search-box")) + 12.0;
    let words = pages::settings_words(&app.settings_query);
    let mut sections = simple();
    if !words.is_empty() {
        sections.extend(advanced());
        sections.sort_by_key(|s| !pages::words_match(&words, title(s.sub), ""));
    }
    let hits;
    (y, hits) = list(app, pen, id, y, sections, &words);
    if hits == 0 {
        let text = tr!("settings-no-match", query = app.settings_query.trim());
        y += 24.0 + pen.lines(pos2(pen.left + M, y + 20.0), Align::Min, Role::Row, &text, pen.look.ink2, pen.wide() - 2.0 * M, 3);
    }
    y
}

/// One row for each, where it ends and how many there were.
fn list(app: &mut App, pen: &mut Pen, id: Id, mut y: f32, sections: Vec<Section>, words: &[String]) -> (f32, usize) {
    let mut hits = 0;
    let height = 68.0 * pen.look.text.max(1.0);
    for section in sections {
        let Some(detail) = section.detail(words) else { continue };
        let row = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), height));
        hits += 1;
        y = row.bottom();
        if !pen.sees(row) {
            continue;
        }
        let tap = pen.tap(id.with(section.sub), row);
        pen.lit(row, tap.press);
        let mid = row.center().y;
        let x = pen.left + M + 50.0;
        let w = pen.right - x - 46.0;
        let glyph = pos2(pen.left + M + 17.0, mid);
        pen.ui.painter().circle_filled(glyph, 18.0, pen.look.raised);
        pen.draw_icon(glyph, section.icon, 19.0, pen.look.ink2);
        pen.write(pos2(x, mid - 11.0 * pen.look.text), Align::Min, Role::Row, title(section.sub), pen.look.ink, w);
        pen.write(pos2(x, mid + 11.0 * pen.look.text), Align::Min, Role::Body, detail, pen.look.ink3, w);
        pen.draw_icon(pos2(pen.right - 30.0, mid), Icon::Glyph(icon::CHEVRON_RIGHT), 18.0, pen.look.ink3);
        if tap.tapped {
            pen.ui.ctx().memory_mut(|m| m.surrender_focus(field()));
            app.mobile.sub_from = None;
            app.mobile.sub = section.sub;
        }
    }
    (y, hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_offers_only_controls_on_the_phone() {
        let sections: Vec<_> = simple().into_iter().chain(advanced()).collect();
        let hits = |q| sections.iter().filter(|s| s.detail(&pages::settings_words(q)).is_some()).map(|s| s.sub).collect::<Vec<_>>();
        assert_eq!(hits("  ViDéOs    sear "), [Sub::EasyHome, Sub::Content]);
        assert_eq!(hits("language country"), [Sub::Language]);
        assert_eq!(hits("spotify"), [Sub::Accounts]);
        assert_eq!(hits("shadow"), [Sub::Widgets]);
        for q in ["GPL", "Aeri", "Lucide", "Kawarp", "Enormeer"] {
            assert_eq!(hits(q), [Sub::About]);
        }
        assert_eq!(hits("folder for each album"), [Sub::Downloads]);
        assert_eq!(hits("wide video pictures"), [Sub::Content]);
        assert!(hits("window tray").is_empty());
    }

    #[test]
    fn back_preserves_a_search_until_the_index_is_closed() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        app.settings_open = true;
        app.settings_query = "song".into();
        app.mobile.sub = Sub::Country;
        for sub in [Sub::Language, Sub::None] {
            assert!(super::super::nav::back(&mut app, &ctx));
            assert_eq!(app.mobile.sub, sub);
            assert_eq!(app.settings_query, "song");
        }
        assert!(super::super::nav::back(&mut app, &ctx));
        assert!(app.settings_query.is_empty() && app.settings_open);
        assert!(super::super::nav::back(&mut app, &ctx) && !app.settings_open);
    }
}
