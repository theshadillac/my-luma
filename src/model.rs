use crate::i18n::Language;
use crate::weather::{Location, Unit};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const CATEGORIES: [&str; 4] = ["Streaming", "Music", "Gaming", "Utilities"];
pub const BACKGROUNDS: [(&str, &str); 9] = [
    ("slate", "Slate"),
    ("midnight", "Midnight"),
    ("prism", "Prism"),
    ("dunes", "Monument Valley"),
    ("san-francisco", "San Francisco"),
    ("summit", "Summit"),
    ("forest", "Forest"),
    ("yosemite", "Yosemite"),
    ("northern-lights", "Northern lights"),
];

// Generic fallbacks use delimited words, so "game" does not match "endgame".
// Non-ASCII bytes count as boundaries for localized titles. Curated vector
// branding is selected separately by exact ID in branding.rs.
fn contains_word(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    haystack.match_indices(needle).any(|(start, matched)| {
        let end = start + matched.len();
        let before_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let after_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        before_ok && after_ok
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct App {
    pub id: String,
    pub title: String,
    pub brand: String,
    pub category: String,
    #[serde(skip)]
    pub icon: Option<crate::app_artwork::Source>,
    /// The interface icon a shortcut tile shows; empty for real apps.
    #[serde(skip)]
    pub mark: &'static str,
    /// The installed version the TV reports; empty when unknown.
    #[serde(skip)]
    pub version: String,
}

impl App {
    pub fn new(id: &str, title: &str) -> Self {
        if id.starts_with(CUSTOM_TILE_PREFIX) {
            return Self {
                id: id.into(),
                title: title.into(),
                brand: "custom".into(),
                category: "Utilities".into(),
                icon: None,
                mark: TILE_ICONS[0].0,
                version: String::new(),
            };
        }
        let identity = format!("{id} {title}").to_lowercase();
        let generic = [
            ("kodi", "kodi", "Streaming"),
            ("moonlight", "moonlight", "Gaming"),
            ("limelight", "moonlight", "Gaming"),
            ("game", "gaming", "Gaming"),
            ("hbchannel", "homebrew", "Utilities"),
        ]
        .into_iter()
        .find_map(|(needle, brand, category)| {
            contains_word(&identity, needle).then_some((brand, category))
        })
        .unwrap_or(("generic", "Utilities"));
        let (brand, category) =
            crate::branding::for_app(id).map_or(generic, |brand| (brand.key, brand.category));
        Self {
            id: id.into(),
            title: title.into(),
            brand: brand.into(),
            category: category.into(),
            icon: None,
            mark: "",
            version: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Input {
    pub id: String,
    pub title: String,
    pub port: String,
    pub connected: Option<bool>,
    /// Optional signal information; never overrides the cable state or Auto visibility.
    pub signal: Option<bool>,
    /// The source showing on this input right now, by the name its picture is tagged with
    /// ("PS5" behind a receiver). Only while it is on; see `platform::live_device`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub apps: Vec<App>,
    pub inputs: Vec<Input>,
    /// Whether webOS Quick Menu (`state::QUICK_MENU_APP`) is installed (fork). It hides itself
    /// from app lists, so it is never in `apps`.
    pub quick_menu: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
pub enum InputMode {
    #[default]
    Auto,
    On,
    Off,
}

/// POST is the default because Home Assistant webhooks accept only POST and PUT
/// unless GET is enabled on the trigger.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum TileMethod {
    Get,
    #[default]
    Post,
}

impl TileMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// A home-screen tile that fires a one-way HTTP request instead of launching
/// an app. Its id lives in `favorites`/`hidden` like any real app id, so
/// ordering, favoriting and hiding reuse the existing machinery unchanged.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct CustomTile {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub method: TileMethod,
    /// One of `TILE_ICONS`; empty shows the first.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
}

impl CustomTile {
    pub fn icon(&self) -> &'static str {
        TILE_ICONS
            .iter()
            .find(|(icon, _)| *icon == self.icon)
            .map_or(TILE_ICONS[0].0, |(icon, _)| icon)
    }
}

/// Interface icons a shortcut tile can show, with their message keys.
pub const TILE_ICONS: [(&str, &str); 15] = [
    ("weather-moon", "iconMoon"),
    ("weather-sun", "iconSun"),
    ("weather-cloud", "iconCloud"),
    ("tv", "iconTv"),
    ("power", "iconPower"),
    ("globe", "iconGlobe"),
    ("clock", "iconClock"),
    ("coffee", "iconCoffee"),
    ("gaming", "iconGaming"),
    ("heart", "iconHeart"),
    ("location", "iconLocation"),
    ("thermometer", "iconThermometer"),
    ("sparkles", "iconSparkles"),
    ("alert", "iconAlert"),
    ("eye", "iconEye"),
];

pub const CUSTOM_TILE_PREFIX: &str = "custom.";
pub const TILE_LIMIT: usize = 64;
pub const TILE_URL_LIMIT: usize = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DateFormat {
    #[default]
    Localized,
    DayMonthYear,
    MonthDayYear,
    YearMonthDay,
}

impl DateFormat {
    pub const ALL: [Self; 4] = [
        Self::Localized,
        Self::DayMonthYear,
        Self::MonthDayYear,
        Self::YearMonthDay,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|format| *format == self).unwrap()
    }

    pub fn label(self, language: Language) -> &'static str {
        match self {
            Self::Localized => language.t("dateLocalized"),
            Self::DayMonthYear => "DD.MM.YYYY",
            Self::MonthDayYear => "MM/DD/YYYY",
            Self::YearMonthDay => "YYYY-MM-DD",
        }
    }

    pub fn format(self, language: Language, now: time::OffsetDateTime) -> String {
        let (year, month, day) = (now.year(), now.month() as u8, now.day());
        match self {
            Self::Localized => language.date(now),
            Self::DayMonthYear => format!("{day:02}.{month:02}.{year:04}"),
            Self::MonthDayYear => format!("{month:02}/{day:02}/{year:04}"),
            Self::YearMonthDay => format!("{year:04}-{month:02}-{day:02}"),
        }
    }
}

/// Size of the clock in the header (#180).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockSize {
    Small,
    #[default]
    Medium,
    Large,
    ExtraLarge,
}

impl ClockSize {
    pub const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Large, Self::ExtraLarge];
    /// Font size in 1080p units; Medium is the original 24 px clock.
    pub fn font_size(self) -> f32 {
        match self {
            Self::Small => 20.,
            Self::Medium => 24.,
            Self::Large => 32.,
            Self::ExtraLarge => 40.,
        }
    }
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Small => "clockSizeSmall",
            Self::Medium => "clockSizeMedium",
            Self::Large => "clockSizeLarge",
            Self::ExtraLarge => "clockSizeExtraLarge",
        }
    }
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|size| *size == self).unwrap_or(1)
    }
}

