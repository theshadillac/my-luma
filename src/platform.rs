//! Blocking platform work runs on one worker, never in the SDL/UI thread.
//! TV calls originate from this native executable's LS2 connection, not a CLI
//! process trying to impersonate its application identity.
use crate::{
    app_artwork,
    model::{App, Input, Inventory, demo_inventory, device_icon, valid_app_id},
};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::mpsc, thread};

#[path = "platform-install.rs"]
mod installation;

pub const APP_ID: &str = "com.theshadillac.lume";
/// The id My Luma used until 11.0 (shared with upstream Luma). Its data is copied on first
/// start and it is hidden from Luma's lists, never uninstalled from inside Luma.
pub const LEGACY_APP_ID: &str = "com.ecklf.luma";
pub const HOME_ID: &str = "com.webos.app.home";
pub const FULL_HOME_ID: &str = "com.webos.app.fullhome";

pub fn is_home_id(id: &str) -> bool {
    matches!(id, HOME_ID | FULL_HOME_ID)
}

/// Keep the window surface and SAM lifecycle identity aligned with the executed Home app.
fn home_identity(executable: Option<&std::path::Path>, metadata: Option<&Value>) -> &'static str {
    if let Some(executable) = executable {
        if executable == std::path::Path::new("/usr/bin/com.webos.app.fullhome") {
            return FULL_HOME_ID;
        }
        if executable == std::path::Path::new(LG_HOME_EXE) {
            return HOME_ID;
        }
    }
    if metadata.is_some_and(|value| {
        ["nid", "appId"]
            .iter()
            .any(|key| value.get(key).and_then(Value::as_str) == Some(FULL_HOME_ID))
    }) {
        FULL_HOME_ID
    } else {
        HOME_ID
    }
}

/// Derive the identity from SAM's actual launch, never from a saved preference.
pub fn home_id() -> &'static str {
    let executable = std::env::current_exe().ok();
    let metadata = std::env::args()
        .nth(1)
        .and_then(|arg| serde_json::from_str::<Value>(&arg).ok());
    home_identity(executable.as_deref(), metadata.as_ref())
}
/// LG's Home executable. A root integration may bind-mount Luma over it, so sam starts Luma
/// under LG's own Home manifest and LS2 role (lifecycle v2, keep-alive, no sam restart).
pub const LG_HOME_EXE: &str = "/usr/bin/com.webos.app.home";

/// Whether this process runs in place of LG's Home executable.
pub fn runs_as_lg_home() -> bool {
    std::env::current_exe().is_ok_and(|exe| {
        exe == std::path::Path::new(LG_HOME_EXE)
            || exe == std::path::Path::new("/usr/bin/com.webos.app.fullhome")
    })
}

/// A staged Home (webOS 10/11) falls back to restarting per Home key when registration
/// failed to bring it forward. The marker records the failing Luma version, so a different
/// release can retry without leaving users permanently on the restart path.
#[cfg_attr(
    not(all(feature = "webos", target_os = "linux", target_arch = "arm")),
    allow(dead_code)
)]
pub const HOME_LIFECYCLE_OFF: &str = "/var/lib/luma-home/no-lifecycle";

#[cfg_attr(
    not(all(feature = "webos", target_os = "linux", target_arch = "arm")),
    allow(dead_code)
)]
pub fn home_lifecycle_disabled(path: &std::path::Path, version: &str) -> bool {
    match std::fs::read(path) {
        // Legacy markers were empty and could survive many releases. Retry once; a failed
        // foreground check writes the current version before ending the registration.
        Ok(marker) if marker.is_empty() => {
            eprintln!("Luma lifecycle: retrying registration after a legacy fallback");
            false
        }
        Ok(marker) => match serde_json::from_slice::<Value>(&marker)
            .ok()
            .and_then(|value| value.get("version")?.as_str().map(str::to_owned))
            .filter(|value| !value.is_empty())
        {
            Some(failed_version) if failed_version != version => {
                eprintln!(
                    "Luma lifecycle: retrying registration after fallback in {failed_version} (now {version})"
                );
                false
            }
            Some(_) => true,
            // Unknown or damaged markers must not silently bypass the safety fallback.
            None => {
                eprintln!("Luma lifecycle: unreadable fallback marker contents; keeping fallback");
                true
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            eprintln!("Luma lifecycle: cannot read fallback marker: {error}; keeping fallback");
            true
        }
    }
}

#[cfg_attr(
    not(all(feature = "webos", target_os = "linux", target_arch = "arm")),
    allow(dead_code)
)]
pub fn disable_home_lifecycle(path: &std::path::Path, version: &str) -> std::io::Result<()> {
    std::fs::write(path, json!({"version": version}).to_string())
}

/// Whether a relaunch actually brought a staged Home (webOS 10/11) to the front. Only the
/// compositor's focus or remote input counts: SDL_ShowWindow emits Shown by itself, so Shown
/// and Restored say nothing about whether the raise reached the screen.
#[derive(Debug, Default)]
pub struct ForegroundCheck {
    deadline: Option<std::time::Instant>,
}

impl ForegroundCheck {
    pub const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

    /// A relaunch arrived. `in_front`: Luma was already focused and visible, so nothing to check.
    pub fn relaunched(&mut self, now: std::time::Instant, in_front: bool) {
        if !in_front {
            self.deadline = Some(now + Self::TIMEOUT);
        }
    }

    /// The compositor focused Luma, or remote input reached it.
    pub fn confirmed(&mut self) {
        self.deadline = None;
    }

    /// Whether a pending relaunch has failed by `now`. Reports each failure once.
    pub fn failed(&mut self, now: std::time::Instant) -> bool {
        let failed = self.deadline.is_some_and(|deadline| now >= deadline);
        if failed {
            self.deadline = None;
        }
        failed
    }
}

