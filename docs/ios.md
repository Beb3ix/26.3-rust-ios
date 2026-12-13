# iOS implementation notes

This repository contains an iOS-specific build target and UIKit/GameController integration
originating from the open-source Horizon codebase. The iOS path is not yet independently
built or runtime-tested from this repository.

## Build status

There is currently no iOS build workflow in `.github/workflows/`. The only workflow present
imports the source snapshot; it does not compile Rust, invoke Xcode, package an IPA or publish
a release. Do not treat upstream IPA links or upstream release artifacts as builds of this
repository.

The packaging metadata in `packaging/ios/Info.plist` still uses the display name `Horizon`
and bundle identifier `com.sparkkilyy.horizon`. The Files app document folder is therefore
still named `Horizon`. These identifiers have not yet been migrated to a new application
identity; changing the bundle identifier would affect installation and app-data migration.

Before an IPA can be considered ready, add and run a macOS/Xcode build workflow, verify the
Rust iOS target and Metal linkage, package the app, and install it on a physical iPhone or iPad.

## iOS integration

- `crates/horizon-ios`: UIKit and GameController calls (links, the Files app, pasteboard,
  haptics, alerts and controllers).
- `crates/horizon-account`: Microsoft account sign-in used by the game.
- `crates/horizon-client-input/src/touch.rs`: touch-control layout, finger tracking and
  menu gestures.
- `crates/horizon-client/src/game/touch.rs`: HUD drawing, touch-to-game input, keyboard
  integration, background handling and memory-warning integration.

## Current touch controls

- The `Use` button is always visible.
- `Interact` appears when the crosshair targets an entity.
- `Tab` maps to the player-list action.
- The existing joystick, movement, hotbar and menu controls remain in place.

These behaviors have source-level tests. The repository's Rust CI now runs the
`horizon-client-input` library test suite; the latest completed run passed. The iOS target
compile check is tracked separately and does not constitute an IPA build.

## Runtime verification still required

- Install and launch on a physical iOS device.
- Verify safe-area placement, multi-touch behavior and button hitboxes across supported
  screen sizes.
- Verify controller input, on-screen keyboard, background/foreground transitions and
  memory-warning handling.
- Measure frame time, peak resident memory, thermal behavior, battery drain and app size
  under a repeatable world and render-distance configuration.

iOS can terminate applications under memory pressure. Any claimed memory or performance
limits must be measured on-device; source inspection and a successful CI build are not
substitutes for those measurements.
