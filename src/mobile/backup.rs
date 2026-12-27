//! The same allowlist and JSON file as desktop. A picker result only opens a
//! review. Applying the reviewed values waits for the next eframe logic pass.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{self, TryRecvError};

use egui::{Align, Context, Id, pos2};

use super::super::{App, picking, settings_file};
use super::look::Role;
use super::parts::{M, Pen};
use super::settings::{self, Sub};
use crate::filepick;

type Values = BTreeMap<String, String>;

enum Request {
    Open,
    Export,
    Apply(Values),
}

enum Answer {
    Cancelled,
    Ready(Values),
    Saved,
    Failed(String),
}

struct Job {
    opening: bool,
    receive: mpsc::Receiver<Answer>,
}

#[derive(Default)]
pub struct State {
    request: Option<Request>,
    job: Option<Job>,
    review: Option<Values>,
    committing: Option<mpsc::Receiver<bool>>,
    note: Option<String>,
}

/// Leaving an import behind drops its receiver. A late result must never
/// replace the next file or push the listener back into Settings.
pub fn back(app: &mut App) {
    let state = &mut app.mobile.backup;
    match app.mobile.sub {
        Sub::BackupImport => {
            state.review = None;
            state.note = None;
        }
        Sub::Backup => {
            if state.job.as_ref().is_some_and(|job| job.opening) {
                state.job = None;
            }
            if matches!(state.request, Some(Request::Open)) {
                state.request = None;
            }
            if state.review.is_none() {
                state.note = None;
            }
        }
        _ => {}
    }
}

fn open() -> Answer {
    let dialog = filepick::FileDialog::new().set_title(tr!("settings-import-settings-title")).add_filter("JSON", &["json"]);
    let Some(path) = picking(|| dialog.pick_file()) else { return Answer::Cancelled };
    let answer = match settings_file::read(&path) {
        Ok(values) => Answer::Ready(values),
        Err(bad) => Answer::Failed(bad.say()),
    };
    // Only the Android picker makes a private copy. Release it once parsed.
    #[cfg(target_os = "android")]
    {
        let _ = std::fs::remove_file(&path);
        if let Some(dir) = path.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
    answer
}

/// Save in the destination directory first, preserving an old file if writing
/// fails. Android's target is private until finish returns from the picker.
fn write(path: &Path, text: &str) -> anyhow::Result<()> {
    let temp = path.with_file_name(format!(".umbra-settings-{}.tmp", uuid::Uuid::new_v4()));
    let mut out = std::fs::File::create_new(&temp)?;
    let saved = out.write_all(text.as_bytes()).and_then(|_| out.sync_all());
    drop(out);
    if let Err(e) = saved.and_then(|_| std::fs::rename(&temp, path)) {
        let _ = std::fs::remove_file(temp);
        return Err(e.into());
    }
    filepick::finish(path)
}

fn export(values: Values) -> Answer {
    let text = settings_file::export(|k| values.get(k).cloned());
    // Avoid producing a backup that the same app could never read.
    if text.len() as u64 > settings_file::MAX_BYTES || settings_file::parse(&text).is_err() {
        return Answer::Failed(tr!("phone-set-backup-invalid").to_owned());
    }
    let dialog = filepick::FileDialog::new().set_title(tr!("settings-export-settings-title"))
        .set_file_name("Umbra settings.json").add_filter("JSON", &["json"]);
    let path = match picking(|| filepick::save(dialog)) {
        Ok(Some(path)) => path,
        Ok(None) => return Answer::Cancelled,
        Err(_) => return Answer::Failed(tr!("phone-set-doc-failed").into()),
    };
    match write(&path, &text) {
        Ok(()) => Answer::Saved,
        Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::Interrupted) => Answer::Cancelled,
        Err(_) => Answer::Failed(tr!("phone-set-doc-failed").to_owned()),
    }
}

/// save_to uses mobile::Kept for fixed desktop options and saves phone prefs
/// separately. Only the keys the desktop exporter accepts leave this thread.
fn snapshot(app: &mut App, storage: &mut dyn eframe::Storage) -> Values {
    app.save_to(storage);
    settings_file::KEYS.iter().filter_map(|&k| Some((k.to_owned(), storage.get_string(k)?))).collect()
}

