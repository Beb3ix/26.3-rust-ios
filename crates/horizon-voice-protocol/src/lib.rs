//! Byte-level Plasmo Voice 2.2.x UDP framing.
//!
//! Plasmo Voice 2.2.x wire format, UDP transport and negotiated audio encryption.
//! Audio capture, Opus encoding/decoding and playback remain in the native client.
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
    Ping {
        time_ms: i64,
        server: Option<(String, u16)>,
    },
    SelfAudioInfo {
        source_id: [u8; 16],
        sequence: i64,
        data: Option<Vec<u8>>,
        distance: i16,
    },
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
    InvalidUtf,
    InvalidPort(u32),
    InvalidBoolean(u8),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for DecodeError {}

fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], DecodeError> {
    if input.len() < N {
        return Err(DecodeError::Truncated);
    }
    let (head, tail) = input.split_at(N);
    *input = tail;
    Ok(head.try_into().expect("length checked"))
}
fn read_i16(input: &mut &[u8]) -> Result<i16, DecodeError> {
    Ok(i16::from_be_bytes(take(input)?))
}
fn read_i32(input: &mut &[u8]) -> Result<i32, DecodeError> {
    Ok(i32::from_be_bytes(take(input)?))
}
fn read_i64(input: &mut &[u8]) -> Result<i64, DecodeError> {
    Ok(i64::from_be_bytes(take(input)?))
}

