# PojavLauncher / Amethyst iOS UI port

This document tracks the UI reference and port into Horizon. Pojav and Amethyst are UIKit references; Horizon remains a Rust/wgpu launcher and does not import their Java game runtime.

## Upstream source and license

- Upstream: https://github.com/PojavLauncherTeam/PojavLauncher_iOS
- Pinned source revision reviewed for this port: `1eeab5c1ee6f80991e09cc411054419374852cff`
- Upstream license: GNU General Public License v3.0 (GPL-3.0-only).
- The upstream `LICENSE` file and copyright notices must accompany any copied or adapted source files.
- Any distributed combined work containing adapted GPL-covered code must be reviewed and distributed in compliance with GPL-3.0. The repository's existing MIT notice must not be used to relicense those files.

## UI source files reviewed

| Pojav source | UI behavior to port | Horizon destination |
|---|---|---|
| `Natives/LauncherMenuViewController.m` | Main menu, account shortcut, navigation items and status area | Native launcher navigation and header |
| `Natives/LauncherSplitViewController.m` | Adaptive sidebar / detail layout for portrait and landscape | Responsive launcher shell |
| `Natives/LauncherProfilesViewController.m` | Grouped profile list, instance settings rows, create action, selection and deletion | Builds screen |
| `Natives/LauncherProfileEditorViewController.m` | Profile editor sections, pickers and editable fields | Build editor |
| `Natives/LauncherPreferencesViewController.m` and `Natives/PLPrefTableViewController.m` | Grouped settings, switches, selection rows and detail pages | Settings screens |
| `Natives/AccountListViewController.m` | Account list and account selection UX | Account screen |

## Porting boundary

Pojav's screens are Objective-C/UIKit view controllers. Horizon's current launcher is drawn by the Rust/wgpu HUD and its state is owned by `crates/horizon-client/src/game/startup_menu.rs`. The UIKit controllers cannot be dropped into the Rust renderer unchanged: they depend on Pojav-specific Objective-C classes, preferences, profile models, Java runtime management and application navigation.

The port therefore reuses/adapts only the UI implementation patterns and self-contained presentation code where technically compatible. Horizon's own `ProfileStore`, Microsoft/offline authentication, `.hmod` manager, resource installer and Rust game runtime remain the source of truth. No Java/JNI/JIT/LWJGL/Forge/Fabric/Quilt runtime or Pojav profile model is to be introduced.

## Visual and interaction targets

1. Pojav-style adaptive navigation: sidebar on wide layouts, compact navigation on iPhone portrait.
2. Native-feeling header with Horizon branding and account entry.
3. Grouped build list with selected state, version subtitle, create/edit/delete actions.
4. Dedicated build editor with grouped sections and selection controls.
5. Grouped settings rows, switches, pickers and detail pages.
6. Account list / account state presentation.
7. Keep Horizon's dark palette and restrained blue/teal accents; replace Pojav branding and assets.

## Implementation and verification

- Preserve all current Horizon actions and profile-scoped storage.
- Do not copy Pojav runtime, authentication, downloader or Java integration.
- Mark every copied/adapted source file with its upstream path, copyright notice and GPL-3.0 license header.
- Add the complete upstream GPL-3.0 license text before adding any copied source files.
- Build and run the iOS target after each UI integration stage; a Rust-only host test is not a substitute for an iPhone layout check.


## Amethyst source review

- Upstream: https://github.com/AngelAuraMC/Amethyst-iOS
- The user-provided source archive was inspected. Its embedded Git revision was not available, so this review is attributed to the supplied source snapshot rather than an invented commit hash.
- Upstream license: GNU General Public License v3.0 (GPL-3.0).
- The archive contains the UIKit implementation files listed below. The source is Objective-C/UIKit and is not directly linkable into Horizon's Rust/wgpu renderer.

| Amethyst source | Observed UI pattern | Horizon port target |
|---|---|---|
| `Natives/LauncherSplitViewController.m` | Switches between overlay sidebar in portrait and tiled split view in landscape; honors hidden-sidebar preference | Adaptive navigation shell |
| `Natives/LauncherMenuViewController.m` | Table-driven destinations, selected-row state, account shortcut and status toolbar | Navigation drawer and account shortcut |
| `Natives/LauncherProfilesViewController.m` | Inset-grouped table, separate instance/profile sections, create menu, profile subtitle and swipe deletion | Builds list and profile actions |
| `Natives/LauncherProfileEditorViewController.m` | Grouped editor sections, text fields, version picker and Done/Close actions | Build editor |
| `Natives/AccountListViewController.m` | Account rows with username/type/avatar, add-account row, selection and swipe deletion | Account manager |
| `Natives/LauncherPreferencesViewController.m` | Grouped preferences and detail navigation | Settings |

