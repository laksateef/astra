//! One Astra at a time: a second one gives its files to the first and stops.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slint::winit_030::winit;
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Call {
    paths: Vec<PathBuf>,
    token: Option<String>,
}

/// In the folder of the session, which only its user can open.
fn socket() -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|path| path.is_absolute())?;
    Some(folder.join(format!("{}.sock", crate::launcher::ID)))
}

/// Gives the files to an Astra that is already open. Returns whether there was one.
pub fn hand_over(paths: &[PathBuf]) -> bool {
    let Some(mut stream) = socket().and_then(|path| UnixStream::connect(path).ok()) else { return false };
    let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"].iter().find_map(|name| std::env::var(name).ok());
    let call = Call { paths: paths.to_vec(), token: token.filter(|token| !token.is_empty()) };
    serde_json::to_vec(&call).is_ok_and(|bytes| stream.write_all(&bytes).is_ok())
}

/// From now on the next ones call this Astra, which answers once it is ready.
pub fn listen() -> Option<UnixListener> {
    let path = socket()?;
    // Nobody answered there: what is left is from an Astra that was stopped.
    std::fs::remove_file(&path).ok();
    UnixListener::bind(&path).inspect_err(|error| eprintln!("[instance] {}: {error}", path.display())).ok()
}

pub fn answer(listener: UnixListener) {
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut bytes = Vec::new();
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            if stream.read_to_end(&mut bytes).is_err() {
                continue;
            }
            if let Ok(call) = serde_json::from_slice::<Call>(&bytes) {
                crate::app::on_ui(move |app| {
                    app.come_forward(call.token.as_deref());
                    app.open_arguments(call.paths);
                });
            }
        }
    });
}

struct Quiet;

impl Dispatch<WlRegistry, GlobalListContents> for Quiet {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

wayland_client::delegate_noop!(Quiet: XdgActivationV1);

/// Under Wayland a window comes to the front only with the token of the click that asked for it,
/// and winit takes one for new windows only.
pub fn activate(window: &winit::window::Window, token: &str) -> Result<(), Box<dyn std::error::Error>> {
    let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(surface)) =
        (window.display_handle()?.as_raw(), window.window_handle()?.as_raw())
    else {
        return Ok(());
    };
    // SAFETY: both pointers come from the window, which outlives this function.
    let (backend, surface) = unsafe {
        let backend = Backend::from_foreign_display(display.display.as_ptr().cast());
        (backend, ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast())?)
    };
    let connection = Connection::from_backend(backend);
    let (globals, queue) = registry_queue_init::<Quiet>(&connection)?;
    let activation: XdgActivationV1 = globals.bind(&queue.handle(), 1..=1, ())?;
    activation.activate(token.into(), &WlSurface::from_id(&connection, surface)?);
    activation.destroy();
    connection.flush()?;
    Ok(())
}
