use crate::i18n::Language;
use crate::model::{
    App, BACKGROUNDS, CATEGORIES, CUSTOM_TILE_PREFIX, CustomTile, INPUT_NAME_LIMIT, InputMode,
    Inventory, MusicSource, Preferences, clean_input_name,
};
use crate::text_rendering::TextRendering;
use crate::weather::{self, Unit};
use serde::Serialize;
use std::time::{Duration, Instant};

pub const HOME_SECTION: usize = 0;
pub const BACKGROUND_SECTION: usize = 1;
pub const WIDGETS_SECTION: usize = 2;
pub const SYSTEM_SECTION: usize = 3;
pub const DRAWER_SECTION: usize = 4;
pub const AMBIENT_SECTION: usize = 5;
pub const CONTROLS_SECTION: usize = 6;
pub const MUSIC_SECTION: usize = 7;
/// Sidebar order, top to bottom. Section numbers stay stable; only their order is chosen here.
pub const SECTION_ORDER: [usize; 8] = [
    HOME_SECTION,
    DRAWER_SECTION,
    BACKGROUND_SECTION,
    WIDGETS_SECTION,
    MUSIC_SECTION,
    AMBIENT_SECTION,
    CONTROLS_SECTION,
    SYSTEM_SECTION,
];
/// Sidebar labels, by section number.
pub const SECTION_KEYS: [&str; 8] = [
    "settingsHome",
    "background",
    "widgets",
    "system",
    "settingsDrawer",
    "settingsAmbient",
    "settingsControls",
    "settingsMusic",
];

/// The setting rows each list section shows, in order (System lists its own below the update card).
pub fn section_rows(section: usize, preferences: &Preferences) -> Vec<usize> {
    let ui_sounds = preferences.ui_sounds;
    match section {
        HOME_SECTION => {
            vec![
                0,
                LANDING_ROW,
                TILE_LIFT_ROW,
                DIM_OTHERS_ROW,
                TONE_DOWN_ROW,
                POWER_ON_ROW,
                MORE_APPS_ROW,
            ]
        }
        // Clock & widgets: the clock rows sit above the widget pages (drawn by the view).
        WIDGETS_SECTION => vec![1, GLASS_CLOCK_ROW],
        MUSIC_SECTION => {
            let mut rows = vec![MUSIC_ROW];
            if preferences.music {
                rows.extend([
                    MUSIC_SOURCE_ROW,
                    MUSIC_WHEN_ROW,
                    MUSIC_LEVEL_ROW,
                    MUSIC_DISPLAY_ROW,
                ]);
            }
            rows
        }
        DRAWER_SECTION => {
            let mut rows = vec![DRAWER_TOOLBAR_ROW, APP_SORTING_ROW, SPOTLIGHT_ROW];
            if preferences.spotlight {
                rows.push(SPOTLIGHT_FIRST_ROW);
                rows.push(SPOTLIGHT_ROWS_ROW);
                rows.push(WATCHLIST_ROWS_ROW);
                rows.push(SPOTLIGHT_LAYOUT_ROW);
                rows.push(SPOTLIGHT_NUVIO_ROW);
            }
            rows
        }
        AMBIENT_SECTION => {
            let mut rows = vec![AMBIENT_ROW];
            // LG's screen saver only waits on ambient while ambient is on.
            if preferences.ambient_minutes > 0 {
                rows.push(SCREEN_SAVER_ROW);
            }
            rows.push(PIXEL_SHIFT_ROW);
            rows
        }
        CONTROLS_SECTION => {
            let mut rows = vec![BACK_RECENTS_ROW, QUICK_PANEL_ROW, UI_SOUNDS_ROW];
            if ui_sounds {
                rows.push(UI_SOUND_LEVEL_ROW);
                rows.push(UI_SOUND_OUTPUT_ROW);
            }
            rows
        }
        _ => vec![],
    }
}

/// Background → Options: the wallpaper look rows below Gradient and Rotation.
pub fn wallpaper_option_rows(preferences: &Preferences) -> Vec<usize> {
    let mut rows = vec![
        DAY_NIGHT_ROW,
        WALLPAPER_TINT_ROW,
        MENU_BACKDROP_ROW,
        WEATHER_EFFECTS_ROW,
        HOLIDAYS_ROW,
    ];
    if preferences.holiday_mode != crate::collections::HolidayMode::Off {
        rows.push(HOLIDAY_REMINDERS_ROW);
    }
    rows
}

fn section_position(section: usize) -> usize {
    SECTION_ORDER
        .iter()
        .position(|&candidate| candidate == section)
        .unwrap_or(0)
}
/// General settings row: whether the Back button opens Recent apps.
pub const BACK_RECENTS_ROW: usize = 14;
pub const SETTINGS_BOTTOM_PADDING: f32 = 64.;
pub const SETTINGS_LIST_BOTTOM_PADDING: f32 = 48.;
/// General settings row: the wallpaper-first Home.
pub const LANDING_ROW: usize = 11;
/// General settings row: the glass clock on Home.
pub const GLASS_CLOCK_ROW: usize = 15;
/// General settings row: the ambient screen's delay.
pub const AMBIENT_ROW: usize = 16;
/// General settings row: the selected tile's lift.
pub const TILE_LIFT_ROW: usize = 17;
/// General settings row: the "More apps" hint under Home's last row.
pub const MORE_APPS_ROW: usize = 18;
/// General settings row: which quick settings buttons show.
pub const QUICK_PANEL_ROW: usize = 19;
/// General settings row: OLED pixel shift of Home's clock block.
pub const PIXEL_SHIFT_ROW: usize = 20;
/// General settings row: day and night wallpapers.
pub const DAY_NIGHT_ROW: usize = 21;
/// General settings row: rain and snow over the wallpaper.
pub const WEATHER_EFFECTS_ROW: usize = 22;
pub const DRAWER_TOOLBAR_ROW: usize = 23;
pub const UI_SOUNDS_ROW: usize = 24;
pub const APP_SORTING_ROW: usize = 25;
pub const UI_SOUND_LEVEL_ROW: usize = 26;
pub const UI_SOUND_OUTPUT_ROW: usize = 27;
pub const WALLPAPER_TINT_ROW: usize = 28;
pub const HOLIDAY_REMINDERS_ROW: usize = 29;
pub const HOLIDAYS_ROW: usize = 30;
pub const POWER_ON_ROW: usize = 31;
/// Spotlight: the app drawer's Apps | Spotlight tabs with Plex rows.
pub const SPOTLIGHT_ROW: usize = 32;
/// Which tab the drawer opens on, with Spotlight on.
pub const SPOTLIGHT_FIRST_ROW: usize = 33;
/// Home: the other tiles turn translucent around the selected one.
pub const DIM_OTHERS_ROW: usize = 34;
/// Home: Tone down bright tiles (fork, 1.31.0).
pub const TONE_DOWN_ROW: usize = 47;
/// Background → Options: what lies behind Settings and the app drawer (fork, 1.31.0).
pub const MENU_BACKDROP_ROW: usize = 48;
/// App drawer: Spotlight's row chooser.
pub const SPOTLIGHT_ROWS_ROW: usize = 35;
/// App drawer: Spotlight's layout, rows or showcase.
pub const SPOTLIGHT_LAYOUT_ROW: usize = 36;
/// App drawer row: where Spotlight titles not in Plex or on a service open (Plex or Nuvio).
pub const SPOTLIGHT_NUVIO_ROW: usize = 43;
/// App drawer row: the Watchlist tab's row chooser.
pub const WATCHLIST_ROWS_ROW: usize = 44;
/// System row: updates for the other homebrew apps Lume looks after.
pub const APP_UPDATES_ROW: usize = 45;
/// System row: the QR code for managing the TV's apps from a phone or computer.
pub const APP_MANAGER_ROW: usize = 46;
/// Home: background music, and (when on) when it plays, its level and how it shows.
pub const MUSIC_ROW: usize = 37;
pub const MUSIC_WHEN_ROW: usize = 38;
pub const MUSIC_LEVEL_ROW: usize = 39;
pub const MUSIC_DISPLAY_ROW: usize = 40;
pub const MUSIC_SOURCE_ROW: usize = 41;
pub const SCREEN_SAVER_ROW: usize = 42;
/// The Plex app on LG TVs, opened from a Spotlight card.
pub const PLEX_APP: &str = "cdp-30";
/// Nuvio Native (a PlxNative fork for Stremio addons). Its launch link takes a numeric
/// ratingKey; its built-in server names TMDB titles 1e9 + id (movies) and 2e9 + id (shows).
pub const NUVIO_APP: &str = "com.nuvionative.app";
/// PlxNative, the native Plex client: it opens a library title from its launch params.
pub const PLXNATIVE_APP: &str = "com.beb.plxnative";
/// A TV clock earlier than this is wrong (B219): 2026-12-21 00:00 UTC, the date of Lume 1.26.
/// Raise it now and then at a release; a floor that lags only catches less.
pub const CLOCK_FLOOR: i64 = 1_797_811_200;
/// Shex (formerly Plyńuvio), the owner's Plex + Nuvio app; it takes the same launch link as PlxNative.
pub const PLYNUVIO_APP: &str = "com.theshadillac.plynuvio";
/// webOS Quick Menu's menu app on webOS 25 and below (Luciano-Gert/webos-quick-menu), a hidden
/// overlay; launched, it opens its quick menu, as the remote's Settings button does.
pub const QUICK_MENU_APP: &str = "io.github.lucianogert.quickmenu.panel";

/// Falling weather drawn over Home's wallpaper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Precipitation {
    Rain,
    Snow,
}
const QUICK_TOGGLES: [Target; 6] = [
    Target::QuickToggle(crate::model::QuickKey::Ambient),
    Target::QuickToggle(crate::model::QuickKey::Videos),
    Target::QuickToggle(crate::model::QuickKey::Inputs),
    Target::QuickToggle(crate::model::QuickKey::Collections),
    Target::QuickToggle(crate::model::QuickKey::QuickMenu),
    Target::QuickToggle(crate::model::QuickKey::TvSettings),
];
/// Changing page (Home, the app drawer, Settings) eases the new page in, in seconds.
pub const PAGE_MOTION: f32 = 0.42;
/// How long the soft or dimmed wallpaper takes to come in behind Settings and the drawer.
pub const BACKDROP_FADE: Duration = Duration::from_millis(280);
/// How long the selected tile takes to grow and lift (and the previous one to settle).
pub const TILE_LIFT_TIME: f32 = 0.18;
/// The ambient screen's delay choices, in minutes; 0 is off.
pub const AMBIENT_CHOICES: [u8; 4] = [0, 2, 5, 10];
/// After this long (by default), the ambient screen lets LG's own screen saver take over.
#[cfg(test)]
pub const AMBIENT_HANDOFF: Duration = Duration::from_secs(60 * 60);
/// The ambient screen's timeline, in seconds: Home fades out, then the wallpaper dims;
/// the clock stays put until the first drift a minute in, and each drift glides.
pub const AMBIENT_UI_FADE: f32 = 2.5;
pub const AMBIENT_DIM_START: f32 = 2.;
pub const AMBIENT_DIM_FADE: f32 = 2.5;
pub const AMBIENT_DRIFT_EVERY: f32 = 60.;
pub const AMBIENT_DRIFT_GLIDE: f32 = 4.;
/// Waking from the ambient screen, in seconds: the wallpaper brightens, the clock block glides
/// home, then the top bar and the favourites settle back in. Reduced motion just crossfades.
pub const AMBIENT_WAKE: f32 = 0.8;
pub const AMBIENT_WAKE_REDUCED: f32 = 0.4;
/// After this long without a key, Home counts as idle: rain and snow hold still (B198) and the
/// HDMI status is read less often (B199).
pub const HOME_IDLE: Duration = Duration::from_secs(60);
/// While rain or snow rests, it takes one step of this much falling time a minute, so no drop
/// stays on the same pixels all night (OLED).
const PRECIPITATION_REST_STEP: Duration = Duration::from_millis(1500);

/// The steps a rest of this length has taken.
fn rest_steps(rest: Duration) -> Duration {
    PRECIPITATION_REST_STEP * u32::try_from(rest.as_secs() / 60).unwrap_or(u32::MAX)
}

/// The ambient screen as it was when woken, so the wake can run its transition in reverse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waking {
    pub since: Instant,
    /// How far Home had faded out and the wallpaper had dimmed, each 0 to 1.
    pub ui: f32,
    pub dim: f32,
    /// Where the clock block was on its tour.
    pub stops: (AmbientSpot, AmbientSpot, f32),
}

