//! A playlist's invitation is a key to edit it. Only show sharing controls for the
//! current owner's latest reply and never reuse a link after changing access.

use std::collections::HashMap;

use egui::{Align, Color32, Id, Rect, pos2, vec2};

use super::super::{App, Page, offline_text, shell, widgets};
use super::draw::{self, Horizon};
use super::layout;
use super::look::{self, Role};
use super::motion::Feel;
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{ICON_SHARE, Icon, M, Pen};
use crate::backend::{Collection, Req};
use crate::platform::{self, Share};
use crate::theme::{self, icon};
use crate::ytm::{CollabChange, Collaboration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Choice {
    Enable,
    Stop,
    Allow,
    Revoke,
    Share,
    Copy,
}

#[derive(Clone, Copy)]
enum Waiting {
    Read,
    Update,
    Unlist,
}

struct Panel {
    id: String,
    info: Option<Collaboration>,
    ask: Option<Choice>,
    failed: Option<Waiting>,
    copied: bool,
    fresh: bool,
    pull: f32,
    closing: bool,
}

#[derive(Default)]
pub struct State {
    epoch: u64,
    panel: Option<Panel>,
    // Success carries the playlist id, failure the load number. Keep one request
    // per playlist even if Back is pressed and the sheet is opened again.
    pending: HashMap<String, (u64, Waiting)>,
}

impl State {
    pub(super) fn active(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| !p.closing)
    }

    fn sync(&mut self, epoch: u64) {
        if self.epoch != epoch {
            *self = Self { epoch, ..Default::default() };
        }
    }

    // Drop the link and any unanswered question when Android takes the screen.
    // A write already sent is allowed to finish, never repeated on return.
    pub(in super::super) fn pause(&mut self) {
        if let Some(p) = &mut self.panel {
            p.info = None;
            p.ask = None;
            p.copied = false;
            p.pull = 0.0;
        }
    }

    pub(in super::super) fn received(&mut self, c: &Collaboration) {
        if self.pending.remove(&c.playlist_id).is_some()
            && let Some(p) = self.panel.as_mut().filter(|p| !p.closing && p.id == c.playlist_id)
        {
            let mut info = c.clone();
            if !info.on || !info.allow_new || info.private || !info.invite_link.as_deref().is_some_and(|link| valid_link(link, &p.id)) {
                info.invite_link = None;
            }
            p.info = Some(info);
        }
    }

    pub(in super::super) fn failed(&mut self, load: u64, message: &mut String) -> bool {
        let Some((id, &(_, kind))) = self.pending.iter().find(|(_, (n, _))| *n == load) else { return false };
        let panel = self.panel.as_mut().filter(|p| !p.closing && p.id == *id);
        let id = id.to_owned();
        self.pending.remove(&id);
        if let Some(p) = panel {
            p.failed = Some(kind);
            return true;
        }
        // A privacy change can succeed even if creating the invitation fails.
        // The owner needs to know this even after leaving the playlist.
        if matches!(kind, Waiting::Read) {
            return true;
        }
        *message = failed_text(kind).to_owned();
        false
    }
}

fn failed_text(kind: Waiting) -> &'static str {
    match kind {
        Waiting::Unlist => tr!("phone-lib-invite-failed-private"),
        Waiting::Update => tr!("phone-lib-invite-failed-update"),
        Waiting::Read => tr!("phone-lib-invite-failed"),
    }
}

fn valid_link(link: &str, id: &str) -> bool {
    let Ok(url) = url::Url::parse(link) else { return false };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port().is_some()
        || link.contains(char::is_whitespace) || url.query_pairs().any(|(k, v)| k == "list" && v != id)
    {
        return false;
    }
    let path = url.path().trim_matches('/');
    match url.host_str() {
        Some("youtu.be") => !path.is_empty() && !path.contains('/'),
        Some("music.youtube.com" | "youtube.com" | "www.youtube.com" | "m.youtube.com") => {
            path == "playlist" && url.query_pairs().any(|(k, v)| k == "list" && v == id)
        }
        _ => false,
    }
}

