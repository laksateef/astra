//! Minimal in-memory library: folder scan, albums, artists, genres and artwork.
//! Persisted as one JSON file; it does not read or write Astra's SQLite library.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use karbon_audio::decoder::SampleFormat;
use karbon_audio::tags::{load_picture, TagKey};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{Accessor, ItemKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const EXTENSIONS: &[&str] = &["flac", "mp3", "m4a", "aac", "ogg", "oga", "opus", "wav", "aif", "aiff", "wma", "ape", "wv"];
const UNKNOWN_ARTIST: &str = "Unknown Artist";
const UNKNOWN_ALBUM: &str = "Unknown Album";

/// Field names match the DbTrack type of the React interface.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Track {
    pub id: usize,
    pub path: String,
    pub album_identity_key: String,
    pub is_new: bool,
    pub title: String,
    pub artist: String,
    pub artist_names: Vec<String>,
    pub album: String,
    pub album_artist: Option<String>,
    pub album_artist_names: Vec<String>,
    pub duration: f64,
    pub track_number: Option<u32>,
    pub track_total: Option<u32>,
    pub disc_number: Option<u32>,
    pub disc_total: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub genres: Vec<String>,
    pub artwork_hash: Option<String>,
    pub base_artwork_hash: Option<String>,
    pub format: String,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub bitrate: Option<u32>,
    pub channels: Option<u8>,
    pub codec: Option<String>,
    pub codec_profile: Option<String>,
    pub is_atmos_joc: Option<u8>,
    pub is_iamf: Option<u8>,
    pub replaygain_track_gain_db: Option<f64>,
    pub replaygain_album_gain_db: Option<f64>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub source_track_id: Option<String>,
    pub source_path: Option<String>,
    pub is_available: u8,
    pub availability_reason: Option<String>,
    pub file_created_at: Option<u64>,
    pub play_count: u32,
    pub last_played_at: Option<u64>,
    pub added_at: u64,
    pub modified_at: u64,
}

#[derive(Clone, Default, Deserialize)]
struct Saved {
    folders: Vec<String>,
    tracks: Vec<Track>,
}

/// The same without the guests.
#[derive(Serialize)]
struct Kept<'a> {
    folders: &'a [String],
    tracks: &'a [Track],
}

#[derive(Clone)]
pub struct Library {
    file: PathBuf,
    art_dir: PathBuf,
    saved: Saved,
    /// How many of the last tracks were opened from elsewhere: they can be played until Astra
    /// closes, without joining the library.
    guests: usize,
}

fn gain_db(text: Option<&str>) -> Option<f64> {
    text?.trim().trim_end_matches(|c: char| c.is_alphabetic() || c == ' ').parse().ok()
}

/// What a file says about itself.
#[derive(Default)]
struct About {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    album_artist: Option<String>,
    genre: Option<String>,
    track_number: Option<u32>,
    track_total: Option<u32>,
    disc_number: Option<u32>,
    disc_total: Option<u32>,
    year: Option<u32>,
    track_gain_db: Option<f64>,
    album_gain_db: Option<f64>,
    picture: Option<Vec<u8>>,
    duration: f64,
    sample_rate: Option<u32>,
    bit_depth: Option<u8>,
    /// Bits per second.
    bitrate: Option<u32>,
    channels: Option<u8>,
}

/// Without spaces around, nor the marks left by a text read with the wrong encoding.
fn clean(text: &str) -> Option<String> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0' || c == '\u{feff}');
    text.contains(|c| c != char::REPLACEMENT_CHARACTER).then(|| text.to_string())
}

