//! A preview is local. Only Save changes the launcher, even after importing settings.

use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Align, Id, Rect, Stroke, pos2, vec2};

use super::super::App;
use super::look::Role;
use super::parts::{Icon, M, Pen};
use super::settings::{self, Sub};
use crate::appicon::{self, Variant};
use crate::theme::icon;

#[derive(Default)]
pub(super) struct State {
    current: Option<&'static str>,
    draft: Option<&'static str>,
    pending: Option<Pending>,
}

struct Pending {
    requested: Option<&'static str>,
    answer: Receiver<Option<&'static str>>,
}

pub(super) fn entry(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let name = app.mobile.launcher.current.map(|id| appicon::get(id).name()).unwrap_or_default();
    if settings::row(pen, y, Id::unique("m-app-icon"), tr!("settings-app-icon"), name) {
        open(app);
    }
    y + 56.0
}

pub(super) fn open(app: &mut App) {
    app.mobile.launcher.draft = None;
    request(app, None);
    app.mobile.sub = Sub::Launcher;
}

/// At most one read or set-and-verify can run, including through Back and a quick reopen.
fn request(app: &mut App, requested: Option<&'static str>) {
    if app.mobile.launcher.pending.is_some() {
        return;
    }
    let (tx, answer) = std::sync::mpsc::channel();
    app.mobile.launcher.pending = Some(Pending { requested, answer });
    #[cfg(target_os = "android")]
    {
        let backend = app.backend.clone();
        let _ = std::thread::Builder::new().name("launcher".into()).spawn(move || {
            if let Some(id) = requested {
                crate::platform::get().set_icon(id);
            }
            let current = crate::platform::android::launcher_icon().and_then(|id| appicon::ALL.iter().find(|v| v.id == id).map(|v| v.id));
            let _ = tx.send(current);
            backend.wake();
        });
    }
    #[cfg(not(target_os = "android"))]
    let _ = tx.send(Some(requested.unwrap_or_else(|| appicon::get(&app.mobile.prefs.icon).id)));
    poll(app);
}

pub(super) fn poll(app: &mut App) {
    let state = &mut app.mobile.launcher;
    let Some(pending) = &state.pending else { return };
    let current = match pending.answer.try_recv() {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => None,
        Ok(answer) => answer,
    };
    let requested = pending.requested;
    state.pending = None;
    state.current = current;
    if state.draft.is_none() {
        state.draft = current;
    }
    if let Some(id) = requested {
        if current == Some(id) {
            app.mobile.prefs.icon = id.into();
        } else {
            app.toast(tr!("phone-lib-icon-failed"));
        }
    }
}