### Porting rules

1. Reproduce the screen hierarchy, navigation behavior, grouped lists, editor flows and interaction patterns as closely as the Horizon renderer permits.
2. Keep Horizon's existing `ProfileStore`, account storage/authentication, per-profile `.hmod` storage, runtime installer and game startup pipeline.
3. Do not import Amethyst's Java/JNI/JIT/LWJGL runtime, authentication backend, profile model or downloader into Horizon.
4. Any actual copied/adapted GPL-covered source must retain its copyright notices and be distributed under GPL-3.0-compatible terms, with the complete license and corresponding source obligations handled before distribution. A visual/behavioral reimplementation does not require pretending UIKit source can compile as Rust.
5. Keep the existing game launch path isolated from launcher UI changes.

## Port progress

- [x] Inspect the supplied Amethyst UIKit source snapshot and identify the navigation, profile, editor, account and preferences controllers.
- [x] Share one compact-sidebar geometry helper between navigation drawing and pointer hit-testing; add a regression test that checks all five destinations fit in a 291-point landscape viewport.
- [ ] Replace the fixed-coordinate home screen with responsive grouped layout.
- [ ] Replace the builds screen with a scrollable grouped profile list and separate profile editor flow.
- [ ] Rebuild account and settings screens as grouped, scrollable sections.
- [ ] Validate portrait and landscape layouts on an actual iPhone.


## 2026-12-15 UI-only iteration

The current user priority is launcher interface work only. Mod-manager feature work is paused; do not start new .hmod functionality until the UI pass is complete.

- [x] Replace the misleading "Minecraft Java" home subtitle with the actual Horizon Rust 26.3 identity.
- [x] Add an active-account identity chip to the home header on sufficiently wide layouts, while keeping it clear of the hamburger navigation control.
- [x] Add a compact initial/avatar tile to the selected-build card.
- [ ] Continue with a responsive Pojav-style home layout and clear profile/Play hierarchy.
- [ ] Rebuild the profile list/editor, account screen and categorized settings.
- [ ] Verify portrait and landscape layouts and all hit targets on a physical iPhone.
- [ ] Run formatting, Rust and launcher regression checks after the UI changes.


### Follow-up: compact account and settings layouts

- [x] Reflow the Horizon settings cards on short landscape screens; the game-settings and resource-install actions now use shared geometry for drawing and hit-testing.
- [x] Compress the local-account card on compact landscape screens and move the Microsoft section below it, preventing the sign-in/sign-out action from overlapping the section heading.
- [x] Add regression tests for compact account-section bounds and settings action visibility/hit-region separation.
- [ ] Continue replacing fixed-position page content with shared responsive layout helpers.
- [ ] Complete the profile editor and account/settings visual pass, then run formatter and Rust tests in CI or a local Rust environment.

- [x] Limit profile-name line length according to available card width so long names cannot collide with the selected-build badge on narrow phones; add a geometry regression test.


### Follow-up: profile editor interaction pass

- [x] Centralize profile-name dialog geometry so the drawn dialog, text-input focus region and Cancel/Save hit targets share the same dimensions.
- [x] Add a dimmed backdrop to distinguish the profile editor from the Builds screen and improve modal focus.
- [x] Add regression coverage for dialog bounds and action placement in compact landscape and portrait viewports.
- [ ] Verify keyboard presentation/dismissal and modal layout on a physical iPhone.
- [ ] Finish the grouped profile editor sections and complete the home-screen responsive redesign.

- [x] Replace the remaining Java-era home footer label with the correct Horizon Rust 26.3 product identity.
- [x] Give the no-selected-build state a full profile card and clear next-step guidance instead of a floating text line.
- [x] Clarify the selected profile subtitle with its Minecraft version and isolated profile storage.


### Follow-up: navigation drawer redesign

- [x] Refresh the drawer header with the Horizon Rust 26.3 product identity and a launcher-ready status strip.
- [x] Add distinct navigation markers and stronger selected-destination contrast.
- [x] Turn the account footer into an explicit shortcut; its tap region now routes to the Account page.
- [x] Keep the five primary destination hit regions and compact-landscape geometry aligned.
- [ ] Verify drawer gestures, tap targets and footer shortcut on physical iPhone sizes.


### Builds page interaction pass — 2026-12-15

- Unified build action hit-testing with the actual four-card layout: the 8 px visual gaps are no longer treated as clickable action areas.
- Create action hitbox now uses the same explicit 104 px card bounds as its rendered button.
- Selected-build actions render in a disabled visual state when no profile is selected; tapping the bar reports that a build must be selected rather than opening a misleading action.
- Added regression coverage for all four action cards, their edges, inter-card gaps, and out-of-bounds taps.
- No mod-management behavior was changed.


