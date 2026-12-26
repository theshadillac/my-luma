//! Updates for other homebrew apps Lume looks after (Płyń, Nuvio Native, Shex, and webOS Quick
//! Menu). Each app's own Homebrew Channel manifest is checked once a day; nothing installs until the
//! person chooses Update, and then Homebrew Channel's installer downloads the package, checks its
//! SHA-256 against the manifest and installs it. A failed download or checksum never reaches the
//! installer. Quick Menu has no packages (on webOS 25 it is installed over SSH): Lume only says
//! when its VERSION file names a newer version.

use crate::update::{Release, newer};
use serde_json::Value;
use std::{
    io::Read,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

/// An app Lume checks for updates, and where its releases may come from.
pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    pub feed: Feed,
}

/// Where an app's newest version is read.
pub enum Feed {
    /// The app's own Homebrew Channel manifest (webosbrew format); its packages may be downloaded
    /// only from `releases` (compared without letter case), and Lume can install them.
    Package {
        manifest: &'static str,
        releases: &'static str,
    },
    /// A file that holds only the newest version. Lume says when it is newer and installs
    /// nothing. The installed version is not the TV's app version either: `installed` reads it
    /// at each check.
    Version {
        latest: &'static str,
        installed: fn() -> Result<Option<String>, String>,
    },
}

impl Source {
    /// Whether Lume can install this app's updates itself.
    pub fn installs(&self) -> bool {
        matches!(self.feed, Feed::Package { .. })
    }
}

pub const SOURCES: [Source; 4] = [
    Source {
        id: "com.beb.plxnative",
        // PlxNative was renamed Płyń; its repository moved to plyn-tv/plyn on 2026-12-20 (B233).
        name: "Płyń",
        feed: Feed::Package {
            // Each release attaches this manifest; webosbrew's catalogue points at the same file.
            manifest: "https://github.com/plyn-tv/plyn/releases/latest/download/com.beb.plxnative.manifest.json",
            releases: "https://github.com/plyn-tv/plyn/releases/",
        },
    },
    Source {
        id: "com.nuvionative.app",
        name: "Nuvio Native",
        feed: Feed::Package {
            // The project's Homebrew Channel repository (its repo.json lists this manifest).
            manifest: "https://rofocale11.github.io/nuvio-native/com.nuvionative.app.manifest.json",
            releases: "https://github.com/rofocale11/nuvio-native/releases/download/",
        },
    },
    Source {
        id: "com.theshadillac.plynuvio",
        // Shex, formerly Plyńuvio (renamed 2026-12-22; same app id and repository).
        name: "Shex",
        feed: Feed::Package {
            // The owner's fork of Nuvio Native; each tagged release attaches this manifest.
            manifest: "https://github.com/theshadillac/nuvio-native/releases/latest/download/com.theshadillac.plynuvio.manifest.json",
            releases: "https://github.com/theshadillac/nuvio-native/releases/",
        },
    },
    Source {
        // webOS Quick Menu (Luciano-Gert/webos-quick-menu), watched only (owner, 2026-12-26). Its
        // menu app's own version never changes; the project's VERSION file is the version.
        id: crate::state::QUICK_MENU_APP,
        name: "Quick Menu",
        feed: Feed::Version {
            latest: "https://raw.githubusercontent.com/Luciano-Gert/webos-quick-menu/main/VERSION",
            installed: crate::platform::quick_menu_version,
        },
    },
];

pub fn source(id: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|source| source.id == id)
}

/// A VERSION file's text: one plain three-part version, surrounding whitespace allowed.
pub fn parse_version_file(bytes: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "The version file could not be read")?
        .trim();
    if crate::update::discovery::version(text).is_none() {
        return Err("The version file has no valid version".into());
    }
    Ok(text.to_owned())
}

/// How often a running Lume checks, and how soon it tries again after a failed check.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
pub const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);
const MANIFEST_LIMIT: u64 = 64 * 1024;
/// Płyń bundles FFmpeg; this only rejects nonsense sizes.
const MAX_IPK: u64 = 512 * 1024 * 1024;
/// Homebrew Channel downloads and installs; a slow connection gets this long.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(20 * 60);

