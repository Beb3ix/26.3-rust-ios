//! Persistent, isolated game profiles for the mobile launcher.
//!
//! Each profile owns its metadata and game data directories. The current iOS
//! client can launch only Minecraft Java 26.3; unsupported versions are rejected
//! by the model rather than exposed as selectable placeholders.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub const PROFILE_SCHEMA_VERSION: u32 = 1;
pub const CURRENT_RUNTIME_ID: &str = "horizon-ios";
pub const SUPPORTED_MINECRAFT_VERSIONS: &[&str] = &["26.3"];
const PROFILES_DIR: &str = "instances";
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// A mod selected for one profile. Installation metadata is intentionally
/// separate from this selection record and will be added with the catalogue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModSelection {
    pub project_id: String,
    pub version_id: String,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}

const fn enabled_by_default() -> bool {
    true
}

/// The complete user-facing configuration for one isolated game instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceProfile {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub minecraft_version: String,
    pub runtime_id: String,
    #[serde(default)]
    pub mods: Vec<ModSelection>,
    pub created_at_unix_ms: u128,
}

impl InstanceProfile {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != PROFILE_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported profile schema {} (expected {}).",
                self.schema_version, PROFILE_SCHEMA_VERSION
            ));
        }
        validate_id(&self.id)?;
        validate_profile_name(&self.name)?;
        if !SUPPORTED_MINECRAFT_VERSIONS.contains(&self.minecraft_version.as_str()) {
            return Err(format!(
                "Minecraft {} is not supported by this iOS client. Available: {}.",
                self.minecraft_version,
                SUPPORTED_MINECRAFT_VERSIONS.join(", ")
            ));
        }
        if self.runtime_id != CURRENT_RUNTIME_ID {
            return Err(format!("Unknown client runtime: {}.", self.runtime_id));
        }
        let mut mod_projects = std::collections::BTreeSet::new();
        for item in &self.mods {
            if item.project_id.trim().is_empty() || item.version_id.trim().is_empty() {
                return Err("A mod selection needs both project and version IDs.".into());
            }
            if item.project_id != item.project_id.trim()
                || item.version_id != item.version_id.trim()
            {
                return Err(
                    "Mod project and version IDs must not contain surrounding whitespace.".into(),
                );
            }
            if !mod_projects.insert(item.project_id.as_str()) {
                return Err(format!(
                    "Profile contains more than one selected version for mod {}.",
                    item.project_id
                ));
            }
        }
        Ok(())
    }
}

/// Filesystem-backed profile repository. root is the app's game-data home
/// (Documents on iOS); profile folders live below instances/<id>/.
#[derive(Clone, Debug)]
pub struct ProfileStore {
    root: PathBuf,
}