/// What sam asks of a registered Home, from one lifecycle reply. Only TV builds register.
#[cfg_attr(
    not(all(feature = "webos", target_os = "linux", target_arch = "arm")),
    allow(dead_code)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    /// Bring the running instance to the front instead of a restart.
    Relaunch,
    /// Exit.
    Close,
}

impl Lifecycle {
    /// Lifecycle v2 (`registerApp`) names the event in `event`; v1 (`registerNativeApp`) in
    /// `message`. Other replies (`registered`, `pause`, keep-alive) need no action.
    #[cfg_attr(
        not(all(feature = "webos", target_os = "linux", target_arch = "arm")),
        allow(dead_code)
    )]
    pub fn from_reply(reply: &Value) -> Option<Self> {
        let name = reply
            .get("event")
            .or_else(|| reply.get("message"))
            .and_then(Value::as_str)?;
        match name {
            "relaunch" => Some(Self::Relaunch),
            "close" => Some(Self::Close),
            _ => None,
        }
    }
}

/// Directory holding assets/, lib/ and splash/: next to the executable, or the installed
/// package when the executable runs in place of LG's Home.
pub fn install_dir() -> Result<std::path::PathBuf, String> {
    static DIRECTORY: std::sync::OnceLock<Result<std::path::PathBuf, String>> =
        std::sync::OnceLock::new();
    DIRECTORY
        .get_or_init(|| {
            let executable = std::env::current_exe().map_err(|error| error.to_string())?;
            installation::find_directory(&executable, installation::directories())
        })
        .clone()
}

pub fn redirect_to_home() -> Result<bool, String> {
    // The root-only integration mounts this marker with its native Home
    // manifest, or writes it to /var/run on webOS 5/6, where it mounts this
    // executable over LG's (a tile's jail sees /usr/bin without that mount).
    // A normal tile launch then opens that same instance instead of starting
    // a second renderer writing the same preferences.
    let marked = |file| std::fs::read_to_string(file).is_ok_and(|marker| marker.trim() == APP_ID);
    if marked("/usr/palm/applications/com.webos.app.home/.luma-home")
        || marked("/var/run/luma-home")
    {
        thread::spawn(|| {
            call(
                "luna://com.webos.applicationManager/launch",
                json!({"id": std::fs::read_to_string("/var/run/luma-home-target").ok()
                    .filter(|id| is_home_id(id.trim())).map(|id| id.trim().to_owned()).unwrap_or_else(|| HOME_ID.into())}),
            )
        })
        .join()
        .map_err(|_| "Home launch worker failed".to_string())??;
        return Ok(true);
    }
    Ok(false)
}

pub enum Request {
    Refresh,
    RefreshInputs,
    Launch(String),
    /// Restart app: close the app completely, then launch it (answered as `Response::Launched`).
    Restart(String),
    /// An app opened at one title, with the params that app understands.
    LaunchTitle(String, Value),
    Uninstall(String),
    SyncSplash(String),
    Recent {
        generation: u64,
        command: crate::recents::Command,
    },
}
pub enum Response {
    Inventory(Result<(Inventory, Option<String>), String>),
    Inputs(Result<Vec<Input>, String>),
    Launched {
        id: String,
        result: Result<(), String>,
        /// A Restart app request: a failure is reported as a failed restart.
        restart: bool,
    },
    Uninstalled {
        id: String,
        result: Result<(), String>,
    },
    Recent {
        generation: u64,
        command: crate::recents::Command,
        result: Result<Option<Vec<crate::recents::Entry>>, String>,
    },
}

pub struct Platform {
    sender: mpsc::Sender<Request>,
    pub receiver: mpsc::Receiver<Response>,
    pub webos: bool,
    splash_enabled: bool,
}

