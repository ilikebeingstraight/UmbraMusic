//! Opening a link fills in the code. Joining always needs a deliberate press.

use egui::{Align, Id, Rect, RichText, pos2, vec2};

use super::super::{App, jam};
use super::look::{self, Role};
use super::parts::{M, Pen};
use crate::link::{self, Link};
use crate::theme;

/// Shared invites are longer than a code and may include a host's message.
fn invite(input: &str) -> Option<String> {
    match link::parse(input) {
        Some(Link::Jam(code)) => Some(code),
        _ => None,
    }
}

fn field(pen: &mut Pen, id: Id, y: f32, width: f32, text: &mut String, hint: &str, max: usize) -> egui::Response {
    let l = pen.look.clone();
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(width, 54.0));
    let focus = pen.ui.memory(|m| m.has_focus(id));
    pen.raised(rect, 22.0, if focus { 1.0 } else { 0.1 });
    let inner = rect.shrink2(vec2(16.0, 0.0));
    let font = look::typed(Role::Artist, l.text).font;
    let mut ui = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    ui.shrink_clip_rect(inner);
    ui.add(egui::TextEdit::singleline(text).id(id).char_limit(max).font(font.clone())
        .text_color(l.ink).hint_text(RichText::new(hint).font(font).color(l.ink3))
        .frame(egui::Frame::NONE).desired_width(inner.width()))
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-jam-join");
    let l = pen.look.clone();
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let y = y + pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("phone-play-jam-intro"), l.ink2, w, 5) + 16.0;
    let hint = app.account_name.as_deref().unwrap_or(tr!("jam-guest"));
    pen.write(pos2(x, y + 10.0), Align::Min, Role::Row, tr!("jam-name"), l.ink, w);
    field(pen, id.with("name"), y + 27.0, w, &mut app.jam.name, hint, 32);
    let y = y + 102.0;
    let y = pen.heading(y, id.with("join"), tr!("jam-join-session"), None, None).0;
    let y = y + pen.lines(pos2(x, y - 4.0), Align::Min, Role::Body, tr!("phone-play-queue-invite"), l.ink3, w, 4) + 10.0;
    let label = tr!("jam-join-button");
    let left = w - pen.pill_width(label) - 10.0;
    let inline = left >= 140.0;
    let width = if inline { left } else { w };
    let response = field(pen, id.with("code"), y, width, &mut app.jam.code_input, "ABC234", 2048);
    if response.changed() {
        app.jam.error = None;
        if let Some(code) = invite(&app.jam.code_input) {
            app.jam.code_input = code;
        }
    }
    let (button_x, button_y) = if inline { (x + left + 10.0, y + 3.0) } else { (x, y + 64.0) };
    let join = pen.pill(id.with("go"), button_x, button_y, label, true).0;
    let mut y = button_y + 72.0;
    if join {
        if let Some(code) = crate::jam::normalize_code(&app.jam.code_input).or_else(|| invite(&app.jam.code_input)) {
            app.jam.code_input.clone_from(&code);
            if available(app) {
                jam::join(app, &code);
            }
        } else {
            app.jam.error = Some(tr!("jam-code-length").to_owned());
        }
    }
    if let Some(reason) = &app.jam.error {
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, reason, theme::RED, w, 8) + 20.0;
    }
    host(app, pen, id, y)
}

fn available(app: &mut App) -> bool {
    if app.offline || super::made_up() {
        app.jam.error = Some(tr!("nav-offline").to_owned());
        return false;
    }
    true
}

fn host(app: &mut App, pen: &mut Pen, id: Id, y: f32) -> f32 {
    let x = pen.left + M;
    let y = pen.heading(y, id.with("host"), tr!("jam-host-session"), None, None).0 - 4.0;
    let y = y + pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("jam-host-desc"), pen.look.ink2, pen.wide() - 2.0 * M, 4) + 14.0;
    let go = pen.pill(id.with("start"), x, y, tr!("jam-start-button"), false).0;
    if go && available(app) {
        jam::start(app);
    }
    y + 74.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_room_invites_use_the_same_parser_as_shared_links() {
        let url = crate::jam::share_link("ABC234");
        assert_eq!(invite(&url).as_deref(), Some("ABC234"));
        assert_eq!(invite(&format!("Join me {url}")).as_deref(), Some("ABC234"));
        assert_eq!(invite("umbramusic://jam/JMAB-C234").as_deref(), Some("ABC234"));
        assert_eq!(invite("https://example.org/jam/?c=ABC234"), None);
        assert_eq!(invite("https://youtu.be/abcd1234XYZ"), None);
    }
}
