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

The iOS launcher now installs the pinned archive automatically when the shared `Documents/resources` folder is missing or incomplete. The installer resolves the `runtime-26.3` GitHub Release, checks the exact asset name and byte size, downloads `26.3.3.zip`, verifies its SHA-256, safely extracts it into a staging directory, finds the unique `horizon-resources.json` root, and atomically replaces `Documents/resources` only after validation.

The download uses a persistent `.part` file. If the connection or app is interrupted, the next attempt hashes the existing bytes and requests the remaining HTTP range; a server that ignores Range causes a clean restart rather than corrupt append. The first-run loading screen receives byte-level progress. Manual retry uses the same installer and writes beside the shared resources directory, never inside a selected profile.

Pinned release asset:
- Tag: `runtime-26.3`
- Archive: `26.3.3.zip`
- Size: `895192012` bytes
- SHA-256: `472e8a9c0be17ffc1deb37181890feb76b342078f442a146a48558634ac394b2`

The archive is a GitHub Release asset, not a Git-tracked file and not bundled into the IPA. Runtime installation and archive validation tests live in `crates/horizon-client/src/runtime_archive.rs`; the iOS workflow runs them before packaging.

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
