//! Installed themes and the public gallery. A file, a download and a removal
//! all name the theme in a review sheet before changing anything.

use egui::{Align, Color32, Id, Rect, Stroke, StrokeKind, pos2, vec2};

use super::super::{App, theme_store};
use super::look::Role;
use super::parts::{ICON_SHARE, Icon, M, Pen};
use super::{pace, settings};
use crate::platform::{self, Share};
use crate::theme::{self, icon};
use crate::{preset, themes_site};

#[derive(Default)]
pub struct State {
    review: Option<Review>,
    retry: bool,
}

enum Review {
    Import { id: String, json: String },
    Remove(String),
}

pub(super) fn entry(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    if settings::row(pen, y, Id::unique("m-community"), tr!("phone-lib-themes"), "") {
        app.mobile.sub = settings::Sub::Themes;
    }
    y + 64.0
}

pub(super) fn active(app: &App) -> bool {
    app.mobile.themes.review.is_some()
}

pub(super) fn back(app: &mut App) -> bool {
    app.mobile.themes.review.take().is_some()
}

/// The shared picker keeps reads off the UI thread and caps their size.
/// Only a safe id goes in the prompt. Installation validates the entire file.
pub(in super::super) fn picked(app: &mut App, id: Option<String>, json: String) {
    if !app.settings_open || app.mobile.sub != settings::Sub::Themes {
        return;
    }
    let Some(id) = id.filter(|id| json.len() <= preset::MAX_THEME_BYTES && preset::valid_id(id)) else {
        app.toast(tr!("themes-failed-invalid"));
        return;
    };
    if app.theme_installing(&id) {
        app.toast(tr!("phone-lib-themes-picking"));
    } else {
        app.mobile.themes.review = Some(Review::Import { id, json });
    }
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let key = Id::unique("m-themes");
    let mut y = settings::head(app, pen, key, at, tr!("phone-lib-themes"));
    let site = themes_site::gallery_url();
    let gap = 12.0;
    let w = pen.wide() - 2.0 * M;
    let first = if site.is_some() { (w - gap) * 0.5 } else { w };
    let r = Rect::from_min_size(pos2(pen.left + M, y), vec2(first, 90.0));
    if tool(pen, key.with("import"), r, icon::FOLDER_OPEN, tr!("themes-import")) {
        app.pick_theme_file(pen.ui.ctx());
    }
    if let Some(url) = &site && tool(pen, key.with("browse"), r.translate(vec2(first + gap, 0.0)), icon::LINK, tr!("themes-browse")) {
        platform::get().open_url(url);
    }
    y = r.bottom() + 24.0;
    let installed = preset::installed();
    if !installed.is_empty() {
        y = pen.heading(y, key, tr!("themes-installed"), None, None).0;
        for p in installed {
            y = local(app, pen, y, key.with(&p.id), p);
        }
        y += 22.0;
    }
    if site.is_none() {
        return y;
    }

    let retry = std::mem::take(&mut app.mobile.themes.retry);
    let (cards, loading, failed) = app.phone_gallery(pen.ui.ctx(), retry);
    y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Heading, tr!("themes-top"), pen.look.ink, w, 2) + 18.0;
    if loading && cards.is_empty() {
        return pen.waiting(y, 4);
    }
    if failed && !loading {
        y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, tr!("themes-failed-unreachable"), pen.look.ink2, w, 4) + 8.0;
        if pen.pill(key.with("retry"), pen.left + M, y, tr!("ui-try-again"), false).0 {
            app.mobile.themes.retry = true;
            pace::need(pen.ui.ctx(), pace::Need::Next, "theme retry");
        }
        y += 68.0;
    }
    let width = (w - gap) * 0.5;
    let height = width * 0.625 + 78.0 * pen.look.text;
    for (i, card) in cards.iter().enumerate() {
        let x = pen.left + M + (i % 2) as f32 * (width + gap);
        let y = y + (i / 2) as f32 * height;
        let area = Rect::from_min_size(pos2(x, y), vec2(width, height - 8.0));
        if pen.sees(area) {
            remote(app, pen, area, key.with(("card", &card.slug)), card);
        }
    }
    y + cards.len().div_ceil(2) as f32 * height
}

