//! Reads lyrics from files and from the web, and parses the LRC format. The Tauri prototype
//! only uses the reading part: Astra's own service does the rest there (tauri/lyrics.ts).

use std::path::Path;
use std::time::Duration;

use lofty::file::TaggedFileExt;
use lofty::tag::ItemKey;
use serde_json::{json, Map, Value};

const MAX_TEXT_BYTES: u64 = 4 * 1024 * 1024;

/// Text files may come in any encoding: what is not UTF-8 is read approximately.
pub fn read_text(path: &Path) -> Result<String, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_TEXT_BYTES {
        return Err("This file is too large to be a text file".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string())
}

/// Contents of the .lrc and .xlrc files with the same name as the track, by extension.
pub fn sidecar(track: &Path) -> Map<String, Value> {
    let mut found = Map::new();
    let Some(folder) = track.parent() else { return found };
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if path.file_stem() == track.file_stem() && matches!(extension.as_str(), "lrc" | "xlrc") {
            if let Ok(text) = read_text(&path) {
                found.insert(extension, json!(text));
            }
        }
    }
    found
}

/// Lyrics stored in the tags of the track.
pub fn tags(track: &Path) -> Vec<String> {
    let Ok(file) = lofty::read_from_path(track) else { return Vec::new() };
    let is_lyrics = |key: &ItemKey| match key {
        ItemKey::Lyrics => true,
        ItemKey::Unknown(name) => name.eq_ignore_ascii_case("UNSYNCEDLYRICS"),
        _ => false,
    };
    file.tags()
        .iter()
        .flat_map(|tag| tag.items())
        .filter(|item| is_lyrics(item.key()))
        .filter_map(|item| item.value().text().map(String::from))
        .collect()
}

pub fn http_get(url: &str) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .user_agent("Astra/tauri-prototype")
        .tls_config(
            ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build(),
        )
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    let body = response.body_mut().with_config().limit(MAX_TEXT_BYTES).read_to_string().map_err(|e| e.to_string())?;
    Ok(json!({ "status": response.status().as_u16(), "body": body }))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Moment at which the line is sung, in seconds.
    pub at: f64,
    /// Empty during an instrumental break.
    pub text: String,
    /// The same text cut where each word starts, when the times of the words are known.
    pub words: Vec<Word>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub at: f64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lyrics {
    /// Where they come from, as shown to the user.
    pub source: &'static str,
    /// Timed lines; empty when only the plain text is known.
    pub lines: Vec<Line>,
    pub plain: String,
}

/// `mm:ss`, `mm:ss.x`, `mm:ss.xx` or `mm:ss.xxx`, in seconds.
fn timestamp(text: &str) -> Option<f64> {
    let (minutes, seconds) = text.split_once(':')?;
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if !digits(minutes) || !digits(seconds) {
        return None;
    }
    Some(minutes.parse::<u32>().ok()? as f64 * 60.0 + seconds.parse::<f64>().ok()?)
}

/// Cuts a line at its `<mm:ss.xx>` word timings. What comes before the first one has no time.
fn cut_words(text: &str) -> Vec<(Option<f64>, String)> {
    let mut parts = vec![(None, String::new())];
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let (before, tail) = rest.split_at(start);
        parts.last_mut().unwrap().1.push_str(before);
        match tail.find('>').and_then(|end| Some((timestamp(&tail[1..end])?, end))) {
            Some((at, end)) => {
                parts.push((Some(at), String::new()));
                rest = &tail[end + 1..];
            }
            None => {
                parts.last_mut().unwrap().1.push('<');
                rest = &tail[1..];
            }
        }
    }
    parts.last_mut().unwrap().1.push_str(rest);
    parts
}

/// Removes the pronunciations XLRC writes after kanji, as in `歌[うた]う`.
fn without_readings(text: &str) -> String {
    let mut out = String::new();
    let mut in_reading = false;
    for c in text.chars() {
        let after_kanji = out.chars().last().is_some_and(|p| matches!(p, '\u{3400}'..='\u{9fff}' | '々'));
        match c {
            '[' if after_kanji => in_reading = true,
            ']' if in_reading => in_reading = false,
            _ if in_reading => {}
            _ => out.push(c),
        }
    }
    out
}

