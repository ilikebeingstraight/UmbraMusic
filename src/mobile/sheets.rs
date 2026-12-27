//! The one sheet every plain question is asked on. Back always means Cancel.

use egui::{Align, Color32, Context, Id, Rect, Sense, Shape, Stroke, pos2, vec2};

use super::super::{App, BackupPrompt, Dialog, flow::{Backup, Question}, pages, theme_store, widgets};
use super::look::{self, Role};
use super::motion::Feel;
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{M, Pen};
use crate::platform::Haptic;
use crate::theme;

pub fn active(app: &App) -> bool {
    !app.move_downloads.moving() && match &app.dialog {
        Some(d) => matches!(d, Dialog::ConfirmDelete { .. } | Dialog::ConfirmClearHistory | Dialog::ConfirmClearCache | Dialog::ConfirmTheme(_)
            | Dialog::ConfirmSource(_) | Dialog::ConfirmAddDuplicates { .. }),
        None => !app.download_confirmations.is_empty() || (app.backup_prompt == BackupPrompt::Open && !app.backup_stream),
    }
}

pub fn back(app: &mut App, ctx: &Context) -> bool {
    if !active(app) {
        return false;
    }
    match app.next_question(ctx) {
        Some(Question::Backup) => app.answer_backup(Backup::NotNow),
        Some(Question::LargeDownload) => app.answer_large_download(false),
        Some(Question::Dialog) => answer(app, ctx, false),
        None => return false,
    }
    reset(&mut app.mobile.touch);
    need(ctx, Need::Next, "question");
    true
}

fn answer(app: &mut App, ctx: &Context, yes: bool) {
    let Some(dialog) = app.dialog.take() else { return };
    if !yes {
        if matches!(dialog, Dialog::ConfirmSource(_)) {
            app.source_url.clear();
        }
        return;
    }
    match dialog {
        Dialog::ConfirmDelete { .. } if !app.logged_in => app.toast(tr!("status-signed-out")),
        Dialog::ConfirmDelete { .. } if app.offline => app.toast(tr!("nav-offline")),
        Dialog::ConfirmDelete { id, .. } => app.delete_soon(id),
        Dialog::ConfirmClearCache => app.clear_cache(ctx),
        Dialog::ConfirmClearHistory => app.listening.clear(),
        Dialog::ConfirmSource(source) => pages::add_source(app, source),
        Dialog::ConfirmTheme(slug) => app.install_theme(slug, false),
        _ => app.dialog = Some(dialog),
    }
}

/// Called after menu::question has asked for the next dialog and handled its own questions.
pub fn show(app: &mut App, pen: &mut Pen) {
    if app.move_downloads.moving() {
        return;
    }
    let Some(d) = app.dialog.as_ref() else { return };
    let id = Id::unique(("m-confirm", std::mem::discriminant(d)));
    let (id, title, body, yes, destructive) = match d {
        Dialog::ConfirmDelete { id: list, title } => (
            id.with(list), tr!("dialog-delete-playlist-title"), tr!("dialog-delete-playlist-body", title = title.as_str()), tr!("ui-delete"), true,
        ),
        Dialog::ConfirmClearHistory => (
            id, tr!("dialog-clear-history-title"), tr!("phone-play-confirm-history").to_owned(), tr!("settings-clear"), true,
        ),
        Dialog::ConfirmClearCache => {
            let body = match app.storage.known() {
                Some(n) => tr!("dialog-cache-freed-size", size = crate::cache::size_text(n)),
                None => tr!("dialog-cache-frees-space").to_owned(),
            };
            (id, tr!("dialog-clear-cache-title"), body, tr!("settings-clear"), true)
        }
        Dialog::ConfirmSource(s) => (
            id.with((&s.id, s.host())), tr!("dialog-add-source-title"), tr!("dialog-add-source-body", name = s.name.as_str(), host = s.host()), tr!("dialog-add-source"), false,
        ),
        Dialog::ConfirmTheme(slug) => {
            let (title, body, yes) = theme_store::theme_link_question(slug);
            (id.with(slug), title, body, yes, false)
        }
        _ => return,
    };
    if let Some(on) = confirm(pen, id, title, &body, yes, destructive) {
        answer(app, pen.ui.ctx(), on);
    }
}

pub(super) fn reset(touch: &mut super::touch::Touch) {
    touch.kick(Id::unique("m-confirm-rise"), 0.0);
    touch.nudge(Id::unique("m-confirm-scroll"), -f32::MAX, 0.0);
}

