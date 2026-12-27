//! What a press or a scroll does, apart from how the page is drawn: the PC's pages and the
//! phone's call the same functions, so both do the same.

use std::time::Duration;

use super::{Action, App, BackupPrompt, LibTab, ONLINE_WAIT_MOST, Page, pages};
use crate::backend::{ArtistReleaseShelf, Backend, Req};
use crate::link;
use crate::model::{ShelfKind, Target, Track};
use crate::transfer::listen;
use crate::ytm::Scope;

/// What a list's page may offer: which buttons it has, and what they'd do.
#[derive(Default)]
pub(super) struct CollectionView {
    /// Liked Music, Episodes for later, an artist's songs in the library or a Spotify
    /// playlist: not one to save, remove, edit or delete.
    #[allow(dead_code)] // The phone's.
    pub auto: bool,
    /// Your own playlist, Liked Music and Episodes for later included.
    pub owned: bool,
    /// Your own playlist, to edit or delete.
    pub own: bool,
    /// Its cover opens Edit playlist.
    pub editable: bool,
    /// What saving it to the library, or taking it out, goes by; `None`: it can't be.
    pub save_id: Option<String>,
    pub saved: bool,
    /// Whether it's kept downloaded; `None` for what can't be.
    pub kept: Option<bool>,
    /// Its download under way: songs done, songs in all, cancelled.
    pub run: Option<(usize, usize, bool)>,
    pub downloaded: bool,
    /// Its songs can be dragged into another order.
    pub movable: bool,
    /// Songs to add are suggested under it.
    pub suggest: bool,
    /// A new order is on its way.
    pub sorting: bool,
    /// No sort may start now.
    pub busy: bool,
    /// The song it was left at, when that isn't the first.
    pub resume_at: Option<usize>,
    /// Kept in sync with a Spotify playlist.
    pub synced: Option<crate::transfer::sync::Row>,
}

/// The questions that wait their turn, one at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Question {
    /// `App.dialog`.
    Dialog,
    /// The first of `App.download_confirmations`.
    LargeDownload,
    /// Whether to turn on the backup stream after YouTube asked for a check.
    Backup,
}

/// The answers to `Question::Backup`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Backup {
    TurnOn,
    Settings,
    NotNow,
}

/// Asks for more of an artist's releases on `shelf`, their `i`th: true when there's more to
/// come and none on its way.
pub(super) fn ask_releases(backend: &Backend, artist: &str, asked: std::time::Instant, i: usize, shelf: &mut ArtistReleaseShelf) -> bool {
    let Some(source) = shelf.start() else { return false };
    backend.request(Req::ArtistReleases { id: artist.to_owned(), asked, shelf: i, source });
    true
}

impl App {
    /// Home is scrolled to `remaining` points from its end: its next shelves.
    pub(super) fn home_near_end(&mut self, remaining: f32, now: f64) {
        // A refresh can leave old shelves visible while the next feed is on its way.
        if self.home_stale || self.home_loading {
            return;
        }
        let Some(h) = &mut self.home else { return };
        // A failed fetch reports nothing (it's a quiet request): allow a retry later.
        if h.loading_more.is_some_and(|t| now - t > 20.0) {
            h.loading_more = None;
        }
        if remaining < 700.0 && h.loading_more.is_none()
            && let Some(token) = h.continuation.clone()
        {
            h.loading_more = Some(now);
            self.backend.request_load(Req::HomeMore(token, self.home_videos), self.home_load);
        }
    }

    /// More songs like the last of Home's Quick picks.
    pub(super) fn more_quick_picks(&mut self) {
        let Some(h) = &mut self.home else { return };
        if self.home_stale || self.home_loading || h.picks_loading || h.picks_expanded {
            return;
        }
        let picks = crate::model::quick_picks(&h.shelves, self.locale.hl).and_then(|i| h.shelves.get(i));
        let seed = match picks.map(|s| &s.kind) {
            Some(ShelfKind::Songs { tracks, .. }) => tracks.last().map(|t| t.id.clone()),
            _ => None,
        };
        if let Some(seed) = seed {
            h.picks_loading = true;
            self.backend.request_load(Req::MoreQuickPicks(seed), self.home_load);
        }
    }

    /// A page that couldn't load offline: asked again quietly, less often the longer it
    /// lasts; reachable, it loads (#366). `wall`: `super::clock`.
    pub(super) fn poll_online(&mut self, ctx: &egui::Context, wall: f64) {
        let mut next = *self.online_check.get_or_insert(wall + self.online_wait);
        if wall >= next {
            self.online_wait = (self.online_wait * 2.0).min(ONLINE_WAIT_MOST);
            next = wall + self.online_wait;
            self.online_check = Some(next);
            self.backend.request(Req::Reachable);
        }
        ctx.request_repaint_after(Duration::from_secs_f64((next - wall).max(0.1)));
    }

