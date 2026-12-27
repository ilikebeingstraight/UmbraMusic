//! The settings most people want, in plain words, with one easy choice (`easy`) for what takes
//! several of them under Advanced. Everything is there; a link at the end leads to it.

use egui::{Align, Id, pos2};

use super::super::easy::{self, Between, Size, Tone};
use super::super::lists::LIKED_MUSIC;
use super::super::{App, START_PAGES};
use super::effects::choose;
use super::listening::{self, Page};
use super::look::Role;
use super::parts::{M, Pen};
use super::settings::{Sub, head, row, toggle};
use crate::theme::Appearance;

/// A question with a few answers: its name, what it is, and the answers.
fn ask<T: Copy + Eq>(pen: &mut Pen, y: f32, id: Id, title: &str, why: &str, now: T, all: &[T], label: fn(T) -> &'static str) -> (f32, Option<T>) {
    let w = pen.wide() - 2.0 * M;
    let y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Row, title, pen.look.ink, w, 3) + 5.0;
    let y = if why.is_empty() { y } else { y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, why, pen.look.ink3, w, 6) + 6.0 };
    let mut to = now;
    let y = choose(pen, y + 6.0, id, &mut to, all, label);
    (y + 26.0, (to != now).then_some(to))
}

/// Opens a page from here, so that the way back leads here again.
fn go(app: &mut App, to: Sub) {
    app.mobile.sub_from = Some((to, app.mobile.sub));
    app.mobile.sub = to;
}

fn link(app: &mut App, pen: &mut Pen, y: f32, id: Id, title: &str, now: &str, to: Sub) -> f32 {
    if row(pen, y, id.with(to), title, now) {
        go(app, to);
    }
    y + 56.0
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-simple").with(app.mobile.sub);
    let sub = app.mobile.sub;
    let y = head(app, pen, id, at, super::preferences::title(sub)) + 6.0;
    match sub {
        Sub::EasySound => sound(app, pen, id, y),
        Sub::EasyLyrics => lyrics(app, pen, id, y),
        Sub::EasyLook => look(app, pen, id, y),
        Sub::EasyHome => home(app, pen, id, y),
        _ => downloads(app, pen, id, y),
    }
}

fn sound(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let now = Tone::of(app);
    let own = [&Tone::ALL[..], &[Tone::Own]].concat();
    let all = if now == Tone::Own { &own[..] } else { &Tone::ALL };
    let w = pen.wide() - 2.0 * M;
    let y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Row, tr!("simple-tone"), pen.look.ink, w, 3) + 5.0;
    let mut y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("simple-tone-desc"), pen.look.ink3, w, 6) + 12.0;
    // As many to a line as fit.
    let mut x = pen.left + M;
    for &tone in all {
        let wide = pen.pill_width(tone.label());
        if x + wide > pen.right - M && x > pen.left + M {
            (x, y) = (pen.left + M, y + 58.0);
        }
        if pen.pill(id.with(tone.label()), x, y, tone.label(), tone == now).0 && tone != now {
            super::haptic::play(crate::platform::Haptic::Step);
            tone.pick(app);
        }
        x += wide + 10.0;
    }
    let y = y + 48.0 + 28.0;
    let (y, between) = ask(pen, y, id.with("between"), tr!("simple-between"), tr!("simple-between-desc"), Between::of(app), &Between::ALL, Between::label);
    if let Some(b) = between {
        b.pick(app);
    }
    let on = easy::same_volume(app);
    let (y, tapped) = toggle(pen, y - 8.0, id.with("level"), tr!("settings-volume-normalization"), tr!("simple-level-desc"), on);
    if tapped {
        easy::set_same_volume(app, !on);
    }
    let (y, tapped) = toggle(pen, y, id.with("hq"), tr!("settings-high-quality-audio"), tr!("settings-high-quality-audio-desc"), app.high_quality);
    if tapped {
        app.high_quality = !app.high_quality;
        app.backend.set_high_quality(app.high_quality);
    }
    let (y, tapped) = toggle(pen, y, id.with("auto"), tr!("settings-autoplay"), tr!("settings-autoplay-desc"), app.autoplay);
    if tapped {
        app.autoplay = !app.autoplay;
    }
    let (y, tapped) = toggle(pen, y, id.with("resume"), tr!("phone-play-queue-resume"), tr!("phone-play-queue-resume-desc"), app.resume_on_open);
    if tapped {
        app.resume_on_open = !app.resume_on_open;
    }
    link(app, pen, y + 10.0, id, tr!("simple-more"), "", Sub::Playback)
}

fn lyrics(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let (y, size) = ask(pen, y, id.with("size"), tr!("settings-text-size"), "", Size::of(app), &Size::ALL, Size::label);
    if let Some(size) = size {
        size.pick(app);
    }
    let at = app.lyric_prefs.global_offset;
    let (y, steps) = listening::adjust(pen, y - 8.0, id.with("timing"), tr!("simple-timing"), &easy::timing(app), at > -10.0, at < 10.0);
    if steps != 0 {
        easy::move_lyrics(app, steps);
    }
    let y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("simple-timing-desc"), pen.look.ink3, pen.wide() - 2.0 * M, 6) + 14.0;
    let (mut y, tapped) = toggle(pen, y, id.with("translate"), tr!("settings-translation"), tr!("settings-translation-desc"), app.show_trans);
    if tapped {
        app.show_trans = !app.show_trans;
    }
    if app.show_trans {
        if row(pen, y, id.with("into"), tr!("settings-translate-into"), &super::lyric_languages::target(app)) {
            listening::open(app, Page::TranslateInto);
        }
        y += 56.0;
    }
    let (y, tapped) = toggle(pen, y, id.with("roman"), tr!("settings-romanization"), tr!("settings-romanization-desc"), app.show_roman);
    if tapped {
        app.show_roman = !app.show_roman;
    }
    if row(pen, y + 10.0, id.with("more"), tr!("simple-more"), "") {
        listening::open(app, Page::Lyrics);
    }
    y + 66.0
}

