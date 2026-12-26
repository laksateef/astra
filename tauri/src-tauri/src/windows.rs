//! The mini player and lyrics windows. They show what the main window sends them
//! (see secondaryWindow in tauri/bridge.ts).

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// What was asked for: some desktops do not report the real state of a window.
static MINI_ON_TOP: AtomicBool = AtomicBool::new(true);

fn state(app: &AppHandle, label: &str) -> Value {
    json!({
        "isOpen": app.get_webview_window(label).is_some(),
        "alwaysOnTop": label == "mini" && MINI_ON_TOP.load(Ordering::Relaxed)
    })
}

fn announce(app: &AppHandle, label: &str, state: Value) {
    app.emit(&format!("{label}:state"), state).ok();
}

fn builder<'a>(app: &'a AppHandle, label: &str) -> Result<WebviewWindowBuilder<'a, tauri::Wry, AppHandle>, String> {
    // Same sizes as the Electron version.
    let page = WebviewUrl::App(format!("index.html?window={label}").into());
    let builder = WebviewWindowBuilder::new(app, label, page).decorations(false);
    // The page of the mini player draws its own rounded corners.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.transparent(label == "mini");
    match label {
        "mini" => Ok(builder
            .title("Astra Mini Player")
            .inner_size(440.0, 164.0)
            .min_inner_size(300.0, 116.0)
            .max_inner_size(720.0, 720.0)
            .maximizable(false)
            .always_on_top(MINI_ON_TOP.load(Ordering::Relaxed))),
        "lyrics-popout" => Ok(builder.title("Astra Lyrics").inner_size(520.0, 420.0).min_inner_size(360.0, 220.0)),
        _ => Err(format!("Unknown window: {label}")),
    }
}

/// Shares the main window's web process: another one would cost over 100 MB.
#[cfg(target_os = "linux")]
fn build(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    use std::cell::RefCell;
    // Web views must stay on the window thread, so the main one waits there for the builder.
    thread_local!(static MAIN_VIEW: RefCell<Option<webkit2gtk::WebView>> = const { RefCell::new(None) });

    let main = app.get_webview_window("main").ok_or("The main window is closed")?;
    main.with_webview(|view| MAIN_VIEW.set(Some(view.inner()))).map_err(|e| e.to_string())?;
    let (sender, receiver) = std::sync::mpsc::channel();
    let (handle, label) = (app.clone(), label.to_string());
    app.run_on_main_thread(move || {
        let window = builder(&handle, &label).and_then(|builder| {
            let main_view = MAIN_VIEW.take().ok_or("The main window is closed")?;
            builder.with_related_view(main_view).build().map_err(|e| e.to_string())
        });
        sender.send(window).ok();
    })
    .map_err(|e| e.to_string())?;
    receiver.recv().map_err(|e| e.to_string())?
}

#[cfg(not(target_os = "linux"))]
fn build(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    builder(app, label)?.build().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn secondary_open(app: AppHandle, label: String) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&label) {
        window.unminimize().ok();
        return window.set_focus().map_err(|e| e.to_string());
    }
    let window = build(&app, &label)?;
    let (handle, name) = (app.clone(), label.clone());
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            announce(&handle, &name, json!({ "isOpen": false, "alwaysOnTop": false }));
        }
    });
    announce(&app, &label, state(&app, &label));
    Ok(())
}

#[tauri::command]
pub async fn secondary_close(app: AppHandle, label: String) -> Result<(), String> {
    app.get_webview_window(&label).map_or(Ok(()), |window| window.close().map_err(|e| e.to_string()))
}

#[tauri::command]
pub async fn secondary_state(app: AppHandle, label: String) -> Value {
    state(&app, &label)
}

#[tauri::command]
pub async fn mini_toggle_on_top(app: AppHandle) -> Result<Value, String> {
    let window = app.get_webview_window("mini").ok_or("The mini player is closed")?;
    let on_top = !MINI_ON_TOP.fetch_xor(true, Ordering::Relaxed);
    window.set_always_on_top(on_top).map_err(|e| e.to_string())?;
    let state = state(&app, "mini");
    announce(&app, "mini", state.clone());
    Ok(state)
}
