//! What the application remembers between two runs, in one small JSON file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use astra_core::dsp::Band;
use astra_core::spatial::Mode;

use crate::queue::Repeat;

pub const BANDS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Normalization {
    #[default]
    Off,
    Track,
    Album,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub preamp: f32,
    pub bands: Vec<Band>,
}

/// The ten usual bands with these gains.
pub fn ten_bands(gains: [f32; BANDS.len()]) -> Vec<Band> {
    let band = |(frequency, gain): (&f32, f32)| Band { kind: "peaking".into(), frequency: *frequency, gain, q: 1.41 };
    BANDS.iter().zip(gains).map(band).collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum DiscordStatus {
    #[default]
    Title,
    Artist,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum DiscordInfo {
    #[default]
    File,
    Album,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum DiscordLinks {
    #[default]
    YtMusic,
    LastFm,
    Off,
}

/// The delays offered before a pause takes the activity away; 0 keeps it.
pub const PAUSE_MINUTES: [u32; 5] = [0, 1, 5, 15, 30];

/// What Discord shows of the playing track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Discord {
    pub enabled: bool,
    /// Searched on the web, so only when asked for.
    pub cover_art: bool,
    /// The icon of Astra over the cover.
    pub icon: bool,
    pub status: DiscordStatus,
    pub info: DiscordInfo,
    pub links: DiscordLinks,
    pub pause_minutes: u32,
}

impl Default for Discord {
    fn default() -> Self {
        Self {
            enabled: false,
            cover_art: false,
            icon: true,
            status: DiscordStatus::default(),
            info: DiscordInfo::default(),
            links: DiscordLinks::default(),
            pause_minutes: 5,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub eq_enabled: bool,
    pub eq_preamp: f32,
    pub eq_bands: Vec<Band>,
    /// What the first version wrote instead of the bands.
    #[serde(skip_serializing)]
    eq_gains: Option<[f32; BANDS.len()]>,
    pub online_lyrics: bool,
    pub discord: Discord,
    pub mini_pinned: bool,
    pub eq_presets: Vec<Preset>,
    /// Keys chosen instead of the usual ones, by action.
    pub shortcuts: BTreeMap<String, String>,
    pub spatial: Mode,
    /// Degrees between the front and each front speaker.
    pub spatial_angle: f32,
    pub device: Option<String>,
    pub normalization: Normalization,
    /// In LUFS.
    pub loudness_target: f32,
    pub limiter: bool,
    pub fade: bool,
    pub theme: String,
    /// As #rrggbb; the color of the theme without it.
    pub accent: Option<String>,
    pub accent_from_cover: bool,
    pub show_year: bool,
    pub show_rating: bool,
    pub show_plays: bool,
    pub show_added: bool,
    pub list_covers: bool,
    pub queue_covers: bool,
    /// Paths of the queue, the place in it and the position in that track.
    pub queue: Vec<String>,
    pub queue_at: usize,
    pub position: f64,
    #[serde(skip)]
    file: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 0.7,
            muted: false,
            shuffle: false,
            repeat: Repeat::Off,
            eq_enabled: false,
            eq_preamp: 0.0,
            eq_bands: Vec::new(),
            eq_gains: None,
            online_lyrics: false,
            discord: Discord::default(),
            mini_pinned: true,
            eq_presets: Vec::new(),
            shortcuts: BTreeMap::new(),
            spatial: Mode::Off,
            spatial_angle: 30.0,
            device: None,
            normalization: Normalization::Off,
            loudness_target: -14.0,
            limiter: true,
            fade: true,
            theme: String::new(),
            accent: None,
            accent_from_cover: false,
            show_year: false,
            show_rating: true,
            show_plays: false,
            show_added: false,
            list_covers: true,
            queue_covers: true,
            queue: Vec::new(),
            queue_at: 0,
            position: 0.0,
            file: PathBuf::new(),
        }
    }
}

impl Settings {
    pub fn open(file: &Path) -> Self {
        let saved = std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let mut settings = Self { file: file.to_path_buf(), ..saved.unwrap_or_default() };
        if settings.eq_bands.is_empty() {
            settings.eq_bands = ten_bands(settings.eq_gains.unwrap_or_default());
        }
        settings
    }

    pub fn save(&self) {
        let partial = self.file.with_extension("json.tmp");
        let written = serde_json::to_vec(self)
            .map_err(std::io::Error::other)
            .and_then(|bytes| std::fs::write(&partial, bytes))
            .and_then(|()| std::fs::rename(&partial, &self.file));
        if let Err(error) = written {
            eprintln!("[settings] {}: {error}", self.file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_equalizer_of_the_first_version() {
        let file = std::env::temp_dir().join(format!("astra-settings-{}.json", std::process::id()));
        std::fs::write(&file, r#"{"volume":0.5,"eq_gains":[1,0,0,0,0,0,0,0,0,2]}"#).unwrap();
        let settings = Settings::open(&file);
        assert_eq!((settings.volume, settings.eq_bands[0].gain, settings.eq_bands[9].gain), (0.5, 1.0, 2.0));
        settings.save();
        assert_eq!(Settings::open(&file).eq_bands, settings.eq_bands);
        std::fs::remove_file(file).unwrap();
    }
}
