//! Verified installer for the pinned Horizon iOS Minecraft 26.3 resource archive.
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use zip::ZipArchive;

const OWNER: &str = "Beb3ix";
const REPOSITORY: &str = "26.3-rust-ios";
const RELEASE_TAG: &str = "runtime-26.3";
const ARCHIVE_ASSET: &str = "26.3.3.zip";
const ARCHIVE_SIZE: u64 = 895_192_012;
const ARCHIVE_SHA256: &str =
    "472e8a9c0be17ffc1deb37181890feb76b342078f442a146a48558634ac394b2";
const MAX_ARCHIVE: u64 = 2 * 1024 * 1024 * 1024;
const MAX_EXPANDED: u64 = 12 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;
const MAX_MARKER_DEPTH: usize = 5;
static NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(serde::Deserialize)]
struct Release {
    assets: Vec<Asset>,
}
#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// Downloads the pinned resource archive, verifies its exact size and SHA-256,
/// safely extracts it, locates horizon-resources.json, then atomically publishes
/// that directory as <data directory>/resources.
pub fn install_pinned_github_release_resources(
    data_dir: impl AsRef<Path>,
) -> Result<u64, String> {
    install_pinned_github_release_resources_with_progress(data_dir, |_, _| {})
}

/// Same pinned installer with byte-level download progress for the launcher UI.
pub fn install_pinned_github_release_resources_with_progress<F>(
    data_dir: impl AsRef<Path>,
    on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, u64),
{
    let api = format!(
        "https://api.github.com/repos/{OWNER}/{REPOSITORY}/releases/tags/{RELEASE_TAG}"
    );
    let response = ureq::get(&api)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", "Horizon-Launcher-iOS")
        .call()
        .map_err(|e| format!("Не удалось получить релиз ресурсов: {e}"))?;
    let mut metadata = Vec::new();
    response
        .into_reader()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut metadata)
        .map_err(|e| format!("Не удалось прочитать релиз: {e}"))?;
    if metadata.len() > 1024 * 1024 {
        return Err("Метаданные релиза слишком велики.".into());
    }
    let release: Release = serde_json::from_slice(&metadata)
        .map_err(|e| format!("Некорректные метаданные GitHub Release: {e}"))?;
    let mut matches = release.assets.iter().filter(|a| a.name == ARCHIVE_ASSET);
    let asset = matches
        .next()
        .ok_or_else(|| format!("В релизе отсутствует {ARCHIVE_ASSET}."))?;
    if matches.next().is_some() {
        return Err("В релизе обнаружены дубликаты архива ресурсов.".into());
    }
    let expected_prefix = format!(
        "https://github.com/{OWNER}/{REPOSITORY}/releases/download/{RELEASE_TAG}/"
    );
    if !asset.browser_download_url.starts_with(&expected_prefix)
        || asset.size != ARCHIVE_SIZE
        || ARCHIVE_SIZE > MAX_ARCHIVE
    {
        return Err("Архив в GitHub Release не совпадает с закреплённой версией.".into());
    }
    install_archive(&asset.browser_download_url, data_dir.as_ref(), on_progress)
}