fn look(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let (y, mode) = ask(pen, y, id.with("mode"), tr!("settings-mode"), "", app.appearance, &Appearance::ALL, Appearance::label);
    if let Some(mode) = mode {
        app.appearance = mode;
    }
    let y = super::motion_options::easy(app, pen, y, id.with("motion"));
    let y = link(app, pen, y - 8.0, id, tr!("phone-simple-colors"), "", Sub::Appearance);
    let y = link(app, pen, y, id, tr!("settings-app-icon"), "", Sub::Launcher);
    let y = listening::link(app, pen, y, Page::Text);
    listening::link(app, pen, y, Page::Background)
}

fn home(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let now = START_PAGES.iter().find(|(_, p)| *p == app.start_page).map_or(tr!("settings-home"), |(_, p)| super::home_options::label(p));
    let y = link(app, pen, y - 8.0, id, tr!("settings-open-on"), now, Sub::HomeOptions);
    let (y, tapped) = toggle(pen, y, id.with("explicit"), tr!("settings-hide-explicit-songs"), tr!("settings-hide-explicit-songs-desc"), app.hide_explicit);
    if tapped {
        app.hide_explicit = !app.hide_explicit;
        app.set_hide_explicit();
    }
    let (y, tapped) = toggle(pen, y, id.with("videos"), tr!("phone-set-content-home"), tr!("phone-set-content-home-why"), app.home_videos);
    if tapped {
        app.home_videos = !app.home_videos;
        app.set_home_videos();
    }
    let y = super::podcasts::setting(app, pen, y);
    let y = super::related::setting(app, pen, y);
    link(app, pen, y + 10.0, id, tr!("simple-more"), "", Sub::Content)
}

fn downloads(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let (y, tapped) = toggle(pen, y - 6.0, id.with("likes"), tr!("settings-download-liked"), tr!("phone-set-offline-liked"), app.download_liked);
    if tapped {
        app.keep_downloaded(LIKED_MUSIC, !app.download_liked);
    }
    let y = link(app, pen, y + 4.0, id, tr!("settings-file-format"), super::download_options::format(crate::downloads::format()), Sub::DownloadOptions);
    let y = link(app, pen, y, id, tr!("settings-download-folder"), "", Sub::DownloadFolder);
    let y = link(app, pen, y, id, tr!("settings-storage"), "", Sub::Storage);
    link(app, pen, y, id, tr!("simple-more"), "", Sub::Downloads)
}

#[cfg(test)]
mod tests {
    use super::super::super::easy::Movement;
    use super::*;
    use crate::audio::Normalize;

    #[test]
    fn each_easy_choice_is_the_one_that_shows_after_it() {
        let mut app = App::for_tests();
        for t in Tone::ALL {
            t.pick(&mut app);
            assert_eq!(Tone::of(&app), t);
        }
        for b in Between::ALL {
            b.pick(&mut app);
            assert_eq!(Between::of(&app), b);
        }
        for s in Size::ALL {
            s.pick(&mut app);
            assert_eq!(Size::of(&app), s);
        }
        for m in Movement::ALL {
            m.pick(&mut app);
            assert_eq!(Movement::of(&app), m);
        }
        for on in [false, true] {
            easy::set_same_volume(&mut app, on);
            assert_eq!(easy::same_volume(&app), on);
        }
    }

    #[test]
    fn what_was_set_under_advanced_is_kept() {
        let mut app = App::for_tests();
        app.eq_on = true;
        app.eq_gains = [1.0; 10];
        assert_eq!(Tone::of(&app), Tone::Own);
        Tone::Plain.pick(&mut app);
        assert!(!app.eq_on && app.eq_gains == [1.0; 10], "the curve is still there");
        app.normalize = Normalize::Quiet;
        easy::set_same_volume(&mut app, true);
        assert_eq!(app.normalize, Normalize::Quiet);
        app.lyric_prefs.global_offset = -0.1;
        easy::move_lyrics(&mut app, 1);
        assert_eq!(easy::timing(&app), tr!("simple-timing-fits"));
    }

    #[test]
    fn the_way_back_leads_where_a_page_was_opened() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        app.settings_open = true;
        app.mobile.sub = Sub::EasySound;
        go(&mut app, Sub::Playback);
        assert!(super::super::preferences::back(&mut app, &ctx));
        assert_eq!(app.mobile.sub, Sub::EasySound);
        assert!(super::super::preferences::back(&mut app, &ctx));
        assert_eq!(app.mobile.sub, Sub::None);
        // The same page under Advanced has its own way.
        app.mobile.sub = Sub::Playback;
        assert!(super::super::preferences::back(&mut app, &ctx));
        assert_eq!(app.mobile.sub, Sub::Advanced);
    }
}
