//! Offline snapshots of the transfer flow. No requests, jobs or audio are started.

use std::time::Duration;

use super::super::testing::Tested;
use super::super::transfer::{CompletedTransfer, NotAdded};
use super::super::{App, Page};
use super::{transfer_batch, transfer_review, transfer_setup};
use crate::backend::SearchResults;
use crate::model::{Link, Track};
use crate::transfer::spotify::{self, Entry, Source};
use crate::transfer::{Account, Decision, Dest, Doubt, Job, Phase, Search, Summary};
use crate::ytm::Scope;

const SONGS: [(&str, &str, u32); 8] = [
    ("Northbound", "Rosa Vale", 198),
    ("Out of Season", "Quiet Atlas", 241),
    ("Blue Glass", "Lua Hill", 213),
    ("Side Streets", "The Rounds", 187),
    ("On the Water", "Rosa Vale", 265),
    ("New Light", "River Pines", 219),
    ("Oak Street", "Noah James", 175),
    ("A Longer Way Home", "The Rounds", 261),
];

fn song(title: &str, artist: &str, seconds: u32) -> Track {
    Track {
        id: title.to_owned(), title: title.to_owned(),
        artists: vec![Link { name: artist.to_owned(), id: None }],
        duration: Some(seconds), ..Default::default()
    }
}

fn entry(name: &str, count: usize) -> Entry {
    Entry {
        source: Source::Playlist(name.into()), name: name.into(),
        owner: "Maya".into(), count: Some(count), art: None,
    }
}

fn search(app: &mut App, tracks: Vec<Track>) {
    let query = "Northbound Rosa Vale".to_owned();
    app.page = Page::Search(query.clone());
    app.search_text = query.clone();
    app.xfer.picking = Some(0);
    app.xfer.signed_out_query = Some(query.clone());
    app.search = Some(SearchResults {
        query, scope: Scope::Everywhere, top: None, spelling: None,
        tracks, tracks_more: None, tracks_more_loading: false,
        videos: vec![], videos_more: None, videos_more_loading: false,
        albums: vec![], artists: vec![], playlists: vec![],
        all_albums: vec![], all_artists: vec![], all_playlists: vec![],
        community: vec![], podcasts: vec![], episodes: vec![],
    });
}

