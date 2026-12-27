//! The Google account and the YouTube channels it manages have separate libraries.

use std::time::Duration;

use egui::{Align, Id, Rect, pos2, vec2};

use super::super::{App, widgets};
use super::look::Role;
use super::pace::{Need, need};
use super::parts::{M, Pen};
use super::settings::{self, Sub};
use crate::backend::Req;
use crate::theme::icon;
use crate::ytm::Channel;

fn label(c: &Channel) -> String {
    match (&c.handle, c.has_channel) {
        (Some(h), _) => format!("{} ({h})", c.name),
        (None, false) => tr!("settings-no-channel", name = c.name.as_str()),
        _ => c.name.clone(),
    }
}

fn load(app: &mut App, now: f64) {
    if app.logged_in && app.switching_to.is_none() {
        app.channels_asked = Some(now);
        app.backend.request(Req::Channels);
    }
}

pub fn entry(app: &mut App, pen: &mut Pen, y: f32) -> f32 {
    if !app.logged_in {
        return y;
    }
    let active = app.channels.as_ref().and_then(|c| c.list.iter().find(|row| row.page_id == c.current));
    let name = active.map(|c| c.handle.clone().unwrap_or_else(|| label(c))).unwrap_or_default();
    if settings::row(pen, y, Id::unique("m-account-channel"), tr!("settings-channel"), &name) {
        if app.channels_asked.is_none_or(|t| pen.now - t > 60.0) {
            load(app, pen.now);
        }
        app.mobile.sub = Sub::Channels;
    }
    y + 56.0
}

fn choose(app: &mut App, index: usize) {
    if !app.logged_in || app.switching_to.is_some() || app.transfer.running() {
        return;
    }
    let Some(c) = &app.channels else { return };
    let Some(row) = c.list.get(index).filter(|r| r.page_id != c.current) else { return };
    if c.epoch != app.backend.api().epoch() {
        return;
    }
    let req = Req::SwitchChannel { page_id: row.page_id.clone(), epoch: c.epoch };
    app.switching_to = Some(label(row));
    app.settle_now();
    app.backend.request(req);
}

