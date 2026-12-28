//! The equalizer page, and what else changes the sound.

use astra_core::dsp::{parse_autoeq, response_db, Band as DspBand, DspConfig};
use astra_core::spatial::{Mode, Room};

use super::*;
use crate::settings::{ten_bands, Preset, BANDS};
use crate::Sound;

/// Gains of the ten usual bands, in decibels.
const PRESETS: [(&str, [f32; BANDS.len()]); 6] = [
    ("Flat", [0.0; BANDS.len()]),
    ("Bass boost", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0]),
    ("Vocal", [-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0, -1.0]),
    ("Electronic", [5.0, 4.0, 1.0, 0.0, -2.0, 1.0, 0.0, 1.0, 4.0, 5.0]),
    ("Loudness", [5.0, 3.0, 0.0, 0.0, -1.0, 0.0, -1.0, 0.0, 3.0, 5.0]),
];
/// In the order of the buttons.
const KINDS: [&str; 5] = ["peaking", "lowshelf", "highshelf", "highpass", "lowpass"];
const MOST_BANDS: usize = 20;

/// From 0 to 1 along the audible frequencies, and back.
fn place_of(frequency: f32) -> f32 {
    (frequency / 20.0).log10() / 3.0
}

fn frequency_at(place: f32) -> f32 {
    let frequency = 20.0 * 1000f32.powf(place.clamp(0.0, 1.0));
    // Two significant digits below 1 kHz and three above are finer than one hears.
    let step = if frequency < 100.0 { 1.0 } else if frequency < 1000.0 { 5.0 } else { 50.0 };
    (frequency / step).round() * step
}

fn short(frequency: f32) -> String {
    if frequency < 1000.0 {
        format!("{frequency:.0}")
    } else {
        format!("{}K", (frequency / 100.0).round() / 10.0)
    }
}

fn is_pass(band: &DspBand) -> bool {
    band.kind.ends_with("pass")
}

/// A line two pixels thick from −12 dB, at the bottom, to +12 dB. White: the interface colors it.
fn draw_curve(bands: &[DspBand], preamp: f32, width: u32, height: u32, scale: f32) -> Image {
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
    let (row, tall) = (width as usize, height as f32);
    let level = |x: u32| {
        let frequency = 20.0 * 1000f32.powf(x as f32 / width as f32);
        tall * (0.5 - (response_db(bands, frequency) + preamp) / 24.0)
    };
    let data = pixels.make_mut_slice();
    let mut before = level(0);
    for x in 0..width {
        let now = level(x);
        let (top, bottom) = (before.min(now) - scale, before.max(now) + scale);
        for y in top.max(0.0) as u32..(bottom.max(0.0).ceil() as u32).min(height) {
            let covered = (bottom.min(y as f32 + 1.0) - top.max(y as f32)).clamp(0.0, 1.0);
            let white = (covered * 255.0) as u8;
            data[y as usize * row + x as usize] = Rgba8Pixel { r: white, g: white, b: white, a: white };
        }
        before = now;
    }
    Image::from_rgba8_premultiplied(pixels)
}

