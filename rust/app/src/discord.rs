//! "Listening to Astra lite" on the Discord profile (Rich Presence), through the socket that the
//! Discord application opens on this computer. Nothing is sent while it is turned off.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use astra_core::covers;
use astra_core::lyrics::percent_encode;
use serde_json::{json, Value};

use crate::settings::{Discord as Options, DiscordInfo, DiscordLinks, DiscordStatus};

/// The application registered by the author of Astra, which carries its name and its icon.
const CLIENT_ID: &str = "1471059486100815915";
const ICON: &str = "astra-logo";
const HOME: &str = "https://github.com/laksateef/astra-lite";

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// Changes that follow each other closely are sent as one.
const COALESCE: Duration = Duration::from_millis(250);
/// Discord ignores those that send too often.
const GAP: Duration = Duration::from_secs(2);
/// How often Discord is looked for, and a connection checked.
const RETRY: Duration = Duration::from_secs(5);
const CHECK: Duration = Duration::from_secs(15);

/// The playing track, as much as is shown of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// The one to search the cover and the album under.
    pub album_artist: String,
    pub album: String,
    pub codec: String,
    pub bit_depth: Option<u8>,
    pub sample_rate: Option<u32>,
    pub atmos: bool,
    pub duration: f64,
}

pub enum Update {
    Options(Options),
    /// Nothing is loaded when `None`.
    Song(Option<Song>),
    Playing(bool),
    Position(f64),
    /// What the search for a cover found.
    Cover(String, Result<Option<String>, String>),
}

#[derive(Clone)]
pub struct Presence(Sender<Update>);

impl Presence {
    pub fn start() -> Self {
        let (sender, updates) = mpsc::channel();
        let answers = sender.clone();
        std::thread::spawn(move || serve(updates, answers, connect));
        Self(sender)
    }

    pub fn send(&self, update: Update) {
        self.0.send(update).ok();
    }
}

/// What is known of the player.
#[derive(Default)]
struct State {
    options: Options,
    song: Option<Song>,
    playing: bool,
    /// False until something plays: a queue found again at launch is not being listened to.
    heard: bool,
    position: f64,
    paused_since: Option<Instant>,
    /// By artist and album. `None` while searching, and for an album that has no cover.
    covers: HashMap<String, Option<String>>,
}

impl State {
    fn follow(&mut self, update: Update) {
        match update {
            Update::Options(options) => self.options = options,
            Update::Song(song) => {
                if song != self.song {
                    self.paused_since = (!self.playing).then(Instant::now);
                }
                self.heard &= song.is_some();
                self.song = song;
            }
            Update::Playing(playing) => {
                if playing != self.playing {
                    self.paused_since = (!playing).then(Instant::now);
                }
                self.playing = playing;
                self.heard |= playing;
            }
            Update::Position(position) => self.position = position,
            Update::Cover(key, Ok(url)) => {
                self.covers.insert(key, url);
            }
            // Asked again with the next track.
            Update::Cover(key, Err(error)) => {
                eprintln!("[discord] cover: {error}");
                self.covers.remove(&key);
            }
        }
    }

    /// The album whose cover is to be searched for, with its key.
    fn wanted_cover(&self) -> Option<(String, String, String)> {
        let song = self.song.as_ref()?;
        let known = |text: &str, unknown: &str| !text.is_empty() && text != unknown;
        let wanted = self.options.enabled && self.options.cover_art && self.heard;
        if !wanted || !known(&song.album, "Unknown Album") || !known(&song.album_artist, "Unknown Artist") {
            return None;
        }
        let key = format!("{}\n{}", song.album_artist, song.album).to_lowercase();
        (!self.covers.contains_key(&key)).then(|| (key, song.album_artist.clone(), song.album.clone()))
    }

    fn cover(&self) -> Option<&str> {
        let song = self.song.as_ref()?;
        let key = format!("{}\n{}", song.album_artist, song.album).to_lowercase();
        self.options.cover_art.then(|| self.covers.get(&key)?.as_deref()).flatten()
    }

    /// When the pause has lasted long enough to take the activity away.
    fn pause_end(&self) -> Option<Instant> {
        let minutes = u64::from(self.options.pause_minutes);
        self.paused_since.filter(|_| minutes > 0).map(|since| since + Duration::from_secs(minutes * 60))
    }