### Builds screen — responsive list and editor feedback

- Added width-aware Builds subtitles so the profile count does not collide with the Create action on narrow iPhones.
- Replaced the empty-list placeholder with a structured empty-state card that explains how to create the first build and what profile isolation means.
- Added a proportional scrollbar thumb for long profile lists; its geometry follows the visible-row count and current scroll offset.
- Centralized profile scroll clamping and reused it for wheel scrolling, drawing and row hit-testing so viewport changes cannot leave the list on an invalid page.
- Made the selected profile state more legible with a compact badge surface.
- Added live character-count feedback to the profile-name/offline-name editor and unified the input limit used by IME input with the displayed limit.
- Long status messages are clipped to a width-aware character budget rather than spilling across the screen.
- Added regression tests for responsive subtitles, scrollbar bounds/progress, scroll clamping and editor character limits.
- Scope remains UI-only: no mod-manager behavior or game startup path was changed.


### Compact-screen polish and CI regression fixes — 2026-12-15

- Fixed the ambiguous floating-point type in the profile-name dialog geometry test; the latest Linux workflow had stopped at this compile error before running startup-menu tests.
- Truncated the selected build name on the Home card using the same width-aware character budget as the Builds list, preventing long names from overrunning the card on narrow phones.
- Separated the drawer's account shortcut label from the account-type caption so the two lines no longer paint over one another.
- Kept the drawer account destination explicit and preserved the account type as secondary metadata.
- Scope remains launcher UI only; mod-management functionality and runtime behavior were not changed.


### Ultra-compact Settings layout — 2026-12-15

- Added a dedicated layout below 350 px viewport height so both Settings cards and their action buttons fit above the persistent bottom navigation.
- Hid secondary explanatory copy only in this ultra-compact mode; section titles and both primary actions remain visible and tappable.
- Extended geometry regression coverage to 280, 291, 320, 349 and 350 px boundaries as well as standard phone/tablet heights.
- Reused the same geometry helper for rendering and pointer hit-testing; no settings behavior or game runtime code was changed.


### Home loading-state cleanup — 2026-12-15

- Removed the duplicate progress percentage and second progress bar from inside the Play button; the detailed stage/percentage and primary progress bar remain in the dedicated status area.
- The Play control now keeps a stable short loading label while resources are being prepared.
- Added a shared progress-layout fit check so the status area is hidden when there is not enough vertical clearance (notably the 390 px layout) instead of painting over the selected-profile card.
- Added geometry regression coverage for compact landscape and portrait heights.
- No resource installation or game startup behavior was changed.


### Account card overflow protection — 2026-12-15

- Added width-aware clipping for connected Microsoft account names and authentication hints/errors so long values cannot spill outside compact account cards.
- Reused the same clipping helper for both signed-in and sign-in-pending/error states.
- Added regression coverage for compact, medium and wide card widths, including ellipsis behavior.
- No authentication flow, token handling, account persistence or runtime behavior was changed.


### Visual system pass — 2026-12-15

- Introduced a shared deep-navy page background with a restrained top-to-bottom gradient and subtle upper highlight.
- Added reusable card and action-surface drawing helpers so the home header, selected build, build rows, account panels, settings panels, navigation drawer and primary actions share one visual language.
- Shifted the accent system from mixed charcoal/green panels toward a consistent teal/blue hierarchy while retaining clear status colors for errors and enabled/disabled states.
- Preserved existing geometry and pointer hit regions; this pass changes rendering only.
- No mod functionality, authentication flow, resource installation or game runtime behavior was changed.
- Remaining visual work: unify secondary buttons and modal surfaces, improve typography/spacing hierarchy on every page, and verify on physical iPhone portrait/landscape layouts.


### Shared action-surface pass — 2026-12-15

- Replaced flat fills with the shared raised gradient button primitive on the offline-account edit action, Microsoft sign-out action, game-settings action and resource-install action.
- Applied the same raised surface treatment to profile editor Cancel/Save actions, with neutral and success color hierarchies.
- Kept each button's original x/y/width/height and text baseline; pointer hit regions and action behavior are unchanged.
- This is a rendering-only UI pass. No account flow, resource installation, profile persistence or game runtime code was changed.


### Modal and account visual consistency — 2026-12-15

- Converted Microsoft device-code, sign-in and cancel actions to the shared raised button treatment.
- Replaced flat surfaces on the offline-name, profile-editor and build-deletion dialogs with the shared card primitive; the deletion dialog keeps its warning accent.
- Converted profile-editor Cancel/Save controls to the shared neutral/success button palette.
- Preserved existing dialog geometry, labels, pointer regions and all underlying account/profile actions.
- This remains a renderer-only change; no authentication, profile persistence, deletion or runtime code was changed.


