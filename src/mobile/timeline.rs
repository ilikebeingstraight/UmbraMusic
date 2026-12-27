//! The recording's replay graph rises from the expanded player's curved seek line.

use egui::{Mesh, Pos2, Rect, Shape, Stroke, pos2};

use super::super::App;
use super::draw::Horizon;
use super::parts::Pen;
use crate::heatmap::Heatmap;
use crate::theme;

/// Keep the crest under the time bubble, even at the ends of the arc.
fn crest(heat: &Heatmap, line: &Horizon, full: Rect, x: f32, t: f32, k: f32) -> Pos2 {
    pos2(x, line.at(full, x) - 4.0 - (3.0 + 24.0 * heat.at(t)) * k)
}

pub fn paint(app: &App, pen: &Pen, line: &Horizon, total: f32, rise: f32, panel: f32, grab: f32) {
    if grab <= 0.0 || rise < 0.98 || panel.abs() > 0.02 || total <= 0.0 || pen.touch.taken {
        return;
    }
    let Some((a, b, played)) = line.track.filter(|(a, b, _)| b > a) else { return };
    let Some(heat) = app.heatmap(total) else { return };
    let k = grab.min(1.0);
    let p = pen.ui.painter();
    let full = pen.screen;
    let n = ((b - a) * 0.5).ceil() as usize;
    let mut fill = Mesh::default();
    let mut edge = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let x = egui::lerp(a..=b, t);
        let at = crest(heat, line, full, x, t, k);
        edge.push(at);
        let c = pen.look.ink;
        let index = fill.vertices.len() as u32;
        fill.colored_vertex(at, theme::with_alpha(c, k * if t <= played { 0.68 } else { 0.36 }));
        fill.colored_vertex(pos2(x, line.at(full, x) - 3.0), theme::with_alpha(c, 0.04 * k));
        if i > 0 {
            fill.add_triangle(index - 2, index - 1, index);
            fill.add_triangle(index - 1, index + 1, index);
        }
    }
    p.add(fill);
    p.add(Shape::line(edge, Stroke::new(1.3, theme::with_alpha(pen.look.ink, k * 0.85))));
    if let Some(t) = heat.peak {
        let at = crest(heat, line, full, egui::lerp(a..=b, t), t, k);
        p.circle_filled(at, 4.5, theme::with_alpha(pen.look.ground, k));
        p.circle_filled(at, 3.0, theme::with_alpha(pen.look.ink, k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_follow_the_arc_and_leave_room_for_the_time() {
        let heat = Heatmap { points: vec![1.0, 0.0, 1.0], secs: 223.0, peak: Some(0.0) };
        let line = Horizon { y: 380.0, sag: super::super::layout::SAG, track: None, glow: None, lift: 0.0, line: 2.0, sun: 4.0, ground: egui::Color32::BLACK };
        for w in [360.0, 480.0, 760.0] {
            let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(w, 640.0));
            for i in 0..=100 {
                let t = i as f32 / 100.0;
                let at = crest(&heat, &line, full, w * t, t, 1.0);
                let gap = line.at(full, at.x) - at.y;
                assert!((6.9..=31.1).contains(&gap));
            }
        }
    }
}
