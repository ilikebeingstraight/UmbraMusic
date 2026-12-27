//! Listening history is a separate, local export and can contain more than one account.

use egui::Id;

use super::super::App;
use super::parts::Pen;
use super::settings;

pub fn history(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-export-log");
    if settings::row(pen, y, id, tr!("settings-export-history"), "") {
        app.mobile.sub = settings::Sub::ExportHistory;
    }
    y + 56.0
}

pub fn confirm(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    super::privacy::draw(app, pen, at)
}

/// Asked over Privacy, which stays in place.
pub fn question(app: &mut App, pen: &mut Pen) -> bool {
    if !app.settings_open || app.mobile.sub != settings::Sub::ExportHistory || app.np_open || app.mobile.menu_open {
        return false;
    }
    // Anything else that asks comes first, as it does in nav::back.
    if super::sheets::active(app) {
        return false;
    }
    let id = Id::unique("m-export-history");
    let Some(save) = super::sheets::confirm(pen, id, tr!("settings-export-history"), tr!("phone-set-export-log"), tr!("settings-export-history"), false) else { return true };
    if save {
        app.listening.choose_export(pen.ui.ctx().clone());
    }
    super::nav::back(app, pen.ui.ctx());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;

    #[test]
    fn cancel_closes_the_warning_over_privacy() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = App::for_tests();
            let mut now = 0.0;
            (app.settings_open, app.mobile.sub) = (true, settings::Sub::Privacy);
            tap(&mut app, &mut now, size, Id::unique("m-export-log"));
            assert_eq!(app.mobile.sub, settings::Sub::ExportHistory);
            tap(&mut app, &mut now, size, Id::unique("m-export-history").with("no"));
            assert_eq!(app.mobile.sub, settings::Sub::Privacy);
            assert!(app.settings_open && app.listening_on);
        }
    }

    #[test]
    fn back_cancels_the_history_export() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        (app.settings_open, app.mobile.sub) = (true, settings::Sub::ExportHistory);
        app.frame([360.0, 640.0], 0.1);
        assert!(super::super::nav::back(&mut app, &ctx));
        assert_eq!(app.mobile.sub, settings::Sub::Privacy);
    }
}
