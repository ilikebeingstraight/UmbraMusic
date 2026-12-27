//! A room keeps playing while the listener browses. Leaving a page never ends a jam.

use std::sync::Arc;

use egui::{Align, Color32, Context, Galley, Id, Rect, pos2, vec2};

use super::super::{Action, App, Page, jam};
use super::look::{self, Role};
use super::parts::{Icon, M, Pen};
use super::{jam_join, jam_queue, listeners, settings, sheets};
use crate::platform;
use crate::theme::icon;

pub(super) fn ready(room: &jam::Session) -> bool {
    room.active() && room.welcomed && !room.reconnecting
}

/// Never elide the last letters of a code. Remove the spaces before shrinking it.
fn code_line(ctx: &Context, role: Role, text: f32, code: &str, ink: Color32, width: f32) -> Arc<Galley> {
    let style = look::typed(role, text);
    let line = |s: &str, scale: f32| {
        let mut font = style.font.clone();
        font.size *= scale;
        let format = egui::TextFormat { extra_letter_spacing: style.track * scale, ..egui::TextFormat::simple(font, ink) };
        ctx.fonts_mut(|f| f.layout_job(egui::text::LayoutJob::single_section(s.to_owned(), format)))
    };
    if role == Role::Page {
        let spaced = code.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
        let full = line(&spaced, 1.0);
        if full.size().x <= width {
            return full;
        }
    }
    let mut g = line(code, 1.0);
    let mut scale = 1.0;
    while g.size().x > width && scale > 0.1 {
        scale *= (width.max(1.0) / g.size().x).min(0.98);
        g = line(code, scale);
    }
    g
}

pub fn entry(app: &App, pen: &mut Pen, y: f32) -> f32 {
    let on = app.jam.active();
    let tapped = super::library::fixed(pen, y, Id::unique("m-jam-link"), tr!("nav-listen-together"), app.jam.code().unwrap_or_default(), |pen, at| {
        pen.draw_icon(at, Icon::Glyph(icon::USERS), 23.0, if on { look::ON } else { pen.look.ink });
    });
    if tapped {
        pen.acts.push(Action::Go(Page::Jam));
    }
    y + super::library::ROW
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-jam");
    let y = settings::head(app, pen, id, at, tr!("nav-listen-together"));
    let Some(conn) = app.jam.conn.as_ref() else { return jam_join::draw(app, pen, y) };
    let code = conn.code.clone();
    let host = app.jam.is_host();
    let status = if app.jam.reconnecting {
        tr!("jam-reconnecting")
    } else if !app.jam.welcomed {
        tr!("jam-connecting")
    } else if host {
        tr!("jam-share-code")
    } else {
        tr!("jam-you-joined")
    };
    let l = pen.look.clone();
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let mid = pen.left + pen.wide() / 2.0;
    let card = Rect::from_min_size(pos2(x, y), vec2(w, 124.0));
    pen.raised(card, 28.0, 0.3);
    let shown = code_line(pen.ui.ctx(), Role::Page, l.text, &code, l.ink, w - 24.0);
    pen.ui.painter().galley(pos2(mid, y + 42.0) - shown.size() * 0.5, shown, l.ink);
    pen.lines(pos2(mid, y + 76.0), Align::Center, Role::Body, status, l.ink2, w - 24.0, 2);
    let mut y = card.bottom() + 14.0;
    let live = ready(&app.jam);
    if live {
        let (share, width) = pen.pill(id.with("share"), x, y, tr!("ui-share"), true);
        if share {
            app.share_pending = Some(tr!("phone-play-invite", code = code.as_str(), link = crate::jam::share_link(&code)));
        }
        let label = tr!("jam-copy-code");
        let next = if width + 10.0 + pen.pill_width(label) > w {
            y += 58.0;
            x
        } else { x + width + 10.0 };
        if pen.pill(id.with("copy"), next, y, label, false).0 {
            platform::get().copy_sensitive(&code);
            if !platform::PHONE {
                app.toast(tr!("jam-code-copied"));
            }
        }
        y = listeners::draw(app, pen, y + 68.0);
        y = jam_queue::draw(app, pen, y + 18.0);
    }
    let label = if !app.jam.welcomed { tr!("ui-cancel") } else if live && host { tr!("jam-end-button") } else { tr!("jam-leave-button") };
    if pen.pill(id.with(("leave", live, host, &code)), x, y + 12.0, label, false).0 {
        if live {
            app.mobile.end_jam = Some((code, host));
        } else {
            app.mobile.end_jam = None;
            jam::leave(app);
        }
    }
    y + 70.0
}

