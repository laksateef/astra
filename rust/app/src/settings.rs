//! What the application remembers between two runs, in one small JSON file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::queue::Repeat;

pub const BANDS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub eq_enabled: bool,
    pub eq_preamp: f32,
    pub eq_gains: [f32; BANDS.len()],
    pub online_lyrics: bool,
    pub mini_pinned: bool,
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
            eq_gains: [0.0; BANDS.len()],
            online_lyrics: false,
            mini_pinned: true,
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
        Self { file: file.to_path_buf(), ..saved.unwrap_or_default() }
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
