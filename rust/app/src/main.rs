#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art;
#[cfg(target_os = "linux")]
mod launcher;
#[cfg(target_os = "linux")]
mod media;
mod queue;
mod settings;
mod shelf;

use std::path::PathBuf;

slint::include_modules!();

/// Folder shared with the Tauri prototype, so that its library is found without a new scan.
const FOLDER: &str = "io.github.laksateef.astra-tauri";

fn user_dir(variable: &str, below_home: &str) -> PathBuf {
    let set = std::env::var_os(variable).map(PathBuf::from).filter(|path| path.is_absolute());
    let home = || PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default());
    set.unwrap_or_else(|| home().join(below_home)).join(FOLDER)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    astra_core::heap::limit();
    // Drawn on the processor: OpenGL took 147 MB where this takes 37, on a server without a
    // graphics card. SLINT_BACKEND=winit-femtovg brings OpenGL back.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select()?;
    }
    let data_dir = user_dir("XDG_DATA_HOME", ".local/share");
    let cache_dir = user_dir("XDG_CACHE_HOME", ".cache");
    std::fs::create_dir_all(&data_dir)?;
    #[cfg(target_os = "linux")]
    launcher::install(&data_dir);
    let arguments = std::env::args_os().skip(1).filter_map(|argument| std::fs::canonicalize(argument).ok()).collect();
    app::App::start(data_dir, cache_dir, arguments)?.run()?;
    Ok(())
}
