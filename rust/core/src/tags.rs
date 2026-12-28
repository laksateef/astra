//! Changes the tags of music files.

use std::fs;
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::picture::{Picture, PictureType};
use lofty::tag::{ItemKey, Tag, TagExt};

/// What to write. None leaves a field as it is, an empty text removes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<String>,
    pub track: Option<String>,
    pub disc: Option<String>,
    /// A picture that replaces the front cover.
    pub cover: Option<PathBuf>,
}

fn edit(file: &Path, changes: &Changes) -> Result<(), String> {
    let mut tagged = lofty::read_from_path(file).map_err(|e| e.to_string())?;
    if tagged.primary_tag().is_none() {
        let mut tag = Tag::new(tagged.primary_tag_type());
        // Keep what an older kind of tag already said: readers prefer the new one.
        for item in tagged.first_tag().into_iter().flat_map(|old| old.items()) {
            tag.insert(item.clone());
        }
        tagged.insert_tag(tag);
    }
    let tag = tagged.primary_tag_mut().ok_or("This file cannot hold tags")?;
    for (key, value) in [
        (ItemKey::TrackTitle, &changes.title),
        (ItemKey::TrackArtist, &changes.artist),
        (ItemKey::AlbumTitle, &changes.album),
        (ItemKey::AlbumArtist, &changes.album_artist),
        (ItemKey::Genre, &changes.genre),
        (ItemKey::RecordingDate, &changes.year),
        (ItemKey::TrackNumber, &changes.track),
        (ItemKey::DiscNumber, &changes.disc),
    ] {
        let Some(value) = value.as_deref().map(str::trim) else { continue };
        if key == ItemKey::RecordingDate {
            tag.remove_key(&ItemKey::Year);
        }
        tag.remove_key(&key);
        if !value.is_empty() && !tag.insert_text(key, value.to_string()) {
            return Err("This kind of tag has no such field".into());
        }
    }
    if let Some(cover) = &changes.cover {
        let mut picture = Picture::from_reader(&mut fs::File::open(cover).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{}: {e}", cover.display()))?;
        picture.set_pic_type(PictureType::CoverFront);
        while !tag.pictures().is_empty() {
            tag.remove_picture(0);
        }
        tag.push_picture(picture);
    }
    tag.save_to_path(file, WriteOptions::default()).map_err(|e| e.to_string())
}

/// Works on a copy that then takes the place of the file: a failure leaves it untouched.
pub fn write(file: &Path, changes: &Changes) -> Result<(), String> {
    // Through a link, to the file itself.
    let file = fs::canonicalize(file).map_err(|e| e.to_string())?;
    let name = file.file_name().ok_or("Not a file")?.to_string_lossy();
    // Same extension, by which formats are recognized; the dot hides it from players.
    let copy = file.with_file_name(format!(".astra-{}-{name}", std::process::id()));
    let result = fs::copy(&file, &copy)
        .map_err(|e| e.to_string())
        .and_then(|_| edit(&copy, changes))
        // Open for writing, without which Windows refuses to flush it.
        .and_then(|()| fs::OpenOptions::new().write(true).open(&copy).and_then(|f| f.sync_all()).map_err(|e| e.to_string()))
        .and_then(|()| fs::rename(&copy, &file).map_err(|e| e.to_string()));
    if result.is_err() {
        fs::remove_file(&copy).ok();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::tag::Accessor;

    #[test]
    fn changes_only_what_was_asked() {
        let path = crate::source::tests::write_sine("tags", 8_000, 8_000);
        let text = |value: &str| Some(value.to_string());
        let path = Path::new(&path);
        write(path, &Changes { title: text("Été"), artist: text("A"), year: text("1999"), track: text("3"), ..Default::default() })
            .unwrap();
        write(path, &Changes { artist: text(""), album: text("B"), ..Default::default() }).unwrap();
        let file = lofty::read_from_path(path).unwrap();
        let tag = file.primary_tag().unwrap();
        assert_eq!((tag.title().as_deref(), tag.artist().as_deref(), tag.album().as_deref()), (Some("Été"), None, Some("B")));
        assert_eq!((tag.year(), tag.track()), (Some(1999), Some(3)));
        assert_eq!(crate::source::Source::open(path.to_str().unwrap()).unwrap().duration, 1.0);
        fs::remove_file(path).unwrap();
    }
}
