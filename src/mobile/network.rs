//! The proxy in use stays in effect until restart. Keep a test with the exact
//! settings it was run against, even when the answer comes after another edit.

use egui::{Align, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::App;
use super::look::{self, Role};
use super::parts::{Icon, M, Pen};
use super::settings;
use crate::proxy::{self, Setting};
use crate::theme::icon;

pub fn address(pen: &mut Pen, y: f32, id: Id, hint: &str, value: &mut String) -> (f32, bool) {
    let area = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 54.0));
    if !pen.sees(area) && !pen.ui.memory(|m| m.has_focus(id)) {
        return (area.bottom(), false);
    }
    let look = pen.look.clone();
    pen.raised(area, 22.0, 0.0);
    if pen.tap(id.with("box"), area).tapped {
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    let inner = Rect::from_min_max(area.min + vec2(16.0, 0.0), area.max - vec2(48.0, 0.0));
    let mut child = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    child.shrink_clip_rect(inner);
    let font = look::typed(Role::Row, look.text).font;
    let edit = child.add(egui::TextEdit::singleline(value).id(id).password(true)
        .frame(egui::Frame::NONE).margin(Margin::ZERO).font(font.clone()).text_color(look.ink)
        .hint_text(RichText::new(hint).font(font).color(look.ink3)).desired_width(inner.width()));
    let clear = !value.is_empty() && pen.icon(id.with("clear"), pos2(area.right() - 24.0, area.center().y), Icon::Glyph(icon::X), 18.0, look.ink2);
    if clear {
        value.clear();
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    (area.bottom(), edit.changed() || clear)
}

pub fn note(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink3, pen.wide() - 2.0 * M, 8) + 12.0
}

fn invalidate(app: &mut App) {
    app.proxy_error = None;
    // The old request owns a clone of its old slot.
    app.proxy_test = Default::default();
}

pub type Saving = std::sync::mpsc::Receiver<anyhow::Result<Setting>>;

fn save(app: &mut App, s: Setting, ctx: &egui::Context) {
    if app.mobile.proxy_save.is_some() {
        return;
    }
    let dir = app.backend.data_dir().to_owned();
    let (send, receive) = std::sync::mpsc::channel();
    app.mobile.proxy_save = Some(receive);
    let ctx = ctx.clone();
    let _ = std::thread::Builder::new().name("proxy settings".into()).spawn(move || {
        let result = proxy::save(&dir, &s).map(|()| s);
        if send.send(result).is_ok() && crate::platform::get().on_screen() {
            ctx.request_repaint();
        }
    });
}

