//! Playback engine. One thread owns the decoder and the output stream; the audio callback
//! only drains a one-second ring buffer. A track is therefore never held decoded in memory.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;
use serde_json::{json, Value};

use crate::dsp::{Dsp, DspConfig};
use crate::source::Source;
use crate::spatial::Room;

/// Fade when playback starts and pauses, in seconds.
const FADE: f32 = 0.15;
const TICK: Duration = Duration::from_millis(100);

pub enum Command {
    Load { path: String, gain_db: f32 },
    Preload { path: String, gain_db: f32 },
    Promote { path: String },
    ClearNext,
    Play,
    Pause,
    Stop,
    Seek(f64),
    SetDsp(DspConfig),
    SetGain(f32),
    /// By name, or the system's choice.
    SetDevice(Option<String>),
    SetFade(bool),
    SetRoom(Room),
    Snapshot,
}

type Reply = Result<Value, String>;

#[derive(Clone)]
pub struct Engine(Sender<(Command, Sender<Reply>)>);

impl Engine {
    pub fn start(emit: impl Fn(Value) + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("astra-audio".into())
            .spawn(move || Worker::new(emit).run(receiver))
            .expect("audio thread");
        Self(sender)
    }

    pub fn call(&self, command: Command) -> Reply {
        let (sender, receiver) = mpsc::channel();
        self.0.send((command, sender)).map_err(|_| "Audio thread stopped")?;
        receiver.recv().map_err(|_| "Audio thread stopped")?
    }
}

/// Names of the output devices.
pub fn devices() -> Vec<String> {
    let devices = cpal::default_host().output_devices().into_iter().flatten();
    let mut names: Vec<String> = devices.filter_map(|device| device.name().ok()).collect();
    names.dedup();
    names
}

/// What the audio callback works on. Swapped as a whole on load and seek.
struct Playhead {
    ring: Consumer<f32>,
    dsp: Dsp,
}

#[derive(Default)]
struct Shared {
    playhead: Mutex<Option<Playhead>>,
    /// Frames of the current ring that were sent to the device.
    played: AtomicU64,
    paused: AtomicBool,
    /// The fade that follows a pause is over.
    silent: AtomicBool,
    fade: AtomicBool,
    failed: AtomicBool,
}

struct Output {
    /// The device that was asked for, not always the one obtained.
    wanted: Option<String>,
    _stream: cpal::Stream,
    rate: u32,
    device: String,
    format: String,
}

struct Loaded {
    source: Source,
    gain_db: f32,
    sequence: u64,
}

/// The track being heard while the decoder has already moved on to the next one.
struct Boundary {
    /// Value of `written` at which the next track starts.
    frame: u64,
    previous_path: String,
    previous_gain_db: f32,
    previous_sequence: u64,
    previous_duration: f64,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Stopped,
    Playing,
    Paused,
}

struct Worker<E> {
    emit: E,
    shared: Arc<Shared>,
    output: Option<Output>,
    ring: Option<Producer<f32>>,
    /// Decoded samples that did not fit in the ring yet.
    pending: Vec<f32>,
    /// Frames decoded since the current ring was created.
    written: u64,
    /// Position in the heard track, in seconds, when `played` was `origin_frame`.
    origin_seconds: f64,
    origin_frame: u64,
    /// The track being decoded.
    current: Option<Loaded>,
    next: Option<Loaded>,
    boundary: Option<Boundary>,
    exhausted: bool,
    state: State,
    config: DspConfig,
    last_sequence: u64,
    wanted_device: Option<String>,
    room: Room,
}

impl<E: Fn(Value)> Worker<E> {
    fn new(emit: E) -> Self {
        Self {
            emit,
            shared: Arc::default(),
            output: None,
            ring: None,
            pending: Vec::new(),
            written: 0,
            origin_seconds: 0.0,
            origin_frame: 0,
            current: None,
            next: None,
            boundary: None,
            exhausted: false,
            state: State::Stopped,
            config: DspConfig::default(),
            last_sequence: 0,
            wanted_device: None,
            room: Room::default(),
        }
    }