fn tool(pen: &mut Pen, id: Id, r: Rect, mark: char, label: &str) -> bool {
    let tap = pen.tap(id, r);
    pen.raised(r, 22.0, tap.press);
    pen.draw_icon(r.center_top() + vec2(0.0, 23.0), Icon::Glyph(mark), 22.0, pen.look.ink);
    pen.lines(r.center_top() + vec2(0.0, 44.0), Align::Center, Role::Body, label, pen.look.ink2, r.width() - 10.0, 2);
    tap.tapped
}

fn local(app: &mut App, pen: &mut Pen, y: f32, key: Id, p: &preset::Preset) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 78.0));
    if !pen.sees(rect) {
        return rect.bottom();
    }
    let at = rect.right_center() - vec2(20.0, 0.0);
    let tap = pen.tap(key, rect.with_max_x(at.x - 26.0));
    let image = Rect::from_min_size(rect.min + vec2(0.0, 10.0), vec2(84.0, 58.0)).shrink(tap.press * 1.5);
    let url = app.theme_image(&p.id);
    art(pen, image, url.as_deref(), Some(p), app.theme_id == p.id);
    let x = rect.left() + 98.0;
    let w = at.x - 26.0 - x;
    let busy = app.theme_installing(&p.id);
    let by = if busy { tr!("phone-lib-themes-picking").to_owned() } else if p.creators.is_empty() { p.id.clone() } else { p.creators.join(", ") };
    pen.write(pos2(x, y + 27.0), Align::Min, Role::Row, name(p), pen.look.ink, w);
    pen.write(pos2(x, y + 51.0), Align::Min, Role::Small, &by, pen.look.ink3, w);
    if tap.tapped && !busy {
        app.set_theme(&p.id);
    }
    if !busy && pen.icon(key.with("remove"), at, Icon::Glyph(icon::TRASH_2), 20.0, pen.look.ink2) {
        app.mobile.themes.review = Some(Review::Remove(p.id.clone()));
    }
    rect.bottom()
}

fn name(p: &preset::Preset) -> &str {
    if p.name.trim().is_empty() { &p.id } else { &p.name }
}

fn share_url(id: &str) -> Option<String> {
    if !preset::valid_id(id) {
        return None;
    }
    Some(format!("{}/theme/{id}", themes_site::base()?))
}

fn remote(app: &mut App, pen: &mut Pen, rect: Rect, key: Id, c: &themes_site::Card) {
    let busy = app.theme_installing(&c.slug);
    let installed = preset::is_installed(&c.slug);
    let tap = pen.tap(key, rect);
    let pic = rect.with_max_y(rect.top() + rect.width() * 0.625);
    let url = c.image.as_deref().and_then(themes_site::image_url);
    let known = installed.then(|| preset::get(&c.slug));
    art(pen, pic.shrink(tap.press * 2.0), url.as_deref(), known, app.theme_id == c.slug);
    let x = rect.left();
    let w = rect.width();
    let y = pic.bottom();
    let size = pen.look.text;
    let downloads = tr!("themes-downloads", count = c.downloads);
    let caption = if busy { tr!("phone-lib-themes-picking") } else if installed { tr!("themes-installed") } else { &downloads };
    pen.write(pos2(x, y + 16.0 * size), Align::Min, Role::Row, &c.name, pen.look.ink, w);
    pen.write(pos2(x, y + 37.0 * size), Align::Min, Role::Small, &c.owner, pen.look.ink2, w - 39.0);
    pen.write(pos2(x, y + 55.0 * size), Align::Min, Role::Label, caption, pen.look.ink3, w - 39.0);
    let share = pos2(rect.right() - 15.0, y + 44.0 * size);
    if pen.icon(key.with("share"), share, ICON_SHARE, 18.0, pen.look.ink2) {
        if let Some(url) = share_url(&c.slug) {
            platform::get().share(Share::Text(url));
        }
    } else if tap.tapped && !busy {
        if installed {
            app.set_theme(&c.slug);
        } else {
            app.ask_theme_link(c.slug.clone());
        }
    }
}