fn owned(app: &App) -> Option<&Collection> {
    let Page::Playlist(id) = &app.page else { return None };
    if !app.editing() || app.switching_to.is_some() || app.deleting_soon(id) || matches!(id.as_str(), "LM" | "SE" | crate::ytm::LIBRARY_SONGS)
        || crate::ytm::library_artist(id) || crate::transfer::listen::is(id)
    {
        return None;
    }
    let c = &app.opened(id)?.c;
    (c.owned && !c.is_album && !c.is_show() && &c.id == id).then_some(c)
}

pub(super) fn available(app: &App) -> bool {
    owned(app).is_some()
}

pub(super) fn open(app: &mut App) {
    let Some(c) = owned(app) else { return };
    let id = c.id.clone();
    let state = &mut app.mobile.collaborate;
    state.sync(app.backend.api().epoch());
    state.panel = Some(Panel { id, info: None, ask: None, failed: None, copied: false, fresh: true, pull: 0.0, closing: false });
    request(app, None);
}

pub(super) fn close(app: &mut App) {
    app.mobile.collaborate.panel = None;
}

pub(super) fn back(app: &mut App) -> bool {
    let Some(panel) = app.mobile.collaborate.panel.as_mut().filter(|p| !p.closing) else { return false };
    if panel.ask.take().is_none() {
        panel.closing = true;
    }
    true
}

fn current(app: &App) -> bool {
    let state = &app.mobile.collaborate;
    state.epoch == app.backend.api().epoch()
        && state.panel.as_ref().is_some_and(|p| owned(app).is_some_and(|c| p.id == c.id))
}

fn request(app: &mut App, change: Option<CollabChange>) {
    if !current(app) || !app.mobile.collaborate.active() || app.offline {
        return;
    }
    let load = app.next_load();
    let state = &mut app.mobile.collaborate;
    let Some(p) = &mut state.panel else { return };
    if state.pending.contains_key(&p.id) {
        return;
    }
    let (req, kind) = match change {
        Some(change) => {
            let Some(info) = p.info.take() else { return };
            let unlist = info.private && matches!(change, CollabChange::Collaborate(true));
            (Req::SetCollaboration { info, change }, if unlist { Waiting::Unlist } else { Waiting::Update })
        }
        None => {
            p.info = None;
            (Req::Collaboration(p.id.clone()), Waiting::Read)
        }
    };
    (p.failed, p.copied, p.ask) = (None, false, None);
    state.pending.insert(p.id.clone(), (load, kind));
    app.backend.request_load(req, load);
}

#[derive(Clone, Copy, Debug, Hash)]
enum Press {
    Ask(Choice),
    Confirm(Choice),
    Reload,
    Back,
}

fn press(app: &mut App, pressed: Press) {
    if !current(app) || !app.mobile.collaborate.active() {
        close(app);
        return;
    }
    if app.offline && !matches!(pressed, Press::Reload | Press::Back) {
        return;
    }
    match pressed {
        Press::Back => { back(app); }
        // Even after a write failed, retry only the read. The change may have
        // reached YouTube before the connection was lost.
        Press::Reload => {
            if app.offline {
                app.refresh();
            }
            request(app, None);
        }
        Press::Ask(choice) => {
            if let Some(p) = &mut app.mobile.collaborate.panel && p.info.is_some() {
                p.ask = Some(choice);
            }
        }
        Press::Confirm(choice) => {
            let Some(p) = &mut app.mobile.collaborate.panel else { return };
            if p.ask != Some(choice) {
                return;
            }
            p.ask = None;
            let Some(c) = &p.info else { return };
            let change = match choice {
                Choice::Enable if !c.on => CollabChange::Collaborate(true),
                Choice::Stop if c.on => CollabChange::Collaborate(false),
                Choice::Allow if c.on && !c.allow_new => CollabChange::AllowNew(true),
                Choice::Revoke if c.on && c.allow_new => CollabChange::AllowNew(false),
                Choice::Share | Choice::Copy if c.on && c.allow_new => {
                    if let Some(link) = &c.invite_link {
                        if choice == Choice::Share {
                            platform::get().share(Share::Text(link.clone()));
                        } else {
                            platform::get().copy_sensitive(link);
                            p.copied = true;
                        }
                    }
                    return;
                }
                _ => return,
            };
            request(app, Some(change));
        }
    }
}

