//! Edit the actual playlist order. A setVideoId names one copy of a song.

use egui::{Align, Id, Rect, Stroke, pos2, vec2};

use super::super::{Action, App, Page, lists::Opened, widgets};
use super::look::Role;
use super::owner::Kind;
use super::pace::{Need, need};
use super::parts::{Icon, M, Pen, ROW};
use crate::model::Track;
use crate::platform::Haptic;
use crate::theme::icon;

pub struct State {
    list: String,
    epoch: u64,
    held: Option<Held>,
    arrows: Option<Held>,
    remove: Option<String>,
}

struct Held {
    key: Id,
    load: u64,
    count: usize,
    set: String,
    from: usize,
    over: usize,
    scroll: f32,
}

pub(super) fn owner(app: &App) -> Option<&Opened> {
    let Page::Playlist(id) = &app.page else { return None };
    if !app.editing() || app.switching_to.is_some() || app.deleting_soon(id)
        || matches!(id.as_str(), "LM" | "SE" | crate::ytm::LIBRARY_SONGS)
        || crate::transfer::listen::is(id) || crate::ytm::library_artist(id) || crate::ytm::is_show(id)
    {
        return None;
    }
    app.opened(id).filter(|o| o.c.owned && !o.c.is_album)
}

pub(super) fn busy(app: &App, id: &str) -> bool {
    app.lists.loading(id) || app.sorting.contains_key(id) || app.lists.moving(id)
}

pub(super) fn editable(app: &App, id: &str) -> bool {
    owner(app).is_some_and(|o| o.c.id == id)
}

pub(super) fn open(app: &mut App) {
    let Page::Playlist(list) = &app.page else { return };
    if editable(app, list) {
        app.mobile.order = Some(State { list: list.clone(), epoch: app.backend.api().epoch(), held: None, arrows: None, remove: None });
    }
}

pub(super) fn back(app: &mut App) -> bool {
    let Some(s) = &mut app.mobile.order else { return false };
    if s.remove.take().is_none() && s.arrows.take().is_none() {
        app.mobile.order = None;
    }
    true
}

/// A separate scroller keeps the ordinary playlist at its previous position.
pub(super) fn panel(pen: &mut Pen, id: Id, title: &str, list: &str) -> (Rect, bool) {
    let (screen, ink) = (pen.screen, pen.look.ink);
    pen.touch.zone(id.with("block"), screen, 3, Kind::List { at_top: true });
    pen.ui.interact(screen, id.with("surface"), egui::Sense::click());
    pen.ui.painter().rect_filled(screen, 0.0, pen.look.canvas);
    let y = pen.top;
    let back = pen.icon(id.with("back"), pos2(screen.left() + 28.0, y + 34.0), Icon::Glyph(icon::CHEVRON_LEFT), 26.0, ink);
    pen.write(pos2(screen.left() + 56.0, y + 22.0), Align::Min, Role::Title, title, ink, screen.width() - 76.0);
    pen.write(pos2(screen.left() + 56.0, y + 50.0), Align::Min, Role::Body, list, pen.look.ink3, screen.width() - 76.0);
    (screen.with_min_y(y + 76.0).with_max_y(screen.bottom() - pen.bottom - 8.0), back)
}

pub(super) fn overlay(app: &mut App, pen: &mut Pen) {
    let Some(mut s) = app.mobile.order.take() else { return };
    if !editable(app, &s.list) || app.backend.api().epoch() != s.epoch || app.settings_open || app.np_open {
        return;
    }
    let key = Id::unique(("playlist-order", &s.list));
    let Some(o) = app.lists.get(&s.list) else { return };
    let (mut view, close) = panel(pen, key, tr!("phone-lib-edit-tracks"), &o.c.title);
    if close && s.arrows.take().is_none() && s.remove.take().is_none() {
        return;
    }
    let loading = app.lists.loading(&s.list) || app.sorting.contains_key(&s.list);
    let sorted = o.c.sorts.iter().any(|sort| sort.on && !sort.manual);
    let shown: Vec<_> = o.c.tracks.iter().enumerate().filter_map(|(i, t)| pen.shows(t).then_some(i)).collect();
    let missing = !o.complete || o.c.set_ids.len() != o.c.tracks.len() || o.c.set_ids.iter().any(Option::is_none);
    let hint = if loading { tr!("ui-loading") } else if missing { tr!("status-playlist-reload") }
        else if shown.is_empty() { tr!("nav-empty") } else if sorted { tr!("phone-lib-order-sorted") }
        else if shown.len() == 1 { tr!("ui-remove-playlist") } else { tr!("phone-lib-order-hint") };
    let h = pen.lines(view.min + vec2(M, 0.0), Align::Min, Role::Body, hint, pen.look.ink2, view.width() - 2.0 * M, 4);
    view.min.y += h + 14.0;
    if missing && !loading {
        if pen.pill(key.with("reload"), view.left() + M, view.top(), tr!("ui-try-again"), false).0 {
            app.refresh();
            app.mobile.order = Some(s);
            return;
        }
        // A newly added song may still lack its setVideoId. Other copies that
        // already have one can be removed independently.
        view.min.y += 60.0;
    }
    let action = rows(&mut s, pen, key.with(o.load), view, o, &shown, loading, sorted || missing);
    // Apply before any queued load or account change could retarget a row index.
    if let Some(action) = action {
        app.apply(action);
        need(pen.ui.ctx(), Need::Next, "playlist edit");
    }
    app.mobile.order = Some(s);
}

