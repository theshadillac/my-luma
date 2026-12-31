//! The TV's apps managed from the owner's phone or computer. Settings → System → Manage apps from
//! your phone shows a QR code for a short-lived page that lists the installed apps (open, hide,
//! uninstall) and installs an .ipk from a web link or a file. Every package is staged here and its
//! control file is read and shown first; only after the person taps Install does Homebrew Channel
//! download exactly those bytes, from a loopback-only address, check their SHA-256 and install.
//! Lume itself, Homebrew Channel and LG's own apps are never replaced or removed from the page.
use crate::app_updates::Phase;
use crate::companion::{
    Request, Session, error_response, listen, local_peer, random_token, read_exact,
    redirect_to_page, response, session,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{BufReader, Read, Seek, SeekFrom, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// The largest package the page accepts, from a file or a link.
pub const MAX_PACKAGE: usize = 100 * 1024 * 1024;
const MAX_BODY: usize = 4096;
const TOO_LARGE: &str = "This package is larger than 100 MB.";
const SESSION_TIME: Duration = Duration::from_secs(600);
// The page reads the app list every few seconds; ten minutes of that stays well inside this.
const SESSION_REQUEST_LIMIT: usize = 2048;
const REQUEST_TIME: Duration = Duration::from_secs(20);
/// An upload or a link download, over the TV's Wi-Fi.
const TRANSFER_TIME: Duration = Duration::from_secs(300);
const INSTALL_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// control.tar.gz holds a few small text files.
const MAX_CONTROL: u64 = 1024 * 1024;
const STOP: u64 = u64::MAX;
const INCOMING: &str = "incoming.part";

pub enum Event {
    Session(u64, Result<Session, String>),
    Action(Action),
    Ended(u64),
}

/// What the page asks the launcher to do, or tells it happened.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open(String),
    /// The app's id and whether it is now hidden.
    Hide(String, bool),
    Uninstall(String),
    /// The installed app's id and name.
    Installed(String, String),
}

/// An installed app as the page lists it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Listed {
    pub id: String,
    pub title: String,
    pub version: String,
    pub hidden: bool,
    /// Whether the page offers Uninstall: never for Lume, Homebrew Channel or LG's own apps.
    pub removable: bool,
}

/// A staged .ipk, as its control file and its bytes describe it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Package {
    pub id: String,
    pub version: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Job {
    #[default]
    Idle,
    /// Staged and shown; nothing installs until the person taps Install.
    Ready {
        package: Package,
    },
    Installing {
        package: Package,
        step: &'static str,
        percent: u8,
    },
    Installed {
        package: Package,
    },
    Failed {
        package: Option<Package>,
        error: String,
    },
}

#[derive(Default)]
struct Shared {
    apps: Vec<Listed>,
    notice: String,
    notice_id: u64,
    job: Job,
}

impl Shared {
    fn installing(&self) -> bool {
        matches!(self.job, Job::Installing { .. })
    }

    fn listing(&self) -> Value {
        serde_json::json!({
            "apps": self.apps,
            "install": self.job,
            "notice": self.notice,
            "noticeId": self.notice_id,
            "limit": MAX_PACKAGE,
        })
    }
}

/// Has Homebrew Channel install the package served at the URL, reporting each step.
pub type Installer = fn(&Package, &str, &mut dyn FnMut(Phase)) -> Result<(), String>;

/// **Can the page install over or uninstall `id`?** Not Lume, Homebrew Channel, LG's own apps,
/// shortcut tiles or anything that is not a valid app id.
pub fn can_manage(id: &str) -> bool {
    crate::platform::can_uninstall(id)
}

pub struct Service {
    desired: Arc<AtomicU64>,
    shared: Arc<Mutex<Shared>>,
    wake: mpsc::Sender<()>,
    pub receiver: mpsc::Receiver<Event>,
    active: bool,
    generation: u64,
}