fn confirmation(choice: Choice, private: bool) -> (&'static str, &'static str, &'static str) {
    match choice {
        Choice::Enable if private => (tr!("phone-lib-invite-unlist"), tr!("phone-lib-invite-private"), tr!("phone-lib-invite-unlist-ok")),
        Choice::Enable => (tr!("phone-lib-invite-enable"), tr!("phone-lib-invite-warning"), tr!("phone-lib-invite-enable-ok")),
        Choice::Stop => (tr!("dialog-stop-collaboration"), tr!("dialog-stop-collaboration-desc"), tr!("dialog-turn-off")),
        Choice::Allow => (tr!("phone-lib-invite-allow"), tr!("phone-lib-invite-warning"), tr!("phone-lib-invite-allow-ok")),
        Choice::Revoke => (tr!("phone-lib-invite-revoke"), tr!("phone-lib-invite-revoke-why"), tr!("phone-lib-invite-revoke-ok")),
        Choice::Share => (tr!("phone-lib-invite-share-ask"), tr!("phone-lib-invite-warning"), tr!("phone-lib-invite-share")),
        Choice::Copy => (tr!("phone-lib-invite-copy-ask"), tr!("phone-lib-invite-warning"), tr!("dialog-copy-invite")),
    }
}

enum Row<'a> {
    Words(Role, &'a str),
    Switch(&'a str, &'a str, bool, Choice),
    Offer(Icon, &'a str, Choice),
    Button(&'a str, Press),
    People(&'a [String]),
}

fn rows(p: &Panel, waiting: Option<Waiting>, offline: bool) -> Vec<Row<'_>> {
    use Row::*;
    if let Some(kind) = waiting {
        let text = match kind {
            Waiting::Read => tr!("ui-loading"),
            Waiting::Update => tr!("phone-lib-invite-saving"),
            Waiting::Unlist => tr!("phone-lib-invite-unlisting"),
        };
        return vec![Words(Role::Row, text)];
    }
    let Some(c) = &p.info else {
        if offline {
            return vec![Words(Role::Heading, tr!("nav-offline")), Words(Role::Body, offline_text(false)), Button(tr!("ui-try-again"), Press::Reload)];
        }
        let why = failed_text(p.failed.unwrap_or(Waiting::Read));
        return vec![Words(Role::Body, why), Button(tr!("phone-lib-invite-reload"), Press::Reload)];
    };
    if let Some(choice) = p.ask {
        let (title, why, yes) = confirmation(choice, c.private);
        return vec![
            Words(Role::Heading, title), Words(Role::Body, why),
            Button(yes, Press::Confirm(choice)), Button(tr!("ui-cancel"), Press::Back),
        ];
    }
    let why = if c.private { tr!("dialog-collaboration-allow-private") } else { tr!("dialog-collaboration-allow") };
    let mut list = vec![Switch(tr!("phone-lib-invite-access"), why, c.on, if c.on { Choice::Stop } else { Choice::Enable })];
    if c.on {
        let why = if c.allow_new { tr!("phone-lib-invite-warning") } else { tr!("phone-lib-invite-closed") };
        list.push(Switch(tr!("phone-lib-invite-link"), why, c.allow_new, if c.allow_new { Choice::Revoke } else { Choice::Allow }));
        if c.invite_link.is_some() {
            list.push(Offer(ICON_SHARE, tr!("phone-lib-invite-share"), Choice::Share));
            let copy = if p.copied { tr!("phone-lib-invite-copied") } else { tr!("dialog-copy-invite") };
            list.push(Offer(Icon::Glyph(if p.copied { icon::CHECK } else { icon::COPY }), copy, Choice::Copy));
        } else if c.allow_new {
            list.push(Words(Role::Body, tr!("phone-lib-invite-missing")));
            list.push(Button(tr!("phone-lib-invite-reload"), Press::Reload));
        }
        list.push(Words(Role::Heading, tr!("dialog-collaborators")));
        if c.collaborators.is_empty() {
            list.push(Words(Role::Body, tr!("dialog-no-collaborators")));
        } else {
            list.push(People(&c.collaborators));
        }
    }
    list
}

const PERSON: f32 = 48.0;
const HEAD: f32 = layout::SMALL_HEAD;

fn named(pen: &Pen, id: Id, label: &str) {
    if let Some(response) = pen.ui.ctx().read_response(id) {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    }
}

impl Row<'_> {
    fn high(&self, pen: &Pen) -> f32 {
        let wrapped = |role, s: &str, pad, n| {
            widgets::galley_wrapped(pen.ui, s, look::typed(role, pen.look.text).font, pen.look.ink2, pen.wide() - 2.0 * M - pad, n).size().y
        };
        match self {
            Self::Words(role, s) => wrapped(*role, s, 0.0, 12) + 18.0,
            Self::Switch(_, why, ..) => wrapped(Role::Body, why, 76.0, 5) + 48.0,
            Self::Offer(..) => layout::LINE,
            Self::Button(..) => 58.0,
            Self::People(names) => PERSON * names.len() as f32,
        }
    }

    fn draw(&self, pen: &mut Pen, id: Id, r: Rect) -> Option<Press> {
        let look = pen.look.clone();
        let rtl = crate::i18n::rtl();
        let (x, dir, align) = if rtl { (r.right() - M, -1.0, Align::Max) } else { (r.left() + M, 1.0, Align::Min) };
        let mid = r.center().y;
        let w = r.width() - 2.0 * M;
        match *self {
            Self::Words(role, s) => {
                let ink = if role == Role::Heading { look.ink } else { look.ink2 };
                pen.lines(pos2(x, r.top() + 9.0), align, role, s, ink, w, 12);
            }
            Self::Switch(label, why, on, choice) => {
                let id = id.with(choice);
                let tapped = pen.switch(id, r, M, label, why, on);
                if let Some(response) = pen.ui.ctx().read_response(id) {
                    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("{label}. {why}")));
                }
                return tapped.then_some(Press::Ask(choice));
            }
            Self::Offer(mark, label, choice) => {
                let tap = pen.tap(id.with(choice), r);
                named(pen, id.with(choice), label);
                pen.lit(r, tap.press);
                pen.draw_icon(pos2(x + dir * 14.0, mid), mark, 21.0, look.ink2);
                pen.write(pos2(x + dir * 48.0, mid), align, Role::Row, label, look.ink, w - 48.0);
                return tap.tapped.then_some(Press::Ask(choice));
            }
            Self::Button(label, press) => {
                let x = if rtl { x - w.min(pen.pill_width(label)) } else { x };
                let tapped = pen.pill(id.with(press), x, r.top() + 5.0, label, !matches!(press, Press::Back)).0;
                named(pen, id.with(press), label);
                return tapped.then_some(press);
            }
            Self::People(names) => {
                let clip = pen.ui.clip_rect();
                let first = ((clip.top() - r.top()) / PERSON).floor().max(0.0) as usize;
                for (i, name) in names.iter().enumerate().skip(first) {
                    let y = r.top() + (i as f32 + 0.5) * PERSON;
                    if y - PERSON / 2.0 > clip.bottom() { break; }
                    pen.draw_icon(pos2(x + dir * 14.0, y), Icon::Glyph(icon::CIRCLE_USER), 24.0, look.ink3);
                    pen.write(pos2(x + dir * 48.0, y), align, Role::Row, name, look.ink, w - 48.0);
                }
            }
        }
        None
    }
}

