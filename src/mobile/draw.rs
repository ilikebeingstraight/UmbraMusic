//! The drawings the phone's look is made of: the line with its light, the melting cover, soft
//! lights. Plain meshes in egui's own pass: no shader, no copy of the screen.

use egui::epaint::Vertex;
use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, TextureId, Vec2, pos2, vec2};

const COLS: usize = 48;
const WHOLE: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Light laid over what is there: a premultiplied colour with no alpha never greys it.
fn light(k: f32) -> Color32 {
    let v = |c: f32| (c * k.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_premultiplied(v(232.0), v(236.0), v(246.0), 0)
}

/// Joins a grid of `cols` + 1 by `rows` + 1 vertices, laid down row by row.
fn grid(m: &mut Mesh, cols: usize, rows: usize) {
    let w = cols as u32 + 1;
    for r in 0..rows as u32 {
        for c in 0..cols as u32 {
            let i = r * w + c;
            m.indices.extend([i, i + 1, i + w, i + 1, i + w + 1, i + w]);
        }
    }
}

/// The edge of the dark side: the top of the small player, the seek line, the top of a sheet.
#[derive(Clone, Copy)]
pub struct Horizon {
    /// Its highest point.
    pub y: f32,
    /// How much lower its ends are.
    pub sag: f32,
    /// Left end, right end and how far the sun has come, 0 to 1. None: nothing plays.
    pub track: Option<(f32, f32, f32)>,
    /// The cover's colours (a soft picture and the part of it to use), and how strongly they
    /// shine behind the line.
    pub glow: Option<(TextureId, Rect, f32)>,
    /// How far up its light reaches, how thick the line is and how big the sun.
    pub lift: f32,
    pub line: f32,
    pub sun: f32,
    pub ground: Color32,
}

impl Horizon {
    pub fn at(&self, full: Rect, x: f32) -> f32 {
        let u = (x - full.center().x) / (full.width() / 2.0);
        self.y + self.sag * u * u
    }

    pub fn paint(&self, p: &Painter, full: Rect) {
        let sun = self.track.map(|(a, b, t)| {
            let x = egui::lerp(a..=b, t.clamp(0.0, 1.0));
            pos2(x, self.at(full, x))
        });
        let from = sun.unwrap_or(pos2(full.center().x, self.y));
        let x = |c: usize| full.left() + full.width() * c as f32 / COLS as f32;
        if let Some((tex, uv, k)) = self.glow.filter(|g| g.2 > 0.0) {
            const ROWS: usize = 10;
            let mut m = Mesh::with_texture(tex);
            for r in 0..=ROWS {
                let v = r as f32 / ROWS as f32;
                for c in 0..=COLS {
                    let pos = pos2(x(c), egui::lerp(self.y - self.lift..=self.at(full, x(c)) + 1.0, v));
                    let d = vec2((pos.x - from.x) / (full.width() * 0.74), (self.at(full, pos.x) - pos.y) / self.lift).length();
                    let a = k * (1.0 - smooth(0.0, 1.0, d)).powf(1.4);
                    m.vertices.push(Vertex { pos, uv: uv.lerp_inside(vec2(c as f32 / COLS as f32, v)), color: Color32::WHITE.gamma_multiply(a.clamp(0.0, 1.0)) });
                }
            }
            grid(&mut m, COLS, ROWS);
            p.add(Shape::mesh(m));
        }
        // The ground, with the light that spills over the edge worked into its own colours.
        let deep = [0.0, 10.0, 26.0, 50.0, 84.0, 130.0, 190.0];
        let spill = self.glow.map_or(0.0, |g| g.2) * 0.13;
        let mut m = Mesh::default();
        for (r, d) in deep.iter().chain([&f32::INFINITY]).enumerate() {
            for c in 0..=COLS {
                let y = if r == deep.len() { full.bottom().max(self.y + 190.0) + 1.0 } else { self.at(full, x(c)) + d };
                let far = pos2(x(c), y).distance(from) / 170.0;
                let k = spill * (1.0 - smooth(0.0, 1.0, far));
                let lit = |v: u8| (f32::from(v) + (255.0 - f32::from(v)) * k) as u8;
                m.colored_vertex(pos2(x(c), y), Color32::from_rgb(lit(self.ground.r()), lit(self.ground.g()), lit(self.ground.b())));
            }
        }
        grid(&mut m, COLS, deep.len());
        p.add(Shape::mesh(m));
        // The line: bright up to the sun, faint past it, gone at both ends.
        let px = 1.0 / p.ctx().pixels_per_point();
        let mut m = Mesh::default();
        for (d, k) in [(-self.line / 2.0 - px, 0.0), (-self.line / 2.0, 1.0), (self.line / 2.0, 1.0), (self.line / 2.0 + px, 0.0)] {
            for c in 0..=COLS {
                let ends = smooth(0.0, 0.07, c as f32 / COLS as f32) * (1.0 - smooth(0.93, 1.0, c as f32 / COLS as f32));
                let a = match sun {
                    Some(s) if x(c) <= s.x => egui::lerp(0.35..=1.0, (x(c) - full.left()) / (s.x - full.left()).max(1.0)),
                    Some(_) => 0.24,
                    None => 0.55 * (1.0 - (x(c) - full.center().x).abs() / full.width() * 1.6).max(0.0),
                };
                m.colored_vertex(pos2(x(c), self.at(full, x(c)) + d), Color32::from_rgb(244, 245, 248).gamma_multiply(a * ends * k));
            }
        }
        grid(&mut m, COLS, 3);
        p.add(Shape::mesh(m));
        if let Some(s) = sun {
            halo(p, s, self.sun * 7.0, 0.9);
            p.circle_filled(s, self.sun, Color32::WHITE);
        }
    }
}

/// A cover's own colours without its picture: a few of its points, for something large to
/// stretch over itself.
pub fn colours(uv: Rect) -> Rect {
    Rect::from_center_size(uv.center(), uv.size() * 0.025)
}

/// A round light: the sun on the line, the pool under the current tab, behind the play disc.
pub fn halo(p: &Painter, at: Pos2, r: f32, k: f32) {
    pool(p, at, Vec2::splat(r), k);
}

/// [`halo`], wider than it is tall.
pub fn pool(p: &Painter, at: Pos2, r: Vec2, k: f32) {
    const N: usize = 32;
    const RINGS: usize = 6;
    if k <= 0.0 {
        return;
    }
    let mut m = Mesh::default();
    for q in 0..=RINGS {
        let t = q as f32 / RINGS as f32;
        for i in 0..=N {
            let out = Vec2::angled(i as f32 / N as f32 * std::f32::consts::TAU);
            m.colored_vertex(at + out * r * t, light(k * (1.0 - t).powi(3)));
        }
    }
    grid(&mut m, N, RINGS);
    p.add(Shape::mesh(m));
}

/// The play disc, lit from the upper left.
pub fn disc(p: &Painter, at: Pos2, r: f32) {
    const N: u32 = 64;
    let (bright, dark) = (Color32::WHITE, Color32::from_rgb(0xc9, 0xcd, 0xd6));
    let px = 0.7 / p.ctx().pixels_per_point();
    let mut m = Mesh::default();
    let tone = |out: Vec2| {
        let k = 0.5 - 0.5 * out.dot(vec2(-0.55, -0.83));
        crate::theme::lerp_color(bright, dark, k * k)
    };
    m.colored_vertex(at, tone(Vec2::ZERO));
    for i in 0..N {
        let out = Vec2::angled(i as f32 / N as f32 * std::f32::consts::TAU);
        m.colored_vertex(at + out * (r - px), tone(out));
        m.colored_vertex(at + out * (r + px), Color32::TRANSPARENT);
    }
    for i in 0..N {
        let (a, b) = (1 + 2 * i, 1 + 2 * ((i + 1) % N));
        m.indices.extend([0, a, b, a, a + 1, b, b, a + 1, b + 1]);
    }
    p.add(Shape::mesh(m));
}

/// A cover that melts into what is under it. The shade at its top and the melt are its vertices'
/// colours, so it is one layer.
#[derive(Clone, Copy)]
pub struct Sky {
    pub tex: TextureId,
    pub uv: Rect,
    pub rect: Rect,
    /// How bright the picture is drawn, and how solid.
    pub tint: f32,
    pub solid: f32,
    /// Solid down to the first, gone at the second.
    pub melt: (f32, f32),
    /// How dark the top is under the status bar, and how far down that goes.
    pub shade: (f32, f32),
    /// The shadow that crosses it as the song changes: where its edge is, which side of that
    /// is lit (1 the right, -1 the left, 0 no shadow) and how wide the dark is.
    pub edge: (f32, f32, f32),
}

pub fn sky(p: &Painter, s: Sky) {
    const ROWS: usize = 24;
    let mut m = Mesh::with_texture(s.tex);
    for r in 0..=ROWS {
        for c in 0..=COLS {
            let at = vec2(c as f32 / COLS as f32, r as f32 / ROWS as f32);
            let (pos, uv) = (s.rect.lerp_inside(at), s.uv.lerp_inside(at));
            let a = s.solid * (1.0 - smooth(s.melt.0, s.melt.1, pos.y));
            let lit = s.tint * (1.0 - s.shade.0 * (1.0 - smooth(0.0, s.shade.1, pos.y - s.rect.top())));
            let past = (pos.x - s.edge.0) * s.edge.1;
            let lit = if s.edge.1 == 0.0 { lit } else { lit * smooth(0.0, s.edge.2, past) };
            let v = (lit * a * 255.0) as u8;
            m.vertices.push(Vertex { pos, uv, color: Color32::from_rgba_premultiplied(v, v, v, (a * 255.0) as u8) });
        }
    }
    grid(&mut m, COLS, ROWS);
    // Each cover ends at the edge: two of them melting over each other would be a dark stripe.
    let side = match s.edge.1 {
        0.0 => p.clip_rect(),
        k if k > 0.0 => p.clip_rect().with_min_x(s.edge.0),
        _ => p.clip_rect().with_max_x(s.edge.0),
    };
    p.with_clip_rect(side).add(Shape::mesh(m));
}

/// How bright the cover's blur may be under a title so that white text keeps 4.5 to 1 on it.
/// `brightness` is `Art::brightness`: a dark sleeve keeps its glow, a cream one is turned down.
pub fn under(brightness: f32) -> f32 {
    egui::lerp(0.56..=0.30, brightness.clamp(0.0, 1.0))
}

/// A picture stretched over `rect`: the cover's blur.
pub fn blur(p: &Painter, tex: TextureId, rect: Rect, tint: Color32) {
    p.image(tex, rect, WHOLE, tint);
}
