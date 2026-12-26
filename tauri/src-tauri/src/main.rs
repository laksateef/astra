#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod windows;

use std::path::Path;
use std::sync::Mutex;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde_json::{json, Value};
use tauri::http;
use tauri::ipc::Response;
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use astra_core::dsp::DspConfig;
use astra_core::engine::{Command, Engine};
use astra_core::library::Library;
use astra_core::{heap, library, lyrics, source, usage};

type LibraryState<'a> = State<'a, Mutex<Library>>;

// Commands are `async` so that decoding and disk access never run on the window's thread.

#[tauri::command]
async fn audio(engine: State<'_, Engine>, action: String, path: Option<String>, value: Option<f64>) -> Result<Value, String> {
    let path = path.unwrap_or_default();
    let number = value.unwrap_or(0.0);
    engine.call(match action.as_str() {
        "load" => Command::Load { path, gain_db: number as f32 },
        "preload" => Command::Preload { path, gain_db: number as f32 },
        "promote" => Command::Promote { path },
        "clearNext" => Command::ClearNext,
        "play" => Command::Play,
        "pause" => Command::Pause,
        "stop" => Command::Stop,
        "seek" => Command::Seek(number),
        "gain" => Command::SetGain(number as f32),
        "snapshot" => Command::Snapshot,
        _ => return Err(format!("Unknown audio action: {action}")),
    })
}

#[tauri::command]
async fn audio_dsp(engine: State<'_, Engine>, config: DspConfig) -> Result<Value, String> {
    engine.call(Command::SetDsp(config))
}

#[tauri::command]
async fn library_page(library: LibraryState<'_>, offset: usize, limit: usize) -> Result<Response, String> {
    let library = library.lock().unwrap();
    let total = library.tracks().len();
    let tracks: Vec<_> = library.tracks().iter().skip(offset).take(limit).collect();
    let next_offset = offset + tracks.len();
    let has_more = next_offset < total;
    let response = as_text(&TrackPage { tracks, offset, limit, total, next_offset, has_more });
    if !has_more {
        heap::release();
    }
    response
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TrackPage<'a> {
    tracks: Vec<&'a library::Track>,
    offset: usize,
    limit: usize,
    total: usize,
    next_offset: usize,
    has_more: bool,
}

/// Straight to JSON text: a `Value` tree of thousands of tracks takes many times their size.
fn as_text(data: &impl serde::Serialize) -> Result<Response, String> {
    serde_json::to_string(data).map(Response::new).map_err(|e| e.to_string())
}

/// Tracks whose `field` equals `value`; `search` matches title, artist or album.
#[tauri::command]
async fn library_filter(library: LibraryState<'_>, field: String, values: Vec<String>) -> Result<Response, String> {
    let library = library.lock().unwrap();
    let first = values.first().cloned().unwrap_or_default();
    let needle = first.to_lowercase();
    let matches = |track: &&library::Track| match field.as_str() {
        "path" => values.contains(&track.path),
        "albumKey" => track.album_identity_key == first,
        "album" => track.album == first,
        "artist" => track.artist == first,
        "genre" => track.genre.as_ref() == Some(&first),
        "year" => track.year.map(|y| y.to_string()).unwrap_or_default() == first,
        "search" => [&track.title, &track.artist, &track.album].iter().any(|t| t.to_lowercase().contains(&needle)),
        _ => false,
    };
    as_text(&library.tracks().iter().filter(matches).collect::<Vec<_>>())
}

#[tauri::command]
async fn library_list(library: LibraryState<'_>, kind: String) -> Result<Value, String> {
    let library = library.lock().unwrap();
    Ok(match kind.as_str() {
        "albums" => library.albums(),
        "artists" => library.artists(),
        "genres" => library.genres(),
        "folders" => library.folders(),
        "count" => json!(library.tracks().len()),
        "duration" => json!(library.tracks().iter().map(|t| t.duration).sum::<f64>()),
        _ => return Err(format!("Unknown list: {kind}")),
    })
}

#[tauri::command]
async fn library_add_folder(library: LibraryState<'_>, path: String) -> Result<Value, String> {
    let result = library.lock().unwrap().add_folder(&path);
    heap::release();
    result
}

#[tauri::command]
async fn library_remove_folder(library: LibraryState<'_>, path: String) -> Result<(), String> {
    library.lock().unwrap().remove_folder(&path)
}

#[tauri::command]
async fn library_rescan(library: LibraryState<'_>) -> Result<Value, String> {
    let result = library.lock().unwrap().rescan();
    heap::release();
    result
}