fn rows(s: &mut State, pen: &mut Pen, key: Id, view: Rect, o: &Opened, shown: &[usize], loading: bool, sorted: bool) -> Option<Action> {
    let (ctx, n, c) = (pen.ui.ctx().clone(), shown.len(), &o.c);
    let mut at = pen.touch.roll(&ctx, key, view, 3, false, Some(n as f32 * ROW), 0.0);
    let movable = !loading && !sorted && n > 1;
    if s.arrows.as_ref().is_some_and(|a| !movable || a.load != o.load || a.count != n || c.set_ids[shown[a.from]].as_ref() != Some(&a.set)) {
        s.arrows = None;
    }
    if loading || s.remove.as_ref().is_some_and(|set| !c.set_ids.iter().any(|x| x.as_ref() == Some(set))) {
        s.remove = None;
    }
    let visible = |at: f32| (at / ROW).floor().max(0.0) as usize..(((at + view.height()) / ROW).ceil() as usize).min(n);
    if movable && s.held.is_none() {
        for j in visible(at) {
            let Some(set) = c.set_ids[shown[j]].as_ref() else { continue };
            let grip = key.with(("grip", j, set));
            if pen.touch.drag(grip).is_some() {
                super::haptic::play(Haptic::Lift);
                s.remove = None;
                s.arrows = None;
                s.held = Some(Held { key: grip, load: o.load, count: n, set: set.clone(), from: j, over: j, scroll: at });
                break;
            }
        }
    }
    let mut lifted = None;
    let mut action = None;
    if let Some(mut held) = s.held.take()
        && movable && held.load == o.load && held.count == n
        && c.set_ids[shown[held.from]].as_ref() == Some(&held.set)
        && let Some(d) = pen.touch.drag(held.key)
        && !pen.touch.taken
    {
        let edge = (d.at.y - view.bottom() + 42.0).max(0.0) - (view.top() + 42.0 - d.at.y).max(0.0);
        let tap = d.moved.length() <= super::owner::SLOP;
        let by = if tap { 0.0 } else { edge.clamp(-60.0, 60.0) * 12.0 * ctx.input(|i| i.stable_dt).min(0.08) };
        at = pen.touch.nudge(key, by, view.height());
        let y = (held.from as f32 * ROW + d.moved.y + at - held.scroll).clamp(0.0, (n - 1) as f32 * ROW);
        let over = (y / ROW).round() as usize;
        if std::mem::replace(&mut held.over, over) != over {
            super::haptic::play(Haptic::Step);
        }
        lifted = Some((held.from, over, y));
        if d.let_go.is_some() {
            if tap {
                s.arrows = Some(held);
                need(&ctx, Need::Next, "playlist arrows");
            } else if let Some(gap) = gap(shown, c.tracks.len(), held.from, over) {
                let from = shown[held.from];
                action = Some(Action::PlaylistMove { from, gap, id: c.tracks[from].id.clone() });
            }
        } else {
            s.held = Some(held);
            if by != 0.0 {
                need(&ctx, Need::Next, "move playlist row");
            }
        }
    }
    let clip = pen.ui.clip_rect();
    pen.ui.set_clip_rect(clip.intersect(view));
    let rect = |y: f32| Rect::from_min_size(view.min + vec2(0.0, y - at), vec2(view.width(), ROW));
    for j in visible(at) {
        let i = shown[j];
        let set = c.set_ids.get(i).and_then(Option::as_ref);
        let mut y = j as f32 * ROW;
        if let Some((from, over, _)) = lifted {
            if j == from { continue; }
            y += if from < j && j <= over { -ROW } else if over <= j && j < from { ROW } else { 0.0 };
        }
        let r = rect(y);
        let ask = set.is_some() && set == s.remove.as_ref();
        let arrows = s.arrows.as_ref().is_some_and(|a| a.from == j);
        one(pen, r, &c.tracks[i], movable && !ask && !arrows, ask || arrows);
        let Some(set) = set.filter(|_| !loading && lifted.is_none()) else { continue };
        let right = r.right();
        if movable && !ask && !arrows {
            pen.touch.zone(key.with(("grip", j, set)), r.with_min_x(right - 58.0).intersect(view), 3, Kind::Handle);
        }
        let mid = pos2(r.left() + 28.0, r.center().y);
        let minus = Rect::from_center_size(mid, vec2(48.0, ROW)).intersect(view);
        if pen.tap(key.with(("remove", j, set)), minus).tapped {
            s.arrows = None;
            s.remove = (!ask && !arrows).then(|| set.clone());
        }
        pen.draw_icon(mid, Icon::Glyph(if ask || arrows { icon::X } else { icon::LIST_MINUS }), 20.0, pen.look.ink2);
        if arrows {
            for (to, offset, mark) in [(j.saturating_sub(1), 80.0, icon::CHEVRON_UP), (j + 1, 28.0, icon::CHEVRON_DOWN)] {
                let Some(gap) = gap(shown, c.tracks.len(), j, to) else { continue };
                let center = pos2(right - offset, mid.y);
                let r = Rect::from_center_size(center, vec2(48.0, 48.0));
                let tap = pen.tap(key.with(("step", j, set, to)), r.intersect(view));
                pen.raised(r.shrink(3.0), 20.0, tap.press);
                pen.draw_icon(center, Icon::Glyph(mark), 20.0, pen.look.ink);
                if tap.tapped {
                    s.arrows = None;
                    action = Some(Action::PlaylistMove { from: i, gap, id: c.tracks[i].id.clone() });
                }
            }
        } else if ask {
            let yes = r.with_min_x(right - 96.0);
            pen.write(yes.center(), Align::Center, Role::Body, tr!("ui-remove"), pen.look.ink, 88.0);
            if pen.tap(key.with(("yes", j, set)), yes.intersect(view)).tapped {
                s.remove = None;
                action = Some(Action::RemoveFromPlaylist(vec![i]));
            }
        }
    }
    if let Some((from, _, y)) = lifted {
        let r = rect(y);
        pen.raised(r.shrink2(vec2(6.0, 0.0)), 20.0, 1.0);
        one(pen, r, &c.tracks[shown[from]], true, false);
    }
    pen.ui.set_clip_rect(clip);
    action
}

