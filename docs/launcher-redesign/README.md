# 26.3 Rust iOS — Launcher Redesign

Status: implementation in progress; device verification pending  
Working branch: `launcher-redesign`  
Stable baseline: `main` / release `v1.0.1`

## Product direction

Turn the current one-screen iOS game app into a profile-first mobile launcher. The primary object is a named game instance with its own Minecraft version, mod selections, worlds, resource packs, shader packs and settings. The player creates or duplicates a profile, configures it, saves it and launches that exact profile. The first release supports Minecraft Java 26.3 only; unsupported versions must be rejected until compatible runtimes and preparation paths exist.

## Non-negotiable constraints

- Keep `main` and the published `v1.0.1` release unchanged while this work is developed.
- Preserve the existing game renderer, touch input, Microsoft authentication, resource preparation and save data.
- Do not copy the desktop launcher UI wholesale: `launcher/` is a separate GPUI desktop application and is explicitly excluded from the root Cargo workspace. GPUI is not an iOS UI implementation.
- Do not claim multi-version support based on a UI selector alone.
- Keep Mojang/Microsoft authentication and ownership checks intact. Obtain game resources only through the user's legitimate installation/account or official services.
- Keep upstream Horizon attribution and applicable licenses.
- Every user-facing setting must be connected to a real runtime setting before it is presented as functional.

## Repository findings (2026-12-13)

1. The iOS app currently packages `horizon-client` directly as the app executable in `packaging/ios/Info.plist` via `.github/workflows/ios-build.yml`.
2. `crates/horizon-client/src/main.rs` immediately enters the game loop. There is no launcher navigation layer before gameplay.
3. `crates/horizon-ios` currently wraps UIKit calls for links, pasteboard, haptics, alerts and GameController. It is not a general launcher UI layer.
4. Touch input and HUD layout live in `crates/horizon-client-input/src/touch.rs` and `crates/horizon-client/src/game/touch.rs`. Existing settings include button scale, but a full drag-and-drop layout editor is not yet established by this audit.
5. `launcher/` contains a substantial desktop launcher built with GPUI, but it has its own Cargo workspace and is excluded from the root workspace. It is a useful reference for product flows and backend logic, not a directly reusable iOS frontend.
6. The current IPA workflow path filters include root Cargo files, `crates/**`, iOS packaging and the app icon. Changes under `launcher/**` or `docs/launcher-redesign/**` alone will not trigger the iOS build. Update the workflow filters when actual launcher code is added.

## Target app structure

- **App shell:** app lifecycle, navigation, safe areas, shared design system.
- **Launcher UI:** Home / Play, Builds (profile list and editor), Accounts, Settings and Touch Controls; the mod catalogue lives inside the selected profile.
- **Runtime adapter:** a narrow interface for checking availability, preparing required files, starting and stopping the current game runtime, and returning errors/status.
- **Game runtime:** the existing 26.3 Rust client, kept as a separate subsystem.
- **Profile storage:** versioned manifests and isolated per-profile data directories; preserve shared prepared resources and existing account state.
- **Settings storage:** versioned, validated local preferences; migrate existing game settings rather than overwriting them.
- **Diagnostics:** startup errors, runtime logs, frame-time and memory measurements without collecting personal data by default.

## Milestones

### M0 — Architecture and build baseline
- Map the iOS entry point, app lifecycle, game launch path, settings and resource preparation.
- Record build workflow triggers and ensure launcher changes will be tested.
- Decide the iOS UI technology after confirming deployment target, existing dependencies and integration constraints.
- Exit criteria: an agreed app-shell/runtime boundary and a reproducible CI build from this branch.

### M1 — Profile-first launcher shell
- Add a native iOS launcher entry screen before starting the game.
- Add a profile list with create, duplicate, select and edit flows.
- Show Minecraft Java 26.3 as the only available runtime and reject unsupported versions.
- Add a Play action that invokes the existing runtime with the selected profile's data paths, without changing authentication or resource checks.
- Add a safe return path from the game to the launcher only if the current window/lifecycle architecture supports it reliably.
- Exit criteria: launcher opens on device; Play starts the existing game; no regression to current game launch.

### M2 — Touch layout editor
- Define a serializable touch-layout model with schema version and defaults.
- Add edit mode, drag controls, reset, and scale/opacity controls; presets are optional follow-up work.
- Validate safe-area bounds and prevent overlapping critical controls.
- Connect the model to both HUD drawing and input hit-testing (one source of truth).
- Exit criteria: custom layout survives app restart and controls still hit the correct actions.

