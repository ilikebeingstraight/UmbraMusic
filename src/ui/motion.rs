//! Umbra's motion: things come out of the dark and settle, light passes over them once, and
//! then everything is still. Quick and weighty, never bouncing.
//!
//! Every helper here follows Animation speed and is over at once with it Off, asks for
//! frames only while something moves, and keeps what it remembers in place (egui's
//! temporary data), so a still screen costs nothing. Lengths are in seconds as seen at the
//! usual speed, unlike the ones [`theme::anim`] takes.
//!
//! Cards and rows arriving on a page are `arrive`'s, covers dissolving `cover_fade`'s.
#![allow(dead_code)]

use std::fmt::Debug;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use egui::emath::TSTransform;
use egui::epaint::{ClippedShape, RectShape, shape_transform::adjust_colors};
use egui::layers::ShapeIdx;
use egui::{Color32, ColorImage, Context, CornerRadius, Id, LayerId, Mesh, Order, Painter, Pos2, Rect, Shape, TextureHandle, TextureId, TextureOptions, Ui, Vec2, pos2, vec2};

use crate::theme;

/// An answer to the pointer: a hover, a press.
pub const TOUCH: f64 = 0.12;
/// Something finding its new place: the selected pill, a row, the next song's name.
pub const SETTLE: f64 = 0.24;
/// Something passing once: light over a card, a puff of smoke, a dialog's edge.
pub const SWEEP: f64 = 0.34;
/// A dialog or menu unfolding.
pub const UNFOLD: f64 = 0.17;

// ------------------------------------------------------------------ time

/// How long `real` seconds take with the theme's fades and Animation speed. A slow theme
/// slows these up to half as much again.
pub fn span(real: f64) -> f64 {
    let fade = f64::from(theme::motion() / theme::speed()).min(1.5);
    real * fade / f64::from(theme::anim_speed())
}

/// Most of the way there early, then settling: how everything here moves to its place.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

/// Up and back down again: 0 at both ends, 1 halfway.
pub fn bell(t: f32) -> f32 {
    if t <= 0.0 || t >= 1.0 { 0.0 } else { (t * std::f32::consts::PI).sin() }
}

/// How far along something that started at `since` is, 0 to 1. Frames only until it's over.
fn run(ctx: &Context, since: f64, real: f64) -> f32 {
    if theme::anim_off() || since == f64::NEG_INFINITY {
        return 1.0;
    }
    let t = along(ctx.input(|i| i.time) - since, span(real));
    if t < 1.0 {
        ctx.request_repaint();
    }
    t
}

fn along(age: f64, secs: f64) -> f32 {
    (age / secs.max(1e-4)).clamp(0.0, 1.0) as f32
}

fn now(ctx: &Context) -> (f64, u64) {
    (ctx.input(|i| i.time), ctx.cumulative_pass_nr())
}

/// What a one-off is about, since when, and the last pass it was asked about: what wasn't
/// on screen just before has nothing to move from.
#[derive(Clone, Copy)]
struct Mark {
    key: u64,
    at: f64,
    pass: u64,
}

/// 0 to 1 after `key` changes (the song, the page, playing or not), 1 at rest. The first
/// `key` seen, and one that changed out of sight, isn't a change. One caller per `id`; others
/// read it with [`progress`].
pub fn changed(ctx: &Context, id: Id, key: impl Hash + Debug, real: f64) -> f32 {
    let (time, pass) = now(ctx);
    let key = Id::unique(key).value();
    let at = ctx.data_mut(|d| {
        let m = d.get_temp_mut_or_insert_with(id, || Mark { key, at: f64::NEG_INFINITY, pass });
        if m.pass + 1 < pass {
            (m.key, m.at) = (key, f64::NEG_INFINITY);
        } else if m.key != key {
            (m.key, m.at) = (key, time);
        }
        m.pass = pass;
        m.at
    });
    run(ctx, at, real)
}

/// How far the last change [`changed`] saw under `id` is, for what only looks on, or the
/// last [`kick`].
pub fn progress(ctx: &Context, id: Id, real: f64) -> f32 {
    ctx.data(|d| d.get_temp::<Mark>(id)).map_or(1.0, |m| run(ctx, m.at, real))
}

fn song_id() -> Id {
    Id::unique("motion-song")
}

/// The player bar, each frame it shows a song: which one. See [`song_lit`].
pub fn note_song(ctx: &Context, id: &str) {
    changed(ctx, song_id(), id, SWEEP);
}

/// 0 to 1 after another song comes on, 1 at rest, for the playing row wherever it shows.
pub fn song_lit(ctx: &Context) -> f32 {
    progress(ctx, song_id(), SWEEP)
}

/// Starts what [`progress`] tells under `id` over again: a button clicked.
pub fn kick(ctx: &Context, id: Id) {
    let (at, pass) = now(ctx);
    ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || Mark { key: 0, at, pass }) = Mark { key: 0, at, pass });
    ctx.request_repaint();
}

/// 0 to 1 once `on` comes on, 1 at rest and as it goes off: a song liked, a switch thrown.
/// Something already on when first seen doesn't play.
pub fn turned_on(ctx: &Context, id: Id, on: bool, real: f64) -> f32 {
    let t = changed(ctx, id, on, real);
    if on { t } else { 1.0 }
}

/// When what's under `id` came up: it wasn't there the pass before.
fn since_shown(ctx: &Context, id: Id) -> f64 {
    let (time, pass) = now(ctx);
    ctx.data_mut(|d| {
        let m = d.get_temp_mut_or_insert_with(id.with("shown"), || Mark { key: 0, at: time, pass });
        if m.pass + 1 < pass {
            m.at = time;
        }
        m.pass = pass;
        m.at
    })
}

/// 0 to 1 as something comes up: it wasn't there the pass before.
pub fn appeared(ctx: &Context, id: Id, real: f64) -> f32 {
    run(ctx, since_shown(ctx, id), real)
}

/// 0 to 1 the first time it's asked for, and never again while the app runs.
pub fn once(ctx: &Context, id: Id, real: f64) -> f32 {
    let time = ctx.input(|i| i.time);
    let since = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || time));
    run(ctx, since, real)
}

/// One item's own arrival in a [`stagger`], how long after the one before it, and the last
/// with a turn of its own.
const ITEM: f64 = 0.18;
const STEP: f64 = 0.02;
const LAST: usize = 8;

/// How far in item `index` of a short group is, 0 to 1 eased, each a moment after the one
/// before: a dialog's rows, the palette's. `id`: the group's, counted from when it comes up.
/// A page's cards and rows go through `arrive` instead.
pub fn stagger(ctx: &Context, id: Id, index: usize) -> f32 {
    let since = since_shown(ctx, id);
    if theme::anim_off() {
        return 1.0;
    }
    let t = turn(index, ctx.input(|i| i.time) - since, span(1.0));
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease(t)
}

