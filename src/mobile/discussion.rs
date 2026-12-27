//! Comments for the song being heard. The desktop parser owns pages, threads,
//! decoded attachments, drafts and pending requests.

use std::collections::HashMap;

use egui::{Align, Color32, Context, Id, Rect, pos2, vec2};

use super::super::{App, NpTab, comments::{self, Comment, GifSlot, Load, Node, State as Comments}, widgets};
use super::comment_editor::{self, Editor, Target};
use super::look::{self, Role};
use super::parts::{Icon, M, Pen};
use crate::backend::Req;
use crate::theme::icon;

#[derive(Default)]
pub struct State {
    account: Option<(u64, bool)>,
    editor: Option<Editor>,
}

pub(super) fn sync(app: &mut App, ctx: &Context) {
    if app.mobile.discussion.account.is_some_and(|a| a != (app.backend.api().epoch(), app.logged_in)) {
        *comments::phone_state() = Comments::default();
        app.mobile.discussion = State::default();
        comment_editor::blur(ctx);
    }
    if (!app.np_open || app.np_tab != NpTab::Comments || !app.show_comments) && app.mobile.discussion.editor.take().is_some() {
        comment_editor::blur(ctx);
    }
}

pub(super) fn back(app: &mut App, ctx: &Context) -> bool {
    if !app.np_open || app.np_tab != NpTab::Comments {
        return false;
    }
    let Some(editor) = &mut app.mobile.discussion.editor else { return false };
    if editor.back(ctx) {
        app.mobile.discussion.editor = None;
    }
    true
}

enum Choice {
    Retry,
    SignIn,
    Sort(bool),
    Thread(String, Option<String>),
    More(String),
    Edit(Target),
}

pub(super) fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    if !app.show_comments { return y; }
    let Some(video) = app.playing_id() else { return y };
    let account = (app.backend.api().epoch(), app.logged_in);
    let mut st = comments::phone_state();
    let key = Id::unique(("m-comments", video, account));
    if app.mobile.discussion.account != Some(account) || st.video.as_deref() != Some(video) {
        if app.mobile.discussion.account != Some(account) {
            *st = Comments::default();
        }
        st.phone_video(video.to_owned());
        app.backend.request(Req::Comments { video_id: video.to_owned() });
        app.mobile.discussion = State { account: Some(account), editor: None };
        comment_editor::blur(pen.ui.ctx());
    }
    let mut tapped = None;
    let end = match st.load {
        Load::Loading => pen.waiting(y, 4),
        Load::Off => note(pen, y, tr!("comment-disabled")),
        Load::Failed => {
            let (end, retry) = pen.card(y, key, tr!("comment-load-failed"), "", tr!("ui-try-again"));
            if retry { tapped = Some(Choice::Retry); }
            end
        }
        Load::Ready => list(app, pen, y, key, &mut st, &mut tapped),
    };
    if let Some(mut editor) = app.mobile.discussion.editor.take() {
        if !editor.draw(app, &mut st, pen) {
            app.mobile.discussion.editor = Some(editor);
        }
    } else if let Some(choice) = tapped {
        choose(app, &mut st, choice, pen.ui.ctx());
    }
    if let Some(note) = st.note.take() {
        app.toast(note);
    }
    end
}

fn choose(app: &mut App, st: &mut Comments, choice: Choice, ctx: &Context) {
    match choice {
        Choice::Retry => {
            if let Some(video_id) = st.video.clone() {
                st.load = Load::Loading;
                app.backend.request(Req::Comments { video_id });
            }
        }
        Choice::SignIn => app.start_sign_in(ctx),
        Choice::Sort(newest) => {
            if !st.sending && st.sorting.is_none() && newest != st.newest
                && let Some(token) = st.sort[usize::from(newest)].clone()
            {
                st.sorting = Some(token.clone());
                comments::fetch(st, app, token);
            }
        }
        Choice::Thread(id, token) => {
            if !st.open.remove(&id) {
                if let Some(token) = token {
                    comments::open_thread(st, app, &id, token);
                } else if st.threads.contains_key(&id) {
                    st.open.insert(id);
                }
            }
        }
        Choice::More(token) => comments::fetch(st, app, token),
        Choice::Edit(target) if app.logged_in && !st.sending && app.switching_to.is_none() => {
            if let Some((epoch, true)) = app.mobile.discussion.account {
                app.mobile.discussion.editor = Some(Editor::new(target, st, epoch));
            }
        }
        Choice::Edit(_) => {}
    }
}