/// Use a distinct id for each target: a finger already down can't accept a replacement.
pub fn confirm(pen: &mut Pen, id: Id, title: &str, body: &str, yes: &str, destructive: bool) -> Option<bool> {
    let ctx = pen.ui.ctx().clone();
    let look = pen.look.clone();
    let screen = pen.screen;
    let width = (screen.width() - 2.0 * M).min(440.0);
    let inner = width - 2.0 * M;
    let heading = widgets::galley_wrapped(pen.ui, title, look::typed(Role::Heading, look.text).font, look.ink, inner, usize::MAX);
    let copy = widgets::galley_wrapped(pen.ui, body, look::typed(Role::Body, look.text).font, look.ink2, inner, usize::MAX);
    let len = heading.size().y + 12.0 + copy.size().y;
    // Keep both answers within reach even if the question needs to scroll.
    let bottom = pen.bottom.max(crate::platform::get().insets().keyboard);
    let safe = screen.height() - pen.top - bottom;
    let visible = len.min((safe - 190.0).max(44.0));
    let high = 24.0 + visible + 22.0 + 48.0 + 8.0 + 48.0 + 18.0;
    let up = pen.touch.spring(&ctx, Id::unique("m-confirm-rise"), 1.0, 0.0, Feel::LINE).clamp(0.0, 1.0);
    let y = screen.bottom() - bottom - high - ((safe - high) * 0.28).min(110.0) + 22.0 * (1.0 - up);
    let card = Rect::from_min_size(pos2(screen.center().x - width / 2.0, y), vec2(width, high));
    pen.layer = 4;
    pen.touch.zone(id, screen, pen.layer, Kind::Pull { up: false, down: false });
    let outside = pen.tap(id.with("outside"), screen).tapped;
    pen.ui.interact(card, id, Sense::click());
    pen.ui.painter().rect_filled(screen, 0.0, theme::with_alpha(Color32::BLACK, 0.70 * up));
    pen.ui.set_opacity(up);
    pen.raised(card, 32.0, 0.6);
    let view = Rect::from_min_size(card.min + vec2(M, 24.0), vec2(inner, visible));
    let scroll = Id::unique("m-confirm-scroll");
    let offset = if visible < len { pen.touch.roll(&ctx, scroll, view, pen.layer, false, Some(len), 0.0) } else { 0.0 };
    let painter = pen.ui.painter().with_clip_rect(view);
    let at = view.min - vec2(0.0, offset);
    painter.galley(at + vec2(0.0, heading.size().y + 12.0), copy, look.ink2);
    painter.galley(at, heading, look.ink);
    let first = Rect::from_min_size(pos2(view.left(), view.bottom() + 22.0), vec2(inner, 48.0));
    let second = first.translate(vec2(0.0, 56.0));
    let on = pen.tap(id.with("yes"), first);
    let no = pen.tap(id.with("no"), second);
    let fill = if destructive { Color32::from_rgb(255, 164, 154) } else { look.ink };
    let fill = theme::lerp_color(fill, look.ink2, on.press);
    pen.ui.painter().add(Shape::convex_polygon(widgets::squircle(first.shrink(1.5 * on.press), 22.0), fill, Stroke::NONE));
    pen.write(first.center(), Align::Center, Role::Row, yes, look.canvas, inner - 20.0);
    pen.raised(second.shrink(1.5 * no.press), 22.0, no.press);
    pen.write(second.center(), Align::Center, Role::Row, tr!("ui-cancel"), look.ink, inner - 20.0);
    pen.settle();
    if !(on.tapped || no.tapped || outside) || pen.touch.taken {
        return None;
    }
    if on.tapped {
        super::haptic::play(Haptic::Confirm);
    }
    reset(pen.touch);
    need(&ctx, Need::Next, "question");
    Some(on.tapped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;
    use crate::ui::mobile::nav;

    #[test]
    fn back_cancels_the_front_question_only() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        app.settings_open = true;
        app.backup_prompt = BackupPrompt::Open;
        app.source_url = "https://example.org/private".into();
        app.dialog = Some(Dialog::ConfirmSource(crate::sources::UserSource {
            id: "local".into(), name: "Library".into(), url: app.source_url.clone(), enabled: true, allow_downloads: false,
        }));
        assert!(nav::back(&mut app, &ctx));
        assert!(app.source_url.is_empty() && app.dialog.is_none() && app.settings_open);
        assert!(matches!(app.next_question(&ctx), Some(Question::Backup)));
        assert!(nav::back(&mut app, &ctx));
        assert!(!app.backup_stream && !active(&app) && app.settings_open);
        app.dialog = Some(Dialog::Description { title: "List".into(), text: "Songs".into() });
        assert!(!back(&mut app, &ctx) && app.dialog.is_some());
    }

    #[test]
    fn a_playlist_delete_waits_for_undo_and_checks_the_account() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        for (logged_in, offline) in [(false, false), (true, true), (true, false)] {
            app.logged_in = logged_in;
            app.offline = offline;
            app.dialog = Some(Dialog::ConfirmDelete { id: "PL1".into(), title: "Library".into() });
            answer(&mut app, &ctx, true);
            assert_eq!(app.undo.is_some(), logged_in && !offline);
        }
        app.undo();
        assert!(!app.asked().iter().any(|r| matches!(r, Req::DeletePlaylist(_))));
    }

    #[test]
    fn both_answers_stay_in_reach_with_a_long_title() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            for yes in [false, true] {
                let mut app = App::for_tests();
                app.logged_in = true;
                app.dialog = Some(Dialog::ConfirmDelete { id: "PL1".into(), title: "Live in Berlin ".repeat(100) });
                app.frame(size, 0.0);
                app.screen_off(1.0, |_| {});
                let out = app.frame(size, 0.4);
                let label = if yes { tr!("ui-delete") } else { tr!("ui-cancel") };
                let pos = out.shapes.iter().find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
                    _ => None,
                }).expect("answer");
                let i = crate::platform::get().insets();
                assert!(pos.y - 24.0 >= i.top && pos.y + 24.0 <= size[1] - i.bottom);
                for (time, pressed) in [(0.5, true), (0.53, false)] {
                    let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                    app.frame_with(size, time, vec![egui::Event::PointerMoved(pos), button]);
                }
                assert!(app.dialog.is_none());
                assert_eq!(app.undo.is_some(), yes);
            }
        }
    }
}