/// An app's manifest, checked before anything is downloaded: its id, a plain three-part version,
/// a SHA-256, a sane size, and a package named for that id and version from the app's releases.
pub fn parse_manifest(source: &Source, manifest: &Value) -> Result<Release, String> {
    let Feed::Package {
        manifest: feed,
        releases,
    } = source.feed
    else {
        return Err("Lume doesn't install this app".into());
    };
    if manifest["id"] != source.id {
        return Err("The release feed is for a different app".into());
    }
    let version = manifest["version"].as_str().unwrap_or_default();
    if crate::update::discovery::version(version).is_none() {
        return Err("The release feed has no valid version".into());
    }
    let sha256 = manifest["ipkHash"]["sha256"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The release feed has no valid checksum".into());
    }
    let size = manifest["ipkSize"].as_u64().unwrap_or_default();
    if size == 0 || size > MAX_IPK {
        return Err("The release feed has no valid package size".into());
    }
    let file = format!("{}_{version}_arm.ipk", source.id);
    let link = manifest["ipkUrl"].as_str().unwrap_or_default();
    // webosbrew's manifest tool writes a bare file name, resolved next to the manifest.
    let url = if link == file {
        let base = feed.rsplit_once('/').map_or("", |(base, _)| base);
        format!("{base}/{file}")
    } else {
        link.to_owned()
    };
    let inside = url
        .get(..releases.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(releases));
    if !inside
        || !url.ends_with(&format!("/{file}"))
        || url.contains(['?', '#', '\\', ' '])
        || url.contains("..")
    {
        return Err("The release feed points outside the app's releases".into());
    }
    Ok(Release {
        version: version.to_owned(),
        url,
        sha256,
        size,
    })
}

/// Where one app's update stands. Checks don't change it; installs do.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Downloading(u8),
    Verifying,
    Installing,
    Updated(String),
    Failed(String),
}

impl Phase {
    pub fn busy(&self) -> bool {
        matches!(
            self,
            Self::Downloading(_) | Self::Verifying | Self::Installing
        )
    }
}

/// What Lume last learned about one app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// The version its release feed offers, from the last successful check.
    pub latest: Option<String>,
    /// For a `Feed::Version` app, the installed version its last check read.
    pub installed: Option<String>,
    /// Why the last check of this app failed.
    pub error: Option<String>,
    pub phase: Phase,
}

/// App updates, for the settings page and the badge.
#[derive(Debug, Default)]
pub struct Updates {
    /// Checks run at all (TV builds and previews; never scripted desktop runs).
    pub enabled: bool,
    pub status: crate::update::Status,
    /// One entry per `SOURCES` item, in that order.
    pub entries: [Entry; SOURCES.len()],
    /// Set by Check again; the main loop sends the check.
    pub check_requested: bool,
    pub next_check: Option<Instant>,
    /// `id version` pairs already announced, so a daily check doesn't repeat itself.
    announced: Vec<String>,
}

impl Updates {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    pub fn busy(&self) -> bool {
        self.entries.iter().any(|entry| entry.phase.busy())
    }

    /// A check or an install is still to come back (scripted previews wait for it).
    pub fn waiting(&self) -> bool {
        self.enabled
            && (self.check_requested
                || matches!(
                    self.status,
                    crate::update::Status::Unchecked | crate::update::Status::Checking
                )
                || self.busy())
    }

    /// Whether a check should go out now: asked for, or due, with something installed to check.
    pub fn due(&self, now: Instant, watched: bool) -> bool {
        self.enabled
            && watched
            && !self.busy()
            && (self.check_requested
                || (self.status != crate::update::Status::Checking
                    && self.next_check.is_none_or(|next| now >= next)))
    }

    /// A check read the installed version of a `Feed::Version` app (`None`: not installed).
    pub fn installed(&mut self, id: &str, version: Option<String>) {
        if let Some(index) = SOURCES.iter().position(|source| source.id == id) {
            self.entries[index].installed = version;
        }
    }

    pub fn start_check(&mut self) {
        self.check_requested = false;
        self.status = crate::update::Status::Checking;
    }