fn turn(index: usize, age: f64, k: f64) -> f32 {
    along(age - index.min(LAST) as f64 * STEP * k, ITEM * k)
}

/// 0 to 1 once as the pointer comes onto something, 1 the rest of the time; it finishes if
/// the pointer leaves. Not for what scrolls in under a still pointer, and not again at once
/// for a pointer on its edge. Nothing is kept for what was never pointed at.
pub fn sweep(ctx: &Context, id: Id, on: bool) -> f32 {
    #[derive(Clone, Copy)]
    struct Sweep {
        on: bool,
        at: f64,
        pass: u64,
    }
    let kept = ctx.data(|d| d.get_temp::<Sweep>(id));
    if kept.is_none() && !on {
        return 1.0;
    }
    let (time, pass) = now(ctx);
    let mut s = kept.unwrap_or(Sweep { on: false, at: f64::NEG_INFINITY, pass });
    if on && (!s.on || s.pass + 1 < pass) && time - s.at > span(SWEEP) * 2.0 {
        let pointed = ctx.input(|i| i.pointer.time_since_last_movement() < 0.1);
        s.at = if pointed && !rushing(ctx) { time } else { f64::NEG_INFINITY };
    }
    (s.on, s.pass) = (on, pass);
    ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || s) = s);
    run(ctx, s.at, SWEEP)
}

// ------------------------------------------------------------------ scrolling

/// Scrolling this fast (points a second) is going somewhere, not looking.
const RUSH: f32 = 1500.0;

fn scroll_id() -> Id {
    Id::unique("motion-scroll")
}

/// Once a frame, how far the page is scrolled, for [`rushing`].
pub fn note_scroll(ctx: &Context, page: impl Hash + Debug, y: f32) {
    #[derive(Clone, Copy)]
    struct Scroll {
        page: u64,
        y: f32,
    }
    let page = Id::unique(page).value();
    let (time, dt) = ctx.input(|i| (i.time, i.stable_dt.max(1e-3)));
    ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_insert_with(scroll_id(), || Scroll { page, y });
        let fast = s.page == page && (y - s.y).abs() / dt > RUSH;
        *s = Scroll { page, y };
        if fast {
            *d.get_temp_mut_or_default::<f64>(scroll_id()) = time + 0.15;
        }
    });
}

/// Whether the page is being scrolled fast: what comes into view then is just there.
pub fn rushing(ctx: &Context) -> bool {
    let (time, wheel) = ctx.input(|i| (i.time, i.smooth_scroll_delta().y.abs() / i.stable_dt.max(1e-3)));
    wheel > RUSH || ctx.data(|d| d.get_temp::<f64>(scroll_id())).is_some_and(|until| time < until)
}

// ------------------------------------------------------------------ light and smoke