fn gap(shown: &[usize], len: usize, from: usize, to: usize) -> Option<usize> {
    (from != to && from < shown.len() && to < shown.len()).then(|| {
        shown.get(to + usize::from(to > from)).copied().unwrap_or(len)
    })
}

fn one(pen: &Pen, rect: Rect, t: &Track, moveable: bool, ask: bool) {
    let mid = rect.center().y;
    let pic = Rect::from_min_size(pos2(rect.left() + 56.0, mid - 22.0), vec2(44.0, 44.0));
    widgets::paint_song_cover(pen.ui, pic, t, 14.0);
    let x = pic.right() + 12.0;
    let w = rect.right() - x - if ask { 108.0 } else if moveable { 60.0 } else { M };
    pen.write(pos2(x, mid - 10.0), Align::Min, Role::Row, &t.title, pen.look.ink, w);
    pen.write(pos2(x, mid + 11.0), Align::Min, Role::Body, &t.artist_line(), pen.look.ink3, w);
    if moveable {
        for dy in [-3.5, 3.5] {
            pen.ui.painter().hline(rect.right() - 41.0..=rect.right() - 23.0, mid + dy, Stroke::new(1.6, pen.look.ink2));
        }
    }
}

#[cfg(test)]
pub(super) fn sample() -> crate::ui::testing::Tested {
    let mut app = App::for_tests();
    app.logged_in = true;
    app.page = Page::Playlist("PL1".into());
    let c = crate::backend::Collection {
        id: "PL1".into(), title: "Test list".into(), is_album: false, owned: true,
        tracks: ["x", "y", "x"].map(|v| Track { title: v.into(), id: v.into(), ..Default::default() }).into(),
        set_ids: ["a", "b", "c"].map(|s| Some(s.into())).into(),
        save_id: None, mix: None, subtitle: String::new(), artists: vec![], description: None,
        thumbs: vec![], album_credit_videos: vec![], count: Some(3), sorts: vec![], suggestions_token: Some("first".into()),
    };
    let load = app.lists.load("PL1", false, false).unwrap().load;
    app.lists.arrived(load, c, false, &[]);
    app.asked();
    app
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Req;

    #[test]
    fn gaps_follow_the_next_visible_track_or_actual_end() {
        let visible = [0, 3, 5];
        assert_eq!(gap(&visible, 7, 0, 0), None);
        assert_eq!(gap(&visible, 7, 2, 1), Some(3));
        assert_eq!(gap(&visible, 7, 0, 1), Some(5));
        assert_eq!(gap(&visible, 7, 1, 2), Some(7));
    }

    #[test]
    fn dragging_the_second_copy_moves_that_set_id_unless_it_changed() {
        for changed in [false, true] {
            let mut app = sample();
            open(&mut app);
            let size = [480.0, 1067.0];
            app.frame(size, 0.1);
            app.frame(size, 0.7);
            let at = |y| pos2(448.0, crate::platform::get().insets().top + y);
            let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            app.frame_with(size, 0.8, vec![egui::Event::PointerMoved(at(276.0)), button(at(276.0), true)]);
            assert!(app.mobile.order.as_ref().unwrap().held.is_some());
            if changed {
                app.lists.collection_mut("PL1").unwrap().set_ids.swap(0, 2);
            }
            app.frame_with(size, 0.9, vec![egui::Event::PointerMoved(at(148.0))]);
            app.frame_with(size, 1.0, vec![button(at(148.0), false)]);
            let sent = app.asked().into_iter().filter_map(|r| match r {
                Req::MoveInPlaylist { set_id, before, .. } => Some((set_id, before)),
                _ => None,
            }).collect::<Vec<_>>();
            if changed {
                assert!(sent.is_empty());
            } else {
                assert_eq!(sent, [("c".into(), Some("a".into()))]);
            }
        }
    }

    #[test]
    fn tapping_the_grip_then_up_moves_the_right_copy_and_back_only_hides_the_arrows() {
        let mut app = sample();
        open(&mut app);
        let size = [480.0, 1067.0];
        app.frame(size, 0.1);
        app.frame(size, 0.7);
        let tap = |app: &mut crate::ui::testing::Tested, now, x| {
            let pos = pos2(x, crate::platform::get().insets().top + 276.0);
            for (dt, pressed) in [(0.0, true), (0.05, false)] {
                let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                app.frame_with(size, now + dt, vec![egui::Event::PointerMoved(pos), button]);
            }
            app.frame(size, now + 0.1);
        };
        tap(&mut app, 0.8, 448.0);
        assert!(app.mobile.order.as_ref().unwrap().arrows.is_some());
        assert!(back(&mut app) && app.mobile.order.is_some());
        app.frame(size, 1.0);
        tap(&mut app, 1.2, 448.0);
        tap(&mut app, 1.5, 400.0);
        assert!(app.asked().iter().any(|r| matches!(r, Req::MoveInPlaylist { set_id, before, .. } if set_id == "c" && before.as_deref() == Some("b"))));
    }

    #[test]
    fn back_cancels_the_occurrence_before_leaving_the_editor() {
        let mut app = sample();
        open(&mut app);
        app.mobile.order.as_mut().unwrap().remove = Some("c".into());
        assert!(back(&mut app) && app.mobile.order.is_some());
        assert!(back(&mut app) && app.mobile.order.is_none());
        assert!(app.asked().is_empty());
        app.logged_in = false;
        open(&mut app);
        assert!(app.mobile.order.is_none());
    }

    #[test]
    fn remove_targets_the_second_copy_and_undo_keeps_its_original_position() {
        let mut app = sample();
        open(&mut app);
        let size = [480.0, 1067.0];
        app.frame(size, 0.1);
        app.frame(size, 0.7);
        let y = crate::platform::get().insets().top + 276.0;
        for (now, x) in [(0.8, 28.0), (1.1, 430.0)] {
            let pos = pos2(x, y);
            for (dt, pressed) in [(0.0, true), (0.05, false)] {
                let button = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                app.frame_with(size, now + dt, vec![egui::Event::PointerMoved(pos), button]);
            }
            app.frame(size, now + 0.1);
        }
        let ids = |app: &App| app.lists.get("PL1").unwrap().c.set_ids.clone();
        assert_eq!(ids(&app), [Some("a".into()), Some("b".into())]);
        app.apply(Action::Undo);
        assert_eq!(ids(&app), [Some("a".into()), Some("b".into()), Some("c".into())]);
        assert!(!app.asked().iter().any(|r| matches!(r, Req::RemoveFromPlaylist { .. })));
    }
}