/// A stop on the ambient clock block's tour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AmbientSpot {
    /// Where Home shows it, for the first minute.
    Home,
    /// The middle of the screen.
    Center,
    LowerLeft,
    UpperLeft,
    UpperRight,
    LowerRight,
}
pub const AMBIENT_TOUR: [AmbientSpot; 5] = [
    AmbientSpot::LowerLeft,
    AmbientSpot::UpperLeft,
    AmbientSpot::UpperRight,
    AmbientSpot::LowerRight,
    AmbientSpot::Center,
];
/// How far the favourites and inputs sit lower in the wallpaper-first Home.
pub const LANDING_DROP: f32 = 280.;
const LANDING_SECONDS: f32 = 0.35;
pub const APPS_COLUMNS: usize = 6;
/// Automatic inventory retries before the error shows: with the 6.5 s Luna timeout about 50 s.
pub const INVENTORY_RETRIES: u32 = 5;
pub const INVENTORY_RETRY_DELAY: Duration = Duration::from_secs(2);
pub const HOME_STRIP_LEFT: f32 = 84.;
// Six favourites in full and the seventh cut off and fading out at the right (Apple TV rows):
// the strip ends after the sixth tile, so a focused tile never sits in the fade.
pub const HOME_STRIP_RIGHT: f32 = 1748.;
pub const HOME_TILE_WIDTH: f32 = 256.;
pub const HOME_TILE_PITCH: f32 = 281.6;
pub const HOME_FADE_LEFT: f32 = 8.;
pub const HOME_FADE_RIGHT: f32 = 1910.;
pub const BACKGROUND_FADE: f32 = 0.4;
pub const CYCLE_FADE: f32 = 1.6;

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Page {
    Home,
    Apps,
    Settings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Target {
    /// Nav(2) is the gear button (Luma settings); Home and the app drawer have no tabs.
    Nav(usize),
    TvSettings,
    /// The faint "More apps" hint under Home's last row: opens the app drawer.
    MoreApps,
    /// A wallpaper's options: mark it for night (or day) use.
    NightBackground,
    /// A quick settings button, its "All settings" link, and its on/off row in Settings.
    Quick(crate::model::QuickKey),
    QuickAll,
    QuickToggle(crate::model::QuickKey),
    ClockPosition,
    ClockStyle,
    /// The top bar's Inputs button (Settings → Widgets → Inputs) and its menu's rows.
    InputsButton,
    InputPick(String),
    /// A video in the Screensaver videos list, by its place in the list.
    VideoPick(usize),
    InputsMenu,
    InputInMenu,
    InstallUpdate,
    CheckUpdates,
    /// System → App updates: one app's row (its `app_updates::SOURCES` index), and Check again.
    AppUpdate(usize),
    CheckAppUpdates,
    Recent(String),
    RecentEmpty,
    RecentRetry,
    App(String),
    Input(String),
    Browse,
    Filter(usize),
    /// The app drawer's tabs when Spotlight is on: 0 Apps, 1 Spotlight.
    /// The drawer's Apps and Spotlight tabs; 2 is the row chooser's button beside them.
    DrawerTab(usize),
    /// A row in Spotlight's row chooser, by its place in the list.
    SpotlightRowItem(usize),
    /// A row of the music source dropdown on Home.
    MusicSourceItem(usize),
    /// A button of the Seerr panel.
    SeerrAction(usize),
    /// The music controls: 0 back, 1 play or pause, 2 next, 3 music settings.
    Music(usize),
    /// The note by the gear (Music display: Note only): opens the music controls.
    MusicNote,
    /// A Spotlight card: row, then position in the row.
    SpotlightCard(usize, usize),
    ClearFilter,
    Search,
    ClearSearch,
    Sidebar(usize),
    Setting(usize),
    Widget(usize),
    GreetingName,
    GreetingNameClear,
    GreetingToggle,
    DateToggle,
    DateFormat,
    AppNamesHome,
    AppNamesApps,
    ClockFormat,
    ClockTimeFormat,
    ClockSize,
    Background(usize),
    UploadWallpaper,
    /// The Background page's collection button.
    WallpaperCollection,
    /// A wallpaper's options: move it to another collection.
    MoveBackground,
    /// The Background page's Discover button (with an Unsplash key saved).
    DiscoverOpen,
    /// Removes an empty collection made on the TV (its empty gallery's button).
    RemoveCollection,
    /// An Unsplash suggestion on the Discover page.
    Suggestion(usize),
    /// Loads more Discover suggestions.
    MoreSuggestions,
    WallpaperCycle,
    WallpaperGradient,
    /// Background's Options button: opens gradient, rotation and the wallpaper look settings.
    WallpaperOptions,
    UseBackground,
    DeleteBackground,
    InputMode(String),
    InputRename,
    InputIcon,
    InputNameReset,
    /// An app's menu: type a new name for it (B191).
    RenameApp,
    /// An app's menu, with a custom name saved: show the app's own name again (B191).
    AppNameReset,
    Choice(usize),
    CloseDialog,
    Retry,
    DismissNotice,
    Option(usize),
    OpenApp,
    /// An app's hold menu: close the app completely, then open it fresh (a stuck app's way out).
    RestartApp,
    ConfirmDelete,
    CancelDelete,
    Key(usize),
    WeatherConfigure,
    WeatherToggle,
    WeatherLocation,
    WeatherTemperature,
    WeatherForecast,
    WeatherQuery,
    WeatherSearch,
    WeatherClear,
    WeatherResult(usize),
    Tile(String),
    TileTest(String),
    TileRemove(String),
    TileEditor,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn inset(self, n: f32) -> Self {
        Self::new(self.x + n, self.y + n, self.w - 2. * n, self.h - 2. * n)
    }
}

#[derive(Clone, Debug)]
pub struct Control {
    pub target: Target,
    pub rect: Rect,
    pub scrollable: bool,
}

#[derive(Clone, Debug)]
pub enum Overlay {
    Options {
        id: String,
        restore: Target,
    },
    Delete {
        id: String,
        restore: Target,
    },
    Recents {
        restore: Target,
    },
    Keyboard,
    SystemKeyboard,
    /// The Inputs list, opened from the quick settings panel.
    Inputs,
    /// The Screensaver videos list, opened from the quick settings panel (fork).
    Videos,
    /// The quick settings panel behind the gear.
    Quick,
    WallpaperUpload,
    TileEditor,
    /// Settings → System → Manage apps from your phone: the QR code for the page.
    AppManager,
    BackgroundOptions {
        id: String,
        restore: Target,
    },
    BackgroundDelete {
        id: String,
        restore: Target,
    },
    /// Requesting a Spotlight title from Seerr.
    Seerr {
        restore: Target,
    },
}

/// The Seerr panel for one Spotlight title.
#[derive(Clone, Debug, PartialEq)]
pub struct SeerrPanel {
    /// The title's Discover key.
    pub key: String,
    pub title: String,
    pub phase: SeerrPhase,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SeerrPhase {
    /// In the user's library already.
    Owned,
    Checking,
    Ready(crate::seerr::Info),
    Sending,
    /// Requested; the message says what.
    Sent(String),
    Failed(String),
}

/// What a Seerr panel button does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SeerrAction {
    Movie,
    Latest(u32),
    All,
    /// Open the title in Nuvio Native.
    Nuvio,
    /// Send the title's failed Seerr requests again.
    Retry,
    Close,
}

/// Work for the background worker, from the Seerr panel.
#[derive(Clone, Debug, PartialEq)]
pub enum SeerrAsk {
    Info(String),
    /// Look up a Discover title's TMDB id, to open it in Nuvio.
    Tmdb(String),
    /// Retry a title's failed Seerr requests: its key and Seerr's request ids.
    Retry(String, Vec<u64>),
    Request(String, bool, u64, Option<Vec<u32>>),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Subpage {
    AppNames,
    Greeting,
    Date,
    DateFormat,
    Weather,
    Shortcuts,
    Inputs,
    Clock,
    ClockFormat,
    TimeFormat,
    ClockSize,
    QuickPanel,
    Input(String),
    InputIcons(String),
    WeatherLocation,
    Temperature,
    Language,
    TextRendering,
    /// Wallpaper collections: choose the active one, then each custom one's schedule.
    Collections,
    /// Choose the collection for one wallpaper.
    MoveCollection(String),
    /// Unsplash suggestions for the collection the gallery shows.
    Discover,
    /// Spotlight's rows: turn each on or off, and move them.
    SpotlightRows,
    /// Where the background music comes from.
    MusicSource,
    /// Background → Options: gradient, rotation and the wallpaper look settings.
    WallpaperOptions,
    /// System → App updates.
    AppUpdates,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum TextField {
    Apps,
    Location,
    Name,
    InputName,
    CollectionName,
    /// A new name for the app in `State::renaming_app` (B191).
    AppName,
}

#[derive(Clone, Copy)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Save,
    /// Load Spotlight's Plex rows (answered by `State::spotlight_loaded`).
    LoadSpotlight,
    /// Load the Watchlist tab's rows.
    LoadWatchlist,
    /// Read the app inventory again, keeping decoded icons of unchanged apps.
    Refresh,
    /// Refresh apps: read the inventory and every app icon again.
    Reload,
    Launch(String),
    /// Close this app completely, then open it fresh (answered as `Response::Launched`).
    Restart(String),
    /// Opens an app at one title: the app id and the launch params it understands.
    LaunchTitle(String, serde_json::Value),
    Uninstall(String),
    DeleteWallpaper(String),
    /// Ask Unsplash for Discover suggestions.
    Suggest {
        query: String,
        page: u32,
    },
    /// Save a Discover suggestion into a collection.
    AddSuggestion {
        id: String,
        collection: String,
    },
    Recent {
        generation: u64,
        command: crate::recents::Command,
    },
    /// Fire-and-forget HTTP request for a custom tile, off the SDL thread.
    FireWebhook(CustomTile),
    Quit,
    Weather(weather::Command),
    UpdateDownload(String),
    /// Install this offered version of this app (System → App updates).
    AppUpdateInstall(String, String),
}

pub const KEYS: [&str; 40] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S",
    "T", "U", "V", "W", "X", "Y", "Z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "Space",
    "Delete", "Clear", "Done",
];

pub struct State {
    pub page: Page,
    pub focus: Target,
    pub inventory: Inventory,
    pub preferences: Preferences,
    pub query: String,
    pub filter: usize,
    pub section: usize,
    pub subpage: Option<Subpage>,
    pub scroll: f32,
    pub home_scroll: f32,
    pub overlay: Option<Overlay>,
    pub moving: Option<String>,
    pub loading: bool,
    /// Set by Refresh apps: the next inventory also reloads every app icon.
    pub reload_artwork: bool,
    /// System action consumed by the SDL loop, with disk work delegated to artwork's worker.
    pub reset_icon_cache: bool,
    pub launching: bool,
    pub uninstalling: Option<String>,
    pub notice: Option<(String, Instant)>,
    pub error: Option<String>,
    pub available_update: Option<String>,
    pub update_status: crate::update::Status,
    pub update_check_requested: bool,
    /// Inventory loads that failed in a row while no apps were shown yet.
    pub inventory_failures: u32,
    pub dirty: bool,
    pub pointer: bool,
    /// The control under the pointer right now; unlike focus, cleared when it leaves.
    pub hover: Option<Target>,
    pub pressed: Option<Target>,
    pub previous_background: Option<(String, Instant)>,
    /// Wallpaper-first Home: from, to (1 = lowered) and start of the current slide.
    landing: (f32, f32, Instant),
    /// The last remote, pointer or keyboard input, for the ambient screen.
    pub last_input: Instant,
    /// The TV's clock reads earlier than this release (B219): noted in Settings → System.
    pub clock_wrong: bool,
    /// Tries owed after a failed settings save (B222).
    pub save_retry: crate::storage::SaveRetry,
    /// Rain and snow hold still while Home is idle (B198): when the current rest began, and
    /// how long the earlier rests held them, so the drops carry on from where they stopped.
    pub precipitation_rest: Option<Instant>,
    pub precipitation_rested: Duration,
    /// When the ambient screen started, while it shows.
    pub ambient: Option<Instant>,
    /// The ambient transition last drawn (fades, tour stop and glide), so each changed
    /// frame is redrawn and a still one is not.
    ambient_drawn: Option<(f32, f32, usize, f32)>,
    /// The wake-up transition back to Home, while it runs.
    pub waking: Option<Waking>,
    /// The page just entered and when, while it eases in.
    pub page_motion: Option<(Page, Instant)>,
    /// The soft copy of a wallpaper for Settings and the drawer: the wallpaper's path and the
    /// copy's (set by the main loop from `backdrop::Service`).
    pub blurred: Option<(String, String)>,
    /// Whether the menu backdrop is wanted, where its fade started from and when it started.
    backdrop: (bool, f32, Instant),
    /// The favourite the app drawer was opened from, focused again when it closes.
    drawer_return: Option<Target>,
    /// Ambient started from the quick panel, whatever its idle timer.
    ambient_manual: bool,
    /// The ambient screen was set up as the TV turned off (ambient at power on).
    ambient_armed: bool,
    /// Until the first app list arrives (or the user presses something), Home's focus belongs on
    /// the first app, not the tab bar it starts on while nothing is loaded yet.
    settle_focus: bool,
    /// Set when the TV refused the audio device for UI sounds; shown in Settings.
    pub ui_sounds_unavailable: bool,
    /// Background music: what plays now (set by the main loop), whether the user paused it,
    /// whether the note's controls are open, and a Skip or Back for the main loop to carry
    /// out (true is Skip).
    pub music: Option<crate::music::NowPlaying>,
    pub music_paused: bool,
    pub music_panel: bool,
    /// The music source dropdown is open under the music controls.
    pub music_sources_open: bool,
    /// The Seerr panel, while open.
    pub seerr: Option<SeerrPanel>,
    /// Work the Seerr panel asked for, for the main loop to pass on.
    seerr_asks: Vec<SeerrAsk>,
    /// The Discover title waiting for its TMDB id before it opens in Nuvio.
    nuvio_pending: Option<String>,
    pub music_request: Option<bool>,
    /// The user's Plex music playlists, once asked for (or why they couldn't be listed).
    pub music_playlists: Option<Result<Vec<crate::plex::Playlist>, String>>,
    /// The Screensaver library's videos as last read (a failed read keeps these).
    pub screensavers: crate::plex::Screensavers,
    /// The Screensaver videos should be read again (at start and when the quick panel opens).
    screensavers_wanted: bool,
    /// The playlists should be listed (the music source chooser opened).
    music_playlists_wanted: bool,
    /// What the TV did with the last UI sound, e.g. "pulseaudio · playing"; shown in Settings.
    pub ui_sounds_detail: Option<String>,
    /// Playback outputs the TV offers for UI sounds (filled once audio is first used).
    pub ui_sound_outputs: Vec<String>,
    /// The focus the tile lift last saw, the one before it, and when it changed.
    lift_focus: (Target, Option<Target>, Instant),
    /// Where the rising and the settling tile started from, so a move made mid-animation
    /// carries on from where each tile was instead of jumping.
    lift_levels: (f32, f32),
    pub background_fade: f32,
    pub wallpapers: Vec<crate::wallpapers::Wallpaper>,
    /// The wallpaper collection showing now (see `refresh_collection`).
    pub collection: crate::collections::Active,
    /// A holiday just started mixing in; the next wallpaper comes from it.
    pub mix_due: bool,
    /// The collection the Background gallery lists; None follows the active one.
    pub gallery_collection: Option<String>,
    /// An Unsplash access key is saved on the TV, so Discover is offered.
    pub unsplash_ready: bool,
    pub discover: Discover,
    /// Whether a Plex token is saved on the TV.
    pub plex_ready: bool,
    /// The drawer shows Spotlight instead of the apps (only with the option on).
    pub spotlight_open: bool,
    pub spotlight: Spotlight,
    /// The drawer's third tab shows the user's Plex watchlist: while it is chosen, its rows are
    /// in `spotlight` and Spotlight's own wait in `parked` (and the other way round).
    pub watchlist_active: bool,
    parked: Spotlight,
    pub deleting_wallpaper: Option<String>,
    pub wallpaper_upload: Option<Result<crate::wallpapers::Session, String>>,
    pub tile_editor: Option<Result<crate::companion::Session, String>>,
    pub app_manager: Option<Result<crate::companion::Session, String>>,
    /// The phone page's next line, such as the result of an uninstall it asked for.
    pub app_manager_notice: Option<String>,
    /// The app the phone page asked to uninstall, until the TV answers.
    phone_uninstall: Option<String>,
    /// Luma update (Settings → System), driven by the update worker.
    pub update: crate::update::InstallStatus,
    /// Other homebrew apps' updates (System → App updates), driven by their worker.
    pub app_updates: crate::app_updates::Updates,
    pub panel_started: Option<Instant>,
    pub weather: weather::Weather,
    pub keyboard_field: TextField,
    pub greeting_name_draft: String,
    pub input_name: String,
    /// The app being renamed (B191) and the name typed so far.
    pub renaming_app: Option<String>,
    pub app_name_draft: String,
    /// The name typed for a new collection on the TV.
    pub collection_name: String,
    pub recents: crate::recents::Recents,
}

impl State {
    pub fn new(preferences: Preferences) -> Self {
        let landing = if preferences.landing_layout { 1. } else { 0. };
        Self {
            landing: (landing, landing, Instant::now()),
            last_input: Instant::now(),
            clock_wrong: false,
            save_retry: crate::storage::SaveRetry::default(),
            precipitation_rest: None,
            precipitation_rested: Duration::ZERO,
            ambient: None,
            ambient_drawn: None,
            waking: None,
            page_motion: None,
            blurred: None,
            backdrop: (false, 0., Instant::now()),
            drawer_return: None,
            ambient_manual: false,
            ambient_armed: false,
            settle_focus: true,
            ui_sounds_unavailable: false,
            music: None,
            music_paused: false,
            music_panel: false,
            music_sources_open: false,
            seerr: None,
            seerr_asks: Vec::new(),
            nuvio_pending: None,
            music_request: None,
            music_playlists: None,
            music_playlists_wanted: false,
            screensavers: crate::plex::Screensavers::default(),
            screensavers_wanted: true,
            ui_sounds_detail: None,
            ui_sound_outputs: Vec::new(),
            lift_levels: (0., 1.),
            lift_focus: (
                Target::Nav(0),
                None,
                Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .unwrap_or_else(Instant::now),
            ),
            page: Page::Home,
            focus: Target::Nav(0),
            inventory: Inventory::default(),
            preferences,
            query: String::new(),
            filter: 0,
            section: 0,
            subpage: None,
            scroll: 0.,
            home_scroll: 0.,
            overlay: None,
            moving: None,
            loading: false,
            reload_artwork: false,
            reset_icon_cache: false,
            launching: false,
            uninstalling: None,
            notice: None,
            error: None,
            available_update: None,
            update_status: crate::update::Status::Unchecked,
            update_check_requested: false,
            inventory_failures: 0,
            dirty: true,
            pointer: false,
            hover: None,
            pressed: None,
            previous_background: None,
            background_fade: BACKGROUND_FADE,
            wallpapers: vec![],
            collection: crate::collections::Active {
                id: crate::collections::PHOTOS.into(),
                reason: crate::collections::Reason::Default,
                mix: None,
            },
            mix_due: false,
            gallery_collection: None,
            unsplash_ready: false,
            discover: Discover::default(),
            plex_ready: false,
            spotlight_open: false,
            spotlight: Spotlight::default(),
            watchlist_active: false,
            parked: Spotlight::default(),
            deleting_wallpaper: None,
            wallpaper_upload: None,
            tile_editor: None,
            app_manager: None,
            app_manager_notice: None,
            phone_uninstall: None,
            update: crate::update::InstallStatus::default(),
            app_updates: crate::app_updates::Updates::default(),
            panel_started: None,
            weather: weather::Weather::default(),
            keyboard_field: TextField::Apps,
            greeting_name_draft: String::new(),
            collection_name: String::new(),
            input_name: String::new(),
            renaming_app: None,
            app_name_draft: String::new(),
            recents: crate::recents::Recents::default(),
        }
    }

    /// A week before a holiday whose collection is still empty, a longer notice on Home,
    /// once a year per holiday, shown only while someone is using the TV.
    pub fn remind_holiday(&mut self, now: time::OffsetDateTime) -> Vec<Effect> {
        if !self.preferences.holiday_reminders
            || self.preferences.holiday_mode == crate::collections::HolidayMode::Off
            || self.page != Page::Home
            || self.overlay.is_some()
            || self.ambient.is_some()
            || self.notice.is_some()
            || self.last_input.elapsed() > Duration::from_secs(20)
        {
            return vec![];
        }
        let Some((id, start)) = crate::collections::upcoming_holiday(now.date()) else {
            return vec![];
        };
        if self.collection_size(id) > 0
            || self.preferences.holiday_reminded.get(id) == Some(&start.year())
        {
            return vec![];
        }
        self.preferences
            .holiday_reminded
            .insert(id.into(), start.year());
        let text = format!(
            "{} starts {} {}. Add some wallpapers to its collection from your phone or Discover.",
            crate::collections::name(id),
            crate::collections::month_name(start.month()),
            start.day()
        );
        // Shown for about 12 seconds rather than the usual 5.
        self.notice = Some((text, Instant::now() + Duration::from_secs(7)));
        self.dirty = true;
        vec![Effect::Save]
    }

    pub fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
        self.dirty = true;
    }

    pub fn update_response(&mut self, result: Result<Option<String>, String>) {
        match result {
            Ok(latest) => {
                let announce = latest.is_some() && latest != self.available_update;
                self.available_update = latest;
                self.update_status = crate::update::Status::Checked;
                if announce {
                    self.notify(self.preferences.language.t("updateAvailable"));
                }
            }
            Err(error) => {
                eprintln!("Luma update check: {error}");
                self.update_status = crate::update::Status::Failed;
            }
        }
        if matches!(self.focus, Target::CheckUpdates | Target::InstallUpdate) {
            let target = if self.available_update.is_some() {
                Target::InstallUpdate
            } else {
                Target::CheckUpdates
            };
            if self.focus != target {
                self.focus = target;
                self.pressed = None;
            }
        }
        self.dirty = true;
    }

    /// The `app_updates::SOURCES` indexes of the watched apps that are installed.
    pub fn watched_apps(&self) -> Vec<usize> {
        (0..crate::app_updates::SOURCES.len())
            .filter(|&index| {
                let id = crate::app_updates::SOURCES[index].id;
                // Quick Menu hides itself from the app list the tiles use.
                self.inventory.apps.iter().any(|app| app.id == id)
                    || (id == QUICK_MENU_APP && self.inventory.quick_menu)
            })
            .collect()
    }

    /// The installed version the TV reports for `id`, if known; for an app watched through a
    /// version file (Quick Menu), the one its last check read.
    pub fn installed_version(&self, id: &str) -> Option<&str> {
        use crate::app_updates::{Feed, SOURCES};
        if let Some(index) = SOURCES.iter().position(|source| source.id == id)
            && matches!(SOURCES[index].feed, Feed::Version { .. })
        {
            return self.app_updates.entries[index].installed.as_deref();
        }
        self.inventory
            .apps
            .iter()
            .find(|app| app.id == id)
            .map(|app| app.version.as_str())
            .filter(|version| !version.is_empty())
    }

    /// The newer version offered for this watched app, if any.
    pub fn app_update_offer(&self, index: usize) -> Option<&str> {
        let id = crate::app_updates::SOURCES.get(index)?.id;
        self.app_updates.offer(index, self.installed_version(id))
    }

    pub fn app_updates_available(&self) -> usize {
        self.watched_apps()
            .into_iter()
            .filter(|&index| self.app_update_offer(index).is_some())
            .count()
    }

    /// The dot on Settings and System: Lume or an app it looks after can be updated.
    pub fn updates_badge(&self) -> bool {
        self.available_update.is_some() || self.app_updates_available() > 0
    }

    /// Whether an app update check should go out now.
    pub fn app_update_check_due(&self, now: Instant) -> bool {
        self.app_updates.due(now, !self.watched_apps().is_empty())
    }

    /// Takes the app update worker's news. Returns true when an app was updated, so the app
    /// inventory (and its versions) should be read again.
    pub fn app_update_response(&mut self, response: crate::app_updates::Response) -> bool {
        use crate::app_updates::{Phase, Response, SOURCES};
        let language = self.preferences.language;
        self.dirty = true;
        match response {
            Response::Installed(id, version) => {
                self.app_updates.installed(&id, version);
                false
            }
            Response::Checked(results) => {
                let installed: Vec<(String, String)> = self
                    .inventory
                    .apps
                    .iter()
                    .filter(|app| !app.version.is_empty())
                    .map(|app| (app.id.clone(), app.version.clone()))
                    .collect();
                let fresh = self.app_updates.checked(
                    results,
                    |id| {
                        installed
                            .iter()
                            .find(|(candidate, _)| candidate == id)
                            .map(|(_, version)| version.clone())
                    },
                    Instant::now(),
                );
                if let Some((index, version)) = fresh.first() {
                    self.notify(language.format(
                        "appUpdateNotice",
                        &[("app", SOURCES[*index].name), ("version", version)],
                    ));
                }
                false
            }
            Response::Phase(id, phase) => {
                let Some(index) = SOURCES.iter().position(|source| source.id == id) else {
                    return false;
                };
                let name = SOURCES[index].name;
                let updated = match &phase {
                    Phase::Updated(version) => {
                        // The installer confirmed it; the next inventory read agrees.
                        if let Some(app) = self.inventory.apps.iter_mut().find(|app| app.id == id) {
                            app.version = version.clone();
                        }
                        self.notify(
                            language.format("appUpdated", &[("app", name), ("version", version)]),
                        );
                        true
                    }
                    Phase::Failed(_) => {
                        self.notify(language.format("appUpdateFailed", &[("app", name)]));
                        false
                    }
                    _ => false,
                };
                self.app_updates.entries[index].phase = phase;
                updated
            }
        }
    }

    pub fn update_busy(&self) -> bool {
        self.update_status == crate::update::Status::Checking
            || matches!(
                self.update,
                crate::update::InstallStatus::Downloading(_)
                    | crate::update::InstallStatus::Installing(_)
            )
    }

    pub fn install_response(&mut self, response: crate::update::Response) {
        use crate::update::{InstallStatus, Response};
        match response {
            Response::Progress(percent) => self.update = InstallStatus::Downloading(percent),
            Response::Installing(version) => {
                self.update = InstallStatus::Installing(version);
                self.notify(self.preferences.language.t("updateRestart"));
            }
            Response::Finished(result) => {
                self.available_update = None;
                match result {
                    Ok(()) => {
                        self.update = InstallStatus::Idle;
                        // This process may still run the old executable. Recheck rather
                        // than claim that its in-memory version was replaced.
                        self.update_status = crate::update::Status::Unchecked;
                    }
                    Err(error) => {
                        eprintln!("Luma update: {error}");
                        self.update = InstallStatus::Failed(error);
                        self.update_status = crate::update::Status::Failed;
                        self.notify(self.preferences.language.t("updateError"));
                    }
                }
                if self.focus == Target::InstallUpdate {
                    self.focus = Target::CheckUpdates;
                    self.pressed = None;
                }
            }
        }
        self.dirty = true;
    }

    pub fn tick(&mut self) {
        let wanted = self.backdrop_wanted();
        if wanted != self.backdrop.0 {
            self.backdrop = (wanted, self.backdrop_mix(), Instant::now());
            self.dirty = true;
        }
        if self.backdrop_fading() {
            self.dirty = true;
        }
        if self.focus != self.lift_focus.0 {
            let rising = self.tile_lift(&self.focus.clone());
            let settling = self.tile_lift(&self.lift_focus.0.clone());
            self.lift_levels = (rising, settling);
            let previous = std::mem::replace(&mut self.lift_focus.0, self.focus.clone());
            // Only app tiles lift; other focus moves leave nothing to animate.
            let tiles = matches!(previous, Target::App(_)) || matches!(self.focus, Target::App(_));
            let since = if tiles {
                Instant::now()
            } else {
                Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .unwrap_or_else(Instant::now)
            };
            self.lift_focus = (self.focus.clone(), Some(previous), since);
            self.dirty = true;
        }
        if self.lift_moving() {
            self.dirty = true;
        }
        // The ambient screen's fades and glides change every frame without input: redraw
        // whenever the drawn transition differs, including its last frame.
        let ambient = self.ambient_elapsed().map(|elapsed| {
            let (ui, dim) = self.ambient_progress();
            let (_, _, glide) = self.ambient_stops();
            (ui, dim, (elapsed / AMBIENT_DRIFT_EVERY) as usize, glide)
        });
        if ambient != self.ambient_drawn {
            self.ambient_drawn = ambient;
            self.dirty = true;
        }
        // Rain and snow rest while Home is idle (B198): note when a rest starts and ends.
        let resting =
            self.precipitation().is_some() && !self.preferences.reduced_motion && self.idle();
        match (resting, self.precipitation_rest) {
            (true, None) => {
                self.precipitation_rest = Some(Instant::now());
                self.dirty = true;
            }
            (false, Some(since)) => {
                let rest = since.elapsed();
                self.precipitation_rested += rest.saturating_sub(rest_steps(rest));
                self.precipitation_rest = None;
            }
            _ => {}
        }
        // Falling rain or snow redraws every frame while it falls.
        if self.precipitation_falling() {
            self.dirty = true;
        }
        if let Some((_, since)) = self.page_motion {
            self.dirty = true;
            if since.elapsed().as_secs_f32() >= PAGE_MOTION {
                self.page_motion = None;
            }
        }
        if let Some(progress) = self.wake_progress() {
            self.dirty = true;
            if progress >= 1. {
                // Home is back: the selected tile lifts in as the last beat.
                self.waking = None;
                self.lift_focus = (self.focus.clone(), None, Instant::now());
                self.lift_levels = (0., 1.);
            }
        }
        let target = self.landing_target();
        if target != self.landing.1 {
            self.landing = (self.landing(), target, Instant::now());
            self.dirty = true;
        }
        if self.landing() != self.landing.1 {
            self.dirty = true;
        }
        let recents_open = self.recents_open();
        if recents_open || self.recents.visibility > 0. {
            self.dirty |= self.recents.animate(
                recents_open,
                self.preferences.reduced_motion,
                self.pointer,
                Instant::now(),
            );
        }
        if let Some(start) = self.panel_started {
            self.dirty = true;
            let duration = if self.overlay.is_some() { 120 } else { 150 };
            if self.preferences.reduced_motion || start.elapsed() >= Duration::from_millis(duration)
            {
                self.panel_started = None;
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, start)| start.elapsed() < Duration::from_millis(120))
            && !self.preferences.reduced_motion
        {
            self.dirty = true;
        }
        if let Some((_, start)) = &self.previous_background {
            self.dirty = true;
            if self.preferences.reduced_motion
                || start.elapsed().as_secs_f32() >= self.background_fade
            {
                self.previous_background = None;
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, start)| start.elapsed() > Duration::from_secs(5))
        {
            self.notice = None;
            self.dirty = true;
        }
    }

    pub fn page_index(&self) -> usize {
        match self.page {
            Page::Home => 0,
            Page::Apps => 1,
            Page::Settings => 2,
        }
    }

    pub fn animating(&self) -> bool {
        self.transitioning() || self.precipitation_falling()
    }

    /// No key for a minute: Home is idle.
    pub fn idle(&self) -> bool {
        self.last_input.elapsed() >= HOME_IDLE
    }

    /// Rain or snow is falling: it shows, motion is on, and a key came within the last minute.
    /// After that it holds still until the next key, so an idle Home (and the ambient screen
    /// all night) stops drawing frames for it (B198).
    pub fn precipitation_falling(&self) -> bool {
        self.precipitation().is_some() && !self.preferences.reduced_motion && !self.idle()
    }

    /// The rain and snow clock, in seconds within the hour, for wall-clock seconds within the
    /// hour: the time spent resting is taken off, so the drops hold still while Home is idle
    /// and carry on from the same place at the next key. A rest moves them one step a minute.
    pub fn precipitation_seconds(&self, wall: f32) -> f32 {
        let current = self.precipitation_rest.map_or(Duration::ZERO, |since| {
            let rest = since.elapsed();
            rest.saturating_sub(rest_steps(rest))
        });
        let held = (self.precipitation_rested + current)
            .as_secs_f64()
            .rem_euclid(3600.) as f32;
        (wall - held).rem_euclid(3600.)
    }

    /// Luma is in front again after an app or one of the TV's own screens: Home's idle time
    /// starts over, so the ambient screen waits its full delay instead of fading in at once
    /// when Home comes back after a long film (B196).
    pub fn came_back(&mut self) {
        self.last_input = Instant::now();
    }

    /// Checks the TV's clock against this release's date (at start and on each return to the
    /// front). True only when it has just turned wrong, so the caller logs it once. A clock in
    /// the past fails every HTTPS certificate check (updates, weather, Plex, Unsplash).
    pub fn check_clock(&mut self, now: time::OffsetDateTime) -> bool {
        let wrong = now.unix_timestamp() < CLOCK_FLOOR;
        let turned = wrong && !self.clock_wrong;
        if wrong != self.clock_wrong {
            self.clock_wrong = wrong;
            self.dirty = true;
        }
        turned
    }

    /// A one-off transition is running. Unlike `animating`, this ignores the endless
    /// rain/snow effect, so wallpaper changes are not held back while it falls.
    pub fn transitioning(&self) -> bool {
        ((self.recents_open() || self.recents.visibility > 0.)
            && (self.recents.visibility != if self.recents_open() { 1. } else { 0. }
                || self.recents.cards_animating(self.pointer)))
            || self.previous_background.is_some()
            || self.landing() != self.landing.1
            || self.panel_started.is_some()
            || self.ambient_fading()
            || self.waking.is_some()
            || self.page_motion.is_some()
            || self.backdrop_fading()
            || self.lift_moving()
            || (!self.preferences.reduced_motion
                && self
                    .notice
                    .as_ref()
                    .is_some_and(|(_, start)| start.elapsed() < Duration::from_millis(120)))
    }

    /// Records input. Returns true when it woke the ambient screen: that input only wakes.
    pub fn note_input(&mut self) -> bool {
        self.last_input = Instant::now();
        self.settle_focus = false;
        self.ambient_manual = false;
        if self.ambient.is_some() {
            let (ui, dim) = self.ambient_progress();
            let stops = self.ambient_stops();
            self.ambient = None;
            self.waking = Some(Waking {
                since: Instant::now(),
                ui,
                dim,
                stops,
            });
            self.dirty = true;
            return true;
        }
        false
    }

    /// A press during the wake-up skips to its end, so the press acts at once.
    pub fn finish_wake(&mut self) {
        if self.waking.take().is_some() {
            self.lift_focus = (self.focus.clone(), None, Instant::now());
            self.lift_levels = (0., 1.);
            self.dirty = true;
        }
    }

    /// How far the wake-up has run, 0 to 1, while it runs.
    pub fn wake_progress(&self) -> Option<f32> {
        let length = if self.preferences.reduced_motion {
            AMBIENT_WAKE_REDUCED
        } else {
            AMBIENT_WAKE
        };
        self.waking
            .map(|waking| (waking.since.elapsed().as_secs_f32() / length).min(1.))
    }

    /// How long until the ambient screen may start, when it can start at all.
    pub fn ambient_due(&self) -> Option<Duration> {
        let minutes = self.preferences.ambient_minutes;
        if minutes == 0
            || self.ambient.is_some()
            || self.page != Page::Home
            || self.overlay.is_some()
            || self.moving.is_some()
            || self.recents_open()
            || self.loading
        {
            return None;
        }
        Some(Duration::from_secs(u64::from(minutes) * 60).saturating_sub(self.last_input.elapsed()))
    }

    /// Settings restored from a backup (already checked and sanitized). Collections, the
    /// Home layout and the theme follow on the next frame; the wallpapers stay as they are.
    pub fn restore_preferences(&mut self, preferences: Preferences) {
        self.preferences = preferences;
        self.dirty = true;
    }

    /// The TV came back on from standby with Luma in front: show Home or the ambient screen,
    /// as chosen, whatever was showing when it went off.
    pub fn powered_on(&mut self) {
        self.overlay = None;
        self.panel_started = None;
        self.moving = None;
        self.waking = None;
        if self.page != Page::Home {
            self.open(0);
        }
        self.focus = self.first_content();
        self.last_input = Instant::now();
        match self.preferences.power_on {
            crate::model::PowerOn::Home => {
                self.ambient = None;
                self.ambient_manual = false;
            }
            crate::model::PowerOn::Ambient => {
                // Already up since power off: keep it, so Home never shows first.
                if !(self.ambient_armed && self.ambient.is_some()) {
                    self.ambient = Some(Instant::now());
                }
                // Like the quick panel's Ambient button: shown even with the timer off.
                self.ambient_manual = true;
                self.pointer = false;
            }
        }
        self.ambient_armed = false;
        self.dirty = true;
    }

    /// The TV started turning off (Luma in front or behind an app). With ambient at power on, switch to a
    /// fully faded-in ambient screen now, while the panel goes dark, so the TV wakes up
    /// straight into it. Returns whether it did.
    pub fn arm_power_on_ambient(&mut self) -> bool {
        if self.preferences.power_on != crate::model::PowerOn::Ambient {
            return false;
        }
        self.overlay = None;
        self.panel_started = None;
        self.moving = None;
        self.waking = None;
        if self.page != Page::Home {
            self.open(0);
        }
        self.focus = self.first_content();
        let faded = Duration::from_secs_f32(AMBIENT_DIM_START + AMBIENT_DIM_FADE);
        self.ambient = Some(
            Instant::now()
                .checked_sub(faded)
                .unwrap_or_else(Instant::now),
        );
        self.ambient_manual = true;
        self.ambient_armed = true;
        self.pointer = false;
        self.dirty = true;
        true
    }

    /// The TV came back to another app or input: drop the ambient screen set up at power off,
    /// so opening Luma later shows Home as usual.
    pub fn power_on_missed(&mut self) {
        if std::mem::take(&mut self.ambient_armed) {
            self.ambient = None;
            self.ambient_manual = false;
            self.dirty = true;
        }
    }

    /// Starts the ambient screen once Home has been idle long enough; only while Luma is seen.
    pub fn ambient_tick(&mut self, shown: bool) {
        if self.ambient.is_some()
            && ((self.preferences.ambient_minutes == 0 && !self.ambient_manual)
                || self.page != Page::Home)
        {
            self.ambient = None;
            self.dirty = true;
        }
        if self.waking.is_some() && self.page != Page::Home {
            self.waking = None;
            self.dirty = true;
        }
        if shown && self.ambient_due() == Some(Duration::ZERO) {
            self.close_music_sources();
            self.ambient = Some(Instant::now());
            self.pointer = false;
            self.dirty = true;
        }
    }

    /// How far a tile is lifted, 0 to 1: the selected tile rises, the one just left settles.
    pub fn tile_lift(&self, target: &Target) -> f32 {
        if !self.preferences.tile_lift || self.pointer && self.focus != *target {
            return 0.;
        }
        let progress = if self.preferences.reduced_motion {
            1.
        } else {
            ease((self.lift_focus.2.elapsed().as_secs_f32() / TILE_LIFT_TIME).clamp(0., 1.))
        };
        // Follows the focus the animation has seen: until the next tick picks up a new
        // focus, the tile being left stays where it was rather than dropping for a frame.
        let (rising_from, settling_from) = self.lift_levels;
        if self.lift_focus.0 == *target {
            rising_from + (1. - rising_from) * progress
        } else if self.lift_focus.1.as_ref() == Some(target) {
            settling_from * (1. - progress)
        } else {
            0.
        }
    }

    fn lift_moving(&self) -> bool {
        self.preferences.tile_lift
            && !self.preferences.reduced_motion
            && self.lift_focus.2.elapsed().as_secs_f32() < TILE_LIFT_TIME
    }

    /// Seconds since the ambient screen started, while it shows.
    pub fn ambient_elapsed(&self) -> Option<f32> {
        self.ambient.map(|since| since.elapsed().as_secs_f32())
    }

    /// The ambient screen's transition: how far Home has faded out and how far the
    /// wallpaper has dimmed, each 0 to 1. Reduced motion skips straight to the end.
    pub fn ambient_progress(&self) -> (f32, f32) {
        let Some(elapsed) = self.ambient_elapsed() else {
            return (0., 0.);
        };
        if self.preferences.reduced_motion {
            return (1., 1.);
        }
        let ui = (elapsed / AMBIENT_UI_FADE).clamp(0., 1.);
        let dim = ((elapsed - AMBIENT_DIM_START) / AMBIENT_DIM_FADE).clamp(0., 1.);
        (ease(ui), ease(dim))
    }

    /// The ambient clock block's tour: where it is coming from, where it is going and how far
    /// along the glide it is. It holds its Home position for the first minute, then visits
    /// each corner (lower left, upper left, upper right, lower right) and the centre, one
    /// stop a minute, round and round.
    pub fn ambient_stops(&self) -> (AmbientSpot, AmbientSpot, f32) {
        let Some(elapsed) = self.ambient_elapsed() else {
            return (AmbientSpot::Home, AmbientSpot::Home, 1.);
        };
        let step = (elapsed / AMBIENT_DRIFT_EVERY) as usize;
        // A clock in the upper-left corner stays there (the view drifts it a little).
        if step == 0 || self.preferences.clock_position == crate::model::ClockPosition::UpperLeft {
            return (AmbientSpot::Home, AmbientSpot::Home, 1.);
        }
        let stop = |step: usize| {
            if step == 0 {
                AmbientSpot::Home
            } else {
                AMBIENT_TOUR[(step - 1) % AMBIENT_TOUR.len()]
            }
        };
        let glide = if self.preferences.reduced_motion {
            1.
        } else {
            ease(
                ((elapsed - step as f32 * AMBIENT_DRIFT_EVERY) / AMBIENT_DRIFT_GLIDE).clamp(0., 1.),
            )
        };
        (stop(step - 1), stop(step), glide)
    }

    fn ambient_fading(&self) -> bool {
        let Some(elapsed) = self.ambient_elapsed() else {
            return false;
        };
        !self.preferences.reduced_motion
            && (elapsed < AMBIENT_DIM_START + AMBIENT_DIM_FADE
                || (elapsed >= AMBIENT_DRIFT_EVERY
                    && elapsed % AMBIENT_DRIFT_EVERY < AMBIENT_DRIFT_GLIDE))
    }

    /// Whether Luma should keep LG's screen saver away: the ambient screen is on and has not
    /// yet run for its hand-off time (if it has one).
    pub fn ambient_holds_screen_saver(&self) -> bool {
        self.preferences.ambient_minutes > 0
            && match (self.ambient, self.preferences.screen_saver_hold.duration()) {
                (Some(since), Some(handoff)) => since.elapsed() < handoff,
                _ => true,
            }
    }

    /// Home's lifecycle relaunch returns directly to Home, even from an overlay.
    pub fn return_home(&mut self) -> Vec<Effect> {
        // Commit keyboard drafts before open() clears their settings subpage.
        let pending = self.finish_text_input();
        self.recents.pending = None;
        self.recents.visibility = 0.;
        self.recents.closing_focus = None;
        self.wallpaper_upload = None;
        self.pointer = false;
        self.pressed = None;
        self.open(0);
        self.home_scroll = 0.;
        self.focus = self.first_content();
        self.settle_focus = !matches!(self.focus, Target::App(_));
        pending
    }

    /// The quick settings buttons switched on, in panel order.
    pub fn quick_keys(&self) -> Vec<crate::model::QuickKey> {
        use crate::model::QuickKey;
        QuickKey::ALL
            .into_iter()
            .filter(|key| self.preferences.quick_shown(*key))
            .filter(|key| *key != QuickKey::Inputs || !self.input_choices().is_empty())
            .filter(|key| *key != QuickKey::Videos || !self.screensavers.videos.is_empty())
            .filter(|key| *key != QuickKey::QuickMenu || self.inventory.quick_menu)
            .collect()
    }

    /// The Screensaver videos should be read now (once per ask).
    pub fn take_screensavers(&mut self) -> bool {
        std::mem::take(&mut self.screensavers_wanted)
    }

    /// The Screensaver library was read. A failed read keeps the list already known; the list
    /// open on screen keeps its focus in range.
    pub fn screensavers_loaded(&mut self, result: Result<crate::plex::Screensavers, String>) {
        let Ok(screensavers) = result else {
            return;
        };
        if self.screensavers == screensavers {
            return;
        }
        self.screensavers = screensavers;
        self.dirty = true;
        let count = self.screensavers.videos.len();
        if matches!(self.overlay, Some(Overlay::Videos)) {
            if count == 0 {
                self.overlay = Some(Overlay::Quick);
                self.focus = self
                    .quick_keys()
                    .first()
                    .map_or(Target::QuickAll, |key| Target::Quick(*key));
            } else if let Target::VideoPick(index) = self.focus {
                self.focus = Target::VideoPick(index.min(count - 1));
            }
        } else if matches!(self.overlay, Some(Overlay::Quick))
            && self.focus == Target::Quick(crate::model::QuickKey::Videos)
            && count == 0
        {
            self.focus = self
                .quick_keys()
                .first()
                .map_or(Target::QuickAll, |key| Target::Quick(*key));
        }
    }

    /// Plays a Screensaver video: the player that takes Plex launch links, Shex first.
    fn play_screensaver(&mut self, index: usize) -> Vec<Effect> {
        let Some(video) = self.screensavers.videos.get(index) else {
            return vec![];
        };
        let player = [PLYNUVIO_APP, PLXNATIVE_APP]
            .into_iter()
            .find(|id| self.inventory.apps.iter().any(|app| app.id == *id));
        let Some(player) = player else {
            self.notify(self.preferences.language.t("screensaverNeedsPlayer"));
            return vec![];
        };
        let params = serde_json::json!({"plex": {
            "server": self.screensavers.server,
            "ratingKey": video.key,
            "action": "play",
        }});
        self.overlay = None;
        self.panel_started = None;
        self.focus = Target::Nav(2);
        self.dirty = true;
        vec![Effect::LaunchTitle(player.into(), params)]
    }

    /// The gear opens the quick settings panel.
    pub fn open_quick(&mut self) -> Vec<Effect> {
        self.screensavers_wanted = true;
        self.overlay = Some(Overlay::Quick);
        self.focus = self
            .quick_keys()
            .first()
            .map_or(Target::QuickAll, |key| Target::Quick(*key));
        self.pressed = None;
        self.panel_started = (!self.preferences.reduced_motion).then(Instant::now);
        self.dirty = true;
        vec![]
    }

    fn close_quick(&mut self) {
        self.overlay = None;
        self.panel_started = None;
        self.focus = Target::Nav(2);
        self.pressed = None;
        self.dirty = true;
    }

    /// Settings and the app drawer lay the wallpaper soft or dimmed behind themselves, except
    /// Settings → Background, where the wallpapers are chosen and shown as they are (1.31.0).
    pub fn backdrop_wanted(&self) -> bool {
        self.preferences.menu_backdrop != crate::model::MenuBackdrop::AsIs
            && match self.page {
                Page::Home => false,
                Page::Apps => true,
                Page::Settings => self.section != BACKGROUND_SECTION,
            }
    }

    /// How far the menu backdrop is in, 0 to 1: it eases in and out over `BACKDROP_FADE`, and
    /// changes at once with reduced motion.
    pub fn backdrop_mix(&self) -> f32 {
        let (wanted, from, since) = self.backdrop;
        let target = if wanted { 1. } else { 0. };
        if self.preferences.reduced_motion {
            return target;
        }
        let t = (since.elapsed().as_secs_f32() / BACKDROP_FADE.as_secs_f32()).min(1.);
        let eased = 1. - (1. - t) * (1. - t);
        from + (target - from) * eased
    }

    fn backdrop_fading(&self) -> bool {
        let (wanted, from, since) = self.backdrop;
        !self.preferences.reduced_motion
            && since.elapsed() < BACKDROP_FADE
            && from != if wanted { 1. } else { 0. }
    }

    /// Starts easing in the page just entered (not with reduced motion).
    fn ease_in_page(&mut self) {
        self.page_motion = (!self.preferences.reduced_motion).then(|| (self.page, Instant::now()));
    }

    /// How far the page just entered has eased in, 0 to 1, while it does.
    pub fn page_motion_progress(&self) -> Option<(Page, f32)> {
        self.page_motion
            .map(|(page, since)| (page, (since.elapsed().as_secs_f32() / PAGE_MOTION).min(1.)))
    }

    /// Down past Home's last row (or the "More apps" hint): the app drawer, which is the Apps
    /// page, eases up over the wallpaper. Back or Up from its top row returns to the favourite.
    pub fn open_drawer(&mut self) {
        let from = matches!(self.focus, Target::App(_)).then(|| self.focus.clone());
        self.open(1);
        self.ease_in_page();
        self.focus = self.first_content();
        self.drawer_return = from;
        if self.preferences.spotlight && self.preferences.spotlight_first {
            // The rows load from the main loop (take_spotlight_load).
            self.use_feed(false);
            self.spotlight_open = true;
            let column = self.spotlight.columns.first().copied().unwrap_or(0);
            self.focus = self.spotlight_card(0, column);
        }
    }

    /// Spotlight is showing with no fresh rows and none on the way: start loading (once).
    /// The showcase's details still to fetch: the chosen card, its neighbours and the card
    /// below it. Each card is asked for once.
    pub fn take_spotlight_details(&mut self) -> Vec<(String, Option<String>, bool)> {
        if !self.preferences.spotlight_showcase || !self.spotlight_open {
            return Vec::new();
        }
        let (row, column) = self.showcase_card();
        let below = self.spotlight.columns.get(row + 1).copied().unwrap_or(0);
        let mut cards = vec![(row, column), (row, column + 1), (row + 1, below)];
        if column > 0 {
            cards.push((row, column - 1));
        }
        let mut wanted = Vec::new();
        for (row, column) in cards {
            if let Some(item) = self
                .spotlight
                .rows
                .get(row)
                .and_then(|cards| cards.items.get(column))
                && self.spotlight.details_asked.insert(item.key.clone())
            {
                wanted.push((
                    item.key.clone(),
                    item.art_path.clone(),
                    item.summary.is_empty(),
                ));
            }
        }
        wanted
    }

    /// The card the showcase describes: the focused one, or the first row's last-chosen card.
    pub fn showcase_card(&self) -> (usize, usize) {
        match self.focus {
            Target::SpotlightCard(row, column) => (row, column),
            _ => (0, self.spotlight.columns.first().copied().unwrap_or(0)),
        }
    }

    /// A card's details arrived: every copy of it (a title can be in several rows) gets them.
    pub fn spotlight_details(
        &mut self,
        key: &str,
        summary: Option<String>,
        art: Option<std::path::PathBuf>,
    ) {
        for item in self
            .spotlight
            .rows
            .iter_mut()
            .chain(self.parked.rows.iter_mut())
            .flat_map(|row| row.items.iter_mut())
            .filter(|item| item.key == key)
        {
            if let Some(summary) = &summary {
                item.summary = summary.clone();
            }
            if art.is_some() {
                item.art = art.clone();
            }
        }
        self.dirty = true;
    }

    /// The rows showing are missing or stale and none are on the way: load them (once).
    /// `Some(true)` for the Watchlist tab's rows, `Some(false)` for Spotlight's.
    pub fn take_spotlight_load(&mut self) -> Option<bool> {
        let stale = self.spotlight.stale();
        if self.spotlight_tabs()
            && self.spotlight_open
            && self.plex_ready
            && stale
            && !self.spotlight.loading
        {
            self.spotlight.loading = true;
            self.spotlight.error = None;
            return Some(self.watchlist_active);
        }
        None
    }

    /// Makes `spotlight` hold the Watchlist tab's rows (`true`) or Spotlight's (`false`).
    fn use_feed(&mut self, watchlist: bool) {
        if self.watchlist_active != watchlist {
            std::mem::swap(&mut self.spotlight, &mut self.parked);
            self.watchlist_active = watchlist;
        }
    }

    /// The drawer tab of the rows showing: Spotlight (1) or Watchlist (3).
    pub fn feed_tab(&self) -> Target {
        Target::DrawerTab(if self.watchlist_active { 3 } else { 1 })
    }

    /// Leaves the app drawer for Home, on the favourite it was opened from where possible.
    pub fn close_drawer(&mut self) -> Vec<Effect> {
        let back = self.drawer_return.take();
        let effects = self.return_home();
        self.ease_in_page();
        if let Some(target) = back
            && let Target::App(id) = &target
            && self.apps().iter().any(|app| &app.id == id)
        {
            self.focus = target;
            self.settle_focus = false;
        }
        effects
    }

    pub fn open(&mut self, index: usize) {
        self.weather.cancel_search();
        self.page = match index {
            1 => Page::Apps,
            2 => Page::Settings,
            _ => Page::Home,
        };
        if self.page != Page::Apps {
            self.drawer_return = None;
        }
        self.spotlight_open = false;
        self.focus = Target::Nav(self.page_index());
        self.scroll = 0.;
        if self.page == Page::Home {
            self.scroll_favorites(0.);
        }
        self.query.clear();
        self.filter = 0;
        self.overlay = None;
        self.moving = None;
        self.subpage = None;
        self.panel_started = None;
        // Arriving on Home settles the wallpaper-first rows where Home's focus wants them,
        // even when the pointer clicked the tab: its freeze applies only to rows already on
        // Home, so it must not carry the raised layout over from another page.
        let target = self.landing_resting_target();
        if target != self.landing.1 {
            self.landing = (self.landing(), target, Instant::now());
        }
        self.dirty = true;
    }

    /// What the top bar's Inputs menu lists, by app ID: Live TV, then the inputs not hidden from
    /// it (whatever their Home card mode), plugged-in ones first (port order kept within each).
    pub fn input_choices(&self) -> Vec<String> {
        let live = self
            .inventory
            .apps
            .iter()
            .filter(|app| app.id == "com.webos.app.livetv")
            .map(|app| app.id.clone());
        let (plugged, rest): (Vec<_>, Vec<_>) = self
            .inventory
            .inputs
            .iter()
            .filter(|input| !self.preferences.inputs_menu_hidden.contains(&input.id))
            .partition(|input| input.connected == Some(true));
        live.chain(
            plugged
                .into_iter()
                .chain(rest)
                .map(|input| input.id.clone()),
        )
        .collect()
    }

    pub fn apps(&self) -> Vec<&App> {
        let ids = self.preferences.favorites(&self.inventory.apps);
        if self.page == Page::Home {
            return ids
                .iter()
                .filter(|id| !self.preferences.hidden.contains(id))
                .filter_map(|id| self.inventory.apps.iter().find(|app| &app.id == id))
                .collect();
        }
        let query = self.query.to_lowercase();
        let mut apps: Vec<_> = self
            .inventory
            .apps
            .iter()
            .filter(|app| {
                self.preferences.hidden.contains(&app.id) == (self.filter == 5)
                    && (self.filter == 0
                        || self.filter == 5
                        || app.category == CATEGORIES[self.filter - 1])
                    && (app.title.to_lowercase().contains(&query)
                        || self
                            .preferences
                            .app_name(&app.id)
                            .is_some_and(|name| name.to_lowercase().contains(&query)))
            })
            .collect();
        // Each key is built once per app instead of on every comparison (upstream aa007ba).
        apps.sort_by_cached_key(|app| {
            let rank = ids
                .iter()
                .position(|id| id == &app.id)
                .unwrap_or(usize::MAX);
            let usage = match self.preferences.app_sorting {
                crate::model::AppSorting::Alphabetical => 0,
                crate::model::AppSorting::Usage => self
                    .preferences
                    .app_launch_counts
                    .get(&app.id)
                    .copied()
                    .unwrap_or(0),
            };
            (
                rank,
                std::cmp::Reverse(usage),
                self.preferences.app_title(app).to_lowercase(),
                app.id.as_str(),
            )
        });
        apps
    }

    /// Counts successful app launches only (never inputs, shortcuts or preview cards) for the
    /// "Most used" drawer order. Counting runs in both orders so switching later has history.
    pub fn record_app_launch(&mut self, id: &str) -> Vec<Effect> {
        if !self.inventory.apps.iter().any(|app| app.id == id)
            || crate::scroll_preview::is_placeholder(id)
            || self.preferences.custom_tile(id).is_some()
        {
            return vec![];
        }
        let count = self
            .preferences
            .app_launch_counts
            .entry(id.into())
            .or_default();
        *count = count.saturating_add(1);
        vec![Effect::Save]
    }

    /// With the wallpaper-first Home on, the favourites sit lower while focus is in the header
    /// of Home; moving down into them slides them up to their usual place.
    fn landing_target(&self) -> f32 {
        // Pointer focus must not slide its hit target away. Remote navigation resumes the
        // focus-led transition; overlays and move mode still use the normal layout.
        if self.preferences.landing_layout
            && self.page == Page::Home
            && self.overlay.is_none()
            && self.moving.is_none()
            && self.pointer
        {
            return self.landing.1;
        }
        self.landing_resting_target()
    }

    /// Where the rows rest for the current page and focus, ignoring the pointer freeze.
    fn landing_resting_target(&self) -> f32 {
        // With no input cards below the favourites there is nothing to make room for, so the
        // row stays lowered when focus moves into it.
        let lowered = self.preferences.landing_layout
            && self.page == Page::Home
            && matches!(
                self.overlay,
                None | Some(Overlay::Quick | Overlay::Inputs | Overlay::Videos)
            )
            && self.moving.is_none()
            && (matches!(
                self.focus,
                Target::Nav(_)
                    | Target::TvSettings
                    | Target::InputsButton
                    | Target::Quick(_)
                    | Target::QuickAll
                    | Target::InputPick(_)
                    | Target::VideoPick(_)
            ) || !self.home_inputs_shown());
        if lowered { 1. } else { 0. }
    }

    /// Whether Home shows any input cards below the favourites.
    fn home_inputs_shown(&self) -> bool {
        self.inventory
            .inputs
            .iter()
            .any(|input| self.preferences.input_visible(input))
    }

    /// 0 in the usual layout, 1 fully lowered; eased while it slides.
    pub fn landing(&self) -> f32 {
        let (from, to, start) = self.landing;
        if self.preferences.reduced_motion {
            return to;
        }
        let t = (start.elapsed().as_secs_f32() / LANDING_SECONDS).min(1.);
        from + (to - from) * (1. - (1. - t).powi(3))
    }

    pub fn content_viewport(&self) -> Rect {
        Rect::new(64., 108.8, 1792., 1080. - 108.8)
    }

    pub(crate) fn scroll_bottom(&self) -> f32 {
        let viewport = self.content_viewport();
        viewport.y + viewport.h
            - if self.page == Page::Settings {
                if self.subpage == Some(Subpage::Language)
                    || (self.section == 1 && self.subpage.is_none())
                {
                    SETTINGS_LIST_BOTTOM_PADDING
                } else {
                    SETTINGS_BOTTOM_PADDING
                }
            } else {
                12.
            }
    }

    pub fn favorites_viewport(&self) -> Rect {
        let content = self.content_viewport();
        let left = if self.home_scroll > 0. {
            HOME_FADE_LEFT
        } else {
            0.
        };
        Rect::new(left, content.y, HOME_FADE_RIGHT - left, content.h)
    }

    pub fn apps_viewport(&self) -> Rect {
        let content = self.content_viewport();
        Rect::new(content.x, 244.8, content.w, content.y + content.h - 244.8)
    }

    pub fn backgrounds_viewport(&self) -> Rect {
        let content = self.content_viewport();
        Rect::new(620., 244.8, 1160., content.y + content.h - 244.8)
    }

    pub fn hit_test(&self, controls: &[Control], x: f32, y: f32) -> Option<Target> {
        controls
            .iter()
            .rev()
            .find(|control| {
                let viewport =
                    if self.page == Page::Home && matches!(control.target, Target::App(_)) {
                        self.favorites_viewport()
                    } else if matches!(control.target, Target::Background(_)) {
                        self.backgrounds_viewport()
                    } else if self.page == Page::Apps {
                        self.apps_viewport()
                    } else {
                        self.content_viewport()
                    };
                control.rect.contains(x, y) && (!control.scrollable || viewport.contains(x, y))
            })
            .map(|control| control.target.clone())
    }

    /// Returns whether this wheel event scrolled favorites, so a pending card press is cancelled.
    pub fn wheel_scroll(
        &mut self,
        controls: &[Control],
        position: Option<(f32, f32)>,
        x: i32,
        y: i32,
    ) -> bool {
        let backgrounds =
            self.page == Page::Settings && self.section == 1 && self.subpage.is_none();
        if backgrounds && position.is_some_and(|(x, y)| !self.backgrounds_viewport().contains(x, y))
        {
            return false;
        }
        let over_favorites = self.page == Page::Home
            && position.is_some_and(|(x, y)| {
                self.favorites_viewport().contains(x, y)
                    && controls.iter().any(|control| {
                        matches!(control.target, Target::App(_)) && control.rect.contains(x, y)
                    })
            });
        let favorites = self.page == Page::Home && (x != 0 || over_favorites);
        if favorites {
            self.scroll_favorites((if x != 0 { x } else { -y }) as f32 * HOME_TILE_PITCH);
        } else {
            let bottom = self.scroll_bottom();
            let max = controls
                .iter()
                .filter(|c| {
                    c.scrollable && (!backgrounds || matches!(c.target, Target::Background(_)))
                })
                .map(|c| c.rect.y + c.rect.h + self.scroll - bottom)
                .fold(0., f32::max);
            self.scroll = (self.scroll - y as f32 * 90.).clamp(0., max.max(0.));
        }
        self.pointer = true;
        self.dirty = true;
        favorites
    }

    pub fn scroll_favorites(&mut self, delta: f32) {
        let count = self
            .preferences
            .favorites(&self.inventory.apps)
            .iter()
            .filter(|id| {
                !self.preferences.hidden.contains(id)
                    && self.inventory.apps.iter().any(|app| &app.id == *id)
            })
            .count();
        let content = if count == 0 {
            0.
        } else {
            (count - 1) as f32 * HOME_TILE_PITCH + HOME_TILE_WIDTH
        };
        let max = (content - (HOME_STRIP_RIGHT - HOME_STRIP_LEFT)).max(0.);
        let next = (self.home_scroll + delta).clamp(0., max);
        if next != self.home_scroll {
            self.home_scroll = next;
            self.dirty = true;
        }
    }

    pub fn set_inventory(&mut self, next: Inventory, warning: Option<String>) {
        self.inventory.apps = next.apps;
        self.inventory.quick_menu = next.quick_menu;
        self.sync_custom_tiles();
        if let Some(warning) = warning {
            self.notify(warning);
        } else {
            self.inventory.inputs = next.inputs;
        }
        self.loading = false;
        self.error = None;
        self.inventory_failures = 0;
        self.dirty = true;
        self.reconcile_focus();
        self.settle_home_focus();
    }

    /// Moves a cold start's tab-bar focus onto the first app once apps exist. Pressing anything
    /// first, or being anywhere but Home without an overlay, leaves focus alone.
    fn settle_home_focus(&mut self) {
        if !self.settle_focus || self.page != Page::Home || self.overlay.is_some() {
            return;
        }
        if !matches!(self.focus, Target::Nav(0) | Target::Browse | Target::Retry) {
            self.settle_focus = false;
            return;
        }
        self.home_scroll = 0.;
        if let first @ Target::App(_) = self.first_content() {
            self.focus = first;
            self.settle_focus = false;
        }
    }

    /// Replace only input status; leave installed apps, artwork and saved preferences alone.
    pub fn set_inputs(&mut self, inputs: Vec<crate::model::Input>) {
        if self.inventory.inputs == inputs {
            return;
        }
        self.inventory.inputs = inputs;
        self.dirty = true;
        self.reconcile_focus();
        let missing = |id: &str| !self.inventory.inputs.iter().any(|input| input.id == id);
        if self.page == Page::Settings
            && (matches!(&self.subpage, Some(Subpage::Input(id) | Subpage::InputIcons(id)) if missing(id))
                || matches!(&self.focus, Target::InputMode(id) if missing(id)))
        {
            self.subpage = Some(Subpage::Inputs);
            self.scroll = 0.;
            self.focus = self
                .inventory
                .inputs
                .first()
                .map_or(Target::Sidebar(WIDGETS_SECTION), |input| {
                    Target::InputMode(input.id.clone())
                });
        }
    }

    /// A failed inventory load. Right after a cold boot, or when the TV is short of memory, the
    /// Homebrew service that reads the inventory can take longer than one request allows. While
    /// no apps are shown yet, the screen keeps loading and the caller retries after the returned
    /// delay; the error and its Retry button only appear once those retries are used up.
    /// Custom tiles come from preferences, not the TV, so they don't count as loaded apps.
    pub fn inventory_failed(&mut self, error: String) -> Option<Duration> {
        self.dirty = true;
        let no_tv_apps = self
            .inventory
            .apps
            .iter()
            .all(|app| app.id.starts_with(CUSTOM_TILE_PREFIX));
        if no_tv_apps && self.inventory_failures < INVENTORY_RETRIES {
            self.inventory_failures += 1;
            return Some(INVENTORY_RETRY_DELAY);
        }
        self.inventory_failures = 0;
        self.loading = false;
        self.error = Some(error);
        None
    }

    /// Custom webhook tiles are never read from the TV. They are merged into
    /// the inventory on every refresh and edit, so favoriting, hiding and
    /// search treat them like any other app.
    pub fn sync_custom_tiles(&mut self) {
        self.inventory
            .apps
            .retain(|app| !app.id.starts_with(CUSTOM_TILE_PREFIX));
        self.inventory.apps.extend(self.preferences.custom_apps());
        self.dirty = true;
    }

    pub fn reconcile_focus(&mut self) {
        if self.page == Page::Home {
            self.scroll_favorites(0.);
        }
        if let Target::App(id) = &self.focus
            && !self.apps().iter().any(|app| &app.id == id)
        {
            self.focus = self.first_content();
        }
        if let Target::Input(id) = &self.focus
            && !self
                .inventory
                .inputs
                .iter()
                .any(|input| &input.id == id && self.preferences.input_visible(input))
        {
            self.focus = self.first_content();
        }
    }

    pub fn first_content(&self) -> Target {
        match self.page {
            Page::Home => self
                .apps()
                .get(((self.home_scroll - 0.01).max(0.) / HOME_TILE_PITCH).ceil() as usize)
                .map(|app| Target::App(app.id.clone()))
                .unwrap_or(if self.error.is_some() {
                    Target::Retry
                } else {
                    Target::Browse
                }),
            Page::Apps => self
                .apps()
                .first()
                .map(|app| Target::App(app.id.clone()))
                .unwrap_or_else(|| self.drawer_top().unwrap_or(Target::Filter(1))),
            Page::Settings => Target::Sidebar(0),
        }
    }

    pub fn focus(&mut self, target: Target, controls: &[Control]) {
        self.pointer = false;
        self.focus = target;
        self.reveal_focus(controls);
        if let Target::Sidebar(section) = self.focus {
            if self.subpage == Some(Subpage::WeatherLocation) {
                self.weather.cancel_search();
            }
            self.section = section;
            self.subpage = None;
        }
        self.dirty = true;
    }

    /// Remote focus is revealed after layout changes, including hide/reorder.
    /// Pointer paths deliberately do not call this method.
    pub fn reveal_focus(&mut self, controls: &[Control]) -> bool {
        let previous = self.scroll;
        let previous_home = self.home_scroll;
        if let Some(control) = controls.iter().find(|c| c.target == self.focus) {
            if self.page == Page::Home && matches!(self.focus, Target::App(_)) {
                if control.rect.x < HOME_STRIP_LEFT {
                    self.home_scroll += control.rect.x - HOME_STRIP_LEFT;
                } else if control.rect.x + control.rect.w > HOME_STRIP_RIGHT {
                    self.home_scroll += control.rect.x + control.rect.w - HOME_STRIP_RIGHT;
                }
            }
            if matches!(
                self.focus,
                Target::Nav(_)
                    | Target::DrawerTab(_)
                    | Target::Filter(_)
                    | Target::ClearFilter
                    | Target::Search
                    | Target::ClearSearch
                    | Target::Sidebar(_)
            ) {
                self.scroll = 0.;
            } else if control.scrollable {
                let top = if matches!(self.focus, Target::Background(_)) {
                    self.backgrounds_viewport().y + 8.
                } else if self.page == Page::Apps {
                    self.apps_viewport().y + 8.
                } else {
                    120.8
                };
                // Where the control ends up once the wallpaper-first Home finished sliding.
                let y = if self.page == Page::Home {
                    control.rect.y - (self.landing() - self.landing_target()) * LANDING_DROP
                } else {
                    control.rect.y
                };
                if y < top {
                    self.scroll = (self.scroll + y - top).max(0.);
                }
                let bottom = self.scroll_bottom();
                if y + control.rect.h > bottom {
                    self.scroll += y + control.rect.h - bottom;
                }
            }
        }
        if self.page == Page::Home {
            self.scroll_favorites(0.);
        }
        if self.scroll != previous || self.home_scroll != previous_home {
            self.dirty = true;
        }
        self.scroll != previous || self.home_scroll != previous_home
    }

    /// Hover and pointer-down must not move the control before pointer-up.
    pub fn pointer_focus(&mut self, target: Target) {
        // Stop an in-flight landing slide at the geometry used for this pointer event,
        // before changing focus. Keep that geometry for hover, down and release.
        let landing = self.landing();
        self.landing = (landing, landing, Instant::now());
        if !self.pointer {
            self.dirty = true;
        }
        self.pointer = true;
        if self.focus == target {
            return;
        }
        // Hovering a sidebar section only highlights it; a click opens it (see activate).
        self.focus = target;
        self.dirty = true;
    }

    /// Whether the drawer shows its category filters and search box.
    /// The drawer shows its Apps | Spotlight tabs.
    pub fn spotlight_tabs(&self) -> bool {
        self.preferences.spotlight && self.page == Page::Apps
    }

    /// Shows the drawer's apps or Spotlight; Spotlight loads its rows when they are missing
    /// or older than a few minutes.
    pub fn select_drawer_tab(&mut self, spotlight: bool) -> Vec<Effect> {
        self.show_feed(spotlight, false)
    }

    /// Shows the Watchlist tab; its rows load when missing or stale.
    pub fn select_watchlist_tab(&mut self) -> Vec<Effect> {
        self.show_feed(true, true)
    }

    /// The rows showing load again if stale (a token just saved, say).
    pub fn reselect_feed(&mut self) -> Vec<Effect> {
        self.show_feed(self.spotlight_open, self.watchlist_active)
    }

    /// Apps (`open` false), or Spotlight's or the Watchlist tab's rows.
    fn show_feed(&mut self, open: bool, watchlist: bool) -> Vec<Effect> {
        let spotlight = open && self.preferences.spotlight;
        if spotlight && self.watchlist_active != watchlist {
            self.use_feed(watchlist);
            self.scroll = 0.;
            self.dirty = true;
        }
        if self.spotlight_open != spotlight {
            self.spotlight_open = spotlight;
            self.scroll = 0.;
            self.dirty = true;
        }
        let stale = self.spotlight.stale();
        if spotlight && self.plex_ready && stale && !self.spotlight.loading {
            self.spotlight.loading = true;
            self.spotlight.error = None;
            return vec![if self.watchlist_active {
                Effect::LoadWatchlist
            } else {
                Effect::LoadSpotlight
            }];
        }
        vec![]
    }

    /// Spotlight's rows arrived (or why not). A failed refresh keeps the rows already shown.
    /// PlxNative's launch params for a card from the user's own server, when PlxNative is
    /// installed: Continue watching plays where it left off, anything else opens its page.
    pub fn plxnative_params(
        &self,
        row: &crate::plex::Row,
        item: &crate::plex::Item,
    ) -> Option<serde_json::Value> {
        // Its own key, or the key of the same title on the user's server.
        let key = Some(item.key.as_str())
            .filter(|key| crate::plex::library_key(key))
            .or(item.library_key.as_deref())?;
        self.inventory
            .apps
            .iter()
            .any(|app| app.id == PLXNATIVE_APP)
            .then(|| {
                let action = if row.title == crate::plex::CONTINUE_WATCHING {
                    "play"
                } else {
                    "open"
                };
                serde_json::json!({"plex": {"ratingKey": key, "action": action}})
            })
    }

    /// Where a card opens: in a service's own row, that service; otherwise a title on the
    /// user's own server opens in PlxNative, then the best of their services; failing those,
    /// PlxNative for library titles in a service's row, else Plex.
    pub fn card_destination<'a>(
        &self,
        row: &crate::plex::Row,
        item: &'a crate::plex::Item,
    ) -> CardDestination<'a> {
        let plxnative = self.plxnative_params(row, item);
        if row.service.is_none()
            && let Some(params) = plxnative.clone()
        {
            return CardDestination::PlxNative(params);
        }
        if let Some((offer, app)) = self.card_offer(row, item) {
            return CardDestination::Service(offer, app);
        }
        match plxnative {
            Some(params) => CardDestination::PlxNative(params),
            None if self.nuvio_opens(item) && self.preferences.spotlight_nuvio => {
                CardDestination::Nuvio(item.key.clone())
            }
            None => CardDestination::Plex,
        }
    }

    /// Whether Nuvio can open this card: it's installed and the card is a Discover title not
    /// on the user's server (Nuvio finds it by its TMDB id).
    pub fn nuvio_opens(&self, item: &crate::plex::Item) -> bool {
        item.library_key.is_none()
            && crate::plex::discover_key(&item.key)
            && self.inventory.apps.iter().any(|app| app.id == NUVIO_APP)
    }

    /// Nuvio's launch params for a TMDB title.
    pub fn nuvio_params(show: bool, tmdb: u64) -> serde_json::Value {
        let base: u64 = if show { 2_000_000_000 } else { 1_000_000_000 };
        serde_json::json!({"plex": {"ratingKey": (base + tmdb).to_string(), "action": "open"}})
    }

    /// Asks for a Discover title's TMDB id; `nuvio_tmdb` opens it once it arrives.
    fn open_in_nuvio_later(&mut self, key: String) {
        self.seerr_asks.push(SeerrAsk::Tmdb(key.clone()));
        self.nuvio_pending = Some(key);
    }

    /// The TMDB id of the title waiting for Nuvio: open it there, or in Plex if Plex didn't know it.
    pub fn nuvio_tmdb(&mut self, key: &str, tmdb: Result<(bool, u64), String>) -> Vec<Effect> {
        if self.nuvio_pending.as_deref() != Some(key) {
            return vec![];
        }
        self.nuvio_pending = None;
        match tmdb {
            Ok((show, id)) => vec![Effect::LaunchTitle(
                NUVIO_APP.into(),
                Self::nuvio_params(show, id),
            )],
            Err(error) => {
                self.notify(error);
                vec![Effect::Launch(PLEX_APP.to_string())]
            }
        }
    }

    /// The first of a card's services whose app is installed, with that app's id.
    /// In a service's own row (Trending on Peacock, the networks' row) only that service counts:
    /// a title not on it opens as a Plex title.
    pub fn card_offer<'a>(
        &self,
        row: &crate::plex::Row,
        item: &'a crate::plex::Item,
    ) -> Option<(&'a crate::plex::Offer, String)> {
        item.offers
            .iter()
            .filter(|offer| match row.service {
                Some(crate::plex::YOUTUBE_TV) => offer.app_title == "YouTube TV",
                Some(service) => offer.brand == Some(service),
                None => true,
            })
            .find_map(|offer| {
                let installed = |id: &str| self.inventory.apps.iter().any(|app| app.id == id);
                offer
                    .brand
                    .and_then(crate::branding::for_key)
                    .and_then(|brand| brand.ids.iter().find(|id| installed(id)))
                    .map(|id| (*id).to_string())
                    .or_else(|| {
                        self.inventory
                            .apps
                            .iter()
                            .find(|app| app.title.trim().eq_ignore_ascii_case(offer.app_title))
                            .map(|app| app.id.clone())
                    })
                    .map(|app| (offer, app))
            })
    }

    pub fn spotlight_loaded(&mut self, result: Result<Vec<crate::plex::Row>, String>) {
        self.feed_loaded(false, result);
    }

    /// The Watchlist tab's rows arrived (or why not).
    pub fn watchlist_loaded(&mut self, result: Result<Vec<crate::plex::Row>, String>) {
        // "Ready on your services" keeps only titles one of the TV's apps opens directly.
        let result = result.map(|mut rows| {
            for row in &mut rows {
                if row.id == crate::plex::WL_SERVICES {
                    let whole = row.clone();
                    row.items
                        .retain(|item| self.card_offer(&whole, item).is_some());
                }
            }
            rows.retain(|row| !row.items.is_empty());
            rows
        });
        self.feed_loaded(true, result);
    }

    /// Every row one tab could show (id, title), for the row chooser.
    pub fn feed_available(&mut self, watchlist: bool, available: Vec<(String, String)>) {
        if self.watchlist_active == watchlist {
            self.spotlight.available = available;
        } else {
            self.parked.available = available;
        }
        self.dirty = true;
    }

    /// The Watchlist's genre rows that stay off unless the user turns them on.
    pub fn watchlist_genres_off(&mut self, off: Vec<String>) {
        if self.watchlist_active {
            self.spotlight.default_off = off;
        } else {
            self.parked.default_off = off;
        }
        self.dirty = true;
    }

    /// Whether a row in the chooser is on: genre rows Lume leaves off count once turned on.
    pub fn row_shown(&self, id: &str) -> bool {
        let id = id.to_owned();
        self.preferences.watchlist_genres.contains(&id)
            || (!self.spotlight.default_off.contains(&id)
                && !self.preferences.spotlight_hidden.contains(&id))
    }

    /// Rows for one tab: placed in its own set, showing or parked.
    fn feed_loaded(&mut self, watchlist: bool, result: Result<Vec<crate::plex::Row>, String>) {
        let showing = self.watchlist_active == watchlist;
        if !showing {
            std::mem::swap(&mut self.spotlight, &mut self.parked);
        }
        self.rows_loaded(result, showing);
        if !showing {
            std::mem::swap(&mut self.spotlight, &mut self.parked);
        }
    }

    /// Rows arrived for the set in `spotlight`; `showing` when they are the ones on screen.
    fn rows_loaded(&mut self, result: Result<Vec<crate::plex::Row>, String>, showing: bool) {
        // A load answers more than once (again as posters and services arrive): count it once.
        let first = std::mem::replace(&mut self.spotlight.loading, false);
        self.spotlight.loaded = Some(Instant::now());
        match result {
            Ok(mut rows) => {
                // B258: with only the home server away, its last rows (Continue watching, the
                // library's) stay until it answers, and the load is asked again soon.
                let away = rows.iter().any(|row| row.id == crate::plex::SERVER_AWAY);
                rows.retain(|row| row.id != crate::plex::SERVER_AWAY);
                if away {
                    let kept: Vec<crate::plex::Row> = self
                        .spotlight
                        .rows
                        .iter()
                        .filter(|old| !rows.iter().any(|new| new.id == old.id))
                        .cloned()
                        .collect();
                    rows.extend(kept);
                    self.spotlight.failures += u32::from(first);
                } else {
                    self.spotlight.failures = 0;
                }
                // Details already fetched for the showcase carry over to the new rows.
                let known: std::collections::HashMap<String, (String, Option<std::path::PathBuf>)> =
                    self.spotlight
                        .rows
                        .iter()
                        .flat_map(|row| &row.items)
                        .map(|item| (item.key.clone(), (item.summary.clone(), item.art.clone())))
                        .collect();
                for item in rows.iter_mut().flat_map(|row| row.items.iter_mut()) {
                    if let Some((summary, art)) = known.get(&item.key) {
                        if item.summary.is_empty() {
                            item.summary = summary.clone();
                        }
                        if item.art.is_none() {
                            item.art = art.clone();
                        }
                    }
                }
                let order: Vec<String> = self
                    .spotlight_arrangement()
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect();
                rows.sort_by_key(|row| {
                    order
                        .iter()
                        .position(|id| *id == row.id)
                        .unwrap_or(usize::MAX)
                });
                self.spotlight.columns = rows
                    .iter()
                    .enumerate()
                    .map(|(index, row)| {
                        let column = self.spotlight.columns.get(index).copied().unwrap_or(0);
                        column.min(row.items.len().saturating_sub(1))
                    })
                    .collect();
                self.spotlight.rows = rows;
                self.spotlight.error = None;
                // Focus left on a card that no longer exists moves to the nearest one.
                if showing && let Target::SpotlightCard(row, column) = self.focus {
                    self.focus = self.spotlight_card(row.min(self.spotlight.rows.len()), column);
                }
            }
            Err(error) => {
                self.spotlight.error = Some(error);
                self.spotlight.failures += u32::from(first);
            }
        }
        self.dirty = true;
    }

    /// Whether the music should be heard now: on, not paused, and on the right screen.
    pub fn music_audible(&self) -> bool {
        use crate::model::MusicWhen;
        self.preferences.music
            && !self.music_paused
            && match self.preferences.music_when {
                MusicWhen::Both => true,
                MusicWhen::Home => self.ambient.is_none(),
                MusicWhen::Ambient => self.ambient.is_some(),
            }
    }

    /// The now-playing line under the weather (it needs the glass clock's block).
    pub fn music_line_shown(&self) -> bool {
        self.preferences.music
            && self.preferences.glass_clock
            && self.preferences.music_display == crate::model::MusicDisplay::NowPlaying
    }

    /// The note by the gear, when the music shows that way (or can't show as a line).
    pub fn music_note_shown(&self) -> bool {
        self.preferences.music && self.page == Page::Home && !self.music_line_shown()
    }

    /// Arrows on the music controls and the note. Left and Right walk back, play, next and
    /// settings; Up leaves for the gear (or the note above the opened controls); Down goes
    /// to the favourites.
    fn music_direction(&mut self, direction: Direction, controls: &[Control]) -> Option<()> {
        match self.focus {
            Target::Music(index) => {
                match direction {
                    Direction::Left if index > 0 => self.focus(Target::Music(index - 1), controls),
                    Direction::Right if index < 6 => self.focus(Target::Music(index + 1), controls),
                    Direction::Left | Direction::Right => {}
                    Direction::Up if self.music_panel => {
                        self.music_panel = false;
                        self.focus(Target::MusicNote, controls);
                    }
                    Direction::Up => self.focus(Target::Nav(2), controls),
                    Direction::Down => {
                        self.music_panel = false;
                        self.focus(self.first_content(), controls);
                    }
                }
                Some(())
            }
            Target::MusicSourceItem(index) => {
                let count = self.music_sources().len();
                match direction {
                    Direction::Up if index > 0 => {
                        self.focus = Target::MusicSourceItem(index - 1);
                        self.dirty = true;
                    }
                    Direction::Up => self.close_music_sources(),
                    Direction::Down if index + 1 < count => {
                        self.focus = Target::MusicSourceItem(index + 1);
                        self.dirty = true;
                    }
                    _ => {}
                }
                Some(())
            }
            Target::MusicNote => {
                match direction {
                    Direction::Right => self.focus(Target::Nav(2), controls),
                    Direction::Down => self.focus(self.first_content(), controls),
                    Direction::Left | Direction::Up => {}
                }
                Some(())
            }
            Target::Nav(2)
                if self.page == Page::Home
                    && matches!(direction, Direction::Left)
                    && self.music_note_shown() =>
            {
                self.focus(Target::MusicNote, controls);
                Some(())
            }
            // Down from the gear returns to the music controls it was reached from.
            Target::Nav(2)
                if self.page == Page::Home
                    && matches!(direction, Direction::Down)
                    && self.music_line_shown()
                    && self.ambient.is_none() =>
            {
                self.focus(Target::Music(1), controls);
                Some(())
            }
            _ => None,
        }
    }

    /// The music source chooser's rows: the source each picks (none for a note), its title
    /// and a description.
    pub fn music_sources(&self) -> Vec<(Option<MusicSource>, String, String)> {
        let language = self.preferences.language;
        let mut rows = vec![(
            Some(MusicSource::Library),
            language.t("musicLibrary").to_owned(),
            language.t("musicLibraryHint").to_owned(),
        )];
        let songs =
            |count: u64| language.format("musicPlaylistSongs", &[("count", &count.to_string())]);
        let mut listed = false;
        match &self.music_playlists {
            Some(Ok(playlists)) if !playlists.is_empty() => {
                for playlist in playlists {
                    let source = MusicSource::Playlist {
                        key: playlist.key.clone(),
                        title: playlist.title.clone(),
                    };
                    listed |= source == self.preferences.music_source;
                    rows.push((Some(source), playlist.title.clone(), songs(playlist.count)));
                }
            }
            Some(Ok(_)) => rows.push((
                None,
                language.t("musicPlaylistsNone").to_owned(),
                String::new(),
            )),
            Some(Err(error)) => rows.push((
                None,
                language.t("musicPlaylistsError").to_owned(),
                error.clone(),
            )),
            None => rows.push((
                None,
                language.t("musicPlaylistsLoading").to_owned(),
                String::new(),
            )),
        }
        // The chosen playlist stays listed while the list loads (or if it has gone).
        if let MusicSource::Playlist { title, .. } = &self.preferences.music_source
            && !listed
        {
            rows.insert(
                1,
                (
                    Some(self.preferences.music_source.clone()),
                    title.clone(),
                    language.t("musicPlaylist").to_owned(),
                ),
            );
        }
        for (id, name, style) in crate::music::STATIONS {
            rows.push((
                Some(MusicSource::Radio { id: id.to_owned() }),
                name.to_owned(),
                language.format("musicRadio", &[("style", style)]),
            ));
        }
        rows
    }

    /// The chosen source, short, for its Settings row.
    pub fn music_source_label(&self) -> String {
        match &self.preferences.music_source {
            MusicSource::Library => self.preferences.language.t("musicLibrary").to_owned(),
            MusicSource::Playlist { title, .. } => title.clone(),
            MusicSource::Radio { id } => {
                crate::music::station(id).map_or_else(String::new, |(name, _)| name.to_owned())
            }
        }
    }

    /// Opens the Seerr panel for a Spotlight card: titles not in the library are looked up in
    /// Seerr, so they can be requested.
    fn open_seerr(&mut self, row: usize, column: usize) {
        let Some(item) = self
            .spotlight
            .rows
            .get(row)
            .and_then(|cards| cards.items.get(column))
        else {
            return;
        };
        let owned = crate::plex::library_key(&item.key) || item.library_key.is_some();
        let phase = if owned {
            SeerrPhase::Owned
        } else {
            self.seerr_asks.push(SeerrAsk::Info(item.key.clone()));
            SeerrPhase::Checking
        };
        self.seerr = Some(SeerrPanel {
            key: item.key.clone(),
            title: item.title.clone(),
            phase,
        });
        self.overlay = Some(Overlay::Seerr {
            restore: self.focus.clone(),
        });
        self.focus = Target::SeerrAction(0);
        self.panel_started = (!self.preferences.reduced_motion).then(Instant::now);
        self.dirty = true;
    }

    /// The Seerr panel's buttons, for what Seerr said: request a movie, or a show's latest or
    /// every season, then Close.
    pub fn seerr_actions(&self) -> Vec<SeerrAction> {
        let mut actions = Vec::new();
        if let Some(SeerrPanel {
            phase: SeerrPhase::Ready(info),
            ..
        }) = &self.seerr
        {
            let open = match info.status {
                crate::seerr::Status::New => true,
                crate::seerr::Status::Partly => info.show,
                _ => false,
            };
            if open && info.show {
                if let Some(latest) = info.seasons.last() {
                    actions.push(SeerrAction::Latest(*latest));
                }
                actions.push(SeerrAction::All);
            } else if open {
                actions.push(SeerrAction::Movie);
            }
            if info.status == crate::seerr::Status::Failed {
                actions.push(SeerrAction::Retry);
            }
        }
        if let Some(panel) = &self.seerr
            && matches!(panel.phase, SeerrPhase::Ready(_) | SeerrPhase::Failed(_))
            && crate::plex::discover_key(&panel.key)
            && self.inventory.apps.iter().any(|app| app.id == NUVIO_APP)
        {
            actions.push(SeerrAction::Nuvio);
        }
        actions.push(SeerrAction::Close);
        actions
    }

    /// Work for the background worker, once.
    pub fn take_seerr_asks(&mut self) -> Vec<SeerrAsk> {
        std::mem::take(&mut self.seerr_asks)
    }

    /// Seerr answered about a title: the panel shows what can be done, if it is still open.
    pub fn seerr_info(&mut self, key: &str, info: Result<crate::seerr::Info, String>) {
        if let Some(panel) = self.seerr.as_mut().filter(|panel| panel.key == key) {
            panel.phase = match info {
                Ok(info) => SeerrPhase::Ready(info),
                Err(error) => SeerrPhase::Failed(error),
            };
            self.focus = Target::SeerrAction(0);
            self.dirty = true;
        }
    }

    /// Seerr took (or refused) a request.
    pub fn seerr_requested(&mut self, key: &str, sent: Result<(), String>) {
        let language = self.preferences.language;
        if let Some(panel) = self.seerr.as_mut().filter(|panel| panel.key == key) {
            panel.phase = match sent {
                Ok(()) => SeerrPhase::Sent(language.t("seerrSent").to_owned()),
                Err(error) => SeerrPhase::Failed(error),
            };
            self.focus = Target::SeerrAction(0);
            self.dirty = true;
        }
    }

    fn close_seerr(&mut self) {
        if let Some(Overlay::Seerr { restore }) = self.overlay.take() {
            self.focus = restore;
        }
        self.seerr = None;
        self.panel_started = None;
        self.dirty = true;
    }

    /// Opens the music source dropdown under the music controls, on the source playing.
    fn open_music_sources(&mut self) {
        self.music_sources_open = true;
        self.music_playlists = None;
        self.music_playlists_wanted = true;
        let current = self
            .music_sources()
            .iter()
            .position(|(source, _, _)| source.as_ref() == Some(&self.preferences.music_source))
            .unwrap_or(0);
        self.focus = Target::MusicSourceItem(current);
        self.dirty = true;
    }

    /// Closes the dropdown, back on its button.
    fn close_music_sources(&mut self) {
        if std::mem::take(&mut self.music_sources_open) {
            if matches!(self.focus, Target::MusicSourceItem(_)) {
                self.focus = Target::Music(5);
            }
            self.dirty = true;
        }
    }

    /// Opens the music source chooser, asking Plex for the playlists afresh.
    fn open_music_source(&mut self) {
        self.subpage = Some(Subpage::MusicSource);
        self.music_playlists = None;
        self.music_playlists_wanted = true;
        let current = self
            .music_sources()
            .iter()
            .position(|(source, _, _)| source.as_ref() == Some(&self.preferences.music_source))
            .unwrap_or(0);
        self.focus = Target::Choice(current);
        self.scroll = 0.;
        if !self.preferences.reduced_motion {
            self.panel_started = Some(Instant::now());
        }
        self.dirty = true;
    }

    /// The playlists should be listed now (once per opening of the chooser).
    pub fn take_music_playlists(&mut self) -> bool {
        std::mem::take(&mut self.music_playlists_wanted)
    }

    /// The playlists arrived: the chooser keeps the same source focused.
    pub fn music_playlists_loaded(&mut self, result: Result<Vec<crate::plex::Playlist>, String>) {
        let focused = match self.focus {
            Target::Choice(index) if self.subpage == Some(Subpage::MusicSource) => self
                .music_sources()
                .into_iter()
                .nth(index)
                .and_then(|(source, _, _)| source),
            Target::MusicSourceItem(index) => self
                .music_sources()
                .into_iter()
                .nth(index)
                .and_then(|(source, _, _)| source),
            _ => None,
        };
        let dropdown = matches!(self.focus, Target::MusicSourceItem(_));
        self.music_playlists = Some(result);
        if let Some(focused) = focused
            && let Some(at) = self
                .music_sources()
                .iter()
                .position(|(source, _, _)| source.as_ref() == Some(&focused))
        {
            self.focus = if dropdown {
                Target::MusicSourceItem(at)
            } else {
                Target::Choice(at)
            };
        }
        self.dirty = true;
    }

    /// Opens Spotlight's row chooser in Settings.
    fn open_spotlight_rows(&mut self) {
        self.use_feed(false);
        self.subpage = Some(Subpage::SpotlightRows);
        self.spotlight.moving = None;
        self.focus = Target::SpotlightRowItem(0);
        self.scroll = 0.;
        self.dirty = true;
    }

    /// OK on a row in the chooser: drops a row being moved, otherwise turns it on or off
    /// (Spotlight loads again next time it opens).
    fn toggle_spotlight_row(&mut self, index: usize) -> Vec<Effect> {
        if self.spotlight.moving.take().is_some() {
            self.dirty = true;
            return vec![];
        }
        let Some((id, _)) = self.spotlight_arrangement().into_iter().nth(index) else {
            return vec![];
        };
        if id.starts_with(crate::plex::WL_GENRE) {
            // A genre: on means listed as turned on; off means turned off.
            let shown = self.row_shown(&id);
            let preferences = &mut self.preferences;
            preferences.watchlist_genres.retain(|known| *known != id);
            preferences.spotlight_hidden.retain(|known| *known != id);
            if shown {
                preferences.spotlight_hidden.push(id);
            } else {
                preferences.watchlist_genres.push(id);
            }
        } else {
            let hidden = &mut self.preferences.spotlight_hidden;
            if let Some(at) = hidden.iter().position(|known| *known == id) {
                hidden.remove(at);
            } else {
                hidden.push(id);
            }
        }
        self.spotlight.loaded = None;
        self.dirty = true;
        vec![Effect::Save]
    }

    /// Up, Down, Left and Right in the row chooser. Right picks a row up to move it; Up and
    /// Down then move it; Right, Left or OK drop it. Otherwise Left leaves the chooser.
    fn spotlight_rows_direction(
        &mut self,
        direction: Direction,
        controls: &[Control],
    ) -> Option<Vec<Effect>> {
        let Target::SpotlightRowItem(index) = self.focus else {
            return None;
        };
        let count = self.spotlight_arrangement().len();
        if let Some(moving) = self.spotlight.moving {
            let to = match direction {
                Direction::Up if moving > 0 => moving - 1,
                Direction::Down if moving + 1 < count => moving + 1,
                Direction::Up | Direction::Down => return Some(vec![]),
                Direction::Left | Direction::Right => {
                    self.spotlight.moving = None;
                    self.dirty = true;
                    return Some(vec![]);
                }
            };
            let mut order: Vec<String> = self
                .spotlight_arrangement()
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            order.swap(moving, to);
            // The other tab's rows keep their saved places.
            let others: Vec<String> = self
                .preferences
                .spotlight_order
                .iter()
                .filter(|id| !order.contains(id))
                .cloned()
                .collect();
            order.extend(others);
            self.preferences.spotlight_order = order;
            self.spotlight.moving = Some(to);
            // The rows already loaded take the new order at once.
            let rows = std::mem::take(&mut self.spotlight.rows);
            let loaded = self.spotlight.loaded;
            self.rows_loaded(Ok(rows), true);
            self.spotlight.loaded = loaded;
            self.focus(Target::SpotlightRowItem(to), controls);
            return Some(vec![Effect::Save]);
        }
        match direction {
            Direction::Up if index > 0 => self.focus(Target::SpotlightRowItem(index - 1), controls),
            Direction::Up => self.focus(Target::Nav(2), controls),
            Direction::Down if index + 1 < count => {
                self.focus(Target::SpotlightRowItem(index + 1), controls)
            }
            Direction::Down => {}
            Direction::Right => {
                self.spotlight.moving = Some(index);
                self.dirty = true;
            }
            Direction::Left => self.close_subpage(),
        }
        Some(vec![])
    }

    /// The row chooser's list: every row Plex offers (id, title), in the user's order. Rows the
    /// user hasn't placed yet keep their spot after the row before them in Lume's order.
    pub fn spotlight_arrangement(&self) -> Vec<(String, String)> {
        arrange(&self.spotlight.available, &self.preferences.spotlight_order)
    }

    /// The card at `row` (clamped), at `column` (clamped); the Spotlight tab when empty.
    fn spotlight_card(&self, row: usize, column: usize) -> Target {
        let rows = &self.spotlight.rows;
        if rows.is_empty() {
            return self.feed_tab();
        }
        let row = row.min(rows.len() - 1);
        Target::SpotlightCard(row, column.min(rows[row].items.len().saturating_sub(1)))
    }

    /// Up, Down, Left and Right on the drawer tabs and Spotlight's cards.
    fn spotlight_direction(
        &mut self,
        direction: Direction,
        controls: &[Control],
    ) -> Option<Vec<Effect>> {
        match self.focus.clone() {
            Target::DrawerTab(tab) => {
                // Apps | Spotlight | Watchlist, then the row chooser's button while rows show.
                match (direction, tab) {
                    (Direction::Left, 2) => {
                        let tab = self.feed_tab();
                        self.focus(tab, controls);
                    }
                    (Direction::Left, 3) => {
                        self.focus(Target::DrawerTab(1), controls);
                        return Some(self.select_drawer_tab(true));
                    }
                    (Direction::Left, _) => {
                        self.focus(Target::DrawerTab(0), controls);
                        return Some(self.select_drawer_tab(false));
                    }
                    (Direction::Right, 0) => {
                        self.focus(Target::DrawerTab(1), controls);
                        return Some(self.select_drawer_tab(true));
                    }
                    (Direction::Right, 1) => {
                        self.focus(Target::DrawerTab(3), controls);
                        return Some(self.select_watchlist_tab());
                    }
                    (Direction::Right, 3) if self.spotlight_open => {
                        self.focus(Target::DrawerTab(2), controls);
                    }
                    (Direction::Right, _) => {}
                    (Direction::Up, _) => return Some(self.close_drawer()),
                    (Direction::Down, _) => {
                        let next = if self.spotlight_open {
                            let column = self.spotlight.columns.first().copied().unwrap_or(0);
                            self.spotlight_card(0, column)
                        } else if let Some(top) = self.drawer_top() {
                            top
                        } else if let Some(app) = self.apps().first() {
                            Target::App(app.id.clone())
                        } else {
                            return Some(vec![]);
                        };
                        self.focus(next, controls);
                    }
                }
                Some(vec![])
            }
            Target::SpotlightCard(row, column) => {
                let next = match direction {
                    Direction::Left => self.spotlight_card(row, column.saturating_sub(1)),
                    Direction::Right => self.spotlight_card(row, column + 1),
                    Direction::Up if row == 0 => self.feed_tab(),
                    Direction::Up => {
                        let column = self.spotlight.columns.get(row - 1).copied().unwrap_or(0);
                        self.spotlight_card(row - 1, column)
                    }
                    Direction::Down if row + 1 < self.spotlight.rows.len() => {
                        let column = self.spotlight.columns.get(row + 1).copied().unwrap_or(0);
                        self.spotlight_card(row + 1, column)
                    }
                    Direction::Down => return Some(vec![]),
                };
                if let Target::SpotlightCard(row, column) = next
                    && let Some(remembered) = self.spotlight.columns.get_mut(row)
                {
                    *remembered = column;
                }
                self.focus(next, controls);
                Some(vec![])
            }
            _ => None,
        }
    }

    pub fn drawer_toolbar(&self) -> bool {
        self.preferences.drawer_toolbar
    }

    /// The drawer's top-row control above the first apps, if it shows one. Without the
    /// toolbar only the Hidden pill remains, so hidden apps can still be found and restored.
    pub fn drawer_top(&self) -> Option<Target> {
        if self.drawer_toolbar() {
            Some(Target::Filter(1))
        } else if self.hidden_count() > 0 || self.filter == 5 {
            Some(Target::Filter(5))
        } else {
            None
        }
    }

    pub fn hidden_count(&self) -> usize {
        self.inventory
            .apps
            .iter()
            .filter(|app| self.preferences.hidden.contains(&app.id))
            .count()
    }

    pub fn background_count(&self) -> usize {
        self.background_ids().count()
    }

    /// Whether it is night where the TV is: between today's sunset and sunrise from the
    /// weather service, or 7 pm to 7 am without it.
    /// The time-of-day wash over the wallpaper as colour and opacity: rose around sunrise,
    /// nothing through the day, amber in the golden hour, violet at dusk and deep blue at
    /// night. Follows real sunrise and sunset for the weather location (7:00 and 19:00
    /// without one) and blends smoothly between those moments.
    pub fn wallpaper_tint(&self, now: time::OffsetDateTime) -> Option<(u32, f32)> {
        let strength = self.preferences.wallpaper_tint.alpha();
        if strength == 0. {
            return None;
        }
        let minutes = |unix: i64| {
            time::OffsetDateTime::from_unix_timestamp(unix)
                .ok()
                .map(|at| at.to_offset(now.offset()))
                .map(|at| at.hour() as f32 * 60. + at.minute() as f32)
        };
        let (rise, set) = self
            .sun_times(now)
            .and_then(|(rise, set)| Some((minutes(rise)?, minutes(set)?)))
            .unwrap_or((7. * 60., 19. * 60.));
        const NIGHT: u32 = 0x1b2a6b;
        const ROSE: u32 = 0xff8a8a;
        const AMBER: u32 = 0xffa646;
        const VIOLET: u32 = 0x7b5cc8;
        // (minute of day, colour, share of the full strength), in order through the day.
        let keys = [
            (rise - 50., NIGHT, 1.),
            (rise + 5., ROSE, 0.8),
            (rise + 80., ROSE, 0.),
            (set - 100., AMBER, 0.),
            (set - 25., AMBER, 0.9),
            (set + 20., VIOLET, 0.75),
            (set + 70., NIGHT, 1.),
        ];
        let now = now.hour() as f32 * 60. + now.minute() as f32 + now.second() as f32 / 60.;
        let (color, share) = match keys
            .windows(2)
            .find(|pair| (pair[0].0..pair[1].0).contains(&now))
        {
            Some(pair) => {
                let (from, to) = (pair[0], pair[1]);
                let t = (now - from.0) / (to.0 - from.0);
                // Fade colour across a change of hue; keep it while only the strength moves.
                (mix(from.1, to.1, t), from.2 + (to.2 - from.2) * t)
            }
            None => (NIGHT, 1.),
        };
        (share > 0.005).then_some((color, strength * share))
    }

    /// Today's sunrise and sunset for the weather location: the weather service's times
    /// when it sent them, otherwise calculated from the place's coordinates.
    pub fn sun_times(&self, now: time::OffsetDateTime) -> Option<(i64, i64)> {
        let place = self.preferences.weather_location.as_ref()?;
        self.weather
            .reading(place)
            .and_then(|reading| reading.sun)
            .or_else(|| {
                // The local calendar day, expressed as the UTC date the almanac expects.
                let date = now.date();
                crate::weather::solar_times(place.latitude, place.longitude, date)
            })
    }

    pub fn is_night(&self, now: time::OffsetDateTime) -> bool {
        let minutes = |at: time::OffsetDateTime| at.hour() as i32 * 60 + at.minute() as i32;
        let local = |unix: i64| {
            time::OffsetDateTime::from_unix_timestamp(unix)
                .ok()
                .map(|at| minutes(at.to_offset(now.offset())))
        };
        let sun = self
            .sun_times(now)
            .and_then(|(rise, set)| Some((local(rise)?, local(set)?)));
        let (rise, set) = sun.unwrap_or((7 * 60, 19 * 60));
        let now = minutes(now);
        now < rise || now >= set
    }

    /// Rain or snow to draw over Home's wallpaper: the option is on and the current weather
    /// (WMO code) is drizzle, rain, showers, a storm, or snow.
    pub fn precipitation(&self) -> Option<Precipitation> {
        if !self.preferences.weather_effects
            || self.page != Page::Home
            || !matches!(self.overlay, None | Some(Overlay::Quick))
        {
            return None;
        }
        let place = self.preferences.weather_location.as_ref()?;
        match self.weather.reading(place)?.code {
            51..=67 | 80..=82 | 95..=99 => Some(Precipitation::Rain),
            71..=77 | 85..=86 => Some(Precipitation::Snow),
            _ => None,
        }
    }

    fn night_wallpaper(&self, id: &str) -> bool {
        self.preferences
            .night_wallpapers
            .iter()
            .any(|item| item == id)
    }

    /// Wallpapers for this time of day, or all of them when day and night is off or a set
    /// is empty.
    fn wallpapers_for(&self, night: Option<bool>) -> Vec<String> {
        self.rotation_list(night).1
    }

    /// The list rotation draws from now, with a name for it (its collection and, with day and
    /// night on, which half), so each list keeps its own shuffle.
    fn rotation_list(&self, night: Option<bool>) -> (String, Vec<String>) {
        let usable = |id: &&str| self.deleting_wallpaper.as_deref() != Some(*id);
        // Mix in: alternate, the holiday after anything else and back again.
        let source = match &self.collection.mix {
            Some((holiday, _))
                if self.wallpaper_collection(&self.preferences.background) != holiday
                    && self.collection_size(holiday) > 0 =>
            {
                holiday.as_str()
            }
            _ => self.collection.id.as_str(),
        };
        let mut all: Vec<String> = self
            .collection_ids(source)
            .filter(usable)
            .map(str::to_owned)
            .collect();
        let mut name = source.to_owned();
        if all.is_empty() {
            name = "all".into();
            all = self
                .all_background_ids()
                .filter(usable)
                .map(str::to_owned)
                .collect();
        }
        let Some(night) = night.filter(|_| self.preferences.day_night) else {
            return (name, all);
        };
        let matching: Vec<String> = all
            .iter()
            .filter(|id| self.night_wallpaper(id) == night)
            .cloned()
            .collect();
        if matching.is_empty() {
            (name, all)
        } else {
            (
                format!("{name}|{}", if night { "night" } else { "day" }),
                matching,
            )
        }
    }

    /// Day and night is on and the wallpaper belongs to the other half of the day.
    pub fn day_night_due(&self, now: time::OffsetDateTime) -> bool {
        let night = self.is_night(now);
        self.preferences.day_night
            && self.night_wallpaper(&self.preferences.background) != night
            && self
                .wallpapers_for(Some(night))
                .iter()
                .any(|id| self.night_wallpaper(id) == night)
    }

    /// Advances rotation, or swaps to the right half of day and night, with a crossfade.
    pub fn cycle_wallpaper_at(&mut self, now: time::OffsetDateTime) -> bool {
        let night = self.is_night(now);
        let list = self.rotation_list(Some(night));
        let seed = now.unix_timestamp_nanos() as u64;
        self.cycle_through(list, now.unix_timestamp().max(0) as u64, seed)
    }

    #[cfg(test)]
    pub fn wallpapers_for_test(&self) -> Vec<String> {
        self.wallpapers_for(None)
    }

    #[cfg(test)]
    pub fn cycle_wallpaper(&mut self, now: u64) -> bool {
        let list = self.rotation_list(None);
        self.cycle_through(list, now, now.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    /// Rotation shuffles: every wallpaper of the list once per pass, in random order. Each
    /// list keeps its own pass, so alternating with a holiday collection or between day and
    /// night never restarts at the same first wallpaper.
    fn cycle_through(&mut self, (name, ids): (String, Vec<String>), now: u64, seed: u64) -> bool {
        // Lists that no longer exist (renamed or removed collections) are forgotten.
        let mut queues = std::mem::take(&mut self.preferences.rotation_queue);
        queues.retain(|key, _| {
            *key == name
                || key
                    .split('|')
                    .next()
                    .is_some_and(|source| source == "all" || self.collection_size(source) > 0)
        });
        let queue = queues.entry(name).or_default();
        let next =
            crate::wallpaper_cycle::shuffled(&ids, &self.preferences.background, queue, seed);
        self.preferences.rotation_queue = queues;
        self.preferences.wallpaper_changed = now;
        self.mix_due = false;
        let Some(id) = next else {
            return false;
        };
        self.preferences.splash_background = Some(self.preferences.splash_background().to_owned());
        if self.preferences.reduced_motion {
            self.previous_background = None;
        } else {
            self.previous_background = Some((self.preferences.background.clone(), Instant::now()));
            self.background_fade = CYCLE_FADE;
        }
        self.preferences.background = id;
        self.dirty = true;
        true
    }

    pub fn background_id(&self, index: usize) -> Option<&str> {
        self.background_ids().nth(index)
    }

    /// The collection a wallpaper belongs to: a choice made on the TV, else the one chosen
    /// when it was uploaded, else Photos (always for the built-in wallpapers).
    pub fn wallpaper_collection(&self, id: &str) -> &str {
        if let Some(collection) = self.preferences.wallpaper_collections.get(id) {
            return collection;
        }
        self.wallpapers
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| item.collection.as_deref())
            .unwrap_or(crate::collections::PHOTOS)
    }

    /// The collection the Background gallery shows.
    pub fn gallery_collection(&self) -> &str {
        self.gallery_collection
            .as_deref()
            .unwrap_or(&self.collection.id)
    }

    fn collection_ids<'a>(&'a self, collection: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.all_background_ids()
            .filter(move |id| self.wallpaper_collection(id) == collection)
    }

    pub fn collection_size(&self, collection: &str) -> usize {
        self.collection_ids(collection).count()
    }

    /// Every collection to list: Photos, custom ones (known from wallpapers and schedules),
    /// then the holidays in calendar order, each with its number of wallpapers.
    pub fn collections(&self) -> Vec<(String, usize)> {
        let mut custom: Vec<String> = self
            .all_background_ids()
            .map(|id| self.wallpaper_collection(id))
            .chain(
                self.preferences
                    .collection_schedules
                    .keys()
                    .map(String::as_str),
            )
            .chain(
                self.preferences
                    .created_collections
                    .iter()
                    .map(String::as_str),
            )
            .filter(|id| crate::collections::is_custom(id))
            .map(str::to_owned)
            .collect();
        custom.sort_by_key(|id| id.to_lowercase());
        custom.dedup();
        std::iter::once(crate::collections::PHOTOS.to_string())
            .chain(custom)
            .chain(
                crate::collections::HOLIDAYS
                    .iter()
                    .filter(|_| {
                        self.preferences.holiday_mode != crate::collections::HolidayMode::Off
                    })
                    .map(|(id, _)| (*id).to_string()),
            )
            .map(|id| {
                let size = self.collection_size(&id);
                (id, size)
            })
            .collect()
    }

    /// Discover results arrived (or failed) for a page of the current search.
    pub fn suggestions(
        &mut self,
        page: u32,
        result: Result<Vec<crate::wallpapers::Suggestion>, String>,
    ) {
        if page != self.discover.page {
            return;
        }
        self.discover.loading = false;
        match result {
            Ok(found) => {
                self.discover.exhausted = found.len() < 24;
                let start = self.discover.photos.len();
                for suggestion in found {
                    if !self
                        .discover
                        .photos
                        .iter()
                        .any(|item| item.suggestion.photo.id == suggestion.photo.id)
                    {
                        self.discover.photos.push(SuggestionItem {
                            suggestion,
                            status: SuggestionStatus::Ready,
                        });
                    }
                }
                self.discover.error = None;
                if self.focus == Target::MoreSuggestions
                    && self.subpage == Some(Subpage::Discover)
                    && start < self.discover.photos.len()
                {
                    self.focus = Target::Suggestion(start);
                    // Bring the first new photo fully into view (the card is taller than the
                    // More suggestions button it replaces). Matches discover_page's grid.
                    let bottom = 212. + (start / 4) as f32 * (149. + 44.) + 149. + 30.;
                    let visible = self.scroll_bottom();
                    if bottom - self.scroll > visible {
                        self.scroll = bottom - visible;
                    }
                }
            }
            Err(error) => self.discover.error = Some(error),
        }
        self.dirty = true;
    }

    /// The collection (display name) already holding this Unsplash photo, if any.
    pub fn suggestion_owner(&self, photo: &str) -> Option<String> {
        let item = self
            .wallpapers
            .iter()
            .find(|item| item.unsplash.as_deref() == Some(photo))?;
        Some(crate::collections::name(
            self.wallpaper_collection(&item.id),
        ))
    }

    /// A Discover suggestion was saved as a wallpaper, or failed to be.
    pub fn suggestion_added(&mut self, id: &str, result: Result<(), String>) {
        if let Some(item) = self
            .discover
            .photos
            .iter_mut()
            .find(|item| item.suggestion.photo.id == id)
        {
            item.status = if result.is_ok() {
                SuggestionStatus::Added
            } else {
                SuggestionStatus::Failed
            };
        }
        if let Err(error) = result {
            self.notify(error);
        }
        self.dirty = true;
    }

    /// Custom collections, which can follow a schedule.
    pub fn custom_collections(&self) -> Vec<String> {
        self.collections()
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| crate::collections::is_custom(id))
            .collect()
    }

    /// Works out which collection should be showing; true when that changed.
    pub fn refresh_collection(&mut self, now: time::OffsetDateTime) -> bool {
        let active = crate::collections::active(
            now,
            self.preferences.collection_pick.as_ref(),
            self.preferences.collection_schedules.iter(),
            |id| self.collection_size(id) > 0,
            self.preferences.holiday_mode,
        );
        if active == self.collection {
            return false;
        }
        // A holiday just started mixing in: show one of its wallpapers right away.
        if active.mix.is_some() && active.mix != self.collection.mix {
            self.mix_due = true;
        }
        self.collection = active;
        self.dirty = true;
        true
    }

    /// The wallpaper on screen isn't from the active collection, which has some to show.
    pub fn collection_due(&self) -> bool {
        let current = self.wallpaper_collection(&self.preferences.background);
        let mixed = self
            .collection
            .mix
            .as_ref()
            .is_some_and(|(holiday, _)| holiday == current);
        self.mix_due
            || (current != self.collection.id
                && !mixed
                && self.collection_size(&self.collection.id) > 0)
    }

    /// The gallery: wallpapers of the collection it shows.
    fn background_ids(&self) -> impl Iterator<Item = &str> {
        let collection = self.gallery_collection();
        self.all_background_ids()
            .filter(move |id| self.wallpaper_collection(id) == collection)
    }

    fn all_background_ids(&self) -> impl Iterator<Item = &str> {
        BACKGROUNDS
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| {
                *id == self.preferences.background
                    || !self
                        .preferences
                        .deleted_backgrounds
                        .iter()
                        .any(|deleted| deleted == id)
            })
            .chain(self.wallpapers.iter().map(|item| item.id.as_str()))
    }

    pub fn can_delete_background(&self, id: &str) -> bool {
        id != self.preferences.background && self.background_ids().any(|known| known == id)
    }

    fn background_target(&self, id: &str) -> Target {
        Target::Background(
            self.background_ids()
                .position(|known| known == id)
                .unwrap_or(0),
        )
    }

    pub fn wallpaper_deleted(&mut self, id: String, result: Result<(), String>) {
        if self.deleting_wallpaper.as_deref() != Some(&id) {
            return;
        }
        self.deleting_wallpaper = None;
        if let Err(error) = result {
            eprintln!("Luma background deletion: {error}");
            self.notify(self.preferences.language.t("deleteBackgroundError"));
            return;
        }
        self.finish_background_delete(&id);
    }

    fn finish_background_delete(&mut self, id: &str) {
        let index = self
            .background_ids()
            .position(|known| known == id)
            .unwrap_or(0);
        let focused = match self.focus {
            Target::Background(index) => self.background_id(index).map(str::to_owned),
            _ => None,
        };
        self.wallpapers.retain(|item| item.id != id);
        if BACKGROUNDS.iter().any(|(known, _)| *known == id) {
            self.preferences.deleted_backgrounds.push(id.to_owned());
        }
        if matches!(&self.overlay, Some(Overlay::BackgroundOptions { id: current, .. } | Overlay::BackgroundDelete { id: current, .. }) if current == id)
        {
            self.overlay = None;
            self.panel_started = None;
            self.focus = Target::Background(index.min(self.background_count().saturating_sub(1)));
            self.pointer = false;
        } else if let Some(focused) = focused {
            self.focus = self.background_target(&focused);
        }
        self.pressed = None;
        self.notify(self.preferences.language.t("backgroundDeleted"));
    }

    pub fn set_wallpapers(&mut self, wallpapers: Vec<crate::wallpapers::Wallpaper>) {
        // A newly uploaded ID can sort before existing entries. Keep the focused
        // image, rather than moving the pointer's target to a different photograph.
        let focused_id = if let Target::Background(index) = self.focus {
            self.background_id(index).map(str::to_owned)
        } else {
            None
        };
        self.wallpapers = wallpapers;
        if let Some(
            Overlay::BackgroundOptions { id, restore } | Overlay::BackgroundDelete { id, restore },
        ) = &self.overlay
            && !self.background_ids().any(|known| known == id)
        {
            let index = if let Target::Background(index) = restore {
                *index
            } else {
                0
            };
            self.focus = Target::Background(index.min(self.background_count().saturating_sub(1)));
            self.overlay = None;
            self.panel_started = None;
            self.pressed = None;
            self.pointer = false;
        }
        if let Some(id) = focused_id {
            let index = (0..self.background_count())
                .find(|&i| self.background_id(i) == Some(id.as_str()))
                .unwrap_or(0);
            self.focus = Target::Background(index);
        }
        self.dirty = true;
    }

    fn section_entry(&self) -> Target {
        match self.section {
            1 => Target::Background(
                (0..self.background_count())
                    .position(|index| {
                        self.background_id(index) == Some(self.preferences.background.as_str())
                    })
                    .unwrap_or(0),
            ),
            WIDGETS_SECTION => Target::Setting(1),
            SYSTEM_SECTION if self.available_update.is_some() => Target::InstallUpdate,
            SYSTEM_SECTION => Target::CheckUpdates,
            section => Target::Setting(
                section_rows(section, &self.preferences)
                    .first()
                    .copied()
                    .unwrap_or(0),
            ),
        }
    }

    fn close_subpage(&mut self) {
        if self.subpage == Some(Subpage::WeatherLocation) {
            self.weather.cancel_search();
        }
        self.panel_started = None;
        self.pointer = false;
        self.focus = match self.subpage.take() {
            Some(Subpage::AppNames) => Target::Setting(0),
            Some(Subpage::Greeting) => Target::Widget(0),
            Some(Subpage::Date) => Target::Widget(4),
            Some(Subpage::DateFormat) => {
                self.subpage = Some(Subpage::Date);
                Target::DateFormat
            }
            Some(Subpage::Weather) => Target::Widget(1),
            Some(Subpage::Shortcuts) => Target::Widget(2),
            Some(Subpage::Inputs) => Target::Widget(3),
            Some(Subpage::Clock) => Target::Setting(1),
            Some(Subpage::QuickPanel) => Target::Setting(QUICK_PANEL_ROW),
            Some(Subpage::SpotlightRows) => {
                self.spotlight.moving = None;
                Target::Setting(if self.watchlist_active {
                    WATCHLIST_ROWS_ROW
                } else {
                    SPOTLIGHT_ROWS_ROW
                })
            }
            Some(Subpage::MusicSource) => Target::Setting(MUSIC_SOURCE_ROW),
            Some(Subpage::WallpaperOptions) => Target::WallpaperOptions,
            Some(Subpage::ClockFormat) => {
                self.subpage = Some(Subpage::Clock);
                Target::ClockFormat
            }
            Some(Subpage::TimeFormat) => {
                self.subpage = Some(Subpage::Clock);
                Target::ClockTimeFormat
            }
            Some(Subpage::ClockSize) => {
                self.subpage = Some(Subpage::Clock);
                Target::ClockSize
            }
            Some(Subpage::InputIcons(id)) => {
                self.subpage = Some(Subpage::Input(id));
                Target::InputIcon
            }
            Some(Subpage::Input(id)) => {
                self.subpage = Some(Subpage::Inputs);
                Target::InputMode(id)
            }
            Some(Subpage::WeatherLocation) => {
                self.subpage = Some(Subpage::Weather);
                Target::WeatherLocation
            }
            Some(Subpage::Temperature) => {
                self.subpage = Some(Subpage::Weather);
                Target::WeatherTemperature
            }
            Some(Subpage::Language) => Target::Setting(4),
            Some(Subpage::TextRendering) => Target::Setting(7),
            Some(Subpage::AppUpdates) => Target::Setting(APP_UPDATES_ROW),
            Some(Subpage::Collections | Subpage::MoveCollection(_)) => {
                self.subpage = None;
                Target::WallpaperCollection
            }
            Some(Subpage::Discover) => {
                self.subpage = None;
                Target::DiscoverOpen
            }
            None => Target::Sidebar(self.section),
        };
        self.scroll = 0.;
        self.dirty = true;
    }

    pub fn direction(&mut self, direction: Direction, controls: &[Control]) -> Vec<Effect> {
        self.pointer = false;
        self.dirty = true;
        if self.recents_open() {
            return self.recent_direction(direction);
        }
        if matches!(self.overlay, Some(Overlay::SystemKeyboard)) {
            // The TV keyboard owns its arrows until Done/Back dismisses it.
            return vec![];
        }
        if matches!(
            self.overlay,
            Some(Overlay::WallpaperUpload | Overlay::TileEditor | Overlay::AppManager)
        ) {
            return vec![];
        }
        if let Some(id) = self.moving.clone() {
            let mut ids = self.preferences.favorites(&self.inventory.apps);
            let slots: Vec<_> = ids
                .iter()
                .enumerate()
                .filter_map(|(index, id)| {
                    (!self.preferences.hidden.contains(id)
                        && self.inventory.apps.iter().any(|app| &app.id == id))
                    .then_some(index)
                })
                .collect();
            if let Some(index) = slots.iter().position(|slot| ids[*slot] == id) {
                let next = match direction {
                    Direction::Left => index.saturating_sub(1),
                    Direction::Right => (index + 1).min(slots.len() - 1),
                    _ => index,
                };
                if next != index {
                    ids.swap(slots[index], slots[next]);
                    self.preferences.favorites = Some(ids);
                    self.dirty = true;
                    return vec![Effect::Save];
                }
            }
            return vec![];
        }
        if self.overlay.is_none() {
            if self.page == Page::Home && self.music_direction(direction, controls).is_some() {
                return vec![];
            }
            if self.page == Page::Home
                && let Target::App(id) = &self.focus
            {
                let apps = self.apps();
                if let Some(index) = apps.iter().position(|app| &app.id == id) {
                    match direction {
                        Direction::Left | Direction::Right => {
                            let next = if matches!(direction, Direction::Left) {
                                index.saturating_sub(1)
                            } else {
                                (index + 1).min(apps.len() - 1)
                            };
                            let id = apps[next].id.clone();
                            self.focus(Target::App(id), controls);
                        }
                        Direction::Up => {
                            // Up reaches the music controls under the weather, or the gear
                            // (Luma settings) at the top right.
                            let target = if self.music_line_shown() && self.ambient.is_none() {
                                Target::Music(1)
                            } else {
                                Target::Nav(2)
                            };
                            self.focus(target, controls)
                        }
                        Direction::Down => {
                            let x = controls
                                .iter()
                                .find(|control| control.target == self.focus)
                                .map_or(960., |control| control.rect.center().0);
                            let top = controls
                                .iter()
                                .filter(|control| matches!(control.target, Target::Input(_)))
                                .map(|control| control.rect.y)
                                .fold(f32::INFINITY, f32::min);
                            let next = controls
                                .iter()
                                .filter(|control| {
                                    matches!(control.target, Target::Input(_))
                                        && (control.rect.y - top).abs() < 1.
                                })
                                .min_by(|a, b| {
                                    (a.rect.center().0 - x)
                                        .abs()
                                        .total_cmp(&(b.rect.center().0 - x).abs())
                                })
                                .map(|control| control.target.clone());
                            if let Some(next) = next {
                                self.focus(next, controls);
                            } else {
                                // Nothing below the favourites: Down opens the app drawer.
                                self.open_drawer();
                            }
                        }
                    }
                    return vec![];
                }
            }
            if self.focus == Target::InputsButton {
                match direction {
                    Direction::Left => {}
                    Direction::Right => self.focus(Target::TvSettings, controls),
                    Direction::Up => {}
                    Direction::Down => self.focus(self.first_content(), controls),
                }
                return vec![];
            }
            let setting_rows: Option<&[Target]> = match self.subpage {
                Some(Subpage::Greeting) => Some(&[
                    Target::GreetingToggle,
                    Target::GreetingName,
                    Target::GreetingNameClear,
                ]),
                Some(Subpage::AppNames) => Some(&[Target::AppNamesHome, Target::AppNamesApps]),
                Some(Subpage::Date) => Some(&[Target::DateToggle, Target::DateFormat]),
                Some(Subpage::Clock) => Some(&[
                    Target::ClockFormat,
                    Target::ClockTimeFormat,
                    Target::ClockSize,
                    Target::ClockPosition,
                    Target::ClockStyle,
                ]),
                Some(Subpage::QuickPanel) => Some(&QUICK_TOGGLES),
                _ => None,
            };
            if let Some(rows) = setting_rows
                && let Some(index) = rows.iter().position(|target| *target == self.focus)
            {
                match direction {
                    Direction::Left => self.close_subpage(),
                    Direction::Up => self.focus(
                        if index == 0 {
                            Target::Nav(2)
                        } else {
                            rows[index - 1].clone()
                        },
                        controls,
                    ),
                    Direction::Down if index + 1 < rows.len() => {
                        self.focus(rows[index + 1].clone(), controls)
                    }
                    Direction::Right
                        if matches!(
                            self.focus,
                            Target::GreetingName
                                | Target::ClockFormat
                                | Target::ClockTimeFormat
                                | Target::ClockSize
                                | Target::ClockPosition
                                | Target::ClockStyle
                                | Target::DateFormat
                        ) =>
                    {
                        return self.activate();
                    }
                    _ => {}
                }
                return vec![];
            }
            if let Target::Choice(index) = self.focus {
                let count = match self.subpage {
                    Some(
                        Subpage::ClockFormat
                        | Subpage::TimeFormat
                        | Subpage::Temperature
                        | Subpage::TextRendering,
                    ) => 2,
                    Some(Subpage::InputIcons(_)) => crate::model::INPUT_ICONS.len() + 1,
                    Some(Subpage::Language) => Language::ALL.len(),
                    // The last row makes a new collection.
                    Some(Subpage::Collections) => {
                        self.collections().len() + self.custom_collections().len() + 1
                    }
                    Some(Subpage::MoveCollection(_)) => self.collections().len(),
                    Some(Subpage::ClockSize) => crate::model::ClockSize::ALL.len(),
                    Some(Subpage::DateFormat) => crate::model::DateFormat::ALL.len(),
                    Some(Subpage::MusicSource) => self.music_sources().len(),
                    _ => 3,
                };
                match direction {
                    Direction::Left => self.close_subpage(),
                    Direction::Up => self.focus(
                        if index == 0 {
                            Target::Nav(2)
                        } else {
                            Target::Choice(index - 1)
                        },
                        controls,
                    ),
                    Direction::Down
                        if index + 1 == count
                            && matches!(self.subpage, Some(Subpage::Input(_))) =>
                    {
                        self.focus(Target::InputRename, controls)
                    }
                    Direction::Down => self.focus(Target::Choice((index + 1) % count), controls),
                    Direction::Right => {}
                }
                return vec![];
            }
            if matches!(
                self.focus,
                Target::InputRename
                    | Target::InputNameReset
                    | Target::InputIcon
                    | Target::InputInMenu
            ) {
                let mut rows = vec![Target::InputRename];
                if controls.iter().any(|c| c.target == Target::InputNameReset) {
                    rows.push(Target::InputNameReset);
                }
                rows.push(Target::InputIcon);
                if controls.iter().any(|c| c.target == Target::InputInMenu) {
                    rows.push(Target::InputInMenu);
                }
                let index = rows
                    .iter()
                    .position(|target| *target == self.focus)
                    .unwrap_or(0);
                match direction {
                    Direction::Left => self.close_subpage(),
                    Direction::Up => self.focus(
                        if index == 0 {
                            Target::Choice(2)
                        } else {
                            rows[index - 1].clone()
                        },
                        controls,
                    ),
                    Direction::Down if index + 1 < rows.len() => {
                        self.focus(rows[index + 1].clone(), controls)
                    }
                    Direction::Right if self.focus == Target::InputIcon => return self.activate(),
                    _ => {}
                }
                return vec![];
            }
            if let Target::Sidebar(index) = self.focus {
                match direction {
                    Direction::Right => {
                        // A pointer may have left focus on a section that isn't open yet.
                        if index != self.section {
                            self.section = index;
                            self.subpage = None;
                            self.scroll = 0.;
                        }
                        let entry = if self.section == 1 {
                            Target::UploadWallpaper
                        } else {
                            self.section_entry()
                        };
                        self.focus(entry, controls);
                    }
                    Direction::Up => self.focus(
                        match section_position(index) {
                            0 => Target::Nav(2),
                            position => Target::Sidebar(SECTION_ORDER[position - 1]),
                        },
                        controls,
                    ),
                    Direction::Down => self.focus(
                        Target::Sidebar(
                            SECTION_ORDER[(section_position(index) + 1) % SECTION_ORDER.len()],
                        ),
                        controls,
                    ),
                    Direction::Left => {}
                }
                return vec![];
            }
            if (matches!(
                self.focus,
                Target::TileEditor
                    | Target::Tile(_)
                    | Target::InputMode(_)
                    | Target::WeatherToggle
                    | Target::WeatherLocation
                    | Target::WeatherTemperature
                    | Target::WeatherForecast
                    | Target::Widget(_)
            ) || (matches!(self.focus, Target::Setting(3) | Target::InputsMenu)
                && self.subpage == Some(Subpage::Inputs)))
                && matches!(direction, Direction::Left)
            {
                self.close_subpage();
                return vec![];
            }
            if self.subpage == Some(Subpage::WallpaperOptions)
                && matches!(direction, Direction::Left)
            {
                self.close_subpage();
                return vec![];
            }
            if matches!(
                self.focus,
                Target::Setting(0 | 1 | 4 | 7)
                    | Target::Widget(_)
                    | Target::InputMode(_)
                    | Target::WeatherLocation
                    | Target::WeatherTemperature
            ) && matches!(direction, Direction::Right)
            {
                return self.activate();
            }
            if matches!(
                self.focus,
                Target::Setting(_) | Target::WeatherToggle | Target::WeatherForecast
            ) && matches!(direction, Direction::Right)
            {
                return vec![];
            }
            if let Target::InputMode(id) = &self.focus
                && matches!(direction, Direction::Up)
                && self
                    .inventory
                    .inputs
                    .first()
                    .is_some_and(|input| &input.id == id)
            {
                self.focus(Target::Nav(2), controls);
                return vec![];
            }
            if self.focus == Target::Setting(0) && matches!(direction, Direction::Up) {
                self.focus(Target::Nav(2), controls);
                return vec![];
            }
            if self.focus == Target::WeatherToggle && matches!(direction, Direction::Up) {
                self.focus(Target::Nav(2), controls);
                return vec![];
            }
            if matches!(
                self.focus,
                Target::WeatherQuery | Target::WeatherSearch | Target::WeatherClear
            ) {
                match direction {
                    Direction::Left => {
                        self.close_subpage();
                        return vec![];
                    }
                    Direction::Up => {
                        self.focus(
                            if self.preferences.weather_location.is_some()
                                && self.focus != Target::WeatherClear
                            {
                                Target::WeatherClear
                            } else {
                                Target::Nav(2)
                            },
                            controls,
                        );
                        return vec![];
                    }
                    Direction::Down => {
                        let target = if self.focus == Target::WeatherClear {
                            Some(Target::WeatherQuery)
                        } else if !self.weather.results.is_empty() {
                            Some(Target::WeatherResult(0))
                        } else if self.focus == Target::WeatherQuery {
                            Some(Target::WeatherSearch)
                        } else {
                            None
                        };
                        if let Some(target) = target {
                            self.focus(target, controls);
                        }
                        return vec![];
                    }
                    _ => {}
                }
            }
            if let Target::WeatherResult(index) = self.focus {
                match direction {
                    Direction::Left => self.close_subpage(),
                    Direction::Up => self.focus(
                        if index == 0 {
                            Target::WeatherQuery
                        } else {
                            Target::WeatherResult(index - 1)
                        },
                        controls,
                    ),
                    Direction::Down if index + 1 < self.weather.results.len() => {
                        self.focus(Target::WeatherResult(index + 1), controls)
                    }
                    _ => {}
                }
                return vec![];
            }
            if self.page == Page::Apps
                && let Some(effects) = self.spotlight_direction(direction, controls)
            {
                return effects;
            }
            if self.page == Page::Settings
                && self.subpage == Some(Subpage::SpotlightRows)
                && let Some(effects) = self.spotlight_rows_direction(direction, controls)
            {
                return effects;
            }
            if self.focus == Target::Search {
                match direction {
                    Direction::Left => {
                        self.focus(
                            Target::Filter(if self.hidden_count() > 0 { 5 } else { 4 }),
                            controls,
                        );
                        return vec![];
                    }
                    Direction::Up if self.spotlight_tabs() => {
                        self.focus(Target::DrawerTab(0), controls);
                        return vec![];
                    }
                    Direction::Up => return self.close_drawer(),
                    _ => {}
                }
            }
            // The drawer's top row (filters and search) goes back up to Home.
            if self.page == Page::Apps
                && matches!(direction, Direction::Up)
                && matches!(
                    self.focus,
                    Target::Filter(_) | Target::ClearFilter | Target::Search | Target::ClearSearch
                )
            {
                if self.spotlight_tabs() {
                    self.focus(Target::DrawerTab(0), controls);
                    return vec![];
                }
                return self.close_drawer();
            }
            // The gear stands alone at the top right: Left and Right stay on it.
            if self.page == Page::Home
                && matches!(self.focus, Target::Nav(_))
                && matches!(direction, Direction::Left | Direction::Right)
            {
                return vec![];
            }
            // Home's top-right buttons come back down to the favourites.
            if self.page == Page::Home
                && matches!(direction, Direction::Down)
                && matches!(self.focus, Target::TvSettings | Target::InputsButton)
            {
                self.focus(self.first_content(), controls);
                return vec![];
            }
            if self.page == Page::Apps
                && let Target::App(id) = &self.focus
                && matches!(direction, Direction::Up | Direction::Down)
            {
                let apps = self.apps();
                if let Some(index) = apps.iter().position(|app| &app.id == id) {
                    // A preceding row may be above the visible scroll region.
                    // Its grid index still defines the route; reveal_focus then
                    // scrolls it into view, without letting the fixed nav steal Up.
                    let next = match direction {
                        Direction::Up if index < APPS_COLUMNS => match self.drawer_top() {
                            Some(target) => Some(target),
                            None if self.spotlight_tabs() => Some(Target::DrawerTab(0)),
                            None => return self.close_drawer(),
                        },
                        Direction::Up => Some(Target::App(apps[index - APPS_COLUMNS].id.clone())),
                        Direction::Down
                            if (index / APPS_COLUMNS + 1) * APPS_COLUMNS < apps.len() =>
                        {
                            Some(Target::App(
                                apps[(index + APPS_COLUMNS).min(apps.len() - 1)].id.clone(),
                            ))
                        }
                        _ => None,
                    };
                    if let Some(next) = next {
                        self.focus(next, controls);
                    }
                    return vec![];
                }
            }
            if let Target::Background(index) = self.focus {
                match direction {
                    Direction::Right if index + 1 < self.background_count() => {
                        self.focus(Target::Background(index + 1), controls);
                        return vec![];
                    }
                    Direction::Right => return vec![],
                    Direction::Left if index % 3 != 0 => {
                        self.focus(Target::Background(index - 1), controls);
                        return vec![];
                    }
                    Direction::Up => {
                        self.focus(
                            if index == 2 {
                                Target::WallpaperOptions
                            } else if index == 1 {
                                Target::UploadWallpaper
                            } else if index == 0 {
                                Target::WallpaperCollection
                            } else {
                                Target::Background(index - 3)
                            },
                            controls,
                        );
                        return vec![];
                    }
                    Direction::Down => {
                        if (index / 3 + 1) * 3 < self.background_count() {
                            self.focus(
                                Target::Background((index + 3).min(self.background_count() - 1)),
                                controls,
                            );
                        }
                        return vec![];
                    }
                    _ => {}
                }
            }
            if self.subpage == Some(Subpage::Discover)
                && (matches!(self.focus, Target::Suggestion(_) | Target::MoreSuggestions)
                    || (matches!(self.focus, Target::Nav(_))
                        && matches!(direction, Direction::Down)))
            {
                let count = self.discover.photos.len();
                match (self.focus.clone(), direction) {
                    (Target::Suggestion(index), Direction::Left) if index % 4 == 0 => {
                        self.close_subpage()
                    }
                    (Target::Suggestion(index), Direction::Left) => {
                        self.focus(Target::Suggestion(index - 1), controls)
                    }
                    (Target::Suggestion(index), Direction::Right) => {
                        if index % 4 < 3 && index + 1 < count {
                            self.focus(Target::Suggestion(index + 1), controls)
                        }
                    }
                    (Target::Suggestion(index), Direction::Up) => {
                        self.focus(
                            if index < 4 {
                                Target::Nav(2)
                            } else {
                                Target::Suggestion(index - 4)
                            },
                            controls,
                        );
                        // The first row brings the heading back too.
                        if (4..8).contains(&index) {
                            self.scroll = 0.;
                        }
                    }
                    (Target::Suggestion(index), Direction::Down) => self.focus(
                        if index + 4 < count {
                            Target::Suggestion(index + 4)
                        } else {
                            Target::MoreSuggestions
                        },
                        controls,
                    ),
                    (Target::MoreSuggestions, Direction::Up) => self.focus(
                        if count > 0 {
                            Target::Suggestion(count - 1)
                        } else {
                            Target::Nav(2)
                        },
                        controls,
                    ),
                    (Target::MoreSuggestions, Direction::Left) => self.close_subpage(),
                    (Target::Nav(_), _) => self.focus(
                        if count > 0 {
                            Target::Suggestion(0)
                        } else {
                            Target::MoreSuggestions
                        },
                        controls,
                    ),
                    _ => {}
                }
                return vec![];
            }
            if self.focus == Target::DiscoverOpen {
                match direction {
                    Direction::Down if self.removable_collection().is_some() => {
                        self.focus(Target::RemoveCollection, controls)
                    }
                    Direction::Down => self.focus(
                        Target::Background(1.min(self.background_count().saturating_sub(1))),
                        controls,
                    ),
                    Direction::Up => self.focus(Target::Nav(2), controls),
                    Direction::Left => self.focus(Target::WallpaperCollection, controls),
                    Direction::Right => self.focus(Target::UploadWallpaper, controls),
                }
                return vec![];
            }
            if self.focus == Target::RemoveCollection {
                match direction {
                    Direction::Up => self.focus(Target::WallpaperCollection, controls),
                    Direction::Left => self.focus(Target::Sidebar(1), controls),
                    _ => {}
                }
                return vec![];
            }
            if self.focus == Target::WallpaperCollection {
                match direction {
                    Direction::Down => {
                        if self.background_count() > 0 {
                            self.focus(Target::Background(0), controls)
                        } else if self.removable_collection().is_some() {
                            self.focus(Target::RemoveCollection, controls)
                        }
                    }
                    Direction::Up => self.focus(Target::Nav(2), controls),
                    Direction::Left => self.focus(Target::Sidebar(1), controls),
                    Direction::Right => self.focus(
                        if self.unsplash_ready {
                            Target::DiscoverOpen
                        } else {
                            Target::UploadWallpaper
                        },
                        controls,
                    ),
                }
                return vec![];
            }
            if self.focus == Target::UploadWallpaper {
                match direction {
                    Direction::Down => self.focus(
                        Target::Background(1.min(self.background_count().saturating_sub(1))),
                        controls,
                    ),
                    Direction::Up => self.focus(Target::Nav(2), controls),
                    Direction::Left => self.focus(
                        if self.unsplash_ready {
                            Target::DiscoverOpen
                        } else {
                            Target::WallpaperCollection
                        },
                        controls,
                    ),
                    Direction::Right => self.focus(Target::WallpaperOptions, controls),
                }
                return vec![];
            }
            if self.focus == Target::WallpaperOptions {
                match direction {
                    Direction::Right => {}
                    Direction::Left => self.focus(Target::UploadWallpaper, controls),
                    Direction::Up => self.focus(Target::Nav(2), controls),
                    Direction::Down => self.focus(
                        Target::Background(2.min(self.background_count().saturating_sub(1))),
                        controls,
                    ),
                }
                return vec![];
            }
            if matches!(self.focus, Target::Nav(_)) && matches!(direction, Direction::Down) {
                if self.page == Page::Settings {
                    self.subpage = None;
                    self.section = 0;
                }
                self.focus(self.first_content(), controls);
                return vec![];
            }
            if self.page == Page::Settings
                && matches!(direction, Direction::Left)
                && !matches!(
                    self.focus,
                    Target::Nav(_) | Target::Sidebar(_) | Target::TvSettings
                )
            {
                if let Target::Background(index) = self.focus {
                    if index % 3 != 0 { /* left follows gallery order */
                    } else {
                        self.focus(Target::Sidebar(self.section), controls);
                        return vec![];
                    }
                } else {
                    self.focus(Target::Sidebar(self.section), controls);
                    return vec![];
                }
            }
        }
        let Some(current) = controls.iter().find(|c| c.target == self.focus) else {
            self.focus(self.first_content(), controls);
            return vec![];
        };
        let (x, y) = current.rect.center();
        let next = controls
            .iter()
            .filter(|candidate| candidate.target != self.focus)
            // The "More apps" hint is for the pointer: Down past the last row opens the drawer.
            .filter(|candidate| candidate.target != Target::MoreApps)
            .filter(|candidate| {
                self.page != Page::Home
                    || !matches!(candidate.target, Target::App(_))
                    || (candidate.rect.x >= HOME_STRIP_LEFT - 0.1
                        && candidate.rect.x + candidate.rect.w <= HOME_STRIP_RIGHT + 0.1)
            })
            .filter_map(|candidate| {
                // Header controls never steal an Up route from the active tab.
                if self.overlay.is_none()
                    && matches!(direction, Direction::Up)
                    && candidate.rect.y < 150.
                    && candidate.target != Target::Nav(2)
                {
                    return None;
                }
                let (cx, cy) = candidate.rect.center();
                let (primary, cross, overlap) = match direction {
                    Direction::Up => (
                        y - cy,
                        (x - cx).abs(),
                        (current.rect.w + candidate.rect.w) / 2.,
                    ),
                    Direction::Down => (
                        cy - y,
                        (x - cx).abs(),
                        (current.rect.w + candidate.rect.w) / 2.,
                    ),
                    Direction::Left => (
                        x - cx,
                        (y - cy).abs(),
                        (current.rect.h + candidate.rect.h) / 2.,
                    ),
                    Direction::Right => (
                        cx - x,
                        (y - cy).abs(),
                        (current.rect.h + candidate.rect.h) / 2.,
                    ),
                };
                (primary > 1.).then_some((
                    candidate.target.clone(),
                    primary + cross * 2. + if cross >= overlap { 10000. } else { 0. },
                ))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(target, _)| target);
        if let Some(next) = next {
            self.focus(next, controls);
        } else if self.page == Page::Home
            && self.overlay.is_none()
            && matches!(direction, Direction::Down)
            && matches!(
                self.focus,
                Target::App(_) | Target::Input(_) | Target::MoreApps
            )
        {
            self.open_drawer();
        }
        vec![]
    }

    fn quick(&mut self, key: crate::model::QuickKey) -> Vec<Effect> {
        use crate::model::QuickKey;
        match key {
            QuickKey::Ambient => {
                self.close_quick();
                if self.page != Page::Home {
                    self.open(0);
                }
                self.focus = self.first_content();
                self.ambient = Some(Instant::now());
                self.ambient_manual = true;
                vec![]
            }
            QuickKey::Inputs => {
                if let Some(first) = self.input_choices().into_iter().next() {
                    self.overlay = Some(Overlay::Inputs);
                    self.focus = Target::InputPick(first);
                    self.pressed = None;
                }
                vec![]
            }
            QuickKey::Videos => {
                if !self.screensavers.videos.is_empty() {
                    self.overlay = Some(Overlay::Videos);
                    self.focus = Target::VideoPick(0);
                    self.pressed = None;
                }
                vec![]
            }
            QuickKey::TvSettings => {
                self.close_quick();
                vec![Effect::Launch("com.palm.app.settings".into())]
            }
            QuickKey::QuickMenu => {
                self.close_quick();
                vec![Effect::Launch(QUICK_MENU_APP.into())]
            }
            QuickKey::Collections => {
                self.close_quick();
                self.open(2);
                self.section = BACKGROUND_SECTION;
                self.gallery_collection = None;
                self.focus = Target::WallpaperCollection;
                self.activate()
            }
        }
    }

    pub fn options(&mut self) {
        if self.overlay.is_some() || self.moving.is_some() {
            return;
        }
        if let Target::SpotlightCard(row, column) = self.focus {
            self.open_seerr(row, column);
            return;
        }
        if let Target::Background(index) = self.focus {
            if let Some(id) = self.background_id(index).map(str::to_owned) {
                self.overlay = Some(Overlay::BackgroundOptions {
                    id,
                    restore: self.focus.clone(),
                });
                self.focus = Target::UseBackground;
                if !self.preferences.reduced_motion {
                    self.panel_started = Some(Instant::now());
                }
                self.dirty = true;
            }
        } else if let Target::Tile(id) = &self.focus {
            if self.preferences.custom_tile(id).is_none() {
                return;
            }
            self.overlay = Some(Overlay::Options {
                id: id.clone(),
                restore: self.focus.clone(),
            });
            self.focus = Target::TileTest(id.clone());
            self.panel_started = (!self.preferences.reduced_motion).then(Instant::now);
            self.dirty = true;
        } else if let Target::App(id) = &self.focus {
            self.overlay = Some(Overlay::Options {
                id: id.clone(),
                restore: self.focus.clone(),
            });
            self.focus = Target::OpenApp;
            if !self.preferences.reduced_motion {
                self.panel_started = Some(Instant::now());
            }
            self.dirty = true;
        }
    }

    fn app_manager_title(&self, id: &str) -> String {
        self.inventory
            .apps
            .iter()
            .find(|app| app.id == id)
            .map_or_else(
                || id.to_owned(),
                |app| self.preferences.app_title(app).to_owned(),
            )
    }

    /// The installed apps as the phone page lists them, by the names Lume shows.
    pub fn app_manager_apps(&self) -> Vec<crate::app_manager::Listed> {
        let mut apps: Vec<_> = self
            .inventory
            .apps
            .iter()
            .filter(|app| {
                !app.id.starts_with(crate::model::CUSTOM_TILE_PREFIX)
                    && !crate::scroll_preview::is_placeholder(&app.id)
            })
            .map(|app| crate::app_manager::Listed {
                id: app.id.clone(),
                title: self.preferences.app_title(app).to_owned(),
                version: app.version.clone(),
                hidden: self.preferences.hidden.contains(&app.id),
                removable: crate::app_manager::can_manage(&app.id),
            })
            .collect();
        apps.sort_by_cached_key(|app| app.title.to_lowercase());
        apps
    }

    /// Carries out what the phone page asked, as the same change made with the remote would.
    pub fn app_manager_action(&mut self, action: crate::app_manager::Action) -> Vec<Effect> {
        use crate::app_manager::Action;
        self.dirty = true;
        match action {
            Action::Open(id) if self.inventory.apps.iter().any(|app| app.id == id) => {
                vec![Effect::Launch(id)]
            }
            Action::Hide(id, hidden) if self.inventory.apps.iter().any(|app| app.id == id) => {
                let title = self.app_manager_title(&id);
                self.preferences.hidden.retain(|item| item != &id);
                if hidden {
                    self.preferences.hidden.push(id);
                }
                self.notify(self.preferences.language.format(
                    if hidden { "appHidden" } else { "appRestored" },
                    &[("app", &title)],
                ));
                if self.filter == 5 && self.hidden_count() == 0 {
                    self.filter = 0;
                }
                self.reconcile_focus();
                vec![Effect::Save]
            }
            Action::Uninstall(id) => {
                if self.uninstalling.is_some() {
                    self.app_manager_notice =
                        Some("Wait for the other uninstall to finish, then try again.".into());
                    return vec![];
                }
                if !crate::app_manager::can_manage(&id)
                    || !self.inventory.apps.iter().any(|app| app.id == id)
                {
                    return vec![];
                }
                self.uninstalling = Some(id.clone());
                self.phone_uninstall = Some(id.clone());
                vec![Effect::Uninstall(id)]
            }
            Action::Installed(_, name) => {
                self.notify(
                    self.preferences
                        .language
                        .format("appInstalled", &[("app", &name)]),
                );
                vec![Effect::Refresh]
            }
            _ => vec![],
        }
    }

    pub fn uninstall_response(&mut self, id: String, result: Result<(), String>) -> Vec<Effect> {
        if self.uninstalling.as_ref() != Some(&id) {
            return vec![];
        }
        self.uninstalling = None;
        self.dirty = true;
        if self.phone_uninstall.take().as_ref() == Some(&id) {
            // The page is English, like the rest of the phone pages.
            let title = self.app_manager_title(&id);
            self.app_manager_notice = Some(match &result {
                Ok(()) => format!("{title} was uninstalled."),
                Err(_) => format!("{title} couldn't be uninstalled."),
            });
        }
        if let Err(error) = result {
            eprintln!("Luma uninstall: {error}");
            self.notify(self.preferences.language.t("deleteAppError"));
            if matches!(&self.overlay, Some(Overlay::Delete { id: current, .. } | Overlay::Options { id: current, .. }) if current == &id)
            {
                if let Some(Overlay::Delete { restore, .. } | Overlay::Options { restore, .. }) =
                    self.overlay.take()
                {
                    self.focus = restore;
                }
                self.panel_started = None;
                self.pressed = None;
                self.reconcile_focus();
            }
            // Even an uncertain/failed mutation may have changed TV inventory.
            // Refresh is read-only, and also clears a stale card after late removal.
            return vec![Effect::Refresh];
        }
        let old_ids: Vec<_> = self.apps().iter().map(|app| app.id.clone()).collect();
        let index = old_ids.iter().position(|item| item == &id).unwrap_or(0);
        let mut favorites = self.preferences.favorites(&self.inventory.apps);
        favorites.retain(|item| item != &id);
        self.preferences.favorites = Some(favorites);
        self.preferences.hidden.retain(|item| item != &id);
        self.inventory.apps.retain(|app| app.id != id);
        if self.filter == 5 && self.hidden_count() == 0 {
            self.filter = 0;
        }
        if matches!(&self.overlay, Some(Overlay::Delete { id: current, .. } | Overlay::Options { id: current, .. }) if current == &id)
        {
            self.overlay = None;
            self.panel_started = None;
            self.focus = Target::App(id.clone());
        }
        if self.focus == Target::App(id) {
            self.focus = self
                .apps()
                .get(index.min(self.apps().len().saturating_sub(1)))
                .map(|app| Target::App(app.id.clone()))
                .unwrap_or_else(|| self.first_content());
        }
        self.reconcile_focus();
        self.notify(self.preferences.language.t("appDeleted"));
        vec![Effect::Save, Effect::Refresh]
    }

    pub fn hold(&mut self) {
        if self.page == Page::Home && self.overlay.is_none() {
            if let Target::App(id) = &self.focus {
                self.moving = Some(id.clone());
                self.notice = None;
                self.dirty = true;
            }
        } else {
            self.options();
        }
    }

    pub fn text(&mut self, text: &str) {
        if self.text_input_active() {
            if self.keyboard_field == TextField::Location {
                let mut query = self.weather.query.clone();
                query.extend(
                    text.chars()
                        .filter(|c| !c.is_control())
                        .take(120usize.saturating_sub(query.chars().count())),
                );
                self.weather.edit(query);
                self.dirty = true;
                return;
            }
            if self.keyboard_field == TextField::Name {
                let name = &mut self.greeting_name_draft;
                name.extend(
                    text.chars()
                        .filter(|c| !c.is_control())
                        .take(40usize.saturating_sub(name.chars().count())),
                );
                self.dirty = true;
                return;
            }
            if self.keyboard_field == TextField::CollectionName {
                let length = self.collection_name.chars().count();
                self.collection_name.extend(
                    text.chars()
                        .filter(|c| !c.is_control())
                        .take(32usize.saturating_sub(length)),
                );
                self.dirty = true;
                return;
            }
            if self.keyboard_field == TextField::AppName {
                let length = self.app_name_draft.chars().count();
                self.app_name_draft.extend(
                    text.chars()
                        .filter(|c| !c.is_control())
                        .take(INPUT_NAME_LIMIT.saturating_sub(length)),
                );
                self.dirty = true;
                return;
            }
            if self.keyboard_field == TextField::InputName {
                let length = self.input_name.chars().count();
                self.input_name.extend(
                    text.chars()
                        .filter(|c| !c.is_control())
                        .take(INPUT_NAME_LIMIT.saturating_sub(length)),
                );
                self.dirty = true;
                return;
            }
            self.query.extend(
                text.chars()
                    .filter(|c| !c.is_control())
                    .take(120usize.saturating_sub(self.query.chars().count())),
            );
            self.scroll = 0.;
            self.dirty = true;
        }
    }

    pub fn delete(&mut self) {
        if self.text_input_active() {
            if self.keyboard_field == TextField::Location {
                let mut query = self.weather.query.clone();
                query.pop();
                self.weather.edit(query);
            } else if self.keyboard_field == TextField::Name {
                self.greeting_name_draft.pop();
            } else if self.keyboard_field == TextField::InputName {
                self.input_name.pop();
            } else if self.keyboard_field == TextField::AppName {
                self.app_name_draft.pop();
            } else if self.keyboard_field == TextField::CollectionName {
                self.collection_name.pop();
            } else {
                self.query.pop();
            }
            self.dirty = true;
        }
    }

    pub fn text_input_active(&self) -> bool {
        matches!(
            self.overlay,
            Some(Overlay::Keyboard | Overlay::SystemKeyboard)
        )
    }

    pub fn finish_text_input(&mut self) -> Vec<Effect> {
        if self.text_input_active() {
            self.overlay = None;
            self.panel_started = None;
            self.focus = self.keyboard_return();
            self.pointer = false;
            self.dirty = true;
            return self.commit_text_input();
        }
        vec![]
    }

    fn commit_text_input(&mut self) -> Vec<Effect> {
        if self.keyboard_field == TextField::Name {
            let name = std::mem::take(&mut self.greeting_name_draft);
            let name = name.trim();
            // Empty dismissal preserves the saved value; Clear name is explicit.
            if !name.is_empty() && self.preferences.greeting_name != name {
                self.preferences.greeting_name = name.into();
                return vec![Effect::Save];
            }
            return vec![];
        }
        if self.keyboard_field == TextField::CollectionName {
            return self.commit_collection_name();
        }
        if self.keyboard_field == TextField::AppName {
            return self.commit_app_name();
        }
        self.commit_input_name()
    }

    /// Closing the keyboard by any route keeps a typed app name (B191). The TV keyboard can't be
    /// pre-filled, so an empty entry changes nothing; "Clear name" puts the app's own back.
    fn commit_app_name(&mut self) -> Vec<Effect> {
        let name = std::mem::take(&mut self.app_name_draft);
        let Some(id) = self.renaming_app.take() else {
            return vec![];
        };
        if clean_input_name(&name).is_empty() || !self.preferences.set_app_name(&id, &name) {
            return vec![];
        }
        vec![Effect::Save]
    }

    /// A name typed for a new collection: make it (or find the existing one with that name)
    /// and open its gallery, where Discover searches Unsplash for the name.
    fn commit_collection_name(&mut self) -> Vec<Effect> {
        let typed = std::mem::take(&mut self.collection_name);
        let Some(id) = crate::collections::custom_id(&typed) else {
            return vec![];
        };
        let existing = self
            .collections()
            .into_iter()
            .map(|(id, _)| id)
            .find(|known| known.to_lowercase() == id.to_lowercase());
        let id = match existing {
            Some(known) => known,
            None => {
                self.preferences.created_collections.push(id.clone());
                id
            }
        };
        self.gallery_collection = Some(id);
        self.subpage = None;
        self.scroll = 0.;
        self.focus = if self.unsplash_ready {
            Target::DiscoverOpen
        } else {
            Target::UploadWallpaper
        };
        self.dirty = true;
        vec![Effect::Save]
    }

    /// An empty collection made on the TV, which its empty gallery offers to remove.
    pub fn removable_collection(&self) -> Option<&str> {
        let id = self.gallery_collection();
        (self.background_count() == 0
            && self
                .preferences
                .created_collections
                .iter()
                .any(|known| known == id))
        .then_some(id)
    }

    /// Closing the keyboard by any route keeps a typed input name. An empty
    /// field leaves the saved name unchanged; Clear name removes it explicitly.
    fn commit_input_name(&mut self) -> Vec<Effect> {
        let name = std::mem::take(&mut self.input_name);
        if self.keyboard_field != TextField::InputName || clean_input_name(&name).is_empty() {
            return vec![];
        }
        let Some(Subpage::Input(id)) = self.subpage.clone() else {
            return vec![];
        };
        if self.preferences.set_input_name(&id, &name) {
            vec![Effect::Save]
        } else {
            vec![]
        }
    }

    /// Applies the tile list edited on a phone or computer. New tiles join
    /// the end of the Home favorites and removed ones leave favorites and hidden apps.
    pub fn replace_tiles(&mut self, tiles: Vec<CustomTile>) -> Vec<Effect> {
        let removed: Vec<_> = self
            .preferences
            .custom_tiles
            .iter()
            .filter(|old| !tiles.iter().any(|tile| tile.id == old.id))
            .map(|old| old.id.clone())
            .collect();
        for id in &removed {
            self.preferences.remove_tile(id);
        }
        let added: Vec<_> = tiles
            .iter()
            .filter(|tile| self.preferences.custom_tile(&tile.id).is_none())
            .map(|tile| tile.id.clone())
            .collect();
        self.preferences.custom_tiles = tiles;
        self.preferences.sanitize();
        self.sync_custom_tiles();
        if let Target::Tile(id) | Target::TileRemove(id) | Target::TileTest(id) = &self.focus
            && self.preferences.custom_tile(id).is_none()
        {
            if matches!(
                &self.overlay,
                Some(Overlay::Options {
                    restore: Target::Tile(_),
                    ..
                })
            ) {
                self.overlay = None;
                self.panel_started = None;
            }
            self.focus = Target::TileEditor;
        }
        if !added.is_empty() {
            let mut favorites = self.preferences.favorites(&self.inventory.apps);
            for id in added {
                if self.preferences.custom_tile(&id).is_some() && !favorites.contains(&id) {
                    favorites.push(id);
                }
            }
            self.preferences.favorites = Some(favorites);
        }
        vec![Effect::Save]
    }

    fn send_tile(&mut self, tile: CustomTile) -> Vec<Effect> {
        self.notify(
            self.preferences
                .language
                .format("tileSending", &[("tile", &tile.title)]),
        );
        vec![Effect::FireWebhook(tile)]
    }

    pub fn delete_surrounding_text(&mut self, offset: i32, length: i32) {
        if !self.text_input_active() || length <= 0 {
            return;
        }
        // SDL-webOS forwards the native text model's UTF-8 byte offsets,
        // relative to the insertion cursor (at the end of our query).
        let mut query = self.editing_text().to_owned();
        let mut start =
            (query.len() as i64 + i64::from(offset)).clamp(0, query.len() as i64) as usize;
        let mut end = start.saturating_add(length as usize).min(query.len());
        while !query.is_char_boundary(start) {
            start -= 1;
        }
        while !query.is_char_boundary(end) {
            end += 1;
        }
        query.replace_range(start..end, "");
        if self.keyboard_field == TextField::Location {
            self.weather.edit(query);
        } else if self.keyboard_field == TextField::Name {
            self.greeting_name_draft = query;
        } else if self.keyboard_field == TextField::InputName {
            self.input_name = query;
        } else if self.keyboard_field == TextField::AppName {
            self.app_name_draft = query;
        } else {
            self.query = query;
            self.scroll = 0.;
        }
        self.dirty = true;
    }

    pub fn editing_text(&self) -> &str {
        match self.keyboard_field {
            TextField::Location => &self.weather.query,
            TextField::Name => &self.greeting_name_draft,
            TextField::InputName => &self.input_name,
            TextField::AppName => &self.app_name_draft,
            TextField::CollectionName => &self.collection_name,
            TextField::Apps => &self.query,
        }
    }
    pub fn open_keyboard(&mut self, field: TextField) {
        self.keyboard_field = field;
        if field == TextField::Name {
            // SDL-webOS cannot pre-fill the system keyboard's text model.
            self.greeting_name_draft.clear();
        }
        if field == TextField::InputName {
            // The TV keyboard starts empty, so a new name replaces the old one.
            self.input_name.clear();
        }
        if field == TextField::CollectionName {
            self.collection_name.clear();
        }
        if field == TextField::AppName {
            self.app_name_draft.clear();
        }
        if cfg!(all(
            feature = "webos",
            target_os = "linux",
            target_arch = "arm"
        )) {
            self.overlay = Some(Overlay::SystemKeyboard);
            self.focus = match field {
                TextField::Location => Target::WeatherQuery,
                TextField::Name => Target::GreetingName,
                TextField::InputName => Target::InputRename,
                TextField::AppName => self.keyboard_return(),
                TextField::CollectionName => self.focus.clone(),
                TextField::Apps => Target::Search,
            };
            self.panel_started = None;
            self.dirty = true;
            return;
        }
        self.overlay = Some(Overlay::Keyboard);
        self.focus = Target::Key(0);
        if !self.preferences.reduced_motion {
            self.panel_started = Some(Instant::now());
        }
        self.dirty = true;
    }
    fn open_location(&mut self) {
        self.weather.edit(String::new());
        self.subpage = Some(Subpage::WeatherLocation);
        self.focus = Target::WeatherQuery;
        self.scroll = 0.;
        if !self.preferences.reduced_motion {
            self.panel_started = Some(Instant::now());
        }
        self.dirty = true;
    }
    fn keyboard_return(&self) -> Target {
        match self.keyboard_field {
            TextField::Location => Target::WeatherSearch,
            TextField::Name => Target::GreetingName,
            TextField::InputName => Target::InputRename,
            TextField::AppName => self
                .renaming_app
                .clone()
                .map_or_else(|| self.first_content(), Target::App),
            TextField::CollectionName => {
                Target::Choice(self.collections().len() + self.custom_collections().len())
            }
            TextField::Apps => Target::Search,
        }
    }

    pub fn activate(&mut self) -> Vec<Effect> {
        if self.recents_open() {
            use crate::recents::Command;
            return match self.focus.clone() {
                Target::Recent(id) => self.recent_request(Command::Launch(id)),
                Target::RecentRetry => self.recent_request(Command::List),
                _ => vec![],
            };
        }
        if self.moving.take().is_some() {
            // Order was saved at every move. A fresh OK release finishes the
            // mode and keeps the selected favorite, rather than launching it.
            self.dirty = true;
            return vec![];
        }
        self.dirty = true;
        if self.page != Page::Apps
            && let Target::App(id) = &self.focus
            && let Some(tile) = self.preferences.custom_tile(id).cloned()
        {
            return self.send_tile(tile);
        }
        match self.focus.clone() {
            Target::Nav(2) => return self.open_quick(),
            Target::Nav(index) => self.open(index),
            Target::QuickAll => {
                self.close_quick();
                // All settings opens on its first section, ready to move down the list.
                self.open(2);
                self.focus = self.first_content();
                self.ease_in_page();
            }
            Target::QuickToggle(key) => {
                self.preferences.toggle_quick(key);
                self.dirty = true;
                return vec![Effect::Save];
            }
            Target::Quick(key) => return self.quick(key),
            Target::Browse => self.open(1),
            Target::Retry => return vec![Effect::Reload],
            Target::DismissNotice => self.notice = None,
            Target::CloseDialog => return self.back(),
            Target::UploadWallpaper => {
                self.wallpaper_upload = None;
                self.overlay = Some(Overlay::WallpaperUpload);
                self.focus = Target::CloseDialog;
                self.pressed = None;
            }
            Target::TileEditor => {
                self.tile_editor = None;
                self.overlay = Some(Overlay::TileEditor);
                self.focus = Target::CloseDialog;
                self.pressed = None;
            }
            Target::TvSettings => return vec![Effect::Launch("com.palm.app.settings".into())],
            Target::Music(index @ (0 | 2)) => {
                // On the radio, back and next change station.
                if let MusicSource::Radio { id } = &self.preferences.music_source {
                    let id = crate::music::next_station(id, index == 2).to_owned();
                    self.preferences.music_source = MusicSource::Radio { id };
                    self.music_paused = false;
                    self.dirty = true;
                    return vec![Effect::Save];
                }
                self.music_request = Some(index == 2);
            }
            Target::Music(1) => self.music_paused = !self.music_paused,
            Target::Music(5) => self.open_music_sources(),
            Target::SeerrAction(index) => {
                let action = self.seerr_actions().get(index).copied();
                let Some(panel) = self.seerr.as_mut() else {
                    return vec![];
                };
                if action == Some(SeerrAction::Nuvio) {
                    let known = match &panel.phase {
                        SeerrPhase::Ready(info) => Some((info.show, info.tmdb)),
                        _ => None,
                    };
                    let key = panel.key.clone();
                    self.close_seerr();
                    return match known {
                        Some((show, tmdb)) => vec![Effect::LaunchTitle(
                            NUVIO_APP.into(),
                            Self::nuvio_params(show, tmdb),
                        )],
                        None => {
                            self.open_in_nuvio_later(key);
                            vec![]
                        }
                    };
                }
                let SeerrPhase::Ready(info) = &panel.phase else {
                    self.close_seerr();
                    return vec![];
                };
                let (show, tmdb) = (info.show, info.tmdb);
                if action == Some(SeerrAction::Retry) {
                    self.seerr_asks
                        .push(SeerrAsk::Retry(panel.key.clone(), info.failed.clone()));
                    panel.phase = SeerrPhase::Sending;
                    self.focus = Target::SeerrAction(0);
                    self.dirty = true;
                    return vec![];
                }
                let seasons = match action {
                    Some(SeerrAction::Movie | SeerrAction::All) => None,
                    Some(SeerrAction::Latest(season)) => Some(vec![season]),
                    _ => {
                        self.close_seerr();
                        return vec![];
                    }
                };
                self.seerr_asks
                    .push(SeerrAsk::Request(panel.key.clone(), show, tmdb, seasons));
                panel.phase = SeerrPhase::Sending;
                self.focus = Target::SeerrAction(0);
                self.dirty = true;
            }
            Target::MusicSourceItem(index) => {
                let Some((Some(source), _, _)) = self.music_sources().into_iter().nth(index) else {
                    return vec![];
                };
                self.preferences.music_source = source;
                self.music_paused = false;
                self.close_music_sources();
                return vec![Effect::Save];
            }
            // Quieter and louder, 10 % at a time.
            Target::Music(index @ (3 | 4)) => {
                let steps = (self.preferences.music_level * 10.).round() as i32;
                let steps = if index == 3 { steps - 1 } else { steps + 1 }.clamp(1, 10);
                self.preferences.music_level = steps as f32 / 10.;
                self.dirty = true;
                return vec![Effect::Save];
            }
            Target::Music(_) => {
                self.music_panel = false;
                self.open(2);
                self.section = MUSIC_SECTION;
                self.focus = Target::Setting(MUSIC_ROW);
            }
            Target::MusicNote => {
                self.music_panel = true;
                self.focus = Target::Music(1);
            }
            Target::DrawerTab(2) => {
                // The chooser for the tab showing: Spotlight's rows or the Watchlist's.
                let watchlist = self.watchlist_active;
                self.open(2);
                self.section = DRAWER_SECTION;
                self.open_spotlight_rows();
                self.use_feed(watchlist);
            }
            Target::DrawerTab(3) => return self.select_watchlist_tab(),
            Target::DrawerTab(tab) => return self.select_drawer_tab(tab == 1),
            Target::SpotlightRowItem(index) => return self.toggle_spotlight_row(index),
            Target::SpotlightCard(row, column) => {
                let Some((cards, item)) = self
                    .spotlight
                    .rows
                    .get(row)
                    .and_then(|cards| cards.items.get(column).map(|item| (cards, item)))
                else {
                    return vec![];
                };
                return vec![match self.card_destination(cards, item) {
                    // Straight to the title where the app is known to accept it.
                    CardDestination::Service(offer, app) => match &offer.title_params {
                        Some(params) => Effect::LaunchTitle(app, params.clone()),
                        None => Effect::Launch(app),
                    },
                    CardDestination::PlxNative(params) => {
                        Effect::LaunchTitle(PLXNATIVE_APP.into(), params)
                    }
                    CardDestination::Nuvio(key) => {
                        self.open_in_nuvio_later(key);
                        return vec![];
                    }
                    CardDestination::Plex => Effect::Launch(PLEX_APP.to_string()),
                }];
            }
            Target::MoreApps => self.open_drawer(),
            Target::ClockPosition => {
                self.preferences.clock_position = self.preferences.clock_position.next();
                self.dirty = true;
                return vec![Effect::Save];
            }
            Target::ClockStyle => {
                self.preferences.clock_style = self.preferences.clock_style.next();
                self.dirty = true;
                return vec![Effect::Save];
            }
            Target::InputsButton => {
                if let Some(first) = self.input_choices().into_iter().next() {
                    self.overlay = Some(Overlay::Inputs);
                    self.focus = Target::InputPick(first);
                    self.pressed = None;
                    if !self.preferences.reduced_motion {
                        self.panel_started = Some(Instant::now());
                    }
                }
            }
            Target::VideoPick(index) if !self.launching => return self.play_screensaver(index),
            Target::InputPick(id) if !self.launching => {
                self.overlay = None;
                self.panel_started = None;
                self.focus = Target::Nav(2);
                return vec![Effect::Launch(id)];
            }
            Target::InputsMenu => {
                self.preferences.inputs_menu = !self.preferences.inputs_menu;
                return vec![Effect::Save];
            }
            Target::App(_) if self.page == Page::Apps && !self.launching => self.options(),
            Target::App(id) | Target::Input(id) if !self.launching => {
                return vec![Effect::Launch(id)];
            }
            Target::RestartApp if !self.launching => {
                if let Some(Overlay::Options { id, .. }) = &self.overlay
                    && crate::platform::can_restart(id)
                    && self.inventory.apps.iter().any(|app| &app.id == id)
                {
                    let id = id.clone();
                    self.back();
                    return vec![Effect::Restart(id)];
                }
            }
            Target::RenameApp => {
                if let Some(Overlay::Options { id, .. }) = &self.overlay
                    && self.inventory.apps.iter().any(|app| &app.id == id)
                {
                    let id = id.clone();
                    self.overlay = None;
                    self.panel_started = None;
                    self.focus = Target::App(id.clone());
                    self.renaming_app = Some(id);
                    self.open_keyboard(TextField::AppName);
                }
            }
            Target::AppNameReset => {
                if let Some(Overlay::Options { id, .. }) = &self.overlay {
                    let id = id.clone();
                    if self.preferences.set_app_name(&id, "") {
                        self.overlay = None;
                        self.panel_started = None;
                        self.focus = Target::App(id);
                        return vec![Effect::Save];
                    }
                }
            }
            Target::OpenApp if !self.launching => {
                if let Some(Overlay::Options { id, .. }) = &self.overlay
                    && self.inventory.apps.iter().any(|app| &app.id == id)
                {
                    let id = id.clone();
                    self.back();
                    if let Some(tile) = self.preferences.custom_tile(&id).cloned() {
                        return self.send_tile(tile);
                    }
                    return vec![Effect::Launch(id)];
                }
            }
            Target::Filter(index) => {
                self.filter = if self.filter == index { 0 } else { index };
                self.scroll = 0.;
            }
            Target::ClearFilter => {
                self.filter = 0;
                self.focus = self.drawer_top().unwrap_or_else(|| self.first_content());
                self.scroll = 0.;
            }
            Target::ClearSearch => {
                self.query.clear();
                self.focus = Target::Search;
                self.scroll = 0.;
            }
            Target::Search => {
                self.open_keyboard(TextField::Apps);
            }
            Target::WeatherConfigure => {
                self.open(2);
                self.section = WIDGETS_SECTION;
                self.open_location();
                self.open_keyboard(TextField::Location);
            }
            Target::WeatherToggle => {
                self.preferences.show_weather = !self.preferences.show_weather;
                self.weather.invalidate_forecast();
                return vec![Effect::Save];
            }
            Target::WeatherForecast => {
                self.preferences.show_forecast = !self.preferences.show_forecast;
                return vec![Effect::Save];
            }
            Target::WeatherLocation => self.open_location(),
            Target::WeatherTemperature => {
                self.subpage = Some(Subpage::Temperature);
                self.focus = Target::Choice(usize::from(
                    self.preferences.temperature_unit == Unit::Fahrenheit,
                ));
                if !self.preferences.reduced_motion {
                    self.panel_started = Some(Instant::now());
                }
            }
            Target::WeatherQuery => self.open_keyboard(TextField::Location),
            Target::GreetingToggle => {
                self.preferences.show_greeting = !self.preferences.show_greeting;
                return vec![Effect::Save];
            }
            Target::DateToggle => {
                self.preferences.show_date = !self.preferences.show_date;
                return vec![Effect::Save];
            }
            Target::DateFormat => {
                self.subpage = Some(Subpage::DateFormat);
                self.focus = Target::Choice(self.preferences.date_format.index());
                self.scroll = 0.;
                if !self.preferences.reduced_motion {
                    self.panel_started = Some(Instant::now());
                }
            }
            Target::GreetingName => self.open_keyboard(TextField::Name),
            Target::GreetingNameClear => {
                self.preferences.greeting_name.clear();
                self.focus = Target::GreetingName;
                return vec![Effect::Save];
            }
            Target::AppNamesHome => {
                self.preferences.show_home_names = !self.preferences.show_home_names;
                return vec![Effect::Save];
            }
            Target::AppNamesApps => {
                self.preferences.show_app_names = !self.preferences.show_app_names;
                return vec![Effect::Save];
            }
            Target::ClockFormat | Target::ClockTimeFormat => {
                let format = self.focus == Target::ClockFormat;
                self.subpage = Some(if format {
                    Subpage::ClockFormat
                } else {
                    Subpage::TimeFormat
                });
                self.focus = Target::Choice(usize::from(if format {
                    self.preferences.hour_24
                } else {
                    self.preferences.show_seconds
                }));
                self.scroll = 0.;
                if !self.preferences.reduced_motion {
                    self.panel_started = Some(Instant::now());
                }
            }
            Target::ClockSize => {
                self.subpage = Some(Subpage::ClockSize);
                self.focus = Target::Choice(self.preferences.clock_size.index());
                self.scroll = 0.;
                if !self.preferences.reduced_motion {
                    self.panel_started = Some(Instant::now());
                }
            }
            Target::InputIcon => {
                if let Some(Subpage::Input(id)) = self.subpage.clone() {
                    let selected = self
                        .preferences
                        .input_icon(&id)
                        .and_then(|saved| {
                            crate::model::INPUT_ICONS
                                .iter()
                                .position(|(icon, _)| *icon == saved)
                        })
                        .map_or(0, |index| index + 1);
                    self.subpage = Some(Subpage::InputIcons(id));
                    self.focus = Target::Choice(selected);
                    self.scroll = 0.;
                    if !self.preferences.reduced_motion {
                        self.panel_started = Some(Instant::now());
                    }
                }
            }
            Target::InputRename => self.open_keyboard(TextField::InputName),
            Target::Widget(index) => {
                let (subpage, focus) = match index {
                    0 => (Subpage::Greeting, Target::GreetingToggle),
                    1 => (Subpage::Weather, Target::WeatherToggle),
                    2 => (Subpage::Shortcuts, Target::TileEditor),
                    4 => (Subpage::Date, Target::DateToggle),
                    3 => (
                        Subpage::Inputs,
                        self.inventory
                            .inputs
                            .first()
                            .map(|input| Target::InputMode(input.id.clone()))
                            .unwrap_or(Target::Setting(3)),
                    ),
                    _ => return vec![],
                };
                self.section = WIDGETS_SECTION;
                self.subpage = Some(subpage);
                self.focus = focus;
                self.scroll = 0.;
                if !self.preferences.reduced_motion {
                    self.panel_started = Some(Instant::now());
                }
            }
            Target::InstallUpdate => {
                if !self.update_busy()
                    && let Some(version) = &self.available_update
                {
                    let version = version.clone();
                    self.update = crate::update::InstallStatus::Downloading(0);
                    return vec![Effect::UpdateDownload(version)];
                }
            }
            Target::AppUpdate(index) => {
                let source = &crate::app_updates::SOURCES[index];
                // Quick Menu is updated over SSH; its row only says so.
                if source.installs()
                    && !self.app_updates.busy()
                    && let Some(version) = self.app_update_offer(index).map(str::to_owned)
                {
                    self.app_updates.entries[index].phase =
                        crate::app_updates::Phase::Downloading(0);
                    self.dirty = true;
                    return vec![Effect::AppUpdateInstall(source.id.to_owned(), version)];
                }
            }
            Target::CheckAppUpdates => {
                if !self.app_updates.busy()
                    && self.app_updates.status != crate::update::Status::Checking
                {
                    self.app_updates.check_requested = true;
                    self.app_updates.status = crate::update::Status::Checking;
                    self.dirty = true;
                }
            }
            Target::CheckUpdates => {
                if !self.update_busy() {
                    self.update = crate::update::InstallStatus::Idle;
                    self.update_status = crate::update::Status::Checking;
                    self.update_check_requested = true;
                    self.dirty = true;
                }
            }
            Target::Tile(_) => self.options(),
            Target::TileTest(id) => {
                if matches!(&self.overlay, Some(Overlay::Options { id: current, restore: Target::Tile(_), .. }) if current == &id)
                    && let Some(tile) = self.preferences.custom_tile(&id).cloned()
                {
                    return self.send_tile(tile);
                }
            }
            Target::TileRemove(id) => {
                if matches!(&self.overlay, Some(Overlay::Options { id: current, restore: Target::Tile(_), .. }) if current == &id)
                    && let Some(tile) = self.preferences.remove_tile(&id)
                {
                    self.overlay = None;
                    self.notify(
                        self.preferences
                            .language
                            .format("tileRemoved", &[("tile", &tile.title)]),
                    );
                    self.subpage = Some(Subpage::Shortcuts);
                    self.panel_started = None;
                    self.scroll = 0.;
                    self.sync_custom_tiles();
                    self.focus = Target::TileEditor;
                    return vec![Effect::Save];
                }
            }
            Target::InputInMenu => {
                if let Some(Subpage::Input(id)) = &self.subpage {
                    let hidden = &mut self.preferences.inputs_menu_hidden;
                    if let Some(index) = hidden.iter().position(|item| item == id) {
                        hidden.remove(index);
                    } else {
                        hidden.push(id.clone());
                    }
                    return vec![Effect::Save];
                }
            }
            Target::InputNameReset => {
                if let Some(Subpage::Input(id)) = &self.subpage
                    && self.preferences.input_names.remove(id).is_some()
                {
                    self.focus = Target::InputRename;
                    return vec![Effect::Save];
                }
            }
            Target::WeatherSearch => {
                return self
                    .weather
                    .search(self.preferences.language)
                    .map(|command| vec![Effect::Weather(command)])
                    .unwrap_or_default();
            }
            Target::WeatherClear => {
                self.preferences.weather_location = None;
                self.weather.remove_location();
                self.focus = Target::WeatherSearch;
                return vec![Effect::Save, Effect::Weather(weather::Command::ClearCache)];
            }
            Target::WeatherResult(index) => {
                if let Some(place) = self.weather.results.get(index).cloned() {
                    self.preferences.weather_location = Some(place);
                    self.weather.invalidate_forecast();
                    self.weather.cancel_search();
                    self.focus = Target::WeatherSearch;
                    return vec![Effect::Save];
                }
            }
            Target::Sidebar(index) => {
                if self.subpage == Some(Subpage::WeatherLocation) {
                    self.weather.cancel_search();
                }
                self.section = index;
                self.scroll = 0.;
                self.subpage = None;
                self.focus = self.section_entry();
            }
            Target::Setting(index) => {
                match index {
                    0 => {
                        self.subpage = Some(Subpage::AppNames);
                        self.focus = Target::AppNamesHome;
                        self.scroll = 0.;
                        if !self.preferences.reduced_motion {
                            self.panel_started = Some(Instant::now());
                        }
                        return vec![];
                    }
                    1 => {
                        self.subpage = Some(Subpage::Clock);
                        self.scroll = 0.;
                        if !self.preferences.reduced_motion {
                            self.panel_started = Some(Instant::now());
                        }
                        self.focus = Target::ClockFormat;
                        return vec![];
                    }
                    2 => self.preferences.reduced_motion = !self.preferences.reduced_motion,
                    BACK_RECENTS_ROW => {
                        self.preferences.back_recents = !self.preferences.back_recents
                    }
                    LANDING_ROW => {
                        self.preferences.landing_layout = !self.preferences.landing_layout
                    }
                    GLASS_CLOCK_ROW => self.preferences.glass_clock = !self.preferences.glass_clock,
                    TILE_LIFT_ROW => self.preferences.tile_lift = !self.preferences.tile_lift,
                    DIM_OTHERS_ROW => {
                        let next = self.preferences.tile_transparency().next();
                        self.preferences.set_tile_transparency(next)
                    }
                    TONE_DOWN_ROW => {
                        self.preferences.tone_down_tiles = !self.preferences.tone_down_tiles
                    }
                    MENU_BACKDROP_ROW => {
                        self.preferences.menu_backdrop = self.preferences.menu_backdrop.next()
                    }
                    MUSIC_ROW => {
                        self.preferences.music = !self.preferences.music;
                        self.music_paused = false;
                    }
                    MUSIC_WHEN_ROW => {
                        self.preferences.music_when = self.preferences.music_when.next()
                    }
                    MUSIC_SOURCE_ROW => {
                        self.open_music_source();
                        return vec![];
                    }
                    MUSIC_LEVEL_ROW => {
                        // 10 % to 100 % in steps of 10, round again.
                        let steps = (self.preferences.music_level * 10.).round() as i32;
                        self.preferences.music_level =
                            if steps >= 10 { 1 } else { steps.max(0) + 1 } as f32 / 10.;
                    }
                    MUSIC_DISPLAY_ROW => {
                        self.preferences.music_display = match self.preferences.music_display {
                            crate::model::MusicDisplay::NowPlaying => {
                                crate::model::MusicDisplay::Note
                            }
                            crate::model::MusicDisplay::Note => {
                                crate::model::MusicDisplay::NowPlaying
                            }
                        }
                    }
                    MORE_APPS_ROW => {
                        self.preferences.more_apps_hint = self.preferences.more_apps_hint.next()
                    }
                    PIXEL_SHIFT_ROW => self.preferences.pixel_shift = !self.preferences.pixel_shift,
                    DAY_NIGHT_ROW => self.preferences.day_night = !self.preferences.day_night,
                    WEATHER_EFFECTS_ROW => {
                        self.preferences.weather_effects = !self.preferences.weather_effects
                    }
                    UI_SOUNDS_ROW => self.preferences.ui_sounds = !self.preferences.ui_sounds,
                    HOLIDAY_REMINDERS_ROW => {
                        self.preferences.holiday_reminders = !self.preferences.holiday_reminders
                    }
                    POWER_ON_ROW => self.preferences.power_on = self.preferences.power_on.next(),
                    HOLIDAYS_ROW => {
                        self.preferences.holiday_mode = self.preferences.holiday_mode.next()
                    }
                    SCREEN_SAVER_ROW => {
                        self.preferences.screen_saver_hold =
                            self.preferences.screen_saver_hold.next()
                    }
                    WALLPAPER_TINT_ROW => {
                        self.preferences.wallpaper_tint = self.preferences.wallpaper_tint.next()
                    }
                    UI_SOUND_LEVEL_ROW => {
                        self.preferences.ui_sound_level = self.preferences.ui_sound_level.next()
                    }
                    UI_SOUND_OUTPUT_ROW => {
                        // Default, then each output the TV offers, then back to Default.
                        let outputs = &self.ui_sound_outputs;
                        let next = match &self.preferences.ui_sound_output {
                            None => outputs.first().cloned(),
                            Some(current) => outputs
                                .iter()
                                .position(|output| output == current)
                                .and_then(|index| outputs.get(index + 1))
                                .cloned(),
                        };
                        self.preferences.ui_sound_output = next;
                        self.ui_sounds_detail = None;
                    }
                    APP_SORTING_ROW => {
                        self.preferences.app_sorting = self.preferences.app_sorting.next()
                    }
                    SPOTLIGHT_FIRST_ROW => {
                        self.preferences.spotlight_first = !self.preferences.spotlight_first;
                    }
                    SPOTLIGHT_ROWS_ROW => {
                        self.open_spotlight_rows();
                        return vec![];
                    }
                    WATCHLIST_ROWS_ROW => {
                        self.open_spotlight_rows();
                        self.use_feed(true);
                        return vec![];
                    }
                    SPOTLIGHT_LAYOUT_ROW => {
                        self.preferences.spotlight_showcase = !self.preferences.spotlight_showcase;
                    }
                    SPOTLIGHT_NUVIO_ROW => {
                        self.preferences.spotlight_nuvio = !self.preferences.spotlight_nuvio;
                    }
                    SPOTLIGHT_ROW => {
                        self.preferences.spotlight = !self.preferences.spotlight;
                        if !self.preferences.spotlight {
                            self.spotlight_open = false;
                        }
                    }
                    DRAWER_TOOLBAR_ROW => {
                        self.preferences.drawer_toolbar = !self.preferences.drawer_toolbar;
                        if !self.preferences.drawer_toolbar {
                            // Nothing on screen could clear these any more.
                            self.query.clear();
                            if self.filter != 5 {
                                self.filter = 0;
                            }
                        }
                    }
                    QUICK_PANEL_ROW => {
                        self.subpage = Some(Subpage::QuickPanel);
                        self.focus = Target::QuickToggle(crate::model::QuickKey::ALL[0]);
                        self.scroll = 0.;
                        return vec![];
                    }
                    AMBIENT_ROW => {
                        let current = AMBIENT_CHOICES
                            .iter()
                            .position(|&m| m == self.preferences.ambient_minutes)
                            .unwrap_or(0);
                        self.preferences.ambient_minutes =
                            AMBIENT_CHOICES[(current + 1) % AMBIENT_CHOICES.len()];
                    }
                    4 => {
                        self.subpage = Some(Subpage::Language);
                        self.focus = Target::Choice(self.preferences.language.index());
                        if !self.preferences.reduced_motion {
                            self.panel_started = Some(Instant::now());
                        }
                        return vec![];
                    }
                    5 => return vec![Effect::Quit],
                    APP_MANAGER_ROW => {
                        self.app_manager = None;
                        self.overlay = Some(Overlay::AppManager);
                        self.focus = Target::CloseDialog;
                        self.pressed = None;
                        return vec![];
                    }
                    APP_UPDATES_ROW => {
                        self.subpage = Some(Subpage::AppUpdates);
                        self.focus = self
                            .watched_apps()
                            .first()
                            .map_or(Target::CheckAppUpdates, |&index| Target::AppUpdate(index));
                        self.scroll = 0.;
                        if !self.preferences.reduced_motion {
                            self.panel_started = Some(Instant::now());
                        }
                        return vec![];
                    }
                    9 => {
                        self.reset_icon_cache = true;
                        return vec![];
                    }
                    7 => {
                        self.subpage = Some(Subpage::TextRendering);
                        self.focus = Target::Choice(self.preferences.text_rendering.index());
                        self.scroll = 0.;
                        if !self.preferences.reduced_motion {
                            self.panel_started = Some(Instant::now());
                        }
                        return vec![];
                    }
                    _ => return vec![Effect::Reload],
                }
                return vec![Effect::Save];
            }
            Target::Background(_) => {
                self.options();
            }
            Target::WallpaperOptions => {
                self.subpage = Some(Subpage::WallpaperOptions);
                self.focus = Target::WallpaperGradient;
                self.scroll = 0.;
                self.panel_started = (!self.preferences.reduced_motion).then(Instant::now);
            }
            Target::WallpaperCycle => {
                (
                    self.preferences.wallpaper_cycle,
                    self.preferences.cycle_interval,
                ) = crate::wallpaper_cycle::Interval::step(
                    self.preferences.wallpaper_cycle,
                    self.preferences.cycle_interval,
                );
                self.preferences.wallpaper_changed = unix_now();
                return vec![Effect::Save];
            }
            Target::WallpaperGradient => {
                use crate::model::GradientStrength::{Light, Medium, Strong};
                let preferences = &mut self.preferences;
                (
                    preferences.wallpaper_gradient,
                    preferences.gradient_strength,
                ) = match (
                    preferences.wallpaper_gradient,
                    preferences.gradient_strength,
                ) {
                    (false, _) => (true, Light),
                    (true, Light) => (true, Medium),
                    (true, Medium) => (true, Strong),
                    (true, Strong) => (false, Strong),
                };
                return vec![Effect::Save];
            }
            Target::UseBackground => {
                let Some(Overlay::BackgroundOptions { id, .. }) = self.overlay.clone() else {
                    return vec![];
                };
                if self.deleting_wallpaper.as_deref() == Some(&id) {
                    return vec![];
                }
                if !self.background_ids().any(|known| known == id) {
                    return self.back();
                }
                if !self.preferences.reduced_motion && self.preferences.background != id {
                    self.previous_background =
                        Some((self.preferences.background.clone(), Instant::now()));
                    self.background_fade = BACKGROUND_FADE;
                }
                self.preferences.splash_background = Some(if crate::wallpapers::valid_id(&id) {
                    self.preferences.splash_background().to_owned()
                } else {
                    id.clone()
                });
                self.preferences.background = id;
                self.preferences.wallpaper_changed = unix_now();
                self.back();
                return vec![Effect::Save];
            }
            Target::RemoveCollection => {
                if let Some(id) = self.removable_collection().map(str::to_owned) {
                    self.preferences
                        .created_collections
                        .retain(|known| *known != id);
                    self.preferences.collection_schedules.remove(&id);
                    if self
                        .preferences
                        .collection_pick
                        .as_ref()
                        .is_some_and(|pick| pick.id == id)
                    {
                        self.preferences.collection_pick = None;
                    }
                    self.gallery_collection = None;
                    self.focus = Target::WallpaperCollection;
                    self.dirty = true;
                    return vec![Effect::Save];
                }
            }
            Target::DiscoverOpen => {
                let collection = self.gallery_collection().to_owned();
                self.subpage = Some(Subpage::Discover);
                self.scroll = 0.;
                self.dirty = true;
                if self.discover.collection == collection && !self.discover.photos.is_empty() {
                    self.focus = Target::Suggestion(0);
                    return vec![];
                }
                let query = match collection.as_str() {
                    crate::collections::PHOTOS => "landscape".to_string(),
                    other => crate::collections::name(other),
                };
                self.discover = Discover {
                    collection,
                    query: query.clone(),
                    page: 1,
                    loading: true,
                    ..Discover::default()
                };
                self.focus = Target::MoreSuggestions;
                return vec![Effect::Suggest { query, page: 1 }];
            }
            Target::Suggestion(index) => {
                // Already saved here: say where instead of downloading it twice.
                if let Some(owner) = self
                    .discover
                    .photos
                    .get(index)
                    .and_then(|item| self.suggestion_owner(&item.suggestion.photo.id))
                {
                    self.notify(format!("Already in {owner}"));
                    return vec![];
                }
                if let Some(item) = self.discover.photos.get_mut(index)
                    && matches!(
                        item.status,
                        SuggestionStatus::Ready | SuggestionStatus::Failed
                    )
                {
                    item.status = SuggestionStatus::Adding;
                    self.dirty = true;
                    return vec![Effect::AddSuggestion {
                        id: item.suggestion.photo.id.clone(),
                        collection: self.discover.collection.clone(),
                    }];
                }
            }
            Target::MoreSuggestions => {
                if !self.discover.loading && !self.discover.exhausted {
                    self.discover.loading = true;
                    self.discover.page += 1;
                    self.dirty = true;
                    return vec![Effect::Suggest {
                        query: self.discover.query.clone(),
                        page: self.discover.page,
                    }];
                }
            }
            Target::WallpaperCollection => {
                let current = self.gallery_collection().to_owned();
                let index = self
                    .collections()
                    .iter()
                    .position(|(id, _)| *id == current)
                    .unwrap_or(0);
                self.subpage = Some(Subpage::Collections);
                self.focus = Target::Choice(index);
                self.scroll = 0.;
                self.dirty = true;
            }
            Target::MoveBackground => {
                if let Some(Overlay::BackgroundOptions { id, .. }) = self.overlay.clone() {
                    let current = self.wallpaper_collection(&id).to_owned();
                    let index = self
                        .collections()
                        .iter()
                        .position(|(collection, _)| *collection == current)
                        .unwrap_or(0);
                    self.overlay = None;
                    self.panel_started = None;
                    self.subpage = Some(Subpage::MoveCollection(id));
                    self.focus = Target::Choice(index);
                    self.scroll = 0.;
                    self.dirty = true;
                }
            }
            Target::NightBackground => {
                if let Some(Overlay::BackgroundOptions { id, .. }) = &self.overlay {
                    let night = &mut self.preferences.night_wallpapers;
                    if let Some(index) = night.iter().position(|item| item == id) {
                        night.remove(index);
                    } else {
                        night.push(id.clone());
                    }
                    self.dirty = true;
                    return vec![Effect::Save];
                }
            }
            Target::DeleteBackground => {
                if let Some(Overlay::BackgroundOptions { id, restore }) = self.overlay.clone()
                    && self.can_delete_background(&id)
                    && self.deleting_wallpaper.is_none()
                {
                    self.overlay = Some(Overlay::BackgroundDelete { id, restore });
                    self.focus = Target::CancelDelete;
                    self.pointer = false;
                    self.pressed = None;
                    self.panel_started = None;
                }
            }
            Target::InputMode(id) => {
                let mode = self
                    .preferences
                    .input_modes
                    .get(&id)
                    .copied()
                    .unwrap_or_default();
                self.subpage = Some(Subpage::Input(id));
                if !self.preferences.reduced_motion {
                    self.panel_started = Some(Instant::now());
                }
                self.focus = Target::Choice(match mode {
                    InputMode::On => 0,
                    InputMode::Off => 1,
                    InputMode::Auto => 2,
                });
            }
            Target::Choice(index) => {
                match self.subpage.clone() {
                    Some(Subpage::Collections) => {
                        let collections = self.collections();
                        if let Some((id, _)) = collections.get(index) {
                            self.preferences.collection_pick = Some(crate::collections::Pick {
                                id: id.clone(),
                                at: unix_now() as i64,
                            });
                            self.gallery_collection = Some(id.clone());
                            self.close_subpage();
                        } else if index == collections.len() + self.custom_collections().len() {
                            self.open_keyboard(TextField::CollectionName);
                            return vec![];
                        } else if let Some(id) =
                            self.custom_collections().get(index - collections.len())
                        {
                            let schedules = &mut self.preferences.collection_schedules;
                            match crate::collections::Schedule::next(schedules.get(id).copied()) {
                                Some(next) => schedules.insert(id.clone(), next),
                                None => schedules.remove(id),
                            };
                            self.dirty = true;
                        }
                        return vec![Effect::Save];
                    }
                    Some(Subpage::MoveCollection(wallpaper)) => {
                        let Some((collection, _)) = self.collections().into_iter().nth(index)
                        else {
                            return vec![];
                        };
                        let uploaded = self
                            .wallpapers
                            .iter()
                            .find(|item| item.id == wallpaper)
                            .and_then(|item| item.collection.clone())
                            .unwrap_or_else(|| crate::collections::PHOTOS.into());
                        if collection == uploaded {
                            self.preferences.wallpaper_collections.remove(&wallpaper);
                        } else {
                            self.preferences
                                .wallpaper_collections
                                .insert(wallpaper, collection);
                        }
                        self.close_subpage();
                        return vec![Effect::Save];
                    }
                    Some(Subpage::ClockFormat) => self.preferences.hour_24 = index == 1,
                    Some(Subpage::TimeFormat) => self.preferences.show_seconds = index == 1,
                    Some(Subpage::ClockSize) => {
                        self.preferences.clock_size = crate::model::ClockSize::ALL[index.min(3)];
                    }
                    Some(Subpage::DateFormat) => {
                        self.preferences.date_format = crate::model::DateFormat::ALL[index.min(3)];
                    }
                    Some(Subpage::InputIcons(id)) => {
                        let icon = if index == 0 {
                            ""
                        } else if let Some((icon, _)) = crate::model::INPUT_ICONS.get(index - 1) {
                            *icon
                        } else {
                            return vec![];
                        };
                        let changed = self.preferences.set_input_icon(&id, icon);
                        self.close_subpage();
                        return if changed { vec![Effect::Save] } else { vec![] };
                    }
                    Some(Subpage::Input(id)) => {
                        self.preferences.input_modes.insert(
                            id,
                            [InputMode::On, InputMode::Off, InputMode::Auto][index.min(2)],
                        );
                    }
                    Some(Subpage::Temperature) => {
                        self.preferences.temperature_unit = if index == 1 {
                            Unit::Fahrenheit
                        } else {
                            Unit::Celsius
                        }
                    }
                    Some(Subpage::WallpaperOptions | Subpage::AppUpdates) => return vec![],
                    Some(Subpage::MusicSource) => {
                        let Some((Some(source), _, _)) =
                            self.music_sources().into_iter().nth(index)
                        else {
                            return vec![];
                        };
                        self.preferences.music_source = source;
                        self.music_paused = false;
                    }
                    Some(Subpage::Language) => {
                        self.preferences.language =
                            Language::ALL[index.min(Language::ALL.len() - 1)];
                        self.weather.cancel_search();
                    }
                    Some(Subpage::TextRendering) => {
                        let mode = TextRendering::ALL[index.min(TextRendering::ALL.len() - 1)];
                        if mode != self.preferences.text_rendering {
                            self.preferences.text_rendering = mode;
                            self.notify(self.preferences.language.t("textRenderingRestart"));
                        }
                    }
                    Some(
                        Subpage::WeatherLocation
                        | Subpage::QuickPanel
                        | Subpage::Greeting
                        | Subpage::Date
                        | Subpage::AppNames
                        | Subpage::Clock
                        | Subpage::Weather
                        | Subpage::Shortcuts
                        | Subpage::Inputs
                        | Subpage::Discover
                        | Subpage::SpotlightRows,
                    ) => {
                        return vec![];
                    }
                    None => return vec![],
                }
                self.close_subpage();
                return vec![Effect::Save];
            }
            Target::Option(index) => {
                if index == 2 {
                    if let Some(Overlay::Options { id, restore }) = &self.overlay
                        && crate::platform::can_uninstall(id)
                        && self.uninstalling.is_none()
                        && self.inventory.apps.iter().any(|app| &app.id == id)
                    {
                        self.overlay = Some(Overlay::Delete {
                            id: id.clone(),
                            restore: restore.clone(),
                        });
                        self.focus = Target::CancelDelete;
                        self.pointer = false;
                        self.pressed = None;
                        self.panel_started = None;
                    }
                    return vec![];
                }
                let Some(Overlay::Options { id, restore }) = self.overlay.take() else {
                    return vec![];
                };
                self.panel_started = None;
                let old_ids: Vec<_> = self.apps().iter().map(|a| a.id.clone()).collect();
                let old_index = old_ids.iter().position(|item| item == &id).unwrap_or(0);
                let mut favorites = self.preferences.favorites(&self.inventory.apps);
                let title = self
                    .inventory
                    .apps
                    .iter()
                    .find(|app| app.id == id)
                    .map_or(id.clone(), |app| self.preferences.app_title(app).to_owned());
                if index == 0 {
                    if favorites.contains(&id) {
                        favorites.retain(|item| item != &id);
                        self.notify(
                            self.preferences
                                .language
                                .format("favoriteRemoved", &[("app", &title)]),
                        );
                    } else {
                        favorites.push(id.clone());
                        self.notify(
                            self.preferences
                                .language
                                .format("favoriteAdded", &[("app", &title)]),
                        );
                    }
                    self.preferences.hidden.retain(|item| item != &id);
                    self.preferences.favorites = Some(favorites);
                } else if index == 1 {
                    if self.preferences.hidden.contains(&id) {
                        self.preferences.hidden.retain(|item| item != &id);
                        self.notify(
                            self.preferences
                                .language
                                .format("appRestored", &[("app", &title)]),
                        );
                    } else {
                        self.preferences.hidden.push(id.clone());
                        self.notify(
                            self.preferences
                                .language
                                .format("appHidden", &[("app", &title)]),
                        );
                    }
                }
                if self.filter == 5 && self.hidden_count() == 0 {
                    self.filter = 0;
                }
                self.focus = restore;
                self.pointer = false;
                if let Target::App(id) = &self.focus {
                    let apps = self.apps();
                    if !apps.iter().any(|app| &app.id == id) {
                        self.focus = apps
                            .get(old_index.min(apps.len().saturating_sub(1)))
                            .map(|app| Target::App(app.id.clone()))
                            .unwrap_or_else(|| self.first_content());
                    }
                }
                return if index < 2 {
                    vec![Effect::Save]
                } else {
                    vec![]
                };
            }
            Target::CancelDelete => return self.back(),
            Target::ConfirmDelete => {
                if let Some(Overlay::BackgroundDelete { id, .. }) = self.overlay.clone() {
                    if self.can_delete_background(&id) && self.deleting_wallpaper.is_none() {
                        if crate::wallpapers::valid_id(&id) {
                            self.deleting_wallpaper = Some(id.clone());
                            self.focus = Target::CancelDelete;
                            return vec![Effect::DeleteWallpaper(id)];
                        }
                        // Packaged assets remain intact; persist removal from the gallery.
                        self.finish_background_delete(&id);
                        return vec![Effect::Save];
                    }
                    return vec![];
                }
                if let Some(Overlay::Delete { id, .. }) = &self.overlay
                    && self.uninstalling.is_none()
                    && crate::platform::can_uninstall(id)
                    && self.inventory.apps.iter().any(|app| &app.id == id)
                {
                    self.uninstalling = Some(id.clone());
                    self.focus = Target::CancelDelete;
                    return vec![Effect::Uninstall(id.clone())];
                }
            }
            Target::Key(index) => match KEYS[index] {
                "Space" => self.text(" "),
                "Delete" => self.delete(),
                "Clear" => match self.keyboard_field {
                    TextField::Location => self.weather.edit(String::new()),
                    TextField::Name => self.greeting_name_draft.clear(),
                    TextField::InputName => self.input_name.clear(),
                    TextField::AppName => self.app_name_draft.clear(),
                    TextField::CollectionName => self.collection_name.clear(),
                    TextField::Apps => self.query.clear(),
                },
                "Done" => {
                    self.overlay = None;
                    self.panel_started = None;
                    self.focus = self.keyboard_return();
                    return self.commit_text_input();
                }
                key => self.text(key),
            },
            _ => {}
        }
        vec![]
    }

    pub fn back(&mut self) -> Vec<Effect> {
        self.pointer = false;
        self.dirty = true;
        if self.moving.take().is_some() {
            return vec![];
        }
        // The music source dropdown closes back to its button.
        if self.music_sources_open {
            self.close_music_sources();
            return vec![];
        }
        // The note's music controls close back to the note.
        if self.music_panel {
            self.music_panel = false;
            self.focus = Target::MusicNote;
            return vec![];
        }
        if matches!(self.overlay, Some(Overlay::Seerr { .. })) {
            self.close_seerr();
            return vec![];
        }
        if let Some(overlay) = self.overlay.take() {
            self.panel_started = None;
            if let Overlay::BackgroundDelete { id, restore } = overlay {
                self.overlay = Some(Overlay::BackgroundOptions { id, restore });
                self.focus = Target::DeleteBackground;
                self.pressed = None;
                return vec![];
            }
            if let Overlay::BackgroundOptions { id, .. } = overlay {
                self.focus = self.background_target(&id);
                self.pressed = None;
                return vec![];
            }
            if matches!(overlay, Overlay::WallpaperUpload) {
                self.wallpaper_upload = None;
                self.focus = Target::UploadWallpaper;
                self.pressed = None;
                return vec![];
            }
            if matches!(overlay, Overlay::TileEditor) {
                self.tile_editor = None;
                self.focus = Target::TileEditor;
                self.pressed = None;
                return vec![];
            }
            if matches!(overlay, Overlay::AppManager) {
                self.app_manager = None;
                self.focus = Target::Setting(APP_MANAGER_ROW);
                self.pressed = None;
                return vec![];
            }
            if let Overlay::Delete { id, restore } = overlay {
                self.overlay = Some(Overlay::Options { id, restore });
                self.focus = Target::Option(2);
                self.pressed = None;
                return vec![];
            }
            if matches!(overlay, Overlay::Recents { .. }) {
                self.recents.closing_focus = Some(self.focus.clone());
                self.recents.updated = Instant::now();
                self.pressed = None;
                if self.preferences.reduced_motion {
                    self.recents.visibility = 0.;
                    self.recents.closing_focus = None;
                }
            }
            if matches!(overlay, Overlay::Inputs) {
                // Back from the Inputs list returns to the quick panel it came from.
                self.overlay = Some(Overlay::Quick);
                self.focus = Target::Quick(crate::model::QuickKey::Inputs);
                self.pressed = None;
                return vec![];
            }
            if matches!(overlay, Overlay::Videos) {
                // So does Back from the Screensaver videos list.
                self.overlay = Some(Overlay::Quick);
                self.focus = Target::Quick(crate::model::QuickKey::Videos);
                self.pressed = None;
                return vec![];
            }
            if matches!(overlay, Overlay::Quick) {
                self.close_quick();
                return vec![];
            }
            if let Overlay::Options { restore, .. } | Overlay::Recents { restore } = overlay {
                self.focus = restore;
                self.recents.pending = None;
                self.reconcile_focus();
                return vec![];
            }
            self.focus = self.keyboard_return();
            return self.commit_text_input();
        }
        if self.page == Page::Settings && self.subpage.is_some() {
            self.close_subpage();
            return vec![];
        }
        if self.page == Page::Settings && !matches!(self.focus, Target::Nav(_)) {
            if matches!(self.focus, Target::Sidebar(_)) {
                self.focus = Target::Nav(2);
            } else {
                self.focus = Target::Sidebar(self.section);
            }
            self.scroll = 0.;
            return vec![];
        }
        if self.page == Page::Apps
            && matches!(self.focus, Target::Search | Target::ClearSearch)
            && !self.query.is_empty()
        {
            self.query.clear();
            self.focus = Target::Search;
            self.scroll = 0.;
            return vec![];
        }
        if self.page == Page::Apps {
            self.close_drawer()
        } else if self.page != Page::Home {
            self.return_home()
        } else if self.preferences.back_recents {
            self.open_recents()
        } else {
            // With the Recent apps shortcut off, Back on Home returns to the first favourite,
            // scrolling the strip back to its beginning.
            self.home_scroll = 0.;
            self.focus = self.first_content();
            vec![]
        }
    }

    /// The Back-button shortcut to Recent apps (Back on Home, or held anywhere), unless the owner
    /// turned it off in Settings → General.
    pub fn back_recents(&mut self) -> Vec<Effect> {
        if self.preferences.back_recents {
            self.open_recents()
        } else {
            vec![]
        }
    }
}