impl Platform {
    pub fn new(webos: bool, splash_enabled: bool) -> Self {
        let (sender, requests) = mpsc::channel();
        let (responses, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut splash_background = None;
            let mut desktop_inventory = demo_inventory();
            let mut desktop_recents = if webos {
                vec![]
            } else {
                crate::recents::demo()
            };
            while let Ok(request) = requests.recv() {
                let response = match request {
                    Request::Recent {
                        generation,
                        command,
                    } => {
                        let result = if webos {
                            recent_call(&command).and_then(|reply| {
                                if command == crate::recents::Command::List {
                                    crate::recents::normalize(&reply).map(Some)
                                } else {
                                    Ok(None)
                                }
                            })
                        } else {
                            // Isolated in-memory history; desktop actions never call a TV.
                            match &command {
                                crate::recents::Command::List => Ok(Some(desktop_recents.clone())),
                                crate::recents::Command::Close(id) => {
                                    desktop_recents.retain(|entry| &entry.app.id != id);
                                    Ok(None)
                                }
                                crate::recents::Command::Launch(_) => Ok(None),
                            }
                        };
                        Response::Recent {
                            generation,
                            command,
                            result,
                        }
                    }
                    Request::Refresh => Response::Inventory(if webos {
                        inventory()
                    } else {
                        Ok((desktop_inventory.clone(), None))
                    }),
                    Request::RefreshInputs => Response::Inputs(if webos {
                        input_inventory()
                    } else {
                        Ok(desktop_inventory.inputs.clone())
                    }),
                    Request::Uninstall(id) => {
                        // Validate again at the worker boundary, not just in the UI.
                        let result = uninstall_request(&id).and_then(|(_, _)| {
                            if webos {
                                let command =
                                    helper_command("uninstall-app", std::slice::from_ref(&id))?;
                                #[cfg(all(
                                    feature = "webos",
                                    target_os = "linux",
                                    target_arch = "arm"
                                ))]
                                let result = crate::luna::call_with_timeout(
                                    "luna://org.webosbrew.hbchannel.service/exec",
                                    &json!({"command": command}),
                                    std::time::Duration::from_secs(20),
                                );
                                #[cfg(not(all(
                                    feature = "webos",
                                    target_os = "linux",
                                    target_arch = "arm"
                                )))]
                                let result = raw_call(
                                    "luna://org.webosbrew.hbchannel.service/exec",
                                    &json!({"command": command}),
                                );
                                let result = result
                                    .and_then(checked_response)
                                    .and_then(|envelope| command_reply(&envelope))
                                    .map(|_| ());
                                if let Err(error) = result {
                                    // A lost completion reply does not imply the mutation
                                    // failed. Reconcile against complete inventory reads,
                                    // never by issuing the uninstall a second time.
                                    let mut confirmed = false;
                                    for attempt in 0..3 {
                                        if attempt > 0 {
                                            thread::sleep(std::time::Duration::from_millis(500));
                                        }
                                        let check = inventory_read(
                                            "luna://com.webos.applicationManager/listApps",
                                            "apps",
                                        )
                                        .and_then(|apps| inventory_confirms_removal(&apps, &id));
                                        match check {
                                            Ok(true) => {
                                                confirmed = true;
                                                break;
                                            }
                                            Ok(false) => {}
                                            Err(read_error) => {
                                                eprintln!("Luma uninstall inventory: {read_error}");
                                                break;
                                            }
                                        }
                                    }
                                    if confirmed { Ok(()) } else { Err(error) }
                                } else {
                                    Ok(())
                                }
                            } else {
                                desktop_inventory.apps.retain(|app| app.id != id);
                                desktop_recents.retain(|entry| entry.app.id != id);
                                Ok(())
                            }
                        });
                        Response::Uninstalled { id, result }
                    }
                    Request::LaunchTitle(id, params) => Response::Launched {
                        restart: false,
                        result: if !webos {
                            Ok(())
                        } else if !valid_app_id(&id) || !params.is_object() {
                            Err("Invalid application identifier".into())
                        } else {
                            call(
                                "luna://com.webos.applicationManager/launch",
                                json!({"id": id, "params": params}),
                            )
                            .map(|_| ())
                        },
                        id,
                    },
                    Request::Restart(id) => Response::Launched {
                        restart: true,
                        result: if webos {
                            close_for_restart(&id).and_then(|()| {
                                call(
                                    "luna://com.webos.applicationManager/launch",
                                    json!({"id": id}),
                                )
                                .map(|_| ())
                            })
                        } else if can_restart(&id) {
                            Ok(())
                        } else {
                            Err("This application cannot be restarted".into())
                        },
                        id,
                    },
                    Request::Launch(id) => Response::Launched {
                        restart: false,
                        result: if webos {
                            if crate::scroll_preview::is_placeholder(&id) {
                                Err("Scroll preview cards cannot be launched".into())
                            } else if !valid_app_id(&id) {
                                Err("Invalid application identifier".into())
                            } else {
                                call(
                                    "luna://com.webos.applicationManager/launch",
                                    json!({"id": id}),
                                )
                                .map(|_| ())
                            }
                        } else {
                            Ok(())
                        },
                        id,
                    },
                    Request::SyncSplash(background) => {
                        if webos
                            && splash_enabled
                            && splash_background.as_ref() != Some(&background)
                        {
                            match sync_splash(&background) {
                                Ok(()) => splash_background = Some(background),
                                Err(error) => eprintln!("Luma splash: {error}"),
                            }
                        }
                        continue;
                    }
                };
                if responses.send(response).is_err() {
                    break;
                }
            }
        });
        Self {
            sender,
            receiver,
            webos,
            splash_enabled,
        }
    }

    pub fn send(&self, request: Request) {
        let _ = self.sender.send(request);
    }

    pub fn sync_splash(&self, background: &str) {
        if self.webos && self.splash_enabled && !crate::wallpapers::valid_id(background) {
            self.send(Request::SyncSplash(background.to_owned()));
        }
    }
}

/// Homebrew remains the privilege boundary for normal app jails. Each argument is shell-quoted
/// independently; there is no interpreter source and no untrusted command name.
fn helper_command(operation: &str, arguments: &[String]) -> Result<String, String> {
    let executable = install_dir()?.join("luma-helper");
    let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
    let mut parts = vec![quote(&executable.to_string_lossy()), quote(operation)];
    parts.extend(arguments.iter().map(|argument| quote(argument)));
    Ok(parts.join(" "))
}

/// Quote for the exec service's shell and systemd's ExecStart environment expansion. Shell
/// quoting alone does not protect `$` variables inside the embedded installer script.
/// Doubling dollars works on older TV systemd versions without --expand-environment=no.
/// Leave `%` untouched: systemd-run passes ExecStart over D-Bus, not through unit-file parsing.
fn update_argument(value: &str) -> String {
    let escaped = value.replace('$', "$$");
    format!("'{}'", escaped.replace('\'', "'\\''"))
}

/// Hands a downloaded, verified update to `tv/self-update.sh`, run as root through Homebrew
/// Channel's exec in its own systemd unit: exec ends its children when the call returns, and the
/// install closes Luma.
pub fn start_update(
    release: &crate::update::Release,
    attempt: &str,
    ipk: &std::path::Path,
) -> Result<(), String> {
    let directory = install_dir()?;
    let command = format!(
        "systemd-run --unit=luma-update-{} --collect /bin/sh -c {} self-update {} {} {} {} {}",
        attempt,
        update_argument(include_str!("../tv/self-update.sh")),
        update_argument(&ipk.to_string_lossy()),
        update_argument(&release.sha256),
        update_argument(&release.version),
        update_argument(&directory.to_string_lossy()),
        update_argument(attempt),
    );
    let envelope = call(
        "luna://org.webosbrew.hbchannel.service/exec",
        json!({"command": command}),
    )?;
    // systemd-run prints nothing on stdout once the unit started; only its exit status counts.
    // A transport error can be ambiguous: the worker preserves the IPK and observes the result.
    for key in ["returnCode", "exitCode"] {
        if let Some(code) = envelope.get(key)
            && code != 0
            && code != "0"
        {
            let stderr = envelope.get("stderrString").and_then(Value::as_str);
            return Err(format!(
                "The installer could not be started ({key}={code}): {}",
                output_excerpt(stderr.unwrap_or(""))
            ));
        }
    }
    Ok(())
}

