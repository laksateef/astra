//! Ties the interface to the player and the library. Everything here runs on the window
//! thread; what may take time runs elsewhere and comes back through `on_ui`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::Duration;

use astra_core::dsp::{Band as DspBand, DspConfig};
use astra_core::engine::{Command, Engine};
use astra_core::library::{self, Library};
use astra_core::lyrics::{self, Lyrics};
use astra_core::{heap, source, usage};
use serde_json::Value;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};

use crate::art::{Covers, LARGE};
use crate::queue::{Queue, Repeat};
use crate::settings::{Settings, BANDS};
use crate::shelf::{self, clock, GroupList, TrackList};
use crate::{
    Band, Frame, LyricLine, MainWindow, MiniWindow, Player, Preferences, Shelf, Sort, Sound, Status, Tab, Words,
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
        let app = Rc::new(Self {
            tracks: TrackList::new(covers.clone(), library.clone()),
            groups: GroupList::new(covers.clone(), library.clone()),
            queue_list: TrackList::new(covers.clone(), library.clone()),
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
        self.save_settings();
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
        on!(shelf, on_play_next, |app, index| app.add_to_queue(index as usize, true));
        on!(shelf, on_enqueue, |app, index| app.add_to_queue(index as usize, false));
        on!(shelf, on_queue_play, |app, index| app.play_at(index as usize, 0.0, true));
        on!(shelf, on_queue_remove, |app, index| app.remove_from_queue(index as usize));
        on!(shelf, on_queue_clear, |app| app.clear_queue());

        let words = self.window.global::<Words>();
        on!(words, on_refresh, |app| app.look_for_lyrics());

        let sound = self.window.global::<Sound>();
        sound.set_bands(ModelRc::from(self.bands.clone()));
        let names: Vec<SharedString> = PRESETS.iter().map(|(name, _)| (*name).into()).collect();
        sound.set_presets(ModelRc::new(VecModel::from(names)));
        on!(sound, on_toggle, |app| app.change_sound(|s| s.eq_enabled = !s.eq_enabled));
        on!(sound, on_set_preamp, |app, gain| app.change_sound(|s| s.eq_preamp = gain));
        on!(sound, on_set_band, |app, index, gain| app.change_sound(|s| s.eq_gains[index as usize] = gain));
        on!(sound, on_choose_preset, |app, index| app.change_sound(|s| {
            s.eq_enabled = true;
            s.eq_gains = PRESETS[index as usize].1;
        }));

        let preferences = self.window.global::<Preferences>();
        preferences.set_version(env!("CARGO_PKG_VERSION").into());
        on!(preferences, on_add_folder, |app| app.choose_folder());
        on!(preferences, on_remove_folder, |app, index| app.remove_folder(index as usize));
        on!(preferences, on_rescan, |app| app.scan(|library| library.rescan().map(drop)));
        on!(preferences, on_toggle_online_lyrics, |app| app.toggle_online_lyrics());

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

    fn refresh_library(&self) {
        let shelf = self.window.global::<Shelf>();
        let library = self.library.borrow().clone();
        let search = self.search.borrow();
        let tab = shelf.get_tab();
        shelf.set_detail_open(false);
        if tab == Tab::Tracks {
            let ids = shelf::sorted_tracks(&library, &search, shelf.get_sort(), shelf.get_descending());
            shelf.set_summary(shelf::summary(&library, &ids).into());
            shelf.set_empty(ids.is_empty());
            self.groups.show(&library, Vec::new(), 1);
            self.tracks.show(&library, ids);
        } else {
            let groups = shelf::groups(&library, tab, &search);
            shelf.set_summary(format!("{} {}", groups.len(), match tab {
                Tab::Albums => "albums",
                Tab::Artists => "artists",
                Tab::Genres => "genres",
                _ => "folders",
            }).into());
            shelf.set_empty(groups.is_empty());
            self.tracks.show(&library, Vec::new());
            let columns = if tab == Tab::Albums { self.columns.get() } else { 1 };
            shelf.set_columns(columns as i32);
            self.groups.show(&library, groups, columns);
        }
    }

    fn open_tab(&self, tab: Tab) {
        self.window.global::<Shelf>().set_tab(tab);
        self.refresh_library();
    }

    fn sort_by(&self, sort: Sort) {
        let shelf = self.window.global::<Shelf>();
        shelf.set_descending(shelf.get_sort() == sort && !shelf.get_descending());
        shelf.set_sort(sort);
        if shelf.get_detail_open() {
            let kept: std::collections::HashSet<u32> = self.tracks.ids().into_iter().collect();
            let library = self.library.borrow().clone();
            let mut ids = shelf::sorted_tracks(&library, "", sort, shelf.get_descending());
            ids.retain(|id| kept.contains(id));
            self.tracks.show(&library, ids);
        } else {
            self.refresh_library();
        }
    }

    fn search_for(&self, text: &str) {
        *self.search.borrow_mut() = text.to_string();
        self.refresh_library();
    }

    fn set_width(&self, width: f32) {
        let columns = ((width - 18.0) / 200.0).max(2.0) as usize;
        self.columns.set(columns);
        let shelf = self.window.global::<Shelf>();
        if shelf.get_tab() == Tab::Albums {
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
        self.tracks.show(&library, group.tracks);
    }

    fn close_group(&self) {
        self.window.global::<Shelf>().set_detail_open(false);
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

    fn replace_library(&self, library: Library) {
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
    }

    // --- Queue -----------------------------------------------------------------------------

    fn show_queue(&self) {
        let queue = self.queue.borrow();
        self.queue_list.show(&self.library.borrow(), queue.tracks.clone());
        self.queue_list.set_playing_place((!queue.tracks.is_empty()).then_some(queue.at));
        self.tracks.set_playing(queue.current());
        self.window.global::<Shelf>().set_queue_length(queue.tracks.len() as i32);
        self.changed.set(true);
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
        if shuffled {
            self.queue.borrow_mut().set_shuffled(true);
        } else if self.queue.borrow().shuffled() {
            self.queue.borrow_mut().set_shuffled(false);
        }
        self.show_modes();
        self.play_list(tracks, None);
    }

    fn add_to_queue(self: &Rc<Self>, index: usize, next: bool) {
        let Some(track) = self.tracks.ids().get(index).copied() else { return };
        let was_empty = self.queue.borrow().tracks.is_empty();
        if next {
            self.queue.borrow_mut().insert_next(track);
        } else {
            self.queue.borrow_mut().push(track);
        }
        self.show_queue();
        if was_empty {
            self.play_at(0, 0.0, false);
        } else {
            self.prepare_next(true);
        }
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
        self.send(move |engine| {
            let started = engine
                .call(Command::Load { path, gain_db: 0.0 })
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
        self.send(move |engine| {
            if changed {
                engine.call(Command::ClearNext).ok();
            }
            if let Some(path) = path {
                // If it cannot be read, the error is shown when its turn comes.
                engine.call(Command::Preload { path, gain_db: 0.0 }).ok();
            }
        });
    }

    fn engine_event(self: &Rc<Self>, event: &Value) {
        let sequence = event["playbackSequence"].as_u64();
        let expected = self.playback.sequence.get();
        match event["type"].as_str().unwrap_or_default() {
            "timeUpdate" if sequence == expected => {
                self.set_position(event["currentTime"].as_f64().unwrap_or_default());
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
        let preset = PRESETS.iter().find(|(_, gains)| *gains == settings.eq_gains).map_or("", |(name, _)| *name);
        sound.set_preset(preset.into());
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

    fn apply_sound(&self) {
        self.changed.set(true);
        let settings = self.settings.borrow();
        let bands = BANDS.iter().zip(settings.eq_gains).filter(|(_, gain)| *gain != 0.0);
        let config = DspConfig {
            volume: settings.volume,
            muted: settings.muted,
            eq_enabled: settings.eq_enabled,
            preamp_db: settings.eq_preamp,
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

    fn show_track(self: &Rc<Self>) {
        let library = self.library.borrow().clone();
        let current = self.queue.borrow().current();
        let track = current.and_then(|id| library.tracks().get(id as usize));
        self.show_cover();
        self.show(|player| {
            player.set_has_track(track.is_some());
            player.set_title(track.map(|t| t.title.as_str().into()).unwrap_or_default());
            player.set_artist(track.map(|t| t.artist.as_str().into()).unwrap_or_default());
            player.set_album(track.map(|t| t.album.as_str().into()).unwrap_or_default());
            player.set_quality(track.map(|t| quality(t).into()).unwrap_or_default());
            player.set_duration(track.map_or(0.0, |t| t.duration as f32));
        });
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
                let Ok(levels) = source::waveform(&path) else { return };
                on_ui(move |app| {
                    if app.current_path().as_ref() == Some(&path) {
                        *app.levels.borrow_mut() = levels;
                        app.show_waveform();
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

    fn show_lyrics(&self, lyrics: Option<Lyrics>, message: &str) {
        let words = self.window.global::<Words>();
        let lines: Vec<LyricLine> = lyrics
            .iter()
            .flat_map(|l| &l.lines)
            .map(|line| LyricLine { text: line.text.as_str().into(), at: line.at as f32 })
            .collect();
        words.set_plain(lyrics.as_ref().map(|l| l.plain.as_str().into()).unwrap_or_default());
        words.set_source(
            lyrics
                .as_ref()
                .map(|l| format!("{} · {}", l.source, if l.lines.is_empty() { "Not synced" } else { "Synced" }).into())
                .unwrap_or_default(),
        );
        words.set_message(message.into());
        words.set_current(-1);
        words.set_lines(ModelRc::new(VecModel::from(lines)));
        *self.lyrics.borrow_mut() = lyrics;
        self.follow_lyrics(self.playback.position.get());
    }

    fn follow_lyrics(&self, seconds: f64) {
        if let Some(lyrics) = self.lyrics.borrow().as_ref() {
            // A little early, so that a line is lit when its first word is heard.
            let current = lyrics.lines.partition_point(|line| line.at <= seconds + 0.1) as i32 - 1;
            let words = self.window.global::<Words>();
            if words.get_current() != current {
                words.set_current(current);
            }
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
            self.window.global::<Preferences>().set_online_lyrics(settings.online_lyrics);
        }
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
