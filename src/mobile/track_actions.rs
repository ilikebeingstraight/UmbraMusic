//! Ratings follow the recording heard in the player, or the row that opened its sheet.

use std::time::Duration;

use egui::{Id, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

use super::super::{Action, App, ratings, vector, widgets};
use super::below;
use super::look;
use super::pace::{Need, need};
use super::parts::{Icon, Pen, Tap};
use crate::model::Track;
use crate::platform::Haptic;
use crate::theme::{self, icon};
use crate::ytm::SongRating;

/// Keep the same hold and account checks as on the PC. A scroll or a cancelled
/// touch breaks the hold, even if the pointer comes back to the heart.
fn like(pen: &mut Pen, id: Id, at: Pos2, liked: bool, tapped: bool) -> bool {
    let ctx = pen.ui.ctx();
    if pen.touch.taken || !pen.touch.taps() {
        return false;
    }
    let Some(resp) = ctx.read_response(id) else { return false };
    // egui releases the click owner before a long hold has completed.
    let down = resp.contains_pointer() && pen.ui.input(|i| i.pointer.primary_down());
    let hint = id.with("hint");
    if down || tapped || pen.ui.input(|i| i.pointer.primary_released()) {
        if !tapped && pen.touch.resting(pen.now).is_none() {
            return false;
        }
        let gesture = ratings::like_gesture(pen.ui, &resp, id, liked, None);
        if gesture.activate {
            ctx.data_mut(|d| d.remove::<f64>(hint));
            pen.touch.spent = true;
            return true;
        }
        if down && gesture.progress > 0.0 {
            let points = (0..=48).map(|i| {
                let turns = i as f32 * gesture.progress / 48.0 - 0.25;
                at + Vec2::angled(turns * std::f32::consts::TAU) * 19.0
            }).collect();
            pen.ui.painter().add(Shape::line(points, Stroke::new(2.0, look::ON)));
            need(ctx, Need::Next, "unlike");
        }
        if gesture.hint && tapped {
            ctx.data_mut(|d| d.insert_temp(hint, pen.now + 1.8));
        }
    }
    if !down && liked && let Some(until) = ctx.data(|d| d.get_temp::<f64>(hint)) && until > pen.now {
        ratings::unlike_hint(pen.ui, &resp);
        need(ctx, Need::In(Duration::from_secs_f64(until - pen.now)), "unlike hint");
    }
    false
}

pub fn heart(app: &App, pen: &mut Pen, id: Id, at: Pos2, liked: bool) -> Tap {
    let id = id.with((app.playing_id(), app.generation, liked));
    let mut tap = pen.tap(id, Rect::from_center_size(at, vec2(48.0, 48.0)));
    if !app.mobile.menu_open && app.dialog.is_none() && !super::listening::active(app) {
        tap.tapped = like(pen, id, at, liked, tap.tapped);
    } else {
        tap.tapped = false;
    }
    tap
}

fn rate_down(pen: &mut Pen, track: &Track, disliked: bool) {
    super::haptic::play(if disliked { Haptic::Off } else { Haptic::Reject });
    pen.acts.push(if disliked { Action::RemoveDislike(track.id.clone()) } else { Action::Dislike(track.clone()) });
}

pub fn dislike(app: &App, pen: &mut Pen, id: Id, at: Pos2) {
    let Some(t) = app.playing_track().filter(|_| app.rating_settings.player_button) else { return };
    let disliked = app.ratings.get(&t.id) == Some(SongRating::Dislike);
    let tap = pen.tap(id.with((&t.id, app.generation, disliked)), Rect::from_center_size(at, vec2(48.0, 48.0)));
    let color = if disliked { theme::RED } else { pen.look.ink2 };
    vector::dislike(pen.ui, at, 21.0 - tap.press * 2.0, disliked, color);
    if tap.tapped {
        rate_down(pen, t, disliked);
    }
}

pub fn quick(app: &App, pen: &mut Pen, id: Id, [heart, thumb]: [Pos2; 2], wide: f32, t: &Track) {
    let playing = app.playing_song().is(&t.id);
    let liked = if playing { app.heard_liked() } else { app.ratings.is_liked(ratings::rating_id(t), &app.liked) };
    let target = if playing { app.playing_track().unwrap_or(t) } else { t };
    let heart_id = id.with(("like", &target.id, playing.then_some(app.generation), liked));
    let mark = if liked { Icon::Loved } else { Icon::Glyph(icon::HEART) };
    let label = if liked { tr!("phone-key-liked") } else { tr!("ui-like") };
    let tapped = below::key(pen, heart_id, heart, wide, mark, label, liked);
    let open = app.mobile.menu_open && matches!(app.dialog, None | Some(super::super::Dialog::PickPlaylist { .. })) && !super::listening::active(app);
    if open && like(pen, heart_id, heart - vec2(0.0, 11.0), liked, tapped) {
        super::haptic::play(Haptic::Confirm);
        pen.acts.extend(if playing { app.heard_like_action(!liked) } else { Some(Action::Like(t.clone(), !liked)) });
    }
    let rated = if playing { &target.id[..] } else { ratings::rating_id(target) };
    let disliked = app.ratings.get(rated) == Some(SongRating::Dislike);
    let thumb_id = id.with(("thumb", rated, disliked));
    if below::key(pen, thumb_id, thumb, wide, Icon::Glyph(icon::THUMBS_DOWN), tr!("phone-key-dislike"), disliked) && open {
        rate_down(pen, &ratings::rated_track(target), disliked);
    }
}

/// After the artwork, before the words. Return where the text ends.
pub fn mark(pen: &mut Pen, t: &Track, rect: Rect) -> f32 {
    let end = rect.right() - 54.0;
    let at = pos2(end - 8.0, rect.center().y);
    if widgets::song_hidden(pen.ui.ctx(), &t.id) {
        pen.draw_icon(at, Icon::Glyph(icon::LIST_MINUS), 16.0, pen.look.ink3);
        pen.ui.set_opacity(0.6 * pen.ui.opacity());
        return end - 22.0;
    }
    let (rating, icons, dim) = ratings::row(pen.ui, t, false, false);
    if dim {
        pen.ui.set_opacity(0.6 * pen.ui.opacity());
    }
    match rating {
        Some(SongRating::Like) if icons => vector::heart(pen.ui, at, 15.0, true, look::ON),
        Some(SongRating::Dislike) if icons => vector::dislike(pen.ui, at, 15.0, true, pen.look.ink2),
        _ => return end,
    }
    end - 22.0
}

pub fn hide(app: &App, t: &Track) -> Option<(Icon, &'static str, Action)> {
    if t.id.is_empty() {
        return None;
    }
    let hidden = app.hidden_tracks.contains(&t.id);
    let glyph = if hidden { icon::LIST_PLUS } else { icon::LIST_MINUS };
    let label = if hidden { tr!("ui-unhide-song") } else { tr!("ui-hide-song") };
    Some((Icon::Glyph(glyph), label, Action::Hide(t.id.clone(), !hidden)))
}

pub fn set_hidden(app: &mut App, pen: &mut Pen, id: String, hide: bool) {
    if hide {
        if let Some(t) = app.mobile.menu.as_ref().filter(|t| t.id == id) {
            app.mobile.prefs.hidden_labels.insert(id.clone(), (t.title.clone(), t.artist_line()));
        }
        if app.undo.is_none() {
            app.toast(tr!("phone-play-rating-hidden-note"));
        }
    } else {
        app.mobile.prefs.hidden_labels.remove(&id);
    }
    super::haptic::play(Haptic::Confirm);
    pen.acts.push(Action::Hide(id, hide));
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{dock, layout, menu};
    use crate::ui::testing::Tested;
    use egui::{Event, PointerButton};

    fn song(id: &str) -> Track {
        Track { id: id.into(), title: format!("Song {id}"), duration: Some(200), ..Default::default() }
    }

    fn touch(app: &mut Tested, size: [f32; 2], time: f64, pos: Pos2, pressed: bool) {
        let click = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        app.frame_with(size, time, vec![Event::PointerMoved(pos), click]);
    }

    #[test]
    fn short_tap_and_cancel_keep_the_like_a_hold_removes_it_once() {
        let size = [360.0, 640.0];
        let mut app = App::for_tests();
        let song = song("one");
        app.logged_in = true;
        app.play_loose(vec![song.clone()], 0);
        app.set_liked(&[song], true);
        app.set_np_open(true);
        app.rating_settings.unlike_hold_ms = 1100.0;
        for i in 1..=30 {
            app.frame(size, i as f64 / 30.0);
        }
        let insets = crate::platform::get().insets();
        let p = layout::places(layout::Room { w: size[0], h: size[1], top: insets.top, bottom: insets.bottom });
        let pos = pos2(size[0] - dock::TRACK - 8.0, p.title);
        touch(&mut app, size, 1.1, pos, true);
        touch(&mut app, size, 1.2, pos, false);
        app.frame(size, 1.3);
        assert!(app.heard_liked());
        touch(&mut app, size, 1.4, pos, true);
        let taken = Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase: egui::TouchPhase::Cancel, pos, force: None };
        app.frame_with(size, 1.6, vec![taken]);
        touch(&mut app, size, 2.7, pos, false);
        app.frame(size, 2.8);
        assert!(app.heard_liked());
        touch(&mut app, size, 3.0, pos, true);
        for i in 1..=38 {
            app.frame(size, 3.0 + i as f64 / 30.0);
        }
        touch(&mut app, size, 4.3, pos, false);
        app.frame(size, 4.4);
        assert!(!app.heard_liked() && app.undo.is_some());
        app.undo();
        assert!(app.heard_liked());
    }

    #[test]
    fn hide_in_the_song_sheet_skips_the_song_without_removing_it() {
        let mut app = App::for_tests();
        let size = [480.0, 1067.0];
        let middle = song("two");
        app.play_loose(vec![song("one"), middle.clone(), song("three")], 0);
        menu::open(&mut app, &middle, menu::Part::Song);
        for i in 1..=30 {
            app.frame(size, i as f64 / 30.0);
        }
        let out = app.frame(size, 1.1);
        let pos = out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == tr!("ui-hide-song") => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        }).expect("Hide song");
        touch(&mut app, size, 1.2, pos, true);
        touch(&mut app, size, 1.3, pos, false);
        app.frame(size, 1.4);
        assert_eq!(app.mobile.prefs.hidden_labels["two"].0, middle.title);
        assert!(widgets::song_hidden(&app.ctx, &middle.id));
        app.next();
        assert_eq!(app.current_id(), Some("three"));
        assert_eq!(app.queue.entries.len(), 3);
        let (_, label, action) = hide(&app, &middle).unwrap();
        assert_eq!(label, tr!("ui-unhide-song"));
        app.apply(action);
        assert!(app.hidden_tracks.is_empty());
    }
}