    /// The Library's tabs swap in place, with nothing to go back to; the one shown loads again.
    pub(super) fn set_library_tab(&mut self, tab: LibTab) {
        if self.page == Page::Library(tab) {
            self.refresh();
        } else {
            self.page = Page::Library(tab);
            self.page_loaded();
        }
    }

    /// Where the search on show looks: everywhere, the library or the uploads.
    pub(super) fn set_search_scope(&mut self, scope: Scope) {
        let Page::Search(q) = &self.page else { return };
        if self.scope_for(q) == scope {
            self.refresh();
        } else {
            self.search_scope = (q.clone(), scope);
            self.page_loaded();
        }
    }

    /// Something was typed in the search box: suggestions once the typing pauses.
    pub(super) fn search_edited(&mut self, now: f64) {
        self.suggest_sel = None;
        self.suggest_due = Some(now + 0.22);
        if self.search_text.trim().is_empty() {
            self.suggestions = Default::default();
        }
    }

    /// The search box was emptied: what was searched for before comes up at once.
    pub(super) fn search_cleared(&mut self, now: f64) {
        self.search_text.clear();
        self.suggestions = Default::default();
        self.suggest_sel = None;
        self.suggest_due = Some(now);
    }

    /// What's in the search box is searched for; a link opens.
    #[allow(dead_code)] // The phone's.
    pub(super) fn submit_search(&mut self) {
        let q = self.search_text.trim().to_owned();
        self.search_for(q, false);
    }

    /// `shift`: a link's song plays next instead of now.
    pub(super) fn search_for(&mut self, q: String, shift: bool) {
        if let Some(link) = link::parse(&q) {
            self.actions.push(Action::OpenLink(link, shift));
        } else if !q.is_empty() {
            self.suggestions = Default::default();
            self.actions.push(Action::Go(Page::Search(q)));
        }
    }

    /// What album or playlist `id` can offer now. All of it off while it isn't here.
    pub(super) fn collection_view(&mut self, id: &str) -> CollectionView {
        let downloaded = pages::all_downloaded(self, id);
        let Some(o) = self.lists.get(id) else { return CollectionView::default() };
        let c = &o.c;
        let (album, signed_in) = (c.is_album, self.logged_in);
        let account_list = matches!(id, "LM" | "SE");
        let auto = account_list || crate::ytm::library_artist(id) || listen::is(id);
        let owned = signed_in && c.owned && !album;
        // A sort of it is under way. None starts while it loads (what's ticked may be stale) or a
        // drag is still being saved (the load after the sort would wait for it).
        let sorting = self.sorting.contains_key(id);
        let loading = self.lists.loading(id);
        // Saving only applies to someone else's playlist or an album.
        let save_id = if album { c.save_id.clone() } else { (!c.owned).then(|| id.to_owned()) }.filter(|_| signed_in && !auto);
        let saved = save_id.is_some()
            && self.library.as_ref().is_some_and(|l| {
                let (cards, target) = if album { (&l.albums, Target::Album(id.to_owned())) } else { (&l.playlists, Target::Playlist(id.to_owned())) };
                cards.iter().any(|card| card.target == target)
            });
        CollectionView {
            auto,
            owned,
            own: owned && !auto,
            editable: owned && !account_list,
            saved,
            save_id,
            // A playlist can be kept downloaded, signed in; an album doesn't change, so its
            // Download is enough.
            kept: (signed_in && !album && !crate::ytm::library_artist(id) && !listen::is(id)).then(|| self.wants_downloaded(id)),
            run: self.download_runs.iter().find(|r| r.key == id).map(|r| (r.done, r.total, r.cancelled)),
            downloaded,
            // Only with all of it here and no load that would bring the old order back.
            // And in the custom order, not one of YouTube Music's sorts.
            movable: owned && o.complete && !loading && !account_list && c.sorts.iter().all(|s| !s.on || s.manual),
            suggest: owned && o.complete && !account_list,
            sorting,
            busy: sorting || loading || self.lists.moving(id),
            resume_at: self.left_lists.at(id).filter(|_| !album).and_then(|at| c.tracks.iter().position(|t| t.id == at)).filter(|&i| i > 0),
            synced: if c.owned && !album { self.transfer.row_for_playlist(id, &self.backend.api()) } else { None },
        }
    }

    /// More of the releases on the `shelf`th row of the artist shown.
    #[allow(dead_code)] // The phone's.
    pub(super) fn more_releases(&mut self, shelf: usize) -> bool {
        let Some(a) = &mut self.artist else { return false };
        a.releases.get_mut(shelf).is_some_and(|s| ask_releases(&self.backend, &a.id, a.asked, shelf, s))
    }