/// Where Home's clock block sits (fork option, glass clock): higher, centred or lower, or
/// left-aligned in the upper-left corner, where ambient keeps it too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockPosition {
    Higher,
    #[default]
    Default,
    Lower,
    UpperLeft,
}

impl ClockPosition {
    pub const ALL: [Self; 4] = [Self::Higher, Self::Default, Self::Lower, Self::UpperLeft];
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Higher => "positionHigher",
            Self::Default => "positionDefault",
            Self::Lower => "positionLower",
            Self::UpperLeft => "positionUpperLeft",
        }
    }
    pub fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|p| *p == self).unwrap_or(1) + 1) % Self::ALL.len()]
    }
}

fn deserialize_clock_position<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<ClockPosition, D::Error> {
    Ok(
        match serde_json::Value::deserialize(deserializer)?.as_str() {
            Some("higher") => ClockPosition::Higher,
            Some("lower") => ClockPosition::Lower,
            Some("upper-left") => ClockPosition::UpperLeft,
            _ => ClockPosition::Default,
        },
    )
}

/// When background music plays: on Home, on the ambient screen, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MusicWhen {
    Home,
    Ambient,
    #[default]
    Both,
}

impl MusicWhen {
    pub const ALL: [Self; 3] = [Self::Home, Self::Ambient, Self::Both];
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Home => "musicHome",
            Self::Ambient => "musicAmbient",
            Self::Both => "musicBoth",
        }
    }
    pub fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|w| *w == self).unwrap_or(2) + 1) % Self::ALL.len()]
    }
}

fn deserialize_music_when<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<MusicWhen, D::Error> {
    Ok(
        match serde_json::Value::deserialize(deserializer)?.as_str() {
            Some("home") => MusicWhen::Home,
            Some("ambient") => MusicWhen::Ambient,
            _ => MusicWhen::Both,
        },
    )
}

/// How long the ambient screen keeps LG's own screen saver away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScreenSaverHold {
    #[default]
    OneHour,
    FourHours,
    Never,
}

impl ScreenSaverHold {
    pub const ALL: [Self; 3] = [Self::OneHour, Self::FourHours, Self::Never];
    pub fn label_key(self) -> &'static str {
        match self {
            Self::OneHour => "screenSaverHour",
            Self::FourHours => "screenSaverFourHours",
            Self::Never => "screenSaverNever",
        }
    }
    pub fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|hold| *hold == self).unwrap_or(0) + 1) % 3]
    }
    /// How long ambient holds LG's screen saver away; none is for good.
    pub fn duration(self) -> Option<std::time::Duration> {
        match self {
            Self::OneHour => Some(std::time::Duration::from_secs(60 * 60)),
            Self::FourHours => Some(std::time::Duration::from_secs(4 * 60 * 60)),
            Self::Never => None,
        }
    }
}

fn deserialize_screen_saver_hold<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<ScreenSaverHold, D::Error> {
    Ok(
        match serde_json::Value::deserialize(deserializer)?.as_str() {
            Some("four-hours") => ScreenSaverHold::FourHours,
            Some("never") => ScreenSaverHold::Never,
            _ => ScreenSaverHold::OneHour,
        },
    )
}

/// Where the background music comes from: the whole Plex library shuffled, one Plex playlist,
/// or an internet radio station (`crate::music::STATIONS`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MusicSource {
    #[default]
    Library,
    Playlist {
        key: String,
        title: String,
    },
    Radio {
        id: String,
    },
}

impl MusicSource {
    /// Only sources Lume can play: a playlist's key is a Plex number, a station one it knows.
    fn valid(self) -> Self {
        match &self {
            Self::Playlist { key, title }
                if !key.is_empty()
                    && key.len() < 20
                    && key.chars().all(|c| c.is_ascii_digit())
                    && title.len() < 200 =>
            {
                self
            }
            Self::Radio { id } if crate::music::station(id).is_some() => self,
            _ => Self::Library,
        }
    }
}

fn deserialize_music_source<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<MusicSource, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<MusicSource>(value)
        .unwrap_or_default()
        .valid())
}

/// How the music shows on Home: a now-playing line under the weather, or a note by the gear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MusicDisplay {
    #[default]
    NowPlaying,
    Note,
}

fn deserialize_music_display<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<MusicDisplay, D::Error> {
    Ok(
        match serde_json::Value::deserialize(deserializer)?.as_str() {
            Some("note") => MusicDisplay::Note,
            _ => MusicDisplay::NowPlaying,
        },
    )
}

/// How the big Home and ambient clock is drawn (fork option). Glass is the original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockStyle {
    #[default]
    Glass,
    Thin,
    Bold,
    Stacked,
    Minimal,
    Ticks,
    Dots,
    Ring,
}

