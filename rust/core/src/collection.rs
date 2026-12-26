//! What the listener adds to the library: favorites, ratings, playlists, play counts and history.
//! Tracks are named by their path, so that a scan never loses any of it.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::library::Track;
use crate::source::Loudness;

const DAY_MS: u64 = 86_400_000;
/// Seconds of listening after which a track counts as played, as in Astra.
pub const COUNTED_AFTER: f64 = 15.0;

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Plays {
    pub count: u32,
    pub last: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub tracks: Vec<String>,
    /// Filled from the library instead of `tracks` when there are rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<Rules>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    #[default]
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Format,
    Favorite,
    Rating,
    PlayCount,
    Year,
    /// In seconds.
    Duration,
    /// In days before now, like `Added`.
    LastPlayed,
    Added,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    #[default]
    Contains,
    Is,
    IsNot,
    AtLeast,
    AtMost,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub field: Field,
    pub operator: Operator,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    /// One matching condition is enough.
    pub any: bool,
    pub conditions: Vec<Condition>,
    pub sort: Field,
    pub descending: bool,
    pub limit: Option<usize>,
}

/// One stretch of listening, a line of the history file.
#[derive(Clone, Serialize, Deserialize)]
pub struct Listen {
    pub at: u64,
    pub path: String,
    pub seconds: f64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Collection {
    /// With the time each was added.
    pub favorites: BTreeMap<String, u64>,
    /// From 0.5 to 5 stars.
    pub ratings: BTreeMap<String, f32>,
    pub plays: BTreeMap<String, Plays>,
    pub playlists: Vec<Playlist>,
    pub loudness: BTreeMap<String, Loudness>,
    /// Seconds added to the times of the lyrics.
    pub lyrics_offsets: BTreeMap<String, f64>,
    /// Lyrics the listener wrote, used before any other.
    pub lyrics: BTreeMap<String, String>,
    #[serde(skip)]
    file: PathBuf,
}

fn number(text: &str) -> f64 {
    text.trim().replace(',', ".").parse().unwrap_or(0.0)
}

impl Condition {
    fn matches(&self, track: &Track, collection: &Collection, now: u64) -> bool {
        let text = |value: &str| {
            let (value, wanted) = (value.to_lowercase(), self.value.trim().to_lowercase());
            match self.operator {
                Operator::Is => value == wanted,
                Operator::IsNot => value != wanted,
                _ => value.contains(&wanted),
            }
        };
        let amount = |value: f64| {
            let wanted = number(&self.value);
            match self.operator {
                Operator::AtLeast => value >= wanted,
                Operator::AtMost => value <= wanted,
                Operator::IsNot => value != wanted,
                _ => value == wanted,
            }
        };
        match self.field {
            Field::Title => text(&track.title),
            Field::Artist => text(&track.artist),
            Field::Album => text(&track.album),
            Field::AlbumArtist => text(track.album_artist.as_deref().unwrap_or(&track.artist)),
            Field::Genre => text(track.genre.as_deref().unwrap_or("")),
            Field::Format => text(&track.format),
            Field::Favorite => collection.favorites.contains_key(&track.path) != (self.operator == Operator::IsNot),
            // An unrated track is not one with zero stars, except to look for unrated ones.
            Field::Rating => match collection.ratings.get(&track.path) {
                Some(rating) => amount(f64::from(*rating)),
                None => self.operator == Operator::Is && number(&self.value) == 0.0,
            },
            Field::PlayCount => amount(collection.plays.get(&track.path).map_or(0.0, |p| f64::from(p.count))),
            Field::Year => track.year.is_some_and(|year| amount(f64::from(year))),
            Field::Duration => amount(track.duration),
            Field::Added => amount(now.saturating_sub(track.added_at) as f64 / DAY_MS as f64),
            Field::LastPlayed => {
                let last = collection.plays.get(&track.path).map(|plays| plays.last);
                amount(last.map_or(f64::INFINITY, |last| now.saturating_sub(last) as f64 / DAY_MS as f64))
            }
        }
    }
}

impl Rules {
    /// Positions in `tracks` of those that follow the rules, in the order they ask for.
    pub fn select(&self, tracks: &[Track], collection: &Collection) -> Vec<u32> {
        let now = now_ms();
        let mut ids: Vec<u32> = (0..tracks.len() as u32)
            .filter(|id| {
                let mut results = self.conditions.iter().map(|c| c.matches(&tracks[*id as usize], collection, now));
                self.conditions.is_empty() || if self.any { results.any(|ok| ok) } else { results.all(|ok| ok) }
            })
            .collect();
        let track = |id: &u32| &tracks[*id as usize];
        let plays = |id: &u32| collection.plays.get(&track(id).path).copied().unwrap_or_default();
        match self.sort {
            Field::Title => ids.sort_by_cached_key(|id| track(id).title.to_lowercase()),
            Field::Artist | Field::AlbumArtist => ids.sort_by_cached_key(|id| track(id).artist.to_lowercase()),
            Field::Album => ids.sort_by_cached_key(|id| track(id).album.to_lowercase()),
            Field::Genre => ids.sort_by_key(|id| &track(id).genre),
            Field::Format => ids.sort_by_key(|id| &track(id).format),
            Field::Favorite => ids.sort_by_key(|id| collection.favorites.get(&track(id).path)),
            Field::Rating => ids.sort_by(|a, b| {
                let rating = |id| collection.ratings.get(&track(id).path).copied().unwrap_or(0.0);
                rating(a).total_cmp(&rating(b))
            }),
            Field::PlayCount => ids.sort_by_key(|id| plays(id).count),
            Field::LastPlayed => ids.sort_by_key(|id| plays(id).last),
            Field::Year => ids.sort_by_key(|id| track(id).year),
            Field::Duration => ids.sort_by(|a, b| track(a).duration.total_cmp(&track(b).duration)),
            Field::Added => ids.sort_by_key(|id| track(id).added_at),
        }
        if self.descending {
            ids.reverse();
        }
        ids.truncate(self.limit.unwrap_or(usize::MAX));
        ids
    }
}

impl Collection {
    pub fn open(data_dir: &Path) -> Self {
        let file = data_dir.join("collection.json");
        let mut collection: Self = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                // Set aside: the next save would otherwise destroy what may still be recovered.
                eprintln!("[collection] {}: {error}", file.display());
                fs::rename(&file, file.with_extension("json.broken")).ok();
                Self::default()
            }),
            Err(_) => Self::default(),
        };
        collection.file = file;
        collection
    }

    pub fn save(&self) -> Result<(), String> {
        let partial = self.file.with_extension("json.tmp");
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        fs::write(&partial, bytes).and_then(|()| fs::rename(&partial, &self.file)).map_err(|e| e.to_string())
    }

    fn history_file(&self) -> PathBuf {
        self.file.with_file_name("history.jsonl")
    }

    /// Notes `seconds` spent on a track, and counts a play when that was long enough.
    pub fn listened(&mut self, path: &str, started_at: u64, seconds: f64) -> Result<(), String> {
        if seconds < 1.0 {
            return Ok(());
        }
        if seconds >= COUNTED_AFTER {
            let plays = self.plays.entry(path.to_string()).or_default();
            plays.count += 1;
            plays.last = started_at;
        }
        let listen = Listen { at: started_at, path: path.to_string(), seconds: (seconds * 10.0).round() / 10.0 };
        let mut line = serde_json::to_vec(&listen).map_err(|e| e.to_string())?;
        line.push(b'\n');
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.history_file())
            .and_then(|mut file| file.write_all(&line))
            .map_err(|e| e.to_string())
    }

    /// The whole history, oldest first. Read when asked for rather than kept in memory.
    pub fn history(&self) -> Vec<Listen> {
        let text = fs::read_to_string(self.history_file()).unwrap_or_default();
        text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
    }

    pub fn playlist(&self, id: u64) -> Option<&Playlist> {
        self.playlists.iter().find(|playlist| playlist.id == id)
    }

    pub fn playlist_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        let playlist = self.playlists.iter_mut().find(|playlist| playlist.id == id)?;
        playlist.updated_at = now_ms();
        Some(playlist)
    }

    pub fn add_playlist(&mut self, name: &str, tracks: Vec<String>, rules: Option<Rules>) -> u64 {
        let id = self.playlists.iter().map(|playlist| playlist.id).max().unwrap_or(0) + 1;
        let now = now_ms();
        let name = if name.trim().is_empty() { "New playlist" } else { name.trim() }.to_string();
        self.playlists.push(Playlist { id, name, created_at: now, updated_at: now, tracks, rules });
        id
    }
}

