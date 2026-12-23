//! Opus framing and bounded playout buffering for native voice sessions.
//!
//! The wire codec is 48 kHz Opus in 20 ms frames. This crate deliberately
//! does not own microphone or speaker devices; the platform audio layer feeds
//! PCM into VoiceEncoder and consumes decoded PCM from VoiceDecoder.

use std::collections::BTreeMap;

use opus_rs::{Application, OpusDecoder, OpusEncoder};

/// Plasmo Voice's standard audio sample rate.
pub const SAMPLE_RATE: u32 = 48_000;
/// Plasmo Voice sends 20 ms frames.
pub const FRAME_DURATION_MS: u32 = 20;
/// Samples per channel in one 20 ms frame at 48 kHz.
pub const FRAME_SAMPLES: usize = (SAMPLE_RATE / 1000 * FRAME_DURATION_MS) as usize;
/// Largest encrypted or unencrypted Opus frame accepted by the surrounding protocol.
pub const MAX_FRAME_BYTES: usize = 2048;
/// The channel counts supported by the native voice path.
pub const MIN_CHANNELS: u8 = 1;
pub const MAX_CHANNELS: u8 = 2;

/// Errors from frame validation or the Opus codec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioError {
    InvalidChannels(u8),
    InvalidSampleRate(u32),
    InvalidPcmLength { expected: usize, actual: usize },
    EncodedFrameTooLarge(usize),
    Codec(String),
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidChannels(channels) => {
                write!(f, "unsupported voice channel count: {channels}")
            }
            Self::InvalidSampleRate(rate) => {
                write!(f, "unsupported microphone sample rate: {rate} Hz")
            }
            Self::InvalidPcmLength { expected, actual } => {
                write!(
                    f,
                    "invalid 20 ms PCM frame: expected {expected} samples, got {actual}"
                )
            }
            Self::EncodedFrameTooLarge(length) => {
                write!(
                    f,
                    "encoded voice frame exceeds {MAX_FRAME_BYTES} bytes: {length}"
                )
            }
            Self::Codec(error) => write!(f, "Opus codec: {error}"),
        }
    }
}

impl std::error::Error for AudioError {}

fn validate_channels(channels: u8) -> Result<usize, AudioError> {
    if !(MIN_CHANNELS..=MAX_CHANNELS).contains(&channels) {
        return Err(AudioError::InvalidChannels(channels));
    }
    Ok(usize::from(channels))
}

/// Stateful 48 kHz Opus VOIP encoder. Pass exactly 960 samples per channel
/// for every call; mono input has 960 samples and stereo has 1,920 interleaved
/// samples.
pub struct VoiceEncoder {
    encoder: OpusEncoder,
    channels: usize,
}

impl VoiceEncoder {
    pub fn new(channels: u8) -> Result<Self, AudioError> {
        let channels = validate_channels(channels)?;
        let mut encoder = OpusEncoder::new(SAMPLE_RATE as i32, channels, Application::Voip)
            .map_err(|error| AudioError::Codec(error.to_owned()))?;
        // opus-rs mirrors libopus control values as public fields.
        // A moderate VOIP bitrate; the negotiated codec profile can refine it later.
        encoder.bitrate_bps = if channels == 1 { 32_000 } else { 64_000 };
        encoder.complexity = 5;
        Ok(Self { encoder, channels })
    }

    pub fn channels(&self) -> u8 {
        self.channels as u8
    }

    /// Encode one interleaved signed-16-bit PCM frame into an owned Opus packet.
    pub fn encode_20ms(&mut self, pcm: &[i16]) -> Result<Vec<u8>, AudioError> {
        let expected = FRAME_SAMPLES * self.channels;
        if pcm.len() != expected {
            return Err(AudioError::InvalidPcmLength {
                expected,
                actual: pcm.len(),
            });
        }
        let mut packet = vec![0u8; MAX_FRAME_BYTES];
        let written = self
            .encoder
            .encode_i16(pcm, FRAME_SAMPLES, &mut packet)
            .map_err(|error| AudioError::Codec(error.to_owned()))?;
        if written == 0 || written > MAX_FRAME_BYTES {
            return Err(AudioError::EncodedFrameTooLarge(written));
        }
        packet.truncate(written);
        Ok(packet)
    }
}

/// Stateful Opus VOIP decoder. Its output is interleaved normalized f32 PCM.
pub struct VoiceDecoder {
    decoder: OpusDecoder,
    channels: usize,
}

