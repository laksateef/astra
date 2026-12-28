//! Volume, track gain and equalizer, applied in the audio callback so changes are heard at once.

use serde::{Deserialize, Serialize};

use crate::layout::MOST;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Band {
    #[serde(rename = "type")]
    pub kind: String,
    pub frequency: f32,
    pub gain: f32,
    #[serde(rename = "Q")]
    pub q: f32,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DspConfig {
    pub volume: f32,
    pub muted: bool,
    pub eq_enabled: bool,
    pub preamp_db: f32,
    pub eq_bands: Vec<Band>,
    /// Lowers peaks that would clip instead of cutting them.
    #[serde(default)]
    pub limiter: bool,
}

impl Default for DspConfig {
    fn default() -> Self {
        Self { volume: 1.0, muted: false, eq_enabled: false, preamp_db: 0.0, eq_bands: Vec::new(), limiter: false }
    }
}

struct Biquad {
    coefficients: [f32; 5],
    state: [[f32; 2]; MOST],
}

impl Biquad {
    /// Same formulas as Web Audio's BiquadFilterNode, which the Electron version uses:
    /// shelves ignore Q, and pass filters take Q in decibels.
    fn new(band: &Band, rate: f32) -> Self {
        let frequency = band.frequency.clamp(1.0, rate * 0.499);
        let (sin, cos) = (std::f32::consts::TAU * frequency / rate).sin_cos();
        let a = 10f32.powf(band.gain / 40.0);
        let shelf = sin * std::f32::consts::FRAC_1_SQRT_2 * 2.0 * a.sqrt();
        let peak_alpha = sin / (2.0 * band.q.max(1e-4));
        let pass_alpha = sin / (2.0 * 10f32.powf(band.q / 20.0));
        let [b0, b1, b2, a0, a1, a2] = match band.kind.as_str() {
            "lowshelf" => [
                a * ((a + 1.0) - (a - 1.0) * cos + shelf),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - shelf),
                (a + 1.0) + (a - 1.0) * cos + shelf,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - shelf,
            ],
            "highshelf" => [
                a * ((a + 1.0) + (a - 1.0) * cos + shelf),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - shelf),
                (a + 1.0) - (a - 1.0) * cos + shelf,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - shelf,
            ],
            "lowpass" => {
                let b = (1.0 - cos) / 2.0;
                [b, 2.0 * b, b, 1.0 + pass_alpha, -2.0 * cos, 1.0 - pass_alpha]
            }
            "highpass" => {
                let b = (1.0 + cos) / 2.0;
                [b, -2.0 * b, b, 1.0 + pass_alpha, -2.0 * cos, 1.0 - pass_alpha]
            }
            _ => [
                1.0 + peak_alpha * a,
                -2.0 * cos,
                1.0 - peak_alpha * a,
                1.0 + peak_alpha / a,
                -2.0 * cos,
                1.0 - peak_alpha / a,
            ],
        };
        Self { coefficients: [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0], state: [[0.0; 2]; MOST] }
    }

    fn run(&mut self, channel: usize, x: f32) -> f32 {
        let [b0, b1, b2, a1, a2] = self.coefficients;
        let [z1, z2] = &mut self.state[channel];
        let y = b0 * x + *z1;
        *z1 = b1 * x - a1 * y + *z2;
        *z2 = b2 * x - a2 * y;
        y
    }
}

/// What the bands do to a frequency, in decibels.
pub fn response_db(bands: &[Band], frequency: f32) -> f32 {
    const RATE: f32 = 48_000.0;
    let (sin, cos) = (std::f32::consts::TAU * frequency / RATE).sin_cos();
    let (sin2, cos2) = (2.0 * sin * cos, cos * cos - sin * sin);
    let power = |c0: f32, c1: f32, c2: f32| {
        (c0 + c1 * cos + c2 * cos2).powi(2) + (c1 * sin + c2 * sin2).powi(2)
    };
    bands
        .iter()
        .map(|band| {
            let [b0, b1, b2, a1, a2] = Biquad::new(band, RATE).coefficients;
            10.0 * (power(b0, b1, b2).max(1e-12) / power(1.0, a1, a2).max(1e-12)).log10()
        })
        .sum()
}

/// Reads the parametric equalizer files of AutoEQ: the preamp, then up to 20 bands.
pub fn parse_autoeq(text: &str) -> Option<(f32, Vec<Band>)> {
    let mut preamp = 0.0;
    let mut bands = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let after = |name: &str| {
            let place = words.iter().position(|word| word.eq_ignore_ascii_case(name))?;
            words.get(place + 1)?.parse::<f32>().ok().filter(|value| value.is_finite())
        };
        let first = words.first().copied().unwrap_or_default();
        if first.eq_ignore_ascii_case("preamp:") {
            preamp = after("preamp:").unwrap_or(0.0).clamp(-12.0, 12.0);
        } else if first.eq_ignore_ascii_case("filter") && words.iter().any(|word| word.eq_ignore_ascii_case("ON")) {
            let has = |names: [&str; 2]| words.iter().any(|word| names.contains(&word.to_uppercase().as_str()));
            let kind = if has(["PK", "PEQ"]) {
                "peaking"
            } else if has(["LS", "LSC"]) {
                "lowshelf"
            } else if has(["HS", "HSC"]) {
                "highshelf"
            } else {
                continue;
            };
            let (Some(frequency), Some(gain)) = (after("Fc"), after("Gain")) else { continue };
            bands.push(Band {
                kind: kind.into(),
                frequency: frequency.clamp(20.0, 20_000.0),
                gain: gain.clamp(-12.0, 12.0),
                q: after("Q").unwrap_or(0.707).clamp(0.1, 18.0),
            });
        }
    }
    bands.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
    bands.truncate(20);
    (!bands.is_empty()).then_some((preamp, bands))
}