fn apply(app: &mut App, ctx: &Context, storage: &mut dyn eframe::Storage, values: Values) {
    // Queue the complete session with the reviewed preferences applied only
    // to the writer's copy. A failed import must never leak into an autosave.
    eframe::App::save(app, storage);
    let (send, receive) = mpsc::channel();
    app.mobile.backup.committing = Some(receive);
    app.mobile.backup.review = Some(values.clone());
    let ctx = ctx.clone();
    storage.commit_on_restart(values, Box::new(move |saved| {
        if send.send(saved).is_ok() && crate::platform::get().on_screen() {
            ctx.request_repaint();
        }
    }));
}

fn complete(app: &mut App) {
    let Some(commit) = &app.mobile.backup.committing else { return };
    let saved = match commit.try_recv() {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => false,
        Ok(saved) => saved,
    };
    app.mobile.backup.committing = None;
    if saved {
        app.imported = app.mobile.backup.review.take();
        if !app.settings_open || app.mobile.sub != Sub::Backup {
            app.toast(tr!("phone-set-backup-restart"));
        }
    } else {
        receive(app, Answer::Failed(tr!("phone-set-backup-write-error").into()));
    }
}

fn receive(app: &mut App, answer: Answer) {
    let here = app.settings_open && app.mobile.sub == Sub::Backup;
    let message = match answer {
        Answer::Cancelled => return,
        Answer::Ready(values) => {
            if here {
                app.mobile.backup.review = Some(values);
                app.mobile.sub = Sub::BackupImport;
            }
            return;
        }
        Answer::Saved => tr!("status-settings-exported").to_owned(),
        Answer::Failed(message) => message,
    };
    if !here {
        app.toast(message.clone());
    }
    if here || app.mobile.backup.review.is_some() {
        app.mobile.backup.note = Some(message);
    }
}

/// eframe's storage is borrowed on the logic thread. Pickers, JSON validation,
/// disk I/O and cloud-provider completion all run away from it.
pub fn poll(app: &mut App, ctx: &Context, frame: &mut eframe::Frame) {
    if app.mobile.backup.committing.is_some() {
        complete(app);
        return;
    }
    if let Some(job) = &app.mobile.backup.job {
        let done = match job.receive.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Answer::Failed(tr!("phone-set-backup-failed").into()),
        };
        app.mobile.backup.job = None;
        receive(app, done);
    }
    let Some(request) = app.mobile.backup.request.take() else { return };
    let Some(storage) = frame.storage_mut() else {
        if let Request::Apply(values) = request {
            app.mobile.backup.review = Some(values);
        }
        receive(app, Answer::Failed(tr!("phone-set-backup-unavailable").into()));
        return;
    };
    let values = match request {
        Request::Apply(values) => {
            apply(app, ctx, storage, values);
            return;
        }
        Request::Open => None,
        Request::Export => Some(snapshot(app, storage)),
    };
    let opening = values.is_none();
    let (send, receive) = mpsc::channel();
    let ctx = ctx.clone();
    let job = move || {
        let answer = values.map_or_else(open, export);
        if send.send(answer).is_ok() && crate::platform::get().on_screen() {
            ctx.request_repaint();
        }
    };
    match std::thread::Builder::new().name("settings file".into()).spawn(job) {
        Ok(_) => app.mobile.backup.job = Some(Job { opening, receive }),
        Err(_) => app.mobile.backup.note = Some(tr!("phone-set-backup-failed").into()),
    }
}

fn request(app: &mut App, ctx: &Context, request: Request) {
    app.mobile.backup.note = None;
    app.mobile.backup.request = Some(request);
    app.mobile.sub = Sub::Backup;
    ctx.request_repaint();
}

