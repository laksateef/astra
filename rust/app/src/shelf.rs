//! Lists shown by the library pages and the queue. Rows are made when they come on screen,
//! so a library of any size costs the interface almost nothing.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use astra_core::collection::{Collection, Field, Rules};
use astra_core::library::{Library, Track};
use chrono::{DateTime, Local};
use slint::{Model, ModelNotify, ModelRc, ModelTracker, VecModel};

use crate::art::{Covers, LARGE, SMALL};
use crate::{BranchKind, DetailKind, Group as GroupView, GroupRow, GroupSort, Sort, Tab, TrackRow};

pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn local_time(ms: u64) -> DateTime<Local> {
    DateTime::from_timestamp_millis(ms as i64).unwrap_or_default().with_timezone(&Local)
}

pub struct TrackList {
    collection: Rc<RefCell<Collection>>,
    selected: RefCell<HashSet<usize>>,
    /// Where a selection up to another row starts.
    anchor: Cell<usize>,
    this: Weak<Self>,
    covers: Rc<Covers>,
    /// Rows without covers do not ask for them to be decoded.
    covered: Cell<bool>,
    library: RefCell<Arc<Library>>,
    ids: RefCell<Vec<u32>>,
    playing: Cell<Option<u32>>,
    /// In the queue the same track may appear twice: only the place says which one plays.
    playing_place: Cell<Option<usize>>,
    notify: ModelNotify,
}

impl TrackList {
    pub fn new(covers: Rc<Covers>, library: Arc<Library>, collection: Rc<RefCell<Collection>>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            collection,
            selected: RefCell::default(),
            anchor: Cell::new(0),
            this: this.clone(),
            covers,
            covered: Cell::new(true),
            library: RefCell::new(library),
            ids: RefCell::default(),
            playing: Cell::new(None),
            playing_place: Cell::new(None),
            notify: ModelNotify::default(),
        })
    }

    pub fn set_covered(&self, covered: bool) {
        if self.covered.replace(covered) != covered {
            self.notify.reset();
        }
    }

    pub fn show(&self, library: &Arc<Library>, ids: Vec<u32>) {
        *self.library.borrow_mut() = library.clone();
        *self.ids.borrow_mut() = ids;
        self.selected.borrow_mut().clear();
        self.notify.reset();
    }

    /// Draws again the rows of these tracks, whose rating or favorite state changed.
    pub fn refresh(&self, tracks: &[u32]) {
        for (row, id) in self.ids.borrow().iter().enumerate() {
            if tracks.contains(id) {
                self.notify.row_changed(row);
            }
        }
    }

    /// Returns how many rows are selected.
    pub fn select(&self, row: usize, add: bool, up_to: bool) -> usize {
        let before = self.selected.borrow().clone();
        let mut selected = if add { before.clone() } else { HashSet::new() };
        if up_to {
            let anchor = self.anchor.get();
            selected.extend(anchor.min(row)..=anchor.max(row));
        } else {
            self.anchor.set(row);
            if !(add && selected.remove(&row)) {
                selected.insert(row);
            }
        }
        self.replace_selection(before, selected)
    }

    pub fn select_all(&self) -> usize {
        self.replace_selection(self.selected.borrow().clone(), (0..self.row_count()).collect())
    }

    fn replace_selection(&self, before: HashSet<usize>, after: HashSet<usize>) -> usize {
        let changed: Vec<usize> = before.symmetric_difference(&after).copied().collect();
        let count = after.len();
        *self.selected.borrow_mut() = after;
        changed.into_iter().filter(|row| *row < self.row_count()).for_each(|row| self.notify.row_changed(row));
        count
    }

    /// The rows an action on `row` is about: the selection when it is part of it.
    pub fn concerned(&self, row: usize) -> Vec<usize> {
        let selected = self.selected.borrow();
        let mut rows: Vec<usize> =
            if selected.contains(&row) { selected.iter().copied().collect() } else { vec![row] };
        rows.sort_unstable();
        rows.retain(|row| *row < self.ids.borrow().len());
        rows
    }

    pub fn concerned_tracks(&self, row: usize) -> Vec<u32> {
        let ids = self.ids.borrow();
        self.concerned(row).into_iter().map(|row| ids[row]).collect()
    }

    pub fn ids(&self) -> Vec<u32> {
        self.ids.borrow().clone()
    }

    pub fn set_playing(&self, track: Option<u32>) {
        let previous = self.playing.replace(track);
        if previous != track {
            for (row, id) in self.ids.borrow().iter().enumerate() {
                if Some(*id) == track || Some(*id) == previous {
                    self.notify.row_changed(row);
                }
            }
        }
    }

    pub fn set_playing_place(&self, place: Option<usize>) {
        let previous = self.playing_place.replace(place);
        for row in [previous, place].into_iter().flatten() {
            if previous != place && row < self.ids.borrow().len() {
                self.notify.row_changed(row);
            }
        }
    }
}

