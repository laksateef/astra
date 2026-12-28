//! One Astra at a time: a second one gives its files to the first and stops.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
pub use wayland::activate;

#[cfg(target_os = "linux")]
use unix as system;
#[cfg(not(target_os = "linux"))]
use loopback as system;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Call {
    paths: Vec<PathBuf>,
    token: Option<String>,
    /// What proves that the caller can read the files of the user, where the system does not check it.
    secret: Option<String>,
}

/// Gives the files to an Astra that is already open. Returns whether there was one.
pub fn hand_over(data_dir: &Path, paths: &[PathBuf]) -> bool {
    let Some((mut stream, secret)) = system::connect(data_dir) else { return false };
    let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"].iter().find_map(|name| std::env::var(name).ok());
    let call = Call { paths: paths.to_vec(), token: token.filter(|token| !token.is_empty()), secret };
    serde_json::to_vec(&call).is_ok_and(|bytes| stream.write_all(&bytes).is_ok())
}

/// From now on the next ones call this Astra, which answers once it is ready.
pub fn listen(data_dir: &Path) -> Option<(system::Listener, Option<String>)> {
    system::listen(data_dir).inspect_err(|error| eprintln!("[instance] {error}")).ok()
}

pub fn answer((listener, secret): (system::Listener, Option<String>)) {
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut bytes = Vec::new();
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            if stream.read_to_end(&mut bytes).is_err() {
                continue;
            }
            if let Some(call) = serde_json::from_slice::<Call>(&bytes).ok().filter(|call| call.secret == secret) {
                crate::app::on_ui(move |app| {
                    app.come_forward(call.token.as_deref());
                    app.open_arguments(call.paths);
                });
            }
        }
    });
}

#[cfg(target_os = "linux")]
mod unix {
    use std::io::{Error, ErrorKind, Result};
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};

    pub use std::os::unix::net::UnixListener as Listener;

    /// In the folder of the session, which only its user can open.
    fn socket() -> Option<PathBuf> {
        let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|path| path.is_absolute())?;
        Some(folder.join(format!("{}.sock", crate::launcher::ID)))
    }

    pub fn connect(_: &Path) -> Option<(UnixStream, Option<String>)> {
        Some((UnixStream::connect(socket()?).ok()?, None))
    }

    pub fn listen(_: &Path) -> Result<(Listener, Option<String>)> {
        let path = socket().ok_or_else(|| Error::new(ErrorKind::NotFound, "XDG_RUNTIME_DIR is not set"))?;
        // Nobody answered there: what is left is from an Astra that was stopped.
        std::fs::remove_file(&path).ok();
        Ok((Listener::bind(&path)?, None))
    }
}

/// A port of this computer only. Every user of the computer can call it, so a file of the user
/// holds a secret to repeat.
#[cfg(not(target_os = "linux"))]
mod loopback {
    use std::hash::{BuildHasher, RandomState};
    use std::io::Result;
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::path::Path;
    use std::time::Duration;

    pub use std::net::TcpListener as Listener;

    const FILE: &str = "instance";

    pub fn connect(data_dir: &Path) -> Option<(TcpStream, Option<String>)> {
        let text = std::fs::read_to_string(data_dir.join(FILE)).ok()?;
        let (port, secret) = text.split_once(' ')?;
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port.parse().ok()?));
        Some((TcpStream::connect_timeout(&address, Duration::from_millis(500)).ok()?, Some(secret.into())))
    }

    pub fn listen(data_dir: &Path) -> Result<(Listener, Option<String>)> {
        let listener = Listener::bind((Ipv4Addr::LOCALHOST, 0))?;
        // The keys of a `RandomState` come from the random generator of the system.
        let secret: String = (0..4).map(|part| format!("{:016x}", RandomState::new().hash_one(part))).collect();
        std::fs::write(data_dir.join(FILE), format!("{} {secret}", listener.local_addr()?.port()))?;
        Ok((listener, Some(secret)))
    }
}

#[cfg(target_os = "linux")]
mod wayland {
    use slint::winit_030::winit;
    use wayland_backend::client::{Backend, ObjectId};
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_registry::WlRegistry, wl_surface::WlSurface};
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;
    use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};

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
}