impl Datagram {
    /// Encode a Plasmo Voice UDP audio datagram. The timestamp is supplied by the caller
    /// so tests and packet replay are deterministic.
    pub fn encode(&self) -> Result<Vec<u8>, DecodeError> {
        if let VoicePacket::SelfAudioInfo {
            source_id,
            sequence,
            data,
            distance,
        } = &self.packet
        {
            let mut out = Vec::with_capacity(HEADER_LEN + 27 + data.as_ref().map_or(0, Vec::len));
            out.extend_from_slice(&MAGIC.to_be_bytes());
            out.push(PacketKind::SelfAudioInfo as u8);
            out.extend_from_slice(&self.header.secret);
            out.extend_from_slice(&self.header.timestamp_ms.to_be_bytes());
            out.extend_from_slice(source_id);
            out.extend_from_slice(&sequence.to_be_bytes());
            out.push(u8::from(data.is_some()));
            if let Some(data) = data {
                if data.is_empty() || data.len() > MAX_AUDIO_FRAME {
                    return Err(DecodeError::InvalidLength(data.len()));
                }
                out.extend_from_slice(&(data.len() as i32).to_be_bytes());
                out.extend_from_slice(data);
            }
            out.extend_from_slice(&distance.to_be_bytes());
            return Ok(out);
        }

        if let VoicePacket::Ping { time_ms, server } = &self.packet {
            let mut out = Vec::with_capacity(
                HEADER_LEN + 10 + server.as_ref().map_or(0, |(host, _)| host.len() + 4),
            );
            out.extend_from_slice(&MAGIC.to_be_bytes());
            out.push(PacketKind::Ping as u8);
            out.extend_from_slice(&self.header.secret);
            out.extend_from_slice(&self.header.timestamp_ms.to_be_bytes());
            out.extend_from_slice(&time_ms.to_be_bytes());
            if let Some((host, port)) = server {
                if host.len() > 255 || host.chars().any(|ch| !ch.is_ascii()) {
                    return Err(DecodeError::InvalidUtf);
                }
                out.extend_from_slice(&(host.len() as u16).to_be_bytes());
                out.extend_from_slice(host.as_bytes());
                out.extend_from_slice(&port.to_be_bytes());
            }
            return Ok(out);
        }

        let (kind, frame, tail): (u8, &AudioFrame, Vec<u8>) = match &self.packet {
            VoicePacket::Ping { .. } | VoicePacket::SelfAudioInfo { .. } => unreachable!(),
            VoicePacket::PlayerAudio {
                frame,
                activation_id,
                distance,
                stereo,
            } => {
                let mut tail = Vec::with_capacity(19);
                tail.extend_from_slice(activation_id);
                tail.extend_from_slice(&distance.to_be_bytes());
                tail.push(u8::from(*stereo));
                (PacketKind::PlayerAudio as u8, frame, tail)
            }
            VoicePacket::SourceAudio {
                frame,
                source_id,
                source_state,
                distance,
            } => {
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
        if u32::from_be_bytes(take(&mut rest)?) != MAGIC {
            return Err(DecodeError::BadMagic);
        }
        let kind_byte = take::<1>(&mut rest)?[0];
        let kind = match kind_byte {
            1 => PacketKind::Ping,
            2 => PacketKind::PlayerAudio,
            3 => PacketKind::SourceAudio,
            4 => PacketKind::SelfAudioInfo,
            other => return Err(DecodeError::UnknownPacket(other)),
        };
        let secret = take::<16>(&mut rest)?;
        if &secret != expected_secret {
            return Err(DecodeError::SecretMismatch);
        }
        let timestamp_ms = read_i64(&mut rest)?;
        if kind == PacketKind::SelfAudioInfo {
            let source_id = take::<16>(&mut rest)?;
            let sequence = read_i64(&mut rest)?;
            let has_data = match take::<1>(&mut rest)?[0] {
                0 => false,
                1 => true,
                value => return Err(DecodeError::InvalidBoolean(value)),
            };
            let data = if has_data {
                let length = read_i32(&mut rest)?;
                if length <= 0 || length as usize > MAX_AUDIO_FRAME {
                    return Err(DecodeError::InvalidLength(length.max(0) as usize));
                }
                Some(take_slice(&mut rest, length as usize)?.to_vec())
            } else {
                None
            };
            let distance = read_i16(&mut rest)?;
            if !rest.is_empty() {
                return Err(DecodeError::TrailingBytes(rest.len()));
            }
            return Ok(Self {
                header: Header {
                    kind,
                    secret,
                    timestamp_ms,
                },
                packet: VoicePacket::SelfAudioInfo {
                    source_id,
                    sequence,
                    data,
                    distance,
                },
            });
        }
        if kind == PacketKind::Ping {
            let time_ms = read_i64(&mut rest)?;
            let server = if rest.is_empty() {
                None
            } else {
                let host_len = u16::from_be_bytes(take(&mut rest)?) as usize;
                if host_len > 255 || rest.len() < host_len {
                    return Err(DecodeError::Truncated);
                }
                let host_bytes = &rest[..host_len];
                if !host_bytes.is_ascii() {
                    return Err(DecodeError::InvalidUtf);
                }
                let host = std::str::from_utf8(host_bytes)
                    .map_err(|_| DecodeError::InvalidUtf)?
                    .to_owned();
                rest = &rest[host_len..];
                let port = u16::from_be_bytes(take(&mut rest)?);
                if port == 0 {
                    return Err(DecodeError::InvalidPort(0));
                }
                Some((host, port))
            };
            if !rest.is_empty() {
                return Err(DecodeError::TrailingBytes(rest.len()));
            }
            return Ok(Self {
                header: Header {
                    kind,
                    secret,
                    timestamp_ms,
                },
                packet: VoicePacket::Ping { time_ms, server },
            });
        }
        if !matches!(kind, PacketKind::PlayerAudio | PacketKind::SourceAudio) {
            return Err(DecodeError::WrongDirection(kind));
        }
        let sequence = read_i64(&mut rest)?;
        let length = read_i32(&mut rest)?;
        if length <= 0 || length as usize > MAX_AUDIO_FRAME {
            return Err(DecodeError::InvalidLength(length.max(0) as usize));
        }
        if rest.len() < length as usize {
            return Err(DecodeError::Truncated);
        }
        let (audio, tail) = rest.split_at(length as usize);
        rest = tail;
        let frame = AudioFrame {
            sequence,
            data: audio.to_vec(),
        };
        let packet = match kind {
            PacketKind::Ping => unreachable!(),
            PacketKind::PlayerAudio => {
                let activation_id = take::<16>(&mut rest)?;
                let distance = read_i16(&mut rest)?;
                let stereo = match take::<1>(&mut rest)?[0] {
                    0 => false,
                    1 => true,
                    value => return Err(DecodeError::InvalidBoolean(value)),
                };
                VoicePacket::PlayerAudio {
                    frame,
                    activation_id,
                    distance,
                    stereo,
                }
            }
            PacketKind::SourceAudio => {
                let source_id = take::<16>(&mut rest)?;
                let source_state = take::<1>(&mut rest)?[0];
                let distance = read_i16(&mut rest)?;
                VoicePacket::SourceAudio {
                    frame,
                    source_id,
                    source_state,
                    distance,
                }
            }
            _ => unreachable!(),
        };
        if !rest.is_empty() {
            return Err(DecodeError::TrailingBytes(rest.len()));
        }
        Ok(Self {
            header: Header {
                kind,
                secret,
                timestamp_ms,
            },
            packet,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret() -> [u8; 16] {
        [0x11; 16]
    }

    #[test]
    fn ping_packet_round_trips_with_and_without_peer_announcement() {
        for server in [None, Some(("127.0.0.1".to_owned(), 25565))] {
            let packet = Datagram {
                header: Header {
                    kind: PacketKind::Ping,
                    secret: secret(),
                    timestamp_ms: 1234,
                },
                packet: VoicePacket::Ping {
                    time_ms: 5678,
                    server: server.clone(),
                },
            };
            let encoded = packet.encode().unwrap();
            assert_eq!(encoded[4], PacketKind::Ping as u8);
            assert_eq!(Datagram::decode(&encoded, &secret()).unwrap(), packet);
        }
    }

    #[test]
    fn self_audio_info_round_trips_optional_data_and_sequence() {
        for data in [None, Some(vec![0xaa, 0xbb, 0xcc])] {
            let packet = Datagram {
                header: Header {
                    kind: PacketKind::SelfAudioInfo,
                    secret: secret(),
                    timestamp_ms: 123,
                },
                packet: VoicePacket::SelfAudioInfo {
                    source_id: [0x44; 16],
                    sequence: 987,
                    data: data.clone(),
                    distance: 64,
                },
            };
            let encoded = packet.encode().unwrap();
            assert_eq!(encoded[4], PacketKind::SelfAudioInfo as u8);
            assert_eq!(Datagram::decode(&encoded, &secret()).unwrap(), packet);
        }
    }

    #[test]
    fn player_audio_round_trip_and_header_layout() {
        let packet = Datagram {
            header: Header {
                kind: PacketKind::PlayerAudio,
                secret: secret(),
                timestamp_ms: 0x0102_0304_0506_0708,
            },
            packet: VoicePacket::PlayerAudio {
                frame: AudioFrame {
                    sequence: 7,
                    data: vec![0xaa, 0xbb],
                },
                activation_id: [0x22; 16],
                distance: 48,
                stereo: false,
            },
        };
        let bytes = packet.encode().unwrap();
        assert_eq!(&bytes[..5], &[0x4e, 0x90, 0x04, 0xe9, 0x02]);
        assert_eq!(Datagram::decode(&bytes, &secret()).unwrap(), packet);
    }

    #[test]
    fn source_audio_round_trip() {
        let packet = Datagram {
            header: Header {
                kind: PacketKind::SourceAudio,
                secret: secret(),
                timestamp_ms: 123,
            },
            packet: VoicePacket::SourceAudio {
                frame: AudioFrame {
                    sequence: 99,
                    data: vec![1, 2, 3],
                },
                source_id: [0x33; 16],
                source_state: 2,
                distance: 32,
            },
        };
        assert_eq!(
            Datagram::decode(&packet.encode().unwrap(), &secret()).unwrap(),
            packet
        );
    }

    #[test]
    fn rejects_wrong_secret_bad_magic_and_trailing_data() {
        let packet = Datagram {
            header: Header {
                kind: PacketKind::PlayerAudio,
                secret: secret(),
                timestamp_ms: 1,
            },
            packet: VoicePacket::PlayerAudio {
                frame: AudioFrame {
                    sequence: 1,
                    data: vec![9],
                },
                activation_id: [0; 16],
                distance: 1,
                stereo: false,
            },
        };
        let mut bytes = packet.encode().unwrap();
        assert_eq!(
            Datagram::decode(&bytes, &[0; 16]),
            Err(DecodeError::SecretMismatch)
        );
        bytes[0] ^= 0xff;
        assert_eq!(
            Datagram::decode(&bytes, &secret()),
            Err(DecodeError::BadMagic)
        );
        let mut bytes = packet.encode().unwrap();
        bytes.push(0);
        assert_eq!(
            Datagram::decode(&bytes, &secret()),
            Err(DecodeError::TrailingBytes(1))
        );
    }

    #[test]
    fn rejects_empty_or_oversized_audio() {
        let packet = Datagram {
            header: Header {
                kind: PacketKind::PlayerAudio,
                secret: secret(),
                timestamp_ms: 1,
            },
            packet: VoicePacket::PlayerAudio {
                frame: AudioFrame {
                    sequence: 1,
                    data: vec![],
                },
                activation_id: [0; 16],
                distance: 1,
                stereo: false,
            },
        };
        assert_eq!(packet.encode(), Err(DecodeError::InvalidLength(0)));
    }
}

/// Plasmo Voice's Minecraft custom-payload control channel.
pub const CONTROL_CHANNEL: &str = "plasmo:voice/v2";

/// Packet IDs from Plasmo Voice 2.2.1's PacketTcpCodec registry.
/// IDs are global across both directions; do not renumber by direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ControlKind {
    Connection = 1,                 // clientbound
    PlayerInfoRequest = 2,          // clientbound
    Config = 3,                     // clientbound
    ConfigPlayerInfo = 4,           // clientbound
    LanguageRequest = 5,            // serverbound
    Language = 6,                   // clientbound
    PlayerList = 7,                 // clientbound
    PlayerInfoUpdate = 8,           // clientbound
    PlayerDisconnect = 9,           // clientbound
    PlayerInfo = 10,                // serverbound
    PlayerState = 11,               // serverbound
    PlayerAudioEnd = 12,            // serverbound
    PlayerActivationDistances = 13, // serverbound
    DistanceVisualize = 14,         // clientbound
    SourceInfoRequest = 15,         // serverbound
    SourceInfo = 16,                // clientbound
    SelfSourceInfo = 17,            // clientbound
    SourceAudioEnd = 18,            // clientbound
    ActivationRegister = 19,        // clientbound
    ActivationUnregister = 20,      // clientbound
    SourceLineRegister = 21,        // clientbound
    SourceLineUnregister = 22,      // clientbound
    SourceLinePlayerAdd = 23,       // clientbound
    SourceLinePlayerRemove = 24,    // clientbound
    SourceLinePlayersList = 25,     // clientbound
    AnimatedActionBar = 26,         // clientbound
}

#[derive(Clone, Debug, PartialEq)]
pub enum ControlPacket {
    /// Server -> client. Establishes the UDP endpoint and per-session secret.
    Connection {
        secret: [u8; 16],
        host: String,
        port: u32,
    },
    /// Server -> client. Requests the client's player info response.
    PlayerInfoRequest,
    /// Complete Plasmo Voice 2.2.x ConfigPacket, including all bounded collections.
    ConfigEnvelope {
        server_id: [u8; 16],
        sample_rate: i32,
        mtu_size: i32,
        codec_info: Option<CodecInfo>,
        encryption: Option<EncryptionInfo>,
        source_lines: Vec<VoiceSourceLine>,
        activations: Vec<VoiceActivation>,
        permissions: std::collections::BTreeMap<String, bool>,
        player_icon: Option<PlayerIconConfig>,
    },
    PlayerList(Vec<VoicePlayerInfo>),
    PlayerInfoUpdate(VoicePlayerInfo),
    PlayerDisconnect([u8; 16]),
    SourceInfo(VoiceSourceInfo),
    SelfSourceInfo {
        source_info: VoiceSourceInfo,
        player_id: [u8; 16],
        activation_id: [u8; 16],
        sequence: i64,
    },
    SourceAudioEnd {
        source_id: [u8; 16],
        sequence: i64,
    },
    SourceLineRegister(VoiceSourceLine),
    SourceLineUnregister([u8; 16]),
    SourceLinePlayerAdd {
        line_id: [u8; 16],
        player: VoicePlayerProfile,
    },
    SourceLinePlayerRemove {
        line_id: [u8; 16],
        player_id: [u8; 16],
    },
    SourceLinePlayersList {
        line_id: [u8; 16],
        players: Vec<VoicePlayerProfile>,
    },
    ActivationRegister(VoiceActivation),
    ActivationUnregister([u8; 16]),
    /// A packet type not yet modelled by this crate; payload excludes packet ID.
    Unknown {
        id: u8,
        payload: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodecInfo {
    pub name: String,
    pub params: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VoiceSourceLine {
    pub name: String,
    pub translation: String,
    pub icon: String,
    pub default_volume: f64,
    pub weight: i32,
    pub players: Option<Vec<VoicePlayerProfile>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoicePlayerInfo {
    pub uuid: [u8; 16],
    pub nickname: String,
    pub muted: bool,
    pub voice_disabled: bool,
    pub microphone_muted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VoiceSourceExtra {
    Player(VoicePlayerInfo),
    Entity {
        entity_id: i32,
    },
    Static {
        position: [f64; 3],
        look_angle: [f64; 3],
    },
    Direct {
        sender: Option<VoicePlayerProfile>,
        relative_position: Option<[f64; 3]>,
        camera_relative: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct VoiceSourceInfo {
    pub kind: String,
    pub addon_id: String,
    pub id: [u8; 16],
    pub line_id: [u8; 16],
    pub name: Option<String>,
    pub state: u8,
    pub decoder_info: Option<CodecInfo>,
    pub stereo: bool,
    pub icon_visible: bool,
    pub angle: i32,
    pub extra: VoiceSourceExtra,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoicePlayerProfile {
    pub uuid: [u8; 16],
    pub name: String,
    pub properties: Vec<VoiceProfileProperty>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceProfileProperty {
    pub name: String,
    pub value: String,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceActivation {
    pub name: String,
    pub translation: String,
    pub icon: String,
    pub distances: Vec<i32>,
    pub default_distance: i32,
    pub proximity: bool,
    pub transitive: bool,
    pub stereo_supported: bool,
    pub encoder_info: Option<CodecInfo>,
    pub weight: i32,
}

impl VoiceSourceLine {
    /// Reproduce Java UUID.nameUUIDFromBytes(name + "_line").
    pub fn id(&self) -> [u8; 16] {
        java_name_uuid(&self.name, "_line")
    }
}

fn java_name_uuid(name: &str, suffix: &str) -> [u8; 16] {
    use md5::{Digest, Md5};
    let mut digest = Md5::new();
    digest.update(name.as_bytes());
    digest.update(suffix.as_bytes());
    let mut id: [u8; 16] = digest.finalize().into();
    id[6] = (id[6] & 0x0f) | 0x30;
    id[8] = (id[8] & 0x3f) | 0x80;
    id
}

impl VoiceActivation {
    /// Reproduce Java UUID.nameUUIDFromBytes(name + "_activation").
    /// Plasmo Voice uses this stable UUID in PlayerAudioPacket.
    pub fn id(&self) -> [u8; 16] {
        java_name_uuid(&self.name, "_activation")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerIconConfig {
    pub visibility: Vec<String>,
    pub offset: [f64; 3],
}

fn read_java_utf(input: &mut &[u8], max_bytes: usize) -> Result<String, DecodeError> {
    let len = u16::from_be_bytes(take(input)?) as usize;
    if len > max_bytes {
        return Err(DecodeError::InvalidLength(len));
    }
    if input.len() < len {
        return Err(DecodeError::Truncated);
    }
    let (encoded, tail) = input.split_at(len);
    *input = tail;

    // Java DataInput.readUTF uses Modified UTF-8 over UTF-16 code units:
    // NUL is C0 80, surrogate pairs are encoded as two three-byte sequences,
    // and four-byte UTF-8 sequences are not used.
    let mut units = Vec::with_capacity(encoded.len());
    let mut index = 0;
    while index < encoded.len() {
        let first = encoded[index];
        match first {
            0x01..=0x7f => {
                units.push(first as u16);
                index += 1;
            }
            0xc0..=0xdf => {
                if index + 1 >= encoded.len() {
                    return Err(DecodeError::InvalidUtf);
                }
                let second = encoded[index + 1];
                if second & 0xc0 != 0x80 {
                    return Err(DecodeError::InvalidUtf);
                }
                let value = (((first & 0x1f) as u16) << 6) | ((second & 0x3f) as u16);
                if value == 0 {
                    if first != 0xc0 || second != 0x80 {
                        return Err(DecodeError::InvalidUtf);
                    }
                } else if value < 0x80 {
                    return Err(DecodeError::InvalidUtf);
                }
                units.push(value);
                index += 2;
            }
            0xe0..=0xef => {
                if index + 2 >= encoded.len() {
                    return Err(DecodeError::InvalidUtf);
                }
                let second = encoded[index + 1];
                let third = encoded[index + 2];
                if second & 0xc0 != 0x80 || third & 0xc0 != 0x80 {
                    return Err(DecodeError::InvalidUtf);
                }
                let value = (((first & 0x0f) as u16) << 12)
                    | (((second & 0x3f) as u16) << 6)
                    | ((third & 0x3f) as u16);
                if value < 0x800 {
                    return Err(DecodeError::InvalidUtf);
                }
                units.push(value);
                index += 3;
            }
            _ => return Err(DecodeError::InvalidUtf),
        }
    }
    String::from_utf16(&units).map_err(|_| DecodeError::InvalidUtf)
}

fn read_i32_checked(input: &mut &[u8]) -> Result<i32, DecodeError> {
    read_i32(input)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncryptionInfo {
    pub algorithm: String,
    pub encrypted_key: Vec<u8>,
}

fn read_bounded_bytes(input: &mut &[u8], max: usize) -> Result<Vec<u8>, DecodeError> {
    let len = read_i32(input)?;
    if len <= 0 || len as usize > max {
        return Err(DecodeError::InvalidLength(len.max(0) as usize));
    }
    Ok(take_slice(input, len as usize)?.to_vec())
}

fn take_slice<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], DecodeError> {
    if input.len() < len {
        return Err(DecodeError::Truncated);
    }
    let (head, tail) = input.split_at(len);
    *input = tail;
    Ok(head)
}

fn read_bool(input: &mut &[u8]) -> Result<bool, DecodeError> {
    match take::<1>(input)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        value => Err(DecodeError::InvalidBoolean(value)),
    }
}

fn read_count(input: &mut &[u8], max: usize) -> Result<usize, DecodeError> {
    let count = read_i32(input)?;
    if count < 0 || count as usize > max {
        return Err(DecodeError::InvalidLength(count.max(0) as usize));
    }
    Ok(count as usize)
}

fn read_codec_info(input: &mut &[u8]) -> Result<CodecInfo, DecodeError> {
    let name = read_java_utf(input, 128)?;
    let count = read_count(input, 128)?;
    let mut params = std::collections::BTreeMap::new();
    for _ in 0..count {
        let key = read_java_utf(input, 128)?;
        let value = read_java_utf(input, 1024)?;
        params.insert(key, value);
    }
    Ok(CodecInfo { name, params })
}

fn read_voice_player_info(input: &mut &[u8]) -> Result<VoicePlayerInfo, DecodeError> {
    Ok(VoicePlayerInfo {
        uuid: take::<16>(input)?,
        nickname: read_java_utf(input, 64)?,
        muted: read_bool(input)?,
        voice_disabled: read_bool(input)?,
        microphone_muted: read_bool(input)?,
    })
}

fn read_position(input: &mut &[u8]) -> Result<[f64; 3], DecodeError> {
    let position = [
        f64::from_bits(u64::from_be_bytes(take(input)?)),
        f64::from_bits(u64::from_be_bytes(take(input)?)),
        f64::from_bits(u64::from_be_bytes(take(input)?)),
    ];
    if position.iter().any(|value| !value.is_finite()) {
        return Err(DecodeError::InvalidLength(0));
    }
    Ok(position)
}

fn read_source_info(input: &mut &[u8]) -> Result<VoiceSourceInfo, DecodeError> {
    let kind = read_java_utf(input, 32)?;
    let addon_id = read_java_utf(input, 128)?;
    let id = take::<16>(input)?;
    let name = if read_bool(input)? {
        Some(read_java_utf(input, 256)?)
    } else {
        None
    };
    let state = take::<1>(input)?[0];
    let decoder_info = if read_bool(input)? {
        Some(read_codec_info(input)?)
    } else {
        None
    };
    let stereo = read_bool(input)?;
    let line_id = take::<16>(input)?;
    let icon_visible = read_bool(input)?;
    let angle = read_i32(input)?;

    let extra = match kind.as_str() {
        "PLAYER" => VoiceSourceExtra::Player(read_voice_player_info(input)?),
        "ENTITY" => VoiceSourceExtra::Entity {
            entity_id: read_i32(input)?,
        },
        "STATIC" => VoiceSourceExtra::Static {
            position: read_position(input)?,
            look_angle: read_position(input)?,
        },
        "DIRECT" => {
            let sender = if read_bool(input)? {
                Some(read_player_profile(input)?)
            } else {
                None
            };
            let relative_position = if read_bool(input)? {
                Some(read_position(input)?)
            } else {
                None
            };
            let camera_relative = read_bool(input)?;
            VoiceSourceExtra::Direct {
                sender,
                relative_position,
                camera_relative,
            }
        }
        _ => return Err(DecodeError::InvalidUtf),
    };

    Ok(VoiceSourceInfo {
        kind,
        addon_id,
        id,
        line_id,
        name,
        state,
        decoder_info,
        stereo,
        icon_visible,
        angle,
        extra,
    })
}

fn read_player_profile(input: &mut &[u8]) -> Result<VoicePlayerProfile, DecodeError> {
    let uuid = take::<16>(input)?;
    let name = read_java_utf(input, 64)?;
    let count = read_count(input, 100)?;
    let mut properties = Vec::with_capacity(count);
    for _ in 0..count {
        properties.push(VoiceProfileProperty {
            name: read_java_utf(input, 128)?,
            value: read_java_utf(input, 32_767)?,
            signature: read_java_utf(input, 32_767)?,
        });
    }
    Ok(VoicePlayerProfile {
        uuid,
        name,
        properties,
    })
}

fn read_source_line(input: &mut &[u8]) -> Result<VoiceSourceLine, DecodeError> {
    let name = read_java_utf(input, 128)?;
    let translation = read_java_utf(input, 1024)?;
    let icon = read_java_utf(input, 128)?;
    let default_volume = f64::from_bits(u64::from_be_bytes(take(input)?));
    if !default_volume.is_finite() || !(0.0..=1.0).contains(&default_volume) {
        return Err(DecodeError::InvalidLength(0));
    }
    let weight = read_i32(input)?;
    let players = if read_bool(input)? {
        let count = read_count(input, i16::MAX as usize)?;
        let mut players = Vec::with_capacity(count);
        for _ in 0..count {
            players.push(read_player_profile(input)?);
        }
        Some(players)
    } else {
        None
    };
    Ok(VoiceSourceLine {
        name,
        translation,
        icon,
        default_volume,
        weight,
        players,
    })
}

fn read_activation(input: &mut &[u8]) -> Result<VoiceActivation, DecodeError> {
    let name = read_java_utf(input, 128)?;
    let translation = read_java_utf(input, 1024)?;
    let icon = read_java_utf(input, 128)?;
    let distance_count = read_count(input, 64)?;
    let mut distances = Vec::with_capacity(distance_count);
    for _ in 0..distance_count {
        distances.push(read_i32(input)?);
    }
    let requested_default_distance = read_i32(input)?;
    let default_distance = if distances.is_empty() {
        0
    } else if distances.len() == 2 && distances[0] == -1 {
        if (1..=distances[1]).contains(&requested_default_distance) {
            requested_default_distance
        } else {
            distances[1] / 2
        }
    } else if distances.contains(&requested_default_distance) {
        requested_default_distance
    } else {
        distances[distances.len() / 2]
    };
    let proximity = read_bool(input)?;
    let transitive = read_bool(input)?;
    let stereo_supported = read_bool(input)?;
    let encoder_info = if read_bool(input)? {
        Some(read_codec_info(input)?)
    } else {
        None
    };
    let weight = read_i32(input)?;
    Ok(VoiceActivation {
        name,
        translation,
        icon,
        distances,
        default_distance,
        proximity,
        transitive,
        stereo_supported,
        encoder_info,
        weight,
    })
}

fn read_config_envelope(input: &mut &[u8]) -> Result<ControlPacket, DecodeError> {
    let server_id = take::<16>(input)?;
    let sample_rate = read_i32_checked(input)?;
    let mtu_size = read_i32_checked(input)?;
    if sample_rate <= 0 || mtu_size <= 0 || mtu_size > 65_535 {
        return Err(DecodeError::InvalidLength(mtu_size.max(0) as usize));
    }
    let codec_info = if read_bool(input)? {
        Some(read_codec_info(input)?)
    } else {
        None
    };
    let encryption = if read_bool(input)? {
        let algorithm = read_java_utf(input, 128)?;
        let encrypted_key = read_bounded_bytes(input, 2048)?;
        Some(EncryptionInfo {
            algorithm,
            encrypted_key,
        })
    } else {
        None
    };

    let line_count = read_count(input, 127)?;
    let mut source_lines = Vec::with_capacity(line_count);
    for _ in 0..line_count {
        source_lines.push(read_source_line(input)?);
    }

    let activation_count = read_count(input, 127)?;
    let mut activations = Vec::with_capacity(activation_count);
    for _ in 0..activation_count {
        activations.push(read_activation(input)?);
    }

    let permission_count = read_count(input, 127)?;
    let mut permissions = std::collections::BTreeMap::new();
    for _ in 0..permission_count {
        let permission = read_java_utf(input, 256)?;
        permissions.insert(permission, read_bool(input)?);
    }

    // PlayerIconConfig was appended in Plasmo Voice 2.1.7. Servers on 2.1.6
    // legitimately end ConfigPacket immediately after permissions.
    let player_icon = if input.is_empty() {
        None
    } else {
        let count = read_count(input, 5)?;
        let mut visibility = Vec::with_capacity(count);
        for _ in 0..count {
            let value = read_java_utf(input, 64)?;
            if !matches!(
                value.as_str(),
                "HIDE_NOT_INSTALLED"
                    | "HIDE_VOICE_CHAT_DISABLED"
                    | "HIDE_SERVER_MUTED"
                    | "HIDE_CLIENT_MUTED"
                    | "HIDE_SOURCE_ICON"
            ) {
                return Err(DecodeError::InvalidUtf);
            }
            visibility.push(value);
        }
        let offset = [
            f64::from_bits(u64::from_be_bytes(take(input)?)),
            f64::from_bits(u64::from_be_bytes(take(input)?)),
            f64::from_bits(u64::from_be_bytes(take(input)?)),
        ];
        if offset.iter().any(|value| !value.is_finite()) {
            return Err(DecodeError::InvalidLength(0));
        }
        Some(PlayerIconConfig { visibility, offset })
    };
    if !input.is_empty() {
        return Err(DecodeError::TrailingBytes(input.len()));
    }

    Ok(ControlPacket::ConfigEnvelope {
        server_id,
        sample_rate,
        mtu_size,
        codec_info,
        encryption,
        source_lines,
        activations,
        permissions,
        player_icon,
    })
}

fn write_java_utf(out: &mut Vec<u8>, value: &str) -> Result<(), DecodeError> {
    if !value.is_ascii() || value.len() > u16::MAX as usize {
        return Err(DecodeError::InvalidUtf);
    }
    out.extend_from_slice(&(value.len() as u16).to_be_bytes());
    out.extend_from_slice(value.as_bytes());
    Ok(())
}

impl ControlPacket {
    /// Decode one upstream TCP custom-payload packet (the first byte is its packet ID).
    pub fn decode_clientbound(input: &[u8]) -> Result<Self, DecodeError> {
        let mut rest = input;
        let id = take::<1>(&mut rest)?[0];
        match id {
            1 => {
                let secret = take::<16>(&mut rest)?;
                let host = read_java_utf(&mut rest, 255)?;
                let port = u32::from_be_bytes(take(&mut rest)?);
                if port == 0 || port > u16::MAX as u32 {
                    return Err(DecodeError::InvalidPort(port));
                }
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::Connection { secret, host, port })
            }
            2 => {
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::PlayerInfoRequest)
            }
            3 => read_config_envelope(&mut rest),
            7 => {
                let count = read_count(&mut rest, i16::MAX as usize)?;
                let mut players = Vec::with_capacity(count);
                for _ in 0..count {
                    players.push(read_voice_player_info(&mut rest)?);
                }
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::PlayerList(players))
            }
            8 => {
                let player = read_voice_player_info(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::PlayerInfoUpdate(player))
            }
            9 => {
                let player_id = take::<16>(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::PlayerDisconnect(player_id))
            }
            16 => {
                let source = read_source_info(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::SourceInfo(source))
            }
            17 => {
                let source_info = read_source_info(&mut rest)?;
                let player_id = take::<16>(&mut rest)?;
                let activation_id = take::<16>(&mut rest)?;
                let sequence = read_i64(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::SelfSourceInfo {
                    source_info,
                    player_id,
                    activation_id,
                    sequence,
                })
            }
            18 => {
                let source_id = take::<16>(&mut rest)?;
                let sequence = read_i64(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::SourceAudioEnd {
                    source_id,
                    sequence,
                })
            }
            19 => {
                let activation = read_activation(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::ActivationRegister(activation))
            }
            20 => {
                let activation_id = take::<16>(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::ActivationUnregister(activation_id))
            }
            21 => {
                let source_line = read_source_line(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::SourceLineRegister(source_line))
            }
            22 => {
                let line_id = take::<16>(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::SourceLineUnregister(line_id))
            }
            23 => {
                let line_id = take::<16>(&mut rest)?;
                let player = read_player_profile(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::SourceLinePlayerAdd { line_id, player })
            }
            24 => {
                let line_id = take::<16>(&mut rest)?;
                let player_id = take::<16>(&mut rest)?;
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::SourceLinePlayerRemove { line_id, player_id })
            }
            25 => {
                let line_id = take::<16>(&mut rest)?;
                let count = read_count(&mut rest, i16::MAX as usize)?;
                let mut players = Vec::with_capacity(count);
                for _ in 0..count {
                    players.push(read_player_profile(&mut rest)?);
                }
                if !rest.is_empty() {
                    return Err(DecodeError::TrailingBytes(rest.len()));
                }
                Ok(Self::SourceLinePlayersList { line_id, players })
            }
            other => Ok(Self::Unknown {
                id: other,
                payload: rest.to_vec(),
            }),
        }
    }

    /// Encode the serverbound player-state packet. This is packet ID 11
    /// in Plasmo Voice 2.2.1 and is sent after the client has received its config.
    pub fn encode_player_state(voice_disabled: bool, microphone_muted: bool) -> Vec<u8> {
        vec![11, u8::from(voice_disabled), u8::from(microphone_muted)]
    }

    /// Encode the serverbound player-info response (packet ID 10).
    pub fn encode_player_info(
        voice_disabled: bool,
        microphone_muted: bool,
        minecraft_version: &str,
        mod_version: &str,
        public_key: &[u8],
    ) -> Result<Vec<u8>, DecodeError> {
        if public_key.is_empty() || public_key.len() > 2048 {
            return Err(DecodeError::InvalidLength(public_key.len()));
        }
        let mut out = vec![10, u8::from(voice_disabled), u8::from(microphone_muted)];
        write_java_utf(&mut out, minecraft_version)?;
        write_java_utf(&mut out, mod_version)?;
        out.extend_from_slice(&(public_key.len() as u32).to_be_bytes());
        out.extend_from_slice(public_key);
        Ok(out)
    }
}

#[cfg(test)]
mod control_tests {
    use super::*;

    #[test]
    fn control_kind_ids_match_upstream_2_2_1_registry() {
        assert_eq!(ControlKind::Connection as u8, 1);
        assert_eq!(ControlKind::PlayerInfoRequest as u8, 2);
        assert_eq!(ControlKind::Config as u8, 3);
        assert_eq!(ControlKind::LanguageRequest as u8, 5);
        assert_eq!(ControlKind::PlayerInfo as u8, 10);
        assert_eq!(ControlKind::PlayerState as u8, 11);
        assert_eq!(ControlKind::DistanceVisualize as u8, 14);
        assert_eq!(ControlKind::SourceInfo as u8, 16);
        assert_eq!(ControlKind::AnimatedActionBar as u8, 26);
    }

    #[test]
    fn decodes_connection_control_packet() {
        let mut bytes = vec![1];
        bytes.extend_from_slice(&[0x44; 16]);
        bytes.extend_from_slice(&5u16.to_be_bytes());
        bytes.extend_from_slice(b"voice");
        bytes.extend_from_slice(&25565u32.to_be_bytes());
        assert_eq!(
            ControlPacket::decode_clientbound(&bytes).unwrap(),
            ControlPacket::Connection {
                secret: [0x44; 16],
                host: "voice".into(),
                port: 25565
            }
        );
    }

    fn push_utf(out: &mut Vec<u8>, value: &str) {
        out.extend_from_slice(&(value.len() as u16).to_be_bytes());
        out.extend_from_slice(value.as_bytes());
    }

    #[test]
    fn decodes_full_config_packet_collections() {
        let mut bytes = vec![3];
        bytes.extend_from_slice(&[0x55; 16]);
        bytes.extend_from_slice(&48_000i32.to_be_bytes());
        bytes.extend_from_slice(&1200i32.to_be_bytes());

        bytes.push(1); // capture codec present
        push_utf(&mut bytes, "opus");
        bytes.extend_from_slice(&1i32.to_be_bytes());
        push_utf(&mut bytes, "mode");
        push_utf(&mut bytes, "voice1");

        bytes.push(1); // encryption present
        let algorithm = "AES/CBC/PKCS5Padding";
        push_utf(&mut bytes, algorithm);
        bytes.extend_from_slice(&256i32.to_be_bytes());
        bytes.extend_from_slice(&[0xab; 256]);

        // One source line without a player allow-list.
        bytes.extend_from_slice(&1i32.to_be_bytes());
        push_utf(&mut bytes, "proximity");
        push_utf(&mut bytes, "pv.line.proximity");
        push_utf(&mut bytes, "voice");
        bytes.extend_from_slice(&1.0f64.to_be_bytes());
        bytes.extend_from_slice(&2i32.to_be_bytes());
        bytes.push(0);

        // One voice activation, with two selectable distances.
        bytes.extend_from_slice(&1i32.to_be_bytes());
        push_utf(&mut bytes, "proximity");
        push_utf(&mut bytes, "pv.activation.proximity");
        push_utf(&mut bytes, "voice");
        bytes.extend_from_slice(&2i32.to_be_bytes());
        bytes.extend_from_slice(&(-1i32).to_be_bytes());
        bytes.extend_from_slice(&64i32.to_be_bytes());
        bytes.extend_from_slice(&32i32.to_be_bytes());
        bytes.extend_from_slice(&[1, 1, 1, 0]); // proximity, transitive, stereo, no codec
        bytes.extend_from_slice(&10i32.to_be_bytes());

        // Permission map.
        bytes.extend_from_slice(&1i32.to_be_bytes());
        push_utf(&mut bytes, "voice.chat");
        bytes.push(1);

        // PlayerIconConfig, added since Plasmo Voice 2.1.7.
        bytes.extend_from_slice(&1i32.to_be_bytes());
        push_utf(&mut bytes, "HIDE_SOURCE_ICON");
        for value in [0.0f64, 1.25, 0.0] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }

        assert_eq!(
            ControlPacket::decode_clientbound(&bytes).unwrap(),
            ControlPacket::ConfigEnvelope {
                server_id: [0x55; 16],
                sample_rate: 48_000,
                mtu_size: 1200,
                codec_info: Some(CodecInfo {
                    name: "opus".into(),
                    params: [("mode".into(), "voice1".into())].into(),
                }),
                encryption: Some(EncryptionInfo {
                    algorithm: algorithm.into(),
                    encrypted_key: vec![0xab; 256],
                }),
                source_lines: vec![VoiceSourceLine {
                    name: "proximity".into(),
                    translation: "pv.line.proximity".into(),
                    icon: "voice".into(),
                    default_volume: 1.0,
                    weight: 2,
                    players: None,
                }],
                activations: vec![VoiceActivation {
                    name: "proximity".into(),
                    translation: "pv.activation.proximity".into(),
                    icon: "voice".into(),
                    distances: vec![-1, 64],
                    default_distance: 32,
                    proximity: true,
                    transitive: true,
                    stereo_supported: true,
                    encoder_info: None,
                    weight: 10,
                }],
                permissions: [("voice.chat".into(), true)].into(),
                player_icon: Some(PlayerIconConfig {
                    visibility: vec!["HIDE_SOURCE_ICON".into()],
                    offset: [0.0, 1.25, 0.0],
                }),
            }
        );
    }

    #[test]
    fn decodes_source_player_profiles_and_activation_encoder_info() {
        let mut bytes = vec![3];
        bytes.extend_from_slice(&[0x66; 16]);
        bytes.extend_from_slice(&48_000i32.to_be_bytes());
        bytes.extend_from_slice(&1200i32.to_be_bytes());
        bytes.extend_from_slice(&[0, 0]); // no capture codec or encryption

        bytes.extend_from_slice(&1i32.to_be_bytes()); // one source line
        push_utf(&mut bytes, "team");
        push_utf(&mut bytes, "pv.line.team");
        push_utf(&mut bytes, "group");
        bytes.extend_from_slice(&0.75f64.to_be_bytes());
        bytes.extend_from_slice(&5i32.to_be_bytes());
        bytes.push(1); // player allow-list present
        bytes.extend_from_slice(&1i32.to_be_bytes()); // one profile
        bytes.extend_from_slice(&[0x77; 16]);
        push_utf(&mut bytes, "Player");
        bytes.extend_from_slice(&1i32.to_be_bytes()); // one profile property
        push_utf(&mut bytes, "textures");
        push_utf(&mut bytes, "base64-value");
        push_utf(&mut bytes, "signature");

        bytes.extend_from_slice(&1i32.to_be_bytes()); // one activation
        push_utf(&mut bytes, "radio");
        push_utf(&mut bytes, "pv.activation.radio");
        push_utf(&mut bytes, "radio_icon");
        bytes.extend_from_slice(&1i32.to_be_bytes());
        bytes.extend_from_slice(&32i32.to_be_bytes());
        bytes.extend_from_slice(&32i32.to_be_bytes()); // default distance
        bytes.extend_from_slice(&[0, 1, 1, 1]); // flags and encoder present
        push_utf(&mut bytes, "opus");
        bytes.extend_from_slice(&1i32.to_be_bytes());
        push_utf(&mut bytes, "bitrate");
        push_utf(&mut bytes, "64000");
        bytes.extend_from_slice(&9i32.to_be_bytes()); // weight

        bytes.extend_from_slice(&0i32.to_be_bytes()); // no permissions
        bytes.extend_from_slice(&0i32.to_be_bytes()); // empty PlayerIconConfig visibility
        for value in [0.0f64, 0.0, 0.0] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }

        let decoded = ControlPacket::decode_clientbound(&bytes).unwrap();
        let ControlPacket::ConfigEnvelope {
            source_lines,
            activations,
            ..
        } = decoded
        else {
            panic!("expected ConfigPacket");
        };
        assert_eq!(
            source_lines,
            vec![VoiceSourceLine {
                name: "team".into(),
                translation: "pv.line.team".into(),
                icon: "group".into(),
                default_volume: 0.75,
                weight: 5,
                players: Some(vec![VoicePlayerProfile {
                    uuid: [0x77; 16],
                    name: "Player".into(),
                    properties: vec![VoiceProfileProperty {
                        name: "textures".into(),
                        value: "base64-value".into(),
                        signature: "signature".into(),
                    }],
                }]),
            }]
        );
        assert_eq!(
            activations,
            vec![VoiceActivation {
                name: "radio".into(),
                translation: "pv.activation.radio".into(),
                icon: "radio_icon".into(),
                distances: vec![32],
                default_distance: 32,
                proximity: false,
                transitive: true,
                stereo_supported: true,
                encoder_info: Some(CodecInfo {
                    name: "opus".into(),
                    params: [("bitrate".into(), "64000".into())].into(),
                }),
                weight: 9,
            }]
        );
    }

    #[test]
    fn accepts_legacy_config_without_player_icon_extension() {
        let mut bytes = vec![3];
        bytes.extend_from_slice(&[0x55; 16]);
        bytes.extend_from_slice(&48_000i32.to_be_bytes());
        bytes.extend_from_slice(&1200i32.to_be_bytes());
        bytes.extend_from_slice(&[0, 0]); // no codec, no encryption
        bytes.extend_from_slice(&0i32.to_be_bytes()); // source lines
        bytes.extend_from_slice(&0i32.to_be_bytes()); // activations
        bytes.extend_from_slice(&0i32.to_be_bytes()); // permissions
        let decoded = ControlPacket::decode_clientbound(&bytes).unwrap();
        assert!(matches!(
            decoded,
            ControlPacket::ConfigEnvelope {
                player_icon: None,
                ..
            }
        ));
    }

    #[test]
    fn java_modified_utf_decodes_null_non_ascii_and_surrogate_pairs() {
        let encoded = [
            0, 10, // ten encoded bytes
            0xc0, 0x80, // NUL
            0xc3, 0xa9, // é
            0xed, 0xa0, 0xbd, // high surrogate
            0xed, 0xba, 0x80, // low surrogate for U+1F680
        ];
        let mut input = &encoded[..];
        assert_eq!(read_java_utf(&mut input, 10).unwrap(), "\0é🚀");
        assert!(input.is_empty());
    }

    #[test]
    fn rejects_invalid_modified_utf_and_config_collection_counts() {
        let mut invalid_utf = &[0, 2, 0xc1, 0x81][..];
        assert_eq!(
            read_java_utf(&mut invalid_utf, 8),
            Err(DecodeError::InvalidUtf)
        );

        let mut bytes = vec![3];
        bytes.extend_from_slice(&[0x55; 16]);
        bytes.extend_from_slice(&48_000i32.to_be_bytes());
        bytes.extend_from_slice(&1200i32.to_be_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(&128i32.to_be_bytes()); // source-line count exceeds protocol cap
        assert!(matches!(
            ControlPacket::decode_clientbound(&bytes),
            Err(DecodeError::InvalidLength(128))
        ));
    }

    #[test]
    fn decodes_empty_player_info_request() {
        assert_eq!(
            ControlPacket::decode_clientbound(&[2]).unwrap(),
            ControlPacket::PlayerInfoRequest
        );
        assert_eq!(
            ControlPacket::decode_clientbound(&[2, 0]),
            Err(DecodeError::TrailingBytes(1))
        );
    }

    #[test]
    fn encodes_player_state_and_info() {
        assert_eq!(
            ControlPacket::encode_player_state(false, true),
            vec![11, 0, 1]
        );
        let encoded =
            ControlPacket::encode_player_info(false, false, "26.3", "2.2.1", &[1, 2]).unwrap();
        assert_eq!(encoded[0..3], [10, 0, 0]);
        assert_eq!(
            ControlPacket::decode_clientbound(&[99, 7, 8]).unwrap(),
            ControlPacket::Unknown {
                id: 99,
                payload: vec![7, 8]
            }
        );
    }
}

/// Connected native UDP transport for a Plasmo Voice session.
/// The negotiated AES key is applied to the Opus byte array inside each
/// audio packet; UDP headers and packet metadata remain unencrypted.
pub struct UdpTransport {
    socket: std::net::UdpSocket,
    secret: [u8; 16],
}

impl UdpTransport {
    /// Resolve and connect a UDP socket to the endpoint announced by the
    /// Plasmo Voice ConnectionPacket. The OS filters incoming datagrams to
    /// this peer; the protocol decoder additionally checks the session secret.
    pub fn connect(
        host: &str,
        port: u16,
        secret: [u8; 16],
        timeout: std::time::Duration,
    ) -> std::io::Result<Self> {
        use std::net::ToSocketAddrs;
        let address = (host, port).to_socket_addrs()?.next().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::AddrNotAvailable,
                "voice host resolved to no addresses",
            )
        })?;
        let bind = if address.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let socket = std::net::UdpSocket::bind(bind)?;
        socket.connect(address)?;
        socket.set_read_timeout(Some(timeout))?;
        Ok(Self { socket, secret })
    }

    /// Duplicate the connected UDP handle for a dedicated receive worker.
    /// The cloned handle shares the connected socket and connection secret.
    pub fn try_clone_with_timeout(&self, timeout: std::time::Duration) -> std::io::Result<Self> {
        let socket = self.socket.try_clone()?;
        socket.set_read_timeout(Some(timeout))?;
        Ok(Self {
            socket,
            secret: self.secret,
        })
    }

    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.socket.local_addr()
    }

    /// Send a Plasmo Voice keepalive ping. Include the peer address while
    /// establishing the UDP session; ping replies omit the address.
    pub fn send_ping(&self, announce_peer: bool) -> Result<usize, TransportError> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(i64::MAX as u128) as i64;
        let server = if announce_peer {
            let peer = self.socket.peer_addr().map_err(TransportError::Io)?;
            Some((peer.ip().to_string(), peer.port()))
        } else {
            None
        };
        let packet = Datagram {
            header: Header {
                kind: PacketKind::Ping,
                secret: self.secret,
                timestamp_ms: now,
            },
            packet: VoicePacket::Ping {
                time_ms: now,
                server,
            },
        };
        let bytes = packet.encode().map_err(TransportError::Protocol)?;
        self.send_raw(&bytes).map_err(TransportError::Io)
    }

    /// Send an already encoded/encrypted UDP datagram.
    pub fn send_raw(&self, bytes: &[u8]) -> std::io::Result<usize> {
        self.socket.send(bytes)
    }

    /// Receive one raw UDP datagram. The buffer is bounded to the protocol's
    /// maximum audio frame plus header and packet metadata.
    pub fn recv_raw(&self) -> std::io::Result<Vec<u8>> {
        // AES-CBC adds a 16-byte IV and between 1 and 16 bytes of PKCS padding.
        let mut buffer = [0u8; HEADER_LEN + 12 + MAX_AUDIO_FRAME + 19 + AES_BLOCK_LEN * 2];
        let size = self.socket.recv(&mut buffer)?;
        Ok(buffer[..size].to_vec())
    }

    /// Encrypt only the Opus frame bytes, encode the UDP packet and send it.
    /// Plasmo Voice leaves the UDP header and packet metadata in plaintext.
    pub fn send_encrypted_datagram(
        &self,
        packet: &Datagram,
        key: &[u8],
    ) -> Result<usize, TransportError> {
        let mut encrypted_packet = packet.clone();
        if let VoicePacket::Ping { .. } = &encrypted_packet.packet {
            let bytes = encrypted_packet
                .encode()
                .map_err(TransportError::Protocol)?;
            return self.send_raw(&bytes).map_err(TransportError::Io);
        }
        let frame = match &mut encrypted_packet.packet {
            VoicePacket::Ping { .. } | VoicePacket::SelfAudioInfo { .. } => unreachable!(),
            VoicePacket::PlayerAudio { frame, .. } | VoicePacket::SourceAudio { frame, .. } => {
                frame
            }
        };
        frame.data = encrypt_payload(key, &frame.data).map_err(TransportError::Crypto)?;
        let bytes = encrypted_packet
            .encode()
            .map_err(TransportError::Protocol)?;
        self.send_raw(&bytes).map_err(TransportError::Io)
    }

    /// Decode the unencrypted UDP envelope, then decrypt the embedded Opus frame.
    pub fn recv_encrypted_datagram(&self, key: &[u8]) -> Result<Datagram, TransportError> {
        let bytes = self.recv_raw().map_err(TransportError::Io)?;
        let mut packet =
            Datagram::decode(&bytes, &self.secret).map_err(TransportError::Protocol)?;
        if matches!(
            &packet.packet,
            VoicePacket::Ping { .. } | VoicePacket::SelfAudioInfo { .. }
        ) {
            return Ok(packet);
        }
        let frame = match &mut packet.packet {
            VoicePacket::Ping { .. } | VoicePacket::SelfAudioInfo { .. } => unreachable!(),
            VoicePacket::PlayerAudio { frame, .. } | VoicePacket::SourceAudio { frame, .. } => {
                frame
            }
        };
        frame.data = decrypt_payload(key, &frame.data).map_err(TransportError::Crypto)?;
        Ok(packet)
    }

    /// Unencrypted helpers are retained for protocol fixtures and isolated tests.
    /// Do not use them against a server that negotiated EncryptionInfo.
    pub fn send_datagram(&self, packet: &Datagram) -> Result<usize, TransportError> {
        let bytes = packet.encode().map_err(TransportError::Protocol)?;
        self.send_raw(&bytes).map_err(TransportError::Io)
    }

    pub fn recv_datagram(&self) -> Result<Datagram, TransportError> {
        let bytes = self.recv_raw().map_err(TransportError::Io)?;
        Datagram::decode(&bytes, &self.secret).map_err(TransportError::Protocol)
    }
}

#[derive(Debug)]
pub enum TransportError {
    Io(std::io::Error),
    Protocol(DecodeError),
    Crypto(CryptoError),
}
impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "UDP transport: {error}"),
            Self::Protocol(error) => write!(f, "voice protocol: {error}"),
            Self::Crypto(error) => write!(f, "voice encryption: {error}"),
        }
    }
}
impl std::error::Error for TransportError {}

/// Plasmo Voice 2.2.1's negotiated packet-encryption algorithm.
pub const ENCRYPTION_AES_CBC_PKCS5: &str = "AES/CBC/PKCS5Padding";
const AES_BLOCK_LEN: usize = 16;
const MAX_ENCRYPTED_AUDIO_FRAME: usize = MAX_AUDIO_FRAME;

/// Errors from the negotiated Plasmo Voice AES-CBC layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoError {
    InvalidKeyLength(usize),
    MalformedCiphertext,
    FrameTooLarge(usize),
    InvalidPadding,
    RandomUnavailable,
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for CryptoError {}

/// Encrypt a complete serialized voice UDP payload using AES-CBC with PKCS#7
/// padding (the byte-for-byte padding scheme Java names PKCS5Padding for AES).
///
/// Plasmo Voice prefixes every encrypted payload with its fresh 16-byte IV.
/// Call this once per UDP datagram; never reuse an IV with the same key.
pub fn encrypt_payload(key: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let mut iv = [0u8; AES_BLOCK_LEN];
    getrandom::fill(&mut iv).map_err(|_| CryptoError::RandomUnavailable)?;
    encrypt_payload_with_iv(key, &iv, plaintext)
}

/// Deterministic-IV variant for protocol tests and known-answer verification.
/// Production code should call encrypt_payload to obtain a fresh random IV.
pub fn encrypt_payload_with_iv(
    key: &[u8],
    iv: &[u8; AES_BLOCK_LEN],
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
    use aes::{Aes128, Aes192, Aes256};
    use cbc::Encryptor;

    let mut ciphertext = match key.len() {
        16 => Encryptor::<Aes128>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::InvalidKeyLength(key.len()))?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        24 => Encryptor::<Aes192>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::InvalidKeyLength(key.len()))?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        32 => Encryptor::<Aes256>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::InvalidKeyLength(key.len()))?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        length => return Err(CryptoError::InvalidKeyLength(length)),
    };
    if ciphertext.len() + AES_BLOCK_LEN > MAX_ENCRYPTED_AUDIO_FRAME {
        return Err(CryptoError::FrameTooLarge(ciphertext.len() + AES_BLOCK_LEN));
    }
    let mut output = Vec::with_capacity(AES_BLOCK_LEN + ciphertext.len());
    output.extend_from_slice(iv);
    output.append(&mut ciphertext);
    Ok(output)
}