fn art(pen: &Pen, rect: Rect, url: Option<&str>, known: Option<&preset::Preset>, selected: bool) {
    let bg = known.map_or(pen.look.raised, preset::Preset::solid);
    let accent = known.map_or(pen.look.accent, |p| p.accent(pen.look.accent));
    let painter = pen.ui.painter();
    painter.rect_filled(rect, 14.0, bg);
    let side = rect.height();
    let at = rect.left_center() + vec2(side * 0.39, 0.0);
    painter.circle_filled(at, side * 0.25, theme::lerp_color(bg, accent, 0.8));
    painter.circle_filled(at, side * 0.09, bg);
    for (i, ratio) in [0.83, 0.6, 0.7].into_iter().enumerate() {
        let start = at + vec2(side * 0.36, side * (i as f32 * 0.11 - 0.14));
        let bar = Rect::from_min_size(start, vec2((rect.right() - start.x) * ratio, side * 0.05));
        painter.rect_filled(bar, 5.0, theme::lerp_color(bg, theme::on_fill(bg), if i == 0 { 0.8 } else { 0.35 }));
    }
    if let Some(url) = url && let Ok(egui::load::TexturePoll::Ready { texture }) = egui::Image::new(url).load_for_size(pen.ui.ctx(), rect.size()) {
        let ratio = texture.size.x / texture.size.y.max(1.0) * (rect.height() / rect.width());
        let crop = vec2(1.0 / ratio.max(1.0), ratio.min(1.0));
        egui::Image::from_texture(texture).uv(Rect::from_center_size(pos2(0.5, 0.5), crop)).corner_radius(14.0).paint_at(pen.ui, rect);
    }
    if selected {
        let at = rect.right_top() + vec2(-18.0, 18.0);
        painter.rect_stroke(rect, 14.0, Stroke::new(1.5, pen.look.ink), StrokeKind::Inside);
        painter.circle_filled(at, 12.0, Color32::WHITE);
        pen.draw_icon(at, Icon::Glyph(icon::CHECK), 17.0, Color32::BLACK);
    }
}

fn import_question(id: &str) -> (&'static str, String, &'static str) {
    if preset::is_builtin(id) {
        return theme_store::theme_link_question(id);
    }
    let mut body = tr!("phone-lib-themes-import", id = id);
    if preset::is_installed(id) {
        body.push_str("\n\n");
        body.push_str(&tr!("dialog-theme-link-replace", name = name(preset::get(id))));
    }
    (tr!("dialog-theme-link-title"), body, tr!("dialog-theme-link-install"))
}