/// Read only the root-owned result; the caller matches its unguessable attempt ID.
pub fn update_result_for(
    attempt: Option<&str>,
) -> Result<Option<crate::update::InstallResult>, String> {
    let file = match attempt {
        Some(id) if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!("result.{id}.json")
        }
        Some(_) => return Err("Invalid update attempt".into()),
        None => "result.json".into(),
    };
    let envelope = call(
        "luna://org.webosbrew.hbchannel.service/exec",
        json!({
            "command": format!("cat /var/lib/luma-update/{file} 2>/dev/null || true")
        }),
    )?;
    let output = envelope
        .get("stdoutString")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if output.is_empty() {
        return Ok(None);
    }
    serde_json::from_str(output)
        .map(Some)
        .map_err(|e| format!("Invalid installer result: {e}"))
}

fn sync_splash(background: &str) -> Result<(), String> {
    let directory = install_dir()?;
    // The executable/manifest Home already runs privileged. Avoid starting another process or
    // queuing a Homebrew call behind its startup; file work still stays on the platform worker.
    #[cfg(all(feature = "webos", unix))]
    if unsafe { libc::geteuid() } == 0 {
        return luma_tv_helper::files::sync_splash(
            &luma_tv_helper::system::Tv,
            &directory,
            background,
        )
        .map(|_| ());
    }
    let command = helper_command(
        "sync-splash",
        &[json!({"directory":directory,"background":background}).to_string()],
    )?;
    let envelope = call(
        "luna://org.webosbrew.hbchannel.service/exec",
        json!({"command": command}),
    )?;
    let saved = inventory_payload(&envelope, "background")?;
    if saved.as_str() != Some(background) {
        return Err("Splash background was not updated".into());
    }
    Ok(())
}

/// Protect launcher identities and vendor system namespaces, never titles.
/// Conservatively includes removable vendor apps until firmware provides a
/// reliable cross-version removability flag.
pub fn can_uninstall(id: &str) -> bool {
    valid_app_id(id)
        && !id.starts_with(crate::model::CUSTOM_TILE_PREFIX)
        && !crate::scroll_preview::is_placeholder(id)
        && !["com.webos.", "com.palm.", "com.lge."]
            .iter()
            .any(|prefix| id.starts_with(prefix))
        && !matches!(
            id,
            APP_ID
                | LEGACY_APP_ID
                | HOME_ID
                | "com.luma.native"
                | "com.luma.launcher"
                | "com.luma.launcher.native"
                | "org.webosbrew.hbchannel"
                | "org.webosbrew.hbchannel.service"
        )
}

/// **Can Restart app close and reopen `id`?** Any app but Lume itself, a launcher identity, Homebrew
/// Channel (whose exec carries the close when Lume is not root), a custom tile or a preview card.
pub fn can_restart(id: &str) -> bool {
    valid_app_id(id)
        && !id.starts_with(crate::model::CUSTOM_TILE_PREFIX)
        && !crate::scroll_preview::is_placeholder(id)
        && !matches!(
            id,
            APP_ID
                | LEGACY_APP_ID
                | HOME_ID
                | FULL_HOME_ID
                | "com.luma.native"
                | "com.luma.launcher"
                | "com.luma.launcher.native"
                | "org.webosbrew.hbchannel"
                | "org.webosbrew.hbchannel.service"
        )
}

/// **Close `id` completely** for Restart app: in Lume's own process when it already runs as root (as
/// Home), else through the TV helper run by Homebrew Channel's exec, as root. Either way the helper's
/// one `apps::close` (an accepted `closeByAppId`, then a bounded wait until SAM no longer lists it).
fn close_for_restart(id: &str) -> Result<(), String> {
    if !can_restart(id) {
        return Err("This application cannot be restarted".into());
    }
    #[cfg(all(feature = "webos", unix))]
    if unsafe { libc::geteuid() } == 0 {
        return luma_tv_helper::apps::close(&luma_tv_helper::system::Tv, id);
    }
    let command = helper_command("close-app", &[id.to_owned()])?;
    #[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
    let result = crate::luna::call_with_timeout(
        "luna://org.webosbrew.hbchannel.service/exec",
        &json!({"command": command}),
        std::time::Duration::from_secs(20),
    );
    #[cfg(not(all(feature = "webos", target_os = "linux", target_arch = "arm")))]
    let result = raw_call(
        "luna://org.webosbrew.hbchannel.service/exec",
        &json!({"command": command}),
    );
    result
        .and_then(checked_response)
        .and_then(|envelope| command_reply(&envelope))
        .map(|_| ())
}

pub fn uninstall_request(id: &str) -> Result<(&'static str, Value), String> {
    if !can_uninstall(id) {
        return Err("This application is protected from deletion".into());
    }
    // The elevated helper subscribes to normal remove and waits for status 31.
    // Homebrew's uninstall uses dev/remove, which rejects Content Store apps.
    // Send once: an ambiguous timeout must never automatically retry a mutation.
    Ok((
        "luna://com.webos.appInstallService/remove",
        json!({"id": id, "subscribe": true}),
    ))
}

