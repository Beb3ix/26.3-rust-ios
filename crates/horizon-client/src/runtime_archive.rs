//! Verified installer for the pinned Horizon iOS Minecraft 26.3 resource archive.
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, TryLockError,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use zip::ZipArchive;

// Immutable pinned URL: avoid the unauthenticated GitHub Releases API,
// which can return HTTP 403 to mobile clients under API rate limiting.
const ARCHIVE_ASSET: &str = "26.3.3.zip";
const ARCHIVE_URL: &str =
    "https://github.com/Beb3ix/26.3-rust-ios/releases/download/runtime-26.3/26.3.3.zip";
const ARCHIVE_SIZE: u64 = 895_192_012;
const ARCHIVE_SHA256: &str = "472e8a9c0be17ffc1deb37181890feb76b342078f442a146a48558634ac394b2";
const MAX_ARCHIVE: u64 = 2 * 1024 * 1024 * 1024;
const MAX_EXPANDED: u64 = 12 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;
const MAX_MARKER_DEPTH: usize = 5;
static NEXT: AtomicU64 = AtomicU64::new(0);

// The automatic first-run installer and the manual Settings action share the
// same partial archive and publication paths. Never let them mutate those
// paths concurrently within the app process.
static INSTALL_LOCK: Mutex<()> = Mutex::new(());

fn try_acquire_install_lock(lock: &Mutex<()>) -> Result<MutexGuard<'_, ()>, String> {
    match lock.try_lock() {
        Ok(guard) => Ok(guard),
        Err(TryLockError::WouldBlock) => {
            Err("Установка ресурсов уже выполняется. Дождитесь её завершения.".into())
        }
        // A previous panic may poison the mutex, but the installer uses unique
        // staging paths and a stable resumable partial file. Recover the lock so
        // the next attempt can validate and safely resume or restart the install.
        Err(TryLockError::Poisoned(error)) => Ok(error.into_inner()),
    }
}

/// Downloads the pinned resource archive, verifies its exact size and SHA-256,
/// safely extracts it, locates horizon-resources.json, then atomically publishes
/// that directory as <data directory>/resources.
pub fn install_pinned_github_release_resources(data_dir: impl AsRef<Path>) -> Result<u64, String> {
    install_pinned_github_release_resources_with_progress(data_dir, |_, _, _| {})
}

/// The current stage reported by the pinned resource installer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallStage {
    Download,
    Extract,
}

/// Validate the installed resource bundle before treating it as ready.
///
/// The old two-marker check accepted stale or truncated folders. The runtime
/// manifest pins the data version, while these files are consumed by the
/// registry, block-facts and renderer loaders. Reject symlinks and empty files
/// before the game loader opens them.
pub fn validate_resource_root(root: &Path) -> Result<(), String> {
    let root_metadata = fs::symlink_metadata(root)
        .map_err(|error| format!("Папка ресурсов недоступна: {error}"))?;
    if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
        return Err("Папка ресурсов должна быть обычной директорией.".into());
    }

    let read_json = |name: &str| -> Result<serde_json::Value, String> {
        let path = root.join(name);
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("Не найден файл ресурсов {name}: {error}"))?;
        if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() == 0 {
            return Err(format!(
                "Файл ресурсов {name} отсутствует, пуст или небезопасен."
            ));
        }
        serde_json::from_reader(File::open(&path).map_err(|error| format!("{name}: {error}"))?)
            .map_err(|error| format!("Повреждён JSON ресурсов {name}: {error}"))
    };

    let manifest = read_json("horizon-resources.json")?;
    if manifest
        .get("data_version")
        .and_then(serde_json::Value::as_i64)
        != Some(i64::from(horizon_world::DATA_VERSION))
    {
        return Err("Ресурсы относятся к другой версии данных Horizon.".into());
    }

    let behaviours = read_json("block-behaviours.json")?;
    if behaviours.is_null() {
        return Err("Файл block-behaviours.json не содержит данных.".into());
    }
    let facts = read_json("facts.json")?;
    if facts.is_null() {
        return Err("Файл facts.json не содержит данных.".into());
    }
    let tags = read_json("block-tags.json")?;
    if !tags.is_object() {
        return Err("Файл block-tags.json имеет неверную структуру.".into());
    }

    let assets = root.join("assets");
    let assets_metadata = fs::symlink_metadata(&assets)
        .map_err(|error| format!("Папка assets не найдена: {error}"))?;
    if assets_metadata.file_type().is_symlink() || !assets_metadata.is_dir() {
        return Err("Папка assets отсутствует или небезопасна.".into());
    }
    Ok(())
}