fn paragraph(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink2, pen.wide() - 2.0 * M, 12) + 22.0
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let page = app.mobile.sub;
    let id = Id::unique(("m-backup", page));
    let title = match page {
        Sub::BackupExport => tr!("settings-export-settings-title"),
        Sub::BackupImport => tr!("settings-import-settings-title"),
        _ => tr!("phone-set-backup-title"),
    };
    let mut y = settings::head(app, pen, id, at, title);
    if app.mobile.sub != page {
        return y;
    }
    if app.imported.is_some() {
        return paragraph(pen, y, tr!("phone-set-backup-restart"));
    }
    if app.mobile.backup.committing.is_some() {
        return paragraph(pen, y, tr!("phone-set-backup-saving"));
    }
    if app.mobile.backup.job.is_some() || app.mobile.backup.request.is_some() {
        return paragraph(pen, y, tr!("ui-loading"));
    }
    if page == Sub::Backup {
        if let Some(note) = &app.mobile.backup.note {
            y = paragraph(pen, y, note);
        }
        if app.mobile.backup.review.is_some() {
            if pen.pill(id.with("retry"), pen.left + M, y, tr!("ui-try-again"), true).0 {
                app.mobile.sub = Sub::BackupImport;
            }
            y += 58.0;
            if pen.pill(id.with("dismiss"), pen.left + M, y, tr!("ui-cancel"), false).0 {
                app.mobile.backup.review = None;
                app.mobile.backup.note = None;
            }
            return y + 48.0;
        }
        y = paragraph(pen, y, tr!("phone-set-backup-scope"));
        if settings::row(pen, y, id.with("export"), tr!("settings-export-settings-title"), "") {
            app.mobile.sub = Sub::BackupExport;
        }
        y += 56.0;
        if settings::row(pen, y, id.with("open"), tr!("settings-import-settings-title"), "") {
            request(app, pen.ui.ctx(), Request::Open);
        }
        return paragraph(pen, y + 72.0, tr!("phone-set-backup-review"));
    }
    let label = if page == Sub::BackupExport {
        y = paragraph(pen, y, tr!("phone-set-backup-private"));
        tr!("phone-set-backup-save")
    } else {
        let Some(values) = &app.mobile.backup.review else {
            app.mobile.sub = Sub::Backup;
            return y;
        };
        y = paragraph(pen, y, &tr!("phone-set-backup-replace", count = values.len()));
        // Surface privacy and automatic download changes before consent.
        for (key, title, current) in [
            ("listening_history", tr!("settings-history"), app.listening_on),
            ("hide_explicit", tr!("settings-hide-explicit-songs"), app.hide_explicit),
            ("restricted_mode", tr!("phone-set-content-restricted"), app.restricted_mode),
            ("download_liked", tr!("settings-download-liked"), app.download_liked),
            ("kept_cleanup", tr!("phone-set-offline-clean"), crate::downloads::cleanup()),
        ] {
            if let Some(value) = values.get(key)
                && (value == "1") != current
            {
                let value = if value == "1" { tr!("phone-on") } else { tr!("ui-off") };
                let line = format!("{title}  ·  {value}");
                y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Row, &line, pen.look.ink, pen.wide() - 2.0 * M, 4) + 12.0;
            }
        }
        if values.get("kept_cleanup").is_some_and(|v| v == "1") && !crate::downloads::cleanup() {
            y = paragraph(pen, y, tr!("phone-set-backup-delete"));
        }
        y = paragraph(pen, y, tr!("phone-set-backup-trust"));
        tr!("phone-set-backup-apply")
    };
    if pen.pill(id.with("confirm"), pen.left + M, y, label, true).0 {
        if page == Sub::BackupExport {
            request(app, pen.ui.ctx(), Request::Export);
        } else if let Some(values) = app.mobile.backup.review.take() {
            request(app, pen.ui.ctx(), Request::Apply(values));
        }
    }
    y += 58.0;
    if pen.pill(id.with("cancel"), pen.left + M, y, tr!("ui-cancel"), false).0 {
        super::nav::back(app, pen.ui.ctx());
    }
    y + 48.0
}

