//! Ties the interface to the player and the library. Everything here runs on the window
//! thread; what may take time runs elsewhere and comes back through `on_ui`.

/// Runs `$body` with the application when the interface calls back.
macro_rules! on {
    ($this:expr, $global:expr, $setter:ident, |$app:ident $(, $argument:ident)*| $body:expr) => {{
        let weak = Rc::downgrade($this);
        $global.$setter(move |$($argument),*| {
            if let Some($app) = weak.upgrade() { $body; }
        });
    }};
}

mod chrome;
mod finder;
mod lists;
mod look;
mod shortcuts;
mod sound;
mod stats;
mod words;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::Duration;

use astra_core::collection::{Collection, Condition};
use astra_core::engine::{self, Command, Engine, Gain};
use astra_core::library::{self, Library};
use astra_core::lyrics::{self, Lyrics};
use astra_core::{heap, source, usage};
use serde_json::Value;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};

use crate::art::{Covers, HUGE, LARGE};
use crate::frame;
use crate::queue::{Queue, Repeat};
use crate::settings::{Discord, DiscordInfo, DiscordLinks, DiscordStatus, Normalization, Settings, PAUSE_MINUTES};
use crate::shelf::{self, clock, GroupList, List, TrackList};
use crate::{
    Band, BranchKind, DetailKind, Frame, LyricsWindow, MainWindow, MiniWindow, Player, Preferences, Shelf, Sort, Status,
    Tab, Words,
};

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
    devices: RefCell<Vec<String>>,
    /// The place in the settings of the shortcut waiting for its keys.
    new_shortcut: Cell<Option<usize>>,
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
    /// The band being adjusted.
    band: Cell<usize>,
    curve_size: Cell<(f32, f32)>,
    found: RefCell<Vec<finder::Choice>>,
    search: RefCell<String>,
    /// Folders opened by the listener, and first ones closed.
    folders_toggled: RefCell<HashSet<String>>,
    /// Width of the library page, which sets the columns and the picture behind a name.
    page_width: Cell<f32>,
    /// Cover behind the name of the opened group.
    hero_art: RefCell<Option<String>>,
    /// Sizes of the full screen and of the mini player, for their blurred covers.
    stage_size: Cell<(f32, f32)>,
    mini_size: Cell<(f32, f32)>,
    levels: RefCell<Vec<f32>>,
    waveform_size: Cell<(f32, f32)>,
    /// Before the full screen, on Windows.
    was_maximized: Cell<bool>,
    lyrics: RefCell<Option<Lyrics>>,
    /// Track whose lyrics were looked up.
    lyrics_of: Cell<Option<u32>>,
    changed: Cell<bool>,
    /// Files to play once the folders given with them are in the library.
    opening: RefCell<Vec<PathBuf>>,
    #[cfg(target_os = "linux")]
    media: crate::media::Media,
    presence: crate::discord::Presence,
    timers: RefCell<Vec<Timer>>,
    notice_end: Timer,
}

thread_local!(static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) });

/// Runs `action` on the window thread, from any thread.
pub fn on_ui(action: impl FnOnce(&Rc<App>) + Send + 'static) {
    slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with_borrow(Clone::clone) {
            action(&app);
        }
    })
    .ok();
}