impl Model for TrackList {
    type Data = TrackRow;

    fn row_count(&self) -> usize {
        self.ids.borrow().len()
    }

    fn row_data(&self, row: usize) -> Option<TrackRow> {
        let id = *self.ids.borrow().get(row)?;
        let library = self.library.borrow();
        let track = library.tracks().get(id as usize)?;
        let this = self.this.clone();
        let hash = track.artwork_hash.as_ref().filter(|_| self.covered.get());
        let art = self.covers.get(&library, hash, SMALL, move || {
            if let Some(this) = this.upgrade().filter(|this| row < this.row_count()) {
                this.notify.row_changed(row);
            }
        });
        let collection = self.collection.borrow();
        let plays = collection.plays.get(&track.path).map_or(0, |plays| plays.count);
        Some(TrackRow {
            number: track.track_number.map(|n| n.to_string().into()).unwrap_or_default(),
            year: track.year.map(|year| year.to_string().into()).unwrap_or_default(),
            plays: if plays > 0 { plays.to_string().into() } else { Default::default() },
            added: local_time(track.added_at).format("%Y-%m-%d").to_string().into(),
            rating: collection.ratings.get(&track.path).copied().unwrap_or(0.0),
            favorite: collection.favorites.contains_key(&track.path),
            selected: self.selected.borrow().contains(&row),
            title: track.title.as_str().into(),
            artist: track.artist.as_str().into(),
            album: track.album.as_str().into(),
            format: track.format.to_uppercase().into(),
            length: clock(track.duration).into(),
            art,
            playing: self.playing.get() == Some(id) || self.playing_place.get() == Some(row),
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// A list of the playlists tab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum List {
    Favorites,
    RecentlyPlayed,
    MostPlayed,
    RecentlyAdded,
    /// Made by the listener.
    Own(u64),
}

/// Tracks that go together: an album, an artist, a genre, a folder or a playlist.
#[derive(Clone)]
pub struct Group {
    pub title: String,
    pub subtitle: String,
    pub detail: String,
    pub artwork: Option<String>,
    pub tracks: Vec<u32>,
    pub list: Option<(List, DetailKind)>,
    /// Its line in the tree of folders.
    pub branch: Option<Branch>,
}

#[derive(Clone)]
pub struct Branch {
    pub depth: usize,
    /// The folder, or the one holding the track.
    pub path: String,
    pub kind: BranchKind,
}

impl Group {
    pub fn view(&self, art: slint::Image, index: usize) -> GroupView {
        GroupView {
            title: self.title.as_str().into(),
            subtitle: self.subtitle.as_str().into(),
            detail: self.detail.as_str().into(),
            art,
            index: index as i32,
            depth: self.branch.as_ref().map_or(0, |branch| branch.depth as i32),
            branch: self.branch.as_ref().map_or(BranchKind::Closed, |branch| branch.kind),
        }
    }
}

pub struct GroupList {
    this: Weak<Self>,
    covers: Rc<Covers>,
    library: RefCell<Arc<Library>>,
    pub groups: RefCell<Vec<Group>>,
    columns: Cell<usize>,
    cover_size: Cell<u32>,
    notify: ModelNotify,
}

impl GroupList {
    pub fn new(covers: Rc<Covers>, library: Arc<Library>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            covers,
            library: RefCell::new(library),
            groups: RefCell::default(),
            columns: Cell::new(1),
            cover_size: Cell::new(SMALL),
            notify: ModelNotify::default(),
        })
    }

    pub fn show(&self, library: &Arc<Library>, groups: Vec<Group>, columns: usize) {
        *self.library.borrow_mut() = library.clone();
        *self.groups.borrow_mut() = groups;
        self.cover_size.set(if columns > 1 { LARGE } else { SMALL });
        self.columns.set(columns.max(1));
        self.notify.reset();
    }

    pub fn set_columns(&self, columns: usize) {
        if self.columns.replace(columns.max(1)) != columns {
            self.notify.reset();
        }
    }
}

impl Model for GroupList {
    type Data = GroupRow;

    fn row_count(&self) -> usize {
        self.groups.borrow().len().div_ceil(self.columns.get())
    }