/// Parses LRC or XLRC text. Text without any timing is kept as plain lyrics.
pub fn parse(text: &str, source: &'static str) -> Option<Lyrics> {
    let mut lines = Vec::new();
    let mut offset = 0.0;
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some((tag, tail)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(at) = timestamp(tag) {
                times.push(at);
            } else if times.is_empty() {
                if let Some(ms) = tag.strip_prefix("offset:").and_then(|v| v.trim().parse::<f64>().ok()) {
                    offset = ms / 1000.0;
                }
                break;
            } else {
                break;
            }
            rest = tail.trim_start();
        }
        // XLRC names the voice of a line.
        if let Some((_, tail)) = rest.strip_prefix("[v:").and_then(|r| r.split_once(']')) {
            rest = tail.trim_start();
        }
        let parts = cut_words(rest);
        let text: String = parts.iter().map(|(_, part)| part.as_str()).collect();
        let text = without_readings(&text).trim().to_string();
        let mut words: Vec<Word> = parts
            .into_iter()
            .filter(|(at, part)| at.is_some() || !part.trim().is_empty())
            .map(|(at, part)| Word { at: at.or(times.first().copied()).unwrap_or(0.0), text: without_readings(&part) })
            .collect();
        // A last time without a word only says when the line ends.
        words.retain(|word| !word.text.trim().is_empty());
        if words.len() < 2 {
            words.clear();
        }
        // The times of the words are those of the first of the repeated lines.
        let first = times.first().copied().unwrap_or(0.0);
        lines.extend(times.into_iter().map(|at| {
            let moved = |word: &Word| Word { at: word.at + at - first, text: word.text.clone() };
            Line { at, text: text.clone(), words: words.iter().map(moved).collect() }
        }));
    }
    for line in &mut lines {
        line.at = (line.at + offset).max(0.0);
        line.words.iter_mut().for_each(|word| word.at = (word.at + offset).max(0.0));
    }
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    let plain = if lines.is_empty() {
        text.trim().to_string()
    } else {
        lines.iter().filter(|l| !l.text.is_empty()).map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
    };
    (!plain.is_empty()).then_some(Lyrics { source, lines, plain })
}

fn time_tag(seconds: f64) -> String {
    let hundredths = (seconds.max(0.0) * 100.0).round() as u64;
    format!("{:02}:{:02}.{:02}", hundredths / 6000, hundredths / 100 % 60, hundredths % 100)
}

/// The lyrics as LRC text, to be edited.
pub fn to_lrc(lyrics: &Lyrics) -> String {
    if lyrics.lines.is_empty() {
        return lyrics.plain.clone();
    }
    let mut text = String::new();
    for line in &lyrics.lines {
        text.push_str(&format!("[{}]", time_tag(line.at)));
        if line.words.is_empty() {
            text.push_str(&line.text);
        }
        for word in &line.words {
            text.push_str(&format!("<{}>{}", time_tag(word.at), word.text));
        }
        text.push('\n');
    }
    text
}

/// Length of the `[…]` tags that start a line.
fn tags_length(line: &str) -> usize {
    let mut length = 0;
    while let Some(end) = line[length..].strip_prefix('[').and_then(|rest| rest.find(']')) {
        length += end + 2;
    }
    length
}

/// Gives the time `at` to the line holding `cursor`. Returns the text, and the next line with words.
pub fn time_line(text: &str, cursor: usize, at: f64) -> (String, usize) {
    let cursor = text.floor_char_boundary(cursor);
    let start = text[..cursor].rfind('\n').map_or(0, |end| end + 1);
    let end = text[start..].find('\n').map_or(text.len(), |length| start + length);
    let line = &text[start..end];
    let timed = format!("{}[{}]{}\n", &text[..start], time_tag(at), &line[tags_length(line)..]);
    let rest = text.get(end + 1..).unwrap_or_default();
    let skipped: usize = rest.split_inclusive('\n').take_while(|line| line.trim().is_empty()).map(str::len).sum();
    let next = (timed.len() + skipped).min(timed.len() + rest.len());
    (timed + rest, next)
}