impl ClockStyle {
    pub const ALL: [Self; 8] = [
        Self::Glass,
        Self::Thin,
        Self::Bold,
        Self::Stacked,
        Self::Minimal,
        Self::Ticks,
        Self::Dots,
        Self::Ring,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Glass => "glass",
            Self::Thin => "thin",
            Self::Bold => "bold",
            Self::Stacked => "stacked",
            Self::Minimal => "minimal",
            Self::Ticks => "ticks",
            Self::Dots => "dots",
            Self::Ring => "ring",
        }
    }
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Glass => "clockStyleGlass",
            Self::Thin => "clockStyleThin",
            Self::Bold => "clockStyleBold",
            Self::Stacked => "clockStyleStacked",
            Self::Minimal => "clockStyleMinimal",
            Self::Ticks => "clockStyleTicks",
            Self::Dots => "clockStyleDots",
            Self::Ring => "clockStyleRing",
        }
    }
    pub fn analog(self) -> bool {
        matches!(self, Self::Minimal | Self::Ticks | Self::Dots | Self::Ring)
    }
    pub fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|s| *s == self).unwrap_or(0) + 1) % Self::ALL.len()]
    }
}

/// Unknown or missing values keep the original glass clock instead of rejecting preferences.
fn deserialize_clock_style<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<ClockStyle, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(ClockStyle::ALL
        .into_iter()
        .find(|style| value.as_str() == Some(style.key()))
        .unwrap_or_default())
}

/// A button of the quick settings panel behind the gear (fork).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum QuickKey {
    Ambient,
    /// Screensaver videos from the Plex library named "Screensaver" (fork); shown only while that
    /// library has videos.
    Videos,
    Inputs,
    TvSettings,
    /// Switch wallpaper collections (fork).
    Collections,
    /// Open webOS Quick Menu, the TV-settings menu the remote's Settings button opens (fork);
    /// shown only while it is installed.
    QuickMenu,
}

impl QuickKey {
    pub const ALL: [Self; 6] = [
        Self::Ambient,
        Self::Videos,
        Self::Inputs,
        Self::Collections,
        Self::QuickMenu,
        Self::TvSettings,
    ];
    /// Stable name kept in preferences.
    pub fn key(self) -> &'static str {
        match self {
            Self::Ambient => "ambient",
            Self::Videos => "videos",
            Self::Inputs => "inputs",
            Self::TvSettings => "tv-settings",
            Self::Collections => "collections",
            Self::QuickMenu => "quick-menu",
        }
    }
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Ambient => "ambientNow",
            Self::Videos => "screensaverVideos",
            Self::Inputs => "inputs",
            Self::TvSettings => "tvSettings",
            Self::Collections => "collections",
            Self::QuickMenu => "quickMenu",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::Ambient => "clock",
            Self::Videos => "tv",
            Self::Inputs => "input-hdmi",
            Self::TvSettings => "settings",
            Self::Collections => "grid",
            // The remote's Settings button, which opens the same menu, carries a gear.
            Self::QuickMenu => "gear",
        }
    }
}

/// UI sound volume steps (fork option). Low matches upstream's original level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UiSoundLevel {
    Low,
    #[default]
    Medium,
    High,
}

impl UiSoundLevel {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Low => "volumeLow",
            Self::Medium => "volumeMedium",
            Self::High => "volumeHigh",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::Low,
        }
    }
}

/// Strength of the time-of-day wallpaper tint (fork option).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WallpaperTint {
    #[default]
    Off,
    Subtle,
    Medium,
}

impl WallpaperTint {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Off => "stateOff",
            Self::Subtle => "tintSubtle",
            Self::Medium => "tintMedium",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Subtle,
            Self::Subtle => Self::Medium,
            Self::Medium => Self::Off,
        }
    }

    /// Opacity of the wash at full strength (night, or the peak of dawn or golden hour).
    pub fn alpha(self) -> f32 {
        match self {
            Self::Off => 0.,
            Self::Subtle => 0.1,
            Self::Medium => 0.2,
        }
    }
}

/// How see-through Home's app tiles are around the selected one (fork option, 1.31.0). It
/// replaced the on/off "Dim other apps", whose "on" is `Strong`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TileTransparency {
    #[default]
    Off,
    Light,
    Medium,
    Strong,
}

impl TileTransparency {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Off => "stateOff",
            Self::Light => "levelLight",
            Self::Medium => "levelMedium",
            Self::Strong => "levelStrong",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Light,
            Self::Light => Self::Medium,
            Self::Medium => Self::Strong,
            Self::Strong => Self::Off,
        }
    }

    /// Opacity of the tiles that are not selected.
    pub fn alpha(self) -> f32 {
        match self {
            Self::Off => 1.,
            Self::Light => 0.8,
            Self::Medium => 0.64,
            Self::Strong => 0.48,
        }
    }
}

/// What lies behind Settings and the app drawer (fork option, 1.31.0): a soft copy of the
/// wallpaper, the wallpaper darkened, or the wallpaper as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuBackdrop {
    #[default]
    Blurred,
    Dimmed,
    AsIs,
}

impl MenuBackdrop {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Blurred => "backdropBlurred",
            Self::Dimmed => "backdropDimmed",
            Self::AsIs => "backdropAsIs",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Blurred => Self::Dimmed,
            Self::Dimmed => Self::AsIs,
            Self::AsIs => Self::Blurred,
        }
    }
}

/// How strongly the darkening gradient shades the wallpaper when it is on (fork option).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientStrength {
    Light,
    Medium,
    /// The original look: the fully shaded wallpaper.
    #[default]
    Strong,
}

impl GradientStrength {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Light => "gradientLight",
            Self::Medium => "gradientMedium",
            Self::Strong => "gradientStrong",
        }
    }

    /// How much of the shaded wallpaper is laid over the plain one.
    pub fn amount(self) -> f32 {
        match self {
            Self::Light => 0.35,
            Self::Medium => 0.65,
            Self::Strong => 1.,
        }
    }
}

/// How the app drawer orders apps after the favourites (fork option, from upstream 3.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppSorting {
    #[default]
    Alphabetical,
    Usage,
}