#[tauri::command]
async fn artwork(library: LibraryState<'_>, hash: String, max_edge: Option<u32>) -> Result<Option<String>, String> {
    let picture = library.lock().unwrap().artwork(&hash, max_edge);
    Ok(picture.map(|(bytes, mime)| format!("data:{mime};base64,{}", BASE64.encode(bytes))))
}

/// Serves astra-artwork://art/<thumb|card|full>/<hash>, the addresses the interface puts in images.
fn serve_artwork(app: &tauri::AppHandle, path: &str) -> http::Response<Vec<u8>> {
    let mut parts = path.trim_start_matches('/').split('/');
    let max_edge = match parts.next() {
        Some("thumb") => Some(96),
        Some("card") => Some(320),
        _ => None,
    };
    let library = app.state::<Mutex<Library>>();
    let picture = library.lock().unwrap().artwork(parts.next().unwrap_or_default(), max_edge);
    let response = http::Response::builder().header("Access-Control-Allow-Origin", "*");
    match picture {
        Some((bytes, mime)) => response.header("Content-Type", mime).body(bytes),
        None => response.status(404).body(Vec::new()),
    }
    .expect("valid response")
}

#[tauri::command]
async fn track_metadata(library: LibraryState<'_>, path: String) -> Result<Value, String> {
    let track = library.lock().unwrap().read_track(Path::new(&path))?;
    Ok(json!({
        "title": track.title, "artist": track.artist, "album": track.album, "albumArtist": track.album_artist,
        "year": track.year, "trackNumber": track.track_number, "duration": track.duration, "format": track.format,
        "sampleRate": track.sample_rate, "channels": track.channels, "codec": track.codec,
        "artworkHash": track.artwork_hash
    }))
}

#[tauri::command]
async fn choose_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    Ok(app.dialog().file().blocking_pick_folder().map(|folder| folder.to_string()))
}

#[tauri::command]
async fn choose_text_file(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let dialog = app.dialog().file().add_filter("Lyrics", &["lrc", "xlrc", "txt"]);
    Ok(dialog.blocking_pick_file().map(|file| file.to_string()))
}

#[tauri::command]
async fn read_text_file(path: String) -> Result<String, String> {
    lyrics::read_text(Path::new(&path))
}

#[tauri::command]
async fn lyrics_sidecar(path: String) -> serde_json::Map<String, Value> {
    lyrics::sidecar(Path::new(&path))
}

#[tauri::command]
async fn lyrics_tags(path: String) -> Vec<String> {
    lyrics::tags(Path::new(&path))
}

#[tauri::command]
async fn http_get(url: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || lyrics::http_get(&url)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn app_usage(meter: State<'_, usage::Meter>) -> Result<Value, String> {
    meter.read()
}

#[tauri::command]
async fn waveform(path: String) -> Result<Vec<f32>, String> {
    tauri::async_runtime::spawn_blocking(move || source::waveform(&path)).await.map_err(|e| e.to_string())?
}

/// Audio files given on the command line, played once the interface is ready.
#[tauri::command]
fn launch_files() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .filter_map(|arg| std::fs::canonicalize(arg).ok())
        .filter(|path| path.is_file() && library::is_audio(path))
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

#[tauri::command]
fn log_error(text: String) {
    eprintln!("[interface] {text}");
}

fn main() {
    heap::limit();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("astra-artwork", |context, request, responder| {
            let app = context.app_handle().clone();
            std::thread::spawn(move || responder.respond(serve_artwork(&app, request.uri().path())));
        })
        .manage(usage::Meter::default())
        // The small windows have nothing to show without the main one.
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .setup(|app| {
            let mut library = Library::open(&app.path().app_data_dir()?, &app.path().app_cache_dir()?);
            // Folders given on the command line join the library.
            for folder in std::env::args_os().skip(1).filter_map(|arg| std::fs::canonicalize(arg).ok()) {
                if folder.is_dir() {
                    library.add_folder(&folder.to_string_lossy())?;
                }
            }
            app.manage(Mutex::new(library));
            let handle = app.handle().clone();
            app.manage(Engine::start(move |event| {
                handle.emit("native-audio", event).ok();
            }));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            audio,
            audio_dsp,
            library_page,
            library_filter,
            library_list,
            library_add_folder,
            library_remove_folder,
            library_rescan,
            artwork,
            track_metadata,
            choose_folder,
            choose_text_file,
            read_text_file,
            lyrics_sidecar,
            lyrics_tags,
            http_get,
            windows::secondary_open,
            windows::secondary_close,
            windows::secondary_state,
            windows::mini_toggle_on_top,
            app_usage,
            waveform,
            launch_files,
            log_error
        ])
        .run(tauri::generate_context!())
        .expect("Astra could not start");
}
