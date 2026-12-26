//! What can be done with tracks and playlists, and the dialogs it takes.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use astra_core::collection::{self, now_ms, Condition, Field, Operator, Rules};
use astra_core::library::Track;
use astra_core::tags::{self, Changes};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::{on_ui, App};
use crate::shelf::{self, clock, List};
use crate::{DetailKind, Dialog, DialogKind, Fact, Info, Player, Rule, Shelf, Tab};

const FIELDS: [(&str, Field); 13] = [
    ("Title", Field::Title),
    ("Artist", Field::Artist),
    ("Album", Field::Album),
    ("Album artist", Field::AlbumArtist),
    ("Genre", Field::Genre),
    ("Codec", Field::Format),
    ("Favorite", Field::Favorite),
    ("Rating", Field::Rating),
    ("Play count", Field::PlayCount),
    ("Year", Field::Year),
    ("Length (seconds)", Field::Duration),
    ("Last played", Field::LastPlayed),
    ("Date added", Field::Added),
];

fn operators(field: Field) -> &'static [(&'static str, Operator)] {
    match field {
        Field::Title | Field::Artist | Field::Album | Field::AlbumArtist | Field::Genre | Field::Format => {
            &[("contains", Operator::Contains), ("is", Operator::Is), ("is not", Operator::IsNot)]
        }
        Field::Favorite => &[("yes", Operator::Is), ("no", Operator::IsNot)],
        Field::LastPlayed | Field::Added => {
            &[("in the last … days", Operator::AtMost), ("over … days ago", Operator::AtLeast)]
        }
        _ => &[("at least", Operator::AtLeast), ("at most", Operator::AtMost), ("is", Operator::Is)],
    }
}

/// What the open dialog is about.
#[derive(Clone, Debug, Default)]
pub(super) enum Task {
    #[default]
    Nothing,
    /// A new playlist with these tracks.
    Create(Vec<String>),
    Rename(u64),
    Delete(u64),
    /// Of a playlist to be, without a number.
    EditRules(Option<u64>),
    EditTags(Vec<String>, Option<PathBuf>),
    SavePreset,
}

fn text_model(texts: impl IntoIterator<Item = impl Into<SharedString>>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(texts.into_iter().map(Into::into).collect::<Vec<SharedString>>()))
}

fn tag_values(track: &Track) -> [String; 8] {
    let number = |value: Option<u32>| value.map(|v| v.to_string()).unwrap_or_default();
    [
        track.title.clone(),
        track.artist.clone(),
        track.album.clone(),
        track.album_artist.clone().unwrap_or_default(),
        track.genre.clone().unwrap_or_default(),
        number(track.year),
        number(track.track_number),
        number(track.disc_number),
    ]
}