impl AppSorting {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Alphabetical => "appSortingAlphabetical",
            Self::Usage => "appSortingUsage",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Alphabetical => Self::Usage,
            Self::Usage => Self::Alphabetical,
        }
    }
}

/// What Luma shows when the TV comes back on from standby (fork option).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerOn {
    #[default]
    Home,
    Ambient,
}

impl PowerOn {
    pub fn next(self) -> Self {
        match self {
            Self::Home => Self::Ambient,
            Self::Ambient => Self::Home,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Home => "powerOnHome",
            Self::Ambient => "powerOnAmbient",
        }
    }
}

/// When Home shows the faint "More apps" hint under its last row (fork option).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MoreAppsHint {
    #[default]
    Always,
    Selected,
    Off,
}

impl MoreAppsHint {
    pub const ALL: [Self; 3] = [Self::Always, Self::Selected, Self::Off];
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Always => "hintAlways",
            Self::Selected => "hintSelected",
            Self::Off => "stateOff",
        }
    }
    pub fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|p| *p == self).unwrap_or(0) + 1) % Self::ALL.len()]
    }
}

fn deserialize_more_apps_hint<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<MoreAppsHint, D::Error> {
    Ok(
        match serde_json::Value::deserialize(deserializer)?.as_str() {
            Some("selected") => MoreAppsHint::Selected,
            Some("off") => MoreAppsHint::Off,
            _ => MoreAppsHint::Always,
        },
    )
}