    fn row_data(&self, row: usize) -> Option<GroupRow> {
        let groups = self.groups.borrow();
        let first = row * self.columns.get();
        let shown = groups.get(first..(first + self.columns.get()).min(groups.len()))?;
        let library = self.library.borrow();
        let views: Vec<_> = shown
            .iter()
            .enumerate()
            .map(|(offset, group)| {
                let this = self.this.clone();
                let art = self.covers.get(&library, group.artwork.as_ref(), self.cover_size.get(), move || {
                    if let Some(this) = this.upgrade().filter(|this| row < this.row_count()) {
                        this.notify.row_changed(row);
                    }
                });
                group.view(art, first + offset)
            })
            .collect();
        Some(GroupRow { groups: ModelRc::new(VecModel::from(views)) })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn matches(track: &Track, needle: &str) -> bool {
    needle.is_empty() || [&track.title, &track.artist, &track.album].iter().any(|t| t.to_lowercase().contains(needle))
}

/// Tracks containing `search`, in the chosen order.
pub fn sorted_tracks(library: &Library, collection: &Collection, search: &str, sort: Sort, descending: bool) -> Vec<u32> {
    let needle = search.trim().to_lowercase();
    let tracks = library.listed();
    let mut ids: Vec<u32> = (0..tracks.len() as u32).filter(|id| matches(&tracks[*id as usize], &needle)).collect();
    let track = |id: &u32| &tracks[*id as usize];
    // Ties keep the order of the library: artist, album, disc, track.
    match sort {
        Sort::Artist => {}
        Sort::Title => ids.sort_by_cached_key(|id| track(id).title.to_lowercase()),
        Sort::Album => ids.sort_by_cached_key(|id| track(id).album.to_lowercase()),
        Sort::Year => ids.sort_by_key(|id| track(id).year),
        Sort::Rating => ids.sort_by_cached_key(|id| {
            collection.ratings.get(&track(id).path).map_or(0, |rating| (rating * 2.0) as u8)
        }),
        Sort::Plays => ids.sort_by_cached_key(|id| collection.plays.get(&track(id).path).map_or(0, |plays| plays.count)),
        Sort::Added => ids.sort_by_key(|id| track(id).added_at),
        Sort::Format => ids.sort_by_key(|id| &track(id).format),
        Sort::Length => ids.sort_by(|a, b| track(a).duration.total_cmp(&track(b).duration)),
    }
    if descending {
        ids.reverse();
    }
    ids
}

/// Positions in the library of tracks known by their path.
pub fn find<'a>(library: &Library, paths: impl Iterator<Item = &'a String>) -> Vec<u32> {
    let places: std::collections::HashMap<&str, u32> =
        library.tracks().iter().enumerate().map(|(id, track)| (track.path.as_str(), id as u32)).collect();
    paths.filter_map(|path| places.get(path.as_str()).copied()).collect()
}

/// The lists every library has, then those the listener made.
pub fn playlists(library: &Library, collection: &Collection, search: &str) -> Vec<Group> {
    let tracks = library.tracks();
    let listed = library.listed();
    let ranked = |sort, limit| {
        Rules { sort, descending: true, limit: Some(limit), ..Default::default() }.select(listed, collection)
    };
    let played = |mut ids: Vec<u32>| {
        ids.retain(|id| collection.plays.contains_key(&tracks[*id as usize].path));
        ids
    };
    let mut favorites: Vec<(&String, &u64)> = collection.favorites.iter().collect();
    favorites.sort_by_key(|(_, added)| std::cmp::Reverse(**added));
    let mut lists = vec![
        (List::Favorites, DetailKind::Plain, "Favorites", "Automatic", find(library, favorites.iter().map(|(path, _)| *path))),
        (List::RecentlyPlayed, DetailKind::Plain, "Recently played", "Automatic", played(ranked(Field::LastPlayed, 200))),
        (List::MostPlayed, DetailKind::Plain, "Most played", "Automatic", played(ranked(Field::PlayCount, 200))),
        (List::RecentlyAdded, DetailKind::Plain, "Recently added", "Automatic", ranked(Field::Added, 200)),
    ];
    for playlist in &collection.playlists {
        let (kind, about, ids) = match &playlist.rules {
            Some(rules) => (DetailKind::Rules, "Smart playlist", rules.select(listed, collection)),
            None => (DetailKind::Playlist, "Playlist", find(library, playlist.tracks.iter())),
        };
        lists.push((List::Own(playlist.id), kind, &playlist.name, about, ids));
    }
    let needle = search.trim().to_lowercase();
    lists
        .into_iter()
        .filter(|(_, _, name, _, _)| name.to_lowercase().contains(&needle))
        .map(|(list, kind, name, about, ids)| Group {
            title: name.into(),
            subtitle: about.into(),
            detail: summary(library, &ids),
            artwork: ids.iter().find_map(|id| tracks[*id as usize].artwork_hash.clone()),
            tracks: ids,
            list: Some((list, kind)),
            branch: None,
        })
        .collect()
}

fn count(number: usize, name: &str) -> String {
    format!("{number} {name}{}", if number == 1 { "" } else { "s" })
}

pub fn summary(library: &Library, ids: &[u32]) -> String {
    let seconds = ids.iter().fold(0.0, |sum, id| sum + library.tracks()[*id as usize].duration);
    format!("{} · {}", count(ids.len(), "track"), if seconds >= 3600.0 {
        format!("{} h {:02}", seconds as u64 / 3600, seconds as u64 / 60 % 60)
    } else {
        format!("{} min", (seconds / 60.0).ceil())
    })
}

#[derive(Default)]
struct Folder {
    /// By name in lower case, then as written.
    folders: BTreeMap<(String, String), Folder>,
    tracks: Vec<u32>,
}

impl Folder {
    fn all_tracks(&self) -> Vec<u32> {
        let below = self.folders.values().flat_map(Folder::all_tracks);
        below.chain(self.tracks.iter().copied()).collect()
    }

