//! Settings' simple pages: what most people want to change, in plain words. A row is either
//! an easy choice (`easy`) or one lent by the page that has everything on it, under Advanced.

use super::super::easy::{self, Between, Movement, Size, Tone};
use super::*;

/// The page's card. Its rows part themselves, so that lent ones and its own go together.
fn card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    settings_section(ui, title, None, None, |ui| {
        let was = FILTER.with_borrow_mut(|f| std::mem::replace(&mut f.parts, true));
        FILTER.with_borrow_mut(|f| f.in_section = 0);
        body(ui);
        FILTER.with_borrow_mut(|f| f.parts = was);
    });
}

/// The rows with these titles from an Advanced page, in the order they have there. A search
/// finds them on that page.
fn lend(app: &mut App, ui: &mut Ui, titles: &[&'static str], page: fn(&mut App, &mut Ui)) {
    if filtering() {
        return;
    }
    FILTER.with_borrow_mut(|f| f.only = titles.to_vec());
    page(app, ui);
    FILTER.with_borrow_mut(|f| f.only.clear());
}

fn choice<T: Copy + PartialEq>(ui: &mut Ui, title: &str, desc: &str, now: T, all: &[T], label: fn(T) -> &'static str) -> Option<T> {
    let mut picked = None;
    setting_row(ui, title, Some(desc), |ui| {
        let btn = dropdown_button(ui, label(now), 200.0, title);
        widgets::menu_popup(&btn).show(|ui| {
            widgets::menu_body(ui, 200.0);
            for &one in all {
                if option_row(ui, label(one), one == now).clicked() {
                    picked = Some(one);
                    ui.close();
                }
            }
        });
    });
    picked.filter(|p| *p != now)
}

/// Where the rest of it is.
fn more(app: &mut App, ui: &mut Ui, tabs: &[SettingsTab]) {
    if filtering() {
        return;
    }
    ui.add_space(22.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        // As tall as the buttons beside it, so that they stand on one line.
        let text = widgets::galley(ui, tr!("simple-more"), theme::semibold(13.0), theme::text_dim(), f32::INFINITY);
        let (rect, _) = ui.allocate_exact_size(vec2(text.size().x + 6.0, 38.0), Sense::hover());
        ui.painter().galley(pos2(rect.left(), rect.center().y - text.size().y / 2.0), text, theme::text_dim());
        for &tab in tabs {
            if pill(ui, tab.label(), None, false).clicked() {
                app.settings_more = true;
                settings_open(app, tab);
            }
        }
    });
}

pub(super) fn sound(app: &mut App, ui: &mut Ui) {
    card(ui, tr!("simple-sound"), |ui| {
        let now = Tone::of(app);
        let own = [&Tone::ALL[..], &[Tone::Own]].concat();
        let all = if now == Tone::Own { &own[..] } else { &Tone::ALL };
        if let Some(tone) = choice(ui, tr!("simple-tone"), tr!("simple-tone-desc"), now, all, Tone::label) {
            tone.pick(app);
        }
        if let Some(b) = choice(ui, tr!("simple-between"), tr!("simple-between-desc"), Between::of(app), &Between::ALL, Between::label) {
            b.pick(app);
        }
        if !filtering() {
            let mut on = easy::same_volume(app);
            setting_row(ui, tr!("settings-volume-normalization"), Some(tr!("simple-level-desc")), |ui| {
                toggle(ui, &mut on, tr!("settings-volume-normalization"));
            });
            easy::set_same_volume(app, on);
        }
        lend(app, ui, &[tr!("settings-high-quality-audio")], settings_sound);
        lend(app, ui, &[tr!("settings-output-device")], settings_sound);
    });
    card(ui, tr!("simple-playing"), |ui| {
        lend(app, ui, &[tr!("settings-autoplay"), tr!("settings-resume-on-open")], settings_playback);
    });
    more(app, ui, &[SettingsTab::Equalizer, SettingsTab::Sound, SettingsTab::Playback]);
}

