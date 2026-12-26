//! Ties the interface to the player and the library. Everything here runs on the window
//! thread; what may take time runs elsewhere and comes back through `on_ui`.

mod lists;
mod look;
mod stats;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::collection::{Collection, Condition};
use astra_core::dsp::{Band as DspBand, DspConfig};
use astra_core::engine::{self, Command, Engine};
use astra_core::library::{self, Library};
use astra_core::lyrics::{self, Lyrics};
use astra_core::{heap, source, usage};
use serde_json::Value;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};

use crate::art::{Covers, HUGE, LARGE};
use crate::queue::{Queue, Repeat};
use crate::settings::{Normalization, Settings, BANDS};
use crate::shelf::{self, clock, GroupList, List, TrackList};
use crate::{
    Band, DetailKind, Frame, LyricLine, LyricsWindow, MainWindow, MiniWindow, Player, Preferences, Shelf, Sort, Sound, Status,
    Tab, Words,
};

/// Gains of the ten bands, in decibels.
const PRESETS: [(&str, [f32; BANDS.len()]); 6] = [
    ("Flat", [0.0; BANDS.len()]),
    ("Bass boost", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0]),
    ("Vocal", [-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0, -1.0]),
    ("Electronic", [5.0, 4.0, 1.0, 0.0, -2.0, 1.0, 0.0, 1.0, 4.0, 5.0]),
    ("Loudness", [5.0, 3.0, 0.0, 0.0, -1.0, 0.0, -1.0, 0.0, 3.0, 5.0]),
];

type AudioJob = Box<dyn FnOnce(&Engine) + Send>;

#[derive(Default)]
struct Playback {
    /// Raised for each track asked for, so that late answers about earlier ones are ignored.
    epoch: Cell<u64>,
    /// Whether the engine holds the current track (not so after a restart).
    loaded: Cell<bool>,
    playing: Cell<bool>,
    sequence: Cell<Option<u64>>,
    position: Cell<f64>,
}

pub struct App {
    window: MainWindow,
    mini: RefCell<Option<MiniWindow>>,
    lyrics_window: RefCell<Option<LyricsWindow>>,
    collection: Rc<RefCell<Collection>>,
    collection_changed: Cell<bool>,
    /// The playlist whose tracks are on screen.
    opened_list: Cell<Option<List>>,
    /// What the open dialog is for, and the rules it shows.
    task: RefCell<lists::Task>,
    rules: RefCell<Vec<Condition>>,
    /// Time spent on `heard_path` since it started.
    heard_path: RefCell<Option<String>>,
    heard_seconds: Cell<f64>,
    heard_since: Cell<u64>,
    stats_waiting: Cell<bool>,
    sleep_at: Cell<Option<Instant>>,
    devices: RefCell<Vec<String>>,
    audio: Sender<AudioJob>,
    library: RefCell<Arc<Library>>,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    settings: RefCell<Settings>,
    queue: RefCell<Queue>,
    playback: Playback,
    covers: Rc<Covers>,
    tracks: Rc<TrackList>,
    groups: Rc<GroupList>,
    queue_list: Rc<TrackList>,
    bands: Rc<VecModel<Band>>,
    search: RefCell<String>,
    columns: Cell<usize>,
    levels: RefCell<Vec<f32>>,
    waveform_size: Cell<(f32, f32)>,
    lyrics: RefCell<Option<Lyrics>>,
    /// Track whose lyrics were looked up.
    lyrics_of: Cell<Option<u32>>,
    changed: Cell<bool>,
    /// Files to play once the folders given with them are in the library.
    opening: RefCell<Vec<PathBuf>>,
    #[cfg(target_os = "linux")]
    media: crate::media::Media,
    timers: RefCell<Vec<Timer>>,
}

thread_local!(static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) });

/// Runs `action` on the window thread, from any thread.
fn on_ui(action: impl FnOnce(&Rc<App>) + Send + 'static) {
    slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with_borrow(Clone::clone) {
            action(&app);
        }
    })
    .ok();
}

fn quality(track: &library::Track) -> String {
    let rate = track.sample_rate.map(|r| format!(" · {} kHz", f64::from(r) / 1000.0)).unwrap_or_default();
    let depth = track.bit_depth.map(|b| format!(" · {b}-bit")).unwrap_or_default();
    format!("{}{rate}{depth}", track.format.to_uppercase())
}

/// Bars as wide as Astra's, in white: the interface colors them.
fn draw_waveform(levels: &[f32], width: u32, height: u32, scale: f32) -> Image {
    let (bar, step) = ((3.0 * scale).round().max(1.0) as u32, (5.0 * scale).round().max(2.0) as u32);
    let bars = (width / step).max(1) as usize;
    let peak = levels.iter().copied().fold(1e-4, f32::max);
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
    let row = width as usize;
    let data = pixels.make_mut_slice();
    for index in 0..bars {
        let range = index * levels.len() / bars..((index + 1) * levels.len() / bars).max(index * levels.len() / bars + 1);
        let level = levels.get(range).unwrap_or(&[]).iter().copied().fold(0.0, f32::max) / peak;
        let tall = ((level * height as f32) as u32).clamp(bar.min(height), height);
        let (left, top) = (index as u32 * step, (height - tall) / 2);
        for y in top..top + tall {
            for x in left..(left + bar).min(width) {
                data[y as usize * row + x as usize] = Rgba8Pixel { r: 255, g: 255, b: 255, a: 255 };
            }
        }
    }
    Image::from_rgba8_premultiplied(pixels)
}

impl App {
    pub fn start(data_dir: PathBuf, cache_dir: PathBuf, arguments: Vec<PathBuf>) -> Result<Rc<Self>, slint::PlatformError> {
        let window = MainWindow::new()?;
        let library = Arc::new(Library::open(&data_dir, &cache_dir));
        let settings = Settings::open(&data_dir.join("native.json"));

        let (audio, jobs) = mpsc::channel::<AudioJob>();
        std::thread::spawn(move || {
            let engine = Engine::start(|event| on_ui(move |app| app.engine_event(&event)));
            jobs.into_iter().for_each(|job| job(&engine));
        });

        let covers = Rc::new(Covers::new(|hash, size, pixels| on_ui(move |app| app.covers.loaded(hash, size, pixels))));
        let collection = Rc::new(RefCell::new(Collection::open(&data_dir)));
        let app = Rc::new(Self {
            lyrics_window: RefCell::default(),
            collection_changed: Cell::default(),
            opened_list: Cell::default(),
            task: RefCell::default(),
            rules: RefCell::default(),
            heard_path: RefCell::default(),
            heard_seconds: Cell::default(),
            heard_since: Cell::default(),
            stats_waiting: Cell::default(),
            sleep_at: Cell::default(),
            devices: RefCell::default(),
            tracks: TrackList::new(covers.clone(), library.clone(), collection.clone()),
            groups: GroupList::new(covers.clone(), library.clone()),
            queue_list: TrackList::new(covers.clone(), library.clone(), collection.clone()),
            collection,
            bands: Rc::default(),
            window,
            mini: RefCell::default(),
            audio,
            library: RefCell::new(library),
            data_dir,
            cache_dir,
            settings: RefCell::new(settings),
            queue: RefCell::default(),
            playback: Playback::default(),
            covers,
            search: RefCell::default(),
            columns: Cell::new(1),
            levels: RefCell::default(),
            waveform_size: Cell::default(),
            lyrics: RefCell::default(),
            lyrics_of: Cell::default(),
            changed: Cell::default(),
            opening: RefCell::default(),
            #[cfg(target_os = "linux")]
            media: crate::media::Media::start(|request| on_ui(move |app| app.media_request(request))),
            timers: RefCell::default(),
        });
        APP.set(Some(app.clone()));
        app.connect();
        app.restore();
        app.open_arguments(arguments);
        Ok(app)
    }