impl Service {
    /// `staging` is a folder of its own on the TV's storage: it is emptied when a session starts.
    pub fn new(
        loopback_only: bool,
        staging: PathBuf,
        installer: Installer,
    ) -> Result<Self, String> {
        let desired = Arc::new(AtomicU64::new(0));
        let shared = Arc::new(Mutex::new(Shared::default()));
        let worker_desired = desired.clone();
        let worker_shared = shared.clone();
        // Unbounded: the install thread reports from outside the session and must never wait.
        let (sender, receiver) = mpsc::channel();
        let (wake, updates) = mpsc::channel();
        thread::Builder::new()
            .name("luma-app-manager".into())
            .spawn(move || {
                worker(&Worker {
                    desired: &worker_desired,
                    shared: &worker_shared,
                    sender: &sender,
                    wake: &updates,
                    loopback_only,
                    staging: &staging,
                    installer,
                })
            })
            .map_err(|e| format!("Could not start app manager worker: {e}"))?;
        Ok(Self {
            desired,
            shared,
            wake,
            receiver,
            active: false,
            generation: 0,
        })
    }

    pub fn set_active(&mut self, active: bool) {
        if self.active != active {
            self.active = active;
            self.generation += 1;
            self.desired
                .store(if active { self.generation } else { 0 }, Ordering::Release);
            let _ = self.wake.send(());
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The installed apps as the launcher sees them now.
    pub fn set_apps(&self, apps: Vec<Listed>) {
        self.shared.lock().unwrap().apps = apps;
    }

    /// A line the page shows once, such as the result of an uninstall.
    pub fn notice(&self, text: impl Into<String>) {
        let mut shared = self.shared.lock().unwrap();
        shared.notice = text.into();
        shared.notice_id += 1;
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.desired.store(STOP, Ordering::Release);
        let _ = self.wake.send(());
    }
}

/// The live installer: Homebrew Channel, then a check that the TV lists the app.
pub fn live_install(
    package: &Package,
    url: &str,
    phase: &mut dyn FnMut(Phase),
) -> Result<(), String> {
    let release = crate::update::Release {
        version: package.version.clone(),
        url: url.into(),
        sha256: package.sha256.clone(),
        size: package.size,
    };
    crate::platform::install_app(&release, INSTALL_TIMEOUT, phase)?;
    // Homebrew Channel says it finished; wait for the TV to list the new version.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match crate::platform::app_version(&package.id) {
            Ok(Some(installed)) if installed == package.version => return Ok(()),
            // Some packages report another version in appinfo.json than in their control file.
            Ok(Some(_)) if Instant::now() >= deadline => return Ok(()),
            _ if Instant::now() >= deadline => {
                return Err("Homebrew Channel finished, but the TV doesn't list the app.".into());
            }
            _ => thread::sleep(Duration::from_secs(2)),
        }
    }
}

/// Reads an .ipk's control file (an ar archive holding control.tar.gz) and hashes the whole file.
pub fn inspect(path: &Path) -> Result<Package, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut magic = [0; 8];
    if file.read_exact(&mut magic).is_err() || &magic != b"!<arch>\n" {
        return Err("This isn't an .ipk package.".into());
    }
    let mut offset = 8u64;
    let mut control = None;
    while offset + 60 <= size {
        let mut header = [0u8; 60];
        file.seek(SeekFrom::Start(offset))
            .and_then(|_| file.read_exact(&mut header))
            .map_err(|_| "This package is damaged.")?;
        if &header[58..60] != b"`\n" {
            return Err("This package is damaged.".into());
        }
        let name = String::from_utf8_lossy(&header[..16]);
        let name = name.trim_end().trim_end_matches('/');
        let length = std::str::from_utf8(&header[48..58])
            .ok()
            .and_then(|text| text.trim().parse::<u64>().ok())
            .ok_or("This package is damaged.")?;
        let start = offset + 60;
        if start + length > size {
            return Err("This package is damaged.".into());
        }
        if name == "control.tar.gz" {
            if length > MAX_CONTROL {
                return Err("This package's control file is too large.".into());
            }
            let mut bytes = vec![0; length as usize];
            file.read_exact(&mut bytes)
                .map_err(|_| "This package is damaged.")?;
            control = Some(bytes);
            break;
        }
        offset = start + length + length % 2;
    }
    let control = control.ok_or("This package has no control file.")?;
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(control.as_slice())
        .take(MAX_CONTROL * 4)
        .read_to_end(&mut tar)
        .map_err(|_| "This package's control file isn't readable.")?;
    let text = control_file(&tar).ok_or("This package has no control file.")?;
    let field = |key: &str| {
        text.lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.trim().eq_ignore_ascii_case(key))
            .map(|(_, value)| value.trim().to_owned())
            .unwrap_or_default()
    };
    let id = field("Package");
    if !crate::model::valid_app_id(&id) {
        return Err("This package doesn't name a valid app.".into());
    }
    let version = field("Version");
    if version.is_empty()
        || version.chars().count() > 64
        || version.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("This package doesn't give a valid version.".into());
    }
    let mut name: String = field("Description")
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    if name.trim().is_empty() {
        name.clone_from(&id);
    }
    Ok(Package {
        id,
        version,
        name: name.trim().to_owned(),
        size,
        sha256: sha256_file(&mut file)?,
    })
}

