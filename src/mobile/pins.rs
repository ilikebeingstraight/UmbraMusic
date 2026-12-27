//! A long press on a cover opens the same sheet as the collection it belongs to.
//! Library pins live on this device. Listen again pins come from YouTube Music.

use super::super::{Action, App, actions, lists::LIKED_MUSIC, saved};
use super::parts::{ICON_SHARE, Icon, PLAY_NEXT};
use crate::model::{Card, Target};
use crate::theme::icon;

type Choice = (Icon, &'static str, Action);

fn mark(on: bool) -> Icon {
    Icon::Glyph(if on { icon::PIN_OFF } else { icon::PIN })
}

pub(super) fn playlist(app: &App, id: &str) -> Option<Choice> {
    let on = app.pinned.iter().any(|p| p == id);
    if !on {
        let local = |cards: &[Card]| cards.iter().any(|c| matches!(&c.target, Target::Playlist(p) if p == id));
        let in_library = if crate::transfer::listen::is(id) {
            matches!(app.transfer.lists(), crate::transfer::Lists::Ready(cards) if local(&cards))
        } else {
            app.logged_in && app.library.as_ref().map(|l| &l.playlists).or(app.sidebar_cache.as_ref()).is_some_and(|c| local(c))
        };
        if !in_library || id == LIKED_MUSIC {
            return None;
        }
    }
    let label = if on { tr!("widget-unpin-playlist") } else { tr!("widget-pin-playlist") };
    Some((mark(on), label, Action::Pin(id.to_owned(), !on)))
}

pub(super) fn speed(app: &App, target: &Target) -> Option<Choice> {
    if !app.logged_in {
        return None;
    }
    let on = crate::ytm::speed_dial(target)?;
    let label = if on { tr!("widget-unpin-speed-dial") } else { tr!("widget-pin-speed-dial") };
    Some((mark(on), label, Action::SpeedDial(target.clone(), !on)))
}

pub(super) fn choices(app: &App, c: &Card) -> Vec<Choice> {
    let t = &c.target;
    let mut options = vec![(Icon::Glyph(icon::CHEVRON_RIGHT), tr!("settings-open"), Action::Open(t.clone()))];
    if let Target::Playlist(id) = t {
        options.extend(playlist(app, id));
    }
    options.extend(speed(app, t));
    options.push((Icon::Glyph(icon::PLAY), tr!("ui-play"), Action::PlayCollection(t.clone(), false)));
    options.push((Icon::Glyph(icon::SHUFFLE), tr!("ui-shuffle-play"), Action::PlayCollection(t.clone(), true)));
    if matches!(t, Target::Album(_) | Target::Playlist(_)) {
        options.push((Icon::Path(PLAY_NEXT), tr!("player-play-next"), Action::QueueCollection(t.clone(), true)));
        options.push((Icon::Glyph(icon::LIST_MUSIC), tr!("ui-add-queue"), Action::QueueCollection(t.clone(), false)));
        options.push((Icon::Glyph(icon::DOWNLOAD), tr!("settings-download"), Action::DownloadMany(Some(t.clone()), c.title.clone(), None)));
    }
    if app.logged_in && let Target::Album(id) = t && !crate::ytm::uploaded(id) && let Some(on) = saved::album(id) {
        let label = if on { tr!("ui-remove-library") } else { tr!("ui-save-library") };
        options.push((Icon::Glyph(icon::LIBRARY), label, Action::SaveToLibrary(t.clone(), !on)));
    }
    if actions::shareable(t) {
        options.push((ICON_SHARE, tr!("ui-share"), Action::Share(t.clone())));
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_library_playlist_can_be_pinned_and_unpinned() {
        let mut app = App::for_tests();
        let card = Card {
            title: "Test".into(), subtitle: String::new(), thumbs: vec![], target: Target::Playlist("PL7".into()),
            round: false, links: vec![], album: None,
        };
        app.sidebar_cache = Some(vec![card.clone()]);
        assert!(playlist(&app, "PL7").is_none());
        app.logged_in = true;
        assert!(playlist(&app, "PL8").is_none());
        assert!(speed(&app, &card.target).is_none());
        let (_, _, pin) = playlist(&app, "PL7").unwrap();
        app.apply(pin);
        assert!(app.pinned.first().is_some_and(|id| id == "PL7"));
        let (_, _, unpin) = playlist(&app, "PL7").unwrap();
        app.apply(unpin);
        assert!(!app.pinned.iter().any(|id| id == "PL7"));
    }
}
