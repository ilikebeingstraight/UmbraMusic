//! When linked playlists check for changes. The shared transfer scheduler owns the timer.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::App;
use super::look::{self, Role};
use super::parts::{Icon, M, Pen};
use crate::theme::icon;
use crate::transfer::sync::Auto;

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-sync-schedule");
    let mut y = pen.heading(y, id, tr!("phone-set-sync-schedule"), None, None).0 - 8.0;
    let x = pen.left + M;
    let width = pen.wide() - 2.0 * M;
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("sync-auto-desc"), pen.look.ink3, width, 3) + 10.0;
    let current = app.transfer.auto();
    let (pending, failed) = app.transfer.auto_save();
    if let Some(choice) = failed {
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("phone-set-safe-schedule"), pen.look.ink2, width, usize::MAX) + 10.0;
        if pen.pill(id.with("retry"), x, y, tr!("ui-try-again"), true).0 {
            app.transfer.set_auto(choice);
        }
        y += 58.0;
    }
    for (i, choice) in Auto::ALL.into_iter().enumerate() {
        let row = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 50.0));
        y = row.bottom();
        if !pen.sees(row) {
            continue;
        }
        let tap = pen.tap(id.with(i), row);
        pen.lit(row, tap.press);
        let mid = row.center().y;
        let checked = choice == current && pending.is_none() && failed.is_none();
        let ink = if checked { look::ON } else { pen.look.ink };
        let label = if pending == Some(choice) { tr!("phone-set-safe-saving") } else { choice.label() };
        pen.write(pos2(x, mid), Align::Min, Role::Row, label, ink, width - 36.0);
        if checked {
            pen.draw_icon(pos2(pen.right - M - 10.0, mid), Icon::Glyph(icon::CHECK), 20.0, ink);
        } else if tap.tapped {
            app.transfer.set_auto(choice);
        }
    }
    y + 20.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;
    use super::super::settings::Sub;

    #[test]
    fn schedule_is_local_and_can_be_switched_off_signed_out() {
        let mut app = App::for_tests();
        let mut now = 0.0;
        (app.settings_open, app.mobile.sub) = (true, Sub::Synced);
        for i in [0_usize, 1, 2, 0] {
            tap(&mut app, &mut now, [360.0, 640.0], Id::unique("m-sync-schedule").with(i));
            let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while app.transfer.auto_save().0.is_some() && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert_eq!(app.transfer.auto_save(), (None, None));
            assert_eq!(app.transfer.auto(), Auto::ALL[i]);
        }
        assert!(!app.transfer.running() && app.transfer.checking().is_none());
    }
}
