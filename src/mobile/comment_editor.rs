//! A draft stays with its song. A separate review step is the only way to publish it.

use egui::{Align, Context, Id, Rect, pos2, vec2};
use serde_json::json;

use super::super::{App, comments::{self, Comment, Node, State}, widgets};
use super::look::{self, Role};
use super::owner::Kind;
use super::parts::{Icon, M, Pen};
use super::playlist_edit;
use crate::backend::Req;
use crate::theme;

pub(super) enum Target {
    Post,
    Reply { id: String, thread: String },
    Like { id: String, on: bool },
}

pub(super) struct Editor {
    target: Target,
    epoch: u64,
    review: bool,
    focus: bool,
}

fn field() -> Id {
    Id::unique("m-comment-text")
}

pub(super) fn blur(ctx: &Context) {
    ctx.memory_mut(|m| m.surrender_focus(field()));
}

fn comment<'a>(st: &'a State, id: &str) -> Option<&'a Comment> {
    st.root.iter().chain(st.threads.values().flatten()).find_map(|n| match n {
        Node::Comment(c, _) if c.id == id => Some(c.as_ref()),
        _ => None,
    })
}

fn tag(st: &State, epoch: u64, action: &str) -> String {
    let scope = Id::unique((&st.video, epoch));
    format!("phone:{}:{action}", scope.value())
}

impl Editor {
    pub(super) fn new(target: Target, st: &mut State, epoch: u64) -> Self {
        if let Target::Reply { id, thread } = &target && st.reply_to.as_ref() != Some(id) {
            let prefill = comment(st, id).filter(|_| thread != id).map_or_else(String::new, |c| format!("{} ", c.author));
            st.phone_reply(id, prefill);
        } else if matches!(target, Target::Post) {
            st.phone_leave_reply();
        }
        let review = matches!(target, Target::Like { .. });
        Self { target, epoch, review, focus: !review }
    }

    /// True when Back closes the editor. Back from review returns to the field.
    pub(super) fn back(&mut self, ctx: &Context) -> bool {
        if self.review && !matches!(self.target, Target::Like { .. }) {
            self.review = false;
            self.focus = true;
            false
        } else {
            blur(ctx);
            true
        }
    }

    fn submit(&self, app: &App, st: &mut State) -> bool {
        if app.switching_to.is_some() || self.epoch != app.backend.api().epoch() || (st.phone_uncertain() && !matches!(self.target, Target::Like { .. })) {
            return false;
        }
        if !self.review || !app.show_comments || !app.logged_in || st.sending || st.video.is_none() || st.video.as_deref() != app.playing_id() {
            return false;
        }
        let (endpoint, body, action) = match &self.target {
            Target::Post => {
                let Some(params) = &st.create_params else { return false };
                let text = st.draft.trim();
                if text.is_empty() { return false; }
                st.sending = true;
                st.note = Some(tr!("comment-posting").into());
                ("comment/create_comment", json!({"createCommentParams": params, "commentText": text}), "posted".to_owned())
            }
            Target::Reply { id, thread } => {
                if st.reply_to.as_ref() != Some(id) || st.reply_draft.trim().is_empty() {
                    return false;
                }
                let Some(params) = comment(st, id).and_then(|c| c.reply_params.clone()) else { return false };
                // A first reply has no continuation token. Give its response a place to land.
                if let Some(token) = comment(st, thread).and_then(|c| c.replies_token.clone()) {
                    comments::open_thread(st, app, thread, token);
                } else {
                    st.threads.entry(thread.clone()).or_default();
                }
                st.sending = true;
                st.note = Some(tr!("comment-posting-reply").into());
                let body = json!({"createReplyParams": params, "commentText": st.reply_draft.trim()});
                ("comment/create_comment_reply", body, format!("replied:{thread}"))
            }
            Target::Like { id, on } => {
                let Some(c) = comment(st, id) else { return false };
                if st.liked.get(id).copied().unwrap_or(c.liked) == *on
                    || [0, 1].iter().any(|v| st.pending.contains(&tag(st, self.epoch, &format!("like:{id}:{v}"))))
                {
                    return false;
                }
                let Some(token) = (if *on { &c.like_action } else { &c.unlike_action }) else { return false };
                let body = json!({"actions": [token]});
                st.liked.insert(id.clone(), *on);
                ("comment/perform_comment_action", body, format!("like:{id}:{}", u8::from(*on)))
            }
        };
        let tag = tag(st, self.epoch, &action);
        if !matches!(self.target, Target::Like { .. }) {
            st.phone_submit(&tag);
        }
        st.pending.insert(tag.clone());
        app.backend.request(Req::CommentAction { epoch: self.epoch, endpoint: endpoint.into(), body, tag });
        true
    }