/// Unknown or missing values keep the original medium clock instead of rejecting preferences.
fn deserialize_clock_size<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<ClockSize, D::Error> {
    Ok(
        match serde_json::Value::deserialize(deserializer)?.as_str() {
            Some("small") => ClockSize::Small,
            Some("large") => ClockSize::Large,
            Some("extra-large") => ClockSize::ExtraLarge,
            _ => ClockSize::Medium,
        },
    )
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub favorites: Option<Vec<String>>,
    pub custom_tiles: Vec<CustomTile>,
    pub hidden: Vec<String>,
    pub background: String,
    /// Last manually chosen splash, independent of automatic rotation.
    pub splash_background: Option<String>,
    pub deleted_backgrounds: Vec<String>,
    pub show_home_names: bool,
    /// An Inputs button in the top bar that opens a menu of Live TV and the inputs.
    pub inputs_menu: bool,
    /// Inputs left out of the Inputs menu, by app ID; separate from their Home card modes.
    pub inputs_menu_hidden: Vec<String>,
    pub show_app_names: bool,
    pub hour_24: bool,
    pub reduced_motion: bool,
    pub show_seconds: bool,
    /// Optional name appended to the Home greeting ("Good evening, Ana."). Empty = plain greeting.
    pub greeting_name: String,
    pub show_greeting: bool,
    pub show_date: bool,
    pub date_format: DateFormat,
    pub input_modes: BTreeMap<String, InputMode>,
    /// Custom names by input app ID; the TV's port and label stay visible as detail.
    pub input_names: BTreeMap<String, String>,
    /// Custom names by app ID (B191, fork): shown in place of the app's own title.
    pub app_names: BTreeMap<String, String>,
    /// Bundled input icon overrides by input app ID; absent means automatic detection.
    pub input_icons: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::weather::deserialize_enabled")]
    pub show_weather: bool,
    #[serde(deserialize_with = "crate::weather::deserialize_location")]
    pub weather_location: Option<Location>,
    #[serde(deserialize_with = "crate::weather::deserialize_unit")]
    pub temperature_unit: Unit,
    #[serde(deserialize_with = "crate::i18n::deserialize_language")]
    pub language: Language,
    /// Applied at launch because MSAA is selected when SDL creates the GL window.
    #[serde(deserialize_with = "crate::text_rendering::deserialize")]
    pub text_rendering: crate::text_rendering::TextRendering,
    /// Home opens with the favourites lowered to show more wallpaper (#85).
    pub landing_layout: bool,
    #[serde(deserialize_with = "crate::wallpaper_cycle::deserialize")]
    pub wallpaper_cycle: bool,
    /// How often the wallpaper changes while `wallpaper_cycle` is on.
    pub cycle_interval: crate::wallpaper_cycle::Interval,
    /// Rotation's shuffle: for each list it draws from (a collection, its day or night half),
    /// the wallpapers not yet shown in this pass (fork).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rotation_queue: BTreeMap<String, Vec<String>>,
    pub wallpaper_gradient: bool,
    /// Used while the gradient is on.
    pub gradient_strength: GradientStrength,
    /// Unix seconds of the last automatic or chosen wallpaper change, for the timed modes.
    pub wallpaper_changed: u64,
    /// Back on Home, or holding Back, opens Recent apps (#175).
    pub back_recents: bool,
    #[serde(deserialize_with = "deserialize_clock_size")]
    pub clock_size: ClockSize,
    /// Home shows a large frosted-glass clock in place of the greeting (fork option).
    pub glass_clock: bool,
    /// Home shows the next five days under the weather (fork option).
    pub show_forecast: bool,
    /// Minutes without input on Home before the ambient screen; 0 is off (fork option).
    pub ambient_minutes: u8,
    /// Home or the ambient screen when the TV comes back on.
    pub power_on: PowerOn,
    /// The selected app tile grows and lifts a little (fork option, on by default).
    pub tile_lift: bool,
    /// Where Home's clock block sits (fork option).
    #[serde(deserialize_with = "deserialize_clock_position")]
    pub clock_position: ClockPosition,
    /// How the big clock is drawn: digital looks or analog faces (fork option).
    #[serde(deserialize_with = "deserialize_clock_style")]
    pub clock_style: ClockStyle,
    /// The faint "More apps" hint under Home's last row (fork option).
    #[serde(deserialize_with = "deserialize_more_apps_hint")]
    pub more_apps_hint: MoreAppsHint,
    /// Quick settings buttons switched off, by `QuickKey::key` (Inputs follows `inputs_menu`).
    pub quick_hidden: Vec<String>,
    /// Nudges Home's clock block a few pixels every few minutes (OLED care, fork option).
    pub pixel_shift: bool,
    /// Day wallpapers by day, night ones after sunset (fork option).
    pub day_night: bool,
    /// Wallpapers marked for night, by background id.
    pub night_wallpapers: Vec<String>,
    /// Light rain or snow over Home's wallpaper while it rains or snows (fork option).
    pub weather_effects: bool,
    /// Category filters and the search box at the top of the app drawer (fork option).
    pub drawer_toolbar: bool,
    /// The app drawer's Apps | Spotlight tabs, with Plex rows (fork option, off by default).
    pub spotlight: bool,
    /// With Spotlight on, the drawer opens on Spotlight instead of the apps (fork option).
    pub spotlight_first: bool,
    /// On Home, the other app tiles turn translucent around the selected one (fork option).
    /// Since 1.31.0 it follows `tile_transparency` (on = any level), so an older Lume read the
    /// same settings as "Dim other apps" on or off.
    pub dim_others: bool,
    /// How translucent the other tiles are; unset in settings from before 1.31.0, which then
    /// read `dim_others` (on = Strong). Read it through `tile_transparency()`.
    pub tile_transparency: Option<TileTransparency>,
    /// Light tile cards (an icon with a light background, like YouTube TV's) are darkened to
    /// sit with the rest of the row; the selected tile shows its true colours (1.31.0).
    pub tone_down_tiles: bool,
    /// Behind Settings and the app drawer (1.31.0).
    pub menu_backdrop: MenuBackdrop,
    /// Spotlight's rows in the user's order, by row id; rows not listed keep Lume's order.
    pub spotlight_order: Vec<String>,
    /// Spotlight rows the user turned off, by row id.
    pub spotlight_hidden: Vec<String>,
    /// Watchlist genre rows the user turned on that Lume leaves off by default, by row id.
    pub watchlist_genres: Vec<String>,
    /// Spotlight's showcase layout: the chosen title's art and description above one row.
    pub spotlight_showcase: bool,
    /// Spotlight titles not in the library or on a service open in Nuvio Native (else Plex).
    pub spotlight_nuvio: bool,
    /// Background music from the user's Plex library while Lume is on screen.
    pub music: bool,
    /// The music's loudness, 0 to 1.
    pub music_level: f32,
    /// When the music plays: Home, ambient or both.
    #[serde(deserialize_with = "deserialize_music_when")]
    pub music_when: MusicWhen,
    /// How the music shows on Home.
    #[serde(deserialize_with = "deserialize_music_display")]
    pub music_display: MusicDisplay,
    /// Where the music comes from.
    #[serde(deserialize_with = "deserialize_music_source")]
    pub music_source: MusicSource,
    /// How long ambient keeps LG's screen saver away.
    #[serde(deserialize_with = "deserialize_screen_saver_hold")]
    pub screen_saver_hold: ScreenSaverHold,
    /// Short synthesized navigation, select and Back sounds (off by default).
    pub ui_sounds: bool,
    /// UI sound volume (fork option).
    pub ui_sound_level: UiSoundLevel,
    /// Audio output for UI sounds by its driver name; None plays to the default.
    pub ui_sound_output: Option<String>,
    /// Faint time-of-day colour over the wallpaper (fork option).
    pub wallpaper_tint: WallpaperTint,
    /// Collections chosen on the TV for wallpapers, overriding what the upload set.
    pub wallpaper_collections: std::collections::BTreeMap<String, String>,
    /// The collection last chosen by hand, and when.
    pub collection_pick: Option<crate::collections::Pick>,
    /// Custom collections that take over on their own on certain days.
    pub collection_schedules: std::collections::BTreeMap<String, crate::collections::Schedule>,
    /// Collections made on the TV, kept while they are still empty (fork). Collections from
    /// the phone exist through their wallpapers.
    pub created_collections: Vec<String>,
    /// A week before a holiday, remind on Home if its collection is still empty.
    pub holiday_reminders: bool,
    /// Whether holiday collections take over, mix in, or stay out entirely.
    pub holiday_mode: crate::collections::HolidayMode,
    /// The year each holiday was last reminded about, so it happens once a year.
    pub holiday_reminded: std::collections::BTreeMap<String, i32>,
    /// Drawer order: A–Z, or most launched first (fork option; favourites keep their order).
    pub app_sorting: AppSorting,
    /// Successful launches per app id, kept only on the TV, for the "Most used" order.
    pub app_launch_counts: std::collections::BTreeMap<String, u64>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            favorites: None,
            custom_tiles: vec![],
            hidden: vec![],
            background: "dunes".into(),
            splash_background: None,
            deleted_backgrounds: vec![],
            show_home_names: false,
            inputs_menu: false,
            inputs_menu_hidden: vec![],
            show_app_names: true,
            hour_24: false,
            reduced_motion: false,
            show_seconds: false,
            greeting_name: String::new(),
            show_greeting: true,
            show_date: true,
            date_format: DateFormat::default(),
            input_modes: BTreeMap::new(),
            input_names: BTreeMap::new(),
            app_names: BTreeMap::new(),
            input_icons: BTreeMap::new(),
            show_weather: true,
            weather_location: None,
            temperature_unit: Unit::Celsius,
            language: Language::En,
            text_rendering: crate::text_rendering::TextRendering::default(),
            landing_layout: false,
            wallpaper_cycle: false,
            cycle_interval: crate::wallpaper_cycle::Interval::default(),
            rotation_queue: BTreeMap::new(),
            wallpaper_gradient: true,
            gradient_strength: GradientStrength::default(),
            wallpaper_changed: 0,
            back_recents: true,
            clock_size: ClockSize::Medium,
            glass_clock: false,
            show_forecast: false,
            ambient_minutes: 0,
            power_on: PowerOn::default(),
            tile_lift: true,
            clock_position: ClockPosition::Default,
            clock_style: ClockStyle::Glass,
            more_apps_hint: MoreAppsHint::Always,
            quick_hidden: Vec::new(),
            pixel_shift: false,
            day_night: false,
            night_wallpapers: Vec::new(),
            weather_effects: false,
            drawer_toolbar: true,
            spotlight: false,
            spotlight_first: false,
            dim_others: false,
            tile_transparency: None,
            tone_down_tiles: false,
            menu_backdrop: MenuBackdrop::default(),
            spotlight_order: Vec::new(),
            watchlist_genres: Vec::new(),
            spotlight_showcase: false,
            spotlight_nuvio: false,
            music: false,
            music_level: 0.5,
            music_when: MusicWhen::Both,
            music_display: MusicDisplay::NowPlaying,
            music_source: MusicSource::Library,
            screen_saver_hold: ScreenSaverHold::OneHour,
            spotlight_hidden: crate::plex::DEFAULT_HIDDEN.map(String::from).to_vec(),
            ui_sounds: false,
            ui_sound_level: UiSoundLevel::default(),
            ui_sound_output: None,
            wallpaper_tint: WallpaperTint::default(),
            wallpaper_collections: Default::default(),
            collection_pick: None,
            collection_schedules: Default::default(),
            created_collections: Vec::new(),
            holiday_reminders: true,
            holiday_mode: crate::collections::HolidayMode::default(),
            holiday_reminded: Default::default(),
            app_sorting: AppSorting::default(),
            app_launch_counts: Default::default(),
        }
    }
}

