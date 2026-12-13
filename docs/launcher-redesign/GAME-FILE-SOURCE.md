# Minecraft 26.3 runtime archive

The iOS launcher downloads one prepared Minecraft Java 26.3 runtime archive on first launch. Runtime files are shared by profiles because the current app build supports only Minecraft 26.3; saves, settings, mods and other per-profile data remain isolated.

## Published source

The archive is hosted as a separate GitHub Release asset in this repository:

- Repository: `Beb3ix/26.3-rust-ios`
- Release tag: `runtime-26.3`
- Asset: `26.3.3.zip`
- Exact size: `895192012` bytes
- SHA-256: `472e8a9c0be17ffc1deb37181890feb76b342078f442a146a48558634ac394b2`

The installer resolves that exact release tag and asset through the GitHub Releases API. It checks the asset URL and exact size before downloading, then verifies the archive SHA-256. These values are pinned in `crates/horizon-client/src/runtime_archive.rs`; publishing a replacement archive requires updating the constants and regression tests in the same change.

The ZIP is a release asset, not a Git-tracked file and not bundled into the IPA. Do not include worlds, player data, account tokens, launcher settings, logs or other personal data.

## Automatic installation

On iOS, the resource loader checks the shared `Documents/resources` directory before loading the game's resource atlas. If either `horizon-resources.json` or `block-behaviours.json` is missing, it downloads and installs the pinned archive automatically. The first-run loading screen receives byte-level download progress.

The download is resumable. A partial archive is kept as `.horizon-resources-26.3.zip.part` in the app's Documents directory. On retry, the launcher hashes the bytes already on disk and requests the remaining HTTP byte range. If the server ignores the Range request, the launcher truncates the partial file and safely starts again; it never appends a full response to an existing partial archive.

After the complete archive passes SHA-256 verification, the installer extracts into a private staging directory. It rejects unsafe paths, symlinks and special files, duplicate destinations, excessive entry counts and expanded sizes. It then requires exactly one directory containing `horizon-resources.json`, publishes that directory as `Documents/resources`, and only then removes the previous resources directory. A failed download or extraction does not publish an incomplete runtime.

The manual resource-install action uses the same installer and targets the shared Documents directory, not the selected profile's working directory.

## Tests and verification

- `runtime_archive::tests`: pinned archive metadata, safe extraction, marker discovery, traversal rejection, duplicate-path rejection and HTTP range-resume behavior.
- `.github/workflows/ios-build.yml`: runs runtime archive tests before building and packaging the unsigned iOS IPA.

A successful source-level test or CI build does not replace a first-run download test on a physical iPhone. Verify a fresh install, progress reporting, interruption and resume, checksum failure handling, extraction, relaunch and profile switching before declaring the feature device-verified.
