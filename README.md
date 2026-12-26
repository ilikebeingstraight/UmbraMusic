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
- **Spotify playlists beside your YouTube Music ones.** Sign in to both under **Settings › Account** and the sidebar and library list them in two groups. A Spotify playlist opens and plays like any other: its songs are found on YouTube Music as the list loads. Nothing is copied or changed on Spotify.
- **Small motions.** Pages, highlights, covers and likes move a little, and everything stands still when nothing happens.
- **The reveal.** On first launch a shadow reaches out and breaks up into the wordmark. Any click, key or song skips it, and so does turning animations off. Click the U in **Settings › About** to see it again.
- **Its own app.** Umbra keeps its own data and sign-in, so it can sit beside Aeri.
- **No automatic updates.** Aeri's updater is off, as it would replace Umbra with Aeri.

Everything else is Aeri's: synced karaoke lyrics, playlists, downloads, equalizer, Listen together, Discord Rich Presence and dozens more themes.

![Now playing in Umbra](docs/now-playing.png)

## Sign in

Browsing and search work without an account. For your playlists and likes, go to **Settings › Account**:

- **Sign in with Google** opens a WebView2 window.
- **Sign in with cookies** needs no WebView2. Follow the steps shown there. The cookie works like a password: never share it.

Your sign-in is stored in Windows Credential Manager.

## Build

You need [Rust](https://rustup.rs), CMake and, on Windows, the Visual Studio C++ build tools.

```sh
cargo build --release
```

The app is then `target/release/umbra-music.exe`. With [Inno Setup](https://jrsoftware.org/isinfo.php) installed, `iscc installer\umbra-music.iss` makes an installer.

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