/// Decrypt a Plasmo Voice encrypted payload: the first 16 bytes are the IV,
/// followed by AES-CBC ciphertext with PKCS#7 padding.
pub fn decrypt_payload(key: &[u8], encrypted: &[u8]) -> Result<Vec<u8>, CryptoError> {
    use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
    use aes::{Aes128, Aes192, Aes256};
    use cbc::Decryptor;

    if !matches!(key.len(), 16 | 24 | 32) {
        return Err(CryptoError::InvalidKeyLength(key.len()));
    }
    if encrypted.len() > MAX_ENCRYPTED_AUDIO_FRAME {
        return Err(CryptoError::FrameTooLarge(encrypted.len()));
    }
    if encrypted.len() < AES_BLOCK_LEN * 2 || (encrypted.len() - AES_BLOCK_LEN) % AES_BLOCK_LEN != 0
    {
        return Err(CryptoError::MalformedCiphertext);
    }
    let (iv, ciphertext) = encrypted.split_at(AES_BLOCK_LEN);
    let ciphertext = ciphertext.to_vec();
    match key.len() {
        16 => Decryptor::<Aes128>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::InvalidKeyLength(key.len()))?
            .decrypt_padded_vec_mut::<Pkcs7>(&ciphertext)
            .map_err(|_| CryptoError::InvalidPadding),
        24 => Decryptor::<Aes192>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::InvalidKeyLength(key.len()))?
            .decrypt_padded_vec_mut::<Pkcs7>(&ciphertext)
            .map_err(|_| CryptoError::InvalidPadding),
        32 => Decryptor::<Aes256>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::InvalidKeyLength(key.len()))?
            .decrypt_padded_vec_mut::<Pkcs7>(&ciphertext)
            .map_err(|_| CryptoError::InvalidPadding),
        _ => unreachable!("key length validated above"),
    }
}