/// A small picture of light, white where `light` is 1, made once.
fn picture(ctx: &Context, name: &'static str, [w, h]: [usize; 2], light: fn(f32, f32) -> f32) -> TextureId {
    let id = Id::unique(name);
    let kept = ctx.data(|d| d.get_temp::<TextureHandle>(id).map(|t| t.id()));
    kept.unwrap_or_else(|| {
        // Dark at its sides, which carry on past them.
        let at = |x: usize, y: usize| if x == 0 || x + 1 == w { 0.0 } else { light((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32) };
        let pixels = (0..w * h).map(|i| Color32::from_white_alpha((at(i % w, i / w) * 255.0) as u8)).collect();
        let tex = ctx.load_texture(name, ColorImage::new([w, h], pixels), TextureOptions::LINEAR);
        let tex_id = tex.id();
        ctx.data_mut(|d| d.insert_temp(id, tex));
        tex_id
    })
}

/// A soft band leaning across the picture.
fn band_at(u: f32, v: f32) -> f32 {
    const LEAN: f32 = 0.2;
    let d = (u - 0.5 - LEAN * (0.5 - v)).abs() / (0.5 - LEAN / 2.0);
    (1.0 - d * d).max(0.0).powi(3)
}

/// A soft round spot filling it.
fn dot_at(u: f32, v: f32) -> f32 {
    let d2 = ((u - 0.5).powi(2) + (v - 0.5).powi(2)) * 4.0;
    (1.0 - d2).max(0.0).powi(2)
}

fn dot(ctx: &Context) -> TextureId {
    picture(ctx, "motion-dot", [48, 48], dot_at)
}

const WHOLE: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Silver light passing once over `rect` as `t` goes from 0 to 1 (see [`sweep`]), left to
/// right; nothing at either end. For covers and cards.
pub fn sheen(painter: &Painter, rect: Rect, radius: f32, t: f32) {
    sheen_of(painter, rect, radius, t, 0.16);
}

/// [`sheen`], this bright: about 0.08 on a row or a pill, 0.16 on a picture.
pub fn sheen_of(painter: &Painter, rect: Rect, radius: f32, t: f32, strength: f32) {
    if t <= 0.0 || t >= 1.0 || !rect.is_positive() || !painter.clip_rect().intersects(rect) {
        return;
    }
    // Nearly at an even pace, a little slower at the end, fading in and out with it.
    let light = strength * bell(t).sqrt();
    gleam(painter, rect, radius, 1.0 - (1.0 - t).powf(1.25), rect.width().clamp(80.0, 360.0), light);
}

/// The band of light itself, `wide` across and `at` (0 to 1) of its way over `rect`: for a
/// placeholder's shimmer, which keeps its own time.
pub fn gleam(painter: &Painter, rect: Rect, radius: f32, at: f32, wide: f32, light: f32) {
    let left = egui::lerp(rect.left() - wide..=rect.right(), at);
    if light <= 0.0 || left >= rect.right() || left + wide <= rect.left() {
        return;
    }
    let uv = Rect::from_x_y_ranges((rect.left() - left) / wide..=(rect.right() - left) / wide, 0.0..=1.0);
    // No alpha: it adds light to what's there and hides none of it.
    let c = |k: f32| (light.min(1.0) * k * 255.0) as u8;
    let silver = Color32::from_rgba_premultiplied(c(0.94), c(0.96), c(1.0), 0);
    painter.add(RectShape::filled(rect, CornerRadius::same(radius.clamp(0.0, 255.0) as u8), silver).with_texture(picture(painter.ctx(), "motion-band", [64, 16], band_at), uv));
}

/// A soft round light, or a wisp of smoke: `color` in the middle, gone at `r`.
pub fn glow(painter: &Painter, center: Pos2, r: f32, color: Color32) {
    painter.image(dot(painter.ctx()), Rect::from_center_size(center, Vec2::splat(2.0 * r)), WHOLE, color);
}

/// The lit end of a progress line at `end`, `thick` tall, `strength` of it (0 to 1: as the
/// music plays, see [`theme::anim_bool`]). It rides on the frames the line already takes.
pub fn tip(painter: &Painter, end: Pos2, thick: f32, color: Color32, strength: f32) {
    if strength <= 0.01 {
        return;
    }
    glow(painter, end, thick * 3.6, theme::with_alpha(color, 0.24 * strength));
    glow(painter, end, thick * 1.8, theme::with_alpha(color, 0.48 * strength));
}

/// A breath of light round a button of radius `r` as `t` goes from 0 to 1. Drawn before the
/// button, which covers its middle.
pub fn pulse(painter: &Painter, center: Pos2, r: f32, t: f32) {
    if t <= 0.0 || t >= 1.0 {
        return;
    }
    glow(painter, center, r * (1.35 + 0.75 * ease(t)), theme::glass(0.6 * (1.0 - t).powi(2)));
}

/// Wisps leaving something `size` across, drifting up and out as `t` goes from 0 to 1: a
/// song liked. Drawn before the icon, so the icon stays clear.
pub fn smoke_puff(painter: &Painter, center: Pos2, size: f32, t: f32) {
    if t <= 0.0 || t >= 1.0 {
        return;
    }
    // Where each starts and how it's turned (in turns), how far it goes and how long and
    // wide it is: uneven, as smoke is.
    const WISPS: [[f32; 5]; 9] = [
        [0.02, 0.10, 0.95, 1.10, 0.55],
        [0.12, 0.30, 0.45, 0.80, 0.70],
        [0.24, 0.05, 0.75, 0.95, 0.50],
        [0.38, 0.22, 1.05, 1.25, 0.60],
        [0.50, 0.40, 0.60, 0.90, 0.75],
        [0.60, 0.15, 1.20, 1.20, 0.50],
        [0.71, 0.33, 0.85, 1.35, 0.70],
        [0.80, 0.08, 1.35, 1.00, 0.55],
        [0.91, 0.27, 1.05, 1.30, 0.60],
    ];
    let out = ease(t);
    let color = theme::glass(0.3 * (1.0 - t).powf(1.3) * (t / 0.1).min(1.0));
    let mut mesh = Mesh::with_texture(dot(painter.ctx()));
    for [turn, turned, far, long, wide] in WISPS {
        let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
        // Up, and a little to the right as it goes: the air moves too.
        let at = center + vec2(c, s) * size * (0.25 + 0.55 * out * far) + vec2(0.16 * t, -0.55 * t) * size * (0.6 + 0.6 * far);
        let rot = egui::emath::Rot2::from_angle((turned + 0.12 * t) * std::f32::consts::TAU);
        let half = vec2(long, wide) * size * (0.34 + 0.52 * out);
        let first = mesh.vertices.len() as u32;
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let pos = at + rot * (half * vec2(2.0 * x - 1.0, 2.0 * y - 1.0));
            mesh.vertices.push(egui::epaint::Vertex { pos, uv: pos2(x, y), color });
        }
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    painter.add(mesh);
}

/// Smoke over a picture while it turns into the next one, thickest halfway (`t` 0 to 1).
pub fn veil(painter: &Painter, rect: Rect, radius: f32, t: f32) {
    let a = 0.6 * bell(t);
    if a > 0.0 && painter.clip_rect().intersects(rect) {
        super::reveal::folds(painter, rect, radius, a, t);
    }
}

// ------------------------------------------------------------------ moving what's drawn

/// Draws `add` moved by `by`, `scale`d about `about` and `alpha` there, still laid out and
/// clicked where it belongs. Text and icons are scaled as pictures: no new glyph sizes.
/// Only what's painted on the ui's own layer moves.
pub fn moved<R>(ui: &mut Ui, by: Vec2, scale: f32, about: Pos2, alpha: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    if by == Vec2::ZERO && scale == 1.0 && alpha >= 1.0 {
        return add(ui);
    }
    let to = about_point(by, scale, about);
    let layer = ui.layer_id();
    let (clip, opacity) = (ui.clip_rect(), ui.opacity());
    let start = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
    // The clip moves with what it clips: taken the other way first, it ends up where it was.
    ui.set_clip_rect(to.inverse() * clip);
    ui.multiply_opacity(alpha);
    let out = add(ui);
    ui.set_clip_rect(clip);
    ui.set_opacity(opacity);
    if to != TSTransform::IDENTITY {
        ui.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            let end = list.next_idx();
            list.transform_after_rounding_range(start, end, to);
        });
    }
    out
}

fn about_point(by: Vec2, scale: f32, about: Pos2) -> TSTransform {
    let c = about.to_vec2();
    let scale = scale.max(0.01);
    TSTransform::new(c + by - c * scale, scale)
}

/// How far the next one comes in from.
const SWAP_DX: f32 = 12.0;

/// Text that gives way to the next as `key` changes (the song's name and artists): the old
/// slides off fading, the new comes in behind it. `order` says which way, as the song's
/// place in the queue does: a lower one comes from the left. Text only: a picture's texture
/// may be gone by the time the old is drawn again.
pub fn swap<R>(ui: &mut Ui, id: Id, key: impl Hash + Debug, order: i64, add: impl FnOnce(&mut Ui) -> R) -> R {
    #[derive(Default)]
    struct Swap {
        key: u64,
        order: i64,
        dir: f32,
        at: f64,
        pass: u64,
        /// As drawn last pass, and what's on its way out.
        shown: Vec<ClippedShape>,
        old: Vec<ClippedShape>,
    }
    if theme::anim_off() {
        return add(ui);
    }
    let ctx = ui.ctx().clone();
    let (time, pass) = now(&ctx);
    let key = Id::unique(key).value();
    let state = ctx.data_mut(|d| Arc::clone(d.get_temp_mut_or_insert_with(id, || Arc::new(Mutex::new(Swap { key, order, at: f64::NEG_INFINITY, pass, ..Default::default() })))));
    let mut s = state.lock().unwrap();
    let s = &mut *s;
    if s.pass + 1 < pass {
        // Just come back: what it showed then is long gone.
        (s.key, s.at) = (key, f64::NEG_INFINITY);
        s.shown.clear();
    } else if s.key != key {
        (s.key, s.at) = (key, time);
        s.dir = if order < s.order { -1.0 } else { 1.0 };
        std::mem::swap(&mut s.old, &mut s.shown);
    }
    (s.order, s.pass) = (order, pass);
    let t = run(&ctx, s.at, SETTLE);
    let layer = ui.layer_id();
    if t < 1.0 {
        let k = (1.0 - t * 2.2).max(0.0);
        let by = TSTransform::from_translation(vec2(-s.dir * SWAP_DX * ease(t), 0.0));
        if k > 0.0 {
            ctx.graphics_mut(|g| {
                let list = g.entry(layer);
                for old in &s.old {
                    let mut shape = old.shape.clone();
                    fade(&mut shape, k);
                    let idx = list.add(old.clip_rect, shape);
                    list.mutate_shape(idx, |c| c.transform_after_tessellation = by * old.transform_after_tessellation);
                }
            });
        }
    } else if !s.old.is_empty() {
        s.old.clear();
    }
    let start = ctx.graphics_mut(|g| g.entry(layer).next_idx());
    let out = moved(ui, vec2(s.dir * SWAP_DX * (1.0 - ease(t)), 0.0), 1.0, Pos2::ZERO, ((t - 0.12) / 0.6).clamp(0.0, 1.0), add);
    s.shown.clear();
    ctx.graphics(|g| {
        if let Some(list) = g.get(layer) {
            s.shown.extend(list.all_entries().skip(start.0).filter(|c| c.shape != Shape::Noop).cloned());
        }
    });
    out
}