pub(super) fn show(app: &mut App, pen: &mut Pen) {
    if app.dialog.is_some() || app.mobile.menu_open || super::uploads::asking(app) {
        return;
    }
    let Some(review) = &app.mobile.themes.review else { return };
    if !app.settings_open || app.mobile.sub != settings::Sub::Themes {
        app.mobile.themes.review = None;
        return;
    }
    let (key, question) = match review {
        Review::Import { id, .. } => (Id::unique(("m-import-theme", id)), import_question(id)),
        Review::Remove(id) => {
            let mut body = tr!("phone-lib-themes-remove-name", name = name(preset::get(id)));
            if app.theme_id == *id {
                body.push_str("\n\n");
                body.push_str(tr!("phone-lib-themes-reset"));
            }
            (Id::unique(("m-remove-theme", id)), (tr!("phone-lib-themes-remove"), body, tr!("themes-remove")))
        }
    };
    let (title, body, yes) = question;
    let destructive = matches!(review, Review::Remove(_));
    if let Some(ok) = super::sheets::confirm(pen, key, title, &body, yes, destructive) && let Some(review) = app.mobile.themes.review.take() && ok {
        match review {
            Review::Remove(id) if preset::is_installed(&id) && !app.theme_installing(&id) => app.remove_theme(&id),
            Review::Import { id, json } if !app.theme_installing(&id) => app.import_theme(id, json),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Dialog, Page};

    #[test]
    fn only_a_gallery_id_can_be_shared() {
        for id in ["../other", "x/y", "x?q=1", ""] {
            assert!(share_url(id).is_none());
        }
        let url = share_url("midnight-drive").unwrap();
        assert_eq!(themes_site::theme_link(&url).as_deref(), Some("midnight-drive"));
    }

    #[test]
    fn import_waits_for_review_and_back_discards_it() {
        let mut app = App::for_tests();
        app.go(Page::Settings);
        app.mobile.sub = settings::Sub::Themes;
        let old = app.theme_id.clone();
        for bad in [r#"{"id":"../x"}"#, "not json", "{}"] {
            picked(&mut app, theme_store::id_in(bad), bad.into());
            assert!(!active(&app));
        }
        let file = r#"{"id":"phone-test-preview","name":"Midnight"}"#;
        picked(&mut app, theme_store::id_in(file), file.into());
        assert!(active(&app));
        let ctx = app.ctx.clone();
        assert!(super::super::nav::back(&mut app, &ctx));
        assert!(!active(&app));
        assert_eq!(app.theme_id, old);
        assert!(!preset::is_installed("phone-test-preview"));
        assert!(super::super::nav::back(&mut app, &ctx));
        assert_eq!(app.mobile.sub, settings::Sub::Appearance);
        picked(&mut app, theme_store::id_in(file), file.into());
        assert!(!active(&app));
    }

    #[test]
    fn a_slow_install_allows_back_and_a_failed_replacement_preserves_the_previous_theme() {
        use std::time::{Duration, Instant};
        const ID: &str = "phone-delayed-install";
        let mut app = App::for_tests();
        app.go(Page::Settings);
        app.mobile.sub = settings::Sub::Themes;
        let ctx = app.ctx.clone();
        let finish = |app: &mut App| {
            let until = Instant::now() + Duration::from_secs(8);
            while app.theme_installing(ID) {
                assert!(Instant::now() < until, "theme worker did not report back");
                std::thread::sleep(Duration::from_millis(5));
                app.themes_poll();
            }
        };
        let mut json = serde_json::json!({ "id": ID, "name": "First" }).to_string();
        json.push_str(&" ".repeat(preset::MAX_THEME_BYTES - json.len()));
        let resume = app.hold_theme_files();
        app.import_theme(ID.into(), json);
        app.frame([360.0, 640.0], 0.1);
        assert!(app.theme_installing(ID));
        assert!(!preset::is_installed(ID));
        assert!(super::super::nav::back(&mut app, &ctx));
        app.set_theme("classic");
        resume.send(()).unwrap();
        finish(&mut app);
        assert_eq!(app.mobile.sub, settings::Sub::Appearance);
        assert_eq!(app.theme_id, "classic");
        assert_eq!(preset::get(ID).name, "First");

        app.set_theme(ID);
        // A directory in the temporary file's place fails a replacement before the rename.
        let dir = preset::themes_dir(app.backend.data_dir());
        std::fs::create_dir(dir.join(format!("{ID}.json.part"))).unwrap();
        let replacement = serde_json::json!({ "id": ID, "name": "Second" }).to_string();
        app.import_theme(ID.into(), replacement);
        finish(&mut app);
        assert_eq!(app.theme_id, ID);
        assert_eq!(preset::get(ID).name, "First");
        let resume = app.hold_theme_files();
        app.remove_theme(ID);
        app.frame([480.0, 1067.0], 0.2);
        assert!(app.theme_installing(ID));
        assert_eq!(app.theme_id, ID);
        resume.send(()).unwrap();
        finish(&mut app);
        assert!(!preset::is_installed(ID));
        assert_eq!(app.theme_id, preset::DEFAULT_ID);
    }

    #[test]
    fn linked_theme_and_removal_can_be_declined() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let old = app.theme_id.clone();
        app.ask_theme_link("midnight-drive".to_owned());
        app.next_question(&ctx);
        assert!(matches!(app.dialog, Some(Dialog::ConfirmTheme(_))));
        assert!(super::super::nav::back(&mut app, &ctx));
        app.mobile.themes.review = Some(Review::Remove("example".into()));
        assert!(back(&mut app));
        assert!(!active(&app));
        assert_eq!(app.theme_id, old);
    }
}
