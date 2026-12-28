//! Streaming decoder: reads a file packet by packet and yields interleaved f32 at the
//! output rate, for two, six or eight speakers. Nothing but the current packet is kept in memory.

use std::fs::File;
use std::path::Path;

use karbon_audio::decoder::{self as karbon, AudioDecoder, AudioPlanes, SampleFormat};
use ebur128::{Channel, EbuR128, Mode};
use rubato::{FftFixedIn, Resampler};
use serde::{Deserialize, Serialize};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecRegistry, Decoder, DecoderOptions, CODEC_TYPE_NULL, CODEC_TYPE_VORBIS};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

use crate::layout;
use crate::opus::OpusReader;
use crate::spatial::{Room, Spatializer};

fn codecs() -> &'static CodecRegistry {
    static CODECS: std::sync::OnceLock<CodecRegistry> = std::sync::OnceLock::new();
    CODECS.get_or_init(|| {
        let mut codecs = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut codecs);
        codecs.register_all::<OpusReader>();
        codecs
    })
}

const RESAMPLE_CHUNK: usize = 1024;

struct RateConverter {
    inner: FftFixedIn<f32>,
    input: Vec<Vec<f32>>,
    output: Vec<Vec<f32>>,
    /// Output frames still to drop: the filter's start-up delay.
    skip: usize,
    consumed: u64,
    produced: u64,
}

impl RateConverter {
    fn new(from: u32, to: u32, channels: usize) -> Result<Self, String> {
        let inner = FftFixedIn::new(from as usize, to as usize, RESAMPLE_CHUNK, 2, channels).map_err(|e| e.to_string())?;
        Ok(Self {
            output: inner.output_buffer_allocate(true),
            skip: inner.output_delay(),
            input: vec![Vec::new(); channels],
            inner,
            consumed: 0,
            produced: 0,
        })
    }

    fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) -> Result<(), String> {
        let channels = self.input.len();
        for frame in samples.chunks_exact(channels) {
            self.input.iter_mut().zip(frame).for_each(|(channel, sample)| channel.push(*sample));
        }
        self.consumed += (samples.len() / channels) as u64;
        while self.input[0].len() >= self.inner.input_frames_next() {
            let (read, written) =
                self.inner.process_into_buffer(&self.input, &mut self.output, None).map_err(|e| e.to_string())?;
            self.input.iter_mut().for_each(|channel| drop(channel.drain(..read)));
            let skipped = self.skip.min(written);
            self.skip -= skipped;
            self.produced += (written - skipped) as u64;
            for i in skipped..written {
                out.extend(self.output.iter().map(|channel| channel[i]));
            }
        }
        Ok(())
    }

    /// Pushes silence through until every real input frame has come out, then trims the excess.
    fn finish(&mut self, from: u32, to: u32, out: &mut Vec<f32>) -> Result<(), String> {
        let expected = (self.consumed * u64::from(to)).div_ceil(u64::from(from));
        let silence = vec![0.0; RESAMPLE_CHUNK * self.input.len()];
        while self.produced < expected {
            self.push(&silence, out)?;
        }
        let excess = (self.produced - expected) as usize * self.input.len();
        out.truncate(out.len().saturating_sub(excess));
        Ok(())
    }
}

/// Files Symphonia does not know, read by karbon-audio.
const OTHER_FORMATS: [&str; 3] = ["wma", "ape", "wv"];