/// Use the unfiltered inventory: a hidden/system app must not look uninstalled
/// merely because it would be excluded from Luma's visible catalogue.
pub fn inventory_confirms_removal(apps: &Value, id: &str) -> Result<bool, String> {
    let apps = apps
        .as_array()
        .filter(|apps| apps.len() <= 1000)
        .ok_or("Invalid app inventory while confirming deletion")?;
    let mut present = false;
    for app in apps {
        let app_id = app
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| valid_app_id(id))
            .ok_or("Incomplete app inventory while confirming deletion")?;
        present |= app_id == id;
    }
    Ok(!present)
}

fn raw_call(uri: &str, payload: &Value) -> Result<Value, String> {
    #[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
    let response = crate::luna::call(uri, payload);
    #[cfg(not(all(feature = "webos", target_os = "linux", target_arch = "arm")))]
    let response: Result<Value, String> = {
        let _ = (uri, payload);
        Err("Native Luna services are only available in an ARM webOS build".into())
    };
    response
}

fn call(uri: &str, payload: Value) -> Result<Value, String> {
    raw_call(uri, &payload)
        .and_then(checked_response)
        .map_err(|error| {
            let error = format!("{uri}: {error}");
            eprintln!("Luma TV service: {error}");
            error
        })
}

fn checked_response(value: Value) -> Result<Value, String> {
    if value.get("returnValue").and_then(Value::as_bool) != Some(true) {
        return Err(value
            .get("errorText")
            .and_then(Value::as_str)
            .unwrap_or("The TV denied this action")
            .chars()
            .take(240)
            .collect());
    }
    Ok(value)
}

fn inventory_read(uri: &str, field: &str) -> Result<Value, String> {
    // In place of LG's Home, Luma holds LG Home's LS2 role and asks sam/EIM itself: an early
    // root integration can bring this Home up long before Homebrew's service starts (~21 s vs
    // ~51 s into a cold boot). A refused call answers at once and falls back below.
    if runs_as_lg_home()
        && let Ok(response) = call(uri, json!({}))
        && let Some(value) = response.get(field)
    {
        return Ok(value.clone());
    }
    // Fixed inventory commands use Homebrew's elevated service.
    // Use the same one-reply invocation as the web launcher, without guessing
    // CLI behavior from a firmware-version string.
    let command = format!(
        "if [ \"$(id -u)\" = 0 ]; then /usr/bin/luna-send -n 1 -w 4000 {uri} '{{}}'; else printf '%s\\n' '{{\"returnValue\":false,\"errorText\":\"Homebrew Channel needs root access\"}}'; fi"
    );
    let envelope = call(
        "luna://org.webosbrew.hbchannel.service/exec",
        json!({"command": command}),
    )?;
    inventory_payload(&envelope, field).map_err(|error| {
        let error = format!("{uri}: {error}");
        eprintln!("Luma TV inventory: {error}");
        error
    })
}

pub fn read_app_icons(source: &app_artwork::Source) -> Result<Vec<Vec<u8>>, String> {
    if !cfg!(feature = "webos") {
        return Err("Installed artwork is only read on TV builds".into());
    }
    let command = helper_command(
        "read-app-icon",
        &[serde_json::to_string(source).map_err(|e| e.to_string())?],
    )?;
    let envelope = call(
        "luna://org.webosbrew.hbchannel.service/exec",
        json!({"command": command}),
    )?;
    let icons = inventory_payload(&envelope, "icons")?;
    let mut remaining = app_artwork::MAX_FILE;
    icons
        .as_array()
        .ok_or("Invalid installed icon reply")?
        .iter()
        .map(|value| {
            let hex = value.as_str().ok_or("Invalid installed icon data")?;
            if hex.len() % 2 != 0 || hex.len() / 2 > remaining {
                return Err("Installed icon reply exceeds its size limit".into());
            }
            remaining -= hex.len() / 2;
            hex.as_bytes()
                .chunks_exact(2)
                .map(|pair| {
                    let digit = |b: u8| {
                        (b as char)
                            .to_digit(16)
                            .ok_or("Invalid installed icon encoding")
                    };
                    Ok((digit(pair[0])? * 16 + digit(pair[1])?) as u8)
                })
                .collect()
        })
        .collect()
}

fn output_excerpt(output: &str) -> String {
    output
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control())
        .take(320)
        .collect()
}

fn inventory_payload(envelope: &Value, field: &str) -> Result<Value, String> {
    let response = command_reply(envelope)?;
    response
        .get(field)
        .cloned()
        .ok_or_else(|| format!("Missing TV inventory field: {field}"))
}

fn command_reply(envelope: &Value) -> Result<Value, String> {
    let stdout = envelope
        .get("stdoutString")
        .and_then(Value::as_str)
        .unwrap_or("");
    let stderr = envelope
        .get("stderrString")
        .and_then(Value::as_str)
        .unwrap_or("");
    let failure = |reason: &str| {
        format!(
            "{reason}; stdout: {}; stderr: {}",
            output_excerpt(stdout),
            output_excerpt(stderr),
        )
    };
    for key in ["returnCode", "exitCode"] {
        if let Some(code) = envelope.get(key)
            && code != 0
            && code != "0"
        {
            return Err(failure(&format!(
                "Homebrew inventory command failed ({key}={code})"
            )));
        }
    }
    if stdout.trim().is_empty() {
        return Err(failure("Homebrew returned no inventory"));
    }
    if stdout.len() > 2 * 1024 * 1024 {
        return Err("Homebrew inventory exceeds the 2 MiB limit".into());
    }
    // Parse an entire JSON object, including pretty-printed multi-line replies.
    // A stream parser permits CLI timing text after that object; a preamble can
    // precede its opening brace. Never mistake a nested one-line app for a reply.
    let start = stdout
        .find('{')
        .ok_or_else(|| failure("Homebrew inventory contains no JSON object"))?;
    let response = serde_json::Deserializer::from_str(&stdout[start..])
        .into_iter::<Value>()
        .next()
        .ok_or_else(|| failure("Homebrew inventory contains no JSON reply"))?
        .map_err(|error| {
            failure(&format!(
                "Homebrew inventory JSON could not be parsed: {error}"
            ))
        })?;
    if !response.is_object() || !response.get("returnValue").is_some_and(Value::is_boolean) {
        return Err(failure("Homebrew inventory JSON is not a Luna response"));
    }
    checked_response(response)
}

