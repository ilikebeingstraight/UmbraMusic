//! The setup window: Umbra's own way onto the computer and off it (see `crate::setup`).
//! The shadow reaches out and becomes the name, as at the app's first launch, and what there
//! is to choose comes up under it.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use egui::{Align2, Color32, Pos2, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::reveal::{Reveal, folds, wordmark};
use super::{motion, widgets};
use crate::setup::{Choices, Installed, Mode};
use crate::theme::{self, icon};

/// The shape of the reveal's frames, so they fill it uncropped.
const SIZE: Vec2 = vec2(860.0, 516.0);
const CANVAS: Color32 = Color32::from_rgb(0x0a, 0x0b, 0x0e);
/// Copying takes a moment on a fast disk: the line still takes this long, in seconds, so it
/// can be seen that something was done.
const LEAST: f64 = 1.5;

enum Step {
    /// What to install, before anything is touched.
    Choose,
    /// Being done, since when, and whether it takes the app off.
    Working { since: Option<f64>, told: Receiver<Result<bool, String>>, answer: Option<Result<bool, String>> },
    /// It's there. `stale`: the version from before is still open.
    Ready { stale: bool },
    AskRemove { forget: bool },
    Gone,
    Failed(String),
}

struct Setup {
    mode: Mode,
    step: Step,
    choices: Choices,
    there: Option<Installed>,
    /// How far the work is, and as the line shows it.
    done: Arc<Mutex<f32>>,
    shown: f32,
    reveal: Reveal,
    /// When the step on show came up.
    at: Option<f64>,
    picked: Option<Receiver<Option<PathBuf>>>,
}