impl Preferences {
    /// Whether a quick settings button is switched on. Inputs keeps its earlier setting,
    /// which used to show an Inputs button in the top bar.
    pub fn quick_shown(&self, key: QuickKey) -> bool {
        if key == QuickKey::Inputs {
            return self.inputs_menu;
        }
        !self.quick_hidden.iter().any(|hidden| hidden == key.key())
    }

    pub fn toggle_quick(&mut self, key: QuickKey) {
        if key == QuickKey::Inputs {
            self.inputs_menu = !self.inputs_menu;
        } else if self.quick_shown(key) {
            self.quick_hidden.push(key.key().into());
        } else {
            self.quick_hidden.retain(|hidden| hidden != key.key());
        }
    }

    pub fn splash_background(&self) -> &str {
        self.splash_background
            .as_deref()
            .unwrap_or(&self.background)
    }

    pub fn favorites(&self, apps: &[App]) -> Vec<String> {
        self.favorites.clone().unwrap_or_else(|| {
            let mut ids = Vec::new();
            for brand in [
                "netflix",
                "youtube",
                "apple-tv",
                "disney-plus",
                "prime-video",
                "live-tv",
            ] {
                if let Some(app) = apps.iter().find(|app| app.brand == brand) {
                    ids.push(app.id.clone());
                }
            }
            for app in apps {
                if ids.len() >= 6 {
                    break;
                }
                if !ids.contains(&app.id) {
                    ids.push(app.id.clone());
                }
            }
            ids
        })
    }

    /// Synthetic `App` entries for custom tiles, merged into the real
    /// inventory so favoriting, hiding, search and the Apps grid treat them
    /// exactly like any installed app.
    pub fn custom_apps(&self) -> Vec<App> {
        self.custom_tiles
            .iter()
            .map(|tile| App {
                mark: tile.icon(),
                ..App::new(&tile.id, &tile.title)
            })
            .collect()
    }

    pub fn custom_tile(&self, id: &str) -> Option<&CustomTile> {
        self.custom_tiles.iter().find(|tile| tile.id == id)
    }

    pub fn remove_tile(&mut self, id: &str) -> Option<CustomTile> {
        let index = self.custom_tiles.iter().position(|tile| tile.id == id)?;
        if let Some(favorites) = &mut self.favorites {
            favorites.retain(|item| item != id);
        }
        self.hidden.retain(|item| item != id);
        Some(self.custom_tiles.remove(index))
    }

    pub fn input_visible(&self, input: &Input) -> bool {
        match self.input_modes.get(&input.id).copied().unwrap_or_default() {
            InputMode::On => true,
            InputMode::Off => false,
            InputMode::Auto => input.connected == Some(true),
        }
    }

    pub fn input_name(&self, input: &Input) -> Option<&str> {
        self.input_names.get(&input.id).map(String::as_str)
    }

    /// The custom name if one is saved, otherwise the device showing on it right now
    /// ("PS5"), otherwise the port ("HDMI 2").
    pub fn input_title<'a>(&'a self, input: &'a Input) -> &'a str {
        self.input_name(input)
            .or(input.device.as_deref())
            .unwrap_or(&input.port)
    }

