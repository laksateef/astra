//! What is around the lists: the name of what is open, the pinned playlists, the blurred covers
//! and the way of the sound.

use std::rc::Rc;

use slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};

use super::App;
use crate::art::SMALL;
use crate::backdrop::{self, Style};
use crate::settings::Normalization;
use crate::shelf::{self, Group, List};
use crate::{Fact, Player, Shelf, Status, Tab, Theme};

/// Height of the band carrying the name of an opened group.
const HERO: f32 = 132.0;

fn rgb(color: slint::Color) -> [u8; 3] {
    [color.red(), color.green(), color.blue()]
}

fn plural(number: usize, name: &str) -> String {
    format!("{number} {name}{}", if number == 1 { "" } else { "s" })
}

pub(super) fn layout_name(channels: u64) -> String {
    match channels {
        1 => "Mono".into(),
        2 => "Stereo".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => format!("{n} channels"),
    }
}

impl App {
    /// The words above and below the name of the opened group.
    pub(super) fn show_detail_words(self: &Rc<Self>, group: &Group) {
        let library = self.library.borrow().clone();
        let shelf = self.window.global::<Shelf>();
        let tab = shelf.get_tab();
        let name = match tab {
            Tab::Albums => "ALBUM",
            Tab::Artists => "ARTIST",
            Tab::Genres => "GENRE",
            Tab::Years => "YEAR",
            Tab::Folders => "FOLDER",
            _ => match self.detail_kind() {
                crate::DetailKind::Rules => "SMART PLAYLIST",
                _ => "PLAYLIST",
            },
        };
        let tracks = library.tracks();
        let of = |id: &u32| &tracks[*id as usize];
        let summary = shelf::summary(&library, &group.tracks);
        let mut albums: Vec<(Option<u32>, &str, Vec<u32>)> = Vec::new();
        if tab == Tab::Artists {
            for id in &group.tracks {
                let key = of(id).album_identity_key.as_str();
                match albums.iter_mut().find(|(_, found, _)| *found == key) {
                    Some((_, _, ids)) => ids.push(*id),
                    None => albums.push((of(id).year, key, vec![*id])),
                }
            }
            albums.sort_by_key(|album| std::cmp::Reverse(album.0));
        }
        let about = match tab {
            Tab::Albums => {
                let year = group.tracks.iter().find_map(|id| of(id).year).map(|year| format!(" · {year}"));
                format!("{}{} · {summary}", group.subtitle, year.unwrap_or_default())
            }
            Tab::Artists => format!("{} · {summary}", plural(albums.len(), "album")),
            _ => summary,
        };
        shelf.set_detail_name(name.into());
        shelf.set_detail_about(about.into());
        shelf.set_show_number(tab == Tab::Albums);
        shelf.set_show_artist(tab != Tab::Artists);
        shelf.set_show_album(tab != Tab::Albums);

        let cards: Vec<crate::Group> = albums
            .into_iter()
            .map(|(year, _, ids)| {
                let first = of(&ids[0]);
                let weak = Rc::downgrade(self);
                let shown = group.clone();
                let art = self.covers.get(&library, first.artwork_hash.as_ref(), crate::art::LARGE, move || {
                    let Some(app) = weak.upgrade() else { return };
                    if app.window.global::<Shelf>().get_detail().title == shown.title.as_str() {
                        app.show_detail_words(&shown);
                    }
                });
                crate::Group {
                    title: first.album.as_str().into(),
                    subtitle: year.map(|year| year.to_string()).unwrap_or_default().into(),
                    detail: plural(ids.len(), "track").into(),
                    art,
                    // A track of the album, to open it by.
                    index: ids[0] as i32,
                    depth: 0,
                    branch: crate::BranchKind::Closed,
                }
            })
            .collect();
        shelf.set_albums(ModelRc::new(VecModel::from(cards)));
        *self.hero_art.borrow_mut() = group.artwork.clone();
        self.show_hero();
    }

    /// The default lists of columns, outside an opened group.
    pub(super) fn show_plain_columns(&self) {
        let shelf = self.window.global::<Shelf>();
        shelf.set_show_number(false);
        shelf.set_show_artist(true);
        shelf.set_show_album(true);
        shelf.set_albums(ModelRc::default());
        shelf.set_detail_backdrop(Image::default());
        shelf.set_pinned_open(-1);
    }

    pub(super) fn show_hero(self: &Rc<Self>) {
        let shelf = self.window.global::<Shelf>();
        let hash = self.hero_art.borrow().clone();
        if !shelf.get_detail_open() || hash.is_none() {
            return shelf.set_detail_backdrop(Image::default());
        }
        let library = self.library.borrow().clone();
        let weak = Rc::downgrade(self);
        let art = self.covers.get(&library, hash.as_ref(), SMALL, move || {
            if let Some(app) = weak.upgrade() {
                app.show_hero();
            }
        });
        let theme = self.window.global::<Theme>();
        let page = if theme.get_light() { rgb(theme.get_background()) } else { [4, 7, 11] };
        shelf.set_detail_backdrop(backdrop::paint(&art, self.page_width.get(), HERO, Style::Hero { page }));
    }

