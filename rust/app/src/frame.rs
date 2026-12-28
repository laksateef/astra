//! What the windows without a system title bar have to do themselves.

use std::cell::Cell;
use std::time::Duration;

use slint::platform::{PointerEventButton, WindowEvent};
use slint::winit_030::{winit, WinitWindowAccessor};
use slint::{ComponentHandle, LogicalPosition, Timer, Window};

/// Moves the window with the pointer, which is pressed.
pub fn drag<T: ComponentHandle + 'static>(component: &T) {
    component.window().with_winit_window(|window| window.drag_window().ok());
    // The desktop takes the pointer and may keep the release for itself, as on Wayland. Without it,
    // the title bar stays pressed and receives every later click, even one on the close button.
    let weak = component.as_weak();
    Timer::single_shot(Duration::ZERO, move || {
        if let Some(component) = weak.upgrade() {
            // Outside of the window, so that it does not count as a click.
            let position = LogicalPosition::new(-1.0, -1.0);
            component.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        }
    });
}

/// `maximized` keeps what the window has to return to.
pub fn set_fullscreen(window: &Window, on: bool, maximized: &Cell<bool>) {
    if !cfg!(windows) {
        return window.set_fullscreen(on);
    }
    // Windows keeps the taskbar above a maximized window, even one as large as the screen.
    window.with_winit_window(|window| {
        if on {
            maximized.set(window.is_maximized());
            if maximized.get() {
                window.set_maximized(false);
            }
            window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        } else {
            window.set_fullscreen(None);
            if maximized.take() {
                window.set_maximized(true);
            }
        }
    });
}

/// Centers a window about to open, no larger than what the taskbar leaves. Windows would let it
/// go past the bottom of the screen, with the playback controls.
#[cfg(windows)]
pub fn fit(window: &Window, width: f32, height: f32) {
    #[repr(C)]
    #[derive(Default)]
    struct Area {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, parameter: u32, data: *mut Area, change: u32) -> i32;
        fn GetDpiForSystem() -> u32;
    }
    const GET_WORK_AREA: u32 = 0x30;

    let mut area = Area::default();
    // SAFETY: this action writes one RECT, which `Area` mirrors.
    let (found, dpi) = unsafe { (SystemParametersInfoW(GET_WORK_AREA, 0, &mut area, 0), GetDpiForSystem()) };
    let (across, down) = (area.right - area.left, area.bottom - area.top);
    if found == 0 || across <= 0 || down <= 0 {
        return;
    }
    let pixels = |length: f32| (length * dpi as f32 / 96.0).round() as i32;
    let (width, height) = (pixels(width).min(across), pixels(height).min(down));
    window.set_size(slint::PhysicalSize::new(width as u32, height as u32));
    window.set_position(slint::PhysicalPosition::new(area.left + (across - width) / 2, area.top + (down - height) / 2));
}