    pub fn run(self: &Rc<Self>) -> Result<(), slint::PlatformError> {
        self.window.show()?;
        slint::run_event_loop()?;
        self.finish_listening();
        self.save_settings();
        self.save_collection();
        APP.set(None);
        Ok(())
    }

    // --- Callbacks of the interface --------------------------------------------------------

    fn connect(self: &Rc<Self>) {
        macro_rules! on {
            ($global:expr, $setter:ident, |$app:ident $(, $argument:ident)*| $body:expr) => {{
                let weak = Rc::downgrade(self);
                $global.$setter(move |$($argument),*| {
                    if let Some($app) = weak.upgrade() { $body; }
                });
            }};
        }

        let shelf = self.window.global::<Shelf>();
        shelf.set_tracks(ModelRc::from(self.tracks.clone()));
        shelf.set_groups(ModelRc::from(self.groups.clone()));
        shelf.set_queue(ModelRc::from(self.queue_list.clone()));
        on!(shelf, on_open_tab, |app, tab| app.open_tab(tab));
        on!(shelf, on_sort_by, |app, sort| app.sort_by(sort));
        on!(shelf, on_search, |app, text| app.search_for(&text));
        on!(shelf, on_width_changed, |app, width| app.set_width(width));
        on!(shelf, on_open_group, |app, index| app.open_group(index as usize));
        on!(shelf, on_close_group, |app| app.close_group());
        on!(shelf, on_play, |app, index| app.play_list(app.tracks.ids(), Some(index as usize)));
        on!(shelf, on_play_all, |app, shuffled| app.play_all(shuffled));
        on!(shelf, on_play_next, |app, index| app.enqueue(app.tracks.concerned_tracks(index as usize), true));
        on!(shelf, on_enqueue, |app, index| app.enqueue(app.tracks.concerned_tracks(index as usize), false));
        on!(shelf, on_sort_groups, |app, sort| {
            app.window.global::<Shelf>().set_group_sort(sort);
            app.refresh_library();
        });
        on!(shelf, on_toggle_column, |app, column| app.toggle_column(column));
        on!(shelf, on_queue_move, |app, from, to| app.move_in_queue(from as usize, to.max(0) as usize));
        on!(shelf, on_queue_play, |app, index| app.play_at(index as usize, 0.0, true));
        on!(shelf, on_queue_remove, |app, index| app.remove_from_queue(index as usize));
        on!(shelf, on_queue_clear, |app| app.clear_queue());

        let words = self.window.global::<Words>();
        on!(words, on_refresh, |app| app.look_for_lyrics());
        on!(words, on_import, |app| app.import_lyrics());
        on!(words, on_shift, |app, seconds| app.shift_lyrics(f64::from(seconds)));

        let sound = self.window.global::<Sound>();
        sound.set_bands(ModelRc::from(self.bands.clone()));
        on!(sound, on_toggle, |app| app.change_sound(|s| s.eq_enabled = !s.eq_enabled));
        on!(sound, on_set_preamp, |app, gain| app.change_sound(|s| s.eq_preamp = gain));
        on!(sound, on_set_band, |app, index, gain| app.change_sound(|s| s.eq_gains[index as usize] = gain));
        on!(sound, on_choose_preset, |app, index| app.change_sound(|s| {
            s.eq_enabled = true;
            let index = index as usize;
            s.eq_gains = PRESETS.get(index).map_or_else(|| s.eq_saved[index - PRESETS.len()].1, |(_, gains)| *gains);
        }));
        on!(sound, on_save_preset, |app| app.ask_name(lists::Task::SavePreset, "Save as a preset", "", "Save"));
        on!(sound, on_delete_preset, |app| app.change_sound(|s| {
            let gains = s.eq_gains;
            s.eq_saved.retain(|(_, saved)| *saved != gains);
        }));

        let preferences = self.window.global::<Preferences>();
        preferences.set_version(env!("CARGO_PKG_VERSION").into());
        on!(preferences, on_add_folder, |app| app.choose_folder());
        on!(preferences, on_remove_folder, |app, index| app.remove_folder(index as usize));
        on!(preferences, on_rescan, |app| app.scan(|library| library.rescan().map(drop)));
        on!(preferences, on_toggle_online_lyrics, |app| app.toggle_online_lyrics());
        on!(preferences, on_refresh_devices, |app| app.look_for_devices());
        on!(preferences, on_choose_device, |app, index| app.choose_device(index as usize));
        on!(preferences, on_choose_normalization, |app, mode| app.change_gain(|s| {
            s.normalization = [Normalization::Off, Normalization::Track, Normalization::Album][mode as usize];
        }));
        on!(preferences, on_set_loudness_target, |app, target| app.change_gain(|s| s.loudness_target = target));
        on!(preferences, on_toggle_limiter, |app| {
            app.change_sound(|s| s.limiter = !s.limiter);
            app.show_preferences();
        });
        on!(preferences, on_toggle_fade, |app| {
            let on = !app.settings.borrow().fade;
            app.settings.borrow_mut().fade = on;
            app.changed.set(true);
            app.send(move |engine| drop(engine.call(Command::SetFade(on))));
            app.show_preferences();
        });

        let frame = self.window.global::<Frame>();
        on!(frame, on_drag, |app| app.window.window().with_winit_window(|w| w.drag_window().ok()));
        on!(frame, on_minimize, |app| app.window.window().set_minimized(true));
        on!(frame, on_toggle_maximize, |app| {
            let window = app.window.window();
            window.set_maximized(!window.is_maximized());
        });
        on!(frame, on_close, |_app| slint::quit_event_loop().ok());
        self.window.window().on_close_requested(|| {
            slint::quit_event_loop().ok();
            slint::CloseRequestResponse::HideWindow
        });
        self.connect_player(self.window.global::<Player>());
        self.connect_lists();
        self.connect_look();
        self.connect_stats();

        let mut timers = self.timers.borrow_mut();
        let mut every = |seconds: u64, action: fn(&Rc<App>)| {
            let (timer, weak) = (Timer::default(), Rc::downgrade(self));
            timer.start(TimerMode::Repeated, Duration::from_secs(seconds), move || {
                if let Some(app) = weak.upgrade() {
                    action(&app);
                }
            });
            timers.push(timer);
        };
        every(5, |app| {
            if app.changed.replace(false) {
                app.save_settings();
            }
            app.save_collection();
        });
        every(1, |app| {
            if app.sleep_at.get().is_some() && app.follow_sleep() && app.playback.playing.get() {
                app.toggle_play();
            }
        });
        drop(timers);

        std::thread::spawn(|| {
            let meter = usage::Meter::default();
            loop {
                if let Ok(reading) = meter.read() {
                    let number = |key: &str| reading[key].as_f64().unwrap_or_default();
                    let (cpu, memory) = (number("cpuPercent"), number("footprintMb"));
                    on_ui(move |app| {
                        let status = app.window.global::<Status>();
                        status.set_cpu(format!("{cpu:.1}%").into());
                        status.set_memory(format!("{memory:.0} MB").into());
                    });
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }

    /// The same controls exist in the main window and in the mini player.
    fn connect_player(self: &Rc<Self>, player: Player) {
        macro_rules! on {
            ($setter:ident, |$app:ident $(, $argument:ident)*| $body:expr) => {{
                let weak = Rc::downgrade(self);
                player.$setter(move |$($argument),*| {
                    if let Some($app) = weak.upgrade() { $body; }
                });
            }};
        }
        on!(on_toggle_play, |app| app.toggle_play());
        on!(on_next, |app| app.skip());
        on!(on_previous, |app| app.previous());
        on!(on_seek, |app, share| app.seek(f64::from(share) * app.duration()));
        on!(on_seek_to, |app, seconds| app.seek(f64::from(seconds)));
        on!(on_set_volume, |app, volume| app.change_volume(|s| {
            s.volume = volume;
            s.muted = false;
        }));
        on!(on_toggle_mute, |app| app.change_volume(|s| s.muted = !s.muted));
        on!(on_toggle_shuffle, |app| app.toggle_shuffle());
        on!(on_cycle_repeat, |app| app.cycle_repeat());
        on!(on_toggle_mini, |app| app.toggle_mini());
        on!(on_toggle_lyrics_window, |app| app.toggle_lyrics_window());
        on!(on_toggle_fullscreen, |app| app.toggle_fullscreen());
        on!(on_toggle_favorite, |app| {
            let current = app.queue.borrow().current();
            app.toggle_favorites(current.into_iter().collect());
        });
        on!(on_rate, |app, stars| {
            let current = app.queue.borrow().current();
            app.rate(current.into_iter().collect(), stars);
        });
        on!(on_sleep_in, |app, minutes| app.sleep_in(minutes));
        on!(on_waveform_size, |app, width, height| {
            app.waveform_size.set((width, height));
            app.show_waveform();
        });
    }

    /// Applies `change` to what each open window shows of the player.
    fn show(&self, change: impl Fn(&Player)) {
        change(&self.window.global::<Player>());
        if let Some(mini) = self.mini.borrow().as_ref() {
            change(&mini.global::<Player>());
        }
    }

    fn notice(&self, text: &str) {
        self.window.global::<Status>().set_notice(text.into());
    }

    // --- Library ---------------------------------------------------------------------------

    /// Shows the current tab again, with the group that was open if it still exists.
    fn refresh_library(self: &Rc<Self>) {
        let shelf = self.window.global::<Shelf>();
        let library = self.library.borrow().clone();
        let search = self.search.borrow().clone();
        let tab = shelf.get_tab();
        let opened = shelf.get_detail_open().then(|| shelf.get_detail());
        let sorted = shelf.get_detail_sorted();
        shelf.set_detail_open(false);
        shelf.set_selected(0);
        if tab == Tab::Tracks {
            let ids = {
                let collection = self.collection.borrow();
                shelf::sorted_tracks(&library, &collection, &search, shelf.get_sort(), shelf.get_descending())
            };
            shelf.set_summary(shelf::summary(&library, &ids).into());
            shelf.set_empty(ids.is_empty());
            self.groups.show(&library, Vec::new(), 1);
            self.tracks.show(&library, ids);
            return;
        }
        let groups = if tab == Tab::Playlists {
            shelf::playlists(&library, &self.collection.borrow(), &search)
        } else {
            shelf::groups(&library, tab, &search, shelf.get_group_sort())
        };
        self.show_group_summary(groups.len());
        shelf.set_empty(groups.is_empty());
        self.tracks.show(&library, Vec::new());
        let columns = if matches!(tab, Tab::Albums | Tab::Playlists) { self.columns.get() } else { 1 };
        shelf.set_columns(columns as i32);
        let again = opened.and_then(|opened| match self.opened_list.get() {
            Some(list) => groups.iter().position(|group| group.list.is_some_and(|(found, _)| found == list)),
            None => groups.iter().position(|g| opened.title == g.title.as_str() && opened.subtitle == g.subtitle.as_str()),
        });
        self.groups.show(&library, groups, columns);
        if let Some(index) = again {
            self.open_group(index);
            if sorted {
                self.sort_detail();
            }
        }
    }

    fn show_group_summary(&self, count: usize) {
        let shelf = self.window.global::<Shelf>();
        shelf.set_summary(format!("{count} {}", match shelf.get_tab() {
            Tab::Albums => "albums",
            Tab::Artists => "artists",
            Tab::Genres => "genres",
            Tab::Years => "years",
            Tab::Playlists => "playlists",
            _ => "folders",
        }).into());
    }

    fn open_tab(self: &Rc<Self>, tab: Tab) {
        let shelf = self.window.global::<Shelf>();
        shelf.set_detail_open(false);
        shelf.set_tab(tab);
        // Cleared by what jumps from a search to something it may not contain.
        shelf.set_search_text(self.search.borrow().as_str().into());
        self.refresh_library();
    }

    fn toggle_column(&self, column: Sort) {
        {
            let mut settings = self.settings.borrow_mut();
            let shown = match column {
                Sort::Year => &mut settings.show_year,
                Sort::Rating => &mut settings.show_rating,
                Sort::Plays => &mut settings.show_plays,
                _ => &mut settings.show_added,
            };
            *shown = !*shown;
        }
        self.changed.set(true);
        self.show_columns();
    }

    fn show_columns(&self) {
        let (settings, shelf) = (self.settings.borrow(), self.window.global::<Shelf>());
        shelf.set_show_year(settings.show_year);
        shelf.set_show_rating(settings.show_rating);
        shelf.set_show_plays(settings.show_plays);
        shelf.set_show_added(settings.show_added);
    }

    fn sort_by(self: &Rc<Self>, sort: Sort) {
        let shelf = self.window.global::<Shelf>();
        let detail = shelf.get_detail_open();
        let active = shelf.get_sort() == sort && (!detail || shelf.get_detail_sorted());
        // What is counted is wanted from the most to the least first.
        let first = matches!(sort, Sort::Rating | Sort::Plays | Sort::Added | Sort::Year);
        shelf.set_descending(if active { !shelf.get_descending() } else { first });
        shelf.set_sort(sort);
        if detail {
            shelf.set_detail_sorted(true);
            self.sort_detail();
        } else {
            self.refresh_library();
        }
    }

    fn sort_detail(&self) {
        let shelf = self.window.global::<Shelf>();
        shelf.set_detail_sorted(true);
        let kept: std::collections::HashSet<u32> = self.tracks.ids().into_iter().collect();
        let library = self.library.borrow().clone();
        let mut ids = {
            let collection = self.collection.borrow();
            shelf::sorted_tracks(&library, &collection, "", shelf.get_sort(), shelf.get_descending())
        };
        ids.retain(|id| kept.contains(id));
        shelf.set_selected(0);
        self.tracks.show(&library, ids);
    }

    fn search_for(self: &Rc<Self>, text: &str) {
        *self.search.borrow_mut() = text.to_string();
        self.window.global::<Shelf>().set_detail_open(false);
        self.refresh_library();
    }

    fn set_width(&self, width: f32) {
        let columns = ((width - 18.0) / 200.0).max(2.0) as usize;
        self.columns.set(columns);
        let shelf = self.window.global::<Shelf>();
        if matches!(shelf.get_tab(), Tab::Albums | Tab::Playlists) {
            shelf.set_columns(columns as i32);
            self.groups.set_columns(columns);
        }
    }

    fn open_group(self: &Rc<Self>, index: usize) {
        let Some(group) = self.groups.groups.borrow().get(index).cloned() else { return };
        let library = self.library.borrow().clone();
        let shelf = self.window.global::<Shelf>();
        let (weak, shown) = (Rc::downgrade(self), group.clone());
        let art = self.covers.get(&library, group.artwork.as_ref(), LARGE, move || {
            let Some(app) = weak.upgrade() else { return };
            let shelf = app.window.global::<Shelf>();
            if shelf.get_detail_open() && shelf.get_detail().index == index as i32 {
                let library = app.library.borrow().clone();
                let art = app.covers.get(&library, shown.artwork.as_ref(), LARGE, || {});
                shelf.set_detail(shown.view(art, index));
            }
        });
        shelf.set_detail(group.view(art, index));
        shelf.set_detail_open(true);
        shelf.set_detail_sorted(false);
        shelf.set_selected(0);
        self.opened_list.set(group.list.map(|(list, _)| list));
        shelf.set_detail_kind(self.detail_kind());
        shelf.set_summary(shelf::summary(&library, &group.tracks).into());
        shelf.set_empty(group.tracks.is_empty());
        self.tracks.show(&library, group.tracks);
    }

    fn close_group(&self) {
        let shelf = self.window.global::<Shelf>();
        shelf.set_detail_open(false);
        shelf.set_detail_kind(DetailKind::Plain);
        shelf.set_selected(0);
        shelf.set_empty(false);
        self.opened_list.set(None);
        self.show_group_summary(self.groups.groups.borrow().len());
        self.tracks.show(&self.library.borrow().clone(), Vec::new());
    }

    fn show_folders(&self) {
        let library = self.library.borrow();
        let folders: Vec<SharedString> = library
            .folders()
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|folder| folder["path"].as_str().map(Into::into))
            .collect();
        self.window.global::<Preferences>().set_folders(ModelRc::new(VecModel::from(folders)));
    }

    fn choose_folder(&self) {
        std::thread::spawn(|| {
            if let Some(folder) = rfd::FileDialog::new().set_title("Add a music folder").pick_folder() {
                on_ui(move |app| app.scan(move |library| library.add_folder(&folder.to_string_lossy()).map(drop)));
            }
        });
    }

    fn remove_folder(&self, index: usize) {
        let folder = self.window.global::<Preferences>().get_folders().row_data(index);
        if let Some(folder) = folder {
            self.scan(move |library| library.remove_folder(&folder));
        }
    }

    /// Changes the library on another thread, working on a copy: the current one stays usable.
    fn scan(&self, change: impl FnOnce(&mut Library) -> Result<(), String> + Send + 'static) {
        let shelf = self.window.global::<Shelf>();
        if shelf.get_scanning() {
            return;
        }
        shelf.set_scanning(true);
        let (data_dir, cache_dir) = (self.data_dir.clone(), self.cache_dir.clone());
        std::thread::spawn(move || {
            let mut library = Library::open(&data_dir, &cache_dir);
            let result = change(&mut library);
            on_ui(move |app| {
                app.window.global::<Shelf>().set_scanning(false);
                match result {
                    Ok(()) => {
                        app.replace_library(library);
                        app.play_opened();
                    }
                    Err(error) => app.notice(&error),
                }
                heap::release();
            });
        });
    }

    fn replace_library(self: &Rc<Self>, library: Library) {
        let library = Arc::new(library);
        let old = self.library.replace(library.clone());
        let places: HashMap<&str, u32> =
            library.tracks().iter().enumerate().map(|(id, track)| (track.path.as_str(), id as u32)).collect();
        let moved: HashMap<u32, u32> = old
            .tracks()
            .iter()
            .enumerate()
            .filter_map(|(id, track)| Some((id as u32, *places.get(track.path.as_str())?)))
            .collect();
        self.queue.borrow_mut().remap(&moved);
        self.lyrics_of.set(self.lyrics_of.get().and_then(|id| moved.get(&id).copied()));
        self.refresh_library();
        self.show_folders();
        self.show_queue();
        self.show_names();
        self.show_marks();
    }

    // --- Queue -----------------------------------------------------------------------------

    fn show_queue(&self) {
        let queue = self.queue.borrow();
        self.queue_list.show(&self.library.borrow(), queue.tracks.clone());
        self.queue_list.set_playing_place((!queue.tracks.is_empty()).then_some(queue.at));
        self.tracks.set_playing(queue.current());
        self.window.global::<Shelf>().set_queue_length(queue.tracks.len() as i32);
        self.changed.set(true);
        drop(queue);
        self.show_up_next();
    }

    fn play_list(self: &Rc<Self>, tracks: Vec<u32>, at: Option<usize>) {
        if tracks.is_empty() {
            return;
        }
        self.queue.borrow_mut().set(tracks, at);
        self.show_queue();
        let at = self.queue.borrow().at;
        self.play_at(at, 0.0, true);
    }

    fn play_all(self: &Rc<Self>, shuffled: bool) {
        let shelf = self.window.global::<Shelf>();
        let tracks = if shelf.get_detail_open() || shelf.get_tab() == Tab::Tracks {
            self.tracks.ids()
        } else {
            self.groups.groups.borrow().iter().flat_map(|group| group.tracks.iter().copied()).collect()
        };
        self.play_tracks(tracks, shuffled);
    }

    fn play_tracks(self: &Rc<Self>, tracks: Vec<u32>, shuffled: bool) {
        self.queue.borrow_mut().set_shuffled(shuffled);
        self.show_modes();
        self.play_list(tracks, None);
    }

    fn enqueue(self: &Rc<Self>, tracks: Vec<u32>, next: bool) {
        if tracks.is_empty() {
            return;
        }
        let was_empty = self.queue.borrow().tracks.is_empty();
        if next {
            tracks.iter().rev().for_each(|track| self.queue.borrow_mut().insert_next(*track));
        } else {
            tracks.iter().for_each(|track| self.queue.borrow_mut().push(*track));
        }
        self.show_queue();
        if was_empty {
            self.play_at(0, 0.0, false);
        } else {
            self.prepare_next(true);
        }
    }

    fn move_in_queue(self: &Rc<Self>, from: usize, to: usize) {
        self.queue.borrow_mut().move_track(from, to);
        self.show_queue();
        self.prepare_next(true);
    }

    fn remove_from_queue(self: &Rc<Self>, index: usize) {
        let was_current = self.queue.borrow_mut().remove(index);
        self.show_queue();
        if self.queue.borrow().tracks.is_empty() {
            self.clear_queue();
        } else if was_current {
            let at = self.queue.borrow().at;
            self.play_at(at, 0.0, self.playback.playing.get());
        } else {
            self.prepare_next(true);
        }
    }

    fn clear_queue(self: &Rc<Self>) {
        self.queue.borrow_mut().set(Vec::new(), None);
        self.show_queue();
        self.playback.epoch.set(self.playback.epoch.get() + 1);
        self.playback.loaded.set(false);
        self.playback.sequence.set(None);
        self.send(|engine| drop(engine.call(Command::Stop)));
        self.set_playing(false);
        self.show_track();
    }

    // --- Playback --------------------------------------------------------------------------

    fn send(&self, job: impl FnOnce(&Engine) + Send + 'static) {
        self.audio.send(Box::new(job)).ok();
    }

    fn duration(&self) -> f64 {
        let current = self.queue.borrow().current();
        current.and_then(|id| self.library.borrow().tracks().get(id as usize).map(|t| t.duration)).unwrap_or(0.0)
    }

    fn set_playing(&self, playing: bool) {
        self.playback.playing.set(playing);
        #[cfg(target_os = "linux")]
        self.media.send(crate::media::Update::Playing(playing));
        self.show(|player| player.set_playing(playing));
    }

    fn set_position(&self, seconds: f64) {
        self.playback.position.set(seconds);
        #[cfg(target_os = "linux")]
        self.media.send(crate::media::Update::Position(seconds));
        let duration = self.duration();
        let (elapsed, remaining) = (clock(seconds), clock((duration - seconds).max(0.0)));
        self.show(|player| {
            player.set_position(seconds as f32);
            // Unchanged texts must not cause a new drawing ten times a second.
            if player.get_elapsed() != elapsed.as_str() {
                player.set_elapsed(elapsed.as_str().into());
            }
            if player.get_remaining() != remaining.as_str() {
                player.set_remaining(remaining.as_str().into());
            }
        });
        self.follow_lyrics(seconds);
    }

    /// Makes the track at `at` in the queue the current one.
    fn play_at(self: &Rc<Self>, at: usize, seconds: f64, play: bool) {
        self.queue.borrow_mut().at = at;
        self.show_track();
        self.set_position(seconds);
        self.start_track(seconds, play);
    }

    /// Loads the current track in the engine.
    fn start_track(self: &Rc<Self>, seconds: f64, play: bool) {
        let Some(path) = self.current_path() else { return };
        let epoch = self.playback.epoch.get() + 1;
        self.playback.epoch.set(epoch);
        self.playback.sequence.set(None);
        self.playback.loaded.set(true);
        self.set_playing(play);
        self.notice("");
        let gain_db = self.gain_of(self.queue.borrow().current());
        self.send(move |engine| {
            let started = engine
                .call(Command::Load { path, gain_db })
                .and_then(|_| if seconds > 0.0 { engine.call(Command::Seek(seconds)) } else { Ok(Value::Null) })
                .and_then(|_| engine.call(if play { Command::Play } else { Command::Snapshot }));
            on_ui(move |app| {
                if app.playback.epoch.get() != epoch {
                    return;
                }
                match started {
                    Ok(snapshot) => {
                        app.playback.sequence.set(snapshot["playbackSequence"].as_u64());
                        app.prepare_next(false);
                    }
                    Err(error) => app.playback_failed(&error),
                }
            });
        });
    }

    fn playback_failed(&self, error: &str) {
        self.playback.loaded.set(false);
        self.playback.sequence.set(None);
        self.set_playing(false);
        self.notice(&format!("Cannot play this track: {error}"));
        eprintln!("[audio] {error}");
    }

    /// Hands the following track to the engine, so that it starts without a gap.
    fn prepare_next(&self, changed: bool) {
        if !self.playback.loaded.get() {
            return;
        }
        let queue = self.queue.borrow();
        let next = queue.following(false).map(|at| queue.tracks[at]);
        let path = next.map(|id| self.library.borrow().tracks()[id as usize].path.clone());
        let gain_db = self.gain_of(next);
        if let Some(path) = path.clone().filter(|_| self.needs_measure(next)) {
            std::thread::spawn(move || {
                let Ok(analysis) = source::analyze(&path) else { return };
                on_ui(move |app| {
                    app.measured(&path, &analysis);
                    app.prepare_next(true);
                    heap::release();
                });
            });
        }
        self.send(move |engine| {
            if changed {
                engine.call(Command::ClearNext).ok();
            }
            if let Some(path) = path {
                // If it cannot be read, the error is shown when its turn comes.
                engine.call(Command::Preload { path, gain_db }).ok();
            }
        });
    }

    // --- Loudness --------------------------------------------------------------------------

    /// What evens out the loudness of a track, in decibels, with where it comes from.
    fn gain_and_origin(&self, id: Option<u32>) -> (f32, &'static str) {
        let settings = self.settings.borrow();
        let library = self.library.borrow();
        let Some(track) = id.and_then(|id| library.tracks().get(id as usize)) else { return (0.0, "") };
        let tagged = match settings.normalization {
            Normalization::Off => return (0.0, ""),
            Normalization::Track => track.replaygain_track_gain_db,
            Normalization::Album => track.replaygain_album_gain_db.or(track.replaygain_track_gain_db),
        };
        // ReplayGain aims at -18 LUFS. The limits are those of Astra.
        if let Some(gain) = tagged {
            return ((gain as f32 + settings.loudness_target + 18.0).clamp(-18.0, 6.0), "ReplayGain");
        }
        match self.collection.borrow().loudness.get(&track.path) {
            Some(found) => {
                let room = 20.0 * (0.98 / found.peak.max(1e-3)).log10();
                ((settings.loudness_target - found.lufs).clamp(-18.0, 6.0).min(room.max(-18.0)), "measured")
            }
            None => (0.0, ""),
        }
    }

    fn gain_of(&self, id: Option<u32>) -> f32 {
        self.gain_and_origin(id).0
    }

    fn needs_measure(&self, id: Option<u32>) -> bool {
        self.settings.borrow().normalization != Normalization::Off && id.is_some() && self.gain_and_origin(id).1.is_empty()
    }

    fn measured(&self, path: &str, analysis: &source::Analysis) {
        // Silence is noted too, not to be measured again each time.
        let found = analysis.loudness.unwrap_or(source::Loudness { lufs: -70.0, peak: 0.0 });
        self.collection.borrow_mut().loudness.insert(path.to_string(), found);
        self.collection_changed.set(true);
    }

    fn apply_gain(&self) {
        let (gain, origin) = self.gain_and_origin(self.queue.borrow().current());
        self.send(move |engine| drop(engine.call(Command::SetGain(gain))));
        let text = if origin.is_empty() { String::new() } else { format!("Current track: {gain:+.1} dB ({origin})") };
        self.window.global::<Preferences>().set_gain(text.into());
    }

    fn change_gain(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.borrow_mut());
        self.changed.set(true);
        self.show_preferences();
        self.apply_gain();
        self.prepare_next(true);
    }

    // --- Output ----------------------------------------------------------------------------

    fn look_for_devices(&self) {
        std::thread::spawn(|| {
            let devices = engine::devices();
            on_ui(move |app| {
                *app.devices.borrow_mut() = devices;
                app.show_preferences();
            });
        });
    }

    fn choose_device(&self, index: usize) {
        let name = index.checked_sub(1).and_then(|index| self.devices.borrow().get(index).cloned());
        self.settings.borrow_mut().device = name.clone();
        self.changed.set(true);
        self.send(move |engine| {
            if let Err(error) = engine.call(Command::SetDevice(name)) {
                on_ui(move |app| app.playback_failed(&error));
            }
        });
    }

    fn show_preferences(&self) {
        let (settings, page) = (self.settings.borrow(), self.window.global::<Preferences>());
        let devices = self.devices.borrow();
        let names: Vec<SharedString> =
            std::iter::once("System default").chain(devices.iter().map(String::as_str)).map(Into::into).collect();
        page.set_devices(ModelRc::new(VecModel::from(names)));
        let chosen = settings.device.as_ref().and_then(|name| devices.iter().position(|device| device == name));
        page.set_device(chosen.map_or(0, |index| index as i32 + 1));
        page.set_normalization(settings.normalization as i32);
        page.set_loudness_target(settings.loudness_target);
        page.set_limiter(settings.limiter);
        page.set_fade(settings.fade);
        page.set_online_lyrics(settings.online_lyrics);
    }

    fn engine_event(self: &Rc<Self>, event: &Value) {
        let sequence = event["playbackSequence"].as_u64();
        let expected = self.playback.sequence.get();
        match event["type"].as_str().unwrap_or_default() {
            "timeUpdate" if sequence == expected => {
                let seconds = event["currentTime"].as_f64().unwrap_or_default();
                self.heard(seconds - self.playback.position.get());
                self.set_position(seconds);
            }
            "gaplessTransition" if expected.is_some() => {
                self.playback.sequence.set(sequence);
                let next = self.queue.borrow().following(false);
                if let Some(at) = next {
                    self.queue.borrow_mut().at = at;
                }
                self.show_track();
                self.set_position(0.0);
                self.prepare_next(false);
            }
            "ended" if sequence == expected => {
                self.playback.loaded.set(false);
                self.playback.sequence.set(None);
                let next = self.queue.borrow().following(false);
                match next {
                    Some(at) => self.play_at(at, 0.0, true),
                    None => {
                        self.set_playing(false);
                        self.set_position(0.0);
                    }
                }
            }
            "error" => self.playback_failed(event["message"].as_str().unwrap_or("unknown error")),
            _ => {}
        }
    }

    fn toggle_play(self: &Rc<Self>) {
        if self.queue.borrow().current().is_none() {
            return;
        }
        if !self.playback.loaded.get() {
            self.start_track(self.playback.position.get(), true);
            return;
        }
        let play = !self.playback.playing.get();
        let epoch = self.playback.epoch.get();
        self.set_playing(play);
        self.changed.set(true);
        self.send(move |engine| {
            let answer = engine.call(if play { Command::Play } else { Command::Pause });
            on_ui(move |app| {
                if app.playback.epoch.get() == epoch {
                    match answer {
                        Ok(snapshot) => app.playback.sequence.set(snapshot["playbackSequence"].as_u64()),
                        Err(error) => app.playback_failed(&error),
                    }
                }
            });
        });
    }

    fn skip(self: &Rc<Self>) {
        let next = self.queue.borrow().following(true);
        if let Some(at) = next {
            self.play_at(at, 0.0, self.playback.playing.get());
        }
    }

    #[cfg(target_os = "linux")]
    fn media_request(self: &Rc<Self>, request: crate::media::Request) {
        use crate::media::Request;
        let playing = self.playback.playing.get();
        match request {
            Request::Toggle => self.toggle_play(),
            Request::Play if !playing => self.toggle_play(),
            Request::Pause if playing => self.toggle_play(),
            Request::Play | Request::Pause => {}
            Request::Next => self.skip(),
            Request::Previous => self.previous(),
            Request::Move(seconds) => self.seek(self.playback.position.get() + seconds),
            Request::Seek(seconds) => self.seek(seconds),
        }
    }

    /// Back to the start of the track, or to the previous one during its first seconds.
    fn previous(self: &Rc<Self>) {
        let at = self.queue.borrow().at;
        if self.playback.position.get() > 3.0 || at == 0 {
            self.seek(0.0);
        } else {
            self.play_at(at - 1, 0.0, self.playback.playing.get());
        }
    }

    fn seek(&self, seconds: f64) {
        if self.queue.borrow().current().is_none() {
            return;
        }
        let seconds = seconds.clamp(0.0, self.duration());
        self.set_position(seconds);
        self.changed.set(true);
        if self.playback.loaded.get() {
            self.send(move |engine| {
                if let Err(error) = engine.call(Command::Seek(seconds)) {
                    on_ui(move |app| app.playback_failed(&error));
                }
            });
        }
    }

    fn toggle_shuffle(&self) {
        let on = !self.queue.borrow().shuffled();
        self.queue.borrow_mut().set_shuffled(on);
        self.show_modes();
        self.show_queue();
        self.prepare_next(true);
    }

    fn cycle_repeat(&self) {
        let next = match self.queue.borrow().repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.queue.borrow_mut().repeat = next;
        self.show_modes();
        self.prepare_next(true);
    }

    fn show_modes(&self) {
        let queue = self.queue.borrow();
        self.show(|player| {
            player.set_shuffle(queue.shuffled());
            player.set_repeat(queue.repeat as i32);
        });
        self.changed.set(true);
    }

    fn change_volume(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.borrow_mut());
        self.show_volume();
        self.apply_sound();
    }

    fn show_volume(&self) {
        let settings = self.settings.borrow();
        self.show(|player| {
            player.set_volume(settings.volume);
            player.set_muted(settings.muted);
        });
    }

    // --- Sound -----------------------------------------------------------------------------

    fn change_sound(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.borrow_mut());
        self.show_sound();
        self.apply_sound();
    }

