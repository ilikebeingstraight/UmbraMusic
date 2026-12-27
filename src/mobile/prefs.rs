//! What only the phone has settings for. Saved with the PC's, under keys that start with
//! `phone_`; the PC ignores them, and a settings file carries them there and back.

use super::homescreen::{PRESSES, SORTS, SPEED};
use super::motion::Level;

/// Under which `SORTS` and `PRESSES` are saved, in their order.
const STYLE_KEYS: [&str; SORTS.len()] = ["phone_widget_horizon", "phone_widget_eclipse", "phone_widget_square", "phone_widget_strip", "phone_widget_lock", "phone_widget_bar"];
const PRESS_KEYS: [&str; PRESSES.len()] = ["phone_shadow_skip", "phone_shadow_pause", "phone_shadow_back"];

/// How the widgets and Umbra's lock screen look, and the shadow of a press on them.
#[derive(Clone, Debug, PartialEq)]
pub struct Widgets {
    /// Which of its styles each of `SORTS` has.
    pub style: [usize; SORTS.len()],
    /// The shadow as a whole; off, nothing of the rest is lost.
    pub shadow: bool,
    /// One for each of `PRESSES`.
    pub presses: [Press; PRESSES.len()],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    pub on: bool,
    /// Which of its ways he comes.
    pub way: usize,
    pub speed: f32,
}

impl Default for Widgets {
    fn default() -> Self {
        Self { style: [0; SORTS.len()], shadow: true, presses: [Press { on: true, way: 0, speed: 1.0 }; PRESSES.len()] }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub text_size: u32,
    pub strong_text: bool,
    pub hidden_labels: std::collections::BTreeMap<String, (String, String)>,
    pub motion: Level,
    pub haptics: bool,
    pub cover_whole: bool,
    pub lyrics_on_cover: bool,
    pub lyrics_in_dock: bool,
    pub sleep_fade: bool,
    pub stop_when_swiped: bool,
    pub resume_after_plug: bool,
    pub pip: bool,
    /// Over mobile data; on Wi-Fi the PC's setting of the same kind counts.
    pub data_high_quality: bool,
    pub data_video: u32,
    pub data_downloads: bool,
    pub data_moving_covers: bool,
    /// All of the next song ahead of time, not only its start.
    pub data_ahead: bool,
    /// Playlists as a grid.
    pub grid: bool,
    pub lib_tab: String,
    pub icon: String,
    /// Which one-time hints have been given, a bit each.
    pub nudged: u32,
    pub widgets: Widgets,
    /// Picked to see the widgets with; `None`: the week's most played.
    pub widget_song: Option<crate::model::Track>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            motion: Level::Normal,
            text_size: 100,
            strong_text: false,
            hidden_labels: Default::default(),
            haptics: true,
            cover_whole: false,
            lyrics_on_cover: true,
            lyrics_in_dock: false,
            sleep_fade: true,
            stop_when_swiped: false,
            resume_after_plug: false,
            pip: true,
            data_high_quality: false,
            data_video: 480,
            data_downloads: false,
            data_moving_covers: false,
            data_ahead: false,
            grid: false,
            lib_tab: String::new(),
            icon: String::new(),
            nudged: 0,
            widgets: Widgets::default(),
            widget_song: None,
        }
    }
}

pub fn load(get: &dyn Fn(&str) -> Option<String>) -> Prefs {
    let d = Prefs::default();
    let on = |key: &str, unset: bool| get(key).map_or(unset, |v| v == "1");
    Prefs {
        motion: get("phone_motion").and_then(|v| Level::from_key(&v)).unwrap_or(d.motion),
        text_size: get("phone_text_size").and_then(|v| v.parse().ok()).filter(|n| (80..=130).contains(n)).unwrap_or(d.text_size),
        strong_text: on("phone_strong_text", d.strong_text),
        haptics: on("phone_haptics", d.haptics),
        cover_whole: on("phone_cover_whole", d.cover_whole),
        lyrics_on_cover: on("phone_lyrics_on_cover", d.lyrics_on_cover),
        lyrics_in_dock: on("phone_lyrics_in_dock", d.lyrics_in_dock),
        sleep_fade: on("phone_sleep_fade", d.sleep_fade),
        stop_when_swiped: on("phone_stop_when_swiped", d.stop_when_swiped),
        resume_after_plug: on("phone_resume_after_plug", d.resume_after_plug),
        pip: on("phone_pip", d.pip),
        data_high_quality: on("phone_data_high_quality", d.data_high_quality),
        data_video: get("phone_data_video").and_then(|v| v.parse().ok()).unwrap_or(d.data_video),
        data_downloads: on("phone_data_downloads", d.data_downloads),
        data_moving_covers: on("phone_data_moving_covers", d.data_moving_covers),
        data_ahead: on("phone_data_ahead", d.data_ahead),
        grid: on("phone_grid", d.grid),
        lib_tab: get("phone_lib_tab").unwrap_or_default(),
        icon: get("phone_icon").unwrap_or_default(),
        nudged: get("phone_nudged").and_then(|v| v.parse().ok()).unwrap_or(0),
        widgets: Widgets {
            style: std::array::from_fn(|i| get(STYLE_KEYS[i]).and_then(|v| SORTS[i].styles.iter().position(|s| *s == v)).unwrap_or(0)),
            shadow: on("phone_shadow", true),
            presses: std::array::from_fn(|i| get(PRESS_KEYS[i]).and_then(|v| press(&v, PRESSES[i].1)).unwrap_or(d.widgets.presses[i])),
        },
        widget_song: get("phone_widget_song").and_then(|v| serde_json::from_str(&v).ok()).flatten(),
        hidden_labels: get("phone_hidden_labels").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default(),
    }
}