    /// What Discord should show. `clock` is the time in seconds since 1970.
    fn activity(&self, now: Instant, clock: u64) -> Option<Value> {
        let song = self.song.as_ref().filter(|_| self.options.enabled && self.heard)?;
        if !self.playing && self.pause_end().is_some_and(|end| now >= end) {
            return None;
        }
        let title = field(&song.title)?;
        let options = &self.options;
        let artist = field(&song.artist);
        let mut activity = json!({
            "name": "Astra lite",
            // "Listening to".
            "type": 2,
            "details": title,
            // Which of the two lines stands for the whole in the member list.
            "status_display_type": if options.status == DiscordStatus::Artist && artist.is_some() { 1 } else { 2 },
            "instance": false,
        });
        let state = match (self.playing, &artist) {
            (true, artist) => artist.clone(),
            (false, Some(artist)) => field(&format!("Paused • {artist}")),
            (false, None) => Some("Paused".to_string()),
        };
        if let Some(state) = state {
            activity["state"] = state.into();
            if let Some(url) = link(options.links, &[&song.artist], Page::Artist) {
                activity["state_url"] = url.into();
            }
        }
        if let Some(url) = link(options.links, &[&song.title, &song.artist], Page::Track) {
            activity["details_url"] = url.into();
        }
        if self.playing {
            let start = clock.saturating_sub(self.position.max(0.0) as u64);
            activity["timestamps"] = json!({ "start": start });
            if song.duration >= 1.0 {
                activity["timestamps"]["end"] = (start + song.duration as u64).into();
            }
        }
        let cover = self.cover();
        let mut assets = json!({ "large_image": cover.unwrap_or(ICON) });
        let about = match options.info {
            DiscordInfo::File => quality(song),
            DiscordInfo::Album => song.album.clone(),
        };
        if let Some(about) = field(&about) {
            assets["large_text"] = about.into();
        }
        if let Some(url) = link(options.links, &[&song.album, &song.album_artist], Page::Album) {
            assets["large_url"] = url.into();
        }
        // The icon over a cover; without one, the large picture already is the icon.
        if options.icon && cover.is_some() {
            assets["small_image"] = ICON.into();
            assets["small_text"] = "Astra lite".into();
            assets["small_url"] = HOME.into();
        }
        activity["assets"] = assets;
        Some(activity)
    }
}

/// Discord takes from 2 to 128 characters.
fn field(text: &str) -> Option<String> {
    let text = text.trim();
    match text.chars().count() {
        0 => None,
        1 => Some(format!("{text}\u{200b}")),
        2..=128 => Some(text.to_string()),
        _ => Some(text.chars().take(127).chain(['…']).collect()),
    }
}

/// "FLAC • 24-bit • 96kHz".
fn quality(song: &Song) -> String {
    let codec = if song.atmos { "Atmos JOC".to_string() } else { song.codec.to_uppercase() };
    let depth = song.bit_depth.filter(|bits| *bits > 0).map(|bits| format!("{bits}-bit"));
    let rate = song.sample_rate.filter(|rate| *rate > 0).map(|rate| format!("{}kHz", f64::from(rate) / 1000.0));
    [Some(codec).filter(|codec| !codec.is_empty()), depth, rate].into_iter().flatten().collect::<Vec<_>>().join(" • ")
}

#[derive(Clone, Copy)]
enum Page {
    /// Parts: title, artist.
    Track,
    Artist,
    /// Parts: album, artist.
    Album,
}

fn link(links: DiscordLinks, parts: &[&str], page: Page) -> Option<String> {
    if parts.first()?.is_empty() {
        return None;
    }
    let url = match links {
        DiscordLinks::Off => return None,
        DiscordLinks::YtMusic => format!("https://music.youtube.com/search?q={}", percent_encode(parts.join(" ").trim())),
        DiscordLinks::LastFm => {
            let encoded: Vec<String> = parts.iter().map(|part| percent_encode(part)).collect();
            if encoded.iter().any(String::is_empty) {
                return None;
            }
            match page {
                Page::Track => format!("https://www.last.fm/music/{}/_/{}", encoded[1], encoded[0]),
                Page::Artist => format!("https://www.last.fm/music/{}", encoded[0]),
                Page::Album => format!("https://www.last.fm/music/{}/{}", encoded[1], encoded[0]),
            }
        }
    };
    // Discord refuses longer ones, and a cut one would lead nowhere.
    (url.len() <= 256).then_some(url)
}

