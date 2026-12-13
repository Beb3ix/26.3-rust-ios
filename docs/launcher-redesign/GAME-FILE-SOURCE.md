# Minecraft 26.3 runtime release source

This repository can host the runtime archive as a separate GitHub Release. Keep runtime assets out of the Git history and out of the IPA release.

## Planned upload contract

Create a GitHub Release with tag `runtime-26.3` and attach:

- `minecraft-26.3-runtime.zip` — the complete runtime directory, archived with paths relative to the runtime root.
- `runtime-manifest.json` — metadata for the archive, including schema version, Minecraft version, exact byte size and SHA-256.

The archive must contain the runtime directory contents at its root (for example `assets/`, `libraries/`, `versions/` and the required version metadata), not an extra enclosing folder.

## Important limits and safety

- Each GitHub Release asset must be smaller than or equal to GitHub's 2 GiB per-file limit. If the archive exceeds that, do not upload it as one asset; split the runtime into multiple independently verifiable archives and use a manifest listing each archive.
- Do not commit the archive to the repository's Git tree.
- Do not include personal data, launcher settings, account tokens, saved worlds or other user data.
- The installer must reject absolute paths, `..` traversal, symlinks, duplicate destinations, excessive entry counts and unreasonable expanded sizes.
- Verify the archive's exact byte size and SHA-256 before extraction.
- Extract into a staging directory and only publish the runtime after the complete extraction and validation succeeds.

## Current implementation status

The app currently has verified per-file HTTPS downloads and GitHub Release manifest lookup in `crates/horizon-client/src/game_download.rs`. It does **not** yet download or safely extract a ZIP runtime archive, and the profile UI does not yet invoke the downloader automatically. The archive installer and UI integration are required before the release can be consumed by the app.

## Release upload

After the archive installer is implemented, upload both assets to a GitHub Release in this repository. Use a separate tag such as `runtime-26.3`; do not reuse the app's IPA release tag.


## Exact release asset format

Publish both assets on tag `runtime-26.3`:

`runtime-manifest.json`:
```json
{
  "schema_version": 1,
  "minecraft_version": "26.3",
  "source_name": "Beb3ix Minecraft 26.3",
  "archive_asset": "minecraft-26.3-runtime.zip",
  "size_bytes": 123456789,
  "sha256": "REPLACE_WITH_64_CHARACTER_SHA256"
}
```

Replace the example size and hash with the actual ZIP byte size and SHA-256. The ZIP must contain the complete runtime tree at its root. Do not include saves, account data, tokens, or launcher configuration. Keep each release asset at or below 2 GiB; larger runtimes need multiple archive parts and a future multi-part manifest extension.