#[cfg(test)]
mod crypto_tests {
    use super::*;

    #[test]
    fn aes_cbc_round_trips_all_supported_key_sizes_and_prefixes_iv() {
        let plaintext = b"Plasmo Voice encrypted UDP payload";
        let iv = [0x5a; AES_BLOCK_LEN];
        for key in [&[0x11; 16][..], &[0x22; 24][..], &[0x33; 32][..]] {
            let encrypted = encrypt_payload_with_iv(key, &iv, plaintext).unwrap();
            assert_eq!(&encrypted[..AES_BLOCK_LEN], &iv);
            assert_eq!(decrypt_payload(key, &encrypted).unwrap(), plaintext);
        }
    }

    #[test]
    fn random_iv_is_generated_for_each_packet() {
        let key = [0x44; 16];
        let first = encrypt_payload(&key, b"same voice payload").unwrap();
        let second = encrypt_payload(&key, b"same voice payload").unwrap();
        assert_ne!(&first[..AES_BLOCK_LEN], &second[..AES_BLOCK_LEN]);
        assert_eq!(
            decrypt_payload(&key, &first).unwrap(),
            b"same voice payload"
        );
        assert_eq!(
            decrypt_payload(&key, &second).unwrap(),
            b"same voice payload"
        );
    }

    #[test]
    fn rejects_bad_key_ciphertext_and_padding() {
        assert_eq!(
            encrypt_payload_with_iv(&[1; 15], &[0; AES_BLOCK_LEN], b"voice"),
            Err(CryptoError::InvalidKeyLength(15))
        );
        assert_eq!(
            decrypt_payload(&[1; 16], &[0; 31]),
            Err(CryptoError::MalformedCiphertext)
        );
        let mut encrypted =
            encrypt_payload_with_iv(&[2; 16], &[3; AES_BLOCK_LEN], b"voice").unwrap();
        let last = encrypted.len() - 1;
        encrypted[last] ^= 0xff;
        assert_eq!(
            decrypt_payload(&[2; 16], &encrypted),
            Err(CryptoError::InvalidPadding)
        );
    }

