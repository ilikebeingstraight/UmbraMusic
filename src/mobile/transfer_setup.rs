//! Pick a source, choose its destination, then check the account and the changes
//! together before starting. The queue and the job belong to the shared transfer.

use std::sync::atomic::Ordering;

use egui::{Align, Context, Id, Margin, Rect, RichText, pos2, vec2};

use super::super::{App, Page, transfer};
use super::look::{self, Role};
use super::parts::{Icon, M, Pen, ROW};
use super::settings::{self, Sub};
use super::transfer_batch as batch;
use crate::theme::icon;
use crate::transfer::spotify::{Entry, Source};
use crate::transfer::{Account, Dest, Resumable};

#[derive(Default)]
pub struct Import {
    pub filter: String,
    picking: bool,
    prompt: Option<Prompt>,
    epoch: Option<u64>,
    login: Option<String>,
    pub(super) copies: Option<(usize, Vec<String>)>,
    pub(super) progress: Option<std::sync::Arc<super::transfer_run::Index>>,
}

enum Prompt {
    Start { jobs: Vec<(Source, Dest)>, spotify: Option<String>, sync: bool },
    Resume(Resumable),
    Discard(Resumable),
}

pub fn retry(app: &mut App, saved: Resumable) {
    app.mobile.import = Import {
        epoch: Some(app.backend.api().epoch()),
        login: app.transfer.spotify_scope(),
        prompt: Some(Prompt::Resume(saved)),
        ..Import::default()
    };
}

impl Import {
    pub fn step(&self) -> u8 {
        if self.picking { 1 } else if self.prompt.is_some() { 2 } else { 0 }
    }
}

fn id() -> Id {
    Id::unique("m-transfer-setup")
}

pub fn back(app: &mut App, ctx: &Context) -> bool {
    let field = ctx.memory(|m| m.focused());
    if let Some(at) = field.filter(|at| [id().with("link"), id().with("name"), batch::filter_id()].contains(at)) {
        ctx.memory_mut(|m| m.surrender_focus(at));
        return true;
    }
    if app.mobile.import.step() == 0 {
        return false;
    }
    app.mobile.import = Import::default();
    true
}

fn note(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Body, text, pen.look.ink3, pen.wide() - 2.0 * M, usize::MAX) + 12.0
}

