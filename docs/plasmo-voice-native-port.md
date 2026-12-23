# Plasmo Voice native port for Horizon

Status: early native protocol and network integration. This document does not claim that voice chat is implemented.

## Goal

Provide a native Rust client implementation that can join ordinary Paper servers running Plasmo Voice 2.2.x. It must interoperate with the existing Plasmo Voice server; it is not a new voice-chat protocol and it does not require a server-side Horizon plugin.

Target game: Minecraft Java 26.3 on Horizon iOS.

## Why this is not an `.hmod`

Horizon code mods run as WebAssembly components without file, socket, process, or clock access. The current mod API has no microphone or network capability. Plasmo Voice needs both a TCP custom-payload control channel and a UDP audio channel, plus real-time audio capture and playback. Therefore the implementation belongs in the native Horizon client and iOS platform layer, not in the sandboxed `.hmod` runtime.

## Protocol facts confirmed from Plasmo Voice source

- Minecraft custom payloads carry the TCP control packets. The protocol packet registry assigns stable packet IDs; the client sends and receives typed packets over the existing Minecraft connection.
- The UDP packet header is: 32-bit magic `0x4e9004e9`, 8-bit packet type, 16-byte connection secret UUID, and 64-bit timestamp, followed by the packet payload.
- The server sends a connection packet containing the UDP secret, host and port. The client then opens UDP to that endpoint.
- The client creates an RSA-2048 key pair for the control-channel handshake. The server's config packet may contain encryption metadata; the client decrypts its key material with the RSA private key and initializes the named encryption algorithm.
- Audio packets carry a sequence number, a length-prefixed encoded frame, and source/activation metadata. Client-to-server audio uses activation UUID, distance and stereo flag.
- Plasmo Voice's documented audio frame is 20 ms at 48 kHz, 16-bit PCM (960 mono samples), encoded with Opus. The current documented encrypted audio path uses AES.

These details must be checked against the exact 2.2.1 source and packet serializers before implementation is considered interoperable.

## Proposed architecture

1. **Protocol crate** — Rust packet serializers/deserializers, TCP packet IDs, UDP framing, UUID byte order, bounded lengths, sequence numbers and golden test vectors.
2. **Control-channel adapter** — bridge Plasmo Voice's Minecraft custom payload channel to Horizon's existing connection lifecycle. Handle request-info, connection, config, player list/state, source info/lines, activations, and cleanup.
3. **Crypto** — RSA-2048 handshake and the exact AES mode/padding/key handling negotiated by the server. No crypto substitutions; malformed packets and failed authentication must close the voice session.
4. **Audio capture** — 48 kHz capture, resampling if required by the device, 20 ms frame assembly, Opus encoding, push-to-talk/voice activation, and explicit microphone permission handling on iOS.
5. **UDP transport** — connected UDP socket, keepalive/timeouts, packet validation, encryption, bounded receive queue and clean shutdown.
6. **Playback** — Opus decoding, jitter buffer, per-source playback, spatial attenuation/panning, source lifecycle and output-device integration with Horizon's mixer.
7. **iOS integration** — AVAudioSession/AVAudioEngine-backed microphone input, permission UX, interruption handling, route changes, background/foreground transitions, and no microphone activation before the player enables voice capture.
8. **UI/settings** — voice status, mute/deafen, push-to-talk, activation mode, input/output device selection where iOS permits it, per-player volume, and diagnostics.

## Compatibility and security requirements

- First target is Plasmo Voice 2.2.1 with the 26.3 client/server protocol. Test against a real Paper server and the upstream Fabric client as the reference implementation.
- No TCP-only fallback: Plasmo Voice audio requires UDP.
- Never log raw voice frames, encryption keys, private keys, or the connection secret.
- Validate packet sizes and packet IDs before allocation/deserialization; cap queues and drop stale audio.
- Microphone permission is opt-in and capture must stop on disconnect, app interruption, mute, and permission revocation.
- Preserve upstream license notices. Plasmo Voice is distributed under LGPL-3.0-only; any adapted upstream implementation must satisfy the license. A clean-room implementation still needs a clear notice of protocol compatibility and third-party dependencies.

