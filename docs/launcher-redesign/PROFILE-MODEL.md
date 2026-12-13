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
      mods/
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
- safe path helpers for the profile working directory, `options.txt`, `saves/` and `mods/`; arbitrary path names and missing profile IDs are rejected;
- unit tests for persistence, unsupported versions, cloning and isolation.

The module is exported from `horizon_client::profiles`. The iOS workflow runs its unit tests.

## Important boundaries

The first profile-manager screen is now integrated into the existing startup UI and renderer. It lists profiles, marks the selected profile, creates another profile, and opens the existing game title screen. Touches are routed through the existing iOS touch-to-pointer path. Press `P` on the title screen to return to the profile manager.

The selected profile is persisted, and the profile model now exposes validated paths for its working directory, `options.txt`, `saves/` and `mods/`. These are model-level APIs only: the game still launches using the existing global working directory. The screen explicitly identifies this limitation; profile-specific worlds/settings/mod paths are not yet active. Do not treat this as completed instance isolation.

Do not switch the process working directory to a profile until resource discovery, authentication/session storage, existing Documents data and save migration are handled explicitly. The current iOS resource preparation expects shared resources at `Documents/resources`; profile isolation must not accidentally hide them.

The `mods` array is currently a selection manifest only. It does not download, install, enable or execute mods. Before wiring a catalogue, the app must use Horizon's own signed `.hmod` registry and compatibility/capability checks. Arbitrary Fabric/NeoForge JAR execution is not supported by this client.

## Next steps

1. Add profile rename and duplicate actions to the screen.
2. Route the selected profile's saves, options, mods and resource packs to its own directory while keeping prepared game resources and account state accessible.
3. Add migration for existing global saves and settings without moving or overwriting them unexpectedly.
4. Add safe mod catalogue integration, dependency resolution, checksums/signatures and rollback.
5. Connect Play to the selected profile only after path and resource handling have tests.
