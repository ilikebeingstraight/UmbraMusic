<div align="center">
  <img src="docs/wordmark.png" alt="UMBRA in lit silver letters over dark folds" width="100%">
  <h1>Umbra</h1>
  <p><strong>YouTube Music in the dark.</strong> A native desktop player with no browser inside.</p>
</div>

Umbra is a rebranded, restyled fork of [**Aeri**](https://github.com/grapedjuice/ytm-rs) (formerly ytm-rs) by [grapedjuice](https://github.com/grapedjuice) and its contributors, who built the player underneath. Umbra adds its own look on top.

![Umbra's Home page](docs/home.png)

## What Umbra changes

- **Smoke from the cover.** The album art drifts behind the app as silver smoke. With nothing playing, dark folds of fabric take its place.
- **Floating layout.** The player bar and sidebar are glass panels that float over the page.
- **Dissolving lyrics.** The current line glows silver, and the ones before it blur into the dark.
- **Spotify playlists beside your YouTube Music ones.** Sign in to both under **Settings › Account**, and the sidebar and library list them in two groups. A Spotify playlist opens and plays like any other: its songs are found on YouTube Music as the list loads. Nothing is copied or changed on Spotify.
- **Small motions.** Pages, highlights, covers and likes move a little, and everything stands still when nothing happens.
- **The reveal.** On first launch a shadow reaches out and breaks up into the wordmark. Any click, key or song skips it, and so does turning animations off. Click the U in **Settings › About** to see it again.
- **Its own app.** Umbra keeps its own data and sign-in, so it can sit beside Aeri.
- **Your feed, or feeds.** Home switches between YouTube Music's feed, Spotify's, and both mixed.
- **Its own installer.** One file with Umbra's own look puts it on your computer, for you alone and without admin rights.
- **Updates when you want them.** Umbra tells you when a new version is out here, and asks before it downloads anything. **Settings › About** also has "Install by itself" and "Don't look".

Everything else is Aeri's: synced karaoke lyrics, playlists, downloads, equalizer, Listen together, Discord Rich Presence and dozens more themes.

![Now playing in Umbra](docs/now-playing.png)

## Install

Download `Umbra-Setup` from the [latest release](https://github.com/ilikebeingstraight/UmbraMusic/releases/latest) and open it. Then type **Umbra** in the Start menu. To take it off again, use Windows' list of installed apps.

![Umbra's installer](docs/installer.png)

The file isn't signed, so Windows may warn that it doesn't know the publisher. The portable zip runs from any folder without installing.

## Sign in

Browsing and search work without an account. For your playlists and likes, go to **Settings › Account**:

- **Sign in to Spotify** opens Spotify's own page in your normal browser. If you're signed in there already, or continue with one of the Google accounts in it, there's nothing to type.
- **Sign in with Google** opens Google's own page in a separate window of your browser, with a profile made just for this, so you type your account once even if you're signed in already. The window closes by itself and the profile is deleted right after.
- **On macOS and Linux** the button opens a small sign-in window instead.

Your sign-in is stored in Windows Credential Manager.

## On Android

For phones with Android 8 or later and a 64-bit processor (arm64). It is the same player with screens of its own:

**Install:** download `umbra-…-arm64.apk` from the [latest release](https://github.com/ilikebeingstraight/UmbraMusic/releases/latest) on your phone and open it. Android asks once whether your browser may install apps. To look for a newer one later, tap **Check now** under **Settings › About**.

- **Home, Search and Library**, with YouTube Music's feed, Spotify's or both, albums, playlists and artists.
- **A full player** that rises with your finger, with synced lyrics and the songs up next.
- **Music with the screen off**, with controls in the notification, on the lock screen and on headphones. It pauses for calls and when headphones come out. Swipe the card away while music plays and it asks with an X before it stops.
- **Downloads**: a song from its menu, an album or playlist from the top of its page. They're under Downloads in the library and play without internet; removing the app removes them.
- **Sleep timer, speed and an equalizer**: the first two in the playing song's menu, the last in the settings.
- **Widgets** for the home screen: Horizon, Eclipse, Square and Strip, each in several looks, with the song's name, its cover and its colours in front. One shows the lyrics as they're sung. Settings shows them with your most played song of the last seven days, or any other you pick. Phones that take widgets on the lock screen can have them there too.
- **Shadow effects:** skip, pause or go back on a widget and Umbra's shadow passes behind the song for a moment. Each one has its own look, speed and switch, and all of them can be turned off (Settings, Widgets).
- **A lock screen of its own**, if you want one: Umbra's player over the phone's lock screen while music plays. It needs "Display over other apps", and unlocks nothing.
- **As smooth as the screen:** 60, 90, 120, 144 or 165 pictures a second while something moves, and none when nothing does. Some Xiaomi phones hold apps that aren't on their own list at 60; to allow Umbra more, turn on USB debugging, connect the phone to a computer and run this once: `adb shell pm grant music.umbra.app android.permission.WRITE_SECURE_SETTINGS`
- **The bar at the camera** (Xiaomi, HyperOS 3): the song's title, a ring with its time, or a glow in its colour. Tapped, your Horizon widget unfolds from it.
- **Links**: share one from YouTube Music or Spotify to Umbra and it opens.
- **Both sign-ins**, under the gear on Home. They stay on the phone, sealed with a key from Android's Keystore, and out of backups.

- **Listen together, music videos, podcasts, themes, playlist import from Spotify and speakers** (AirPlay and Chromecast), as on the PC.
- **Simple settings**: a few pages in plain words, and everything in detail under Advanced.

The widgets were made and tested on a Xiaomi phone. It is new and has seen few others. Singing along without the vocals (Sing) is only on the PC.

## Build

You need [Rust](https://rustup.rs), CMake and, on Windows, the Visual Studio C++ build tools.

```sh
cargo build --release
```

The app is then `target/release/umbra-music.exe`. `installer\release.ps1` then makes the files of a release: named `Umbra-Setup-….exe`, the app installs itself.

For Android, on Windows, you also need JDK 17, Gradle 8.10.2, the Android SDK (platform and build-tools 35) and NDK 27.2.12479018 under `C:\Android` (the paths are at the top of the script), and `rustup target add aarch64-linux-android`. Then:

```powershell
android\build.ps1
```

The app is then `android\out\umbra-<version>-arm64.apk`, signed with your own debug key (`~\.android\debug.keystore`). Keep that key: a phone only takes an update signed with the same one.

Last.fm needs your own API key at build time, in `YTM_LASTFM_API_KEY` and `YTM_LASTFM_API_SECRET`.

`assets/umbra/make_assets.py` regenerates the icons, fonts and reveal frames from the original artwork, and `make_wordmark.py` beside it draws the name in the sidebar.

## Good to know

- Umbra is unofficial and not affiliated with YouTube or Google. Changes on their side can break it.
- Lyrics, Listen together and the theme gallery use services run by Aeri's maintainer. See [PRIVACY.md](PRIVACY.md) for what is sent where.
- Of the computers, only Windows has been tried. Aeri also runs on macOS and Linux, but Umbra's builds for them are untested.

## Credits and license

Umbra is licensed under [GPL-3.0](LICENSE), like Aeri. Copyright for the original code stays with grapedjuice and Aeri's contributors. Umbra was forked from Aeri 0.5.0 (`d3fdab8`) and changed from December 2026 on.

- [Enormeer](https://github.com/Zyd93/enormeer-ytm-rs), GPL-3.0: the Android version's way of living without a window (the changes to eframe, winit, android-activity, cpal and rquickjs in `vendor/`), parts of `src/platform/android` and `android/`, and the player that stands in for yt-dlp there (`src/tv.rs`).
- [Aeri](https://github.com/grapedjuice/ytm-rs), and everything [it credits](https://github.com/grapedjuice/ytm-rs#acknowledgements): egui, rodio, Symphonia, Better Lyrics, yt-dlp's EJS, SongRec and more.
- [Plus Jakarta Sans](https://github.com/tokotype/PlusJakartaSans), under the [SIL Open Font License](assets/fonts/LICENSE-plusjakartasans.txt).