fn field(pen: &mut Pen, y: f32, id: Id, glyph: char, value: &mut String, hint: &str) -> f32 {
    let rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 54.0));
    let focused = pen.ui.memory(|m| m.has_focus(id));
    if !focused && !pen.sees(rect) {
        return rect.bottom();
    }
    let look = pen.look.clone();
    pen.raised(rect, 24.0, if focused { 1.0 } else { 0.3 });
    pen.draw_icon(pos2(rect.left() + 25.0, rect.center().y), Icon::Glyph(glyph), 19.0, look.ink2);
    if pen.tap(id.with("box"), rect).tapped {
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    let inner = rect.shrink2(vec2(48.0, 0.0));
    let font = look::typed(Role::Row, look.text).font;
    let mut child = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    child.shrink_clip_rect(inner);
    child.add(egui::TextEdit::singleline(value).id(id).frame(egui::Frame::NONE).margin(Margin::ZERO)
        .font(font.clone()).text_color(look.ink).hint_text(RichText::new(hint).font(font).color(look.ink3)).desired_width(inner.width()));
    if !value.is_empty() && pen.icon(id.with("clear"), pos2(rect.right() - 24.0, rect.center().y), Icon::Glyph(icon::X), 18.0, look.ink2) {
        value.clear();
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    rect.bottom()
}

pub fn draw(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    let id = id();
    let of = app.transfer.clone();
    let epoch = app.backend.api().epoch();
    let login = app.transfer.spotify_scope();
    if !app.logged_in || app.mobile.import.epoch.is_some_and(|e| e != epoch || app.mobile.import.login != login) {
        app.mobile.import = Import::default();
        app.xfer.picked.clear();
    }
    if !app.logged_in {
        y = note(pen, y, tr!("transfer-intro"));
        let busy = app.signing_in.load(Ordering::Acquire);
        let action = if busy { tr!("ui-loading") } else { tr!("settings-sign-in-with-google") };
        let (end, tapped) = pen.card(y + 12.0, id, "YouTube Music", tr!("transfer-youtube-account"), action);
        if tapped && !busy {
            app.start_sign_in(pen.ui.ctx());
        }
        return end;
    }
    app.mobile.import.epoch = Some(epoch);
    app.mobile.import.login = login;
    of.ensure_account(&app.backend);
    if let Some(prompt) = app.mobile.import.prompt.take() {
        return confirm(app, pen, y, prompt);
    }
    let account = of.account.lock().unwrap().clone();
    if app.mobile.import.picking {
        if let Account::SignedIn { library, .. } = &account {
            return batch::picker(app, pen, y, library);
        }
        app.mobile.import.picking = false;
    }
    if settings::row(pen, y, id.with("synced"), tr!("sync-title"), "") {
        app.go(Page::Settings);
        app.mobile.sub = Sub::Synced;
    }
    y += 66.0;
    for saved in of.recoveries(&app.backend) {
        let (end, prompt) = recovery(pen, y, saved);
        if let Some(prompt) = prompt {
            app.mobile.import.prompt = Some(prompt);
        }
        y = end + 26.0;
    }
    y = pen.heading(y, id.with("what"), tr!("transfer-step-what"), None, None).0;
    let previous = app.xfer.link.clone();
    y = field(pen, y, id.with("link"), icon::LINK, &mut app.xfer.link, tr!("phone-set-transfer-link")) + 12.0;
    if previous != app.xfer.link {
        app.xfer.picked.clear();
    }
    let mut pasted = None;
    let link = app.xfer.link.trim();
    if !link.is_empty() {
        of.look_up(&app.backend, link);
        let found = of.lookup.lock().unwrap().clone().filter(|(l, _)| l == link);
        match found.and_then(|(_, result)| result) {
            Some(Ok(entry)) => pasted = Some(entry),
            Some(Err(e)) => {
                y = note(pen, y, &e);
                if Source::parse(link).is_ok() {
                    if pen.pill(id.with("retry"), pen.left + M, y, tr!("ui-try-again"), false).0 {
                        *of.lookup.lock().unwrap() = None;
                        of.look_up(&app.backend, link);
                    }
                    y += 58.0;
                }
            }
            None => y = note(pen, y, tr!("transfer-looking-up")),
        }
    }
    let mut chosen = Vec::new();
    let mut spotify = None;
    match &account {
        Account::SignedIn { name, library } => {
            spotify = Some(name.clone());
            if library.is_empty() {
                y = note(pen, y, tr!("transfer-empty-library"));
            } else {
                if settings::row(pen, y, id.with("library"), tr!("phone-set-transfer-select"), name) {
                    app.mobile.import.picking = true;
                    app.mobile.import.filter.clear();
                }
                y += 62.0;
                if let Some(sources) = batch::resolve(library, &app.xfer.picked) {
                    chosen = sources;
                } else {
                    app.xfer.picked.clear();
                }
            }
        }
        Account::Unknown | Account::Loading => y = note(pen, y, tr!("transfer-loading-library")),
        Account::SignedOut | Account::Failed(_) => {
            let (why, label) = match &account {
                Account::Failed(why) => (why.as_str(), tr!("ui-try-again")),
                _ => (tr!("transfer-private-sign-in"), tr!("transfer-sign-in-spotify")),
            };
            let (end, tapped) = pen.card(y, id.with("spotify"), "Spotify", why, label);
            if tapped && !of.retry(&app.backend) {
                app.start_spotify_sign_in(pen.ui.ctx());
            }
            y = end + 16.0;
        }
    }
    if let Some(entry) = &pasted {
        chosen = vec![entry];
    }
    let Some(first) = chosen.first() else {
        app.xfer.name_for = None;
        return y;
    };
    if chosen.len() == 1 {
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), ROW * pen.look.text.max(1.0)));
        batch::source(pen, rect, first);
        if pen.icon(id.with("remove"), pos2(pen.right - M - 14.0, rect.center().y), Icon::Glyph(icon::X), 18.0, pen.look.ink3) {
            app.xfer.link.clear();
            app.xfer.picked.clear();
            app.xfer.name_for = None;
            return rect.bottom();
        }
        y = rect.bottom() + 20.0;
        if first.source == Source::Liked && spotify.is_none() {
            return note(pen, y, tr!("transfer-sign-in-liked"));
        }
    }
    y = destination(app, pen, y, &chosen);
    if chosen.iter().any(|e| e.source == Source::Liked) {
        app.xfer.keep_synced = false;
    } else {
        let (end, tapped) = settings::toggle(pen, y, id.with("sync"), tr!("sync-keep"), tr!("sync-keep-desc"), app.xfer.keep_synced);
        if tapped {
            app.xfer.keep_synced = !app.xfer.keep_synced;
        }
        y = end + 12.0;
    }
    if pen.pill(id.with("review"), pen.left + M, y, tr!("phone-set-transfer-review"), true).0 {
        let jobs = batch::jobs(&chosen, app.xfer.to_liked, &app.xfer.name);
        app.mobile.import.prompt = Some(Prompt::Start { jobs, spotify, sync: app.xfer.keep_synced });
    }
    y + 48.0
}

