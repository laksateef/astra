//! Lists shown by the library pages and the queue. Rows are made when they come on screen,
//! so a library of any size costs the interface almost nothing.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use astra_core::library::{Library, Track};
use slint::{Model, ModelNotify, ModelRc, ModelTracker, VecModel};

use crate::art::{Covers, LARGE, SMALL};
use crate::{Group as GroupView, GroupRow, Sort, Tab, TrackRow};

pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub struct TrackList {
    this: Weak<Self>,
    covers: Rc<Covers>,
    library: RefCell<Arc<Library>>,
    ids: RefCell<Vec<u32>>,
    playing: Cell<Option<u32>>,
    /// In the queue the same track may appear twice: only the place says which one plays.
    playing_place: Cell<Option<usize>>,
    notify: ModelNotify,
}

impl TrackList {
    pub fn new(covers: Rc<Covers>, library: Arc<Library>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            covers,
            library: RefCell::new(library),
            ids: RefCell::default(),
            playing: Cell::new(None),
            playing_place: Cell::new(None),
            notify: ModelNotify::default(),
        })
    }

    pub fn show(&self, library: &Arc<Library>, ids: Vec<u32>) {
        *self.library.borrow_mut() = library.clone();
        *self.ids.borrow_mut() = ids;
        self.notify.reset();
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
        let art = self.covers.get(&library, track.artwork_hash.as_ref(), SMALL, move || {
            if let Some(this) = this.upgrade().filter(|this| row < this.row_count()) {
                this.notify.row_changed(row);
            }
        });
        Some(TrackRow {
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

/// Tracks that go together: an album, an artist, a genre or a folder.
#[derive(Clone)]
pub struct Group {
    pub title: String,
    pub subtitle: String,
    pub detail: String,
    pub artwork: Option<String>,
    pub tracks: Vec<u32>,
}

impl Group {
    pub fn view(&self, art: slint::Image, index: usize) -> GroupView {
        GroupView {
            title: self.title.as_str().into(),
            subtitle: self.subtitle.as_str().into(),
            detail: self.detail.as_str().into(),
            art,
            index: index as i32,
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
pub fn sorted_tracks(library: &Library, search: &str, sort: Sort, descending: bool) -> Vec<u32> {
    let needle = search.trim().to_lowercase();
    let tracks = library.tracks();
    let mut ids: Vec<u32> = (0..tracks.len() as u32).filter(|id| matches(&tracks[*id as usize], &needle)).collect();
    let track = |id: &u32| &tracks[*id as usize];
    // Ties keep the order of the library: artist, album, disc, track.
    match sort {
        Sort::Artist => {}
        Sort::Title => ids.sort_by_cached_key(|id| track(id).title.to_lowercase()),
        Sort::Album => ids.sort_by_cached_key(|id| track(id).album.to_lowercase()),
        Sort::Format => ids.sort_by_key(|id| &track(id).format),
        Sort::Length => ids.sort_by(|a, b| track(a).duration.total_cmp(&track(b).duration)),
    }
    if descending {
        ids.reverse();
    }
    ids
}

fn count(number: usize, name: &str) -> String {
    format!("{number} {name}{}", if number == 1 { "" } else { "s" })
}

pub fn summary(library: &Library, ids: &[u32]) -> String {
    let seconds: f64 = ids.iter().map(|id| library.tracks()[*id as usize].duration).sum();
    format!("{} · {}", count(ids.len(), "track"), if seconds >= 3600.0 {
        format!("{} h {:02}", seconds as u64 / 3600, seconds as u64 / 60 % 60)
    } else {
        format!("{} min", (seconds / 60.0).ceil())
    })
}

/// The groups of a tab. A search keeps those whose own name matches, or with a matching track.
pub fn groups(library: &Library, tab: Tab, search: &str) -> Vec<Group> {
    let needle = search.trim().to_lowercase();
    let tracks = library.tracks();
    let mut by_name: BTreeMap<(String, String), Vec<u32>> = BTreeMap::new();
    for (id, track) in tracks.iter().enumerate() {
        let name = match tab {
            Tab::Albums => track.album_identity_key.clone(),
            Tab::Artists => track.artist.clone(),
            Tab::Genres => track.genre.clone().unwrap_or_else(|| "No genre".into()),
            _ => Path::new(&track.path).parent().unwrap_or(Path::new("")).to_string_lossy().into_owned(),
        };
        by_name.entry((name.to_lowercase(), name)).or_default().push(id as u32);
    }
    by_name
        .into_iter()
        .filter(|((lower, _), ids)| lower.contains(&needle) || ids.iter().any(|id| matches(&tracks[*id as usize], &needle)))
        .map(|((_, name), ids)| {
            let first = &tracks[ids[0] as usize];
            let artwork = ids.iter().find_map(|id| tracks[*id as usize].artwork_hash.clone());
            let albums = || ids.iter().map(|id| &tracks[*id as usize].album_identity_key).collect::<HashSet<_>>().len();
            let (title, subtitle) = match tab {
                Tab::Albums => (first.album.clone(), first.album_artist.clone().unwrap_or_else(|| first.artist.clone())),
                Tab::Artists | Tab::Genres => (name, count(albums(), "album")),
                _ => {
                    let folder = Path::new(&name);
                    (folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned(), name.clone())
                }
            };
            let year = first.year.filter(|_| tab == Tab::Albums).map(|y| format!("{y} · ")).unwrap_or_default();
            Group { title, subtitle, detail: format!("{year}{}", count(ids.len(), "track")), artwork, tracks: ids }
        })
        .collect()
}