fn recent_call(command: &crate::recents::Command) -> Result<Value, String> {
    let (uri, payload) = command.request()?;
    // The native process uses its own authenticated Homebrew connection, as
    // inventory does. Fixed operations only; no app-ID impersonation or retries
    // of mutations after an ambiguous timeout. LG owns close/keep-alive policy.
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let command = format!(
        "if [ \"$(id -u)\" = 0 ]; then /usr/bin/luna-send -n 1 -w 4000 {uri} {}; else printf '%s\\n' '{{\"returnValue\":false,\"errorText\":\"Homebrew Channel needs root access\"}}'; fi",
        quote(&payload.to_string())
    );
    let envelope = call(
        "luna://org.webosbrew.hbchannel.service/exec",
        json!({"command": command}),
    )?;
    command_reply(&envelope)
}

fn inventory() -> Result<(Inventory, Option<String>), String> {
    let raw = inventory_read("luna://com.webos.applicationManager/listApps", "apps")?;
    let apps = normalize_apps(&raw)?;
    let quick_menu = quick_menu_listed(&raw);
    let inputs = input_inventory();
    match inputs {
        Ok(inputs) => {
            eprintln!(
                "Luma TV inventory: {} apps, {} inputs",
                apps.len(),
                inputs.len()
            );
            Ok((
                Inventory {
                    apps,
                    inputs,
                    quick_menu,
                },
                None,
            ))
        }
        Err(error) => Ok((
            Inventory {
                apps,
                inputs: vec![],
                quick_menu,
            },
            Some(format!("Inputs could not be refreshed: {error}")),
        )),
    }
}

/// webOS Quick Menu's installed version, for App updates (fork): the project's VERSION file in
/// `/var/lib/webos-quick-menu`, which only root can read from Lume's jail, so the helper reads it
/// through Homebrew Channel's exec (in process when Lume already runs as root, as Home).
/// `Ok(None)`: not installed. Off the TV, nothing is installed.
pub fn quick_menu_version() -> Result<Option<String>, String> {
    #[cfg(all(feature = "webos", unix))]
    if unsafe { libc::geteuid() } == 0 {
        return luma_tv_helper::files::quick_menu_version(&luma_tv_helper::system::Tv)
            .map(|reply| reply["version"].as_str().map(str::to_owned));
    }
    #[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
    {
        let command = helper_command("quick-menu-version", &[])?;
        let reply = crate::luna::call_with_timeout(
            "luna://org.webosbrew.hbchannel.service/exec",
            &json!({"command": command}),
            std::time::Duration::from_secs(20),
        )
        .and_then(checked_response)
        .and_then(|envelope| command_reply(&envelope))?;
        Ok(reply["version"].as_str().map(str::to_owned))
    }
    #[cfg(not(all(feature = "webos", target_os = "linux", target_arch = "arm")))]
    Ok(None)
}

/// Whether the TV's app list has webOS Quick Menu (`state::QUICK_MENU_APP`, fork). It hides itself
/// (`visible: false`), so [`normalize_apps`] leaves it out like every hidden app.
pub fn quick_menu_listed(raw: &Value) -> bool {
    raw.as_array().is_some_and(|entries| {
        entries.iter().any(|entry| {
            entry.get("id").and_then(Value::as_str) == Some(crate::state::QUICK_MENU_APP)
        })
    })
}

fn input_inventory() -> Result<Vec<Input>, String> {
    inventory_read("luna://com.webos.service.eim/getAllInputStatus", "devices")
        .and_then(|raw| normalize_inputs(&raw))
}

fn title(value: Option<&str>, fallback: &str) -> String {
    let clean: String = value
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    if clean.trim().is_empty() {
        fallback.into()
    } else {
        clean.trim().into()
    }
}

pub fn normalize_apps(raw: &Value) -> Result<Vec<App>, String> {
    let entries = raw
        .as_array()
        .filter(|a| a.len() <= 1000)
        .ok_or("Invalid app inventory")?;
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for entry in entries {
        let Some(id) = entry
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| valid_app_id(id))
        else {
            continue;
        };
        let live = id == "com.webos.app.livetv";
        let visible = entry.get("visible");
        if id == APP_ID
            || id == LEGACY_APP_ID
            || id == "com.luma.native"
            || id == "com.luma.launcher"
            || id == "com.luma.launcher.native"
            || is_home_id(id)
            || id.starts_with("com.webos.app.hdmi")
            || id.starts_with("com.webos.app.externalinput.")
            || (!live && (visible == Some(&json!(false)) || visible == Some(&json!("false"))))
            || (!live
                && ["com.webos.", "com.palm.", "com.lge."]
                    .iter()
                    .any(|prefix| id.starts_with(prefix))
                && visible != Some(&json!(true)))
            || !seen.insert(id)
        {
            continue;
        }
        let mut app = App::new(id, &title(entry.get("title").and_then(Value::as_str), id));
        app.icon = Some(app_artwork::Source::new(id, entry));
        app.version = app_version_of(entry).unwrap_or_default();
        apps.push(app);
    }
    apps.sort_by_key(|a| a.title.to_lowercase());
    Ok(apps)
}