impl App {
    pub(super) fn connect_sound(self: &Rc<Self>) {
        let sound = self.window.global::<Sound>();
        sound.set_bands(ModelRc::from(self.bands.clone()));
        on!(self, sound, on_toggle, |app| app.change_sound(|s| s.eq_enabled = !s.eq_enabled));
        on!(self, sound, on_set_preamp, |app, gain| app.change_sound(|s| s.eq_preamp = gain));
        on!(self, sound, on_set_band, |app, index, gain| app.change_sound(|s| {
            if let Some(band) = s.eq_bands.get_mut(index as usize) {
                band.gain = gain;
            }
        }));
        on!(self, sound, on_select, |app, index| {
            app.band.set(index as usize);
            app.show_sound();
        });
        on!(self, sound, on_set_kind, |app, kind| app.change_band(|band| band.kind = KINDS[kind as usize].into()));
        on!(self, sound, on_set_frequency, |app, place| app.change_band(|band| band.frequency = frequency_at(place)));
        on!(self, sound, on_set_width, |app, place| app.change_band(|band| {
            band.q = ((0.1 * 180f32.powf(place)) * 100.0).round() / 100.0;
        }));
        on!(self, sound, on_add_band, |app| app.add_band());
        on!(self, sound, on_remove_band, |app| app.change_sound(|s| {
            if s.eq_bands.len() > 1 {
                s.eq_bands.remove(app.band.get().min(s.eq_bands.len() - 1));
            }
        }));
        on!(self, sound, on_reset, |app| app.change_sound(|s| {
            s.eq_preamp = 0.0;
            s.eq_bands.iter_mut().for_each(|band| band.gain = 0.0);
        }));
        on!(self, sound, on_curve_size, |app, width, height| {
            app.curve_size.set((width, height));
            app.show_curve();
        });
        on!(self, sound, on_import, |app| app.import_autoeq());
        on!(self, sound, on_choose_preset, |app, index| app.change_sound(|s| {
            s.eq_enabled = true;
            let index = index as usize;
            if let Some((_, gains)) = PRESETS.get(index) {
                s.eq_bands = ten_bands(*gains);
            } else if let Some(preset) = s.eq_presets.get(index - PRESETS.len()).cloned() {
                (s.eq_bands, s.eq_preamp) = (preset.bands, preset.preamp);
            }
        }));
        on!(self, sound, on_save_preset, |app| app.ask_name(lists::Task::SavePreset, "Save as a preset", "", "Save"));
        on!(self, sound, on_delete_preset, |app| {
            if let Some(index) = app.current_preset().and_then(|index| index.checked_sub(PRESETS.len())) {
                app.change_sound(|s| drop(s.eq_presets.remove(index)));
            }
        });

        let preferences = self.window.global::<Preferences>();
        on!(self, preferences, on_choose_spatial, |app, mode| app.change_room(|s| {
            s.spatial = [Mode::Off, Mode::Speakers, Mode::Surround][mode as usize];
        }));
        on!(self, preferences, on_set_spatial_angle, |app, angle| app.change_room(|s| s.spatial_angle = angle));
    }