/// Peak limiter: the sound is held back a few milliseconds, so that the gain is already
/// down when a peak comes out. Below the ceiling, samples go through untouched.
struct Limiter {
    /// Frames of all the channels, one after the other: they are lowered together.
    delay: Vec<f32>,
    /// Gain each held frame needs, and the mean of the lowest ones, which smooths the way down.
    needed: Vec<f32>,
    lowest: Vec<f32>,
    sum: f64,
    at: usize,
    released: f32,
    release: f32,
}

const CEILING: f32 = 0.98;

impl Limiter {
    fn new(rate: f32, channels: usize) -> Self {
        let frames = (rate * 0.003) as usize + 1;
        Self {
            delay: vec![0.0; frames * channels],
            needed: vec![1.0; frames],
            lowest: vec![1.0; frames],
            sum: frames as f64,
            at: 0,
            released: 1.0,
            release: 1.0 - (-1.0 / (0.08 * rate)).exp(),
        }
    }

    fn run(&mut self, frame: &mut [f32]) {
        let peak = frame.iter().fold(0f32, |peak, x| peak.max(x.abs()));
        self.needed[self.at] = if peak > CEILING { CEILING / peak } else { 1.0 };
        let quiet = self.released == 1.0 && peak <= CEILING;
        let lowest = if quiet { 1.0 } else { self.needed.iter().copied().fold(1.0, f32::min) };
        self.released = lowest.min(self.released + (1.0 - self.released) * self.release);
        if self.released > 0.9999 {
            self.released = 1.0;
        }
        self.sum += f64::from(self.released) - f64::from(self.lowest[self.at]);
        self.lowest[self.at] = self.released;
        let start = self.at * frame.len();
        self.delay[start..start + frame.len()].swap_with_slice(frame);
        self.at = (self.at + 1) % self.needed.len();
        // The frame that comes out is the one put in a whole turn ago: every gain of the mean
        // took it into account.
        let gain = (self.sum / self.needed.len() as f64) as f32;
        if gain <= 0.99999 {
            frame.iter_mut().for_each(|x| *x *= gain);
        }
    }
}

pub struct Dsp {
    limiter: Option<Limiter>,
    rate: f32,
    channels: usize,
    filters: Vec<Biquad>,
    target: f32,
    gain: f32,
    smoothing: f32,
}

impl Dsp {
    pub fn new(rate: u32, channels: usize, config: &DspConfig, track_gain_db: f32) -> Self {
        let rate = rate as f32;
        let smoothing = 1.0 - (-1.0 / (0.01 * rate)).exp();
        let mut dsp = Self { limiter: None, rate, channels, filters: Vec::new(), target: 0.0, gain: 0.0, smoothing };
        dsp.configure(config, track_gain_db);
        dsp.gain = dsp.target;
        dsp
    }

    pub fn configure(&mut self, config: &DspConfig, track_gain_db: f32) {
        let bands: &[Band] = if config.eq_enabled { &config.eq_bands } else { &[] };
        let mut filters: Vec<Biquad> = bands.iter().map(|band| Biquad::new(band, self.rate)).collect();
        // Keep filter memory so moving a band does not click.
        for (new, old) in filters.iter_mut().zip(&self.filters) {
            new.state = old.state;
        }
        self.filters = filters;
        if config.limiter != self.limiter.is_some() {
            self.limiter = config.limiter.then(|| Limiter::new(self.rate, self.channels));
        }
        let preamp_db = if config.eq_enabled { config.preamp_db } else { 0.0 };
        self.target =
            if config.muted { 0.0 } else { config.volume * 10f32.powf((track_gain_db + preamp_db) / 20.0) };
    }

