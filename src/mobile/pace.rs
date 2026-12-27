//! When the phone draws its next frame. Nothing else in `src/mobile` asks egui for one: a
//! paused app then draws nothing at all.

use std::time::Duration;

use egui::{Context, Id};

use super::super::App;
use crate::platform;

#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub enum Need {
    /// The very next one: a finger is down, a spring moves.
    Next,
    /// After this long.
    In(Duration),
}

/// The soonest frame asked for since the last one, what for, and whether anything moves.
type Soonest = (Duration, &'static str, bool);

/// The screen goes on at its highest rate this long after the last movement, in seconds: from
/// one line of a song to the next, and so that it doesn't change with every touch.
const REST: f64 = 5.0;

fn id() -> Id {
    Id::unique("m-pace")
}

/// The only way a phone screen asks for a frame. `why` shows in the frame log.
pub fn need(ctx: &Context, n: Need, why: &'static str) {
    let (wait, moves) = match n {
        Need::Next => (Duration::ZERO, true),
        Need::In(wait) => (wait, false),
    };
    ctx.data_mut(|d| {
        let new = match d.get_temp::<Soonest>(id()) {
            Some((soonest, what, moving)) if soonest <= wait => (soonest, what, moving || moves),
            Some((.., moving)) => (wait, why, moving || moves),
            None => (wait, why, moves),
        };
        d.insert_temp::<Soonest>(id(), new);
    });
}

/// For what moves slowly and for long, like the words of a song as they're sung: every picture
/// the screen shows, or every second one where it shows more than a hundred a second. It
/// doesn't ask the screen for more.
pub fn flow(ctx: &Context, why: &'static str) {
    need(ctx, Need::In(flowing(platform::get().hertz()).saturating_sub(super::super::pace::since_frame())), why);
}

/// From the start of one frame to the next. A little less than two pictures: a wait is never short.
fn flowing(hertz: f32) -> Duration {
    if hertz > 100.0 { Duration::from_secs_f32(2.0 / hertz * 0.94) } else { Duration::ZERO }
}

/// The last thing in `App::ui`, when every need of the frame is known; with no window, the
/// last thing in `App::logic`. The one call to `request_repaint_after`.
pub(in super::super) fn settle(app: &mut App, ctx: &Context, now: f64) {
    let asked = ctx.data_mut(|d| d.remove_temp::<Soonest>(id()));
    // Out of sight only what goes by the clock counts, not what the last screen wanted.
    let wait = if app.window_hidden {
        app.mobile.touch.cancel();
        if app.mobile.swift.take().is_some() {
            platform::get().swift(false);
        }
        app.hidden_wait(app.playing())
    } else {
        let moving = asked.is_some_and(|(.., moving)| moving) || ctx.input(|i| i.pointer.any_pressed() || (app.mobile.touch.down() && i.pointer.delta() != egui::Vec2::ZERO));
        let (tell, again) = swift(&mut app.mobile.swift, moving, now);
        if let Some(on) = tell {
            platform::get().swift(on);
        }
        [asked.map(|(wait, ..)| wait), again].into_iter().flatten().min()
    };
    if let Some(wait) = wait {
        ctx.request_repaint_after(wait);
    }
}

/// Whether the screen is to be told, and what; and when to look again. `since`: the last
/// movement, while it runs at its highest rate.
fn swift(since: &mut Option<f64>, moving: bool, now: f64) -> (Option<bool>, Option<Duration>) {
    if moving {
        return (since.replace(now).is_none().then_some(true), Some(Duration::from_secs_f64(REST)));
    }
    let Some(last) = *since else { return (None, None) };
    let left = REST - (now - last);
    if left > 0.0 {
        return (None, Some(Duration::from_secs_f64(left)));
    }
    *since = None;
    (Some(false), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_is_swift_while_something_moves_and_a_little_longer() {
        let mut since = None;
        assert_eq!(swift(&mut since, false, 1.0), (None, None), "nothing moves, nothing is said");
        assert_eq!(swift(&mut since, true, 2.0).0, Some(true));
        assert_eq!(swift(&mut since, true, 2.1).0, None, "once");
        let (tell, again) = swift(&mut since, false, 4.1);
        assert_eq!((tell, again.map(|d| d.as_secs_f64().round())), (None, Some(3.0)), "a frame when it's time");
        assert_eq!(swift(&mut since, true, 6.0).0, None, "it was still on");
        assert_eq!(swift(&mut since, false, 11.0), (Some(false), None));
        assert_eq!(swift(&mut since, false, 12.0), (None, None));
    }

    #[test]
    fn words_flow_at_a_rate_the_screen_can_keep() {
        for (screen, wanted) in [(60.0, 60.0), (90.0, 90.0), (120.0, 60.0), (144.0, 72.0), (165.0, 82.5)] {
            let gap = flowing(screen).as_secs_f32();
            // At the first picture after the wait.
            let pictures = (gap * screen).ceil().max(1.0);
            assert_eq!(screen / pictures, wanted, "{screen}");
        }
    }

    #[test]
    fn the_soonest_need_counts() {
        let ctx = Context::default();
        need(&ctx, Need::In(Duration::from_secs(1)), "clock");
        need(&ctx, Need::In(Duration::from_millis(33)), "line");
        need(&ctx, Need::In(Duration::from_millis(250)), "dock");
        assert_eq!(ctx.data(|d| d.get_temp::<Soonest>(id())), Some((Duration::from_millis(33), "line", false)));
        need(&ctx, Need::Next, "finger");
        assert_eq!(ctx.data(|d| d.get_temp::<Soonest>(id())), Some((Duration::ZERO, "finger", true)));
        need(&ctx, Need::In(Duration::ZERO), "words");
        assert!(ctx.data(|d| d.get_temp::<Soonest>(id())).is_some_and(|(.., moving)| moving), "it's still moving");
    }
}