pub fn update(app: &mut App) {
    let Some(rx) = &app.mobile.proxy_save else { return };
    match rx.try_recv() {
        Ok(Ok(s)) => {
            app.proxy_saved = s;
            app.proxy_error = None;
            app.toast(tr!("settings-saved"));
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Ok(Err(e)) => app.proxy_error = Some(e.to_string()),
        Err(_) => app.proxy_error = Some(tr!("phone-set-proxy-failed").to_owned()),
    }
    app.mobile.proxy_save = None;
}

fn test(app: &App, s: Setting) {
    let (slot, backend) = (app.proxy_test.clone(), app.backend.clone());
    *slot.lock().unwrap() = Some(None);
    app.backend.spawn(async move {
        let out = match proxy::test(&s).await {
            Ok(t) => (true, tr!("settings-test-working", ms = t.as_millis() as u64)),
            Err(e) => (false, tr!("settings-test-failed", error = e.to_string())),
        };
        *slot.lock().unwrap() = Some(Some(out));
        backend.wake();
    });
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-network");
    let y = settings::head(app, pen, id, at, tr!("settings-network"));
    let (y, change) = settings::toggle(pen, y, id.with("backup"), tr!("phone-set-backup-stream"), tr!("phone-set-backup-stream-why"), app.backup_stream);
    if change {
        app.backup_stream = !app.backup_stream;
        app.backend.set_backup_stream(app.backup_stream);
    }
    let y = pen.heading(y + 16.0, id, tr!("settings-proxy"), None, None).0 - 4.0;
    let mut y = note(pen, y, tr!("phone-set-proxy-info"));
    if app.mobile.proxy_save.is_some() {
        return note(pen, y, tr!("ui-loading"));
    }
    let x = pen.left + M;
    let labels = [tr!("phone-set-proxy-system"), tr!("phone-set-proxy-none"), tr!("settings-custom")];
    let selected = match app.proxy_mode {
        Setting::System => 0,
        Setting::Off => 1,
        Setting::Custom(_) => 2,
    };
    let (end, picked) = super::download_options::tray(pen, id, y, &labels, Some(selected));
    if let Some(i) = picked {
        invalidate(app);
        app.proxy_mode = match i {
            0 => Setting::System,
            1 => Setting::Off,
            _ => Setting::Custom(String::new()),
        };
        pen.ui.memory_mut(|m| m.surrender_focus(id.with("address")));
    }
    y = end + 18.0;
    let mode = if matches!(app.proxy_mode, Setting::Custom(_)) {
        let (end, changed) = address(pen, y, id.with("address"), tr!("settings-proxy-address"), &mut app.proxy_url);
        if changed { invalidate(app); }
        let url = app.proxy_url.trim();
        let host = proxy::parse(url).map(|p| proxy::redact(&p)).unwrap_or_else(|_| "http://host:8080 · socks5://host:1080".into());
        y = note(pen, end + 10.0, &host);
        Setting::Custom(url.to_owned())
    } else {
        app.proxy_mode.clone()
    };
    if let Some(error) = &app.proxy_error {
        y = note(pen, y, error);
    }
    if app.proxy_saved != mode {
        if pen.pill(id.with("save"), x, y, tr!("settings-save"), true).0 {
            save(app, mode.clone(), pen.ui.ctx());
        }
        y += 60.0;
    }
    if &app.proxy_saved != proxy::active() {
        y = note(pen, y, tr!("settings-proxy-restart-desc"));
    }
    let result = app.proxy_test.lock().unwrap().clone();
    y = note(pen, y + 12.0, match &result {
        Some(Some((_, msg))) => msg,
        Some(None) => tr!("settings-checking"),
        None => tr!("settings-proxy-test-desc"),
    });
    if matches!(result, Some(None)) {
        return y;
    }
    if pen.pill(id.with("test"), x, y, tr!("settings-test-connection"), false).0 {
        test(app, mode);
    }
    y + 48.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;

    #[test]
    fn custom_proxy_stays_in_the_tray_or_gets_a_full_row() {
        let id = Id::unique("m-network");
        for size in [[360.0, 640.0], [480.0, 1067.0], [280.0, 880.0]] {
            let mut app = App::for_tests();
            (app.settings_open, app.mobile.sub) = (true, settings::Sub::Network);
            app.proxy_mode = Setting::System;
            let mut now = 0.0;
            tap(&mut app, &mut now, size, id.with(2usize));
            assert!(matches!(app.proxy_mode, Setting::Custom(_)));
            let rect = |i: usize| app.ctx.read_response(id.with(i)).unwrap().rect;
            if size[0] == 280.0 {
                assert!(rect(2).height() >= 52.0);
                assert!(rect(1).bottom() <= rect(2).top());
            } else {
                assert_eq!(rect(0).top(), rect(2).top());
                assert_eq!(rect(2).height(), 48.0);
            }
        }
    }

    #[test]
    fn old_connection_result_never_follows_the_next_edit() {
        let mut app = App::for_tests();
        let old = app.proxy_test.clone();
        invalidate(&mut app);
        *old.lock().unwrap() = Some(Some((true, "previous".into())));
        assert!(app.proxy_test.lock().unwrap().is_none());
    }
}
