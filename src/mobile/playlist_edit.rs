//! A private playlist to start with, and the details of an owned playlist.

use std::sync::atomic::{AtomicU64, Ordering};

use egui::{Align, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::{App, Dialog, NewCover, widgets};
use super::look::{self, Role};
use super::parts::{Icon, M, Pen};
use super::playlist_picker::{Outcome, failure, panel, save, scroll};
use crate::backend::{CoverChange, Req};
use crate::model::{Thumb, Track};
use crate::theme::icon;

pub(super) fn input(pen: &mut Pen, id: Id, rect: Rect, text: &mut String, hint: &str, multi: bool) -> egui::Response {
    let tap = pen.tap(id.with("box"), rect);
    let focused = pen.ui.memory(|m| m.has_focus(id));
    pen.raised(rect, 18.0, if focused { 1.0 } else { tap.press });
    let inner = rect.shrink2(vec2(16.0, if multi { 12.0 } else { 0.0 }));
    let layout = if multi { egui::Layout::top_down(Align::Min) } else { egui::Layout::left_to_right(Align::Center) };
    let mut ui = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(layout));
    ui.shrink_clip_rect(inner);
    let edit = if multi { egui::TextEdit::multiline(text).desired_rows(3) } else { egui::TextEdit::singleline(text) };
    let font = look::typed(Role::Artist, pen.look.text).font;
    let response = ui.add(edit.id(id).font(font.clone()).text_color(pen.look.ink).desired_width(inner.width())
        .frame(egui::Frame::NONE).margin(Margin::ZERO).hint_text(RichText::new(hint).font(font).color(pen.look.ink3)));
    // After the field: a tap beside its words counts as one elsewhere there.
    if tap.tapped {
        response.request_focus();
    }
    response
}

/// TextInput.java needs the editor type before the keyboard connects or restarts.
fn details(pen: &mut Pen, id: Id, rect: Rect, text: &mut String, hint: &str, multi: bool) -> egui::Response {
    let response = input(pen, id, rect, text, hint, multi);
    if response.has_focus() {
        pen.ui.ctx().data_mut(|d| d.insert_temp(id.with("phone-editor"), multi));
    }
    response
}

pub(super) fn create(pen: &mut Pen, app: &mut App, key: Id, title: &mut String, tracks: &[Track], first: bool) -> Outcome {
    let why = failure(app).unwrap_or_else(|| tr!("dialog-private-desc"));
    let sheet = panel(pen, key, tr!("ui-new-playlist"), why, 80.0, tr!("ui-create"), !title.trim().is_empty());
    if sheet.cancel {
        return Outcome::Cancel;
    }
    let id = key.with("title");
    if first {
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    let rect = sheet.view.shrink2(vec2(M, 0.0)).with_max_y(sheet.view.top() + 52.0);
    let resp = details(pen, id, rect, title, tr!("dialog-my-playlist"), false);
    let enter = resp.lost_focus() && pen.ui.input(|i| i.key_pressed(egui::Key::Enter));
    let title = title.trim();
    if (sheet.submit || enter) && !title.is_empty() {
        save(app, pen, key, Req::CreatePlaylist { title: title.into(), video_ids: tracks.iter().map(|t| t.id.clone()).collect() });
    }
    Outcome::Stay
}

/// A selection made before Back or reopening the editor should never land on the new cover.
fn picture(app: &mut App, pen: &mut Pen, key: Id, y: f32, playlist: &str, thumbs: &[Thumb], cover: &mut Option<NewCover>) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let picked = app.picked_cover.lock().unwrap().take_if(|(of, _)| of == playlist);
    if let Some((_, result)) = picked {
        match result {
            Ok(jpeg) => {
                let uri = format!("bytes://phone-playlist-{}.jpg", NEXT.fetch_add(1, Ordering::Relaxed));
                if let Some(NewCover::Picked(old, _)) = cover.replace(NewCover::Picked(uri, jpeg.into())) {
                    pen.ui.ctx().forget_image(&old);
                }
            }
            Err(_) => app.toast(tr!("status-picture-unreadable")),
        }
    }
    let art = Rect::from_min_size(pos2(pen.left + M, y), vec2(98.0, 98.0));
    match cover {
        Some(NewCover::Picked(uri, jpeg)) => {
            egui::Image::from_bytes(uri.clone(), egui::load::Bytes::Shared(jpeg.clone())).corner_radius(18.0).paint_at(pen.ui, art);
        }
        Some(NewCover::Removed) => pen.cover(art, &[], 18.0),
        None => pen.cover(art, thumbs, 18.0),
    }
    let x = art.right() + 18.0;
    let row = Rect::from_min_max(pos2(x, y), pos2(pen.right - M, y + 48.0));
    let button = |pen: &mut Pen, rect: Rect, glyph: char, text: &str| {
        let tap = pen.tap(key.with(glyph), rect);
        pen.lit(rect, tap.press);
        pen.draw_icon(rect.left_center() + vec2(10.0, 0.0), Icon::Glyph(glyph), 18.0, pen.look.ink2);
        pen.write(rect.left_center() + vec2(30.0, 0.0), Align::Min, Role::Row, text, pen.look.ink, rect.width() - 30.0);
        tap.tapped
    };
    if button(pen, row, icon::UPLOAD, tr!("dialog-change-picture")) || pen.tap(key.with("art"), art).tapped {
        app.pick_cover(pen.ui.ctx(), playlist.to_owned());
    }
    let reset = cover.is_some();
    let label = if reset { tr!("ui-undo") } else { tr!("dialog-remove-picture") };
    let glyph = if reset { icon::X } else { icon::TRASH_2 };
    if (reset || !thumbs.is_empty()) && button(pen, row.translate(vec2(0.0, 50.0)), glyph, label) {
        if let Some(NewCover::Picked(old, _)) = cover.take() {
            pen.ui.ctx().forget_image(&old);
        }
        if !reset {
            *cover = Some(NewCover::Removed);
        }
    }
}