    fn show_sound(&self) {
        let settings = self.settings.borrow();
        let sound = self.window.global::<Sound>();
        sound.set_enabled(settings.eq_enabled);
        sound.set_preamp(settings.eq_preamp);
        let saved = settings.eq_saved.iter().map(|(name, gains)| (name.as_str(), gains));
        let presets: Vec<_> = PRESETS.iter().map(|(name, gains)| (*name, gains)).chain(saved).collect();
        let names: Vec<SharedString> = presets.iter().map(|(name, _)| (*name).into()).collect();
        if !sound.get_presets().iter().eq(names.iter().cloned()) {
            sound.set_presets(ModelRc::new(VecModel::from(names)));
        }
        let current = presets.iter().position(|(_, gains)| **gains == settings.eq_gains);
        sound.set_preset(current.map(|index| presets[index].0.into()).unwrap_or_default());
        sound.set_custom(current.is_some_and(|index| index >= PRESETS.len()));
        for (index, (frequency, gain)) in BANDS.iter().zip(settings.eq_gains).enumerate() {
            let name = if *frequency < 1000.0 { format!("{frequency}") } else { format!("{}K", frequency / 1000.0) };
            let band = Band { name: name.into(), gain };
            // In place: replacing a slider would end the drag that moves it.
            if index < self.bands.row_count() {
                self.bands.set_row_data(index, band);
            } else {
                self.bands.push(band);
            }
        }
    }