/// The shape of the track as Astra draws it: rounded bars on a grid of ten pixels, fading at both
/// ends. In white: the interface colors it.
fn draw_waveform(levels: &[f32], width: f32, height: f32, scale: f32) -> Image {
    let (across, down) = ((width * scale).round() as u32, (height * scale).round() as u32);
    if levels.is_empty() || across == 0 || down == 0 {
        return Image::default();
    }
    let bars = ((width / 10.0) as usize).max(8);
    let slot = width / bars as f32;
    let gap = (slot * 0.55).max(2.0);
    let bar = (slot - gap).max(2.5);
    let radius = (bar / 2.0).min(2.5);
    let most = (height / 2.0 - 2.0).max(1.5);
    let peak = levels.iter().copied().fold(1e-4, f32::max);
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(across, down);
    let data = pixels.make_mut_slice();
    for index in 0..bars {
        let first = index * levels.len() / bars;
        let range = first..((index + 1) * levels.len() / bars).max(first + 1);
        let level = levels.get(range).unwrap_or(&[]).iter().copied().fold(0.0, f32::max) / peak;
        let half = (level * most).clamp(1.5, most);
        let left = index as f32 * slot + (slot - bar) / 2.0;
        let corner = radius.min(half);
        let (top, bottom) = (height / 2.0 - half, height / 2.0 + half);
        for y in (top * scale) as u32..((bottom * scale).ceil() as u32).min(down) {
            for x in (left * scale) as u32..(((left + bar) * scale).ceil() as u32).min(across) {
                let (px, py) = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
                // How far past the shape with rounded corners, to smooth its edge.
                let dx = (left + corner - px).max(px - (left + bar - corner));
                let dy = (top + corner - py).max(py - (bottom - corner));
                let past = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - corner;
                let cover = (0.5 - past * scale).clamp(0.0, 1.0);
                let fade = (px / (width * 0.04)).min((width - px) / (width * 0.04)).clamp(0.0, 1.0);
                let white = (255.0 * cover * fade) as u8;
                if white > 0 {
                    let pixel = &mut data[(y * across + x) as usize];
                    if white > pixel.a {
                        *pixel = Rgba8Pixel { r: white, g: white, b: white, a: white };
                    }
                }
            }
        }
    }
    Image::from_rgba8_premultiplied(pixels)
}

