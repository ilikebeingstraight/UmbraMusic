//! A manual check for the phone build. The release page opens in the browser,
//! leaving file downloads and signing-key checks to Android.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use egui::{Align, Id, Rect, UiBuilder, pos2, vec2};
use serde_json::Value;

use super::super::{App, notes};
use super::look::Role;
use super::pace::{Need, need};
use super::parts::{M, Pen};
use super::settings;
use crate::{platform, update};

#[derive(Default)]
pub struct Checks {
    pending: Option<Receiver<Result<Report, Error>>>,
    last: Option<Report>,
    error: Option<Error>,
}

enum Error {
    Failed,
    Limited(Instant),
}

struct Report {
    newer: Option<String>,
    has_android: bool,
    release: Option<Release>,
}

struct Release {
    tag: String,
    notes: Vec<notes::Block>,
}

/// Android's build script uses three numeric components for versionCode and
/// writes umbra-<version>-arm64.apk. Only those tags can become browser links.
fn version(release: &Value) -> Option<&str> {
    let tag = release["tag_name"].as_str()?;
    let v = tag.strip_prefix('v').unwrap_or(tag);
    (v.split('.').count() == 3 && v.split('.').all(|part| {
        !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit())
    })).then_some(v)
}

fn android(release: &Value) -> bool {
    let Some(v) = version(release) else { return false };
    let name = format!("umbra-{v}-arm64.apk");
    release["assets"].as_array().is_some_and(|files| files.iter().any(|a| {
        a["name"] == name && a["state"] == "uploaded" && a["size"].as_u64().is_some_and(|n| n > 0)
    }))
}

fn report(mut feed: Vec<Value>, current: &str) -> Report {
    // A newer desktop release mustn't hide the most recent Android package.
    // A local build may have release notes but no public APK of its own.
    let installed = feed.iter().find(|r| {
        version(r) == Some(current) && r["draft"] != true && r["prerelease"] != true
    }).cloned();
    feed.retain(android);
    let latest = update::pick_release(Value::Array(feed), false);
    let has_android = latest.is_some();
    let newer = latest.as_ref().and_then(version).filter(|v| update::newer(v, current)).map(str::to_owned);
    let shown = if newer.is_some() { latest } else { installed };
    let release = shown.map(|r| Release {
        tag: r["tag_name"].as_str().unwrap_or_default().to_owned(),
        notes: notes::parse(r["body"].as_str().unwrap_or_default()),
    });
    Report { newer, has_android, release }
}

fn check(app: &mut App, ctx: &egui::Context) {
    let (send, receive) = mpsc::channel();
    let ctx = ctx.clone();
    app.mobile.about.pending = Some(receive);
    app.mobile.about.error = None;
    app.backend.spawn(async move {
        let result = match update::recent_releases().await {
            Ok(feed) => Ok(report(feed, &update::build_version())),
            Err(e) => Err(match e.downcast_ref::<update::RateLimited>() {
                Some(limit) => Error::Limited(limit.0),
                None => Error::Failed,
            }),
        };
        if send.send(result).is_ok() && platform::get().on_screen() {
            ctx.request_repaint();
        }
    });
}

impl Checks {
    fn receive(&mut self) {
        let Some(pending) = &self.pending else { return };
        match pending.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => self.error = Some(Error::Failed),
            Ok(Err(error)) => self.error = Some(error),
            Ok(Ok(report)) => self.last = Some(report),
        }
        self.pending = None;
    }

    fn status(&self, now: Instant) -> (String, Option<Duration>) {
        if self.pending.is_some() {
            return (tr!("settings-checking-for-updates").into(), None);
        }
        if let Some(Error::Limited(until)) = self.error
            && until > now
        {
            let left = until - now;
            let minutes = left.as_secs().div_ceil(60).max(1);
            let wait = left - Duration::from_secs((minutes - 1) * 60);
            return (tr!("settings-update-rate-limited", minutes = minutes), Some(wait));
        }
        let text = if self.error.is_some() {
            tr!("phone-set-about-failed").into()
        } else if let Some(last) = &self.last {
            if let Some(v) = &last.newer {
                tr!("phone-set-about-available", version = v.as_str())
            } else if last.has_android {
                tr!("phone-set-about-current").into()
            } else {
                tr!("phone-set-about-none").into()
            }
        } else {
            tr!("phone-set-about-check").into()
        };
        (text, None)
    }
}