/// The `control` member of an uncompressed tar archive.
fn control_file(tar: &[u8]) -> Option<String> {
    let mut offset = 0;
    while offset + 512 <= tar.len() {
        let header = &tar[offset..offset + 512];
        if header.iter().all(|&b| b == 0) {
            return None;
        }
        let name = &header[..100];
        let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(100)];
        let size = std::str::from_utf8(&header[124..136])
            .ok()
            .map(|text| text.trim_matches(|c: char| c == '\0' || c == ' '))
            .and_then(|text| usize::from_str_radix(text, 8).ok())?;
        let start = offset + 512;
        let end = start.checked_add(size)?;
        if end > tar.len() {
            return None;
        }
        if matches!(name, b"control" | b"./control") && matches!(header[156], b'0' | 0) {
            return String::from_utf8(tar[start..end].to_vec()).ok();
        }
        offset = start + size.div_ceil(512) * 512;
    }
    None
}

fn sha256_file(file: &mut fs::File) -> Result<String, String> {
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        context.update(&buffer[..read]);
    }
    Ok(context
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The staging folder, made if needed and owned like the preferences beside it.
fn prepare_staging(staging: &Path) -> Result<(), String> {
    fs::create_dir_all(staging).map_err(|e| format!("Could not prepare storage: {e}"))?;
    #[cfg(all(feature = "webos", unix))]
    if unsafe { libc::geteuid() } == 0 {
        use std::os::unix::fs::MetadataExt;
        if let Some(parent) = staging.parent()
            && let Ok(owner) = fs::metadata(parent)
            && let Ok(path) = std::ffi::CString::new(staging.as_os_str().as_encoded_bytes())
        {
            // Lume running unprivileged later must still be able to empty it.
            unsafe { libc::chown(path.as_ptr(), owner.uid(), owner.gid()) };
        }
    }
    Ok(())
}

/// Removes staged packages left by an earlier session; only this folder's own files.
fn clear_staging(staging: &Path) {
    for entry in fs::read_dir(staging).into_iter().flatten().flatten() {
        let path = entry.path();
        let ours = path
            .extension()
            .is_some_and(|extension| extension == "ipk" || extension == "part");
        if ours && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(path);
        }
    }
}

fn new_file(path: &Path) -> Result<fs::File, String> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .map_err(|e| format!("Could not save the package: {e}"))
}

struct Worker<'a> {
    desired: &'a AtomicU64,
    shared: &'a Arc<Mutex<Shared>>,
    sender: &'a mpsc::Sender<Event>,
    wake: &'a mpsc::Receiver<()>,
    loopback_only: bool,
    staging: &'a Path,
    installer: Installer,
}

