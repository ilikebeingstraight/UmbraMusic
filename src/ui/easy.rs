//! The easy choices: one plain question for what takes several settings under Advanced. The
//! PC's and the phone's simple pages ask the same ones.

use super::App;
use super::lyric_prefs::TEXT_SCALE;
use crate::audio::{Normalize, eq};
use crate::theme;

/// How music sounds, as one of the equalizer's presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Plain,
    Bass,
    Voices,
    Bright,
    Quiet,
    /// Any other curve, made or picked in the equalizer.
    Own,
}

impl Tone {
    /// What there is to pick; `Own` only shows while it's so.
    pub(crate) const ALL: [Self; 5] = [Self::Plain, Self::Bass, Self::Voices, Self::Bright, Self::Quiet];

    fn preset(self) -> Option<&'static str> {
        match self {
            Self::Bass => Some("Bass boost"),
            Self::Voices => Some("Vocal"),
            Self::Bright => Some("Treble boost"),
            Self::Quiet => Some("Late night"),
            Self::Plain | Self::Own => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Plain => crate::tr!("simple-tone-plain"),
            Self::Bass => crate::tr!("simple-tone-bass"),
            Self::Voices => crate::tr!("simple-tone-voices"),
            Self::Bright => crate::tr!("simple-tone-bright"),
            Self::Quiet => crate::tr!("simple-tone-quiet"),
            Self::Own => crate::tr!("simple-tone-own"),
        }
    }

    pub(crate) fn of(app: &App) -> Self {
        if !app.eq_on || eq::preset_name(&app.eq_gains) == Some("Flat") {
            return Self::Plain;
        }
        let name = eq::preset_name(&app.eq_gains);
        Self::ALL.into_iter().find(|t| t.preset().is_some() && t.preset() == name).unwrap_or(Self::Own)
    }

    /// Normal only switches the equalizer off: a curve of one's own is still there under Advanced.
    pub(crate) fn pick(self, app: &mut App) {
        match self.preset().and_then(|name| eq::PRESETS.iter().find(|(n, _)| *n == name)) {
            Some((_, gains)) => {
                app.eq_gains = *gains;
                app.eq_on = true;
            }
            None if self == Self::Plain => app.eq_on = false,
            None => {}
        }
        app.set_eq();
    }
}

/// What's heard between two songs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Between {
    Pause,
    Gapless,
    Blend,
}

impl Between {
    pub(crate) const ALL: [Self; 3] = [Self::Pause, Self::Gapless, Self::Blend];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Pause => crate::tr!("simple-between-pause"),
            Self::Gapless => crate::tr!("simple-between-none"),
            Self::Blend => crate::tr!("simple-between-blend"),
        }
    }

    pub(crate) fn of(app: &App) -> Self {
        if app.crossfade {
            Self::Blend
        } else if app.gapless {
            Self::Gapless
        } else {
            Self::Pause
        }
    }

    pub(crate) fn pick(self, app: &mut App) {
        app.crossfade = self == Self::Blend;
        if self != Self::Blend {
            app.gapless = self == Self::Gapless;
            app.set_gapless();
        }
        app.set_crossfade();
    }
}

/// The size of the lyrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Size {
    Small,
    Normal,
    Large,
    Huge,
}

impl Size {
    pub(crate) const ALL: [Self; 4] = [Self::Small, Self::Normal, Self::Large, Self::Huge];

    fn scale(self) -> f32 {
        match self {
            Self::Small => 0.8,
            Self::Normal => 1.0,
            Self::Large => 1.3,
            Self::Huge => 1.6,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Small => crate::tr!("simple-size-small"),
            Self::Normal => crate::tr!("simple-size-normal"),
            Self::Large => crate::tr!("simple-size-large"),
            Self::Huge => crate::tr!("simple-size-huge"),
        }
    }

    /// The nearest one: Advanced goes in finer steps.
    pub(crate) fn of(app: &App) -> Self {
        let off = |s: &Self| (s.scale() - app.lyric_prefs.text_scale).abs();
        Self::ALL.into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(Self::Normal)
    }

    pub(crate) fn pick(self, app: &mut App) {
        app.lyric_prefs.text_scale = self.scale().clamp(TEXT_SCALE.0, TEXT_SCALE.1);
    }
}

/// How much moves on the PC's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Movement {
    None,
    Calm,
    Lively,
}

impl Movement {
    pub(crate) const ALL: [Self; 3] = [Self::None, Self::Calm, Self::Lively];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::None => crate::tr!("simple-movement-none"),
            Self::Calm => crate::tr!("simple-movement-calm"),
            Self::Lively => crate::tr!("simple-movement-lively"),
        }
    }

    pub(crate) fn of(app: &App) -> Self {
        if app.anim_speed >= theme::ANIM_OFF {
            Self::None
        } else if app.reactive_bg {
            Self::Lively
        } else {
            Self::Calm
        }
    }

    pub(crate) fn pick(self, app: &mut App) {
        app.anim_bg = self != Self::None;
        app.reactive_bg = self == Self::Lively;
        if self == Self::None {
            app.visualizer = false;
            app.anim_speed = theme::ANIM_OFF;
        } else if app.anim_speed >= theme::ANIM_OFF {
            app.anim_speed = 1.0;
        }
    }
}

/// Songs brought to one volume, or as they are. A level picked under Advanced stays.
pub(crate) fn same_volume(app: &App) -> bool {
    app.normalize != Normalize::Off
}

pub(crate) fn set_same_volume(app: &mut App, on: bool) {
    if on != same_volume(app) {
        app.normalize = if on { Normalize::Normal } else { Normalize::Off };
        app.audio.set_normalize(app.normalize);
    }
}

/// How far the lyrics are moved, in words: Normal, 0.2 s earlier.
pub(crate) fn timing(app: &App) -> String {
    let by = app.lyric_prefs.global_offset;
    let secs = format!("{:.1}", by.abs());
    if by.abs() < 0.05 {
        crate::tr!("simple-timing-fits").to_owned()
    } else if by > 0.0 {
        crate::tr!("simple-timing-later", secs = secs)
    } else {
        crate::tr!("simple-timing-earlier", secs = secs)
    }
}

/// One step later (+) or earlier (-).
pub(crate) fn move_lyrics(app: &mut App, steps: i32) {
    let by = &mut app.lyric_prefs.global_offset;
    *by = ((*by * 10.0).round() + steps as f32).clamp(-50.0, 50.0) / 10.0;
}
