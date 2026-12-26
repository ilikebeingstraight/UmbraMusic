//! Umbra's artwork: the fabric behind empty pages, and the reveal, a shadow that reaches out
//! and breaks up into the wordmark. The reveal plays on the first launch and from the mark in
//! Settings › About, and gives way at once to a click, a key, the wheel or music.
//!
//! Its frames are JPEGs decoded on a thread a few ahead, into one texture, so it costs little
//! memory and none once it's over.

use crossbeam_channel::{Receiver, bounded};
use egui::{Color32, ColorImage, Rect, TextureHandle, TextureOptions, Vec2, pos2};

use crate::theme;

/// Saved once the app has been open: the reveal greets only the first launch.
pub const SEEN_KEY: &str = "reveal_seen";

const FPS: f64 = 30.0;
const FADE_IN: f64 = 0.18;
const FADE_OUT: f64 = 0.35;
const CANVAS: Color32 = Color32::from_rgb(0x0a, 0x0b, 0x0e);

include!(concat!(env!("OUT_DIR"), "/reveal_frames.rs"));

enum Stage {
    Idle,
    Waiting,
    Playing { from: f64, frames: Receiver<ColorImage>, shown: usize, texture: Option<TextureHandle> },
    Leaving { from: f64, texture: Option<TextureHandle> },
}

pub struct Reveal(Stage);

impl Reveal {
    pub fn new(seen: bool) -> Self {
        // Dev hook: YTM_REVEAL plays it on every launch. Scripted and background runs skip it.
        let forced = std::env::var_os("YTM_REVEAL").is_some();
        let scripted = ["YTM_BACKGROUND", "YTM_SCREENSHOT", "YTM_SCRIPT"].iter().any(|v| std::env::var_os(v).is_some());
        Self(if forced || (!seen && !scripted) { Stage::Waiting } else { Stage::Idle })
    }

    pub fn replay(&mut self) {
        self.0 = Stage::Waiting;
    }

    /// Draw it over the window, if it's on. `playing`: music is, which it makes way for.
    /// Whether it still covers what's under it.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn playing(&self) -> bool {
        matches!(self.0, Stage::Waiting | Stage::Playing { .. })
    }

    pub fn show(&mut self, ctx: &egui::Context, now: f64, playing: bool) {
        if matches!(self.0, Stage::Idle) {
            return;
        }
        // No motion wanted: straight to the app.
        if theme::anim_off() {
            self.0 = Stage::Idle;
            return;
        }
        if matches!(self.0, Stage::Waiting) {
            self.0 = Stage::Playing { from: now, frames: decode(), shown: 0, texture: None };
        }
        let (mut leave, mut over) = (false, false);
        let (alpha, texture) = match &mut self.0 {
            Stage::Playing { from, frames, shown, texture } => {
                let t = now - *from;
                let due = ((t * FPS) as usize + 1).min(FRAMES.len());
                while *shown < due {
                    // Not decoded yet: the frame before stays up a moment longer.
                    let Ok(image) = frames.try_recv() else { break };
                    *shown += 1;
                    if *shown == due || texture.is_none() {
                        match texture {
                            Some(tex) => tex.set(image, TextureOptions::LINEAR),
                            None => *texture = Some(ctx.load_texture("umbra-reveal", image, TextureOptions::LINEAR)),
                        }
                    }
                }
                // Not the click that asked for it.
                let dismissed = t > 0.25 && ctx.input(|i| i.pointer.any_pressed() || i.smooth_scroll_delta != Vec2::ZERO || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
                // A second past its length at most, should decoding fail or fall behind.
                leave = dismissed || playing || *shown >= FRAMES.len() || t > FRAMES.len() as f64 / FPS + 1.0;
                ((t / FADE_IN).min(1.0) as f32, texture.clone())
            }
            Stage::Leaving { from, texture } => {
                let t = (now - *from) / FADE_OUT;
                over = t >= 1.0;
                (1.0 - t.clamp(0.0, 1.0) as f32, texture.clone())
            }
            Stage::Idle | Stage::Waiting => return,
        };
        if over {
            self.0 = Stage::Idle;
            return;
        }
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("umbra-reveal")));
        // The first launch opens straight onto the dark, rather than flashing the page.
        painter.rect_filled(screen, 0.0, CANVAS.gamma_multiply(if leave { 1.0 } else { alpha }));
        if let Some(tex) = &texture {
            cover(&painter, tex, screen, 0.0, Color32::from_white_alpha((alpha * 255.0) as u8));
        }
        if leave {
            self.0 = Stage::Leaving { from: now, texture };
        }
        ctx.request_repaint();
    }
}

