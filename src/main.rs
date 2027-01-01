mod app_artwork;
#[path = "app-manager.rs"]
mod app_manager;
#[path = "app-updates.rs"]
mod app_updates;
mod backdrop;
#[path = "picture-cache.rs"]
mod picture_cache;
// Used by the TV build's Home lifecycle; the host build compiles it for its tests.
#[cfg(all(feature = "webos", target_os = "linux"))]
#[cfg_attr(not(target_arch = "arm"), allow(dead_code))]
#[path = "app-subscription.rs"]
mod app_subscription;
mod branding;
mod collections;
mod companion;
mod damage;
mod diagnostics;
mod egl_damage;
mod feedback;
mod font;
mod font_metrics;
mod i18n;
#[path = "input-refresh.rs"]
mod input_refresh;
#[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
mod luna;
mod model;
mod music;
mod platform;
mod plex;
mod raster;
mod recents;
mod renderer;
#[path = "scroll-preview.rs"]
mod scroll_preview;
mod sdl_events;
mod seerr;
mod state;
mod storage;
mod text_rendering;
#[path = "tile-editor.rs"]
mod tile_editor;
mod unsplash;
mod update;
mod vector;
mod view;
mod wallpaper_cycle;
mod wallpapers;
mod weather;
#[path = "weather-service.rs"]
mod weather_service;
mod webhook;
#[cfg(all(feature = "webos", any(target_os = "linux", test)))]
#[path = "webos-compat.rs"]
mod webos_compat;

#[cfg(test)]
mod tests;

use feedback::{Cue, Route};
use platform::{Platform, Request, Response};
use raster::Size;
use sdl2::{
    event::{Event, WindowEvent},
    keyboard::Keycode,
    mouse::MouseButton,
    video::GLProfile,
};
use state::{Direction, Effect, Overlay, State, Target};
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};
use time::OffsetDateTime;

#[derive(Default)]
struct Options {
    webos_home: bool,
    /// SAM preload launches must stay in the background until an ordinary Home launch.
    preload: Option<String>,
    assets: Option<PathBuf>,
    preferences: Option<PathBuf>,
    screenshot: Option<PathBuf>,
    dump: Option<PathBuf>,
    frames: Option<u64>,
    script: VecDeque<String>,
    fullscreen: bool,
    time: Option<OffsetDateTime>,
    resolution: Option<Size>,
    capture_size: Option<Size>,
    diagnostics: Option<PathBuf>,
    profile_frames: Option<usize>,
    weather_test_server: Option<String>,
    test_extra_apps: usize,
    test_update_version: Option<String>,
    /// Desktop preview of app updates: the versions their feeds pretend to offer.
    test_app_updates: Option<Vec<(String, String)>>,
}

impl Options {
    fn apply_launch_metadata(&mut self, metadata: &serde_json::Value) {
        // Luma's staged Home passes nid; LG's executable-based Home passes appId.
        self.webos_home = ["nid", "appId"].iter().any(|key| {
            metadata
                .get(key)
                .and_then(serde_json::Value::as_str)
                .is_some_and(platform::is_home_id)
        }) || platform::runs_as_lg_home();
        self.preload = self
            .webos_home
            .then(|| metadata.get("preload").and_then(serde_json::Value::as_str))
            .flatten()
            .filter(|mode| !mode.is_empty())
            .map(str::to_owned);
    }

    fn start_hidden(&self) -> bool {
        self.webos_home && self.preload.is_some()
    }

    fn parse() -> Result<Self, String> {
        let mut result = Self::default();
        let mut args = std::env::args().skip(1).peekable();
        // SAM/jailer puts native launch metadata (e.g. @system_native_app and
        // nid) in argv[1]. It is not a Luma CLI option. Keep the original argv
        // intact for SDL/libhelpers, which also read the process launch data.
        if cfg!(feature = "webos")
            && args.peek().is_some_and(|argument| {
                serde_json::from_str::<serde_json::Value>(argument)
                    .is_ok_and(|value| value.is_object())
            })
        {
            if let Some(argument) = args.next() {
                let metadata: serde_json::Value =
                    serde_json::from_str(&argument).map_err(|error| error.to_string())?;
                result.apply_launch_metadata(&metadata);
            }
            eprintln!("Luma webOS launch parameters accepted");
        }
        while let Some(arg) = args.next() {
            if arg == "--help" {
                println!(
                    "Luma native\n\n  --assets PATH       Generated artwork directory\n  --preferences PATH  Isolated preferences file\n  --fullscreen        Fullscreen desktop preview\n  --resolution SIZE   Request 1080p, 4k, or WIDTHxHEIGHT; verify actual drawable\n  --frames N          Exit after N event-loop frames\n  --profile-frames N  Force N presentations (20+) and report pacing after warmup\n  --script ACTIONS    Comma-separated home/apps/settings/up/down/left/right/enter/back/menu/hold/type:TEXT/click:X:Y/wait\n  --time RFC3339      Fix the preview's clock and date\n  --screenshot PATH   Save an offscreen PNG\n  --capture-scale N   Capture at 1x/1080p (default) or 2x/4k\n  --diagnostics PATH  Save actual drawable, GPU, font-cache and timing information\n  --dump-state PATH   Save final UI state as JSON\n\nCompile with --features webos for the TV backend. Desktop builds never call TV services."
                );
                println!(
                    "\n  --test-extra-apps N  Explicit scroll preview with up to 300 non-launchable extra cards; separate preferences"
                );
                println!(
                    "  --test-update-version VERSION  Preview an available update without HTTP; also LUMA_TEST_UPDATE_VERSION"
                );
                println!(
                    "  --test-app-updates ID=VERSION,...  Preview app updates (Płyń, Nuvio Native, Shex) without HTTP"
                );
                println!(
                    "\n  Press Back / Escape on Home, or hold for 600 ms, to open Recent apps.\n  --script recents,await-recents  Open the desktop recent-app preview."
                );
                std::process::exit(0);
            }
            if arg == "--fullscreen" {
                result.fullscreen = true;
                continue;
            }
            let value = args
                .next()
                .ok_or_else(|| format!("Missing value for {arg}"))?;
            match arg.as_str() {
                "--assets" => result.assets = Some(value.into()),
                "--preferences" => result.preferences = Some(value.into()),
                "--screenshot" => result.screenshot = Some(value.into()),
                "--dump-state" => result.dump = Some(value.into()),
                "--resolution" => result.resolution = Some(value.parse()?),
                "--capture-scale" => {
                    result.capture_size = Some(match value.as_str() {
                        "1" => Size::HD,
                        "2" => Size::UHD,
                        _ => return Err("--capture-scale must be 1 or 2".into()),
                    })
                }
                "--diagnostics" => result.diagnostics = Some(value.into()),
                "--weather-test-server" => result.weather_test_server = Some(value),
                "--test-update-version" => result.test_update_version = Some(value),
                "--test-app-updates" => {
                    result.test_app_updates = Some(app_updates::parse_preview(&value)?)
                }
                "--test-extra-apps" => {
                    result.test_extra_apps = value
                        .parse::<usize>()
                        .ok()
                        .filter(|count| *count <= 300)
                        .ok_or("--test-extra-apps must be between 0 and 300")?;
                }
                "--profile-frames" => {
                    result.profile_frames = Some(
                        value
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (20..=1000000).contains(n))
                            .ok_or("--profile-frames must be between 20 and 1000000")?,
                    )
                }
                "--time" => {
                    result.time = Some(
                        OffsetDateTime::parse(
                            &value,
                            &time::format_description::well_known::Rfc3339,
                        )
                        .map_err(|e| e.to_string())?,
                    )
                }
                "--frames" => {
                    result.frames = Some(
                        value
                            .parse::<u64>()
                            .ok()
                            .filter(|n| *n > 0)
                            .ok_or("--frames must be positive")?,
                    )
                }
                "--script" => result.script = value.split(',').map(str::to_owned).collect(),
                _ => return Err(format!("Unknown option: {arg}")),
            }
        }
        if result.test_update_version.is_none() {
            result.test_update_version = std::env::var("LUMA_TEST_UPDATE_VERSION").ok();
        }
        if let Some(version) = &result.test_update_version {
            update::validate_preview(version, env!("CARGO_PKG_VERSION"))?;
        }
        if result.screenshot.is_some() && result.frames.is_none() && result.profile_frames.is_none()
        {
            result.frames = Some(90);
        }
        Ok(result)
    }
}

struct Press {
    target: Target,
    start: Instant,
    held: bool,
    pointer: bool,
    pointer_gap: Option<Instant>,
}

impl Press {
    const POINTER_GAP_GRACE: Duration = Duration::from_millis(150);

    fn gap_expired(&self, now: Instant) -> bool {
        self.pointer_gap
            .is_some_and(|start| now.duration_since(start) >= Self::POINTER_GAP_GRACE)
    }

    /// Keep short cursor gaps, but never revive a cancelled drag on re-entry.
    fn pointer_motion(&mut self, hovered: Option<&Target>, now: Instant) -> bool {
        if !self.pointer {
            return true;
        }
        if self.gap_expired(now) {
            return false;
        }
        match hovered {
            Some(target) if target == &self.target => self.pointer_gap = None,
            Some(_) => return false,
            None => {
                self.pointer_gap.get_or_insert(now);
            }
        }
        true
    }

    fn hold_ready(&self, now: Instant) -> bool {
        !self.held
            && self.pointer_gap.is_none()
            && now.duration_since(self.start) >= self.hold_after()
    }

    fn release(press: &mut Option<Self>, pointer: bool) -> Option<Self> {
        if press.as_ref().is_some_and(|p| p.pointer == pointer) {
            press.take()
        } else {
            None
        }
    }

    /// Remote OK stays at 600 ms. Magic Remote wheel clicks often last longer
    /// than that, so pointer uses a higher bar before reorder/options steal the
    /// click (right-click still opens options immediately).
    fn hold_after(&self) -> Duration {
        if self.pointer {
            Duration::from_millis(1100)
        } else {
            Duration::from_millis(600)
        }
    }
}

const SCRIPT_POINTER: u32 = u32::MAX - 1;
// SDL-webOS's Back scancode is outside rust-sdl2's standard Scancode enum.
// Keycode retains the raw value: SDL_SCANCODE_TO_KEYCODE(SDL_SCANCODE_WEBOS_BACK).
const WEBOS_BACK_KEYCODE: i32 = (1 << 30) | 482;

fn is_back(key: Keycode, webos: bool) -> bool {
    matches!(key, Keycode::Escape | Keycode::AcBack)
        || i32::from(key) == 461
        || (webos && i32::from(key) == WEBOS_BACK_KEYCODE)
}

#[derive(Default)]
struct BackButton {
    press: Option<(i32, Instant, bool)>,
}

impl BackButton {
    const HOLD: Duration = Duration::from_millis(600);

    fn down(&mut self, key: Keycode, now: Instant) -> bool {
        if self.press.is_none() {
            self.press = Some((i32::from(key), now, false));
            true
        } else {
            false
        }
    }

    fn consume(&mut self) {
        if let Some((_, _, consumed)) = &mut self.press {
            *consumed = true;
        }
    }

    fn native_hold(&mut self, now: Instant) -> bool {
        self.down(Keycode::AcBack, now);
        let fresh = self.press.is_some_and(|(_, _, consumed)| !consumed);
        self.consume();
        fresh
    }

    fn key_down(&mut self, state: &mut State, key: Keycode, now: Instant) -> Vec<Effect> {
        if !self.down(key, now) {
            return vec![];
        }
        if state.overlay.is_some() || state.moving.is_some() {
            // Dismiss once and consume the whole physical press, including any
            // subsequent native Exit notification and the final Back release.
            self.consume();
            state.back()
        } else {
            vec![]
        }
    }

    fn held(&mut self, now: Instant) -> bool {
        if let Some((_, start, fired)) = &mut self.press
            && !*fired
            && now.duration_since(*start) >= Self::HOLD
        {
            *fired = true;
            return true;
        }
        false
    }

    /// A delayed poll can see release before the hold timer: still classify it
    /// by elapsed time, and never issue short Back after a fired long press.
    fn release(&mut self, key: Keycode, now: Instant) -> Option<bool> {
        let (pressed, start, fired) = self.press?;
        if pressed != i32::from(key) {
            return None;
        }
        self.press = None;
        (!fired).then_some(now.duration_since(start) >= Self::HOLD)
    }

    fn cancel(&mut self) {
        self.press = None;
    }
}

/// Checks the TV's own clock (never the `--time` drawing override) against this release's date
/// and logs once when it reads earlier (B219); Settings → System shows the note.
fn check_clock(state: &mut State) {
    let now = OffsetDateTime::now_utc();
    if state.check_clock(now) {
        eprintln!(
            "Luma clock: the TV's clock reads {now}, before this release; HTTPS checks will fail until it is set"
        );
    }
}