fn read_with_lofty(path: &Path) -> Result<About, String> {
    let file = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let properties = file.properties();
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let text = |key: ItemKey| tag.and_then(|t| t.get_string(&key)).and_then(clean);
    Ok(About {
        title: text(ItemKey::TrackTitle),
        artist: text(ItemKey::TrackArtist),
        album: text(ItemKey::AlbumTitle),
        album_artist: text(ItemKey::AlbumArtist),
        genre: text(ItemKey::Genre),
        track_number: tag.and_then(|t| t.track()),
        track_total: tag.and_then(|t| t.track_total()),
        disc_number: tag.and_then(|t| t.disk()),
        disc_total: tag.and_then(|t| t.disk_total()),
        year: tag.and_then(|t| t.year()),
        track_gain_db: gain_db(text(ItemKey::ReplayGainTrackGain).as_deref()),
        album_gain_db: gain_db(text(ItemKey::ReplayGainAlbumGain).as_deref()),
        picture: tag.and_then(|t| t.pictures().first()).map(|picture| picture.data().to_vec()),
        duration: properties.duration().as_secs_f64(),
        sample_rate: properties.sample_rate(),
        bit_depth: properties.bit_depth(),
        bitrate: properties.audio_bitrate().map(|kbps| kbps * 1000),
        channels: properties.channels(),
    })
}

fn read_with_karbon(path: &Path) -> Result<About, String> {
    let read = karbon_audio::metadata::read_metadata(path).map_err(|e| e.to_string())?;
    let (tags, properties) = (&read.tags, &read.properties);
    let text = |key: TagKey| tags.get(&key).and_then(clean);
    let picture = tags.front_cover();
    let duration = properties.duration().map_or(0.0, |duration| duration.as_secs_f64());
    Ok(About {
        title: text(TagKey::Title),
        artist: text(TagKey::Artist),
        album: text(TagKey::Album),
        album_artist: text(TagKey::AlbumArtist),
        genre: text(TagKey::Genre),
        track_number: tags.track_number(),
        track_total: tags.track_total(),
        disc_number: tags.disc_number(),
        disc_total: tags.disc_total(),
        year: tags.year().and_then(|year| u32::try_from(year).ok()).filter(|year| *year > 0),
        track_gain_db: gain_db(text(TagKey::ReplayGainTrackGain).as_deref()),
        album_gain_db: gain_db(text(TagKey::ReplayGainAlbumGain).as_deref()),
        picture: picture.and_then(|picture| load_picture(&mut fs::File::open(path).ok()?, picture).ok()),
        duration,
        sample_rate: Some(properties.sample_rate),
        bit_depth: match properties.sample_format {
            SampleFormat::Int { bits } => Some(bits),
            _ => None,
        },
        bitrate: (duration > 0.0).then(|| (properties.file_size as f64 * 8.0 / duration) as u32),
        channels: u8::try_from(properties.channels).ok(),
    })
}

fn mtime_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

impl Library {
    pub fn open(data_dir: &Path, cache_dir: &Path) -> Self {
        let file = data_dir.join("library.json");
        let saved = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { file, art_dir: cache_dir.join("artwork"), saved, guests: 0 }
    }

    fn save(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec(&Kept { folders: &self.saved.folders, tracks: self.listed() }).map_err(|e| e.to_string())?;
        fs::create_dir_all(self.file.parent().unwrap()).map_err(|e| e.to_string())?;
        // Write beside the file, then swap: an interrupted save keeps the old library.
        let partial = self.file.with_extension("json.tmp");
        fs::write(&partial, bytes)
            .and_then(|()| fs::rename(&partial, &self.file))
            .map_err(|e| e.to_string())
    }

    fn store_artwork(&self, bytes: &[u8]) -> Option<String> {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let hash = format!("{:016x}", hasher.finish());
        let path = self.art_dir.join(&hash);
        if !path.exists() {
            fs::create_dir_all(&self.art_dir).ok()?;
            fs::write(path, bytes).ok()?;
        }
        Some(hash)
    }