fn worker(cx: &Worker) {
    let agent = download_agent();
    let mut handled = 0;
    loop {
        let generation = cx.desired.load(Ordering::Acquire);
        if generation == STOP {
            break;
        }
        if generation == 0 || generation == handled {
            if cx.wake.recv().is_err() {
                break;
            }
            continue;
        }
        handled = generation;
        let opened = (|| {
            prepare_staging(cx.staging)?;
            {
                // A new session starts clean, unless an install is still running.
                let mut shared = cx.shared.lock().unwrap();
                if !shared.installing() {
                    shared.job = Job::Idle;
                    clear_staging(cx.staging);
                }
            }
            let listener = listen(cx.loopback_only)?;
            let token = random_token()?;
            let address = listener.local_addr().map_err(|e| e.to_string())?;
            let info = session(address, &token)?;
            Ok::<_, String>((listener, token, address, info))
        })();
        let (listener, token, address, info) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                let _ = cx.sender.send(Event::Session(generation, Err(error)));
                continue;
            }
        };
        if cx
            .sender
            .send(Event::Session(generation, Ok(info)))
            .is_err()
        {
            break;
        }
        let deadline = Instant::now() + SESSION_TIME;
        // The page keeps showing a running install, past the usual ten minutes.
        let valid = || {
            cx.desired.load(Ordering::Acquire) == generation
                && (Instant::now() < deadline || cx.shared.lock().unwrap().installing())
        };
        let host = address.to_string();
        let mut requests = 0;
        while valid() && requests < SESSION_REQUEST_LIMIT {
            match listener.accept() {
                Ok((mut stream, peer)) => {
                    if !local_peer(peer.ip()) {
                        continue;
                    }
                    requests += 1;
                    let page = Page {
                        worker: cx,
                        host: &host,
                        token: &token,
                        agent: &agent,
                    };
                    if let Err(error) = page.serve(&mut stream, &valid) {
                        eprintln!("Lume app manager: {error}");
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(25))
                }
                Err(error) => {
                    eprintln!("Lume app manager server: {error}");
                    break;
                }
            }
        }
        drop(listener);
        if cx.sender.send(Event::Ended(generation)).is_err() {
            break;
        }
    }
}

/// Link downloads: redirects for release hosts, plain http for a NAS on the home network.
fn download_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(5)
        .timeout_global(Some(TRANSFER_TIME))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .proxy(None)
        .build()
        .new_agent()
}

fn json(stream: &mut TcpStream, status: &str, body: &Value) -> Result<(), String> {
    response(
        stream,
        status,
        "application/json; charset=utf-8",
        body.to_string().as_bytes(),
    )
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Body {
    id: String,
    url: String,
    sha256: String,
}

/// One request to the session's page, with what it needs to answer.
struct Page<'a> {
    worker: &'a Worker<'a>,
    host: &'a str,
    token: &'a str,
    agent: &'a ureq::Agent,
}

