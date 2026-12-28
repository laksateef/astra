//! Volume, track gain and equalizer, applied in the audio callback so changes are heard at once.
//! Only the Tauri prototype still uses the equalizer.

use serde::{Deserialize, Serialize};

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
    state: [[f32; 2]; 2],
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
        Self { coefficients: [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0], state: [[0.0; 2]; 2] }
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

/// Peak limiter: the sound is held back a few milliseconds, so that the gain is already
/// down when a peak comes out. Below the ceiling, samples go through untouched.
struct Limiter {
    delay: Vec<[f32; 2]>,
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
    fn new(rate: f32) -> Self {
        let frames = (rate * 0.003) as usize + 1;
        Self {
            delay: vec![[0.0; 2]; frames],
            needed: vec![1.0; frames],
            lowest: vec![1.0; frames],
            sum: frames as f64,
            at: 0,
            released: 1.0,
            release: 1.0 - (-1.0 / (0.08 * rate)).exp(),
        }
    }

    fn run(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let peak = frame[0].abs().max(frame[1].abs());
        self.needed[self.at] = if peak > CEILING { CEILING / peak } else { 1.0 };
        let quiet = self.released == 1.0 && peak <= CEILING;
        let lowest = if quiet { 1.0 } else { self.needed.iter().copied().fold(1.0, f32::min) };
        self.released = lowest.min(self.released + (1.0 - self.released) * self.release);
        if self.released > 0.9999 {
            self.released = 1.0;
        }
        self.sum += f64::from(self.released) - f64::from(self.lowest[self.at]);
        self.lowest[self.at] = self.released;
        let held = std::mem::replace(&mut self.delay[self.at], frame);
        self.at = (self.at + 1) % self.delay.len();
        // The frame that comes out is the one put in a whole turn ago: every gain of the mean
        // took it into account.
        let gain = (self.sum / self.delay.len() as f64) as f32;
        if gain > 0.99999 { held } else { held.map(|x| x * gain) }
    }
}

pub struct Dsp {
    limiter: Option<Limiter>,
    rate: f32,
    filters: Vec<Biquad>,
    target: f32,
    gain: f32,
    smoothing: f32,
}

impl Dsp {
    pub fn new(rate: u32, config: &DspConfig, track_gain_db: f32) -> Self {
        let rate = rate as f32;
        let mut dsp =
            Self { limiter: None, rate, filters: Vec::new(), target: 0.0, gain: 0.0, smoothing: 1.0 - (-1.0 / (0.01 * rate)).exp() };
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
            self.limiter = config.limiter.then(|| Limiter::new(self.rate));
        }
        let preamp_db = if config.eq_enabled { config.preamp_db } else { 0.0 };
        self.target =
            if config.muted { 0.0 } else { config.volume * 10f32.powf((track_gain_db + preamp_db) / 20.0) };
    }

    pub fn run(&mut self, frame: [f32; 2]) -> [f32; 2] {
        self.gain += (self.target - self.gain) * self.smoothing;
        let mut out = frame;
        for (channel, sample) in out.iter_mut().enumerate() {
            for filter in &mut self.filters {
                *sample = filter.run(channel, *sample);
            }
            *sample *= self.gain;
        }
        if let Some(limiter) = &mut self.limiter {
            out = limiter.run(out);
        }
        out.map(|x| x.clamp(-1.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level_after(dsp: &mut Dsp, frequency: f32) -> f32 {
        let mut peak = 0f32;
        for i in 0..48_000 {
            let x = (i as f32 / 48_000.0 * frequency * std::f32::consts::TAU).sin() * 0.1;
            let y = dsp.run([x, x])[0];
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
        assert_eq!(Dsp::new(48_000, &DspConfig::default(), 0.0).run([0.5, -0.5]), [0.5, -0.5]);
        let muted = DspConfig { muted: true, ..Default::default() };
        assert_eq!(Dsp::new(48_000, &muted, 0.0).run([0.5, -0.5]), [0.0, 0.0]);
    }

    #[test]
    fn the_limiter_lowers_peaks_and_leaves_the_rest_alone() {
        let config = DspConfig { limiter: true, ..Default::default() };
        let mut dsp = Dsp::new(48_000, &config, 0.0);
        let quiet: Vec<f32> = (0..2_000).map(|i| dsp.run([i as f32 / 4_000.0; 2])[0]).collect();
        let delay = quiet.iter().position(|x| *x > 0.0).unwrap() - 1;
        assert_eq!(quiet[delay + 1_000], 1_000.0 / 4_000.0);
        let mut dsp = Dsp::new(48_000, &config, 0.0);
        let loud = (0..48_000).map(|i| dsp.run([(i as f32 * 0.05).sin() * if i > 9_000 { 3.0 } else { 0.5 }; 2])[0]);
        let peak = loud.fold(0f32, |peak, x| peak.max(x.abs()));
        assert!((0.9..=0.9801).contains(&peak), "{peak}");
    }

    #[test]
    fn bands_boost_where_they_should() {
        let mut peak = Dsp::new(48_000, &eq("peaking", 1_000.0, 6.0), 0.0);
        assert!((level_after(&mut peak, 1_000.0) - 6.0).abs() < 0.1);
        let mut low = Dsp::new(48_000, &eq("lowshelf", 200.0, 6.0), 0.0);
        assert!((level_after(&mut low, 30.0) - 6.0).abs() < 0.2);
        let mut high = Dsp::new(48_000, &eq("highshelf", 4_000.0, -6.0), 0.0);
        assert!((level_after(&mut high, 15_000.0) + 6.0).abs() < 0.3);
        assert!(level_after(&mut high, 100.0).abs() < 0.1);
    }
}
