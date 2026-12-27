//! Signed-in `/player` call as YouTube's TV app: what a phone plays a song with when
//! visionOS asks to sign in for it (age-restricted, or YouTube's bot check) and the account
//! has no Premium. On the PC yt-dlp does that, which Android doesn't let an app run.
//!
//! Its stream URLs need no PO token, but carry the challenges [`crate::jsc`] solves, with the
//! TV clients' own player script. Without Premium the answer comes with the ads the TV app
//! would show first, and googlevideo refuses the file until those would be over:
//! `Found::available_at`. Mirrors yt-dlp's `tv_downgraded` and `tv_samsung` clients; update
//! together if YouTube changes them. Adapted from Enormeer (Zyd93/enormeer-ytm-rs), GPL-3.0.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::innertube::{Refused, Stream, Want};
use crate::jsc::{Player, Solver};
use crate::locale::ENGLISH;
use crate::webmusic::{self, Session};

const ORIGIN: &str = "https://www.youtube.com";
const VERSION: &str = "5.20260707";

/// A TV the request is made as.
struct Tv {
    name: &'static str,
    user_agent: &'static str,
    device: &'static [(&'static str, &'static str)],
}

/// Asked in turn: the second when the first is answered with nothing to play.
const TVS: [Tv; 2] = [
    Tv { name: "Cobalt", user_agent: "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version", device: &[] },
    Tv {
        name: "Samsung",
        user_agent: "Mozilla/5.0 (SMART-TV; Linux; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1",
        device: &[("deviceMake", "Samsung"), ("deviceModel", "UKS9800"), ("osName", "Tizen"), ("osVersion", "2.4.0")],
    },
];

pub struct Found {
    pub stream: Stream,
    /// The one its URL was made for.
    pub user_agent: &'static str,
    /// When the stream may be fetched (Unix time, s), after the ads before the song.
    pub available_at: Option<f64>,
}

/// The audio of `video_id` for `want`. `player`: the TV script's (`Solver::tv`).
pub async fn audio_stream(http: &reqwest::Client, session: &Session, visitor: &str, solver: &Solver, player: &Player, video_id: &str, want: Want) -> anyhow::Result<Found> {
    let mut last = None;
    for tv in &TVS {
        let resp = ask(http, session, visitor, tv, video_id, player.sts).await?;
        let ads = ads(&resp);
        let available_at = (ads > 0.0).then(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64().ceil() + ads);
        let format = match playable(&resp, want) {
            Ok(f) => f,
            Err(e) => {
                log::info!("TV ({}): {video_id}: {e:#}", tv.name);
                last = Some(e);
                continue;
            }
        };
        let stream = webmusic::solved(solver, player, &resp, &format)
.await?;
        log::info!("TV ({}): {video_id} itag {} ({} kbps), {ads:.1} s of ads first", tv.name, stream.itag, stream.bitrate.unwrap_or(0) / 1000);
        return Ok(Found { stream, user_agent: tv.user_agent, available_at });
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("no TV to ask")))
}

async fn ask(http: &reqwest::Client, session: &Session, visitor: &str, tv: &Tv, video_id: &str, sts: u32) -> anyhow::Result<Value> {
    let req = http
        .post(format!("{ORIGIN}/youtubei/v1/player?prettyPrint=false"))
        .header("User-Agent", tv.user_agent)
        .header("X-YouTube-Client-Name", "7")
        .header("X-YouTube-Client-Version", VERSION)
        .header("X-Goog-Visitor-Id", visitor)
        .header("Origin", ORIGIN)
        .header("X-Origin", ORIGIN)
        .timeout(Duration::from_secs(10));
    let resp = session.sign(req, ORIGIN)?.json(&body(tv, visitor, video_id, sts)).send().await?;
    session.note_replaced(resp.headers());
    Ok(resp.error_for_status()?.json().await?)
}

/// `sts`: the TV script's signature timestamp. With the web script's, the first TV is told
/// "The page needs to be reloaded", and the second's URLs don't open.
fn body(tv: &Tv, visitor: &str, video_id: &str, sts: u32) -> Value {
    let mut client = json!({"clientName": "TVHTML5", "clientVersion": VERSION, "userAgent": tv.user_agent, "hl": ENGLISH.hl, "gl": ENGLISH.gl, "visitorData": visitor});
    for (k, v) in tv.device {
        client[*k] = json!(v);
    }
    json!({
        "context": {"client": client},
        "videoId": video_id,
        "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS", "signatureTimestamp": sts}},
        "contentCheckOk": true,
        "racyCheckOk": true,
    })
}

/// The format to play from an answer, if there's one with a URL and without DRM.
fn playable(resp: &Value, want: Want) -> anyhow::Result<Value> {
    let status = &resp["playabilityStatus"];
    if status["status"] != "OK" {
        return Err(Refused {
            status: status["status"].as_str().unwrap_or("UNPLAYABLE").to_owned(),
            reason: status["reason"].as_str().unwrap_or("no reason given").to_owned(),
        }
        .into());
    }
    let formats = resp["streamingData"]["adaptiveFormats"].as_array().map(Vec::as_slice).unwrap_or_default();
    let open: Vec<Value> = formats.iter().filter(|f| f["drmFamilies"].is_null() && (f["url"].is_string() || f["signatureCipher"].is_string())).cloned().collect();
    webmusic::pick_format(&open, want).cloned().ok_or_else(|| anyhow::anyhow!("no audio in the answer that can be fetched"))
}