    #[test]
    fn encrypted_udp_frame_keeps_packet_header_and_metadata_unencrypted() {
        let key = [0x51; 16];
        let iv = [0x27; AES_BLOCK_LEN];
        let original = Datagram {
            header: Header {
                kind: PacketKind::PlayerAudio,
                secret: [0x11; 16],
                timestamp_ms: 1234,
            },
            packet: VoicePacket::PlayerAudio {
                frame: AudioFrame {
                    sequence: 42,
                    data: vec![0xa5; 80],
                },
                activation_id: [0x22; 16],
                distance: 48,
                stereo: false,
            },
        };

        let mut wire_packet = original.clone();
        let encrypted_frame = match &mut wire_packet.packet {
            VoicePacket::PlayerAudio { frame, .. } => {
                let encrypted = encrypt_payload_with_iv(&key, &iv, &frame.data).unwrap();
                frame.data = encrypted.clone();
                encrypted
            }
            VoicePacket::SourceAudio { .. }
            | VoicePacket::Ping { .. }
            | VoicePacket::SelfAudioInfo { .. } => unreachable!(),
        };
        let wire = wire_packet.encode().unwrap();

        // The UDP magic, type, session secret and timestamp remain in the clear.
        assert_eq!(&wire[..4], &MAGIC.to_be_bytes());
        assert_eq!(wire[4], PacketKind::PlayerAudio as u8);
        assert_eq!(&wire[5..21], &[0x11; 16]);
        assert_eq!(&wire[21..29], &1234i64.to_be_bytes());

        let decoded = Datagram::decode(&wire, &[0x11; 16]).unwrap();
        match decoded.packet {
            VoicePacket::PlayerAudio {
                frame,
                activation_id,
                distance,
                stereo,
            } => {
                assert_eq!(decrypt_payload(&key, &frame.data).unwrap(), vec![0xa5; 80]);
                assert_eq!(frame.sequence, 42);
                assert_eq!(frame.data, encrypted_frame);
                assert_eq!(activation_id, [0x22; 16]);
                assert_eq!(distance, 48);
                assert!(!stereo);
            }
            VoicePacket::SourceAudio { .. }
            | VoicePacket::Ping { .. }
            | VoicePacket::SelfAudioInfo { .. } => {
                panic!("unexpected non-player-audio packet")
            }
        }
    }
}

