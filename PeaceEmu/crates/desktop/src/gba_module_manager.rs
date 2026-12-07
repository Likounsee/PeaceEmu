//! Optional GBA module download and installation.
#![forbid(unsafe_code)]

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ureq::ResponseExt;

const MODULE_CATALOG: &str = include_str!("../assets/modules/catalog.json");
const MAX_RELEASES_BYTES: u64 = 2 * 1024 * 1024;
const EXE_NAME: &str = "peaceemu-gba-desktop.exe";
const CHECKSUM_NAME: &str = "peaceemu-gba-desktop.exe.sha256";

#[derive(Clone, Debug)]
pub(crate) struct InstallProgress {
    pub(crate) percent: u8,
    pub(crate) stage: &'static str,
    pub(crate) detail: String,
}

#[derive(Deserialize)]
struct ModuleCatalog {
    schema_version: u32,
    modules: Vec<ModuleDescriptor>,
}

#[derive(Clone, Deserialize)]
struct ModuleDescriptor {
    id: String,
    repository: String,
    release_api: String,
    tag_prefix: String,
    minimum_peaceemu_version: String,
    platforms: Vec<String>,
    assets: ModuleAssets,
    max_download_bytes: u64,
}

#[derive(Clone, Deserialize)]
struct ModuleAssets {
    executable: String,
    sha256: String,
}

fn gba_module_descriptor() -> Result<ModuleDescriptor, String> {
    let catalog: ModuleCatalog = serde_json::from_str(MODULE_CATALOG)
        .map_err(|error| format!("Embedded module catalogue is invalid: {error}"))?;
    if catalog.schema_version != 1 {
        return Err("Unsupported embedded module catalogue schema.".to_owned());
    }
    let module = catalog
        .modules
        .into_iter()
        .find(|module| module.id == "gba")
        .ok_or_else(|| "The GBA module is missing from the module catalogue.".to_owned())?;
    let expected_api = format!(
        "https://api.github.com/repos/{}/releases?per_page=20",
        module.repository
    );
    if module.repository.split('/').count() != 2
        || module
            .repository
            .bytes()
            .any(|byte| !(byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_')))
        || module.release_api != expected_api
        || module.tag_prefix != "gba-module-"
        || parse_semver(&module.minimum_peaceemu_version).is_none()
        || module.platforms.is_empty()
        || module.assets.executable != EXE_NAME
        || module.assets.sha256 != CHECKSUM_NAME
        || module.max_download_bytes == 0
        || module.max_download_bytes > 100 * 1024 * 1024
    {
        return Err("The GBA module catalogue entry failed validation.".to_owned());
    }
    Ok(module)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn module_root() -> Result<PathBuf, String> {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return Ok(PathBuf::from(local)
            .join("PeaceEmu")
            .join("modules")
            .join("gba"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        return Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("PeaceEmu")
            .join("modules")
            .join("gba"));
    }
    Err("Could not locate a user-writable PeaceEmu data directory.".to_owned())
}

fn version_number(tag: &str) -> Option<(u64, u64, u64)> {
    version_number_with_prefix(tag, "gba-module-")
}

fn version_number_with_prefix(tag: &str, prefix: &str) -> Option<(u64, u64, u64)> {
    let version = tag.strip_prefix(prefix)?;
    let mut parts = version.split('.');
    let major = parse_version_component(parts.next()?)?;
    let minor = parse_version_component(parts.next()?)?;
    let patch = parse_version_component(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_app_version(version: &str) -> Option<(u64, u64, u64)> {
    // Cargo package versions may carry a prerelease suffix (for example 0.3.0-dev).
    // Compare the numeric release components for host compatibility instead of
    // rejecting every development build as an unparsable version.
    let release = version.split(['-', '+']).next()?;
    parse_semver(release)
}

fn parse_semver(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.');
    let major = parse_version_component(parts.next()?)?;
    let minor = parse_version_component(parts.next()?)?;
    let patch = parse_version_component(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn current_platform_id() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "windows-x86_64"
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "windows-aarch64"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "linux-x86_64"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "macos-aarch64"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "macos-x86_64"
    } else {
        "unsupported"
    }
}

fn parse_version_component(component: &str) -> Option<u64> {
    if component.is_empty()
        || (component.len() > 1 && component.starts_with('0'))
        || !component.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    component.parse().ok()
}

/// Returns module IDs that can actually be installed on this host and app version.
pub(crate) fn available_module_ids() -> Vec<String> {
    let Ok(module) = gba_module_descriptor() else {
        return Vec::new();
    };
    let platform = current_platform_id();
    let app_version = parse_app_version(env!("CARGO_PKG_VERSION"));
    let minimum_version = parse_semver(&module.minimum_peaceemu_version);
    match (app_version, minimum_version) {
        (Some(app), Some(minimum))
            if module
                .platforms
                .iter()
                .any(|supported| supported == platform)
                && app >= minimum =>
        {
            vec![module.id]
        }
        _ => Vec::new(),
    }
}

/// Removes only versioned GBA module package directories. User data lives elsewhere.
pub(crate) fn uninstall_all() -> Result<usize, String> {
    let root = module_root()?;
    remove_installed_versions(&root)
}

fn remove_installed_versions(root: &Path) -> Result<usize, String> {
    let metadata = match fs::symlink_metadata(root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(format!("Could not inspect GBA module directory: {error}")),
    };
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("GBA module path is not a safe, regular directory.".to_owned());
    }

    let entries = fs::read_dir(root)
        .map_err(|error| format!("Could not list installed GBA modules: {error}"))?;
    let mut removed = 0usize;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("Could not inspect GBA module entry: {error}"))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if version_number(name).is_none() {
            continue;
        }
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("Could not inspect installed GBA package: {error}"))?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            continue;
        }
        fs::remove_dir_all(&path).map_err(|error| {
            format!(
                "Could not uninstall GBA package {}: {error}",
                path.display()
            )
        })?;
        removed += 1;
    }
    Ok(removed)
}

