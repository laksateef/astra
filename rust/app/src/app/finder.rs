//! The quick search: one field over the tracks, the groups and the playlists.

use super::*;
use crate::{Finder, Found};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    /// The album or the artist of this track.
    Group(Tab, u32),
    List(List),
    Track(u32),
}

/// The best names holding every word: those starting with the search, then the shortest.
fn best<T>(names: impl Iterator<Item = (String, T)>, search: &str, most: usize) -> Vec<T> {
    let words: Vec<&str> = search.split_whitespace().collect();
    let mut found: Vec<(bool, usize, T)> = names
        .filter(|(name, _)| words.iter().all(|word| name.contains(word)))
        .map(|(name, what)| (!name.starts_with(search), name.len(), what))
        .collect();
    found.sort_by_key(|(inside, length, _)| (*inside, *length));
    found.into_iter().take(most).map(|(_, _, what)| what).collect()
}

fn find(library: &Library, collection: &Collection, search: &str) -> Vec<Choice> {
    let search = search.trim().to_lowercase();
    if search.is_empty() {
        return Vec::new();
    }
    // One track stands for its artist or album.
    let mut artists: HashMap<&str, u32> = HashMap::new();
    let mut albums: HashMap<&str, u32> = HashMap::new();
    for (id, track) in library.tracks().iter().enumerate() {
        artists.entry(&track.artist).or_insert(id as u32);
        albums.entry(&track.album_identity_key).or_insert(id as u32);
    }
    let track = |id: u32| &library.tracks()[id as usize];
    let artists = best(artists.values().map(|id| (track(*id).artist.to_lowercase(), *id)), &search, 2);
    let album = |id: u32| {
        let track = track(id);
        format!("{} {}", track.album, track.album_artist.as_ref().unwrap_or(&track.artist)).to_lowercase()
    };
    let albums = best(albums.values().map(|id| (album(*id), *id)), &search, 3);
    let given = [
        ("favorites", List::Favorites),
        ("recently played", List::RecentlyPlayed),
        ("most played", List::MostPlayed),
        ("recently added", List::RecentlyAdded),
    ];
    let own = collection.playlists.iter().map(|playlist| (playlist.name.to_lowercase(), List::Own(playlist.id)));
    let lists = best(given.into_iter().map(|(name, list)| (name.to_string(), list)).chain(own), &search, 2);
    let titles = library.tracks().iter().enumerate().map(|(id, t)| (format!("{} {}", t.title, t.artist).to_lowercase(), id as u32));
    let tracks = best(titles, &search, 5);
    artists
        .into_iter()
        .map(|id| Choice::Group(Tab::Artists, id))
        .chain(albums.into_iter().map(|id| Choice::Group(Tab::Albums, id)))
        .chain(lists.into_iter().map(Choice::List))
        .chain(tracks.into_iter().map(Choice::Track))
        .collect()
}

impl App {
    pub(super) fn connect_finder(self: &Rc<Self>) {
        let finder = self.window.global::<Finder>();
        on!(self, finder, on_search, |app, text| {
            *app.found.borrow_mut() = find(&app.library.borrow(), &app.collection.borrow(), &text);
            app.window.global::<Finder>().set_selected(0);
            app.show_found();
        });
        on!(self, finder, on_choose, |app, index| {
            let choice = usize::try_from(index).ok().and_then(|index| app.found.borrow().get(index).copied());
            if let Some(choice) = choice {
                app.window.global::<Finder>().set_open(false);
                app.go_to(choice);
            }
        });
    }

    fn show_found(self: &Rc<Self>) {
        let library = self.library.borrow().clone();
        let collection = self.collection.borrow();
        let view = |choice: &Choice| {
            let (title, subtitle, kind, track) = match *choice {
                Choice::Group(tab, id) => {
                    let track = &library.tracks()[id as usize];
                    if tab == Tab::Artists {
                        (track.artist.as_str(), "", "Artist", Some(track))
                    } else {
                        (track.album.as_str(), track.album_artist.as_ref().unwrap_or(&track.artist).as_str(), "Album", Some(track))
                    }
                }
                Choice::Track(id) => {
                    let track = &library.tracks()[id as usize];
                    (track.title.as_str(), track.artist.as_str(), "Track", Some(track))
                }
                Choice::List(list) => {
                    let name = match list {
                        List::Favorites => "Favorites",
                        List::RecentlyPlayed => "Recently played",
                        List::MostPlayed => "Most played",
                        List::RecentlyAdded => "Recently added",
                        List::Own(id) => collection.playlist(id).map_or("", |playlist| playlist.name.as_str()),
                    };
                    (name, "", "Playlist", None)
                }
            };
            let weak = Rc::downgrade(self);
            let hash = track.and_then(|track| track.artwork_hash.as_ref());
            let art = self.covers.get(&library, hash, crate::art::SMALL, move || {
                if let Some(app) = weak.upgrade() {
                    app.show_found();
                }
            });
            Found { title: title.into(), subtitle: subtitle.into(), kind: kind.into(), art }
        };
        let results: Vec<Found> = self.found.borrow().iter().map(view).collect();
        self.window.global::<Finder>().set_results(ModelRc::new(VecModel::from(results)));
    }

    /// Opens a group or a playlist. A track plays at once, and the queue goes on after it.
    fn go_to(self: &Rc<Self>, choice: Choice) {
        match choice {
            Choice::Group(tab, track) => {
                self.window.global::<Shelf>().set_page(crate::Page::Library);
                self.open_group_with(tab, track);
            }
            Choice::List(list) => {
                self.window.global::<Shelf>().set_page(crate::Page::Library);
                *self.search.borrow_mut() = String::new();
                self.open_tab(Tab::Playlists);
                self.open_list(list);
            }
            Choice::Track(track) => {
                let mut queue = self.queue.borrow_mut();
                let at = if queue.tracks.is_empty() { 0 } else { queue.at + 1 };
                queue.insert_next(track);
                drop(queue);
                self.show_queue();
                self.play_at(at, 0.0, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_names_come_first() {
        let names = ["the blue room", "blue", "room of blue light", "red"];
        let found = |search| best(names.iter().map(|name| (name.to_string(), *name)), search, 2);
        assert_eq!(found("blue"), ["blue", "the blue room"]);
        assert_eq!(found("light room"), ["room of blue light"]);
        assert!(found("green").is_empty());
    }
}
