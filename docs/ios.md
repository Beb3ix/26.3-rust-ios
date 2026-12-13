# iOS implementation notes

This repository contains an iOS-specific build target and UIKit/GameController integration
originating from the open-source Horizon codebase. The iOS target has now been compiled and
packaged successfully in the repository's GitHub Actions workflow. Physical-device runtime
testing has not yet been completed.

## Build status

The repository-owned workflow `.github/workflows/ios-build.yml` runs on macOS 15 with Xcode 26.
It installs the Rust iOS target, runs touch-input and account tests, compiles the release client,
packages an unsigned IPA and uploads it as a 14-day Actions artifact.

The first successful run is
[run #49098631460](https://github.com/Obemestandoff2-ai/26.3-rust-ios/actions/runs/49098631460).
The artifact is named `26.3-Rust-iOS-unsigned-IPA`. This is not a signed distribution build:
the workflow does not use an Apple Developer certificate and does not publish a GitHub Release.
Do not treat upstream IPA links or upstream release artifacts as builds of this repository.

The app display name is `26.3 Rust iOS`; the bundle identifier remains
`com.sparkkilyy.horizon` to avoid changing the app identity and risking existing app data.
The Files document folder may still appear under the existing Horizon identity.

The successful CI build verifies compilation and IPA packaging. Before calling the app
device-ready, install it on a physical iPhone or iPad and verify launch, graphics, input,
authentication, storage and lifecycle behavior.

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
- Button positions can be edited from Options → Controls → Touch Controls. Enable Edit Touch Layout, drag a button, and use the top-left OK control to finish. Reset Touch Layout restores the defaults.
- Layout positions are versioned in `horizon-touch.txt`; the original unversioned settings remain readable. The same layout drives drawing and touch hit-testing. The editor keeps buttons inside the safe area and rejects positions that overlap other controls or the hotbar.

These behaviors have source-level tests. The successful IPA workflow ran the touch-input
and account test suites before compiling and packaging the iOS client.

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