#[cfg(test)]
mod control_event_tests {
    use super::*;

    fn push_utf(out: &mut Vec<u8>, value: &str) {
        out.extend_from_slice(&(value.len() as u16).to_be_bytes());
        out.extend_from_slice(value.as_bytes());
    }

    fn push_player_source_info(out: &mut Vec<u8>) {
        push_utf(out, "PLAYER");
        push_utf(out, "plasmo");
        out.extend_from_slice(&[0x33; 16]); // source id
        out.push(1); // source name present
        push_utf(out, "Alice");
        out.push(1); // source state
        out.push(0); // no decoder info
        out.push(0); // mono source
        out.extend_from_slice(&[0x44; 16]); // source line id
        out.push(1); // source icon visible
        out.extend_from_slice(&90i32.to_be_bytes()); // angle
        out.extend_from_slice(&[0x55; 16]); // player UUID
        push_utf(out, "Alice");
        out.extend_from_slice(&[0, 0, 0]); // muted, voice-disabled, microphone-muted
    }

    #[test]
    fn activation_id_matches_java_name_uuid_from_bytes() {
        let activation = VoiceActivation {
            name: "proximity".into(),
            translation: "pv.activation.proximity".into(),
            icon: "voice".into(),
            distances: vec![-1, 64],
            default_distance: 32,
            proximity: true,
            transitive: true,
            stereo_supported: true,
            encoder_info: None,
            weight: 0,
        };
        assert_eq!(
            activation.id(),
            [
                0x4a, 0xec, 0x07, 0xba, 0xd1, 0x09, 0x33, 0x45, 0x9a, 0x0a, 0x92, 0x02, 0x2a, 0x11,
                0x6c, 0xd0,
            ]
        );
        assert_eq!(activation.id(), activation.id());
    }