    /// Adds the lines of what the folder holds, and those of the open folders in it.
    fn lines(&self, path: &str, depth: usize, library: &Library, is_open: &dyn Fn(&str) -> bool, lines: &mut Vec<Group>) {
        for ((_, name), folder) in &self.folders {
            let path = Path::new(path).join(name).to_string_lossy().into_owned();
            folder.line(name, &path, depth, library, is_open, lines);
        }
        for id in &self.tracks {
            let track = &library.tracks()[*id as usize];
            lines.push(Group {
                title: track.title.clone(),
                subtitle: track.artist.clone(),
                detail: clock(track.duration),
                artwork: None,
                tracks: vec![*id],
                list: None,
                branch: Some(Branch { depth, path: path.into(), kind: BranchKind::Track }),
            });
        }
    }

    fn line(&self, name: &str, path: &str, depth: usize, library: &Library, is_open: &dyn Fn(&str) -> bool, lines: &mut Vec<Group>) {
        let (tracks, open) = (self.all_tracks(), is_open(path));
        lines.push(Group {
            title: name.into(),
            subtitle: String::new(),
            detail: tracks.len().to_string(),
            artwork: None,
            tracks,
            list: None,
            branch: Some(Branch { depth, path: path.into(), kind: if open { BranchKind::Open } else { BranchKind::Closed } }),
        });
        if open {
            self.lines(path, depth + 1, library, is_open, lines);
        }
    }
}

/// The lines of the tree of folders, as they are on the disk. `is_open` says which show what they
/// hold. A search keeps the tracks that match and those whose folders do.
pub fn folder_tree(library: &Library, search: &str, is_open: &dyn Fn(&str) -> bool) -> Vec<Group> {
    let needle = search.trim().to_lowercase();
    let mut roots: Vec<(&str, Folder)> = library.folder_paths().map(|path| (path, Folder::default())).collect();
    for (id, track) in library.listed().iter().enumerate() {
        let path = Path::new(&track.path);
        let Some((root, folder)) = roots.iter_mut().find(|(root, _)| path.starts_with(root)) else { continue };
        let inside = path.strip_prefix(&*root).unwrap_or(path).parent().unwrap_or(Path::new(""));
        if !matches(track, &needle) && !inside.to_string_lossy().to_lowercase().contains(&needle) {
            continue;
        }
        let place = inside.components().fold(folder, |folder, part| {
            let name = part.as_os_str().to_string_lossy().into_owned();
            folder.folders.entry((name.to_lowercase(), name)).or_default()
        });
        place.tracks.push(id as u32);
    }
    let mut lines = Vec::new();
    for (path, folder) in &roots {
        if !folder.folders.is_empty() || !folder.tracks.is_empty() {
            let name = Path::new(path).file_name().map_or((*path).into(), |name| name.to_string_lossy());
            folder.line(&name, path, 0, library, is_open, &mut lines);
        }
    }
    lines
}

/// The groups of a tab. A search keeps those whose own name matches, or with a matching track.
pub fn groups(library: &Library, tab: Tab, search: &str, sort: GroupSort) -> Vec<Group> {
    let needle = search.trim().to_lowercase();
    let tracks = library.listed();
    let mut by_name: BTreeMap<(String, String), Vec<u32>> = BTreeMap::new();
    for (id, track) in tracks.iter().enumerate() {
        let name = match tab {
            Tab::Albums => track.album_identity_key.clone(),
            Tab::Artists => track.artist.clone(),
            Tab::Years => track.year.map_or_else(|| "No year".into(), |year| year.to_string()),
            Tab::Genres => track.genre.clone().unwrap_or_else(|| "No genre".into()),
            _ => return Vec::new(),
        };
        by_name.entry((name.to_lowercase(), name)).or_default().push(id as u32);
    }
    let mut groups: Vec<Group> = by_name
        .into_iter()
        .filter(|((lower, _), ids)| lower.contains(&needle) || ids.iter().any(|id| matches(&tracks[*id as usize], &needle)))
        .map(|((_, name), ids)| {
            let first = &tracks[ids[0] as usize];
            let artwork = ids.iter().find_map(|id| tracks[*id as usize].artwork_hash.clone());
            let albums = || ids.iter().map(|id| &tracks[*id as usize].album_identity_key).collect::<HashSet<_>>().len();
            let (title, subtitle) = match tab {
                Tab::Albums => (first.album.clone(), first.album_artist.clone().unwrap_or_else(|| first.artist.clone())),
                _ => (name, count(albums(), "album")),
            };
            let held = count(ids.len(), "track");
            let detail = match tab {
                Tab::Albums => first.year.map_or(held.clone(), |year| format!("{held} · {year}")),
                Tab::Years => format!("{} · {held}", count(albums(), "album")),
                _ => format!("{held} · {}", count(albums(), "album")),
            };
            Group { title, subtitle, detail, artwork, tracks: ids, list: None, branch: None }
        })
        .collect();
    let newest = |group: &Group| group.tracks.iter().filter_map(|id| tracks[*id as usize].year).max();
    let added = |group: &Group| group.tracks.iter().map(|id| tracks[*id as usize].added_at).max();
    match sort {
        _ if tab == Tab::Years => groups.reverse(),
        GroupSort::Name if tab == Tab::Albums => groups.sort_by_cached_key(|group| group.title.to_lowercase()),
        GroupSort::Name => {}
        GroupSort::Artist => groups.sort_by_cached_key(|group| tracks[group.tracks[0] as usize].artist.to_lowercase()),
        GroupSort::Year => groups.sort_by_cached_key(|group| std::cmp::Reverse(newest(group))),
        GroupSort::Added => groups.sort_by_cached_key(|group| std::cmp::Reverse(added(group))),
        GroupSort::Size => groups.sort_by_key(|group| std::cmp::Reverse(group.tracks.len())),
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_shown_as_on_the_disk() {
        let data = std::env::temp_dir().join(format!("astra-shelf-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let track = |path: &str| {
            serde_json::to_value(Track { path: path.into(), title: "Title".into(), artist: "Artist".into(), ..Default::default() }).unwrap()
        };
        let tracks = ["/m/DnB/Deep/1.flac", "/m/DnB/2.flac", "/m/ambient/3.flac", "/m/4.flac"].map(track);
        let saved = serde_json::json!({ "folders": ["/m"], "tracks": tracks });
        std::fs::write(data.join("library.json"), saved.to_string()).unwrap();
        let library = Library::open(&data, &data);
        std::fs::remove_dir_all(&data).unwrap();

        let show = |search: &str, open: &[&str]| -> Vec<(String, usize, usize)> {
            // Windows puts its own separator between the folders.
            let lines = folder_tree(&library, search, &|path| open.contains(&path.replace('\\', "/").as_str()));
            lines.into_iter().map(|line| (line.title, line.branch.unwrap().depth, line.tracks.len())).collect()
        };
        let line = |name: &str, depth, tracks| (name.to_string(), depth, tracks);
        assert_eq!(show("", &[]), [line("m", 0, 4)]);
        assert_eq!(show("", &["/m"]), [line("m", 0, 4), line("ambient", 1, 1), line("DnB", 1, 2), line("Title", 1, 1)]);
        assert_eq!(show("deep", &["/m", "/m/DnB"]), [line("m", 0, 1), line("DnB", 1, 1), line("Deep", 2, 1)]);
        assert!(show("nothing", &["/m"]).is_empty());
    }
}