pub fn confirm(app: &mut App, pen: &mut Pen) {
    let Some((code, host)) = &app.mobile.end_jam else { return };
    if !ready(&app.jam) || app.jam.code() != Some(code.as_str()) || app.jam.is_host() != *host || app.page != Page::Jam {
        app.mobile.end_jam = None;
        return;
    }
    if sheets::active(app) || app.dialog.is_some() {
        return;
    }
    let (title, body, yes) = if *host {
        (tr!("jam-end"), tr!("jam-end-desc"), tr!("jam-end-button"))
    } else {
        (tr!("jam-leave"), tr!("jam-leave-desc"), tr!("jam-leave-button"))
    };
    if let Some(ok) = sheets::confirm(pen, Id::unique(("m-leave", code)), title, body, yes, *host) {
        app.mobile.end_jam = None;
        if ok && ready(&app.jam) {
            jam::leave(app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::nav;

    #[test]
    fn a_large_code_fits_even_with_the_widest_letters() {
        let mut app = App::for_tests();
        app.frame([360.0, 640.0], 0.02);
        for code in ["BMW8WH", "WWWWWW"] {
            for width in [360.0 / 1.3 - 2.0 * M - 24.0, 140.0] {
                let shown = code_line(&app.ctx, Role::Page, 1.3 * 1.3, code, Color32::WHITE, width);
                assert!(shown.size().x <= width && !shown.elided);
                assert_eq!(shown.rows.len(), 1);
                assert_eq!(shown.rows[0].text().replace(' ', ""), code);
            }
        }
    }

    #[test]
    fn disconnect_cancels_end_and_leaves_only_local_exit() {
        let mut app = App::for_tests();
        let (conn, mut commands) = crate::jam::Jam::test_connection();
        app.go(Page::Jam);
        app.jam.conn = Some(conn);
        app.jam.welcomed = true;
        app.jam.you = "host".into();
        app.jam.host = "host".into();
        app.mobile.end_jam = Some(("ABC234".into(), true));
        let size = [360.0, 640.0];
        app.frame(size, 0.02);
        app.jam.reconnecting = true;
        for i in 1..=60 {
            app.frame(size, i as f64 / 30.0);
        }
        assert!(app.jam.active() && app.mobile.end_jam.is_none());
        let out = app.frame(size, 2.05);
        let label = |value: &str| out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == value => Some(t.pos + t.galley.size() * 0.5),
            _ => None,
        });
        assert!(label(tr!("jam-end-button")).is_none() && label(tr!("ui-share")).is_none());
        let pos = label(tr!("jam-leave-button")).expect("Leave");
        for (now, pressed) in [(2.1, true), (2.15, false)] {
            let tap = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![egui::Event::PointerMoved(pos), tap]);
        }
        assert!(!app.jam.active());
        assert!(!commands().iter().any(|m| m["t"] == "end"));
    }

    #[test]
    fn invite_fills_the_form_and_never_joins_by_itself() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        jam::open_link(&mut app, "jmab-c234".to_owned());
        for i in 1..16 {
            app.frame([360.0, 640.0], i as f64 * 0.04);
        }
        assert_eq!(app.page, Page::Jam);
        assert_eq!(app.jam.code_input, "ABC234");
        assert!(!app.jam.active());
        assert!(nav::back(&mut app, &ctx));
        assert_eq!(app.page, Page::Home);
    }

    #[test]
    fn cancelling_end_keeps_the_room_even_after_screen_off() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let (conn, mut commands) = crate::jam::Jam::test_connection();
        app.go(Page::Jam);
        app.jam.conn = Some(conn);
        app.jam.welcomed = true;
        app.jam.you = "host".into();
        app.jam.host = "host".into();
        app.mobile.end_jam = Some(("ABC234".into(), true));
        app.frame([480.0, 1067.0], 0.02);
        app.screen_off(1.0, |_| {});
        app.frame([480.0, 1067.0], 1.02);
        assert!(nav::back(&mut app, &ctx));
        assert!(app.jam.active() && app.mobile.end_jam.is_none() && app.page == Page::Jam);
        assert!(!commands().iter().any(|m| m["t"] == "end"));
    }
}
