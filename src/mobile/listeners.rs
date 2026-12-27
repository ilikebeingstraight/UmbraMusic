//! The room can have two people with the same name. Roles follow their ids.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, jam::Session};
use super::look::{ON, Role};
use super::parts::{Icon, M, Pen};
use crate::theme::icon;

pub(super) fn host_name(room: &Session) -> Option<&str> {
    room.members.iter().find(|m| m.id == room.host).map(|m| m.name.trim()).filter(|n| !n.is_empty())
}

fn badge(host: bool, me: bool) -> &'static str {
    match (host, me) {
        (true, true) => tr!("phone-play-jamq-me-host"),
        (true, false) => tr!("jam-host"),
        (false, true) => tr!("phone-play-jamq-me"),
        (false, false) => "",
    }
}

pub fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let room = &app.jam;
    if room.members.is_empty() {
        return y;
    }
    let count = tr!("phone-play-people", count = room.member_count());
    let y = pen.heading(y, Id::unique("m-jam-people"), &count, None, None).0 - 8.0;
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let l = pen.look.clone();
    for (i, member) in room.members.iter().enumerate() {
        let row = Rect::from_min_size(pos2(x, y + 50.0 * i as f32), vec2(w, 50.0));
        if !pen.sees(row) {
            continue;
        }
        let host = room.host == member.id;
        let me = room.you == member.id;
        let mid = row.center().y + pen.rise(i);
        let glyph = if host { icon::CROWN } else { icon::HEADPHONES };
        pen.draw_icon(pos2(x + 13.0, mid), Icon::Glyph(glyph), 20.0, if host { ON } else { l.ink3 });
        let tag = pen.write(pos2(row.right(), mid), Align::Max, Role::Small, badge(host, me), if me { ON } else { l.ink2 }, w * 0.42);
        let name = member.name.trim();
        let name = if name.is_empty() { tr!("jam-guest") } else { name };
        pen.write(pos2(x + 40.0, mid), Align::Min, Role::Row, name, l.ink, tag.left() - x - 50.0);
        pen.settle();
    }
    y + 50.0 * room.member_count() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jam::{Jam, Member};
    use crate::ui::Page;

    #[test]
    fn a_new_host_gets_the_badge_even_when_their_name_matches() {
        let mut app = App::for_tests();
        app.go(Page::Jam);
        app.jam.conn = Some(Jam::test_connection().0);
        app.jam.welcomed = true;
        app.jam.you = "a".into();
        app.jam.host = "b".into();
        app.jam.members = ["a", "b"].map(|id| Member { id: id.into(), name: "Sam".into() }).into();
        app.frame([360.0, 640.0], 0.02);
        assert_eq!(host_name(&app.jam), Some("Sam"));
        assert!(!app.jam.is_host());
        app.jam.host = "a".into();
        app.jam.members[0].name = "  Sam A  ".into();
        app.frame([360.0, 640.0], 0.06);
        assert_eq!(host_name(&app.jam), Some("Sam A"));
        assert!(app.jam.is_host());
        assert_ne!(badge(true, true), badge(true, false));
    }
}