fn install_archive<F>(url: &str, data_dir: &Path, mut on_progress: F) -> Result<u64, String>
where
    F: FnMut(u64, u64),
{
    fs::create_dir_all(data_dir).map_err(|e| format!("Папка данных приложения: {e}"))?;
    let root = fs::canonicalize(data_dir).map_err(|e| e.to_string())?;
    // Include the process and wall-clock identity so an interrupted install from
    // a previous app launch cannot leave a stale .part file that blocks retries.
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let id = format!(
        "{}-{timestamp}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    );
    let zip_path = root.join(format!(".horizon-resources-{id}.zip.part"));
    let stage = root.join(format!(".horizon-resources-{id}.staging"));
    let publish = root.join(format!(".horizon-resources-{id}.publish"));
    let target = root.join("resources");
    let backup = root.join(format!(".horizon-resources-{id}.backup"));

    let result = (|| {
        let response = ureq::get(url)
            .set("Accept", "application/octet-stream")
            .set("User-Agent", "Horizon-Launcher-iOS")
            .call()
            .map_err(|e| format!("Загрузка архива: {e}"))?;
        if let Some(length) = response.header("Content-Length")
            && length.parse::<u64>().ok().is_some_and(|n| n != ARCHIVE_SIZE)
        {
            return Err("Размер архива по HTTP не совпадает с ожидаемым.".into());
        }

        let mut input = response.into_reader();
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&zip_path)
            .map_err(|e| format!("Создание временного архива: {e}"))?;
        let mut hash = Sha256::new();
        let mut total = 0u64;
        let mut last_reported = 0u64;
        let mut buffer = [0u8; 128 * 1024];
        loop {
            let count = input.read(&mut buffer).map_err(|e| format!("Загрузка прервана: {e}"))?;
            if count == 0 { break; }
            total = total.saturating_add(count as u64);
            if total > ARCHIVE_SIZE { return Err("Загруженный архив больше ожидаемого.".into()); }
            hash.update(&buffer[..count]);
            output.write_all(&buffer[..count]).map_err(|e| format!("Запись архива: {e}"))?;
            if total.saturating_sub(last_reported) >= 1024 * 1024 {
                on_progress(total, ARCHIVE_SIZE);
                last_reported = total;
            }
        }
        on_progress(total, ARCHIVE_SIZE);
        output.sync_all().map_err(|e| format!("Сохранение архива: {e}"))?;
        drop(output);
        if total != ARCHIVE_SIZE {
            return Err(format!("Архив загружен не полностью: {total} из {ARCHIVE_SIZE} байт."));
        }
        let actual = format!("{:x}", hash.finalize());
        if !actual.eq_ignore_ascii_case(ARCHIVE_SHA256) {
            return Err("SHA-256 архива не совпадает. Установка отменена.".into());
        }

        fs::create_dir(&stage).map_err(|e| format!("Подготовка распаковки: {e}"))?;
        extract_safely(&zip_path, &stage)?;
        let resource_root = find_resource_root(&stage)?;
        if fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err("Папка resources является символической ссылкой.".into());
        }
        fs::rename(&resource_root, &publish)
            .map_err(|e| format!("Подготовка папки resources: {e}"))?;
        let had_old = target.exists();
        if had_old {
            fs::rename(&target, &backup)
                .map_err(|e| format!("Резервирование старых ресурсов: {e}"))?;
        }
        if let Err(error) = fs::rename(&publish, &target) {
            if had_old { let _ = fs::rename(&backup, &target); }
            return Err(format!("Установка папки resources: {error}"));
        }
        if had_old { let _ = fs::remove_dir_all(&backup); }
        Ok(total)
    })();

    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir_all(&stage);
    let _ = fs::remove_dir_all(&publish);
    if result.is_err() && backup.exists() && !target.exists() {
        let _ = fs::rename(&backup, &target);
    } else if result.is_err() {
        let _ = fs::remove_dir_all(&backup);
    }
    result
}

fn find_resource_root(stage: &Path) -> Result<PathBuf, String> {
    fn visit(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) -> Result<(), String> {
        if depth > MAX_MARKER_DEPTH { return Ok(()); }
        let marker = dir.join("horizon-resources.json");
        if marker.is_file() {
            found.push(dir.to_path_buf());
            return Ok(());
        }
        for entry in fs::read_dir(dir).map_err(|e| format!("Чтение распакованного архива: {e}"))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() { return Err("В архиве обнаружена символическая ссылка.".into()); }
            if kind.is_dir() { visit(&entry.path(), depth + 1, found)?; }
        }
        Ok(())
    }
    let mut found = Vec::new();
    visit(stage, 0, &mut found)?;
    match found.as_slice() {
        [root] => Ok(root.clone()),
        [] => Err("В архиве не найдена папка с horizon-resources.json. Структура архива не подходит для Horizon iOS.".into()),
        _ => Err("В архиве найдено несколько наборов ресурсов; невозможно выбрать правильный.".into()),
    }
}

