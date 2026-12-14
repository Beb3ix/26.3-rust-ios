# PojavLauncher iOS feature and architecture map

Status: reference audit; implementation is tracked separately  
Reference: [PojavLauncherTeam/PojavLauncher_iOS](https://github.com/PojavLauncherTeam/PojavLauncher_iOS)  
Target: 26.3 Rust iOS

## Product boundary

PojavLauncher is a reference for launcher workflows and iOS interaction design. Horizon is not a Java launcher and must not acquire a JVM, JNI, JIT dependency, LWJGL compatibility layer, GL4ES, Mesa, or Pojav's Java game bootstrap as a consequence of this work.

Horizon keeps its existing Rust game client, wgpu/Metal renderer, native iOS entry point, touch pipeline, account/ownership rules, and first-run resource installer. The launcher is a native control plane around that runtime. It prepares and configures a supported Horizon build, then starts the Rust client with a selected profile.

The Pojav repository is GPL-3.0 and archived. This audit records independently described product requirements and architectural concepts. Do not copy or translate Pojav source code into this MIT-licensed repository. Do not copy third-party assets or bundled libraries. If a future contribution proposes source reuse, stop and obtain a separate license review first. See the upstream [README and license](https://github.com/PojavLauncherTeam/PojavLauncher_iOS).

## Feature parity matrix

| Pojav capability | Horizon target | Existing Horizon foundation | Status / guardrail |
|---|---|---|---|
| Version picker and version metadata | Runtime catalogue with install/availability state | Bundled Rust 26.3 runtime and verified resource archive | 26.3 only until another Rust runtime is actually buildable and tested |
| Launcher profiles | Named, isolated builds with create, duplicate, rename, delete, select | Versioned profile manifest, selected profile, profile directories | Audit every absolute path and preserve legacy saves |
| Account list and Microsoft sign-in | Account manager with active-account state and clear auth errors | Existing Microsoft auth and ownership gate | Preserve ownership checks; never store secrets in profile JSON |
| Local/offline profile | Offline player identity per profile | Existing offline nickname support | Identity is not proof of account ownership; keep online-mode restrictions |
| Fabric / Forge / Quilt / OptiFine installers | Only compatible native Horizon extension formats | Horizon .hmod SDK, signed registry and WASM sandbox | Do not expose Java mod-loader installers or imply JAR compatibility |
| Mod browser and installer | Browse, inspect, download, verify, enable/disable, update and remove supported .hmod packages | Registry/index, signed release checks, per-profile selection | Add compatibility, capability review, dependency resolution, rollback and provenance |
| Modpack import | Import supported archive formats and translate supported content | horizon-port-pack and import/export foundations | Report unsupported Java code mods explicitly; never silently claim full parity |
| Resource packs | Profile-scoped install, enable/disable, order and validation | Existing resource-pack loading and profile paths | Test pack format/version compatibility and safe archive extraction |
| Shader packs | Profile-scoped install and selection | Horizon WGSL shader pack format | Only Horizon .hshader format; no Java shader mod loaders |
| Data packs | Import and install into a selected world | Existing data-pack runtime support | Validate archive paths and target world |
| Custom touch controls | Visual layout editor, presets, reset, per-profile or global preference | Shared touch layout for rendering and hit-testing | One model must drive drawing and hit tests; safe-area and overlap validation |
| Keyboard and mouse | External keyboard/mouse mapping and pointer behavior | Existing iOS input bridge and game input layer | Verify hardware attachment/detachment and text input on device |
| Game controllers | Controller configuration and live glyph/state feedback | GameController integration and Horizon controller layout | Test supported MFi / Xbox / PlayStation devices on physical iOS |
| Settings | Categorized launcher and game settings with search and reset | Existing game options and settings screens | Only expose settings backed by real runtime values |
| Logs and crash reports | In-app log viewer, copy/share diagnostics, clear failure states | Existing log output and crash-report paths | Redact tokens, account IDs, local paths and private world data |
| Download manager | Queue, progress, retry/resume, cancel, integrity status | Resumable archive downloader and extraction progress | Keep checksum verification and atomic publication |
| File management | Safe import/export of profiles, worlds and packs | Profile paths and import/export groundwork | Scope access to app data; reject traversal and symlinks |
| Localization | Complete locale catalogue and fallback | Existing Russian/English strings and i18n foundations | Keep strings out of business logic; test missing-key fallback |
| News, FAQ and About | Optional content surfaces with clear source attribution | Existing app navigation and documentation | Not a prerequisite for launch; no embedded browser dependency |
| External display / multitasking | Adapt layout to iPhone/iPad sizes and safe areas | UIKit lifecycle and existing game surface | Keep native game renderer; verify scene transitions and resize |
| Diagnostics / performance | FPS, frame time, memory pressure and thermal-aware quality controls | Existing performance overlay and iOS memory handling | No unsupported CPU-temperature claims; benchmark real devices |

## Target module boundaries

The following is a logical architecture, not a requirement to create one crate per row.

- **iOS shell:** native app lifecycle, navigation, safe areas, keyboard presentation, file import/export and system integrations.
- **Launcher application layer:** screen state and user actions. It must not contain filesystem traversal, network protocols or game-engine implementation.
- **Launcher domain:** profile/build model, runtime catalogue, account references, mod selections, pack selections and validation rules.
- **Storage:** versioned JSON manifests, migrations, atomic writes, per-profile directories and secure secret references.
- **Download service:** bounded HTTPS downloads, resumable partial files, SHA-256/signature verification, cancellation, progress events and atomic publication.
- **Content services:** Horizon registry, Modrinth/CurseForge metadata adapters where permitted, archive inspection and explicit compatibility translation.
- **Runtime adapter:** checks the bundled Rust runtime, prepares shared resources, resolves the selected profile, starts/stops the game and reports structured lifecycle events.
- **Horizon game runtime:** existing Rust client, renderer, input, authentication and gameplay. Launcher code must not fork or reimplement these systems.

## Data ownership

Shared app data:
- verified runtime binaries and immutable prepared resources;
- account credentials in the iOS Keychain or the existing protected storage mechanism;
- global launcher preferences and locale.

Per profile:
- profile manifest and selected runtime ID;
- worlds, options, screenshots, logs and crash reports;
- Horizon mods and their enablement state;
- resource packs, shader packs and profile-specific configuration;
- optional server list and player identity, subject to the existing authentication policy.

A profile must not contain a copy of the large immutable runtime archive. Profile switching must not mutate shared resource files. Migration must copy legacy data only into empty destinations and must never delete the original as part of migration.

## Required invariants

1. A clean install opens the launcher without requiring game resources to exist.
2. Selecting Play checks the selected profile and runtime, then downloads missing resources only when needed.
3. No JIT, JVM, Java runtime, JNI, or external runtime component is required to launch the supported Rust client.
4. Unsupported Minecraft versions and Java-only mod loaders are rejected with an actionable explanation.
5. The selected profile is the single source of truth for all profile-owned paths.
6. Secrets are never written to profile manifests, logs, crash reports or exported archives.
7. Downloads are bounded, resumable where supported, hash-verified and published atomically.
8. Imports reject path traversal, symlinks, duplicate/case-colliding paths and archive bombs.
9. Every visible control has a real action, persistent state where appropriate, and a test.
10. Game rendering and gameplay remain in the Rust runtime; the launcher must not introduce a second rendering/game execution stack.

## Implementation order

### P0 — Stabilize current branch
- [x] Fix the resource-progress callback and compile errors.
- [x] Pass Rust formatting, iOS touch-input tests, iOS Rust target compilation, and the complete Linux launcher/runtime regression workflow on commit `78e7340a323b467ee1a7cfb8dd3a0dda03e63e97`.
- [ ] Run the manual full iOS IPA build and verify the resulting app on a physical iPhone.
- Keep the PR open until device verification and the remaining profile/content audits are complete.

### P1 — Complete the profile lifecycle
- Rename profile with validation and atomic manifest write.
- Duplicate profile metadata and settings intentionally; do not share world folders unless the user explicitly chooses a world-copy operation.
- Add explicit delete confirmation and protect the final profile.
- Audit all game paths for profile isolation, including logs, screenshots, server list, options, packs and offline identity.

### P2 — Content lifecycle
- Add in-app `.hmod` import through the native iOS Files picker, scoped to the selected profile; validate the package before publication.
- Follow up with signed provenance/hash validation, compatibility inspection and capability review.
- Add dependency/conflict resolution and transactional enable/disable with rollback.
- Add profile-scoped resource-pack, shader-pack and data-pack import/export.
- Make modpack import produce a compatibility report rather than silently dropping unsupported Java components.

### P3 — iOS interaction parity
- Complete touch-layout editing, presets and reset.
- Verify hardware keyboard, pointer/mouse and game-controller flows.
- Audit iPhone/iPad safe areas, rotation, external display and background/foreground transitions.

### P4 — Reliability and polish
- Add structured diagnostics and privacy-safe log sharing.
- Exercise interrupted downloads, low storage, corrupt archives, app termination during extraction and profile switching.
- Benchmark launch time, memory, frame time and thermal behavior on physical iPhones.

## Acceptance checklist

- [ ] Clean install opens the launcher without runtime files.
- [ ] First Play downloads, verifies and installs resources; second Play does not download them again.
- [ ] Interrupted download resumes or safely restarts.
- [ ] Corrupt checksum never publishes resources.
- [ ] Create, select, rename, duplicate and delete profiles persist across relaunch.
- [ ] Saves, options, packs, mods, logs and screenshots remain isolated by profile.
- [ ] Account credentials remain protected and ownership checks remain intact.
- [ ] Unsupported Java mod loaders are clearly rejected.
- [ ] Supported Horizon mods can be imported through Files into the selected profile, reviewed, enabled, disabled and removed.
- [ ] Touch controls, keyboard, mouse and controllers work on physical iOS devices.
- [ ] iOS IPA builds and automated tests pass from the same commit.
- [ ] No JIT or Java runtime is required at any point in the supported launch path.
