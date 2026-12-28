//! Virtual speakers for headphones: each channel is heard from where its speaker would stand,
//! through the head-related responses in assets/hrtf.bin (SADIE II, see resources/hrtf).

use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use serde::{Deserialize, Serialize};

const RESPONSES: &[u8] = include_bytes!("../assets/hrtf.bin");
const TAPS: usize = 192;
const STEP: usize = 5;
/// Two speakers add up at each ear; this keeps music near its usual loudness.
const LEVEL: f32 = 0.72;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Off,
    /// Stereo from two speakers, more channels from as many.
    Speakers,
    /// Stereo is spread over five speakers.
    Surround,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub mode: Mode,
    /// Degrees between the front and each of the two front speakers.
    pub angle: f32,
}

impl Default for Room {
    fn default() -> Self {
        Self { mode: Mode::Off, angle: 30.0 }
    }
}

/// Response of one ear to a sound coming from `azimuth`, clockwise from the front.
fn response(azimuth: f32, ear: usize, rate: u32) -> Vec<f32> {
    let ring = 360 / STEP;
    let place = azimuth.rem_euclid(360.0) / STEP as f32;
    let index = (place.round() as usize) % ring;
    let start = (index * 2 + ear) * TAPS * 2;
    let taps: Vec<f32> = RESPONSES[start..start + TAPS * 2]
        .chunks_exact(2)
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32767.0 * 2.0)
        .collect();
    if rate == 48_000 {
        return taps;
    }
    // Windowed sinc: short, and done once.
    let ratio = 48_000.0 / rate as f32;
    let cutoff = ratio.recip().min(1.0);
    let count = (TAPS as f32 / ratio).ceil() as usize;
    (0..count)
        .map(|i| {
            let at = i as f32 * ratio;
            let sum: f32 = taps
                .iter()
                .enumerate()
                .map(|(n, tap)| {
                    let x = at - n as f32;
                    let reach = 16.0 / cutoff;
                    if x.abs() >= reach {
                        return 0.0;
                    }
                    let phase = std::f32::consts::PI * x * cutoff;
                    let sinc = if x.abs() < 1e-6 { 1.0 } else { phase.sin() / phase };
                    let window = (std::f32::consts::FRAC_PI_2 * x / reach).cos().powi(2);
                    tap * cutoff * sinc * window
                })
                .sum();
            sum * ratio
        })
        .collect()
}

/// Where a channel is heard. None is for bass, which has no direction.
type Place = Option<f32>;

/// The speakers of a source, whose channels are in WAVE order.
fn places(channels: usize, angle: f32) -> Vec<Place> {
    let front = [Some(-angle), Some(angle)];
    let rest: &[Place] = match channels {
        1 => return vec![Some(0.0)],
        3 => &[Some(0.0)],
        4 => &[Some(-135.0), Some(135.0)],
        5 => &[Some(0.0), Some(-110.0), Some(110.0)],
        6 => &[Some(0.0), None, Some(-110.0), Some(110.0)],
        7 => &[Some(0.0), None, Some(180.0), Some(-90.0), Some(90.0)],
        8 => &[Some(0.0), None, Some(-150.0), Some(150.0), Some(-90.0), Some(90.0)],
        _ => &[],
    };
    front.into_iter().chain(rest.iter().copied()).collect()
}

pub struct Spatializer {
    channels: usize,
    speakers: usize,
    /// Makes the five channels of the surround mode.
    spread: Option<Spread>,
    /// For each speaker, for each ear.
    filters: Vec<[Vec<Complex<f32>>; 2]>,
    forward: Arc<dyn RealToComplex<f32>>,
    backward: Arc<dyn ComplexToReal<f32>>,
    block: usize,
    /// Input of the current block, by speaker.
    input: Vec<Vec<f32>>,
    /// What the previous blocks still have to say.
    tail: [Vec<f32>; 2],
}

impl Spatializer {
    pub fn new(room: Room, rate: u32, channels: usize) -> Option<Self> {
        if room.mode == Mode::Off || channels == 0 || channels > 8 {
            return None;
        }
        let spread = (room.mode == Mode::Surround && channels == 2).then(|| Spread::new(rate));
        let places = places(if spread.is_some() { 5 } else { channels }, room.angle);
        let taps = response(0.0, 0, rate).len();
        let size = (taps * 4).next_power_of_two();
        let mut planner = RealFftPlanner::<f32>::new();
        let (forward, backward) = (planner.plan_fft_forward(size), planner.plan_fft_inverse(size));
        let transform = |taps: Vec<f32>| {
            let mut padded = taps;
            padded.resize(size, 0.0);
            let mut spectrum = forward.make_output_vec();
            forward.process(&mut padded, &mut spectrum).expect("sizes match");
            // The inverse transform multiplies by the size.
            spectrum.iter_mut().for_each(|x| *x *= LEVEL / size as f32);
            spectrum
        };
        let filters = places
            .iter()
            .map(|place| {
                [0, 1].map(|ear| {
                    transform(match place {
                        Some(azimuth) => response(*azimuth, ear, rate),
                        None => vec![std::f32::consts::FRAC_1_SQRT_2],
                    })
                })
            })
            .collect();
        Some(Self {
            channels,
            speakers: places.len(),
            spread,
            filters,
            block: size - taps + 1,
            input: vec![Vec::new(); places.len()],
            tail: [vec![0.0; size], vec![0.0; size]],
            forward,
            backward,
        })
    }

    pub fn matches(&self, channels: usize) -> bool {
        self.channels == channels
    }

