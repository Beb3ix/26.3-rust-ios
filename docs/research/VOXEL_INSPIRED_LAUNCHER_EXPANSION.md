# Voxel-inspired launcher expansion plan

Status: implementation roadmap based on inspection of Voxel iOS 0.17.1 IPA and the current Horizon iOS source tree.

This document records features to implement in Horizon Launcher iOS using its existing architecture and upstream Horizon APIs. It is not a copy of Voxel source code, assets, branding, proprietary service implementation, credentials, or server endpoints.

## Baseline found in Horizon iOS

The current repository already contains:
- Isolated, persistent build/profile directories and profile-scoped mod selections.
- Offline player profiles and optional Microsoft account sessions.
- A bounded, source-independent HTTPS resource manifest downloader with exact size and SHA-256 verification.
- Local `.hmod` discovery, validation and enable/disable state.
- A runtime catalogue currently limited to Minecraft Java 26.3.
- A Rust/wgpu game client with Metal support, iOS integration and touch/controller input.
- Horizon shader pack format and package validation in the game codebase.

Do not duplicate these systems. Extend them and connect them to user-facing launcher flows.

## Feature parity matrix and implementation work

### P0 — Mod and shader catalogue
Goal: give the iOS launcher a discoverable, searchable, profile-scoped content browser.

Use Horizon's own registry and schemas: `docs/api/mod-index.md`, `docs/mod-browser.md`, `docs/mods.md` and `docs/api/shaders.md`.

Requirements:
1. Add catalogue models for project, version, kind, compatibility, authors, licence, source URL, description, icon, downloads, capabilities, file size, SHA-256, signature and revocation status.
2. Browse kinds independently: Horizon mods (`.hmod`), modpacks (`.hpack`), resource packs (`.zip`) and Horizon shaders (`.hshader`).
3. Search by name/description; sort by relevance, popularity and update date; filter by kind and Minecraft version.
4. Provide project detail with description, screenshots/gallery where registry metadata supports it, version list, changelog, licence, source links and compatibility status.
5. Before install, validate schema, supported game/API versions, SHA-256, signature when present, revocation list, archive paths, declared capabilities and dependencies.
6. Install only into the selected profile. Keep an install receipt with exact project/version/hash/source and installed timestamp.
7. Add update checks, update-one/update-all, rollback to a previously installed compatible version and safe remove.
8. Show unsigned/unverified status clearly. Never install revoked or malformed packages.
9. Do not treat arbitrary Fabric/Forge/NeoForge JARs as executable Horizon mods. Only offer data-port workflows where the existing Horizon port-pack pipeline supports the content.

Acceptance: unit tests for index parsing, malformed metadata, unsupported schema/API, revoked hashes, bad signatures, checksum mismatch, path traversal and duplicate IDs; integration tests proving installs/removals/updates affect only the selected profile; UI states for loading, empty, no results, offline, error, incompatible, unsigned, installed, update available and revoked.

### P1 — Shader browser and settings
Goal: make Horizon shader packs discoverable and manageable, while respecting the renderer's actual support.

Requirements:
1. Add a Shader Packs section under the selected profile's content browser/settings.
2. List installed packs using the existing shader pack scanner and Horizon pack manifest.
3. Import a local `.hshader` or compatible folder using the existing package checker.
4. Display pack name, version, author, API line, stages, declared options and validation errors.
5. Never claim support for unimplemented stages/options. Show capability/stability status based on the current shader API implementation.
6. Store the selected shader pack and its options per profile.
7. Keep the vanilla look when no pack is selected; a failing pack must not prevent game startup.

Acceptance: tests for valid/invalid archives, unsupported API, missing shader stage, malformed WGSL, profile isolation and fallback. Do not include or fetch Voxel's bundled mods or shaders.

### P1 — Content and build dashboard
Goal: surface existing build/profile model in a clearer mobile-first interface.

Requirements:
1. The home page shows selected build name, Minecraft version, runtime status, installed resource status, account mode and last launch result.
2. Show resource download progress in bytes and percentage, current file/stage, retry, cancel and a useful error.
3. Add an explicit preflight checklist: resources valid, profile writable, account/session valid for online mode, free storage estimate and selected runtime available.
4. Add per-profile counters for installed mods, resource packs, shader packs and worlds.
5. Add duplicate/rename/export/import actions without silently moving or deleting user data.
6. Display build/runtime version prominently so stale UI or artifacts are obvious.

Acceptance: tests for preflight decisions and download state transitions; UI test coverage for small iPhone logical viewports and landscape.