    pub fn read_track(&self, path: &Path) -> Result<Track, String> {
        // Lofty gives up on a file whose tags break the rules, and does not know WMA.
        let about = read_with_lofty(path).or_else(|error| read_with_karbon(path).map_err(|_| error))?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let artist = about.artist.unwrap_or_else(|| UNKNOWN_ARTIST.into());
        let album = about.album.unwrap_or_else(|| UNKNOWN_ALBUM.into());
        let (album_artist, genre) = (about.album_artist, about.genre);
        let format = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let artwork = about.picture.and_then(|picture| self.store_artwork(&picture)).or_else(|| {
            let folder = path.parent()?;
            ["cover.jpg", "cover.png", "folder.jpg"]
                .iter()
                .find_map(|name| fs::read(folder.join(name)).ok())
                .and_then(|bytes| self.store_artwork(&bytes))
        });
        let modified = mtime_ms(path);

        Ok(Track {
            id: 0,
            path: path.to_string_lossy().into_owned(),
            album_identity_key: format!(
                "{}\u{1f}{}",
                album.to_lowercase(),
                album_artist.as_ref().unwrap_or(&artist).to_lowercase()
            ),
            is_new: false,
            title: about.title.unwrap_or(stem),
            artist_names: vec![artist.clone()],
            artist,
            album,
            album_artist_names: album_artist.iter().cloned().collect(),
            album_artist,
            duration: about.duration,
            track_number: about.track_number,
            track_total: about.track_total,
            disc_number: about.disc_number,
            disc_total: about.disc_total,
            year: about.year,
            genres: genre.iter().cloned().collect(),
            genre,
            base_artwork_hash: artwork.clone(),
            artwork_hash: artwork,
            codec: Some(format.clone()),
            format,
            sample_rate: about.sample_rate,
            bit_depth: about.bit_depth,
            bitrate: about.bitrate,
            channels: about.channels,
            codec_profile: None,
            is_atmos_joc: None,
            is_iamf: None,
            replaygain_track_gain_db: about.track_gain_db,
            replaygain_album_gain_db: about.album_gain_db,
            bpm: None,
            musical_key: None,
            source_type: "local".into(),
            source_id: None,
            source_track_id: None,
            source_path: None,
            is_available: 1,
            availability_reason: None,
            file_created_at: None,
            play_count: 0,
            last_played_at: None,
            added_at: modified,
            modified_at: modified,
        })
    }

    pub fn add_folder(&mut self, folder: &str) -> Result<Value, String> {
        if !Path::new(folder).is_dir() {
            return Err(format!("Not a folder: {folder}"));
        }
        if !self.saved.folders.iter().any(|known| known == folder) {
            self.saved.folders.push(folder.to_string());
        }
        self.rescan()
    }

    pub fn remove_folder(&mut self, folder: &str) -> Result<(), String> {
        self.saved.folders.retain(|known| known != folder);
        let folders = self.saved.folders.clone();
        self.saved.tracks.retain(|track| folders.iter().any(|f| Path::new(&track.path).starts_with(f)));
        self.save()
    }

    /// Reads again files whose tags changed.
    pub fn reread(&mut self, paths: &[String]) -> Result<(), String> {
        for place in 0..self.saved.tracks.len() {
            let old = &self.saved.tracks[place];
            if paths.contains(&old.path) {
                let mut track = self.read_track(Path::new(&old.path))?;
                track.added_at = old.added_at;
                self.saved.tracks[place] = track;
            }
        }
        self.arrange();
        self.save()
    }

    fn arrange(&mut self) {
        self.saved.tracks.sort_by_cached_key(|t| {
            (t.artist.to_lowercase(), t.album.to_lowercase(), t.disc_number, t.track_number, t.path.clone())
        });
        for (index, track) in self.saved.tracks.iter_mut().enumerate() {
            track.id = index + 1;
        }
    }