fn decode() -> Receiver<ColorImage> {
    let (tx, rx) = bounded(4);
    let spawned = std::thread::Builder::new().name("reveal".into()).spawn(move || {
        for jpeg in FRAMES {
            let Some(image) = picture(jpeg) else { return };
            // Dismissed: nobody is waiting for the rest.
            if tx.send(image).is_err() {
                return;
            }
        }
    });
    if let Err(e) = spawned {
        log::warn!("reveal: {e}");
    }
    rx
}

fn picture(jpeg: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).inspect_err(|e| log::warn!("umbra artwork: {e}")).ok()?.into_rgb8();
    Some(ColorImage::from_rgb([img.width() as usize, img.height() as usize], &img))
}

/// The fabric, filling `area` at `alpha`. `sway` moves it from one pose (0) to the other (1).
pub fn folds(painter: &egui::Painter, area: Rect, radius: f32, alpha: f32, sway: f32) {
    static POSES: [&[u8]; 2] = [include_bytes!("../../assets/umbra/folds-a.jpg"), include_bytes!("../../assets/umbra/folds-b.jpg")];
    let ctx = painter.ctx();
    let pose = |i: usize| {
        let id = egui::Id::unique(("umbra-folds", i));
        ctx.data(|d| d.get_temp::<TextureHandle>(id)).or_else(|| {
            let tex = ctx.load_texture(format!("umbra-folds-{i}"), picture(POSES[i])?, TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
            Some(tex)
        })
    };
    let tint = |a: f32| Color32::from_white_alpha((a.clamp(0.0, 1.0) * 255.0) as u8);
    // The second over the first adds up to `alpha` in all.
    let over = alpha * sway;
    let under = if over < 1.0 { (alpha - over) / (1.0 - over) } else { 0.0 };
    for (i, a) in [(0, under), (1, over)] {
        if a > 0.002 && let Some(tex) = pose(i) {
            cover(painter, &tex, area, radius, tint(a));
        }
    }
}

/// The wordmark, `width` wide around `center`.
pub fn wordmark(painter: &egui::Painter, center: egui::Pos2, width: f32) {
    let id = egui::Id::unique("umbra-wordmark");
    let ctx = painter.ctx();
    let tex = ctx.data(|d| d.get_temp::<TextureHandle>(id)).or_else(|| {
        let img = image::load_from_memory(include_bytes!("../../assets/umbra/wordmark-large.png")).ok()?.into_rgba8();
        let image = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
        let tex = ctx.load_texture("umbra-wordmark", image, TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR });
        ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
        Some(tex)
    });
    if let Some(tex) = tex {
        let size = tex.size_vec2();
        let rect = Rect::from_center_size(center, size * (width / size.x));
        painter.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}

/// Fill `area` with a picture, cropped evenly rather than stretched.
fn cover(painter: &egui::Painter, tex: &TextureHandle, area: Rect, radius: f32, tint: Color32) {
    let size = tex.size_vec2();
    let scale = (area.width() / size.x).max(area.height() / size.y);
    let shown = area.size() / (size * scale);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), shown);
    painter.add(egui::epaint::RectShape::filled(area, radius, tint).with_texture(tex.id(), uv));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_decodes() {
        assert!(FRAMES.len() > 30);
        let first = picture(FRAMES[0]).unwrap().size;
        assert!(FRAMES.iter().all(|f| picture(f).is_some_and(|i| i.size == first)));
        for pose in [&include_bytes!("../../assets/umbra/folds-a.jpg")[..], include_bytes!("../../assets/umbra/folds-b.jpg")] {
            assert!(picture(pose).is_some());
        }
    }
}