/// Fades a shape already drawn. Text has a number for it; its letters aren't copied.
fn fade(shape: &mut Shape, k: f32) {
    match shape {
        Shape::Text(t) => t.opacity_factor *= k,
        _ => adjust_colors(shape, move |c| *c = c.gamma_multiply(k)),
    }
}

/// Opens a dialog out of the dark: `show` draws the [`egui::Modal`] `id`, which rises and
/// grows a little as it comes up. What dims the page behind it stays put.
pub fn unfold<R>(ctx: &Context, id: Id, show: impl FnOnce() -> R) -> R {
    let t = ease(appeared(ctx, id.with("unfold"), UNFOLD));
    if t >= 1.0 {
        return show();
    }
    let layer = LayerId::new(Order::Foreground, id);
    // The dimming is the first thing a modal draws; what's before it is the dialog's frost.
    let dim = ctx.graphics_mut(|g| g.entry(layer).next_idx());
    let out = show();
    if let Some(rect) = ctx.memory(|m| m.area_rect(id)) {
        let to = about_point(vec2(0.0, 12.0 * (1.0 - t)), egui::lerp(0.965..=1.0, t), rect.center_top());
        ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            let end = list.next_idx();
            // Drawn ahead, the frost is where the dialog was measured, off by half its size at
            // first: it goes where the dialog is.
            for i in 0..dim.0 {
                list.mutate_shape(ShapeIdx(i), |c| {
                    if let Shape::Callback(frost) = &mut c.shape {
                        frost.rect = rect;
                    }
                });
            }
            list.transform_after_rounding_range(ShapeIdx(0), dim, to);
            if dim.0 + 1 < end.0 {
                list.transform_after_rounding_range(ShapeIdx(dim.0 + 1), end, to);
                // It covers the window, and so must the clip of what moved.
                let all = clip_of(list, dim);
                for i in dim.0 + 1..end.0 {
                    list.mutate_shape(ShapeIdx(i), |c| {
                        if c.clip_rect.contains_rect(to * all) {
                            c.clip_rect = all;
                        }
                    });
                }
            }
        });
    }
    out
}

fn clip_of(list: &mut egui::layers::PaintList, at: ShapeIdx) -> Rect {
    let mut clip = Rect::EVERYTHING;
    list.mutate_shape(at, |c| clip = c.clip_rect);
    clip
}

// ------------------------------------------------------------------ places

/// The highlight of a picked entry gliding to the next one. `target`: the entry picked and
/// where it is, if any is. Gives where to draw it and how much of it there is, None once it
/// has faded out. It follows its entry exactly (a window resized, a list scrolled) and moves
/// on its own only when another is picked, its leading edge a little ahead.
pub fn glide(ctx: &Context, id: Id, target: Option<(u64, Rect)>) -> Option<(Rect, f32)> {
    #[derive(Clone, Copy)]
    struct Glide {
        /// None once nothing's picked: it comes up where it's next picked rather than from here.
        key: Option<u64>,
        from: Rect,
        at: f64,
        /// When it last came up in a new place rather than moving there.
        up: f64,
        shown: Rect,
        pass: u64,
    }
    let a = theme::anim_bool_linear(ctx, (id, "glide"), target.is_some(), 0.2);
    let (time, pass) = now(ctx);
    let Some((key, to)) = target else {
        if a <= 0.0 {
            return None;
        }
        let shown = ctx.data_mut(|d| {
            let g = d.get_temp_mut_or_insert_with(id, || Glide { key: None, from: Rect::NOTHING, at: f64::NEG_INFINITY, up: f64::NEG_INFINITY, shown: Rect::NOTHING, pass });
            g.key = None;
            g.shown
        });
        return shown.is_positive().then_some((shown, a));
    };
    let g = ctx.data_mut(|d| {
        let g = d.get_temp_mut_or_insert_with(id, || Glide { key: Some(key), from: to, at: f64::NEG_INFINITY, up: f64::NEG_INFINITY, shown: to, pass });
        if g.key != Some(key) {
            let fresh = g.key.is_none() || g.pass + 1 < pass;
            // Down a long way it would hang over empty space: it comes up there instead.
            let far = !fresh && (to.center().y - g.shown.center().y).abs() > FAR_ROWS * to.height();
            (g.key, g.from, g.at) = (Some(key), g.shown, if fresh || far { f64::NEG_INFINITY } else { time });
            g.up = if far { time } else { f64::NEG_INFINITY };
        }
        g.pass = pass;
        *g
    });
    let t = run(ctx, g.at, SETTLE);
    let shown = if t >= 1.0 { to } else { stretched(g.from, to, t) };
    ctx.data_mut(|d| d.get_temp_mut_or_insert_with(id, || g).shown = shown);
    Some((shown, a * ease(run(ctx, g.up, SETTLE))))
}

/// The furthest the pill goes up or down, in its own heights.
const FAR_ROWS: f32 = 3.5;

/// How much longer than it is the pill gets on its way, at most.
const STRETCH: f32 = 0.6;

/// Between two places, the edge in front ahead of the one behind.
fn stretched(from: Rect, to: Rect, t: f32) -> Rect {
    let (front, back) = (ease(t / 0.8), ease((t - 0.12) / 0.88));
    let at = |a: f32, b: f32, k: f32| egui::lerp(a..=b, k);
    let (right, down) = (to.center().x >= from.center().x, to.center().y >= from.center().y);
    let k = |ahead: bool| if ahead { front } else { back };
    let mut r = Rect::from_min_max(
        pos2(at(from.left(), to.left(), k(!right)), at(from.top(), to.top(), k(!down))),
        pos2(at(from.right(), to.right(), k(right)), at(from.bottom(), to.bottom(), k(down))),
    );
    // Going far, its back keeps up: never a slab over everything in between.
    let most = from.size().max(to.size()) * (1.0 + STRETCH);
    if right { r.min.x = r.min.x.max(r.max.x - most.x) } else { r.max.x = r.max.x.min(r.min.x + most.x) }
    if down { r.min.y = r.min.y.max(r.max.y - most.y) } else { r.max.y = r.max.y.min(r.min.y + most.y) }
    r
}

/// A row further off than this many rows comes in from here: a shuffled list doesn't fly.
const FAR: f32 = 3.0;