    #[test]
    fn decodes_player_info_list_and_update_packets() {
        let mut list = vec![7];
        list.extend_from_slice(&1i32.to_be_bytes());
        list.extend_from_slice(&[0x11; 16]);
        push_utf(&mut list, "PlayerOne");
        list.extend_from_slice(&[0, 0, 0]);
        assert_eq!(
            ControlPacket::decode_clientbound(&list).unwrap(),
            ControlPacket::PlayerList(vec![VoicePlayerInfo {
                uuid: [0x11; 16],
                nickname: "PlayerOne".into(),
                muted: false,
                voice_disabled: false,
                microphone_muted: false,
            }])
        );

        let mut update = vec![8];
        update.extend_from_slice(&[0x22; 16]);
        push_utf(&mut update, "PlayerTwo");
        update.extend_from_slice(&[1, 0, 1]);
        assert_eq!(
            ControlPacket::decode_clientbound(&update).unwrap(),
            ControlPacket::PlayerInfoUpdate(VoicePlayerInfo {
                uuid: [0x22; 16],
                nickname: "PlayerTwo".into(),
                muted: true,
                voice_disabled: false,
                microphone_muted: true,
            })
        );
    }

    #[test]
    fn decodes_player_source_info_and_maps_source_to_player() {
        let mut bytes = vec![16];
        push_player_source_info(&mut bytes);
        assert_eq!(
            ControlPacket::decode_clientbound(&bytes).unwrap(),
            ControlPacket::SourceInfo(VoiceSourceInfo {
                kind: "PLAYER".into(),
                addon_id: "plasmo".into(),
                id: [0x33; 16],
                line_id: [0x44; 16],
                name: Some("Alice".into()),
                state: 1,
                decoder_info: None,
                stereo: false,
                icon_visible: true,
                angle: 90,
                extra: VoiceSourceExtra::Player(VoicePlayerInfo {
                    uuid: [0x55; 16],
                    nickname: "Alice".into(),
                    muted: false,
                    voice_disabled: false,
                    microphone_muted: false,
                }),
            })
        );
    }