    /// The chosen icon, otherwise the one detected from the name, device and TV label.
    pub fn input_icon_shown(&self, input: &Input) -> &'static str {
        self.input_icon(&input.id)
            .unwrap_or_else(|| detected_input_icon(input, self.input_name(input)))
    }

    /// Saves a cleaned name; an empty name restores the port title.
    pub fn set_input_name(&mut self, id: &str, name: &str) -> bool {
        if !valid_app_id(id) {
            return false;
        }
        let name = clean_input_name(name);
        if name.is_empty() {
            self.input_names.remove(id).is_some()
        } else {
            self.input_names.insert(id.into(), name.clone()) != Some(name)
        }
    }

    /// An app's custom name, if one is saved (B191).
    pub fn app_name(&self, id: &str) -> Option<&str> {
        self.app_names.get(id).map(String::as_str)
    }

    /// How translucent Home's other tiles are: the saved level, or for settings from before
    /// 1.31.0 the old "Dim other apps" (on = Strong).
    pub fn tile_transparency(&self) -> TileTransparency {
        self.tile_transparency.unwrap_or(if self.dim_others {
            TileTransparency::Strong
        } else {
            TileTransparency::Off
        })
    }

    /// Saves a transparency level, keeping the old "Dim other apps" in step for older versions.
    pub fn set_tile_transparency(&mut self, level: TileTransparency) {
        self.tile_transparency = Some(level);
        self.dim_others = level != TileTransparency::Off;
    }

    /// The name Lume shows for `app`: its custom name, otherwise its own title.
    pub fn app_title<'a>(&'a self, app: &'a App) -> &'a str {
        self.app_name(&app.id).unwrap_or(&app.title)
    }

    /// Saves a cleaned app name; an empty one puts the app's own title back.
    pub fn set_app_name(&mut self, id: &str, name: &str) -> bool {
        if !valid_app_id(id) {
            return false;
        }
        let name = clean_input_name(name);
        if name.is_empty() {
            self.app_names.remove(id).is_some()
        } else {
            self.app_names.insert(id.into(), name.clone()) != Some(name)
        }
    }

    pub fn input_icon(&self, id: &str) -> Option<&'static str> {
        self.input_icons.get(id).and_then(|saved| {
            INPUT_ICONS
                .iter()
                .find(|(icon, _)| *icon == saved)
                .map(|(icon, _)| *icon)
        })
    }

    /// An empty icon restores automatic detection. Unknown assets are never saved.
    pub fn set_input_icon(&mut self, id: &str, icon: &str) -> bool {
        if !valid_app_id(id) {
            return false;
        }
        if icon.is_empty() {
            return self.input_icons.remove(id).is_some();
        }
        if !INPUT_ICONS.iter().any(|(known, _)| *known == icon) {
            return false;
        }
        self.input_icons.insert(id.into(), icon.into()) != Some(icon.into())
    }

    pub fn sanitize(&mut self) {
        if self.splash_background.as_ref().is_some_and(|id| {
            !BACKGROUNDS.iter().any(|(known, _)| *known == id) && !crate::wallpapers::valid_id(id)
        }) {
            self.splash_background = None;
        }
        if !BACKGROUNDS.iter().any(|(id, _)| *id == self.background)
            && !crate::wallpapers::valid_id(&self.background)
        {
            self.background = "dunes".into();
        }
        let mut seen = HashSet::new();
        self.deleted_backgrounds.retain(|id| {
            id != &self.background
                && BACKGROUNDS.iter().any(|(known, _)| *known == id)
                && seen.insert(id.clone())
        });
        fn clean(ids: &mut Vec<String>) {
            let mut seen = HashSet::new();
            ids.retain(|id| valid_app_id(id) && seen.insert(id.clone()));
            ids.truncate(1000);
        }
        if let Some(ids) = &mut self.favorites {
            clean(ids);
        }
        clean(&mut self.hidden);
        {
            let mut seen = HashSet::new();
            for tile in &mut self.custom_tiles {
                tile.title = clean_input_name(&tile.title);
                tile.url = tile.url.trim().into();
                if tile.icon() != tile.icon {
                    tile.icon.clear();
                }
            }
            self.custom_tiles.retain(|tile| {
                valid_app_id(&tile.id)
                    && tile.id.starts_with(CUSTOM_TILE_PREFIX)
                    && !tile.title.is_empty()
                    && valid_tile_url(&tile.url)
                    && seen.insert(tile.id.clone())
            });
            self.custom_tiles.truncate(TILE_LIMIT);
        }
        self.input_icons.retain(|id, icon| {
            valid_app_id(id) && INPUT_ICONS.iter().any(|(known, _)| *known == icon)
        });
        self.input_modes.retain(|id, _| valid_app_id(id));
        self.input_names = std::mem::take(&mut self.input_names)
            .into_iter()
            .filter(|(id, _)| valid_app_id(id))
            .map(|(id, name)| (id, clean_input_name(&name)))
            .filter(|(_, name)| !name.is_empty())
            .take(128)
            .collect();
        self.app_names = std::mem::take(&mut self.app_names)
            .into_iter()
            .filter(|(id, _)| valid_app_id(id))
            .map(|(id, name)| (id, clean_input_name(&name)))
            .filter(|(_, name)| !name.is_empty())
            .take(256)
            .collect();
    }
}

/// Every bundled device SVG offered by the native input icon picker.
pub const INPUT_ICONS: [(&str, &str); 11] = [
    ("hdmi", "inputIconHdmi"),
    ("usb", "inputIconUsb"),
    ("apple-tv", "inputIconAppleTv"),
    ("computer", "inputIconComputer"),
    ("console", "inputIconConsole"),
    ("playstation", "inputIconPlaystation"),
    ("shield", "inputIconShield"),
    ("streamer", "inputIconStreamer"),
    ("switch", "inputIconSwitch"),
    ("switch2", "inputIconSwitch2"),
    ("xbox", "inputIconXbox"),
];

pub const INPUT_NAME_LIMIT: usize = 40;

/// A custom name such as "PS5" can choose the icon, then the device showing on the input
/// right now, otherwise the TV's label.
pub fn detected_input_icon(input: &Input, custom: Option<&str>) -> &'static str {
    [custom, input.device.as_deref()]
        .into_iter()
        .flatten()
        .map(device_icon)
        .find(|icon| *icon != "hdmi")
        .unwrap_or_else(|| device_icon(&input.title))
}