/// A refusal: an HTTP status and the line the page shows.
type Refusal = (&'static str, String);

fn refuse(status: &'static str, error: impl Into<String>) -> Refusal {
    (status, error.into())
}

impl Page<'_> {
    fn serve(&self, stream: &mut TcpStream, valid: &impl Fn() -> bool) -> Result<(), String> {
        stream.set_nonblocking(false).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_millis(100)))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let request = match crate::companion::request(
            &mut reader,
            valid,
            Instant::now() + REQUEST_TIME,
            MAX_PACKAGE,
            TOO_LARGE,
        ) {
            Ok(request) => request,
            Err(error) if error == TOO_LARGE => {
                return error_response(stream, "413 Content Too Large", &error);
            }
            Err(error) => return error_response(stream, "400 Bad Request", &error),
        };
        if request.foreign(self.host) {
            return error_response(stream, "403 Forbidden", "Open the address shown on your TV");
        }
        if !valid() {
            return Err("Session ended".into());
        }
        let token = self.token;
        if request.method == "GET" && request.length == 0 && request.target == format!("/{token}") {
            return redirect_to_page(stream, token);
        }
        let Some(route) = request.target.strip_prefix(&format!("/{token}/")) else {
            return error_response(stream, "404 Not Found", "Session not found");
        };
        if request.method == "GET" && request.length == 0 {
            return self.get(stream, route);
        }
        let shared = self.worker.shared;
        let result = if request.method != "POST" {
            Err(refuse("403 Forbidden", "Invalid request"))
        } else if route == "upload" {
            self.authorized(&request, "application/octet-stream")
                .and_then(|()| self.upload(&mut reader, &request, valid))
                .map(|package| serde_json::json!({"package": package}))
        } else if request.length > MAX_BODY {
            Err(refuse("413 Content Too Large", "Request too large"))
        } else {
            // Read the small body first, so a refusal never resets the connection.
            let mut bytes = vec![0; request.length];
            read_exact(
                &mut reader,
                &mut bytes,
                valid,
                Instant::now() + REQUEST_TIME,
            )?;
            self.authorized(&request, "application/json")
                .and_then(|()| {
                    serde_json::from_slice::<Body>(&bytes)
                        .map_err(|_| refuse("400 Bad Request", "Invalid request"))
                })
                .and_then(|body| match route {
                    "fetch" => self
                        .fetch(&body.url, valid)
                        .map(|package| serde_json::json!({"package": package})),
                    "install" => self.install(&body.sha256),
                    "open" | "hide" | "show" | "uninstall" => self.app(route, &body.id),
                    _ => Err(refuse("404 Not Found", "Not found")),
                })
        };
        match result {
            Ok(mut body) => {
                if let Value::Object(fields) = &mut body
                    && let Value::Object(listing) = shared.lock().unwrap().listing()
                {
                    fields.extend(listing);
                }
                // The change happened even if the phone disconnects before this reply.
                let _ = json(stream, "200 OK", &body);
                Ok(())
            }
            Err((status, error)) => error_response(stream, status, &error),
        }
    }

    fn get(&self, stream: &mut TcpStream, route: &str) -> Result<(), String> {
        if route == "apps.json" {
            let listing = self.worker.shared.lock().unwrap().listing();
            return json(stream, "200 OK", &listing);
        }
        let (kind, body): (&str, &[u8]) = match route {
            "" => (
                "text/html; charset=utf-8",
                include_bytes!("../assets/app-manager/index.html"),
            ),
            "app.css" => (
                "text/css; charset=utf-8",
                include_bytes!("../assets/app-manager/app.css"),
            ),
            "app.js" => (
                "text/javascript; charset=utf-8",
                include_bytes!("../assets/app-manager/app.js"),
            ),
            "apps.js" => (
                "text/javascript; charset=utf-8",
                include_bytes!("../assets/app-manager/apps.js"),
            ),
            "luma-mark.svg" => ("image/svg+xml", include_bytes!("../assets/app-icon.svg")),
            _ => return error_response(stream, "404 Not Found", "Not found"),
        };
        response(stream, "200 OK", kind, body)
    }

    /// Writes repeat the session token as a header, which a form on another site cannot send.
    fn authorized(&self, request: &Request, kind: &str) -> Result<(), Refusal> {
        if request.headers.get("x-luma-token").map(String::as_str) != Some(self.token) {
            return Err(refuse("403 Forbidden", "Invalid request"));
        }
        if request
            .headers
            .get("content-type")
            .is_none_or(|value| value.split(';').next().map(str::trim) != Some(kind))
        {
            return Err(refuse("415 Unsupported Media Type", "Invalid request"));
        }
        Ok(())
    }

    fn not_installing(&self) -> Result<(), Refusal> {
        if self.worker.shared.lock().unwrap().installing() {
            return Err(refuse(
                "409 Conflict",
                "Wait for the current install to finish.",
            ));
        }
        Ok(())
    }

    fn upload(
        &self,
        reader: &mut impl Read,
        request: &Request,
        valid: &impl Fn() -> bool,
    ) -> Result<Package, Refusal> {
        self.not_installing()?;
        let part = self.worker.staging.join(INCOMING);
        let mut file = new_file(&part).map_err(|e| refuse("500 Internal Server Error", e))?;
        let deadline = Instant::now() + TRANSFER_TIME;
        let mut remaining = request.length;
        let mut buffer = vec![0; 64 * 1024];
        while remaining > 0 {
            let chunk = remaining.min(buffer.len());
            if let Err(error) = read_exact(reader, &mut buffer[..chunk], valid, deadline) {
                drop(file);
                let _ = fs::remove_file(&part);
                return Err(refuse("400 Bad Request", error));
            }
            if let Err(error) = file.write_all(&buffer[..chunk]) {
                drop(file);
                let _ = fs::remove_file(&part);
                return Err(refuse(
                    "507 Insufficient Storage",
                    format!("The TV couldn't save the package: {error}"),
                ));
            }
            remaining -= chunk;
        }
        drop(file);
        self.stage(&part)
    }

    fn fetch(&self, url: &str, valid: &impl Fn() -> bool) -> Result<Package, Refusal> {
        let url = url.trim();
        if !crate::model::valid_tile_url(url) {
            return Err(refuse(
                "422 Unprocessable Content",
                "Enter an http:// or https:// link to an .ipk file.",
            ));
        }
        self.not_installing()?;
        let part = self.worker.staging.join(INCOMING);
        let result = (|| {
            let response = self
                .agent
                .get(url)
                .header("User-Agent", "LumaNative")
                .call()
                .map_err(|error| match error {
                    ureq::Error::StatusCode(code) => format!("The link answered {code}."),
                    error => format!("Couldn't download the link: {error}"),
                })?;
            let mut body = response.into_body().into_reader();
            let mut file = new_file(&part)?;
            let mut total = 0usize;
            let mut buffer = vec![0; 64 * 1024];
            loop {
                if !valid() {
                    return Err("Session ended".to_owned());
                }
                let read = body
                    .read(&mut buffer)
                    .map_err(|e| format!("Couldn't download the link: {e}"))?;
                if read == 0 {
                    return Ok(());
                }
                total += read;
                if total > MAX_PACKAGE {
                    return Err(TOO_LARGE.to_owned());
                }
                file.write_all(&buffer[..read]).map_err(|e| e.to_string())?;
            }
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&part);
            let status = if error == TOO_LARGE {
                "413 Content Too Large"
            } else {
                "502 Bad Gateway"
            };
            return Err(refuse(status, error));
        }
        self.stage(&part)
    }

    /// Reads the received file and keeps it as the one package the page offers to install.
    fn stage(&self, part: &Path) -> Result<Package, Refusal> {
        let package = inspect(part).and_then(|package| {
            if can_manage(&package.id) {
                Ok(package)
            } else {
                Err(format!(
                    "Lume won't install {} from here: Lume, Homebrew Channel and LG's own apps are left alone.",
                    package.id
                ))
            }
        });
        let package = match package {
            Ok(package) => package,
            Err(error) => {
                let _ = fs::remove_file(part);
                return Err(refuse("422 Unprocessable Content", error));
            }
        };
        let mut shared = self.worker.shared.lock().unwrap();
        if shared.installing() {
            let _ = fs::remove_file(part);
            return Err(refuse(
                "409 Conflict",
                "Wait for the current install to finish.",
            ));
        }
        clear_staging_except(self.worker.staging, part);
        let staged = staged_path(self.worker.staging, &package);
        fs::rename(part, &staged)
            .map_err(|e| refuse("500 Internal Server Error", e.to_string()))?;
        shared.job = Job::Ready {
            package: package.clone(),
        };
        Ok(package)
    }

    fn install(&self, sha256: &str) -> Result<Value, Refusal> {
        let worker = self.worker;
        let mut shared = worker.shared.lock().unwrap();
        let package = match &shared.job {
            Job::Ready { package } if package.sha256 == sha256 && can_manage(&package.id) => {
                package.clone()
            }
            Job::Installing { .. } => {
                return Err(refuse(
                    "409 Conflict",
                    "Wait for the current install to finish.",
                ));
            }
            _ => {
                return Err(refuse(
                    "409 Conflict",
                    "This package is no longer ready. Choose it again.",
                ));
            }
        };
        shared.job = Job::Installing {
            package: package.clone(),
            step: "downloading",
            percent: 0,
        };
        drop(shared);
        let path = staged_path(worker.staging, &package);
        let job = Install {
            shared: worker.shared.clone(),
            sender: worker.sender.clone(),
            installer: worker.installer,
        };
        let spawned = thread::Builder::new()
            .name("luma-app-install".into())
            .spawn(move || job.run(package, path));
        if let Err(error) = spawned {
            worker.shared.lock().unwrap().job = Job::Failed {
                package: None,
                error: error.to_string(),
            };
            return Err(refuse("500 Internal Server Error", error.to_string()));
        }
        Ok(serde_json::json!({}))
    }

    fn app(&self, route: &str, id: &str) -> Result<Value, Refusal> {
        let mut shared = self.worker.shared.lock().unwrap();
        let Some(app) = shared.apps.iter_mut().find(|app| app.id == id) else {
            return Err(refuse("404 Not Found", "This app is no longer installed."));
        };
        let action = match route {
            "open" => Action::Open(app.id.clone()),
            "hide" | "show" => {
                // Shown at once; the launcher's next list agrees.
                app.hidden = route == "hide";
                Action::Hide(app.id.clone(), app.hidden)
            }
            _ => {
                if !app.removable || !can_manage(&app.id) {
                    return Err(refuse(
                        "403 Forbidden",
                        "Lume doesn't uninstall this app from here.",
                    ));
                }
                Action::Uninstall(app.id.clone())
            }
        };
        drop(shared);
        self.worker
            .sender
            .send(Event::Action(action))
            .map_err(|_| refuse("503 Service Unavailable", "Lume stopped"))?;
        Ok(serde_json::json!({}))
    }
}

