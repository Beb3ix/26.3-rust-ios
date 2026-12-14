//! Which of the installed Horizon mods are on (`docs/mods.md`), kept in
//! `horizon-mods.txt` beside `options.txt` as `mod.<id>:true` lines. Every
//! mod is off until the player turns it on in Options > Mods. A native mod is
//! built in, so on until turned off (`mod.<id>:false`); the launcher builds
//! only the native mods whose line is `true`.
use horizon_mods::{Package, Side, find};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path},
};

pub const FILE: &str = "horizon-mods.txt";
/// The folder holding `.hmod` files, beside `options.txt`.
pub const DIR: &str = "horizon-mods";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModList {
    /// Ids of the mods the player turned on.
    pub enabled: BTreeSet<String>,
    /// Ids of the native mods the player turned off: they rest
    /// (`native_on`) until the launcher's next build leaves them out.
    pub disabled: BTreeSet<String>,
    /// The keys the player chose for mods' keys, mod id → key name → key
    /// (`key.<id>.<name>:key.keyboard.x` lines).
    pub keys: BTreeMap<String, BTreeMap<String, String>>,
    /// What the Mods page shows, filled by the game from the mods it found.
    pub installed: Vec<Installed>,
}

/// One installed mod as the Mods page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub id: String,
    /// `Name 1.0` (the file name when the manifest is unreadable).
    pub title: String,
    pub description: String,
    /// Why it is not running, when it failed.
    pub problem: Option<String>,
    /// Loaded with `--dev-mod`: always on, reloaded when rebuilt.
    pub dev: bool,
    /// The running mod set a page of widgets (capability `ui`): its row
    /// gains a Settings button.
    pub has_settings: bool,
    /// A native mod (`game/native_hooks.rs`): built into the game, on until
    /// the player turns it off, and its settings page.
    pub native: Option<NativePage>,
}

/// A native mod's settings page: its keys as Key Binds rows, then its
/// buttons. The keys the player chooses are kept in `ModList::keys`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NativePage {
    /// Each key's name, label and default key (`key.keyboard.z`).
    pub keys: Vec<[String; 3]>,
    pub buttons: Vec<String>,
}

/// A locally installed .hmod package or mod folder, ready for the
/// profile-scoped launcher manager to display and toggle.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalMod {
    pub id: Option<String>,
    pub title: String,
    pub version: Option<String>,
    pub description: String,
    pub file_name: String,
    pub side: String,
    pub capabilities: Vec<String>,
    pub enabled: bool,
    pub problem: Option<String>,
}

