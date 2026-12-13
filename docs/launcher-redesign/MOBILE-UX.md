# Mobile launcher UX and rendering specification

Status: implementation foundation  
Branch: `launcher-redesign`

## Product reference and scope

The information architecture takes inspiration from mobile Minecraft Java launchers such as PojavLauncher: the app is a launcher first, with explicit version/profile management and a separate launch action. This project does not copy PojavLauncher branding, assets, source code or exact layout.

The target is a portrait-first iPhone interface, with adaptive layouts for iPad and landscape. The launcher is implemented in Rust and rendered through the project's existing wgpu/winit graphics path. It must not embed a web page or create a second GPU context. The game runtime remains the existing 26.3 client.

## Navigation and profile flow

The primary destination is **Сборки**, not a global Mods page. The player manages named instances and launches one selected instance.

- **Главная** — selected build summary, account state, resource readiness and Play.
- **Сборки** — list of profiles; create, duplicate, rename, choose and open a profile.
- **Аккаунты** — Microsoft account status and sign-in entry point. Existing authentication and ownership checks remain authoritative.
- **Настройки** — launcher preferences and links to actual game settings. No fake toggles.

A profile detail view owns its Minecraft version, selected mods, resource packs, shader packs and game settings. The Mods catalogue is opened from inside the selected profile, so adding a mod changes only that profile. The first release offers only Minecraft Java 26.3, the only runtime currently integrated into this iOS client.

On compact phones, use a bottom navigation bar with safe-area inset. On wide screens, use a navigation rail. Keep the primary Play action prominent on the selected profile and Home.

## Visual language

- Dark graphite surfaces with a restrained cool accent; avoid excessive gradients and neon.
- Large, readable headings; compact metadata; touch targets at least 44 logical points.
- Cards with clear hierarchy, subtle borders and restrained elevation.
- Use icon + text for primary navigation; never rely on icon-only labels for unfamiliar actions.
- Respect safe areas and dynamic viewport sizes; no fixed desktop-width panels on phones.
- Keep loading, missing resources, signed-out state and runtime errors explicit and actionable.

## Motion

- Tab transitions: 220–280 ms cubic ease-out, with a small horizontal displacement and opacity fade.
- Cards: subtle opacity/translate entrance, stagger only when it does not delay interaction.
- Press feedback: quick scale/brightness response; release returns smoothly.
- Avoid continuous decorative animation, large parallax and blur-heavy effects that waste battery.
- All transitions are time-based, not frame-count-based, and must remain correct at 60/120 Hz.
- Respect Reduce Motion by switching to near-instant opacity/state changes.

## Rust UI architecture

The launcher is a new UI layer, not a replacement game engine:
- **State/model:** pure Rust navigation, runtime catalogue, page state and layout breakpoints.
- **Renderer:** existing wgpu renderer and HUD batching path; one GPU device and one window.
- **Input:** existing winit touch/pointer events, safe-area-aware hit testing.
- **Motion:** time-based easing sampled from elapsed duration.
- **Runtime adapter:** starts the existing game only after the user taps Play; does not change auth, resource validation or saves.

This avoids introducing a second rendering stack into the current iOS process. A separate declarative toolkit may be reconsidered only if it can share the iOS lifecycle and renderer without a second event loop or GPU context.

## Per-profile mods and compatibility

The project has a Horizon mod API/runtime foundation. A profile's mod list is part of that profile's manifest; there is no global mod selection shared by every build.

The manager must not imply that arbitrary Java/Fabric/NeoForge JARs execute natively. The client uses Horizon's own sandboxed WebAssembly mods and supported content/resource packs. Java mod ports or imported packs must go through the documented compatibility/porting pipeline; unsupported code must be refused with a clear explanation.

Before enabling catalogue installation, implement:
1. Search and project/version details from supported sources.
2. Minecraft/runtime and Horizon mod API compatibility checks.
3. Required dependency resolution and conflict detection.
4. Download verification, signed Horizon registry checks and safe staging.
5. Per-profile install/remove/update and rollback.
6. Capability/permission disclosure before enabling code mods.
7. A final profile validation before Play.

The current profile model stores selected project/version IDs only. It does not yet download, install or execute mods.

## Current implementation in Rust

`crates/horizon-client/src/launcher.rs` contains:
- truthful runtime catalogue (bundled Java 26.3 only);
- profile-first navigation destinations and state;
- compact/regular/wide layout classes;
- frame-rate-independent cubic ease-out motion;
- unit tests for navigation, breakpoints, mod-tab gating and animation.

This is the model layer, not yet the rendered launcher screen. `crates/horizon-client/src/profiles.rs` adds persistent profile storage, cloning, version validation and profile-scoped mod selections. The next milestone is rendering the profile list and creation flow, then connecting Play to the selected profile.
