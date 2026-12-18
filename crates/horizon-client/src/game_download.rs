//! Download verified Minecraft runtime files from a user-configured HTTPS source.
//!
//! The source publishes a JSON manifest; the app does not hard-code a CDN or
//! depend on Mojang endpoints. Every file is checked for its declared size and
//! SHA-256 before it becomes visible in the selected profile.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const DOWNLOAD_MANIFEST_SCHEMA: u32 = 1;
pub const DOWNLOAD_RUNTIME_VERSION: &str = "26.3";
const MAX_MANIFEST_BYTES: u64 = 2 * 1024 * 1024;
const MAX_MANIFEST_FILES: usize = 10_000;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// JSON document hosted by the configured source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadManifest {
    pub schema_version: u32,
    pub minecraft_version: String,
    /// Human-readable source label shown by the launcher.
    pub source_name: String,
    pub files: Vec<DownloadFile>,
}

/// One immutable file object in the source manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadFile {
    /// Relative path inside the profile's game directory (for example assets/indexes/26.json).
    pub path: String,
    /// Absolute HTTPS URL served by the configured source.
    pub url: String,
    pub size_bytes: u64,
    /// Lowercase or uppercase hexadecimal SHA-256.
    pub sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadReport {
    pub downloaded_files: usize,
    pub downloaded_bytes: u64,
}

impl DownloadManifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != DOWNLOAD_MANIFEST_SCHEMA {
            return Err(format!(
                "Unsupported download manifest schema {}.",
                self.schema_version
            ));
        }
        if self.minecraft_version != DOWNLOAD_RUNTIME_VERSION {
            return Err(format!(
                "This runtime downloads Minecraft {}, not {}.",
                DOWNLOAD_RUNTIME_VERSION, self.minecraft_version
            ));
        }
        if self.source_name.trim().is_empty() || self.source_name.chars().count() > 80 {
            return Err("Manifest source_name must contain 1–80 characters.".into());
        }
        if self.files.is_empty() || self.files.len() > MAX_MANIFEST_FILES {
            return Err(format!(
                "Manifest must contain 1–{MAX_MANIFEST_FILES} files."
            ));
        }
        let mut paths = std::collections::HashSet::with_capacity(self.files.len());
        for file in &self.files {
            validate_relative_path(&file.path)?;
            if !file.url.starts_with("https://")
                || file.url.bytes().any(|b| b.is_ascii_whitespace())
            {
                return Err(format!(
                    "File URL must be an absolute HTTPS URL: {}",
                    file.path
                ));
            }
            if file.size_bytes == 0 || file.size_bytes > MAX_FILE_BYTES {
                return Err(format!("Invalid file size for {}.", file.path));
            }
            if file.sha256.len() != 64 || !file.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("Invalid SHA-256 for {}.", file.path));
            }
            if !paths.insert(file.path.to_ascii_lowercase()) {
                return Err(format!("Duplicate file path in manifest: {}", file.path));
            }
        }
        Ok(())
    }
}

/// Fetch and parse a bounded manifest document from the selected source.
pub fn fetch_manifest(manifest_url: &str) -> Result<DownloadManifest, String> {
    if !manifest_url.starts_with("https://")
        || manifest_url.bytes().any(|b| b.is_ascii_whitespace())
    {
        return Err("Manifest URL must be an absolute HTTPS URL.".into());
    }
    let response = ureq::get(manifest_url)
        .set("Accept", "application/json")
        .set("User-Agent", "Horizon-iOS-Game-Downloader")
        .call()
        .map_err(|error| format!("Could not fetch download manifest: {error}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read download manifest: {error}"))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("Download manifest exceeds the 2 MiB limit.".into());
    }
    let manifest: DownloadManifest = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid download manifest JSON: {error}"))?;
    manifest.validate()?;
    Ok(manifest)
}

#[derive(Deserialize)]
struct GitHubRelease {
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(Deserialize)]
struct GitHubReleaseAsset {
    name: String,
    browser_download_url: String,
}

/// Resolve a manifest asset from the latest published (non-draft, non-prerelease)
/// GitHub Release, then validate and return its manifest.
pub fn fetch_latest_github_release_manifest(
    owner: &str,
    repository: &str,
    manifest_asset_name: &str,
) -> Result<DownloadManifest, String> {
    fetch_github_release_manifest_at(owner, repository, "latest", manifest_asset_name)
}

/// Resolve a manifest asset from a specific GitHub Release tag.
pub fn fetch_github_release_manifest(
    owner: &str,
    repository: &str,
    tag: &str,
    manifest_asset_name: &str,
) -> Result<DownloadManifest, String> {
    if !is_safe_github_segment(tag) {
        return Err("Invalid GitHub release tag.".into());
    }
    fetch_github_release_manifest_at(
        owner,
        repository,
        &format!("tags/{tag}"),
        manifest_asset_name,
    )
}