impl VoiceDecoder {
    pub fn new(channels: u8) -> Result<Self, AudioError> {
        let channels = validate_channels(channels)?;
        let decoder = OpusDecoder::new(SAMPLE_RATE as i32, channels)
            .map_err(|error| AudioError::Codec(error.to_owned()))?;
        Ok(Self { decoder, channels })
    }

    pub fn channels(&self) -> u8 {
        self.channels as u8
    }

    /// Decode one Opus frame. Pass None for a missing frame to invoke Opus PLC.
    /// The output always reserves one 20 ms frame of interleaved samples.
    pub fn decode_20ms(&mut self, packet: Option<&[u8]>) -> Result<Vec<f32>, AudioError> {
        let input = packet.unwrap_or(&[]);
        if input.len() > MAX_FRAME_BYTES {
            return Err(AudioError::EncodedFrameTooLarge(input.len()));
        }
        let mut pcm = vec![0.0f32; FRAME_SAMPLES * self.channels];
        let decoded = self
            .decoder
            .decode(input, FRAME_SAMPLES, &mut pcm)
            .map_err(|error| AudioError::Codec(error.to_owned()))?;
        let decoded_samples = decoded
            .checked_mul(self.channels)
            .ok_or_else(|| AudioError::Codec("decoded sample count overflow".into()))?;
        if decoded_samples > pcm.len() {
            return Err(AudioError::Codec(
                "decoder returned an invalid sample count".into(),
            ));
        }
        pcm.truncate(decoded_samples);
        Ok(pcm)
    }
}

/// Stateful linear PCM resampler feeding Opus's fixed 48 kHz clock.
pub struct PcmResampler {
    input_rate: u32,
    channels: usize,
    phase: f64,
    pending: Vec<f32>,
}

impl PcmResampler {
    pub fn new(input_rate: u32, channels: u8) -> Result<Self, AudioError> {
        let channels = validate_channels(channels)?;
        if !(8_000..=192_000).contains(&input_rate) {
            return Err(AudioError::InvalidSampleRate(input_rate));
        }
        Ok(Self {
            input_rate,
            channels,
            phase: 0.0,
            pending: Vec::new(),
        })
    }

    /// Convert interleaved input PCM to interleaved 48 kHz PCM, preserving
    /// mono/stereo layout. One input sample of look-ahead is retained for
    /// linear interpolation across callback boundaries.
    pub fn process(&mut self, input: &[f32]) -> Result<Vec<f32>, AudioError> {
        if input.len() % self.channels != 0 {
            return Err(AudioError::InvalidPcmLength {
                expected: input.len() + (self.channels - input.len() % self.channels),
                actual: input.len(),
            });
        }
        if input.iter().any(|sample| !sample.is_finite()) {
            return Err(AudioError::Codec("non-finite microphone sample".into()));
        }
        self.pending.extend_from_slice(input);
        let frames = self.pending.len() / self.channels;
        if frames < 2 {
            return Ok(Vec::new());
        }

        let step = f64::from(self.input_rate) / f64::from(SAMPLE_RATE);
        let estimated = ((frames as f64 - self.phase) / step).ceil() as usize;
        let mut output = Vec::with_capacity(estimated * self.channels);
        while self.phase < frames as f64 {
            let index = self.phase.floor() as usize;
            let next_index = (index + 1).min(frames - 1);
            let fraction = (self.phase - index as f64) as f32;
            for channel in 0..self.channels {
                let first = self.pending[index * self.channels + channel];
                let next = self.pending[next_index * self.channels + channel];
                output.push(first * (1.0 - fraction) + next * fraction);
            }
            self.phase += step;
        }

        let consumed = (self.phase.floor() as usize).min(frames);
        if consumed > 0 {
            self.pending.drain(..consumed * self.channels);
            self.phase -= consumed as f64;
        }
        Ok(output)
    }

    pub fn channels(&self) -> u8 {
        self.channels as u8
    }

    pub fn input_rate(&self) -> u32 {
        self.input_rate
    }
}

/// Capture-side frame assembler: resample device PCM, convert to signed 16-bit,
/// and encode complete 20 ms Opus packets.
pub struct VoiceCaptureEncoder {
    resampler: PcmResampler,
    encoder: VoiceEncoder,
    input_channels: usize,
    channels: usize,
    pending: Vec<i16>,
}

