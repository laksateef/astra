//! Themes and accent color. The themes are those of Astra.

use std::rc::Rc;

use slint::{Color, ComponentHandle, ModelRc, VecModel};

use super::App;
use crate::art::SMALL;
use crate::{Fact, Preferences, Swatch, Theme};

struct Look {
    name: &'static str,
    light: bool,
    /// Page, panels and side bars.
    surfaces: [u32; 3],
    /// Red, green, blue and opacity of the texts, from the main one to the faintest, then of borders.
    inks: [(u32, f32); 4],
    accent: u32,
}

const WHITE: u32 = 0xffffff;
/// What each theme is, under its name.
const ABOUT: [&str; 7] = [
    "Current Astra look",
    "Neutral slate surfaces",
    "High-clarity neutral dark",
    "Deep blue-black contrast",
    "Low-glare warm dark",
    "Default theme with red accent",
    "Bright daylight surfaces",
];
const LOOKS: [Look; 7] = [
    Look {
        name: "Default",
        light: false,
        surfaces: [0x000000, 0x0a0a0a, 0x050505],
        inks: [(WHITE, 0.95), (WHITE, 0.6), (WHITE, 0.4), (WHITE, 0.08)],
        accent: 0x38bdf8,
    },
    Look {
        name: "Graphite",
        light: false,
        surfaces: [0x07080b, 0x141923, 0x0d1016],
        inks: [(WHITE, 0.95), (0xdbe2ef, 0.72), (0xbecadf, 0.46), (WHITE, 0.11)],
        accent: 0x4fc3f7,
    },
    Look {
        name: "Editor",
        light: false,
        surfaces: [0x0f0f0f, 0x1c1c1c, 0x171717],
        inks: [(0xf0f0f0, 1.0), (0xb8b8b8, 1.0), (0x9a9a9a, 1.0), (0x2a2a2a, 1.0)],
        accent: 0x38bdf8,
    },
    Look {
        name: "Midnight",
        light: false,
        surfaces: [0x03050b, 0x0b1220, 0x060b14],
        inks: [(0xecf4ff, 0.96), (0xc2d5f2, 0.72), (0xa5bbde, 0.5), (0xa9cbff, 0.16)],
        accent: 0x4f9bff,
    },
    Look {
        name: "Studio",
        light: false,
        surfaces: [0x0a0908, 0x1b1714, 0x12100e],
        inks: [(0xfff7f0, 0.95), (0xf2d6bc, 0.67), (0xdeb696, 0.44), (0xffe8d6, 0.12)],
        accent: 0xff9f5b,
    },
    Look {
        name: "Crimson",
        light: false,
        surfaces: [0x000000, 0x0a0a0a, 0x050505],
        inks: [(WHITE, 0.95), (WHITE, 0.6), (WHITE, 0.4), (WHITE, 0.08)],
        accent: 0xef4444,
    },
    Look {
        name: "Light",
        light: true,
        surfaces: [0xf6f7f9, 0xeceef2, 0xe2e5ea],
        inks: [(0x000000, 0.92), (0x000000, 0.6), (0x000000, 0.42), (0x000000, 0.1)],
        accent: 0x0369a1,
    },
];

/// Beside the color of the theme, which comes first.
const ACCENTS: [(&str, u32); 8] = [
    ("Sky", 0x38bdf8),
    ("Indigo", 0x818cf8),
    ("Violet", 0xc084fc),
    ("Pink", 0xf472b6),
    ("Red", 0xef4444),
    ("Orange", 0xff9f5b),
    ("Yellow", 0xfacc15),
    ("Green", 0x34d399),
];

fn color(rgb: u32) -> Color {
    Color::from_argb_encoded(0xff00_0000 | rgb)
}

fn parse(hex: &str) -> Option<u32> {
    u32::from_str_radix(hex.strip_prefix('#')?, 16).ok()
}

/// The most present vivid color of a picture, made readable on the theme.
fn vivid(pixels: &[slint::Rgba8Pixel], light: bool) -> Option<Color> {
    // Hues by slices of 15 degrees, weighted by how vivid each pixel is.
    let mut slices = [(0f32, [0f32; 2]); 24];
    for pixel in pixels.iter().filter(|pixel| pixel.a > 200) {
        let hsv = Color::from_rgb_u8(pixel.r, pixel.g, pixel.b).to_hsva();
        let weight = hsv.saturation * hsv.saturation * hsv.value;
        if hsv.saturation > 0.2 && hsv.value > 0.2 {
            let angle = hsv.hue.to_radians();
            let slice = &mut slices[(hsv.hue / 15.0) as usize % 24];
            slice.0 += weight;
            slice.1 = [slice.1[0] + angle.cos() * weight, slice.1[1] + angle.sin() * weight];
        }
    }
    let (weight, [x, y]) = slices.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    // A grey cover has no color to offer.
    if weight < pixels.len() as f32 * 0.01 {
        return None;
    }
    let hue = y.atan2(x).to_degrees().rem_euclid(360.0);
    Some(if light { Color::from_hsva(hue, 0.85, 0.6, 1.0) } else { Color::from_hsva(hue, 0.6, 0.97, 1.0) })
}