    /// The controls stay above the keyboard. Long comments scroll inside the review.
    pub(super) fn draw(&mut self, app: &App, st: &mut State, pen: &mut Pen) -> bool {
        let ctx = pen.ui.ctx().clone();
        let id = field().with(self.review);
        let area = pen.screen;
        pen.touch.zone(id, area, 3, Kind::Pull { up: false, down: false });
        let outside = pen.tap(id.with("outside"), area).tapped;
        let x = area.left() + M;
        let w = area.width() - 2.0 * M;
        let look = pen.look.clone();
        let reply = matches!(self.target, Target::Reply { .. });
        let like = matches!(self.target, Target::Like { .. });
        let hint = if reply { tr!("comment-new-reply") } else { tr!("comment-new") };
        let (title, body, yes) = match &self.target {
            Target::Like { id, on } => {
                let Some(c) = comment(st, id) else { return true };
                let label = if *on { tr!("phone-lib-comment-like") } else { tr!("phone-lib-comment-unlike") };
                (label, format!("{}\n{}", c.author, c.text), if *on { tr!("ui-like") } else { tr!("ui-unlike") })
            }
            Target::Post => (tr!("phone-lib-comment-post"), st.draft.trim().to_owned(), tr!("comment-post")),
            Target::Reply { id, .. } => {
                let Some(c) = comment(st, id) else { return true };
                (tr!("phone-lib-comment-reply"), format!("{}\n{}", c.author, st.reply_draft.trim()), tr!("comment-reply"))
            }
        };
        let text = widgets::galley_wrapped(pen.ui, &body, look::typed(Role::Artist, look.text).font, look.ink, w, usize::MAX);
        let len = if self.review { (text.size().y + 20.0).max(64.0) } else { 64.0 };
        let height = (len + 128.0).min(area.height());
        let panel = area.with_min_y(area.bottom() - height);
        pen.ui.interact(panel, id.with("panel"), egui::Sense::click());
        let paint = pen.ui.painter();
        paint.rect_filled(area, 0.0, theme::with_alpha(egui::Color32::BLACK, 0.55));
        paint.rect_filled(panel, 22.0, look.ground);
        let head = if height >= 154.0 { 54.0 } else { 8.0 };
        if head > 8.0 {
            let public;
            let label = if !self.review {
                hint
            } else if !like && crate::i18n::current() != "en-US" {
                public = format!("{} · {}", tr!("dialog-public"), yes);
                public.as_str()
            } else {
                title
            };
            let y = panel.top() + 26.0;
            let discard = !self.review && if reply { !st.reply_draft.is_empty() } else { !st.draft.is_empty() };
            pen.write(pos2(x, y), Align::Min, Role::Row, label, look.ink, if discard { w - 52.0 } else { w });
            if discard && pen.icon(id.with("discard"), pos2(x + w - 22.0, y), Icon::Glyph(theme::icon::TRASH_2), 19.0, look.ink2) {
                if reply {
                    st.reply_draft.clear();
                    st.reply_to = None;
                } else {
                    st.draft.clear();
                }
                blur(&ctx);
                return true;
            }
        }
        let view = Rect::from_min_max(pos2(x, panel.top() + head), pos2(x + w, panel.bottom() - 64.0));
        let mut enter = false;
        if self.review {
            let at = pen.touch.roll(&ctx, id.with("preview"), view, 3, false, Some(len), 0.0);
            pen.ui.painter().with_clip_rect(view).galley(view.min - vec2(0.0, at), text, look.ink);
        } else {
            if std::mem::take(&mut self.focus) {
                ctx.memory_mut(|m| m.request_focus(field()));
            }
            let draft = if reply { &mut st.reply_draft } else { &mut st.draft };
            let r = playlist_edit::input(pen, field(), view, draft, hint, false);
            enter = r.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        }
        let valid = like || if reply { !st.reply_draft.trim().is_empty() } else { !st.draft.trim().is_empty() };
        let cancel = Rect::from_min_size(pos2(x, panel.bottom() - 56.0), vec2(w * 0.42, 48.0));
        let ok = Rect::from_min_max(pos2(cancel.right() + 8.0, cancel.top()), pos2(x + w, cancel.bottom()));
        let no = if self.review && !like { tr!("phone-lib-comment-again") } else { tr!("ui-cancel") };
        pen.write(cancel.center(), Align::Center, Role::Row, no, look.ink2, cancel.width() - 8.0);
        if outside || pen.tap(id.with("cancel"), cancel).tapped {
            return self.back(&ctx);
        }
        let yes = if self.review { yes } else { tr!("phone-lib-comment-review") };
        pen.ui.painter().rect_filled(ok, 24.0, if valid { look.ink } else { look.raised_hi });
        pen.write(ok.center(), Align::Center, Role::Row, yes, if valid { look.canvas } else { look.ink3 }, ok.width() - 12.0);
        if valid && (enter || pen.tap(id.with("ok"), ok).tapped) {
            blur(&ctx);
            if self.review {
                if !like && st.phone_uncertain() {
                    st.note = Some(tr!("phone-lib-comment-unconfirmed").into());
                } else if !self.submit(app, st) {
                    st.note = Some(if like { tr!("comment-like-unavailable") } else if reply { tr!("comment-replies-unavailable") } else { tr!("comment-unavailable") }.into());
                }
                return true;
            }
            pen.touch.nudge(field().with(true).with("preview"), -f32::MAX, 0.0);
            self.review = true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;

    fn setup() -> (crate::ui::testing::Tested, State) {
        let mut app = App::for_tests();
        app.show_comments = true;
        app.logged_in = true;
        app.play_loose(vec![Track { id: "song".into(), title: "Test".into(), ..Default::default() }], 0);
        app.asked();
        let c = Comment {
            id: "root".into(), author: "@person".into(), text: "Hello".into(), avatar: String::new(), published: String::new(),
            image: None, likes: String::new(), likes_liked: String::new(), replies: String::new(),
            creator: false, hearted: false, liked: false, replies_token: None, reply_params: Some("reply".into()),
            like_action: Some("thumb".into()), unlike_action: Some("unthumb".into()), mention: 0,
        };
        let st = State {
            video: Some("song".into()), create_params: Some("new".into()), root: vec![Node::Comment(Box::new(c), 0)], ..Default::default()
        };
        (app, st)
    }

    #[test]
    fn post_and_two_replies_survive_other_songs_without_sending() {
        let (app, mut st) = setup();
        let reply = |id: &str| Target::Reply { id: id.into(), thread: id.into() };
        st.draft = "main post".into();
        Editor::new(reply("first"), &mut st, app.backend.api().epoch());
        st.reply_draft = "one".into();
        Editor::new(reply("second"), &mut st, app.backend.api().epoch());
        st.reply_draft = "two".into();
        st.phone_video("next".into());
        assert!(st.draft.is_empty());
        Editor::new(reply("first"), &mut st, app.backend.api().epoch());
        assert!(st.reply_draft.is_empty());
        st.phone_video("song".into());
        assert_eq!(st.draft, "main post");
        Editor::new(reply("first"), &mut st, app.backend.api().epoch());
        assert_eq!(st.reply_draft, "one");
        Editor::new(reply("second"), &mut st, app.backend.api().epoch());
        assert_eq!(st.reply_draft, "two");
        assert!(app.asked().is_empty());
    }

    #[test]
    fn a_late_success_for_another_song_clears_only_the_sent_text() {
        for ok in [false, true] {
            let (app, mut st) = setup();
            let mut editor = Editor::new(Target::Post, &mut st, app.backend.api().epoch());
            st.draft = "outgoing".into();
            editor.review = true;
            assert!(editor.submit(&app, &mut st));
            let tag = st.pending.iter().next().unwrap().clone();
            st.phone_video("different".into());
            st.draft = "keep".into();
            st.phone_answer(&tag, ok);
            assert_eq!(st.draft, "keep");
            st.phone_video("song".into());
            assert_eq!(st.draft, if ok { "" } else { "outgoing" });
            assert!(!st.sending);
        }
    }

    #[test]
    fn old_channel_or_switch_in_progress_blocks_every_action() {
        for target in [Target::Post, Target::Reply { id: "root".into(), thread: "root".into() }, Target::Like { id: "root".into(), on: true }] {
            let (mut app, mut st) = setup();
            let epoch = app.backend.api().epoch();
            let mut editor = Editor::new(target, &mut st, epoch);
            editor.review = true;
            st.draft = "test".into();
            st.reply_draft = "test".into();
            app.switching_to = Some("other".into());
            assert!(!editor.submit(&app, &mut st));
            app.switching_to = None;
            editor.epoch = epoch.wrapping_add(1);
            assert!(!editor.submit(&app, &mut st));
            assert!(app.asked().is_empty() && st.pending.is_empty() && !st.sending);
        }
    }

    #[test]
    fn an_unconfirmed_post_or_reply_keeps_its_text_until_refresh() {
        for target in [Target::Post, Target::Reply { id: "root".into(), thread: "root".into() }] {
            let (app, mut st) = setup();
            let epoch = app.backend.api().epoch();
            let mut editor = Editor::new(target, &mut st, epoch);
            editor.review = true;
            st.draft = "post".into();
            st.reply_draft = "reply".into();
            assert!(editor.submit(&app, &mut st));
            let tag = st.pending.iter().next().unwrap().clone();
            assert!(matches!(app.asked().as_slice(), [Req::CommentAction { epoch: sent, .. }] if *sent == epoch));
            st.phone_answer(&tag, false);
            st.sending = false;
            assert!(st.phone_uncertain());
            assert!(!editor.submit(&app, &mut st));
            assert_eq!(st.draft, "post");
            assert_eq!(st.reply_draft, "reply");
            assert!(app.asked().is_empty());
        }
    }

    #[test]
    fn post_needs_review_account_and_same_song() {
        let (mut app, mut st) = setup();
        let mut editor = Editor::new(Target::Post, &mut st, app.backend.api().epoch());
        st.draft = "  A draft  ".into();
        assert!(!editor.submit(&app, &mut st));
        editor.review = true;
        app.logged_in = false;
        assert!(!editor.submit(&app, &mut st));
        app.logged_in = true;
        st.video = Some("old".into());
        assert!(!editor.submit(&app, &mut st));
        st.video = Some("song".into());
        assert!(!editor.back(&app.ctx));
        assert!(!editor.submit(&app, &mut st));
        assert!(app.asked().is_empty());
        editor.review = true;
        assert!(editor.submit(&app, &mut st));
        assert!(!editor.submit(&app, &mut st));
        assert!(matches!(app.asked().as_slice(), [Req::CommentAction { endpoint, body, tag, .. }]
            if endpoint == "comment/create_comment" && body["commentText"] == "A draft" && body["createCommentParams"] == "new" && tag.ends_with(":posted")));
    }

    #[test]
    fn replies_go_to_the_right_thread_and_likes_use_the_service_token() {
        let (app, mut st) = setup();
        let like = Editor::new(Target::Like { id: "root".into(), on: true }, &mut st, app.backend.api().epoch());
        assert!(like.submit(&app, &mut st));
        assert!(!like.submit(&app, &mut st));
        assert!(matches!(app.asked().as_slice(), [Req::CommentAction { body, .. }] if body["actions"][0] == "thumb"));
        let mut reply = Editor::new(Target::Reply { id: "root".into(), thread: "root".into() }, &mut st, app.backend.api().epoch());
        reply.review = true;
        st.reply_draft = "  ".into();
        assert!(!reply.submit(&app, &mut st));
        st.reply_draft = "Thanks!".into();
        assert!(reply.submit(&app, &mut st));
        assert!(st.threads.contains_key("root"));
        assert!(matches!(app.asked().as_slice(), [Req::CommentAction { body, tag, .. }]
            if body["createReplyParams"] == "reply" && tag.ends_with(":replied:root")));
    }
}