/// Below the wordmark and version. No network request until Check now.
pub fn draw(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    let id = Id::unique("m-about");
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let copy = tr!("phone-set-about-copy");
    let left = x + (w - pen.pill_width(copy)).max(0.0) / 2.0;
    if pen.pill(id.with("copy"), left, y - 10.0, copy, false).0 {
        platform::get().copy(&update::build_version());
        app.toast(tr!("settings-version-copied"));
    }
    app.mobile.about.receive();
    let (message, wait) = app.mobile.about.status(Instant::now());
    if let Some(wait) = wait {
        need(pen.ui.ctx(), Need::In(wait), "release check");
    }
    let heading = Rect::from_min_size(pos2(x, y + 56.0), vec2(w, 48.0));
    let mut width = w;
    if wait.is_none() && app.mobile.about.pending.is_none() {
        let tap = pen.tap(id.with("more"), heading);
        pen.lit(heading, tap.press);
        let action = pen.write(heading.right_center(), Align::Max, Role::Body, tr!("settings-check-now"), pen.look.ink2, w * 0.52);
        width = action.left() - x - 12.0;
        if tap.tapped {
            check(app, pen.ui.ctx());
            need(pen.ui.ctx(), Need::Next, "release check");
        }
    }
    pen.write(heading.left_center(), Align::Min, Role::Heading, tr!("settings-updates"), pen.look.ink, width);
    let next = heading.bottom();
    y = next + pen.lines(pos2(x, next), Align::Min, Role::Body, &message, pen.look.ink2, w, usize::MAX) + 4.0;
    let release = app.mobile.about.last.as_ref().and_then(|r| r.release.as_ref());
    if settings::row(pen, y, id.with("github"), tr!("phone-set-about-github"), "") {
        let page = release.map_or_else(|| update::RELEASES.to_owned(), |r| format!("{}/tag/{}", update::RELEASES, r.tag));
        platform::get().open_url(&page);
    }
    y += 56.0;
    if settings::row(pen, y, Id::unique("m-settings").with("licences"), tr!("phone-licenses"), "") {
        app.mobile.sub = settings::Sub::Licences;
    }
    y += 56.0;
    if let Some(release) = release.filter(|r| !r.notes.is_empty()) {
        let title = tr!("settings-whats-new-in", version = release.tag.trim_start_matches('v'));
        y += 20.0;
        y += pen.lines(pos2(x, y), Align::Min, Role::Heading, &title, pen.look.ink, w, usize::MAX) + 14.0;
        let rect = Rect::from_min_size(pos2(x, y), vec2(w, 0.0));
        let mut ui = pen.ui.new_child(UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(Align::Min)));
        notes::show(&mut ui, &release.notes, 14.0 * pen.look.text.clamp(0.8, 1.3));
        y = ui.min_rect().bottom();
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::privacy::tests::tap;
    use super::super::settings::Sub;
    use serde_json::json;

    fn package(version: &str) -> Value {
        json!({
            "tag_name": format!("v{version}"),
            "body": "## Listening\n- A **quieter** start.",
            "assets": [{
                "name": format!("umbra-{version}-arm64.apk"),
                "state": "uploaded",
                "size": 20,
            }]
        })
    }

    #[test]
    fn newest_published_android_build_keeps_its_own_notes() {
        let mut desktop = package("1.2.0");
        desktop["assets"][0]["name"] = json!("umbra-1.2.0.exe");
        let mut beta = package("1.3.0");
        beta["prerelease"] = json!(true);
        let mut draft = package("1.4.0");
        draft["draft"] = json!(true);
        let mut pending = package("1.5.0");
        pending["assets"][0]["state"] = json!("starter");
        let items = vec![desktop, beta, draft, pending, package("1.1.10"), package("1.1.9"), package("9.0.0/elsewhere")];
        let found = report(items, "1.1.9");
        assert_eq!(found.newer.as_deref(), Some("1.1.10"));
        let release = found.release.unwrap();
        assert_eq!(release.tag, "v1.1.10");
        assert_eq!(notes::summary(&release.notes).0, ["Listening", "A quieter start"]);
    }

    #[test]
    fn missing_packages_do_not_mean_up_to_date() {
        let local = report(vec![json!({"tag_name": "v1.0.0", "body": "Built locally."})], "1.0.0");
        assert!(!local.has_android && local.newer.is_none());
        assert_eq!(local.release.unwrap().notes.len(), 1);
        let earlier = report(vec![package("1.0.0")], "1.0.1");
        assert!(earlier.has_android && earlier.newer.is_none() && earlier.release.is_none());
        let same = report(vec![package("1.0.0")], "1.0.0");
        assert!(same.has_android && same.newer.is_none() && same.release.is_some());
    }

    #[test]
    fn a_limited_check_enables_retry_at_the_deadline() {
        let mut checks = Checks::default();
        let (send, receive) = mpsc::channel();
        checks.pending = Some(receive);
        let now = Instant::now();
        assert_eq!(checks.status(now).1, None);
        let until = now + Duration::from_secs(75);
        send.send(Err(Error::Limited(until))).unwrap();
        checks.receive();
        assert_eq!(checks.status(now).1, Some(Duration::from_secs(15)));
        assert_eq!(checks.status(until).1, None);
    }

    #[test]
    fn about_checks_only_when_asked_and_displays_the_answer_after_resume() {
        for size in [[360.0, 640.0], [480.0, 1067.0]] {
            let mut app = App::for_tests();
            (app.settings_open, app.mobile.sub) = (true, Sub::About);
            let mut time = 0.0;
            let id = Id::unique("m-about");
            tap(&mut app, &mut time, size, id.with("copy"));
            for action in ["copy", "more", "github"] {
                assert!(app.ctx.read_response(id.with(action)).unwrap().rect.height() >= 48.0);
            }
            assert!(app.mobile.about.pending.is_none() && app.mobile.about.error.is_none());
            assert_eq!(app.toast.as_ref().map(|(text, _)| text.as_str()), Some(tr!("settings-version-copied")));
            // The offline backend drops worker futures immediately.
            tap(&mut app, &mut time, size, id.with("more"));
            app.frame(size, time + 0.1);
            assert!(matches!(app.mobile.about.error, Some(Error::Failed)));
            let (send, receive) = mpsc::channel();
            app.mobile.about = Checks { pending: Some(receive), ..Default::default() };
            send.send(Ok(report(vec![package("1.2.0")], "1.1.0"))).unwrap();
            app.screen_off(1.0, |_| {});
            assert!(app.mobile.about.pending.is_some());
            app.frame(size, time + 1.2);
            assert_eq!(app.mobile.about.last.as_ref().unwrap().newer.as_deref(), Some("1.2.0"));
            let ctx = app.ctx.clone();
            assert!(super::super::nav::back(&mut app, &ctx));
            assert_eq!(app.mobile.sub, Sub::None);
        }
    }
}