/// Whether Discord has to be told again. The start moves by a second with the rounding.
fn differs(shown: &Option<Value>, wanted: &Option<Value>) -> bool {
    let split = |activity: &Option<Value>| {
        let mut rest = activity.clone();
        let times = rest.as_mut().and_then(Value::as_object_mut).and_then(|object| object.remove("timestamps"));
        (rest, times.and_then(|times| times["start"].as_u64()))
    };
    let ((shown, from), (wanted, to)) = (split(shown), split(wanted));
    shown != wanted || from.is_some() != to.is_some() || from.unwrap_or(0).abs_diff(to.unwrap_or(0)) > 2
}

/// One exchange at a time: every message gets one answer.
struct Link<S> {
    stream: S,
    sent: u64,
}

impl<S: Read + Write> Link<S> {
    fn open(stream: S) -> io::Result<Self> {
        let mut link = Self { stream, sent: 0 };
        link.write(HANDSHAKE, &json!({ "v": 1, "client_id": CLIENT_ID }))?;
        link.answer(|op, body| op == FRAME && body["evt"] == "READY")?;
        Ok(link)
    }

    fn write(&mut self, op: u32, body: &Value) -> io::Result<()> {
        let body = body.to_string();
        let mut frame = [op.to_le_bytes(), (body.len() as u32).to_le_bytes()].concat();
        frame.extend_from_slice(body.as_bytes());
        self.stream.write_all(&frame)
    }

    /// Reads until the message that `wanted` recognizes.
    fn answer(&mut self, wanted: impl Fn(u32, &Value) -> bool) -> io::Result<Value> {
        loop {
            let mut head = [0; 8];
            self.stream.read_exact(&mut head)?;
            let op = u32::from_le_bytes(head[..4].try_into().unwrap());
            let length = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
            if length > 1 << 20 {
                return Err(io::Error::other("answer too long"));
            }
            let mut body = vec![0; length];
            self.stream.read_exact(&mut body)?;
            let body: Value = serde_json::from_slice(&body).unwrap_or_default();
            if op == CLOSE {
                return Err(io::Error::other(format!("closed by Discord: {body}")));
            }
            if wanted(op, &body) {
                return Ok(body);
            }
            if op == PING {
                self.write(PONG, &body)?;
            }
        }
    }

    fn show(&mut self, activity: &Option<Value>) -> io::Result<()> {
        self.sent += 1;
        let nonce = self.sent.to_string();
        let args = json!({ "pid": std::process::id(), "activity": activity });
        self.write(FRAME, &json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": nonce }))?;
        let answer = self.answer(|op, body| op == FRAME && body["nonce"] == nonce.as_str())?;
        if answer["evt"] == "ERROR" {
            eprintln!("[discord] {}", answer["data"]);
        }
        Ok(())
    }

    fn check(&mut self) -> io::Result<()> {
        self.write(PING, &json!({}))?;
        self.answer(|op, _| op == PONG).map(drop)
    }
}

/// Discord, its variants and Vesktop, installed normally, as a Flatpak or as a Snap.
#[cfg(unix)]
fn connect() -> Option<std::os::unix::net::UnixStream> {
    use std::path::PathBuf;

    let mut folders: Vec<PathBuf> = Vec::new();
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        folders.push(runtime.clone());
        for sandboxes in ["app", ".flatpak"] {
            let found = std::fs::read_dir(runtime.join(sandboxes)).into_iter().flatten().flatten();
            folders.extend(found.map(|entry| match sandboxes {
                "app" => entry.path(),
                _ => entry.path().join("xdg-run"),
            }));
        }
        folders.extend(["snap.discord", "snap.discord-canary"].map(|snap| runtime.join(snap)));
    }
    folders.push(std::env::temp_dir());
    let names = folders.iter().flat_map(|folder| {
        ["discord-ipc", "vesktop-ipc"].iter().flat_map(move |name| (0..10).map(move |n| folder.join(format!("{name}-{n}"))))
    });
    let stream = names.into_iter().find_map(|path| std::os::unix::net::UnixStream::connect(path).ok())?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(3))).ok()?;
    Some(stream)
}

