//! Volume, track gain and limiter, applied in the audio callback so changes are heard at once.

#[derive(Clone)]
pub struct DspConfig {
    pub volume: f32,
    pub muted: bool,
    /// Lowers peaks that would clip instead of cutting them.
    pub limiter: bool,
}

impl Default for DspConfig {
    fn default() -> Self {
        Self { volume: 1.0, muted: false, limiter: false }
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
    target: f32,
    gain: f32,
    smoothing: f32,
}

impl Dsp {
    pub fn new(rate: u32, config: &DspConfig, track_gain_db: f32) -> Self {
        let rate = rate as f32;
        let mut dsp =
            Self { limiter: None, rate, target: 0.0, gain: 0.0, smoothing: 1.0 - (-1.0 / (0.01 * rate)).exp() };
        dsp.configure(config, track_gain_db);
        dsp.gain = dsp.target;
        dsp
    }

    pub fn configure(&mut self, config: &DspConfig, track_gain_db: f32) {
        if config.limiter != self.limiter.is_some() {
            self.limiter = config.limiter.then(|| Limiter::new(self.rate));
        }
        self.target = if config.muted { 0.0 } else { config.volume * 10f32.powf(track_gain_db / 20.0) };
    }

    pub fn run(&mut self, frame: [f32; 2]) -> [f32; 2] {
        self.gain += (self.target - self.gain) * self.smoothing;
        let mut out = frame.map(|x| x * self.gain);
        if let Some(limiter) = &mut self.limiter {
            out = limiter.run(out);
        }
        out.map(|x| x.clamp(-1.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