    /// The blurred cover of the full screen and of the mini player.
    pub(super) fn show_backdrops(self: &Rc<Self>) {
        let library = self.library.borrow().clone();
        let current = self.queue.borrow().current();
        let hash = current.and_then(|id| library.tracks().get(id as usize)?.artwork_hash.clone());
        let weak = Rc::downgrade(self);
        let art = self.covers.get(&library, hash.as_ref(), SMALL, move || {
            if let Some(app) = weak.upgrade() {
                app.show_backdrops();
            }
        });
        let accent = rgb(self.window.global::<Theme>().get_accent());
        let paint = |(width, height): (f32, f32)| backdrop::paint(&art, width, height, Style::Stage { accent });
        let main = self.window.global::<Player>();
        main.set_backdrop(if main.get_fullscreen() { paint(self.stage_size.get()) } else { Image::default() });
        if let Some(mini) = self.mini.borrow().as_ref() {
            mini.global::<Player>().set_backdrop(paint(self.mini_size.get()));
        }
    }

    /// The favorites and the listener's own playlists, for the side bar.
    fn pinned_lists(&self) -> Vec<Group> {
        let mut lists = shelf::playlists(&self.library.borrow(), &self.collection.borrow(), "");
        lists.retain(|group| matches!(group.list, Some((List::Favorites | List::Own(_), _))));
        lists
    }

    pub(super) fn show_pinned(self: &Rc<Self>) {
        let library = self.library.borrow().clone();
        let shelf = self.window.global::<Shelf>();
        let opened = self.opened_list.get().filter(|_| shelf.get_detail_open());
        let mut place = -1;
        let pinned: Vec<crate::Group> = self
            .pinned_lists()
            .iter()
            .enumerate()
            .map(|(index, group)| {
                if opened.is_some() && group.list.map(|(list, _)| list) == opened {
                    place = index as i32;
                }
                let weak = Rc::downgrade(self);
                let art = self.covers.get(&library, group.artwork.as_ref(), SMALL, move || {
                    if let Some(app) = weak.upgrade() {
                        app.show_pinned();
                    }
                });
                group.view(art, index)
            })
            .collect();
        shelf.set_pinned(ModelRc::new(VecModel::from(pinned)));
        shelf.set_pinned_open(place);
    }

    pub(super) fn open_pinned(self: &Rc<Self>, index: usize) {
        let Some((list, _)) = self.pinned_lists().get(index).and_then(|group| group.list) else { return };
        self.open_tab(Tab::Playlists);
        self.open_list(list);
    }

    /// The steps of the sound, from the file to the speakers.
    pub(super) fn show_pipeline(&self) {
        let library = self.library.borrow().clone();
        let current = self.queue.borrow().current();
        let track = current.and_then(|id| library.tracks().get(id as usize));
        let (gain, origin) = self.gain_and_origin(current);
        let mode = self.settings.borrow().normalization;
        let source = track.map_or("Nothing playing".to_string(), |t| {
            let rate = t.sample_rate.map(|r| format!("{}", f64::from(r) / 1000.0)).unwrap_or_default();
            let depth = t.bit_depth.map(|b| format!("{b}/")).unwrap_or_default();
            format!("{} {depth}{rate}", t.format.to_uppercase())
        });
        let decoder = match track.map(|t| (t.format.to_lowercase(), t.channels.unwrap_or(2))) {
            Some((format, _)) if format == "opus" => "libopus",
            Some((format, channels)) if channels > 2 && matches!(format.as_str(), "m4a" | "aac" | "ogg") => "karbon",
            Some(_) => "Symphonia",
            None => "–",
        };
        let loudness = match mode {
            Normalization::Off => "Off".to_string(),
            _ if origin.is_empty() => "Measuring".to_string(),
            _ => format!("{:+.1} dB", gain.stereo),
        };
        let device = self.settings.borrow().device.clone().unwrap_or_else(|| "System default".into());
        self.send(move |engine| {
            let state = engine.call(astra_core::engine::Command::Snapshot).unwrap_or_default();
            super::on_ui(move |app| {
                let number = |key: &str| state[key].as_u64();
                let map = match (number("channels"), number("outputChannels")) {
                    (Some(from), Some(to)) => format!("{} → {}", layout_name(from), layout_name(to)),
                    _ => "–".into(),
                };
                let output = match number("outputRate") {
                    Some(rate) => format!("{} kHz", rate as f64 / 1000.0),
                    None => device.clone(),
                };
                let fact = |name: &str, value: &str| Fact { name: name.into(), value: SharedString::from(value) };
                let steps = vec![
                    fact("Source", &source),
                    fact("Decoder", decoder),
                    fact("Hardware Map", &map),
                    fact("Normalization", &loudness),
                    fact("Output", &output),
                ];
                app.window.global::<Status>().set_pipeline(ModelRc::new(VecModel::from(steps)));
            });
        });
    }
}