fn staged_path(staging: &Path, package: &Package) -> PathBuf {
    staging.join(format!("{}.ipk", package.sha256))
}

/// One staged package at a time: a new one replaces the last.
fn clear_staging_except(staging: &Path, keep: &Path) {
    for entry in fs::read_dir(staging).into_iter().flatten().flatten() {
        let path = entry.path();
        if path != keep && path.extension().is_some_and(|extension| extension == "ipk") {
            let _ = fs::remove_file(path);
        }
    }
}

/// An install on its own thread, so the page keeps answering while Homebrew Channel works.
struct Install {
    shared: Arc<Mutex<Shared>>,
    sender: mpsc::Sender<Event>,
    installer: Installer,
}

impl Install {
    fn run(self, package: Package, path: PathBuf) {
        let result = Served::start(&path, &package).and_then(|served| {
            let mut phase = |phase: Phase| {
                let (next, percent) = match phase {
                    Phase::Downloading(percent) => ("downloading", percent),
                    Phase::Verifying => ("verifying", 100),
                    Phase::Installing => ("installing", 100),
                    _ => return,
                };
                if let Job::Installing {
                    step, percent: p, ..
                } = &mut self.shared.lock().unwrap().job
                {
                    *step = next;
                    *p = percent;
                }
            };
            let result = (self.installer)(&package, &served.url, &mut phase);
            served.stop();
            result
        });
        let _ = fs::remove_file(&path);
        let mut shared = self.shared.lock().unwrap();
        match result {
            Ok(()) => {
                shared.job = Job::Installed {
                    package: package.clone(),
                };
                drop(shared);
                let _ = self
                    .sender
                    .send(Event::Action(Action::Installed(package.id, package.name)));
            }
            Err(error) => {
                eprintln!("Lume app manager install {}: {error}", package.id);
                shared.job = Job::Failed {
                    package: Some(package),
                    error,
                };
            }
        }
    }
}