pub fn run(mode: Mode) {
    crate::i18n::init(None);
    let background = std::env::var_os("YTM_BACKGROUND").is_some();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(crate::setup::NAME)
        .with_app_id("umbra-setup")
        .with_inner_size(SIZE)
        .with_resizable(false)
        .with_maximize_button(false)
        .with_decorations(false);
    if let Some(icon) = crate::appicon::get(crate::appicon::CLASSIC).icon_data() {
        viewport = viewport.with_icon(icon);
    }
    if background {
        viewport = viewport.with_position([-4000.0, 0.0]).with_active(false).with_taskbar(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: !background,
        persist_window: false,
        // Nothing of the window's is worth keeping, least of all in a folder of its own.
        persistence_path: Some(std::env::temp_dir().join("umbra-setup.ron")),
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };
    let shown = eframe::run_native(
        "umbra-setup",
        options,
        Box::new(move |cc| {
            theme::install_style(&cc.egui_ctx);
            theme::install_fonts(&cc.egui_ctx, "Plus Jakarta Sans", &[]);
            round_corners(cc);
            Ok(Box::new(Setup::new(mode)))
        }),
    );
    let _ = std::fs::remove_file(std::env::temp_dir().join("umbra-setup.ron"));
    if let Err(e) = shown {
        let text = format!("Umbra's setup couldn't open its window: {e}\n\nStart it with --silent to install without one.");
        rfd::MessageDialog::new().set_title(crate::setup::NAME).set_description(text).show();
    }
}

/// Windows 11 rounds a window without a frame only when asked to.
fn round_corners(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    if let Ok(h) = cc.window_handle()
        && let RawWindowHandle::Win32(h) = h.as_raw()
    {
        let round = DWMWCP_ROUND;
        // SAFETY: this window's own handle, and a value of the size told. Windows 10 refuses
        // it, and the corners stay square.
        let _ = unsafe { DwmSetWindowAttribute(HWND(h.hwnd.get() as *mut _), DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4) };
    }
}

impl Setup {
    fn new(mode: Mode) -> Self {
        let install = mode == Mode::Install;
        let mut this = Self {
            step: if install { Step::Choose } else { Step::AskRemove { forget: false } },
            mode,
            choices: crate::setup::suggested(),
            there: crate::setup::installed(),
            done: Default::default(),
            shown: 0.0,
            // Only on the way in: leaving is short.
            reveal: Reveal::new(!install),
            at: None,
            picked: None,
        };
        // Dev hook: a step to look at, without doing anything.
        if let Some(step) = super::dev_var("YTM_SETUP_STEP") {
            this.reveal = Reveal::new(true);
            match step {
                "ready" => this.step = Step::Ready { stale: false },
                "stale" => this.step = Step::Ready { stale: true },
                "gone" => this.step = Step::Gone,
                "failed" => this.step = Step::Failed("Couldn't write to D:\\Umbra: Access is denied. (os error 5)".into()),
                "working" => {
                    *this.done.lock().unwrap() = 0.62;
                    this.step = Step::Working { since: None, told: channel().1, answer: None };
                }
                "reveal" => this.reveal = Reveal::new(false),
                _ => {}
            }
        }
        this
    }

    fn go(&mut self, step: Step) {
        self.step = step;
        self.at = None;
    }

    /// Does the work on a thread of its own, the window going on.
    fn work(&mut self, ctx: &egui::Context, job: impl FnOnce(&dyn Fn(f32)) -> anyhow::Result<bool> + Send + 'static) {
        let (tx, told) = channel();
        let (done, ctx) = (self.done.clone(), ctx.clone());
        *done.lock().unwrap() = 0.0;
        self.shown = 0.0;
        std::thread::spawn(move || {
            let out = job(&|p| *done.lock().unwrap() = p).map_err(|e| format!("{e:#}"));
            let _ = tx.send(out);
            ctx.request_repaint();
        });
        self.go(Step::Working { since: None, told, answer: None });
    }

    fn start(&mut self, ctx: &egui::Context) {
        match self.mode.clone() {
            Mode::Install => {
                let choices = self.choices.clone();
                self.work(ctx, move |step| crate::setup::install(&choices, step));
            }
            Mode::Remove(dir) => {
                let forget = matches!(self.step, Step::AskRemove { forget: true });
                self.work(ctx, move |step| {
                    step(0.3);
                    crate::setup::remove(&dir, forget)?;
                    step(1.0);
                    Ok(false)
                });
            }
        }
    }
}

/// How far in line `i` of what's on show is: each a moment after the one above.
fn arrive(age: f32, i: usize) -> f32 {
    theme::ease_in_out(((age - 0.07 * i as f32) / 0.45).clamp(0.0, 1.0))
}

fn line(ui: &Ui, center: Pos2, text: &str, font: egui::FontId, color: Color32, t: f32) -> Rect {
    ui.painter().text(center + vec2(0.0, 10.0 * (1.0 - t)), Align2::CENTER_CENTER, text, font, theme::with_alpha(color, t))
}

/// The one thing to press: a lit pill, a glow behind it while it's pointed at.
fn main_button(ui: &mut Ui, center: Pos2, label: &str, t: f32) -> bool {
    let font = theme::semibold(16.0);
    let w = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::BLACK).size().x;
    let r = Rect::from_center_size(center + vec2(0.0, 10.0 * (1.0 - t)), vec2((w + 72.0).max(190.0), 48.0));
    let resp = widgets::named(ui.interact(r, ui.scope_id().with("main"), Sense::click()), label).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.2);
    motion::glow(ui.painter(), r.center(), r.width() * 0.75, Color32::from_white_alpha(((0.10 + 0.14 * h) * t * 255.0) as u8));
    let r = r.expand(1.5 * h - if resp.is_pointer_button_down_on() { 2.0 } else { 0.0 });
    ui.painter().rect_filled(r, r.height() / 2.0, theme::with_alpha(Color32::from_rgb(0xf4, 0xf5, 0xf8), t));
    widgets::focus_ring(ui, &resp, r, r.height() / 2.0);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, theme::with_alpha(CANVAS, t));
    resp.clicked() || (ui.input(|i| i.key_pressed(egui::Key::Enter)) && t >= 1.0)
}