    fn run(mut self, commands: Receiver<(Command, Sender<Reply>)>) {
        loop {
            // Asleep unless something is playing.
            let received = if self.state == State::Playing {
                match commands.recv_timeout(TICK) {
                    Ok(command) => Some(command),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match commands.recv() {
                    Ok(command) => Some(command),
                    Err(_) => return,
                }
            };
            if let Some((command, reply)) = received {
                let result = self.handle(command);
                reply.send(result).ok();
            }
            if self.state == State::Playing {
                if let Err(message) = self.tick() {
                    self.halt();
                    (self.emit)(json!({ "type": "error", "message": message }));
                }
            }
        }
    }

    fn handle(&mut self, command: Command) -> Reply {
        match command {
            Command::Load { path, gain_db } => {
                self.halt();
                let source = self.open_source(&path)?;
                self.open_output(source.source_rate)?;
                self.start_track(source, gain_db, 0.0)?;
                Ok(self.load_result(self.current.as_ref()))
            }
            Command::Preload { path, gain_db } => {
                self.next = None;
                let mut source = self.open_source(&path)?;
                if let Some(output) = &self.output {
                    source.set_output_rate(output.rate)?;
                }
                let sequence = self.new_sequence();
                self.next = Some(Loaded { source, gain_db, sequence });
                Ok(self.load_result(self.next.as_ref()))
            }
            Command::Promote { path } => {
                self.undo_boundary()?;
                let next = self.next.take().filter(|n| n.source.path == path).ok_or("No matching next track")?;
                self.halt();
                self.open_output(next.source.source_rate)?;
                let sequence = next.sequence;
                self.start_track(next.source, next.gain_db, 0.0)?;
                self.current.as_mut().unwrap().sequence = sequence;
                Ok(self.load_result(self.current.as_ref()))
            }
            Command::ClearNext => {
                self.undo_boundary()?;
                self.next = None;
                Ok(Value::Null)
            }
            Command::Play => {
                if self.current.is_none() {
                    return Err("No track loaded".into());
                }
                let sequence = self.new_sequence();
                match &mut self.boundary {
                    Some(boundary) => boundary.previous_sequence = sequence,
                    None => self.current.as_mut().unwrap().sequence = sequence,
                }
                self.fill()?;
                self.shared.paused.store(false, Relaxed);
                if let Some(output) = &self.output {
                    output._stream.play().map_err(|e| e.to_string())?;
                }
                self.state = State::Playing;
                Ok(self.snapshot())
            }
            Command::Pause => {
                if self.state == State::Playing {
                    self.state = State::Paused;
                    self.shared.paused.store(true, Relaxed);
                    let limit = Instant::now() + Duration::from_secs_f32(FADE * 2.0);
                    while !self.shared.silent.load(Relaxed) && Instant::now() < limit {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    // Not every backend can suspend; the flag above already gives silence.
                    if let Some(output) = &self.output {
                        output._stream.pause().ok();
                    }
                }
                Ok(self.snapshot())
            }
            Command::Stop => {
                self.halt();
                self.next = None;
                Ok(self.snapshot())
            }
            Command::Seek(seconds) => {
                self.undo_boundary()?;
                self.seek(seconds)?;
                Ok(self.snapshot())
            }
            Command::SetDsp(config) => {
                self.config = config;
                self.apply_dsp();
                Ok(self.snapshot())
            }
            Command::SetGain(gain_db) => {
                match &mut self.boundary {
                    Some(boundary) => boundary.previous_gain_db = gain_db,
                    None => {
                        if let Some(current) = &mut self.current {
                            current.gain_db = gain_db;
                        }
                    }
                }
                self.apply_dsp();
                Ok(self.snapshot())
            }
            Command::SetDevice(name) => {
                self.wanted_device = name;
                if self.current.is_some() {
                    self.undo_boundary()?;
                    let (state, position) = (self.state, self.position());
                    let playing = self.current.take().unwrap();
                    self.halt();
                    self.open_output(playing.source.source_rate)?;
                    self.start_track(playing.source, playing.gain_db, position)?;
                    self.current.as_mut().unwrap().sequence = playing.sequence;
                    if let Some(next) = &mut self.next {
                        let rate = self.output.as_ref().unwrap().rate;
                        next.source.set_output_rate(rate)?;
                    }
                    self.state = State::Paused;
                    if state == State::Playing {
                        return self.handle(Command::Play);
                    }
                }
                Ok(self.snapshot())
            }
            Command::SetRoom(room) => {
                self.room = room;
                if let Some(next) = &mut self.next {
                    next.source.set_room(room);
                }
                // What is already in the ring was made for the old room.
                self.undo_boundary()?;
                let position = self.position();
                if let Some(current) = &mut self.current {
                    current.source.set_room(room);
                    self.seek(position)?;
                }
                Ok(self.snapshot())
            }
            Command::SetFade(on) => {
                self.shared.fade.store(on, Relaxed);
                Ok(Value::Null)
            }
            Command::Snapshot => Ok(self.snapshot()),
        }
    }

    fn open_source(&self, path: &str) -> Result<Source, String> {
        let mut source = Source::open(path)?;
        source.set_room(self.room);
        Ok(source)
    }

    fn new_sequence(&mut self) -> u64 {
        self.last_sequence += 1;
        self.last_sequence
    }

    /// Opens the default device, at the track's own rate when the device accepts it.
    fn open_output(&mut self, wanted_rate: u32) -> Result<(), String> {
        let failed = self.shared.failed.swap(false, Relaxed);
        let same = |output: &Output| output.rate == wanted_rate && output.wanted == self.wanted_device;
        if !failed && self.output.as_ref().is_some_and(same) {
            return Ok(());
        }
        self.output = None;
        let host = cpal::default_host();
        let chosen = self.wanted_device.as_ref().and_then(|name| {
            host.output_devices().ok()?.find(|device| device.name().is_ok_and(|found| found == *name))
        });
        let device = chosen.or_else(|| host.default_output_device()).ok_or("No audio output device")?;
        let default = device.default_output_config().map_err(|e| e.to_string())?;
        let ranges: Vec<_> = device.supported_output_configs().map_err(|e| e.to_string())?.collect();
        let config = [SampleFormat::F32, SampleFormat::I32, SampleFormat::I16]
            .into_iter()
            .find_map(|format| {
                ranges
                    .iter()
                    .filter(|range| range.channels() == 2 && range.sample_format() == format)
                    .find_map(|range| range.try_with_sample_rate(cpal::SampleRate(wanted_rate)))
            })
            .unwrap_or(default);
        let stream = match config.sample_format() {
            SampleFormat::F32 => self.build_stream::<f32>(&device, &config.config()),
            SampleFormat::I16 => self.build_stream::<i16>(&device, &config.config()),
            SampleFormat::I32 => self.build_stream::<i32>(&device, &config.config()),
            other => Err(format!("Unsupported output format: {other}")),
        }?;
        self.output = Some(Output {
            wanted: self.wanted_device.clone(),
            _stream: stream,
            rate: config.sample_rate().0,
            device: device.name().unwrap_or_else(|_| "Default output".into()),
            format: config.sample_format().to_string(),
        });
        Ok(())
    }

    fn build_stream<T>(&self, device: &cpal::Device, config: &cpal::StreamConfig) -> Result<cpal::Stream, String>
    where
        T: SizedSample + FromSample<f32>,
    {
        let channels = config.channels as usize;
        let shared = self.shared.clone();
        let on_error = self.shared.clone();
        let step = 1.0 / (FADE * config.sample_rate.0 as f32);
        let mut level = 0f32;
        device
            .build_output_stream(
                config,
                move |data: &mut [T], _| {
                    data.fill(T::EQUILIBRIUM);
                    let paused = shared.paused.load(Relaxed);
                    if !shared.fade.load(Relaxed) {
                        level = if paused { 0.0 } else { 1.0 };
                    }
                    if paused && level <= 0.0 {
                        shared.silent.store(true, Relaxed);
                        return;
                    }
                    shared.silent.store(false, Relaxed);
                    // The engine only holds this lock for a swap; if it does, one block is silent.
                    let Ok(mut guard) = shared.playhead.try_lock() else { return };
                    let Some(playhead) = guard.as_mut() else { return };
                    let mut frames = 0;
                    for out in data.chunks_exact_mut(channels) {
                        if playhead.ring.slots() < 2 {
                            break;
                        }
                        let frame = [playhead.ring.pop().unwrap_or(0.0), playhead.ring.pop().unwrap_or(0.0)];
                        level = (level + if paused { -step } else { step }).clamp(0.0, 1.0);
                        let [left, right] = playhead.dsp.run(frame).map(|x| x * level);
                        if let [mono] = out {
                            *mono = T::from_sample((left + right) * 0.5);
                        } else {
                            out[0] = T::from_sample(left);
                            out[1] = T::from_sample(right);
                        }
                        frames += 1;
                    }
                    shared.played.fetch_add(frames, Relaxed);
                },
                move |error| {
                    eprintln!("[audio] output: {error}");
                    if !matches!(error, cpal::StreamError::BackendSpecific { .. }) {
                        on_error.failed.store(true, Relaxed);
                    }
                },
                None,
            )
            .map_err(|e| e.to_string())
    }

    /// Makes `source` the current track, positioned at `seconds`, with an empty ring.
    fn start_track(&mut self, mut source: Source, gain_db: f32, seconds: f64) -> Result<(), String> {
        let rate = self.output.as_ref().ok_or("No audio output")?.rate;
        source.set_output_rate(rate)?;
        if seconds > 0.0 {
            source.seek(seconds)?;
        }
        let sequence = self.new_sequence();
        self.current = Some(Loaded { source, gain_db, sequence });
        self.reset_ring(seconds);
        Ok(())
    }

    fn reset_ring(&mut self, seconds: f64) {
        let rate = self.output.as_ref().map_or(48_000, |output| output.rate);
        let (producer, consumer) = RingBuffer::new(rate as usize * 2);
        let playhead = Playhead { ring: consumer, dsp: Dsp::new(rate, &self.config, self.heard_gain_db()) };
        let mut guard = self.shared.playhead.lock().unwrap();
        *guard = Some(playhead);
        self.shared.played.store(0, Relaxed);
        drop(guard);
        self.ring = Some(producer);
        self.pending.clear();
        self.written = 0;
        self.origin_frame = 0;
        self.origin_seconds = seconds;
        self.boundary = None;
        self.exhausted = false;
    }

    fn seek(&mut self, seconds: f64) -> Result<(), String> {
        let Some(current) = &mut self.current else { return Ok(()) };
        let duration = current.source.duration;
        let target = if duration > 0.0 { seconds.clamp(0.0, (duration - 0.05).max(0.0)) } else { seconds.max(0.0) };
        current.source.seek(target)?;
        self.reset_ring(target);
        self.fill()
    }

    /// If the decoder already started on the next track, goes back to the one being heard.
    fn undo_boundary(&mut self) -> Result<(), String> {
        let Some(boundary) = self.boundary.take() else { return Ok(()) };
        let position = self.position();
        let mut next = self.current.take();
        if let Some(next) = &mut next {
            next.source.seek(0.0)?;
        }
        self.start_track(self.open_source(&boundary.previous_path)?, boundary.previous_gain_db, position)?;
        self.current.as_mut().unwrap().sequence = boundary.previous_sequence;
        self.next = next;
        self.fill()
    }

    fn halt(&mut self) {
        self.state = State::Stopped;
        self.shared.paused.store(true, Relaxed);
        *self.shared.playhead.lock().unwrap() = None;
        self.ring = None;
        self.pending = Vec::new();
        self.current = None;
        self.boundary = None;
        self.origin_seconds = 0.0;
        self.origin_frame = 0;
        self.shared.played.store(0, Relaxed);
        if let Some(output) = &self.output {
            output._stream.pause().ok();
        }
    }

    fn heard_gain_db(&self) -> f32 {
        match (&self.boundary, &self.current) {
            (Some(boundary), _) => boundary.previous_gain_db,
            (None, Some(current)) => current.gain_db,
            (None, None) => 0.0,
        }
    }

    fn apply_dsp(&self) {
        if let Some(playhead) = self.shared.playhead.lock().unwrap().as_mut() {
            playhead.dsp.configure(&self.config, self.heard_gain_db());
        }
    }

    /// Decodes until the ring is full or everything has been read.
    fn fill(&mut self) -> Result<(), String> {
        loop {
            let Some(ring) = &mut self.ring else { return Ok(()) };
            let count = ring.slots().min(self.pending.len());
            for sample in self.pending.drain(..count) {
                ring.push(sample).ok();
            }
            if !self.pending.is_empty() || self.exhausted {
                return Ok(());
            }
            let Some(current) = &mut self.current else { return Ok(()) };
            if current.source.read(&mut self.pending)? {
                self.written += (self.pending.len() / 2) as u64;
                continue;
            }
            // Only one boundary at a time: a very short next track waits for its turn.
            if self.boundary.is_some() {
                return Ok(());
            }
            match self.next.take() {
                Some(next) => {
                    let previous = self.current.replace(next).unwrap();
                    self.boundary = Some(Boundary {
                        frame: self.written,
                        previous_path: previous.source.path,
                        previous_gain_db: previous.gain_db,
                        previous_sequence: previous.sequence,
                        previous_duration: previous.source.duration,
                    });
                }
                None => self.exhausted = true,
            }
        }
    }

    fn position(&self) -> f64 {
        let rate = self.output.as_ref().map_or(48_000, |output| output.rate);
        let frames = self.shared.played.load(Relaxed).saturating_sub(self.origin_frame);
        self.origin_seconds + frames as f64 / f64::from(rate)
    }

    fn tick(&mut self) -> Result<(), String> {
        if self.shared.failed.load(Relaxed) {
            return Err("The audio output was disconnected".into());
        }
        let played = self.shared.played.load(Relaxed);
        if self.boundary.as_ref().is_some_and(|boundary| played >= boundary.frame) {
            let boundary = self.boundary.take().unwrap();
            self.origin_frame = boundary.frame;
            self.origin_seconds = 0.0;
            self.apply_dsp();
            let current = self.current.as_ref().unwrap();
            (self.emit)(json!({ "type": "gaplessTransition", "playbackSequence": current.sequence }));
        }
        self.fill()?;
        let Some(current) = &self.current else { return Ok(()) };
        let sequence = self.boundary.as_ref().map_or(current.sequence, |b| b.previous_sequence);
        if self.exhausted && self.boundary.is_none() && played >= self.written {
            self.halt();
            (self.emit)(json!({ "type": "ended", "playbackSequence": sequence }));
        } else {
            (self.emit)(json!({
                "type": "timeUpdate", "playbackSequence": sequence, "currentTime": self.position()
            }));
        }
        Ok(())
    }

    fn load_result(&self, loaded: Option<&Loaded>) -> Value {
        loaded.map_or(Value::Null, |loaded| {
            json!({
                "playbackSequence": loaded.sequence, "sampleRate": loaded.source.source_rate,
                "channels": loaded.source.channels, "sampleFormat": "f32", "duration": loaded.source.duration
            })
        })
    }

    fn snapshot(&self) -> Value {
        let current = self.current.as_ref();
        let heard = self.boundary.as_ref();
        json!({
            "playbackSequence": heard.map(|b| b.previous_sequence).or(current.map(|c| c.sequence)),
            "playbackState": self.state,
            "currentTime": self.position(),
            "duration": heard.map(|b| b.previous_duration).or(current.map(|c| c.source.duration)).unwrap_or(0.0),
            "sampleRate": current.map(|c| c.source.source_rate),
            "channels": current.map(|c| c.source.channels),
            "resampling": current.is_some_and(|c| c.source.resampling()),
            "outputRate": self.output.as_ref().map(|o| o.rate),
            "outputFormat": self.output.as_ref().map(|o| &o.format),
            "deviceLabel": self.output.as_ref().map(|o| &o.device),
        })
    }
}