fn visibility(pen: &mut Pen, key: Id, y: f32, privacy: &mut Option<String>) {
    let x = pen.left + M;
    let w = pen.wide() - 2.0 * M;
    pen.write(pos2(x, y + 14.0), Align::Min, Role::Row, tr!("dialog-visibility"), pen.look.ink, w);
    if privacy.is_none() {
        pen.write(pos2(x + w, y + 14.0), Align::Max, Role::Body, tr!("phone-lib-picker-unchanged"), pen.look.ink3, w * 0.45);
    }
    let options = [("PRIVATE", tr!("dialog-private")), ("UNLISTED", tr!("dialog-unlisted")), ("PUBLIC", tr!("dialog-public"))];
    let w = w / 3.0;
    for (i, (code, label)) in options.into_iter().enumerate() {
        let rect = Rect::from_min_size(pos2(x + w * i as f32, y + 36.0), vec2(w, 48.0));
        let on = privacy.as_deref() == Some(code);
        let tap = pen.tap(key.with(code), rect);
        let color = if on {
            pen.ui.painter().rect_filled(rect.shrink(2.0), 22.0, pen.look.ink);
            pen.look.canvas
        } else {
            pen.raised(rect.shrink(2.0 + tap.press), 20.0, tap.press);
            pen.look.ink
        };
        pen.write(rect.center(), Align::Center, Role::Body, label, color, w - 10.0);
        if tap.tapped {
            *privacy = (!on).then(|| code.to_owned());
        }
    }
}

pub(super) fn edit(app: &mut App, pen: &mut Pen, key: Id, dialog: &mut Dialog) -> Outcome {
    let Dialog::EditPlaylist { id, title, description, privacy, thumbs, cover } = dialog else { return Outcome::Cancel };
    let w = pen.wide() - 2.0 * M;
    let font = look::typed(Role::Artist, pen.look.text).font;
    let lines = widgets::galley_wrapped(pen.ui, description, font, pen.look.ink, w - 32.0, usize::MAX);
    let height = (lines.size().y + 34.0).max(108.0);
    let len = 395.0 + height;
    let sheet = panel(pen, key, tr!("dialog-edit-playlist"), failure(app).unwrap_or_default(), len, tr!("settings-save"), !title.trim().is_empty());
    if sheet.cancel {
        return Outcome::Cancel;
    }
    let x = pen.left + M;
    scroll(pen, key, sheet.view, len, |pen, y| {
        picture(app, pen, key, y, id, thumbs, cover);
        let line = |pen: &Pen, top: f32, label: &str, h| {
            pen.write(pos2(x, top + 12.0), Align::Min, Role::Row, label, pen.look.ink, w);
            Rect::from_min_size(pos2(x, top + 34.0), vec2(w, h))
        };
        let name = line(pen, y + 116.0, tr!("dialog-name"), 52.0);
        let about = line(pen, y + 218.0, tr!("dialog-description"), height);
        let a = details(pen, key.with("title"), name, title, tr!("dialog-playlist-name"), false);
        let b = details(pen, key.with("about"), about, description, tr!("dialog-optional-description"), true);
        let keyboard = crate::platform::get().insets().keyboard;
        let keyboard_opened = pen.ui.ctx().data_mut(|d| {
            let last = d.get_temp::<f32>(key.with("keyboard")).unwrap_or_default();
            d.insert_temp(key.with("keyboard"), keyboard);
            keyboard > last
        });
        let focus = if a.gained_focus() || (a.has_focus() && keyboard_opened) {
            Some(name)
        } else if b.gained_focus() || (b.has_focus() && keyboard_opened) {
            Some(about)
        } else {
            None
        };
        if let Some(rect) = focus {
            pen.touch.nudge(key.with("list"), rect.top() - sheet.view.top() - 34.0, sheet.view.height());
        }
        visibility(pen, key, about.bottom() + 20.0, privacy);
    });
    if sheet.submit && !title.trim().is_empty() {
        let cover = cover.as_ref().map(|c| match c {
            NewCover::Picked(_, jpeg) => CoverChange::Set(jpeg.to_vec()),
            NewCover::Removed => CoverChange::Remove,
        });
        save(app, pen, key, Req::EditPlaylist { id: id.clone(), title: title.trim().to_owned(), description: description.clone(), privacy: privacy.clone(), cover });
    }
    Outcome::Stay
}