/// Discover and validate packages already present in one profile's
/// horizon-mods directory. This does not download or execute any mod code.
pub fn discover_local(dir: &Path, selection: &ModList) -> Vec<LocalMod> {
    let mut found = Vec::new();
    for path in find(dir) {
        let file_name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata)
                if !metadata.file_type().is_symlink()
                    && (metadata.is_file() || metadata.is_dir()) =>
            {
                metadata
            }
            Ok(_) => {
                found.push(LocalMod {
                    id: None,
                    title: file_name.clone(),
                    version: None,
                    description: String::new(),
                    file_name,
                    side: "Неизвестно".into(),
                    capabilities: Vec::new(),
                    enabled: false,
                    problem: Some(
                        "Символические ссылки и специальные файлы не поддерживаются.".into(),
                    ),
                });
                continue;
            }
            Err(error) => {
                found.push(LocalMod {
                    id: None,
                    title: file_name.clone(),
                    version: None,
                    description: String::new(),
                    file_name,
                    side: "Неизвестно".into(),
                    capabilities: Vec::new(),
                    enabled: false,
                    problem: Some(format!("Не удалось проверить файл: {error}")),
                });
                continue;
            }
        };
        if metadata.is_dir() {
            let linked_member = ["horizon-mod.toml", "mod.wasm"].into_iter().find(|name| {
                fs::symlink_metadata(path.join(name))
                    .is_ok_and(|member| member.file_type().is_symlink())
            });
            if let Some(name) = linked_member {
                found.push(LocalMod {
                    id: None,
                    title: file_name.clone(),
                    version: None,
                    description: String::new(),
                    file_name,
                    side: "Неизвестно".into(),
                    capabilities: Vec::new(),
                    enabled: false,
                    problem: Some(format!("Символическая ссылка {name} не поддерживается.")),
                });
                continue;
            }
        }
        match Package::read(&path) {
            Ok(package) => {
                let manifest = package.manifest;
                let side = match manifest.side {
                    Side::Client => "Клиент",
                    Side::Server => "Сервер",
                    Side::Both => "Клиент и сервер",
                };
                found.push(LocalMod {
                    enabled: selection.enabled.contains(&manifest.id),
                    id: Some(manifest.id),
                    title: manifest.name,
                    version: Some(manifest.version),
                    description: manifest.description,
                    file_name,
                    side: side.into(),
                    capabilities: manifest
                        .capabilities
                        .iter()
                        .map(|capability| capability.describe().to_owned())
                        .collect(),
                    problem: None,
                });
            }
            Err(error) => found.push(LocalMod {
                id: None,
                title: file_name.clone(),
                version: None,
                description: String::new(),
                file_name,
                side: "Неизвестно".into(),
                capabilities: Vec::new(),
                enabled: false,
                problem: Some(error),
            }),
        }
    }

    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for item in &found {
        if let Some(id) = &item.id {
            *counts.entry(id.clone()).or_default() += 1;
        }
    }
    for item in &mut found {
        if let Some(id) = &item.id
            && counts.get(id).copied().unwrap_or_default() > 1
        {
            item.problem = Some(format!(
                "Несколько файлов используют ID мода {id}. Оставьте только один пакет."
            ));
            item.enabled = false;
        }
    }
    found
}

impl ModList {
    pub fn load(dir: &Path) -> Self {
        fs::read_to_string(dir.join(FILE))
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }
    pub fn parse(text: &str) -> Self {
        let ids = |value: &str| -> BTreeSet<String> {
            text.lines()
                .filter_map(|l| l.split_once(':'))
                .filter(|(_, v)| v.trim() == value)
                .filter_map(|(k, _)| k.trim().strip_prefix("mod."))
                .map(str::to_owned)
                .collect()
        };
        let (enabled, disabled) = (ids("true"), ids("false"));
        let mut keys: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (k, v) in text.lines().filter_map(|l| l.split_once(':')) {
            // Mod ids have no dots; a key's name may.
            if let Some((id, name)) = k
                .trim()
                .strip_prefix("key.")
                .and_then(|r| r.split_once('.'))
            {
                let entry = keys.entry(id.to_owned()).or_default();
                entry.insert(name.to_owned(), v.trim().to_owned());
            }
        }
        Self {
            enabled,
            disabled,
            keys,
            installed: Vec::new(),
        }
    }
    pub fn serialize(&self) -> String {
        let on = self.enabled.iter().map(|id| format!("mod.{id}:true\n"));
        let off = self.disabled.iter().map(|id| format!("mod.{id}:false\n"));
        let keys = self.keys.iter().flat_map(|(id, keys)| {
            keys.iter()
                .map(move |(name, key)| format!("key.{id}.{name}:{key}\n"))
        });
        on.chain(off).chain(keys).collect()
    }
    /// Mod `id`'s chosen keys, for `Mods::set_bindings`.
    pub fn keys_of(&self, id: &str) -> Vec<(&str, &str)> {
        self.keys.get(id).map_or_else(Vec::new, |k| {
            k.iter().map(|(n, k)| (n.as_str(), k.as_str())).collect()
        })
    }
    pub fn save(&self, dir: &Path) {
        let path = dir.join(FILE);
        if self.enabled.is_empty()
            && self.disabled.is_empty()
            && self.keys.is_empty()
            && !path.exists()
        {
            return;
        }
        let _ = fs::write(path, self.serialize());
    }
    pub fn is_on(&self, i: usize) -> bool {
        self.installed.get(i).is_some_and(|m| {
            m.dev
                || if m.native.is_some() {
                    !self.disabled.contains(&m.id)
                } else {
                    self.enabled.contains(&m.id)
                }
        })
    }
    /// Turns installed mod `i` on or off (a dev mod stays on). A native mod's
    /// line says `false` when off, so that the launcher's next build leaves
    /// it out, and `true` when on again.
    pub fn toggle(&mut self, i: usize) {
        let Some(m) = self.installed.get(i).filter(|m| !m.dev) else {
            return;
        };
        if m.native.is_some() {
            if self.disabled.remove(&m.id) {
                self.enabled.insert(m.id.clone());
            } else {
                self.enabled.remove(&m.id);
                self.disabled.insert(m.id.clone());
            }
        } else if !self.enabled.remove(&m.id) {
            self.enabled.insert(m.id.clone());
        }
    }
}

