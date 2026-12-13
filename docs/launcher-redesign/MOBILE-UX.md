# Mobile launcher UX and rendering specification

Status: implementation foundation  
Branch: `launcher-redesign`

## Product reference and scope

The information architecture takes inspiration from mobile Minecraft Java launchers such as PojavLauncher: the app is a launcher first, with explicit version/profile management and a separate launch action. This project does not copy PojavLauncher branding, assets, source code or exact layout.

The target is a portrait-first iPhone interface, with adaptive layouts for iPad and landscape. The launcher is implemented in Rust and rendered through the project's existing wgpu/winit graphics path. It must not embed a web page or create a second GPU context. The game runtime remains the existing 26.3 client.

## Navigation

Persistent destinations:
- **Главная** — selected runtime, account summary, resource readiness and primary Play action.
- **Версии** — installed/available runtime list. Initially only the bundled 26.3 runtime is launchable.
- **Моды** — future mod catalogue and build/profile composition. The tab is visible from the first launcher shell, but shows a clear planned-state page until a mobile-safe catalogue, compatibility checks, installation and rollback are implemented.
- **Аккаунты** — Microsoft account status and sign-in entry point. Existing auth and ownership checks remain authoritative.
- **Настройки** — launcher preferences and links to actual game settings. No fake toggles.

On compact phones, use a bottom navigation bar with safe-area inset. On wide screens, use a navigation rail. Keep the primary Play action prominent on Home.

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

## Mods tab — future integration contract

The project already has a Horizon mod API/runtime foundation, but the iOS launcher does not yet provide a mobile mod catalogue or modpack builder. The future tab must not imply that installing arbitrary Java/Fabric/NeoForge JARs is supported.

Planned capabilities, only after implementation:
1. Browse trusted, signed catalogue entries and view compatibility/API requirements.
2. Select compatible Horizon mods and content packs for a named profile.
3. Resolve dependencies and conflicts before applying changes.
4. Stage changes transactionally; retain previous profile and allow rollback.
5. Show permissions/capabilities before enabling code mods.
6. Validate the selected profile against the installed runtime before Play.

The initial tab is informational only. Install controls stay disabled until these guarantees exist.

## Current implementation in Rust

`crates/horizon-client/src/launcher.rs` contains:
- truthful runtime catalogue (bundled Java 26.3 only);
- five primary destinations and navigation state;
- explicit planned state for the Mods tab;
- compact/regular/wide layout classes;
- frame-rate-independent cubic ease-out motion;
- unit tests for navigation, breakpoints, mod-tab gating and animation.

This is the model layer, not yet the rendered launcher screen. The next milestone is drawing these states in the existing renderer and routing touch input to the navigation and Play action.