impl VoiceCaptureEncoder {
    /// Preserve the input device's channel count in the encoded Opus stream.
    pub fn new(input_rate: u32, channels: u8) -> Result<Self, AudioError> {
        Self::new_with_channels(input_rate, channels, channels)
    }

    /// Build a capture encoder that can downmix stereo devices to mono when the
    /// server's selected activation does not support stereo transmission.
    pub fn new_with_channels(
        input_rate: u32,
        input_channels: u8,
        output_channels: u8,
    ) -> Result<Self, AudioError> {
        let input_channels = validate_channels(input_channels)?;
        let channels = validate_channels(output_channels)?;
        Ok(Self {
            resampler: PcmResampler::new(input_rate, input_channels as u8)?,
            encoder: VoiceEncoder::new(channels as u8)?,
            input_channels,
            channels,
            pending: Vec::new(),
        })
    }

    /// Feed arbitrary input callback chunks. Returns zero or more complete
    /// encrypted-ready Opus payloads; packet encryption is applied by the UDP layer.
    pub fn encode_ready_frames(&mut self, input: &[f32]) -> Result<Vec<Vec<u8>>, AudioError> {
        let resampled = self.resampler.process(input)?;
        let adapted = match (self.input_channels, self.channels) {
            (2, 1) => resampled
                .chunks_exact(2)
                .map(|pair| (pair[0] + pair[1]) * 0.5)
                .collect::<Vec<_>>(),
            (1, 2) => resampled
                .into_iter()
                .flat_map(|sample| [sample, sample])
                .collect::<Vec<_>>(),
            _ => resampled,
        };
        self.pending.extend(adapted.into_iter().map(|sample| {
            let sample = sample.clamp(-1.0, 1.0);
            if sample <= -1.0 {
                i16::MIN
            } else {
                (sample * f32::from(i16::MAX)).round() as i16
            }
        }));

        let frame_len = FRAME_SAMPLES * self.channels;
        let mut frames = Vec::new();
        while self.pending.len() >= frame_len {
            let frame = self.pending.drain(..frame_len).collect::<Vec<_>>();
            frames.push(self.encoder.encode_20ms(&frame)?);
        }
        // Keep the frame assembler bounded if the network/game thread stalls.
        const MAX_PENDING_FRAMES: usize = 8;
        if self.pending.len() > frame_len * MAX_PENDING_FRAMES {
            let keep = frame_len * 2;
            let discard = self.pending.len() - keep;
            self.pending.drain(..discard);
        }
        Ok(frames)
    }

    pub fn channels(&self) -> u8 {
        self.channels as u8
    }
}

/// Result of requesting the next 20 ms playout slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayoutFrame {
    /// Not enough packets have arrived to start playout, or the queue is empty
    /// before its initial prebuffer has filled.
    Waiting,
    /// The next in-order encoded Opus frame.
    Packet(Vec<u8>),
    /// The next sequence number did not arrive; the caller should invoke Opus PLC.
    Lost,
}

/// Result of inserting a frame into a jitter buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertResult {
    Inserted,
    Duplicate,
    Late,
    Full,
    TooFarAhead,
}

/// Bounded, sequence-aware jitter buffer for one remote voice source.
///
/// Playout starts after prebuffer_frames distinct packets have accumulated.
/// Once started, each call to pop_next advances exactly one 20 ms slot;
/// a missing sequence yields Lost, allowing the decoder to run PLC.
pub struct JitterBuffer {
    frames: BTreeMap<i64, Vec<u8>>,
    next_sequence: Option<i64>,
    prebuffer_frames: usize,
    capacity: usize,
}

impl Default for JitterBuffer {
    fn default() -> Self {
        Self::new(3, 32)
    }
}

impl JitterBuffer {
    /// Create a jitter buffer with a startup prebuffer and a hard packet cap.
    /// The prebuffer is clamped to 1..=capacity; capacity is clamped to at least 1.
    pub fn new(prebuffer_frames: usize, capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            frames: BTreeMap::new(),
            next_sequence: None,
            prebuffer_frames: prebuffer_frames.clamp(1, capacity),
            capacity,
        }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn is_playing(&self) -> bool {
        self.next_sequence.is_some()
    }

    /// Sequence number that the next playout slot will consume.
    pub fn next_sequence(&self) -> Option<i64> {
        self.next_sequence
    }