/// Paths listed in an M3U file, relative ones being resolved from its folder.
pub fn read_m3u(file: &Path) -> Result<Vec<PathBuf>, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        // Old .m3u files are in Latin-1, whose bytes are the first characters of Unicode.
        Err(error) => error.into_bytes().into_iter().map(char::from).collect(),
    };
    let folder = file.parent().unwrap_or(Path::new(""));
    Ok(text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("http"))
        .map(|line| {
            let path = folder.join(line.strip_prefix("file://").unwrap_or(line));
            fs::canonicalize(&path).unwrap_or(path)
        })
        .collect())
}

pub fn write_m3u<'a>(file: &Path, tracks: impl Iterator<Item = &'a Track>) -> Result<(), String> {
    let mut text = String::from("#EXTM3U\n");
    for track in tracks {
        text += &format!("#EXTINF:{},{} - {}\n{}\n", track.duration.round(), track.artist, track.title, track.path);
    }
    fs::write(file, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &str, title: &str, year: u32, duration: f64) -> Track {
        Track { path: path.into(), title: title.into(), year: Some(year), duration, ..Default::default() }
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("astra-collection-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn rules_filter_sort_and_limit() {
        let tracks = [track("a", "Sun", 1999, 100.0), track("b", "Moon", 2005, 200.0), track("c", "Sunset", 2010, 300.0)];
        let mut collection = Collection::default();
        collection.ratings.insert("c".into(), 4.5);
        let condition = |field, operator, value: &str| Condition { field, operator, value: value.into() };
        let mut rules = Rules {
            conditions: vec![condition(Field::Title, Operator::Contains, "sun")],
            sort: Field::Year,
            descending: true,
            ..Default::default()
        };
        assert_eq!(rules.select(&tracks, &collection), [2, 0]);
        rules.conditions.push(condition(Field::Rating, Operator::AtLeast, "4"));
        assert_eq!(rules.select(&tracks, &collection), [2]);
        rules.any = true;
        rules.conditions.push(condition(Field::Year, Operator::Is, "2005"));
        rules.limit = Some(2);
        assert_eq!(rules.select(&tracks, &collection), [2, 1]);
        let never = Rules { conditions: vec![condition(Field::LastPlayed, Operator::AtMost, "30")], ..Default::default() };
        assert!(never.select(&tracks, &collection).is_empty());
    }

    #[test]
    fn listening_is_counted_and_survives_a_restart() {
        let folder = folder("history");
        let mut collection = Collection::open(&folder);
        collection.listened("a", 10, 5.0).unwrap();
        collection.listened("a", 20, 60.0).unwrap();
        let id = collection.add_playlist(" ", vec!["a".into()], None);
        collection.save().unwrap();
        let again = Collection::open(&folder);
        assert_eq!((again.plays["a"].count, again.plays["a"].last), (1, 20));
        assert_eq!(again.history().len(), 2);
        assert_eq!(again.playlist(id).unwrap().name, "New playlist");
        fs::write(folder.join("collection.json"), "{oops").unwrap();
        assert!(Collection::open(&folder).playlists.is_empty());
        assert!(folder.join("collection.json.broken").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn m3u_files_come_back_as_written() {
        let folder = folder("m3u");
        let song = fs::canonicalize(&folder).unwrap().join("é.flac");
        fs::write(&song, "").unwrap();
        let file = folder.join("list.m3u8");
        write_m3u(&file, [track(song.to_str().unwrap(), "É", 2000, 10.0)].iter()).unwrap();
        assert_eq!(read_m3u(&file).unwrap(), [song.clone()]);
        fs::write(&file, b"#EXTM3U\r\n\xe9.flac\r\n").unwrap();
        assert_eq!(read_m3u(&file).unwrap(), [song]);
        fs::remove_dir_all(folder).unwrap();
    }
}