pub(super) fn show(app: &mut App, pen: &mut Pen) {
    let state = &mut app.mobile.collaborate;
    if state.panel.is_none() && state.pending.is_empty() {
        return;
    }
    state.sync(app.backend.api().epoch());
    let Some(panel) = &mut state.panel else { return };
    if app.offline {
        panel.ask = None;
        panel.info = None;
    }
    let fresh = std::mem::take(&mut panel.fresh);
    if !current(app) || app.np_open || app.settings_open || app.dialog.is_some() {
        close(app);
        return;
    }
    if !app.offline && !app.window_hidden && let Some(p) = &app.mobile.collaborate.panel
        && !p.closing && p.info.is_none() && p.failed.is_none() && !app.mobile.collaborate.pending.contains_key(&p.id)
    {
        request(app, None);
    }
    let state = &app.mobile.collaborate;
    let Some(p) = &state.panel else { return };
    let waiting = state.pending.get(&p.id).map(|(_, kind)| *kind);
    let heights: Vec<_> = rows(p, waiting, app.offline).iter().map(|r| r.high(pen)).collect();
    let len = heights.iter().sum::<f32>();
    let ctx = pen.ui.ctx().clone();
    let id = Id::unique("m-collaborate");
    let full = pen.screen;
    let space = layout::sheet(super::dock::room(pen), platform::get().insets().keyboard);
    let height = (HEAD + len + space.foot).min(space.most);
    if fresh {
        pen.touch.kick(id, 0.0);
        pen.touch.kick(id.with("height"), height);
    }
    let mut up = pen.touch.spring(&ctx, id, if p.closing { 0.0 } else { 1.0 }, 0.0, Feel::LINE).clamp(0.0, 1.0);
    if up == 0.0 && p.closing {
        close(app);
        return;
    }
    let high = pen.touch.glide(&ctx, id.with("height"), height, Feel::LINE);
    if let Some(d) = pen.touch.drag(id) && let Some(p) = &mut app.mobile.collaborate.panel {
        p.pull = (p.pull + d.by.y).clamp(0.0, high);
        if let Some(v) = d.let_go {
            p.closing |= !pen.touch.taken && p.pull + v.y * 0.2 > high * 0.4;
            up = (up - p.pull / high).max(0.0);
            pen.touch.release(id, up, -v.y / high);
            p.pull = 0.0;
            need(&ctx, Need::Next, "collaboration pull");
        }
    }
    let Some(c) = owned(app) else { return };
    let Some(p) = &app.mobile.collaborate.panel else { return };
    let up = (up - p.pull / high).clamp(0.0, 1.0);
    let y = full.bottom() - high * up;
    let look = pen.look.clone();
    pen.layer = 2;
    let mut pressed = pen.tap(id.with("outside"), full).tapped.then_some(Press::Back);
    pen.ui.interact(full.with_min_y(y), id.with("sheet"), egui::Sense::click());
    pen.touch.zone(id, full, 2, Kind::Pull { up: false, down: true });
    let painter = pen.ui.painter().clone();
    painter.rect_filled(full, 0.0, theme::with_alpha(Color32::BLACK, 0.62 * up));
    let shade = full.with_min_y(y - 94.0).with_max_y(y + layout::SAG);
    shell::smooth_vgradient(&painter, shade, theme::with_alpha(look.ground, 0.0), theme::with_alpha(look.ground, up));
    let glow = widgets::cover_texture(&ctx, &c.thumbs, (56.0 * ctx.pixels_per_point()) as u32).map(|(tex, uv)| (tex, draw::colours(uv), 0.8 * up));
    Horizon { y, sag: layout::SAG, track: None, glow, lift: 170.0, line: 1.6, sun: 0.0, ground: look.ground }.paint(&painter, full);
    let rtl = crate::i18n::rtl();
    let (mark, inset, button, size) = if p.ask.is_some() {
        (if rtl { icon::CHEVRON_RIGHT } else { icon::CHEVRON_LEFT }, 50.0, 26.0, 26.0)
    } else {
        (icon::X, M, pen.wide() - 32.0, 21.0)
    };
    let (x, at, align) = if rtl { (pen.right - inset, pen.right - button, Align::Max) } else { (pen.left + inset, pen.left + button, Align::Min) };
    let w = pen.wide() - 82.0;
    pen.write(pos2(x, y + 38.0), align, Role::Heading, tr!("phone-lib-invite-title"), look.ink, w);
    pen.write(pos2(x, y + 61.0), align, Role::Body, &c.title, look.ink2, w);
    if pen.icon(id.with(("back", mark)), pos2(at, y + 43.0), Icon::Glyph(mark), size, look.ink) {
        pressed = Some(Press::Back);
    }
    named(pen, id.with(("back", mark)), if p.ask.is_some() { tr!("nav-back") } else { tr!("ui-close") });
    let view = full.with_min_y(y + HEAD);
    if view.is_positive() {
        let clip = pen.ui.clip_rect();
        pen.ui.set_clip_rect(view.intersect(clip));
        let roll = id.with(("roll", p.ask.is_some()));
        if fresh { pen.touch.nudge(roll, f32::NEG_INFINITY, view.height()); }
        let at = pen.touch.roll(&ctx, roll, view, 2, false, Some(len + space.foot), 0.0);
        let mut top = view.top() - at;
        for (i, (row, high)) in rows(p, waiting, app.offline).iter().zip(heights).enumerate() {
            let r = Rect::from_min_size(pos2(pen.left, top), vec2(pen.wide(), high));
            if view.intersects(r) {
                pressed = row.draw(pen, id.with((p.ask, i)), r).or(pressed);
            }
            top += high;
        }
        if at > 0.0 {
            let edge = view.with_max_y(view.top() + 16.0);
            shell::smooth_vgradient(pen.ui.painter(), edge, theme::with_alpha(look.ground, (at / 16.0).min(1.0)), theme::with_alpha(look.ground, 0.0));
        }
        pen.ui.set_clip_rect(clip);
    }
    if let Some(pressed) = pressed && !p.closing {
        if matches!(pressed, Press::Ask(_)) {
            pen.touch.nudge(id.with(("roll", true)), f32::NEG_INFINITY, 0.0);
        }
        press(app, pressed);
        need(&ctx, Need::Next, "collaboration");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{mobile::nav, testing::Tested};

    fn add(app: &mut App, id: &str) {
        let playlist = Collection {
            id: id.into(), is_album: false, save_id: None, mix: None, title: "Las noches • الليل".repeat(12),
            subtitle: String::new(), artists: vec![], description: None, thumbs: vec![], tracks: vec![],
            album_credit_videos: vec![], set_ids: vec![], count: None, owned: true, sorts: vec![], suggestions_token: None,
        };
        let load = app.lists.load(id, false, false).unwrap().load;
        app.lists.arrived(load, playlist, false, &[]).unwrap();
        app.page = Page::Playlist(id.into());
    }

    fn owner() -> Tested {
        let mut app = App::for_tests();
        app.logged_in = true;
        add(&mut app, "PL1");
        app.asked();
        app
    }

    fn reply(id: &str, private: bool, on: bool, allow: bool) -> Collaboration {
        crate::ytm::parse_collaboration(id, private, &serde_json::json!({
            "playlistCollaborationViewModel": {
                "playlistCollaborationFormSchema": {"initialValues": {
                    "isCollaborationEnabled": on, "isAllowNewCollaboratorsEnabled": allow,
                }},
                "copyLinkButton": {"copyLinkCommand": {"shortUrl": format!("https://music.youtube.com/playlist?list={id}&jct=test")}},
                "playlistCollaborators": [{"title": {"content": "Lina"}}],
            }
        })).unwrap()
    }

    fn asked(app: &Tested) -> Vec<Req> {
        app.asked().into_iter().filter(|r| matches!(r, Req::Collaboration(_) | Req::SetCollaboration { .. })).collect()
    }

    fn panel(app: &App) -> &Panel {
        app.mobile.collaborate.panel.as_ref().unwrap()
    }

    fn tap(app: &mut Tested, size: [f32; 2], label: &str) {
        let start = app.ctx.input(|i| i.time);
        for i in 1..16 {
            app.frame(size, start + i as f64 / 30.0);
        }
        let frame = app.frame(size, start + 0.6);
        let pos = frame.shapes.iter().rev().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() * 0.5),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {label}"));
        assert!(pos.y < size[1] - platform::get().insets().bottom);
        for (now, pressed) in [(0.64, true), (0.68, false)] {
            let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, start + now, vec![egui::Event::PointerMoved(pos), button]);
        }
    }

    #[test]
    fn tapping_the_playlist_invitation_can_cancel_or_revoke_the_link() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = owner();
            // The dots beside Find open More on both short and tall phones.
            app.frame(size, 0.0);
            app.frame(size, 0.5);
            let pos = pos2(size[0] - M - 16.0, size[0].min(size[1] * 0.46) + 76.0 + 26.0);
            for (now, pressed) in [(0.54, true), (0.58, false)] {
                let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                app.frame_with(size, now, vec![egui::Event::PointerMoved(pos), button]);
            }
            tap(&mut app, size, tr!("ui-collaborate"));
            assert!(matches!(&asked(&app)[..], [Req::Collaboration(id)] if id == "PL1"));
            app.mobile.collaborate.received(&reply("PL1", false, true, true));
            tap(&mut app, size, tr!("phone-lib-invite-share"));
            assert!(panel(&app).ask == Some(Choice::Share));
            tap(&mut app, size, tr!("ui-cancel"));
            tap(&mut app, size, tr!("phone-lib-invite-link"));
            assert!(panel(&app).ask == Some(Choice::Revoke));
            assert!(asked(&app).is_empty());
            tap(&mut app, size, tr!("phone-lib-invite-revoke-ok"));
            assert!(matches!(&asked(&app)[..], [Req::SetCollaboration { change: CollabChange::AllowNew(false), .. }]));
        }
    }

    #[test]
    fn unlisting_requires_the_owners_explicit_confirmation_and_failure_only_retries_the_read() {
        let mut app = owner();
        open(&mut app);
        assert!(matches!(&asked(&app)[..], [Req::Collaboration(id)] if id == "PL1"));
        app.mobile.collaborate.received(&reply("PL1", true, false, false));
        press(&mut app, Press::Ask(Choice::Enable));
        assert!(back(&mut app));
        press(&mut app, Press::Confirm(Choice::Enable));
        assert!(asked(&app).is_empty());
        press(&mut app, Press::Ask(Choice::Enable));
        press(&mut app, Press::Confirm(Choice::Enable));
        press(&mut app, Press::Confirm(Choice::Enable));
        assert!(matches!(&asked(&app)[..], [Req::SetCollaboration { info, change: CollabChange::Collaborate(true) }] if info.private && info.playlist_id == "PL1"));
        let load = app.mobile.collaborate.pending["PL1"].0;
        let mut message = String::new();
        assert!(!app.mobile.collaborate.failed(load + 1, &mut message));
        assert!(app.mobile.collaborate.failed(load, &mut message));
        assert!(matches!(panel(&app).failed, Some(Waiting::Unlist)));
        assert!(panel(&app).info.is_none());
        press(&mut app, Press::Reload);
        assert!(matches!(&asked(&app)[..], [Req::Collaboration(id)] if id == "PL1"));
        app.mobile.collaborate.received(&reply("PL1", true, false, false));
        press(&mut app, Press::Ask(Choice::Enable));
        press(&mut app, Press::Confirm(Choice::Enable));
        let load = app.mobile.collaborate.pending["PL1"].0;
        close(&mut app);
        assert!(!app.mobile.collaborate.failed(load, &mut message));
        assert_eq!(message, tr!("phone-lib-invite-failed-private"));
    }

    #[test]
    fn access_changes_clear_the_link_until_youtube_confirms_the_new_settings() {
        let mut app = owner();
        open(&mut app);
        asked(&app);
        for choice in [Choice::Revoke, Choice::Allow, Choice::Stop] {
            let allow = choice != Choice::Allow;
            app.mobile.collaborate.received(&reply("PL1", false, true, allow));
            let c = panel(&app).info.as_ref().unwrap();
            assert_eq!(c.invite_link.is_some(), allow);
            assert_eq!(c.collaborators, ["Lina"]);
            press(&mut app, Press::Ask(choice));
            assert!(asked(&app).is_empty());
            press(&mut app, Press::Confirm(choice));
            assert!(panel(&app).info.is_none());
            let requests = asked(&app);
            assert!(matches!((choice, &requests[..]),
                (Choice::Revoke, [Req::SetCollaboration { change: CollabChange::AllowNew(false), .. }])
                | (Choice::Allow, [Req::SetCollaboration { change: CollabChange::AllowNew(true), .. }])
                | (Choice::Stop, [Req::SetCollaboration { change: CollabChange::Collaborate(false), .. }])
            ));
        }
        app.mobile.collaborate.received(&reply("PL1", false, false, true));
        assert!(panel(&app).info.as_ref().unwrap().invite_link.is_none());
    }

    #[test]
    fn back_reopen_and_late_results_keep_exactly_one_request_per_list_and_account() {
        let mut app = owner();
        open(&mut app);
        assert!(back(&mut app));
        open(&mut app);
        assert_eq!(asked(&app).len(), 1);
        close(&mut app);
        add(&mut app, "PL2");
        open(&mut app);
        app.mobile.collaborate.received(&reply("PL1", false, true, true));
        assert!(panel(&app).info.is_none());
        app.mobile.collaborate.received(&reply("PL2", false, true, false));
        // An old duplicate answer cannot turn on a disabled invitation.
        app.mobile.collaborate.received(&reply("PL2", false, true, true));
        assert!(panel(&app).info.as_ref().unwrap().invite_link.is_none());
        let next = app.backend.api().epoch() + 1;
        app.mobile.collaborate.sync(next);
        assert!(!app.mobile.collaborate.active());
        assert!(app.mobile.collaborate.pending.is_empty());
    }

    #[test]
    fn a_deleting_playlist_has_no_invites_and_asking_about_access_keeps_song_undo() {
        use crate::ui::undo::Undo;
        let mut app = owner();
        app.undo = Some(Undo::Delete { id: "PL1".into(), card: None });
        assert!(!available(&app));
        open(&mut app);
        assert!(asked(&app).is_empty());
        app.undo = Some(Undo::Removal { id: "PL1".into(), rows: Vec::new() });
        open(&mut app);
        app.mobile.collaborate.received(&reply("PL1", false, true, true));
        press(&mut app, Press::Ask(Choice::Share));
        assert!(back(&mut app));
        assert!(matches!(&app.undo, Some(Undo::Removal { id, .. }) if id == "PL1"));
        assert!(matches!(&asked(&app)[..], [Req::Collaboration(_)]));
    }

    #[test]
    fn a_changed_account_or_playlist_cannot_apply_a_pending_confirmation() {
        let mut app = owner();
        for id in ["LM", "SE", crate::ytm::LIBRARY_SONGS] {
            add(&mut app, id);
            assert!(!available(&app));
        }
        app.page = Page::Playlist("PL1".into());
        for change in 0..5 {
            open(&mut app);
            app.mobile.collaborate.received(&reply("PL1", false, true, true));
            press(&mut app, Press::Ask(Choice::Stop));
            asked(&app);
            match change {
                0 => app.logged_in = false,
                1 => app.switching_to = Some("Other channel".into()),
                2 => app.page = Page::Home,
                3 => app.offline = true,
                _ => app.lists.collection_mut("PL1").unwrap().owned = false,
            }
            press(&mut app, Press::Confirm(Choice::Stop));
            assert!(asked(&app).is_empty());
            app.logged_in = true;
            app.switching_to = None;
            app.page = Page::Playlist("PL1".into());
            app.offline = false;
        }
    }

    #[test]
    fn offline_and_suspension_require_fresh_access_before_sharing() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = owner();
            app.offline = true;
            open(&mut app);
            assert!(asked(&app).is_empty());
            press(&mut app, Press::Reload);
            assert!(matches!(&asked(&app)[..], [Req::Collaboration(_)]));
            let mut info = reply("PL1", false, true, true);
            info.collaborators = vec!["A long display name".repeat(12); 100];
            app.mobile.collaborate.received(&info);
            let ctx = app.ctx.clone();
            app.frame(size, 0.05);
            for (i, choice) in [Choice::Share, Choice::Copy].into_iter().enumerate() {
                press(&mut app, Press::Ask(choice));
                app.frame(size, 0.1 + i as f64);
                assert!(nav::back(&mut app, &ctx));
                assert!(panel(&app).ask.is_none());
                assert!(panel(&app).info.is_some());
            }
            press(&mut app, Press::Ask(Choice::Stop));
            app.mobile.collaborate.pause();
            assert!(panel(&app).ask.is_none());
            assert!(panel(&app).info.is_none());
            assert!(asked(&app).is_empty());
            app.frame(size, 2.2);
            assert!(matches!(&asked(&app)[..], [Req::Collaboration(_)]));
            assert!(nav::back(&mut app, &ctx));
            assert!(!app.mobile.collaborate.active());
        }
    }

    #[test]
    fn sharing_does_not_accept_other_playlists_or_unrelated_urls() {
        assert!(valid_link("https://music.youtube.com/playlist?list=PL1&jct=test", "PL1"));
        assert!(valid_link("https://youtu.be/example", "PL1"));
        for link in [
            "https://music.youtube.com/playlist?list=PL2", "https://music.youtube.com/",
            "https://youtube.com/redirect?list=PL1", "https://music.youtube.com/playlist?list=PL1&list=PL2",
            "https://youtube.com.example/playlist?list=PL1", "http://youtu.be/example", "https://youtu.be/",
        ] {
            assert!(!valid_link(link, "PL1"));
        }
    }
}
