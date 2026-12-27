//! The Google and Spotify sign-in windows, and uploading songs to the account.

use std::sync::atomic::Ordering;

use crate::backend::Req;

use super::App;

impl App {
    /// Open the system file picker for songs to upload; it runs on its own thread.
    pub(super) fn pick_uploads(&self, ctx: &egui::Context) {
        let (slot, ctx) = (self.picked_uploads.clone(), ctx.clone());
        std::thread::spawn(move || {
            let files = super::picking(|| crate::filepick::FileDialog::new().set_title(crate::tr!("nav-upload-music")).add_filter("Audio", UPLOAD_EXTS).pick_files());
            if let Some(files) = files {
                *slot.lock().unwrap() = Some(files);
                ctx.request_repaint();
            }
        });
    }

    /// Open the system file picker for a playlist's new picture; it runs on its own thread,
    /// which also makes the picture a cover, for Edit playlist to show and send. Marked
    /// with the playlist it's for, so it never lands in another one's dialog.
    pub(super) fn pick_cover(&self, ctx: &egui::Context, playlist: String) {
        let (slot, ctx) = (self.picked_cover.clone(), ctx.clone());
        std::thread::spawn(move || {
            let file = super::picking(|| crate::filepick::FileDialog::new().set_title(crate::tr!("dialog-change-picture")).add_filter("Images", &["jpg", "jpeg", "png", "webp"]).pick_file());
            if let Some(file) = file {
                *slot.lock().unwrap() = Some((playlist, std::fs::read(file).map_err(Into::into).and_then(|b| crate::art::playlist_cover(&b))));
                ctx.request_repaint();
            }
        });
    }

    pub(super) fn upload_files(&mut self, files: Vec<std::path::PathBuf>) {
        let (ok, skipped): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| {
            f.extension().and_then(|e| e.to_str()).is_some_and(|e| UPLOAD_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        });
        if !self.logged_in {
            self.toast(crate::tr!("status-sign-in-upload"));
        } else if ok.is_empty() {
            if !skipped.is_empty() {
                self.toast(crate::tr!("status-upload-formats"));
            }
        } else {
            self.toast(crate::tr!("status-uploading", count = ok.len()));
            self.backend.request(Req::Upload(ok));
        }
    }

    /// Home, Library and Settings all start here.
    pub(super) fn start_spotify_sign_in(&mut self, ctx: &egui::Context) {
        if self.mobile.retry_spotify_logout {
            return self.go(super::Page::Settings);
        }
        if self.transfer.signing_in.load(Ordering::Acquire) {
            return;
        }
        self.transfer.sign_in_with_browser(&self.backend);
        if super::mobile::on() {
            self.xfer.browser_prompt = true;
            super::mobile::pace::need(ctx, super::mobile::pace::Need::Next, "Spotify");
        }
    }

    /// The listener can return without completing the page, or have no browser at all.
    pub(super) fn spotify_prompt(&mut self, ui: &mut egui::Ui) -> bool {
        use crate::transfer::Account;
        if !self.xfer.browser_prompt {
            return false;
        }
        let waiting = self.transfer.in_browser.load(Ordering::Acquire);
        if !waiting && matches!(*self.transfer.account.lock().unwrap(), Account::Loading | Account::SignedIn { .. }) {
            self.xfer.browser_prompt = false;
            return false;
        }
        if self.mobile.back_told != Some(true) {
            self.mobile.back_told = Some(true);
            crate::platform::get().take_back(true);
        }
        if let Some(choice) = browser_card(ui, waiting, !cfg!(windows)) {
            self.close_spotify_prompt();
            match choice {
                Choice::Browser => self.start_spotify_sign_in(ui.ctx()),
                Choice::Window => self.start_spotify_window(ui.ctx()),
                Choice::Cancel => {}
            }
            super::mobile::pace::need(ui.ctx(), super::mobile::pace::Need::Next, "Spotify");
        }
        true
    }

