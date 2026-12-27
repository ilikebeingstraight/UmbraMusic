//! The audio engine's measured bands follow the same arc as the song's position.
//! While seeking, the recording's replay graph takes their place.

use std::time::Duration;

use egui::{Rect, pos2};

use super::super::App;
use super::backgrounds;
use super::draw::Horizon;
use super::pace::{Need, need};
use super::parts::Pen;
use crate::theme;

/// Used by App::sync_spectrum too, so no filters run behind a panel.
pub fn visible(app: &App) -> bool {
    app.visualizer && app.seek_drag.is_none() && backgrounds::player_live(app)
}

fn band(line: &Horizon, screen: Rect, x: f32, width: f32, level: f32) -> Rect {
    let bottom = line.at(screen, x) - 8.0;
    let height = 2.0 + 24.0 * level.clamp(0.0, 1.0);
    Rect::from_min_max(pos2(x - width / 2.0, bottom - height), pos2(x + width / 2.0, bottom))
}

pub fn paint(app: &App, pen: &Pen, line: &Horizon, rise: f32, panel: f32, grab: f32) {
    if rise < 0.98 || panel.abs() > 0.02 || grab > 0.0 || !visible(app) {
        return;
    }
    let Some((a, b, _)) = line.track.filter(|(a, b, _)| b > a) else { return };
    let bars = app.audio.status.spectrum();
    let step = (b - a) / bars.len() as f32;
    let width = (step * 0.52).min(7.0);
    let tint = theme::lerp_color(pen.look.ink, app.accent_color(), 0.42);
    for (i, level) in bars.into_iter().enumerate() {
        let x = a + step * (i as f32 + 0.5);
        let rect = band(line, pen.screen, x, width, level);
        let colour = theme::with_alpha(tint, 0.22 + 0.50 * level);
        pen.ui.painter().rect_filled(rect, width / 2.0, colour);
    }
    need(pen.ui.ctx(), Need::In(Duration::from_millis(42)), "spectrum");
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{listening, motion::Level};
    use crate::model::Track;
    use crate::ui::NpTab;

    #[test]
    fn bands_stay_clear_of_both_the_artist_and_the_seek_line() {
        let line = Horizon { y: 380.0, sag: super::super::layout::SAG, track: None, glow: None, lift: 0.0, line: 2.0, sun: 4.0, ground: egui::Color32::BLACK };
        for width in [360.0, 480.0] {
            let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 640.0));
            for x in [22.0, width / 2.0, width - 22.0] {
                let area = band(&line, screen, x, 7.0, 1.0);
                assert!(area.top() > line.y - 40.0 && area.bottom() < line.at(screen, x) - 6.0);
            }
        }
    }

    #[test]
    fn filters_stop_under_panels_and_when_the_screen_goes_off() {
        let mut app = App::for_tests();
        app.play_loose(vec![Track { id: "song1".into(), duration: Some(125), ..Default::default() }], 0);
        app.pass(1.0);
        app.visualizer = true;
        app.set_np_open(true);
        app.np_tab = NpTab::Art;
        app.sync_spectrum();
        assert_eq!(app.spectrum_running, !theme::anim_off());
        app.np_tab = NpTab::Lyrics;
        app.sync_spectrum();
        assert!(!app.spectrum_running);
        app.np_tab = NpTab::Art;
        listening::open(&mut app, listening::Page::Background);
        app.frame([480.0, 1067.0], 0.1);
        assert!(!app.spectrum_running);
        assert!(listening::back(&mut app));
        app.mobile.prefs.motion = Level::Calm;
        app.sync_spectrum();
        assert!(!app.spectrum_running);
        app.mobile.prefs.motion = Level::Normal;
        app.sync_spectrum();
        app.screen_off(1.0, |app| assert!(!app.spectrum_running));
    }
}