/// Same pinned installer with byte-level download and extraction progress for the launcher UI.
pub fn install_pinned_github_release_resources_with_progress<F>(
    data_dir: impl AsRef<Path>,
    on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(InstallStage, u64, u64),
{
    let _guard = try_acquire_install_lock(&INSTALL_LOCK)?;
    install_archive(ARCHIVE_URL, data_dir.as_ref(), on_progress)
}

fn install_archive<F>(url: &str, data_dir: &Path, mut on_progress: F) -> Result<u64, String>
where
    F: FnMut(InstallStage, u64, u64),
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
    // Stable across attempts so a dropped connection or app restart can resume this exact archive.
    let zip_path = root.join(".horizon-resources-26.3.zip.part");
    let stage = root.join(format!(".horizon-resources-{id}.staging"));
    let publish = root.join(format!(".horizon-resources-{id}.publish"));
    let target = root.join("resources");
    let backup = root.join(format!(".horizon-resources-{id}.backup"));

    let result = (|| {
        download_archive(url, &zip_path, &mut |done, total| {
            on_progress(InstallStage::Download, done, total);
        })?;

        fs::create_dir(&stage).map_err(|e| format!("Подготовка распаковки: {e}"))?;
        extract_safely_with_progress(&zip_path, &stage, |done, total| {
            on_progress(InstallStage::Extract, done, total);
        })?;
        let resource_root = find_resource_root(&stage)?;
        validate_resource_root(&resource_root)?;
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
            if had_old {
                let _ = fs::rename(&backup, &target);
            }
            return Err(format!("Установка папки resources: {error}"));
        }
        if had_old {
            let _ = fs::remove_dir_all(&backup);
        }
        Ok(ARCHIVE_SIZE)
    })();

    if result.is_ok() {
        let _ = fs::remove_file(&zip_path);
    }
    let _ = fs::remove_dir_all(&stage);
    let _ = fs::remove_dir_all(&publish);
    if result.is_err() && backup.exists() && !target.exists() {
        let _ = fs::rename(&backup, &target);
    } else if result.is_err() {
        let _ = fs::remove_dir_all(&backup);
    }
    result
}

/// Download into a persistent partial file. On the next launch, hash the bytes
/// already on disk and ask the HTTPS server for only the missing range. A server
/// that ignores Range is handled by restarting from byte zero; a malformed
/// Content-Range is rejected rather than appending unrelated bytes.
fn download_archive<F>(url: &str, zip_path: &Path, on_progress: &mut F) -> Result<(), String>
where
    F: FnMut(u64, u64),
{
    download_archive_with_expected(url, zip_path, ARCHIVE_SIZE, ARCHIVE_SHA256, on_progress)
}