    fn save_preset(&self, name: &str) {
        let name = if name.trim().is_empty() { "My preset" } else { name.trim() }.to_string();
        self.change_sound(|s| {
            s.eq_saved.retain(|(saved, _)| *saved != name);
            s.eq_saved.push((name, s.eq_gains));
        });
    }

    fn apply_sound(&self) {
        self.changed.set(true);
        let settings = self.settings.borrow();
        let bands = BANDS.iter().zip(settings.eq_gains).filter(|(_, gain)| *gain != 0.0);
        let config = DspConfig {
            volume: settings.volume,
            muted: settings.muted,
            eq_enabled: settings.eq_enabled,
            preamp_db: settings.eq_preamp,
            limiter: settings.limiter,
            eq_bands: bands
                .map(|(frequency, gain)| DspBand { kind: "peaking".into(), frequency: *frequency, gain, q: 1.41 })
                .collect(),
        };
        self.send(move |engine| drop(engine.call(Command::SetDsp(config))));
    }

    // --- Current track ---------------------------------------------------------------------

    fn current_path(&self) -> Option<String> {
        let id = self.queue.borrow().current()?;
        self.library.borrow().tracks().get(id as usize).map(|track| track.path.clone())
    }

    fn show_names(&self) {
        let library = self.library.borrow().clone();
        let current = self.queue.borrow().current();
        let track = current.and_then(|id| library.tracks().get(id as usize));
        self.show(|player| {
            player.set_has_track(track.is_some());
            player.set_title(track.map(|t| t.title.as_str().into()).unwrap_or_default());
            player.set_artist(track.map(|t| t.artist.as_str().into()).unwrap_or_default());
            player.set_album(track.map(|t| t.album.as_str().into()).unwrap_or_default());
            player.set_quality(track.map(|t| quality(t).into()).unwrap_or_default());
            player.set_duration(track.map_or(0.0, |t| t.duration as f32));
        });
        self.show_up_next();
        self.show_info();
    }