/// Smooth start and finish for a 0–1 progress.
pub(crate) fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

/// Linear blend of two 0xRRGGBB colours.
fn mix(from: u32, to: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let a = ((from >> shift) & 0xff) as f32;
        let b = ((to >> shift) & 0xff) as f32;
        ((a + (b - a) * t.clamp(0., 1.)).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// Spotlight's Plex rows, as last loaded (fork).
#[derive(Clone, Debug, Default)]
pub struct Spotlight {
    pub rows: Vec<crate::plex::Row>,
    pub loading: bool,
    pub error: Option<String>,
    pub loaded: Option<Instant>,
    /// The position last focused in each row, so Up and Down come back to it.
    pub columns: Vec<usize>,
    /// Every row Plex offered at the last load (id, title), in Lume's default order.
    pub available: Vec<(String, String)>,
    /// In the row chooser, the row being moved, by its place in the list.
    pub moving: Option<usize>,
    /// Cards whose showcase details were asked for, by key.
    pub details_asked: std::collections::HashSet<String>,
    /// The Watchlist's genre rows that are off unless the user turns them on.
    pub default_off: Vec<String>,
    /// Loads in a row that failed or came without the home server (B258); 0 after a full load.
    pub failures: u32,
}

impl Spotlight {
    /// Whether to load the rows again: none yet, 15 minutes after a full load, or after a failure
    /// 10, 20 and 40 s, then once a minute (B258; asked only while the tab is open).
    pub fn stale(&self) -> bool {
        let Some(loaded) = self.loaded else {
            return true;
        };
        let wait = match self.failures {
            0 => SPOTLIGHT_STALE,
            1 => Duration::from_secs(10),
            2 => Duration::from_secs(20),
            3 => Duration::from_secs(40),
            _ => Duration::from_secs(60),
        };
        loaded.elapsed() > wait
    }
}

/// Where a Spotlight card opens.
pub enum CardDestination<'a> {
    /// One of the user's services, by its offer and the app's id.
    Service(&'a crate::plex::Offer, String),
    /// PlxNative, with its launch params.
    PlxNative(serde_json::Value),
    /// Nuvio Native, once the Discover title's TMDB id is known.
    Nuvio(String),
    Plex,
}

/// `available` (id, title) in Lume's order, rearranged by `saved` (ids in the user's order).
/// An id `saved` lacks goes right after the nearest row before it in Lume's order that is
/// already placed, or first.
pub fn arrange(available: &[(String, String)], saved: &[String]) -> Vec<(String, String)> {
    let mut result: Vec<(String, String)> = saved
        .iter()
        .filter_map(|id| available.iter().find(|(known, _)| known == id).cloned())
        .collect();
    for (index, entry) in available.iter().enumerate() {
        if result.iter().any(|(id, _)| *id == entry.0) {
            continue;
        }
        let after = available[..index]
            .iter()
            .rev()
            .find_map(|(before, _)| result.iter().position(|(id, _)| id == before));
        result.insert(after.map_or(0, |at| at + 1), entry.clone());
    }
    result
}

/// Spotlight reloads when shown after this long.
pub const SPOTLIGHT_STALE: Duration = Duration::from_secs(15 * 60);

/// The TV's Discover page: Unsplash suggestions for one collection.
#[derive(Clone, Debug, Default)]
pub struct Discover {
    pub collection: String,
    pub query: String,
    pub page: u32,
    pub photos: Vec<SuggestionItem>,
    pub loading: bool,
    /// The last page came back short, so there is nothing more to load.
    pub exhausted: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SuggestionItem {
    pub suggestion: crate::wallpapers::Suggestion,
    pub status: SuggestionStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionStatus {
    Ready,
    Adding,
    Added,
    Failed,
}