    /// Insert an encoded frame. Old, duplicate and unbounded-future packets
    /// are discarded without allocating unbounded queue memory.
    pub fn insert(&mut self, sequence: i64, packet: Vec<u8>) -> InsertResult {
        if packet.is_empty() || packet.len() > MAX_FRAME_BYTES {
            return InsertResult::TooFarAhead;
        }
        if let Some(next) = self.next_sequence {
            if sequence < next {
                return InsertResult::Late;
            }
            let distance = i128::from(sequence) - i128::from(next);
            if distance >= self.capacity as i128 {
                return InsertResult::TooFarAhead;
            }
        }
        if self.frames.contains_key(&sequence) {
            return InsertResult::Duplicate;
        }
        if self.frames.len() >= self.capacity {
            return InsertResult::Full;
        }
        self.frames.insert(sequence, packet);
        InsertResult::Inserted
    }

    /// Pop one 20 ms playout slot.
    pub fn pop_next(&mut self) -> PlayoutFrame {
        let next = match self.next_sequence {
            Some(next) => next,
            None => {
                if self.frames.len() < self.prebuffer_frames {
                    return PlayoutFrame::Waiting;
                }
                let Some(first) = self.frames.keys().next().copied() else {
                    return PlayoutFrame::Waiting;
                };
                self.next_sequence = Some(first);
                first
            }
        };

        self.next_sequence = Some(next.saturating_add(1));
        match self.frames.remove(&next) {
            Some(packet) => PlayoutFrame::Packet(packet),
            None => PlayoutFrame::Lost,
        }
    }