pub fn device_icon(name: &str) -> &'static str {
    // TV labels can append a device category, e.g. "PS5 Game Console".
    // Match short aliases as words so unrelated names do not acquire branding.
    let playstation_alias = name.split(|ch: char| !ch.is_alphanumeric()).any(|word| {
        ["ps1", "ps2", "ps3", "ps4", "ps5"]
            .iter()
            .any(|alias| word.eq_ignore_ascii_case(alias))
    });
    let name = name.to_lowercase().replace(' ', "");
    if playstation_alias
        || name.contains("playstation")
        || ["ps1", "ps2", "ps3", "ps4", "ps5"].contains(&name.as_str())
    {
        "playstation"
    } else if name.contains("appletv") {
        "apple-tv"
    } else if name.contains("usb") {
        "usb"
    } else if name.contains("switch2") {
        "switch2"
    } else if name.contains("switch") {
        "switch"
    } else if name.contains("shield") {
        "shield"
    } else if name.contains("xbox") {
        "xbox"
    } else if name.contains("console") {
        "console"
    } else if ["pc", "computer", "laptop"]
        .iter()
        .any(|part| name.contains(part))
    {
        "computer"
    } else if ["stream", "fire", "roku"]
        .iter()
        .any(|part| name.contains(part))
    {
        "streamer"
    } else {
        "hdmi"
    }
}

pub fn clean_input_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    let clean: String = clean.trim().chars().take(INPUT_NAME_LIMIT).collect();
    clean.trim_end().into()
}

/// The id for a new tile titled `title`, unique among `tiles`.
pub fn new_tile_id(tiles: &[CustomTile], title: &str) -> String {
    let slug: String = title
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(48)
        .collect();
    let slug = match slug.trim_end_matches('-') {
        "" => "tile",
        slug => slug,
    };
    let base = format!("{CUSTOM_TILE_PREFIX}{slug}");
    (1..)
        .map(|n| {
            if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            }
        })
        .find(|id| !tiles.iter().any(|tile| &tile.id == id))
        .unwrap()
}

/// Whether the URL uses https, and the address after the scheme.
pub fn split_tile_url(url: &str) -> Option<(bool, &str)> {
    let start = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    if start.starts_with("https://") {
        Some((true, &url[8..]))
    } else if start.starts_with("http://") {
        Some((false, &url[7..]))
    } else {
        None
    }
}

/// Whether the URL can be sent as typed. It must parse with the request
/// client's URI rules and name a host, so a tile never saves with an address
/// that only fails once it is pressed.
pub fn valid_tile_url(url: &str) -> bool {
    split_tile_url(url).is_some()
        && url.chars().count() <= TILE_URL_LIMIT
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && url.parse::<ureq::http::Uri>().is_ok_and(|uri| {
            uri.authority()
                .is_some_and(|authority| valid_tile_authority(authority.as_str()))
        })
}

/// Host and optional port after any user info: a host name, an IPv4 address
/// or a bracketed IPv6 address, then a port from 1 to 65535.
fn valid_tile_authority(authority: &str) -> bool {
    let address = authority.rsplit('@').next().unwrap_or_default();
    let (host, port) = match address.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((ip, port)) if ip.parse::<std::net::Ipv6Addr>().is_ok() => (None, port),
            _ => return false,
        },
        None => match address.find(':') {
            Some(colon) => (Some(&address[..colon]), &address[colon..]),
            None => (Some(address), ""),
        },
    };
    let valid_port = port.is_empty()
        || port.strip_prefix(':').is_some_and(|digits| {
            !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && digits.parse::<u16>().is_ok_and(|port| port != 0)
        });
    valid_port && host.is_none_or(valid_host_name)
}

/// DNS-style labels, or a dotted IPv4 address when every label is a number.
fn valid_host_name(host: &str) -> bool {
    let labels: Vec<_> = host.split('.').collect();
    if labels
        .iter()
        .all(|label| !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit()))
    {
        return host.parse::<std::net::Ipv4Addr>().is_ok();
    }
    host.len() <= 253
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

pub fn valid_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .split(['.', '_', '-'])
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn demo_inventory() -> Inventory {
    let mut inventory = Inventory {
        apps: [
            ("com.webos.app.livetv", "Live TV"),
            ("netflix", "Netflix"),
            ("youtube.leanback.v4", "YouTube"),
            ("com.apple.appletv", "Apple TV"),
            ("com.disney.disneyplus-prod", "Disney+"),
            ("amazon", "Prime Video"),
            ("plex", "Plex"),
            ("spotify-beehive", "Spotify"),
            ("org.jellyfin.webos", "Jellyfin"),
            ("org.xbmc.kodi", "Kodi"),
            ("com.limelight.webos", "Moonlight"),
            ("org.webosbrew.hbchannel", "Homebrew Channel"),
            ("com.webos.app.browser", "Web Browser"),
            ("com.arte.tv", "ARTE"),
            ("de.zdf.app.zdfm3", "ZDF"),
            ("ard.mediathek", "Das Erste"),
            ("coupangplay", "Coupang Play"),
            ("com.frograms.watchaplay.webos", "Watcha Play"),
            ("pooq", "Wavve"),
            ("com.cmb.rainbowtv", "Rainbow TV"),
            ("com.lgtvod.kr.app", "LG TV VOD"),
            ("com.webos.app.igallery", "올레드 갤러리"),
            ("com.webos.app.roomconnect", "룸투룸 셰어"),
        ]
        .into_iter()
        .map(|(id, title)| App::new(id, title))
        .collect(),
        inputs: vec![
            Input {
                id: "com.webos.app.hdmi1".into(),
                title: "PlayStation 5".into(),
                port: "HDMI 1".into(),
                connected: Some(true),
                signal: None,
                device: None,
            },
            Input {
                id: "com.webos.app.hdmi2".into(),
                title: "Apple TV".into(),
                port: "HDMI 2".into(),
                connected: Some(true),
                signal: None,
                device: None,
            },
            Input {
                id: "com.webos.app.hdmi3".into(),
                title: "HDMI 3".into(),
                port: "HDMI 3".into(),
                connected: Some(false),
                signal: None,
                device: None,
            },
        ],
        quick_menu: false,
    };
    // Desktop-only artwork gallery. TV inventory is always read from services.
    for brand in crate::branding::BRANDS {
        if !inventory.apps.iter().any(|app| app.brand == brand.key) {
            inventory.apps.push(App::new(brand.ids[0], brand.title));
        }
    }
    inventory
}