impl App {
    pub fn start(data_dir: PathBuf, cache_dir: PathBuf, arguments: Vec<PathBuf>) -> Result<Rc<Self>, slint::PlatformError> {
        let window = MainWindow::new()?;
        // The first window has set up what this needs, whatever SLINT_BACKEND says.
        #[cfg(target_os = "linux")]
        slint::set_xdg_app_id(crate::launcher::ID)?;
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
            devices: RefCell::default(),
            new_shortcut: Cell::default(),
            tracks: TrackList::new(covers.clone(), library.clone(), collection.clone()),
            groups: GroupList::new(covers.clone(), library.clone()),
            queue_list: TrackList::new(covers.clone(), library.clone(), collection.clone()),
            collection,
            bands: Rc::default(),
            band: Cell::new(0),
            curve_size: Cell::default(),
            found: RefCell::default(),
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
            folders_toggled: RefCell::default(),
            page_width: Cell::new(1.0),
            hero_art: RefCell::default(),
            stage_size: Cell::default(),
            mini_size: Cell::default(),
            levels: RefCell::default(),
            waveform_size: Cell::default(),
            was_maximized: Cell::default(),
            lyrics: RefCell::default(),
            lyrics_of: Cell::default(),
            changed: Cell::default(),
            opening: RefCell::default(),
            #[cfg(target_os = "linux")]
            media: crate::media::Media::start(|request| on_ui(move |app| app.media_request(request))),
            presence: crate::discord::Presence::start(),
            timers: RefCell::default(),
            notice_end: Timer::default(),
        });
        APP.set(Some(app.clone()));
        app.connect();
        app.restore();
        app.open_arguments(arguments);
        Ok(app)
    }

    pub fn run(self: &Rc<Self>) -> Result<(), slint::PlatformError> {
        #[cfg(windows)]
        frame::fit(self.window.window(), 1280.0, 800.0);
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
        let shelf = self.window.global::<Shelf>();
        shelf.set_tracks(ModelRc::from(self.tracks.clone()));
        shelf.set_groups(ModelRc::from(self.groups.clone()));
        shelf.set_queue(ModelRc::from(self.queue_list.clone()));
        on!(self, shelf, on_open_tab, |app, tab| app.open_tab(tab));
        on!(self, shelf, on_sort_by, |app, sort| app.sort_by(sort));
        on!(self, shelf, on_search, |app, text| app.search_for(&text));
        on!(self, shelf, on_width_changed, |app, width| app.set_width(width));
        on!(self, shelf, on_open_group, |app, index| app.open_group(index as usize));
        on!(self, shelf, on_close_group, |app| app.close_group());
        on!(self, shelf, on_play, |app, index| app.play_list(app.tracks.ids(), Some(index as usize)));
        on!(self, shelf, on_play_all, |app, shuffled| app.play_all(shuffled));
        on!(self, shelf, on_play_next, |app, index| app.enqueue(app.tracks.concerned_tracks(index as usize), true));
        on!(self, shelf, on_enqueue, |app, index| app.enqueue(app.tracks.concerned_tracks(index as usize), false));
        on!(self, shelf, on_sort_groups, |app, sort| {
            let shelf = app.window.global::<Shelf>();
            // The same order again turns it around.
            let turned = shelf.get_group_sort() == sort && !shelf.get_group_descending();
            shelf.set_group_descending(turned);
            shelf.set_group_sort(sort);
            app.refresh_library();
        });
        on!(self, shelf, on_open_pinned, |app, index| app.open_pinned(index as usize));
        on!(self, shelf, on_open_album_with, |app, track| app.open_group_with(Tab::Albums, track as u32));
        on!(self, shelf, on_toggle_column, |app, column| app.toggle_column(column));
        on!(self, shelf, on_queue_move, |app, from, to| app.move_in_queue(from as usize, to.max(0) as usize));
        on!(self, shelf, on_queue_play, |app, index| app.play_at(index as usize, 0.0, true));
        on!(self, shelf, on_queue_remove, |app, index| app.remove_from_queue(index as usize));
        on!(self, shelf, on_queue_clear, |app| app.clear_queue());

        let preferences = self.window.global::<Preferences>();
        preferences.set_version(env!("CARGO_PKG_VERSION").into());
        on!(self, preferences, on_add_folder, |app| app.choose_folder());
        on!(self, preferences, on_remove_folder, |app, index| app.remove_folder(index as usize));
        on!(self, preferences, on_rescan, |app| app.scan(|library| library.rescan().map(drop)));
        on!(self, preferences, on_toggle_online_lyrics, |app| app.toggle_online_lyrics());
        on!(self, preferences, on_toggle_discord, |app| app.change_discord(|d| d.enabled = !d.enabled));
        on!(self, preferences, on_toggle_discord_cover, |app| app.change_discord(|d| d.cover_art = !d.cover_art));
        on!(self, preferences, on_toggle_discord_icon, |app| app.change_discord(|d| d.icon = !d.icon));
        on!(self, preferences, on_choose_discord_status, |app, index| app.change_discord(|d| {
            d.status = [DiscordStatus::Title, DiscordStatus::Artist][index as usize];
        }));
        on!(self, preferences, on_choose_discord_info, |app, index| app.change_discord(|d| {
            d.info = [DiscordInfo::File, DiscordInfo::Album][index as usize];
        }));
        on!(self, preferences, on_choose_discord_links, |app, index| app.change_discord(|d| {
            d.links = [DiscordLinks::YtMusic, DiscordLinks::LastFm, DiscordLinks::Off][index as usize];
        }));
        on!(self, preferences, on_choose_discord_pause, |app, index| app.change_discord(|d| {
            d.pause_minutes = PAUSE_MINUTES[index as usize];
        }));
        on!(self, preferences, on_refresh_devices, |app| app.look_for_devices());
        on!(self, preferences, on_choose_device, |app, index| app.choose_device(index as usize));
        on!(self, preferences, on_choose_normalization, |app, mode| app.change_gain(|s| {
            s.normalization = [Normalization::Off, Normalization::Track, Normalization::Album][mode as usize];
        }));
        on!(self, preferences, on_set_loudness_target, |app, target| app.change_gain(|s| s.loudness_target = target));
        on!(self, preferences, on_toggle_limiter, |app| {
            app.change_sound(|s| s.limiter = !s.limiter);
            app.show_preferences();
        });
        on!(self, preferences, on_toggle_fade, |app| {
            let on = !app.settings.borrow().fade;
            app.settings.borrow_mut().fade = on;
            app.changed.set(true);
            app.send(move |engine| drop(engine.call(Command::SetFade(on))));
            app.show_preferences();
        });

        let frame = self.window.global::<Frame>();
        on!(self, frame, on_drag, |app| frame::drag(&app.window));
        on!(self, frame, on_minimize, |app| app.window.window().set_minimized(true));
        on!(self, frame, on_toggle_maximize, |app| {
            let window = app.window.window();
            window.set_maximized(!window.is_maximized());
        });
        on!(self, frame, on_close, |_app| slint::quit_event_loop().ok());
        self.window.window().on_close_requested(|| {
            slint::quit_event_loop().ok();
            slint::CloseRequestResponse::HideWindow
        });
        self.connect_player(self.window.global::<Player>());
        let player = self.window.global::<Player>();
        on!(self, player, on_backdrop_size, |app, width, height| {
            app.stage_size.set((width, height));
            app.show_backdrops();
        });
        let status = self.window.global::<Status>();
        on!(self, status, on_open_pipeline, |app| app.show_pipeline());
        self.connect_lists();
        self.connect_look();
        self.connect_stats();
        self.connect_sound();
        self.connect_finder();
        self.connect_words();
        self.connect_shortcuts();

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
        on!(self, player, on_toggle_play, |app| app.toggle_play());
        on!(self, player, on_next, |app| app.skip());
        on!(self, player, on_previous, |app| app.previous());
        on!(self, player, on_seek, |app, share| app.seek(f64::from(share) * app.duration()));
        on!(self, player, on_seek_to, |app, seconds| app.seek(f64::from(seconds)));
        on!(self, player, on_set_volume, |app, volume| app.change_volume(|s| {
            s.volume = volume;
            s.muted = false;
        }));
        on!(self, player, on_toggle_mute, |app| app.change_volume(|s| s.muted = !s.muted));
        on!(self, player, on_toggle_shuffle, |app| app.toggle_shuffle());
        on!(self, player, on_cycle_repeat, |app| app.cycle_repeat());
        on!(self, player, on_toggle_mini, |app| app.toggle_mini());
        on!(self, player, on_toggle_lyrics_window, |app| app.toggle_lyrics_window());
        on!(self, player, on_toggle_fullscreen, |app| app.toggle_fullscreen());
        on!(self, player, on_toggle_favorite, |app| {
            let current = app.queue.borrow().current();
            app.toggle_favorites(current.into_iter().collect());
        });
        on!(self, player, on_rate, |app, stars| {
            let current = app.queue.borrow().current();
            app.rate(current.into_iter().collect(), stars);
        });
        on!(self, player, on_waveform_size, |app, width, height| {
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
        let weak = self.window.as_weak();
        self.notice_end.start(TimerMode::SingleShot, Duration::from_secs(10), move || {
            if let Some(window) = weak.upgrade() {
                window.global::<Status>().set_notice("".into());
            }
        });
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
        self.show_plain_columns();
        self.show_pinned();
        if tab == Tab::Tracks {
            let ids = {
                let collection = self.collection.borrow();
                shelf::sorted_tracks(&library, &collection, &search, shelf.get_sort(), shelf.get_descending())
            };
            shelf.set_summary(format!("{} track{}", ids.len(), if ids.len() == 1 { "" } else { "s" }).into());
            shelf.set_empty(ids.is_empty());
            self.groups.show(&library, Vec::new(), 1);
            self.tracks.show(&library, ids);
            return;
        }
        let mut groups = if tab == Tab::Playlists {
            shelf::playlists(&library, &self.collection.borrow(), &search)
        } else if tab == Tab::Folders {
            let toggled = self.folders_toggled.borrow();
            // The folders of the library start open, the others closed. A search opens all.
            let is_open = |path: &str| !search.trim().is_empty() || library.folder_paths().any(|p| p == path) != toggled.contains(path);
            shelf::folder_tree(&library, &search, &is_open)
        } else {
            shelf::groups(&library, tab, &search, shelf.get_group_sort())
        };
        if tab == Tab::Playlists {
            let held: usize = groups.iter().map(|group| group.tracks.len()).sum();
            let many = |number: usize, name: &str| format!("{number} {name}{}", if number == 1 { "" } else { "s" });
            shelf.set_playlists_about(format!("{} · {}", many(groups.len(), "collection"), many(held, "track")).into());
        } else if tab != Tab::Folders && shelf.get_group_descending() {
            groups.reverse();
        }
        if tab == Tab::Folders {
            let roots = groups.iter().filter(|group| group.branch.as_ref().is_some_and(|branch| branch.depth == 0));
            let tracks: Vec<u32> = roots.flat_map(|group| group.tracks.iter().copied()).collect();
            shelf.set_summary(format!("{} track{}", tracks.len(), if tracks.len() == 1 { "" } else { "s" }).into());
        } else {
            self.show_group_summary(groups.len());
        }
        shelf.set_empty(groups.is_empty());
        self.tracks.show(&library, Vec::new());
        let columns = self.columns_for(tab);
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

    /// How many cards of a tab go side by side.
    fn columns_for(&self, tab: Tab) -> usize {
        let width = self.page_width.get();
        let fit = |margin: f32, pitch: f32| (((width - margin) / pitch) as usize).max(1);
        match tab {
            Tab::Albums => fit(19.0, 172.0).max(2),
            Tab::Genres | Tab::Years => fit(26.0, 239.0),
            Tab::Playlists => fit(44.0, 292.0),
            _ => 1,
        }
    }

    fn show_group_summary(&self, count: usize) {
        let shelf = self.window.global::<Shelf>();
        shelf.set_summary(format!("{count} {}", match shelf.get_tab() {
            Tab::Albums => "albums",
            Tab::Artists => "artists",
            Tab::Genres => "genres",
            Tab::Years => "years",
            _ => "playlists",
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

    fn set_width(self: &Rc<Self>, width: f32) {
        self.page_width.set(width);
        let shelf = self.window.global::<Shelf>();
        let columns = self.columns_for(shelf.get_tab());
        shelf.set_columns(columns as i32);
        self.groups.set_columns(columns);
        self.show_hero();
    }

    fn open_group(self: &Rc<Self>, index: usize) {
        let Some(group) = self.groups.groups.borrow().get(index).cloned() else { return };
        if let Some(branch) = &group.branch {
            return self.open_branch(branch, &group.tracks);
        }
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
        self.show_detail_words(&group);
        self.show_pinned();
        self.tracks.show(&library, group.tracks);
    }

    /// Opens or closes a folder. A track is played with the rest of its folder.
    fn open_branch(self: &Rc<Self>, branch: &shelf::Branch, tracks: &[u32]) {
        if branch.kind == BranchKind::Track {
            let beside: Vec<u32> = {
                let groups = self.groups.groups.borrow();
                let same = |group: &&shelf::Group| {
                    group.branch.as_ref().is_some_and(|b| b.kind == BranchKind::Track && b.path == branch.path)
                };
                groups.iter().filter(same).flat_map(|group| group.tracks.iter().copied()).collect()
            };
            let at = beside.iter().position(|track| tracks.contains(track));
            return self.play_list(beside, at);
        }
        if self.search.borrow().trim().is_empty() {
            let mut toggled = self.folders_toggled.borrow_mut();
            if !toggled.remove(&branch.path) {
                toggled.insert(branch.path.clone());
            }
            drop(toggled);
            self.refresh_library();
        }
    }

    fn close_group(&self) {
        let shelf = self.window.global::<Shelf>();
        shelf.set_detail_open(false);
        shelf.set_detail_kind(DetailKind::Plain);
        shelf.set_selected(0);
        shelf.set_empty(false);
        self.opened_list.set(None);
        self.show_plain_columns();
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

    fn replace_library(self: &Rc<Self>, mut library: Library) {
        let guests = self.library.borrow().guests().to_vec();
        library.welcome(guests);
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
        self.show_pinned();
    }

    // --- Queue -----------------------------------------------------------------------------

    fn show_queue(&self) {
        let queue = self.queue.borrow();
        self.queue_list.show(&self.library.borrow(), queue.tracks.clone());
        self.queue_list.set_playing_place((!queue.tracks.is_empty()).then_some(queue.at));
        self.window.global::<Shelf>().set_queue_at(queue.at as i32);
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
            let groups = self.groups.groups.borrow();
            // The first folders hold the tracks of all the others.
            let whole = groups.iter().filter(|group| group.branch.as_ref().is_none_or(|branch| branch.depth == 0));
            whole.flat_map(|group| group.tracks.iter().copied()).collect()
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
        self.presence.send(crate::discord::Update::Playing(playing));
        self.show(|player| player.set_playing(playing));
    }

    fn set_position(&self, seconds: f64) {
        self.playback.position.set(seconds);
        #[cfg(target_os = "linux")]
        self.media.send(crate::media::Update::Position(seconds));
        self.presence.send(crate::discord::Update::Position(seconds));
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
        let gain = self.gain_of(self.queue.borrow().current());
        self.send(move |engine| {
            let started = engine
                .call(Command::Load { path, gain })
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
        let gain = self.gain_of(next);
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
                engine.call(Command::Preload { path, gain }).ok();
            }
        });
    }

    // --- Loudness --------------------------------------------------------------------------

    /// What evens out the loudness of a track, with where it comes from.
    fn gain_and_origin(&self, id: Option<u32>) -> (Gain, &'static str) {
        let same = |gain| Gain { stereo: gain, around: gain };
        let settings = self.settings.borrow();
        let library = self.library.borrow();
        let Some(track) = id.and_then(|id| library.tracks().get(id as usize)) else { return (Gain::default(), "") };
        let tagged = match settings.normalization {
            Normalization::Off => return (Gain::default(), ""),
            Normalization::Track => track.replaygain_track_gain_db,
            Normalization::Album => track.replaygain_album_gain_db.or(track.replaygain_track_gain_db),
        };
        // ReplayGain aims at -18 LUFS. The limits are those of Astra.
        if let Some(gain) = tagged {
            return (same((gain as f32 + settings.loudness_target + 18.0).clamp(-18.0, 6.0)), "ReplayGain");
        }
        let needed = |lufs: f32, peak: f32| {
            let room = 20.0 * (0.98 / peak.max(1e-3)).log10();
            (settings.loudness_target - lufs).clamp(-18.0, 6.0).min(room.max(-18.0))
        };
        match self.collection.borrow().loudness.get(&track.path) {
            // Measured when more than two channels were always folded down.
            Some(found) if found.around.is_none() && (3..=8).contains(&track.channels.unwrap_or(2)) => (Gain::default(), ""),
            Some(found) => {
                let stereo = needed(found.lufs, found.peak);
                (Gain { stereo, around: found.around.map_or(stereo, |(lufs, peak)| needed(lufs, peak)) }, "measured")
            }
            None => (Gain::default(), ""),
        }
    }

    fn gain_of(&self, id: Option<u32>) -> Gain {
        self.gain_and_origin(id).0
    }

    fn needs_measure(&self, id: Option<u32>) -> bool {
        self.settings.borrow().normalization != Normalization::Off && id.is_some() && self.gain_and_origin(id).1.is_empty()
    }

    fn measured(&self, path: &str, analysis: &source::Analysis) {
        // Silence is noted too, not to be measured again each time.
        let found = analysis.loudness.unwrap_or(source::Loudness { lufs: -70.0, peak: 0.0, around: Some((-70.0, 0.0)) });
        self.collection.borrow_mut().loudness.insert(path.to_string(), found);
        self.collection_changed.set(true);
    }

    fn apply_gain(&self) {
        let (gain, origin) = self.gain_and_origin(self.queue.borrow().current());
        self.send(move |engine| {
            let around = engine.call(Command::SetGain(gain)).is_ok_and(|state| state["outputChannels"].as_u64() > Some(2));
            let heard = if around { gain.around } else { gain.stereo };
            let text = if origin.is_empty() { String::new() } else { format!("Current track: {heard:+.1} dB ({origin})") };
            on_ui(move |app| app.window.global::<Preferences>().set_gain(text.into()));
        });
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
        self.show_preferences();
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
        page.set_spatial(settings.spatial as i32);
        page.set_spatial_angle(settings.spatial_angle);
        page.set_fade(settings.fade);
        page.set_online_lyrics(settings.online_lyrics);
        self.show_discord(&settings.discord);
        let output = settings.device.clone().unwrap_or_else(|| "System Default Output".into());
        self.window.global::<Player>().set_output(output.into());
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
            let chips: Vec<SharedString> = track.map(|t| {
                let depth = t.bit_depth.map(|b| format!("{b}-bit"));
                let rate = t.sample_rate.map(|r| format!("{} kHz", f64::from(r) / 1000.0));
                [Some(t.format.to_uppercase()), depth, rate].into_iter().flatten().map(Into::into).collect()
            }).unwrap_or_default();
            player.set_chips(ModelRc::new(VecModel::from(chips)));
            player.set_duration(track.map_or(0.0, |t| t.duration as f32));
        });
        self.show_up_next();
        self.show_info();
    }

    fn show_up_next(&self) {
        let (library, queue) = (self.library.borrow(), self.queue.borrow());
        let next = queue.following(true).filter(|at| *at != queue.at);
        let track = next.and_then(|at| library.tracks().get(queue.tracks[at] as usize));
        let player = self.window.global::<Player>();
        player.set_next_title(track.map(|t| t.title.as_str().into()).unwrap_or_default());
        player.set_next_artist(track.map(|t| t.artist.as_str().into()).unwrap_or_default());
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
        self.window.global::<Shelf>().set_queue_at(self.queue.borrow().at as i32);
        self.changed.set(true);

        #[cfg(target_os = "linux")]
        self.media.send(crate::media::Update::Track(track.map(|track| crate::media::Track {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration: track.duration,
            cover: track.artwork_hash.as_ref().map(|hash| format!("file://{}", self.cache_dir.join("artwork").join(hash).display())),
        })));

        self.presence.send(crate::discord::Update::Song(track.map(|track| {
            let first = |names: &[String], whole: &str| names.first().cloned().unwrap_or_else(|| whole.to_string());
            let album_artist = track.album_artist.as_ref().filter(|name| !name.eq_ignore_ascii_case("Various Artists"));
            crate::discord::Song {
                title: track.title.clone(),
                artist: track.artist.clone(),
                album_artist: match album_artist {
                    Some(whole) => first(&track.album_artist_names, whole),
                    None => first(&track.artist_names, &track.artist),
                },
                album: track.album.clone(),
                codec: track.codec.clone().unwrap_or_else(|| track.format.clone()),
                bit_depth: track.bit_depth,
                sample_rate: track.sample_rate,
                atmos: track.is_atmos_joc.is_some_and(|atmos| atmos != 0),
                duration: track.duration,
            }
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
        self.show_backdrops();
    }

    fn toggle_fullscreen(self: &Rc<Self>) {
        let player = self.window.global::<Player>();
        let on = !player.get_fullscreen();
        player.set_fullscreen(on);
        frame::set_fullscreen(self.window.window(), on, &self.was_maximized);
        self.show_cover();
        if !on {
            heap::release();
        }
    }

    fn show_waveform(&self) {
        let (width, height) = self.waveform_size.get();
        let image = draw_waveform(&self.levels.borrow(), width, height, self.window.window().scale_factor());
        self.window.global::<Player>().set_waveform(image);
    }

    // --- Lyrics ----------------------------------------------------------------------------

    fn toggle_online_lyrics(&self) {
        let on = !self.settings.borrow().online_lyrics;
        self.settings.borrow_mut().online_lyrics = on;
        self.window.global::<Preferences>().set_online_lyrics(on);
        self.changed.set(true);
        if self.lyrics.borrow().is_none() {
            self.look_for_lyrics();
        }
    }

    // --- Discord ---------------------------------------------------------------------------

    fn show_discord(&self, discord: &Discord) {
        let page = self.window.global::<Preferences>();
        page.set_discord(discord.enabled);
        page.set_discord_cover(discord.cover_art);
        page.set_discord_icon(discord.icon);
        page.set_discord_status(discord.status as i32);
        page.set_discord_info(discord.info as i32);
        page.set_discord_links(discord.links as i32);
        page.set_discord_pause(PAUSE_MINUTES.iter().position(|minutes| *minutes == discord.pause_minutes).unwrap_or(2) as i32);
        self.presence.send(crate::discord::Update::Options(discord.clone()));
    }

    fn change_discord(&self, change: impl FnOnce(&mut Discord)) {
        change(&mut self.settings.borrow_mut().discord);
        let discord = self.settings.borrow().discord.clone();
        self.show_discord(&discord);
        self.changed.set(true);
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
                    frame::drag(mini);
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
        let weak = Rc::downgrade(self);
        mini.global::<Player>().on_backdrop_size(move |width, height| {
            if let Some(app) = weak.upgrade() {
                app.mini_size.set((width, height));
                // It may be asked before the window is kept.
                Timer::single_shot(Duration::ZERO, move || app.show_backdrops());
            }
        });
        if let Err(error) = mini.show() {
            return self.notice(&error.to_string());
        }
        *self.mini.borrow_mut() = Some(mini);

        self.show_look();
        self.show_marks();
        self.show_backdrops();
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
        to.set_words(from.get_words());
        to.set_sung(from.get_sung());
        to.set_offset(from.get_offset());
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
        self.show_shortcuts();
        self.show_columns();
        self.show_playlist_names();
        self.refresh_library();
        self.show_folders();
        self.show_volume();
        self.show_sound();
        self.apply_sound();
        self.apply_room();
        self.show_modes();
        self.show_queue();
        let position = if self.queue.borrow().current().is_some() { self.settings.borrow().position } else { 0.0 };
        self.show_track();
        self.set_position(position);
        self.changed.set(false);
        heap::release();
    }

    /// Folders given on the command line join the library; audio files are played.
    pub fn open_arguments(self: &Rc<Self>, arguments: Vec<PathBuf>) {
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
        let paths: Vec<String> = files.iter().map(|file| file.to_string_lossy().into_owned()).collect();
        if shelf::find(&library, paths.iter()).len() == paths.len() {
            return self.play_paths(&paths);
        }
        std::thread::spawn(move || {
            let known: std::collections::HashSet<&str> = library.tracks().iter().map(|track| track.path.as_str()).collect();
            let unknown = files.iter().zip(&paths).filter(|(_, path)| !known.contains(path.as_str()));
            let (mut guests, mut failed) = (Vec::new(), None);
            for (file, path) in unknown {
                match library.read_track(file) {
                    Ok(track) => guests.push(track),
                    Err(error) => failed = Some(format!("Cannot open {path}: {error}")),
                }
            }
            drop(known);
            drop(library);
            on_ui(move |app| {
                if !guests.is_empty() {
                    let mut library = Library::clone(&app.library.borrow());
                    library.welcome(guests);
                    app.replace_library(library);
                }
                if let Some(error) = failed {
                    app.notice(&error);
                }
                app.play_paths(&paths);
            });
        });
    }

    /// Plays these at once, then goes on with the queue.
    fn play_paths(self: &Rc<Self>, paths: &[String]) {
        let ids = shelf::find(&self.library.borrow(), paths.iter());
        if ids.is_empty() {
            return;
        }
        let at = {
            let mut queue = self.queue.borrow_mut();
            ids.iter().rev().for_each(|track| queue.insert_next(*track));
            if queue.tracks.len() == ids.len() { 0 } else { queue.at + 1 }
        };
        self.show_queue();
        self.play_at(at, 0.0, true);
    }

    /// Brings the window to the front. `token` is the right to do so, given by the desktop.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    pub fn come_forward(&self, token: Option<&str>) {
        self.window.window().with_winit_window(|window| {
            window.set_minimized(false);
            window.focus_window();
            #[cfg(target_os = "linux")]
            if let Some(Err(error)) = token.map(|token| crate::instance::activate(window, token)) {
                eprintln!("[window] {error}");
            }
        });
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