fn download_archive_with_expected<F>(
    url: &str,
    zip_path: &Path,
    expected_size: u64,
    expected_sha256: &str,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(u64, u64),
{
    let mut existing = match fs::symlink_metadata(zip_path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err("Временный архив является символической ссылкой.".into());
        }
        Ok(metadata) if !metadata.is_file() => {
            return Err("Путь временного архива занят не файлом.".into());
        }
        Ok(metadata) => metadata.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
        Err(error) => return Err(format!("Проверка частичного архива: {error}")),
    };

    if existing > expected_size {
        fs::remove_file(zip_path)
            .map_err(|e| format!("Удаление повреждённого частичного архива: {e}"))?;
        existing = 0;
    }

    let mut hash = Sha256::new();
    if existing > 0 {
        let mut partial =
            File::open(zip_path).map_err(|e| format!("Открытие частичного архива: {e}"))?;
        let mut buffer = [0u8; 128 * 1024];
        let mut read_total = 0u64;
        loop {
            let count = partial
                .read(&mut buffer)
                .map_err(|e| format!("Проверка частичного архива: {e}"))?;
            if count == 0 {
                break;
            }
            read_total = read_total.saturating_add(count as u64);
            hash.update(&buffer[..count]);
        }
        if read_total != existing {
            return Err("Размер частичного архива изменился во время проверки.".into());
        }
        if existing == expected_size {
            let actual = format!("{:x}", hash.clone().finalize());
            if actual.eq_ignore_ascii_case(expected_sha256) {
                on_progress(expected_size, expected_size);
                return Ok(());
            }
            fs::remove_file(zip_path)
                .map_err(|e| format!("Удаление архива с неверной контрольной суммой: {e}"))?;
            existing = 0;
            hash = Sha256::new();
        }
    }

    on_progress(existing, expected_size);
    let mut request = ureq::get(url)
        .set("Accept", "application/octet-stream")
        .set("User-Agent", "Horizon-Launcher-iOS");
    let range_header = format!("bytes={existing}-");
    if existing > 0 {
        request = request.set("Range", &range_header);
    }
    let response = request
        .call()
        .map_err(|e| format!("Загрузка архива: {e}"))?;
    let status = response.status();
    let append = if existing > 0 && status == 206 {
        let content_range = response
            .header("Content-Range")
            .ok_or("Сервер не сообщил Content-Range для продолжения загрузки.")?;
        if !is_expected_content_range(content_range, existing, expected_size) {
            return Err("Сервер вернул некорректный диапазон при продолжении загрузки.".into());
        }
        true
    } else if status == 200 {
        // Some HTTPS hosts ignore Range. Never append a full response to a partial ZIP.
        existing = 0;
        hash = Sha256::new();
        false
    } else {
        return Err(format!(
            "Сервер вернул HTTP {status} вместо полного файла или диапазона."
        ));
    };

    let expected_response = expected_size - existing;
    if let Some(length) = response.header("Content-Length")
        && length
            .parse::<u64>()
            .ok()
            .is_some_and(|length| length != expected_response)
    {
        return Err("Размер ответа HTTP не совпадает с ожидаемым остатком архива.".into());
    }

    let mut input = response.into_reader();
    let mut output = OpenOptions::new()
        .write(true)
        .create(true)
        .append(append)
        .truncate(!append)
        .open(zip_path)
        .map_err(|e| format!("Создание частичного архива: {e}"))?;
    let mut total = existing;
    let mut last_reported = total;
    let mut buffer = [0u8; 128 * 1024];
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|e| format!("Загрузка прервана; частичный архив сохранён: {e}"))?;
        if count == 0 {
            break;
        }
        total = total.saturating_add(count as u64);
        if total > expected_size {
            return Err("Загруженный архив больше ожидаемого.".into());
        }
        hash.update(&buffer[..count]);
        output
            .write_all(&buffer[..count])
            .map_err(|e| format!("Запись частичного архива: {e}"))?;
        if total.saturating_sub(last_reported) >= 1024 * 1024 {
            output
                .sync_data()
                .map_err(|e| format!("Сохранение прогресса загрузки: {e}"))?;
            on_progress(total, expected_size);
            last_reported = total;
        }
    }
    output
        .sync_all()
        .map_err(|e| format!("Сохранение архива: {e}"))?;
    drop(output);

    on_progress(total, expected_size);
    if total != expected_size {
        return Err(format!(
            "Архив загружен не полностью: {total} из {expected_size} байт. Повторная попытка продолжит загрузку."
        ));
    }
    let actual = format!("{:x}", hash.finalize());
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        fs::remove_file(zip_path)
            .map_err(|e| format!("Удаление архива с неверной контрольной суммой: {e}"))?;
        return Err("SHA-256 архива не совпадает. Повреждённая загрузка удалена.".into());
    }
    Ok(())
}

fn is_expected_content_range(value: &str, start: u64, total: u64) -> bool {
    let prefix = format!("bytes {start}-");
    let suffix = format!("/{total}");
    value
        .strip_prefix(&prefix)
        .and_then(|value| value.strip_suffix(&suffix))
        .and_then(|value| value.parse::<u64>().ok())
        == total.checked_sub(1)
}

