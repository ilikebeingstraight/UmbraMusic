//! Connections send listening activity only after sign-in. The token editor lives
//! on this page and forgets its text and undo history when the listener leaves.

use egui::{Align, Context, Id, Margin, Rect, RichText, TextEdit, pos2, vec2};
use tokio::sync::{oneshot, watch};

use super::super::App;
use super::look::{self, Role};
use super::parts::{M, Pen};
use super::settings::{self, Sub};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Service { LastFm, ListenBrainz }

impl Service {
    fn name(self) -> &'static str {
        match self {
            Self::LastFm => "Last.fm",
            Self::ListenBrainz => "ListenBrainz",
        }
    }

    fn disconnect(self, app: &mut App) {
        match self {
            Self::LastFm => app.lastfm_sign_out(),
            Self::ListenBrainz => app.listenbrainz_sign_out(),
        }
    }
}

enum Ask {
    Disconnect(Service),
    Server { host: String, plain: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode { Visible, Hidden, Cancel }

struct Attempt {
    service: Service,
    mode: watch::Sender<Mode>,
    done: oneshot::Receiver<Result<String, String>>,
}

#[derive(Default)]
pub struct State {
    pending: Option<Attempt>,
    ask: Option<Ask>,
    editor: Option<Context>,
    focus: Option<Id>,
    keyboard: f32,
}

fn token_id() -> Id {
    Id::unique("m-listenbrainz-token")
}

fn clear(app: &mut App) {
    app.mobile.scrobbling.ask = None;
    app.mobile.scrobbling.focus = None;
    app.listenbrainz_token.clear();
    if let Some(ctx) = app.mobile.scrobbling.editor.take() {
        app.listenbrainz_server.clear();
        let token = token_id();
        ctx.memory_mut(|m| {
            m.surrender_focus(token);
            m.surrender_focus(token.with("server"));
        });
        TextEdit::store_state(&ctx, token, Default::default());
        TextEdit::store_state(&ctx, token.with("server"), Default::default());
    }
}

/// Poll a browser sign-in only while the app is visible. Cancel drops its future.
async fn visible<T>(job: impl Future<Output = T>, mut mode: watch::Receiver<Mode>) -> Option<T> {
    tokio::pin!(job);
    loop {
        let state = *mode.borrow_and_update();
        if state == Mode::Cancel {
            return None;
        }
        tokio::select! {
            biased;
            change = mode.changed() => if change.is_err() { return None; },
            result = &mut job, if state == Mode::Visible => return Some(result),
        }
    }
}

fn connect(app: &mut App, service: Service) {
    if app.mobile.scrobbling.pending.is_some() {
        return;
    }
    let server = app.listenbrainz_server.trim().to_owned();
    let token = if service == Service::ListenBrainz { std::mem::take(&mut app.listenbrainz_token) } else { String::new() };
    clear(app);
    let (mode, updates) = watch::channel(Mode::Visible);
    let (result, done) = oneshot::channel();
    app.mobile.scrobbling.pending = Some(Attempt { service, mode, done });
    let backend = app.backend.clone();
    app.backend.spawn(async move {
        let http = backend.http();
        let login = async {
            match service {
                Service::LastFm => crate::lastfm::sign_in(&http).await,
                Service::ListenBrainz => crate::listenbrainz::connect(&http, &server, token.trim()).await,
            }
        };
        let response = visible(login, updates).await;
        // A server error can include the submitted address. Only show known messages.
        match response {
            Some(r) => {
                let sent = result.send(r.map_err(|e| {
                    let text = e.to_string();
                    [tr!("settings-lastfm-not-allowed"), tr!("settings-listenbrainz-token-refused"), tr!("settings-listenbrainz-not-a-server")]
                        .into_iter().find(|&s| s == text).unwrap_or(tr!("phone-lib-connect-failed")).to_owned()
                }));
                if matches!(sent, Err(Ok(_))) {
                    match service {
                        Service::LastFm => crate::lastfm::sign_out(),
                        Service::ListenBrainz => crate::listenbrainz::sign_out(),
                    }
                }
            }
            None => drop(result),
        }
        backend.wake();
    });
}

/// Run before the shared scrobble sync so its existing notices and session handling
/// serve the phone as well. A cancellation racing a successful login wins.
pub fn sync(app: &mut App) {
    let here = app.settings_open && app.mobile.sub == Sub::Connections;
    if !here && (app.mobile.scrobbling.editor.is_some() || app.mobile.scrobbling.ask.is_some()) {
        clear(app);
    }
    let Some(a) = &mut app.mobile.scrobbling.pending else { return };
    let next = if !here { Mode::Cancel } else if app.window_hidden { Mode::Hidden } else { Mode::Visible };
    a.mode.send_if_modified(|mode| {
        if *mode == Mode::Cancel || *mode == next {
            return false;
        }
        *mode = next;
        true
    });
    let result = match a.done.try_recv() {
        Err(oneshot::error::TryRecvError::Empty) => return,
        Err(oneshot::error::TryRecvError::Closed) => None,
        Ok(result) => Some(result),
    };
    let (service, canceled) = (a.service, *a.mode.borrow() == Mode::Cancel);
    app.mobile.scrobbling.pending = None;
    if let Some(r) = result {
        if canceled {
            if r.is_ok() {
                service.disconnect(app);
            }
        } else {
            let slot = if service == Service::LastFm { &app.lastfm_result } else { &app.listenbrainz_result };
            *slot.lock().unwrap() = Some(r);
        }
    }
}

fn cancel(app: &mut App) {
    if let Some(a) = &app.mobile.scrobbling.pending {
        a.mode.send_replace(Mode::Cancel);
    }
    clear(app);
}

pub fn back(app: &mut App, ctx: &Context) -> bool {
    if !app.settings_open || app.np_open || app.mobile.sub != Sub::Connections {
        return false;
    }
    if app.mobile.scrobbling.ask.take().is_some() {
        return true;
    }
    if app.mobile.scrobbling.pending.is_some() {
        cancel(app);
        return true;
    }
    for id in [token_id(), token_id().with("server")] {
        if ctx.memory(|m| m.has_focus(id)) {
            ctx.memory_mut(|m| m.surrender_focus(id));
            return true;
        }
    }
    clear(app);
    false
}

/// Confirm the destination before sending a token to a custom server.
fn server(input: &str) -> Option<Ask> {
    let url = crate::listenbrainz::server_url(input)?;
    Some(Ask::Server { host: url.authority().into(), plain: url.scheme() == "http" })
}

fn buttons(pen: &mut Pen, y: f32, key: Id, action: &str) -> (f32, bool, bool) {
    let x = pen.left + M;
    let (yes, w) = pen.pill(key.with("yes"), x, y, action, true);
    let beside = w + 12.0 + pen.pill_width(tr!("ui-cancel")) <= pen.wide() - 2.0 * M;
    let (x, y) = if beside { (x + w + 12.0, y) } else { (x, y + 56.0) };
    let no = pen.pill(key.with("no"), x, y, tr!("ui-cancel"), false).0;
    (y + 60.0, yes, no)
}

fn question(app: &mut App, pen: &mut Pen, mut y: f32, key: Id) -> f32 {
    let Some(ask) = &app.mobile.scrobbling.ask else { return y };
    let (text, action) = match ask {
        Ask::Disconnect(s) => (tr!("phone-lib-disconnect", service = s.name()), tr!("settings-disconnect")),
        Ask::Server { host, plain } => {
            let mut text = tr!("phone-lib-send-token", host = host.as_str());
            if *plain {
                text.push(' ');
                text.push_str(tr!("phone-lib-cleartext"));
            }
            (text, tr!("settings-connect"))
        }
    };
    y += pen.lines(pos2(pen.left + M, y), Align::Min, Role::Heading, &text, pen.look.ink, pen.wide() - 2.0 * M, 12) + 22.0;
    let (end, yes, no) = buttons(pen, y, key.with("confirm"), action);
    if yes {
        match app.mobile.scrobbling.ask.take() {
            Some(Ask::Disconnect(s)) => s.disconnect(app),
            Some(Ask::Server { .. }) => connect(app, Service::ListenBrainz),
            None => {}
        }
    } else if no {
        clear(app);
    }
    end
}

fn field(pen: &mut Pen, y: f32, id: Id, text: &mut String, hint: &str, secret: bool) -> f32 {
    let look = pen.look.clone();
    let mut rect = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 52.0));
    if crate::platform::PHONE {
        let label = tr!("phone-lib-paste");
        let w = pen.pill_width(label);
        if pen.pill(id.with("paste"), rect.right() - w, y + 2.0, label, false).0 && let Some(s) = crate::platform::get().paste() {
            *text = s.trim().to_owned();
        }
        rect.max.x -= w + 8.0;
    }
    let tap = pen.tap(id.with("field"), rect);
    pen.raised(rect, 20.0, tap.press);
    if tap.tapped {
        pen.ui.memory_mut(|m| m.request_focus(id));
    }
    let inner = rect.shrink2(vec2(15.0, 0.0));
    let font = look::typed(Role::Body, look.text).font;
    let mut ui = pen.ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    ui.set_clip_rect(inner.intersect(pen.ui.clip_rect()));
    ui.add(TextEdit::singleline(text).id(id).password(secret).font(font.clone()).text_color(look.ink)
        .frame(egui::Frame::NONE).margin(Margin::ZERO).hint_text(RichText::new(hint).font(font).color(look.ink3)).desired_width(inner.width()));
    y + 64.0
}