    /// Whether the song now playing gets the switch between its song and its video. May look
    /// its video up.
    ///
    /// A song gets the switch too once its music video is found (or is playing). Songs, not
    /// music videos, with videos off: no switch on a song, and no music video looked up for
    /// it, unless this play already chose a side. A music video keeps its own: it's the only
    /// way from its song back to the video, and the switch's choice for this play keeps it
    /// there after Song.
    pub(super) fn shows_video_switch(&mut self) -> bool {
        let Some(track) = self.current() else { return false };
        let (has_video, stands_for) = (track.has_video(), track.stands_for.is_some());
        // A song standing in for a liked video is that video's too, as a music video is.
        let songs_only = self.play_songs && !self.show_video && !stands_for;
        let wanted = self.look().now_playing.show_video_switch;
        // Looked up only where the switch could show because of it, as before.
        let song_video_found = wanted
            && !self.jam.active()
            && !has_video
            && !songs_only
            && self.video_choice().is_none()
            && self.playing_as().is_none()
            && self.song_video().is_some();
        wanted && super::playback::shows_video_switch(songs_only, self.video_choice(), has_video, self.playing_as().is_some(), song_video_found, self.jam.active())
    }

    /// Now playing is closed: nothing to decode a moving cover or a video for. It picks up
    /// from the music's place when opened.
    pub(super) fn now_playing_closed(&mut self, now: f64) {
        self.drop_cover_clip(now);
        if self.video.take().is_some() {
            self.video_frame = None;
            self.glow = None;
            self.restore_art();
        }
    }

    /// Plays a list that isn't the page's (Related's, a sheet's): the queue names no source.
    #[allow(dead_code)] // The phone's.
    pub(super) fn play_loose(&mut self, tracks: Vec<Track>, i: usize) {
        if self.jam.guest() {
            // Goes to the host.
            self.apply(Action::PlayFound(tracks, i));
        } else if tracks.get(i).is_some_and(|t| self.playing_song().is(&t.id)) && self.resume_at.is_none() {
            self.toggle();
        } else {
            self.queue_source = None;
            self.queue_list = None;
            self.radio_pending = None;
            self.play_list(tracks, i);
        }
    }

    /// The question to ask now, if one waits and nothing's in the way.
    pub(super) fn next_question(&mut self, ctx: &egui::Context) -> Option<Question> {
        if self.move_downloads.moving() {
            return None;
        }
        // Done added to playlists that had some of the songs: their questions, one by one,
        // once nothing else is open.
        if self.dialog.is_none() && !self.mini.busy() {
            self.dialog = self.done_adds.next_question();
        }
        // Then a theme link's.
        if self.themes.link_waits() {
            let open = self.something_open(ctx) || self.mini.busy() || ctx.memory(|m| m.top_modal_layer()).is_some();
            if let Some(question) = self.themes.next_question(open) {
                self.dialog = Some(question);
            }
        }
        if self.dialog.is_some() {
            return Some(Question::Dialog);
        }
        if !self.download_confirmations.is_empty() {
            return Some(Question::LargeDownload);
        }
        if self.backup_prompt == BackupPrompt::Open {
            if !self.backup_stream {
                return Some(Question::Backup);
            }
            self.backup_prompt = BackupPrompt::Hidden;
            ctx.request_repaint();
        }
        None
    }

    /// `Question::LargeDownload`, answered.
    #[allow(dead_code)] // The phone's.
    pub(super) fn answer_large_download(&mut self, yes: bool) {
        if let Some((prompt, yes)) = self.download_confirmations.ask(|_| Some(yes)) {
            self.large_download_answered(prompt, yes);
        }
    }

    /// `Question::Backup`, answered.
    pub(super) fn answer_backup(&mut self, answer: Backup) {
        self.backup_prompt = BackupPrompt::Dismissed;
        match answer {
            Backup::TurnOn => {
                self.backup_stream = true;
                self.backend.set_backup_stream(true);
                // The song waits where it stopped: reopen it there, now on the backup stream.
                if let Some(at) = self.resume_at {
                    self.play_current_at(at, false);
                }
            }
            Backup::Settings => {
                self.settings_query.clear();
                self.settings_tab = pages::SettingsTab::Advanced;
                self.settings_page = true;
                self.reveal_backup_setting = true;
                self.go(Page::Settings);
            }
            Backup::NotNow => {}
        }
    }

    /// A message that matters also to someone who isn't looking (the music stopped, a
    /// download is in): on a phone out of sight it's a notification.
    pub(super) fn toast_marked(&mut self, id: crate::platform::NoteId, text: impl Into<String>) {
        if super::mobile::on() {
            super::mobile::notice(self, id, text.into());
        } else {
            self.toast(text);
        }
    }
}
