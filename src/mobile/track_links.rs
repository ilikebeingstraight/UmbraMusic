//! Open the shared detail dialogs from the song sheet and the collection header.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{Action, App};
use super::look::Role;
use super::parts::{Icon, M, Pen};
use crate::model::Track;
use crate::theme::icon;

const INFO: &str = "M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0M12 16v-4M12 8h.01";

pub fn song(app: &mut App, pen: &mut Pen, id: Id, pic: Rect, song: &Track) {
    let at = pos2(pen.right - M - 12.0, pic.center().y);
    let header = Rect::from_min_max(pic.min, pos2(pen.right, pic.bottom()));
    let tap = pen.tap(id.with("details"), header);
    pen.draw_icon(at, Icon::Path(INFO), 22.0 - 2.0 * tap.press, pen.look.ink2);
    if tap.tapped && app.mobile.menu_open {
        pen.acts.push(Action::SongInfo(song.clone()));
    }
}

pub fn collection(pen: &mut Pen, id: Id, y: f32, title: &str, description: Option<&str>) -> f32 {
    let Some(text) = description.map(str::trim).filter(|s| !s.is_empty()) else { return y };
    let rect = Rect::from_min_size(pos2(pen.left, y - 8.0), vec2(pen.wide(), 48.0));
    if pen.sees(rect) {
        let tap = pen.tap(id.with("description"), rect);
        pen.lit(rect, tap.press);
        let line = text.lines().next().unwrap_or_default();
        pen.write(pos2(pen.left + M, rect.center().y), Align::Min, Role::Body, line, pen.look.ink2, pen.wide() - 2.0 * M - 30.0);
        pen.draw_icon(pos2(pen.right - M - 10.0, rect.center().y), Icon::Glyph(icon::CHEVRON_RIGHT), 18.0, pen.look.ink3);
        if tap.tapped {
            pen.acts.push(Action::Description(title.to_owned(), text.to_owned()));
        }
    }
    rect.bottom() + 8.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{menu, nav};
    use super::super::super::Dialog;

    #[test]
    fn song_info_returns_to_the_sheet_that_opened_it() {
        let mut app = App::for_tests();
        let track = Track { id: "local".into(), title: "Short track".into(), ..Default::default() };
        menu::open(&mut app, &track, menu::Part::Song);
        let size = [360.0, 640.0];
        let ctx = app.ctx.clone();
        let mut time = 0.0;
        for _ in 0..30 {
            time += 0.04;
            app.frame(size, time);
        }
        let pos = pos2(320.0, size[1] - app.mobile.menu_high.unwrap() + 60.0);
        for pressed in [true, false] {
            time += 0.04;
            let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, time, vec![egui::Event::PointerMoved(pos), button]);
        }
        app.frame(size, time + 0.04);
        assert!(matches!(app.dialog, Some(Dialog::SongInfo { .. })));
        assert!(nav::back(&mut app, &ctx) && app.mobile.menu_open && app.dialog.is_none());
        assert!(nav::back(&mut app, &ctx) && !app.mobile.menu_open);
    }
}