/// An inventory entry's version, if it is a plausible version string.
fn app_version_of(entry: &Value) -> Option<String> {
    entry
        .get("version")
        .and_then(Value::as_str)
        .filter(|version| {
            !version.is_empty()
                && version.len() <= 32
                && version
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".-+_".contains(&byte))
        })
        .map(str::to_owned)
}

/// The version the TV's app inventory reports for `id`, read fresh.
pub fn app_version(id: &str) -> Result<Option<String>, String> {
    let apps = inventory_read("luna://com.webos.applicationManager/listApps", "apps")?;
    Ok(apps
        .as_array()
        .into_iter()
        .flatten()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
        .and_then(app_version_of))
}

/// Has Homebrew Channel download `release`, check its SHA-256 and install it, reporting each step
/// to `phase`. Homebrew Channel refuses a package whose checksum differs, so it never installs.
pub fn install_app(
    release: &crate::update::Release,
    timeout: std::time::Duration,
    phase: &mut dyn FnMut(crate::app_updates::Phase),
) -> Result<(), String> {
    #[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
    {
        use crate::app_updates::Phase;
        let mut last = None;
        crate::luna::follow(
            "luna://org.webosbrew.hbchannel.service/install",
            &json!({"ipkUrl": release.url, "ipkHash": release.sha256, "subscribe": true}),
            timeout,
            |reply| {
                if reply.get("finished").and_then(Value::as_bool) == Some(true) {
                    return Some(Ok(()));
                }
                let status = reply
                    .get("statusText")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_lowercase();
                let next = if let Some(percent) = reply.get("progress").and_then(Value::as_f64) {
                    Some(Phase::Downloading(percent.clamp(0., 100.) as u8))
                } else if status.starts_with("verif") {
                    Some(Phase::Verifying)
                } else if status.starts_with("install") {
                    Some(Phase::Installing)
                } else if status.starts_with("download") {
                    Some(Phase::Downloading(0))
                } else {
                    None
                };
                if let Some(next) = next
                    && last.as_ref() != Some(&next)
                {
                    last = Some(next.clone());
                    phase(next);
                }
                None
            },
        )
        .map_err(|error| {
            eprintln!("Lume app install: {error}");
            error
        })
    }
    #[cfg(not(all(feature = "webos", target_os = "linux", target_arch = "arm")))]
    {
        let _ = (release, timeout, phase);
        Err("Apps are only installed on the TV".into())
    }
}

pub fn normalize_inputs(raw: &Value) -> Result<Vec<Input>, String> {
    let entries = raw
        .as_array()
        .filter(|a| a.len() <= 128)
        .ok_or("Invalid input inventory")?;
    let mut inputs = Vec::new();
    for entry in entries {
        let Some(id) = entry.get("appId").and_then(Value::as_str) else {
            continue;
        };
        let Some(number) = id
            .strip_prefix("com.webos.app.hdmi")
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|n| *n > 0 && *n < 100)
        else {
            continue;
        };
        if id != format!("com.webos.app.hdmi{number}")
            || entries
                .iter()
                .filter(|e| e.get("appId").and_then(Value::as_str) == Some(id))
                .count()
                != 1
        {
            continue;
        }
        if entry
            .get("id")
            .is_some_and(|v| v != &format!("HDMI_{number}"))
        {
            continue;
        }
        if entry
            .get("port")
            .is_some_and(|v| v != &json!(number) && v != &number.to_string())
        {
            continue;
        }
        let port = format!("HDMI {number}");
        inputs.push(Input {
            id: id.into(),
            title: title(entry.get("label").and_then(Value::as_str), &port),
            port,
            signal: entry.get("hdmiSignalExist").and_then(Value::as_bool),
            // Some firmware reports `connected: true` for every existing port;
            // `hdmiPlugIn` is the actual cable state where it is provided.
            connected: entry
                .get("hdmiPlugIn")
                .and_then(Value::as_bool)
                .or_else(|| entry.get("connected").and_then(Value::as_bool)),
            device: live_device(entry),
        });
    }
    Ok(inputs)
}

/// The source showing on an input right now, by the product name its picture is tagged
/// with (the HDMI SPD frame: "PS5" while the receiver on HDMI 2 passes the console through).
/// Only while there is a picture. When HDMI-CEC lists that device behind the port, it must
/// also say the device is on, because the TV can keep the last tag after the device stops.
fn live_device(entry: &Value) -> Option<String> {
    if entry.get("hdmiSignalExist").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let name: String = entry
        .get("spdProductDescription")
        .and_then(Value::as_str)?
        .chars()
        .filter(|c| !c.is_control())
        .take(32)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let power: Vec<bool> = entry
        .get("subList")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|cec| {
            cec.get("osdName")
                .and_then(Value::as_str)
                .is_some_and(|osd| same_device(name, osd))
        })
        // A CEC entry without a power state does not overrule the picture.
        .map(|cec| {
            cec.get("cecPower")
                .and_then(Value::as_str)
                .is_none_or(|power| power.eq_ignore_ascii_case("on"))
        })
        .collect();
    (power.is_empty() || power.contains(&true)).then(|| name.into())
}

/// Whether an SPD product name ("PS5") and a CEC name ("PlayStation 5") are one device:
/// the same branded icon, or one name contained in the other.
fn same_device(spd: &str, osd: &str) -> bool {
    let brand = device_icon(spd);
    if [
        "playstation",
        "xbox",
        "switch",
        "switch2",
        "shield",
        "apple-tv",
    ]
    .contains(&brand)
        && device_icon(osd) == brand
    {
        return true;
    }
    let squash = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let (spd, osd) = (squash(spd), squash(osd));
    spd.len() >= 3 && osd.len() >= 3 && (spd.contains(&osd) || osd.contains(&spd))
}

