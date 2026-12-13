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
- validation of profile schema, IDs, names, runtime and mod identifiers;
- unit tests for persistence, unsupported versions, cloning and isolation.

The module is exported from `horizon_client::profiles`. The iOS workflow runs its unit tests.

## Important boundaries

This is the profile storage foundation, not yet a complete visible launcher or launch integration. The current game entry point still starts the game directly. The next implementation step is a pre-game launcher screen that lists and creates profiles, followed by a runtime adapter that launches the selected profile safely.

Do not switch the process working directory to a profile until resource discovery, authentication/session storage, existing Documents data and save migration are handled explicitly. The current iOS resource preparation expects shared resources at `Documents/resources`; profile isolation must not accidentally hide them.

The `mods` array is currently a selection manifest only. It does not download, install, enable or execute mods. Before wiring a catalogue, the app must use Horizon's own signed `.hmod` registry and compatibility/capability checks. Arbitrary Fabric/NeoForge JAR execution is not supported by this client.

## Next steps

1. Render the profile list and create/duplicate flow in the Rust/wgpu mobile shell.
2. Persist the selected profile separately from the profile itself.
3. Define profile-specific game paths while preserving shared prepared resources and existing account state.
4. Add safe mod catalogue integration, dependency resolution, checksums/signatures and rollback.
5. Connect Play to the selected profile only after path and resource handling have tests.
