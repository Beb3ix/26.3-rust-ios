# iOS build and device notes

Horizon Launcher iOS is a native Rust application targeting iPhone and iPad (arm64, iOS 15+). The app opens into the launcher before Minecraft resources are installed. Minecraft 26.3 resources are downloaded only after the player selects a build and requests Play or starts installation from Settings.

## Build pipeline

The repository workflow [`.github/workflows/ios-build.yml`](../.github/workflows/ios-build.yml) runs on pushes to `main` and the active launcher development branch, and can also be started manually.

It:
- selects Xcode and the iOS SDK on macOS;
- installs the stable Rust toolchain and `aarch64-apple-ios` target;
- runs touch-input, account, launcher, profile, resource-installer, downloader and mod-discovery tests;
- builds the release iOS client;
- packages an unsigned IPA and uploads it as a temporary Actions artifact;
- optionally creates a GitHub Release when a release version is supplied to a manual run.

The IPA is **not signed for App Store distribution**. Sign it with a supported sideloading method and your own certificate. A successful CI build verifies compilation and packaging, not installation or runtime behavior on every iPhone.

## App identity

- Display name: `Horizon Launcher iOS`.
- Bundle identifier: `com.sparkkilyy.horizon` (kept stable to avoid breaking app identity and existing app data).
- Minimum OS: iOS 15.
- Supported devices: arm64 iPhone and iPad with Metal support.
- Orientations: portrait and landscape are declared for iPhone; iPad remains landscape-only.
- iPhone orientation lifecycle: the launcher requests portrait on startup, the Minecraft client requests landscape when the app transitions from `Loading` to `Ready`, and app exit requests portrait again. This uses `UIWindowScene.requestGeometryUpdate` on iOS 16+; on iOS 15, the app follows physical device rotation because scene-geometry requests are unavailable.

## iOS integration

- `crates/horizon-ios`: UIKit orientation requests and safe-area integration, GameController, document picker, links, pasteboard, haptics and alerts.
- `crates/horizon-account`: Microsoft account sign-in.
- `crates/horizon-client-input`: touch-control layout, finger tracking and menu gestures.
- `crates/horizon-client/src/game/touch.rs`: touch HUD, touch-to-game input, keyboard integration, background handling and memory-warning integration.

## Device verification checklist

Before describing a release as fully device-verified, test on physical hardware:

- install, first launch and upgrade over the previous build;
- portrait and landscape safe areas, including the launcher drawer and bottom navigation;
- offline nickname editing, keyboard presentation/dismissal and save/cancel behavior;
- Microsoft sign-in and return from the browser;
- Files document picker and `.hmod` import, validation and profile isolation;
- resource download, interrupted-download resume, extraction and retry;
- touch controls, multi-touch, controller input and in-game menus;
- background/foreground transitions, memory warnings and app termination recovery;
- frame time, peak memory, thermal behavior, battery use and storage footprint.

Do not infer performance or device compatibility from source inspection or CI alone. iOS may terminate apps under memory pressure; measure these behaviors on-device with a repeatable world and render-distance configuration.