    /// Drop queued packets and restart prebuffering (e.g. after source recreation).
    pub fn reset(&mut self) {
        self.frames.clear();
        self.next_sequence = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm_frame(channels: usize) -> Vec<i16> {
        (0..FRAME_SAMPLES * channels)
            .map(|index| {
                let phase = (index / channels) as f32 / SAMPLE_RATE as f32;
                (phase * std::f32::consts::TAU * 440.0)
                    .sin()
                    .mul_add(12_000.0, 0.0) as i16
            })
            .collect()
    }

    #[test]
    fn encodes_and_decodes_mono_and_stereo_twenty_ms_frames() {
        for channels in [1u8, 2] {
            let pcm = pcm_frame(usize::from(channels));
            let mut encoder = VoiceEncoder::new(channels).unwrap();
            let packet = encoder.encode_20ms(&pcm).unwrap();
            assert!(!packet.is_empty());
            assert!(packet.len() <= MAX_FRAME_BYTES);

            let mut decoder = VoiceDecoder::new(channels).unwrap();
            let decoded = decoder.decode_20ms(Some(&packet)).unwrap();
            assert_eq!(decoded.len(), FRAME_SAMPLES * usize::from(channels));
            assert!(decoded.iter().all(|sample| sample.is_finite()));
        }
    }

    #[test]
    fn rejects_invalid_channel_counts_and_frame_lengths() {
        assert!(matches!(
            VoiceEncoder::new(0),
            Err(AudioError::InvalidChannels(0))
        ));
        assert!(matches!(
            VoiceDecoder::new(3),
            Err(AudioError::InvalidChannels(3))
        ));
        let mut encoder = VoiceEncoder::new(1).unwrap();
        assert_eq!(
            encoder.encode_20ms(&[0; FRAME_SAMPLES - 1]),
            Err(AudioError::InvalidPcmLength {
                expected: FRAME_SAMPLES,
                actual: FRAME_SAMPLES - 1,
            })
        );
    }

    #[test]
    fn resamples_44100_hz_mono_into_complete_20ms_opus_frames() {
        let mut capture = VoiceCaptureEncoder::new(44_100, 1).unwrap();
        let tone = |frames: usize| {
            (0..frames)
                .map(|index| {
                    let t = index as f32 / 44_100.0;
                    (std::f32::consts::TAU * 440.0 * t).sin() * 0.5
                })
                .collect::<Vec<_>>()
        };
        let mut encoded = capture.encode_ready_frames(&tone(882)).unwrap();
        assert_eq!(encoded.len(), 1);
        encoded.extend(capture.encode_ready_frames(&tone(882)).unwrap());
        assert_eq!(encoded.len(), 2);
        assert!(
            encoded
                .iter()
                .all(|packet| !packet.is_empty() && packet.len() <= MAX_FRAME_BYTES)
        );
    }

    #[test]
    fn resamples_stereo_and_rejects_bad_input() {
        let mut resampler = PcmResampler::new(48_000, 2).unwrap();
        let input = (0..961).flat_map(|_| [0.25f32, -0.25]).collect::<Vec<_>>();
        let output = resampler.process(&input).unwrap();
        assert_eq!(output.len() % 2, 0);
        assert!(output.len() >= 1_900);
        assert!(PcmResampler::new(4_000, 1).is_err());
        assert!(resampler.process(&[0.0]).is_err());
    }

    #[test]
    fn capture_encoder_downmixes_when_server_activation_is_mono_only() {
        let mut capture = VoiceCaptureEncoder::new_with_channels(48_000, 2, 1).unwrap();
        let stereo = (0..FRAME_SAMPLES)
            .flat_map(|_| [0.5f32, -0.5f32])
            .collect::<Vec<_>>();
        let packets = capture.encode_ready_frames(&stereo).unwrap();
        assert_eq!(capture.channels(), 1);
        assert_eq!(packets.len(), 1);
        let mut decoder = VoiceDecoder::new(1).unwrap();
        assert_eq!(
            decoder.decode_20ms(Some(&packets[0])).unwrap().len(),
            FRAME_SAMPLES
        );
    }

    #[test]
    fn capture_encoder_can_duplicate_mono_for_stereo_activation() {
        let mut capture = VoiceCaptureEncoder::new_with_channels(48_000, 1, 2).unwrap();
        let mono = vec![0.25f32; FRAME_SAMPLES];
        let packets = capture.encode_ready_frames(&mono).unwrap();
        assert_eq!(capture.channels(), 2);
        assert_eq!(packets.len(), 1);
        let mut decoder = VoiceDecoder::new(2).unwrap();
        assert_eq!(
            decoder.decode_20ms(Some(&packets[0])).unwrap().len(),
            FRAME_SAMPLES * 2
        );
    }

    #[test]
    fn decoder_uses_packet_loss_concealment_for_missing_frames() {
        let mut decoder = VoiceDecoder::new(1).unwrap();
        let recovered = decoder.decode_20ms(None).unwrap();
        assert_eq!(recovered.len(), FRAME_SAMPLES);
        assert!(recovered.iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn jitter_buffer_reorders_packets_and_waits_for_prebuffer() {
        let mut buffer = JitterBuffer::new(3, 8);
        assert_eq!(buffer.insert(10, vec![10]), InsertResult::Inserted);
        assert_eq!(buffer.insert(12, vec![12]), InsertResult::Inserted);
        assert_eq!(buffer.pop_next(), PlayoutFrame::Waiting);
        assert_eq!(buffer.insert(11, vec![11]), InsertResult::Inserted);
        assert_eq!(buffer.pop_next(), PlayoutFrame::Packet(vec![10]));
        assert_eq!(buffer.pop_next(), PlayoutFrame::Packet(vec![11]));
        assert_eq!(buffer.pop_next(), PlayoutFrame::Packet(vec![12]));
    }

    #[test]
    fn jitter_buffer_reports_loss_and_rejects_late_duplicate_and_far_packets() {
        let mut buffer = JitterBuffer::new(2, 8);
        assert_eq!(buffer.insert(20, vec![20]), InsertResult::Inserted);
        assert_eq!(buffer.insert(21, vec![21]), InsertResult::Inserted);
        assert_eq!(buffer.insert(21, vec![0]), InsertResult::Duplicate);
        assert_eq!(buffer.pop_next(), PlayoutFrame::Packet(vec![20]));
        assert_eq!(buffer.insert(20, vec![0]), InsertResult::Late);
        assert_eq!(buffer.insert(30, vec![30]), InsertResult::TooFarAhead);
        assert_eq!(buffer.pop_next(), PlayoutFrame::Packet(vec![21]));
        assert_eq!(buffer.pop_next(), PlayoutFrame::Lost);
    }

    #[test]
    fn jitter_buffer_has_a_hard_capacity_and_can_reset() {
        let mut buffer = JitterBuffer::new(2, 2);
        assert_eq!(buffer.insert(1, vec![1]), InsertResult::Inserted);
        assert_eq!(buffer.insert(2, vec![2]), InsertResult::Inserted);
        assert_eq!(buffer.insert(3, vec![3]), InsertResult::Full);
        assert_eq!(buffer.pop_next(), PlayoutFrame::Packet(vec![1]));
        buffer.reset();
        assert!(!buffer.is_playing());
        assert_eq!(buffer.len(), 0);
        assert_eq!(buffer.pop_next(), PlayoutFrame::Waiting);
    }
}