/// Windows has named pipes, which open like files.
#[cfg(windows)]
fn connect() -> Option<std::fs::File> {
    (0..10).find_map(|n| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok())
}

fn serve<S: Read + Write>(updates: Receiver<Update>, answers: Sender<Update>, connect: impl Fn() -> Option<S>) {
    let mut state = State::default();
    let mut link: Option<Link<S>> = None;
    let mut shown: Option<Value> = None;
    let mut tried: Option<Instant> = None;
    let mut spoke = Instant::now();
    loop {
        // Turned off, the thread sleeps until something changes.
        let first = if state.options.enabled {
            updates.recv_timeout(if link.is_some() { GAP } else { RETRY })
        } else {
            updates.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match first {
            Ok(update) => state.follow(update),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let until = Instant::now() + COALESCE;
        while let Ok(update) = updates.recv_timeout(until.saturating_duration_since(Instant::now())) {
            state.follow(update);
            if Instant::now() >= until {
                break;
            }
        }
        if !state.options.enabled {
            // Discord takes the activity away when the connection closes.
            (link, shown, tried) = (None, None, None);
            continue;
        }
        if let Some((key, artist, album)) = state.wanted_cover() {
            state.covers.insert(key.clone(), None);
            let answers = answers.clone();
            std::thread::spawn(move || answers.send(Update::Cover(key, covers::find(&artist, &album))).ok());
        }
        if link.is_none() {
            if tried.is_some_and(|at| at.elapsed() < RETRY) {
                continue;
            }
            tried = Some(Instant::now());
            link = connect().and_then(|stream| Link::open(stream).map_err(|e| eprintln!("[discord] {e}")).ok());
            (shown, spoke) = (None, Instant::now() - GAP);
        }
        let Some(open) = link.as_mut() else { continue };
        let clock = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let wanted = state.activity(Instant::now(), clock);
        let done = if differs(&shown, &wanted) && spoke.elapsed() >= GAP {
            spoke = Instant::now();
            open.show(&wanted).map(|()| shown = wanted)
        } else if spoke.elapsed() >= CHECK {
            spoke = Instant::now();
            open.check()
        } else {
            Ok(())
        };
        if let Err(error) = done {
            eprintln!("[discord] {error}");
            (link, shown) = (None, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Song {
        Song {
            title: "One More Time".into(),
            artist: "Daft Punk".into(),
            album_artist: "Daft Punk".into(),
            album: "Discovery".into(),
            codec: "flac".into(),
            bit_depth: Some(24),
            sample_rate: Some(44100),
            atmos: false,
            duration: 320.0,
        }
    }

    fn playing() -> State {
        let mut state = State::default();
        state.follow(Update::Options(Options { enabled: true, ..Options::default() }));
        state.follow(Update::Song(Some(song())));
        state.follow(Update::Playing(true));
        state.follow(Update::Position(20.0));
        state
    }

    #[test]
    fn shows_the_playing_track() {
        let activity = playing().activity(Instant::now(), 1000).unwrap();
        assert_eq!(activity["details"], "One More Time");
        assert_eq!(activity["state"], "Daft Punk");
        assert_eq!(activity["timestamps"], json!({ "start": 980, "end": 1300 }));
        assert_eq!(activity["assets"]["large_image"], ICON);
        assert_eq!(activity["assets"]["large_text"], "FLAC • 24-bit • 44.1kHz");
        assert_eq!(activity["details_url"], "https://music.youtube.com/search?q=One%20More%20Time%20Daft%20Punk");
        assert_eq!(activity["assets"].get("small_image"), None);
    }

    #[test]
    fn says_nothing_before_something_plays_nor_when_turned_off() {
        let mut state = State::default();
        state.follow(Update::Options(Options { enabled: true, ..Options::default() }));
        state.follow(Update::Song(Some(song())));
        assert_eq!(state.activity(Instant::now(), 1000), None);
        let mut state = playing();
        state.follow(Update::Options(Options::default()));
        assert_eq!(state.activity(Instant::now(), 1000), None);
        assert_eq!(state.wanted_cover(), None);
    }

    #[test]
    fn a_pause_shows_then_goes_away() {
        let mut state = playing();
        state.follow(Update::Playing(false));
        let paused = state.activity(Instant::now(), 1000).unwrap();
        assert_eq!(paused["state"], "Paused • Daft Punk");
        assert_eq!(paused.get("timestamps"), None);
        assert_eq!(state.activity(Instant::now() + Duration::from_secs(301), 1301), None);
        state.options.pause_minutes = 0;
        assert!(state.activity(Instant::now() + Duration::from_secs(9999), 1301).is_some());
    }

    #[test]
    fn the_found_cover_takes_the_place_of_the_icon() {
        let mut state = playing();
        assert_eq!(state.wanted_cover(), None, "off unless chosen");
        state.options.cover_art = true;
        let (key, artist, album) = state.wanted_cover().unwrap();
        assert_eq!((artist.as_str(), album.as_str()), ("Daft Punk", "Discovery"));
        state.follow(Update::Cover(key, Ok(Some("https://c/500.jpg".into()))));
        assert_eq!(state.wanted_cover(), None);
        let activity = state.activity(Instant::now(), 1000).unwrap();
        assert_eq!(activity["assets"]["large_image"], "https://c/500.jpg");
        assert_eq!(activity["assets"]["small_image"], ICON);
    }

    #[test]
    fn follows_the_choices_of_the_settings() {
        let mut state = playing();
        state.options.status = DiscordStatus::Artist;
        state.options.info = DiscordInfo::Album;
        state.options.links = DiscordLinks::LastFm;
        let activity = state.activity(Instant::now(), 1000).unwrap();
        assert_eq!(activity["status_display_type"], 1);
        assert_eq!(activity["assets"]["large_text"], "Discovery");
        assert_eq!(activity["details_url"], "https://www.last.fm/music/Daft%20Punk/_/One%20More%20Time");
        assert_eq!(activity["assets"]["large_url"], "https://www.last.fm/music/Daft%20Punk/Discovery");
        state.options.links = DiscordLinks::Off;
        assert_eq!(state.activity(Instant::now(), 1000).unwrap().get("details_url"), None);
    }

    #[test]
    fn only_a_seek_or_a_change_is_worth_a_message() {
        let mut state = playing();
        let shown = state.activity(Instant::now(), 1000);
        state.follow(Update::Position(21.0));
        assert!(!differs(&shown, &state.activity(Instant::now(), 1001)));
        state.follow(Update::Position(200.0));
        assert!(differs(&shown, &state.activity(Instant::now(), 1001)));
        assert!(differs(&shown, &None));
    }

    #[test]
    fn fits_the_limits_of_discord() {
        assert_eq!(field("a").unwrap().chars().count(), 2);
        assert_eq!(field(&"é".repeat(300)).unwrap().chars().count(), 128);
        assert_eq!(field("  "), None);
        assert_eq!(link(DiscordLinks::YtMusic, &[&"é".repeat(60)], Page::Artist), None);
    }

    /// Against a socket that answers like Discord.
    #[cfg(unix)]
    #[test]
    fn talks_the_protocol() {
        use std::os::unix::net::UnixStream;

        let (ours, theirs) = UnixStream::pair().unwrap();
        let discord = std::thread::spawn(move || {
            let mut other = Link { stream: theirs, sent: 0 };
            let hello = other.answer(|op, _| op == HANDSHAKE).unwrap();
            assert_eq!(hello["client_id"], CLIENT_ID);
            other.write(FRAME, &json!({ "cmd": "DISPATCH", "evt": "READY" })).unwrap();
            let asked = other.answer(|op, _| op == FRAME).unwrap();
            other.write(PING, &json!({})).unwrap();
            other.answer(|op, _| op == PONG).unwrap();
            other.write(FRAME, &json!({ "cmd": "SET_ACTIVITY", "nonce": asked["nonce"] })).unwrap();
            other.answer(|op, _| op == PING).unwrap();
            other.write(PONG, &json!({})).unwrap();
            asked["args"]["activity"]["details"].clone()
        });
        let mut link = Link::open(ours).unwrap();
        link.show(&playing().activity(Instant::now(), 1000)).unwrap();
        link.check().unwrap();
        assert_eq!(discord.join().unwrap(), "One More Time");
    }
}