/// Import a validated .hmod into one profile without replacing an existing package.
/// The staging file is created inside the destination directory and published with a hard link,
/// so an existing destination can never be overwritten by a concurrent import.
pub fn import_local(source: &Path, dir: &Path) -> Result<String, String> {
    let source_meta =
        fs::symlink_metadata(source).map_err(|error| format!("{}: {error}", source.display()))?;
    if source_meta.file_type().is_symlink() || !source_meta.is_file() {
        return Err("The selected mod must be a regular .hmod file, not a link or folder.".into());
    }
    if !source
        .extension()
        .is_some_and(|extension| extension.to_string_lossy().eq_ignore_ascii_case("hmod"))
    {
        return Err("Only .hmod packages can be imported.".into());
    }
    let file_name = source
        .file_name()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "The selected package has no file name.".to_owned())?;
    let mut components = Path::new(file_name).components();
    if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
        return Err("Invalid mod package file name.".into());
    }

    let source_package = Package::read(source)?;
    let root = fs::symlink_metadata(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    if root.file_type().is_symlink() || !root.is_dir() {
        return Err("The profile mod directory is not a regular directory.".into());
    }
    if discover_local(dir, &ModList::default())
        .iter()
        .any(|item| item.id.as_deref() == Some(source_package.manifest.id.as_str()))
    {
        return Err(format!(
            "A mod with ID {} is already present in this profile.",
            source_package.manifest.id
        ));
    }

    let destination = dir.join(file_name);
    if fs::symlink_metadata(&destination).is_ok() {
        return Err("A file with this name already exists in the profile.".into());
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let staging = dir.join(format!(
        ".horizon-import-{}-{nonce}.hmod",
        std::process::id()
    ));
    let result: Result<(), String> = (|| {
        fs::copy(source, &staging)
            .map_err(|error| format!("Could not copy the selected package: {error}"))?;
        let staged_package = Package::read(&staging)?;
        if staged_package.manifest.id != source_package.manifest.id {
            return Err("The selected package changed while it was being imported.".into());
        }
        fs::hard_link(&staging, &destination)
            .map_err(|error| format!("Could not add the package to this profile: {error}"))?;
        Ok(())
    })();
    let _ = fs::remove_file(&staging);
    result?;
    Ok(file_name.to_string_lossy().into_owned())
}

/// Remove one local package after re-reading its manifest and checking that the
/// selected file still belongs to the expected mod ID. The caller must pass a
/// single filename from the profile's horizon-mods directory, never an arbitrary path.
pub fn remove_local(dir: &Path, file_name: &str, expected_id: &str) -> Result<(), String> {
    let mut components = Path::new(file_name).components();
    if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
        return Err("Invalid local mod file name.".into());
    }

    let root = fs::symlink_metadata(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if root.file_type().is_symlink() || !root.is_dir() {
        return Err("The local mod directory is not a regular directory.".into());
    }

    let path = dir.join(file_name);
    let metadata = fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if metadata.file_type().is_symlink() || (!metadata.is_file() && !metadata.is_dir()) {
        return Err("Symbolic links and special files cannot be removed as mods.".into());
    }
    if metadata.is_dir() {
        for member in ["horizon-mod.toml", "mod.wasm"] {
            if fs::symlink_metadata(path.join(member))
                .is_ok_and(|entry| entry.file_type().is_symlink())
            {
                return Err(format!(
                    "Symbolic link {member} is not a valid mod package."
                ));
            }
        }
    }

    let package = Package::read(&path)?;
    if package.manifest.id != expected_id {
        return Err(
            "The selected package changed after it was inspected. Refresh the mod list.".into(),
        );
    }

    if metadata.is_dir() {
        fs::remove_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))
    } else {
        fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_mod_dir() -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("horizon-local-mods-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write_mod(dir: &Path, file: &str, id: &str, name: &str) {
        let manifest = format!(
            r#"id = "{id}"
name = "{name}"
version = "1.0.0"
api = "0.1"
"#
        );
        let bytes = Package::write(&manifest, b"test-component").unwrap();
        fs::write(dir.join(file), bytes).unwrap();
    }

    #[test]
    fn removes_only_the_expected_local_hmod_package() {
        let dir = temp_mod_dir();
        write_mod(&dir, "example.hmod", "example", "Example Mod");

        assert!(remove_local(&dir, "example.hmod", "other").is_err());
        assert!(dir.join("example.hmod").is_file());
        assert!(remove_local(&dir, "example.hmod", "example").is_ok());
        assert!(!dir.join("example.hmod").exists());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn local_mod_removal_rejects_paths_outside_the_mod_directory() {
        let dir = temp_mod_dir();
        write_mod(&dir, "example.hmod", "example", "Example Mod");

        assert!(remove_local(&dir, "../example.hmod", "example").is_err());
        assert!(remove_local(&dir, "nested/example.hmod", "example").is_err());
        assert!(dir.join("example.hmod").is_file());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn discovers_and_validates_local_hmod_packages() {
        let dir = temp_mod_dir();
        write_mod(&dir, "example.hmod", "example", "Example Mod");
        fs::write(dir.join("broken.hmod"), b"not a zip archive").unwrap();
        let selection = ModList::parse("mod.example:true\n");
        let found = discover_local(&dir, &selection);
        assert_eq!(found.len(), 2);
        let valid = found
            .iter()
            .find(|item| item.id.as_deref() == Some("example"))
            .unwrap();
        assert_eq!(valid.title, "Example Mod");
        assert_eq!(valid.version.as_deref(), Some("1.0.0"));
        assert!(valid.enabled);
        assert!(valid.problem.is_none());
        let broken = found
            .iter()
            .find(|item| item.file_name == "broken.hmod")
            .unwrap();
        assert!(broken.id.is_none());
        assert!(broken.problem.is_some());
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinked_local_mod_packages() {
        use std::os::unix::fs::symlink;
        let dir = temp_mod_dir();
        let outside = temp_mod_dir();
        write_mod(&outside, "outside.hmod", "outside", "Outside");
        symlink(outside.join("outside.hmod"), dir.join("linked.hmod")).unwrap();
        let found = discover_local(&dir, &ModList::default());
        assert_eq!(found.len(), 1);
        assert!(
            found[0]
                .problem
                .as_deref()
                .is_some_and(|error| error.contains("Символические ссылки"))
        );
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(outside);
    }

    #[test]
    fn marks_duplicate_package_ids_as_invalid() {
        let dir = temp_mod_dir();
        write_mod(&dir, "one.hmod", "same_id", "First");
        write_mod(&dir, "two.hmod", "same_id", "Second");
        let found = discover_local(&dir, &ModList::default());
        assert_eq!(found.len(), 2);
        assert!(
            found
                .iter()
                .all(|item| item.problem.is_some() && !item.enabled)
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn imports_validated_hmods_without_overwriting_or_duplicate_ids() {
        let source_dir = temp_mod_dir();
        let profile_dir = temp_mod_dir();
        write_mod(&source_dir, "example.hmod", "example", "Example Mod");
        assert_eq!(
            import_local(&source_dir.join("example.hmod"), &profile_dir).unwrap(),
            "example.hmod"
        );
        assert!(profile_dir.join("example.hmod").is_file());
        assert!(import_local(&source_dir.join("example.hmod"), &profile_dir).is_err());
        write_mod(&source_dir, "renamed.hmod", "example", "Renamed Example");
        assert!(import_local(&source_dir.join("renamed.hmod"), &profile_dir).is_err());
        let _ = fs::remove_dir_all(source_dir);
        let _ = fs::remove_dir_all(profile_dir);
    }

    #[test]
    fn import_rejects_non_hmods_and_invalid_archives() {
        let source_dir = temp_mod_dir();
        let profile_dir = temp_mod_dir();
        fs::write(source_dir.join("not-a-mod.zip"), b"not a package").unwrap();
        fs::write(source_dir.join("broken.hmod"), b"not a zip archive").unwrap();
        assert!(import_local(&source_dir.join("not-a-mod.zip"), &profile_dir).is_err());
        assert!(import_local(&source_dir.join("broken.hmod"), &profile_dir).is_err());
        assert_eq!(fs::read_dir(&profile_dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(source_dir);
        let _ = fs::remove_dir_all(profile_dir);
    }

    #[test]
    fn round_trips_and_ignores_the_rest() {
        let list = ModList::parse("mod.coords_hud:true\nmod.other:false\nzoom:true\n");
        assert_eq!(list.enabled.iter().collect::<Vec<_>>(), ["coords_hud"]);
        assert_eq!(ModList::parse(&list.serialize()), list);
        assert_eq!(ModList::default().serialize(), "");
    }

    #[test]
    fn keeps_the_keys_players_chose() {
        let text = "mod.zoom:true\nkey.zoom.zoom.in:key.mouse.4\nkey.zoom.out:key.keyboard.x\n";
        let list = ModList::parse(text);
        assert_eq!(
            list.keys_of("zoom"),
            [("out", "key.keyboard.x"), ("zoom.in", "key.mouse.4")]
        );
        assert!(list.keys_of("other").is_empty());
        assert_eq!(ModList::parse(&list.serialize()), list);
    }

    #[test]
    fn toggles_installed_and_native_mods_but_not_dev_ones() {
        let installed = |id: &str, dev| Installed {
            id: id.into(),
            title: id.into(),
            description: String::new(),
            problem: None,
            dev,
            has_settings: false,
            native: None,
        };
        let mut list = ModList {
            installed: vec![installed("a", false), installed("b", true)],
            ..Default::default()
        };
        assert!(!list.is_on(0) && list.is_on(1));
        list.toggle(0);
        list.toggle(1);
        assert!(list.is_on(0) && list.is_on(1));
        assert_eq!(list.serialize(), "mod.a:true\n");
        list.toggle(0);
        assert!(!list.is_on(0));
        list.installed.push(Installed {
            native: Some(NativePage::default()),
            ..installed("c", false)
        });
        // On until turned off; off, the launcher leaves it out.
        assert!(list.is_on(2));
        list.toggle(2);
        assert!(!list.is_on(2));
        assert_eq!(list.serialize(), "mod.c:false\n");
        assert_eq!(ModList::parse(&list.serialize()).disabled, list.disabled);
        list.toggle(2);
        assert!(list.is_on(2));
        assert_eq!(list.serialize(), "mod.c:true\n");
    }
}
