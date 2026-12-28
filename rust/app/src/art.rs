//! Covers for the interface: decoded away from the window thread, and only a few kept.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};

use astra_core::library::Library;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Side of the covers in lists, and of the larger ones, in pixels.
pub const SMALL: u32 = 96;
pub const LARGE: u32 = 320;
/// For the full screen view.
pub const HUGE: u32 = 900;

/// About 11 MB of small covers and 30 MB of large ones at most, whatever the library holds.
const KEPT_SMALL: usize = 300;
const KEPT_LARGE: usize = 72;
const KEPT_HUGE: usize = 1;

type Key = (String, u32);
type Waiter = Box<dyn Fn()>;

struct Entry {
    image: Image,
    used: u64,
}

#[derive(Default)]
struct Wanted {
    /// Latest first: what is on screen matters more than what was scrolled past.
    stack: Mutex<Vec<(Key, Arc<Library>)>>,
    added: Condvar,
}

pub struct Covers {
    ready: RefCell<HashMap<Key, Entry>>,
    waiting: RefCell<HashMap<Key, Vec<Waiter>>>,
    clock: std::cell::Cell<u64>,
    wanted: Arc<Wanted>,
}

impl Covers {
    /// `deliver` is called from a worker thread and must pass its arguments to `loaded`.
    pub fn new(deliver: impl Fn(String, u32, Option<SharedPixelBuffer<Rgba8Pixel>>) + Send + Clone + 'static) -> Self {
        let wanted = Arc::new(Wanted::default());
        for _ in 0..2 {
            let (wanted, deliver) = (wanted.clone(), deliver.clone());
            std::thread::spawn(move || loop {
                let mut stack = wanted.stack.lock().unwrap();
                while stack.is_empty() {
                    stack = wanted.added.wait(stack).unwrap();
                }
                let ((hash, size), library) = stack.pop().unwrap();
                drop(stack);
                let pixels = library.artwork(&hash, Some(size)).and_then(|(bytes, _)| decode(&bytes, size));
                deliver(hash, size, pixels);
            });
        }
        Self { ready: RefCell::default(), waiting: RefCell::default(), clock: Default::default(), wanted }
    }

    /// The cover if it is ready. Otherwise nothing yet, and `waiter` runs once it is.
    pub fn get(&self, library: &Arc<Library>, hash: Option<&String>, size: u32, waiter: impl Fn() + 'static) -> Image {
        let Some(hash) = hash else { return Image::default() };
        let key = (hash.clone(), size);
        self.clock.set(self.clock.get() + 1);
        if let Some(entry) = self.ready.borrow_mut().get_mut(&key) {
            entry.used = self.clock.get();
            return entry.image.clone();
        }
        let mut waiting = self.waiting.borrow_mut();
        let waiters = waiting.entry(key.clone()).or_default();
        if waiters.is_empty() {
            self.wanted.stack.lock().unwrap().push((key, library.clone()));
            self.wanted.added.notify_one();
        }
        waiters.push(Box::new(waiter));
        Image::default()
    }

    pub fn loaded(&self, hash: String, size: u32, pixels: Option<SharedPixelBuffer<Rgba8Pixel>>) {
        let key = (hash, size);
        let image = pixels.map(Image::from_rgba8_premultiplied).unwrap_or_default();
        {
            let mut ready = self.ready.borrow_mut();
            ready.insert(key.clone(), Entry { image, used: self.clock.get() });
            let limit = match size {
                SMALL => KEPT_SMALL,
                LARGE => KEPT_LARGE,
                _ => KEPT_HUGE,
            };
            if ready.keys().filter(|(_, s)| *s == size).count() > limit {
                let oldest = ready.iter().filter(|((_, s), _)| *s == size).min_by_key(|(_, e)| e.used);
                if let Some(oldest) = oldest.map(|(key, _)| key.clone()) {
                    ready.remove(&oldest);
                }
            }
        }
        let waiters = self.waiting.borrow_mut().remove(&key).unwrap_or_default();
        waiters.iter().for_each(|waiter| waiter());
    }
}

/// A square picture with rounded corners, which not every renderer can clip by itself.
fn decode(bytes: &[u8], size: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let picture = image::load_from_memory(bytes).ok()?;
    let side = picture.width().min(picture.height());
    if side == 0 {
        return None;
    }
    let square = picture.crop_imm((picture.width() - side) / 2, (picture.height() - side) / 2, side, side);
    let square = if side > size { square.thumbnail_exact(size, size) } else { square }.to_rgba8();
    let side = square.width();
    let radius = side as f32 * match size {
        SMALL => 0.13,
        LARGE => 0.04,
        _ => 0.025,
    };
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(side, side);
    for ((x, y, from), to) in square.enumerate_pixels().zip(pixels.make_mut_slice()) {
        // Distance past the center of the nearest corner's circle.
        let past = |at: u32| (radius - (at as f32 + 0.5)).max(at as f32 + 0.5 - (side as f32 - radius)).max(0.0);
        let inside = (radius + 0.5 - past(x).hypot(past(y))).clamp(0.0, 1.0);
        let alpha = f32::from(from[3]) * inside;
        let channel = |c: u8| (f32::from(c) * alpha / 255.0) as u8;
        *to = Rgba8Pixel { r: channel(from[0]), g: channel(from[1]), b: channel(from[2]), a: alpha as u8 };
    }
    Some(pixels)
}
