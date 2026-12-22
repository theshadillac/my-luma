use crate::model::Preferences;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Set while the old com.ecklf.luma settings exist but have not been copied to this app's
/// folder yet (My Luma 11 moved ids). Nothing is saved meanwhile, so a fresh settings file can
/// never stand in the way of the copy.
static LEGACY_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn legacy_pending() -> bool {
    LEGACY_PENDING.load(std::sync::atomic::Ordering::Relaxed)
}

/// The old app's settings files, next to where this app's would be.
#[cfg_attr(not(all(feature = "webos", unix)), allow(dead_code))]
fn legacy_pending_in(candidates: &[PathBuf]) -> bool {
    let legacy = crate::platform::LEGACY_APP_ID;
    let current = crate::platform::APP_ID;
    let moved = |path: &PathBuf| {
        PathBuf::from(
            path.to_string_lossy()
                .replace(&format!("/{current}/"), &format!("/{legacy}/"))
                .replace(&format!("/.{current}/"), &format!("/.{legacy}/")),
        )
    };
    !candidates.iter().any(|path| path.exists())
        && candidates.iter().any(|path| moved(path).exists())
}

pub fn default_path(webos: bool) -> Result<PathBuf, String> {
    if webos {
        #[cfg(all(feature = "webos", unix))]
        return tv_path();
        #[cfg(not(all(feature = "webos", unix)))]
        return Err("TV storage requires a webOS build".into());
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .ok_or("Set HOME, XDG_CONFIG_HOME or --preferences for native preferences")?;
    Ok(base.join("luma-native/preferences.json"))
}

#[cfg(all(feature = "webos", unix))]
fn tv_path() -> Result<PathBuf, String> {
    // The executable takeover runs at LG's path, but must retain the source
    // installation's storage precedence and installation-local migration path.
    let installation = crate::platform::install_dir()?;
    let legacy = installation.join("preferences.json");
    let id = crate::platform::APP_ID;
    // These volumes persist across boots. The app-specific directory also
    // survives replacement of the installed payload on an ordinary update.
    // Production native jails expose internal storage instead of developer.
    let developer = PathBuf::from("/media/developer")
        .join(id)
        .join("preferences.json");
    let shared_developer = PathBuf::from("/media/developer/temp")
        .join(id)
        .join("preferences.json");
    let internal = PathBuf::from("/media/internal")
        .join(format!(".{id}"))
        .join("preferences.json");
    let candidates = if installation.starts_with("/media/cryptofs") {
        [internal, developer, shared_developer]
    } else {
        [developer, shared_developer, internal]
    };
    if legacy_pending_in(&candidates) {
        LEGACY_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
        eprintln!(
            "Luma storage: settings from {} have not been copied yet; nothing is saved until then",
            crate::platform::LEGACY_APP_ID
        );
    }
    tv_path_in(candidates, &legacy, unsafe { libc::geteuid() })
}

#[cfg(all(feature = "webos", unix))]
fn storage_rank(existing: bool, owner: Option<u32>, user: u32) -> (bool, bool) {
    // Root Home must prefer the app's existing settings over a root-owned
    // fallback left by an earlier takeover. Never merge or overwrite either.
    (!existing, user == 0 && owner == Some(0))
}

#[cfg(all(feature = "webos", unix))]
fn tv_path_in(mut candidates: [PathBuf; 3], legacy: &Path, user: u32) -> Result<PathBuf, String> {
    use std::{
        io::Write,
        os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    };

    // Keep existing settings ahead of new destinations, including after a reboot.
    candidates.sort_by_key(|path| {
        let owner = path
            .parent()
            .and_then(|directory| fs::symlink_metadata(directory).ok())
            .filter(|metadata| metadata.is_dir())
            .map(|metadata| metadata.uid());
        storage_rank(path.exists(), owner, user)
    });
    let mut failures = Vec::new();
    for path in candidates {
        let directory = path.parent().ok_or("Invalid TV storage directory")?;
        // Create only this app's leaf, not a missing system mount hierarchy.
        let created = fs::DirBuilder::new().mode(0o700).create(directory);
        if let Err(error) = created
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            failures.push(format!("{}: {error}", directory.display()));
            continue;
        }
        let metadata = match fs::symlink_metadata(directory) {
            Ok(metadata) => metadata,
            Err(error) => {
                failures.push(format!("{}: {error}", directory.display()));
                continue;
            }
        };
        // Home runs as root rather than the jailed app user. It may reuse the
        // app's directory, but a normal app must still reject foreign owners.
        // symlink_metadata keeps symlink directories rejected in both modes.
        if !metadata.is_dir() || (user != 0 && metadata.uid() != user) {
            failures.push(format!(
                "{} is not owned by the app user",
                directory.display()
            ));
            continue;
        }
        let probe = directory.join(format!(".write-probe-{}", std::process::id()));
        let writable = (|| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&probe)?;
            let result = file
                .write_all(b"Luma storage probe")
                .and_then(|_| file.sync_all());
            drop(file);
            // Only remove a probe that this process created successfully.
            let cleanup = fs::remove_file(&probe);
            result.and(cleanup)
        })();
        if let Err(error) = writable {
            failures.push(format!("{}: {error}", directory.display()));
            continue;
        }
        if !path.exists() {
            // Import JSON only from the old path in THIS installation, never
            // browser storage or another app ID's preferences.
            match fs::read(legacy) {
                Ok(bytes) => {
                    let (mut preferences, _) = parse(&bytes);
                    preferences.sanitize();
                    save(&path, &preferences)?;
                    eprintln!(
                        "Luma preferences migrated from {} to {}",
                        legacy.display(),
                        path.display()
                    );
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(format!(
                        "Existing preferences {} could not be read: {error}",
                        legacy.display()
                    ));
                }
            }
            let old_cache = crate::weather_service::cache_path(legacy);
            let cache = crate::weather_service::cache_path(&path);
            if !cache.exists()
                && let Some(reading) = crate::weather_service::load_cache(&old_cache)
                && let Err(error) = crate::weather_service::save_cache(&cache, &reading)
            {
                eprintln!("Luma weather cache migration: {error}");
            }
        }
        eprintln!("Luma persistent storage: {}", directory.display());
        return Ok(path);
    }
    Err(format!(
        "No writable persistent TV storage found: {}",
        failures.join("; ")
    ))
}