fn extension(path: &str) -> String {
    Path::new(path).extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

enum Reader {
    Symphonia { format: Box<dyn FormatReader>, decoder: Box<dyn Decoder>, track_id: u32, buffer: Option<SampleBuffer<f32>> },
    Karbon(Box<dyn AudioDecoder>),
}

impl Reader {
    /// Replaces `samples` with the next packet, and returns its channels. `None` at the end.
    fn next(&mut self, path: &str, samples: &mut Vec<f32>) -> Result<Option<usize>, String> {
        samples.clear();
        match self {
            Self::Symphonia { format, decoder, track_id, buffer } => loop {
                let packet = match format.next_packet() {
                    Ok(packet) => packet,
                    Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
                    Err(e) => return Err(format!("Read failed: {e}")),
                };
                if packet.track_id() != *track_id {
                    continue;
                }
                let decoded = match decoder.decode(&packet) {
                    Ok(decoded) => decoded,
                    // A damaged packet is skipped, as other players do.
                    Err(SymphoniaError::DecodeError(e)) => {
                        eprintln!("[audio] {path}: {e}");
                        continue;
                    }
                    Err(e) => return Err(format!("Decoding failed: {e}")),
                };
                let spec = *decoded.spec();
                let needed = decoded.capacity() * spec.channels.count();
                if buffer.as_ref().is_none_or(|buffer| buffer.capacity() < needed) {
                    *buffer = Some(SampleBuffer::new(decoded.capacity() as u64, spec));
                }
                let buffer = buffer.as_mut().unwrap();
                buffer.copy_interleaved_ref(decoded);
                samples.extend_from_slice(buffer.samples());
                return Ok(Some(spec.channels.count()));
            },
            Self::Karbon(decoder) => {
                let Some(block) = decoder.next_block().map_err(|e| format!("Decoding failed: {e}"))? else { return Ok(None) };
                let channels = usize::from(block.spec.channels);
                match (block.planes, block.spec.format) {
                    (AudioPlanes::Float(planes), _) => {
                        (0..block.frames).for_each(|i| samples.extend(planes[..channels].iter().map(|plane| plane[i])));
                    }
                    (AudioPlanes::Int(planes), SampleFormat::Int { bits }) => {
                        let scale = 1.0 / (1u64 << (bits - 1)) as f32;
                        (0..block.frames).for_each(|i| samples.extend(planes[..channels].iter().map(|plane| plane[i] as f32 * scale)));
                    }
                    _ => return Err("Unsupported codec: DSD".into()),
                }
                Ok(Some(channels))
            }
        }
    }
}

pub struct Source {
    pub path: String,
    pub source_rate: u32,
    pub channels: usize,
    pub duration: f64,
    out_rate: u32,
    /// Channels given out: 2, 6 or 8.
    width: usize,
    reader: Reader,
    /// The last packet, interleaved.
    samples: Vec<f32>,
    placed: Vec<f32>,
    converter: Option<RateConverter>,
    room: Room,
    spatial: Option<Spatializer>,
    /// Frames to drop after a seek that landed before the requested time.
    seek_skip: u64,
    finished: bool,
}

impl Source {
    pub fn open(path: &str) -> Result<Self, String> {
        if OTHER_FORMATS.contains(&extension(path).as_str()) {
            return Self::open_other(path).map_err(|e| format!("Unsupported file: {e}"));
        }
        let file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let mut hint = Hint::new();
        hint.with_extension(&extension(path));
        let format = symphonia::default::get_probe()
            .format(
                &hint,
                MediaSourceStream::new(Box::new(file), Default::default()),
                &FormatOptions { enable_gapless: true, ..Default::default() },
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("Unsupported file: {e}"))?
            .format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
            .ok_or("No playable audio track")?;
        let params = &track.codec_params;
        let source_rate = params.sample_rate.unwrap();
        // Symphonia leaks some channels of Vorbis into others when there are more than two.
        if params.codec == CODEC_TYPE_VORBIS && params.channels.is_some_and(|c| c.count() > 2) {
            return Self::open_other(path).map_err(|e| format!("Unsupported codec: {e}"));
        }
        let decoder = match codecs().make(params, &DecoderOptions::default()) {
            Ok(decoder) => decoder,
            // AAC with more than two channels, for one.
            Err(error) => return Self::open_other(path).map_err(|_| format!("Unsupported codec: {error}")),
        };
        let (channels, frames, track_id) = (params.channels.map_or(2, |c| c.count()), params.n_frames, track.id);
        let reader = Reader::Symphonia { format, decoder, track_id, buffer: None };
        Ok(Self::new(path, source_rate, channels, frames, reader))
    }

    fn open_other(path: &str) -> Result<Self, String> {
        let decoder = karbon::open_audio_decoder(path, karbon::DecoderOptions::default()).map_err(|e| e.to_string())?;
        let spec = decoder.spec();
        Ok(Self::new(path, spec.sample_rate, spec.channels.into(), decoder.estimated_total_frames(), Reader::Karbon(decoder)))
    }

    fn new(path: &str, source_rate: u32, channels: usize, frames: Option<u64>, reader: Reader) -> Self {
        Self {
            path: path.to_string(),
            source_rate,
            channels,
            duration: frames.map_or(0.0, |frames| frames as f64 / f64::from(source_rate)),
            out_rate: source_rate,
            width: 2,
            reader,
            samples: Vec::new(),
            placed: Vec::new(),
            converter: None,
            room: Room::default(),
            spatial: None,
            seek_skip: 0,
            finished: false,
        }
    }

    /// Virtual speakers always give two channels.
    pub fn set_output(&mut self, rate: u32, width: usize) -> Result<(), String> {
        self.out_rate = rate;
        self.width = width;
        self.converter = if rate == self.source_rate { None } else { Some(RateConverter::new(self.source_rate, rate, width)?) };
        Ok(())
    }

    /// From the next packet on.
    pub fn set_room(&mut self, room: Room) {
        self.room = room;
        self.spatial = None;
    }

    pub fn resampling(&self) -> bool {
        self.converter.is_some()
    }

    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        self.seek_skip = match &mut self.reader {
            Reader::Symphonia { format, decoder, track_id, .. } => {
                let to = SeekTo::Time { time: Time::from(seconds), track_id: Some(*track_id) };
                let landed = format.seek(SeekMode::Accurate, to).map_err(|e| format!("Seek failed: {e}"))?;
                decoder.reset();
                landed.required_ts.saturating_sub(landed.actual_ts)
            }
            Reader::Karbon(decoder) => {
                let frame = (seconds * f64::from(self.source_rate)) as u64;
                let landed = decoder.seek(frame).map_err(|e| format!("Seek failed: {e}"))?;
                frame.saturating_sub(landed)
            }
        };
        self.spatial = None;
        self.finished = false;
        self.set_output(self.out_rate, self.width)
    }

    /// Appends the next decoded packet to `out`. Returns false once the file is exhausted.
    pub fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        while !self.finished {
            let Some(channels) = self.reader.next(&self.path, &mut self.samples)? else {
                self.finished = true;
                self.placed.clear();
                if let Some(spatial) = &mut self.spatial {
                    spatial.finish(&mut self.placed);
                }
                self.deliver(out)?;
                if let Some(converter) = &mut self.converter {
                    converter.finish(self.source_rate, self.out_rate, out)?;
                }
                return Ok(true);
            };
            self.channels = channels;
            let frames = self.samples.len() / self.channels;
            let skip = (self.seek_skip).min(frames as u64) as usize;
            self.seek_skip -= skip as u64;
            self.placed.clear();
            let heard = &self.samples[skip * self.channels..];
            if self.width > 2 {
                self.spatial = None;
            } else if self.spatial.as_ref().is_none_or(|spatial| !spatial.matches(self.channels)) {
                self.spatial = Spatializer::new(self.room, self.source_rate, self.channels);
            }
            match &mut self.spatial {
                Some(spatial) => spatial.push(heard, &mut self.placed),
                None => heard.chunks_exact(self.channels).for_each(|frame| layout::place(frame, self.width, &mut self.placed)),
            }
            if self.placed.is_empty() {
                continue;
            }
            self.deliver(out)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn deliver(&mut self, out: &mut Vec<f32>) -> Result<(), String> {
        match &mut self.converter {
            Some(converter) => converter.push(&self.placed, out)?,
            None => out.extend_from_slice(&self.placed),
        }
        Ok(())
    }
}

pub const WAVEFORM_BINS: usize = 512;

/// Integrated loudness (EBU R128) and highest sample of a file.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Loudness {
    pub lufs: f32,
    pub peak: f32,
    /// The same when more than two channels are heard from their own speakers: folded down to
    /// two, they are quieter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<(f32, f32)>,
}