impl App {
    fn theme(&self) -> usize {
        LOOKS.iter().position(|look| look.name == self.settings.borrow().theme).unwrap_or(0)
    }

    pub(super) fn show_look(self: &Rc<Self>) {
        let theme = self.theme();
        let look = &LOOKS[theme];
        let settings = self.settings.borrow();
        let chosen = settings.accent.as_deref().and_then(parse);
        let accent = self.cover_accent(look.light).unwrap_or_else(|| color(chosen.unwrap_or(look.accent)));
        let ink = |index: usize| color(look.inks[index].0).with_alpha(look.inks[index].1);
        let apply = |theme: Theme| {
            theme.set_light(look.light);
            theme.set_accent(accent);
            theme.set_background(color(look.surfaces[0]));
            theme.set_panel(color(look.surfaces[1]));
            theme.set_chrome(color(look.surfaces[2]));
            theme.set_text(ink(0));
            theme.set_secondary(ink(1));
            theme.set_tertiary(ink(2));
            theme.set_border(ink(3));
            theme.set_tint(if look.light { color(0) } else { color(WHITE) });
        };
        apply(self.window.global::<Theme>());
        if let Some(mini) = self.mini.borrow().as_ref() {
            apply(mini.global::<Theme>());
        }
        if let Some(lyrics) = self.lyrics_window.borrow().as_ref() {
            apply(lyrics.global::<Theme>());
        }

        let preferences = self.window.global::<Preferences>();
        preferences.set_theme(theme as i32);
        preferences.set_accent_from_cover(settings.accent_from_cover);
        preferences.set_list_covers(settings.list_covers);
        preferences.set_queue_covers(settings.queue_covers);
        self.tracks.set_covered(settings.list_covers);
        self.queue_list.set_covered(settings.queue_covers);
        let swatches: Vec<Swatch> = std::iter::once(("Theme", None))
            .chain(ACCENTS.iter().map(|(name, rgb)| (*name, Some(*rgb))))
            .map(|(name, rgb)| Swatch { name: name.into(), tint: color(rgb.unwrap_or(look.accent)), active: rgb == chosen })
            .collect();
        preferences.set_accents(ModelRc::new(VecModel::from(swatches)));
        preferences.set_accent(format!("#{:06x}", chosen.unwrap_or(look.accent)).into());
        drop(settings);
        self.show_hero();
        self.show_backdrops();
    }

    fn cover_accent(&self, light: bool) -> Option<Color> {
        if !self.settings.borrow().accent_from_cover {
            return None;
        }
        let library = self.library.borrow().clone();
        let current = self.queue.borrow().current()?;
        let hash = library.tracks().get(current as usize)?.artwork_hash.clone();
        let art = self.covers.get(&library, hash.as_ref(), SMALL, || super::on_ui(|app| app.show_look()));
        vivid(art.to_rgba8()?.as_slice(), light)
    }

    pub(super) fn connect_look(self: &Rc<Self>) {
        let preferences = self.window.global::<Preferences>();
        let themes: Vec<Fact> =
            LOOKS.iter().zip(ABOUT).map(|(look, about)| Fact { name: look.name.into(), value: about.into() }).collect();
        preferences.set_themes(ModelRc::new(VecModel::from(themes)));
        let weak = Rc::downgrade(self);
        let change = move |change: &dyn Fn(&mut crate::settings::Settings)| {
            if let Some(app) = weak.upgrade() {
                change(&mut app.settings.borrow_mut());
                app.changed.set(true);
                app.show_look();
            }
        };
        let on = change.clone();
        preferences.on_choose_theme(move |index| on(&|s| s.theme = LOOKS[index as usize].name.into()));
        let on = change.clone();
        preferences.on_choose_accent(move |index| {
            on(&|s| {
                s.accent = (index as usize).checked_sub(1).map(|index| format!("#{:06x}", ACCENTS[index].1));
                s.accent_from_cover = false;
            });
        });
        let on = change.clone();
        preferences.on_set_accent(move |text| {
            let text = text.trim().to_lowercase();
            // Anything else than #rrggbb leaves the color as it is.
            if text.len() == 7 && parse(&text).is_some() {
                on(&|s| {
                    s.accent = Some(text.clone());
                    s.accent_from_cover = false;
                });
            }
        });
        let on = change.clone();
        preferences.on_toggle_list_covers(move || on(&|s| s.list_covers = !s.list_covers));
        let on = change.clone();
        preferences.on_toggle_queue_covers(move || on(&|s| s.queue_covers = !s.queue_covers));
        preferences.on_toggle_accent_from_cover(move || change(&|s| s.accent_from_cover = !s.accent_from_cover));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_vivid_color_of_a_cover() {
        let pixel = |r, g, b| slint::Rgba8Pixel { r, g, b, a: 255 };
        let mut pixels = vec![pixel(40, 40, 42); 700];
        assert!(vivid(&pixels, false).is_none());
        pixels.extend(vec![pixel(200, 30, 30); 300]);
        let found = vivid(&pixels, false).unwrap().to_hsva();
        assert!(found.hue < 5.0 || found.hue > 355.0, "{found:?}");
    }
}
