# Profile-first launcher model

Status: first storage/model implementation  
Branch: launcher-redesign

## Product model

The primary object is a named game profile (instance), not a launcher tab. A player can create several independent profiles, select one, and launch that exact profile. Each profile has its own Minecraft version, mod selections and game-data directory.

The first supported Minecraft version is **Java 26.3**, because that is the only version currently integrated into this iOS client. The app must reject unsupported version IDs instead of allowing a profile that cannot launch.

## On-disk layout

The app's existing game-data home remains the parent directory (Documents on iOS):

```text
Documents/
  resources/                 # shared prepared game resources
  instances/
    <profile-id>/
      profile.json           # versioned profile manifest
      saves/
      horizon-mods/              # Horizon .hmod packages
      resourcepacks/
      shaderpacks/
      config/
```

Profile metadata is versioned with `schema_version`. IDs are generated independently from display names and validated before being used as path components. The manifest currently stores:

- stable profile ID and display name;
- Minecraft Java version;
- runtime identifier (the current bundled Horizon iOS client);
- selected mod project/version IDs and enabled state;
- creation timestamp.

## Implemented in this milestone

`crates/horizon-client/src/profiles.rs` provides:

- persistent profile listing, creation and retrieval;
- profile duplication with a new ID and independent empty data directories;
- version validation against the actual iOS runtime catalogue;
- profile-scoped mod selection records;
- persistent selected-profile ID in `selected-instance`;
- profile selection survives app restarts.
- validation of profile schema, IDs, names, runtime and mod identifiers;
- safe path helpers for the profile working directory, `options.txt`, `saves/` and `horizon-mods/`; arbitrary path names and missing profile IDs are rejected;
- unit tests for persistence, unsupported versions, cloning and isolation.

The module is exported from `horizon_client::profiles`. The iOS workflow runs its unit tests.

## Important boundaries

The first profile-manager screen is now integrated into the existing startup UI and renderer. It lists profiles, marks the selected profile, creates another profile, and opens the existing game title screen. Touches are routed through the existing iOS touch-to-pointer path. Press `P` on the title screen to return to the profile manager.

After the shared resource-loading phase completes, the startup handoff switches the game working directory to the selected profile, loads that profile's `options.txt`, and points the title screen at that profile's `saves/`. Relative resource-pack, shader-pack and Horizon mod paths therefore resolve inside the selected profile. The shared prepared resources remain at `Documents/resources` and are not moved into the profile. On first profile creation, legacy global settings and game-data folders are copied into that profile only when the corresponding destination is absent or empty; the original global data is never moved or deleted. This is the current isolation boundary; continue auditing any code that uses absolute paths or app-global storage before claiming every game subsystem is profile-scoped.

The `mods` array is currently a selection manifest only. It does not download, install, enable or execute mods. Before wiring a catalogue, the app must use Horizon's own signed `.hmod` registry and compatibility/capability checks. Arbitrary Fabric/NeoForge JAR execution is not supported by this client.

## Remote game file source foundation

`crates/horizon-client/src/game_download.rs` now defines the first source-independent download contract:

- the launcher fetches a bounded JSON manifest from a configured HTTPS URL;
- manifest schema is versioned and pinned to the currently supported Minecraft Java `26.3` runtime;
- each file declares a profile-relative destination, HTTPS URL, byte size and SHA-256;
- paths are validated against absolute paths and traversal; writes refuse symlinked parent components;
- downloads stream to temporary files and become visible only after exact size and SHA-256 verification;
- the manifest and each file are bounded, and source URLs are not hard-coded.

The manifest source is intentionally not configured yet. Once the owner supplies the source URL and its hosting/API format, wire that source into the profile creation/install flow. This module currently provides the transport and verification primitives; it does not yet expose download UI, retries/resume, progress reporting, cancellation, or automatic invocation during profile creation. The source must provide a manifest compatible with `DownloadManifest`.

Example manifest shape:

```json
{
  "schema_version": 1,
  "minecraft_version": "26.3",
  "source_name": "My Minecraft mirror",
  "files": [
    {
      "path": "assets/indexes/26.json",
      "url": "https://your-source.example/files/assets/indexes/26.json",
      "size_bytes": 12345,
      "sha256": "<64-character SHA-256 hex>"
    }
  ]
}
```

## Next steps

1. Add profile rename and duplicate actions to the screen.
2. Audit absolute-path and app-global storage consumers that may bypass the profile working directory.
3. Add safe mod catalogue integration, dependency resolution, checksums/signatures and rollback.
4. Audit absolute-path and app-global storage consumers that may bypass the selected profile.
5. Add on-device verification of profile switching, saves, settings, packs and mods.

## GitHub Releases download source

The verified downloader can resolve a manifest asset from a public GitHub Release without a Cloudflare account, API token or payment card:

- `fetch_latest_github_release_manifest(owner, repository, asset_name)` selects the latest published stable release.
- `fetch_github_release_manifest(owner, repository, tag, asset_name)` selects a pinned release tag.
- The selected release must contain the named JSON manifest asset. Its file entries point to HTTPS GitHub release asset URLs and include exact byte sizes and SHA-256 hashes.
- The downloader verifies every downloaded file before publishing it into the profile directory. It rejects unsafe paths, unexpected sizes and hash mismatches.

For example, a separate public repository such as `OWNER/minecraft-runtime-files` can publish a release containing `manifest.json` and the runtime files. The app can request the latest release or pin a known tag. The repository hosting the app does not have to be the file source.

GitHub Release assets are limited to 2 GiB per individual file. Split larger archives into smaller independently hashed assets. GitHub's unauthenticated REST API is rate-limited, so the app should cache release metadata rather than query it repeatedly.

This is source resolution and verified transport only: the launcher UI does not yet invoke it automatically, and no Minecraft runtime files have been published as release assets.