fn extract_safely(zip_path: &Path, destination: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| format!("Открытие ZIP: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Повреждённый ZIP: {e}"))?;
    if archive.is_empty() || archive.len() > MAX_ENTRIES {
        return Err("Недопустимое количество файлов в ZIP.".into());
    }
    let mut seen = HashSet::new();
    let mut expanded = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| format!("Чтение ZIP: {e}"))?;
        let relative = entry.enclosed_name().ok_or("В ZIP найден небезопасный путь.")?.to_path_buf();
        if relative.as_os_str().is_empty() { return Err("Пустой путь в ZIP.".into()); }
        let normalized = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().to_lowercase())
            .collect::<Vec<_>>();
        let key = normalized.join("/");
        if !seen.insert(key.clone()) {
            return Err("В ZIP есть повторяющиеся пути файлов.".into());
        }
        // ZIP archives may contain a symlink or special Unix node even when
        // the path itself is enclosed. Extract only regular files/directories.
        if let Some(mode) = entry.unix_mode() {
            let kind = mode & 0o170000;
            if kind != 0 && kind != 0o040000 && kind != 0o100000 {
                return Err("В ZIP обнаружен специальный файл или ссылка.".into());
            }
            if entry.is_dir() && kind != 0 && kind != 0o040000 {
                return Err("Тип записи ZIP не совпадает с директорией.".into());
            }
            if !entry.is_dir() && kind == 0o040000 {
                return Err("Тип записи ZIP не совпадает с файлом.".into());
            }
        }
        expanded = expanded.saturating_add(entry.size());
        if expanded > MAX_EXPANDED { return Err("Распакованный архив превышает лимит 12 ГБ.".into()); }
        let path = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|e| format!("Создание папки: {e}"))?;
            continue;
        }
        fs::create_dir_all(path.parent().ok_or("У файла ZIP нет родительской папки.")?)
            .map_err(|e| format!("Создание папки файла: {e}"))?;
        let mut output = OpenOptions::new().write(true).create_new(true).open(&path)
            .map_err(|e| format!("Создание файла {}: {e}", path.display()))?;
        let mut copied = 0u64;
        loop {
            let count = entry.read(&mut buffer).map_err(|e| format!("Распаковка ZIP: {e}"))?;
            if count == 0 { break; }
            copied = copied.saturating_add(count as u64);
            if copied > entry.size() { return Err("Файл в ZIP превышает заявленный размер.".into()); }
            output.write_all(&buffer[..count]).map_err(|e| format!("Запись распакованного файла: {e}"))?;
        }
        if copied != entry.size() { return Err("Размер распакованного файла не совпадает.".into()); }
        output.sync_all().map_err(|e| format!("Сохранение распакованного файла: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_constants_are_consistent() {
        assert_eq!(ARCHIVE_ASSET, "26.3.3.zip");
        assert_eq!(ARCHIVE_SIZE, 895_192_012);
        assert_eq!(ARCHIVE_SHA256.len(), 64);
    }
    #[test]
    fn marker_must_be_present() {
        let temp = std::env::temp_dir().join(format!("horizon-marker-test-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&temp).unwrap();
        assert!(find_resource_root(&temp).is_err());
        let _ = fs::remove_dir_all(temp);
    }
    #[test]
    fn rejects_parent_traversal_entries() {
        let temp = std::env::temp_dir().join(format!(
            "horizon-archive-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&temp).unwrap();
        let archive_path = temp.join("unsafe.zip");
        {
            let file = File::create(&archive_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            writer.start_file("../escape.txt", zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(b"escape").unwrap();
            writer.finish().unwrap();
        }
        let destination = temp.join("out");
        fs::create_dir_all(&destination).unwrap();
        assert!(extract_safely(&archive_path, &destination).is_err());
        assert!(!temp.join("escape.txt").exists());
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn rejects_case_insensitive_duplicate_paths() {
        let temp = std::env::temp_dir().join(format!(
            "horizon-archive-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&temp).unwrap();
        let archive_path = temp.join("duplicate.zip");
        {
            let file = File::create(&archive_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("Assets/index.txt", options).unwrap();
            writer.write_all(b"one").unwrap();
            writer.start_file("assets/INDEX.txt", options).unwrap();
            writer.write_all(b"two").unwrap();
            writer.finish().unwrap();
        }
        let destination = temp.join("out");
        fs::create_dir_all(&destination).unwrap();
        assert!(extract_safely(&archive_path, &destination).is_err());
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn finds_nested_resource_directory() {
        let temp = std::env::temp_dir().join(format!("horizon-marker-test-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        let nested = temp.join("wrapper").join("resources");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("horizon-resources.json"), "{}").unwrap();
        assert_eq!(find_resource_root(&temp).unwrap(), nested);
        let _ = fs::remove_dir_all(temp);
    }

    fn temporary_test_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "horizon-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write_test_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = File::create(path).unwrap();
        let mut archive = zip::ZipWriter::new(file);
        for (name, bytes) in entries {
            archive
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(bytes).unwrap();
        }
        archive.finish().unwrap();
    }

    #[test]
    fn rejects_parent_traversal_entries_before_writing_outside_stage() {
        let temp = temporary_test_dir("zip-traversal");
        let archive = temp.join("unsafe.zip");
        let stage = temp.join("stage");
        fs::create_dir(&stage).unwrap();
        write_test_zip(&archive, &[( "../outside.txt", b"nope" )]);

        let error = extract_safely(&archive, &stage).unwrap_err();
        assert!(error.contains("небезопасный путь"));
        assert!(!temp.join("outside.txt").exists());
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn rejects_duplicate_archive_paths() {
        let temp = temporary_test_dir("zip-duplicate");
        let archive = temp.join("duplicate.zip");
        let stage = temp.join("stage");
        fs::create_dir(&stage).unwrap();
        write_test_zip(&archive, &[("resources/data.bin", b"first"), ("resources/data.bin", b"second")]);

        let error = extract_safely(&archive, &stage).unwrap_err();
        assert!(error.contains("повторяющиеся пути"));
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn rejects_ambiguous_resource_roots() {
        let temp = temporary_test_dir("marker-ambiguous");
        for name in ["first", "second"] {
            let dir = temp.join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("horizon-resources.json"), "{}").unwrap();
        }
        assert!(find_resource_root(&temp).unwrap_err().contains("несколько наборов"));
        let _ = fs::remove_dir_all(temp);
    }
}