fn badge(pen: &Pen, rect: Rect, choice: &Variant) {
    egui::Image::from_bytes(format!("bytes://phone-icon-{}.png", choice.id), choice.badge)
        .fit_to_exact_size(rect.size()).corner_radius(rect.width() * 0.28).paint_at(pen.ui, rect);
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let key = Id::unique("m-launcher");
    let mut y = settings::head(app, pen, key, at, tr!("settings-app-icon"));
    let x = pen.left + M;
    let width = pen.wide() - 2.0 * M;
    let choice = appicon::get(app.mobile.launcher.draft.unwrap_or(appicon::CLASSIC));
    let changed = app.mobile.launcher.current != Some(choice.id);
    let art = (width * 0.22).clamp(64.0, 94.0);
    let preview = Rect::from_min_size(pos2(x, y), vec2(width, art + 28.0));
    if pen.sees(preview) {
        pen.raised(preview, 28.0, 0.0);
        let mid = preview.center().y;
        let picture = Rect::from_min_size(preview.min + vec2(14.0, 14.0), vec2(art, art));
        badge(pen, picture, choice);
        let right = preview.right() - 14.0;
        let text = picture.right() + 14.0;
        let end = if app.mobile.launcher.pending.is_some() {
            pen.write(pos2(right, mid), Align::Max, Role::Body, tr!("ui-loading"), pen.look.ink2, width * 0.35).left()
        } else if changed {
            let label = tr!("settings-save");
            let left = right - pen.pill_width(label);
            if pen.pill(key.with(("save", choice.id)), left, mid - 24.0, label, true).0 {
                request(app, Some(choice.id));
            }
            left
        } else {
            pen.draw_icon(pos2(right - 18.0, mid), Icon::Glyph(icon::CHECK), 23.0, pen.look.ink);
            right - 36.0
        };
        pen.write(pos2(text, mid), Align::Min, Role::Row, choice.name(), pen.look.ink, end - text - 8.0);
    }
    y = preview.bottom() + 14.0;
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("phone-lib-icon-note"), pen.look.ink2, width, 5) + 22.0;
    let gap = 10.0;
    let cols = if width < 285.0 * pen.look.text { 2 } else { 3 };
    let step = (width + gap) / cols as f32;
    let w = step - gap;
    let d = (w - 24.0).min(100.0);
    let h = d + 32.0 + 24.0 * pen.look.text;
    for (i, v) in appicon::ALL.iter().enumerate() {
        let tile = Rect::from_min_size(pos2(x + (i % cols) as f32 * step, y + (i / cols) as f32 * h), vec2(w, h - gap));
        if !pen.sees(tile) {
            continue;
        }
        let tap = pen.tap(key.with(v.id), tile);
        pen.raised(tile, 22.0, tap.press);
        let pic = Rect::from_center_size(pos2(tile.center().x, tile.top() + 12.0 + d * 0.5), vec2(d, d)).shrink(tap.press * 2.0);
        badge(pen, pic, v);
        if choice.id == v.id {
            pen.ui.painter().rect_stroke(tile, 22.0, Stroke::new(1.5, pen.look.ink), egui::StrokeKind::Inside);
        }
        pen.write(pos2(tile.center().x, tile.top() + 12.0 + d + 14.0 * pen.look.text), Align::Center, Role::Body, v.name(), pen.look.ink, w - 8.0);
        if tap.tapped {
            app.mobile.launcher.draft = Some(v.id);
        }
    }
    y + appicon::ALL.len().div_ceil(cols) as f32 * h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::mobile::nav;
    use crate::ui::testing::Tested;
    use egui::{Event, FullOutput, PointerButton, Pos2, Shape};

    fn label(frame: &FullOutput, text: &str) -> Option<Pos2> {
        frame.shapes.iter().rev().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
    }

    fn tap(app: &mut Tested, size: [f32; 2], pos: Pos2, time: f64) {
        for (now, pressed) in [(time, true), (time + 0.05, false)] {
            let button = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, now, vec![Event::PointerMoved(pos), button]);
        }
        app.frame(size, time + 0.1);
    }

    #[test]
    fn pending_change_cannot_be_overtaken_and_a_failed_readback_keeps_the_old_preference() {
        let mut app = App::for_tests();
        app.mobile.prefs.icon = "classic".into();
        let (tx, answer) = std::sync::mpsc::channel();
        app.mobile.launcher.pending = Some(Pending { requested: Some("noir"), answer });
        open(&mut app);
        request(&mut app, Some("silver"));
        assert_eq!(app.mobile.prefs.icon, "classic");
        app.mobile.launcher.draft = Some("silver");
        tx.send(Some("classic")).unwrap();
        poll(&mut app);
        assert_eq!(app.mobile.prefs.icon, "classic");
        assert_eq!(app.mobile.launcher.draft, Some("silver"));
        assert!(app.mobile.launcher.pending.is_none());
    }

    #[test]
    fn preview_without_saving_then_apply_and_reopen() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = App::for_tests();
            let ctx = app.ctx.clone();
            app.settings_open = true;
            app.mobile.prefs.icon = "unknown".into();
            open(&mut app);
            assert_eq!(app.mobile.launcher.current, Some(appicon::CLASSIC));
            app.frame(size, 0.1);
            let out = app.frame(size, 1.0);
            assert!(label(&out, tr!("settings-save")).is_none());
            let choice = appicon::get("eclipse").name();
            tap(&mut app, size, label(&out, choice).unwrap(), 1.1);
            assert_eq!(app.mobile.launcher.draft, Some("eclipse"));
            assert!(nav::back(&mut app, &ctx));
            assert!(app.mobile.sub == Sub::Appearance);
            assert_eq!(app.mobile.prefs.icon, "unknown");
            app.frame(size, 1.4);
            open(&mut app);
            assert_eq!(app.mobile.launcher.draft, Some(appicon::CLASSIC));
            app.frame(size, 1.5);
            let out = app.frame(size, 2.0);
            tap(&mut app, size, label(&out, choice).unwrap(), 2.1);
            let out = app.frame(size, 2.5);
            tap(&mut app, size, label(&out, tr!("settings-save")).unwrap(), 2.6);
            assert_eq!(app.mobile.prefs.icon, "eclipse");
            open(&mut app);
            assert_eq!(app.mobile.launcher.current, Some("eclipse"));
            assert!(label(&app.frame(size, 3.0), tr!("settings-save")).is_none());
        }
    }

    #[test]
    fn every_variant_launches_the_same_native_activity_and_only_umbra_starts_enabled() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("android/app/src/main");
        let manifest = std::fs::read_to_string(root.join("AndroidManifest.xml")).unwrap();
        let launcher = std::fs::read_to_string(root.join("java/music/umbra/app/Launcher.java")).unwrap();
        assert_eq!(manifest.matches("android.intent.category.LAUNCHER").count(), appicon::ALL.len());
        for v in appicon::ALL {
            let name = format!("android:name=\".Launcher_{}\"", v.id);
            let (_, rest) = manifest.split_once(&name).unwrap();
            let (alias, _) = rest.split_once("</activity-alias>").unwrap();
            let classic = v.id == appicon::CLASSIC;
            assert!(alias.contains(&format!("android:enabled=\"{classic}\"")));
            assert!(alias.contains("android:targetActivity=\".MainActivity\""));
            assert!(alias.contains("android.app.lib_name") && alias.contains("umbra_music"));
            assert!(alias.contains("android.intent.category.LAUNCHER") && alias.contains("android.intent.action.MAIN"));
            assert!(launcher.contains(&format!("\"{}\"", v.id)));
            let icon = if classic { "ic_launcher".into() } else { format!("ic_launcher_{}", v.id) };
            assert!(alias.contains(&format!("android:icon=\"@mipmap/{icon}\"")));
            assert!(root.join(format!("res/mipmap-anydpi-v26/{icon}.xml")).is_file());
            if !classic {
                let badge = std::fs::read(root.join(format!("res/drawable-nodpi/badge_{}.png", v.id))).unwrap();
                assert!(badge == v.badge);
            }
        }
    }
}
