//! User-supplied audio sources, in the order playback asks them. An address
//! can contain a token. Only the name and host go on the list and the question.

use std::time::Duration;

use egui::{Align, Context, Id, pos2};
use tokio::sync::oneshot::{self, error::TryRecvError};

use super::super::{App, pages::{self, SourceChange}};
use super::look::Role;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen};
use super::settings::{self, Sub};
use super::{nav, network};
use crate::sources::{self, AddError, UserSource};
use crate::theme::icon;

enum Question {
    Add(UserSource),
    Remove(usize, UserSource),
}

type Answer = Result<Option<UserSource>, AddError>;

struct Check {
    // None checks an address before asking to add it. Some tests a saved one.
    row: Option<usize>,
    reply: oneshot::Receiver<Answer>,
}

#[derive(Default)]
pub struct State {
    generation: Option<u64>,
    check: Option<Check>,
    tested: Option<(usize, Result<(), AddError>)>,
    question: Option<Question>,
}

fn field() -> Id {
    Id::unique("m-source-address")
}

fn forget(app: &mut App, ctx: &Context) {
    app.source_url.clear();
    ctx.memory_mut(|m| m.surrender_focus(field()));
    ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(field()));
}

/// Dropping the receiver cancels the request even if Back took another route.
/// A row number has meaning only within the list that was tested.
pub fn update(app: &mut App, ctx: &Context) {
    saved(app);
    let active = app.settings_open && matches!(app.mobile.sub, Sub::Sources | Sub::ConfirmSource);
    if !active {
        if app.mobile.sources.generation.is_some() {
            forget(app, ctx);
            app.source_note = None;
            app.mobile.sources = State::default();
        }
        return;
    }
    let generation = sources::changes();
    let state = &mut app.mobile.sources;
    if state.generation.replace(generation).is_some_and(|was| was != generation) {
        state.check = None;
        state.tested = None;
        state.question = None;
    }
    if app.mobile.sub == Sub::Sources {
        state.question = None;
    } else if state.question.is_none() {
        app.mobile.sub = Sub::Sources;
    }
}

fn check(app: &mut App, ctx: &Context, row: Option<usize>, url: String) {
    let (mut send, reply) = oneshot::channel();
    app.mobile.sources.check = Some(Check { row, reply });
    app.mobile.sources.tested = None;
    app.source_note = None;
    ctx.memory_mut(|m| m.surrender_focus(field()));
    let backend = app.backend.clone();
    app.backend.spawn(async move {
        let answer = tokio::select! {
            biased;
            _ = send.closed() => return,
            result = async {
                if row.is_some() {
                    sources::test(&url).await.map(|_| None)
                } else {
                    sources::check(&url).await.map(Some)
                }
            } => result,
        };
        if send.send(answer).is_ok() {
            backend.wake();
        }
    });
}

fn finish(app: &mut App, ctx: &Context, list: &[UserSource]) {
    let Some(check) = &mut app.mobile.sources.check else { return };
    let result = match check.reply.try_recv() {
        Ok(answer) => answer,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Closed) => Err(AddError::Unreachable),
    };
    let row = check.row;
    app.mobile.sources.check = None;
    if app.mobile.sources.generation != Some(sources::changes()) {
        return;
    }
    need(ctx, Need::Next, "source checked");
    if let Some(i) = row {
        app.mobile.sources.tested = Some((i, result.map(|_| ())));
    } else if let Ok(Some(source)) = result {
        forget(app, ctx);
        if pages::asks_before_adding(list, &source) {
            app.mobile.sources.question = Some(Question::Add(source));
            app.mobile.sub = Sub::ConfirmSource;
        } else {
            app.source_note = Some((false, tr!("settings-source-already-added").into()));
        }
    } else if let Err(e) = result {
        app.source_note = Some((false, pages::source_error(e).into()));
    }
}

pub type Saving = std::sync::mpsc::Receiver<anyhow::Result<Option<String>>>;

