//! How much moves on the phone.

/// The setting, from nothing to all of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Still,
    Calm,
    #[default]
    Normal,
    Full,
}

impl Level {
    pub const ALL: [Self; 4] = [Self::Still, Self::Calm, Self::Normal, Self::Full];

    /// As it's saved.
    pub fn key(self) -> &'static str {
        match self {
            Self::Still => "still",
            Self::Calm => "calm",
            Self::Normal => "normal",
            Self::Full => "full",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.key() == key)
    }
}

/// A spring in closed form: right at any frame rate, and it keeps its speed when it's sent
/// somewhere else halfway.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
}

/// Damping and stiffness, mass 1, as Material writes them.
#[derive(Clone, Copy)]
pub struct Feel(pub f32, pub f32);

impl Feel {
    /// The line between its stops, and sheets.
    pub const LINE: Self = Self(0.88, 625.0);
    /// Chips, tabs, a press.
    pub const QUICK: Self = Self(0.9, 1400.0);
    /// The shadow over a cover that goes.
    pub const PASS: Self = Self(0.92, 520.0);
    /// The two halves of the play sign, and the heart filling.
    pub const MARK: Self = Self(0.72, 1150.0);
    /// Slow light.
    pub const SOFT: Self = Self(1.0, 60.0);
}

impl Spring {
    pub fn step(&mut self, to: f32, Feel(z, k): Feel, dt: f32) {
        let (w, d, dt) = (k.sqrt(), self.x - to, dt.clamp(0.0, 0.1));
        let e = (-z.min(1.0) * w * dt).exp();
        let (x, v) = if z < 0.999 {
            let wd = w * (1.0 - z * z).sqrt();
            let b = (self.v + z * w * d) / wd;
            let (s, c) = (wd * dt).sin_cos();
            let x = e * (d * c + b * s);
            (x, e * (wd * (b * c - d * s)) - z * w * x)
        } else {
            let b = self.v + w * d;
            (e * (d + b * dt), e * (b - w * (d + b * dt)))
        };
        (self.x, self.v) = (to + x, v);
    }

    /// `px`: half a pixel in this spring's units. Lands when it's that close and slow.
    pub fn rest(&mut self, to: f32, px: f32) -> bool {
        let done = (self.x - to).abs() < px && self.v.abs() < px * 20.0;
        if done {
            (self.x, self.v) = (to, 0.0);
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_moves_keep_time_even_when_reversed() {
        for feel in [Feel::LINE, Feel::PASS, Feel::MARK, Feel::QUICK] {
            let at = |hz: usize| {
                let mut s = Spring::default();
                let mut path = Vec::new();
                for goal in [1.0, 0.0, 1.0, 1.0, 1.0] {
                    for _ in 0..hz / 10 {
                        s.step(goal, feel, 1.0 / hz as f32);
                    }
                    path.push(s.x);
                }
                path
            };
            let path = at(60);
            assert!(path[1] < path[0] && (path[4] - 1.0).abs() < 0.01);
            for (slow, fast) in path.into_iter().zip(at(120)) {
                assert!((slow - fast).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn a_spring_ends_where_it_was_sent_at_any_frame_rate() {
        for feel in [Feel::LINE, Feel::QUICK, Feel::SOFT] {
            for hz in [24.0, 60.0, 120.0] {
                let mut s = Spring { x: 0.0, v: 3.0 };
                let frames = (1..).find(|_| {
                    s.step(1.0, feel, 1.0 / hz);
                    s.rest(1.0, 0.001)
                });
                assert!(frames.is_some_and(|n| n as f32 / hz < 2.0), "{hz}: {frames:?}");
                assert_eq!((s.x, s.v), (1.0, 0.0));
            }
        }
    }
}