/// Saves the settings as they are now, for a try owed after a failed save (B222). Quiet: the
/// failure was already shown once; a retry only logs.
/// `storage::save`, with a log line when it is slow (B197).
fn save_preferences(
    path: &std::path::Path,
    preferences: &model::Preferences,
) -> Result<(), String> {
    let started = Instant::now();
    let result = storage::save(path, preferences);
    if let Some(line) = diagnostics::slow_save_line(started.elapsed()) {
        eprintln!("{line}");
    }
    result
}

fn retry_save(state: &mut State, platform: &Platform, preferences: &std::path::Path, when: &str) {
    match save_preferences(preferences, &state.preferences) {
        Ok(()) => {
            eprintln!("Luma settings: saved on the retry {when}");
            state.save_retry.saved();
            platform.sync_splash(state.preferences.splash_background());
        }
        Err(error) => eprintln!("Luma settings: the retry {when} failed too: {error}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn effects(
    effects: Vec<Effect>,
    state: &mut State,
    platform: &Platform,
    preferences: &std::path::Path,
    weather: &weather_service::Service,
    wallpapers: &wallpapers::Service,
    webhook: &webhook::Service,
    updates: &update::Worker,
    app_updates: &app_updates::Worker,
) -> bool {
    for effect in effects {
        match effect {
            Effect::Save => {
                if let Err(error) = save_preferences(preferences, &state.preferences) {
                    eprintln!("{error}");
                    state.notify(state.preferences.language.t("savedError"));
                    state.save_retry.failed(Instant::now());
                } else {
                    state.save_retry.saved();
                    platform.sync_splash(state.preferences.splash_background());
                }
            }
            effect @ (Effect::Refresh | Effect::Reload) => {
                state.reload_artwork |= effect == Effect::Reload;
                if !state.loading {
                    state.loading = true;
                    state.dirty = true;
                    platform.send(Request::Refresh);
                }
            }
            Effect::LaunchTitle(id, params) => {
                if state.launching {
                    continue;
                }
                if platform.webos {
                    state.launching = true;
                    state.notify(state.preferences.language.t("opening"));
                    platform.send(Request::LaunchTitle(id, params));
                } else {
                    let title = state
                        .inventory
                        .apps
                        .iter()
                        .find(|a| a.id == id)
                        .map_or(id.as_str(), |app| app.title.as_str());
                    state.notify(
                        state
                            .preferences
                            .language
                            .format("desktopPreview", &[("app", title)]),
                    );
                }
            }
            Effect::Launch(id) => {
                if scroll_preview::is_placeholder(&id) {
                    state.notify(state.preferences.language.t("scrollTestOnly"));
                    continue;
                }
                if !state.launching {
                    if platform.webos {
                        state.launching = true;
                        state.notify(state.preferences.language.t("opening"));
                        platform.send(Request::Launch(id));
                    } else {
                        let title = state
                            .inventory
                            .apps
                            .iter()
                            .find(|a| a.id == id)
                            .map_or(id.as_str(), |app| app.title.as_str());
                        state.notify(
                            state
                                .preferences
                                .language
                                .format("desktopPreview", &[("app", title)]),
                        );
                    }
                }
            }
            // Restart app: the platform worker closes the app completely, then launches it.
            Effect::Restart(id) => {
                if !state.launching {
                    if platform.webos {
                        state.launching = true;
                        state.notify(state.preferences.language.t("restarting"));
                        platform.send(Request::Restart(id));
                    } else {
                        let title = state
                            .inventory
                            .apps
                            .iter()
                            .find(|a| a.id == id)
                            .map_or(id.as_str(), |app| app.title.as_str());
                        state.notify(
                            state
                                .preferences
                                .language
                                .format("desktopPreview", &[("app", title)]),
                        );
                    }
                }
            }
            Effect::FireWebhook(tile) => webhook.send(tile),
            Effect::UpdateDownload(release) => updates.request(update::Request::Download(release)),
            Effect::AppUpdateInstall(id, version) => {
                app_updates.request(app_updates::Request::Install { id, version })
            }
            Effect::Quit => return false,
            Effect::Uninstall(id) => platform.send(Request::Uninstall(id)),
            Effect::DeleteWallpaper(id) => {
                wallpapers.delete(id, state.preferences.background.clone())
            }
            Effect::Suggest { query, page } => wallpapers.suggest(query, page),
            Effect::LoadSpotlight => {
                wallpapers.spotlight(state.preferences.spotlight_hidden.clone())
            }
            Effect::LoadWatchlist => wallpapers.watchlist(
                state.preferences.spotlight_hidden.clone(),
                state.preferences.watchlist_genres.clone(),
            ),
            Effect::AddSuggestion { id, collection } => wallpapers.add_suggestion(id, collection),
            Effect::Recent {
                generation,
                command,
            } => {
                platform.send(Request::Recent {
                    generation,
                    command,
                });
            }
            Effect::Weather(command) => weather.send(command),
        }
    }
    true
}

fn script(
    action: &str,
    state: &mut State,
    controls: &[state::Control],
) -> Result<Vec<Effect>, String> {
    Ok(match action {
        "home" => {
            state.open(0);
            vec![]
        }
        "apps" => {
            state.open(1);
            vec![]
        }
        "settings" => {
            state.open(2);
            vec![]
        }
        "up" => state.direction(Direction::Up, controls),
        "down" => state.direction(Direction::Down, controls),
        "left" => state.direction(Direction::Left, controls),
        "right" => state.direction(Direction::Right, controls),
        "enter" => state.activate(),
        "back" => state.back(),
        "recents" => state.open_recents(),
        "hold-back" => state.back_recents(),
        "menu" => {
            state.options();
            vec![]
        }
        "hold" => {
            state.hold();
            vec![]
        }
        "wait" => vec![],
        action if action.starts_with("type:") => {
            let field = if state.text_input_active() {
                state.keyboard_field
            } else {
                match state.subpage {
                    Some(state::Subpage::Greeting) => state::TextField::Name,
                    Some(state::Subpage::WeatherLocation) => state::TextField::Location,
                    Some(state::Subpage::Input(_)) => state::TextField::InputName,
                    _ => state::TextField::Apps,
                }
            };
            if !state.text_input_active() {
                state.open_keyboard(field);
            }
            state.text(&action[5..]);
            vec![]
        }
        "await-search" => vec![],
        "await-weather" => vec![],
        "await-recents" => vec![],
        "await-upload" => vec![],
        "await-tile-editor" => vec![],
        "await-app-manager" => vec![],
        "await-app-updates" => vec![],
        _ => return Err(format!("Unknown scripted action: {action}")),
    })
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Luma native: {error}");
        std::process::exit(1);
    }
}

fn compose(
    state: &mut State,
    assets: &view::Assets,
    pill: f32,
    width: f32,
    now: OffsetDateTime,
) -> view::Scene {
    let scene = view::scene_with_pill(state, assets, pill, width, now);
    if !state.pointer && state.overlay.is_none() && state.reveal_focus(&scene.controls) {
        view::scene_with_pill(state, assets, pill, width, now)
    } else {
        scene
    }
}

/// Zero-movement Magic Remote events must not steal remote focus (upstream #400, B88).
fn pointer_motion_active(state: &State, xrel: i32, yrel: i32) -> bool {
    state.pointer || xrel != 0 || yrel != 0
}

/// Tells real Magic Remote moves from jitter for the ambient screen and its idle timer
/// (B129). Zero moves never count; in ambient the pointer must travel a clear distance
/// within a short time, so a remote set down on the couch leaves ambient alone.
#[derive(Default)]
struct AmbientMotion {
    travel: f32,
    since: Option<Instant>,
}

impl AmbientMotion {
    const WAKE_DISTANCE: f32 = 48.;
    const WINDOW: Duration = Duration::from_millis(600);

    fn real_move(&mut self, state: &State, xrel: i32, yrel: i32, now: Instant) -> bool {
        if xrel == 0 && yrel == 0 {
            return false;
        }
        if state.ambient.is_none() {
            self.travel = 0.;
            self.since = None;
            return true;
        }
        if self
            .since
            .is_none_or(|since| now.duration_since(since) > Self::WINDOW)
        {
            self.travel = 0.;
            self.since = Some(now);
        }
        self.travel += ((xrel * xrel + yrel * yrel) as f32).sqrt();
        if self.travel >= Self::WAKE_DISTANCE {
            self.travel = 0.;
            self.since = None;
            return true;
        }
        false
    }
}

/// Holds hover off briefly after Lume comes back to the front, so the remote's restored
/// pointer position cannot pull focus off the first favourite (upstream #403, B96).
#[derive(Default)]
struct PointerMotion {
    position: Option<(i32, i32)>,
    suppress_until: Option<Instant>,
}

impl PointerMotion {
    fn reset(&mut self) {
        self.reset_at(Instant::now());
    }

    fn reset_at(&mut self, now: Instant) {
        self.position = None;
        self.suppress_until = Some(now + Duration::from_millis(750));
    }

    fn accept(&mut self, state: &State, x: i32, y: i32, xrel: i32, yrel: i32) -> bool {
        self.accept_at(state, (x, y), (xrel, yrel), Instant::now())
    }

    fn accept_at(
        &mut self,
        state: &State,
        position: (i32, i32),
        relative: (i32, i32),
        now: Instant,
    ) -> bool {
        let previous = self.position.replace(position);
        // Track the pointer during the grace period without letting it take focus.
        if self.suppress_until.is_some_and(|until| now < until) {
            return false;
        }
        // webOS may report the restored cursor with a nonzero delta; the first event after a
        // reset only sets a baseline.
        previous.is_some_and(|previous| previous != position)
            && pointer_motion_active(state, relative.0, relative.1)
    }
}

fn wallpaper_upload_active(state: &State, webos: bool, focused: bool, visible: bool) -> bool {
    // Desktop users need to switch to a browser without invalidating the upload URL.
    visible && (!webos || focused) && matches!(state.overlay, Some(Overlay::WallpaperUpload))
}

fn input_refresh_active(state: &State, webos: bool, focused: bool, visible: bool) -> bool {
    webos
        && focused
        && visible
        && !state.loading
        // Nothing to show HDMI status on under the ambient screen (B199).
        && state.ambient.is_none()
        && state.overlay.is_none()
        && state.moving.is_none()
        && state.pressed.is_none()
        && state.recents.visibility == 0.
        && (state.page == state::Page::Home
            || (state.page == state::Page::Settings
                && matches!(
                    state.subpage,
                    Some(state::Subpage::Inputs | state::Subpage::Input(_))
                )))
}

fn weather_tick(state: &mut State, service: &weather_service::Service, visible: bool) {
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let (command, changed) = state.weather.sync(
        &state.preferences,
        visible && state.page == state::Page::Home,
        now,
    );
    state.dirty |= changed;
    service.generations(state.weather.generations());
    if let Some(command) = command {
        service.send(command);
    }
    while let Ok(response) = service.receiver.try_recv() {
        match response {
            weather_service::Response::Search { id, result } => {
                state.dirty |= state.weather.accept_search(id, result)
            }
            weather_service::Response::Forecast { id, key, result } => {
                let (changed, command) = state.weather.accept_forecast(id, &key, result, now);
                state.dirty |= changed;
                if let Some(command) = command {
                    service.send(command);
                }
            }
        }
    }
}

fn scripted_click(
    sdl: &sdl2::Sdl,
    window: &sdl2::video::Window,
    position: &str,
) -> Result<(), String> {
    let coordinates: Vec<f32> = position
        .split(':')
        .map(|value| value.parse::<f32>().map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let [x, y] = coordinates.as_slice() else {
        return Err("click: expects logical x:y coordinates".into());
    };
    if !x.is_finite() || !y.is_finite() {
        return Err("Pointer coordinates must be finite".into());
    }
    let (w, h) = window.size();
    let scale = (w as f32 / 1920.).min(h as f32 / 1080.);
    let x = (x * scale + (w as f32 - 1920. * scale) / 2.).round() as i32;
    let y = (y * scale + (h as f32 - 1080. * scale) / 2.).round() as i32;
    let events = sdl.event()?;
    for event in [
        Event::MouseButtonDown {
            timestamp: 0,
            window_id: window.id(),
            which: SCRIPT_POINTER,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        },
        Event::MouseButtonUp {
            timestamp: 0,
            window_id: window.id(),
            which: SCRIPT_POINTER,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        },
    ] {
        events.push_event(event)?;
    }
    Ok(())
}

/// sam discards a system app's output. As Home, keep it in a small log.
#[cfg(all(feature = "webos", unix))]
fn log_home_output() {
    use std::os::unix::io::IntoRawFd;
    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open("/tmp/luma-home.log")
    {
        unsafe { libc::dup2(file.into_raw_fd(), 2) };
    }
    unsafe { sdl2::sys::SDL_LogSetAllPriority(sdl2::sys::SDL_LogPriority::SDL_LOG_PRIORITY_INFO) };
}

/// The next page to prepare while the screen is idle. Jobs wait while the scene would not
/// contain their page (fully shown Recents replaces it), rather than preparing Recents again.
fn next_prewarm(
    prewarm: &mut Vec<state::Page>,
    state: &state::State,
    idle: bool,
) -> Option<state::Page> {
    if !idle || state.dirty || view::recents_replaces_page(state) {
        return None;
    }
    prewarm.pop()
}

fn run() -> Result<(), String> {
    let startup = Instant::now();
    // In place of LG's Home, before parsing, so option errors are kept too.
    #[cfg(all(feature = "webos", unix))]
    if platform::runs_as_lg_home() {
        log_home_output();
    }
    let mut options = Options::parse()?;
    // A staged Home manifest (webOS 10/11) is only recognised from its launch parameters.
    #[cfg(all(feature = "webos", unix))]
    if options.webos_home && !platform::runs_as_lg_home() {
        log_home_output();
    }
    let webos = cfg!(feature = "webos");
    let startup_stage = |stage: &str| {
        if webos {
            eprintln!(
                "Luma startup: {stage} after {} ms",
                startup.elapsed().as_millis()
            );
        }
    };
    if !webos && std::path::Path::new("/etc/starfish-release").exists() {
        return Err("This desktop build cannot run on a TV. Build with --features webos.".into());
    }
    if webos {
        if !options.webos_home && platform::redirect_to_home()? {
            return Ok(());
        }
        let surface_id = if options.webos_home {
            platform::home_id()
        } else {
            platform::APP_ID
        };
        // SDL-webOS reads APPID for its shell surface and getenv (not a hint)
        // for WMCLASS. Set these before video init and before starting workers.
        // SAFETY: startup is still single-threaded here.
        unsafe {
            std::env::set_var("APPID", surface_id);
            std::env::set_var("SDL_VIDEO_WAYLAND_WMCLASS", surface_id);
        }
        eprintln!("Luma webOS surface: {surface_id}");
        sdl2::hint::set("SDL_WEBOS_ACCESS_POLICY_KEYS_BACK", "true");
        // Magic Remotes send the separate Exit key for a long Back press.
        // Claim it before video init so the compositor does not close Luma.
        sdl2::hint::set("SDL_WEBOS_ACCESS_POLICY_KEYS_EXIT", "true");
        // SAM may not relaunch Home when its surface is already foreground. Handle the
        // physical key ourselves only as Home; normal tile launches keep LG's routing.
        if options.webos_home {
            sdl2::hint::set("SDL_WEBOS_ACCESS_POLICY_KEYS_HOME", "true");
        }
        // SDL-webOS answers tvpower's screen saver requests with `ack: !suspend_screensaver`, and
        // SDL suspends the screen saver unless this hint allows it: LG's screen saver never
        // started while Luma was in front. A launcher has no video to protect.
        sdl2::hint::set("SDL_VIDEO_ALLOW_SCREENSAVER", "1");
        // In place of LG's Home executable, SDL's own registration cannot reach the bus under
        // LG's Home role; Luma registers with sam itself below (lifecycle v2).
        if platform::runs_as_lg_home() {
            sdl2::hint::set("SDL_WEBOS_REGISTER_APP", "0");
        }
    }
    // Resolve the local offset before artwork, HTTP or platform workers start; it is read
    // again each minute (daylight saving, a new time zone) from the C library.
    let mut local_offset = OffsetDateTime::now_local()
        .map(|now| now.offset())
        .unwrap_or(time::UtcOffset::UTC);
    let mut offset_checked = Instant::now();
    let root = match options.assets.clone() {
        Some(root) => root,
        None if webos => platform::install_dir()?.join("assets"),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".build/assets"),
    };
    let assets = view::Assets::load(root, webos)?;
    startup_stage("asset metadata");
    let default_preferences = options
        .preferences
        .clone()
        .map(Ok)
        .unwrap_or_else(|| storage::default_path(webos))?;
    let preferences_path = if options.test_extra_apps > 0 && options.preferences.is_none() {
        default_preferences.with_file_name("scroll-preview-preferences.json")
    } else {
        default_preferences.clone()
    };
    // A new version's first run keeps a copy of the settings it may rewrite (scout B136).
    if options.preferences.is_none() && options.test_extra_apps == 0 {
        storage::copy_on_update(&preferences_path, env!("CARGO_PKG_VERSION"));
    }
    // Start the preview with the user's current choices, but keep test favorites
    // and hidden placeholders out of their normal preferences file.
    let initial_preferences = if options.test_extra_apps > 0
        && options.preferences.is_none()
        && !preferences_path.exists()
    {
        storage::load(&default_preferences)?
    } else {
        storage::load(&preferences_path)?
    };
    let public_update_checks = update::public_checks_enabled(
        !options.script.is_empty(),
        options.test_update_version.is_some(),
    );
    if webos && let Some(directory) = preferences_path.parent() {
        app_artwork::set_disk_cache(directory.join("icon-cache"));
    }
    let mut state = State::new(initial_preferences);
    check_clock(&mut state);
    if storage::legacy_pending() {
        state.notify(state.preferences.language.t("legacyNotCopied"));
    }
    if let Some(version) = &options.test_update_version {
        eprintln!(
            "Luma update preview: simulated version {version}; public release check disabled"
        );
        state.available_update = (version != env!("CARGO_PKG_VERSION")).then(|| version.clone());
        state.update_status = update::Status::Checked;
    } else if public_update_checks {
        state.update_status = update::Status::Checking;
    }
    // Scripted desktop captures must never open a server on the real LAN.
    let mut wallpaper_service =
        wallpapers::Service::new(&preferences_path, !webos && !options.script.is_empty())?;
    let mut tile_editor_service = tile_editor::Service::new(!webos && !options.script.is_empty())?;
    // Packages from the phone are staged on the TV's storage beside the preferences, not in RAM.
    let mut app_manager_service = app_manager::Service::new(
        !webos && !options.script.is_empty(),
        preferences_path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("app-manager"),
        app_manager::live_install,
    )?;
    let mut app_manager_apps = Vec::new();
    // Soft copies of the wallpaper for Settings and the drawer, kept beside the preferences.
    let mut backdrop_service = backdrop::Service::new(
        preferences_path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("backdrop"),
    );
    if options.test_extra_apps > 0 {
        eprintln!(
            "Luma scroll preview: explicit {}-app expansion; preferences {}",
            options.test_extra_apps,
            preferences_path.display()
        );
    }
    if webos && options.weather_test_server.is_some() {
        return Err("Weather test servers are only available in desktop builds".into());
    }
    let weather_cache = weather_service::cache_path(&preferences_path);
    state.weather.cache = weather_service::load_cache(&weather_cache);
    let weather_service = weather_service::Service::new(
        weather_service::Client::new(options.weather_test_server.as_deref())?,
        weather_cache,
    );
    let updates = update::Worker::new(
        webos && public_update_checks,
        update::reported_path(&preferences_path),
    );
    let platform = Platform::new(
        webos,
        options.preferences.is_none() && options.test_extra_apps == 0,
    );
    let webhook_service = webhook::Service::new();
    let update_service = update::Service::new(public_update_checks);
    // App updates: live on the TV, previewed on request, and never from other desktop runs.
    let app_update_mode = match (&options.test_app_updates, webos) {
        (Some(versions), false) => app_updates::Mode::Preview(versions.clone()),
        (None, true) if public_update_checks => app_updates::Mode::Live,
        _ => app_updates::Mode::Off,
    };
    state.app_updates =
        app_updates::Updates::new(!matches!(app_update_mode, app_updates::Mode::Off));
    let app_updates = app_updates::Worker::new(app_update_mode);
    effects(
        vec![Effect::Refresh],
        &mut state,
        &platform,
        &preferences_path,
        &weather_service,
        &wallpaper_service,
        &webhook_service,
        &updates,
        &app_updates,
    );
    platform.sync_splash(state.preferences.splash_background());
    startup_stage("preferences and workers");

    let sdl = sdl2::init()?;
    let drivers: Vec<_> = sdl2::video::drivers().collect();
    if webos && !drivers.contains(&"wayland") {
        return Err(format!(
            "SDL has no Wayland backend (drivers: {}). Rebuild the package with the SDL-webOS runtime.",
            drivers.join(", ")
        ));
    }
    let video = sdl.video().map_err(|error| {
        format!(
            "SDL video initialization: {error}; drivers: {}; XDG_RUNTIME_DIR={:?}; WAYLAND_DISPLAY={:?}",
            drivers.join(", "),
            std::env::var_os("XDG_RUNTIME_DIR"),
            std::env::var_os("WAYLAND_DISPLAY"),
        )
    })?;
    eprintln!("Luma SDL video driver: {}", video.current_video_driver());
    startup_stage("SDL video");
    let attributes = video.gl_attr();
    if webos {
        attributes.set_context_profile(GLProfile::GLES);
        attributes.set_context_version(2, 0);
    } else {
        attributes.set_context_profile(GLProfile::Core);
        attributes.set_context_version(3, 2);
    }
    attributes.set_double_buffer(true);
    attributes.set_alpha_size(8);
    attributes.set_depth_size(0);
    attributes.set_stencil_size(0);
    let requested = options.resolution.unwrap_or(if webos {
        Size::HD
    } else {
        Size::new(1280, 720)
    });
    let start_hidden = options.start_hidden();
    if let Some(mode) = &options.preload {
        eprintln!("Luma launch: preload={mode}; starting hidden until Home is launched");
    }
    let create_window = || {
        let mut builder = video.window("Luma", requested.width, requested.height);
        builder.opengl().allow_highdpi().position_centered();
        if start_hidden {
            builder.hidden();
        }
        if options.fullscreen || (webos && options.resolution.is_none()) {
            builder.fullscreen_desktop();
        } else if webos {
            builder.borderless();
        } else {
            builder.resizable();
        }
        let window = builder.build().map_err(|e| e.to_string())?;
        let context = window.gl_create_context()?;
        Ok::<_, String>((window, context))
    };
    let mut opened = None;
    let mut failures = Vec::new();
    // MSAA is the default on TV and desktop. The System setting is applied only at launch.
    let text_config = text_rendering::Configuration::new(
        state.preferences.text_rendering,
        std::env::var("LUMA_MSAA").ok().as_deref(),
        std::env::var("LUMA_EMBOLDEN").ok().as_deref(),
    );
    eprintln!(
        "Luma text rendering: {:?}, embolden {} px",
        text_config.mode, text_config.embolden
    );
    for &samples in text_config.sample_counts {
        attributes.set_multisample_buffers(u8::from(samples > 0));
        attributes.set_multisample_samples(samples);
        match create_window() {
            Ok(window) => {
                opened = Some(window);
                break;
            }
            Err(error) => failures.push(format!("{samples}x MSAA: {error}")),
        }
    }
    let (window, _context) = opened.ok_or_else(|| failures.join("; "))?;
    gl::load_with(|name| video.gl_get_proc_address(name) as *const _);
    if !webos {
        unsafe { gl::Enable(gl::MULTISAMPLE) };
    }
    let mut samples = 0;
    unsafe { gl::GetIntegerv(gl::SAMPLES, &mut samples) };
    eprintln!("Luma GL multisampling: {samples} samples");
    startup_stage("window and GL context");
    if let Err(error) = video.gl_set_swap_interval(1) {
        eprintln!("VSync: {error}");
    }
    let mut renderer =
        renderer::Renderer::new(&assets.root.join("font.ttf"), webos, text_config.embolden)?;
    startup_stage("renderer");
    // Redraw only what changed since the back buffer's frame (LUMA_PARTIAL=0 draws in full).
    let partial = (std::env::var("LUMA_PARTIAL").as_deref() != Ok("0"))
        .then(egl_damage::PartialUpdate::load)
        .flatten();
    eprintln!(
        "Luma partial redraw: {}",
        partial
            .as_ref()
            .map_or("off", egl_damage::PartialUpdate::describe)
    );
    let mut damage_tracker = damage::Tracker::default();
    // Pages to prepare while the screen is idle (text, logos, icons), after each inventory.
    let mut prewarm: Vec<state::Page> = Vec::new();
    let mut prewarm_now = false;
    let mut last_present = Instant::now();
    let verify_damage = std::env::var("LUMA_DAMAGE_VERIFY").as_deref() == Ok("1");
    // Partial frames: verified, mismatched, worst pixels, largest difference; full frames alike.
    let mut damage_report = (0usize, 0usize, 0usize, 0u8);
    let mut full_report = (0usize, 0usize, 0usize, 0u8);
    let mut redrawn_total = 0.;
    let mut profile = diagnostics::Profile::default();
    let mut presented = 0usize;
    let mut captured = None;
    let mut last_drawable = None;
    let mut events = sdl.event_pump()?;
    // Lifecycle as Home: sam sends "relaunch" (bring the running Luma to the front) instead of
    // killing and restarting it, and "close" when it wants Luma to exit. `end_registration`
    // drops a staged Home's registration (webOS 10/11) if a relaunch did not reach the front.
    type EndRegistration = Box<dyn Fn()>;
    #[cfg(not(all(feature = "webos", target_os = "linux", target_arch = "arm")))]
    let (lifecycle_event, end_registration): (Option<u32>, Option<EndRegistration>) = (None, None);
    #[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
    let (lifecycle_event, end_registration): (Option<u32>, Option<EndRegistration>) = if webos
        && options.webos_home
    {
        let subsystem = sdl.event()?;
        // SAFETY: registers one SDL user event type before any are pushed.
        let event_type = unsafe { subsystem.register_event()? };
        let pusher = move |sender: sdl2::event::EventSender| {
            move |lifecycle: platform::Lifecycle| {
                let code = match lifecycle {
                    platform::Lifecycle::Relaunch => 1,
                    platform::Lifecycle::Close => 2,
                };
                let _ = sender.push_event(Event::User {
                    timestamp: 0,
                    window_id: 0,
                    type_: event_type,
                    code,
                    data1: std::ptr::null_mut(),
                    data2: std::ptr::null_mut(),
                });
            }
        };
        // SAFETY: geteuid has no preconditions.
        let as_root = unsafe { libc::geteuid() } == 0;
        if platform::runs_as_lg_home() {
            // In place of LG's Home executable (webOS 5/6), LG's role is bound to that path,
            // so Luma registers through lifecycle v2 on its own connection.
            let push = pusher(subsystem.event_sender());
            luna::subscribe(
                Some(platform::home_id()),
                "luna://com.webos.applicationManager/registerApp",
                &serde_json::json!({"id": platform::home_id()}),
                // sam answers "registered" at once; without it sam would end Home later.
                Duration::from_secs(10),
                move |message| {
                    eprintln!("Luma lifecycle: {message}");
                    let refused = message
                        .get("returnValue")
                        .and_then(serde_json::Value::as_bool)
                        == Some(false);
                    match platform::Lifecycle::from_reply(&message) {
                        Some(lifecycle) => push(lifecycle),
                        // Registration lost (e.g. sam restarted): quit, so sam starts Home
                        // afresh.
                        None if refused => push(platform::Lifecycle::Close),
                        None => {}
                    }
                },
            )?;
            (Some(event_type), None)
        } else if !as_root {
            (None, None)
        } else if platform::home_lifecycle_disabled(
            std::path::Path::new(platform::HOME_LIFECYCLE_OFF),
            env!("CARGO_PKG_VERSION"),
        ) {
            eprintln!(
                "Luma lifecycle: {} keeps fallback active for this version; Home stays unregistered",
                platform::HOME_LIFECYCLE_OFF
            );
            (None, None)
        } else {
            // A staged Home manifest (webOS 10/11) runs Luma's own executable as root under
            // LG's app-ID based Home role, which Luma's connection cannot claim. Hold the
            // registration as that app through `luna-send -a`; sam then expects lifecycle v1.
            // This does not wait for sam: until it answers, Home is simply unregistered.
            let push = pusher(subsystem.event_sender());
            let close = pusher(subsystem.event_sender());
            match luna::subscribe_as_app(
                platform::home_id(),
                "luna://com.webos.applicationManager/registerNativeApp",
                &serde_json::json!({}),
                Duration::from_secs(10),
                move |message| {
                    eprintln!("Luma lifecycle: {message}");
                    if let Some(lifecycle) = platform::Lifecycle::from_reply(&message) {
                        push(lifecycle);
                    }
                },
                // A registration sam had accepted is gone: quit, so sam starts Home afresh.
                // Never accepted: stay, unregistered, as before.
                move |registered| {
                    if registered {
                        close(platform::Lifecycle::Close);
                    }
                },
            ) {
                Ok(subscription) => (
                    Some(event_type),
                    Some(Box::new(move || subscription.end()) as EndRegistration),
                ),
                Err(error) => {
                    eprintln!("Luma lifecycle: {error}; Home stays unregistered");
                    (None, None)
                }
            }
        }
    } else {
        (None, None)
    };
    // Whether a staged Home's relaunch reached the front; see platform::ForegroundCheck.
    let mut foreground = platform::ForegroundCheck::default();
    let mut feedback = feedback::Feedback::default();
    let mut music = music::Music::default();
    let mut launch_quiet = music::LaunchQuiet::default();
    let mut music_problem: Option<String> = None;
    let mut focused = !start_hidden;
    let mut pointer_motion = PointerMotion::default();
    let mut ambient_motion = AmbientMotion::default();
    pointer_motion.reset();
    // Whether SDL currently declines LG's screen saver (the ambient screen holds it).
    let mut holding_screen_saver = false;
    // A key that woke the ambient screen: its release is swallowed too.
    let mut wake_key: Option<sdl2::keyboard::Scancode> = None;
    let mut wake_button = false;
    let mut was_in_backgrounds = false;
    let mut press: Option<Press> = None;
    let mut back_button = BackButton::default();
    let initial_nav = view::navigation(&assets, state.preferences.language);
    let mut pill = initial_nav.items[0].x;
    let mut pill_width = initial_nav.items[0].w;
    let mut last_frame = Instant::now();
    let mut last_minute = None;
    let mut frame = 0u64;
    let mut visible = !start_hidden;
    let mut running = true;
    let mut queued_event = None;
    // SDL starts text input during video init. Keep it off until Luma's keyboard opens: on
    // webOS 4 some remote keys otherwise arrive as TEXTINPUT with invalid UTF-8, and sdl2
    // panics converting them ("Invalid TextInput string") before Luma sees the event.
    video.text_input().stop();
    let mut text_active = false;
    let mut initial_focus = options.script.is_empty();
    let mut startup_cycle_pending = state.preferences.wallpaper_cycle;
    let mut power_clock = platform::PowerClock::new(std::time::SystemTime::now(), Instant::now());
    let powered_on = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let powering_off = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    // Whether Lume is still the app in front. An overlay (a volume panel) takes the remote's
    // focus without replacing it, so the music shouldn't stop for one.
    let lume_in_front = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    // Whether Lume answers tvpower's screen saver requests with "not now" (the ambient screen
    // holds LG's screen saver away). As Home, SDL's own answers never reach tvpower.
    let screen_saver_held = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    #[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
    if options.webos_home {
        watch_power(powered_on.clone(), powering_off.clone());
        watch_foreground(lume_in_front.clone());
        watch_screen_saver(screen_saver_held.clone());
    }
    let mut woke: Option<Instant> = None;
    let mut wallpapers_scanned = false;
    let launched = Instant::now();
    // When to ask for the inventory again after a failed load (State::inventory_failed).
    let mut inventory_retry: Option<Instant> = None;
    let mut input_refresh = input_refresh::Refresh::default();
    let scripted_input = !options.script.is_empty();
    let mut scene = compose(
        &mut state,
        &assets,
        pill,
        pill_width,
        options.time.unwrap_or_else(OffsetDateTime::now_utc),
    );
    while running {
        let pass_started = Instant::now();
        if offset_checked.elapsed() >= Duration::from_secs(60) {
            offset_checked = Instant::now();
            if let Some(offset) = system_offset()
                && offset != local_offset
            {
                eprintln!("Luma clock: time offset now {offset}");
                local_offset = offset;
            }
        }
        let now = options
            .time
            .unwrap_or_else(|| OffsetDateTime::now_utc().to_offset(local_offset));
        // Redraw once per minute, or once per second while seconds are shown.
        let clock_slot = if state.preferences.show_seconds {
            now.unix_timestamp()
        } else {
            now.unix_timestamp() / 60
        };
        if last_minute != Some(clock_slot) {
            last_minute = Some(clock_slot);
            state.dirty = true;
        }
        state.tick();
        // The soft copy of the wallpaper is made as soon as the wallpaper is known, so it is
        // ready before Settings or the drawer first opens.
        if state.preferences.menu_backdrop == model::MenuBackdrop::Blurred {
            let (wallpaper, _) = assets.background(&state, &state.preferences.background);
            if state
                .blurred
                .as_ref()
                .is_none_or(|(source, _)| *source != wallpaper)
            {
                backdrop_service.request(&wallpaper);
            }
        }
        while let Some((source, result)) = backdrop_service.poll() {
            match result {
                Ok(copy) => {
                    state.blurred = Some((source, copy.to_string_lossy().into_owned()));
                    state.dirty = true;
                }
                Err(error) => eprintln!("Lume backdrop {source}: {error}"),
            }
        }
        // Opening Settings → Background imports any images waiting in the import folder.
        let in_backgrounds = state.page == state::Page::Settings && state.section == 1;
        if in_backgrounds && !was_in_backgrounds {
            wallpaper_service.refresh();
        }
        was_in_backgrounds = in_backgrounds;
        wallpaper_service.set_active(wallpaper_upload_active(&state, webos, focused, visible));
        while let Ok(event) = wallpaper_service.receiver.try_recv() {
            match event {
                wallpapers::Event::Catalog(items) => {
                    wallpapers_scanned = true;
                    state.set_wallpapers(items);
                }
                wallpapers::Event::Deleted(id, result) => state.wallpaper_deleted(id, result),
                wallpapers::Event::Session(generation, result)
                    if generation == wallpaper_service.generation()
                        && matches!(state.overlay, Some(Overlay::WallpaperUpload)) =>
                {
                    if let Err(error) = &result {
                        eprintln!("Luma wallpaper upload: {error}");
                    }
                    state.wallpaper_upload = Some(result);
                    state.dirty = true;
                }
                wallpapers::Event::Restore(restored) => {
                    state.restore_preferences(*restored);
                    if let Err(error) = save_preferences(&preferences_path, &state.preferences) {
                        eprintln!("{error}");
                        state.notify(state.preferences.language.t("savedError"));
                        state.save_retry.failed(Instant::now());
                    } else {
                        state.save_retry.saved();
                        platform.sync_splash(state.preferences.splash_background());
                        state.notify(state.preferences.language.t("settingsRestored"));
                    }
                }
                wallpapers::Event::Suggestions(page, result) => state.suggestions(page, result),
                wallpapers::Event::Spotlight(result) => state.spotlight_loaded(result),
                wallpapers::Event::SpotlightRows(available) => {
                    state.feed_available(false, available)
                }
                wallpapers::Event::Watchlist(result) => state.watchlist_loaded(result),
                wallpapers::Event::WatchlistRows(available, off) => {
                    state.feed_available(true, available);
                    state.watchlist_genres_off(off);
                }
                wallpapers::Event::SpotlightDetails(key, summary, art) => {
                    state.spotlight_details(&key, summary, art)
                }
                wallpapers::Event::MusicPlaylists(result) => state.music_playlists_loaded(result),
                wallpapers::Event::Screensavers(result) => state.screensavers_loaded(result),
                wallpapers::Event::SeerrInfo(key, info) => state.seerr_info(&key, info),
                wallpapers::Event::SeerrRequested(key, sent) => state.seerr_requested(&key, sent),
                wallpapers::Event::Tmdb(key, found) => {
                    let pending = state.nuvio_tmdb(&key, found);
                    running &= effects(
                        pending,
                        &mut state,
                        &platform,
                        &preferences_path,
                        &weather_service,
                        &wallpaper_service,
                        &webhook_service,
                        &updates,
                        &app_updates,
                    );
                }
                wallpapers::Event::SuggestionAdded(id, result) => {
                    state.suggestion_added(&id, result)
                }
                wallpapers::Event::Ended(generation)
                    if generation == wallpaper_service.generation()
                        && matches!(state.overlay, Some(Overlay::WallpaperUpload)) =>
                {
                    state.back();
                    state.notify(state.preferences.language.t("wallpaperUploadEnded"));
                }
                _ => {}
            }
        }
        tile_editor_service.set_active(
            focused && visible && matches!(state.overlay, Some(Overlay::TileEditor)),
            &state.preferences.custom_tiles,
        );
        while let Ok(event) = tile_editor_service.receiver.try_recv() {
            match event {
                // Applied even after the dialog closed: the phone was already told it saved.
                tile_editor::Event::Tiles(revision, tiles) => {
                    let pending = state.replace_tiles(tiles);
                    tile_editor_service.acknowledge(revision);
                    running &= effects(
                        pending,
                        &mut state,
                        &platform,
                        &preferences_path,
                        &weather_service,
                        &wallpaper_service,
                        &webhook_service,
                        &updates,
                        &app_updates,
                    );
                }
                tile_editor::Event::Session(generation, result)
                    if generation == tile_editor_service.generation()
                        && matches!(state.overlay, Some(Overlay::TileEditor)) =>
                {
                    if let Err(error) = &result {
                        eprintln!("Luma tile editor: {error}");
                    }
                    state.tile_editor = Some(result);
                    state.dirty = true;
                }
                tile_editor::Event::Ended(generation)
                    if generation == tile_editor_service.generation()
                        && matches!(state.overlay, Some(Overlay::TileEditor)) =>
                {
                    state.back();
                    state.notify(state.preferences.language.t("tileEditorEnded"));
                }
                _ => {}
            }
        }
        let app_manager_open =
            focused && visible && matches!(state.overlay, Some(Overlay::AppManager));
        if app_manager_open {
            let apps = state.app_manager_apps();
            if apps != app_manager_apps {
                app_manager_service.set_apps(apps.clone());
                app_manager_apps = apps;
            }
        }
        app_manager_service.set_active(app_manager_open);
        while let Ok(event) = app_manager_service.receiver.try_recv() {
            match event {
                // Applied even after the dialog closed: the page was already told it happened.
                app_manager::Event::Action(action) => {
                    let pending = state.app_manager_action(action);
                    running &= effects(
                        pending,
                        &mut state,
                        &platform,
                        &preferences_path,
                        &weather_service,
                        &wallpaper_service,
                        &webhook_service,
                        &updates,
                        &app_updates,
                    );
                }
                app_manager::Event::Session(generation, result)
                    if generation == app_manager_service.generation()
                        && matches!(state.overlay, Some(Overlay::AppManager)) =>
                {
                    if let Err(error) = &result {
                        eprintln!("Lume app manager: {error}");
                    }
                    state.app_manager = Some(result);
                    state.dirty = true;
                }
                app_manager::Event::Ended(generation)
                    if generation == app_manager_service.generation()
                        && matches!(state.overlay, Some(Overlay::AppManager)) =>
                {
                    state.back();
                    state.notify(state.preferences.language.t("appManagerEnded"));
                }
                _ => {}
            }
        }
        if let Some(notice) = state.app_manager_notice.take() {
            app_manager_service.notice(notice);
        }
        state.dirty |= assets.artwork.poll();
        if feedback.check() {
            state.ui_sounds_detail = feedback.diagnosis();
            state.dirty = true;
        }
        let unix = state::unix_now();
        match state.take_spotlight_load() {
            Some(true) => wallpaper_service.watchlist(
                state.preferences.spotlight_hidden.clone(),
                state.preferences.watchlist_genres.clone(),
            ),
            Some(false) => wallpaper_service.spotlight(state.preferences.spotlight_hidden.clone()),
            None => {}
        }
        if state.take_music_playlists() {
            wallpaper_service.music_playlists();
        }
        // Screensaver videos: read once at start and each time the quick panel opens, only
        // where a Plex token is saved (none means no library to read).
        if state.take_screensavers() && wallpaper_service.plex_ready() {
            wallpaper_service.screensavers();
        }
        for ask in state.take_seerr_asks() {
            match ask {
                state::SeerrAsk::Info(key) => wallpaper_service.seerr_info(key),
                state::SeerrAsk::Tmdb(key) => wallpaper_service.tmdb(key),
                state::SeerrAsk::Retry(key, requests) => {
                    wallpaper_service.seerr_retry(key, requests)
                }
                state::SeerrAsk::Request(key, show, tmdb, seasons) => {
                    wallpaper_service.seerr_request(key, show, tmdb, seasons)
                }
            }
        }
        for (key, art_path, need_summary) in state.take_spotlight_details() {
            wallpaper_service.spotlight_details(key, art_path, need_summary);
        }
        let plex_ready = wallpaper_service.plex_ready();
        if state.plex_ready != plex_ready {
            state.plex_ready = plex_ready;
            state.dirty = true;
            // A token just saved from the phone: an open Spotlight loads at once.
            if plex_ready && state.spotlight_open {
                for effect in state.reselect_feed() {
                    match effect {
                        Effect::LoadSpotlight => {
                            wallpaper_service.spotlight(state.preferences.spotlight_hidden.clone())
                        }
                        Effect::LoadWatchlist => wallpaper_service.watchlist(
                            state.preferences.spotlight_hidden.clone(),
                            state.preferences.watchlist_genres.clone(),
                        ),
                        _ => {}
                    }
                }
            }
        }
        let ready = wallpaper_service.unsplash_ready();
        if state.unsplash_ready != ready {
            state.unsplash_ready = ready;
            state.dirty = true;
        }
        // Collections are only known once the gallery has been scanned.
        if wallpapers_scanned {
            state.refresh_collection(now);
            if focused && visible {
                let pending = state.remind_holiday(now);
                running &= effects(
                    pending,
                    &mut state,
                    &platform,
                    &preferences_path,
                    &weather_service,
                    &wallpaper_service,
                    &webhook_service,
                    &updates,
                    &app_updates,
                );
            }
        }
        let startup_cycle = wallpaper_cycle::startup_due(
            state.preferences.wallpaper_cycle,
            startup_cycle_pending,
            wallpapers_scanned,
            launched.elapsed(),
        );
        if focused
            && visible
            && state.overlay.is_none()
            && state.moving.is_none()
            && state.deleting_wallpaper.is_none()
            && !state.transitioning()
            && (startup_cycle
                || (wallpapers_scanned && state.collection_due())
                || state.day_night_due(now)
                || wallpaper_cycle::due(
                    state.preferences.wallpaper_cycle,
                    state.preferences.cycle_interval,
                    state.preferences.wallpaper_changed,
                    unix,
                ))
        {
            let cycled = state.cycle_wallpaper_at(now);
            if startup_cycle {
                startup_cycle_pending = false;
            }
            if cycled && let Err(error) = save_preferences(&preferences_path, &state.preferences) {
                eprintln!("{error}");
            }
        }
        while let Ok(response) = updates.receiver.try_recv() {
            state.install_response(response);
        }
        let mut app_updated = false;
        while let Ok(response) = app_updates.receiver.try_recv() {
            app_updated |= state.app_update_response(response);
        }
        // Read the inventory again so every view agrees on the new version (a preview's
        // pretend inventory would only bring the old one back).
        if app_updated && options.test_app_updates.is_none() {
            effects(
                vec![Effect::Refresh],
                &mut state,
                &platform,
                &preferences_path,
                &weather_service,
                &wallpaper_service,
                &webhook_service,
                &updates,
                &app_updates,
            );
        }
        if state.app_update_check_due(Instant::now()) {
            state.app_updates.start_check();
            app_updates.request(app_updates::Request::Check);
        }
        if std::mem::take(&mut state.reset_icon_cache) {
            assets.artwork.reset_icon_cache();
            assets.artwork.prefetch(
                state
                    .inventory
                    .apps
                    .iter()
                    .filter(|app| crate::branding::for_key(&app.brand).is_none())
                    .filter_map(|app| app.icon.clone()),
            );
        }
        while let Ok(response) = platform.receiver.try_recv() {
            match response {
                Response::Inventory(Ok((mut inventory, warning))) => {
                    if warning.is_none() {
                        input_refresh.superseded(Instant::now());
                    }
                    prewarm = vec![state::Page::Settings, state::Page::Apps];
                    if std::mem::take(&mut state.reload_artwork) {
                        assets.artwork.reset();
                    } else {
                        assets.artwork.refresh();
                    }
                    scroll_preview::append(
                        &mut inventory,
                        options.test_extra_apps,
                        state.preferences.language,
                    );
                    if options.test_app_updates.is_some() {
                        app_updates::preview_apps(&mut inventory);
                    }
                    let complete = warning.is_none();
                    state.set_inventory(inventory, warning);
                    if complete {
                        let installed: Vec<&str> = state
                            .inventory
                            .apps
                            .iter()
                            .map(|app| app.id.as_str())
                            .collect();
                        app_artwork::prune_disk_cache(&installed);
                    }
                    // Decode every installed icon now, on the artwork worker, rather than when
                    // the Apps page first shows it: a long-running Home then opens Apps ready.
                    assets.artwork.prefetch(
                        state
                            .inventory
                            .apps
                            .iter()
                            .filter(|app| crate::branding::for_key(&app.brand).is_none())
                            .filter_map(|app| app.icon.clone()),
                    );
                    // The wallpaper-first Home starts in the header, with the favourites lowered.
                    if initial_focus
                        && state.focus == Target::Nav(0)
                        && state.page == state::Page::Home
                        && !state.preferences.landing_layout
                    {
                        state.focus = state.first_content();
                    }
                    initial_focus = false;
                }
                Response::Inventory(Err(error)) => {
                    if let Some(delay) = state.inventory_failed(error) {
                        eprintln!(
                            "Luma TV inventory: retry {} in {} s",
                            state.inventory_failures,
                            delay.as_secs()
                        );
                        inventory_retry = Some(Instant::now() + delay);
                    } else if initial_focus {
                        state.focus = state.first_content();
                        initial_focus = false;
                    }
                }
                Response::Inputs(result) => {
                    if let Err(error) = input_refresh.completed(Instant::now(), result) {
                        eprintln!("Luma HDMI refresh: {error}");
                    }
                }
                Response::Launched {
                    id,
                    result,
                    restart,
                } => {
                    state.launching = false;
                    match result {
                        Err(error) => {
                            eprintln!("{error}");
                            state.notify(state.preferences.language.t(if restart {
                                "appRestartError"
                            } else {
                                "appOpenError"
                            }));
                        }
                        Ok(()) => {
                            launch_quiet.opened(Instant::now());
                            state.notice = None;
                            state.dirty = true;
                            let pending = state.record_app_launch(&id);
                            running &= effects(
                                pending,
                                &mut state,
                                &platform,
                                &preferences_path,
                                &weather_service,
                                &wallpaper_service,
                                &webhook_service,
                                &updates,
                                &app_updates,
                            );
                        }
                    }
                }
                Response::Uninstalled { id, result } => {
                    let pending = state.uninstall_response(id, result);
                    running &= effects(
                        pending,
                        &mut state,
                        &platform,
                        &preferences_path,
                        &weather_service,
                        &wallpaper_service,
                        &webhook_service,
                        &updates,
                        &app_updates,
                    );
                }
                Response::Recent {
                    generation,
                    command,
                    result,
                } => {
                    let preview = !webos
                        && state.recents_open()
                        && generation == state.recents.generation
                        && result.is_ok()
                        && matches!(command, recents::Command::Launch(_));
                    let launched = match (&command, &result) {
                        (recents::Command::Launch(id), Ok(_)) if webos => Some(id.clone()),
                        _ => None,
                    };
                    let mut pending = state.recent_response(generation, command, result);
                    if let Some(id) = launched {
                        pending.extend(state.record_app_launch(&id));
                    }
                    if preview {
                        state.notify(state.preferences.language.t("recentDesktop"));
                    }
                    running &= effects(
                        pending,
                        &mut state,
                        &platform,
                        &preferences_path,
                        &weather_service,
                        &wallpaper_service,
                        &webhook_service,
                        &updates,
                        &app_updates,
                    );
                }
            }
        }
        while let Ok(webhook::Response::Done { title, result }) =
            webhook_service.receiver.try_recv()
        {
            let key = match result {
                Ok(()) => "tileSent",
                Err(error) => {
                    eprintln!("Luma webhook {title}: {error}");
                    "tileFailed"
                }
            };
            state.notify(state.preferences.language.format(key, &[("tile", &title)]));
        }
        weather_tick(&mut state, &weather_service, visible);
        // Standby suspends the TV: the wall clock moves on while Instant (CLOCK_MONOTONIC)
        // does not. A jump means the TV just came back on; Luma restarts never count.
        if powering_off.swap(false, std::sync::atomic::Ordering::Relaxed) {
            // Set the ambient screen up while the panel goes dark, so it is what comes back.
            // Also behind an app: the TV often wakes to Home, and a hidden Luma would show
            // Home first. A wake into the app drops it again (power_on_missed).
            let armed = state.arm_power_on_ambient();
            eprintln!(
                "Luma power: turning off (ambient ready: {armed}, Luma in front: {})",
                visible && focused
            );
        }
        let woke_now = power_clock.check(std::time::SystemTime::now(), Instant::now())
            | powered_on.swap(false, std::sync::atomic::Ordering::Relaxed);
        if woke_now {
            eprintln!("Luma power: back from standby");
            woke = Some(Instant::now());
        }
        if let Some(since) = woke {
            if visible && focused {
                state.powered_on();
                woke = None;
            } else if since.elapsed() > Duration::from_secs(15) {
                // The TV came back to an app or input: leave Luma as it was, without the
                // ambient screen set up at power off.
                state.power_on_missed();
                woke = None;
            }
        }
        state.ambient_tick(visible && focused);
        let hold = state.ambient_holds_screen_saver();
        if hold != holding_screen_saver {
            // SDL-webOS answers tvpower's screen saver requests from this: disabled keeps
            // LG's screen saver away while the ambient screen stands in for it.
            if hold {
                video.disable_screen_saver();
            } else {
                video.enable_screen_saver();
            }
            screen_saver_held.store(hold, std::sync::atomic::Ordering::Relaxed);
            holding_screen_saver = hold;
        }
        if std::mem::take(&mut state.update_check_requested) {
            if let Some(version) = &options.test_update_version {
                state.update_response(Ok(
                    (version != env!("CARGO_PKG_VERSION")).then(|| version.clone())
                ));
            } else {
                update_service.check();
            }
        }
        for result in update_service.receiver.try_iter() {
            state.update_response(result);
        }
        // Rebuild hit regions before input whenever inventory/layout changed.
        if state.dirty {
            scene = compose(&mut state, &assets, pill, pill_width, now);
        }
        for event in queued_event
            .take()
            .into_iter()
            .chain(std::iter::from_fn(|| sdl_events::poll(&mut events, webos)))
        {
            // Window-entry pointer events can arrive after a slow first upload.
            // Bounded scripted captures own input until their final frame; only
            // their explicitly injected SDL clicks may alter pointer focus.
            let script_owns_input = scripted_input
                && (options.frames.is_some()
                    || options.profile_frames.is_some()
                    || !options.script.is_empty());
            let external_input = match &event {
                Event::MouseButtonDown { which, .. } | Event::MouseButtonUp { which, .. } => {
                    *which != SCRIPT_POINTER
                }
                Event::MouseMotion { .. }
                | Event::MouseWheel { .. }
                | Event::KeyDown { .. }
                | Event::KeyUp { .. }
                | Event::TextEditing { .. }
                | Event::TextInput { .. } => true,
                _ => false,
            };
            if script_owns_input && external_input {
                continue;
            }
            // Any input resets the ambient screen's timer; the input that wakes it does
            // nothing else, release included (a pointer move only shows the pointer again).
            match &event {
                Event::KeyUp { scancode, .. } if wake_key.is_some() && *scancode == wake_key => {
                    wake_key = None;
                    continue;
                }
                Event::KeyDown {
                    scancode, repeat, ..
                } => {
                    if state.note_input() {
                        wake_key = *scancode;
                        continue;
                    }
                    if *repeat && wake_key.is_some() && *scancode == wake_key {
                        continue;
                    }
                    // A second press mid-wake finishes it and acts at once.
                    state.finish_wake();
                }
                Event::MouseButtonUp { .. } if external_input && wake_button => {
                    wake_button = false;
                    continue;
                }
                Event::MouseButtonDown { .. } if external_input && state.note_input() => {
                    wake_button = true;
                    continue;
                }
                Event::MouseWheel { .. } if external_input && state.note_input() => continue,
                Event::MouseButtonDown { .. } | Event::MouseWheel { .. } if external_input => {
                    state.finish_wake();
                }
                Event::MouseMotion { xrel, yrel, .. } if external_input => {
                    // A resting or bumped Magic Remote sends tiny or zero moves; they must not
                    // end ambient or keep resetting its timer (B129).
                    if ambient_motion.real_move(&state, *xrel, *yrel, Instant::now()) {
                        state.note_input();
                    } else if state.ambient.is_some() {
                        // Jitter under the ambient screen moves nothing behind it either.
                        continue;
                    }
                }
                Event::TextInput { .. } if external_input => {
                    state.note_input();
                }
                _ => {}
            }
            // Remote keys and pointer clicks only reach the focused surface.
            if matches!(
                event,
                Event::KeyDown { .. } | Event::KeyUp { .. } | Event::MouseButtonDown { .. }
            ) {
                focused = true;
                foreground.confirmed();
            }
            // As Home, these go to /tmp/luma-home.log and show whether a relaunch reached the
            // compositor.
            if options.webos_home
                && let Event::Window { win_event, .. } = &event
                && matches!(
                    win_event,
                    WindowEvent::Shown
                        | WindowEvent::Hidden
                        | WindowEvent::Minimized
                        | WindowEvent::Restored
                        | WindowEvent::FocusGained
                        | WindowEvent::FocusLost
                )
            {
                eprintln!("Luma window: {win_event:?}");
            }
            let mut pending = vec![];
            let before_input = Route::capture(&state);
            let mut cue = None;
            match event {
                Event::Quit { .. } => running = false,
                Event::User { type_, code, .. } if Some(type_) == lifecycle_event => {
                    if code == 1 {
                        press = None;
                        back_button.cancel();
                        pending = state.return_home();
                        // Home again (the Home key, or back from an app): idle time starts
                        // over (B196).
                        state.came_back();
                        check_clock(&mut state);
                        pointer_motion.reset();
                        // A staged Home must come forward itself. If it does not, its
                        // registration would leave the Home key dead: check below.
                        if end_registration.is_some() {
                            foreground.relaunched(Instant::now(), focused && visible);
                        }
                        // SAFETY: the window outlives the event loop.
                        unsafe {
                            sdl2::sys::SDL_RestoreWindow(window.raw());
                            sdl2::sys::SDL_ShowWindow(window.raw());
                            sdl2::sys::SDL_RaiseWindow(window.raw());
                        }
                        visible = true;
                        state.dirty = true;
                        pending.push(Effect::Refresh);
                    } else if code == 2 {
                        running = false;
                    }
                }
                Event::Window {
                    window_id,
                    win_event,
                    ..
                } if window_id == window.id() => match win_event {
                    WindowEvent::Hidden | WindowEvent::Minimized => {
                        if state.save_retry.take_leaving() {
                            retry_save(&mut state, &platform, &preferences_path, "behind an app");
                        }
                        if matches!(
                            state.overlay,
                            Some(
                                Overlay::WallpaperUpload
                                    | Overlay::TileEditor
                                    | Overlay::AppManager
                            )
                        ) {
                            state.back();
                        }
                        wallpaper_service.set_active(false);
                        tile_editor_service.set_active(false, &[]);
                        app_manager_service.set_active(false);
                        visible = false;
                        focused = false;
                        pointer_motion.reset();
                        press = None;
                        back_button.cancel();
                        if matches!(state.overlay, Some(Overlay::SystemKeyboard)) {
                            pending = state.finish_text_input();
                        }
                        profile.pause();
                    }
                    WindowEvent::Leave => {
                        state.hover = None;
                        state.dirty = true;
                    }
                    WindowEvent::FocusLost => {
                        if webos {
                            if matches!(
                                state.overlay,
                                Some(
                                    Overlay::WallpaperUpload
                                        | Overlay::TileEditor
                                        | Overlay::AppManager
                                )
                            ) {
                                state.back();
                            }
                            wallpaper_service.set_active(false);
                            tile_editor_service.set_active(false, &[]);
                            app_manager_service.set_active(false);
                        }
                        focused = false;
                        pointer_motion.reset();
                        press = None;
                        back_button.cancel();
                    }
                    WindowEvent::Shown | WindowEvent::Restored | WindowEvent::FocusGained => {
                        visible = true;
                        // Shown and Restored can come from SDL itself; only focus confirms.
                        if matches!(win_event, WindowEvent::FocusGained) {
                            // In front again after another app or screen: idle time starts
                            // over, so ambient waits its full delay (B196).
                            if !focused {
                                state.came_back();
                                check_clock(&mut state);
                            }
                            focused = true;
                            foreground.confirmed();
                        }
                        state.dirty = true;
                        if webos {
                            pending.push(Effect::Refresh);
                        }
                    }
                    WindowEvent::Resized(..)
                    | WindowEvent::SizeChanged(..)
                    | WindowEvent::Exposed => state.dirty = true,
                    _ => {}
                },
                Event::TextInput { text, .. } => state.text(&text),
                Event::TextEditing {
                    text,
                    start,
                    length,
                    ..
                } if text.is_empty() && matches!(state.overlay, Some(Overlay::SystemKeyboard)) => {
                    state.delete_surrounding_text(start, length);
                }
                Event::KeyDown {
                    keycode: Some(key),
                    repeat,
                    ..
                } => {
                    let native_hold = webos && i32::from(key) == sdl_events::WEBOS_EXIT_KEYCODE;
                    if !is_back(key, webos) && !native_hold {
                        back_button.cancel();
                    }
                    match key {
                        _ if webos
                            && options.webos_home
                            && i32::from(key) == sdl_events::WEBOS_HOME_KEYCODE =>
                        {
                            if !repeat {
                                eprintln!("Luma Home key: returning to Home tab");
                                press = None;
                                back_button.cancel();
                                pending = state.return_home();
                                pointer_motion.reset();
                                cue = Some(Cue::Back);
                            }
                        }
                        _ if native_hold => {
                            if !repeat && back_button.native_hold(Instant::now()) {
                                press = None;
                                pending = state.back_recents();
                                cue = Some(Cue::Select);
                            }
                        }
                        key if is_back(key, webos) => {
                            if !repeat {
                                press = None;
                                pending = back_button.key_down(&mut state, key, Instant::now());
                                cue = Some(Cue::Back);
                            }
                        }
                        Keycode::Up if !repeat || !state.recents_open() => {
                            pending = state.direction(Direction::Up, &scene.controls);
                            cue = Some(Cue::Navigate);
                        }
                        Keycode::Down => {
                            pending = state.direction(Direction::Down, &scene.controls);
                            cue = Some(Cue::Navigate);
                        }
                        Keycode::Left => {
                            pending = state.direction(Direction::Left, &scene.controls);
                            cue = Some(Cue::Navigate);
                        }
                        Keycode::Right => {
                            pending = state.direction(Direction::Right, &scene.controls);
                            cue = Some(Cue::Navigate);
                        }
                        Keycode::Return | Keycode::KpEnter
                            if matches!(state.overlay, Some(Overlay::SystemKeyboard)) =>
                        {
                            press = None;
                            pending = state.finish_text_input();
                            cue = Some(Cue::Select);
                        }
                        Keycode::Return | Keycode::KpEnter if !repeat => {
                            // Magic Remote may emit Return alongside the wheel
                            // click; do not replace an in-flight pointer press.
                            // If a pointer hold already opened options and mouse-up
                            // was lost, drop it so D-pad OK is not stuck.
                            if press.as_ref().is_some_and(|p| p.pointer && p.held) {
                                press = None;
                            }
                            if !press.as_ref().is_some_and(|p| p.pointer) {
                                press = Some(Press {
                                    target: state.focus.clone(),
                                    start: Instant::now(),
                                    held: false,
                                    pointer: false,
                                    pointer_gap: None,
                                });
                            }
                        }
                        Keycode::Backspace if state.text_input_active() => state.delete(),
                        Keycode::Backspace if !repeat => {
                            press = None;
                            pending = state.back();
                            cue = Some(Cue::Back);
                        }
                        Keycode::Clear
                            if matches!(state.overlay, Some(Overlay::SystemKeyboard)) =>
                        {
                            let length = state.editing_text().len() as i32;
                            state.delete_surrounding_text(-length, length);
                        }
                        Keycode::M | Keycode::Menu if !repeat && state.overlay.is_none() => {
                            press = None;
                            state.options();
                            cue = Some(Cue::Select);
                        }
                        Keycode::F5 if !repeat => pending.push(Effect::Reload),
                        _ => {}
                    }
                }
                Event::KeyUp {
                    keycode: Some(key), ..
                } if webos && i32::from(key) == sdl_events::WEBOS_EXIT_KEYCODE => {
                    back_button.cancel();
                }
                Event::KeyUp {
                    keycode: Some(key), ..
                } if is_back(key, webos) => {
                    if let Some(long) = back_button.release(key, Instant::now()) {
                        pending = if long {
                            state.back_recents()
                        } else {
                            state.back()
                        };
                        cue = Some(if long { Cue::Select } else { Cue::Back });
                    }
                }
                Event::KeyUp {
                    keycode: Some(Keycode::Return | Keycode::KpEnter),
                    ..
                } => {
                    // Only consume a keyboard press; never steal a pointer click.
                    if let Some(held) = Press::release(&mut press, false)
                        && !held.held
                        && held.target == state.focus
                    {
                        pending = state.activate();
                        cue = Some(Cue::Select);
                    }
                }
                Event::MouseMotion {
                    x, y, xrel, yrel, ..
                } if state.moving.is_none()
                    && !matches!(state.overlay, Some(Overlay::SystemKeyboard))
                    && pointer_motion_active(&state, xrel, yrel)
                    && (!webos
                        || (focused
                            && visible
                            && pointer_motion.accept(&state, x, y, xrel, yrel))) =>
                {
                    let hovered = hit(&scene.controls, &window, x, y, &state);
                    if let Some(target) = hovered.clone() {
                        state.pointer_focus(target);
                    }
                    if state.hover != hovered {
                        state.hover = hovered.clone();
                        state.dirty = true;
                    }
                    // Brief jitter gaps survive; other targets and sustained departures do not.
                    if press
                        .as_mut()
                        .is_some_and(|p| !p.pointer_motion(hovered.as_ref(), Instant::now()))
                    {
                        press = None;
                    }
                }
                Event::MouseButtonDown {
                    mouse_btn, x, y, ..
                } => {
                    back_button.cancel();
                    if let Some(target) = hit(&scene.controls, &window, x, y, &state)
                        && state.moving.is_none()
                    {
                        if matches!(state.overlay, Some(Overlay::SystemKeyboard)) {
                            pending = state.finish_text_input();
                        }
                        // Pointer-down must not normalize scroll and move the clicked control.
                        state.pointer_focus(target);
                        if mouse_btn == MouseButton::Right {
                            state.options();
                            press = None;
                        } else if mouse_btn == MouseButton::Left {
                            press = Some(Press {
                                target: state.focus.clone(),
                                start: Instant::now(),
                                held: false,
                                pointer: true,
                                pointer_gap: None,
                            });
                        }
                    } else if mouse_btn == MouseButton::Left {
                        press = None;
                    }
                }
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    if press.as_ref().is_some_and(|p| p.pointer) {
                        if let Some(held) = Press::release(&mut press, true)
                            && !held.held
                            && !held.gap_expired(Instant::now())
                            && hit(&scene.controls, &window, x, y, &state).as_ref()
                                == Some(&held.target)
                        {
                            pending = state.activate();
                            cue = Some(Cue::Select);
                        }
                    } else if press.is_none()
                        && scene.modal.is_some_and(|rect| {
                            pointer_position(&window, x, y)
                                .is_some_and(|(x, y)| !rect.contains(x, y))
                        })
                    {
                        pending = state.back();
                        cue = Some(Cue::Back);
                    }
                }
                Event::MouseWheel { x, y, .. } if state.recents_open() => {
                    press = None;
                    let delta = if x != 0 { x } else { -y };
                    if delta != 0 {
                        pending = state.recent_direction(if delta > 0 {
                            Direction::Right
                        } else {
                            Direction::Left
                        });
                        cue = Some(Cue::Navigate);
                    }
                    state.pointer = false;
                    state.dirty = true;
                }
                Event::MouseWheel {
                    x,
                    y,
                    mouse_x,
                    mouse_y,
                    ..
                } if state.overlay.is_none() => {
                    if state.wheel_scroll(
                        &scene.controls,
                        pointer_position(&window, mouse_x, mouse_y),
                        x,
                        y,
                    ) {
                        press = None;
                    }
                }
                _ => {}
            }
            feedback.sync(state.preferences.ui_sounds, focused && visible);
            if !state.preferences.ui_sounds && state.ui_sounds_unavailable {
                state.ui_sounds_unavailable = false;
            }
            if state.preferences.ui_sounds
                && focused
                && visible
                && !scripted_input
                && let Some(cue) = before_input.cue(cue, &state, !pending.is_empty())
            {
                feedback.play(
                    &sdl,
                    cue,
                    state.preferences.ui_sound_level,
                    state.preferences.ui_sound_output.as_deref(),
                );
                if state.ui_sound_outputs.is_empty() {
                    state.ui_sound_outputs = feedback::Feedback::outputs(&sdl);
                    state.dirty = true;
                }
                if state.ui_sounds_unavailable != feedback.failed {
                    state.ui_sounds_unavailable = feedback.failed;
                    state.dirty = true;
                }
            }
            running &= effects(
                pending,
                &mut state,
                &platform,
                &preferences_path,
                &weather_service,
                &wallpaper_service,
                &webhook_service,
                &updates,
                &app_updates,
            );
            wallpaper_service
                .set_active(running && wallpaper_upload_active(&state, webos, focused, visible));
            tile_editor_service.set_active(
                running && focused && visible && matches!(state.overlay, Some(Overlay::TileEditor)),
                &state.preferences.custom_tiles,
            );
            app_manager_service.set_active(
                running && focused && visible && matches!(state.overlay, Some(Overlay::AppManager)),
            );
            if press
                .as_ref()
                .is_some_and(|p| !p.held && p.target != state.focus)
            {
                press = None;
            }
            let pressed = press.as_ref().filter(|p| !p.held).map(|p| p.target.clone());
            if state.pressed != pressed {
                state.pressed = pressed;
                state.dirty = true;
            }
            // SDL may deliver several navigation events in a single poll.
            if state.dirty {
                scene = compose(&mut state, &assets, pill, pill_width, now);
            }
        }
        // Music, every frame: skips, fades and what plays now.
        match state.music_request.take() {
            Some(true) => music.skip(),
            Some(false) => music.back(),
            None => {}
        }
        let in_front =
            visible && (focused || lume_in_front.load(std::sync::atomic::Ordering::Relaxed));
        let opening = state.launching || launch_quiet.holds(in_front, Instant::now());
        music.sync(
            &sdl,
            preferences_path
                .parent()
                .unwrap_or(std::path::Path::new(".")),
            state.preferences.music,
            &state.preferences.music_source,
            in_front && !opening && state.music_audible(),
            state.preferences.music_level,
        );
        // What plays now, for the controls (redrawn as the seconds tick).
        let now_playing = if state.preferences.music {
            music.now_playing()
        } else {
            None
        };
        if now_playing != state.music {
            state.music = now_playing;
            state.dirty = true;
        }
        let problem = music.problem();
        if state.preferences.music
            && problem != music_problem
            && let Some(problem) = &problem
        {
            state.notify(format!("♪ {problem}"));
        }
        music_problem = problem;
        if back_button.held(Instant::now()) {
            press = None;
            let pending = state.back_recents();
            if state.preferences.ui_sounds && focused && visible && !scripted_input {
                feedback.play(
                    &sdl,
                    Cue::Select,
                    state.preferences.ui_sound_level,
                    state.preferences.ui_sound_output.as_deref(),
                );
            }
            running &= effects(
                pending,
                &mut state,
                &platform,
                &preferences_path,
                &weather_service,
                &wallpaper_service,
                &webhook_service,
                &updates,
                &app_updates,
            );
        }
        let press_now = Instant::now();
        if press.as_ref().is_some_and(|p| p.gap_expired(press_now)) {
            press = None;
            state.pressed = None;
            state.dirty = true;
        }
        if let Some(held) = &mut press
            && held.hold_ready(press_now)
        {
            held.held = true;
            state.pressed = None;
            let before_hold = Route::capture(&state);
            state.hold();
            if state.preferences.ui_sounds
                && focused
                && visible
                && !scripted_input
                && before_hold
                    .cue(Some(Cue::Navigate), &state, false)
                    .is_some()
            {
                feedback.play(
                    &sdl,
                    Cue::Select,
                    state.preferences.ui_sound_level,
                    state.preferences.ui_sound_output.as_deref(),
                );
            }
        }
        if !state.loading
            && frame.is_multiple_of(3)
            && !options.script.front().is_some_and(|action| {
                (action == "await-search" && state.weather.searching)
                    || (action == "await-weather" && state.weather.fetching())
                    || (action == "await-recents" && state.recents.pending.is_some())
                    || (action == "await-upload"
                        && matches!(state.overlay, Some(Overlay::WallpaperUpload))
                        && state.wallpaper_upload.is_none())
                    || (action == "await-tile-editor"
                        && matches!(state.overlay, Some(Overlay::TileEditor))
                        && state.tile_editor.is_none())
                    || (action == "await-app-manager"
                        && matches!(state.overlay, Some(Overlay::AppManager))
                        && state.app_manager.is_none())
                    || (action == "await-app-updates" && state.app_updates.waiting())
            })
            && let Some(action) = options.script.pop_front()
        {
            if let Some(position) = action.strip_prefix("click:") {
                scripted_click(&sdl, &window, position)?;
            } else if action == "prewarm" {
                prewarm_now = true;
            } else {
                let pending = script(&action, &mut state, &scene.controls)?;
                running &= effects(
                    pending,
                    &mut state,
                    &platform,
                    &preferences_path,
                    &weather_service,
                    &wallpaper_service,
                    &webhook_service,
                    &updates,
                    &app_updates,
                );
            }
        }
        wallpaper_service
            .set_active(running && wallpaper_upload_active(&state, webos, focused, visible));
        tile_editor_service.set_active(
            running && focused && visible && matches!(state.overlay, Some(Overlay::TileEditor)),
            &state.preferences.custom_tiles,
        );
        app_manager_service.set_active(
            running && focused && visible && matches!(state.overlay, Some(Overlay::AppManager)),
        );
        // state.loading stays set meanwhile, so focus/relaunch refreshes do not add requests.
        if inventory_retry.is_some_and(|at| Instant::now() >= at) {
            inventory_retry = None;
            platform.send(Request::Refresh);
        }
        // Process queued pointer-down/up events first: keep their displayed hit targets
        // stable until release, even if an input reply arrived in the same event-loop turn.
        let inputs_active =
            input_refresh_active(&state, webos, focused, visible) && press.is_none();
        if let Some(inputs) = input_refresh.take_pending(inputs_active) {
            state.set_inputs(inputs);
        }
        if input_refresh.due(Instant::now(), inputs_active, state.idle()) {
            platform.send(Request::RefreshInputs);
        }
        weather_tick(&mut state, &weather_service, visible);
        // SDL-webOS disables text input when its own panel is dismissed, even
        // if it did not forward a Back/Return key to the application.
        if text_active
            && matches!(state.overlay, Some(Overlay::SystemKeyboard))
            && !video.text_input().is_active()
        {
            press = None;
            let pending = state.finish_text_input();
            running &= effects(
                pending,
                &mut state,
                &platform,
                &preferences_path,
                &weather_service,
                &wallpaper_service,
                &webhook_service,
                &updates,
                &app_updates,
            );
        }
        let keyboard = state.text_input_active();
        if keyboard != text_active {
            if keyboard {
                video.text_input().start();
            } else {
                video.text_input().stop();
            }
            text_active = keyboard;
        }
        let dt = last_frame.elapsed().as_secs_f32().min(0.1);
        last_frame = Instant::now();
        let navigation = view::navigation(&assets, state.preferences.language);
        let target = navigation.items[state.page_index()].x;
        let target_width = navigation.items[state.page_index()].w;
        if state.preferences.reduced_motion
            || ((pill - target).abs() < 0.2 && (pill_width - target_width).abs() < 0.2)
        {
            pill = target;
            pill_width = target_width;
        } else {
            pill += (target - pill) * (1. - (-20. * dt).exp());
            pill_width += (target_width - pill_width) * (1. - (-20. * dt).exp());
            state.dirty = true;
        }
        let final_frame = options.frames.is_some_and(|limit| frame + 1 >= limit)
            || (visible
                && options
                    .profile_frames
                    .is_some_and(|limit| presented + 1 >= limit));
        if ((state.dirty || options.profile_frames.is_some()) && visible) || final_frame {
            let compose_started = Instant::now();
            scene = compose(&mut state, &assets, pill, pill_width, now);
            let compose_ms = compose_started.elapsed().as_secs_f64() * 1000.;
            let (width, height) = window.drawable_size();
            if width > 0 && height > 0 {
                if final_frame && let Some(path) = &options.screenshot {
                    captured = Some(renderer.capture(
                        &scene.draw,
                        path,
                        options.capture_size.unwrap_or(Size::HD),
                    )?);
                }
                let damage = partial.as_ref().and_then(|partial| {
                    if last_drawable != Some(Size::new(width, height)) {
                        damage_tracker.reset();
                    }
                    damage_tracker.push(&scene.draw);
                    // A capture drew this frame already; keep its window frame whole.
                    if captured.is_some() && final_frame {
                        return None;
                    }
                    let damage = damage_tracker
                        .damage(partial.buffer_age())
                        .map(|rect| renderer::Renderer::damage_pixels(rect, width, height));
                    if let Some(pixels) = damage {
                        partial.set_damage(pixels);
                    }
                    damage
                });
                renderer.render(&scene.draw, width, height, damage);
                redrawn_total += renderer.stats().redrawn_fraction;
                if verify_damage {
                    // Full frames give the baseline difference of the two drawing paths.
                    let report = if damage.is_some() {
                        &mut damage_report
                    } else {
                        &mut full_report
                    };
                    let save = (damage.is_some() && report.1 == 0)
                        .then(|| std::path::Path::new("/tmp/luma-damage-check"));
                    let (differing, largest) =
                        renderer.verify_window(&scene.draw, width, height, save);
                    report.0 += 1;
                    if differing > 0 {
                        report.1 += 1;
                        if damage.is_some() {
                            eprintln!(
                                "Luma damage check: frame {presented}: {differing} pixels differ (max {largest})"
                            );
                        }
                    }
                    report.2 = report.2.max(differing);
                    report.3 = report.3.max(largest);
                }
                let swap_started = Instant::now();
                window.gl_swap_window();
                let swap_ms = swap_started.elapsed().as_secs_f64() * 1000.;
                if presented == 0 {
                    startup_stage("first frame");
                    if webos {
                        let stats = renderer.stats();
                        eprintln!(
                            "Luma vector text: {} glyphs, {} text runs, {} KiB glyph geometry, {} KiB GPU text",
                            stats.cached_glyphs,
                            stats.cached_text_runs,
                            stats.glyph_geometry_bytes / 1024,
                            stats.text_geometry_bytes / 1024,
                        );
                    }
                }
                presented += 1;
                last_present = Instant::now();
                if options.profile_frames.is_some() {
                    profile.record(
                        Instant::now(),
                        renderer.stats().cpu_submission_ms,
                        final_frame && options.screenshot.is_some(),
                        diagnostics::Frame {
                            interval_ms: 0.,
                            compose_ms,
                            render_ms: renderer.stats().cpu_submission_ms,
                            swap_ms,
                            redrawn: renderer.stats().redrawn_fraction,
                            glyph_ms: renderer.stats().glyph_ms,
                            vector_ms: renderer.stats().vector_load_ms,
                            image_ms: renderer.stats().image_load_ms,
                        },
                    );
                }
                let drawable = Size::new(width, height);
                if last_drawable != Some(drawable) {
                    if options.diagnostics.is_some() || options.resolution.is_some() {
                        eprintln!(
                            "Luma drawable: {}x{}, density {:.3}x, 4K buffer: {}",
                            width,
                            height,
                            drawable.scale(),
                            drawable.is_4k()
                        );
                    }
                    last_drawable = Some(drawable);
                }
            }
            state.dirty = false;
        }
        frame += 1;
        if final_frame {
            running = false;
        }
        if foreground.failed(Instant::now())
            && let Some(end_registration) = &end_registration
        {
            // Fall back to the restart sam does for an unregistered Home: remember that and
            // end the registration, which quits Luma so sam starts it afresh.
            eprintln!(
                "Luma lifecycle: a relaunch did not bring Luma to the front; creating {}",
                platform::HOME_LIFECYCLE_OFF
            );
            if let Err(error) = platform::disable_home_lifecycle(
                std::path::Path::new(platform::HOME_LIFECYCLE_OFF),
                env!("CARGO_PKG_VERSION"),
            ) {
                eprintln!("Luma lifecycle: {error}");
            }
            end_registration();
        }
        // Prepare other pages one at a time once the screen has been still for a while, so
        // their first appearance does not pay for text layout, logo meshes and icon uploads.
        let idle = visible
            && (prewarm_now
                || (!state.animating() && last_present.elapsed() > Duration::from_millis(1500)));
        while let Some(page) = next_prewarm(&mut prewarm, &state, idle) {
            if page != state.page {
                let started = Instant::now();
                let current = std::mem::replace(&mut state.page, page);
                let hidden = view::scene_with_pill(&state, &assets, pill, pill_width, now);
                state.page = current;
                let (width, height) = window.drawable_size();
                renderer.prepare(&hidden.draw, width, height);
                if webos {
                    eprintln!(
                        "Luma prewarm: {page:?} in {} ms",
                        started.elapsed().as_millis()
                    );
                }
            }
            if !prewarm_now {
                break;
            }
        }
        prewarm_now = false;
        // Block until input instead of polling at frame rate on idle screens.
        // VSync paces animation; holds, scripted checks and icons still being
        // decoded need short timed wakes.
        let timeout = if !visible {
            250
        } else if pill != target
            || pill_width != target_width
            || state.animating()
            || options.profile_frames.is_some()
        {
            0
        } else if press.is_some()
            || back_button.press.is_some()
            || options.frames.is_some()
            || assets.artwork.pending()
        {
            8
        } else if !prewarm.is_empty() {
            500
        } else {
            100
        };
        if let Some(line) = diagnostics::slow_pass_line(
            pass_started.elapsed(),
            &format!("{:?}", state.page),
            &state.focus,
        ) {
            eprintln!("{line}");
        }
        queued_event = sdl_events::wait(&mut events, timeout, webos);
        if state.save_retry.due(Instant::now()) {
            retry_save(&mut state, &platform, &preferences_path, "30 s later");
        }
    }
    if state.save_retry.take_leaving() {
        retry_save(&mut state, &platform, &preferences_path, "on closing");
    }
    if text_active {
        video.text_input().stop();
    }
    if !options.script.is_empty() {
        return Err("Frame budget ended before the input script completed".into());
    }
    if let Some(path) = options.dump {
        let state = serde_json::json!({ "page": state.page, "focus": state.focus, "query": state.query,
            "filter": state.filter, "preferences": state.preferences, "apps": state.apps().iter().map(|a| &a.id).collect::<Vec<_>>(),
            "update_status": state.update_status, "available_update": state.available_update,
            "app_updates": state.watched_apps().into_iter().map(|index| {
                let source = &app_updates::SOURCES[index];
                serde_json::json!({ "id": source.id, "installed": state.installed_version(source.id),
                    "offer": state.app_update_offer(index), "phase": format!("{:?}", state.app_updates.entries[index].phase) })
            }).collect::<Vec<_>>(),
            "error": state.error, "scroll": state.scroll, "home_scroll": state.home_scroll, "subpage": state.subpage, "modal": state.overlay.is_some(), "weather": state.weather,
            "inventory": state.inventory.apps,
            "recents": state.recents.entries, "recents_pending": state.recents.pending, "recents_error": state.recents.error, "recents_visibility": state.recents.visibility,
            "ui_text": scene.draw.iter().filter_map(|draw| match draw { renderer::Draw::Text(value, ..) => Some(value), _ => None }).collect::<Vec<_>>() });
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(path) = options.diagnostics {
        let (width, height) = window.size();
        let (dw, dh) = window.drawable_size();
        let display_mode = window.display_index().ok().and_then(|index| video.current_display_mode(index).ok())
            .map(|mode| serde_json::json!({ "width": mode.w, "height": mode.h, "refresh_hz": mode.refresh_rate }));
        let report = serde_json::json!({
            "logical_layout": Size::HD, "requested_window": requested,
            "window": Size::new(width, height), "drawable": Size::new(dw, dh),
            "display_mode": display_mode,
            "drawable_is_4k": Size::new(dw, dh).is_4k(), "presented_frames": presented,
            "graphics": renderer.info, "last_presented": renderer.stats(), "capture": captured,
            "text_rendering": text_config,
            "profile": options.profile_frames.map(|_| profile.summary()),
            "partial_redraw": partial.as_ref().map(egl_damage::PartialUpdate::describe),
            "redrawn_fraction_mean": redrawn_total / presented.max(1) as f64,
            "damage_verify": verify_damage.then(|| serde_json::json!({
                "verified_frames": damage_report.0, "mismatched_frames": damage_report.1,
                "worst_pixels": damage_report.2, "largest_difference": damage_report.3,
                "full_frames": full_report.0, "full_mismatched": full_report.1,
                "full_worst_pixels": full_report.2, "full_largest_difference": full_report.3,
            })),
        });
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn pointer_position(window: &sdl2::video::Window, x: i32, y: i32) -> Option<(f32, f32)> {
    let (width, height) = window.size();
    let scale = (width as f32 / 1920.).min(height as f32 / 1080.);
    if scale <= 0. {
        return None;
    }
    Some((
        (x as f32 - (width as f32 - 1920. * scale) / 2.) / scale,
        (y as f32 - (height as f32 - 1080. * scale) / 2.) / scale,
    ))
}

fn hit(
    controls: &[state::Control],
    window: &sdl2::video::Window,
    x: i32,
    y: i32,
    state: &State,
) -> Option<Target> {
    let (x, y) = pointer_position(window, x, y)?;
    state.hit_test(controls, x, y)
}

/// Answers tvpower's screen saver requests itself: before LG's screen saver starts, tvpower asks
/// each registered client, and "not now" (`ack: false`) holds it off until the next ask. As
/// LG's Home, SDL's own registration never hears these, so the ambient screen couldn't hold
/// the screen saver away.
#[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
fn watch_screen_saver(held: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    // tvpower matches an answer to the client that registered, so each answer goes out on the
    // registration's own connection; power2 first, as LG's own clients (and Netflix) use.
    for category in ["power2", "power"] {
        let held = held.clone();
        let respond =
            format!("luna://com.webos.service.tvpower/{category}/responseScreenSaverRequest");
        let registered = luna::subscribe_answering(
            None,
            &format!("luna://com.webos.service.tvpower/{category}/registerScreenSaverRequest"),
            &serde_json::json!({"subscribe": true, "clientName": platform::APP_ID}),
            Duration::from_secs(5),
            move |reply: serde_json::Value| {
                let timestamp = reply.get("timestamp").cloned()?;
                let hold = held.load(std::sync::atomic::Ordering::Relaxed);
                eprintln!(
                    "Luma screen saver: {}",
                    if hold { "held off" } else { "allowed" }
                );
                Some((
                    respond.clone(),
                    serde_json::json!({
                        "clientName": platform::APP_ID,
                        "ack": !hold,
                        "timestamp": timestamp,
                    }),
                ))
            },
        );
        match registered {
            Ok(()) => return eprintln!("Luma screen saver: registered on {category}"),
            Err(error) => eprintln!("Luma screen saver: {category}: {error}"),
        }
    }
}

/// The TV's current offset from UTC, from the C library's time zone rules: it follows
/// daylight saving as it starts and ends. (time's `now_local` refuses once threads run.)
fn system_offset() -> Option<time::UtcOffset> {
    use sdl2::libc;
    // Pick up a changed time zone setting, then read the offset for this moment.
    unsafe extern "C" {
        fn tzset();
    }
    // SAFETY: `tzset` only refreshes the C library's zone data; `localtime_r` writes only into
    // the zeroed `tm` given to it.
    let seconds = unsafe {
        tzset();
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return None;
        }
        tm.tm_gmtoff
    };
    time::UtcOffset::from_whole_seconds(i32::try_from(seconds).ok()?).ok()
}

/// Keeps `front` saying whether Lume is the app in front (overlays don't count).
#[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
fn watch_foreground(front: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let uri = "luna://com.webos.applicationManager/getForegroundAppInfo";
    let payload = serde_json::json!({"subscribe": true});
    let on_message = |front: std::sync::Arc<std::sync::atomic::AtomicBool>| {
        move |reply: serde_json::Value| {
            if let Some(id) = reply["appId"].as_str() {
                let ours = id == platform::APP_ID
                    || id == platform::LEGACY_APP_ID
                    || id == platform::home_id();
                if front.swap(ours, std::sync::atomic::Ordering::Relaxed) != ours {
                    eprintln!("Luma foreground: {id}");
                }
            }
        }
    };
    if luna::subscribe(
        None,
        uri,
        &payload,
        Duration::from_secs(5),
        on_message(front.clone()),
    )
    .is_err()
    {
        match luna::subscribe_as_app(
            platform::home_id(),
            uri,
            &payload,
            Duration::from_secs(5),
            on_message(front),
            |_| eprintln!("Luma foreground: subscription ended"),
        ) {
            Ok(subscription) => std::mem::forget(subscription),
            Err(error) => eprintln!("Luma foreground: {error}"),
        }
    }
}

/// Sets `flag` each time the TV comes back on from standby (tvpower's state returns to
/// "Active"). Failing to subscribe only costs the power-on choice; the clock check remains.
#[cfg(all(feature = "webos", target_os = "linux", target_arch = "arm"))]
fn watch_power(
    flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    off: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let uri = "luna://com.webos.service.tvpower/power/getPowerState";
    let payload = serde_json::json!({"subscribe": true});
    let on_message = |flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
                      off: std::sync::Arc<std::sync::atomic::AtomicBool>| {
        let mut watch = platform::PowerWatch::default();
        move |reply: serde_json::Value| match watch.update(&reply) {
            Some(platform::PowerChange::On) => {
                eprintln!("Luma power: screen back on");
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Some(platform::PowerChange::Off) => {
                off.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            None => {}
        }
    };
    match luna::subscribe(
        None,
        uri,
        &payload,
        Duration::from_secs(5),
        on_message(flag.clone(), off.clone()),
    ) {
        Ok(()) => eprintln!("Luma power: watching tvpower"),
        Err(error) => {
            eprintln!("Luma power: {error}; retrying as {}", platform::home_id());
            // As root, act for the Home app id, like the lifecycle registration does.
            match luna::subscribe_as_app(
                platform::home_id(),
                uri,
                &payload,
                Duration::from_secs(5),
                on_message(flag, off),
                |_| eprintln!("Luma power: tvpower subscription ended"),
            ) {
                // Keep the subscription (and its luna-send child) for the life of Luma.
                Ok(subscription) => std::mem::forget(subscription),
                Err(error) => eprintln!("Luma power: {error}"),
            }
        }
    }
}