impl App {
    pub(super) fn connect_lists(self: &Rc<Self>) {
        macro_rules! on {
            ($global:expr, $setter:ident, |$app:ident $(, $argument:ident)*| $body:expr) => {{
                let weak = Rc::downgrade(self);
                $global.$setter(move |$($argument),*| {
                    if let Some($app) = weak.upgrade() { $body; }
                });
            }};
        }
        let shelf = self.window.global::<Shelf>();
        on!(shelf, on_open_favorites, |app| app.open_favorites());
        on!(shelf, on_locate, |app| app.locate());
        on!(shelf, on_select, |app, row, add, up_to| {
            let count = app.tracks.select(row as usize, add, up_to);
            app.window.global::<Shelf>().set_selected(count as i32);
        });
        on!(shelf, on_select_all, |app| {
            let count = app.tracks.select_all();
            app.window.global::<Shelf>().set_selected(count as i32);
        });
        on!(shelf, on_favorite, |app, row| app.toggle_favorites(app.tracks.concerned_tracks(row as usize)));
        on!(shelf, on_rate, |app, row, stars| app.rate(app.tracks.concerned_tracks(row as usize), stars));
        on!(shelf, on_add_to_playlist, |app, row, place| {
            app.add_to_playlist(app.tracks.concerned_tracks(row as usize), place);
        });
        on!(shelf, on_take_from_playlist, |app, row| app.take_from_playlist(row as usize));
        on!(shelf, on_move_in_playlist, |app, from, to| app.move_in_playlist(from as usize, to));
        on!(shelf, on_open_album, |app, row| app.open_group_of(Tab::Albums, row as usize));
        on!(shelf, on_open_artist, |app, row| app.open_group_of(Tab::Artists, row as usize));
        on!(shelf, on_edit_tags, |app, row| app.edit_tags(app.tracks.concerned_tracks(row as usize)));
        on!(shelf, on_show_file, |app, row| {
            let id = app.tracks.ids().get(row as usize).copied();
            app.show_file(id);
        });
        on!(shelf, on_group_play, |app, index, shuffled| {
            if let Some(tracks) = app.group_tracks(index) {
                app.play_tracks(tracks, shuffled);
            }
        });
        on!(shelf, on_group_enqueue, |app, index, next| {
            if let Some(tracks) = app.group_tracks(index) {
                app.enqueue(tracks, next);
            }
        });
        on!(shelf, on_group_add_to_playlist, |app, index, place| {
            if let Some(tracks) = app.group_tracks(index) {
                app.add_to_playlist(tracks, place);
            }
        });
        on!(shelf, on_new_playlist, |app, rules| if rules {
            app.edit_rules(None);
        } else {
            app.ask_name(Task::Create(Vec::new()), "New playlist", "", "Create");
        });
        on!(shelf, on_import_playlist, |app| app.import_playlist());
        on!(shelf, on_export_playlist, |app| app.export_playlist());
        on!(shelf, on_rename_playlist, |app| if let Some(id) = app.opened_playlist() {
            let name = app.collection.borrow().playlist(id).map(|p| p.name.clone()).unwrap_or_default();
            app.ask_name(Task::Rename(id), "Rename playlist", &name, "Rename");
        });
        on!(shelf, on_edit_rules, |app| app.edit_rules(app.opened_playlist()));
        on!(shelf, on_delete_playlist, |app| app.ask_deletion());
        on!(shelf, on_queue_save, |app| {
            let tracks = app.paths(&app.queue.borrow().tracks);
            app.ask_name(Task::Create(tracks), "Save the queue as a playlist", "", "Save");
        });

        self.connect_dialog();

        let info = self.window.global::<Info>();
        on!(info, on_show_file, |app| {
            let current = app.queue.borrow().current();
            app.show_file(current);
        });
        on!(info, on_edit_tags, |app| {
            let current = app.queue.borrow().current();
            app.edit_tags(current.into_iter().collect());
        });
    }

    fn connect_dialog(self: &Rc<Self>) {
        macro_rules! on {
            ($setter:ident, |$app:ident $(, $argument:ident)*| $body:expr) => {{
                let weak = Rc::downgrade(self);
                self.window.global::<Dialog>().$setter(move |$($argument),*| {
                    if let Some($app) = weak.upgrade() { $body; }
                });
            }};
        }
        self.window.global::<Dialog>().set_fields(text_model(FIELDS.map(|(name, _)| name)));
        on!(on_accept, |app| app.accept_dialog());
        on!(on_choose_cover, |app| app.choose_cover());
        on!(on_add_rule, |app| app.change_rules(|rules| {
            rules.push(Condition { operator: Operator::Contains, ..Default::default() });
        }));
        on!(on_remove_rule, |app, index| app.change_rules(|rules| drop(rules.remove(index as usize))));
        on!(on_set_rule_field, |app, index, field| app.change_rules(|rules| {
            let field = FIELDS[field as usize].1;
            let rule = &mut rules[index as usize];
            if rule.field != field {
                *rule = Condition { field, operator: operators(field)[0].1, value: String::new() };
            }
        }));
        on!(on_set_rule_operator, |app, index, operator| app.change_rules(|rules| {
            let rule = &mut rules[index as usize];
            rule.operator = operators(rule.field)[operator as usize].1;
        }));
        // Without showing the rules again, which would take the keyboard away from the text.
        on!(on_set_rule_value, |app, index, value| {
            app.rules.borrow_mut()[index as usize].value = value.into();
        });
    }

    pub(super) fn paths(&self, tracks: &[u32]) -> Vec<String> {
        let library = self.library.borrow();
        tracks.iter().filter_map(|id| library.tracks().get(*id as usize)).map(|track| track.path.clone()).collect()
    }