fn save(app: &mut App, list: Vec<UserSource>, added: Option<String>) {
    if app.mobile.source_save.is_some() {
        return;
    }
    let dir = app.backend.data_dir().to_owned();
    let backend = app.backend.clone();
    let (send, receive) = std::sync::mpsc::channel();
    app.mobile.source_save = Some(receive);
    app.mobile.sources.check = None;
    app.mobile.sources.tested = None;
    let _ = std::thread::Builder::new().name("audio sources".into()).spawn(move || {
        let result = sources::save(&dir, &list).map(|()| added);
        if send.send(result).is_ok() && crate::platform::get().on_screen() {
            backend.wake();
        }
    });
}

fn saved(app: &mut App) {
    let Some(rx) = &app.mobile.source_save else { return };
    let result = match rx.try_recv() {
        Ok(value) => value,
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Err(_) => Err(anyhow::anyhow!(tr!("ui-try-again"))),
    };
    app.mobile.source_save = None;
    match result {
        Ok(added) => {
            app.clear_staged();
            app.backend.sources_changed();
            app.prefetch_next();
            app.source_note = added.map(|s| (true, s));
        }
        Err(e) => {
            let error = tr!("settings-source-save-failed", error = format!("{e:#}"));
            if app.settings_open && app.mobile.sub == Sub::Sources {
                app.source_note = Some((false, error));
            } else {
                app.toast(error);
            }
        }
    }
}

fn change(app: &mut App, list: &[UserSource], action: SourceChange) {
    app.mobile.sources.check = None;
    app.mobile.sources.tested = None;
    if app.mobile.sources.generation != Some(sources::changes()) {
        return;
    }
    let mut list = list.to_vec();
    action.apply(&mut list);
    save(app, list, None);
}

fn confirm(app: &mut App, pen: &mut Pen, at: f32, id: Id) -> f32 {
    let (title, body, yes) = match &app.mobile.sources.question {
        Some(Question::Add(s)) => (
            tr!("dialog-add-source-title"),
            tr!("dialog-add-source-body", name = s.name.as_str(), host = s.host()),
            tr!("dialog-add-source"),
        ),
        Some(Question::Remove(_, s)) => (
            tr!("phone-set-src-remove"),
            tr!("phone-set-src-forget", name = s.name.as_str(), host = s.host()),
            tr!("ui-remove"),
        ),
        None => {
            app.mobile.sub = Sub::Sources;
            return pen.top;
        }
    };
    let mut y = settings::head(app, pen, id, at, title);
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, &body, pen.look.ink2, w, usize::MAX) + 24.0;
    let cancel = pen.pill(id.with("cancel"), x, y, tr!("ui-cancel"), true).0;
    let width = pen.pill_width(yes).min(w);
    if pen.pill_width(tr!("ui-cancel")) + 12.0 + width > w {
        y += 60.0;
    }
    let accepted = pen.pill(id.with("yes"), pen.right - M - width, y, yes, false).0;
    if app.mobile.sub == Sub::ConfirmSource && (cancel || accepted) {
        let question = app.mobile.sources.question.take();
        nav::back(app, pen.ui.ctx());
        if accepted && app.mobile.sources.generation == Some(sources::changes()) {
            match question {
                Some(Question::Add(s)) => {
                    let mut list = sources::current().to_vec();
                    if pages::asks_before_adding(&list, &s) {
                        let added = tr!("settings-source-added", name = s.name.as_str(), host = s.host());
                        list.push(s);
                        save(app, list, Some(added));
                    }
                }
                Some(Question::Remove(i, s)) => {
                    let list = sources::current();
                    if list.get(i) == Some(&s) {
                        change(app, &list, SourceChange::Remove(i));
                    }
                }
                None => {}
            }
        }
    }
    y + 48.0
}