pub(super) fn scenes(mut capture: impl FnMut(&str, &mut Tested)) {
    let mut app = App::for_tests();
    app.page = Page::Transfer;
    capture("transfer-signed-out", &mut app);
    app.backend.api().stage_session();
    app.logged_in = true;
    app.account_name = Some("Maya Green".into());
    *app.transfer.account.lock().unwrap() = Account::SignedOut;
    capture("transfer-link", &mut app);

    let road = entry("Open Roads", SONGS.len());
    let first = entry("First Light", 31);
    *app.transfer.account.lock().unwrap() = Account::SignedIn {
        name: "Maya".into(),
        library: vec![
            Entry { source: Source::Liked, ..entry("Liked Songs", 384) },
            road.clone(), first.clone(), entry("Late Bus", 42),
            entry("Sunday Kitchen", 18), entry("After Hours", 27),
        ],
    };
    app.xfer.picked = vec![road.source.clone()];
    app.xfer.keep_synced = true;
    capture("transfer-setup", &mut app);
    app.xfer.picked.push(first.source.clone());
    app.mobile.import = transfer_setup::Import::picker();
    capture("transfer-source-picker", &mut app);
    app.mobile.import = Default::default();
    capture("transfer-batch", &mut app);
    let jobs = transfer_batch::jobs(&[&road, &first], false, "");
    app.mobile.import = transfer_setup::Import::review(jobs, "Maya".into());
    capture("transfer-confirm", &mut app);

    app.mobile.import = Default::default();
    app.xfer = Default::default();
    let saved = app.transfer.stage_checkpoint(&app.backend.api(), &road);
    capture("transfer-recovery", &mut app);
    transfer_setup::retry(&mut app, saved.clone());
    capture("transfer-resume", &mut app);
    app.mobile.import = transfer_setup::Import::discard(saved.clone());
    capture("transfer-discard", &mut app);
    app.mobile.import = Default::default();

    let tracks: Vec<_> = SONGS.iter().map(|&(title, artist, duration)| spotify::Track {
        name: title.into(), artists: vec![artist.into()], duration: Some(duration),
        local: false, art: None, uri: None,
    }).collect();
    let candidates = vec![
        song("Northbound (Live)", "Rosa Vale", 230),
        song("Northbound", "Rosa Vale", 198),
        song("Northbound (Acoustic)", "Rosa Vale", 211),
    ];
    let mut results: Vec<_> = SONGS.iter().map(|&(t, a, d)| Search::Found(song(t, a, d))).collect();
    results[0] = Search::Unsure(candidates[0].clone());
    results[2] = Search::Missing;
    results[4] = Search::Missing;
    let mut job = Job::staged(&saved, tracks.clone(), results.clone());
    job.results[saved.searched..].fill(Search::Pending);
    app.xfer.seen = Some(Phase::Searching);
    *app.transfer.job.lock().unwrap() = Some(job);
    capture("transfer-running", &mut app);
    app.mobile.stop_import = true;
    capture("transfer-stop", &mut app);
    app.mobile.stop_import = false;
    let phase = Phase::Failed("The connection was interrupted. Check your network and try again.".into());
    app.transfer.job.lock().unwrap().as_mut().unwrap().phase = phase.clone();
    app.xfer.seen = Some(phase);
    capture("transfer-error", &mut app);

    let mut job = Job::staged(&saved, tracks.clone(), results);
    job.phase = Phase::Review;
    job.doubts = vec![
        Doubt { index: 0, candidates: candidates.clone(), videos: vec![true, false, false], decision: None, loading: false },
        Doubt { index: 2, candidates: vec![], videos: vec![], decision: Some(Decision::Skip), loading: false },
        Doubt { index: 4, candidates: vec![], videos: vec![], decision: Some(Decision::Keep), loading: false },
    ];
    *app.transfer.job.lock().unwrap() = Some(job);
    app.xfer.seen = Some(Phase::Review);
    capture("transfer-review-ready", &mut app);
    app.xfer.reviewing = true;
    app.xfer.focus = Some(0);
    app.xfer.pick = Some((0, 1));
    capture("transfer-review", &mut app);
    app.mobile.transfer_review = transfer_review::State::list();
    capture("transfer-review-list", &mut app);
    app.xfer.show_matched = true;
    capture("transfer-review-matched", &mut app);
    app.mobile.transfer_review = Default::default();
    search(&mut app, candidates);
    capture("transfer-manual-match", &mut app);
    app.page = Page::Transfer;
    app.xfer.picking = None;
    app.xfer.signed_out_query = None;
    app.mobile.transfer_review = transfer_review::State::last_pick();
    capture("transfer-review-confirm", &mut app);

    app.xfer.reviewing = false;
    app.transfer.job.lock().unwrap().as_mut().unwrap().phase = Phase::Done;
    app.xfer.seen = Some(Phase::Done);
    app.xfer.completed.push(CompletedTransfer {
        name: road.name, dest: saved.dest, cover: vec![], matched: 6,
        summary: Summary {
            added: 6, duplicates: 0, already: 0, playlists: vec!["road".into()],
            elapsed: Duration::from_secs(36),
        },
        missed: vec![(tracks[2].clone(), NotAdded::Skipped), (tracks[4].clone(), NotAdded::Missing)],
    });
    capture("transfer-results", &mut app);
    app.xfer.completed.insert(0, CompletedTransfer {
        name: first.name.clone(), dest: Dest::Playlist(first.name), cover: vec![], matched: 31,
        summary: Summary {
            added: 31, duplicates: 0, already: 0, playlists: vec!["first".into()],
            elapsed: Duration::from_secs(24),
        },
        missed: vec![],
    });
    capture("transfer-results-batch", &mut app);
}