/// The staged package at a random loopback address, for Homebrew Channel on the TV only.
struct Served {
    url: String,
    stop: Arc<AtomicBool>,
    thread: thread::JoinHandle<()>,
}

impl Served {
    fn start(path: &Path, package: &Package) -> Result<Self, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|e| format!("Local server unavailable: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let target = format!("/{}/{}.ipk", random_token()?, package.sha256);
        let url = format!("http://{address}{target}");
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let path = path.to_path_buf();
        let thread = thread::Builder::new()
            .name("luma-app-package".into())
            .spawn(move || {
                while !stopped.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((mut stream, peer)) if peer.ip().is_loopback() => {
                            if let Err(error) = serve_package(&mut stream, &target, &path) {
                                eprintln!("Lume app manager package: {error}");
                            }
                        }
                        Ok(_) => {}
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(25))
                        }
                        Err(error) => {
                            eprintln!("Lume app manager package server: {error}");
                            break;
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { url, stop, thread })
    }

    fn stop(self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.thread.join();
    }
}

fn serve_package(stream: &mut TcpStream, target: &str, path: &Path) -> Result<(), String> {
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let request = crate::companion::request(
        &mut reader,
        &|| true,
        Instant::now() + REQUEST_TIME,
        0,
        "Request too large",
    )?;
    if request.method != "GET" || request.target != target {
        return error_response(stream, "404 Not Found", "Not found");
    }
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n")
        .map_err(|e| e.to_string())?;
    std::io::copy(&mut file, stream).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
#[path = "app-manager-tests.rs"]
mod tests;
