//! Lyric controls shared between Settings and the lyrics panel.

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, widgets};
use super::listening::{self, Page};
use super::look::Role;
use super::parts::{M, Pen};

pub fn draw(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    if let Some(t) = app.playing_track() {
        let pic = Rect::from_min_size(pos2(pen.left + M, y), vec2(64.0, 64.0));
        widgets::paint_song_cover(pen.ui, pic, t, 14.0);
        let x = pic.right() + 16.0;
        let width = pen.right - M - x;
        pen.write(pos2(x, pic.center().y - 11.0), Align::Min, Role::Row, &t.title, pen.look.ink, width);
        pen.write(pos2(x, pic.center().y + 11.0), Align::Min, Role::Body, &t.artist_line(), pen.look.ink3, width);
        y = pic.bottom() + 18.0;
        y = listening::link(app, pen, y, Page::Edit);
    }
    for page in [Page::Sources, Page::Languages, Page::Timing, Page::Type] {
        y = listening::link(app, pen, y, page);
    }
    let (end, tapped) = super::settings::toggle(pen, y + 16.0, Id::unique("m-lyrics-fps"), tr!("phone-play-type-rate"), tr!("phone-lyrics-rate-why"), app.lyrics_full_rate);
    if tapped {
        app.lyrics_full_rate = !app.lyrics_full_rate;
    }
    end
}