/// Where each word starts, with the time tag before it when it has one, and where it ends.
fn word_places(text: &str) -> Vec<(usize, usize, usize)> {
    let mut places = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let mut at = start + tags_length(line);
        start += line.len();
        let mut tag = None;
        while at < start {
            let rest = &text[at..start];
            let tag_length = rest.strip_prefix('<').and_then(|r| r.split_once('>')).filter(|(t, _)| timestamp(t).is_some());
            if let Some((time, _)) = tag_length {
                tag = Some(at);
                at += time.len() + 2;
            } else if rest.starts_with(char::is_whitespace) {
                at += rest.chars().next().map_or(1, char::len_utf8);
            } else {
                let mut after = rest.char_indices().skip(1);
                let length = after.find(|(_, c)| c.is_whitespace() || *c == '<').map_or(rest.len(), |(l, _)| l);
                places.push((tag.take().unwrap_or(at), at, at + length));
                at += length;
            }
        }
    }
    places
}

/// Gives the time `at` to the word at `cursor` or after it. Returns the text, and the next word.
pub fn time_word(text: &str, cursor: usize, at: f64) -> (String, usize) {
    let places = word_places(text);
    let Some(index) = places.iter().position(|(_, _, end)| *end > cursor) else { return (text.into(), cursor) };
    let (tag, word, _) = places[index];
    let line = text[..tag].rfind('\n').map_or(0, |end| end + 1);
    let mut timed = text.to_string();
    timed.replace_range(tag..word, &format!("<{}>", time_tag(at)));
    // The line starts with its first word.
    if tags_length(&text[line..]) == 0 {
        timed.insert_str(line, &format!("[{}]", time_tag(at)));
    }
    let next = word_places(&timed).get(index + 1).map_or(timed.len(), |(_, word, _)| *word);
    (timed, next)
}

/// Lyrics kept beside the track or in its tags.
pub fn find_local(track: &Path) -> Option<Lyrics> {
    let beside = sidecar(track);
    let file = |extension: &str| parse(beside.get(extension)?.as_str()?, "File");
    file("xlrc").or_else(|| file("lrc")).or_else(|| {
        tags(track).iter().filter_map(|text| parse(text, "Tags")).max_by_key(|lyrics| lyrics.lines.len())
    })
}

pub struct Query<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub duration: f64,
}