    fn show_up_next(&self) {
        let (library, queue) = (self.library.borrow(), self.queue.borrow());
        let next = queue.following(true).filter(|at| *at != queue.at);
        let track = next.and_then(|at| library.tracks().get(queue.tracks[at] as usize));
        let text: SharedString = track.map(|t| format!("{} – {}", t.title, t.artist).into()).unwrap_or_default();
        self.window.global::<Player>().set_up_next(text);
    }

    /// Everything that depends on which track is the current one.
    fn show_track(self: &Rc<Self>) {
        self.finish_listening();
        *self.heard_path.borrow_mut() = self.current_path();
        let library = self.library.borrow().clone();
        let current = self.queue.borrow().current();
        let track = current.and_then(|id| library.tracks().get(id as usize));
        self.show_names();
        self.show_cover();
        self.show_marks();
        self.show_look();
        self.tracks.set_playing(current);
        self.queue_list.set_playing_place(current.map(|_| self.queue.borrow().at));
        self.changed.set(true);

        #[cfg(target_os = "linux")]
        self.media.send(crate::media::Update::Track(track.map(|track| crate::media::Track {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration: track.duration,
            cover: track.artwork_hash.as_ref().map(|hash| format!("file://{}", self.cache_dir.join("artwork").join(hash).display())),
        })));

        self.levels.borrow_mut().clear();
        self.show_waveform();
        if let Some(path) = track.map(|t| t.path.clone()) {
            std::thread::spawn(move || {
                let Ok(analysis) = source::analyze(&path) else { return };
                on_ui(move |app| {
                    app.measured(&path, &analysis);
                    if app.current_path().as_ref() == Some(&path) {
                        *app.levels.borrow_mut() = analysis.waveform;
                        app.show_waveform();
                        app.apply_gain();
                        app.show_info();
                    }
                    heap::release();
                });
            });
        }
        if current != self.lyrics_of.get() {
            self.look_for_lyrics();
        }
    }