    fn group_tracks(&self, index: i32) -> Option<Vec<u32>> {
        self.groups.groups.borrow().get(index as usize).map(|group| group.tracks.clone())
    }

    /// The playlist on screen, when it is one the listener made.
    pub(super) fn opened_playlist(&self) -> Option<u64> {
        match self.opened_list.get() {
            Some(List::Own(id)) if self.window.global::<Shelf>().get_detail_open() => Some(id),
            _ => None,
        }
    }

    // --- Favorites and ratings -------------------------------------------------------------

    pub(super) fn toggle_favorites(self: &Rc<Self>, tracks: Vec<u32>) {
        let paths = self.paths(&tracks);
        {
            let favorites = &mut self.collection.borrow_mut().favorites;
            // A mixed selection all becomes favorite.
            let all = paths.iter().all(|path| favorites.contains_key(path));
            for path in paths {
                if all {
                    favorites.remove(&path);
                } else {
                    favorites.entry(path).or_insert_with(now_ms);
                }
            }
        }
        self.marks_changed(&tracks);
    }

    pub(super) fn rate(self: &Rc<Self>, tracks: Vec<u32>, stars: f32) {
        for path in self.paths(&tracks) {
            let ratings = &mut self.collection.borrow_mut().ratings;
            if stars > 0.0 {
                ratings.insert(path, stars.min(5.0));
            } else {
                ratings.remove(&path);
            }
        }
        self.marks_changed(&tracks);
    }

    fn marks_changed(self: &Rc<Self>, tracks: &[u32]) {
        self.collection_changed.set(true);
        self.tracks.refresh(tracks);
        self.show_marks();
        if self.opened_list.get() == Some(List::Favorites) {
            self.refresh_library();
        }
    }

    /// The heart and the stars of the current track.
    pub(super) fn show_marks(&self) {
        let path = self.current_path();
        let collection = self.collection.borrow();
        let favorite = path.as_ref().is_some_and(|path| collection.favorites.contains_key(path));
        let rating = path.and_then(|path| collection.ratings.get(&path).copied()).unwrap_or(0.0);
        self.show(|player| {
            player.set_favorite(favorite);
            player.set_rating(rating);
        });
    }

    // --- Playlists -------------------------------------------------------------------------

    /// Numbers of the playlists that tracks can be added to, in the order of the menus.
    fn own_playlists(&self) -> Vec<u64> {
        self.collection.borrow().playlists.iter().filter(|p| p.rules.is_none()).map(|p| p.id).collect()
    }

    pub(super) fn show_playlist_names(&self) {
        let collection = self.collection.borrow();
        let names = collection.playlists.iter().filter(|p| p.rules.is_none()).map(|p| p.name.as_str());
        self.window.global::<Shelf>().set_playlists(text_model(names));
    }

    fn playlists_changed(self: &Rc<Self>) {
        self.collection_changed.set(true);
        self.save_collection();
        self.show_playlist_names();
        if self.window.global::<Shelf>().get_tab() == Tab::Playlists {
            self.refresh_library();
        }
    }

    fn open_favorites(self: &Rc<Self>) {
        self.open_tab(Tab::Playlists);
        self.open_list(List::Favorites);
    }

    pub(super) fn open_list(self: &Rc<Self>, list: List) {
        let found = self.groups.groups.borrow().iter().position(|g| g.list.is_some_and(|(l, _)| l == list));
        if let Some(index) = found {
            self.open_group(index);
        }
    }

    fn add_to_playlist(self: &Rc<Self>, tracks: Vec<u32>, place: i32) {
        let paths = self.paths(&tracks);
        let Some(id) = usize::try_from(place).ok().and_then(|place| self.own_playlists().get(place).copied()) else {
            return self.ask_name(Task::Create(paths), "New playlist", "", "Create");
        };
        let added = paths.len();
        let name = self.collection.borrow_mut().playlist_mut(id).map(|playlist| {
            playlist.tracks.extend(paths);
            playlist.name.clone()
        });
        self.playlists_changed();
        self.notice(&format!("{added} added to {}", name.unwrap_or_default()));
    }

