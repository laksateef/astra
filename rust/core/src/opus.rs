//! Opus for symphonia, which reads its files but does not decode them.

use std::ptr::NonNull;

use symphonia::core::audio::{AsAudioBufferRef, AudioBuffer, AudioBufferRef, Signal, SignalSpec};
use symphonia::core::codecs::{CodecDescriptor, CodecParameters, Decoder, DecoderOptions, FinalizeResult, CODEC_TYPE_OPUS};
use symphonia::core::errors::{decode_error, unsupported_error, Result};
use symphonia::core::formats::Packet;
use symphonia::core::support_codec;
use unsafe_libopus::{
    opus_multistream_decode_float, opus_multistream_decoder_create, opus_multistream_decoder_destroy, OpusMSDecoder,
};

const RATE: u32 = 48_000;
/// The longest packet, 120 ms.
const LONGEST: usize = 5_760;

/// For each channel in WAVE order, its place in the order of Vorbis, which Opus follows.
const ORDERS: [&[usize]; 8] = [
    &[0],
    &[0, 1],
    &[0, 2, 1],
    &[0, 1, 2, 3],
    &[0, 2, 1, 3, 4],
    &[0, 2, 1, 5, 3, 4],
    &[0, 2, 1, 6, 5, 3, 4],
    &[0, 2, 1, 7, 5, 6, 3, 4],
];

/// How the streams of a packet make the channels.
struct Layout {
    streams: i32,
    coupled: i32,
    /// One entry per channel.
    mapping: Vec<u8>,
}

/// The decoder of libopus, here translated to Rust.
struct Inner(NonNull<OpusMSDecoder>);

// SAFETY: the decoder is plain memory of its own, and `Inner` is its only owner.
unsafe impl Send for Inner {}
unsafe impl Sync for Inner {}

impl Inner {
    fn new(layout: &Layout) -> Option<Self> {
        let (channels, mapping) = (layout.mapping.len() as i32, layout.mapping.as_ptr());
        let mut error = 0;
        // SAFETY: `mapping` holds one entry per channel; the other values are checked by the call.
        let decoder = unsafe {
            opus_multistream_decoder_create(RATE as i32, channels, layout.streams, layout.coupled, mapping, &mut error)
        };
        NonNull::new(decoder).filter(|_| error == 0).map(Self)
    }

    /// Decodes a packet to interleaved samples, and returns how many frames it held.
    fn decode(&mut self, packet: &[u8], samples: &mut [f32], channels: usize) -> Option<usize> {
        // SAFETY: the packet is read within its length, and `samples` has room for the frames announced.
        let frames = unsafe {
            opus_multistream_decode_float(
                self.0.as_ptr(),
                packet.as_ptr(),
                packet.len() as i32,
                samples.as_mut_ptr(),
                (samples.len() / channels) as i32,
                0,
            )
        };
        usize::try_from(frames).ok()
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // SAFETY: created in `new`, and not used after this.
        unsafe { opus_multistream_decoder_destroy(self.0.as_ptr()) }
    }
}

pub struct OpusReader {
    params: CodecParameters,
    layout: Layout,
    inner: Inner,
    order: &'static [usize],
    gain: f32,
    interleaved: Vec<f32>,
    buffer: AudioBuffer<f32>,
}

impl Decoder for OpusReader {
    fn try_new(params: &CodecParameters, _: &DecoderOptions) -> Result<Self> {
        // The identification header: RFC 7845, section 5.1.
        let head = params.extra_data.as_deref().filter(|head| head.len() >= 19 && head.starts_with(b"OpusHead"));
        let Some(head) = head else { return unsupported_error("opus: no header") };
        let channels = usize::from(head[9]);
        let Some(order) = channels.checked_sub(1).and_then(|index| ORDERS.get(index)).copied() else {
            return unsupported_error("opus: too many channels");
        };
        let gain = f32::from(i16::from_le_bytes([head[16], head[17]])) / 256.0;
        let (streams, coupled, mapping): (_, _, Vec<u8>) = if head[18] == 0 && channels <= 2 {
            (1, channels as i32 - 1, [0, 1][..channels.min(2)].to_vec())
        } else if head.len() >= 21 + channels {
            (i32::from(head[19]), i32::from(head[20]), head[21..21 + channels].to_vec())
        } else {
            return decode_error("opus: short header");
        };
        let layout = Layout { streams, coupled, mapping };
        let Some(inner) = Inner::new(&layout) else {
            return unsupported_error("opus: unknown channel mapping");
        };
        let Some(speakers) = params.channels.filter(|speakers| speakers.count() == channels) else {
            return unsupported_error("opus: unknown channels");
        };
        Ok(Self {
            params: params.clone(),
            layout,
            inner,
            order,
            gain: 10f32.powf(gain / 20.0),
            interleaved: vec![0.0; LONGEST * channels],
            buffer: AudioBuffer::new(LONGEST as u64, SignalSpec::new(RATE, speakers)),
        })
    }

    fn supported_codecs() -> &'static [CodecDescriptor] {
        &[support_codec!(CODEC_TYPE_OPUS, "opus", "Opus")]
    }

    fn reset(&mut self) {
        if let Some(inner) = Inner::new(&self.layout) {
            self.inner = inner;
        }
    }

    fn codec_params(&self) -> &CodecParameters {
        &self.params
    }

    fn decode(&mut self, packet: &Packet) -> Result<AudioBufferRef<'_>> {
        self.buffer.clear();
        let channels = self.order.len();
        let Some(frames) = self.inner.decode(packet.buf(), &mut self.interleaved, channels) else {
            return decode_error("opus: damaged packet");
        };
        self.buffer.render_reserved(Some(frames));
        for (channel, from) in self.order.iter().enumerate() {
            let samples = self.interleaved.iter().skip(*from).step_by(channels);
            self.buffer.chan_mut(channel).iter_mut().zip(samples).for_each(|(to, x)| *to = x * self.gain);
        }
        self.buffer.trim(packet.trim_start() as usize, packet.trim_end() as usize);
        Ok(self.buffer.as_audio_buffer_ref())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> AudioBufferRef<'_> {
        self.buffer.as_audio_buffer_ref()
    }
}