pub struct Analysis {
    /// The RMS level of 512 equal slices, scaled so the loudest is 1.
    pub waveform: Vec<f32>,
    /// None for silence.
    pub loudness: Option<Loudness>,
}

/// Loudness and peak.
fn measure(meter: &EbuR128) -> Option<(f32, f32)> {
    let peak = (0..meter.channels()).map(|channel| meter.sample_peak(channel).unwrap_or(1.0)).fold(0.0, f64::max);
    meter.loudness_global().ok().filter(|lufs| lufs.is_finite()).map(|lufs| (lufs as f32, peak as f32))
}

/// Reads a whole file once for all that has to be known about its sound.
pub fn analyze(path: &str) -> Result<Analysis, String> {
    const FRAMES: usize = 256;
    let mut source = Source::open(path)?;
    let width = layout::width(source.channels, layout::MOST);
    source.set_output(source.source_rate, width)?;
    let meter = |channels: usize| {
        EbuR128::new(channels as u32, source.source_rate, Mode::I | Mode::SAMPLE_PEAK).map_err(|e| e.to_string())
    };
    let mut folded = meter(2)?;
    let mut around = if width > 2 { Some(meter(width)?) } else { None };
    if let Some(meter) = around.as_mut().filter(|_| width == 8) {
        meter.set_channel(6, Channel::Mp090).and_then(|()| meter.set_channel(7, Channel::Mm090)).map_err(|e| e.to_string())?;
    }
    let (mut samples, mut stereo, mut blocks) = (Vec::new(), Vec::new(), Vec::new());
    // Energy per small block first: the exact length is only known at the end.
    while source.read(&mut samples)? {
        let whole = samples.len() - samples.len() % (FRAMES * width);
        let heard = match &mut around {
            Some(meter) => {
                meter.add_frames_f32(&samples[..whole]).map_err(|e| e.to_string())?;
                stereo.clear();
                stereo.extend(samples[..whole].chunks_exact(width).flat_map(layout::to_stereo));
                &stereo
            }
            None => &samples[..whole],
        };
        folded.add_frames_f32(heard).map_err(|e| e.to_string())?;
        blocks.extend(heard.chunks_exact(FRAMES * 2).map(|block| block.iter().map(|s| s * s).sum::<f32>()));
        samples.drain(..whole);
    }
    if blocks.is_empty() {
        return Err("Track too short to be analyzed".into());
    }
    let mut waveform: Vec<f32> = (0..WAVEFORM_BINS)
        .map(|bin| {
            let start = bin * blocks.len() / WAVEFORM_BINS;
            let end = ((bin + 1) * blocks.len() / WAVEFORM_BINS).max(start + 1);
            (blocks[start..end].iter().sum::<f32>() / (end - start) as f32).sqrt()
        })
        .collect();
    let loudest = waveform.iter().copied().fold(0.0, f32::max);
    if loudest > 0.0 {
        waveform.iter_mut().for_each(|level| *level /= loudest);
    }
    let around = around.as_ref().and_then(measure);
    Ok(Analysis { waveform, loudness: measure(&folded).map(|(lufs, peak)| Loudness { lufs, peak, around }) })
}