/// Lowercase letters and digits separated by single spaces.
fn match_key(text: &str) -> String {
    let spaced: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn similarity(candidate: &str, target: &str) -> u32 {
    let (a, b) = (match_key(candidate), match_key(target));
    if a.is_empty() || b.is_empty() {
        0
    } else if a == b {
        100
    } else if a.starts_with(&b) || b.starts_with(&a) {
        60
    } else if a.contains(&b) || b.contains(&a) {
        30
    } else {
        0
    }
}

/// How well an LRCLIB search result matches, with Astra's weights; 0 rules it out.
fn score(entry: &Value, query: &Query) -> u32 {
    let text = |key: &str| entry[key].as_str().unwrap_or_default();
    let (title, artist) = (similarity(text("trackName"), query.title), similarity(text("artistName"), query.artist));
    if title == 0 || artist == 0 {
        return 0;
    }
    let gap = entry["duration"].as_f64().map_or(f64::MAX, |d| (d.round() - query.duration.round()).abs());
    let closeness = if gap <= 2.0 { 120 } else if gap <= 5.0 { 80 } else if gap <= 10.0 { 40 } else { 0 };
    title * 5 + artist * 4 + similarity(text("albumName"), query.album) * 2 + closeness
}

fn from_lrclib(entry: &Value) -> Option<Lyrics> {
    let text = |key: &str| entry[key].as_str().and_then(|t| parse(t, "LRCLIB"));
    text("syncedLyrics").or_else(|| text("plainLyrics"))
}

const XLRCDB: &str = "https://boof2015.github.io/xlrcdb";

fn same_name(text: &str) -> String {
    text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where XLRCDB lists the songs of an artist, from its table of names.
fn xlrcdb_artist(aliases: &Value, artist: &str) -> Option<String> {
    let id = aliases["aliases"][same_name(artist)].as_str()?;
    let body = id.strip_prefix("art_").unwrap_or(id);
    Some(format!("index/artists/{}/{}/{id}.json", body.get(..2)?, body.get(2..4)?))
}

fn xlrcdb_song(songs: &Value, query: &Query) -> Option<String> {
    let gap = |song: &Value| (song["length"].as_f64().unwrap_or(f64::MAX) - query.duration.round()).abs();
    let title = same_name(query.title);
    let songs = songs["tracks"].as_array()?.iter();
    let same = songs.filter(|song| gap(song) <= 2.0 && song["title"].as_str().is_some_and(|name| same_name(name) == title));
    same.min_by(|a, b| gap(a).total_cmp(&gap(b)))?["path"].as_str().map(String::from)
}

/// Asks XLRCDB, where lyrics often have the times of the words.
fn find_in_xlrcdb(query: &Query) -> Option<Lyrics> {
    let get = |path: &str| {
        let answer = http_get(&format!("{XLRCDB}/{}", path.trim_start_matches('/'))).ok()?;
        (answer["status"] == 200).then(|| answer["body"].as_str().map(String::from))?
    };
    let table = |path: &str| serde_json::from_str::<Value>(&get(path)?).ok();
    let songs = table(&xlrcdb_artist(&table("index/aliases.json")?, query.artist)?)?;
    parse(&get(&xlrcdb_song(&songs, query)?)?, "XLRCDB")
}

/// Asks XLRCDB, then LRCLIB. `None` when neither has anything.
pub fn find_online(query: &Query) -> Result<Option<Lyrics>, String> {
    match find_in_xlrcdb(query) {
        Some(lyrics) => Ok(Some(lyrics)),
        None => find_in_lrclib(query),
    }
}

/// Asks LRCLIB for the exact track, then for the closest one. `None` when it has nothing.
fn find_in_lrclib(query: &Query) -> Result<Option<Lyrics>, String> {
    let request = |endpoint: &str, parameters: &[(&str, &str)]| -> Result<Option<Value>, String> {
        let encoded: Vec<_> = parameters.iter().map(|(k, v)| format!("{k}={}", percent_encode(v))).collect();
        let answer = http_get(&format!("https://lrclib.net/api/{endpoint}?{}", encoded.join("&")))?;
        match answer["status"].as_u64() {
            Some(200) => serde_json::from_str(answer["body"].as_str().unwrap_or_default()).map(Some).map_err(|e| e.to_string()),
            Some(404) => Ok(None),
            status => Err(format!("LRCLIB answered {}", status.unwrap_or_default())),
        }
    };
    let duration = format!("{}", query.duration.round());
    let mut exact = vec![("track_name", query.title), ("artist_name", query.artist), ("duration", &duration)];
    if !query.album.is_empty() {
        exact.push(("album_name", query.album));
    }
    if let Some(lyrics) = request("get", &exact)?.as_ref().and_then(from_lrclib) {
        return Ok(Some(lyrics));
    }
    let results = request("search", &[("track_name", query.title), ("artist_name", query.artist)])?;
    let candidates = results.as_ref().and_then(Value::as_array).into_iter().flatten();
    let best = candidates.map(|entry| (score(entry, query), entry)).filter(|(s, _)| *s > 0).max_by_key(|(s, _)| *s);
    Ok(best.and_then(|(_, entry)| from_lrclib(entry)))
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timed_lines() {
        let text = "[ar:Someone]\n[offset:500]\n[00:10.00][00:20.5]Chorus\n[00:01]<00:01.0>One <00:02.0>two\n[00:15.00]\n[>en]ignored";
        let lyrics = parse(text, "File").unwrap();
        let lines: Vec<_> = lyrics.lines.iter().map(|l| (l.at, l.text.as_str())).collect();
        assert_eq!(lines, [(1.5, "One two"), (10.5, "Chorus"), (15.5, ""), (21.0, "Chorus")]);
        assert_eq!(parse("[00:12.40]私[わたし]が歌[うた]う", "File").unwrap().lines[0].text, "私が歌う");
    }

    #[test]
    fn keeps_the_times_of_words() {
        let line = |text: &str| parse(text, "File").unwrap().lines.remove(0);
        let sung = line("[00:01.00][v:A]<00:01.00>Hello <00:01.50>big <00:02.00>world<00:03.00>");
        assert_eq!(sung.text, "Hello big world");
        let words: Vec<_> = sung.words.iter().map(|w| (w.at, w.text.as_str())).collect();
        assert_eq!(words, [(1.0, "Hello "), (1.5, "big "), (2.0, "world")]);
        assert!(line("[00:01.00]Hello").words.is_empty());
        let again = parse("[00:01.00][00:11.00]<00:01.00>La <00:02.00>la", "File").unwrap();
        assert_eq!(again.lines[1].words[1].at, 12.0);
        assert_eq!(to_lrc(&again), "[00:01.00]<00:01.00>La <00:02.00>la\n[00:11.00]<00:11.00>La <00:12.00>la\n");
    }

    #[test]
    fn times_lines_then_words() {
        let (text, next) = time_line("One two\n\nÉté là", 3, 61.239);
        assert_eq!((text.as_str(), &text[next..]), ("[01:01.24]One two\n\nÉté là", "Été là"));
        let (text, next) = time_line(&text, next, 65.0);
        assert_eq!((text.as_str(), next), ("[01:01.24]One two\n\n[01:05.00]Été là\n", text.len()));
        assert_eq!(time_line(&text, 0, 60.0).0, text.replace("01:01.24", "01:00.00"));

        let (text, next) = time_word("Été là\nfin", 0, 1.0);
        assert_eq!((text.as_str(), &text[next..]), ("[00:01.00]<00:01.00>Été là\nfin", "là\nfin"));
        let (text, next) = time_word(&text, next, 1.5);
        assert_eq!((text.as_str(), &text[next..]), ("[00:01.00]<00:01.00>Été <00:01.50>là\nfin", "fin"));
        assert_eq!(time_word(&text, 22, 1.2).0, text.replace("<00:01.00>", "<00:01.20>"));
        assert_eq!(time_word("one", 3, 1.0), ("one".into(), 3));
    }

    #[test]
    fn finds_songs_in_xlrcdb() {
        let aliases = json!({ "aliases": { "daft punk": "art_abcd12" } });
        assert_eq!(xlrcdb_artist(&aliases, "Daft  Punk").unwrap(), "index/artists/ab/cd/art_abcd12.json");
        assert!(xlrcdb_artist(&aliases, "Someone").is_none());
        let songs = json!({ "tracks": [
            { "title": "Get Lucky", "length": 369, "path": "long.xlrc" },
            { "title": "Get lucky", "length": 248, "path": "short.xlrc" },
        ] });
        let query = Query { title: "Get Lucky", artist: "Daft Punk", album: "", duration: 249.2 };
        assert_eq!(xlrcdb_song(&songs, &query).unwrap(), "short.xlrc");
    }

    #[test]
    fn keeps_untimed_text() {
        let lyrics = parse("Hello <3\n[Chorus] la la", "Tags").unwrap();
        assert!(lyrics.lines.is_empty());
        assert_eq!(lyrics.plain, "Hello <3\n[Chorus] la la");
        assert!(parse("  \n", "Tags").is_none());
    }

    #[test]
    fn prefers_the_closest_search_result() {
        let query = Query { title: "Get Lucky", artist: "Daft Punk", album: "", duration: 249.0 };
        let entry = |title: &str, duration: f64| json!({ "trackName": title, "artistName": "Daft Punk", "duration": duration });
        assert!(score(&entry("Get Lucky", 248.0), &query) > score(&entry("Get Lucky (Remix)", 500.0), &query));
        assert_eq!(score(&entry("One More Time", 249.0), &query), 0);
    }

    #[test]
    fn finds_lyrics_beside_the_track() {
        let folder = std::env::temp_dir().join(format!("astra-lyrics-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Song.LRC"), "\u{feff}[00:01.00]Hello").unwrap();
        std::fs::write(folder.join("Song 2.lrc"), "other").unwrap();
        let found = sidecar(&folder.join("Song.flac"));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(Value::Object(found), json!({ "lrc": "[00:01.00]Hello" }));
    }
}