/// Find the one prepared-resource root inside the extracted archive.
fn find_resource_root(stage: &Path) -> Result<PathBuf, String> {
    fn visit(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) -> Result<(), String> {
        if depth > MAX_MARKER_DEPTH {
            return Ok(());
        }
        let marker = dir.join("horizon-resources.json");
        if marker.is_file() {
            found.push(dir.to_path_buf());
            return Ok(());
        }
        for entry in fs::read_dir(dir).map_err(|e| format!("Чтение распакованного архива: {e}"))?
        {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() {
                return Err("В архиве обнаружена символическая ссылка.".into());
            }
            if kind.is_dir() {
                visit(&entry.path(), depth + 1, found)?;
            }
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
    extract_safely_with_progress(zip_path, destination, |_, _| {})
}

fn extract_safely_with_progress<F>(
    zip_path: &Path,
    destination: &Path,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, u64),
{
    let file = File::open(zip_path).map_err(|e| format!("Открытие ZIP: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Повреждённый ZIP: {e}"))?;
    if archive.is_empty() || archive.len() > MAX_ENTRIES {
        return Err("Недопустимое количество файлов в ZIP.".into());
    }
    let total_expanded = (0..archive.len()).try_fold(0u64, |total, index| {
        let entry = archive
            .by_index(index)
            .map_err(|e| format!("Чтение ZIP: {e}"))?;
        Ok::<u64, String>(total.saturating_add(entry.size()))
    })?;
    let mut seen = HashSet::new();
    let mut expanded = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    on_progress(0, total_expanded);
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("Чтение ZIP: {e}"))?;
        let relative = entry
            .enclosed_name()
            .ok_or("В ZIP найден небезопасный путь.")?
            .to_path_buf();
        if relative.as_os_str().is_empty() {
            return Err("Пустой путь в ZIP.".into());
        }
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
        let next_expanded = expanded.saturating_add(entry.size());
        if next_expanded > MAX_EXPANDED {
            return Err("Распакованный архив превышает лимит 12 ГБ.".into());
        }
        let path = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|e| format!("Создание папки: {e}"))?;
            expanded = next_expanded;
            on_progress(expanded, total_expanded);
            continue;
        }
        fs::create_dir_all(path.parent().ok_or("У файла ZIP нет родительской папки.")?)
            .map_err(|e| format!("Создание папки файла: {e}"))?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("Создание файла {}: {e}", path.display()))?;
        let mut copied = 0u64;
        let mut last_reported = 0u64;
        loop {
            let count = entry
                .read(&mut buffer)
                .map_err(|e| format!("Распаковка ZIP: {e}"))?;
            if count == 0 {
                break;
            }
            copied = copied.saturating_add(count as u64);
            if copied > entry.size() {
                return Err("Файл в ZIP превышает заявленный размер.".into());
            }
            output
                .write_all(&buffer[..count])
                .map_err(|e| format!("Запись распакованного файла: {e}"))?;
            if copied.saturating_sub(last_reported) >= 1024 * 1024 {
                on_progress(expanded.saturating_add(copied), total_expanded);
                last_reported = copied;
            }
        }
        if copied != entry.size() {
            return Err("Размер распакованного файла не совпадает.".into());
        }
        output
            .sync_all()
            .map_err(|e| format!("Сохранение распакованного файла: {e}"))?;
        expanded = next_expanded;
        on_progress(expanded, total_expanded);
    }
    on_progress(total_expanded, total_expanded);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_second_installer_while_the_first_holds_the_lock() {
        let lock = Mutex::new(());
        let first = try_acquire_install_lock(&lock).unwrap();
        let second = try_acquire_install_lock(&lock);
        assert!(
            second
                .unwrap_err()
                .contains("Установка ресурсов уже выполняется")
        );
        drop(first);
        assert!(try_acquire_install_lock(&lock).is_ok());
    }
    #[test]
    fn resumes_a_partial_archive_with_an_http_range() {
        use std::{net::TcpListener, thread};

        let payload = b"complete runtime archive payload";
        let split = 9usize;
        let expected_hash = format!("{:x}", Sha256::digest(payload));
        let temp = temporary_test_dir("resume-download");
        let partial = temp.join("runtime.zip.part");
        fs::write(&partial, &payload[..split]).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server_payload = payload.to_vec();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            let request = String::from_utf8_lossy(&request);
            assert!(
                request
                    .lines()
                    .any(|line| line.eq_ignore_ascii_case(&format!("Range: bytes={split}-")))
            );
            let remaining = &server_payload[split..];
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                remaining.len(),
                split,
                server_payload.len() - 1,
                server_payload.len()
            );
            stream.write_all(header.as_bytes()).unwrap();
            stream.write_all(remaining).unwrap();
        });

        let url = format!("http://{address}/runtime.zip");
        let mut progress = Vec::new();
        download_archive_with_expected(
            &url,
            &partial,
            payload.len() as u64,
            &expected_hash,
            &mut |done, total| progress.push((done, total)),
        )
        .unwrap();
        server.join().unwrap();

        assert_eq!(fs::read(&partial).unwrap(), payload);
        assert!(
            progress.first().is_some_and(
                |(done, total)| *done == split as u64 && *total == payload.len() as u64
            )
        );
        assert_eq!(
            progress.last(),
            Some(&(payload.len() as u64, payload.len() as u64))
        );
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn restarts_cleanly_when_server_ignores_range() {
        use std::{net::TcpListener, thread};

        let payload = b"complete runtime archive payload";
        let expected_hash = format!("{:x}", Sha256::digest(payload));
        let temp = temporary_test_dir("range-ignored");
        let partial = temp.join("runtime.zip.part");
        fs::write(&partial, b"old partial").unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server_payload = payload.to_vec();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            let request = String::from_utf8_lossy(&request);
            assert!(
                request
                    .lines()
                    .any(|line| line.eq_ignore_ascii_case("Range: bytes=11-"))
            );
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_payload.len()
            );
            stream.write_all(header.as_bytes()).unwrap();
            stream.write_all(&server_payload).unwrap();
        });

        let url = format!("http://{address}/runtime.zip");
        download_archive_with_expected(
            &url,
            &partial,
            payload.len() as u64,
            &expected_hash,
            &mut |_, _| {},
        )
        .unwrap();
        server.join().unwrap();

        assert_eq!(fs::read(&partial).unwrap(), payload);
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn rejects_incorrect_content_ranges() {
        assert!(is_expected_content_range("bytes 100-999/1000", 100, 1000));
        assert!(!is_expected_content_range("bytes 99-999/1000", 100, 1000));
        assert!(!is_expected_content_range("bytes 100-998/1000", 100, 1000));
        assert!(!is_expected_content_range("bytes 100-999/1001", 100, 1000));
    }

    #[test]
    fn release_constants_are_consistent() {
        assert_eq!(ARCHIVE_ASSET, "26.3.3.zip");
        assert_eq!(ARCHIVE_SIZE, 895_192_012);
        assert_eq!(ARCHIVE_SHA256.len(), 64);
    }
    #[test]
    fn validates_resource_root_and_rejects_stale_data_versions() {
        let temp = temporary_test_dir("resource-root-validation");
        fs::create_dir(temp.join("assets")).unwrap();
        fs::write(
            temp.join("horizon-resources.json"),
            format!(r#"{{"data_version":{}}}"#, horizon_world::DATA_VERSION),
        )
        .unwrap();
        fs::write(temp.join("block-behaviours.json"), "{}").unwrap();
        fs::write(temp.join("facts.json"), "{}").unwrap();
        fs::write(temp.join("block-tags.json"), "{}").unwrap();

        assert!(validate_resource_root(&temp).is_ok());

        fs::write(temp.join("horizon-resources.json"), r#"{"data_version":0}"#).unwrap();
        assert!(
            validate_resource_root(&temp)
                .unwrap_err()
                .contains("другой версии")
        );
        let _ = fs::remove_dir_all(temp);
    }

    #[cfg(unix)]
    #[test]
    fn resource_validation_rejects_symlinked_markers() {
        use std::os::unix::fs::symlink;

        let temp = temporary_test_dir("resource-root-symlink");
        fs::create_dir(temp.join("assets")).unwrap();
        fs::write(
            temp.join("horizon-resources.json"),
            format!(r#"{{"data_version":{}}}"#, horizon_world::DATA_VERSION),
        )
        .unwrap();
        fs::write(temp.join("block-behaviours.json"), "{}").unwrap();
        fs::write(temp.join("facts.json"), "{}").unwrap();
        fs::write(temp.join("block-tags.json.real"), "{}").unwrap();
        symlink(
            temp.join("block-tags.json.real"),
            temp.join("block-tags.json"),
        )
        .unwrap();

        assert!(
            validate_resource_root(&temp)
                .unwrap_err()
                .contains("небезопасен")
        );
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn marker_must_be_present() {
        let temp = std::env::temp_dir().join(format!(
            "horizon-marker-test-{}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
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
            writer
                .start_file("../escape.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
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
    fn extraction_reports_monotonic_byte_progress() {
        let temp = temporary_test_dir("extract-progress");
        let archive = temp.join("progress.zip");
        write_test_zip(&archive, &[("one.txt", b"first"), ("two.txt", b"second")]);
        let destination = temp.join("out");
        fs::create_dir_all(&destination).unwrap();

        let mut progress = Vec::new();
        extract_safely_with_progress(&archive, &destination, |done, total| {
            progress.push((done, total));
        })
        .unwrap();

        assert_eq!(progress.first(), Some(&(0, 11)));
        assert_eq!(progress.last(), Some(&(11, 11)));
        assert!(progress.windows(2).all(|pair| pair[0].0 <= pair[1].0));
        assert_eq!(fs::read(destination.join("one.txt")).unwrap(), b"first");
        assert_eq!(fs::read(destination.join("two.txt")).unwrap(), b"second");
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn finds_nested_resource_directory() {
        let temp = std::env::temp_dir().join(format!(
            "horizon-marker-test-{}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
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
        write_test_zip(&archive, &[("../outside.txt", b"nope")]);

        let error = extract_safely(&archive, &stage).unwrap_err();
        assert!(error.contains("небезопасный путь"));
        assert!(!temp.join("outside.txt").exists());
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
        assert!(
            find_resource_root(&temp)
                .unwrap_err()
                .contains("несколько наборов")
        );
        let _ = fs::remove_dir_all(temp);
    }
}