impl ProfileStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join(PROFILES_DIR)
    }

    pub fn selected_id(&self) -> Result<Option<String>, String> {
        let path = self.root.join("selected-instance");
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                return Err("The selected profile pointer is not a regular file.".into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
        let id = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let id = id.trim();
        if id.is_empty() {
            return Ok(None);
        }
        validate_id(id)?;
        let profiles_dir = self.profiles_dir();
        match fs::symlink_metadata(&profiles_dir) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err("The profiles directory is not a regular directory.".into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{}: {error}", profiles_dir.display())),
        }
        let profile_dir = self.profile_dir(id)?;
        match fs::symlink_metadata(&profile_dir) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(format!("Profile {id} is not a regular directory."));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{}: {error}", profile_dir.display())),
        }
        let manifest = profile_dir.join("profile.json");
        match fs::symlink_metadata(&manifest) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                Err(format!("Profile {id} has an unsafe manifest."))
            }
            Ok(_) => Ok(Some(id.to_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("{}: {error}", manifest.display())),
        }
    }

    pub fn select(&self, id: &str) -> Result<(), String> {
        self.get(id)?;
        fs::create_dir_all(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        let path = self.root.join("selected-instance");
        let temp = self.root.join("selected-instance.tmp");
        fs::write(&temp, id).map_err(|e| format!("{}: {e}", temp.display()))?;
        fs::rename(&temp, &path).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn profile_dir(&self, id: &str) -> Result<PathBuf, String> {
        validate_id(id)?;
        Ok(self.profiles_dir().join(id))
    }

    /// Root directory used as the game's working directory for this instance.
    /// All relative game paths (saves/, options.txt, horizon-mods/, packs) resolve here.
    pub fn game_dir(&self, id: &str) -> Result<PathBuf, String> {
        let profiles_dir = self.profiles_dir();
        let profiles_metadata = fs::symlink_metadata(&profiles_dir)
            .map_err(|e| format!("{}: {e}", profiles_dir.display()))?;
        if profiles_metadata.file_type().is_symlink() || !profiles_metadata.is_dir() {
            return Err("The profiles directory is not a regular directory.".into());
        }
        let dir = self.profile_dir(id)?;
        let directory =
            fs::symlink_metadata(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if directory.file_type().is_symlink() || !directory.is_dir() {
            return Err(format!("Profile {id} is not a regular directory."));
        }
        let manifest = dir.join("profile.json");
        let metadata =
            fs::symlink_metadata(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(format!("Profile {id} has an unsafe manifest."));
        }
        Ok(dir)
    }

    /// Resolve a profile-owned path without allowing callers to escape the
    /// instance directory. The path must be a single known game-data folder
    /// or file name, not an arbitrary path supplied by a mod or UI.
    pub fn game_path(&self, id: &str, name: &str) -> Result<PathBuf, String> {
        const ALLOWED: &[&str] = &[
            "options.txt",
            "saves",
            "mods",
            "horizon-mods",
            "resourcepacks",
            "shaderpacks",
            "config",
            "assets",
            "screenshots",
            "logs",
            "crash-reports",
            ".horizon-cache",
            "horizon-player.txt",
        ];
        if !ALLOWED.contains(&name) {
            return Err(format!("Unsupported profile data path: {name}"));
        }
        Ok(self.game_dir(id)?.join(name))
    }

    pub fn options_path(&self, id: &str) -> Result<PathBuf, String> {
        self.game_path(id, "options.txt")
    }

    pub fn saves_dir(&self, id: &str) -> Result<PathBuf, String> {
        self.game_path(id, "saves")
    }

    pub fn mods_dir(&self, id: &str) -> Result<PathBuf, String> {
        self.game_path(id, "horizon-mods")
    }

    pub fn resource_packs_dir(&self, id: &str) -> Result<PathBuf, String> {
        self.game_path(id, "resourcepacks")
    }

    pub fn shader_packs_dir(&self, id: &str) -> Result<PathBuf, String> {
        self.game_path(id, "shaderpacks")
    }

    pub fn list(&self) -> Result<Vec<InstanceProfile>, String> {
        let dir = self.profiles_dir();
        match fs::symlink_metadata(&dir) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err("The profiles directory is not a regular directory.".into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(format!("{}: {error}", dir.display())),
        }
        let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut profiles = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
            if !entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                continue;
            }
            let path = entry.path().join("profile.json");
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                    return Err(format!("Unsafe profile manifest: {}", path.display()));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
            let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let profile: InstanceProfile =
                serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
            profile.validate()?;
            profiles.push(profile);
        }
        profiles.sort_by(|a, b| {
            a.created_at_unix_ms
                .cmp(&b.created_at_unix_ms)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(profiles)
    }

    pub fn get(&self, id: &str) -> Result<InstanceProfile, String> {
        let dir = self.game_dir(id)?;
        let path = dir.join("profile.json");
        let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let profile: InstanceProfile =
            serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
        profile.validate()?;
        if profile.id != id {
            return Err("Profile ID does not match its directory.".into());
        }
        Ok(profile)
    }

    pub fn create(&self, name: &str, minecraft_version: &str) -> Result<InstanceProfile, String> {
        validate_profile_name(name)?;
        let name = name.trim();
        if !SUPPORTED_MINECRAFT_VERSIONS.contains(&minecraft_version) {
            return Err(format!(
                "Minecraft {minecraft_version} is not supported. Available: {}.",
                SUPPORTED_MINECRAFT_VERSIONS.join(", ")
            ));
        }
        let id = unique_id(name);
        let profile = InstanceProfile {
            schema_version: PROFILE_SCHEMA_VERSION,
            id: id.clone(),
            name: name.to_owned(),
            minecraft_version: minecraft_version.to_owned(),
            runtime_id: CURRENT_RUNTIME_ID.to_owned(),
            mods: Vec::new(),
            created_at_unix_ms: now_ms(),
        };
        profile.validate()?;
        let dir = self.profile_dir(&id)?;
        create_profile_dirs(&dir)?;
        if let Err(error) = write_profile(&dir, &profile) {
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
        Ok(profile)
    }

    /// Makes an independent copy of metadata and mod selections. The new
    /// profile gets empty data directories; no world or mod file is shared.
    pub fn duplicate(&self, id: &str, name: &str) -> Result<InstanceProfile, String> {
        let source = self.get(id)?;
        validate_profile_name(name)?;
        let name = name.trim();
        let mut copy = source;
        copy.id = unique_id(name);
        copy.name = name.to_owned();
        copy.created_at_unix_ms = now_ms();
        let dir = self.profile_dir(&copy.id)?;
        create_profile_dirs(&dir)?;
        if let Err(error) = write_profile(&dir, &copy) {
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
        Ok(copy)
    }

    /// Copies legacy game data from the old global game directory into a newly
    /// created profile. Existing profile destinations are never overwritten,
    /// and source data is never moved or deleted.
    pub fn migrate_legacy_data(&self, id: &str) -> Result<Vec<String>, String> {
        let source_root = &self.root;
        let target_root = self.game_dir(id)?;
        const FILES: &[&str] = &[
            "options.txt",
            "horizon-graphics.txt",
            "horizon-controller.txt",
            "horizon-touch.txt",
            "horizon-extras.txt",
            "horizon-mods.txt",
            "horizon-player.txt",
        ];
        const DIRECTORIES: &[&str] = &[
            "saves",
            "horizon-mods",
            "resourcepacks",
            "shaderpacks",
            "config",
        ];
        let mut copied = Vec::new();
        for name in FILES {
            let source = source_root.join(name);
            let target = target_root.join(name);
            match fs::symlink_metadata(&source) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    return Err(format!(
                        "Refusing to migrate symbolic link {}.",
                        source.display()
                    ));
                }
                Ok(metadata) if metadata.is_file() => {
                    match fs::symlink_metadata(&target) {
                        Ok(existing) if existing.file_type().is_symlink() => {
                            return Err(format!(
                                "Refusing to write through symbolic link {}.",
                                target.display()
                            ));
                        }
                        Ok(_) => continue,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        Err(error) => return Err(format!("{}: {error}", target.display())),
                    }
                    copy_legacy_file(&source, &target)?;
                    copied.push((*name).to_owned());
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{}: {error}", source.display())),
            }
        }
        for name in DIRECTORIES {
            let source = source_root.join(name);
            let target = target_root.join(name);
            match fs::symlink_metadata(&source) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    return Err(format!(
                        "Refusing to migrate symbolic link {}.",
                        source.display()
                    ));
                }
                Ok(metadata) if metadata.is_dir() => {
                    match fs::symlink_metadata(&target) {
                        Ok(existing) if existing.file_type().is_symlink() || !existing.is_dir() => {
                            return Err(format!(
                                "Refusing to copy into unsafe destination {}.",
                                target.display()
                            ));
                        }
                        Ok(_) => {}
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        Err(error) => return Err(format!("{}: {error}", target.display())),
                    }
                    copy_legacy_dir(&source, &target)?;
                    copied.push((*name).to_owned());
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{}: {error}", source.display())),
            }
        }
        Ok(copied)
    }

    pub fn update(&self, profile: &InstanceProfile) -> Result<(), String> {
        profile.validate()?;
        let dir = self.game_dir(&profile.id)?;
        write_profile(&dir, profile)
    }

    /// Rename a profile without changing its stable ID, selected state or game data.
    pub fn rename(&self, id: &str, name: &str) -> Result<InstanceProfile, String> {
        validate_profile_name(name)?;
        let name = name.trim();
        let mut profile = self.get(id)?;
        profile.name = name.to_owned();
        self.update(&profile)?;
        Ok(profile)
    }

    /// Delete one profile without allowing the last playable profile to disappear.
    /// If the selected profile is removed, select a remaining profile before deleting
    /// its directory so the persisted selection never points at a missing instance.
    pub fn delete(&self, id: &str) -> Result<Option<String>, String> {
        let profiles_root = self.profiles_dir();
        let root_metadata = fs::symlink_metadata(&profiles_root)
            .map_err(|e| format!("{}: {e}", profiles_root.display()))?;
        if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
            return Err("Refusing to delete through an unsafe profiles directory.".into());
        }
        let dir = self.profile_dir(id)?;
        let metadata = fs::symlink_metadata(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(
                "Refusing to delete a profile directory that is not a regular directory.".into(),
            );
        }
        let metadata_path = dir.join("profile.json");
        let profile_metadata = fs::symlink_metadata(&metadata_path)
            .map_err(|e| format!("{}: {e}", metadata_path.display()))?;
        if profile_metadata.file_type().is_symlink() || !profile_metadata.is_file() {
            return Err("Refusing to delete a profile with an unsafe profile manifest.".into());
        }
        self.get(id)?;
        let profiles = self.list()?;
        if profiles.len() <= 1 {
            return Err("Нельзя удалить последнюю сборку.".into());
        }

        let selected = self.selected_id()?;
        let replacement = if selected.as_deref() == Some(id) {
            let next = profiles
                .iter()
                .find(|profile| profile.id != id)
                .ok_or_else(|| "Не найдена сборка для замены.".to_owned())?;
            self.select(&next.id)?;
            Some(next.id.clone())
        } else {
            selected
        };

        fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(replacement)
    }

    pub fn set_minecraft_version(
        &self,
        id: &str,
        version: &str,
    ) -> Result<InstanceProfile, String> {
        if !SUPPORTED_MINECRAFT_VERSIONS.contains(&version) {
            return Err(format!(
                "Minecraft {version} is not supported. Available: {}.",
                SUPPORTED_MINECRAFT_VERSIONS.join(", ")
            ));
        }
        let mut profile = self.get(id)?;
        profile.minecraft_version = version.to_owned();
        self.update(&profile)?;
        Ok(profile)
    }

    pub fn add_mod(&self, id: &str, item: ModSelection) -> Result<InstanceProfile, String> {
        let mut profile = self.get(id)?;
        if profile.mods.iter().any(|m| m.project_id == item.project_id) {
            return Err(format!(
                "Mod {} is already in this profile.",
                item.project_id
            ));
        }
        profile.mods.push(item);
        self.update(&profile)?;
        Ok(profile)
    }

    /// Enable or disable a selected mod without changing its pinned version.
    /// The update is persisted atomically with the rest of the profile manifest.
    pub fn set_mod_enabled(
        &self,
        id: &str,
        project_id: &str,
        enabled: bool,
    ) -> Result<InstanceProfile, String> {
        let mut profile = self.get(id)?;
        let item = profile
            .mods
            .iter_mut()
            .find(|item| item.project_id == project_id)
            .ok_or_else(|| format!("Mod {project_id} is not in this profile."))?;
        item.enabled = enabled;
        self.update(&profile)?;
        Ok(profile)
    }

    pub fn remove_mod(&self, id: &str, project_id: &str) -> Result<InstanceProfile, String> {
        let mut profile = self.get(id)?;
        let before = profile.mods.len();
        profile.mods.retain(|m| m.project_id != project_id);
        if profile.mods.len() == before {
            return Err(format!("Mod {project_id} is not in this profile."));
        }
        self.update(&profile)?;
        Ok(profile)
    }
}

/// Copy regular files and directories only; do not follow symbolic links
/// from the legacy game directory into arbitrary locations.
fn copy_legacy_file(source: &Path, target: &Path) -> Result<(), String> {
    let metadata =
        fs::symlink_metadata(source).map_err(|e| format!("{}: {e}", source.display()))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!(
            "Refusing to copy a non-regular file {}.",
            source.display()
        ));
    }
    let mut input = fs::File::open(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut output = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let existing =
                fs::symlink_metadata(target).map_err(|e| format!("{}: {e}", target.display()))?;
            if existing.file_type().is_symlink() || !existing.is_file() {
                return Err(format!(
                    "Refusing to copy into unsafe destination {}.",
                    target.display()
                ));
            }
            return Ok(());
        }
        Err(error) => return Err(format!("{}: {error}", target.display())),
    };
    if let Err(error) = std::io::copy(&mut input, &mut output) {
        let _ = fs::remove_file(target);
        return Err(format!(
            "{} -> {}: {error}",
            source.display(),
            target.display()
        ));
    }
    Ok(())
}