    fn show_cover(self: &Rc<Self>) {
        let library = self.library.borrow().clone();
        let current = self.queue.borrow().current();
        let hash = current.and_then(|id| library.tracks().get(id as usize)?.artwork_hash.clone());
        let weak = Rc::downgrade(self);
        let art = self.covers.get(&library, hash.as_ref(), LARGE, move || {
            // Only the latest track matters by the time the cover is ready.
            if let Some(app) = weak.upgrade().filter(|app| app.queue.borrow().current() == current) {
                app.show_cover();
            }
        });
        self.show(|player| player.set_art(art.clone()));

        let player = self.window.global::<Player>();
        if player.get_fullscreen() {
            let weak = Rc::downgrade(self);
            let large = self.covers.get(&library, hash.as_ref(), HUGE, move || {
                if let Some(app) = weak.upgrade().filter(|app| app.queue.borrow().current() == current) {
                    app.show_cover();
                }
            });
            // The smaller one while it loads, rather than nothing.
            player.set_large_art(if large.size().width > 0 { large } else { art });
        } else {
            player.set_large_art(Image::default());
        }
    }

    fn toggle_fullscreen(self: &Rc<Self>) {
        let player = self.window.global::<Player>();
        let on = !player.get_fullscreen();
        player.set_fullscreen(on);
        self.window.window().set_fullscreen(on);
        self.show_cover();
        if !on {
            heap::release();
        }
    }