fn note(pen: &Pen, y: f32, text: &str) -> f32 {
    y + pen.lines(pos2(pen.left + M, y + 12.0), Align::Min, Role::Body, text, pen.look.ink2, pen.wide() - 2.0 * M, 4) + 24.0
}

fn list(app: &App, pen: &mut Pen, mut y: f32, key: Id, st: &mut Comments, tapped: &mut Option<Choice>) -> f32 {
    let x = pen.left + M;
    let mut end = pen.right - M;
    if st.sort.iter().all(Option::is_some) {
        for (newest, title) in [(true, tr!("comment-newest")), (false, tr!("comment-top"))] {
            let r = Rect::from_min_size(pos2(end - 86.0, y), vec2(86.0, 48.0));
            let on = newest == st.newest;
            let c = if on { pen.look.ink } else { pen.look.raised };
            pen.ui.painter().rect_filled(r.shrink2(vec2(2.0, 6.0)), 18.0, c);
            pen.write(r.center(), Align::Center, Role::Body, title, if on { pen.look.canvas } else { pen.look.ink2 }, 74.0);
            if !on && st.sorting.is_none() && !st.sending && pen.tap(key.with(("sort", newest)), r).tapped {
                *tapped = Some(Choice::Sort(newest));
            }
            end = r.left() - 4.0;
        }
    }
    pen.write(pos2(x, y + 24.0), Align::Min, Role::Row, &st.count, pen.look.ink, end - x);
    y += 58.0;
    if st.sorting.is_some() {
        return pen.waiting(y, 4);
    }
    if st.phone_uncertain() {
        y = note(pen, y, tr!("phone-lib-comment-unconfirmed"));
        if pen.pill(key.with("refresh"), x, y, tr!("nav-refresh"), true).0 {
            *tapped = Some(Choice::Retry);
        }
        y += 60.0;
    } else if st.sending || (app.logged_in && st.create_params.is_none()) {
        let label = if !st.sending { tr!("comment-compose-disabled") } else if st.reply_to.is_some() { tr!("comment-posting-reply") } else { tr!("comment-posting") };
        y = note(pen, y, label);
    } else {
        let r = Rect::from_min_size(pos2(x, y), vec2(pen.wide() - 2.0 * M, 48.0));
        let tap = pen.tap(key.with("compose"), r);
        pen.raised(r, 22.0, tap.press);
        let text = if !app.logged_in { tr!("comment-sign-in") } else if st.draft.is_empty() { tr!("comment-new") } else { &st.draft };
        pen.write(r.left_center() + vec2(18.0, 0.0), Align::Min, Role::Body, text, pen.look.ink2, r.width() - 36.0);
        if tap.tapped {
            *tapped = Some(if app.logged_in { Choice::Edit(Target::Post) } else { Choice::SignIn });
        }
        y = r.bottom() + 16.0;
    }
    if st.root.is_empty() {
        return note(pen, y, tr!("comment-empty"));
    }
    let mut gifs = std::mem::take(&mut st.gifs);
    let mut rows = Rows { app, st, gifs: &mut gifs, tapped, key };
    for node in &st.root {
        y = rows.one(pen, y, node, None);
        if let Node::Comment(c, _) = node && st.open.contains(&c.id)
            && let Some(replies) = st.threads.get(&c.id)
        {
            for reply in replies {
                y = rows.one(pen, y, reply, Some(&c.id));
            }
        }
    }
    st.gifs = gifs;
    y
}

