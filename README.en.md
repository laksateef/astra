<div align="center">

[Français](README.md) · **English**

<img src="resources/icon.png" width="112" alt="Astra light logo">

# Astra light

**A light music player for people who still have their files.**

Written in Rust, with no embedded browser. No account, no ads, no telemetry.

![Rust](https://img.shields.io/badge/Rust-native-38bdf8?logo=rust&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-Wayland%20and%20X11-38bdf8?logo=linux&logoColor=white)
![GPL-3.0 license](https://img.shields.io/badge/license-GPL--3.0-38bdf8)

[Features](#features) · [Installation](#installation) · [Limits](#current-limits) · [Origin](#origin)

</div>

![The albums of the library and the queue](assets/captures/albums.png)

Astra light is a trimmed-down version of [Astra](https://github.com/Boof2015/astra), rebuilt as a native application.
Give it a music folder and it takes care of the rest.

> [!NOTE]
> **This project is vibe coded.** The light version and the Rust version were written by an AI (Claude), directed by
> [laksateef](https://github.com/laksateef). The code taken from Astra comes from its original author.

**About 65 MB of memory while playing**, with a library of 13,000 tracks, and around 1% of one processor core
(measured on Linux, KDE Wayland, on December 26, 2026).

## Preview

| Full screen and synced lyrics | Track list |
|:---:|:---:|
| ![Full screen with the cover, the waveform and the lyrics](assets/captures/plein-ecran.png) | ![Track list with ratings and favorites](assets/captures/morceaux.png) |

<details>
<summary>Listening stats</summary>

![Listening stats over 30 days](assets/captures/statistiques.png)

</details>

<sub>The albums and artists in the screenshots are made up.</sub>

## Features

**Playback**
- FLAC, MP3, AAC, M4A, OGG, Opus, WAV, AIFF, WMA, APE and WavPack
- Gapless playback
- Volume normalization by track or album (ReplayGain or measured from the file) and a limiter
- Spatial audio for headphones

**Library**
- Browse by tracks, albums, artists, genres, years and folders
- Favorites, 5-star ratings and listening stats
- Playlists, rule-based smart playlists, M3U import and export
- Tag and cover editing
- Find anything with <kbd>Ctrl</kbd>+<kbd>K</kbd>

**Interface**
- The waveform of the track as the seek bar
- Full screen, mini player and synced lyrics, in the window or in their own
- Seven themes, with an accent color you choose or one taken from the cover
- Customizable keyboard shortcuts

**Linux desktop**
- Media keys and desktop controls (MPRIS)
- Can be your default audio player

Online lyrics lookup (XLRCDB and LRCLIB) is off by default. Without it, Astra light connects to nothing.

## Installation

There is no ready-made package yet: you need to build it, with [Rust](https://rustup.rs) and a few libraries.

```bash
# Arch, CachyOS
sudo pacman -S --needed base-devel alsa-lib fontconfig

# Debian, Ubuntu
sudo apt install build-essential pkg-config libasound2-dev libfontconfig-dev
```

```bash
git clone https://github.com/laksateef/astra-light.git
cd astra-light/rust
cargo build --release -p astra-native
target/release/astra-native ~/Music
```

The folder you give is added to the library. On first launch, Astra light also adds itself to the application menu,
so keep the program in the same place afterwards.

## Current limits

- Only tested on Linux; Windows and macOS have not been tried
- 5.1 sound is mixed down to stereo or placed around the headphones
- No playback from Jellyfin, Subsonic or Navidrome
- No Dolby Atmos or IAMF

The full list and the technical details are in [rust/README.md](rust/README.md) (in French).

## In this repository

| Folder | Content |
|---|---|
| [`rust/`](rust) | **Astra light**, the version described here |
| [`src/`](src), [`native/`](native) | The earlier light version built on Electron, with an equalizer, Jellyfin and Subsonic (`npm install`, then `npm run dev`) |
| [`tauri/`](tauri) | An intermediate prototype, kept for reference |

## Origin

Astra light is a modified, unofficial version of [Astra](https://github.com/Boof2015/astra), a player created by
[Boof2015](https://github.com/Boof2015). For the full version, with visualizers, synchronized playback on several machines,
scrobbling and packages for Windows, macOS and Linux, see the original project. You can also
[support its author](https://ko-fi.com/boof2015).

This project is not affiliated with, endorsed or maintained by the author of Astra: please do not report problems with this version to them.

## License

[GPL-3.0](LICENSE), like Astra: you may use, modify and share Astra light, as long as you keep the same license,
the original notices and access to the source code. There is no warranty.

Astra light is a modified version of Astra (© Boof2015 and contributors), modified since December 26, 2026.
The full notices are in [NOTICE.md](NOTICE.md), and the licenses of the components in
[rust/THIRD_PARTY_LICENSES.txt](rust/THIRD_PARTY_LICENSES.txt) (native version) and
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) (Electron version).
