<div align="center">

[Français](README.md) · **English**

<img src="resources/icon.png" width="112" alt="Astra light logo">

# Astra light

**A light music player for people who still have their files.**

Written in Rust, with no embedded browser. No account, no ads, no telemetry.

![Rust](https://img.shields.io/badge/Rust-native-38bdf8?logo=rust&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-Wayland%20and%20X11-38bdf8?logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-not%20tried%20on%20a%20PC-f59e0b)
![GPL-3.0 license](https://img.shields.io/badge/license-GPL--3.0-38bdf8)

[Features](#features) · [Installation](#installation) · [Limits](#current-limits) · [Origin](#origin)

</div>

![The albums of the library and the queue](assets/captures/albums.png)

Astra light is a trimmed-down version of [Astra](https://github.com/Boof2015/astra), rebuilt as a native application with
an interface close to the original. Give it a music folder and it takes care of the rest.

> [!NOTE]
> **This project is vibe coded.** The light version and the Rust version were written by an AI (Claude), directed by
> [laksateef](https://github.com/laksateef). The code taken from Astra comes from its original author.

**About 65 MB of memory**, with a library of 13,000 tracks: measured with version 0.2.0 open and nothing playing,
on Linux (KDE Wayland), on December 28, 2026.

## Preview

| Full screen | Synced lyrics |
|:---:|:---:|
| ![Full screen with the cover and the waveform](assets/captures/plein-ecran.png) | ![Synced lyrics in full screen](assets/captures/paroles.png) |
| **Tracks and queue** | **Equalizer** |
| ![Track list with ratings and favorites, and the queue](assets/captures/morceaux.png) | ![Equalizer with its curve and bands](assets/captures/egaliseur.png) |

<details>
<summary>Listening stats</summary>

![Listening stats over 30 days](assets/captures/statistiques.png)

</details>

<sub>Screenshots of version 0.2.0. The albums and artists are made up.</sub>

## Features

**Playback**
- FLAC, MP3, AAC, M4A, OGG, Opus, WAV, AIFF, WMA, APE and WavPack
- Gapless playback
- Volume normalization by track or album (ReplayGain or measured from the file) and a limiter
- Equalizer with up to 20 bands, presets and AutoEQ import
- 5.1 and 7.1 sound on every speaker when the audio output has them, mixed down to stereo otherwise
- Spatial audio for headphones

**Library**
- Browse by tracks, albums, artists, genres, years and folders
- Favorites, 5-star ratings and listening stats
- Playlists, rule-based smart playlists, M3U import and export
- Tag and cover editing
- Find anything with <kbd>Ctrl</kbd>+<kbd>K</kbd>

**Interface**
- The waveform of the track as the seek bar
- Covers in the lists and the queue, which you can hide
- Full screen, mini player and synced lyrics, in the window or in their own
- Seven themes, with an accent color you choose or one taken from the cover
- Customizable keyboard shortcuts

**Linux desktop**
- Media keys and desktop controls (MPRIS)
- Can be your default audio player

**Discord**
- The track you are listening to on your profile (Rich Presence), with its cover if you want

Online lyrics lookup (XLRCDB and LRCLIB), Discord presence and its cover art search (iTunes, MusicBrainz) are off by
default. Without them, Astra light connects to nothing.

## Installation

Download the file for your system from the **[latest release](https://github.com/laksateef/astra-light/releases/latest)**
(64-bit Intel and AMD processors):

| System | File | Installation |
|---|---|---|
| Debian 12+, Ubuntu 22.04+, Mint, Pop!_OS | `.deb` | `sudo apt install ./astra-light_*.deb` |
| Fedora | `.rpm` | `sudo dnf install ./astra-light-*.rpm` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./astra-light-*.rpm` |
| Arch, CachyOS, Manjaro, EndeavourOS | `.pkg.tar.zst` | `sudo pacman -U astra-light-*.pkg.tar.zst` |
| Any other recent Linux | `.AppImage` | `chmod +x astra-light-*.AppImage`, then double-click |
| 64-bit Windows, not tried on a real PC | `.zip` | extract the folder, then start `astra-light.exe` |

> [!WARNING]
> **Windows: never tried on a real PC.** Version 0.1.0 was tried in a Windows 11 virtual machine: starting, adding music and sound.
> Version 0.2.0 only went through the automatic trial, on a Windows Server machine in the cloud: it starts, opens its window
> and accepts a music folder. Its new interface, 5.1 and Discord have not been tried on Windows.

The Windows program is not signed: Windows may show a warning on first launch.

### Build it yourself

You need [Rust](https://rustup.rs) and a few libraries.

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

On Linux with KDE, `npm ci` then `npm run compile` (at the repository root, Node 20 or newer) runs the same build
with a ring that fills up next to the clock, then shows a notification at the end.

The folder you give is added to the library. On first launch, Astra light also adds itself to the application menu,
so keep the program in the same place afterwards.

## Current limits

- 5.1 tried on Linux with a Creative Sound Blaster AE-5 Plus and Logitech Z5500 speakers; 7.1 and Discord only tried with simulations
- Windows: never tried on a real PC (see [Installation](#installation)), without media keys or the memory meter. macOS has not been tried
- No playback from Jellyfin, Subsonic or Navidrome
- No Dolby Atmos or IAMF

The full list and the technical details are in [rust/README.md](rust/README.md) (in French).

## In this repository

The code is in [`rust/`](rust). The earlier versions, built on Electron and then Tauri, have been removed;
they can still be read in [the history](https://github.com/laksateef/astra-light/tree/1ada73b).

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
[rust/THIRD_PARTY_LICENSES.txt](rust/THIRD_PARTY_LICENSES.txt).
