<p align="center">
  <img src="docs/media/brand/icon-1024.png" alt="Horizon Launcher iOS" width="128">
</p>

<h1 align="center">Horizon Launcher iOS</h1>

<p align="center">
  A native Rust-based Minecraft launcher for iPhone and iPad.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Minecraft-26.3-5D9C3F" alt="Minecraft 26.3">
  <img src="https://img.shields.io/badge/platform-iOS%2015%2B-2A2470" alt="iOS 15 or later">
  <a href="https://github.com/Beb3ix/26.3-rust-ios/actions/workflows/ios-build.yml"><img src="https://github.com/Beb3ix/26.3-rust-ios/actions/workflows/ios-build.yml/badge.svg?branch=main" alt="iOS IPA build"></a>
</p>

**Horizon Launcher iOS** is an independent launcher project maintained by [Beb3ix](https://github.com/Beb3ix). It brings the Rust-based Horizon Minecraft client to iOS with a mobile-first launcher, per-build profiles, offline and Microsoft account options, mod-package management, and touch controls.

The launcher currently targets **Minecraft 26.3 only**. Support for other game versions is not included in this release.

> This is an independent community project. It is not an official Minecraft, Mojang, Microsoft, or Horizon project and is not endorsed by those organizations or the upstream Horizon maintainers.
>
> Minecraft is not included. You must use game resources that you are legally entitled to use.

## Project team

- **Developer and project maintainer:** [Beb3ix](https://t.me/tadcode)

For project updates and contact: [t.me/tadcode](https://t.me/tadcode).

## TAD Project

<p align="center">
  <img src="docs/media/tad-project-logo.svg" alt="TAD Project — The Axioma Dev Project" width="420">
</p>

**The Axioma Dev Project** is the umbrella identity for the independent development work and creative projects maintained by Beb3ix.

### TAD participants

- [@Beb3ix](https://t.me/Beb3ix) — project lead
- [@Cassreed](https://t.me/Cassreed)
- [@Rinakuro](https://t.me/Rinakuro)
- [@Ketayashi](https://t.me/Ketayashi)
- [@Qwwsp1ch](https://t.me/Qwwsp1ch)
- [@Kirizumu](https://t.me/Kirizumu)
- [@Futoyaba](https://t.me/Futoyaba)
- [@fuji_koba](https://t.me/fuji_koba)
- [@Hinata_Koba](https://t.me/Hinata_Koba)
- [@N1samoki](https://t.me/N1samoki)
- [@Samotash](https://t.me/Samotash)
- [@Takoyaba](https://t.me/Takoyaba)
- [@Sakomori](https://t.me/Sakomori)
- [@Yominoshi](https://t.me/Yominoshi)
- [@Nisamori](https://t.me/Nisamori)

## Features

- Portrait-first iPhone launcher; the Minecraft game session requests landscape orientation on iOS 16 and later.
- Separate build profiles and per-profile game data.
- Offline profile with an editable player name.
- Optional Microsoft sign-in for online-mode servers.
- On-demand Minecraft 26.3 resource installation; the launcher opens before resources are downloaded.
- Resource archive validation, resumable downloads where supported, and safe extraction.
- `.hmod` package import, inspection, enable/disable and removal for the selected profile.
- Touch controls and controller support in the game client.
- Automated Rust, launcher regression and iOS build workflows.

## Requirements

- iPhone or iPad with iOS 15 or later (arm64).
- A supported sideloading tool and signing method. The CI-generated IPA is not signed for App Store distribution.
- Internet access for the initial game-resource download and Microsoft sign-in.
- Sufficient free storage for the resource archive (approximately 895 MB) and its extracted files.

Device compatibility, performance and game behavior can vary. A successful CI build is not a substitute for testing on a physical device.

## Installation

1. Open the [Releases page](https://github.com/Beb3ix/26.3-rust-ios/releases).
2. Download `Horizon-Launcher-iOS.ipa` from the release assets.
3. Sign the IPA with your own supported sideloading method and install it.
4. Launch Horizon Launcher and create or select a build.

The IPA is unsigned for App Store distribution. Do not expect it to install without signing.

## First launch and game resources

The launcher does not bundle Minecraft game resources. It can start and display its interface without them.

On iPhone, the launcher requests portrait orientation. When the Minecraft client takes over, it requests landscape; when the app is exiting, it requests portrait again. iOS 15 does not expose the scene-geometry rotation API, so on that version orientation follows the device's rotation.

1. Open **Builds** and create a build, or select the existing build.
2. Return to **Home** and press **Play**.
3. The launcher downloads and installs the pinned Minecraft 26.3 resource archive on demand.
4. Wait for download and extraction to finish, then launch the game.

The initial download is approximately 895 MB and extraction requires additional free storage. The installer validates the archive and extracted resource layout before marking installation complete. If a download is interrupted, press **Play** again to retry or resume when the server supports range requests. You can also use **Settings → Install Minecraft 26.3 resources**.

Worlds, settings and mods are stored in the selected build's profile directory. Back up important worlds before reinstalling or removing the app.

## Accounts and multiplayer

- **Offline profile:** edit the local player name for single-player and offline-mode servers.
- **Microsoft account:** optional sign-in for servers that require authenticated online-mode accounts.
- A Microsoft sign-in flow may require the project’s configured application ID and a valid Microsoft account.

LAN discovery may be limited by iOS networking permissions. If a world is not discovered automatically, use Direct Connect with its address.

## Mods

The launcher can import and manage `.hmod` packages in the currently selected build. Packages are validated before import; duplicate IDs and conflicting destination files are rejected rather than overwritten.

This does not mean that every Java Edition mod is supported. iOS does not provide unrestricted JIT execution, so code mods that require a JVM/JIT are outside the scope of this launcher. Check the package's compatibility before installing it.

## Building from source

The project is a Rust workspace. The iOS workflow is defined in [`.github/workflows/ios-build.yml`](.github/workflows/ios-build.yml).

The workflow:
- installs the stable Rust toolchain and `aarch64-apple-ios` target;
- runs the launcher, account, profile, resource-installer, downloader and mod-discovery tests;
- builds the iOS arm64 client;
- packages an unsigned IPA and uploads it as a GitHub Actions artifact.

To build locally, use a macOS environment with Xcode and the iOS SDK installed, then follow the repository workflow for the exact target and feature flags. The CI artifact is temporary; published release assets are the stable download location.

## Project structure

- `crates/horizon-client` — client, launcher UI, profiles, resource installer and mod management.
- `crates/horizon-ios` — iOS platform integration.
- `crates/horizon-client-input` — input handling and touch controls.
- `packaging/ios` — iOS application metadata.
- `docs/` — platform notes, design references and project documentation.
- `.github/workflows/` — automated checks and IPA packaging.

## Privacy and troubleshooting

Game resources, worlds, settings, profile data and logs are stored locally in the app's data container. Treat logs and account data as private; do not publish them in issues or commits.

If the launcher cannot install resources:
- check the network connection and available storage;
- return to **Home** and press **Play** again;
- verify that the selected build has a writable profile directory.

If the app fails to start or behaves unexpectedly, include the iOS version, device model, launcher build number and a sanitized log when reporting the issue. Never share Microsoft tokens, account credentials or private world files.

## Credits and licensing

Horizon Launcher iOS is based on the open-source [Horizon](https://github.com/horizon-rust/horizon) codebase. Upstream authors and third-party components retain their applicable copyrights and license terms.

This repository includes its [MIT license](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md). Review those files before redistributing source or binaries.