const GB_GBC_MINIMUM_MODULE_VERSION: (u64, u64, u64) = (0, 1, 2);

fn version_supports_gb(name: &str) -> bool {
    version_number(name).is_some_and(|version| version >= GB_GBC_MINIMUM_MODULE_VERSION)
}

/// True only when the installed executable is new enough to dispatch GB/GBC ROMs.
pub(crate) fn executable_supports_gb(executable: &Path) -> bool {
    executable
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .is_some_and(version_supports_gb)
}

/// Returns the newest installed GBA executable whose persisted digest still matches.
pub(crate) fn installed_executable_path() -> Option<PathBuf> {
    let root = module_root().ok()?;
    let mut versions = fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let number = version_number(&name)?;
            let exe = entry.path().join(EXE_NAME);
            let checksum = entry.path().join(CHECKSUM_NAME);
            let bytes = fs::read(&exe).ok()?;
            let expected = fs::read_to_string(checksum).ok()?;
            checksum_matches(&bytes, &expected).then_some((number, exe))
        })
        .collect::<Vec<_>>();
    versions.sort_by_key(|(number, _)| *number);
    versions.pop().map(|(_, path)| path)
}

fn checksum_matches(bytes: &[u8], checksum_text: &str) -> bool {
    let Some(expected) = checksum_text.split_whitespace().next() else {
        return false;
    };
    expected.len() == 64
        && expected.bytes().all(|byte| byte.is_ascii_hexdigit())
        && format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected)
}

