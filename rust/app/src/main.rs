#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art;
mod backdrop;
mod discord;
mod frame;
mod instance;
#[cfg(target_os = "linux")]
mod launcher;
#[cfg(target_os = "linux")]
mod media;
mod queue;
mod settings;
mod shelf;

use std::path::PathBuf;

slint::include_modules!();

/// Named after an earlier prototype. Changing it would lose the libraries already there.
const FOLDER: &str = "io.github.laksateef.astra-tauri";

fn user_dir(variable: &str, below_home: &str) -> PathBuf {
    let set = std::env::var_os(variable).map(PathBuf::from).filter(|path| path.is_absolute());
    let home = || PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default());
    set.unwrap_or_else(|| home().join(below_home)).join(FOLDER)
}

/// The path of a file or folder that exists. Windows would answer `canonicalize` with a `\\?\`
/// path, which is not how the library names its files.
fn full_path(argument: PathBuf) -> Option<PathBuf> {
    if cfg!(windows) {
        std::path::absolute(argument).ok().filter(|path| path.exists())
    } else {
        std::fs::canonicalize(argument).ok()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    astra_core::heap::limit();
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).filter_map(|argument| full_path(argument.into())).collect();
    let data_dir = user_dir("XDG_DATA_HOME", ".local/share");
    // Two at once would write over each other's lists and settings.
    if instance::hand_over(&data_dir, &arguments) {
        return Ok(());
    }
    // Drawn on the processor: OpenGL took 147 MB where this takes 37, on a server without a
    // graphics card. SLINT_BACKEND=winit-femtovg brings OpenGL back.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select()?;
    }
    let cache_dir = user_dir("XDG_CACHE_HOME", ".cache");
    std::fs::create_dir_all(&data_dir)?;
    #[cfg(target_os = "linux")]
    launcher::install(&data_dir);
    let listener = instance::listen(&data_dir);
    let app = app::App::start(data_dir, cache_dir, arguments)?;
    if let Some(listener) = listener {
        instance::answer(listener);
    }
    app.run()?;
    Ok(())
}