fn fetch_github_release_manifest_at(
    owner: &str,
    repository: &str,
    release_path: &str,
    manifest_asset_name: &str,
) -> Result<DownloadManifest, String> {
    if !is_safe_github_segment(owner) || !is_safe_github_segment(repository) {
        return Err("Invalid GitHub repository owner or name.".into());
    }
    if manifest_asset_name.is_empty()
        || manifest_asset_name.len() > 128
        || manifest_asset_name.contains('/')
        || manifest_asset_name.bytes().any(|b| b.is_ascii_control())
    {
        return Err("Invalid GitHub manifest asset name.".into());
    }

    let api_url =
        format!("https://api.github.com/repos/{owner}/{repository}/releases/{release_path}");
    let response = ureq::get(&api_url)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", "Horizon-iOS-Game-Downloader")
        .call()
        .map_err(|error| format!("Could not query GitHub Releases: {error}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read GitHub release metadata: {error}"))?;
    if bytes.len() > 1024 * 1024 {
        return Err("GitHub release metadata exceeds the 1 MiB limit.".into());
    }
    let release: GitHubRelease = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid GitHub release metadata: {error}"))?;
    let mut matches = release
        .assets
        .iter()
        .filter(|asset| asset.name == manifest_asset_name);
    let asset = matches
        .next()
        .ok_or_else(|| format!("GitHub Release does not contain asset {manifest_asset_name}."))?;
    if matches.next().is_some() {
        return Err(format!(
            "GitHub Release contains duplicate assets named {manifest_asset_name}."
        ));
    }
    let expected_prefix = format!("https://github.com/{owner}/{repository}/releases/download/");
    if !asset.browser_download_url.starts_with(&expected_prefix)
        || asset
            .browser_download_url
            .bytes()
            .any(|b| b.is_ascii_whitespace())
    {
        return Err(
            "GitHub manifest asset URL is not a release download URL for this repository.".into(),
        );
    }
    fetch_manifest(&asset.browser_download_url)
}

fn is_safe_github_segment(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value.len() <= 100
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Download every manifest entry into one profile directory. A file is
/// atomically published only after both its byte count and SHA-256 match.
pub fn download_profile_files(
    manifest: &DownloadManifest,
    profile_dir: impl AsRef<Path>,
) -> Result<DownloadReport, String> {
    manifest.validate()?;
    let root = profile_dir.as_ref();
    match fs::symlink_metadata(root) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(format!(
                "Download profile root is not a regular directory: {}.",
                root.display()
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
        }
        Err(error) => return Err(format!("{}: {error}", root.display())),
    }
    let root = fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut report = DownloadReport::default();
    for entry in &manifest.files {
        let relative = validate_relative_path(&entry.path)?;
        let destination = ensure_safe_destination(&root, &relative)?;
        let parent = destination
            .parent()
            .ok_or("download destination has no parent")?;
        let temp = parent.join(format!(
            ".horizon-download-{}-{}.part",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let result = download_one(entry, &temp, &destination);
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        let bytes = result?;
        report.downloaded_files += 1;
        report.downloaded_bytes = report.downloaded_bytes.saturating_add(bytes);
    }
    Ok(report)
}

fn download_one(entry: &DownloadFile, temp: &Path, destination: &Path) -> Result<u64, String> {
    let response = ureq::get(&entry.url)
        .set("Accept", "application/octet-stream")
        .set("User-Agent", "Horizon-iOS-Game-Downloader")
        .call()
        .map_err(|error| format!("Download failed for {}: {error}", entry.path))?;
    if let Some(length) = response.header("Content-Length")
        && length
            .parse::<u64>()
            .ok()
            .is_some_and(|length| length != entry.size_bytes)
    {
        return Err(format!("Content-Length mismatch for {}.", entry.path));
    }

    let mut input = response.into_reader();
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .map_err(|e| format!("{}: {e}", temp.display()))?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|e| format!("Read {}: {e}", entry.path))?;
        if count == 0 {
            break;
        }
        total = total.saturating_add(count as u64);
        if total > entry.size_bytes {
            return Err(format!(
                "Downloaded file is larger than declared: {}.",
                entry.path
            ));
        }
        hasher.update(&buffer[..count]);
        output
            .write_all(&buffer[..count])
            .map_err(|e| format!("Write {}: {e}", entry.path))?;
    }
    output
        .flush()
        .map_err(|e| format!("Flush {}: {e}", entry.path))?;
    output
        .sync_all()
        .map_err(|e| format!("Sync {}: {e}", entry.path))?;
    drop(output);

    if total != entry.size_bytes {
        return Err(format!(
            "Size mismatch for {}: expected {}, got {total}.",
            entry.path, entry.size_bytes
        ));
    }
    let actual = format!("{:x}", hasher.finalize());
    if !actual.eq_ignore_ascii_case(&entry.sha256) {
        return Err(format!("SHA-256 mismatch for {}.", entry.path));
    }
    if fs::symlink_metadata(destination).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(format!(
            "Refusing to replace symbolic link: {}.",
            destination.display()
        ));
    }
    fs::rename(temp, destination).map_err(|e| format!("Publish {}: {e}", destination.display()))?;
    Ok(total)
}

