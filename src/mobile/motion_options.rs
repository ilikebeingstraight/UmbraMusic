//! Phone gestures and the same clock that moves the player, sheets and tabs.

use egui::{Align, Id, Rect, Stroke, pos2, vec2};

use super::super::App;
use super::look::Role;
use super::motion::{Feel, Level};
use super::parts::{M, Pen};
use super::{effects, haptic, listening, settings, sheets};
use crate::platform::{self, Haptic, Power};
use crate::theme;

fn paused(no_animations: bool, power: Power) -> Option<&'static str> {
    if no_animations {
        Some(tr!("phone-play-motion-system"))
    } else if power.saver || power.hot {
        Some(tr!("phone-play-motion-power"))
    } else {
        None
    }
}

pub(super) fn pause_reason() -> Option<&'static str> {
    let phone = platform::get();
    paused(phone.no_animations(), phone.power())
}

/// A pending question can cover the player even before it owns the shared dialog.
pub(super) fn blocked(app: &App) -> bool {
    app.dialog.is_some() || app.mobile.end_jam.is_some() || sheets::active(app)
}

pub(super) fn decorative(app: &App) -> bool {
    level(app) > Level::Calm && !theme::anim_off() && pause_reason().is_none()
}

/// Keep the last speed when motion is turned off on the phone.
pub fn speed(app: &App) -> f32 {
    if level(app) == Level::Still || pause_reason().is_some() { theme::ANIM_OFF } else { app.anim_speed }
}

fn level(app: &App) -> Level {
    if app.anim_speed >= theme::ANIM_OFF { Level::Still } else { app.mobile.prefs.motion }
}

fn pick(app: &mut App, level: Level) {
    app.mobile.prefs.motion = level;
    // A settings file from the PC can have Off in the speed itself.
    if level != Level::Still && app.anim_speed >= theme::ANIM_OFF {
        app.anim_speed = 1.0;
    }
}

fn label(level: Level) -> &'static str {
    match level {
        Level::Still => tr!("ui-off"),
        Level::Calm => tr!("phone-play-motion-calm"),
        Level::Normal => tr!("phone-play-motion-normal"),
        Level::Full => tr!("phone-play-motion-full"),
    }
}

fn description(level: Level) -> &'static str {
    match level {
        Level::Still => tr!("phone-play-motion-still-why"),
        Level::Calm => tr!("phone-play-motion-calm-why"),
        Level::Normal => tr!("phone-play-motion-normal-why"),
        Level::Full => tr!("phone-play-motion-full-why"),
    }
}

/// How much moves, by itself: for the simple page.
pub(super) fn easy(app: &mut App, pen: &mut Pen, y: f32, id: Id) -> f32 {
    let w = pen.wide() - 2.0 * M;
    let y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Row, tr!("simple-movement"), pen.look.ink, w, 3) + 5.0;
    let mut current = level(app);
    let why = pause_reason().unwrap_or_else(|| description(current));
    let y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, why, pen.look.ink3, w, 6) + 12.0;
    let y = effects::choose(pen, y, id, &mut current, &Level::ALL, label);
    if current != level(app) {
        pick(app, current);
    }
    y + 26.0
}