    /// Takes a check's results; returns the newly offered updates (index, version) to announce
    /// for apps whose `installed` version is older.
    pub fn checked(
        &mut self,
        results: Vec<(String, Result<String, String>)>,
        installed: impl Fn(&str) -> Option<String>,
        now: Instant,
    ) -> Vec<(usize, String)> {
        let mut failed = 0;
        let mut fresh = vec![];
        for (id, result) in results {
            let Some(index) = SOURCES.iter().position(|source| source.id == id) else {
                continue;
            };
            let entry = &mut self.entries[index];
            // The TV's app list can't tell a `Feed::Version` app's version; its check read it.
            let current = match SOURCES[index].feed {
                Feed::Package { .. } => installed(&id),
                Feed::Version { .. } => entry.installed.clone(),
            };
            match result {
                Ok(version) => {
                    entry.latest = Some(version.clone());
                    entry.error = None;
                    if matches!(entry.phase, Phase::Updated(_)) {
                        entry.phase = Phase::Idle;
                    }
                    let key = format!("{id} {version}");
                    if current.is_some_and(|current| newer(&current, &version))
                        && !self.announced.contains(&key)
                    {
                        self.announced.push(key);
                        fresh.push((index, version));
                    }
                }
                Err(error) => {
                    eprintln!("Lume app updates: {id}: {error}");
                    entry.error = Some(error);
                    failed += 1;
                }
            }
        }
        let ok = failed == 0;
        self.status = if ok {
            crate::update::Status::Checked
        } else {
            crate::update::Status::Failed
        };
        self.next_check = Some(now + if ok { CHECK_EVERY } else { RETRY_AFTER });
        fresh
    }

    /// The version to offer for `index`, if its installed version is older than the feed's.
    pub fn offer(&self, index: usize, installed: Option<&str>) -> Option<&str> {
        let latest = self.entries.get(index)?.latest.as_deref()?;
        installed
            .is_some_and(|current| newer(current, latest))
            .then_some(latest)
    }
}

pub enum Request {
    Check,
    Install { id: String, version: String },
}

pub enum Response {
    /// A `Feed::Version` app's installed version, sent just before the `Checked` it belongs to.
    Installed(String, Option<String>),
    Checked(Vec<(String, Result<String, String>)>),
    Phase(String, Phase),
}

/// Live on the TV; Preview answers with fixed versions and a pretend install (desktop captures);
/// Off answers nothing.
pub enum Mode {
    Live,
    Preview(Vec<(String, String)>),
    Off,
}

pub struct Worker {
    requests: Sender<Request>,
    pub receiver: Receiver<Response>,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        // GitHub answers release downloads with a redirect to its asset storage.
        .max_redirects(5)
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(20)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .proxy(None)
        .build()
        .new_agent()
}

fn download(agent: &ureq::Agent, url: &str, accept: &str) -> Result<Vec<u8>, String> {
    let mut response = agent
        .get(url)
        .header("Accept", accept)
        .header("User-Agent", "LumaNative")
        .call()
        .map_err(|_| "The release feed could not be reached")?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MANIFEST_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "The release feed could not be read")?;
    if bytes.len() as u64 > MANIFEST_LIMIT {
        return Err("The release feed is too large".into());
    }
    Ok(bytes)
}

fn fetch(agent: &ureq::Agent, source: &Source) -> Result<Release, String> {
    let Feed::Package { manifest, .. } = source.feed else {
        return Err("Lume doesn't install this app".into());
    };
    let bytes = download(agent, manifest, "application/json")?;
    let manifest: Value =
        serde_json::from_slice(&bytes).map_err(|_| "The release feed could not be read")?;
    parse_manifest(source, &manifest)
}

/// The newest version a source's feed names.
fn latest(agent: &ureq::Agent, source: &Source) -> Result<String, String> {
    match source.feed {
        Feed::Package { .. } => fetch(agent, source).map(|release| release.version),
        Feed::Version { latest, .. } => parse_version_file(&download(agent, latest, "text/plain")?),
    }
}