fn destination(app: &mut App, pen: &mut Pen, y: f32, entries: &[&Entry]) -> f32 {
    let id = id().with("where");
    let mut y = pen.heading(y + 12.0, id, tr!("transfer-step-where"), None, None).0 - 4.0;
    let [entry] = entries else {
        y = note(pen, y, &tr!("transfer-batch-pending", count = entries.len()));
        y = note(pen, y, tr!("transfer-batch-destination"));
        return note(pen, y, tr!("transfer-batch-sequence"));
    };
    let offer = batch::offers_likes(entry);
    if app.xfer.name_for.as_ref() != Some(&entry.source) {
        app.xfer.name_for = Some(entry.source.clone());
        app.xfer.name = tr!("transfer-from-spotify", name = entry.name.as_str());
        app.xfer.to_liked = offer;
    }
    if offer {
        let (end, tapped) = settings::toggle(pen, y, id.with("liked"), tr!("transfer-dest-liked"), tr!("transfer-dest-liked-desc"), app.xfer.to_liked);
        if tapped {
            app.xfer.to_liked = !app.xfer.to_liked;
        }
        y = end;
    }
    if !offer || !app.xfer.to_liked {
        y = note(pen, y, tr!("transfer-private-playlist"));
        y = field(pen, y, self::id().with("name"), icon::LIST_MUSIC, &mut app.xfer.name, tr!("transfer-name-hint")) + 12.0;
    }
    if let Some(n) = entry.count {
        let seconds = (n as u64 / 20).max(5);
        y = note(pen, y, &tr!("phone-set-transfer-estimate", count = n.to_string(), time = transfer::fmt_secs(seconds)));
    }
    y
}

fn recovery(pen: &mut Pen, y: f32, saved: Resumable) -> (f32, Option<Prompt>) {
    let id = id().with(("saved", saved.source.key()));
    let heading = tr!("transfer-pick-up", name = saved.name.as_str());
    let y = y + pen.lines(pos2(pen.left + M, y), Align::Min, Role::Heading, &heading, pen.look.ink, pen.wide() - 2.0 * M, 3) + 10.0;
    let mut y = if saved.total == 0 { y } else {
        note(pen, y, &tr!("transfer-resume-progress", done = saved.searched.to_string(), total = saved.total.to_string()))
    };
    if !saved.remaining.is_empty() {
        y = note(pen, y, &tr!("transfer-batch-pending", count = saved.remaining.len()));
    }
    if saved.uncertain {
        y = note(pen, y, tr!("phone-set-safe-uncertain"));
        let discard = pen.pill(id.with("discard"), pen.left + M, y, tr!("transfer-discard"), false).0;
        return (y + 48.0, discard.then_some(Prompt::Discard(saved)));
    }
    let (end, response) = pair(pen, y, id, tr!("transfer-resume"), tr!("transfer-discard"));
    (end, response.map(|resume| if resume { Prompt::Resume(saved) } else { Prompt::Discard(saved) }))
}

fn pair(pen: &mut Pen, mut y: f32, id: Id, left: &str, right: &str) -> (f32, Option<bool>) {
    let x = pen.left + M;
    let first = pen.pill(id.with("first"), x, y, left, true).0;
    let mut next = x + pen.pill_width(left) + 12.0;
    if next + pen.pill_width(right) > pen.right - M {
        next = x;
        y += 58.0;
    }
    let second = pen.pill(id.with("second"), next, y, right, false).0;
    (y + 48.0, (first || second).then_some(first))
}

