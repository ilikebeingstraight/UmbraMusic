//! One choice for links from every phone sheet, saved by the shared settings.
use egui::Id;

use super::super::App;
use super::parts::Pen;
use super::settings;

pub(super) fn draw(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    let id = Id::unique("m-sharing");
    let top = pen.heading(y + 12.0, id, tr!("settings-sharing"), None, None).0 - 6.0;
    let (end, tapped) = settings::toggle(pen, top, id.with("links"), tr!("settings-youtube-links"), tr!("settings-youtube-links-desc"), app.youtube_links);
    if tapped {
        app.youtube_links = !app.youtube_links;
    }
    end + 16.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{self, Link};
    use crate::model::{Target, Track};
    use crate::ui::Action;

    #[test]
    fn both_destinations_round_trip_from_the_share_sheet() {
        let mut app = App::for_tests();
        for plain in [false, true] {
            app.youtube_links = plain;
            let host = if plain { "https://www.youtube.com/" } else { "https://music.youtube.com/" };
            for target in [Target::Playlist("PLabc123".into()), Target::Artist("UCabc123".into())] {
                app.apply(Action::Share(target.clone()));
                let url = app.share_pending.take().unwrap();
                assert!(url.starts_with(host));
                assert_eq!(link::parse(&url), Some(Link::Page(target)));
            }
            let id = "Cdef1234_-1".to_owned();
            app.apply(Action::Share(Target::Song(Track { id: id.clone(), ..Default::default() })));
            let url = app.share_pending.take().unwrap();
            assert!(url.starts_with(host));
            assert_eq!(link::parse(&format!("Now playing {url}&t=1m32s")), Some(Link::Song { id, list: None, start: Some(92) }));
        }
    }
}