pub fn load(path: &Path) -> Result<Preferences, String> {
    match fs::read(path) {
        Ok(bytes) => {
            let (mut preferences, whole) = parse(&bytes);
            if !whole {
                // Keep the file as it was before anything is saved over it.
                if let Err(error) = keep_copy(path, "unreadable") {
                    eprintln!("Luma settings: {error}");
                }
            }
            preferences.sanitize();
            Ok(preferences)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(e) => Err(format!("Preferences could not be read: {e}")),
    }
}

/// Reads settings, and whether they read whole. A value this version can't read (a choice a
/// newer version added, say, read after going back to an older one) falls back to its default
/// on its own; a list or table keeps the entries that read; a damaged file starts from the
/// defaults. Lume always starts. Settings this version doesn't know are left out, as before
/// (retired settings must not linger); `load` keeps a copy of any file not read whole.
pub fn parse(bytes: &[u8]) -> (Preferences, bool) {
    use serde_json::{Map, Value};
    let error = match serde_json::from_slice::<Preferences>(bytes) {
        Ok(preferences) => return (preferences, true),
        Err(error) => error,
    };
    eprintln!("Luma settings could not be read whole ({error}); keeping what can be read");
    let Ok(Value::Object(file)) = serde_json::from_slice::<Value>(bytes) else {
        eprintln!("Luma settings: the file is damaged; starting from the defaults");
        return (Preferences::default(), false);
    };
    let defaults = match serde_json::to_value(Preferences::default()) {
        Ok(Value::Object(defaults)) => defaults,
        _ => Map::new(),
    };
    let reads = |key: &str, value: Value| {
        let mut one = Map::new();
        one.insert(key.to_owned(), value);
        serde_json::from_value::<Preferences>(Value::Object(one)).is_ok()
    };
    let mut kept = Map::new();
    for (key, value) in file {
        if reads(&key, value.clone()) {
            kept.insert(key, value);
            continue;
        }
        // Only lists and tables keyed by id (empty by default, or left out while empty) lose
        // single entries; a record such as the weather place is all or nothing.
        let table = defaults
            .get(&key)
            .is_none_or(|default| default.as_object().is_some_and(Map::is_empty));
        let entries = match &value {
            Value::Array(items) => Some(Value::Array(
                items
                    .iter()
                    .filter(|item| reads(&key, Value::Array(vec![(*item).clone()])))
                    .cloned()
                    .collect(),
            )),
            Value::Object(entries) if table => Some(Value::Object(
                entries
                    .iter()
                    .filter(|(name, entry)| {
                        let mut one = Map::new();
                        one.insert((*name).clone(), (*entry).clone());
                        reads(&key, Value::Object(one))
                    })
                    .map(|(name, entry)| (name.clone(), entry.clone()))
                    .collect(),
            )),
            _ => None,
        };
        match entries {
            Some(entries) if reads(&key, entries.clone()) => {
                eprintln!("Luma settings: {key}: kept the entries that could be read");
                kept.insert(key, entries);
            }
            _ => eprintln!("Luma settings: {key}: could not be read; using the default"),
        }
    }
    let preferences = serde_json::from_value(Value::Object(kept)).unwrap_or_else(|error| {
        eprintln!("Luma settings: {error}; starting from the defaults");
        Preferences::default()
    });
    (preferences, false)
}

/// Tries left after a failed settings save (B222): one 30 s later, and one when Lume goes behind
/// an app or closes, each with the settings as they are then. A save that works, a newer one
/// included, cancels both; a retry that fails arms nothing new.
#[derive(Debug, Default)]
pub struct SaveRetry {
    at: Option<std::time::Instant>,
    leaving: bool,
}

impl SaveRetry {
    pub const AFTER: std::time::Duration = std::time::Duration::from_secs(30);

    /// A save (not a retry) failed.
    pub fn failed(&mut self, now: std::time::Instant) {
        self.at = Some(now + Self::AFTER);
        self.leaving = true;
    }

    /// A save worked: nothing is owed.
    pub fn saved(&mut self) {
        *self = Self::default();
    }

    /// The timed try is due now (taken once).
    pub fn due(&mut self, now: std::time::Instant) -> bool {
        if self.at.is_some_and(|at| now >= at) {
            self.at = None;
            return true;
        }
        false
    }

    /// Lume is going behind an app or closing: the one try owed for that (taken once).
    pub fn take_leaving(&mut self) -> bool {
        std::mem::take(&mut self.leaving)
    }
}

pub fn save(path: &Path, preferences: &Preferences) -> Result<(), String> {
    if legacy_pending() {
        return Err("Settings not saved: copy them from the old Luma first".into());
    }
    let bytes = serde_json::to_vec_pretty(preferences)
        .map_err(|e| format!("Could not encode preferences: {e}"))?;
    write_atomic(path, &bytes)
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::{
        io::Write,
        sync::atomic::{AtomicUsize, Ordering},
    };

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Could not prepare preferences directory {}: {e}",
                parent.display()
            )
        })?;
    }
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let temporary = path.with_extension(format!(
        "json.tmp-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // Never follow an app-created temporary symlink while running as root.
    let mut file = options
        .open(&temporary)
        .map_err(|e| format!("Could not create {}: {e}", temporary.display()))?;
    let result = (|| {
        file.write_all(bytes)?;
        #[cfg(all(feature = "webos", unix))]
        if unsafe { libc::geteuid() } == 0 {
            use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let metadata = fs::symlink_metadata(parent)?;
            if !metadata.is_dir() {
                return Err(std::io::Error::other(
                    "Storage directory is not a real directory",
                ));
            }
            // Atomic replacement must not turn private app files into root-only
            // files: disabling Home should leave the normal app able to read them.
            if unsafe { libc::fchown(file.as_raw_fd(), metadata.uid(), metadata.gid()) } != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|e| format!("Could not save {}: {e}", path.display()))
}

#[cfg(test)]
mod save_retry_tests {
    use super::SaveRetry;

    #[test]
    fn a_failed_save_is_tried_again_after_30_seconds_and_once_on_leaving() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let mut retry = SaveRetry::default();
        assert!(!retry.due(start + Duration::from_secs(60)));
        assert!(!retry.take_leaving());

        retry.failed(start);
        assert!(!retry.due(start + Duration::from_secs(29)));
        assert!(retry.due(start + Duration::from_secs(30)));
        assert!(
            !retry.due(start + Duration::from_secs(90)),
            "one timed try per failure; a retry that fails arms nothing new"
        );
        assert!(
            retry.take_leaving(),
            "once more when Lume goes behind an app or closes"
        );
        assert!(!retry.take_leaving());

        // Leaving first: the timed try still follows.
        retry.failed(start);
        assert!(retry.take_leaving());
        assert!(retry.due(start + Duration::from_secs(30)));

        // A newer save that worked cancels both tries.
        retry.failed(start);
        retry.saved();
        assert!(!retry.due(start + Duration::from_secs(60)));
        assert!(!retry.take_leaving());
    }
}

#[cfg(all(test, feature = "webos", unix))]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{MetadataExt, PermissionsExt, symlink},
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!(
                "luma-storage-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }

        fn candidates(&self) -> [PathBuf; 3] {
            ["developer", "shared", "internal"]
                .map(|name| self.0.join(name).join("preferences.json"))
        }

        fn legacy(&self) -> PathBuf {
            self.0.join("preferences.json")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn root_home_reuses_each_existing_app_storage_destination() {
        for index in 0..3 {
            let fixture = Fixture::new();
            let candidates = fixture.candidates();
            let existing = &candidates[index];
            let preferences = Preferences {
                background: "forest".into(),
                favorites: Some(vec!["youtube.leanback.v4".into()]),
                ..Preferences::default()
            };
            save(existing, &preferences).unwrap();
            let original = fs::read(existing).unwrap();
            // Model root Home on a host-owned directory without requiring sudo.
            let selected = tv_path_in(candidates.clone(), &fixture.legacy(), 0).unwrap();
            assert_eq!(&selected, existing);
            assert_eq!(load(&selected).unwrap().background, "forest");
            assert_eq!(fs::read(existing).unwrap(), original);
            for (other, path) in candidates.iter().enumerate() {
                if other != index {
                    assert!(!path.parent().unwrap().exists());
                }
            }
            let normal =
                tv_path_in(candidates, &fixture.legacy(), unsafe { libc::geteuid() }).unwrap();
            assert_eq!(normal, selected);
        }
    }

    #[test]
    fn existing_app_preferences_rank_before_root_fallbacks_without_changing_normal_order() {
        assert!(storage_rank(true, Some(5000), 0) < storage_rank(true, Some(0), 0));
        assert!(storage_rank(true, Some(0), 0) < storage_rank(false, Some(5000), 0));
        assert_eq!(
            storage_rank(true, Some(5000), 5000),
            storage_rank(true, Some(0), 5000)
        );
    }

    #[test]
    fn normal_app_still_rejects_foreign_owned_directories() {
        let fixture = Fixture::new();
        let candidates = fixture.candidates();
        let foreign_user = unsafe { libc::geteuid() } + 1;
        let error = tv_path_in(candidates.clone(), &fixture.legacy(), foreign_user).unwrap_err();
        assert!(error.contains("not owned by the app user"));
        assert!(candidates.iter().all(|path| !path.exists()));
    }

    #[test]
    fn root_and_normal_app_both_reject_symlink_storage_directories() {
        for user in [0, unsafe { libc::geteuid() }] {
            let fixture = Fixture::new();
            let candidates = fixture.candidates();
            save(&candidates[1], &Preferences::default()).unwrap();
            symlink(
                candidates[1].parent().unwrap(),
                candidates[0].parent().unwrap(),
            )
            .unwrap();
            assert_eq!(
                tv_path_in(candidates.clone(), &fixture.legacy(), user).unwrap(),
                candidates[1]
            );
        }
    }

    #[test]
    fn existing_corrupt_app_preferences_are_kept_before_lume_starts_from_defaults() {
        let fixture = Fixture::new();
        let candidates = fixture.candidates();
        fs::create_dir(candidates[1].parent().unwrap()).unwrap();
        fs::write(&candidates[1], "broken").unwrap();
        let selected = tv_path_in(candidates.clone(), &fixture.legacy(), 0).unwrap();
        assert_eq!(selected, candidates[1]);
        // Lume starts (B183), the file itself is left alone, and a copy is kept first.
        assert_eq!(
            load(&selected).unwrap().background,
            Preferences::default().background
        );
        assert_eq!(fs::read_to_string(&selected).unwrap(), "broken");
        let copies = list_copies(&selected);
        assert_eq!(read_copy(&selected, &copies[0].0).unwrap(), b"broken");
    }

    #[test]
    fn root_home_can_still_import_installation_local_preferences_once() {
        let fixture = Fixture::new();
        let candidates = fixture.candidates();
        save(
            &fixture.legacy(),
            &Preferences {
                background: "forest".into(),
                ..Preferences::default()
            },
        )
        .unwrap();
        let selected = tv_path_in(candidates.clone(), &fixture.legacy(), 0).unwrap();
        assert_eq!(selected, candidates[0]);
        assert_eq!(load(&selected).unwrap().background, "forest");
        fs::write(fixture.legacy(), "broken").unwrap();
        assert_eq!(
            tv_path_in(candidates, &fixture.legacy(), 0).unwrap(),
            selected
        );
        assert_eq!(load(&selected).unwrap().background, "forest");
    }

    #[test]
    fn atomic_saves_keep_private_app_owned_files_and_clean_up_failed_writes() {
        let fixture = Fixture::new();
        let preferences = fixture.legacy();
        for bytes in [b"first".as_slice(), b"second".as_slice()] {
            write_atomic(&preferences, bytes).unwrap();
            let owner = fs::metadata(&fixture.0).unwrap();
            let saved = fs::metadata(&preferences).unwrap();
            assert_eq!((saved.uid(), saved.gid()), (owner.uid(), owner.gid()));
            assert_eq!(saved.permissions().mode() & 0o777, 0o600);
            assert_eq!(fs::read(&preferences).unwrap(), bytes);
            assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
        }
        let blocked = fixture.0.join("blocked.json");
        fs::create_dir(&blocked).unwrap();
        assert!(write_atomic(&blocked, b"cannot replace a directory").is_err());
        assert!(blocked.is_dir());
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 2);
        assert_eq!(fs::read(&preferences).unwrap(), b"second");
    }
}

#[cfg(test)]
mod legacy_tests {
    use super::legacy_pending_in;
    use std::path::PathBuf;

    #[test]
    fn old_settings_without_a_copy_are_pending_and_a_copy_ends_it() {
        let root = std::env::temp_dir().join(format!("luma-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let current = |base: &str| {
            root.join(base)
                .join(crate::platform::APP_ID)
                .join("preferences.json")
        };
        let candidates: Vec<PathBuf> = ["developer", "temp"].iter().map(|b| current(b)).collect();
        // Nothing anywhere: a new install, nothing pending.
        assert!(!legacy_pending_in(&candidates));
        let legacy = root
            .join("developer")
            .join(crate::platform::LEGACY_APP_ID)
            .join("preferences.json");
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "{}").unwrap();
        assert!(legacy_pending_in(&candidates));
        // Once the copy is in place, normal saving resumes.
        std::fs::create_dir_all(candidates[0].parent().unwrap()).unwrap();
        std::fs::write(&candidates[0], "{}").unwrap();
        assert!(!legacy_pending_in(&candidates));
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// How many automatic settings copies are kept (scout B136).
pub const COPIES: usize = 5;

/// Where the automatic copies live, beside the settings file.
pub fn copies_directory(settings: &Path) -> PathBuf {
    settings.with_file_name("settings-copies")
}

/// Keeps a copy of the settings file as it is now, before a restore or an update replaces it,
/// and drops the oldest beyond `COPIES`. Nothing to copy (no saved settings yet) is fine.
pub fn keep_copy(settings: &Path, reason: &str) -> Result<(), String> {
    let bytes = match fs::read(settings) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Settings copy: {error}")),
    };
    let directory = copies_directory(settings);
    let now = time::OffsetDateTime::now_utc();
    let reason: String = reason
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(40)
        .collect();
    let name = format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{reason}.json",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    );
    write_atomic(&directory.join(name), &bytes)?;
    let mut names = copy_names(&directory);
    names.sort_unstable_by(|a, b| b.cmp(a));
    for old in names.iter().skip(COPIES) {
        let _ = fs::remove_file(directory.join(old));
    }
    Ok(())
}

fn copy_names(directory: &Path) -> Vec<String> {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| valid_copy_name(name))
        .collect()
}

/// A copy's file name: "YYYYMMDD-HHMMSS-reason.json", nothing that could leave the folder.
pub fn valid_copy_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    name.len() <= 70
        && bytes.len() > 21
        && bytes[..8].iter().all(u8::is_ascii_digit)
        && bytes[8] == b'-'
        && bytes[9..15].iter().all(u8::is_ascii_digit)
        && bytes[15] == b'-'
        && name.ends_with(".json")
        && name[16..name.len() - 5]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !name.contains("..")
}

/// The copies, newest first: file name, when it was taken (unix seconds) and why.
pub fn list_copies(settings: &Path) -> Vec<(String, i64, String)> {
    let mut names = copy_names(&copies_directory(settings));
    names.sort_unstable_by(|a, b| b.cmp(a));
    names
        .into_iter()
        .map(|name| {
            let number = |range: std::ops::Range<usize>| name[range].parse::<u32>().ok();
            let parsed = (|| {
                let month = time::Month::try_from(number(4..6)? as u8).ok()?;
                let date = time::Date::from_calendar_date(
                    number(0..4)? as i32,
                    month,
                    number(6..8)? as u8,
                )
                .ok()?;
                let at = date
                    .with_hms(
                        number(9..11)? as u8,
                        number(11..13)? as u8,
                        number(13..15)? as u8,
                    )
                    .ok()?;
                Some(at.assume_utc().unix_timestamp())
            })()
            .unwrap_or(0);
            let reason = name[16..name.len() - 5].to_owned();
            (name, parsed, reason)
        })
        .collect()
}

/// One copy's contents, by its listed name.
pub fn read_copy(settings: &Path, name: &str) -> Result<Vec<u8>, String> {
    if !valid_copy_name(name) {
        return Err("No such settings copy".into());
    }
    fs::read(copies_directory(settings).join(name)).map_err(|_| "No such settings copy".into())
}

/// Before the first run of a new version, keep a copy of the settings it may rewrite.
pub fn copy_on_update(settings: &Path, version: &str) {
    let marker = settings.with_file_name("settings-version");
    let last = fs::read_to_string(&marker).unwrap_or_default();
    let last = last.trim();
    if last == version {
        return;
    }
    if !last.is_empty()
        && let Err(error) = keep_copy(settings, &format!("before-{version}"))
    {
        eprintln!("{error}");
    }
    let _ = write_atomic(&marker, version.as_bytes());
}

#[cfg(test)]
mod copies_tests {
    use super::*;

    #[test]
    fn settings_copies_are_kept_listed_capped_and_read_back_safely() {
        let directory = std::env::temp_dir().join(format!("lume-copies-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let settings = directory.join("preferences.json");
        // Nothing saved yet: nothing to copy.
        keep_copy(&settings, "before-restore").unwrap();
        assert!(list_copies(&settings).is_empty());
        fs::write(&settings, br#"{"language":"en"}"#).unwrap();
        // The first run of a version only records it; the next version keeps a copy.
        copy_on_update(&settings, "1.16.2");
        assert!(list_copies(&settings).is_empty());
        copy_on_update(&settings, "1.16.2");
        assert!(list_copies(&settings).is_empty());
        copy_on_update(&settings, "1.17.0");
        let copies = list_copies(&settings);
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0].2, "before-1.17.0");
        assert!(copies[0].1 > 1_700_000_000);
        assert_eq!(
            read_copy(&settings, &copies[0].0).unwrap(),
            br#"{"language":"en"}"#
        );
        // Only the newest five stay (names sort by time).
        let folder = copies_directory(&settings);
        for second in 0..7 {
            fs::write(
                folder.join(format!("20200101-00000{second}-old.json")),
                b"{}",
            )
            .unwrap();
        }
        keep_copy(&settings, "before-restore").unwrap();
        let copies = list_copies(&settings);
        assert_eq!(copies.len(), COPIES);
        assert!(copies.iter().any(|copy| copy.2 == "before-restore"));
        // Names that could leave the folder are refused.
        assert!(read_copy(&settings, "../preferences.json").is_err());
        assert!(read_copy(&settings, "20200101-000000-../../x.json").is_err());
        assert!(!valid_copy_name("20200101-000000-a/b.json"));
        let _ = fs::remove_dir_all(directory);
    }
}
