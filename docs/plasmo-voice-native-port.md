# Plasmo Voice native port for Horizon

Status: early native protocol and network integration. This document does not claim that voice chat is implemented.

## Goal

Provide a native Rust client implementation that can join ordinary Paper servers running Plasmo Voice 2.2.x. It must interoperate with the existing Plasmo Voice server; it is not a new voice-chat protocol and it does not require a server-side Horizon plugin.

Target game: Minecraft Java 26.3 on Horizon iOS.

## HMOD feasibility and Voxil compatibility

A .hmod can contain content, WebAssembly, or native Rust code. The two user-provided examples (momawds_optimization.hmod and appleskin_plus.hmod) are WASM packages, not native packages: each has a top-level mod.wasm and a [wasm] manifest section. They are pinned to different Horizon SDK commits:
- Momawd's Optimization: f037744a79f9982c47876f49c5a3067279f88706 (2026-11-21).
- AppleSkin Plus: c666da0ce8ba97d5542e9d321d40f9df10455e29.

The Momawd SDK commit predates the native client UDP API. Current Horizon main (checked 2026-12-23) provides native-only [native] udp_socket = true and ClientHost::open_udp_socket(), with bounded non-blocking datagram polling and sending. It also provides native audio output streams.

Current Horizon main also has client packet hooks: a native client mod can observe incoming play packets, including custom payloads, and send a ServerboundPlayPacket through the native packet API. Horizon issue #6774 was closed because these APIs landed as native_client_packet (API 408) and native_send_packet (API 409). This is the path needed to exchange the ordinary Plasmo Voice control-channel packets without requiring a Horizon-aware server.

One hard blocker remains: microphone capture is not implemented by Horizon yet. The current native_local_sounds.rs implementation reports MicrophonePermission::Denied and refuses open_microphone_capture; declaring [native] microphone = true does not create an OS backend. Receive-only voice playback may be technically possible using native UDP, custom payload packets and audio output, but two-way voice is not.

The sample packages do not establish which Horizon engine/SDK commit Voxil currently ships. Their SDK pins are old and the packages themselves are WASM. A Native HMOD built against a newer SDK may be refused or incompatible with Voxil's pinned game build. Voxil is closed-source, so its exact pin cannot be verified from public GitHub.

Conclusion: a Native HMOD is a technically valid transport layer for receive-side voice: current Horizon upstream exposes UDP, custom-payload send/receive, and audio output. It is not yet sufficient for full two-way voice because the upstream microphone-capture host API still denies capture. This branch therefore integrates Plasmo Voice into the native Horizon client, where platform microphone capture can be implemented directly. A separate Native HMOD receive-only prototype remains possible, but it must not be presented as a complete voice client. Voxil compatibility still depends on its shipped engine exposing the required native APIs; that version is not publicly verified.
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
7. **iOS integration** — configure AVAudioSession for PlayAndRecord/VoiceChat only after the player enables voice capture; verify the system microphone prompt, interruption handling, route changes and background/foreground transitions on a physical device.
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

