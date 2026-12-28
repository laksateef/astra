//! The lyrics of the playing track.

use super::*;
use crate::{LyricLine, Words};

impl App {
    pub(super) fn look_for_lyrics(&self) {
        let current = self.queue.borrow().current();
        self.lyrics_of.set(current);
        self.show_lyrics(None, if current.is_some() { "Looking for lyrics…" } else { "Nothing playing" });
        let library = self.library.borrow();
        let Some(track) = current.and_then(|id| library.tracks().get(id as usize)).cloned() else { return };
        let online = self.settings.borrow().online_lyrics;
        std::thread::spawn(move || {
            let found = match lyrics::find_local(std::path::Path::new(&track.path)) {
                Some(lyrics) => Ok(Some(lyrics)),
                None if online => lyrics::find_online(&lyrics::Query {
                    title: &track.title,
                    artist: &track.artist,
                    album: &track.album,
                    duration: track.duration,
                }),
                None => Ok(None),
            };
            on_ui(move |app| {
                if app.current_path().as_ref() != Some(&track.path) {
                    return;
                }
                match found {
                    Ok(Some(lyrics)) => app.show_lyrics(Some(lyrics), ""),
                    Ok(None) if online => app.show_lyrics(None, "No lyrics found for this track."),
                    Ok(None) => app.show_lyrics(
                        None,
                        "No lyrics in this file. Online lookup can be enabled in the settings.",
                    ),
                    Err(error) => app.show_lyrics(None, &format!("Lyrics could not be fetched: {error}")),
                }
            });
        });
    }

    /// Applies `change` to the lyrics page and to their own window.
    fn show_words(&self, change: impl Fn(&Words)) {
        change(&self.window.global::<Words>());
        if let Some(window) = self.lyrics_window.borrow().as_ref() {
            change(&window.global::<Words>());
        }
    }

    /// Text files beside the music are found by themselves; this one copies its choice there.
    fn import_lyrics(&self) {
        let Some(track) = self.current_path() else { return };
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new().set_title("Import lyrics").add_filter("Lyrics", &["lrc", "xlrc", "txt"]);
            let Some(file) = dialog.pick_file() else { return };
            let kind = file.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            let beside = std::path::Path::new(&track).with_extension(kind);
            // Lyrics already there are not to be lost.
            let result = if beside.exists() && beside != file {
                Err(format!("{} already exists", beside.display()))
            } else if beside == file {
                Ok(())
            } else {
                std::fs::copy(&file, &beside).map(drop).map_err(|e| e.to_string())
            };
            on_ui(move |app| match result {
                Ok(()) => app.look_for_lyrics(),
                Err(error) => app.notice(&format!("Lyrics not imported: {error}")),
            });
        });
    }

    fn lyrics_offset(&self) -> f64 {
        self.current_path().and_then(|path| self.collection.borrow().lyrics_offsets.get(&path).copied()).unwrap_or(0.0)
    }

    fn shift_lyrics(&self, seconds: f64) {
        let Some(path) = self.current_path() else { return };
        let offset = ((self.lyrics_offset() + seconds) * 10.0).round() / 10.0;
        {
            let offsets = &mut self.collection.borrow_mut().lyrics_offsets;
            if offset == 0.0 {
                offsets.remove(&path);
            } else {
                offsets.insert(path, offset);
            }
        }
        self.collection_changed.set(true);
        self.show_words(|words| words.set_offset(offset as f32));
        self.follow_lyrics(self.playback.position.get());
    }

    fn show_lyrics(&self, lyrics: Option<Lyrics>, message: &str) {
        let lines: Vec<LyricLine> = lyrics
            .iter()
            .flat_map(|l| &l.lines)
            .map(|line| LyricLine { text: line.text.as_str().into(), at: line.at as f32 })
            .collect();
        let lines = ModelRc::new(VecModel::from(lines));
        let plain: SharedString = lyrics.as_ref().map(|l| l.plain.as_str().into()).unwrap_or_default();
        let source = |l: &Lyrics| format!("{} · {}", l.source, if l.lines.is_empty() { "Not synced" } else { "Synced" });
        let source: SharedString = lyrics.as_ref().map(|l| source(l).into()).unwrap_or_default();
        let offset = self.lyrics_offset() as f32;
        self.show_words(|words| {
            words.set_plain(plain.clone());
            words.set_source(source.clone());
            words.set_message(message.into());
            words.set_offset(offset);
            words.set_current(-1);
            words.set_sung(0);
            words.set_words(ModelRc::default());
            words.set_lines(lines.clone());
        });
        *self.lyrics.borrow_mut() = lyrics;
        self.follow_lyrics(self.playback.position.get());
    }

    pub(super) fn follow_lyrics(&self, seconds: f64) {
        let lyrics = self.lyrics.borrow();
        let Some(lyrics) = lyrics.as_ref() else { return };
        // A little early, so that a line is lit when its first word is heard.
        let heard = seconds + 0.1 - f64::from(self.window.global::<Words>().get_offset());
        let current = lyrics.lines.partition_point(|line| line.at <= heard) as i32 - 1;
        let words = lyrics.lines.get(current.max(0) as usize).filter(|_| current >= 0).map_or(&[][..], |line| &line.words);
        let sung = words.partition_point(|word| word.at <= heard) as i32;
        let moved = self.window.global::<Words>().get_current() != current;
        let texts = moved.then(|| words.iter().map(|word| word.text.as_str().into()).collect::<Vec<SharedString>>());
        let texts = texts.map(|texts| ModelRc::new(VecModel::from(texts)));
        self.show_words(|page| {
            if let Some(texts) = &texts {
                page.set_words(texts.clone());
                page.set_current(current);
            }
            if page.get_sung() != sung {
                page.set_sung(sung);
            }
        });
    }

    pub(super) fn connect_words(self: &Rc<Self>) {
        let words = self.window.global::<Words>();
        on!(self, words, on_refresh, |app| app.look_for_lyrics());
        on!(self, words, on_import, |app| app.import_lyrics());
        on!(self, words, on_shift, |app, seconds| app.shift_lyrics(f64::from(seconds)));
    }
}
