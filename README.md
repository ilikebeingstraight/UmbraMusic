<div align="center">
  <img src="docs/wordmark.png" alt="UMBRA in lit silver letters over dark folds" width="100%">
  <h1>Umbra</h1>
  <p><strong>YouTube Music in the dark.</strong> A native player with no browser inside.</p>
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
- **Settings in plain words.** A few simple pages for what most people change, and everything in detail under Advanced.
- **Updates when you want them.** Umbra tells you when a new version is out here, and asks before it downloads anything. **Settings › About** also has "Install by itself" and "Don't look".

Everything else is Aeri's: synced karaoke lyrics, playlists, downloads, equalizer, Listen together, Discord Rich Presence and dozens more themes.

![Now playing in Umbra](docs/now-playing.png)

## Install

Download `Umbra-Setup` from the [latest release](https://github.com/ilikebeingstraight/UmbraMusic/releases/latest) and open it. Then type **Umbra** in the Start menu. To take it off again, use Windows' list of installed apps.

![Umbra's installer](docs/installer.png)

The file isn't signed, so Windows may warn that it doesn't know the publisher. The portable zip runs from any folder without installing.

### On Android

For phones with Android 8 or later and a 64-bit processor (arm64). Download `umbra-…-arm64.apk` from the [latest release](https://github.com/ilikebeingstraight/UmbraMusic/releases/latest) on your phone and open it. Android asks once whether your browser may install apps.

It is the same player with screens of its own, home screen widgets and controls in the notification. Its source code is in the [`android` branch](https://github.com/ilikebeingstraight/UmbraMusic/tree/android).

## Sign in

Browsing and search work without an account. For your playlists and likes, go to **Settings › Account**:

- **Sign in to Spotify** opens Spotify's own page in your normal browser. If you're signed in there already, or continue with one of the Google accounts in it, there's nothing to type.
- **Sign in with Google** opens Google's own page in a separate window of your browser, with a profile made just for this, so you type your account once even if you're signed in already. The window closes by itself and the profile is deleted right after.
- **On macOS and Linux** the button opens a small sign-in window instead.

Your sign-in is stored in Windows Credential Manager.

## Build

You need [Rust](https://rustup.rs), CMake and, on Windows, the Visual Studio C++ build tools.

```sh
cargo build --release
```

The app is then `target/release/umbra-music.exe`. `installer\release.ps1` then makes the files of a release: named `Umbra-Setup-….exe`, the app installs itself.

Last.fm needs your own API key at build time, in `YTM_LASTFM_API_KEY` and `YTM_LASTFM_API_SECRET`.

`assets/umbra/make_assets.py` regenerates the icons, fonts and reveal frames from the original artwork, and `make_wordmark.py` beside it draws the name in the sidebar.

## Good to know

- Umbra is unofficial and not affiliated with YouTube or Google. Changes on their side can break it.
- Lyrics, Listen together and the theme gallery use services run by Aeri's maintainer. See [PRIVACY.md](PRIVACY.md) for what is sent where.
- Only Windows has been tried. Aeri also runs on macOS and Linux, but Umbra's builds for them are untested.

## Credits and license

Umbra is licensed under [GPL-3.0](LICENSE), like Aeri. Copyright for the original code stays with grapedjuice and Aeri's contributors. Umbra was forked from Aeri 0.5.0 (`d3fdab8`) and changed from December 2026 on.

- [Aeri](https://github.com/grapedjuice/ytm-rs), and everything [it credits](https://github.com/grapedjuice/ytm-rs#acknowledgements): egui, rodio, Symphonia, Better Lyrics, yt-dlp's EJS, SongRec and more.
- [Plus Jakarta Sans](https://github.com/tokotype/PlusJakartaSans), under the [SIL Open Font License](assets/fonts/LICENSE-plusjakartasans.txt).
