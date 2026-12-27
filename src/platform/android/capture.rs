//! A late audio callback must never supply a newer permission grant.
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;

use super::bridge::{self, Arg};
use crate::platform::Sound;

static NEXT: AtomicI64 = AtomicI64::new(1);
static ACTIVE: Mutex<Option<(i64, Sender<Sound>)>> = Mutex::new(None);

pub(super) fn record(to: Option<Sender<Sound>>) -> bool {
    let Some(to) = to else {
        let session = ACTIVE.lock().unwrap().take();
        if let Some((id, _)) = session {
            bridge::run("stopCapture", &[Arg::Long(id)]);
        }
        return true;
    };
    if !super::can_capture() {
        return false;
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    {
        let mut active = ACTIVE.lock().unwrap();
        if active.is_some() {
            return false;
        }
        *active = Some((id, to));
    }
    let sent = bridge::run("startCapture", &[Arg::Long(id)]);
    if !sent {
        ACTIVE.lock().unwrap().take_if(|(run, _)| *run == id);
    }
    sent
}

pub(super) fn received(id: i64, data: Option<Vec<u8>>, rate: i32) -> bool {
    let mut active = ACTIVE.lock().unwrap();
    let Some((_, tx)) = active.as_ref().filter(|(run, _)| *run == id) else { return false };
    let Some(bytes) = data.filter(|b| rate == 48_000 && b.len() <= 96_000 && !b.is_empty() && b.len() % 2 == 0) else {
        // Close the receiver immediately on denial, projection revocation or Stop.
        active.take();
        return false;
    };
    let samples = bytes.chunks_exact(2).map(|p| f32::from(i16::from_le_bytes([p[0], p[1]])) / 32768.0).collect();
    tx.send(Sound { samples, rate: rate as u32 }).is_ok()
}