    /// `frame` has one sample for each channel.
    pub fn run(&mut self, frame: &mut [f32]) {
        self.gain += (self.target - self.gain) * self.smoothing;
        for (channel, sample) in frame.iter_mut().enumerate() {
            for filter in &mut self.filters {
                *sample = filter.run(channel, *sample);
            }
            *sample *= self.gain;
        }
        if let Some(limiter) = &mut self.limiter {
            limiter.run(frame);
        }
        frame.iter_mut().for_each(|x| *x = x.clamp(-1.0, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run<const N: usize>(dsp: &mut Dsp, mut frame: [f32; N]) -> [f32; N] {
        dsp.run(&mut frame);
        frame
    }

    fn level_after(dsp: &mut Dsp, frequency: f32) -> f32 {
        let mut peak = 0f32;
        for i in 0..48_000 {
            let x = (i as f32 / 48_000.0 * frequency * std::f32::consts::TAU).sin() * 0.1;
            let y = run(dsp, [x, x])[0];
            if i > 24_000 {
                peak = peak.max(y.abs());
            }
        }
        20.0 * (peak / 0.1).log10()
    }

    fn eq(kind: &str, frequency: f32, gain: f32) -> DspConfig {
        let band = Band { kind: kind.into(), frequency, gain, q: 1.0 };
        DspConfig { eq_enabled: true, eq_bands: vec![band], ..Default::default() }
    }

    #[test]
    fn flat_by_default_and_silent_when_muted() {
        assert_eq!(run(&mut Dsp::new(48_000, 2, &DspConfig::default(), 0.0), [0.5, -0.5]), [0.5, -0.5]);
        let muted = DspConfig { muted: true, ..Default::default() };
        assert_eq!(run(&mut Dsp::new(48_000, 2, &muted, 0.0), [0.5, -0.5]), [0.0, 0.0]);
    }

    #[test]
    fn the_limiter_lowers_peaks_and_leaves_the_rest_alone() {
        let config = DspConfig { limiter: true, ..Default::default() };
        let mut dsp = Dsp::new(48_000, 2, &config, 0.0);
        let quiet: Vec<f32> = (0..2_000).map(|i| run(&mut dsp, [i as f32 / 4_000.0; 2])[0]).collect();
        let delay = quiet.iter().position(|x| *x > 0.0).unwrap() - 1;
        assert_eq!(quiet[delay + 1_000], 1_000.0 / 4_000.0);
        let mut dsp = Dsp::new(48_000, 2, &config, 0.0);
        let loud = (0..48_000).map(|i| run(&mut dsp, [(i as f32 * 0.05).sin() * if i > 9_000 { 3.0 } else { 0.5 }; 2])[0]);
        let peak = loud.fold(0f32, |peak, x| peak.max(x.abs()));
        assert!((0.9..=0.9801).contains(&peak), "{peak}");
    }

    #[test]
    fn the_curve_shows_what_is_heard() {
        let config = eq("peaking", 1_000.0, 6.0);
        assert!((response_db(&config.eq_bands, 1_000.0) - 6.0).abs() < 0.01);
        let shelf = eq("lowshelf", 200.0, -4.0);
        assert!((response_db(&shelf.eq_bands, 25.0) + 4.0).abs() < 0.1);
        let heard = level_after(&mut Dsp::new(48_000, 2, &shelf, 0.0), 300.0);
        assert!((response_db(&shelf.eq_bands, 300.0) - heard).abs() < 0.05);
    }

    #[test]
    fn reads_autoeq_files() {
        let text = "Preamp: -6.2 dB\r\nFilter 1: ON PK Fc 3100 Hz Gain 4.5 dB Q 1.41\r\n\
            Filter 2: ON LSC Fc 105 Hz Gain -2.1 dB Q 0.71\r\nFilter 3: OFF PK Fc 50 Hz Gain 3 dB Q 1\r\n";
        let (preamp, bands) = parse_autoeq(text).unwrap();
        assert_eq!((preamp, bands.len()), (-6.2, 2));
        assert_eq!((bands[0].kind.as_str(), bands[0].frequency, bands[0].gain, bands[0].q), ("lowshelf", 105.0, -2.1, 0.71));
        assert!(parse_autoeq("hello").is_none());
    }

    #[test]
    fn bands_boost_where_they_should() {
        let mut peak = Dsp::new(48_000, 2, &eq("peaking", 1_000.0, 6.0), 0.0);
        assert!((level_after(&mut peak, 1_000.0) - 6.0).abs() < 0.1);
        let mut low = Dsp::new(48_000, 2, &eq("lowshelf", 200.0, 6.0), 0.0);
        assert!((level_after(&mut low, 30.0) - 6.0).abs() < 0.2);
        let mut high = Dsp::new(48_000, 2, &eq("highshelf", 4_000.0, -6.0), 0.0);
        assert!((level_after(&mut high, 15_000.0) + 6.0).abs() < 0.3);
        assert!(level_after(&mut high, 100.0).abs() < 0.1);
    }

    #[test]
    fn every_channel_is_treated_alike() {
        let config = DspConfig { limiter: true, ..eq("peaking", 1_000.0, 6.0) };
        let mut dsp = Dsp::new(48_000, 6, &config, 0.0);
        let mut alone = Dsp::new(48_000, 2, &config, 0.0);
        for i in 0..9_000 {
            let x = (i as f32 * 0.13).sin() * 0.9;
            let all = run(&mut dsp, [x; 6]);
            assert_eq!(all, [run(&mut alone, [x; 2])[0]; 6]);
        }
        let only_center = (0..9_000).map(|i| run(&mut dsp, [0.0, 0.0, (i as f32 * 0.13).sin(), 0.0, 0.0, 0.0])).last().unwrap();
        assert!(only_center[2] != 0.0 && only_center[0].abs() < 1e-3 && only_center[5].abs() < 1e-3);
    }
}