/// A row where it was last drawn: `y` its place, `drawn` where it was on the way there.
#[derive(Clone, Copy)]
struct Place {
    key: u64,
    y: f32,
    from: f32,
    at: f64,
    drawn: f32,
}

/// How many lists' rows are remembered at once: more than are ever on screen together.
const KEPT_LISTS: usize = 16;

#[derive(Clone, Default)]
struct Places {
    pass: u64,
    seen: Vec<Place>,
    now: Vec<Place>,
}

impl Places {
    fn id(list: Id) -> Id {
        list.with("places")
    }
}

/// How far from its place in the list a row is drawn, as rows around it are taken out, put
/// in or moved: it goes from where it was to where it is now. `row`: the song's own key,
/// `y`: its place from the list's top (not the window's: scrolling isn't moving), `extra`:
/// what else moves it now (see [`gap_shift`]), `h`: a row's height. Rows that weren't in
/// sight just before are just there. Ask for each row drawn, once a pass.
pub fn place(ctx: &Context, list: Id, row: impl Hash + Debug, y: f32, extra: f32, h: f32) -> f32 {
    if theme::anim_off() {
        return extra;
    }
    let (time, pass) = now(ctx);
    let key = Id::unique(row).value();
    let secs = span(SETTLE);
    let (off, moving) = ctx.data_mut(|d| {
        // A find box makes a new list with each letter: only the last few are kept.
        let mine = Places::id(list);
        let kept = d.get_temp_mut_or_default::<Vec<Id>>(Id::unique("places-kept"));
        if kept.last() != Some(&mine) {
            kept.retain(|k| *k != mine);
            kept.push(mine);
            let old = (kept.len() > KEPT_LISTS).then(|| kept.remove(0));
            if let Some(old) = old {
                d.remove_temp::<Places>(old);
            }
        }
        let s = d.get_temp_mut_or_default::<Places>(mine);
        if s.pass != pass {
            if s.pass + 1 == pass {
                std::mem::swap(&mut s.seen, &mut s.now);
            } else {
                s.seen.clear();
            }
            s.now.clear();
            s.pass = pass;
        }
        // The nearest, where a song is in the list twice.
        let was = s.seen.iter().filter(|p| p.key == key).min_by(|a, b| (a.y - y).abs().total_cmp(&(b.y - y).abs()));
        let mut p = match was {
            Some(w) if (w.y - y).abs() < 0.5 => *w,
            Some(w) => Place { key, y, from: (w.drawn - y - extra).clamp(-FAR * h, FAR * h), at: time, drawn: 0.0 },
            None => Place { key, y, from: 0.0, at: f64::NEG_INFINITY, drawn: 0.0 },
        };
        let t = along(time - p.at, secs);
        let off = p.from * (1.0 - ease(t)) + extra;
        p.drawn = y + off;
        s.now.push(p);
        (off, t < 1.0 && p.from != 0.0)
    });
    if moving {
        ctx.request_repaint();
    }
    off
}

/// `row` of `list`, held over it, was let go at `at` (counted as [`place`]'s `y` is): it
/// settles from there, not from where it was picked up. `was`: its place then, None for one
/// from elsewhere. Call it after the list's rows.
pub fn let_go(ctx: &Context, list: Id, row: impl Hash + Debug, was: Option<f32>, at: f32) {
    let (_, pass) = now(ctx);
    let key = Id::unique(row).value();
    ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_default::<Places>(Places::id(list));
        if s.pass == pass {
            s.now.retain(|p| p.key != key || was.is_none_or(|y| (p.y - y).abs() > 1.0));
            s.now.push(Place { key, y: at, from: 0.0, at: f64::NEG_INFINITY, drawn: at });
        }
    });
}

/// The gap a list opens under a song held over it.
#[derive(Clone, Copy, Default)]
struct Gap {
    /// Before which row, and where it has got to on the way there.
    to: f32,
    at: f32,
    open: f32,
    held: u64,
    pass: u64,
}

/// Each pass a song is held over the gap before row `gap` of `list`: the rows round it make
/// room, and close up again once this stops.
pub fn hold_gap(ctx: &Context, list: Id, gap: usize) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let g = d.get_temp_mut_or_default::<Gap>(list.with("gap"));
        g.to = gap as f32;
        if g.open <= 0.0 {
            g.at = g.to;
        }
        g.held = pass;
    });
    ctx.request_repaint();
}

/// How far row `i` of `list` gives way to a song held over it: up before the gap, down
/// after it, the nearest the most. `h`: a row's height.
pub fn gap_shift(ctx: &Context, list: Id, i: usize, h: f32) -> f32 {
    let id = list.with("gap");
    let Some(mut g) = ctx.data(|d| d.get_temp::<Gap>(id)) else { return 0.0 };
    let pass = ctx.cumulative_pass_nr();
    if g.pass != pass {
        // The first row asked about this pass moves it on.
        let held = g.held + 1 >= pass && g.held > 0;
        if theme::anim_off() {
            (g.at, g.open) = (g.to, if held { 1.0 } else { 0.0 });
        } else {
            let dt = f64::from(ctx.input(|i| i.stable_dt).min(0.1));
            let step = (dt / span(0.16).max(1e-4)) as f32;
            g.open = (g.open + if held { step } else { -step }).clamp(0.0, 1.0);
            g.at += (g.to - g.at) * (1.0 - (-3.5 * step).exp());
        }
        g.pass = pass;
        if g.open <= 0.0 && !held {
            ctx.data_mut(|d| d.remove::<Gap>(id));
            return 0.0;
        }
        ctx.data_mut(|d| d.insert_temp(id, g));
        ctx.request_repaint();
    }
    parted(i as f32 + 0.5 - g.at) * ease(g.open) * h
}

/// How far a row whose middle is `d` rows past the gap gives way, in rows.
fn parted(d: f32) -> f32 {
    let side = (d * 2.0).clamp(-1.0, 1.0);
    side * 0.22 * 0.5f32.powf((d.abs() - 0.5).max(0.0))
}

// ------------------------------------------------------------------ depth

/// How far something behind the page is moved by where the pointer is, up to `reach` points,
/// the other way: it seems to lie deeper. It eases after the pointer and stops with it.
pub fn parallax(ctx: &Context, id: Id, reach: f32) -> Vec2 {
    if theme::anim_off() {
        return Vec2::ZERO;
    }
    let screen = ctx.content_rect();
    let (pointer, dt) = ctx.input(|i| (i.pointer.latest_pos(), i.stable_dt.min(0.1)));
    let half = (screen.size() / 2.0).max(Vec2::splat(1.0));
    let k = 1.0 - (-dt / (0.09 * span(1.0) as f32)).exp();
    let (at, moving) = ctx.data_mut(|d| {
        let at = d.get_temp_mut_or_default::<Vec2>(id);
        // Gone from the window: it stays as it was left.
        if let Some(p) = pointer {
            let to = ((p - screen.center()) / half).clamp(Vec2::splat(-1.0), Vec2::splat(1.0)) * -reach;
            let left = to - *at;
            if left.length() < 0.25 {
                return (*at, false);
            }
            *at += left * k;
            return (*at, true);
        }
        (*at, false)
    });
    if moving {
        ctx.request_repaint();
    }
    at
}