- Added `horizon-voice-protocol` with bounded UDP audio packet codecs and initial TCP control packet primitives.
- Added a connected native UDP socket transport with read timeout and bounded receive buffer.
- Routed the `plasmo:voice/v2` Minecraft custom payload through Horizon's network event path.
- The remote game session handles the server's `ConnectionPacket` and opens the announced UDP endpoint. The socket is dropped with the remote session.
- Implemented the RSA-2048 `PlayerInfoRequest` response and decryption of the AES session key supplied in `ConfigPacket`.
- Implemented AES-128/192/256-CBC with PKCS#7 padding (equivalent to Java's AES `PKCS5Padding`), a fresh random 16-byte IV per encrypted audio frame, and the upstream IV-prefixed representation.
- Encrypted UDP helpers apply AES to the Opus byte array inside the audio packet. The UDP magic, connection secret, timestamp, sequence number and audio metadata remain unencrypted, matching the upstream packet layout.
- Added tests for AES key sizes, random IV generation, malformed ciphertext/padding, and encryption placement inside UDP audio packets.
- Added TCP control packet codecs for player lists and updates, disconnects, player/entity/static/direct source metadata, self-source metadata, source audio termination, activation registration/removal and dynamic source-line registration/membership changes.
- Added deterministic Java-compatible UUID v3 derivation for activation and source-line names.
- Added the pure-Rust `horizon-voice-audio` crate using `opus-rs`: 48 kHz mono/stereo 20 ms Opus encode/decode, packet-loss concealment and a bounded sequence-aware jitter buffer.
- Added Plasmo Voice UDP ping packet encoding/decoding and an initial ping handshake. Ping packets remain unencrypted; only Opus frame bytes pass through AES-CBC, matching upstream 2.2.1.
- Added a dedicated UDP receive worker. It performs the ping handshake, decrypts UDP audio frames off the game/render thread and transfers bounded packets to the game loop.
- Added an opt-in CPAL microphone capture path for platforms where CPAL exposes input devices. It converts supported input formats to f32, uses a bounded non-blocking callback queue, resamples to 48 kHz, assembles 20 ms Opus frames and sends encrypted PlayerAudio packets. Mono/stereo is adapted to the selected server activation; enable/disable sends PlayerState updates.
- The game loop decodes one jitter-buffer playout slot per tick and sends PCM to Horizon's existing audio mixer. The mixer now queues, resamples, spatializes and plays remote voice sources alongside ordinary game audio.
- Added the iOS `NSMicrophoneUsageDescription` privacy string and a native `horizon-ios` AVAudioSession setup function. On explicit voice-capture enable, it selects PlayAndRecord/VoiceChat, enables Bluetooth input and speaker fallback, and activates the session before CPAL opens its RemoteIO microphone stream.
- Added GitHub Actions checks for protocol, Opus audio and Horizon client compilation.
- The client announces `plasmo:voice/v2` through the `minecraft:register` play payload after login and after a play-phase reconfiguration. Paper checks registered channels when the voice plugin starts while players are already online; newly joined players are also covered by Plasmo Voice's independent PlayerInfo request scheduler.

## On-screen voice controls

The iOS in-game HUD now has a dedicated **VOICE** button, separate from the movement controls. It opens a compact voice panel with the Plasmo Voice handshake status and an explicit microphone enable/disable control. Microphone capture remains off by default and is started only after the player taps the enable control. Taps inside the panel are consumed so they do not leak into movement, block interaction or inventory input.

This is the first UI slice, not the finished settings page. Push-to-talk, mute/deafen, output volume, per-player volume and device/route settings still need to be wired.

## Current blockers

- The receive path is wired through UDP ping negotiation, AES frame decryption, Opus decoding, jitter buffering and the shared output mixer, but it has not yet been tested against a real server. A 10-second no-valid-datagram deadline now restarts the UDP ping handshake; full reconnect/resynchronization and timestamp-aware jitter correction remain outstanding.
- The ConfigPacket parser reads capture codec parameters, optional encryption metadata, source lines and player allow-lists, activation modes and distance sets, permissions, and optional PlayerIconConfig. It accepts legacy packets that end after permissions (pre-2.1.7 servers). Java Modified UTF-8 is decoded, including NUL and surrogate pairs.
- The opt-in microphone transmit path is wired for CPAL-supported desktop input devices, but it has not been tested end-to-end against a real server. Push-to-talk, activation-key handling, mute/deafen controls and the UI are not wired.
- The iOS target CI check compiles `horizon-client` with the `audio` feature enabled. AVAudioSession setup is now wired before CPAL input creation, but microphone permission UX, actual input delivery, interruptions and route changes still require a physical iPhone test. The first CoreAudio input stream is expected to trigger Apple's permission prompt using the Info.plist purpose string.
- End-to-end interoperability against a real Paper + Plasmo Voice 2.2.1 server has not yet been demonstrated. Passing unit tests and compilation are not a substitute for that test.
- WASM HMODs do not expose the native socket/audio APIs. Native HMODs do expose UDP, custom payloads and audio output in current Horizon upstream, but microphone capture is still denied there. The current full-duplex implementation is therefore integrated into the native Horizon client rather than shipped as a standalone HMOD.

## Latest progress

- The protocol crate implements AES-128/192/256-CBC with Java-compatible PKCS5 padding for the **audio frame bytes only**. Each encrypted frame carries a fresh random 16-byte IV prefix; the UDP packet header and source/activation metadata remain in plaintext.
- Added encrypted UDP transport methods and tests for the IV prefix, random IV uniqueness, all supported key sizes, invalid ciphertext/padding, and exact wire placement.
- Added full ConfigPacket decoding and tests for source lines, activation settings, permission maps, PlayerIconConfig and legacy configs without the icon extension.
- Earlier CI runs passed the protocol, Opus and Horizon client checks. The current rerun includes the microphone capture/transmit path and the negotiated mono/stereo adapter; its result is pending.
- No physical iPhone build or Paper + Plasmo Voice 2.2.1 interoperability run has been completed.