fn form(app: &mut App, pen: &mut Pen, mut y: f32, key: Id) -> f32 {
    app.mobile.scrobbling.editor = Some(pen.ui.ctx().clone());
    let x = pen.left + M;
    let w = pen.wide() - 2.0 * M;
    let link = Rect::from_min_size(pos2(x, y), vec2(w, 48.0));
    if pen.tap(key.with("token"), link).tapped {
        crate::platform::get().open_url("https://listenbrainz.org/settings/");
    }
    pen.write(link.left_center(), Align::Min, Role::Row, tr!("settings-listenbrainz-token-link"), pen.look.ink, w);
    y = field(pen, link.bottom(), token_id(), &mut app.listenbrainz_token, tr!("settings-user-token"), true);
    let token_end = y;
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("settings-listenbrainz-server-hint"), pen.look.ink3, w, 4) + 10.0;
    y = field(pen, y, token_id().with("server"), &mut app.listenbrainz_server, tr!("settings-listenbrainz-server"), false);
    let focus = [token_id(), token_id().with("server")].into_iter().find(|&id| pen.ui.memory(|m| m.has_focus(id)));
    let keyboard = crate::platform::get().insets().keyboard;
    let state = &app.mobile.scrobbling;
    if let Some(id) = focus && (state.focus != focus || keyboard != state.keyboard) {
        let edge = if id == token_id() { token_end } else { y };
        let by = edge - pen.screen.bottom() + keyboard.max(pen.bottom + 150.0) + 32.0;
        if by > 0.0 {
            pen.touch.nudge(super::nav::page_id(app), by, pen.screen.height());
        }
    }
    app.mobile.scrobbling.focus = focus;
    app.mobile.scrobbling.keyboard = keyboard;
    if app.listenbrainz_token.trim().is_empty() {
        return y;
    }
    let (end, yes, no) = buttons(pen, y, key, tr!("settings-connect"));
    if yes {
        let dest = app.listenbrainz_server.trim();
        if dest.is_empty() {
            pen.top_wanted = true;
            connect(app, Service::ListenBrainz);
        } else if let Some(ask) = server(dest) {
            app.mobile.scrobbling.ask = Some(ask);
            pen.top_wanted = true;
        } else {
            app.toast(tr!("phone-lib-server-secure"));
        }
    } else if no {
        clear(app);
    }
    end
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let id = Id::unique("m-connections");
    let mut y = settings::head(app, pen, id, at, tr!("settings-connections"));
    if app.mobile.scrobbling.ask.is_some() {
        return question(app, pen, y, id);
    }
    let x = pen.left + M;
    let width = pen.wide() - 2.0 * M;
    if let Some(a) = &app.mobile.scrobbling.pending {
        y = pen.heading(y, id, a.service.name(), None, None).0;
        let text = if a.service == Service::LastFm { tr!("settings-lastfm-allow") } else { tr!("ui-loading") };
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, text, pen.look.ink2, width, 5) + 20.0;
        if pen.pill(id.with("cancel"), x, y, tr!("ui-cancel"), false).0 {
            cancel(app);
        }
        return y + 56.0;
    }
    for (i, service) in [Service::LastFm, Service::ListenBrainz].into_iter().enumerate() {
        let key = id.with(i);
        y = pen.heading(y, key, service.name(), None, None).0;
        let (user, available) = match service {
            Service::LastFm => (&app.lastfm_user, crate::lastfm::available()),
            Service::ListenBrainz => (&app.listenbrainz_user, true),
        };
        let text = match (service, user) {
            (Service::LastFm, Some(name)) => tr!("settings-lastfm-connected", name = name.as_str()),
            (Service::ListenBrainz, Some(name)) => match crate::listenbrainz::server_host() {
                Some(host) => tr!("settings-listenbrainz-connected-server", name = name.as_str(), server = host),
                None => tr!("settings-listenbrainz-connected", name = name.as_str()),
            },
            (Service::LastFm, None) if !available => tr!("settings-lastfm-unavailable").into(),
            (Service::LastFm, None) => tr!("settings-lastfm-desc").into(),
            (Service::ListenBrainz, None) => tr!("settings-listenbrainz-desc").into(),
        };
        y += pen.lines(pos2(x, y), Align::Min, Role::Body, &text, pen.look.ink2, width, 5) + 12.0;
        if user.is_some() {
            if pen.pill(key.with("off"), x, y, tr!("settings-disconnect"), false).0 {
                app.mobile.scrobbling.ask = Some(Ask::Disconnect(service));
                pen.top_wanted = true;
            }
            y += 52.0;
        } else if service == Service::ListenBrainz {
            y = form(app, pen, y, key);
        } else if available {
            if pen.pill(key.with("on"), x, y, tr!("settings-connect"), true).0 {
                connect(app, service);
            }
            y += 52.0;
        }
        y += 28.0;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_server_confirmation_names_the_destination_and_flags_plain_http() {
        assert!(matches!(server("music.example.org:8443/apis/1"), Some(Ask::Server { host, plain: false }) if host == "music.example.org:8443"));
        assert!(matches!(server("http://localhost/api"), Some(Ask::Server { plain: true, .. })));
        for bad in ["http://server.local/api", "http://example.org/1", "http://127.0.0.1@example.org/1", "https://user@example.org", "https://example.org?x=1", "https://example.org/#path", "file:///local"] {
            assert!(server(bad).is_none());
        }
    }

    #[tokio::test]
    async fn hidden_sign_in_waits_without_polling_and_can_be_canceled() {
        let (mode, rx) = watch::channel(Mode::Hidden);
        let task = tokio::spawn(visible(async { panic!("a hidden sign-in was polled") }, rx));
        tokio::task::yield_now().await;
        mode.send_replace(Mode::Cancel);
        assert!(task.await.unwrap().is_none());
        let (mode, rx) = watch::channel(Mode::Hidden);
        let task = tokio::spawn(visible(async { 42 }, rx));
        mode.send_replace(Mode::Visible);
        assert_eq!(task.await.unwrap(), Some(42));
    }

    #[test]
    fn the_token_is_masked_and_leaving_the_page_disposes_of_the_draft() {
        let mut app = App::for_tests();
        app.settings_open = true;
        app.mobile.sub = Sub::Connections;
        app.listenbrainz_token = "test-draft".into();
        app.listenbrainz_server = "music.example.org".into();
        let size = [480.0, 1067.0];
        app.frame(size, 0.1);
        let frame = app.frame(size, 0.9);
        assert!(app.mobile.scrobbling.editor.is_some());
        assert!(!frame.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains("test-draft"))));
        app.mobile.sub = Sub::None;
        sync(&mut app);
        assert!(app.listenbrainz_token.is_empty() && app.listenbrainz_server.is_empty());
        assert!(app.mobile.scrobbling.editor.is_none());
    }
}
