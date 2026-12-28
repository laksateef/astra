//! Address on the web of the cover of an album, for services that cannot be given a picture:
//! iTunes first, then MusicBrainz with the Cover Art Archive.

use serde_json::Value;

use crate::lyrics::{http_get, percent_encode};

/// The text without case nor punctuation, to compare two spellings.
fn key(text: &str) -> String {
    let spaced: String = text.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    spaced.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The album without what shops add to its name: "Deluxe Edition", "- Single"…
fn album_key(text: &str) -> String {
    const ADDED: [&str; 14] = [
        " single", " ep", " super deluxe edition", " deluxe edition", " deluxe version", " deluxe",
        " expanded edition", " bonus track version", " special edition", " anniversary edition",
        " remastered", " remaster", " explicit", " original soundtrack",
    ];
    let mut name = key(text);
    while let Some(shorter) = ADDED.iter().find_map(|end| name.strip_suffix(end)) {
        name = shorter.to_string();
    }
    name
}

/// Whether two spellings of an artist name the same one, alone or among guests.
fn same_artist(found: &str, wanted: &str) -> bool {
    let (found, wanted) = (format!(" {} ", key(found)), format!(" {} ", key(wanted)));
    found.trim() != "" && wanted.trim() != "" && (found.contains(&wanted) || wanted.contains(&found))
}

/// The body of the answer, `None` for something that does not exist.
fn get(url: &str) -> Result<Option<Value>, String> {
    let answer = http_get(url)?;
    match answer["status"].as_u64() {
        Some(200) => serde_json::from_str(answer["body"].as_str().unwrap_or_default()).map(Some).map_err(|e| e.to_string()),
        Some(404) => Ok(None),
        status => Err(format!("the server answered {}", status.unwrap_or_default())),
    }
}

fn from_itunes(answer: &Value, artist: &str, album: &str) -> Option<String> {
    let found = answer["results"].as_array()?.iter().find(|entry| {
        album_key(entry["collectionName"].as_str().unwrap_or_default()) == album_key(album)
            && same_artist(entry["artistName"].as_str().unwrap_or_default(), artist)
    })?;
    let small = found["artworkUrl100"].as_str().filter(|url| url.starts_with("https://"))?;
    Some(small.replace("100x100", "600x600"))
}

/// Releases close enough to be worth asking the Cover Art Archive about.
fn releases<'a>(answer: &'a Value, artist: &str, album: &str) -> Vec<&'a str> {
    let close = |release: &&Value| {
        release["score"].as_u64().unwrap_or(0) >= 90
            && album_key(release["title"].as_str().unwrap_or_default()) == album_key(album)
            && release["artist-credit"].as_array().into_iter().flatten().any(|credit| {
                same_artist(credit["name"].as_str().unwrap_or_default(), artist)
            })
    };
    let all = answer["releases"].as_array().into_iter().flatten();
    all.filter(close).filter_map(|release| release["id"].as_str()).take(3).collect()
}

fn front(answer: &Value) -> Option<String> {
    let image = answer["images"].as_array()?.iter().find(|image| image["front"] == true)?;
    let url = ["500", "large"].iter().find_map(|size| image["thumbnails"][size].as_str()).or(image["image"].as_str())?;
    // The archive still writes some of its addresses without encryption.
    Some(url.replacen("http://", "https://", 1))
}

/// `Ok(None)` when neither knows this album. An error is worth another try later.
pub fn find(artist: &str, album: &str) -> Result<Option<String>, String> {
    let term = percent_encode(&format!("{artist} {album}"));
    let itunes = get(&format!("https://itunes.apple.com/search?term={term}&media=music&entity=album&limit=8"));
    if let Ok(Some(answer)) = &itunes {
        if let Some(url) = from_itunes(answer, artist, album) {
            return Ok(Some(url));
        }
    }
    let quoted = |text: &str| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
    let query = percent_encode(&format!("release:{} AND artist:{}", quoted(album), quoted(artist)));
    let search = get(&format!("https://musicbrainz.org/ws/2/release?query={query}&fmt=json&limit=5"))?;
    for id in search.iter().flat_map(|answer| releases(answer, artist, album)) {
        if let Some(url) = get(&format!("https://coverartarchive.org/release/{id}"))?.as_ref().and_then(front) {
            return Ok(Some(url));
        }
    }
    itunes.map(|_| None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_the_album_of_the_same_artist() {
        let answer = json!({ "results": [
            { "collectionName": "Discovery", "artistName": "Someone Else", "artworkUrl100": "https://a/1/100x100bb.jpg" },
            { "collectionName": "Discovery (Deluxe Edition)", "artistName": "Daft Punk", "artworkUrl100": "https://a/2/100x100bb.jpg" },
        ] });
        assert_eq!(from_itunes(&answer, "daft punk", "Discovery"), Some("https://a/2/600x600bb.jpg".into()));
        assert_eq!(from_itunes(&answer, "Daft Punk", "Homework"), None);
    }

    #[test]
    fn keeps_the_close_releases_and_their_front_cover() {
        let answer = json!({ "releases": [
            { "id": "far", "score": 40, "title": "Discovery", "artist-credit": [{ "name": "Daft Punk" }] },
            { "id": "near", "score": 100, "title": "Discovery", "artist-credit": [{ "name": "Daft Punk" }] },
        ] });
        assert_eq!(releases(&answer, "Daft Punk", "Discovery"), ["near"]);
        let images = json!({ "images": [{ "front": true, "thumbnails": { "500": "http://c/500.jpg" } }] });
        assert_eq!(front(&images), Some("https://c/500.jpg".into()));
    }

    /// Needs the network: `cargo test -p astra-core -- --ignored`.
    #[test]
    #[ignore]
    fn finds_a_known_cover() {
        let url = find("Daft Punk", "Discovery").unwrap().unwrap();
        assert!(url.starts_with("https://"), "{url}");
    }
}
