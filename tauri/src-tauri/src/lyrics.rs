//! Reads lyrics from files and from the web. Choosing and parsing them is Astra's own code,
//! which runs in the interface (tauri/lyrics.ts).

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

#[cfg(test)]
mod tests {
    use super::*;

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
