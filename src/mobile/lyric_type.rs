//! A small window onto the same karaoke as the player, with its own layout
//! so leaving these settings doesn't move the reader's place in the song.

use std::hash::{Hash, Hasher};

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, karaoke, lyric_prefs, nowplaying, widgets};
use super::listening;
use super::look::Role;
use super::pace::{self, Need};
use super::parts::{Icon, M, Pen};
use super::settings::toggle;
use crate::lyrics::{Lyrics, Sync};
use crate::platform::Haptic;
use crate::preset::{self, Weight};
use crate::theme::{self, icon};

pub(super) fn current(app: &App) -> Option<(&str, &Lyrics)> {
    let (song, _) = app.lyrics.as_ref()?;
    let l = app.lyric_choice()?;
    (app.playing_id() == Some(song.as_str()) && l.sync != Sync::None && crate::lyrics::usable(l)).then_some((song, l))
}

pub(super) fn ask(app: &mut App) {
    if app.lyrics_ask.waiting() && let Some(track) = app.playing_track().filter(|t| app.lyrics.as_ref().is_none_or(|(id, _)| *id != t.id)).cloned() {
        app.ask_lyrics_now(track);
    }
}

pub(super) fn preview(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let h = (pen.screen.height() * 0.21).clamp(128.0, 204.0);
    let card = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, h));
    let id = Id::unique("m-lyric-preview");
    let view = &mut app.mobile.listening.lyric_preview;
    view.release_hidden(pen.ui.ctx().cumulative_pass_nr());
    if !card.intersects(pen.ui.clip_rect()) {
        return card.bottom();
    }
    pen.raised(card, 26.0, 0.0);
    let rect = card.shrink2(vec2(8.0, 6.0));
    let mut view = std::mem::take(view);
    if let Some((song, lyrics)) = current(app) {
        let prefs = &app.lyric_prefs;
        let audio = &app.audio.status;
        let t = audio.position_smooth().as_secs_f64() - audio.lyric_latency().as_secs_f64() - prefs.offset(song, lyrics.provider, lyrics.sync == Sync::Word);
        let translate = app.show_trans && !prefs.skips_translation(lyrics.language.as_deref());
        let (roman, trans) = nowplaying::decorations(app.show_roman, translate, &prefs.target, app.lyrics_extras.as_ref(), song, lyrics);
        let mut key = std::collections::hash_map::DefaultHasher::new();
        (song, lyrics.provider.key(), lyrics.lines.len(), app.lyrics_custom, app.roman_only).hash(&mut key);
        nowplaying::hash_roman(&roman, &mut key);
        trans.hash(&mut key);
        let own = karaoke::Own {
            scale: prefs.text_scale, weight: prefs.weight, deco_scale: prefs.deco_scale,
            anchor: Some(0.5), padding: Some(6.0), follow: true, ..Default::default()
        };
        let frame = karaoke::Frame {
            lyrics, key: key.finish(), roman, trans, roman_only: app.roman_only,
            t, playing: app.playing(), now: pen.now, rect, style: prefs.style(app.look()), accent: app.accent_color(),
            centered: false, own, fullscreen: false, glass_chip: None, quick_scroll: app.quick_lyric_scroll,
            soft: false, copy_menu: false,
        };
        let mut ui = pen.ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
        ui.shrink_clip_rect(rect);
        // All drags here scroll the settings, even ones that start on a line.
        ui.disable();
        ui.set_opacity(pen.ui.opacity());
        view.resume();
        let out = view.show(&mut ui, frame);
        if out.animating && !app.window_hidden {
            if out.gliding || app.lyrics_full_rate {
                pace::need(ui.ctx(), Need::Next, "lyric preview");
            } else {
                pace::flow(ui.ctx(), "lyric preview");
            }
        }
    } else {
        specimen(app, pen, rect);
    }
    app.mobile.listening.lyric_preview = view;
    card.bottom()
}

/// When no timed song is loaded, show both type sizes using their labels.
fn specimen(app: &App, pen: &Pen, rect: Rect) {
    let prefs = &app.lyric_prefs;
    let style = prefs.style(app.look());
    let size = (style.plain_size().clamp(18.0, 26.0) * prefs.text_scale).round();
    let text = tr!("settings-lyrics");
    let font = theme::lyric_line_font_for(&style.font, prefs.weight.unwrap_or(style.weight), size, text);
    let main = widgets::galley(pen.ui, text, font, pen.look.ink, rect.width() - 20.0);
    let sub = widgets::galley(pen.ui, tr!("settings-translation"), theme::regular((size * 0.55 * prefs.deco_scale).round()), pen.look.ink3, rect.width() - 20.0);
    let y = rect.center().y - (main.size().y + sub.size().y + 6.0) / 2.0;
    let p = pen.ui.painter_at(rect);
    let at = pos2(rect.center().x, y);
    let below = at + vec2(0.0, main.size().y + 6.0);
    p.galley(at - vec2(main.size().x * 0.5, 0.0), main, pen.look.ink);
    p.galley(below - vec2(sub.size().x * 0.5, 0.0), sub, pen.look.ink3);
}

fn weight(w: Option<Weight>) -> &'static str {
    match w {
        None => tr!("settings-theme-default"),
        Some(Weight::Light) => tr!("settings-weight-light"),
        Some(Weight::Regular) => tr!("settings-weight-regular"),
        Some(Weight::Medium) => tr!("settings-weight-medium"),
        Some(Weight::Semibold) => tr!("settings-weight-semibold"),
        Some(Weight::Bold) => tr!("settings-weight-bold"),
        Some(Weight::ExtraBold) => tr!("settings-weight-extra-bold"),
    }
}