    pub(super) fn spotify_back(&mut self, ctx: &egui::Context) {
        use crate::platform::{BackPhase, Event};
        if !self.xfer.browser_prompt {
            return;
        }
        let pressed = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) || i.consume_key(egui::Modifiers::NONE, egui::Key::BrowserBack));
        if pressed || self.mobile.events.iter().any(|e| matches!(e, Event::Back(BackPhase::Commit))) {
            self.mobile.events.retain(|e| !matches!(e, Event::Back(_)));
            self.close_spotify_prompt();
        }
    }

    fn close_spotify_prompt(&mut self) {
        self.xfer.browser_prompt = false;
        self.transfer.call_off_sign_in();
    }

    /// The window launchers expect their worker to start. Keep a refused thread
    /// from unwinding through android_main and leaving the button disabled.
    fn launch_login(&self, busy: &std::sync::atomic::AtomicBool, start: impl FnOnce()) {
        if !busy.swap(true, Ordering::AcqRel) && std::panic::catch_unwind(std::panic::AssertUnwindSafe(start)).is_err() {
            busy.store(false, Ordering::Release);
            self.backend.report_error(crate::tr!("login-failed", error = crate::tr!("ui-try-again")));
        }
    }

    /// Android's sign-in page also has the button to paste sp_dc.
    pub(super) fn start_spotify_window(&self, ctx: &egui::Context) {
        let xfer = self.transfer.clone();
        let (backend, ctx) = (self.backend.clone(), ctx.clone());
        self.launch_login(&self.transfer.signing_in, || crate::login::spawn(crate::login::Site::Spotify, xfer.spotify_profile(), move |outcome| {
            match outcome {
                crate::login::Outcome::Cookie(c) => xfer.set_cookie(Some(c), &backend),
                crate::login::Outcome::Cancelled => {}
                crate::login::Outcome::Failed(e) => backend.report_error(crate::tr!("login-spotify-failed", error = e.as_str())),
            }
            xfer.signing_in.store(false, Ordering::Release);
            ctx.request_repaint();
        }));
    }

    pub(super) fn start_sign_in(&mut self, ctx: &egui::Context) {
        if self.mobile.retry_google_logout {
            return self.go(super::Page::Settings);
        }
        let (backend, busy, ctx) = (self.backend.clone(), self.signing_in.clone(), ctx.clone());
        self.launch_login(&self.signing_in, || crate::login::spawn(crate::login::Site::Google, self.backend.login_profile(), move |outcome| {
            match outcome {
                crate::login::Outcome::Cookie(c) => backend.request(Req::SetCookie(c)),
                crate::login::Outcome::Cancelled => {}
                crate::login::Outcome::Failed(e) => backend.report_error(crate::tr!("login-failed", error = e.as_str())),
            }
            busy.store(false, Ordering::Release);
            ctx.request_repaint();
        }));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Choice { Browser, Window, Cancel }

/// A quiet screen behind the browser. No progress animation or timer while we wait.
fn browser_card(ui: &mut egui::Ui, waiting: bool, window: bool) -> Option<Choice> {
    use super::{shell, widgets};
    use crate::theme;
    use egui::{Align2, Color32, Rect, Sense, pos2, vec2};

    let screen = ui.ctx().viewport_rect();
    let safe = ui.ctx().content_rect();
    let (x, w) = (safe.center().x, (safe.width() - 48.0).min(364.0));
    let scale = crate::platform::get().font_scale().clamp(0.9, 1.3);
    let ink = theme::text();
    let bg = Color32::from_rgb(10, 11, 14);
    let p = ui.painter().with_clip_rect(screen);
    shell::smooth_vgradient(&p, screen, Color32::from_rgb(20, 33, 32), bg);
    let mut y = safe.center().y - if waiting { 128.0 } else { 159.0 };
    let mark = pos2(x, y);
    p.circle_filled(mark, 34.0, theme::glass(0.07));
    widgets::icon_at(ui, mark, theme::icon::LINK, 30.0, Color32::from_rgb(157, 221, 187));
    p.text(pos2(x, y + 71.0), Align2::CENTER_CENTER, "Spotify", theme::bold(30.0 * scale), ink);
    let message = if waiting { tr!("settings-sign-in-finish-browser") } else { tr!("settings-not-signed-in") };
    let body = widgets::galley_wrapped(ui, message, theme::regular(15.0 * scale), theme::text_dim(), w, 3);
    y += 100.0;
    let high = body.size().y;
    p.galley(pos2(x - body.size().x * 0.5, y), body, ink);
    y += high + 28.0;
    let mut picked = None;
    let mut button = |choice, title: &str, primary| {
        let rect = Rect::from_min_size(pos2(x - w * 0.5, y), vec2(w, 52.0));
        let tap = ui.interact(rect, ui.scope_id().with(title), Sense::click());
        let fill = if primary { ink } else { theme::glass(0.08) };
        let color = if primary { bg } else { ink };
        p.rect_filled(rect.shrink(if tap.is_pointer_button_down_on() { 2.0 } else { 0.0 }), 26.0, fill);
        let label = widgets::galley_wrapped(ui, title, theme::semibold(15.0 * scale), color, w - 24.0, 2);
        p.galley(rect.center() - label.size() * 0.5, label, color);
        y += 62.0;
        if tap.clicked() {
            picked = Some(choice);
        }
    };
    if !waiting {
        button(Choice::Browser, tr!("ui-try-again"), true);
    }
    if window {
        button(Choice::Window, tr!("settings-sign-in-in-app"), waiting);
    }
    button(Choice::Cancel, tr!("ui-cancel"), false);
    if window {
        let hint = widgets::galley_wrapped(ui, tr!("settings-sign-in-in-app-hint"), theme::regular(13.0 * scale), theme::text_dim(), w, 3);
        p.galley(pos2(x - hint.size().x * 0.5, y + 8.0), hint, ink);
    }
    picked
}

/// File types YouTube Music accepts for upload.
pub(super) const UPLOAD_EXTS: &[&str] = &["mp3", "m4a", "flac", "ogg", "wma"];

#[cfg(test)]
pub(super) fn stage_browser(ui: &mut egui::Ui, waiting: bool) {
    let _ = browser_card(ui, waiting, true);
}