pub fn waveform(path: &str) -> Result<Vec<f32>, String> {
    analyze(path).map(|analysis| analysis.waveform)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// 16-bit stereo WAV holding a sine wave.
    pub(crate) fn write_sine(name: &str, rate: u32, frames: u32) -> String {
        write_wav(name, rate, frames, |i| sine(i, rate))
    }

    fn write_wav(name: &str, rate: u32, frames: u32, sample: impl Fn(u32) -> f32) -> String {
        write_channels(name, rate, frames, 2, |i, _| sample(i))
    }

    fn write_channels(name: &str, rate: u32, frames: u32, channels: u16, sample: impl Fn(u32, u16) -> f32) -> String {
        let path = std::env::temp_dir().join(format!("astra-{}-{name}.wav", std::process::id()));
        let frame_len = channels * 2;
        let data_len = frames * u32::from(frame_len);
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((36 + data_len).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(channels.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * u32::from(frame_len)).to_le_bytes());
        bytes.extend(frame_len.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(data_len.to_le_bytes());
        for i in 0..frames {
            for channel in 0..channels {
                bytes.extend(((sample(i, channel) * f32::from(i16::MAX)) as i16).to_le_bytes());
            }
        }
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn sine(frame: u32, rate: u32) -> f32 {
        (frame as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.5
    }

    fn read_all(source: &mut Source) -> Vec<f32> {
        let mut out = Vec::new();
        while source.read(&mut out).unwrap() {}
        out
    }

    #[test]
    fn plays_every_frame_unchanged_at_the_source_rate() {
        let path = write_sine("same", 44_100, 44_100);
        let mut source = Source::open(&path).unwrap();
        let out = read_all(&mut source);
        assert_eq!(out.len(), 44_100 * 2);
        assert!((source.duration - 1.0).abs() < 1e-6);
        assert!((out[2_000] - sine(1_000, 44_100)).abs() < 1e-3);
    }

    #[test]
    fn resampling_keeps_length_and_alignment() {
        let path = write_sine("resample", 44_100, 44_100);
        let mut source = Source::open(&path).unwrap();
        source.set_output(48_000, 2).unwrap();
        let out = read_all(&mut source);
        assert_eq!(out.len(), 48_000 * 2);
        for frame in [10_000u32, 24_000, 40_000] {
            assert!((out[frame as usize * 2] - sine(frame, 48_000)).abs() < 5e-3, "frame {frame}");
        }
    }

    #[test]
    fn six_channels_stay_apart() {
        // Each channel has its own level, also after a change of rate.
        let level = |channel: usize| 0.1 + channel as f32 * 0.1;
        let path = write_channels("around", 44_100, 44_100, 6, |i, channel| sine(i, 44_100) * level(channel.into()));
        for rate in [44_100, 48_000] {
            let mut source = Source::open(&path).unwrap();
            source.set_output(rate, 6).unwrap();
            let out = read_all(&mut source);
            assert_eq!(out.len(), rate as usize * 6);
            for (channel, heard) in out[20_000 * 6..][..6].iter().enumerate() {
                assert!((heard - sine(20_000, rate) * level(channel)).abs() < 5e-3, "{rate} {channel}");
            }
        }
        let found = analyze(&path).unwrap().loudness.unwrap();
        let (lufs, peak) = found.around.unwrap();
        assert!(lufs > found.lufs + 3.0 && (peak - 0.3).abs() < 0.01, "{found:?}");
        assert!(analyze(&write_sine("two", 44_100, 44_100)).unwrap().loudness.unwrap().around.is_none());
    }

    #[test]
    fn seek_lands_on_the_requested_frame() {
        let path = write_sine("seek", 44_100, 88_200);
        let mut source = Source::open(&path).unwrap();
        source.seek(1.0).unwrap();
        let out = read_all(&mut source);
        assert_eq!(out.len(), 44_100 * 2);
        assert!((out[2_000] - sine(45_100, 44_100)).abs() < 1e-3);
    }

    #[test]
    fn waveform_follows_the_level_of_the_music() {
        // Second half four times quieter than the first.
        let level = |i: u32| if i < 100_000 { 1.0 } else { 0.25 };
        let path = write_wav("waveform", 44_100, 200_000, |i| sine(i, 44_100) * level(i));
        let levels = waveform(&path).unwrap();
        assert_eq!(levels.len(), WAVEFORM_BINS);
        assert!(levels[20..230].iter().all(|l| (0.8..=1.0).contains(l)));
        assert!(levels[280..490].iter().all(|l| (0.18..0.27).contains(l)));
    }

    #[test]
    fn measures_loudness() {
        // A stereo sine with a peak of 0.5 (-6 dBFS): each channel is at about -9 LUFS, the sum 3 above.
        let found = analyze(&write_sine("loudness", 48_000, 240_000)).unwrap().loudness.unwrap();
        assert!((found.lufs + 6.7).abs() < 0.5, "{found:?}");
        assert!((found.peak - 0.5).abs() < 0.01);
    }

    #[test]
    fn virtual_speakers_keep_length_and_seeks() {
        let path = write_sine("room", 44_100, 88_200);
        let mut source = Source::open(&path).unwrap();
        source.set_room(Room { mode: crate::spatial::Mode::Surround, angle: 30.0 });
        assert_eq!(read_all(&mut source).len(), 88_200 * 2);
        source.seek(1.0).unwrap();
        assert_eq!(read_all(&mut source).len(), 44_100 * 2);
    }
}
