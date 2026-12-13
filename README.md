<p align="center">
  <img src="docs/media/brand/icon-1024.png" alt="26.3 Rust iOS" width="128">
</p>

<h1 align="center">26.3 Rust iOS</h1>

<p align="center">
  An independent iOS adaptation of Minecraft: Java Edition 26.3, with custom touch controls and interface.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Minecraft-Java%2026.3-5D9C3F" alt="Minecraft Java 26.3">
  <a href="https://github.com/Obemestandoff2-ai/26.3-rust-ios/actions/workflows/ios-build.yml"><img src="https://github.com/Obemestandoff2-ai/26.3-rust-ios/actions/workflows/ios-build.yml/badge.svg?branch=main" alt="iOS IPA build"></a>
  <img src="https://img.shields.io/badge/platform-iOS%2015%2B-2A2470" alt="iOS 15 or later">
</p>

<p align="center">
  <a href="docs/ios.md"><b>iOS notes</b></a> ·
  <a href="LICENSE"><b>License</b></a>
</p>

**26.3 Rust iOS** is an independent community project maintained by **Beb3ix**.

This repository is developed as a separate iOS-focused project, with its own direction, interface
changes and touch-control work. It is **not an official Horizon release** and is **not affiliated
with or endorsed by the Horizon project or its maintainers**.

