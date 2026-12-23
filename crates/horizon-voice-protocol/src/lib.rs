//! Byte-level Plasmo Voice 2.2.x UDP framing.
//!
//! This crate intentionally contains no sockets, audio devices, or cryptography.
//! It implements the wire format only; transport and negotiated encryption live
//! in the native Horizon client.
use std::fmt;

pub const MAGIC: u32 = 0x4e90_04e9;
pub const MAX_AUDIO_FRAME: usize = 2048;
const HEADER_LEN: usize = 4 + 1 + 16 + 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PacketKind {
    Ping = 1,
    PlayerAudio = 2,
    SourceAudio = 3,
    SelfAudioInfo = 4,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub kind: PacketKind,
    /// UUID bytes in Java UUID wire order (most-significant long, then least-significant long).
    pub secret: [u8; 16],
    pub timestamp_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioFrame {
    pub sequence: i64,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoicePacket {
    PlayerAudio {
        frame: AudioFrame,
        activation_id: [u8; 16],
        distance: i16,
        stereo: bool,
    },
    SourceAudio {
        frame: AudioFrame,
        source_id: [u8; 16],
        source_state: u8,
        distance: i16,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Datagram {
    pub header: Header,
    pub packet: VoicePacket,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    Truncated,
    BadMagic,
    UnknownPacket(u8),
    WrongDirection(PacketKind),
    InvalidLength(usize),
    TrailingBytes(usize),
    SecretMismatch,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for DecodeError {}

fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], DecodeError> {
    if input.len() < N { return Err(DecodeError::Truncated); }
    let (head, tail) = input.split_at(N);
    *input = tail;
    Ok(head.try_into().expect("length checked"))
}
fn read_i16(input: &mut &[u8]) -> Result<i16, DecodeError> { Ok(i16::from_be_bytes(take(input)?)) }
fn read_i32(input: &mut &[u8]) -> Result<i32, DecodeError> { Ok(i32::from_be_bytes(take(input)?)) }
fn read_i64(input: &mut &[u8]) -> Result<i64, DecodeError> { Ok(i64::from_be_bytes(take(input)?)) }

impl Datagram {
    /// Encode a Plasmo Voice UDP audio datagram. The timestamp is supplied by the caller
    /// so tests and packet replay are deterministic.
    pub fn encode(&self) -> Result<Vec<u8>, DecodeError> {
        let (kind, frame, tail): (u8, &AudioFrame, Vec<u8>) = match &self.packet {
            VoicePacket::PlayerAudio { frame, activation_id, distance, stereo } => {
                let mut tail = Vec::with_capacity(19);
                tail.extend_from_slice(activation_id);
                tail.extend_from_slice(&distance.to_be_bytes());
                tail.push(u8::from(*stereo));
                (PacketKind::PlayerAudio as u8, frame, tail)
            }
            VoicePacket::SourceAudio { frame, source_id, source_state, distance } => {
                let mut tail = Vec::with_capacity(19);
                tail.extend_from_slice(source_id);
                tail.push(*source_state);
                tail.extend_from_slice(&distance.to_be_bytes());
                (PacketKind::SourceAudio as u8, frame, tail)
            }
        };
        if frame.data.is_empty() || frame.data.len() > MAX_AUDIO_FRAME {
            return Err(DecodeError::InvalidLength(frame.data.len()));
        }
        let mut out = Vec::with_capacity(HEADER_LEN + 12 + frame.data.len() + tail.len());
        out.extend_from_slice(&MAGIC.to_be_bytes());
        out.push(kind);
        out.extend_from_slice(&self.header.secret);
        out.extend_from_slice(&self.header.timestamp_ms.to_be_bytes());
        out.extend_from_slice(&frame.sequence.to_be_bytes());
        out.extend_from_slice(&(frame.data.len() as i32).to_be_bytes());
        out.extend_from_slice(&frame.data);
        out.extend_from_slice(&tail);
        Ok(out)
    }

    /// Decode an incoming datagram and require the expected per-connection secret.
    pub fn decode(input: &[u8], expected_secret: &[u8; 16]) -> Result<Self, DecodeError> {
        let mut rest = input;
        if u32::from_be_bytes(take(&mut rest)?) != MAGIC { return Err(DecodeError::BadMagic); }
        let kind_byte = take::<1>(&mut rest)?[0];
        let kind = match kind_byte {
            1 => PacketKind::Ping,
            2 => PacketKind::PlayerAudio,
            3 => PacketKind::SourceAudio,
            4 => PacketKind::SelfAudioInfo,
            other => return Err(DecodeError::UnknownPacket(other)),
        };
        let secret = take::<16>(&mut rest)?;
        if &secret != expected_secret { return Err(DecodeError::SecretMismatch); }
        let timestamp_ms = read_i64(&mut rest)?;
        if !matches!(kind, PacketKind::PlayerAudio | PacketKind::SourceAudio) {
            return Err(DecodeError::WrongDirection(kind));
        }
        let sequence = read_i64(&mut rest)?;
        let length = read_i32(&mut rest)?;
        if length <= 0 || length as usize > MAX_AUDIO_FRAME {
            return Err(DecodeError::InvalidLength(length.max(0) as usize));
        }
        if rest.len() < length as usize { return Err(DecodeError::Truncated); }
        let (audio, tail) = rest.split_at(length as usize);
        rest = tail;
        let frame = AudioFrame { sequence, data: audio.to_vec() };
        let packet = match kind {
            PacketKind::PlayerAudio => {
                let activation_id = take::<16>(&mut rest)?;
                let distance = read_i16(&mut rest)?;
                let stereo = match take::<1>(&mut rest)?[0] {
                    0 => false, 1 => true, _ => return Err(DecodeError::Truncated),
                };
                VoicePacket::PlayerAudio { frame, activation_id, distance, stereo }
            }
            PacketKind::SourceAudio => {
                let source_id = take::<16>(&mut rest)?;
                let source_state = take::<1>(&mut rest)?[0];
                let distance = read_i16(&mut rest)?;
                VoicePacket::SourceAudio { frame, source_id, source_state, distance }
            }
            _ => unreachable!(),
        };
        if !rest.is_empty() { return Err(DecodeError::TrailingBytes(rest.len())); }
        Ok(Self { header: Header { kind, secret, timestamp_ms }, packet })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret() -> [u8; 16] { [0x11; 16] }

    #[test]
    fn player_audio_round_trip_and_header_layout() {
        let packet = Datagram {
            header: Header { kind: PacketKind::PlayerAudio, secret: secret(), timestamp_ms: 0x0102_0304_0506_0708 },
            packet: VoicePacket::PlayerAudio {
                frame: AudioFrame { sequence: 7, data: vec![0xaa, 0xbb] },
                activation_id: [0x22; 16], distance: 48, stereo: false,
            },
        };
        let bytes = packet.encode().unwrap();
        assert_eq!(&bytes[..5], &[0x4e, 0x90, 0x04, 0xe9, 0x02]);
        assert_eq!(Datagram::decode(&bytes, &secret()).unwrap(), packet);
    }

    #[test]
    fn source_audio_round_trip() {
        let packet = Datagram {
            header: Header { kind: PacketKind::SourceAudio, secret: secret(), timestamp_ms: 123 },
            packet: VoicePacket::SourceAudio {
                frame: AudioFrame { sequence: 99, data: vec![1, 2, 3] },
                source_id: [0x33; 16], source_state: 2, distance: 32,
            },
        };
        assert_eq!(Datagram::decode(&packet.encode().unwrap(), &secret()).unwrap(), packet);
    }

    #[test]
    fn rejects_wrong_secret_bad_magic_and_trailing_data() {
        let packet = Datagram {
            header: Header { kind: PacketKind::PlayerAudio, secret: secret(), timestamp_ms: 1 },
            packet: VoicePacket::PlayerAudio {
                frame: AudioFrame { sequence: 1, data: vec![9] },
                activation_id: [0; 16], distance: 1, stereo: false,
            },
        };
        let mut bytes = packet.encode().unwrap();
        assert_eq!(Datagram::decode(&bytes, &[0; 16]), Err(DecodeError::SecretMismatch));
        bytes[0] ^= 0xff;
        assert_eq!(Datagram::decode(&bytes, &secret()), Err(DecodeError::BadMagic));
        let mut bytes = packet.encode().unwrap();
        bytes.push(0);
        assert_eq!(Datagram::decode(&bytes, &secret()), Err(DecodeError::TrailingBytes(1)));
    }

    #[test]
    fn rejects_empty_or_oversized_audio() {
        let packet = Datagram {
            header: Header { kind: PacketKind::PlayerAudio, secret: secret(), timestamp_ms: 1 },
            packet: VoicePacket::PlayerAudio {
                frame: AudioFrame { sequence: 1, data: vec![] },
                activation_id: [0; 16], distance: 1, stereo: false,
            },
        };
        assert_eq!(packet.encode(), Err(DecodeError::InvalidLength(0)));
    }
}