fn source_row(app: &mut App, pen: &mut Pen, y: f32, row: Id, list: &[UserSource], i: usize) -> f32 {
    let source = &list[i];
    let x = pen.left + M;
    let host = source.host();
    let detail = if source.allow_downloads { host } else { format!("{host} · {}", tr!("phone-set-src-play-only")) };
    let (mut y, tapped) = settings::toggle(pen, y, row, &source.name, &detail, source.enabled);
    if tapped {
        change(app, list, SourceChange::Switch(i, !source.enabled));
    }
    let testing = app.mobile.sources.check.as_ref().is_some_and(|c| c.row == Some(i));
    let label = if testing { tr!("ui-cancel") } else { tr!("settings-test") };
    let wrap = pen.pill_width(label) + 152.0 > pen.wide() - 2.0 * M;
    let visible = y <= pen.screen.bottom() && y + 102.0 >= pen.screen.top();
    if visible && pen.pill(row.with("test"), x, y, label, false).0 {
        if testing {
            app.mobile.sources.check = None;
        } else {
            check(app, pen.ui.ctx(), Some(i), source.url.clone());
        }
    }
    if wrap {
        y += 54.0;
    }
    let right = pen.right - M - 24.0;
    if visible && i > 0 && pen.icon(row.with("up"), pos2(right - 96.0, y + 24.0), Icon::Glyph(icon::CHEVRON_UP), 22.0, pen.look.ink) {
        change(app, list, SourceChange::Swap(i, i - 1));
    }
    if visible && i + 1 < list.len() && pen.icon(row.with("down"), pos2(right - 48.0, y + 24.0), Icon::Glyph(icon::CHEVRON_DOWN), 22.0, pen.look.ink) {
        change(app, list, SourceChange::Swap(i, i + 1));
    }
    if visible && pen.icon(row.with("remove"), pos2(right, y + 24.0), Icon::Glyph(icon::TRASH_2), 20.0, pen.look.ink2) {
        app.mobile.sources.check = None;
        app.mobile.sources.question = Some(Question::Remove(i, source.clone()));
        app.mobile.sub = Sub::ConfirmSource;
        forget(app, pen.ui.ctx());
    }
    y += 58.0;
    if testing {
        y = network::note(pen, y, tr!("settings-checking"));
    } else if let Some((j, result)) = app.mobile.sources.tested && i == j {
        y = network::note(pen, y, match result {
            Ok(()) => tr!("settings-source-answered"),
            Err(e) => pages::source_error(e),
        });
    }
    y
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-sources");
    if app.mobile.sub == Sub::ConfirmSource {
        return confirm(app, pen, at, id.with("ask"));
    }
    let mut y = settings::head(app, pen, id, at, tr!("settings-sources"));
    if app.mobile.sub != Sub::Sources {
        return y;
    }
    if !sources::loaded() || app.mobile.source_save.is_some() {
        need(pen.ui.ctx(), Need::In(Duration::from_millis(250)), "read sources");
        return network::note(pen, y, tr!("ui-loading"));
    }
    let list = sources::current();
    let x = pen.left + M;
    let note = if list.is_empty() { tr!("phone-set-src-start") } else { tr!("settings-sources-note") };
    y = network::note(pen, y, note);
    if matches!(app.mobile.sources.check, Some(Check { row: None, .. })) {
        y = network::note(pen, y, tr!("settings-checking"));
        if pen.pill(id.with("cancel"), x, y, tr!("ui-cancel"), false).0 {
            app.mobile.sources.check = None;
            forget(app, pen.ui.ctx());
        }
        y += 60.0;
    } else {
        let (end, changed) = network::address(pen, y, field(), tr!("settings-source-address"), &mut app.source_url);
        if changed {
            app.source_note = None;
        }
        y = network::note(pen, end + 10.0, tr!("phone-set-src-trial"));
        if !app.source_url.trim().is_empty() {
            if pen.pill(id.with("add"), x, y, tr!("phone-set-src-check"), true).0 {
                let url = app.source_url.trim().to_owned();
                check(app, pen.ui.ctx(), None, url);
            }
            y += 60.0;
        }
    }
    if let Some((_, text)) = &app.source_note {
        y = network::note(pen, y, text);
    }
    let had_error = matches!(app.source_note, Some((false, _)));
    for i in 0..list.len() {
        y = source_row(app, pen, y, id.with(i), &list, i);
    }
    if !had_error && matches!(app.source_note, Some((false, _))) {
        pen.top_wanted = true;
    }
    if !list.is_empty() {
        let on = sources::downloads();
        let (end, tapped) = settings::toggle(pen, y + 10.0, id.with("downloads"), tr!("settings-sources-downloads"), tr!("phone-set-src-downloads"), on);
        if tapped {
            sources::set_downloads(!on);
        }
        y = end + pen.lines(pos2(x, end), Align::Min, Role::Body, tr!("settings-sources-downloads-desc"), pen.look.ink3, pen.wide() - 2.0 * M, usize::MAX);
    }
    finish(app, pen.ui.ctx(), &list);
    y
}