pub fn draw(app: &mut App, pen: &mut Pen, at: f32) -> f32 {
    let key = Id::unique("m-channels");
    let mut y = settings::head(app, pen, key, at, tr!("settings-channel"));
    let x = pen.left + M;
    let width = pen.wide() - 2.0 * M;
    if !app.logged_in {
        pen.write(pos2(x, y + 24.0), Align::Min, Role::Row, tr!("settings-not-signed-in"), pen.look.ink, width);
        return y + 56.0;
    }
    y += pen.lines(pos2(x, y), Align::Min, Role::Body, tr!("settings-channel-desc"), pen.look.ink2, width, 6) + 22.0;
    if app.transfer.running() {
        return y + pen.lines(pos2(x, y), Align::Min, Role::Row, tr!("settings-channel-not-during-transfer"), pen.look.ink, width, 3);
    }
    if let Some(name) = &app.switching_to {
        pen.write(pos2(x, y + 18.0), Align::Min, Role::Row, tr!("settings-switching"), pen.look.ink, width);
        pen.write(pos2(x, y + 42.0), Align::Min, Role::Body, name, pen.look.ink2, width);
        return y + 64.0;
    }
    let Some(c) = app.channels.as_ref().filter(|c| !c.list.is_empty() && c.epoch == app.backend.api().epoch()) else {
        if app.channels_asked.is_none() {
            load(app, pen.now);
        }
        // Channels is a quiet request. Offer another try if no answer comes.
        let left = app.channels_asked.unwrap_or(pen.now) + 12.0 - pen.now;
        if left > 0.0 {
            need(pen.ui.ctx(), Need::In(Duration::from_secs_f64(left)), "channels");
            return pen.waiting(y, 3);
        }
        let (end, retry) = pen.card(y, key, tr!("phone-lib-channels-failed"), "", tr!("ui-try-again"));
        if retry {
            load(app, pen.now);
        }
        return end;
    };
    let mut selected = None;
    for (i, row) in c.list.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(pen.left, y), vec2(pen.wide(), 66.0));
        y = rect.bottom();
        if !pen.sees(rect) {
            continue;
        }
        let on = row.page_id == c.current;
        if on {
            pen.raised(rect.shrink2(vec2(10.0, 1.0)), 22.0, 0.0);
            widgets::icon_at(pen.ui, rect.right_center() - vec2(36.0, 0.0), icon::CHECK, 20.0, pen.look.ink);
        } else {
            let tap = pen.tap(key.with((&row.page_id, i)), rect);
            pen.lit(rect, tap.press);
            if tap.tapped {
                selected = Some(i);
            }
        }
        let at = rect.left_center() + vec2(M + 10.0, 0.0);
        if let Some(handle) = &row.handle {
            pen.write(at - vec2(0.0, 12.0), Align::Min, Role::Row, &row.name, pen.look.ink, width - 58.0);
            pen.write(at + vec2(0.0, 12.0), Align::Min, Role::Body, handle, pen.look.ink2, width - 58.0);
        } else {
            pen.write(at, Align::Min, Role::Row, &label(row), pen.look.ink, width - 58.0);
        }
    }
    if let Some(i) = selected {
        choose(app, i);
    } else if pen.pill(key.with("refresh"), x, y + 18.0, tr!("nav-refresh"), false).0 {
        app.channels = None;
        load(app, pen.now);
    }
    y + 74.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Channels;

    #[test]
    fn own_and_managed_channels_stay_distinct_and_a_switch_only_runs_once() {
        let mut app = App::for_tests();
        app.logged_in = true;
        let epoch = app.backend.api().epoch();
        let list = vec![
            Channel { name: "Me".into(), handle: None, has_channel: false, page_id: None },
            Channel { name: "Me".into(), handle: Some("@other".into()), has_channel: true, page_id: Some("brand".into()) },
        ];
        assert_ne!(label(&list[0]), label(&list[1]));
        app.channels = Some(Channels { list, current: None, epoch: epoch + 1 });
        app.asked();
        choose(&mut app, 1);
        assert!(app.asked().is_empty());
        app.channels.as_mut().unwrap().epoch = epoch;
        choose(&mut app, 0);
        choose(&mut app, 1);
        choose(&mut app, 1);
        assert_eq!(app.asked().iter().filter(|r| matches!(r, Req::SwitchChannel { page_id: Some(id), epoch: e } if id == "brand" && *e == epoch)).count(), 1);
    }

    #[test]
    fn channels_wait_once_and_do_not_poll_in_the_background() {
        let mut app = App::for_tests();
        app.logged_in = true;
        app.settings_open = true;
        app.mobile.sub = Sub::Channels;
        app.asked();
        app.frame([360.0, 640.0], 0.1);
        app.screen_off(20.0, |_| {});
        app.frame([360.0, 640.0], 20.1);
        assert_eq!(app.asked().iter().filter(|r| matches!(r, Req::Channels)).count(), 1);
    }
}

#[cfg(test)]
mod cache_tests {
    use crate::ui::HomeCache;

    #[test]
    fn private_home_requires_the_same_sign_in_and_channel() {
        let mut cache: HomeCache = serde_json::from_str(r#"{"logged_in":true,"chips":[],"shelves":[]}"#).unwrap();
        let original = Some(("login".to_owned(), "channel".to_owned()));
        assert!(!cache.belongs_to(true, &original));
        assert!(!cache.belongs_to(true, &None));
        cache.scope = original.clone();
        assert!(cache.belongs_to(true, &original));
        assert!(!cache.belongs_to(true, &Some(("login".to_owned(), "other".to_owned()))));
        assert!(!cache.belongs_to(true, &Some(("other".to_owned(), "channel".to_owned()))));
        assert!(!cache.belongs_to(false, &None));
        cache.logged_in = false;
        cache.scope = None;
        assert!(cache.belongs_to(false, &None));
    }
}