### P2 — Accounts, profile and player identity
Extend existing offline/Microsoft functionality; do not reproduce Voxel's OAuth implementation.

Requirements:
1. Account screen lists offline and Microsoft profiles with active status and player name.
2. Offline profile supports edit, validation, selection and clear sign-out.
3. Microsoft sign-in uses the repository's existing account/session path and secure iOS storage. Never log or expose tokens.
4. Add profile avatar/skin presentation only when retrieved via supported, documented public APIs; cache safely and allow refresh.
5. Make current account mode visible on Home and on the launch confirmation.
6. Do not require Microsoft login for offline mode.

Acceptance: tests for username validation, session expiry/error states, offline launch and Microsoft session handoff. No token or credential fixtures in commits/logs.

### P2 — Friends, notifications and chat (optional service)
Voxel's IPA reveals social UI concepts, but its backend contract is not part of Horizon and must not be copied. Horizon already has separate upstream friends/relay components; first assess what is supported on the iOS target.

Requirements:
1. Write a small, versioned, documented Horizon-owned API contract before implementing a backend.
2. Use HTTPS only, with authenticated requests, short-lived access tokens and explicit logout/revocation.
3. Add social features only behind opt-in account registration and a user-visible privacy setting.
4. Friends: search, send/cancel invitation, accept/reject, remove, block and report.
5. Notifications: list, unread count, mark read/dismiss.
6. Chat: text-only MVP, message length/rate limits, block/report, moderation hooks and safe link handling.
7. No contact-book upload, location collection, background presence tracking or automatic friend discovery.
8. If no compatible backend is deployed, hide/disable social UI rather than showing broken fake data.

Acceptance: contract tests, auth/permission tests, abuse/rate-limit tests and offline/error UI; security review before enabling release builds.

### P3 — Multi-runtime foundation
Voxel ships separate game engine binaries for multiple Minecraft versions, but Horizon iOS currently declares only 26.3 as launchable.

Requirements:
1. Keep the runtime catalogue authoritative: only list a version when a compatible iOS engine binary, resource preparation/install path and tests are present.
2. Model runtime ID, game version, binary build, platform/architecture, resource manifest schema and supported features.
3. Keep game data isolated by profile and runtime.
4. Do not advertise 1.12.2 or any other version merely because it appeared in the Voxel IPA.
5. Add additional runtime support only after a separate port, license review, resource pipeline and device testing.

Acceptance: unsupported versions remain rejected; per-runtime install/launch smoke tests on physical iOS hardware.

## Security requirements learned from IPA inspection

- HTTPS is mandatory for catalogue, auth, social APIs and resource downloads.
- No `NSAllowsArbitraryLoads` exception unless a narrowly documented local-development reason exists; release builds must use App Transport Security defaults.
- Never embed API secrets, private signing keys or server credentials in the IPA.
- Store secrets in iOS Keychain; do not include tokens in logs, crash reports, analytics or support bundles.
- Downloads must use allowlisted HTTPS hosts, bounded manifests, size limits, SHA-256, safe path validation, temporary files and atomic publication.
- Treat metadata, archives, images, descriptions and mod packages as untrusted input.
- Keep mod execution sandboxed and capability-declared; never add native arbitrary-code plugin loading.
- Social services must have abuse controls, rate limits, block/report and data minimization.
- Add a privacy/data-flow document before introducing telemetry or social features.

## Licensing and attribution rules

The repository uses MIT licensing for its own code and includes third-party notices. Preserve existing copyright notices and the license of every upstream component actually reused. For new code, implement behavior from documented requirements and APIs; do not copy Voxel's proprietary code, branding, icons, bundled packages, private endpoints, credentials or server data. Review upstream Horizon and third-party licenses before any source-level port.

## Recommended implementation sequence

1. Audit the existing launcher workspace and identify which code is compiled into the current iOS app (the game client's Rust launcher model is not automatically the same as the separate GPUI desktop launcher).
2. Implement a read-only registry client and catalogue models.
3. Add signature/hash/revocation checks and profile-scoped install/update/remove.
4. Connect shader package management to the existing scanner/checker.
5. Add Home preflight and download progress UI.
6. Improve account/profile presentation using existing session primitives.
7. Design social service contract separately; do not ship client UI until an HTTPS backend exists.
8. Revisit multi-runtime support only after a second iOS engine is genuinely available.

## Reference

Inspected artifact: Voxel iOS 0.17.1 release IPA supplied by the project owner. Findings were limited to static archive/binary metadata and strings; they do not prove runtime behavior or backend security. This roadmap intentionally separates observed concepts from Horizon's existing implementation and from future design decisions.