fn persist_checksum(directory: &std::path::Path, expected: &str) -> Result<(), String> {
    let checksum_path = directory.join(CHECKSUM_NAME);
    let temporary_path = directory.join(format!(".{CHECKSUM_NAME}.part"));
    if fs::read_to_string(&checksum_path)
        .ok()
        .and_then(|contents| contents.split_whitespace().next().map(str::to_owned))
        .is_some_and(|installed| installed.eq_ignore_ascii_case(expected))
    {
        return Ok(());
    }
    fs::write(&temporary_path, format!("{expected}  {EXE_NAME}\n"))
        .map_err(|error| format!("Could not persist GBA module checksum: {error}"))?;
    if checksum_path.exists() {
        fs::remove_file(&checksum_path)
            .map_err(|error| format!("Could not replace GBA module checksum: {error}"))?;
    }
    fs::rename(&temporary_path, &checksum_path)
        .map_err(|error| format!("Could not finalize GBA module checksum: {error}"))?;
    Ok(())
}
/// Downloads the newest published module release, verifies its SHA-256 sidecar,
/// and installs it into a version-specific directory without overwriting prior builds.
pub(crate) fn install_latest(mut report: impl FnMut(InstallProgress)) -> Result<PathBuf, String> {
    report(InstallProgress {
        percent: 1,
        stage: "prepare",
        detail: String::new(),
    });
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(20)))
        .build()
        .into();
    let module = gba_module_descriptor()?;
    let platform = current_platform_id();
    if !module
        .platforms
        .iter()
        .any(|supported| supported == platform)
    {
        return Err(format!(
            "The GBA module is not available for this platform yet ({platform})."
        ));
    }
    let app_version = parse_app_version(env!("CARGO_PKG_VERSION"))
        .expect("the desktop package version must be valid semantic versioning");
    let minimum_version = parse_semver(&module.minimum_peaceemu_version)
        .expect("the validated catalogue minimum version must be valid");
    if app_version < minimum_version {
        return Err(format!(
            "The GBA module requires PeaceEmu {} or newer.",
            module.minimum_peaceemu_version
        ));
    }
    report(InstallProgress {
        percent: 4,
        stage: "catalogue",
        detail: String::new(),
    });
    let mut response = agent
        .get(&module.release_api)
        .header("User-Agent", "PeaceEmu-module-manager")
        .call()
        .map_err(|error| format!("Could not retrieve the GBA module catalogue: {error}"))?;
    let mut json = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_RELEASES_BYTES + 1)
        .read_to_end(&mut json)
        .map_err(|error| format!("Could not read GBA release catalogue: {error}"))?;
    if json.len() as u64 > MAX_RELEASES_BYTES {
        return Err("GBA release catalogue exceeds the safety limit.".to_owned());
    }
    let releases: Vec<Release> = serde_json::from_slice(&json)
        .map_err(|error| format!("GBA release catalogue is invalid: {error}"))?;
    let release = releases
        .into_iter()
        .filter(|release| {
            !release.draft
                && version_number_with_prefix(&release.tag_name, &module.tag_prefix).is_some()
        })
        .filter(|release| {
            release
                .assets
                .iter()
                .any(|asset| asset.name == module.assets.executable)
                && release
                    .assets
                    .iter()
                    .any(|asset| asset.name == module.assets.sha256)
        })
        .max_by_key(|release| {
            version_number_with_prefix(&release.tag_name, &module.tag_prefix)
                .expect("release version was validated")
        })
        .ok_or_else(|| "No compatible downloadable GBA module release was found.".to_owned())?;
    let exe_asset = release
        .assets
        .iter()
        .find(|asset| asset.name == module.assets.executable)
        .expect("release asset presence was checked");
    let checksum_asset = release
        .assets
        .iter()
        .find(|asset| asset.name == module.assets.sha256)
        .expect("release checksum presence was checked");
    if exe_asset.size == 0
        || exe_asset.size > module.max_download_bytes
        || !official_release_asset_url(
            &exe_asset.browser_download_url,
            &module.repository,
            &release.tag_name,
        )
        || !official_release_asset_url(
            &checksum_asset.browser_download_url,
            &module.repository,
            &release.tag_name,
        )
    {
        return Err("GBA release contains invalid or oversized download metadata.".to_owned());
    }
    let exe_bytes = download_asset(
        &agent,
        &exe_asset.browser_download_url,
        module.max_download_bytes,
        exe_asset.size,
        DownloadProgress {
            start: 8,
            end: 65,
            stage: "download",
        },
        &mut report,
    )?;
    if exe_bytes.len() as u64 != exe_asset.size {
        return Err("GBA module download size does not match the release metadata.".to_owned());
    }
    let checksum_bytes = download_asset(
        &agent,
        &checksum_asset.browser_download_url,
        1024,
        checksum_asset.size,
        DownloadProgress {
            start: 65,
            end: 70,
            stage: "download_checksum",
        },
        &mut report,
    )?;
    let checksum_text = std::str::from_utf8(&checksum_bytes)
        .map_err(|_| "GBA release checksum is not valid UTF-8.".to_owned())?;
    let expected = checksum_text
        .split_whitespace()
        .next()
        .ok_or_else(|| "GBA release checksum is empty.".to_owned())?;
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("GBA release checksum has an invalid SHA-256 digest.".to_owned());
    }
    report(InstallProgress {
        percent: 72,
        stage: "verify",
        detail: "SHA-256".to_owned(),
    });
    let actual = format!("{:x}", Sha256::digest(&exe_bytes));
    if !actual.eq_ignore_ascii_case(expected) {
        return Err("GBA module SHA-256 verification failed; nothing was installed.".to_owned());
    }

    report(InstallProgress {
        percent: 82,
        stage: "extract_skipped",
        detail: "standalone executable".to_owned(),
    });
    let destination = module_root()?.join(&release.tag_name);
    fs::create_dir_all(&destination)
        .map_err(|error| format!("Could not create GBA module directory: {error}"))?;
    let final_path = destination.join(EXE_NAME);
    if final_path.is_file() {
        let existing = fs::read(&final_path)
            .map_err(|error| format!("Could not verify the installed GBA module: {error}"))?;
        if checksum_matches(&existing, expected) {
            persist_checksum(&destination, expected)?;
            report(InstallProgress {
                percent: 100,
                stage: "done",
                detail: "already installed".to_owned(),
            });
            return Ok(final_path);
        }
        // The downloaded bytes have already passed the release SHA-256 check.
        // Replace a damaged same-version executable instead of leaving updates stuck.
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| format!("System clock is invalid: {error}"))?
        .as_nanos();
    let staging = destination.join(format!(".module-{nonce}.part"));
    let result: Result<PathBuf, String> = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)
            .map_err(|error| format!("Could not stage GBA module: {error}"))?;
        let mut written = 0usize;
        for chunk in exe_bytes.chunks(64 * 1024) {
            file.write_all(chunk)
                .map_err(|error| format!("Could not write GBA module: {error}"))?;
            written += chunk.len();
            let percent = 84 + ((written as u64 * 14) / exe_bytes.len() as u64) as u8;
            report(InstallProgress {
                percent: percent.min(98),
                stage: "install",
                detail: format!("{written} / {} bytes", exe_bytes.len()),
            });
        }
        file.sync_all()
            .map_err(|error| format!("Could not flush GBA module: {error}"))?;
        if final_path.exists() {
            fs::remove_file(&final_path)
                .map_err(|error| format!("Could not replace damaged GBA module: {error}"))?;
        }
        fs::rename(&staging, &final_path)
            .map_err(|error| format!("Could not complete GBA module installation: {error}"))?;
        Ok(final_path.clone())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staging);
    }
    let installed = result?;
    report(InstallProgress {
        percent: 99,
        stage: "finalize",
        detail: String::new(),
    });
    persist_checksum(&destination, expected)?;
    report(InstallProgress {
        percent: 100,
        stage: "done",
        detail: String::new(),
    });
    Ok(installed)
}