struct Rows<'a> {
    app: &'a App,
    st: &'a Comments,
    gifs: &'a mut HashMap<String, GifSlot>,
    tapped: &'a mut Option<Choice>,
    key: Id,
}

impl Rows<'_> {
    fn one(&mut self, pen: &mut Pen, y: f32, node: &Node, thread: Option<&str>) -> f32 {
        let (c, depth) = match node {
            Node::More { token, label, depth } => {
                if self.st.pending.contains(token) {
                    return note(pen, y, if *depth == 0 { tr!("comment-loading") } else { tr!("comment-loading-replies") });
                }
                let label = if self.st.failed.contains(token) { tr!("comment-retry") } else if label.is_empty() { tr!("comment-more-replies") } else { label };
                let r = Rect::from_min_size(pos2(pen.left + M, y), vec2(pen.wide() - 2.0 * M, 50.0));
                if pen.sees(r) {
                    let tap = pen.tap(self.key.with(("page", token)), r);
                    pen.raised(r.shrink2(vec2(0.0, 3.0)), 22.0, tap.press);
                    pen.write(r.center(), Align::Center, Role::Body, label, pen.look.ink, r.width() - 16.0);
                    if tap.tapped { *self.tapped = Some(Choice::More(token.clone())); }
                }
                return y + 62.0;
            }
            Node::Comment(c, depth) => (c, *depth),
        };
        let left = pen.left + M + f32::from(depth.min(2)) * 20.0;
        let side = if depth == 0 { 34.0 } else { 26.0 };
        let avatar = Rect::from_min_size(pos2(left, y + 8.0), vec2(side, side));
        let x = avatar.right() + 10.0;
        let w = pen.right - M - x;
        let look = pen.look.clone();
        if pen.sees(avatar) {
            pen.ui.painter().circle_filled(avatar.center(), side * 0.5, look.raised_hi);
            if !c.avatar.is_empty() {
                widgets::paint_remote(pen.ui, &c.avatar, avatar, side * 0.5, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            if c.hearted {
                pen.draw_icon(avatar.right_bottom() - vec2(2.0, 1.0), Icon::Loved, 14.0, look.ink);
            }
            let who = pen.write(pos2(x, y + 17.0), Align::Min, Role::Small, &c.author, look.ink, if c.creator { w * 0.65 } else { w });
            if c.creator {
                pen.write(pos2(who.right() + 8.0, y + 17.0), Align::Min, Role::Small, tr!("phone-lib-comment-creator"), look.ink3, x + w - who.right() - 8.0);
            }
            pen.write(pos2(x, y + 36.0), Align::Min, Role::Small, &c.published, look.ink3, w);
        }
        let mut y = y + 52.0;
        if !c.text.is_empty() {
            let body = widgets::galley_wrapped(pen.ui, &c.text, look::typed(Role::Body, look.text).font, look.ink, w, usize::MAX);
            let rect = Rect::from_min_size(pos2(x, y), body.size());
            if pen.sees(rect) {
                pen.ui.painter().galley(rect.min, body, look.ink);
            }
            y = rect.bottom() + 4.0;
        }
        if let Some(img) = &c.image {
            y = comments::phone_image(self.app, pen.ui, self.gifs, img, pos2(x, y), w);
        }
        let tools = Rect::from_min_size(pos2(x, y), vec2(w, 48.0));
        if pen.sees(tools) {
            self.actions(pen, tools, c, thread);
        }
        y + 54.0
    }

    fn actions(&mut self, pen: &mut Pen, area: Rect, c: &Comment, thread: Option<&str>) {
        let key = self.key.with(("comment", &c.id));
        let liked = self.st.liked.get(&c.id).copied().unwrap_or(c.liked);
        let count = if liked && !c.likes_liked.is_empty() { &c.likes_liked } else { &c.likes };
        let ink = if liked { pen.look.ink } else { pen.look.ink3 };
        let at = area.left_center() + vec2(10.0, 0.0);
        if liked { pen.ui.painter().circle_filled(at, 15.0, pen.look.raised_hi); }
        pen.draw_icon(at, Icon::Glyph('\u{e18a}'), 17.0, ink);
        pen.write(at + vec2(15.0, 0.0), Align::Min, Role::Small, count, ink, 42.0);
        let mut x = area.left() + 72.0;
        if !self.st.sending && self.app.logged_in {
            if (if liked { &c.unlike_action } else { &c.like_action }).is_some()
                && pen.tap(key.with("like"), area.with_max_x(x)).tapped
            {
                *self.tapped = Some(Choice::Edit(Target::Like { id: c.id.clone(), on: !liked }));
            }
            if c.reply_params.is_some() {
                let r = area.with_min_x(x).with_max_x(x + 62.0);
                pen.write(r.center(), Align::Center, Role::Body, tr!("comment-reply"), pen.look.ink2, r.width() - 4.0);
                if pen.tap(key.with("reply"), r).tapped {
                    *self.tapped = Some(Choice::Edit(Target::Reply { id: c.id.clone(), thread: thread.unwrap_or(&c.id).to_owned() }));
                }
                x = r.right() + 6.0;
            }
        }
        if thread.is_none() && (c.replies_token.is_some() || self.st.threads.get(&c.id).is_some_and(|t| !t.is_empty())) {
            let r = area.with_min_x(x);
            let open = self.st.open.contains(&c.id);
            let label = if open {
                tr!("comment-hide-replies").to_owned()
            } else {
                let n = if c.replies.is_empty() || c.replies == "0" { self.st.threads.get(&c.id).map_or(0, Vec::len).to_string() } else { c.replies.clone() };
                tr!("comment-reply-count", count = n.as_str())
            };
            pen.write(r.left_center(), Align::Min, Role::Body, &label, pen.look.ink, r.width() - 18.0);
            pen.draw_icon(r.right_center() - vec2(7.0, 0.0), Icon::Glyph(if open { icon::CHEVRON_UP } else { icon::CHEVRON_DOWN }), 14.0, pen.look.ink);
            if pen.tap(key.with("replies"), r).tapped {
                *self.tapped = Some(Choice::Thread(c.id.clone(), c.replies_token.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanding_replies_and_fetching_more_reuse_the_original_request() {
        let mut app = App::for_tests();
        app.asked();
        let ctx = app.ctx.clone();
        let mut st = Comments::default();
        for _ in 0..3 {
            choose(&mut app, &mut st, Choice::Thread("row".into(), Some("replies".into())), &ctx);
        }
        assert!(st.open.contains("row"));
        assert!(matches!(app.asked().as_slice(), [Req::CommentsPage { token }] if token == "replies"));
        for _ in 0..2 {
            choose(&mut app, &mut st, Choice::More("next".into()), &ctx);
        }
        assert!(matches!(app.asked().as_slice(), [Req::CommentsPage { token }] if token == "next"));
    }

    #[test]
    fn newest_is_pending_until_it_arrives_and_signed_out_cannot_post() {
        let mut app = App::for_tests();
        app.asked();
        let ctx = app.ctx.clone();
        let mut st = Comments { sort: [Some("top".into()), Some("new".into())], ..Default::default() };
        for _ in 0..2 {
            choose(&mut app, &mut st, Choice::Sort(true), &ctx);
        }
        assert!(!st.newest && st.sorting.as_deref() == Some("new"));
        assert!(matches!(app.asked().as_slice(), [Req::CommentsPage { token }] if token == "new"));
        choose(&mut app, &mut st, Choice::Edit(Target::Post), &ctx);
        assert!(app.mobile.discussion.editor.is_none());
    }
}