    fn show_waveform(&self) {
        let levels = self.levels.borrow();
        let (width, height) = self.waveform_size.get();
        let scale = self.window.window().scale_factor();
        let (width, height) = ((width * scale) as u32, (height * scale) as u32);
        let image = if levels.is_empty() || width == 0 || height == 0 {
            Image::default()
        } else {
            draw_waveform(&levels, width, height, scale)
        };
        self.window.global::<Player>().set_waveform(image);
    }

    // --- Lyrics ----------------------------------------------------------------------------

    fn look_for_lyrics(&self) {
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
            words.set_lines(lines.clone());
        });
        *self.lyrics.borrow_mut() = lyrics;
        self.follow_lyrics(self.playback.position.get());
    }

    fn follow_lyrics(&self, seconds: f64) {
        if let Some(lyrics) = self.lyrics.borrow().as_ref() {
            // A little early, so that a line is lit when its first word is heard.
            let heard = seconds + 0.1 - f64::from(self.window.global::<Words>().get_offset());
            let current = lyrics.lines.partition_point(|line| line.at <= heard) as i32 - 1;
            self.show_words(|words| {
                if words.get_current() != current {
                    words.set_current(current);
                }
            });
        }
    }

    fn toggle_online_lyrics(&self) {
        let on = !self.settings.borrow().online_lyrics;
        self.settings.borrow_mut().online_lyrics = on;
        self.window.global::<Preferences>().set_online_lyrics(on);
        self.changed.set(true);
        if self.lyrics.borrow().is_none() {
            self.look_for_lyrics();
        }
    }

    // --- Mini player -----------------------------------------------------------------------

    fn toggle_mini(self: &Rc<Self>) {
        if let Some(mini) = self.mini.take() {
            mini.hide().ok();
            self.show(|player| player.set_mini_open(false));
            // It asked to be closed itself: let its callback return before it disappears.
            Timer::single_shot(Duration::ZERO, move || drop(mini));
            return;
        }
        let mini = match MiniWindow::new() {
            Ok(mini) => mini,
            Err(error) => return self.notice(&error.to_string()),
        };
        let frame = mini.global::<Frame>();
        frame.set_pinned(self.settings.borrow().mini_pinned);
        let weak = Rc::downgrade(self);
        frame.on_drag_mini(move || {
            if let Some(app) = weak.upgrade() {
                if let Some(mini) = app.mini.borrow().as_ref() {
                    mini.window().with_winit_window(|w| w.drag_window().ok());
                }
            }
        });
        let weak = Rc::downgrade(self);
        frame.on_toggle_pin(move || {
            if let Some(app) = weak.upgrade() {
                let pinned = !app.settings.borrow().mini_pinned;
                app.settings.borrow_mut().mini_pinned = pinned;
                app.changed.set(true);
                if let Some(mini) = app.mini.borrow().as_ref() {
                    mini.global::<Frame>().set_pinned(pinned);
                }
            }
        });
        let weak = Rc::downgrade(self);
        mini.window().on_close_requested(move || {
            if let Some(app) = weak.upgrade() {
                app.toggle_mini();
            }
            slint::CloseRequestResponse::HideWindow
        });
        self.connect_player(mini.global::<Player>());
        if let Err(error) = mini.show() {
            return self.notice(&error.to_string());
        }
        *self.mini.borrow_mut() = Some(mini);

        self.show_look();
        self.show_marks();
        let main = self.window.global::<Player>();
        self.show(|player| {
            player.set_mini_open(true);
            player.set_has_track(main.get_has_track());
            player.set_playing(main.get_playing());
            player.set_title(main.get_title());
            player.set_artist(main.get_artist());
            player.set_album(main.get_album());
            player.set_art(main.get_art());
            player.set_duration(main.get_duration());
            player.set_position(main.get_position());
        });
    }

    fn toggle_lyrics_window(self: &Rc<Self>) {
        if let Some(window) = self.lyrics_window.take() {
            window.hide().ok();
            self.window.global::<Player>().set_lyrics_open(false);
            Timer::single_shot(Duration::ZERO, move || drop(window));
            return;
        }
        let window = match LyricsWindow::new() {
            Ok(window) => window,
            Err(error) => return self.notice(&error.to_string()),
        };
        let weak = Rc::downgrade(self);
        window.window().on_close_requested(move || {
            if let Some(app) = weak.upgrade() {
                app.toggle_lyrics_window();
            }
            slint::CloseRequestResponse::HideWindow
        });
        self.connect_player(window.global::<Player>());
        let (from, to) = (self.window.global::<Words>(), window.global::<Words>());
        to.set_lines(from.get_lines());
        to.set_plain(from.get_plain());
        to.set_message(from.get_message());
        to.set_current(from.get_current());
        if let Err(error) = window.show() {
            return self.notice(&error.to_string());
        }
        *self.lyrics_window.borrow_mut() = Some(window);
        self.window.global::<Player>().set_lyrics_open(true);
        self.show_look();
    }

    // --- Start and end ---------------------------------------------------------------------

    fn restore(self: &Rc<Self>) {
        let library = self.library.borrow().clone();
        {
            let settings = self.settings.borrow();
            let places: HashMap<&str, u32> =
                library.tracks().iter().enumerate().map(|(id, track)| (track.path.as_str(), id as u32)).collect();
            // Shuffled once more rather than remembering both orders.
            let find = |path: &String| places.get(path.as_str()).copied();
            let before = settings.queue.iter().take(settings.queue_at).filter(|path| find(path).is_some()).count();
            let mut queue = self.queue.borrow_mut();
            queue.set(settings.queue.iter().filter_map(find).collect(), Some(before));
            queue.set_shuffled(settings.shuffle);
            queue.repeat = settings.repeat;
        }
        let (device, fade) = (self.settings.borrow().device.clone(), self.settings.borrow().fade);
        self.send(move |engine| {
            engine.call(Command::SetDevice(device)).ok();
            engine.call(Command::SetFade(fade)).ok();
        });
        self.show_preferences();
        self.show_columns();
        self.show_playlist_names();
        self.refresh_library();
        self.show_folders();
        self.show_volume();
        self.show_sound();
        self.apply_sound();
        self.show_modes();
        self.show_queue();
        let position = if self.queue.borrow().current().is_some() { self.settings.borrow().position } else { 0.0 };
        self.show_track();
        self.set_position(position);
        self.changed.set(false);
        heap::release();
    }

    /// Folders given on the command line join the library; audio files of the library are played.
    fn open_arguments(self: &Rc<Self>, arguments: Vec<PathBuf>) {
        let folders: Vec<PathBuf> = arguments.iter().filter(|path| path.is_dir()).cloned().collect();
        *self.opening.borrow_mut() =
            arguments.into_iter().filter(|path| path.is_file() && library::is_audio(path)).collect();
        if folders.is_empty() {
            self.play_opened();
        } else {
            self.scan(move |library| {
                folders.iter().try_for_each(|folder| library.add_folder(&folder.to_string_lossy()).map(drop))
            });
        }
    }

    fn play_opened(self: &Rc<Self>) {
        let files = self.opening.take();
        if files.is_empty() {
            return;
        }
        let library = self.library.borrow().clone();
        let place = |file: &PathBuf| library.tracks().iter().position(|track| std::path::Path::new(&track.path) == file);
        let ids: Vec<u32> = files.iter().filter_map(place).map(|id| id as u32).collect();
        if ids.is_empty() {
            self.notice("This file is not in the library: add its folder in the settings.");
        }
        self.play_list(ids, Some(0));
    }

    fn save_collection(&self) {
        if self.collection_changed.replace(false) {
            if let Err(error) = self.collection.borrow().save() {
                self.notice(&format!("Favorites and playlists not saved: {error}"));
            }
        }
    }

    fn save_settings(&self) {
        let library = self.library.borrow();
        let queue = self.queue.borrow();
        let mut settings = self.settings.borrow_mut();
        settings.shuffle = queue.shuffled();
        settings.repeat = queue.repeat;
        settings.queue = queue.tracks.iter().map(|id| library.tracks()[*id as usize].path.clone()).collect();
        settings.queue_at = queue.at;
        settings.position = self.playback.position.get();
        settings.save();
        // The paths are only needed in the file.
        settings.queue = Vec::new();
    }
}