    /// Takes interleaved frames, and adds stereo to `out` one block at a time.
    pub fn push(&mut self, frames: &[f32], out: &mut Vec<f32>) {
        for frame in frames.chunks_exact(self.channels) {
            match &mut self.spread {
                Some(spread) => {
                    let spread = spread.run([frame[0], frame[1]]);
                    self.input.iter_mut().zip(spread).for_each(|(input, x)| input.push(x));
                }
                None => self.input.iter_mut().zip(frame).for_each(|(input, x)| input.push(*x)),
            }
            if self.input[0].len() == self.block {
                self.render(out);
            }
        }
    }

    /// What is left at the end of the track.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        if !self.input[0].is_empty() {
            self.render(out);
        }
    }

    fn render(&mut self, out: &mut Vec<f32>) {
        let frames = self.input[0].len();
        let size = self.tail[0].len();
        let mut spectrum = self.forward.make_output_vec();
        let mut ears = [self.backward.make_input_vec(), self.backward.make_input_vec()];
        for speaker in 0..self.speakers {
            let input = &mut self.input[speaker];
            input.resize(size, 0.0);
            self.forward.process(input, &mut spectrum).expect("sizes match");
            input.clear();
            for (ear, filter) in ears.iter_mut().zip(&self.filters[speaker]) {
                ear.iter_mut().zip(&spectrum).zip(filter).for_each(|((sum, x), h)| *sum += x * h);
            }
        }
        for (ear, tail) in ears.iter_mut().zip(&mut self.tail) {
            let last = ear.len() - 1;
            // Rounding leaves tiny imaginary parts where the transform wants none.
            ear[0].im = 0.0;
            ear[last].im = 0.0;
            let mut sound = self.backward.make_output_vec();
            self.backward.process(ear, &mut sound).expect("sizes match");
            tail.iter_mut().zip(&sound).for_each(|(tail, x)| *tail += x);
        }
        out.extend((0..frames).flat_map(|i| [self.tail[0][i], self.tail[1][i]]));
        for tail in &mut self.tail {
            tail.copy_within(frames.., 0);
            tail[size - frames..].fill(0.0);
        }
    }
}

/// Stereo to five channels: what both sides share goes to the center, what differs also to the
/// back, a little later and without its highs, as the walls of a room would send it.
struct Spread {
    late: Vec<f32>,
    at: usize,
    dull: f32,
    smoothing: f32,
}

impl Spread {
    fn new(rate: u32) -> Self {
        let smoothing = 1.0 - (-std::f32::consts::TAU * 7_000.0 / rate as f32).exp();
        Self { late: vec![0.0; (rate as usize * 14 / 1000).max(1)], at: 0, dull: 0.0, smoothing }
    }

    /// Left, right, center, back left, back right.
    fn run(&mut self, [left, right]: [f32; 2]) -> [f32; 5] {
        let (shared, apart) = ((left + right) * 0.5, (left - right) * 0.5);
        self.dull += (apart - self.dull) * self.smoothing;
        let back = std::mem::replace(&mut self.late[self.at], self.dull) * 0.8;
        self.at = (self.at + 1) % self.late.len();
        let center = shared * 0.5;
        [left - center * 0.5, right - center * 0.5, center, back, -back]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(room: Room, rate: u32, channels: usize, frames: &[f32]) -> Vec<f32> {
        let mut spatial = Spatializer::new(room, rate, channels).unwrap();
        let mut out = Vec::new();
        // Uneven pieces, as decoders give.
        frames.chunks(channels * 777).for_each(|piece| spatial.push(piece, &mut out));
        spatial.finish(&mut out);
        out
    }

    fn energy(out: &[f32], ear: usize) -> f32 {
        out.iter().skip(ear).step_by(2).map(|x| x * x).sum()
    }

    fn noise(count: usize) -> Vec<f32> {
        let mut state = 1u32;
        (0..count)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                state as f32 / u32::MAX as f32 - 0.5
            })
            .collect()
    }

    #[test]
    fn a_left_speaker_is_heard_on_the_left_at_every_rate() {
        for rate in [44_100, 48_000, 96_000, 192_000] {
            let frames: Vec<f32> = noise(rate as usize).into_iter().flat_map(|x| [x, 0.0]).collect();
            let out = render(Room { mode: Mode::Speakers, angle: 60.0 }, rate, 2, &frames);
            assert_eq!(out.len(), frames.len());
            let ratio = energy(&out, 0) / energy(&out, 1);
            assert!(ratio > 2.0, "{rate}: {ratio}");
        }
    }

    #[test]
    fn equals_the_direct_sum_of_the_responses() {
        let frames = noise(6_000);
        let out = render(Room { mode: Mode::Speakers, angle: 30.0 }, 48_000, 2, &frames);
        let [left, right] = [-30.0, 30.0].map(|azimuth| response(azimuth, 0, 48_000));
        for at in [0usize, 5, 575, 576, 577, 1_500, 2_999] {
            let direct: f32 = (0..TAPS.min(at + 1))
                .map(|n| left[n] * frames[(at - n) * 2] + right[n] * frames[(at - n) * 2 + 1])
                .sum();
            assert!((out[at * 2] - direct * LEVEL).abs() < 1e-4, "{at}");
        }
    }

    #[test]
    fn keeps_the_loudness_of_music() {
        let same: Vec<f32> = noise(48_000).into_iter().flat_map(|x| [x, x]).collect();
        for mode in [Mode::Speakers, Mode::Surround] {
            let out = render(Room { mode, angle: 30.0 }, 48_000, 2, &same);
            let change = 10.0 * (energy(&out, 0) / energy(&same, 0)).log10();
            assert!(change.abs() < 3.5, "{mode:?}: {change} dB");
        }
        for channels in 1..=8 {
            assert_eq!(places(channels, 30.0).len(), channels);
        }
    }
}
