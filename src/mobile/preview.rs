//! A tap auditions the hook without replacing the queue. The audio thread resumes the
//! original song unless it was paused meanwhile. Closing the sheet also cancels a late stream.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::super::App;
use super::menu::Part;
use super::pace::{Need, need};
use super::{listening, motion_options};
use crate::audio::AudioCmd;
use crate::backend::Req;
use crate::model::Track;

pub struct Preview {
    song: String,
    seq: u64,
    asked: f64,
    started: bool,
}

fn remote(app: &App) -> bool {
    use crate::audio::RemoteState;
    app.destination.is_remote() || matches!(app.audio.remote_state(), RemoteState::Connecting | RemoteState::Playing)
}

pub fn label(app: &App, song: &Track) -> Option<&'static str> {
    if !crate::jam::is_video_id(&song.id) || app.current_id() == Some(&song.id) || app.jam.active() || remote(app) {
        return None;
    }
    Some(match app.mobile.preview.as_ref().filter(|p| p.song == song.id) {
        Some(p) if p.started => tr!("phone-play-preview-stop"),
        Some(_) => tr!("phone-play-preview-cancel"),
        None => tr!("phone-play-preview"),
    })
}

fn stop(app: &mut App) {
    if let Some(p) = app.mobile.preview.take()
        && app.audio.status.preview_seq.compare_exchange(p.seq, p.seq.wrapping_add(1), Ordering::AcqRel, Ordering::Acquire).is_ok()
    {
        app.audio.send(AudioCmd::EndPreview);
    }
}

pub fn toggle(app: &mut App, song: Track, now: f64) {
    if app.mobile.preview.is_some() {
        stop(app);
        return;
    }
    if label(app, &song).is_none() || covered(app) {
        return;
    }
    if app.offline {
        app.toast(tr!("nav-offline"));
        return;
    }
    let seq = app.audio.status.preview_seq.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    app.mobile.preview = Some(Preview { song: song.id.clone(), seq, asked: now, started: false });
    app.backend.request(Req::HookPreview { track: song, seq });
}

fn covered(app: &App) -> bool {
    app.window_hidden || !crate::platform::get().on_screen() || listening::active(app) || motion_options::blocked(app)
}

pub fn tick(app: &mut App, ctx: &egui::Context) {
    if app.mobile.preview.is_some() && (covered(app) || remote(app)) {
        return stop(app);
    }
    let Some(p) = &mut app.mobile.preview else { return };
    if !app.mobile.menu_open || app.mobile.menu_part != Part::Song
        || app.mobile.menu.as_ref().is_none_or(|t| t.id != p.song) || app.jam.active()
        || app.audio.status.preview_seq.load(Ordering::Acquire) != p.seq
    {
        return stop(app);
    }
    if app.audio.status.previewing.load(Ordering::Acquire) && app.audio.status.preview_playing.load(Ordering::Acquire) == p.seq {
        p.started = true;
    } else if p.started {
        stop(app);
    } else {
        let left = p.asked + 12.0 - ctx.input(|i| i.time);
        if left <= 0.0 {
            stop(app);
            app.toast(tr!("phone-play-preview-failed"));
        } else {
            // The audio thread wakes the UI at start and finish.
            need(ctx, Need::In(Duration::from_secs_f64(left)), "preview timeout");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{menu, nav};

    #[test]
    fn a_remote_output_or_a_question_cancels_the_audition() {
        use crate::destination::{Destination, Kind};
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let song = Track { id: "0123456789a".into(), ..Default::default() };
        menu::open(&mut app, &song, Part::Song);
        toggle(&mut app, song.clone(), 0.0);
        assert!(app.mobile.preview.is_some());
        app.destination = Destination::Remote { kind: Kind::Chromecast, members: vec!["receiver".into()] };
        tick(&mut app, &ctx);
        assert!(app.mobile.preview.is_none() && label(&app, &song).is_none());
        app.destination = Destination::default();
        toggle(&mut app, song.clone(), 0.1);
        assert!(app.mobile.preview.is_some());
        app.mobile.end_jam = Some(("ABC234".into(), false));
        tick(&mut app, &ctx);
        assert!(app.mobile.preview.is_none());
        toggle(&mut app, song, 0.2);
        assert!(app.mobile.preview.is_none());
    }

    #[test]
    fn unplug_forgets_the_stream_even_when_the_previous_clip_is_fading() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let song = Track { id: "0123456789a".into(), ..Default::default() };
        menu::open(&mut app, &song, Part::Song);
        toggle(&mut app, song.clone(), 0.0);
        let seq = app.mobile.preview.as_ref().unwrap().seq;
        app.audio.status.preview_playing.store(seq.wrapping_sub(1), Ordering::Release);
        app.audio.status.previewing.store(true, Ordering::Release);
        tick(&mut app, &ctx);
        assert!(!app.mobile.preview.as_ref().unwrap().started);
        app.audio.status.interrupt_preview();
        tick(&mut app, &ctx);
        assert!(app.mobile.preview.is_none());
        assert_eq!(app.audio.status.preview_seq.load(Ordering::Acquire), seq.wrapping_add(1));
        toggle(&mut app, song, 0.1);
        let next = app.mobile.preview.as_ref().unwrap().seq;
        app.audio.status.preview_playing.store(next, Ordering::Release);
        tick(&mut app, &ctx);
        assert!(app.mobile.preview.as_ref().unwrap().started);
        app.audio.status.interrupt_preview();
        tick(&mut app, &ctx);
        assert!(app.mobile.preview.is_none());
        assert_eq!(app.audio.status.preview_seq.load(Ordering::Acquire), next.wrapping_add(1));
    }

    #[test]
    fn back_invalidates_a_late_stream_without_replacing_the_queue() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let song = Track { id: "0123456789a".into(), ..Default::default() };
        menu::open(&mut app, &song, Part::Song);
        toggle(&mut app, song, 0.0);
        let seq = app.mobile.preview.as_ref().unwrap().seq;
        assert!(app.asked().iter().any(|r| matches!(r, Req::HookPreview { seq: s, .. } if *s == seq)));
        assert!(nav::back(&mut app, &ctx));
        tick(&mut app, &ctx);
        assert!(app.mobile.preview.is_none() && app.queue.entries.is_empty());
        assert_ne!(seq, app.audio.status.preview_seq.load(Ordering::Relaxed));
    }
}