/// A quiet way out or on, in words.
fn quiet(ui: &mut Ui, center: Pos2, label: &str, t: f32) -> bool {
    let font = theme::semibold(13.5);
    let size = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE).size();
    let r = Rect::from_center_size(center, size + vec2(24.0, 14.0));
    let resp = widgets::named(ui.interact(r, ui.scope_id().with(("quiet", label)), Sense::click()), label).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.has_focus(), 0.15);
    ui.painter().text(center, Align2::CENTER_CENTER, label, font, theme::with_alpha(theme::lerp_color(theme::text_dim(), theme::text(), h), t));
    resp.clicked()
}

/// A tick and its words, around `x`. Where it ends.
fn tick(ui: &mut Ui, at: Pos2, label: &str, on: &mut bool, t: f32) -> f32 {
    let g = ui.painter().layout_no_wrap(label.to_owned(), theme::regular(14.0), Color32::PLACEHOLDER);
    let r = Rect::from_min_size(at - vec2(0.0, 14.0), vec2(28.0 + g.size().x, 28.0));
    let resp = ui.interact(r.expand2(vec2(6.0, 0.0)), ui.scope_id().with(("tick", label)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let is = *on;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, is, label));
    if resp.clicked() {
        *on = !*on;
    }
    let s = theme::anim_bool(ui.ctx(), resp.id.with("on"), *on, 0.18);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.has_focus(), 0.15);
    let b = Rect::from_center_size(pos2(r.left() + 9.0, at.y), Vec2::splat(18.0));
    ui.painter().rect_filled(b, 5.0, theme::with_alpha(Color32::from_rgb(0xf4, 0xf5, 0xf8), t * (0.06 + 0.06 * h + 0.88 * s).min(1.0)));
    ui.painter().rect_stroke(b, 5.0, egui::Stroke::new(1.0, theme::with_alpha(Color32::WHITE, t * (0.25 + 0.2 * h))), egui::StrokeKind::Inside);
    if s > 0.0 {
        widgets::icon_at(ui, b.center(), icon::CHECK, 13.0, theme::with_alpha(CANVAS, t * s));
    }
    let color = theme::lerp_color(theme::text_dim(), theme::text(), h.max(0.6 * s));
    ui.painter().galley_with_override_text_color(pos2(r.left() + 28.0, at.y - g.size().y / 2.0), g, theme::with_alpha(color, t));
    r.right()
}

fn tick_w(ui: &Ui, label: &str) -> f32 {
    28.0 + ui.painter().layout_no_wrap(label.to_owned(), theme::regular(14.0), Color32::WHITE).size().x
}

impl eframe::App for Setup {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        CANVAS.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let area = ctx.content_rect();
        // The reveal ends on the name: what's under it comes up as it goes.
        self.reveal.show(&ctx, now, false);
        let hidden = self.reveal.playing();
        if hidden {
            self.at = None;
        }
        let age = if hidden { 0.0 } else { (now - *self.at.get_or_insert(now)) as f32 };