/// `1,dissolve,1.00`: whether, how and how fast.
fn press(text: &str, ways: &[&str]) -> Option<Press> {
    let mut parts = text.split(',');
    let on = parts.next()? == "1";
    let way = parts.next()?;
    let speed = parts.next()?.parse::<f32>().ok().filter(|v| SPEED.contains(v))?;
    Some(Press { on, way: ways.iter().position(|w| *w == way)?, speed })
}

pub fn save(p: &Prefs, storage: &mut dyn eframe::Storage) {
    let b = |v: bool| if v { "1" } else { "0" }.to_owned();
    storage.set_string("phone_motion", p.motion.key().to_owned());
    storage.set_string("phone_text_size", p.text_size.to_string());
    storage.set_string("phone_strong_text", b(p.strong_text));
    storage.set_string("phone_haptics", b(p.haptics));
    storage.set_string("phone_cover_whole", b(p.cover_whole));
    storage.set_string("phone_lyrics_on_cover", b(p.lyrics_on_cover));
    storage.set_string("phone_lyrics_in_dock", b(p.lyrics_in_dock));
    storage.set_string("phone_sleep_fade", b(p.sleep_fade));
    storage.set_string("phone_stop_when_swiped", b(p.stop_when_swiped));
    storage.set_string("phone_resume_after_plug", b(p.resume_after_plug));
    storage.set_string("phone_pip", b(p.pip));
    storage.set_string("phone_data_high_quality", b(p.data_high_quality));
    storage.set_string("phone_data_video", p.data_video.to_string());
    storage.set_string("phone_data_downloads", b(p.data_downloads));
    storage.set_string("phone_data_moving_covers", b(p.data_moving_covers));
    storage.set_string("phone_data_ahead", b(p.data_ahead));
    storage.set_string("phone_grid", b(p.grid));
    storage.set_string("phone_lib_tab", p.lib_tab.clone());
    storage.set_string("phone_icon", p.icon.clone());
    storage.set_string("phone_nudged", p.nudged.to_string());
    for (i, style) in p.widgets.style.into_iter().enumerate() {
        storage.set_string(STYLE_KEYS[i], SORTS[i].styles[style].to_owned());
    }
    storage.set_string("phone_shadow", b(p.widgets.shadow));
    storage.set_string("phone_widget_song", serde_json::to_string(&p.widget_song).unwrap_or_default());
    storage.set_string("phone_hidden_labels", serde_json::to_string(&p.hidden_labels).unwrap_or_default());
    for (i, press) in p.widgets.presses.into_iter().enumerate() {
        storage.set_string(PRESS_KEYS[i], format!("{},{},{:.2}", u8::from(press.on), PRESSES[i].1[press.way], press.speed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::testing::Memory;
    use eframe::Storage as _;

    #[test]
    fn the_phones_settings_come_back_as_they_were_saved() {
        let changed = Prefs {
            motion: Level::Full,
            text_size: 115,
            strong_text: true,
            hidden_labels: [("song".to_owned(), ("Title".to_owned(), "Artist".to_owned()))].into(),
            haptics: false,
            cover_whole: true,
            lyrics_on_cover: false,
            data_video: 360,
            grid: true,
            lib_tab: "albums".into(),
            nudged: 5,
            widgets: Widgets { style: [5, 3, 0, 1, 2, 3], shadow: false, presses: [Press { on: false, way: 2, speed: 0.55 }, Press { on: true, way: 1, speed: 2.0 }, Widgets::default().presses[2]] },
            widget_song: Some(crate::model::Track { id: "a".into(), title: "A \"song\"".into(), duration: Some(200), ..Default::default() }),
            ..Default::default()
        };
        for p in [Prefs::default(), changed] {
            let mut storage = Memory::default();
            save(&p, &mut storage);
            assert_eq!(load(&|k| storage.get_string(k)), p);
            // All of them go with a settings file.
            assert!(storage.0.keys().all(|k| super::super::super::settings_file::KEYS.contains(&k.as_str())), "a phone_ key isn't exported");
        }
        assert_eq!(load(&|_| None), Prefs::default());
        // A style of a later version, or something else.
        assert_eq!(load(&|k| (k == "phone_widget_strip" || k.starts_with("phone_shadow_")).then(|| "1,what,9".into())).widgets, Widgets::default());
    }
}