fn copy_legacy_dir(source: &Path, target: &Path) -> Result<(), String> {
    let source_metadata =
        fs::symlink_metadata(source).map_err(|e| format!("{}: {e}", source.display()))?;
    if source_metadata.file_type().is_symlink() || !source_metadata.is_dir() {
        return Err(format!(
            "Refusing to copy unsafe source directory {}.",
            source.display()
        ));
    }
    match fs::symlink_metadata(target) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(format!(
                "Refusing to copy into unsafe destination {}.",
                target.display()
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
        Err(error) => return Err(format!("{}: {error}", target.display())),
    }
    for entry in fs::read_dir(source).map_err(|e| format!("{}: {e}", source.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if kind.is_symlink() {
            return Err(format!(
                "Refusing to migrate symbolic link {}.",
                from.display()
            ));
        } else if kind.is_dir() {
            copy_legacy_dir(&from, &to)?;
        } else if kind.is_file() {
            copy_legacy_file(&from, &to)?;
        } else {
            return Err(format!(
                "Refusing to migrate special file {}.",
                from.display()
            ));
        }
    }
    Ok(())
}

fn create_profile_dirs(dir: &Path) -> Result<(), String> {
    let profiles_root = dir
        .parent()
        .ok_or_else(|| "Profile directory has no parent.".to_owned())?;
    let app_root = profiles_root
        .parent()
        .ok_or_else(|| "Profiles directory has no app-data parent.".to_owned())?;

    match fs::symlink_metadata(app_root) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err("The app-data root is not a regular directory.".into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(app_root).map_err(|e| format!("{}: {e}", app_root.display()))?;
        }
        Err(error) => return Err(format!("{}: {error}", app_root.display())),
    }

    match fs::symlink_metadata(profiles_root) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err("The profiles directory is not a regular directory.".into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(profiles_root)
                .map_err(|e| format!("{}: {e}", profiles_root.display()))?;
        }
        Err(error) => return Err(format!("{}: {error}", profiles_root.display())),
    }

    fs::create_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for child in [
        "horizon-mods",
        "saves",
        "resourcepacks",
        "shaderpacks",
        "config",
    ] {
        let path = dir.join(child);
        if let Err(error) = fs::create_dir(&path) {
            let _ = fs::remove_dir_all(dir);
            return Err(format!("{}: {error}", path.display()));
        }
    }
    Ok(())
}