#[cfg(test)]
pub(super) fn scenes(mut capture: impl FnMut(&str, &mut super::super::testing::Tested)) {
    let mut app = App::for_tests();
    let radio = UserSource {
        url: "https://radio.example.org".into(),
        name: "Community Radio".into(),
        id: "community-radio".into(),
        enabled: true,
        allow_downloads: false,
    };
    (app.settings_open, app.mobile.sub) = (true, Sub::Sources);
    sources::stage_sources(&[]);
    capture("sources", &mut app);
    app.mobile.sources.question = Some(Question::Add(radio.clone()));
    app.mobile.sub = Sub::ConfirmSource;
    capture("source-add", &mut app);
    sources::stage_sources(std::slice::from_ref(&radio));
    app.mobile.sub = Sub::Sources;
    capture("sources-saved", &mut app);
    app.mobile.sources.question = Some(Question::Remove(0, radio));
    app.mobile.sub = Sub::ConfirmSource;
    capture("source-remove", &mut app);
    sources::stage_sources(&[]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;

    fn example() -> UserSource {
        UserSource {
            url: "https://music.invalid/private-key".into(),
            name: "Example".into(),
            id: "example".into(),
            enabled: true,
            allow_downloads: false,
        }
    }

    #[test]
    fn successful_check_asks_first_and_both_questions_can_be_cancelled() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        (app.settings_open, app.mobile.sub) = (true, Sub::Sources);
        update(&mut app, &ctx);
        app.source_url = example().url;
        let (send, reply) = oneshot::channel();
        app.mobile.sources.check = Some(Check { row: None, reply });
        send.send(Ok(Some(example()))).unwrap();
        finish(&mut app, &ctx, &[]);
        assert!(app.source_url.is_empty());
        assert!(matches!(app.mobile.sources.question, Some(Question::Add(_))));
        assert_eq!(app.mobile.sub, Sub::ConfirmSource);
        let cancel = Id::unique("m-sources").with("ask").with("cancel");
        let mut now = 0.0;
        tap(&mut app, &mut now, [360.0, 640.0], cancel);
        assert_eq!(app.mobile.sub, Sub::Sources);
        assert!(app.mobile.sources.question.is_none());
        app.mobile.sub = Sub::ConfirmSource;
        app.mobile.sources.question = Some(Question::Remove(0, example()));
        tap(&mut app, &mut now, [480.0, 1067.0], cancel);
        assert_eq!(app.mobile.sub, Sub::Sources);
        assert!(app.mobile.sources.question.is_none());
    }

    #[test]
    fn back_cancels_the_check_and_a_saved_row_cannot_inherit_a_test() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        (app.settings_open, app.mobile.sub) = (true, Sub::Sources);
        update(&mut app, &ctx);
        app.source_url = example().url;
        let (send, reply) = oneshot::channel();
        app.mobile.sources.check = Some(Check { row: None, reply });
        nav::back(&mut app, &ctx);
        update(&mut app, &ctx);
        assert!(send.is_closed() && app.source_url.is_empty());
        assert!(send.send(Ok(Some(example()))).is_err());
        app.mobile.sub = Sub::Sources;
        let (send, reply) = oneshot::channel();
        app.mobile.sources.generation = Some(u64::MAX);
        app.mobile.sources.check = Some(Check { row: Some(0), reply });
        send.send(Ok(None)).unwrap();
        finish(&mut app, &ctx, &[example()]);
        assert!(app.mobile.sources.tested.is_none());
    }

    #[test]
    fn duplicate_and_rejected_addresses_never_reach_confirmation() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        (app.settings_open, app.mobile.sub) = (true, Sub::Sources);
        for answer in [Ok(Some(example())), Err(AddError::Insecure)] {
            update(&mut app, &ctx);
            let (send, reply) = oneshot::channel();
            app.mobile.sources.check = Some(Check { row: None, reply });
            send.send(answer).unwrap();
            finish(&mut app, &ctx, &[example()]);
            let (ok, text) = app.source_note.take().unwrap();
            assert!(!ok && !text.contains("private-key"));
            assert!(app.mobile.sources.question.is_none());
            assert_eq!(app.mobile.sub, Sub::Sources);
        }
    }
}