    pub fn rescan(&mut self) -> Result<Value, String> {
        let mut known: BTreeMap<String, Track> =
            std::mem::take(&mut self.saved.tracks).into_iter().map(|t| (t.path.clone(), t)).collect();
        let (mut tracks, mut seen) = (Vec::new(), HashSet::new());
        let (mut added, mut updated, mut errors) = (0, 0, 0);
        for folder in &self.saved.folders {
            for entry in walkdir::WalkDir::new(folder).into_iter().flatten() {
                let path = entry.path();
                let key = path.to_string_lossy().into_owned();
                if !entry.file_type().is_file() || !is_audio(path) || !seen.insert(key.clone()) {
                    continue;
                }
                let previous = known.remove(&key);
                let first_seen = previous.as_ref().map(|t| t.added_at);
                let existed = previous.is_some();
                if let Some(track) = previous.filter(|t| t.modified_at == mtime_ms(path)) {
                    tracks.push(track);
                    continue;
                }
                match self.read_track(path) {
                    Ok(mut track) => {
                        track.added_at = first_seen.unwrap_or(track.added_at);
                        if existed { updated += 1 } else { added += 1 }
                        tracks.push(track);
                    }
                    Err(error) => {
                        eprintln!("[library] {key}: {error}");
                        errors += 1;
                    }
                }
            }
        }
        self.saved.tracks = tracks;
        self.arrange();
        self.save()?;
        Ok(json!({ "success": true, "added": added, "updated": updated, "errors": errors, "removed": known.len() }))
    }

    /// The tracks of the library, then the guests.
    pub fn tracks(&self) -> &[Track] {
        &self.saved.tracks
    }

    /// The tracks of the library alone.
    pub fn listed(&self) -> &[Track] {
        &self.saved.tracks[..self.saved.tracks.len() - self.guests]
    }

    pub fn guests(&self) -> &[Track] {
        &self.saved.tracks[self.saved.tracks.len() - self.guests..]
    }

    /// Adds tracks that are not saved. The places of the others stay the same.
    pub fn welcome(&mut self, tracks: impl IntoIterator<Item = Track>) {
        for track in tracks {
            if !self.saved.tracks.iter().any(|known| known.path == track.path) {
                self.saved.tracks.push(track);
                self.guests += 1;
            }
        }
    }

    pub fn folder_paths(&self) -> impl Iterator<Item = &str> {
        self.saved.folders.iter().map(String::as_str)
    }

    pub fn folders(&self) -> Value {
        self.saved
            .folders
            .iter()
            .enumerate()
            .map(|(index, path)| json!({ "id": index + 1, "path": path, "added_at": 0, "hidden": 0 }))
            .collect()
    }

    fn grouped<'a>(&'a self, key: impl Fn(&'a Track) -> Option<&'a str>) -> BTreeMap<&'a str, Vec<&'a Track>> {
        let mut groups: BTreeMap<&str, Vec<&Track>> = BTreeMap::new();
        for track in self.listed() {
            if let Some(name) = key(track) {
                groups.entry(name).or_default().push(track);
            }
        }
        groups
    }

    pub fn albums(&self) -> Value {
        self.grouped(|t| Some(&t.album_identity_key))
            .into_iter()
            .map(|(key, tracks)| {
                let first = tracks[0];
                let artist = first.album_artist.as_ref().unwrap_or(&first.artist);
                json!({
                    "identity_key": key, "album": first.album, "artist": artist, "primary_artist": artist,
                    "year": first.year, "artwork_hash": tracks.iter().find_map(|t| t.artwork_hash.as_ref()),
                    "track_count": tracks.len(), "is_new": false
                })
            })
            .collect()
    }

    pub fn artists(&self) -> Value {
        self.grouped(|t| Some(&t.artist))
            .into_iter()
            .map(|(artist, tracks)| {
                let artwork = tracks.iter().find_map(|t| t.artwork_hash.as_ref());
                json!({
                    "artist": artist, "track_count": tracks.len(), "primary_track_count": tracks.len(),
                    "album_count": count_albums(&tracks), "artwork_hash": artwork,
                    "artwork_source": artwork.map(|_| "track")
                })
            })
            .collect()
    }

    pub fn genres(&self) -> Value {
        self.grouped(|t| t.genre.as_deref())
            .into_iter()
            .map(|(genre, tracks)| {
                json!({
                    "genre": genre, "track_count": tracks.len(), "album_count": count_albums(&tracks),
                    "artwork_hash": tracks.iter().find_map(|t| t.artwork_hash.as_ref())
                })
            })
            .collect()
    }