#[cfg(test)]
mod update_argument_tests {
    use super::*;

    #[test]
    fn installer_variables_are_escaped_and_printf_formats_are_preserved() {
        let script = include_str!("../tv/self-update.sh");
        let argument = update_argument(script);
        assert!(argument.contains("$${#ATTEMPT}"));
        assert!(argument.contains("$$(date +%T)"));
        assert!(argument.contains("$$IPK"));
        assert!(argument.contains("%s"));
        assert!(!argument.contains("%%s"));
    }

    #[test]
    fn exec_shell_preserves_systemd_escapes_and_argument_boundaries() {
        for value in [
            include_str!("../tv/self-update.sh"),
            "path with 'quotes' and $VARIABLE ${BRACES} $(command) %n %% \\slashes",
        ] {
            let output = std::process::Command::new("/bin/sh")
                .args(["-c", &format!("printf '%s' {}", update_argument(value))])
                .output()
                .unwrap();
            assert!(output.status.success());
            let argument = String::from_utf8(output.stdout).unwrap();
            assert_eq!(argument, value.replace('$', "$$"));
            // systemd reduces each escaped dollar pair, leaving expansion to /bin/sh.
            assert_eq!(argument.replace("$$", "$"), value);
        }
    }
}

#[cfg(test)]
mod home_identity_tests {
    use super::*;
    #[test]
    fn executable_identity_has_priority_over_conflicting_launch_metadata() {
        assert_eq!(
            home_identity(
                Some(std::path::Path::new(LG_HOME_EXE)),
                Some(&json!({"appId": FULL_HOME_ID}))
            ),
            HOME_ID
        );
        assert_eq!(
            home_identity(
                Some(std::path::Path::new("/usr/bin/com.webos.app.fullhome")),
                Some(&json!({"nid": HOME_ID}))
            ),
            FULL_HOME_ID
        );
        assert_eq!(
            home_identity(None, Some(&json!({"appId": FULL_HOME_ID}))),
            FULL_HOME_ID
        );
        assert_eq!(
            home_identity(None, Some(&json!({"nid": FULL_HOME_ID}))),
            FULL_HOME_ID
        );
        assert_eq!(
            home_identity(None, Some(&json!({"nid": "other.app"}))),
            HOME_ID
        );
        assert_eq!(home_identity(None, None), HOME_ID);
    }
    #[test]
    fn both_home_variants_are_hidden_from_application_inventory() {
        let raw = json!([{"id":HOME_ID,"title":"Home","visible":true}, {"id":FULL_HOME_ID,"title":"Home","visible":true}]);
        assert!(normalize_apps(&raw).unwrap().is_empty());
    }
}

/// Notices the TV coming back from standby. Standby suspends the system, so the wall clock
/// jumps ahead while the monotonic clock (Rust's `Instant`) does not count the time asleep.
#[derive(Debug)]
pub struct PowerClock {
    wall: std::time::SystemTime,
    monotonic: std::time::Instant,
}

impl PowerClock {
    /// More unexplained wall-clock time than this between two checks means the TV slept.
    /// Clock corrections (NTP) are far smaller; daylight saving does not move UTC.
    pub const SLEEP: std::time::Duration = std::time::Duration::from_secs(60);

    pub fn new(wall: std::time::SystemTime, monotonic: std::time::Instant) -> Self {
        Self { wall, monotonic }
    }

    /// True once per return from standby.
    pub fn check(&mut self, wall: std::time::SystemTime, monotonic: std::time::Instant) -> bool {
        let awake = monotonic.saturating_duration_since(self.monotonic);
        let passed = wall.duration_since(self.wall).unwrap_or_default();
        self.wall = wall;
        self.monotonic = monotonic;
        passed > awake + Self::SLEEP
    }
}

/// Follows tvpower's getPowerState replies. Turning the TV off with the remote puts a G5
/// in "Active Standby" with Luma still running (no suspend), so the clocks don't jump; the
/// return to "Active" is the power-on.
#[derive(Debug, Default)]
#[cfg_attr(
    not(all(feature = "webos", target_os = "linux", target_arch = "arm")),
    allow(dead_code)
)]
pub struct PowerWatch {
    standby: bool,
    off_announced: bool,
}

/// A power change worth acting on, from tvpower's getPowerState replies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerChange {
    /// The TV started turning off (the first "off" reply, while the screen is still lit).
    Off,
    /// The TV is fully back on ("Active" after any other state).
    On,
}

#[cfg_attr(
    not(all(feature = "webos", target_os = "linux", target_arch = "arm")),
    allow(dead_code)
)]
impl PowerWatch {
    /// Off once when the TV starts turning off; On once per return to "Active" after any
    /// other state.
    pub fn update(&mut self, reply: &serde_json::Value) -> Option<PowerChange> {
        let state = reply.get("state").and_then(serde_json::Value::as_str)?;
        let off = reply.get("onOff").and_then(serde_json::Value::as_str) == Some("off");
        if state == "Active" && !off {
            self.off_announced = false;
            return std::mem::take(&mut self.standby).then_some(PowerChange::On);
        }
        if state != "Active" {
            self.standby = true;
        }
        if (off || state != "Active") && !self.off_announced && !self.standby_was_on_reply(reply) {
            self.off_announced = true;
            return Some(PowerChange::Off);
        }
        None
    }

    /// "Prepare Power On" and "Screen On" replies come while still in standby; they are
    /// the way back, not a new power off.
    fn standby_was_on_reply(&self, reply: &serde_json::Value) -> bool {
        reply.get("onOff").and_then(serde_json::Value::as_str) == Some("on")
    }
}