    #[test]
    fn source_line_ids_match_java_name_uuid_from_bytes() {
        let line = VoiceSourceLine {
            name: "proximity".into(),
            translation: "pv.line.proximity".into(),
            icon: "voice".into(),
            default_volume: 1.0,
            weight: 0,
            players: None,
        };
        assert_eq!(
            line.id(),
            [
                0xd9, 0x39, 0x26, 0x47, 0xf6, 0xb2, 0x33, 0x2d, 0x9a, 0xdf, 0x30, 0xa6, 0x40, 0x08,
                0x28, 0xd6,
            ]
        );
    }

    #[test]
    fn decodes_dynamic_source_line_registration_and_player_membership() {
        let mut register = vec![21];
        push_utf(&mut register, "proximity");
        push_utf(&mut register, "pv.line.proximity");
        push_utf(&mut register, "voice");
        register.extend_from_slice(&0.8f64.to_be_bytes());
        register.extend_from_slice(&3i32.to_be_bytes());
        register.push(0); // no player allow-list
        assert!(matches!(
            ControlPacket::decode_clientbound(&register).unwrap(),
            ControlPacket::SourceLineRegister(VoiceSourceLine { name, default_volume, .. })
                if name == "proximity" && default_volume == 0.8
        ));

        let mut unregister = vec![22];
        unregister.extend_from_slice(&[0x91; 16]);
        assert_eq!(
            ControlPacket::decode_clientbound(&unregister).unwrap(),
            ControlPacket::SourceLineUnregister([0x91; 16])
        );

        let mut add = vec![23];
        add.extend_from_slice(&[0x92; 16]);
        add.extend_from_slice(&[0x93; 16]);
        push_utf(&mut add, "Alice");
        add.extend_from_slice(&0i32.to_be_bytes()); // no profile properties
        assert!(matches!(
            ControlPacket::decode_clientbound(&add).unwrap(),
            ControlPacket::SourceLinePlayerAdd { line_id, player }
                if line_id == [0x92; 16]
                    && player.uuid == [0x93; 16]
                    && player.name == "Alice"
        ));

        let mut remove = vec![24];
        remove.extend_from_slice(&[0x92; 16]);
        remove.extend_from_slice(&[0x93; 16]);
        assert_eq!(
            ControlPacket::decode_clientbound(&remove).unwrap(),
            ControlPacket::SourceLinePlayerRemove {
                line_id: [0x92; 16],
                player_id: [0x93; 16],
            }
        );

        let mut list = vec![25];
        list.extend_from_slice(&[0x92; 16]);
        list.extend_from_slice(&1i32.to_be_bytes());
        list.extend_from_slice(&[0x93; 16]);
        push_utf(&mut list, "Alice");
        list.extend_from_slice(&0i32.to_be_bytes());
        assert!(matches!(
            ControlPacket::decode_clientbound(&list).unwrap(),
            ControlPacket::SourceLinePlayersList { line_id, players }
                if line_id == [0x92; 16]
                    && players.len() == 1
                    && players[0].name == "Alice"
        ));
    }

    #[test]
    fn decodes_self_source_info_activation_updates_and_source_end() {
        let mut self_source = vec![17];
        push_player_source_info(&mut self_source);
        self_source.extend_from_slice(&[0x55; 16]); // local player
        self_source.extend_from_slice(&[0x66; 16]); // active activation
        self_source.extend_from_slice(&123i64.to_be_bytes());
        assert!(matches!(
            ControlPacket::decode_clientbound(&self_source).unwrap(),
            ControlPacket::SelfSourceInfo { player_id, activation_id, sequence: 123, .. }
                if player_id == [0x55; 16] && activation_id == [0x66; 16]
        ));

        let mut register = vec![19];
        push_utf(&mut register, "proximity");
        push_utf(&mut register, "pv.activation.proximity");
        push_utf(&mut register, "voice");
        register.extend_from_slice(&2i32.to_be_bytes());
        register.extend_from_slice(&(-1i32).to_be_bytes());
        register.extend_from_slice(&64i32.to_be_bytes());
        register.extend_from_slice(&32i32.to_be_bytes());
        register.extend_from_slice(&[1, 1, 1, 0]);
        register.extend_from_slice(&0i32.to_be_bytes());
        assert!(matches!(
            ControlPacket::decode_clientbound(&register).unwrap(),
            ControlPacket::ActivationRegister(VoiceActivation { name, .. }) if name == "proximity"
        ));

        let mut unregister = vec![20];
        unregister.extend_from_slice(&[0x77; 16]);
        assert_eq!(
            ControlPacket::decode_clientbound(&unregister).unwrap(),
            ControlPacket::ActivationUnregister([0x77; 16])
        );

        let mut end = vec![18];
        end.extend_from_slice(&[0x88; 16]);
        end.extend_from_slice(&567i64.to_be_bytes());
        assert_eq!(
            ControlPacket::decode_clientbound(&end).unwrap(),
            ControlPacket::SourceAudioEnd {
                source_id: [0x88; 16],
                sequence: 567
            }
        );
    }
}