    /// Artwork bytes and their MIME type, shrunk to `max_edge` pixels when given.
    pub fn artwork(&self, hash: &str, max_edge: Option<u32>) -> Option<(Vec<u8>, &'static str)> {
        if hash.is_empty() || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let original = self.art_dir.join(hash);
        let bytes = match max_edge {
            None => fs::read(original).ok()?,
            Some(edge) => {
                let cached = self.art_dir.join(format!("{hash}-{edge}.jpg"));
                match fs::read(&cached) {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        let picture = image::load_from_memory(&fs::read(original).ok()?).ok()?;
                        let mut out = Cursor::new(Vec::new());
                        picture.thumbnail(edge, edge).to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
                        fs::write(cached, out.get_ref()).ok();
                        out.into_inner()
                    }
                }
            }
        };
        let mime = match image::guess_format(&bytes) {
            Ok(format) => format.to_mime_type(),
            Err(_) => "image/jpeg",
        };
        Some((bytes, mime))
    }
}

fn count_albums(tracks: &[&Track]) -> usize {
    tracks.iter().map(|t| &t.album_identity_key).collect::<HashSet<_>>().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_tracks_with_broken_tags() {
        let folder = std::env::temp_dir().join(format!("astra-broken-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let frame = |id: &str, text: &[u8]| {
            [id.as_bytes(), &(text.len() as u32 + 1).to_be_bytes(), &[0, 0, 3], text].concat()
        };
        let tags = [frame("TIT2", b"Good title"), frame("TDRC", b"20O5?")].concat();
        // Silent frames of 128 kbit/s at 44.1 kHz.
        let sound = [&[0xff, 0xfb, 0x90, 0x00][..], &[0; 413]].concat().repeat(40);
        let mp3 = [b"ID3\x04\0\0\0\0\0".as_slice(), &[tags.len() as u8], &tags, &sound].concat();
        fs::write(folder.join("broken.mp3"), mp3).unwrap();
        let library = Library::open(&folder, &folder);
        let track = library.read_track(&folder.join("broken.mp3"));
        fs::remove_dir_all(&folder).unwrap();
        let track = track.unwrap();
        assert_eq!((track.title.as_str(), track.artist.as_str(), track.year), ("Good title", UNKNOWN_ARTIST, None));
        assert!((track.duration - 1.04).abs() < 0.1);
    }

    #[test]
    fn guests_are_not_saved() {
        let file = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/test.wma"));
        let data = std::env::temp_dir().join(format!("astra-guests-{}", std::process::id()));
        let mut library = Library::open(&data, &data);
        let guest = library.read_track(file).unwrap();
        library.welcome([guest.clone(), guest]);
        assert_eq!((library.tracks().len(), library.listed().len(), library.guests().len()), (1, 0, 1));
        library.save().unwrap();
        let saved = Library::open(&data, &data).tracks().len();
        fs::remove_dir_all(&data).unwrap();
        assert_eq!(saved, 0);
    }

    #[test]
    fn reads_wma() {
        let file = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/test.wma"));
        let data = std::env::temp_dir().join("astra-no-library");
        let track = Library::open(&data, &data).read_track(file).unwrap();
        assert_eq!((track.title.as_str(), track.artist.as_str(), track.format.as_str()), ("Été", "Test", "wma"));
        let mut source = crate::source::Source::open(&track.path).unwrap();
        let mut samples = Vec::new();
        while source.read(&mut samples).unwrap() {}
        let whole = samples.len();
        assert!(whole / 2 >= 44_100 / 2 && samples.iter().any(|sample| sample.abs() > 0.05));
        source.seek(0.25).unwrap();
        samples.clear();
        while source.read(&mut samples).unwrap() {}
        assert_eq!(samples.len(), whole - 11_025 * 2);
    }
}