fn install(
    agent: &ureq::Agent,
    id: &str,
    version: &str,
    phase: &mut dyn FnMut(Phase),
) -> Result<(), String> {
    let source = source(id).ok_or("Lume doesn't update this app")?;
    // Re-read the manifest now, and never install a version the person was not offered.
    let release = fetch(agent, source)?;
    if release.version != version {
        return Err("The release changed. Check again.".into());
    }
    crate::platform::install_app(&release, INSTALL_TIMEOUT, phase)?;
    // Homebrew Channel says it finished; confirm the TV now reports the new version.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match crate::platform::app_version(id) {
            Ok(Some(installed)) if installed == version => return Ok(()),
            result if Instant::now() >= deadline => {
                let reported = result.ok().flatten().unwrap_or_else(|| "nothing".into());
                return Err(format!(
                    "Installed, but the TV reports version {reported} instead of {version}"
                ));
            }
            _ => thread::sleep(Duration::from_secs(2)),
        }
    }
}

impl Worker {
    pub fn new(mode: Mode) -> Self {
        let (requests, incoming) = mpsc::channel::<Request>();
        let (responses, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("app-updates".into())
            .spawn(move || {
                let agent = agent();
                for request in incoming {
                    match (&mode, request) {
                        (Mode::Off, _) => {}
                        (Mode::Live, Request::Check) => {
                            for source in &SOURCES {
                                let Feed::Version { installed, .. } = source.feed else {
                                    continue;
                                };
                                // A failed read keeps what the last check read.
                                match installed() {
                                    Ok(version) => {
                                        let _ = responses.send(Response::Installed(
                                            source.id.to_owned(),
                                            version,
                                        ));
                                    }
                                    Err(error) => {
                                        eprintln!("Lume app updates: {}: {error}", source.id);
                                    }
                                }
                            }
                            let results = SOURCES
                                .iter()
                                .map(|source| (source.id.to_owned(), latest(&agent, source)))
                                .collect();
                            if responses.send(Response::Checked(results)).is_err() {
                                break;
                            }
                        }
                        (Mode::Live, Request::Install { id, version }) => {
                            let sender = responses.clone();
                            let mut phase = |phase| {
                                let _ = sender.send(Response::Phase(id.clone(), phase));
                            };
                            let done = match install(&agent, &id, &version, &mut phase) {
                                Ok(()) => Phase::Updated(version),
                                Err(error) => {
                                    eprintln!("Lume app update {id}: {error}");
                                    Phase::Failed(error)
                                }
                            };
                            if responses.send(Response::Phase(id, done)).is_err() {
                                break;
                            }
                        }
                        (Mode::Preview(versions), Request::Check) => {
                            thread::sleep(Duration::from_millis(200));
                            let results = SOURCES
                                .iter()
                                .map(|source| {
                                    let version = versions
                                        .iter()
                                        .find(|(id, _)| id == source.id)
                                        .map(|(_, version)| version.clone())
                                        .ok_or_else(|| "Preview has no version".to_owned());
                                    (source.id.to_owned(), version)
                                })
                                .collect();
                            if responses.send(Response::Checked(results)).is_err() {
                                break;
                            }
                        }
                        (Mode::Preview(_), Request::Install { id, version }) => {
                            for percent in [0, 20, 40, 60, 80, 100] {
                                let _ = responses
                                    .send(Response::Phase(id.clone(), Phase::Downloading(percent)));
                                thread::sleep(Duration::from_millis(120));
                            }
                            for phase in [Phase::Verifying, Phase::Installing] {
                                let _ = responses.send(Response::Phase(id.clone(), phase));
                                thread::sleep(Duration::from_millis(300));
                            }
                            if responses
                                .send(Response::Phase(id, Phase::Updated(version)))
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                }
            })
            .expect("spawn the app update worker");
        Self { requests, receiver }
    }

    pub fn request(&self, request: Request) {
        let _ = self.requests.send(request);
    }
}

/// `--test-app-updates`: "id=version,id=version" pairs a desktop preview offers.
pub fn parse_preview(spec: &str) -> Result<Vec<(String, String)>, String> {
    spec.split(',')
        .map(|pair| {
            let (id, version) = pair
                .split_once('=')
                .ok_or("--test-app-updates takes id=version pairs")?;
            if source(id).is_none() || crate::update::discovery::version(version).is_none() {
                return Err(format!(
                    "--test-app-updates: unknown app or version in {pair}"
                ));
            }
            Ok((id.to_owned(), version.to_owned()))
        })
        .collect()
}

/// The watched apps a desktop preview pretends are installed, one release behind.
pub fn preview_apps(inventory: &mut crate::model::Inventory) {
    for (source, version) in SOURCES.iter().zip(["0.10.0", "0.1.2"]) {
        if !inventory.apps.iter().any(|app| app.id == source.id) {
            let mut app = crate::model::App::new(source.id, source.name);
            app.version = version.into();
            inventory.apps.push(app);
        }
    }
    inventory.apps.sort_by_key(|app| app.title.to_lowercase());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn manifest(id: &str, version: &str, url: &str) -> Value {
        json!({
            "id": id,
            "version": version,
            "ipkUrl": url,
            "ipkHash": {"sha256": "AB".repeat(32)},
            "ipkSize": 4096,
        })
    }

    #[test]
    fn bare_package_names_resolve_next_to_the_manifest() {
        let plx = &SOURCES[0];
        let release = parse_manifest(
            plx,
            &manifest(plx.id, "0.10.1", "com.beb.plxnative_0.10.1_arm.ipk"),
        )
        .unwrap();
        assert_eq!(
            release.url,
            "https://github.com/plyn-tv/plyn/releases/latest/download/com.beb.plxnative_0.10.1_arm.ipk"
        );
        assert_eq!(release.sha256, "ab".repeat(32));
        assert_eq!((release.version.as_str(), release.size), ("0.10.1", 4096));
    }

    #[test]
    fn absolute_links_must_stay_in_the_apps_releases() {
        let nuvio = &SOURCES[1];
        let good = "https://github.com/Rofocale11/nuvio-native/releases/download/v0.1.3/com.nuvionative.app_0.1.3_arm.ipk";
        assert_eq!(
            parse_manifest(nuvio, &manifest(nuvio.id, "0.1.3", good))
                .unwrap()
                .url,
            good
        );
        for bad in [
            "https://github.com/someone/nuvio-native/releases/download/v0.1.3/com.nuvionative.app_0.1.3_arm.ipk",
            "http://github.com/Rofocale11/nuvio-native/releases/download/v0.1.3/com.nuvionative.app_0.1.3_arm.ipk",
            "https://github.com/Rofocale11/nuvio-native/releases/download/v0.1.3/com.nuvionative.app_0.1.2_arm.ipk",
            "https://github.com/Rofocale11/nuvio-native/releases/download/../x/com.nuvionative.app_0.1.3_arm.ipk",
            "https://github.com/Rofocale11/nuvio-native/releases/download/v0.1.3/com.nuvionative.app_0.1.3_arm.ipk?x=1",
            "com.nuvionative.app_0.1.2_arm.ipk",
            "",
        ] {
            assert!(
                parse_manifest(nuvio, &manifest(nuvio.id, "0.1.3", bad)).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn plxnative_updates_come_from_plyn_its_new_home() {
        // PlxNative is now Płyń (B233): same app id, releases at plyn-tv/plyn since 2026-12-20.
        let plyn = source("com.beb.plxnative").unwrap();
        assert_eq!(plyn.name, "Płyń");
        let file = "com.beb.plxnative_0.11.0_arm.ipk";
        assert_eq!(
            parse_manifest(plyn, &manifest(plyn.id, "0.11.0", file))
                .unwrap()
                .url,
            "https://github.com/plyn-tv/plyn/releases/latest/download/com.beb.plxnative_0.11.0_arm.ipk"
        );
        let tagged = "https://github.com/plyn-tv/plyn/releases/download/v0.11.0/com.beb.plxnative_0.11.0_arm.ipk";
        assert_eq!(
            parse_manifest(plyn, &manifest(plyn.id, "0.11.0", tagged))
                .unwrap()
                .url,
            tagged
        );
        // The old name only redirects; a package served from it is no longer trusted.
        let old = "https://github.com/plxnative/plx-native/releases/download/v0.11.0/com.beb.plxnative_0.11.0_arm.ipk";
        assert!(parse_manifest(plyn, &manifest(plyn.id, "0.11.0", old)).is_err());
    }

    #[test]
    fn plynuvio_updates_come_only_from_the_owners_fork() {
        assert_eq!(
            source("com.theshadillac.plynuvio").unwrap().name,
            "Shex",
            "renamed 2026-12-22; same app id and releases"
        );
        let plynuvio = source("com.theshadillac.plynuvio").unwrap();
        let file = "com.theshadillac.plynuvio_1.0.0_arm.ipk";
        assert_eq!(
            parse_manifest(plynuvio, &manifest(plynuvio.id, "1.0.0", file))
                .unwrap()
                .url,
            "https://github.com/theshadillac/nuvio-native/releases/latest/download/com.theshadillac.plynuvio_1.0.0_arm.ipk"
        );
        let upstream = "https://github.com/Rofocale11/nuvio-native/releases/download/v1.0.0/com.theshadillac.plynuvio_1.0.0_arm.ipk";
        assert!(parse_manifest(plynuvio, &manifest(plynuvio.id, "1.0.0", upstream)).is_err());
        assert!(parse_manifest(plynuvio, &manifest("com.nuvionative.app", "1.0.0", file)).is_err());
    }

    #[test]
    fn manifests_for_other_apps_or_without_checks_are_refused() {
        let plx = &SOURCES[0];
        let file = "com.beb.plxnative_0.10.1_arm.ipk";
        assert!(parse_manifest(plx, &manifest("com.nuvionative.app", "0.10.1", file)).is_err());
        for version in ["0.10", "0.10.1-nightly", "v0.10.1", "01.2.3", ""] {
            assert!(parse_manifest(plx, &manifest(plx.id, version, file)).is_err());
        }
        let mut no_hash = manifest(plx.id, "0.10.1", file);
        no_hash["ipkHash"]["sha256"] = json!("abc");
        assert!(parse_manifest(plx, &no_hash).is_err());
        for size in [json!(0), json!(MAX_IPK + 1), json!("12")] {
            let mut sized = manifest(plx.id, "0.10.1", file);
            sized["ipkSize"] = size;
            assert!(parse_manifest(plx, &sized).is_err());
        }
    }

    /// webOS Quick Menu has no releases, only a VERSION file on its main branch, and on webOS 25
    /// it is installed over SSH: Lume watches it and installs nothing.
    #[test]
    fn quick_menu_is_watched_from_its_version_file_and_never_installed() {
        let quick_menu = source(crate::state::QUICK_MENU_APP).unwrap();
        assert_eq!(quick_menu.name, "Quick Menu");
        assert!(!quick_menu.installs());
        assert!(
            parse_manifest(
                quick_menu,
                &manifest(quick_menu.id, "1.4.2", "x_1.4.2_arm.ipk")
            )
            .is_err(),
            "no package is ever taken for it"
        );
        assert!(
            SOURCES
                .iter()
                .filter(|other| other.id != quick_menu.id)
                .all(Source::installs)
        );
        assert_eq!(parse_version_file(b"1.4.2\n").unwrap(), "1.4.2");
        for junk in [&b"1.4"[..], b"v1.4.2", b"<html>", b"", &[b'1'; 100]] {
            assert!(parse_version_file(junk).is_err(), "{junk:?}");
        }
    }

    /// Its installed version comes from the check itself (the TV's app list can't tell it), and
    /// a newer one is offered and announced like the others.
    #[test]
    fn quick_menu_offers_compare_the_version_its_check_read() {
        let now = Instant::now();
        let index = SOURCES
            .iter()
            .position(|source| source.id == crate::state::QUICK_MENU_APP)
            .unwrap();
        let mut updates = Updates::new(true);
        updates.installed(crate::state::QUICK_MENU_APP, Some("1.4.1".into()));
        assert_eq!(updates.entries[index].installed.as_deref(), Some("1.4.1"));
        let none = |_: &str| None;
        assert_eq!(
            updates.checked(
                vec![(
                    crate::state::QUICK_MENU_APP.to_owned(),
                    Ok("1.4.2".to_owned())
                )],
                none,
                now
            ),
            vec![(index, "1.4.2".to_owned())]
        );
        assert_eq!(updates.offer(index, Some("1.4.1")), Some("1.4.2"));
    }

    #[test]
    fn only_newer_releases_are_offered_and_each_is_announced_once() {
        let now = Instant::now();
        let mut updates = Updates::new(true);
        assert!(updates.due(now, true));
        assert!(
            !updates.due(now, false),
            "nothing installed, nothing to check"
        );
        updates.start_check();
        assert!(!updates.due(now, true));
        let installed = |id: &str| {
            Some(match id {
                "com.beb.plxnative" => "0.10.0".to_owned(),
                _ => "0.1.3".to_owned(),
            })
        };
        let results = || {
            vec![
                ("com.beb.plxnative".to_owned(), Ok("0.10.1".to_owned())),
                ("com.nuvionative.app".to_owned(), Ok("0.1.2".to_owned())),
            ]
        };
        assert_eq!(
            updates.checked(results(), installed, now),
            vec![(0, "0.10.1".to_owned())]
        );
        assert_eq!(updates.offer(0, Some("0.10.0")), Some("0.10.1"));
        assert_eq!(updates.offer(1, Some("0.1.3")), None, "older feed");
        assert_eq!(updates.offer(0, None), None, "not installed");
        assert_eq!(updates.status, crate::update::Status::Checked);
        assert!(!updates.due(now, true));
        assert!(updates.due(now + CHECK_EVERY, true));
        assert!(
            updates.checked(results(), installed, now).is_empty(),
            "a daily check doesn't announce the same release again"
        );
    }

    #[test]
    fn a_failed_check_keeps_what_was_known_and_retries_sooner() {
        let now = Instant::now();
        let mut updates = Updates::new(true);
        let installed = |_: &str| Some("0.10.0".to_owned());
        updates.checked(
            vec![("com.beb.plxnative".to_owned(), Ok("0.10.1".to_owned()))],
            installed,
            now,
        );
        updates.checked(
            vec![("com.beb.plxnative".to_owned(), Err("offline".to_owned()))],
            installed,
            now,
        );
        assert_eq!(updates.entries[0].latest.as_deref(), Some("0.10.1"));
        assert_eq!(updates.entries[0].error.as_deref(), Some("offline"));
        assert_eq!(updates.status, crate::update::Status::Failed);
        assert!(!updates.due(now, true));
        assert!(updates.due(now + RETRY_AFTER, true));
    }

    #[test]
    fn an_install_in_progress_holds_back_checks() {
        let now = Instant::now();
        let mut updates = Updates::new(true);
        updates.entries[1].phase = Phase::Installing;
        updates.check_requested = true;
        assert!(updates.busy());
        assert!(!updates.due(now, true));
        assert!(!Updates::new(false).due(now, true), "disabled never checks");
    }

    #[test]
    fn preview_specs_name_known_apps_and_versions() {
        assert_eq!(
            parse_preview("com.beb.plxnative=0.10.1").unwrap(),
            vec![("com.beb.plxnative".to_owned(), "0.10.1".to_owned())]
        );
        assert!(parse_preview("netflix=1.0.0").is_err());
        assert!(parse_preview("com.beb.plxnative").is_err());
        assert!(parse_preview("com.beb.plxnative=latest").is_err());
    }

    #[test]
    fn previews_and_disabled_workers_never_reach_the_network_or_installer() {
        let worker = Worker::new(Mode::Preview(vec![(
            "com.beb.plxnative".into(),
            "0.10.1".into(),
        )]));
        worker.request(Request::Check);
        let Ok(Response::Checked(results)) = worker.receiver.recv_timeout(Duration::from_secs(5))
        else {
            panic!("no preview check");
        };
        assert_eq!(
            results[0],
            ("com.beb.plxnative".into(), Ok("0.10.1".into()))
        );
        assert!(results[1].1.is_err());
        worker.request(Request::Install {
            id: "com.beb.plxnative".into(),
            version: "0.10.1".into(),
        });
        let last = worker.receiver.iter().find_map(|response| match response {
            Response::Phase(_, phase @ (Phase::Updated(_) | Phase::Failed(_))) => Some(phase),
            _ => None,
        });
        assert_eq!(last, Some(Phase::Updated("0.10.1".into())));
        let off = Worker::new(Mode::Off);
        off.request(Request::Check);
        assert!(
            off.receiver
                .recv_timeout(Duration::from_millis(200))
                .is_err()
        );
    }
}