#[cfg(test)]
pub(super) fn stage_import(app: &mut App) {
    let value = |on: bool| if on { "0".to_owned() } else { "1".to_owned() };
    app.mobile.backup.review = Some(Values::from([
        ("listening_history".to_owned(), value(app.listening_on)),
        ("hide_explicit".to_owned(), value(app.hide_explicit)),
        ("download_liked".to_owned(), value(app.download_liked)),
    ]));
    app.mobile.sub = Sub::BackupImport;
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;
    use crate::ui::testing::Memory;

    #[derive(Default)]
    struct Deferred {
        live: Memory,
        finish: Option<Box<dyn FnOnce(bool) + Send>>,
    }

    impl eframe::Storage for Deferred {
        fn get_string(&self, key: &str) -> Option<String> {
            self.live.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.live.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.live.0.remove(key);
        }

        fn flush(&mut self) {}

        fn commit_on_restart(&mut self, values: Values, done: Box<dyn FnOnce(bool) + Send>) {
            assert_eq!(values["autoplay"], "0");
            self.finish = Some(done);
        }
    }

    #[test]
    fn backup_uses_current_phone_values_preserves_pc_preferences_and_omits_private_state() {
        let mut app = App::for_tests();
        let mut stored = Memory::default();
        for (key, value) in [("double_click_to_play", "1"), ("phone_haptics", "1"), ("token", "private")] {
            stored.0.insert(key.into(), value.into());
        }
        app.mobile.prefs.haptics = false;
        app.autoplay = false;
        let values = snapshot(&mut app, &mut stored);
        assert_eq!(values["phone_haptics"], "0");
        assert_eq!(values["autoplay"], "0");
        assert_eq!(values["double_click_to_play"], "1");
        for key in ["token", "session", "download_dir", "output_device", "account_cache"] {
            assert!(!values.contains_key(key));
        }
        let text = settings_file::export(|k| values.get(k).cloned());
        assert_eq!(settings_file::parse(&text).unwrap(), values);
    }

    #[test]
    fn import_waits_for_confirmation_then_survives_autosave_until_restart() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let mut stored = Deferred::default();
        let size = [480.0, 1067.0];
        let mut now = 0.1;
        app.settings_open = true;
        app.mobile.sub = Sub::Backup;
        app.autoplay = true;
        let text = r#"{"app":"Umbra settings","version":1,"settings":{"autoplay":"0","phone_haptics":"0","session":"unknown","double_click_to_play":"1"}}"#;
        let values = settings_file::parse(text).unwrap();
        receive(&mut app, Answer::Ready(values.clone()));
        assert_eq!(app.mobile.sub, Sub::BackupImport);
        assert!(app.imported.is_none());
        let id = Id::unique(("m-backup", Sub::BackupImport));
        tap(&mut app, &mut now, size, id.with("confirm"));
        let Some(Request::Apply(confirmed)) = app.mobile.backup.request.take() else { panic!("no confirmation") };
        assert_eq!(confirmed, values);
        apply(&mut app, &ctx, &mut stored, confirmed);
        complete(&mut app);
        assert!(app.imported.is_none());
        assert_eq!(stored.live.0["autoplay"], "1");
        stored.finish.take().unwrap()(true);
        complete(&mut app);
        let mut stored = stored.live;
        app.save_to(&mut stored);
        assert!(app.autoplay);
        assert_eq!(stored.0["autoplay"], "0");
        assert_eq!(stored.0["phone_haptics"], "0");
        assert_eq!(stored.0["double_click_to_play"], "1");
        assert!(!app.imported.as_ref().unwrap().contains_key("session"));
        let reopened = App::for_tests_with(&stored);
        assert!(!reopened.autoplay && !reopened.mobile.prefs.haptics);
        assert!(!reopened.double_click_to_play);
        assert!(reopened.imported.is_none());
    }

    #[test]
    fn a_failed_import_preserves_the_session_and_can_be_retried() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        let mut stored = Deferred::default();
        app.settings_open = true;
        app.mobile.sub = Sub::Backup;
        app.autoplay = true;
        let values = Values::from([("autoplay".to_owned(), "0".to_owned())]);
        apply(&mut app, &ctx, &mut stored, values.clone());
        app.settings_open = false;
        stored.finish.take().unwrap()(false);
        complete(&mut app);
        app.save_to(&mut stored);
        assert_eq!(stored.live.0["autoplay"], "1");
        assert!(app.imported.is_none() && app.mobile.backup.note.is_some());
        assert_eq!(app.mobile.backup.review.as_ref(), Some(&values));
        app.settings_open = true;
        let retry = Id::unique(("m-backup", Sub::Backup)).with("retry");
        let mut now = 0.1;
        tap(&mut app, &mut now, [360.0, 640.0], retry);
        assert_eq!(app.mobile.sub, Sub::BackupImport);
        assert!(app.imported.is_none());
    }

    #[test]
    fn back_cancels_both_confirmations_and_rejects_late_answers() {
        let mut app = App::for_tests();
        let ctx = app.ctx.clone();
        app.settings_open = true;
        for (i, page) in [Sub::BackupExport, Sub::BackupImport].into_iter().enumerate() {
            app.mobile.sub = page;
            app.mobile.backup.review = (page == Sub::BackupImport).then(|| Values::from([("autoplay".to_owned(), "0".to_owned())]));
            app.frame([360.0, 640.0], i as f64 + 0.1);
            assert!(super::super::nav::back(&mut app, &ctx));
            assert_eq!(app.mobile.sub, Sub::Backup);
            assert!(app.mobile.backup.review.is_none() && app.mobile.backup.request.is_none());
            assert!(app.imported.is_none());
        }
        let (send, receive) = mpsc::channel();
        app.mobile.backup.job = Some(Job { opening: true, receive });
        assert!(super::super::nav::back(&mut app, &ctx));
        assert!(send.send(Answer::Ready(Values::default())).is_err());
        assert_eq!(app.mobile.sub, Sub::Advanced);
    }
}