The project originated from the open-source [Horizon](https://github.com/horizon-rust/horizon)
codebase. The upstream foundation and contributions remain credited to their original authors;
their copyright notices and applicable license terms are preserved. Changes made in this
repository are maintained independently by Beb3ix.

> Not an official Minecraft product, and not approved by or associated with Mojang or Microsoft.
> This project does not include Minecraft code, assets or game data. You need your own legally
> obtained copy of Minecraft: Java Edition.


## Project team

- **Developer and project maintainer:** [Beb3ix](https://t.me/tadcode)
- **AI development assistant:** ChatGPT by OpenAI — assists with code review, implementation planning, documentation and CI workflows. Project ownership, technical direction and final decisions remain with Beb3ix.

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

## Requirements

- An iPhone or iPad running iOS 15 or later (arm64 with Metal; device compatibility still needs runtime verification).
- A way to sideload apps: Feather, Signulous, AltStore, SideStore or similar, with your own
  signing certificate. The IPA is unsigned.
- A computer (Windows, macOS or Linux) with the
  [Horizon launcher](https://playhorizon.dev) and a Microsoft account that owns Minecraft: Java
  Edition, to prepare the game's resources once (below).

## Install

The first repository-owned iOS build completed successfully on 2026-12-13. GitHub Actions
produced an **unsigned IPA** as a workflow artifact; it is not an App Store build and is not
signed with an Apple Developer certificate.

1. Open the [iOS IPA build workflow](https://github.com/Obemestandoff2-ai/26.3-rust-ios/actions/workflows/ios-build.yml).
2. Open a successful run and download the `26.3-Rust-iOS-unsigned-IPA` artifact.
3. Extract the downloaded ZIP, then sign the IPA with your own supported sideloading app and
   certificate before installing it.

Artifacts are temporary and expire after 14 days. No GitHub Release is published yet. The first
successful CI build confirms compilation and packaging, not installation or runtime behavior on
a physical device.

**Updating:** install the new IPA *over* the existing app, without deleting it first, using the
same certificate. iOS then keeps the app's folder: your resources, worlds and settings.
Deleting the app deletes them too, so back up your `saves` folder first if you ever need to.

## Setting up the resources

Horizon draws and plays with the files from your own copy of Minecraft, prepared by the desktop
launcher. Until the app can download them itself, copy them over from a computer once:

1. **Prepare them on the computer.** Install the [Horizon launcher](https://playhorizon.dev),
   sign in, and press **Play** once. The launcher downloads Minecraft 26.3 for your account and
   prepares it. You can close the game once it reaches the title screen.
2. **Find the prepared folder.** It is the `26.3` folder inside the launcher's version folder:

   | System | Folder |
   |---|---|
   | Windows | `%APPDATA%\horizon-launcher\versions\<version>\.local\horizon-client\26.3` |
   | macOS / Linux | `.local/horizon-client/26.3` inside the launcher's `versions/<version>` folder |

   `<version>` is the Horizon version you played, for example `nightly-2026-10-28-…`.
3. **Clean it.** Delete any `*.log` files inside it. They are the computer's game logs and don't
   belong on the phone.
4. **Copy it to the phone** and rename it to `resources`, so that you end up with
   **On My iPhone › Horizon › resources**. Any of these works:
   - **Windows:** the Apple Devices app (or iTunes) → your iPhone → Files → Horizon → drag the
     folder in.
   - **Mac:** Finder → your iPhone → Files → Horizon → drag the folder in.
   - **iCloud Drive:** copy the folder to iCloud Drive, then move it into the Horizon folder with
     the Files app.
5. **Open Horizon again.** It loads to the title screen.

The resources must match the game's version. If a new Horizon build needs newer ones, the app
says so: repeat these steps with the matching launcher version.

## Controls

Bedrock-style touch controls with split controls:

| Control | What it does |
|---|---|
| Left of the screen | Floating joystick; push it fully forward to sprint |
| Anywhere else | Drag to look; tap to use or place; hold to break |
| Jump, Sneak, » | Jump, sneak (hold to go down while flying or swimming), sprint |
| Hotbar | Tap to select, hold to drop; **…** opens the inventory |
| Top right | Perspective, chat, pause (hold pause for the debug screen) |
| Menus | Tap to click, drag to scroll, hold for right click; **X** closes |

Change look sensitivity, button size and opacity, and haptics under **Options › Controls › Touch
Controls**. Bluetooth and MFi controllers work too, with Horizon's Bedrock controller layout.

## Multiplayer

- **Works without an account:** single player, LAN worlds by address (Direct Connect), Play with
  Friends codes, and offline-mode servers.
- **Online-mode servers** need Microsoft sign-in under **Options › Horizon Settings › Microsoft
  Account**. A build signs in only when it was made with an approved Microsoft app ID
  ([docs/microsoft-account.md](docs/microsoft-account.md)); until then the screen says sign-in
  isn't configured.

## Limits

- LAN worlds aren't found automatically: iOS allows multicast only for apps with Apple's restricted
  entitlement. Join by address instead.
- Code mods need a JIT compiler, which iOS doesn't allow: only content mods, resource packs and
  data packs work.
- iOS closes apps that use too much memory. Horizon starts at render distance 6 and lowers it when
  iOS warns about memory.

## Privacy

Your game files stay on your devices. The app's folder holds your resources, worlds, settings and
logs. The Microsoft sign-in is kept in the app's private Library folder, not in the folder the
Files app shows. Never upload your `resources` folder or logs anywhere public. This repository's
pre-commit check (`tools/check_public_tree.py`) keeps them out of commits.

## The game underneath

The following parity figures describe the upstream Horizon codebase and have not been independently
re-run for this repository. They are not a current test report for this iOS project.
This is its audit, copied as it stood when the fork was made (`tests/test_parity.py` keeps the
percentage in sync with the table):

### Java parity: 100%


Each subsystem scores 0 (absent), 0.25 (started, not playable), 0.5 (playable,
major vanilla features missing), 0.75 (playable, mostly complete) or 1 (complete
and verified against vanilla by differential tests). The percentage is the
average; `tests/test_parity.py` keeps it in sync with this table. Last audited
2026-10-13 against the harness results: all 281 harnesses pass on Linux, each
rerun whenever one of its inputs changed, and the Mac mini now runs every one of
them too (Rust uses Java's own float maths on each platform).

| Subsystem | Score | Main gaps |
| --- | ---: | --- |
| Window, input and game loop | 1 | None: the game loop, options, camera, auto-jump, toggle sprint/sneak, local input and the frame limiter match vanilla |
| Assets and resources | 1 | None: item models match vanilla over 196,290 stacks and the client draws every item through them; the resource pack screen matches vanilla's drawing over 3,000 sessions of clicks, scrolling and searching, its incompatibility confirmation included |
| Network protocol and multiplayer | 1 | None: joins vanilla servers; the dedicated server (`--dedicated`) matches vanilla's files, status ping, login, configuration, play, chunks, chat, recipes, advancements and command tree, a client built from vanilla's packet code joins it, Horizon joins a vanilla server, and LAN discovery matches over 462 cases (offline mode only) |
| Chunk storage and palettes | 1 | None: client and saves share paletted containers, identical to vanilla over 266 scenarios |
| Section meshing | 1 | None: 112 scenes and over a million quads identical to vanilla |
| Rendering | 1 | None: entity models, block entity renderers (407 cases, End portals, gateways and the loom's banner preview included) and their animations (296 cases, End gateway beams included), the HUD overlays (2,200 states), the recipe book (600 states), the player list, subtitles and the world border match vanilla |
| Lighting | 1 | None: saved and relit light matches vanilla, slabs and stairs included |
| World generation | 1 | None: 2,352 whole chunks over 225 structure sites, in all three dimensions, identical to vanilla |
| Region files and saves | 1 | None: saves round-trip with vanilla, and worlds from 1.8 to 26.2 upgrade as vanilla's DataFixers do, superflat worlds included; old options.txt and hotbar.nbt files are upgraded too |
| Entities and physics | 1 | None: attributes, dimensions, death loot, spawn rules, natural spawning (15,500 cases), raids and patrols (1,900 cases), spawned mobs' gear, enchantments and state (`finalizeSpawn`, 24,000 cases) and mob AI (92 scenarios: villager breeding and gossip, the warden, ghastlings and copper golems included) match vanilla |
| Interaction and inventory | 1 | None: menu clicks match over 8,000 click sequences, the loom and the crafter included; recipe book placement (6,000 cases), its buttons (1,200), the saved book (1,500) and the loom and crafter screens (1,600) match vanilla |
| Menus, HUD and chat | 1 | None: every command runs as vanilla (758 commands over 39,685 parsed inputs), scoreboards and teams match (81,000 operations), the player list matches over 872,000 draw calls with heads drawn from players' skins (authlib's textures, SkinManager's lookup, legacy skin conversion), and the chat matches focused and scrolled; the resource pack screen (selection over 4,000 cases, drawing and its incompatibility confirmation over 3,000 sessions) and the chat input with its command suggestions, usage lines, Tab completion and history (3,000 sessions on vanilla's client command tree) match vanilla |
| Audio | 1 | None: the sound engine, sound events, music, situational music, ambience and subtitles match vanilla |
| Block behaviours and ticking | 1 | None: block updates, random ticks, redstone, dispensers (6,000 cases), crafters (4,000 crafts), block entity removal (containers spill, 4,000 cases), copper golem chest sorting and the sculk family (435 scenarios: shrieker warnings and warden summoning included) match vanilla |

## Building

The repository-owned workflow [`.github/workflows/ios-build.yml`](.github/workflows/ios-build.yml)
builds the iOS Rust target on macOS, runs touch-input and account tests, packages an unsigned IPA,
and uploads it as a 14-day Actions artifact. The first successful run is recorded
[here](https://github.com/Obemestandoff2-ai/26.3-rust-ios/actions/runs/49098631460).
The workflow does not publish a GitHub Release or provide Apple Developer signing.
Physical-device installation and runtime verification remain outstanding. See
[docs/ios.md](docs/ios.md) for implementation notes. The original codebase and its history are
documented at [Horizon](https://github.com/horizon-rust/horizon); see also [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT: see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Upstream
copyright notices and third-party license terms remain applicable and are preserved.