fn destination_name(dest: &Dest) -> &str {
    match dest {
        Dest::Liked => tr!("nav-liked-songs"),
        Dest::Playlist(name) if name.is_empty() => tr!("transfer-name-hint"),
        Dest::Playlist(name) => name,
    }
}

fn confirm(app: &mut App, pen: &mut Pen, y: f32, prompt: Prompt) -> f32 {
    let id = id().with("confirm");
    let discard = matches!(prompt, Prompt::Discard(_));
    if let Prompt::Resume(row) | Prompt::Discard(row) = &prompt
        && !app.transfer.owns(&app.backend, row)
    {
        return note(pen, y, tr!("transfer-error-account-changed"));
    }
    let header = if discard { tr!("phone-set-transfer-discard") } else { tr!("phone-set-transfer-review") };
    let mut y = pen.heading(y + 8.0, id, header, None, None).0;
    if !discard {
        let account = app.account_name.as_deref().unwrap_or("YouTube Music");
        y = note(pen, y, &tr!("phone-set-transfer-account", account = account));
    }
    if let Prompt::Resume(row) | Prompt::Discard(row) = &prompt {
        if row.uncertain {
            y = note(pen, y, tr!("phone-set-safe-uncertain"));
        }
        for (_, dest) in &row.remaining {
            y = note(pen, y, destination_name(dest));
        }
    }
    let action = match &prompt {
        Prompt::Discard(saved) => {
            y = note(pen, y, &tr!("phone-set-transfer-discard-why", name = saved.name.as_str()));
            tr!("transfer-discard").to_owned()
        }
        Prompt::Resume(saved) => {
            y = note(pen, y, &tr!("phone-set-transfer-resume", name = saved.name.as_str(), dest = destination_name(&saved.dest)));
            tr!("transfer-resume").to_owned()
        }
        Prompt::Start { jobs, sync, .. } => {
            if jobs.iter().any(|(_, dest)| matches!(dest, Dest::Playlist(_))) {
                y = note(pen, y, tr!("phone-set-transfer-private"));
            }
            if jobs.iter().any(|(_, dest)| *dest == Dest::Liked) {
                y = note(pen, y, tr!("transfer-dest-liked-desc"));
            }
            if *sync {
                y = note(pen, y, tr!("sync-keep-desc"));
            }
            let conflicts = app.transfer.recoveries(&app.backend).into_iter()
                .filter(|s| jobs.iter().any(|(source, _)| s.contains(source))).collect::<Vec<_>>();
            if !conflicts.is_empty() {
                y = note(pen, y, tr!("phone-set-safe-existing"));
                for row in conflicts {
                    y = note(pen, y, &row.name);
                }
                if !pen.pill(id.with("back"), pen.left + M, y, tr!("ui-cancel"), false).0 {
                    app.mobile.import.prompt = Some(prompt);
                }
                return y + 52.0;
            }
            for (i, (_, dest)) in jobs.iter().enumerate() {
                let name = format!("{}. {}", i + 1, destination_name(dest));
                y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Row, &name, pen.look.ink, pen.wide() - 2.0 * M, 3) + 10.0;
            }
            if jobs.len() == 1 { tr!("transfer-start").to_owned() } else { tr!("transfer-start-batch", count = jobs.len().to_string()) }
        }
    };
    if !discard && app.transfer.checking().is_some() {
        app.mobile.import.prompt = Some(prompt);
        return note(pen, y + 10.0, tr!("sync-checking"));
    }
    let (end, answer) = pair(pen, y + 16.0, id, tr!("ui-cancel"), &action);
    match answer {
        None => app.mobile.import.prompt = Some(prompt),
        Some(false) => apply(app, prompt),
        Some(true) => {}
    }
    end
}

