# Astra Light

A desktop music player for people who still have a music library. This is a trimmed-down fork of [Astra](https://github.com/Boof2015/astra) focused on local playback. <a href="https://repology.org/project/astra-music/versions">
    <img src="https://repology.org/badge/vertical-allrepos/astra-music.svg" alt="Packaging status" align="right">
</a>

![code size](https://img.shields.io/github/languages/code-size/Boof2015/astra)
![GitHub Release](https://img.shields.io/github/v/release/Boof2015/astra?include_prereleases)
![GitHub License](https://img.shields.io/github/license/Boof2015/astra)
![GitHub Actions Workflow Status](https://img.shields.io/github/actions/workflow/status/Boof2015/astra/main.yml)
![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/boof2015/astra/total)
![WinGet Package Version](https://img.shields.io/winget/v/Boof2015.Astra)


Astra plays your local music - FLACs, MP3s, whatever your collection looks like. It has a native C++ DSP engine, a parametric EQ, Dolby Atmos decoding, and a UI that adapts to your music. No telemetry, no accounts, no streaming.

Compared with the original, this version leaves out Parallax multi-room playback, the phone remote and companion API, the visualizers and their pop-out windows, the home page, scrobbling, Discord Rich Presence, track share images, controller support, settings transfer between machines, the update alert, and the macOS notch player.

## Playback

Gapless playback with pre-buffering so albums flow the way they were intended. Supports MP3, FLAC, WAV, OGG, AAC, M4A, OPUS, WMA, AIFF, ALAC, APE, and WavPack natively, with an FFmpeg fallback for anything else.

Bit-perfect output bypasses the OS mixer for direct hardware delivery — WASAPI Exclusive on Windows, CoreAudio HAL on macOS, and ALSA hw on Linux.

## Spatial Audio

Astra is the first general purpose desktop music library player with native IAMF/Eclipsa Audio playback.

Astra treats Eclipsa Audio and IAMF as first-class local music formats. IAMF tracks are identified in the library, expose their rendered channel layout, and can be browsed, searched, queued, and played like any other track.

Decoding and rendering are performed locally through the Astra Spatial Engine. Channel-based and scene-based content can be rendered binaurally for headphones, delivered directly to multichannel hardware, or adapted to the available output layout. No Eclipsa-certified playback hardware is required.

Dolby Atmos multichannel decoding is also supported without Atmos-compatible hardware.

Astra provides per-channel inspection and remapping, output delay calibration, and a Virtual Speaker Room for placing virtual speakers in 3D space. Drag them around the listener, add height/elevation, and hear the binaural render update live as you move them.

## Equalizer

Up to 20 fully parametric bands, a live frequency response graph with spectrum overlay, and built-in presets. Save your own, or import AutoEQ headphone calibration profiles directly.

![Astra equalizer](assets/EQ.png)

## Library

Point Astra at your music folders and it handles metadata extraction, album artwork, and a searchable library you can browse by artist, album, or track. Reads ID3v2.4 and Vorbis Comments, parses multiartist tags properly, supports custom artist images, and scans `.lrc` files by filename. Favorites and recently played are tracked automatically, and the built-in metadata editor lets you fix tags without leaving the player. A Quick Launch palette and full keyboard shortcuts get you anywhere without touching the mouse.

### Astra Resolve

Many music files store every performer in one plain-text Artist field. Splitting that field on commas or ampersands makes collaborations clickable, but it also breaks names like `Tyler, the Creator` and `Earth, Wind & Fire`. Treating the whole field as one name avoids that problem, but turns every collaboration into a single fake artist.

Astra Resolve uses the rest of the library to tell the difference. Clear single-artist credits, such as `Ado` or `Sheeno Mirin`, structured multi-artist tags, and repeated naming patterns help it decide where one artist ends and another begins. Collaborators get separate artist links while established names stay intact.

Resolve also uses artwork, dates, and track numbering to keep albums together when their Album Artist tags are incomplete. Everything happens locally: Astra doesn't rewrite music files or query external metadata, and uncertain album matches stay separate.

## Audio Settings

Output device selection, loudness normalization with ReplayGain support, per-channel remapping for multichannel setups, and delay calibration for wireless or Bluetooth speakers.

## Interface

The seek bar renders the actual waveform of the current track. Fullscreen mode puts the album art front and center.

The mini player keeps controls accessible when you want Astra out of the way.

There's also synced lyrics with auto-scroll, pulled automatically from embedded lyrics, an .lrc file, or from LRCLIB. The lyrics panel pops out into its own window if you want it somewhere else.

![Astra lyrics](assets/Lyrics.png)

## Integrations

Everything that touches the network is optional and off by default.

- **Self-hosted media servers** - Jellyfin, plus any Subsonic-compatible server (Navidrome, Airsonic, Gonic, Funkwhale, etc.)

## Experimental

Opt-in experimental features that may get changed or removed based on feedback:

- **Library integrity scanner** - find broken files, missing metadata, and quality issues across your library
- **Graph visualization** - see connections between artists in your library
- **Ambient stereo-to-multichannel upmix** - fills the rear channels on multichannel setups when you're playing stereo files
- **5×5 grid activity indicator** - shows what Astra is doing in the background

## Download

The packages below are the original, full version of Astra. To get the light version, build it from source (see below).

Prebuilt binaries for Windows, macOS, and Linux are available on the [Releases](https://github.com/Boof2015/astra/releases) page.

Officially available on the [AUR](https://aur.archlinux.org/packages/astra-music-bin) (`astra-music-bin`).

Windows users can also `winget install Boof2015.Astra`

### Community maintained packages

These packages are maintained by third parties and are not built, audited, or officially supported by the Astra project. Packaging, signing, updates, and distribution are handled by their respective maintainers.

> Packaging Astra? See [Native audio module — packaging & troubleshooting](docs/native-module.md) for how `visualizer_dsp.node` must be built and placed. If it's missing, bit-perfect output is unavailable.

- [AUR](https://aur.archlinux.org/packages/astra-music-git) - community maintained AUR source package
- [TerraPKG](https://terrapkg.com/) - community maintained Fedora/RPM package

## Building from Source

**Prerequisites:** Node.js 18+, npm, and a C++ compiler toolchain.

| Platform | Toolchain |
|----------|-----------|
| macOS | Xcode Command Line Tools |
| Windows | Visual Studio Build Tools |
| Linux | `build-essential`, `python3`, `libasound2-dev` |

```bash
git clone https://github.com/laksateef/astra.git
cd astra
npm install
```

The `postinstall` script compiles the native C++ audio module for your platform. For details on how this module is built, bundled, and troubleshot (including for packaging Astra yourself), see [docs/native-module.md](docs/native-module.md).

```bash
npm run dev              # Development
npm run build            # Build application assets
npm run dist             # Package for current platform
npm run dist:mac         # macOS (DMG + ZIP)
npm run dist:win         # Windows (NSIS + Portable)
npm run dist:linux       # Linux (AppImage + DEB + RPM + tarball)
```

## Documentation

For detailed technical documentation, see the [Wiki](https://github.com/Boof2015/astra/wiki).

## Support

If you find Astra useful and want to support a broke college student, consider supporting development:

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support-ff5e5b?logo=ko-fi&logoColor=white)](https://ko-fi.com/boof2015)

## License

This project is licensed under the [GNU General Public License v3.0](https://www.gnu.org/licenses/gpl-3.0.html). See [LICENSE](LICENSE) for the full text.

## Star History

<a href="https://www.star-history.com/?type=date&legend=top-left&repos=Boof2015%2Fastra">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=Boof2015/astra&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=Boof2015/astra&type=date&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=Boof2015/astra&type=date&legend=top-left" />
 </picture>
</a>