    /// The rows of the opened playlist, as places in the saved one, which may also hold
    /// tracks that are no longer in the library.
    fn saved_places(&self, id: u64) -> Vec<usize> {
        let library = self.library.borrow();
        let known: std::collections::HashSet<&str> = library.tracks().iter().map(|t| t.path.as_str()).collect();
        let collection = self.collection.borrow();
        let tracks = collection.playlist(id).map(|playlist| playlist.tracks.as_slice()).unwrap_or_default();
        (0..tracks.len()).filter(|place| known.contains(tracks[*place].as_str())).collect()
    }

    fn take_from_playlist(self: &Rc<Self>, row: usize) {
        let Some(id) = self.opened_playlist() else { return };
        let mut rows = self.tracks.concerned(row);
        if self.window.global::<Shelf>().get_detail_sorted() {
            // Sorted rows no longer say which place they come from: go by the tracks.
            let own = self.group_tracks(self.window.global::<Shelf>().get_detail().index).unwrap_or_default();
            let ids = self.tracks.ids();
            rows = rows.into_iter().filter_map(|row| own.iter().position(|id| *id == ids[row])).collect();
        }
        let places = self.saved_places(id);
        let removed: Vec<usize> = rows.into_iter().filter_map(|row| places.get(row).copied()).collect();
        if let Some(playlist) = self.collection.borrow_mut().playlist_mut(id) {
            let mut place = 0;
            playlist.tracks.retain(|_| {
                place += 1;
                !removed.contains(&(place - 1))
            });
        }
        self.playlists_changed();
    }

    fn move_in_playlist(self: &Rc<Self>, from: usize, to: i32) {
        let Some(id) = self.opened_playlist() else { return };
        let places = self.saved_places(id);
        let to = (to.max(0) as usize).min(places.len().saturating_sub(1));
        if let (Some(from), Some(to)) = (places.get(from), places.get(to)) {
            if let Some(playlist) = self.collection.borrow_mut().playlist_mut(id) {
                let track = playlist.tracks.remove(*from);
                playlist.tracks.insert(*to, track);
            }
        }
        self.playlists_changed();
    }

    fn import_playlist(&self) {
        std::thread::spawn(|| {
            let dialog = rfd::FileDialog::new().set_title("Import playlists").add_filter("Playlists", &["m3u", "m3u8"]);
            let files = dialog.pick_files().unwrap_or_default();
            let read: Vec<_> = files.into_iter().map(|file| (collection::read_m3u(&file), file)).collect();
            on_ui(move |app| {
                let mut lost = 0;
                for (paths, file) in read {
                    match paths {
                        Ok(paths) => {
                            let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                            let known = app.paths(&shelf::find(&app.library.borrow(), paths.iter()));
                            lost += paths.len() - known.len();
                            let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                            app.collection.borrow_mut().add_playlist(&name, known, None);
                        }
                        Err(error) => app.notice(&format!("{}: {error}", file.display())),
                    }
                }
                if lost > 0 {
                    app.notice(&format!("{lost} tracks of the playlist are not in the library."));
                }
                app.playlists_changed();
            });
        });
    }

