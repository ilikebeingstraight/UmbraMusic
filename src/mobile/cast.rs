//! A tap asks for the receiver certificate. Hand off playback only after
//! confirmation, while the same receiver is still announcing the same address.

use std::sync::mpsc::{self, TryRecvError};

use egui::{Align, Id, pos2};

use super::super::App;
use super::look::Role;
use super::parts::{M, Pen};
use crate::chromecast::Speaker;
use crate::destination::{Destination, Kind, Receiver, Way};

#[derive(Default)]
pub struct State {
    pending: Option<Pending>,
}

impl State {
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
}

struct Pending {
    device: Speaker,
    reply: mpsc::Receiver<Option<[u8; 32]>>,
    print: Option<[u8; 32]>,
}

pub fn cancel(app: &mut App) {
    app.mobile.cast.pending = None;
}

pub fn select(app: &mut App, receiver: &Receiver) {
    if !app.local_network {
        return;
    }
    let Some(Way::Chromecast(device)) = receiver.ways.iter().find(|way| way.kind() == Kind::Chromecast) else { return };
    let (send, reply) = mpsc::channel();
    app.mobile.cast.pending = Some(Pending { device: device.clone(), reply, print: None });
    #[cfg(target_os = "android")]
    {
        let device = device.clone();
        let _ = std::thread::Builder::new().name("Cast identity".into()).spawn(move || {
            let _ = send.send(crate::chromecast::phone::inspect(&device).ok());
        });
    }
    // The PC already has its own Cast connector.
    #[cfg(not(target_os = "android"))]
    let _ = send.send(None);
}

fn present(device: &Speaker, found: &[Receiver]) -> bool {
    found.iter().any(|r| r.id == device.id && r.ways.iter().any(|way| matches!(way, Way::Chromecast(s) if s == device)))
}

fn fingerprint(print: &[u8; 32]) -> String {
    print.chunks(4).map(|part| part.iter().map(|b| format!("{b:02X}")).collect::<String>()).collect::<Vec<_>>().join(" ")
}

pub fn prompt(app: &mut App, pen: &mut Pen, mut y: f32) -> f32 {
    let Some(mut pending) = app.mobile.cast.pending.take() else { return y };
    if !app.local_network || !present(&pending.device, &super::speakers::receivers(app)) {
        return y;
    }
    let (x, w) = (pen.left + M, pen.wide() - 2.0 * M);
    let id = Id::unique("m-cast");
    y += pen.lines(pos2(x, y), Align::Min, Role::Heading, &pending.device.name, pen.look.ink, w, 2) + 10.0;
    y = super::network::note(pen, y, &pending.device.addr.to_string());
    let ready = if pending.print.is_some() || !cfg!(target_os = "android") {
        true
    } else {
        match pending.reply.try_recv() {
            Ok(print) if print.is_some() => {
                pending.print = print;
                true
            }
            Err(TryRecvError::Empty) => false,
            _ => {
                app.toast(tr!("phone-set-cast-failed"));
                return y;
            }
        }
    };
    if ready {
        y = super::network::note(pen, y, tr!("phone-set-cast-confirm"));
        if let Some(print) = &pending.print {
            y = super::network::note(pen, y, &format!("SHA-256\n{}", fingerprint(print)));
        }
        if pen.pill(id.with("yes"), x, y, tr!("phone-set-cast-connect"), true).0 {
            let device = pending.device;
            #[cfg(target_os = "android")]
            if let Some(print) = pending.print {
                crate::chromecast::phone::choose(device.clone(), print);
            } else {
                return y;
            }
            let to = Destination::Remote { kind: Kind::Chromecast, members: vec![device.id] };
            let retry = app.destination == to && matches!(app.audio.remote_state(), crate::audio::RemoteState::Failed(_));
            app.set_destination(to, device.name);
            if retry {
                super::speakers::resume(app);
            }
            return y + 60.0;
        }
        y += 58.0;
    } else {
        y = super::network::note(pen, y, tr!("ui-loading"));
    }
    if !pen.pill(id.with("no"), x, y, tr!("ui-cancel"), false).0 {
        app.mobile.cast.pending = Some(pending);
    }
    y + 66.0
}

#[cfg(test)]
pub(super) fn confirmation_scene(app: &mut App) {
    let device = Speaker { id: "lounge".into(), name: "Living room".into(), addr: "192.168.1.9:8009".parse().unwrap() };
    app.mobile.output.found = Some(vec![Receiver {
        id: device.id.clone(), name: device.name.clone(), ways: vec![Way::Chromecast(device.clone())],
    }]);
    let (_, reply) = mpsc::channel();
    app.mobile.cast.pending = Some(Pending {
        device, reply, print: Some(std::array::from_fn(|i| (i * 43 + 22) as u8)),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirming_requires_the_same_receiver_and_address() {
        let speaker = Speaker { id: "room".into(), name: "Kitchen".into(), addr: "192.168.1.9:8009".parse().unwrap() };
        let found = [Receiver { id: speaker.id.clone(), name: speaker.name.clone(), ways: vec![Way::Chromecast(speaker.clone())] }];
        assert!(present(&speaker, &found));
        assert!(!present(&speaker, &[]));
        let other = Speaker { addr: "192.168.1.10:8009".parse().unwrap(), ..speaker };
        assert!(!present(&other, &found));
        assert_eq!(fingerprint(&[0x1a; 32]).split_whitespace().count(), 8);
    }

    #[test]
    fn cancel_drops_the_pending_connection() {
        let mut app = App::for_tests();
        let speaker = Speaker { id: "a".into(), name: "Room".into(), addr: "192.168.1.9:8009".parse().unwrap() };
        let (send, reply) = mpsc::channel();
        app.mobile.cast.pending = Some(Pending { device: speaker, reply, print: None });
        cancel(&mut app);
        assert!(send.send(Some([0; 32])).is_err());
        assert!(!app.destination.is_remote());
    }
}