        // The fabric moves on slowly while the window is looked at.
        let sway = 0.5 - 0.5 * (now * 0.35).cos() as f32;
        folds(ui.painter(), area, 0.0, 0.95, sway);
        let shade = |r: Rect, a: f32, b: f32| super::shell::smooth_vgradient(ui.painter(), r, theme::with_alpha(CANVAS, a), theme::with_alpha(CANVAS, b));
        shade(area.with_max_y(area.top() + 210.0), 0.45, 0.10);
        shade(area.with_min_y(area.top() + 210.0), 0.10, 0.82);
        // Light behind the name, as in the reveal's last moments.
        motion::glow(ui.painter(), pos2(area.center().x, area.top() + 128.0), 260.0, Color32::from_white_alpha(20));
        if ctx.input(|i| i.focused) || super::dev_var("YTM_SCREENSHOT").is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }

        // Anywhere without a button moves the window.
        let back = ui.interact(area, ui.scope_id().with("back"), Sense::click_and_drag());
        if back.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let x = area.center().x;
        wordmark(ui.painter(), pos2(x, area.top() + 128.0), 340.0);

        let busy = matches!(self.step, Step::Working { .. });
        let mut close = false;
        if !busy {
            let c = Rect::from_center_size(pos2(area.right() - 28.0, area.top() + 28.0), Vec2::splat(32.0));
            let resp = widgets::named(ui.interact(c, ui.scope_id().with("close"), Sense::click()), crate::tr!("ui-close")).on_hover_cursor(egui::CursorIcon::PointingHand);
            let h = theme::anim_bool(&ctx, resp.id.with("h"), resp.hovered(), 0.15);
            ui.painter().circle_filled(c.center(), 16.0, theme::with_alpha(Color32::WHITE, 0.10 * h));
            widgets::icon_at(ui, c.center(), icon::X, 16.0, theme::lerp_color(theme::text_dim(), theme::text(), h));
            close = resp.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        }

        let y = area.top();
        let (text, dim, faint) = (theme::text(), theme::text_dim(), theme::text_faint());
        let title = |ui: &Ui, s: &str| line(ui, pos2(x, y + 222.0), s, theme::bold(26.0), text, arrive(age, 0));
        let under = |ui: &Ui, s: &str| line(ui, pos2(x, y + 258.0), s, theme::regular(14.5), dim, arrive(age, 1));
        match &mut self.step {
            Step::Choose => {
                let new = crate::update::build_version();
                under_name(ui, pos2(x, y + 186.0), crate::tr!("setup-tagline"), dim, arrive(age, 0));
                let label = match &self.there {
                    None => crate::tr!("setup-install"),
                    Some(i) if i.version == new => crate::tr!("setup-again"),
                    Some(_) => crate::tr!("setup-update"),
                };
                let mut start = main_button(ui, pos2(x, y + 270.0), label, arrive(age, 1));
                start &= !hidden;
                let t = arrive(age, 2);
                let (a, b) = (crate::tr!("setup-desktop"), crate::tr!("setup-autostart"));
                let w = tick_w(ui, a) + 34.0 + tick_w(ui, b);
                let end = tick(ui, pos2(x - w / 2.0, y + 346.0), a, &mut self.choices.desktop, t);
                tick(ui, pos2(end + 34.0, y + 346.0), b, &mut self.choices.autostart, t);
                // Where to, and another place.
                let t = arrive(age, 3);
                let dir = self.choices.dir.display().to_string();
                let change = crate::tr!("settings-change");
                let g = widgets::galley(ui, &dir, theme::regular(13.0), theme::with_alpha(faint, t), 520.0);
                let w = g.size().x + 14.0 + ui.painter().layout_no_wrap(change.to_owned(), theme::semibold(13.5), text).size().x;
                let left = x - w / 2.0;
                let gw = g.size().x;
                ui.painter().galley(pos2(left, y + 392.0 - g.size().y / 2.0), g, faint);
                if quiet(ui, pos2(left + gw + 14.0 + (w - gw - 14.0) / 2.0, y + 392.0), change, t) && self.picked.is_none() {
                    let (tx, rx) = channel();
                    let (from, ctx) = (self.choices.dir.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let start = from.ancestors().find(|p| p.is_dir()).map(PathBuf::from).unwrap_or_default();
                        let _ = tx.send(rfd::FileDialog::new().set_directory(start).pick_folder());
                        ctx.request_repaint();
                    });
                    self.picked = Some(rx);
                }
                if let Some(got) = self.picked.as_ref().and_then(|p| p.try_recv().ok()) {
                    self.picked = None;
                    if let Some(dir) = got {
                        self.choices.dir = crate::setup::own_folder(dir);
                    }
                }
                let foot = match &self.there {
                    Some(i) if i.version != new => crate::tr!("setup-from-to", old = i.version.as_str(), new = new.as_str()),
                    _ => crate::tr!("setup-version", version = new.as_str()),
                };
                line(ui, pos2(x, y + 474.0), &foot, theme::regular(12.5), faint, arrive(age, 4));
                if start {
                    self.start(&ctx);
                }
            }
            Step::Working { since, told, answer } => {
                let since = *since.get_or_insert(now);
                if answer.is_none() {
                    *answer = told.try_recv().ok();
                }
                let real = if matches!(answer, Some(Ok(_))) { 1.0 } else { *self.done.lock().unwrap() };
                let most = ((now - since) / LEAST).clamp(0.0, 1.0) as f32;
                self.shown = self.shown.max(real.min(theme::ease_in_out(most)));
                let p = self.shown;
                line(ui, pos2(x, y + 254.0), &format!("{:.0}%", p * 100.0), theme::bold(40.0), text, arrive(age, 0));
                let what = if self.mode == Mode::Install { crate::tr!("setup-installing") } else { crate::tr!("setup-removing") };
                line(ui, pos2(x, y + 296.0), what, theme::regular(14.5), dim, arrive(age, 1));
                let track = Rect::from_center_size(pos2(x, y + 344.0), vec2(460.0, 4.0));
                ui.painter().rect_filled(track, 2.0, Color32::from_white_alpha(30));
                let filled = track.with_max_x(track.left() + track.width() * p);
                ui.painter().rect_filled(filled, 2.0, Color32::from_rgb(0xf4, 0xf5, 0xf8));
                motion::tip(ui.painter(), filled.right_center(), 5.0, Color32::WHITE, p.min(0.1) * 10.0);
                ctx.request_repaint();
                let over = match answer {
                    Some(Err(_)) => true,
                    Some(Ok(_)) => p >= 1.0,
                    None => false,
                };
                if over && let Some(answer) = answer.take() {
                    let next = match answer {
                        Err(e) => Step::Failed(e),
                        Ok(_) if self.mode != Mode::Install => Step::Gone,
                        Ok(stale) => Step::Ready { stale },
                    };
                    self.go(next);
                }
            }
            Step::Ready { stale } => {
                let stale = *stale;
                title(ui, crate::tr!("setup-ready"));
                under(ui, if stale { crate::tr!("setup-ready-stale") } else { crate::tr!("setup-ready-desc") });
                let label = if stale { crate::tr!("ui-close") } else { crate::tr!("setup-open") };
                if main_button(ui, pos2(x, y + 332.0), label, arrive(age, 2)) {
                    if !stale {
                        crate::setup::open(&self.choices.dir);
                    }
                    close = true;
                }
            }
            Step::AskRemove { forget } => {
                title(ui, crate::tr!("setup-remove-ask"));
                under(ui, crate::tr!("setup-remove-desc"));
                let label = crate::tr!("setup-forget");
                let w = tick_w(ui, label);
                tick(ui, pos2(x - w / 2.0, y + 306.0), label, forget, arrive(age, 2));
                let go = main_button(ui, pos2(x, y + 370.0), crate::tr!("setup-remove"), arrive(age, 3));
                close |= quiet(ui, pos2(x, y + 422.0), crate::tr!("setup-keep"), arrive(age, 4));
                if go && !close {
                    self.start(&ctx);
                }
            }
            Step::Gone => {
                title(ui, crate::tr!("setup-gone"));
                under(ui, crate::tr!("setup-gone-desc"));
                close |= main_button(ui, pos2(x, y + 332.0), crate::tr!("ui-close"), arrive(age, 2));
            }
            Step::Failed(why) => {
                let why = why.clone();
                title(ui, crate::tr!("setup-failed"));
                let g = widgets::galley_wrapped(ui, &why, theme::regular(14.0), dim, 560.0, 4);
                let h = g.size().y;
                ui.painter().galley(pos2(x - g.size().x / 2.0, y + 250.0), g, dim);
                if main_button(ui, pos2(x, y + 296.0 + h), crate::tr!("ui-try-again"), arrive(age, 1)) {
                    let step = if self.mode == Mode::Install { Step::Choose } else { Step::AskRemove { forget: false } };
                    self.go(step);
                }
            }
        }
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        super::dev::dev_screenshot(&ctx, now);
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        super::dev::dev_script(ctx, raw);
    }
}

fn under_name(ui: &Ui, at: Pos2, text: &str, color: Color32, t: f32) {
    line(ui, at, text, theme::regular(15.0), color, t);
}