pub(super) fn lyrics(app: &mut App, ui: &mut Ui) {
    card(ui, tr!("settings-lyrics"), |ui| {
        if !filtering()
            && let Some(size) = choice(ui, tr!("settings-text-size"), tr!("settings-text-size-desc"), Size::of(app), &Size::ALL, Size::label)
        {
            size.pick(app);
        }
        lend(app, ui, &[tr!("settings-translation"), tr!("settings-translate-into")], settings_lyrics);
        lend(app, ui, &[tr!("settings-romanization")], settings_lyrics);
        let shift = easy::timing(app);
        setting_row_wide(ui, tr!("simple-timing"), Some(tr!("simple-timing-desc")), 290.0, |ui| {
            // From the right: the row's controls are laid out that way.
            if pill(ui, tr!("settings-later"), None, false).clicked() {
                easy::move_lyrics(app, 1);
            }
            ui.add_space(8.0);
            ui.label(RichText::new(&shift).font(theme::semibold(13.0)));
            ui.add_space(8.0);
            if pill(ui, tr!("settings-earlier"), None, false).clicked() {
                easy::move_lyrics(app, -1);
            }
        });
    });
    more(app, ui, &[SettingsTab::Lyrics]);
}

pub(super) fn look(app: &mut App, ui: &mut Ui) {
    card(ui, tr!("simple-look"), |ui| {
        lend(app, ui, &[tr!("settings-mode"), tr!("settings-accent-colour")], settings_colours);
        let plain = |plain: bool| if plain { tr!("simple-background-plain") } else { tr!("simple-background-cover") };
        if let Some(flat) = choice(ui, tr!("simple-background"), tr!("simple-background-desc"), app.flat_bg, &[false, true], plain) {
            app.flat_bg = flat;
        }
        if let Some(m) = choice(ui, tr!("simple-movement"), tr!("simple-movement-desc"), Movement::of(app), &Movement::ALL, Movement::label) {
            m.pick(app);
        }
        lend(app, ui, &[tr!("settings-zoom")], settings_appearance);
    });
    if !filtering() {
        settings_app_icon(app, ui);
        theme_gallery(app, ui);
    }
    more(app, ui, &[SettingsTab::Appearance, SettingsTab::Mini]);
}

pub(super) fn home(app: &mut App, ui: &mut Ui) {
    card(ui, tr!("simple-home"), |ui| {
        lend(app, ui, &[tr!("settings-open-on")], settings_window);
        lend(app, ui, &[tr!("settings-hide-explicit-songs"), tr!("settings-show-podcasts"), tr!("settings-show-comments")], settings_content);
        lend(app, ui, &[tr!("settings-home-music-videos")], settings_videos);
    });
    if !filtering() {
        settings_home(app, ui);
    }
    more(app, ui, &[SettingsTab::Content, SettingsTab::Videos]);
}

pub(super) fn downloads(app: &mut App, ui: &mut Ui) {
    if !filtering() {
        ui.add_space(20.0);
        widgets::note(ui, tr!("settings-downloads-note"), theme::regular(13.0), theme::text_dim());
    }
    card(ui, tr!("settings-downloads"), |ui| {
        lend(app, ui, &[tr!("settings-download-liked")], settings_downloads);
        lend(app, ui, &[tr!("settings-file-format")], settings_downloads);
        lend(app, ui, &[tr!("settings-download-folder")], settings_downloads);
        lend(app, ui, &[tr!("settings-cache")], settings_storage);
    });
    more(app, ui, &[SettingsTab::Downloads, SettingsTab::Advanced]);
}

pub(super) fn umbra(app: &mut App, ui: &mut Ui) {
    card(ui, tr!("simple-app"), |ui| {
        lend(app, ui, &[tr!("settings-language")], settings_language);
        lend(app, ui, &[tr!("settings-close-to-tray"), tr!("settings-autostart"), tr!("settings-song-notifications")], settings_window);
        let mut on = app.discord_enabled;
        setting_row(ui, tr!("simple-discord"), Some(tr!("simple-discord-desc")), |ui| {
            toggle(ui, &mut on, tr!("simple-discord"));
        });
        if on != app.discord_enabled {
            app.set_discord_enabled(on);
        }
    });
    more(app, ui, &[SettingsTab::General, SettingsTab::Shortcuts, SettingsTab::Discord]);
}