### M3 — Graphics and performance
- Audit existing graphics settings before adding controls.
- Expose only settings that map to real renderer options.
- Add FPS/frame-time diagnostics and memory-pressure handling; do not claim direct CPU temperature readings on iOS.
- Benchmark on a repeatable scene and record device, render distance, frame time, memory and thermal behavior.
- Exit criteria: measurable before/after results and no regression in default settings.

### M4 — Profile and version management
- Define and migrate the versioned profile manifest.
- Initially register only the existing 26.3 runtime.
- Keep shared prepared resources separate from per-profile saves, settings and content.
- Add other Minecraft versions only when a compatible runtime, protocol/assets path, preparation logic and tests exist.
- Exit criteria: profile selection starts the exact profile and cannot launch an incompatible or nonexistent runtime.

### M5 — Release
- Run touch/account/runtime tests and build unsigned IPA from this branch.
- Test install, launch, return-to-launcher, authentication, resource preparation, touch editor and settings on a physical iPhone.
- Publish a new release only after explicit approval and successful device verification.

## Implementation update (2026-12-13)

The profile-first startup screen and the first profile path audit are now implemented on `launcher-redesign`:

- The selected profile is resolved before the asynchronous resource worker starts; the process working directory is not changed while that worker is running.
- Resource-pack discovery, resource overlay caches, content-mod discovery and content caches use the selected profile directory explicitly.
- Startup settings, resource-pack selection, mod selection and shader-pack discovery are loaded from the selected profile.
- Changing the selected profile while the loading screen is open updates its settings and restarts resource preparation against that profile.
- Launcher edits and pack-folder actions write to the selected profile rather than the old global game directory.
- Derived registry caches, Discord presence preferences and the offline player identity follow the selected profile. Legacy migration preserves the existing offline name. The Microsoft account remains shared in the app Library.
- Profile path tests now cover resource-pack and shader-pack directory isolation.
- The build manager now supports profile deletion behind an explicit confirmation dialog; the last remaining profile cannot be deleted, and deleting the selected profile selects a replacement first.
- Profile deletion refuses symlinked profile storage and profile manifests.
- The first-run resource installer now reports byte-level download progress and switches to a verification/extraction status after the archive is received.
- The launcher now has a profile-scoped Mods tab. It discovers local .hmod files, validates their manifests, flags broken packages and duplicate IDs, and requires a separate review screen before toggling a package. The review wraps and scrolls the complete description, target side, file name and every declared capability; enabling is an explicit confirmation. Per-profile toggles are saved to horizon-mods.txt. Package files can be placed in the profile's horizon-mods folder through the iOS Files app; the launcher does not download or execute them during discovery.
- Touch controls now support versioned (v1) per-button positions in horizon-touch.txt, with compatibility for the original unversioned settings. The same safe-area-clamped TouchLayout drives both HUD drawing and input hit-testing. The Controls > Touch Controls page exposes edit mode and reset; while playing, drag a button to move it without snapping the button center to the finger. Moves are rejected when they would overlap another control or a hotbar slot. An on-screen Done control at the top-left exits edit mode; edit mode itself is runtime-only and is not restored after an app restart.
- The existing graphics performance overlay already exposes rolling FPS, frame time, CPU/GPU timings and an optional frame-time graph. The remaining graphics milestone is measurement and validation on a physical iPhone, not a second duplicate overlay.

These changes have not yet been verified by an iOS build. The final validation remains deferred until the launcher work is complete, as agreed.

### Still not implemented (do not present as available)

- A mod catalogue/download flow, in-app .hmod import and package updates. Local discovery and per-profile enable/disable are implemented; packages are currently added through the iOS Files app. In-app import is intentionally deferred.
- Multiple Minecraft versions or selectable Rust runtimes. Only the bundled Minecraft Java 26.3 runtime is supported.
- Physical-device verification of the touch-layout editor and graphics performance overlay, repeatable iPhone performance benchmarks, and a tested return-to-launcher lifecycle. The editor has automated layout, drag-offset, collision and persistence tests, but real-device usability is still unverified.
- On-device verification of install, launch, account sign-in, pack reload and profile switching.

## Immediate next engineering tasks

1. Complete the current regression run after the latest collision and drag-offset changes; fix any compile or test failures.
2. Verify the editor on a physical iPhone: drag each control, test overlap rejection, restart the app, reset the layout, and confirm the Done control and touch hit-testing work as expected.
3. Continue the graphics/performance audit, then build and test an unsigned IPA only after launcher work is complete. In-app .hmod import remains deferred for now.

The selected-profile path audit is now implemented. Keep `Documents/resources` and Microsoft authentication/session storage shared. Legacy migration must copy only into empty destinations and must never overwrite or delete the original data.