## Milestones and acceptance tests

### M1 — protocol-only
- Implement byte-level packet codecs and unit tests from upstream source.
- Test malformed/truncated packets, oversized payloads, wrong magic, wrong secret and unknown packet IDs.
- Compare serialized bytes with upstream-generated fixtures.

### M2 — control handshake
- Receive Plasmo Voice custom payloads on a normal Paper server.
- Complete RSA/config negotiation and UDP keepalive.
- Verify connect/disconnect and reconnect lifecycle.

### M3 — receive audio
- Decode incoming encrypted Opus packets.
- Jitter-buffer and play a remote speaker through Horizon's audio mixer.
- Verify source cleanup and spatial positioning.

### M4 — transmit audio
- Obtain iOS microphone permission, capture audio and send encoded frames.
- Verify push-to-talk and server-side reception from a normal Paper client.
- Verify mute and disconnect stop capture immediately.

### M5 — user-facing integration
- Settings, status indicator, player mute/volume, diagnostics and iOS route/interruption handling.
- End-to-end test on a physical iPhone against Paper + Plasmo Voice 2.2.1.

## Implemented in the current feature branch

- Added `horizon-voice-protocol` with bounded UDP audio packet encode/decode and initial TCP control packet primitives.
- Added a connected native UDP socket transport with a read timeout and bounded receive buffer. It is raw transport only; negotiated packet encryption is not yet applied.
- Routed the `plasmo:voice/v2` Minecraft custom payload through Horizon's network thread.
- The remote game session recognizes the Plasmo Voice `ConnectionPacket` and opens the announced UDP endpoint. The socket is dropped with the remote session.
- Added initial protocol unit tests and a dedicated GitHub Actions workflow. Run `51385883947` completed successfully: both the protocol crate tests and `cargo check` passed.

## Current blockers

- The client now answers `PlayerInfoRequest` with an ephemeral RSA-2048 key pair and an X.509 public key, matching the upstream 2.2.1 `PlayerInfoPacket` field order. The private key is retained in the remote session for config-key decryption.
- `ConfigPacket` decoding and negotiated encryption are not implemented. Do not send or accept production voice frames through the raw UDP transport until encryption is integrated.
- The existing `cpal` mixer is output-only in the inspected client; it is not an iOS microphone implementation.
- Opus encode/decode, 20 ms frame scheduling, UDP keepalive, jitter buffering and spatial playback remain unimplemented.
- iOS microphone permission and capture need an AVAudioSession/AVAudioEngine-backed native implementation with interruption and route-change handling.
- The current sandboxed mod API cannot open sockets or access audio input; `.hmod` is not the implementation target.

## Latest progress

- Implemented the server's `PlayerInfoRequest` response: generate a fresh RSA-2048 key pair, send the public key in the upstream-defined `PlayerInfoPacket` format, and retain the private key in the session for the subsequent encrypted config handshake.
- This handshake step has been committed to `feat/plasmo-voice-native-port`; the dedicated protocol workflow's latest observed run passed. The new client-integration commit still needs a full Horizon compile before it can be considered verified.


## Config handshake progress

- Added a bounded ConfigPacket envelope decoder through the optional EncryptionInfo field. It reads the server UUID, capture sample rate/MTU, optional codec descriptor, encryption algorithm and bounded RSA ciphertext.
- The Horizon client now RSA-decrypts the negotiated AES key using the retained session private key and rejects unsupported algorithms or invalid AES key lengths.
- The decrypted key is retained only in the active remote session. It is not yet used to encrypt/decrypt UDP datagrams.
- Remaining ConfigPacket collections (source lines, activations, permissions, player icon config) still need a complete parser. AES-CBC/PKCS5Padding IV-prefixed packet encryption/decryption, Opus, UDP keepalive and audio I/O remain unimplemented.
- A focused protocol test covers the config encryption envelope. The latest client-integrated CI result has not yet been observed.