fn write_profile(dir: &Path, profile: &InstanceProfile) -> Result<(), String> {
    let path = dir.join("profile.json");
    let temp = dir.join("profile.json.tmp");
    let text = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    fs::write(&temp, text).map_err(|e| format!("{}: {e}", temp.display()))?;
    fs::rename(&temp, &path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Reject names that render inconsistently or inject control characters
/// into profile labels and diagnostics. Names remain display metadata, never paths.
fn validate_profile_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 48 {
        return Err("Profile name must contain 1–48 characters.".into());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Profile name must not contain control characters.".into());
    }
    Ok(())
}

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 96
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("Invalid profile ID.".into());
    }
    Ok(())
}

fn unique_id(name: &str) -> String {
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() { "profile" } else { &slug };
    let serial = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("{slug}-{}-{serial}", now_ms())
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct TestDir(PathBuf);
    static NEXT_TEST_DIR_ID: AtomicU64 = AtomicU64::new(0);

    impl TestDir {
        fn new() -> Self {
            // Use exclusive directory creation so parallel tests can never
            // silently share a root if the temporary-path candidate collides.
            loop {
                let serial = NEXT_TEST_DIR_ID.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir()
                    .join(format!("horizon-profiles-{}-{serial}", std::process::id()));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!(
                        "failed to create test directory {}: {error}",
                        path.display()
                    ),
                }
            }
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn creates_and_reloads_profile_with_isolated_directories() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let profile = store.create("Survival", "26.3").unwrap();
        assert_eq!(profile.minecraft_version, "26.3");
        assert_eq!(store.get(&profile.id).unwrap(), profile);
        for dir in [
            "horizon-mods",
            "saves",
            "resourcepacks",
            "shaderpacks",
            "config",
        ] {
            assert!(store.profile_dir(&profile.id).unwrap().join(dir).is_dir());
        }
        assert_eq!(store.list().unwrap(), vec![profile]);
    }

    #[test]
    fn rejects_duplicate_or_malformed_mod_selections() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let mut profile = store.create("Validated", "26.3").unwrap();
        profile.mods = vec![
            ModSelection {
                project_id: "example-mod".into(),
                version_id: "1.0.0".into(),
                enabled: true,
            },
            ModSelection {
                project_id: "example-mod".into(),
                version_id: "2.0.0".into(),
                enabled: true,
            },
        ];
        assert!(
            profile
                .validate()
                .unwrap_err()
                .contains("more than one selected version")
        );

        profile.mods.pop();
        profile.mods[0].version_id = " 1.0.0".into();
        assert!(
            profile
                .validate()
                .unwrap_err()
                .contains("surrounding whitespace")
        );

        profile.mods[0].version_id = "1.0.0".into();
        assert!(profile.validate().is_ok());
    }

    #[test]
    fn rejects_versions_the_bundled_runtime_cannot_launch() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        assert!(store.create("Old version", "1.21.4").is_err());
        assert!(store.create("Future version", "26.4").is_err());
    }

    #[test]
    fn duplicate_has_its_own_id_and_copies_selections_not_world_files() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let original = store.create("Original", "26.3").unwrap();
        let with_mod = store
            .add_mod(
                &original.id,
                ModSelection {
                    project_id: "coords-hud".into(),
                    version_id: "1.0.0".into(),
                    enabled: true,
                },
            )
            .unwrap();
        let duplicate = store.duplicate(&with_mod.id, "Copy").unwrap();
        assert_ne!(original.id, duplicate.id);
        assert_eq!(duplicate.mods, with_mod.mods);
        assert!(
            store
                .profile_dir(&duplicate.id)
                .unwrap()
                .join("saves")
                .is_dir()
        );
        assert!(
            !store
                .profile_dir(&duplicate.id)
                .unwrap()
                .join("saves/world")
                .exists()
        );
    }

    #[test]
    fn mod_selection_is_scoped_to_one_profile() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let first = store.create("First", "26.3").unwrap();
        let second = store.create("Second", "26.3").unwrap();
        store
            .add_mod(
                &first.id,
                ModSelection {
                    project_id: "coords-hud".into(),
                    version_id: "1.0.0".into(),
                    enabled: true,
                },
            )
            .unwrap();
        assert_eq!(store.get(&first.id).unwrap().mods.len(), 1);
        assert!(store.get(&second.id).unwrap().mods.is_empty());
    }

    #[test]
    fn mod_enable_state_is_persisted_per_profile() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let first = store.create("First", "26.3").unwrap();
        let second = store.create("Second", "26.3").unwrap();
        store
            .add_mod(
                &first.id,
                ModSelection {
                    project_id: "sodium".into(),
                    version_id: "1.0.0".into(),
                    enabled: true,
                },
            )
            .unwrap();

        let updated = store.set_mod_enabled(&first.id, "sodium", false).unwrap();
        assert!(!updated.mods[0].enabled);
        assert!(!store.get(&first.id).unwrap().mods[0].enabled);
        assert!(store.get(&second.id).unwrap().mods.is_empty());
        assert!(store.set_mod_enabled(&first.id, "missing", false).is_err());
    }

    #[test]
    fn selected_profile_survives_store_reopen() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let profile = store.create("Main", "26.3").unwrap();
        assert_eq!(store.selected_id().unwrap(), None);
        store.select(&profile.id).unwrap();
        let reopened = ProfileStore::new(&temp.0);
        assert_eq!(reopened.selected_id().unwrap(), Some(profile.id));
    }

    #[test]
    fn delete_guards_last_profile_and_selects_replacement() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let first = store.create("First", "26.3").unwrap();
        assert!(store.delete(&first.id).is_err());
        assert!(store.profile_dir(&first.id).unwrap().exists());

        let second = store.create("Second", "26.3").unwrap();
        store.select(&first.id).unwrap();
        let replacement = store.delete(&first.id).unwrap();
        assert_eq!(replacement.as_deref(), Some(second.id.as_str()));
        assert_eq!(store.selected_id().unwrap(), Some(second.id.clone()));
        assert!(store.profile_dir(&second.id).unwrap().exists());
        assert!(!store.profile_dir(&first.id).unwrap().exists());
    }

    #[test]
    fn exposes_profile_scoped_game_paths_and_rejects_arbitrary_paths() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let profile = store.create("Isolated", "26.3").unwrap();
        let other = store.create("Other", "26.3").unwrap();
        let root = store.game_dir(&profile.id).unwrap();
        assert_eq!(
            store.options_path(&profile.id).unwrap(),
            root.join("options.txt")
        );
        assert_eq!(store.saves_dir(&profile.id).unwrap(), root.join("saves"));
        assert_eq!(
            store.mods_dir(&profile.id).unwrap(),
            root.join("horizon-mods")
        );
        assert_eq!(
            store.resource_packs_dir(&profile.id).unwrap(),
            root.join("resourcepacks")
        );
        assert_eq!(
            store.shader_packs_dir(&profile.id).unwrap(),
            root.join("shaderpacks")
        );
        assert_ne!(
            store.resource_packs_dir(&profile.id).unwrap(),
            store.resource_packs_dir(&other.id).unwrap()
        );
        assert_ne!(
            store.shader_packs_dir(&profile.id).unwrap(),
            store.shader_packs_dir(&other.id).unwrap()
        );
        assert!(
            store
                .game_path(&profile.id, "../selected-instance")
                .is_err()
        );
        assert!(store.game_path(&profile.id, "auth.json").is_err());
        assert!(store.game_dir("missing-profile").is_err());
    }

    #[test]
    fn rename_preserves_profile_id_selection_and_game_data() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let profile = store.create("Before", "26.3").unwrap();
        store.select(&profile.id).unwrap();
        fs::write(
            store.saves_dir(&profile.id).unwrap().join("keep.txt"),
            "world data",
        )
        .unwrap();

        let renamed = store.rename(&profile.id, "After").unwrap();
        assert_eq!(renamed.id, profile.id);
        assert_eq!(renamed.name, "After");
        assert_eq!(store.selected_id().unwrap(), Some(profile.id.clone()));
        assert_eq!(store.get(&profile.id).unwrap().name, "After");
        assert_eq!(
            fs::read_to_string(store.saves_dir(&profile.id).unwrap().join("keep.txt")).unwrap(),
            "world data"
        );
        assert!(store.rename(&profile.id, "   ").is_err());
        assert!(store.rename(&profile.id, &"x".repeat(49)).is_err());
    }

    #[test]
    fn legacy_migration_copies_into_empty_profile_without_overwriting() {
        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        fs::write(temp.0.join("options.txt"), "lang:ru_ru").unwrap();
        fs::write(temp.0.join("horizon-player.txt"), "name:OldPlayer42\n").unwrap();
        fs::create_dir_all(temp.0.join("saves/OldWorld")).unwrap();
        fs::write(temp.0.join("saves/OldWorld/level.dat"), "legacy world").unwrap();
        fs::create_dir_all(temp.0.join("horizon-mods")).unwrap();
        fs::write(temp.0.join("horizon-mods/example.hmod"), "legacy mod").unwrap();

        let profile = store.create("Migrated", "26.3").unwrap();
        let copied = store.migrate_legacy_data(&profile.id).unwrap();
        let target = store.profile_dir(&profile.id).unwrap();
        assert!(copied.contains(&"options.txt".to_owned()));
        assert!(copied.contains(&"horizon-player.txt".to_owned()));
        assert!(copied.contains(&"saves".to_owned()));
        assert!(copied.contains(&"horizon-mods".to_owned()));
        assert_eq!(
            fs::read_to_string(target.join("options.txt")).unwrap(),
            "lang:ru_ru"
        );
        assert_eq!(
            fs::read_to_string(target.join("horizon-player.txt")).unwrap(),
            "name:OldPlayer42\n"
        );
        assert_eq!(
            fs::read_to_string(target.join("saves/OldWorld/level.dat")).unwrap(),
            "legacy world"
        );
        assert_eq!(
            fs::read_to_string(target.join("horizon-mods/example.hmod")).unwrap(),
            "legacy mod"
        );
        assert_eq!(
            fs::read_to_string(temp.0.join("options.txt")).unwrap(),
            "lang:ru_ru"
        );

        fs::write(target.join("options.txt"), "lang:en_us").unwrap();
        fs::write(temp.0.join("options.txt"), "lang:de_de").unwrap();
        let second = store.migrate_legacy_data(&profile.id).unwrap();
        assert!(!second.contains(&"options.txt".to_owned()));
        assert_eq!(
            fs::read_to_string(target.join("options.txt")).unwrap(),
            "lang:en_us"
        );
        assert_eq!(
            fs::read_to_string(temp.0.join("options.txt")).unwrap(),
            "lang:de_de"
        );

        // A retry must merge files that were absent on the first attempt without
        // replacing data already present in the profile.
        fs::create_dir_all(temp.0.join("saves/NewWorld")).unwrap();
        fs::write(temp.0.join("saves/NewWorld/level.dat"), "new legacy world").unwrap();
        let resumed = store.migrate_legacy_data(&profile.id).unwrap();
        assert!(resumed.contains(&"saves".to_owned()));
        assert_eq!(
            fs::read_to_string(target.join("saves/NewWorld/level.dat")).unwrap(),
            "new legacy world"
        );
        assert_eq!(
            fs::read_to_string(target.join("saves/OldWorld/level.dat")).unwrap(),
            "legacy world"
        );
    }

    #[cfg(unix)]
    #[test]
    fn legacy_migration_rejects_source_and_destination_symlinks() {
        use std::os::unix::fs::symlink;

        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        let profile = store.create("Symlink safety", "26.3").unwrap();
        let target = store.profile_dir(&profile.id).unwrap();
        let outside = temp.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.txt"), "untouched").unwrap();

        // A legacy source directory link must not cause migration to read outside the app root.
        symlink(&outside, temp.0.join("saves")).unwrap();
        assert!(store.migrate_legacy_data(&profile.id).is_err());
        assert_eq!(
            fs::read_to_string(outside.join("keep.txt")).unwrap(),
            "untouched"
        );
        fs::remove_file(temp.0.join("saves")).unwrap();

        // A profile destination link must not cause migration to write outside the profile.
        fs::remove_dir(target.join("saves")).unwrap();
        symlink(&outside, target.join("saves")).unwrap();
        fs::create_dir_all(temp.0.join("saves/World")).unwrap();
        fs::write(temp.0.join("saves/World/level.dat"), "legacy").unwrap();
        assert!(store.migrate_legacy_data(&profile.id).is_err());
        assert!(!outside.join("World/level.dat").exists());
        assert_eq!(
            fs::read_to_string(outside.join("keep.txt")).unwrap(),
            "untouched"
        );
    }

    #[cfg(unix)]
    #[test]
    fn profile_store_rejects_symlinked_roots_manifests_and_selection() {
        use std::os::unix::fs::symlink;

        // The instances root itself must not redirect profile reads outside the app data root.
        let root_temp = TestDir::new();
        let root_store = ProfileStore::new(&root_temp.0);
        let root_profile = root_store.create("Root link", "26.3").unwrap();
        root_store.select(&root_profile.id).unwrap();
        let outside_root = root_temp.0.join("outside-instances");
        fs::create_dir_all(&outside_root).unwrap();
        fs::rename(
            root_store.profiles_dir(),
            root_temp.0.join("instances-real"),
        )
        .unwrap();
        symlink(&outside_root, root_store.profiles_dir()).unwrap();
        assert!(root_store.list().is_err());
        assert!(root_store.game_dir(&root_profile.id).is_err());
        assert!(root_store.selected_id().is_err());

        // A profile-directory symlink must not redirect selected-profile checks.
        let profile_temp = TestDir::new();
        let profile_store = ProfileStore::new(&profile_temp.0);
        let linked_profile = profile_store.create("Profile link", "26.3").unwrap();
        profile_store.select(&linked_profile.id).unwrap();
        let outside_profile = profile_temp.0.join("outside-profile");
        fs::create_dir_all(&outside_profile).unwrap();
        fs::write(
            outside_profile.join("profile.json"),
            serde_json::to_string(&linked_profile).unwrap(),
        )
        .unwrap();
        let profile_dir = profile_store.profile_dir(&linked_profile.id).unwrap();
        fs::rename(&profile_dir, profile_temp.0.join("profile-real")).unwrap();
        symlink(&outside_profile, &profile_dir).unwrap();
        assert!(profile_store.selected_id().is_err());

        // A manifest symlink must not be read as a profile's metadata.
        let manifest_temp = TestDir::new();
        let manifest_store = ProfileStore::new(&manifest_temp.0);
        let profile = manifest_store.create("Manifest link", "26.3").unwrap();
        let profile_dir = manifest_store.profile_dir(&profile.id).unwrap();
        let outside_manifest = manifest_temp.0.join("outside-profile.json");
        fs::write(&outside_manifest, serde_json::to_string(&profile).unwrap()).unwrap();
        fs::remove_file(profile_dir.join("profile.json")).unwrap();
        symlink(&outside_manifest, profile_dir.join("profile.json")).unwrap();
        assert!(manifest_store.get(&profile.id).is_err());
        assert!(manifest_store.game_dir(&profile.id).is_err());
        assert!(manifest_store.list().is_err());

        // The selected-instance pointer is also data, not a path to follow.
        let selection_temp = TestDir::new();
        let selection_store = ProfileStore::new(&selection_temp.0);
        let selected = selection_store.create("Selection link", "26.3").unwrap();
        selection_store.select(&selected.id).unwrap();
        let outside_selection = selection_temp.0.join("outside-selection");
        fs::write(&outside_selection, selected.id.as_bytes()).unwrap();
        fs::remove_file(selection_temp.0.join("selected-instance")).unwrap();
        symlink(
            &outside_selection,
            selection_temp.0.join("selected-instance"),
        )
        .unwrap();
        assert!(selection_store.selected_id().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn profile_creation_rejects_a_symlinked_profiles_directory() {
        use std::os::unix::fs::symlink;

        let temp = TestDir::new();
        let outside = temp.0.join("outside-instances");
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, temp.0.join(PROFILES_DIR)).unwrap();

        let store = ProfileStore::new(&temp.0);
        assert!(store.create("Must stay inside", "26.3").is_err());
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    }

    #[test]
    fn profile_names_reject_empty_overlong_and_control_characters() {
        assert!(validate_profile_name("   ").is_err());
        assert!(validate_profile_name(&"x".repeat(49)).is_err());
        assert!(validate_profile_name("Survival\nAdmin").is_err());
        assert!(validate_profile_name("Survival\u{001b}[31m").is_err());
        assert!(validate_profile_name("  Survival  ").is_ok());

        let temp = TestDir::new();
        let store = ProfileStore::new(&temp.0);
        assert!(store.create("Bad\nName", "26.3").is_err());
        let profile = store.create("Valid", "26.3").unwrap();
        assert!(store.rename(&profile.id, "Bad\tName").is_err());
        assert!(store.duplicate(&profile.id, "Bad\rName").is_err());
        assert_eq!(store.get(&profile.id).unwrap().name, "Valid");
    }

    #[test]
    fn rejects_path_traversal_profile_ids() {
        assert!(validate_id("../other").is_err());
        assert!(validate_id("A_PROFILE").is_err());
    }
}