// ------------------------------------------------------------------ shapes

/// The play triangle turning into the pause bars: `t` 0 for the triangle, 1 for the bars.
/// `r`: the triangle's, as [`super::widgets::play_triangle`] takes it.
pub fn play_shape(ui: &Ui, center: Pos2, r: f32, t: f32, color: Color32) {
    if t <= 0.0 {
        return super::widgets::play_triangle(ui, center, r, color);
    }
    if t >= 1.0 {
        return super::widgets::pause_bars(ui, center, r * 0.94, color);
    }
    for half in halves(r, t) {
        ui.painter().add(Shape::convex_polygon(half.map(|p| center + p).to_vec(), color, egui::Stroke::NONE));
    }
}

/// The two halves of the triangle, `t` of the way to being the two bars.
fn halves(r: f32, t: f32) -> [[Vec2; 4]; 2] {
    let (left, tip) = (-0.6 * r + r / 15.0, r + r / 15.0);
    let mid = (left + tip) / 2.0;
    let e = 0.02 * r;
    let from = [
        [vec2(left, -r), vec2(mid, -r / 2.0), vec2(mid, r / 2.0), vec2(left, r)],
        [vec2(mid, -r / 2.0), vec2(tip, -e), vec2(tip, e), vec2(mid, r / 2.0)],
    ];
    let b = r * 0.94;
    let bar = |x: f32| [vec2(x - 0.21 * b, -0.85 * b), vec2(x + 0.21 * b, -0.85 * b), vec2(x + 0.21 * b, 0.85 * b), vec2(x - 0.21 * b, 0.85 * b)];
    let to = [bar(-0.45 * b), bar(0.45 * b)];
    std::array::from_fn(|i| std::array::from_fn(|k| from[i][k] + (to[i][k] - from[i][k]) * t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Runs passes of `add` at the times given; whether each has another frame coming at
    /// once. (egui draws one more after the last asked for, so rest shows a pass later.)
    struct Clock {
        ctx: Context,
    }

    impl Clock {
        fn new() -> Self {
            Self { ctx: Context::default() }
        }

        fn at<R>(&self, time: f64, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
            self.with(time, Vec::new(), add)
        }

        fn with<R>(&self, time: f64, events: Vec<egui::Event>, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), time: Some(time), events, ..Default::default() };
            let (mut out, mut add) = (None, Some(add));
            let mut done = self.ctx.run_ui(raw, |ui| {
                if let Some(add) = add.take() {
                    out = Some(add(ui));
                }
            });
            let again = done.viewport_output.values().any(|v| v.repaint_delay.is_zero());
            done.textures_delta.clear();
            (out.unwrap(), again)
        }

        /// A few frames of nothing, for egui's own first-frame repaints to pass.
        fn settled() -> Self {
            let c = Self::new();
            for i in 0..4 {
                c.at(i as f64 * 0.01, |_| ());
            }
            c
        }
    }

    fn id() -> Id {
        Id::unique("motion-test")
    }

    #[test]
    fn lengths_are_as_written_at_the_usual_speed() {
        assert!((span(0.24) - 0.24).abs() < 1e-3);
        assert_eq!((ease(0.0), ease(1.0), bell(0.0), bell(1.0)), (0.0, 1.0, 0.0, 0.0));
        assert!(ease(0.5) > 0.9 && (bell(0.5) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_change_plays_once_and_then_asks_for_no_frames() {
        let c = Clock::settled();
        let ask = |time: f64, key: &'static str| c.at(time, |ui| changed(ui.ctx(), id(), key, SETTLE));
        assert_eq!(ask(1.0, "a"), (1.0, false), "the first one isn't a change");
        assert_eq!(ask(1.1, "b"), (0.0, true));
        let (t, again) = ask(1.2, "b");
        assert!(t > 0.3 && t < 0.6 && again, "{t}");
        assert_eq!(ask(1.4, "b").0, 1.0);
        assert_eq!(ask(1.41, "b"), (1.0, false));
        // Changed while it wasn't on screen.
        c.at(1.5, |_| ());
        c.at(1.6, |_| ());
        assert_eq!(ask(1.7, "c"), (1.0, false));
    }

    #[test]
    fn a_click_plays_once_and_costs_nothing_until_there_is_one() {
        let c = Clock::settled();
        let ask = |time: f64| c.at(time, |ui| progress(ui.ctx(), id(), SETTLE));
        assert_eq!(ask(1.0), (1.0, false));
        c.at(1.1, |ui| kick(ui.ctx(), id()));
        assert!(ask(1.2).0 < 0.6);
        assert_eq!(ask(1.4).0, 1.0);
        assert_eq!(ask(1.41), (1.0, false));
    }

    #[test]
    fn turning_on_plays_and_turning_off_does_not() {
        let c = Clock::settled();
        let ask = |time: f64, on: bool| c.at(time, |ui| turned_on(ui.ctx(), id(), on, SWEEP)).0;
        assert_eq!(ask(1.0, true), 1.0, "already liked");
        assert_eq!(ask(1.1, false), 1.0);
        assert_eq!(ask(2.0, true), 0.0);
        assert!(ask(2.1, true) > 0.0);
        assert_eq!(ask(3.0, true), 1.0);
    }

    #[test]
    fn a_group_comes_in_one_after_another_in_a_third_of_a_second() {
        assert_eq!(turn(0, 0.0, 1.0), 0.0);
        assert!(turn(0, STEP, 1.0) > turn(1, STEP, 1.0));
        assert_eq!(turn(1, STEP, 1.0), 0.0);
        assert_eq!(turn(40, 0.2, 1.0), turn(LAST, 0.2, 1.0));
        assert_eq!(turn(40, 0.35, 1.0), 1.0);
        let c = Clock::settled();
        let ask = |time: f64| c.at(time, |ui| stagger(ui.ctx(), id(), 3));
        assert_eq!(ask(1.0), (0.0, true));
        assert_eq!(ask(1.5).0, 1.0);
        assert_eq!(ask(1.51), (1.0, false));
        c.at(1.6, |_| ());
        c.at(1.7, |_| ());
        assert_eq!(ask(1.8).0, 0.0, "opened again, it comes in again");
    }

    #[test]
    fn light_passes_once_for_a_pointer_that_moved_there() {
        let c = Clock::settled();
        let ask = |time: f64, on: bool, x: Option<f32>| c.with(time, x.map(|x| egui::Event::PointerMoved(pos2(x, 10.0))).into_iter().collect(), |ui| sweep(ui.ctx(), id(), on));
        assert_eq!(ask(1.0, false, Some(5.0)).0, 1.0);
        assert!(c.ctx.data(|d| d.get_temp::<u8>(id())).is_none());
        assert_eq!(ask(1.1, true, Some(20.0)), (0.0, true));
        // It finishes though the pointer has gone.
        let t = ask(1.2, false, Some(400.0)).0;
        assert!(t > 0.0 && t < 1.0, "{t}");
        assert_eq!(ask(1.6, false, None).0, 1.0);
        // Scrolled in under a pointer at rest: nothing.
        assert_eq!(ask(5.0, true, None).0, 1.0);
    }

    #[test]
    fn a_page_scrolled_fast_is_rushing_and_one_opened_is_not() {
        let c = Clock::settled();
        let ask = |time: f64, page: &'static str, y: f32| {
            c.at(time, |ui| {
                note_scroll(ui.ctx(), page, y);
                rushing(ui.ctx())
            })
            .0
        };
        assert!(!ask(1.0, "a", 0.0));
        assert!(!ask(1.016, "a", 5.0));
        assert!(ask(1.032, "a", 400.0));
        assert!(!ask(1.6, "a", 401.0));
        assert!(!ask(1.616, "b", 9000.0), "another page, where it was left");
    }

    #[test]
    fn the_band_is_dark_at_its_ends_and_light_only_mid_sweep() {
        for v in [0.0, 0.5, 1.0] {
            assert!(band_at(0.0, v) < 0.02 && band_at(1.0, v) < 0.02, "at {v}");
        }
        assert!(band_at(0.5, 0.5) > 0.99 && dot_at(0.5, 0.5) > 0.99 && dot_at(0.0, 0.5) == 0.0);
        let c = Clock::settled();
        let drawn = |t: f32| {
            c.at(1.0, |ui| {
                let n = |ui: &Ui| ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(0, |l| l.all_entries().len()));
                let before = n(ui);
                sheen(ui.painter(), Rect::from_min_size(pos2(10.0, 10.0), vec2(180.0, 180.0)), 12.0, t);
                smoke_puff(ui.painter(), pos2(50.0, 50.0), 19.0, t);
                pulse(ui.painter(), pos2(50.0, 50.0), 23.0, t);
                n(ui) - before
            })
            .0
        };
        assert_eq!((drawn(0.0), drawn(1.0)), (0, 0));
        assert_eq!(drawn(0.5), 3);
    }

    #[test]
    fn the_pill_glides_to_what_is_picked_and_follows_it_otherwise() {
        let c = Clock::settled();
        let row = |y: f32| Rect::from_min_size(pos2(10.0, y), vec2(200.0, 40.0));
        let ask = |time: f64, to: Option<(u64, Rect)>| c.at(time, |ui| glide(ui.ctx(), id(), to));
        assert_eq!(ask(1.0, Some((1, row(0.0)))), (Some((row(0.0), 1.0)), false));
        // The window moved: it's with its entry in the same frame.
        assert_eq!(ask(1.1, Some((1, row(30.0)))).0, Some((row(30.0), 1.0)));
        ask(1.2, Some((2, row(130.0))));
        let (Some((mid, _)), again) = ask(1.26, Some((2, row(130.0)))) else { panic!() };
        assert!(again && mid.top() > 30.0 && mid.bottom() < 170.0, "{mid:?}");
        assert!(mid.height() > 40.0, "its front is ahead: {mid:?}");
        ask(1.59, Some((2, row(130.0))));
        assert_eq!(ask(1.6, Some((2, row(130.0)))), (Some((row(130.0), 1.0)), false));
        // Nothing picked: it fades out where it was, and comes up where it's next picked.
        let (left, _) = ask(1.61, None);
        assert_eq!(left.map(|(r, _)| r), Some(row(130.0)));
        for i in 0..40 {
            ask(1.7 + f64::from(i) * 0.02, None);
        }
        assert_eq!(ask(2.6, None), (None, false));
        assert_eq!(ask(2.7, Some((1, row(0.0)))).0.map(|(r, _)| r), Some(row(0.0)));
    }

    #[test]
    fn a_pill_going_far_never_covers_all_the_way() {
        let row = |y: f32| Rect::from_min_size(pos2(10.0, y), vec2(200.0, 40.0));
        for i in 0..=20 {
            for (from, to) in [(row(0.0), row(700.0)), (row(700.0), row(0.0))] {
                let r = stretched(from, to, i as f32 / 20.0);
                assert!((39.9..=64.1).contains(&r.height()) && (r.width() - 200.0).abs() < 0.01, "{i}: {r:?}");
            }
        }
    }

    #[test]
    fn rows_go_from_where_they_were_and_scrolled_in_ones_are_just_there() {
        let c = Clock::settled();
        const H: f32 = 56.0;
        let ask = |time: f64, first: usize, rows: &[&str]| c.at(time, |ui| rows.iter().enumerate().map(|(i, r)| place(ui.ctx(), id(), r, (first + i) as f32 * H, 0.0, H)).collect::<Vec<_>>());
        assert_eq!(ask(1.0, 0, &["a", "b", "c"]), (vec![0.0; 3], false));
        // Scrolled on: another part of the same list, nothing has moved.
        assert_eq!(ask(1.1, 1, &["b", "c", "d"]), (vec![0.0; 3], false));
        // `b` taken out: the rest close up from a row below.
        let (off, again) = ask(1.2, 1, &["c", "d", "e"]);
        assert!(again);
        assert_eq!(off, vec![H, H, 0.0]);
        let (off, _) = ask(1.3, 1, &["c", "d", "e"]);
        assert!(off[0] > 0.0 && off[0] < H * 0.5, "{off:?}");
        ask(1.59, 1, &["c", "d", "e"]);
        assert_eq!(ask(1.6, 1, &["c", "d", "e"]), (vec![0.0; 3], false));
        // Out of sight for a while: no moves on coming back.
        c.at(1.7, |_| ());
        c.at(1.8, |_| ());
        assert_eq!(ask(1.9, 1, &["e", "d", "c"]), (vec![0.0; 3], false));
    }

    #[test]
    fn a_row_moved_a_long_way_comes_from_close_by() {
        let c = Clock::settled();
        c.at(1.0, |ui| place(ui.ctx(), id(), "a", 0.0, 0.0, 50.0));
        assert_eq!(c.at(1.1, |ui| place(ui.ctx(), id(), "a", 5000.0, 0.0, 50.0)).0, -FAR * 50.0);
    }

    #[test]
    fn a_song_let_go_settles_from_the_pointer() {
        let c = Clock::settled();
        const H: f32 = 50.0;
        let ask = |time: f64, rows: &[&str]| c.at(time, |ui| rows.iter().enumerate().map(|(i, r)| place(ui.ctx(), id(), r, i as f32 * H, 0.0, H)).collect::<Vec<_>>()).0;
        c.at(1.0, |ui| {
            for (i, r) in ["a", "b", "c", "d"].iter().enumerate() {
                place(ui.ctx(), id(), r, i as f32 * H, 0.0, H);
            }
            let_go(ui.ctx(), id(), "a", Some(0.0), 110.0);
            let_go(ui.ctx(), id(), "new", None, 160.0);
        });
        assert_eq!(ask(1.1, &["b", "c", "a", "new", "d"]), vec![H, H, 10.0, 10.0, -H]);
        assert_eq!(ask(1.6, &["b", "c", "a", "new", "d"]), vec![0.0; 5]);
    }

    #[test]
    fn a_list_makes_room_under_a_held_song_and_closes_up_after() {
        let c = Clock::settled();
        const H: f32 = 56.0;
        let ask = |time: f64, held: Option<usize>| {
            c.at(time, |ui| {
                let out = [0, 1, 2, 3].map(|i| gap_shift(ui.ctx(), id(), i, H));
                if let Some(g) = held {
                    hold_gap(ui.ctx(), id(), g);
                }
                out
            })
        };
        assert_eq!(ask(1.0, None), ([0.0; 4], false));
        for i in 0..40 {
            ask(1.0 + f64::from(i) * 0.016, Some(2));
        }
        let (off, _) = ask(1.7, Some(2));
        assert!(off[1] < 0.0 && off[2] > 0.0 && (off[1] + off[2]).abs() < 0.1, "{off:?}");
        assert!(off[0].abs() < off[1].abs() && off[3] < off[2], "the nearest the most: {off:?}");
        for i in 0..40 {
            ask(1.75 + f64::from(i) * 0.016, None);
        }
        assert_eq!(ask(2.5, None), ([0.0; 4], false));
    }

    #[test]
    fn what_moves_is_clicked_where_it_belongs_and_keeps_its_clip() {
        let c = Clock::settled();
        let ((rect, clip, drawn, at), _) = c.at(1.0, |ui| {
            let layer = ui.layer_id();
            let clip = ui.clip_rect();
            let rect = moved(ui, vec2(0.0, 10.0), 0.5, pos2(100.0, 100.0), 1.0, |ui| {
                let r = Rect::from_center_size(pos2(100.0, 100.0), Vec2::splat(20.0));
                ui.painter().rect_filled(r, 0.0, Color32::WHITE);
                ui.interact(r, id(), egui::Sense::click()).rect
            });
            let last = ui.ctx().graphics(|g| g.get(layer).unwrap().all_entries().last().unwrap().clone());
            (rect, clip, last.clip_rect, last.transform_after_tessellation * pos2(100.0, 110.0))
        });
        assert_eq!(rect, Rect::from_center_size(pos2(100.0, 100.0), Vec2::splat(20.0)));
        assert!((drawn.min - clip.min).length() < 0.01 && (drawn.max - clip.max).length() < 0.01, "{drawn:?} {clip:?}");
        assert!((at - pos2(100.0, 115.0)).length() < 0.01, "{at:?}");
    }

    #[test]
    fn the_old_name_leaves_as_the_new_one_comes() {
        let c = Clock::settled();
        let texts = |time: f64, key: &'static str, order: i64| {
            c.at(time, |ui| {
                let layer = ui.layer_id();
                swap(ui, id(), key, order, |ui| ui.painter().text(pos2(50.0, 50.0), egui::Align2::LEFT_TOP, key, egui::FontId::default(), Color32::WHITE));
                ui.ctx().graphics(|g| {
                    g.get(layer).unwrap().all_entries().filter_map(|s| match &s.shape {
                        Shape::Text(t) => Some((t.galley.text().to_owned(), s.transform_after_tessellation.translation.x, t.opacity_factor)),
                        _ => None,
                    }).collect::<Vec<_>>()
                })
            })
        };
        assert_eq!(texts(1.0, "one", 0), (vec![("one".to_owned(), 0.0, 1.0)], false));
        texts(1.1, "two", 1);
        let (mid, again) = texts(1.14, "two", 1);
        assert!(again && mid.len() == 2, "{mid:?}");
        assert!(mid[0].0 == "one" && mid[0].1 < 0.0 && mid[0].2 < 1.0, "{mid:?}");
        assert!(mid[1].0 == "two" && mid[1].1 > 0.0, "{mid:?}");
        texts(1.59, "two", 1);
        assert_eq!(texts(1.6, "two", 1), (vec![("two".to_owned(), 0.0, 1.0)], false));
        // Back to the one before: it comes from the other side.
        texts(1.7, "one", 0);
        assert!(texts(1.74, "one", 0).0[1].1 < 0.0);
    }

    #[test]
    fn a_dialog_grows_into_place_over_a_still_backdrop() {
        let c = Clock::settled();
        let clicked = Cell::new(false);
        let show = |time: f64| {
            c.at(time, |ui| {
                let ctx = ui.ctx().clone();
                unfold(&ctx, id(), || egui::Modal::new(id()).show(&ctx, |ui| clicked.set(ui.button("OK").clicked())));
                ctx.graphics(|g| g.get(LayerId::new(Order::Foreground, id())).unwrap().all_entries().map(|s| s.transform_after_tessellation.scaling).collect::<Vec<_>>())
            })
        };
        show(1.0);
        let (mid, _) = show(1.05);
        assert_eq!(mid[0], 1.0, "the dimming");
        assert!(mid.len() > 1 && mid[1..].iter().all(|&s| s < 1.0 && s > 0.95), "{mid:?}");
        for i in 0..20 {
            show(1.1 + f64::from(i) * 0.02);
        }
        let (done, again) = show(1.6);
        assert!(done.iter().all(|&s| s == 1.0) && !again, "{done:?}");
    }

    #[test]
    fn the_pointer_moves_the_folds_a_little_and_then_they_rest() {
        let c = Clock::settled();
        let ask = |time: f64, to: Option<Pos2>| c.with(time, to.map(egui::Event::PointerMoved).into_iter().collect(), |ui| parallax(ui.ctx(), id(), 10.0));
        assert_eq!(ask(1.0, None), (Vec2::ZERO, false));
        ask(1.016, Some(pos2(800.0, 300.0)));
        for i in 0..60 {
            ask(1.032 + f64::from(i) * 0.016, None);
        }
        let (at, again) = ask(2.1, None);
        assert!((at.x + 10.0).abs() < 0.3 && at.y.abs() < 0.3 && !again, "{at:?} {again}");
    }

    #[test]
    fn the_triangle_splits_into_the_bars() {
        let r = 8.5;
        let [l, _] = halves(r, 0.0);
        assert!((l[0] - vec2(-0.6 * r + r / 15.0, -r)).length() < 1e-4);
        let [l, right] = halves(r, 1.0);
        assert!(l[1].x < right[0].x, "a gap between them");
        assert!((l[0].y + 0.85 * 0.94 * r).abs() < 1e-4 && (right[2].y - 0.85 * 0.94 * r).abs() < 1e-4);
    }
}