/// Keep both arrows in the thumb column. The preview stays above them.
fn choose(pen: &mut Pen, y: f32, id: Id, title: &str, value: &str, index: usize, n: usize) -> Option<usize> {
    let w = pen.wide() - M * 2.0 - 106.0;
    let x = pen.left + M;
    pen.write(pos2(x, y + 20.0), Align::Min, Role::Row, title, pen.look.ink, w);
    pen.write(pos2(x, y + 42.0), Align::Min, Role::Body, value, pen.look.ink2, w);
    for (forward, mark, inset) in [(false, icon::CHEVRON_LEFT, 72.0), (true, icon::CHEVRON_RIGHT, 24.0)] {
        let at = pos2(pen.right - M - inset, y + 31.0);
        if pen.icon(id.with(forward), at, Icon::Glyph(mark), 22.0, pen.look.ink) {
            super::haptic::play(Haptic::Step);
            return Some((index + if forward { 1 } else { n - 1 }) % n);
        }
    }
    None
}

fn stepped(value: f32, (min, max, step): (f32, f32, f32), delta: i32) -> f32 {
    (((value + step * delta as f32) * 100.0).round() / 100.0).clamp(min, max)
}

fn scale(pen: &mut Pen, y: f32, id: Id, title: &str, value: &mut f32, range: (f32, f32, f32)) -> f32 {
    let label = format!("{:.0}%", *value * 100.0);
    let (end, delta) = listening::adjust(pen, y, id, title, &label, *value > range.0 + 0.001, *value < range.1 - 0.001);
    if delta != 0 {
        *value = stepped(*value, range, delta);
    }
    end
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    ask(app);
    let y = preview(app, pen, y) + 10.0;
    let id = Id::unique("m-lyric-type");
    let p = &mut app.lyric_prefs;
    let looks = preset::all();
    let i = looks.iter().position(|v| Some(&v.id) == p.look.as_ref()).map_or(0, |i| i + 1);
    let value = p.look.as_deref().map_or(tr!("settings-theme-default"), |name| preset::get(name).name.as_str());
    if let Some(i) = choose(pen, y, id.with("style"), tr!("settings-lyrics-look"), value, i, looks.len() + 1) {
        p.look = (i > 0).then(|| looks[i - 1].id.clone());
    }
    let font = theme::lyric_font_choice();
    let faces = theme::BUNDLED_FONTS;
    let i = faces.iter().position(|v| v.eq_ignore_ascii_case(&font)).map_or(0, |i| i + 1);
    let label = if font.is_empty() { tr!("settings-lyrics-font-app") } else { &font };
    if let Some(i) = choose(pen, y + 62.0, id.with("face"), tr!("settings-lyrics-font"), label, i, faces.len() + 1) {
        theme::set_lyric_font_choice(if i == 0 { "" } else { faces[i - 1] });
        app.chrome_applied = Some(String::new());
    }
    let weights = Weight::ALL;
    let i = weights.iter().position(|&w| Some(w) == p.weight).map_or(0, |i| i + 1);
    if let Some(i) = choose(pen, y + 124.0, id.with("weight"), tr!("settings-line-weight"), weight(p.weight), i, weights.len() + 1) {
        p.weight = (i > 0).then(|| weights[i - 1]);
    }
    let y = scale(pen, y + 186.0, id.with("text"), tr!("settings-text-size"), &mut p.text_scale, lyric_prefs::TEXT_SCALE);
    let y = scale(pen, y, id.with("translation"), tr!("settings-translation-size"), &mut p.deco_scale, lyric_prefs::DECO_SCALE);
    let (y, quick) = toggle(pen, y + 6.0, id.with("quick"), tr!("settings-quick-line-changes"), tr!("phone-play-type-quick-why"), app.quick_lyric_scroll);
    if quick {
        app.quick_lyric_scroll = !app.quick_lyric_scroll;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::testing::Memory;

    #[test]
    fn both_scales_snap_and_stop_at_the_desktop_limits() {
        for range in [lyric_prefs::TEXT_SCALE, lyric_prefs::DECO_SCALE] {
            assert_eq!(stepped(1.0, range, 1), 1.1);
            assert_eq!(stepped(1.1, range, -1), 1.0);
            assert_eq!(stepped(range.0, range, -1), range.0);
            assert_eq!(stepped(range.1, range, 1), range.1);
        }
    }

    #[test]
    fn appearance_uses_the_players_settings_without_changing_the_app_theme() {
        let mut app = App::for_tests();
        let theme = app.theme_id.clone();
        app.lyric_prefs.look = Some(preset::all()[1].id.clone());
        app.lyric_prefs.weight = Some(Weight::Medium);
        app.lyric_prefs.text_scale = 1.3;
        app.lyric_prefs.deco_scale = 1.2;
        app.quick_lyric_scroll = true;
        app.lyrics_full_rate = true;
        let mut settings = Memory::default();
        app.save_to(&mut settings);
        let loaded = App::for_tests_with(&settings);
        assert_eq!(loaded.theme_id, theme);
        assert!(loaded.quick_lyric_scroll && loaded.lyrics_full_rate);
        assert_eq!(loaded.lyric_prefs.look, app.lyric_prefs.look);
        assert!(loaded.lyric_prefs.weight == Some(Weight::Medium));
        assert_eq!((loaded.lyric_prefs.text_scale, loaded.lyric_prefs.deco_scale), (1.3, 1.2));
    }
}