fn apply(app: &mut App, prompt: Prompt) {
    let epoch = app.backend.api().epoch();
    if !app.logged_in || app.mobile.import.epoch != Some(epoch) || app.mobile.import.login != app.transfer.spotify_scope() {
        app.toast(tr!("transfer-error-account-changed"));
        return;
    }
    match prompt {
        Prompt::Discard(saved) => {
            app.transfer.discard_saved(&app.backend, &saved);
            return;
        }
        Prompt::Resume(saved) => {
            if saved.uncertain || !app.transfer.owns(&app.backend, &saved) {
                app.toast(tr!("transfer-error-account-changed"));
                return;
            }
            app.xfer.pending = saved.queue();
            app.xfer.batch_epoch = epoch;
            app.xfer.keep_synced = saved.sync;
            app.xfer.completed.clear();
            transfer::reset_run(app);
            app.transfer.start(&app.backend, saved.source, saved.dest, true, false);
        }
        Prompt::Start { jobs, spotify, sync } => {
            let same_account = match &*app.transfer.account.lock().unwrap() {
                Account::SignedIn { name, .. } => spotify.as_ref() == Some(name),
                _ => spotify.is_none() && !jobs.iter().any(|(s, _)| *s == Source::Liked),
            };
            if !same_account {
                app.toast(tr!("phone-set-transfer-changed"));
                return;
            }
            app.xfer.completed.clear();
            app.xfer.keep_synced = sync;
            app.xfer.pending = jobs.into();
            app.xfer.batch_epoch = epoch;
            if let Some((source, dest)) = app.xfer.pending.pop_front() {
                if !app.transfer.start_batch(&app.backend, source, dest, sync, &app.xfer.pending) {
                    app.xfer.pending.clear();
                    return;
                }
                transfer::reset_run(app);
            }
        }
    }
    app.xfer.picked.clear();
    app.xfer.name_for = None;
    app.xfer.link.clear();
    app.mobile.import = Import::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;

    #[test]
    fn signed_out_shows_a_sign_in_without_starting_a_job() {
        let mut app = App::for_tests();
        app.go(Page::Transfer);
        app.frame([360.0, 640.0], 0.1);
        assert!(app.ctx.read_response(id().with("card")).is_some());
        assert!(app.transfer.job.lock().unwrap().is_none());
    }

    #[test]
    fn picking_and_checking_the_destination_make_no_account_changes() {
        let mut app = App::for_tests();
        let (size, mut now) = ([480.0, 1067.0], 0.0);
        app.logged_in = true;
        let entry = Entry { name: "Mix".into(), source: Source::Playlist("set".into()), owner: "Someone".into(), count: Some(20), art: None };
        *app.transfer.account.lock().unwrap() = Account::SignedIn { name: "Listener".into(), library: vec![entry] };
        app.go(Page::Transfer);
        tap(&mut app, &mut now, size, id().with("library"));
        assert_eq!(app.mobile.import.step(), 1);
        tap(&mut app, &mut now, size, Id::unique("m-transfer-pick").with("set"));
        tap(&mut app, &mut now, size, Id::unique("m-transfer-pick").with("done"));
        tap(&mut app, &mut now, size, id().with("review"));
        assert_eq!(app.mobile.import.step(), 2);
        tap(&mut app, &mut now, size, id().with("confirm").with("first"));
        assert_eq!(app.mobile.import.step(), 0);
        assert_eq!(app.xfer.picked, [Source::Playlist("set".into())]);
        assert!(app.xfer.pending.is_empty() && app.transfer.job.lock().unwrap().is_none());
    }

    #[test]
    fn saved_progress_survives_back_from_discard() {
        let mut app = App::for_tests();
        app.logged_in = true;
        *app.transfer.account.lock().unwrap() = Account::SignedOut;
        let row = Resumable::sample();
        app.go(Page::Transfer);
        app.mobile.import.prompt = Some(Prompt::Discard(row));
        assert!(matches!(app.mobile.import.prompt, Some(Prompt::Discard(_))));
        let ctx = app.ctx.clone();
        assert!(super::super::nav::back(&mut app, &ctx));
        assert!(app.mobile.import.prompt.is_none() && app.transfer.job.lock().unwrap().is_none());
        assert_eq!(app.page, Page::Transfer);
    }
}

#[cfg(test)]
impl Import {
    pub(super) fn picker() -> Self {
        Self { picking: true, ..Default::default() }
    }

    pub(super) fn review(jobs: Vec<(Source, Dest)>, spotify: String) -> Self {
        Self { prompt: Some(Prompt::Start { jobs, spotify: Some(spotify), sync: true }), ..Default::default() }
    }

    pub(super) fn discard(saved: Resumable) -> Self {
        Self { prompt: Some(Prompt::Discard(saved)), ..Default::default() }
    }
}