### Launcher shell visual consistency — 2026-12-15

- Replaced the flat hamburger trigger with the shared raised gradient action surface.
- Reused the shared card primitive for the signed-in account chip and selected-build avatar tile on the Home screen.
- Applied the shared card surface to the offline-name editor input field, including its blue focus/accent rail.
- Kept all element bounds, text baselines, touch hit regions and action callbacks unchanged; this is rendering-only.
- No account, profile, resource-installation, mod or game-runtime behavior was modified.


### Account identity labels — 2026-12-15

- Home-shell and navigation-drawer account chips now use a shared truncation helper that appends an ellipsis when a long identity does not fit.
- Added regression coverage for short labels, long Latin labels, Cyrillic labels and empty labels.
- This keeps the account identity legible without changing authentication state, account selection or navigation hitboxes.


### Home status text fit — 2026-12-15

- Replaced fixed character truncation for resource-install status messages with a width-aware budget for compact, medium and wide launcher cards.
- Added ellipsis when a status message exceeds the available budget, preventing raw truncation mid-word/line from looking like a broken label.
- Added regression coverage for all width tiers and the ellipsis behavior.
- Rendering-only change: resource installation, progress reporting and Play action behavior are unchanged.


### Home profile label fit — 2026-12-15

- Reused the launcher ellipsis helper for the selected build name on Home, so long names are clipped visibly rather than cut off mid-string.
- The width-tier character budget remains shared with the existing profile label layout.
- Rendering-only; selected profile state, navigation, build actions and runtime behavior are unchanged.


### Pixel-accurate build typography — 2026-12-15

- Added a glyph-width clipping helper that measures the rendered atlas text instead of estimating fit by character count.
- Applied it to the selected build name on Home, build names in the Builds list, and build version/detail labels.
- Reserved the selected-state badge width before clipping build names, preventing the name and badge from competing for the same horizontal space.
- This improves fit across Cyrillic/Latin labels and narrow phone widths without changing card geometry, hitboxes, profile selection, or launch behavior.


### Builds action-bar visual pass — 2026-12-15

- Replaced the four flat build-management action fills with the shared raised gradient button primitive.
- Added distinct neutral, rename, destructive-delete and launch color hierarchies; the disabled state uses a muted neutral gradient.
- Preserved the four-column layout, button bounds, text baselines, spacing and pointer hit-testing.
- No profile operation, deletion confirmation or game launch behavior changed.


### Build-card metadata hierarchy — 2026-12-15

- Replaced the verbose build-version subtitle with a compact two-part metadata row: a subdued MINECRAFT label and a dedicated version chip.
- The version chip measures its rendered label, caps its width for compact devices, and clips unusually long version strings rather than expanding the card.
- Preserved the profile row height, selected-state badge, card spacing and touch target geometry.
- This is a presentation-only change; profile version values, storage layout and launch selection are unchanged.

### Responsive Home account shortcut — 2026-12-15

- Made the active-account chip available from the Home header on medium-width iPhone layouts, not only wide screens.
- Compact layouts use a single-line identity chip with pixel-accurate clipping; wider layouts retain the account-type caption.
- The chip now opens the Account page directly. Drawing and pointer handling share one geometry helper so the visible surface and tap target stay aligned.
- Added regression coverage for supported viewport widths, chip sizing and separation from the Horizon title.
- Authentication state, offline nickname storage and Microsoft sign-in behavior are unchanged.

## iPhone layout baseline — 390 × 844 pt

The primary portrait reference device uses a 390 × 844 pt logical viewport (Super Retina XDR, 6.1-inch class). Its 2532 × 1170 physical-pixel panel and 460 ppi density are hardware characteristics; launcher layout coordinates must use the renderer's logical UI coordinate space, not raw panel pixels.

- Treat 390 × 844 pt as the primary portrait regression viewport.
- Keep the header, navigation trigger and account affordance inside the top safe area.
- Keep the primary Play action and selected-build controls clear of the bottom safe area and each other.
- Use width-aware clipping/wrapping for account names, build names, version labels and status messages; never allow text to cross card boundaries.
- Keep touch targets comfortably tappable and ensure drawn bounds match hit-test bounds.
- Preserve the Pojav reference's hierarchy (toolbar, clear action rows, selected build and persistent Play affordance), but adapt it to a portrait-first Horizon layout rather than scaling the landscape screenshot.
- Retain a separate compact-landscape regression viewport; portrait and landscape must not share hard-coded vertical positions when their available heights differ.