fn validate_relative_path(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if value.is_empty() || path.is_absolute() {
        return Err(format!("Unsafe manifest path: {value}"));
    }
    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(format!("Unsafe manifest path: {value}"));
        }
    }
    Ok(path.to_path_buf())
}

fn ensure_safe_destination(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    let mut current = root.to_path_buf();
    let components: Vec<_> = relative.components().collect();
    for (index, component) in components.iter().enumerate() {
        let Component::Normal(name) = component else {
            return Err("Unsafe download path component.".into());
        };
        current.push(name);
        if index + 1 < components.len() {
            match fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    return Err(format!(
                        "Refusing to write through symbolic link: {}.",
                        current.display()
                    ));
                }
                Ok(metadata) if !metadata.is_dir() => {
                    return Err(format!(
                        "Download parent is not a directory: {}.",
                        current.display()
                    ));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    fs::create_dir(&current).map_err(|e| format!("{}: {e}", current.display()))?;
                }
                Err(error) => return Err(format!("{}: {error}", current.display())),
            }
        }
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> DownloadManifest {
        DownloadManifest {
            schema_version: DOWNLOAD_MANIFEST_SCHEMA,
            minecraft_version: DOWNLOAD_RUNTIME_VERSION.into(),
            source_name: "Test source".into(),
            files: vec![DownloadFile {
                path: "assets/indexes/26.json".into(),
                url: "https://cdn.example.test/index.json".into(),
                size_bytes: 12,
                sha256: "a".repeat(64),
            }],
        }
    }

    #[test]
    fn resolves_only_the_named_asset_from_a_github_release() {
        let json = r#"{"assets":[{"name":"manifest.json","browser_download_url":"https://github.com/example/game-files/releases/download/v1/manifest.json"},{"name":"other.zip","browser_download_url":"https://github.com/example/game-files/releases/download/v1/other.zip"}]}"#;
        let release: GitHubRelease = serde_json::from_str(json).unwrap();
        let asset = release
            .assets
            .iter()
            .find(|asset| asset.name == "manifest.json")
            .unwrap();
        assert_eq!(
            asset.browser_download_url,
            "https://github.com/example/game-files/releases/download/v1/manifest.json"
        );
    }

    #[test]
    fn rejects_unsafe_github_repository_segments() {
        assert!(is_safe_github_segment("owner-name"));
        assert!(!is_safe_github_segment("../owner"));
        assert!(!is_safe_github_segment(".."));
        assert!(!is_safe_github_segment("owner/name"));
    }

    #[test]
    fn validates_a_26_3_manifest() {
        assert!(manifest().validate().is_ok());
    }

    #[test]
    fn rejects_other_minecraft_versions_and_non_https_urls() {
        let mut value = manifest();
        value.minecraft_version = "1.21.4".into();
        assert!(value.validate().is_err());
        let mut value = manifest();
        value.files[0].url = "http://example.test/file".into();
        assert!(value.validate().is_err());
    }

    #[test]
    fn rejects_path_traversal_and_duplicate_paths() {
        let mut value = manifest();
        value.files[0].path = "../outside.bin".into();
        assert!(value.validate().is_err());
        let mut value = manifest();
        value.files.push(value.files[0].clone());
        assert!(value.validate().is_err());
    }

    #[test]
    fn rejects_invalid_hash_and_unbounded_file_size() {
        let mut value = manifest();
        value.files[0].sha256 = "not-a-hash".into();
        assert!(value.validate().is_err());
        let mut value = manifest();
        value.files[0].size_bytes = MAX_FILE_BYTES + 1;
        assert!(value.validate().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_a_symlinked_profile_root_before_downloading() {
        use std::os::unix::fs::symlink;

        let base = std::env::temp_dir().join(format!(
            "horizon-download-root-link-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let outside = base.join("outside");
        let linked = base.join("linked-profile");
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, &linked).unwrap();

        let error = download_profile_files(&manifest(), &linked).unwrap_err();
        assert!(error.contains("not a regular directory"));
        assert!(!outside.join("assets").exists());

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn destination_stays_inside_profile_and_rejects_parent_traversal() {
        assert!(validate_relative_path("assets/objects/aa/file").is_ok());
        assert!(validate_relative_path("../outside").is_err());
        assert!(validate_relative_path("/absolute/file").is_err());
    }
}