fn official_release_asset_url(url: &str, repository: &str, tag: &str) -> bool {
    url.starts_with(&format!(
        "https://github.com/{repository}/releases/download/{tag}/"
    )) && !url
        .bytes()
        .any(|byte| byte.is_ascii_control() || byte.is_ascii_whitespace() || byte == b'\\')
}

struct DownloadProgress {
    start: u8,
    end: u8,
    stage: &'static str,
}

fn download_asset(
    agent: &ureq::Agent,
    url: &str,
    maximum: u64,
    expected_size: u64,
    progress: DownloadProgress,
    report: &mut impl FnMut(InstallProgress),
) -> Result<Vec<u8>, String> {
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| format!("Could not download GBA module asset: {error}"))?;
    let final_url = response.get_uri().to_string();
    if !(final_url.starts_with("https://github.com/")
        || final_url.starts_with("https://release-assets.githubusercontent.com/")
        || final_url.starts_with("https://objects.githubusercontent.com/"))
    {
        return Err("GBA module download redirected to an untrusted host.".to_owned());
    }
    if let Some(length) = response
        .headers()
        .get("Content-Length")
        .and_then(|value| value.to_str().ok())
    {
        let length = length
            .parse::<u64>()
            .map_err(|_| "GBA module has an invalid Content-Length.".to_owned())?;
        if length == 0 || length > maximum {
            return Err("GBA module asset exceeds the accepted download size.".to_owned());
        }
    }
    if expected_size == 0 || expected_size > maximum {
        return Err("GBA module asset has an invalid expected size.".to_owned());
    }
    let mut bytes = Vec::with_capacity(expected_size.min(maximum) as usize);
    let mut buffer = [0u8; 64 * 1024];
    let mut reader = response.body_mut().as_reader();
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|error| format!("Could not read GBA module asset: {error}"))?;
        if count == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..count]);
        let received = bytes.len() as u64;
        if received > maximum {
            return Err("GBA module asset exceeds the accepted download size.".to_owned());
        }
        let span = u64::from(progress.end.saturating_sub(progress.start));
        let completed = (received.saturating_mul(span) / expected_size).min(span);
        report(InstallProgress {
            percent: (u64::from(progress.start) + completed) as u8,
            stage: progress.stage,
            detail: format!("{received} / {expected_size} bytes"),
        });
    }
    if bytes.is_empty() || bytes.len() as u64 != expected_size {
        return Err("GBA module asset size does not match the release metadata.".to_owned());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_removes_only_versioned_module_directories() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock must be valid")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("peaceemu-gba-uninstall-{nonce}"));
        let old = root.join("gba-module-0.1.0");
        let current = root.join("gba-module-0.2.3");
        let keep = root.join("manual-files");
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&current).unwrap();
        fs::create_dir_all(&keep).unwrap();
        fs::write(old.join(EXE_NAME), b"old module").unwrap();
        fs::write(current.join(EXE_NAME), b"current module").unwrap();
        fs::write(keep.join("notes.txt"), b"user data").unwrap();

        assert_eq!(remove_installed_versions(&root).unwrap(), 2);
        assert!(!old.exists());
        assert!(!current.exists());
        assert_eq!(
            fs::read(keep.join("notes.txt")).unwrap(),
            b"user data".to_vec()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn uninstall_of_a_missing_module_directory_is_idempotent() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock must be valid")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("peaceemu-gba-uninstall-missing-{nonce}"));
        assert_eq!(remove_installed_versions(&root).unwrap(), 0);
    }

    #[test]
    fn catalogue_availability_matches_the_current_host_target() {
        let available = available_module_ids();
        if current_platform_id() == "windows-x86_64"
            && parse_app_version(env!("CARGO_PKG_VERSION"))
                .is_some_and(|version| version >= (0, 2, 3))
        {
            assert!(available.iter().any(|id| id == "gba"));
        } else {
            assert!(!available.iter().any(|id| id == "gba"));
        }
    }

    #[test]
    fn installed_module_checksum_must_match_the_binary() {
        let bytes = b"verified module bytes";
        let digest = format!("{:x}", Sha256::digest(bytes));
        assert!(checksum_matches(bytes, &format!("{digest}  {EXE_NAME}")));
        assert!(!checksum_matches(
            b"tampered module bytes",
            &format!("{digest}  {EXE_NAME}")
        ));
        assert!(!checksum_matches(bytes, "not-a-sha256"));
        assert!(!checksum_matches(bytes, ""));
    }

    #[test]
    fn checksum_marker_is_written_reused_and_repaired() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock must be valid")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("peaceemu-gba-checksum-{nonce}"));
        fs::create_dir_all(&directory).expect("temporary test directory must be created");
        let expected = format!("{:x}", Sha256::digest(b"module bytes"));
        let checksum_path = directory.join(CHECKSUM_NAME);

        persist_checksum(&directory, &expected).expect("checksum must be persisted");
        assert!(checksum_matches(
            b"module bytes",
            &fs::read_to_string(&checksum_path).expect("checksum must be readable")
        ));

        persist_checksum(&directory, &expected).expect("matching checksum should be reused");
        fs::write(&checksum_path, "broken").expect("checksum marker should be corrupted");
        persist_checksum(&directory, &expected).expect("corrupt checksum should be repaired");
        assert!(checksum_matches(
            b"module bytes",
            &fs::read_to_string(&checksum_path).expect("repaired checksum must be readable")
        ));
        fs::remove_dir_all(directory).expect("temporary test directory must be removed");
    }

    #[test]
    fn only_the_combined_module_version_supports_gb_and_gbc_dispatch() {
        assert!(!version_supports_gb("gba-module-0.1.1"));
        assert!(version_supports_gb("gba-module-0.1.2"));
        assert!(version_supports_gb("gba-module-0.2.0"));
        assert!(executable_supports_gb(Path::new(
            "modules/gba-module-0.1.2/peaceemu-gba-desktop.exe"
        )));
        assert!(!executable_supports_gb(Path::new(
            "modules/gba-module-0.1.1/peaceemu-gba-desktop.exe"
        )));
    }

    #[test]
    fn parses_and_orders_canonical_semantic_release_versions() {
        assert_eq!(version_number("gba-module-0.1.7"), Some((0, 1, 7)));
        assert_eq!(version_number("gba-module-0.1.0"), Some((0, 1, 0)));
        assert_eq!(version_number("gba-module-0.2.1"), Some((0, 2, 1)));
        assert_eq!(version_number("gba-module-1.0.0"), Some((1, 0, 0)));
        assert!(version_number("gba-module-0.10.0") > version_number("gba-module-0.2.9"));
        assert_eq!(version_number("latest"), None);
        assert_eq!(version_number("gba-module-0.01.2"), None);
        assert_eq!(version_number("gba-module-0.1"), None);
        assert_eq!(version_number("gba-module-0.1.2-extra"), None);
    }

    #[test]
    fn embedded_module_catalogue_is_versioned_and_contains_gba() {
        let module = gba_module_descriptor().expect("checked-in GBA module entry must be valid");
        assert_eq!(module.id, "gba");
        assert_eq!(module.repository, "Likounsee/PeaceEmu-GB");
        assert_eq!(
            module.release_api,
            "https://api.github.com/repos/Likounsee/PeaceEmu-GB/releases?per_page=20"
        );
        assert_eq!(module.tag_prefix, "gba-module-");
        assert_eq!(module.minimum_peaceemu_version, "0.3.0");
        assert!(module
            .platforms
            .iter()
            .any(|platform| platform == "windows-x86_64"));
        assert_eq!(module.assets.executable, EXE_NAME);
        assert_eq!(module.assets.sha256, CHECKSUM_NAME);
        assert!(module.max_download_bytes > 0);
    }

    #[test]
    fn semantic_version_parser_rejects_noncanonical_versions() {
        assert_eq!(parse_semver("0.2.3"), Some((0, 2, 3)));
        assert_eq!(parse_semver("1.10.0"), Some((1, 10, 0)));
        assert_eq!(parse_semver("0.02.3"), None);
        assert_eq!(parse_semver("0.2"), None);
        assert_eq!(parse_semver("0.2.3-beta"), None);
    }

    #[test]
    fn app_version_parser_accepts_development_build_suffixes() {
        assert_eq!(parse_app_version("0.3.0-dev"), Some((0, 3, 0)));
        assert_eq!(parse_app_version("0.3.0+local"), Some((0, 3, 0)));
        assert_eq!(parse_app_version("0.2.3"), Some((0, 2, 3)));
        assert_eq!(parse_app_version("0.2-dev"), None);
    }

    #[test]
    fn catalogue_version_parser_uses_the_declared_tag_prefix() {
        assert_eq!(
            version_number_with_prefix("gba-module-0.3.1", "gba-module-"),
            Some((0, 3, 1))
        );
        assert_eq!(
            version_number_with_prefix("other-module-0.3.1", "gba-module-"),
            None
        );
    }

    #[test]
    fn only_accepts_assets_from_the_expected_repository_and_tag() {
        assert!(official_release_asset_url(
            "https://github.com/Likounsee/PeaceEmu-GB/releases/download/gba-module-0.1.3/peaceemu-gba-desktop.exe",
            "Likounsee/PeaceEmu-GB",
            "gba-module-0.1.3"
        ));
        assert!(!official_release_asset_url(
            "https://example.com/peaceemu-gba-desktop.exe",
            "Likounsee/PeaceEmu-GB",
            "gba-module-0.1.3"
        ));
        assert!(!official_release_asset_url(
            "https://github.com/evil/Repo/releases/download/gba-module-0.1.3/peaceemu-gba-desktop.exe",
            "Likounsee/PeaceEmu-GB",
            "gba-module-0.1.3"
        ));
    }
}