    pub(super) fn change_sound(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.borrow_mut());
        self.show_sound();
        self.apply_sound();
    }

    fn change_band(&self, change: impl FnOnce(&mut DspBand)) {
        let index = self.band.get();
        self.change_sound(|s| {
            if let Some(band) = s.eq_bands.get_mut(index) {
                change(band);
            }
        });
    }

    /// Puts a band in the widest gap between the others.
    fn add_band(&self) {
        let mut added = 0;
        self.change_sound(|s| {
            if s.eq_bands.len() >= MOST_BANDS {
                return;
            }
            let mut places: Vec<f32> = s.eq_bands.iter().map(|band| place_of(band.frequency)).chain([0.0, 1.0]).collect();
            places.sort_by(f32::total_cmp);
            let gap = places.windows(2).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
            let frequency = frequency_at(gap.map_or(0.5, |gap| (gap[0] + gap[1]) / 2.0));
            added = s.eq_bands.iter().take_while(|band| band.frequency < frequency).count();
            s.eq_bands.insert(added, DspBand { kind: "peaking".into(), frequency, gain: 0.0, q: 1.41 });
            self.band.set(added);
        });
    }

    fn import_autoeq(&self) {
        std::thread::spawn(|| {
            let dialog = rfd::FileDialog::new().set_title("Import an AutoEQ file").add_filter("Parametric equalizer", &["txt"]);
            let Some(file) = dialog.pick_file() else { return };
            let read = std::fs::read_to_string(&file).map_err(|error| error.to_string());
            on_ui(move |app| match read.map(|text| parse_autoeq(&text)) {
                Ok(Some((preamp, bands))) => {
                    let name = file.file_stem().unwrap_or_default().to_string_lossy().replace(" ParametricEQ", "");
                    app.change_sound(|s| {
                        s.eq_enabled = true;
                        (s.eq_preamp, s.eq_bands) = (preamp, bands);
                    });
                    app.save_preset(&name);
                }
                Ok(None) => app.notice("This file holds no parametric equalizer. Choose the “ParametricEQ” file of AutoEQ."),
                Err(error) => app.notice(&format!("{}: {error}", file.display())),
            });
        });
    }

    /// Place among the given presets then the saved ones.
    fn current_preset(&self) -> Option<usize> {
        let settings = self.settings.borrow();
        let saved = |preset: &Preset| preset.bands == settings.eq_bands && preset.preamp == settings.eq_preamp;
        let given = PRESETS.iter().position(|(_, gains)| ten_bands(*gains) == settings.eq_bands);
        settings.eq_presets.iter().position(saved).map(|index| index + PRESETS.len()).or(given)
    }

    pub(super) fn show_sound(&self) {
        let current = self.current_preset();
        let settings = self.settings.borrow();
        let sound = self.window.global::<Sound>();
        sound.set_enabled(settings.eq_enabled);
        sound.set_preamp(settings.eq_preamp);
        let given = PRESETS.iter().map(|(name, _)| *name);
        let names: Vec<SharedString> =
            given.chain(settings.eq_presets.iter().map(|preset| preset.name.as_str())).map(Into::into).collect();
        sound.set_preset(current.map(|index| names[index].clone()).unwrap_or_default());
        sound.set_custom(current.is_some_and(|index| index >= PRESETS.len()));
        if !sound.get_presets().iter().eq(names.iter().cloned()) {
            sound.set_presets(ModelRc::new(VecModel::from(names)));
        }
        while self.bands.row_count() > settings.eq_bands.len() {
            self.bands.remove(self.bands.row_count() - 1);
        }
        for (index, band) in settings.eq_bands.iter().enumerate() {
            let band = Band {
                name: short(band.frequency).into(),
                gain: if is_pass(band) { 0.0 } else { band.gain },
                kind: KINDS.iter().position(|kind| *kind == band.kind).unwrap_or(0) as i32,
                width: format!("{}", band.q).into(),
            };
            // In place: replacing a slider would end the drag that moves it.
            if index < self.bands.row_count() {
                self.bands.set_row_data(index, band);
            } else {
                self.bands.push(band);
            }
        }
        self.band.set(self.band.get().min(settings.eq_bands.len() - 1));
        let band = &settings.eq_bands[self.band.get()];
        sound.set_selected(self.band.get() as i32);
        sound.set_kind(KINDS.iter().position(|kind| *kind == band.kind).unwrap_or(0) as i32);
        sound.set_frequency(format!("{:.0} Hz", band.frequency).into());
        sound.set_frequency_place(place_of(band.frequency));
        sound.set_width(format!("{}", band.q).into());
        sound.set_width_place((band.q / 0.1).ln() / 180f32.ln());
        let scale = self.window.window().scale_factor();
        let (width, height) = ((56.0 * scale) as u32, (28.0 * scale) as u32);
        sound.set_small_curve(draw_curve(&settings.eq_bands, settings.eq_preamp, width, height, scale * 0.75));
        drop(settings);
        self.show_curve();
    }

    fn show_curve(&self) {
        let (width, height) = self.curve_size.get();
        let scale = self.window.window().scale_factor();
        let (width, height) = ((width * scale) as u32, (height * scale) as u32);
        if width == 0 || height == 0 {
            return;
        }
        let settings = self.settings.borrow();
        let curve = draw_curve(&settings.eq_bands, settings.eq_preamp, width, height, scale);
        self.window.global::<Sound>().set_curve(curve);
    }

    pub(super) fn save_preset(&self, name: &str) {
        let name = if name.trim().is_empty() { "My preset" } else { name.trim() }.to_string();
        self.change_sound(|s| {
            s.eq_presets.retain(|preset| preset.name != name);
            s.eq_presets.push(Preset { name, preamp: s.eq_preamp, bands: s.eq_bands.clone() });
        });
    }

    pub(super) fn apply_sound(&self) {
        self.changed.set(true);
        let settings = self.settings.borrow();
        let config = DspConfig {
            volume: settings.volume,
            muted: settings.muted,
            eq_enabled: settings.eq_enabled,
            preamp_db: settings.eq_preamp,
            limiter: settings.limiter,
            eq_bands: settings.eq_bands.iter().filter(|band| band.gain != 0.0 || is_pass(band)).cloned().collect(),
        };
        self.send(move |engine| drop(engine.call(Command::SetDsp(config))));
    }

    fn change_room(&self, change: impl FnOnce(&mut Settings)) {
        let room = |s: &Settings| (s.spatial, s.spatial_angle);
        let before = room(&self.settings.borrow());
        change(&mut self.settings.borrow_mut());
        if room(&self.settings.borrow()) != before {
            self.changed.set(true);
            self.show_preferences();
            self.apply_room();
        }
    }

    pub(super) fn apply_room(&self) {
        let settings = self.settings.borrow();
        let room = Room { mode: settings.spatial, angle: settings.spatial_angle };
        self.send(move |engine| drop(engine.call(Command::SetRoom(room))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_keep_their_place() {
        for frequency in [20.0, 63.0, 440.0, 1_000.0, 20_000.0] {
            assert_eq!(frequency_at(place_of(frequency)), frequency);
        }
        assert_eq!((short(125.0), short(3_150.0), short(16_000.0)), ("125".into(), "3.2K".into(), "16K".into()));
    }
}