/// How long the ads before the song run (s), until they can be skipped where they can.
fn ads(resp: &Value) -> f64 {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut ads = Vec::new();
    for p in list(&resp["adPlacements"]) {
        let p = &p["adPlacementRenderer"];
        if p["config"]["adPlacementConfig"]["kind"] == "AD_PLACEMENT_KIND_START" {
            ads.push(p["renderer"]["instreamVideoAdRenderer"].clone());
        }
    }
    for s in list(&resp["adSlots"]) {
        let s = &s["adSlotRenderer"];
        if s["adSlotMetadata"]["triggerEvent"] == "SLOT_TRIGGER_EVENT_BEFORE_CONTENT" {
            let shown = &s["fulfillmentContent"]["fulfilledLayout"]["playerBytesAdLayoutRenderer"]["renderingContent"];
            ads.push(shown["instreamVideoAdRenderer"].clone());
            for l in list(&shown["playerBytesSequentialLayoutRenderer"]["sequentialLayouts"]) {
                ads.push(l["playerBytesAdLayoutRenderer"]["renderingContent"]["instreamVideoAdRenderer"].clone());
            }
        }
    }
    ads.iter()
        .filter_map(|ad| {
            if let Some(ms) = ad["skipOffsetMilliseconds"].as_f64() {
                return Some(ms / 1000.0);
            }
            let vars = reqwest::Url::parse(&format!("http://x/?{}", ad["playerVars"].as_str()?)).ok()?;
            vars.query_pairs().find(|(k, _)| k == "length_seconds")?.1.parse::<f64>().ok()
        })
        .filter(|s| s.is_finite() && *s > 0.0)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tv_is_asked_for_with_its_scripts_timestamp() {
        let b = body(&TVS[0], "visitor", "M77cW_SUPm4", 20802001);
        assert_eq!((&b["videoId"], &b["playbackContext"]["contentPlaybackContext"]["signatureTimestamp"]), (&json!("M77cW_SUPm4"), &json!(20802001)));
        assert!(b["context"]["client"]["deviceMake"].is_null());
        assert_eq!(body(&TVS[1], "visitor", "M77cW_SUPm4", 1)["context"]["client"]["deviceMake"], "Samsung");
    }

    #[test]
    fn only_a_format_with_a_url_and_no_drm_is_taken() {
        let ok = |formats: Value| json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": formats}});
        let itag = |formats: Value, want| playable(&ok(formats), want).map(|f| f["itag"].as_u64().unwrap()).ok();
        let both = json!([{"itag": 140, "url": "https://a/140"}, {"itag": 251, "signatureCipher": "s=1"}]);
        assert_eq!((itag(both.clone(), Want::Play), itag(both, Want::Aac)), (Some(251), Some(140)));
        // The better one can't be fetched: the other.
        assert_eq!(itag(json!([{"itag": 140, "url": "https://a/140"}, {"itag": 251}]), Want::Play), Some(140));
        assert_eq!(itag(json!([{"itag": 140, "url": "https://a/140"}, {"itag": 251, "url": "https://a/251", "drmFamilies": ["WIDEVINE"]}]), Want::Play), Some(140));
        assert_eq!(itag(json!([{"itag": 251}]), Want::Play), None);
        let refused = json!({"playabilityStatus": {"status": "UNPLAYABLE", "reason": "The page needs to be reloaded."}});
        assert!(playable(&refused, Want::Play).unwrap_err().is::<Refused>());
    }

    #[test]
    fn the_wait_is_for_the_ads_before_the_song() {
        let ad = |v: Value| json!({"instreamVideoAdRenderer": v});
        let placed = |kind: &str, v: Value| json!({"adPlacementRenderer": {"config": {"adPlacementConfig": {"kind": kind}}, "renderer": ad(v)}});
        assert_eq!(ads(&json!({})), 0.0);
        // One that can be skipped after 5 s, one of 6 s that can't; not one midway.
        let resp = json!({"adPlacements": [
            placed("AD_PLACEMENT_KIND_START", json!({"skipOffsetMilliseconds": 5000, "playerVars": "length_seconds=30"})),
            placed("AD_PLACEMENT_KIND_START", json!({"playerVars": "a=b&length_seconds=6"})),
            placed("AD_PLACEMENT_KIND_MILLISECONDS", json!({"skipOffsetMilliseconds": 5000})),
        ]});
        assert_eq!(ads(&resp), 11.0);
        let slot = |when: &str, shown: Value| json!({"adSlotRenderer": {"adSlotMetadata": {"triggerEvent": when}, "fulfillmentContent": {"fulfilledLayout": {"playerBytesAdLayoutRenderer": {"renderingContent": shown}}}}});
        let two = json!({"playerBytesSequentialLayoutRenderer": {"sequentialLayouts": [
            {"playerBytesAdLayoutRenderer": {"renderingContent": ad(json!({"playerVars": "length_seconds=15"}))}},
            {"playerBytesAdLayoutRenderer": {"renderingContent": ad(json!({"skipOffsetMilliseconds": 5500}))}},
        ]}});
        let resp = json!({"adSlots": [
            slot("SLOT_TRIGGER_EVENT_BEFORE_CONTENT", two),
            slot("SLOT_TRIGGER_EVENT_PLAYER_BYTES", ad(json!({"skipOffsetMilliseconds": 9000}))),
        ]});
        assert_eq!(ads(&resp), 20.5);
    }
}
