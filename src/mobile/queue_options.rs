//! Continue a listening session, and choose what shuffle can bring in.

use egui::{Id, pos2};

use super::super::{Action, App, widgets};
use super::parts::{M, Pen};
use super::settings::toggle;
use crate::model::{Target, Track};

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-queue-options");
    let y = pen.heading(y, id, tr!("phone-play-queue-continue"), None, None).0 - 4.0;
    let (y, resume) = toggle(pen, y, id.with("resume"), tr!("phone-play-queue-resume"), tr!("phone-play-queue-resume-desc"), app.resume_on_open);
    if resume {
        app.resume_on_open = !app.resume_on_open;
    }
    let (y, pickup) = toggle(pen, y, id.with("pickup"), tr!("phone-play-queue-pickup"), tr!("phone-play-queue-pickup-desc"), app.pick_up_queue);
    if pickup {
        app.pick_up_queue = !app.pick_up_queue;
    }
    let y = pen.heading(y + 20.0, id.with("shuffle"), tr!("ui-shuffle"), None, None).0 - 4.0;
    let (y, unplayed) = toggle(pen, y, id.with("unplayed"), tr!("phone-play-queue-unplayed"), tr!("settings-shuffle-unplayed-albums-desc"), app.shuffle_unplayed_albums);
    if unplayed {
        app.shuffle_unplayed_albums = !app.shuffle_unplayed_albums;
    }
    let (y, smart) = toggle(pen, y, id.with("smart"), tr!("settings-smart-shuffle"), tr!("settings-smart-shuffle-desc"), app.smart_shuffle);
    if smart {
        app.smart_shuffle = !app.smart_shuffle;
        if app.smart_shuffle {
            app.smart_mix();
        } else {
            app.queue.drop_mixed();
        }
    }
    y
}

pub fn resume(pen: &mut Pen, y: f32, key: Id, target: &Target, tracks: &[Track], at: Option<usize>) -> f32 {
    let Some(i) = at.filter(|&i| i > 0 && i < tracks.len() && widgets::active_state(pen.ui, target).is_none()) else { return y };
    let label = tr!("ui-resume");
    let (go, width) = pen.pill(key.with("resume"), pen.left + M, y, label, false);
    let x = pen.left + M + width + 14.0;
    pen.write(pos2(x, y + 24.0), egui::Align::Min, super::look::Role::Body, &tracks[i].title, pen.look.ink2, pen.right - x - M);
    if go {
        pen.acts.push(Action::Play(tracks.to_vec(), i));
    }
    y + 62.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{listening, nav};

    #[test]
    fn paused_session_options_survive_screen_off_and_back() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let size = [360.0, 640.0];
        app.settings_open = true;
        listening::open(&mut app, listening::Page::Queue);
        for i in 1..=16 {
            app.frame(size, i as f64 / 30.0);
        }
        let was = app.resume_on_open;
        let pos = pos2(110.0, crate::platform::get().insets().top + 145.0);
        for (t, pressed) in [(0.6, true), (0.65, false)] {
            let press = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, t, vec![egui::Event::PointerMoved(pos), press]);
        }
        app.screen_off(1.0, |_| {});
        app.frame(size, 2.0);
        assert_ne!(was, app.resume_on_open);
        assert!(nav::back(&mut app, &ctx) && !listening::active(&app) && app.settings_open);
    }
}