/// Travel once per tap. Changing the speed or feel midway also changes this spring.
fn preview(pen: &mut Pen, y: f32, id: Id) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 86.0));
    if !pen.sees(rect) {
        return rect.bottom();
    }
    let l = pen.look.clone();
    let tap = pen.tap(id, rect);
    let ctx = pen.ui.ctx().clone();
    let mut right = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
    if tap.tapped {
        right = !right;
        ctx.data_mut(|d| d.insert_temp(id, right));
        haptic::play(Haptic::Step);
    }
    let t = pen.touch.glide(&ctx, id.with("dot"), if right { 1.0 } else { 0.0 }, Feel::LINE);
    pen.raised(rect, 24.0, tap.press);
    pen.write(pos2(rect.center().x, y + 24.0), Align::Center, Role::Body, tr!("phone-play-motion-try"), l.ink2, rect.width() - 24.0);
    let at = |t: f32| pos2(rect.left() + 34.0 + t * (rect.width() - 68.0), y + 62.0 - 40.0 * t * (1.0 - t));
    let p = pen.ui.painter();
    let line = (0..=32).map(|i| at(i as f32 / 32.0)).collect();
    p.add(egui::Shape::line(line, Stroke::new(1.5, l.ink3)));
    p.circle_filled(at(t), 8.0 + tap.press * 2.0, l.ink);
    rect.bottom()
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-motion-options");
    let mut current = level(app);
    let y = effects::choose(pen, y, id.with("level"), &mut current, &Level::ALL, label) + 12.0;
    if current != level(app) {
        pick(app, current);
    }
    let paused = pause_reason();
    let why = paused.unwrap_or_else(|| description(current));
    let mut y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, why, pen.look.ink3, pen.wide() - 2.0 * M, usize::MAX) + 18.0;
    if current != Level::Still {
        if paused.is_none() {
            y = preview(pen, y, id.with("preview")) + 16.0;
        }
        let (min, max, step) = theme::ANIM_SPEED_RANGE;
        let v = app.anim_speed;
        let (end, delta) = listening::adjust(pen, y, id.with("speed"), tr!("settings-animation-speed"), &format!("{:.0}%", v * 100.0), v > min, v < max);
        if delta != 0 {
            app.anim_speed = (v + step * delta as f32).clamp(min, max);
        }
        let (end, tapped) = settings::toggle(pen, end, id.with("scroll"), tr!("settings-smooth-scrolling"), tr!("phone-play-motion-glide"), app.smooth_scroll);
        if tapped {
            app.smooth_scroll = !app.smooth_scroll;
        }
        let (end, tapped) = settings::toggle(pen, end, id.with("stretch"), tr!("phone-play-motion-stretch"), tr!("phone-play-motion-stretch-why"), app.rubber_band);
        if tapped {
            app.rubber_band = !app.rubber_band;
        }
        y = end;
    }
    let (end, tapped) = settings::toggle(pen, y, id.with("haptics"), tr!("phone-play-motion-haptics"), tr!("phone-play-motion-haptics-why"), app.mobile.prefs.haptics);
    if tapped {
        app.mobile.prefs.haptics = !app.mobile.prefs.haptics;
        if app.mobile.prefs.haptics {
            haptic::set(true);
            haptic::play(Haptic::On);
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_and_power_overrides_pause_motion_without_replacing_preferences() {
        assert!(paused(false, Power::default()).is_none());
        assert!(paused(true, Power::default()).is_some());
        assert!(paused(false, Power { saver: true, hot: false }).is_some());
        assert!(paused(false, Power { saver: false, hot: true }).is_some());
        let mut app = App::for_tests();
        app.mobile.end_jam = Some(("ABC234".into(), true));
        assert!(blocked(&app));
        app.mobile.end_jam = None;
        app.backup_prompt = super::super::super::BackupPrompt::Open;
        app.backup_stream = false;
        assert!(blocked(&app));
    }

    #[test]
    fn disabling_motion_preserves_speed_and_gesture_choices() {
        let mut app = App::for_tests();
        app.anim_speed = 2.25;
        app.smooth_scroll = false;
        app.rubber_band = true;
        pick(&mut app, Level::Still);
        assert_eq!(speed(&app), theme::ANIM_OFF);
        pick(&mut app, Level::Full);
        assert_eq!(speed(&app), 2.25);
        assert!(!app.smooth_scroll && app.rubber_band);
    }

    #[test]
    fn motion_can_be_restored_after_importing_off_from_the_pc() {
        let mut app = App::for_tests();
        app.anim_speed = theme::ANIM_OFF;
        assert_eq!(level(&app), Level::Still);
        pick(&mut app, Level::Calm);
        assert_eq!((level(&app), speed(&app)), (Level::Calm, 1.0));
    }
}