    fn export_playlist(&self) {
        let shelf = self.window.global::<Shelf>();
        let name = format!("{}.m3u8", shelf.get_detail().title.replace(['/', '\\', ':'], "-"));
        let library = self.library.borrow().clone();
        let tracks = self.tracks.ids();
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new().set_title("Export playlist").set_file_name(name);
            if let Some(file) = dialog.save_file() {
                let result = collection::write_m3u(&file, tracks.iter().map(|id| &library.tracks()[*id as usize]));
                on_ui(move |app| match result {
                    Ok(()) => app.notice(&format!("Exported to {}", file.display())),
                    Err(error) => app.notice(&format!("{}: {error}", file.display())),
                });
            }
        });
    }

    fn ask_deletion(&self) {
        let Some(id) = self.opened_playlist() else { return };
        let name = self.collection.borrow().playlist(id).map(|p| p.name.clone()).unwrap_or_default();
        self.open_dialog(Task::Delete(id), DialogKind::Confirm, "Delete playlist", "Delete");
        self.window.global::<Dialog>().set_message(format!("“{name}” will be deleted. Its music files stay.").into());
    }

    // --- Dialogs ---------------------------------------------------------------------------

    fn open_dialog(&self, task: Task, kind: DialogKind, title: &str, action: &str) {
        *self.task.borrow_mut() = task;
        let dialog = self.window.global::<Dialog>();
        dialog.set_title(title.into());
        dialog.set_message("".into());
        dialog.set_action(action.into());
        dialog.set_kind(kind);
    }

    pub(super) fn ask_name(&self, task: Task, title: &str, name: &str, action: &str) {
        self.window.global::<Dialog>().set_name(name.into());
        self.open_dialog(task, DialogKind::Name, title, action);
    }

    fn accept_dialog(self: &Rc<Self>) {
        let dialog = self.window.global::<Dialog>();
        let name = dialog.get_name();
        dialog.set_kind(DialogKind::None);
        match self.task.take() {
            Task::Nothing => {}
            Task::Create(tracks) => {
                let added = tracks.len();
                self.collection.borrow_mut().add_playlist(&name, tracks, None);
                self.playlists_changed();
                if added > 0 {
                    self.notice(&format!("{added} added to {name}"));
                }
            }
            Task::Rename(id) => {
                if let Some(playlist) = self.collection.borrow_mut().playlist_mut(id) {
                    if !name.trim().is_empty() {
                        playlist.name = name.trim().into();
                    }
                }
                self.playlists_changed();
            }
            Task::Delete(id) => {
                self.collection.borrow_mut().playlists.retain(|playlist| playlist.id != id);
                self.opened_list.set(None);
                self.window.global::<Shelf>().set_detail_open(false);
                self.playlists_changed();
            }
            Task::EditRules(id) => {
                let rules = Rules {
                    any: dialog.get_any(),
                    conditions: self.rules.take(),
                    sort: FIELDS[dialog.get_sort().max(0) as usize].1,
                    descending: dialog.get_descending(),
                    limit: dialog.get_limit().trim().parse().ok().filter(|limit| *limit > 0),
                };
                let id = {
                    let mut collection = self.collection.borrow_mut();
                    match id.and_then(|id| collection.playlist_mut(id)) {
                        Some(playlist) => {
                            playlist.rules = Some(rules);
                            if !name.trim().is_empty() {
                                playlist.name = name.trim().into();
                            }
                            playlist.id
                        }
                        None => collection.add_playlist(&name, Vec::new(), Some(rules)),
                    }
                };
                self.opened_list.set(Some(List::Own(id)));
                self.playlists_changed();
                self.open_list(List::Own(id));
            }
            Task::EditTags(paths, cover) => self.write_tags(paths, cover),
            Task::SavePreset => self.save_preset(&name),
        }
    }

    fn edit_rules(&self, id: Option<u64>) {
        let (name, rules) = {
            let collection = self.collection.borrow();
            let playlist = id.and_then(|id| collection.playlist(id));
            (playlist.map(|p| p.name.clone()).unwrap_or_default(), playlist.and_then(|p| p.rules.clone()))
        };
        let rules = rules.unwrap_or_else(|| Rules { conditions: vec![Condition::default()], ..Default::default() });
        let dialog = self.window.global::<Dialog>();
        dialog.set_name(name.into());
        dialog.set_any(rules.any);
        dialog.set_sort(FIELDS.iter().position(|(_, field)| *field == rules.sort).unwrap_or(0) as i32);
        dialog.set_descending(rules.descending);
        dialog.set_limit(rules.limit.map(|limit| limit.to_string()).unwrap_or_default().into());
        self.change_rules(|shown| *shown = rules.conditions);
        self.open_dialog(Task::EditRules(id), DialogKind::Rules, "Smart playlist", "Save");
    }

    fn change_rules(&self, change: impl FnOnce(&mut Vec<Condition>)) {
        change(&mut self.rules.borrow_mut());
        let rules: Vec<Rule> = self
            .rules
            .borrow()
            .iter()
            .map(|rule| {
                let known = operators(rule.field);
                Rule {
                    field: FIELDS.iter().position(|(_, field)| *field == rule.field).unwrap_or(0) as i32,
                    operator: known.iter().position(|(_, operator)| *operator == rule.operator).unwrap_or(0) as i32,
                    operators: text_model(known.iter().map(|(name, _)| *name)),
                    value: rule.value.as_str().into(),
                    valued: rule.field != Field::Favorite,
                }
            })
            .collect();
        self.window.global::<Dialog>().set_rules(ModelRc::new(VecModel::from(rules)));
    }

    // --- Tags and files --------------------------------------------------------------------

    fn edit_tags(&self, tracks: Vec<u32>) {
        if tracks.is_empty() || self.window.global::<Shelf>().get_scanning() {
            return;
        }
        let library = self.library.borrow().clone();
        let all: Vec<[String; 8]> = tracks.iter().map(|id| tag_values(&library.tracks()[*id as usize])).collect();
        let same = |field: usize| all.iter().all(|values| values[field] == all[0][field]);
        let fields = 0..all[0].len();
        let dialog = self.window.global::<Dialog>();
        dialog.set_values(text_model(fields.clone().map(|f| if same(f) { all[0][f].as_str() } else { "" })));
        dialog.set_hints(text_model(fields.map(|f| if same(f) { "" } else { "Several values, left as they are" })));
        dialog.set_cover("".into());
        let title = if all.len() == 1 { "Edit tags".to_string() } else { format!("Edit the tags of {} tracks", all.len()) };
        self.open_dialog(Task::EditTags(self.paths(&tracks), None), DialogKind::Tags, &title, "Write to files");
    }

    fn choose_cover(&self) {
        std::thread::spawn(|| {
            let dialog = rfd::FileDialog::new().set_title("Choose a cover").add_filter("Pictures", &["jpg", "jpeg", "png"]);
            if let Some(file) = dialog.pick_file() {
                on_ui(move |app| {
                    if let Task::EditTags(_, cover) = &mut *app.task.borrow_mut() {
                        app.window.global::<Dialog>().set_cover(file.file_name().unwrap_or_default().to_string_lossy().as_ref().into());
                        *cover = Some(file);
                    }
                });
            }
        });
    }

    fn write_tags(self: &Rc<Self>, paths: Vec<String>, cover: Option<PathBuf>) {
        let dialog = self.window.global::<Dialog>();
        let values: Vec<String> = dialog.get_values().iter().map(Into::into).collect();
        let hints: Vec<SharedString> = dialog.get_hints().iter().collect();
        let library = self.library.borrow().clone();
        let before: Vec<[String; 8]> = shelf::find(&library, paths.iter())
            .iter()
            .map(|id| tag_values(&library.tracks()[*id as usize]))
            .collect();
        let Some(first) = before.first() else { return };
        // Only what was changed is written: an empty field that hid several values was not.
        let changed = |field: usize| {
            let kept = if hints[field].is_empty() { values[field] == first[field] } else { values[field].is_empty() };
            (!kept).then(|| values[field].clone())
        };
        let changes = Changes {
            title: changed(0),
            artist: changed(1),
            album: changed(2),
            album_artist: changed(3),
            genre: changed(4),
            year: changed(5),
            track: changed(6),
            disc: changed(7),
            cover,
        };
        if changes == Changes::default() {
            return;
        }
        self.scan(move |library| {
            let mut problem = None;
            let mut written = Vec::new();
            for path in paths {
                match tags::write(Path::new(&path), &changes) {
                    Ok(()) => written.push(path),
                    Err(error) => problem = Some(format!("{path}: {error}")),
                }
            }
            library.reread(&written)?;
            if let Some(problem) = problem {
                on_ui(move |app| app.notice(&format!("Tags not written. {problem}")));
            }
            Ok(())
        });
    }

    fn show_file(&self, id: Option<u32>) {
        let Some(path) = id.and_then(|id| self.paths(&[id]).pop()) else { return };
        let Some(folder) = Path::new(&path).parent() else { return };
        let opener = if cfg!(target_os = "windows") {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        match std::process::Command::new(opener).arg(folder).spawn() {
            // Waited for elsewhere, so that it does not stay as a zombie.
            Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
            Err(error) => self.notice(&format!("{opener}: {error}")),
        }
    }

    pub(super) fn show_info(&self) {
        let library = self.library.borrow().clone();
        let current = self.queue.borrow().current();
        let track = current.and_then(|id| library.tracks().get(id as usize));
        let mut facts = Vec::new();
        if let Some(track) = track {
            let mut fact = |name: &str, value: Option<String>| {
                if let Some(value) = value.filter(|value| !value.is_empty()) {
                    facts.push(Fact { name: name.into(), value: value.into() });
                }
            };
            let of = |number: Option<u32>, total: Option<u32>| {
                number.map(|n| total.map_or(n.to_string(), |total| format!("{n} of {total}")))
            };
            fact("Artist", Some(track.artist.clone()));
            fact("Album", Some(track.album.clone()));
            fact("Album artist", track.album_artist.clone());
            fact("Genre", track.genre.clone());
            fact("Year", track.year.map(|y| y.to_string()));
            fact("Track", of(track.track_number, track.track_total));
            fact("Disc", of(track.disc_number, track.disc_total));
            fact("Length", Some(clock(track.duration)));
            fact("Codec", Some(track.format.to_uppercase()));
            fact("Sample rate", track.sample_rate.map(|r| format!("{} kHz", f64::from(r) / 1000.0)));
            fact("Bit depth", track.bit_depth.map(|b| format!("{b}-bit")));
            fact("Bitrate", track.bitrate.map(|b| format!("{} kbps", b / 1000)));
            fact("Channels", track.channels.map(|c| c.to_string()));
            let collection = self.collection.borrow();
            let loudness = collection.loudness.get(&track.path);
            fact("Loudness", loudness.map(|l| format!("{:.1} LUFS", l.lufs)));
            fact("Plays", collection.plays.get(&track.path).map(|p| p.count.to_string()));
            fact("File", Some(track.path.clone()));
        }
        self.window.global::<Info>().set_facts(ModelRc::new(VecModel::from(facts)));
    }

    // --- Moving around ---------------------------------------------------------------------

    /// Shows the playing track in the list on screen, or in the whole library when it is not there.
    fn locate(self: &Rc<Self>) {
        let Some(current) = self.queue.borrow().current() else { return };
        let row = || self.tracks.ids().iter().position(|id| *id == current);
        let shelf = self.window.global::<Shelf>();
        shelf.set_page(crate::Page::Library);
        let found = row().or_else(|| {
            *self.search.borrow_mut() = String::new();
            self.open_tab(Tab::Tracks);
            row()
        });
        if let Some(row) = found {
            shelf.set_reveal(row as i32);
            shelf.set_reveal_count(shelf.get_reveal_count() + 1);
            self.window.global::<Shelf>().set_selected(self.tracks.select(row, false, false) as i32);
        }
    }

    fn open_group_of(self: &Rc<Self>, tab: Tab, row: usize) {
        let Some(track) = self.tracks.ids().get(row).copied() else { return };
        *self.search.borrow_mut() = String::new();
        self.open_tab(tab);
        let found = self.groups.groups.borrow().iter().position(|group| group.tracks.contains(&track));
        if let Some(index) = found {
            self.open_group(index);
        }
    }

    pub(super) fn sleep_in(&self, minutes: i32) {
        self.sleep_at.set((minutes > 0).then(|| std::time::Instant::now() + std::time::Duration::from_secs(minutes as u64 * 60)));
        self.follow_sleep();
    }

    /// Returns whether the time has come to pause.
    pub(super) fn follow_sleep(&self) -> bool {
        let left = self.sleep_at.get().map(|at| at.saturating_duration_since(std::time::Instant::now()));
        let over = left.is_some_and(|left| left.is_zero());
        if over {
            self.sleep_at.set(None);
        }
        let text: SharedString = left.filter(|_| !over).map(|left| clock(left.as_secs_f64().ceil()).into()).unwrap_or_default();
        self.show(|player: &Player| {
            if player.get_sleep() != text {
                player.set_sleep(text.clone());
            }
        });
        over
    }

    pub(super) fn detail_kind(&self) -> DetailKind {
        let Some(list) = self.opened_list.get() else { return DetailKind::Plain };
        let groups = self.groups.groups.borrow();
        let found = groups.iter().filter_map(|group| group.list).find(|(found, _)| *found == list);
        found.map_or(DetailKind::Plain, |(_, kind)| kind)
    }
}
