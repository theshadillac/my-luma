//! Spotlight's Plex rows (fork): the user's own Plex Media Server, read over the home network.
//! The token lives only on the TV, in a 0600 file next to the preferences, like the Unsplash
//! key; it is never logged, shown or part of a settings backup.
use serde::Serialize;
use serde_json::Value;
use std::{
    io::Read,
    net::{SocketAddr, UdpSocket},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Items per row, and the most posters fetched for one refresh.
pub const ROW_LIMIT: usize = 20;
const POSTER_LIMIT: u64 = 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Item {
    /// Plex's id for the item (ratingKey); also names its cached poster.
    pub key: String,
    pub title: String,
    /// "S2 · E5 · Episode name", the year, or the season.
    pub subtitle: String,
    /// How far into it the user is, 0 to 1; 0 when not started.
    pub progress: f32,
    /// Where the poster comes from: a path on the server or a web address.
    #[serde(skip)]
    pub(crate) poster_path: Option<String>,
    /// The poster saved on the TV, once fetched.
    pub poster: Option<PathBuf>,
    /// Where it streams among Stephen's services, best first (Discover titles only).
    pub offers: Vec<Offer>,
    /// For the showcase layout: "2024 · TV-14 · 21 min · ★ 8.2".
    pub facts: String,
    pub tagline: String,
    /// The description; Discover lists leave it out, so it is fetched when the card is chosen.
    pub summary: String,
    /// Where the background art comes from: a path on the server or a web address.
    #[serde(skip)]
    pub(crate) art_path: Option<String>,
    /// The background art saved on the TV, once fetched.
    pub art: Option<PathBuf>,
    /// Plex's id for the title ("plex://show/…"), to find it on the user's server.
    #[serde(skip)]
    pub(crate) guid: String,
    /// The title's key on the user's own server, when a Discover title is also there.
    pub library_key: Option<String>,
    /// Its services (and own copy) have been looked up, so empty `offers` means none.
    #[serde(skip)]
    pub(crate) checked: bool,
}

/// One of Stephen's services a title streams on (subscription or free).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offer {
    /// Plex's name for it ("netflix", "cbs").
    pub platform: String,
    /// The Lume brand whose app opens it, when Lume knows the app's ids.
    pub brand: Option<&'static str>,
    /// The app's title, to find apps without a brand (YouTube TV, BritBox).
    pub app_title: &'static str,
    /// Plex's logo for the service, saved on the TV.
    pub logo: Option<PathBuf>,
    /// Launch params that open the app at this title, where the app is known to accept them
    /// (Netflix, Prime Video, Apple TV movies); None opens the app's home.
    pub title_params: Option<Value>,
}

/// Stephen's services, best first: Plex's names for each, the Lume brand, the app's title.
/// Broadcast networks open YouTube TV.
const SERVICES: [(&[&str], Option<&str>, &str); 7] = [
    (&["netflix"], Some("netflix"), "Netflix"),
    (
        &["apple-tv", "appletv", "apple-tv-plus"],
        Some("apple-tv"),
        "Apple TV",
    ),
    (
        &["amazon-prime-video", "amazon"],
        Some("prime-video"),
        "Prime Video",
    ),
    (&["disney-plus"], Some("disney-plus"), "Disney+"),
    (&["britbox"], None, "BritBox"),
    (&["nbc", "abc", "cbs", "fox"], None, "YouTube TV"),
    (&["youtube"], Some("youtube"), "YouTube"),
];
/// The first row's title: what the user is partway through on their own server.
pub const CONTINUE_WATCHING: &str = "Continue watching";
/// How recently something must have been watched to be in Continue watching.
const RECENT_WATCHING: u64 = 28 * 24 * 60 * 60;
/// How long a title's services are trusted before asking Plex again.
const OFFERS_STALE: u64 = 24 * 60 * 60;
/// Titles whose services are asked for at once.
const OFFER_WORKERS: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    /// Which row this is, for the row chooser: Plex's hubIdentifier or Lume's own id.
    pub id: String,
    pub title: String,
    /// The Lume brand key of the service this row is about ("prime-video"); its cards open
    /// that app. None opens Plex.
    pub service: Option<&'static str>,
    pub items: Vec<Item>,
}

/// Plex's discovery service: trending and recommendations for the user's chosen services.
const DISCOVER: &str = "https://discover.provider.plex.tv";

/// The discovery service's address; desktop test builds can point it at a local stand-in.
fn discover_base() -> String {
    if cfg!(debug_assertions)
        && let Ok(base) = std::env::var("LUMA_PLEX_DISCOVER")
    {
        return base;
    }
    DISCOVER.to_owned()
}
/// Discovery rows shown, in this order; "Trending on <service>" rows follow the first three.
const DISCOVER_HUBS: [&str; 4] = [
    "home.trending-for-you",
    "home.recommended-on-services",
    "home.new-for-you",
    "home.watchlist-available",
];
const DISCOVER_LATE: [&str; 1] = ["home.top_watchlisted"];
/// Rows hidden until the user turns them on in Spotlight's row chooser: trending on services
/// Stephen doesn't use, and the most-played row.
pub const DEFAULT_HIDDEN: [&str; 8] = [
    "home.trend-paramount-plus",
    "home.trend-paramount-network",
    "home.trend-amc",
    "home.trend-aande",
    "home.trend-sundance-now",
    "home.trend-max",
    "home.trend-hbo-max",
    MOST_PLAYED,
];
/// Lume's own rows, by id.
pub const CONTINUE_ID: &str = "lume.continue";
pub const TOP_RATED: &str = "lume.top-rated";
pub const MOST_PLAYED: &str = "lume.most-played";
/// A row with no cards that `PlexClient::rows` adds when the home Plex server didn't answer but
/// other rows came (B258): the state keeps that server's last rows and asks again soon.
pub const SERVER_AWAY: &str = "lume.server-away";
/// The Watchlist tab's rows (in this order unless the user moves them).
pub const WL_NEW: &str = "watchlist.new";
pub const WL_TOP_MOVIES: &str = "watchlist.top-movies";
pub const WL_TOP_TV: &str = "watchlist.top-tv";
pub const WL_SERVICES: &str = "watchlist.services";
pub const WL_NUVIO: &str = "watchlist.nuvio";
pub const WL_SOON: &str = "watchlist.soon";
/// Genre rows are `watchlist.genre.<id>`.
pub const WL_GENRE: &str = "watchlist.genre.";
/// Watchlist titles read per request, and at most in all.
const WATCHLIST_PAGE: usize = 100;
const WATCHLIST_MAX: usize = 600;
/// Genre rows Lume turns on by itself, and the fewest titles one of them holds.
const GENRE_AUTO: usize = 8;
const GENRE_MIN: usize = 3;
/// How long the watchlist's genres are kept before they are read again.
const GENRES_STALE: Duration = Duration::from_secs(6 * 60 * 60);

/// One watchlist title, with what the Watchlist tab sorts and groups by.
#[derive(Clone, Debug, Default)]
pub struct Watched {
    pub item: Item,
    pub show: bool,
    /// IMDb's audience rating (0 when unknown).
    pub rating: f64,
    /// Release date, "YYYY-MM-DD"; empty when unknown.
    pub released: String,
}

/// A watchlist genre: its id, its name and the keys of its titles.
pub type Genre = (String, String, Vec<String>);

/// The user's watchlist, newest additions first, and its biggest genres.
#[derive(Clone, Debug, Default)]
pub struct Watchlist {
    pub titles: Vec<Watched>,
    /// Every genre: (id, name, keys of its titles), in Plex's order.
    pub genres: Vec<(String, String, Vec<String>)>,
}

/// The Watchlist tab's rows from the user's watchlist, every row it can show (id, title) for
/// the row chooser, and the genre rows that are off unless the user turns them on. `hidden`
/// are rows the user turned off; `on` are genre rows they turned on. Empty rows are left out;
/// `today` is "YYYY-MM-DD".
pub fn watchlist_rows(
    list: &Watchlist,
    today: &str,
    hidden: &[String],
    on: &[String],
) -> (Vec<Row>, Vec<(String, String)>, Vec<String>) {
    let pick = |filter: &dyn Fn(&Watched) -> bool| -> Vec<Item> {
        list.titles
            .iter()
            .filter(|title| filter(title))
            .map(|title| title.item.clone())
            .take(ROW_LIMIT)
            .collect()
    };
    let rated = |show: bool| -> Vec<Item> {
        let mut found: Vec<&Watched> = list
            .titles
            .iter()
            .filter(|title| title.show == show && title.rating > 0.)
            .collect();
        found.sort_by(|a, b| b.rating.total_cmp(&a.rating));
        found
            .into_iter()
            .take(ROW_LIMIT)
            .map(|title| title.item.clone())
            .collect()
    };
    let mut soon: Vec<&Watched> = list
        .titles
        .iter()
        .filter(|title| title.released.as_str() > today)
        .collect();
    soon.sort_by(|a, b| a.released.cmp(&b.released));
    let mut rows = vec![
        row(WL_NEW, "Newly added", None, pick(&|_| true)),
        row(WL_TOP_MOVIES, "Highest rated movies", None, rated(false)),
        row(WL_TOP_TV, "Highest rated TV", None, rated(true)),
        row(
            WL_SERVICES,
            "Ready on your services",
            None,
            pick(&|title| title.item.library_key.is_none() && !title.item.offers.is_empty()),
        ),
        row(
            WL_NUVIO,
            "Only in Nuvio",
            None,
            pick(&|title| {
                title.item.library_key.is_none()
                    && title.item.checked
                    && title.item.offers.is_empty()
            }),
        ),
        row(
            WL_SOON,
            "Coming soon",
            None,
            soon.into_iter()
                .take(ROW_LIMIT)
                .map(|title| title.item.clone())
                .collect(),
        ),
    ];
    let mut available: Vec<(String, String)> = rows
        .iter()
        .map(|row| (row.id.clone(), row.title.clone()))
        .collect();
    let (genre_rows, genres_listed, default_off) = genre_rows(list, hidden, on);
    rows.extend(genre_rows);
    available.extend(genres_listed);
    rows.retain(|row| !row.items.is_empty() && !hidden.contains(&row.id));
    (rows, available, default_off)
}

/// The genre rows, with each title in only one of them: the most specific genre it has (the
/// one with the fewest watchlist titles) among the genres showing. Lume shows up to
/// `GENRE_AUTO` genres by itself, each holding at least `GENRE_MIN` titles; the user can turn
/// others on (`on`) or Lume's off (`hidden`). Returns the rows (largest first), every genre for
/// the row chooser (showing ones first), and the genres off unless turned on.
fn genre_rows(
    list: &Watchlist,
    hidden: &[String],
    on: &[String],
) -> (Vec<Row>, Vec<(String, String)>, Vec<String>) {
    let index: std::collections::HashMap<&str, usize> = list
        .titles
        .iter()
        .enumerate()
        .map(|(at, title)| (title.item.key.as_str(), at))
        .collect();
    // Each genre: its row id, name and its watchlist titles (by place in the watchlist).
    let genres: Vec<(String, &str, Vec<usize>)> = list
        .genres
        .iter()
        .map(|(id, name, keys)| {
            let mut members: Vec<usize> = keys
                .iter()
                .filter_map(|key| index.get(key.as_str()).copied())
                .collect();
            members.sort_unstable();
            members.dedup();
            (format!("{WL_GENRE}{id}"), name.as_str(), members)
        })
        .filter(|(_, _, members)| !members.is_empty())
        .collect();
    let chosen = |at: usize| on.contains(&genres[at].0);
    // Every title goes to its most specific genre among `showing`.
    let assign = |showing: &[usize]| -> Vec<Vec<usize>> {
        let mut assigned = vec![Vec::new(); genres.len()];
        for title in 0..list.titles.len() {
            if let Some(&at) = showing
                .iter()
                .filter(|&&at| genres[at].2.binary_search(&title).is_ok())
                .min_by_key(|&&at| (genres[at].2.len(), at))
            {
                assigned[at].push(title);
            }
        }
        assigned
    };
    // Lume's picks: drop the weakest until each has enough titles of its own and few remain.
    let mut picks: Vec<usize> = (0..genres.len())
        .filter(|&at| {
            !chosen(at) && !hidden.contains(&genres[at].0) && genres[at].2.len() >= GENRE_MIN
        })
        .collect();
    let assigned = loop {
        let showing: Vec<usize> = picks
            .iter()
            .copied()
            .chain((0..genres.len()).filter(|&at| chosen(at)))
            .collect();
        let assigned = assign(&showing);
        let weakest = picks
            .iter()
            .copied()
            .min_by_key(|&at| (assigned[at].len(), std::cmp::Reverse(at)));
        match weakest {
            Some(at) if assigned[at].len() < GENRE_MIN || picks.len() > GENRE_AUTO => {
                picks.retain(|&pick| pick != at);
            }
            _ => break assigned,
        }
    };
    let mut showing: Vec<usize> = (0..genres.len())
        .filter(|&at| picks.contains(&at) || chosen(at))
        .collect();
    showing.sort_by_key(|&at| std::cmp::Reverse(assigned[at].len()));
    let rows = showing
        .iter()
        .map(|&at| {
            let items = assigned[at]
                .iter()
                .take(ROW_LIMIT)
                .map(|&title| list.titles[title].item.clone())
                .collect();
            row(&genres[at].0, genres[at].1, None, items)
        })
        .collect();
    let mut rest: Vec<usize> = (0..genres.len())
        .filter(|at| !showing.contains(at))
        .collect();
    rest.sort_by_key(|&at| std::cmp::Reverse(genres[at].2.len()));
    let listed = showing
        .iter()
        .chain(&rest)
        .map(|&at| (genres[at].0.clone(), genres[at].1.to_owned()))
        .collect();
    let default_off = (0..genres.len())
        .filter(|at| !picks.contains(at))
        .map(|at| genres[at].0.clone())
        .collect();
    (rows, listed, default_off)
}

/// Today's date as "YYYY-MM-DD" (UTC), to tell released titles from coming ones.
pub fn today() -> String {
    let date = time::OffsetDateTime::from_unix_timestamp(unix_now() as i64)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
        .date();
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// A genre's id from Plex's genre list: the `genre=` value in its key, or the key itself.
fn genre_id(entry: &Value) -> Option<String> {
    ["fastKey", "key", "filter", "id"]
        .iter()
        .filter_map(|field| entry[*field].as_str())
        .find_map(|value| {
            let id = value.rsplit("genre=").next()?.split('&').next()?;
            (!id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric()))
                .then(|| id.to_owned())
        })
}

/// The user's whole Plex watchlist, most recently added first.
pub const WATCHLIST_ID: &str = "lume.watchlist";
pub const WATCHLIST: &str = "My watchlist";

pub const NETWORKS_ID: &str = "lume.networks";
/// Services always asked for, in this order, even when Plex's home doesn't list them.
const WANTED_SERVICES: [(&str, &str); 2] = [
    ("netflix", "Trending on Netflix"),
    ("appletv", "Trending on Apple TV"),
];
/// Broadcast networks, merged into one row that opens YouTube TV.
const NETWORKS: [&str; 4] = ["nbc", "abc", "cbs", "fox"];
pub const NETWORK_TITLE: &str = "Trending on Network TV";
/// The app a network row opens; it has no brand, so it is found by its title.
pub const YOUTUBE_TV: &str = "youtube-tv";

/// One Spotlight row from Plex Discover: one list, or several merged (the networks).
#[derive(Debug, PartialEq)]
struct Hub {
    /// Plex's hubIdentifier, or Lume's id for a row it makes up.
    id: String,
    keys: Vec<String>,
    title: String,
    service: Option<&'static str>,
}

fn row(id: &str, title: &str, service: Option<&'static str>, items: Vec<Item>) -> Row {
    Row {
        id: id.to_owned(),
        title: title.to_owned(),
        service,
        items,
    }
}

/// Plex's service names, as Lume's brands (whose apps a card can open).
/// A service Lume can open, from Plex's name for it: its rank (Stephen's services first, in
/// his order; then the other services Lume knows, for their own trending rows), Lume brand and
/// app title.
fn service_of(platform: &str) -> Option<(usize, Option<&'static str>, &'static str)> {
    if let Some((rank, (_, brand, title))) = SERVICES
        .iter()
        .enumerate()
        .find(|(_, (names, _, _))| names.contains(&platform))
    {
        return Some((rank, *brand, title));
    }
    let brand = service_brand(platform)?;
    let rank = OTHER_SERVICES.iter().position(|other| *other == brand)?;
    let title = crate::branding::for_key(brand)?.title;
    Some((SERVICES.len() + rank, Some(brand), title))
}

/// Services Stephen doesn't use day to day, kept for their own trending rows.
const OTHER_SERVICES: [&str; 5] = [
    "peacock",
    "hulu",
    "paramount-plus",
    "hbo-max",
    "crunchyroll",
];

fn service_brand(platform: &str) -> Option<&'static str> {
    Some(match platform {
        "amazon-prime-video" => "prime-video",
        "netflix" => "netflix",
        "appletv" | "apple-tv-plus" => "apple-tv",
        "disney-plus" => "disney-plus",
        "max" | "hbo-max" => "hbo-max",
        "hulu" => "hulu",
        "paramount-plus" => "paramount-plus",
        "peacock" => "peacock",
        "crunchyroll" => "crunchyroll",
        _ => return None,
    })
}

pub struct Client {
    agent: ureq::Agent,
    token_path: PathBuf,
    server_path: PathBuf,
    /// The server found last, so a refresh needn't search the network again.
    server: Option<String>,
    /// Every row Spotlight could show at the last load (id, title), shown or hidden, in
    /// Lume's default order: the row chooser lists them.
    pub available: Vec<(String, String)>,
    /// The watchlist's genres with their titles, and when they were read (they change rarely).
    genres: Option<(Instant, Vec<Genre>)>,
}

impl Client {
    pub fn new(preferences_directory: &Path) -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(8)))
                .max_redirects(0)
                .proxy(None)
                .build()
                .new_agent(),
            token_path: preferences_directory.join("plex-token"),
            server_path: preferences_directory.join("plex-server"),
            server: None,
            genres: None,
            available: Vec::new(),
        }
    }

    fn token(&self) -> Option<String> {
        let token = std::fs::read_to_string(&self.token_path).ok()?;
        let token = token.trim();
        valid_token(token).then(|| token.to_owned())
    }

    pub fn has_token(&self) -> bool {
        self.token().is_some()
    }

    /// A server address typed on the phone page, if any (http://host:port).
    fn fixed_server(&self) -> Option<String> {
        let saved = std::fs::read_to_string(&self.server_path).ok()?;
        valid_server(saved.trim()).then(|| saved.trim().to_owned())
    }

    /// Saves (or, when empty, removes) the token after checking it against the server.
    /// `server` is optional: empty means find the server on the home network.
    pub fn set_token(&mut self, token: &str, server: &str) -> Result<(), String> {
        let token = token.trim();
        let server = server.trim().trim_end_matches('/');
        if token.is_empty() {
            let _ = std::fs::remove_file(&self.token_path);
            let _ = std::fs::remove_file(&self.server_path);
            self.server = None;
            return Ok(());
        }
        if !valid_token(token) {
            return Err("That doesn't look like a Plex token".into());
        }
        let server = if server.is_empty() {
            discover().ok_or("No Plex server found on the home network. Enter its address.")?
        } else {
            let server = if server.contains("://") {
                server.to_owned()
            } else if server.contains(':') {
                format!("http://{server}")
            } else {
                format!("http://{server}:32400")
            };
            if !valid_server(&server) {
                return Err("Enter the server as an address like 10.0.0.5:32400".into());
            }
            server
        };
        // One small call proves the token and the address before either is kept.
        self.get_json(&server, token, "/library/sections")?;
        crate::unsplash::write_private(&self.token_path, token.as_bytes())?;
        crate::unsplash::write_private(&self.server_path, server.as_bytes())?;
        self.server = Some(server);
        Ok(())
    }

    fn server(&mut self) -> Option<String> {
        if self.server.is_none() {
            self.server = self.fixed_server().or_else(discover);
        }
        self.server.clone()
    }

    /// The user's server and token, for background music.
    pub fn connection(&mut self) -> Option<(String, String)> {
        let token = self.token()?;
        Some((self.server()?, token))
    }

    /// A random handful of tracks from the user's music libraries.
    pub fn random_tracks(&mut self) -> Result<Vec<Track>, String> {
        let (server, token) = self
            .connection()
            .ok_or("Add your Plex token on the phone page first")?;
        let sections = self.get_json(&server, &token, "/library/sections")?;
        let mut tracks = Vec::new();
        for section in sections["MediaContainer"]["Directory"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|section| section["type"].as_str() == Some("artist"))
        {
            let Some(key) = section["key"].as_str().filter(|key| library_key(key)) else {
                continue;
            };
            let list = self.get_json(
                &server,
                &token,
                &format!("/library/sections/{key}/all?type=10&sort=random"),
            )?;
            tracks.extend(
                list["MediaContainer"]["Metadata"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(track),
            );
        }
        if tracks.is_empty() {
            return Err("No music found on the Plex server".into());
        }
        Ok(tracks)
    }

    /// The videos in the server's Screensaver library (or libraries), with the server's id.
    pub fn screensavers(&mut self) -> Result<Screensavers, String> {
        let (server, token) = self
            .connection()
            .ok_or("Add your Plex token on the phone page first")?;
        let sections = self.get_json(&server, &token, "/library/sections")?;
        let mut videos = Vec::new();
        for key in screensaver_sections(&sections) {
            let list = self.get_json(
                &server,
                &token,
                &format!("/library/sections/{key}/all?type=1"),
            )?;
            videos.extend(screensaver_videos(&list));
        }
        if videos.is_empty() {
            return Ok(Screensavers::default());
        }
        let identity = self.get_json(&server, &token, "/identity")?;
        let server = machine_identifier(&identity).ok_or("Plex didn't say which server it is")?;
        Ok(Screensavers { server, videos })
    }

    /// The user's music playlists (smart ones too): key, title and how many songs.
    pub fn playlists(&mut self) -> Result<Vec<Playlist>, String> {
        let (server, token) = self
            .connection()
            .ok_or("Add your Plex token on the phone page first")?;
        let list = self.get_json_sized(&server, &token, "/playlists?playlistType=audio", 0, 200)?;
        Ok(list["MediaContainer"]["Metadata"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| {
                let key = value["ratingKey"].as_str()?;
                (!key.is_empty() && key.len() < 20 && key.chars().all(|c| c.is_ascii_digit())).then(
                    || Playlist {
                        key: key.to_owned(),
                        title: value["title"]
                            .as_str()
                            .unwrap_or_default()
                            .chars()
                            .take(120)
                            .collect(),
                        count: value["leafCount"].as_u64().unwrap_or(0),
                    },
                )
            })
            .collect())
    }

    /// A shuffled run of one playlist's songs. A long playlist gives a stretch starting at a
    /// random song, so every part of it gets its turn.
    pub fn playlist_tracks(&mut self, key: &str, seed: u64) -> Result<Vec<Track>, String> {
        const RUN: u64 = 300;
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_digit()) {
            return Err("That playlist can't be played".into());
        }
        let (server, token) = self
            .connection()
            .ok_or("Add your Plex token on the phone page first")?;
        let about = self.get_json(&server, &token, &format!("/playlists/{key}"))?;
        let count = about["MediaContainer"]["Metadata"][0]["leafCount"]
            .as_u64()
            .unwrap_or(0);
        let start = if count > RUN {
            seed % (count - RUN + 1)
        } else {
            0
        };
        let list = self.get_json_sized(
            &server,
            &token,
            &format!("/playlists/{key}/items"),
            start,
            RUN as usize,
        )?;
        let mut tracks: Vec<Track> = list["MediaContainer"]["Metadata"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(track)
            .collect();
        if tracks.is_empty() {
            return Err("The playlist has no songs Lume can play".into());
        }
        shuffle(&mut tracks, seed);
        Ok(tracks)
    }

    /// Spotlight's rows, with the posters already saved; `fill_posters` fetches the rest.
    /// Rows in `hidden` are listed in `available` but not fetched.
    pub fn rows(&mut self, posters: &Path, hidden: &[String]) -> Result<Vec<Row>, String> {
        let shown = |id: &str| !hidden.iter().any(|hidden| hidden == id);
        self.available = vec![(CONTINUE_ID.into(), CONTINUE_WATCHING.into())];
        let loading = Instant::now();
        let token = self
            .token()
            .ok_or("Add your Plex token on the phone page first")?;
        let server = self.server();
        let mut rows = Vec::new();
        let mut local_error = None;
        if let Some(server) = &server
            && shown(CONTINUE_ID)
        {
            match self.get_json(server, &token, "/library/onDeck") {
                Ok(mut deck) => {
                    keep_recent(&mut deck, unix_now());
                    let continuing: Vec<Item> = items(&deck)
                        .into_iter()
                        .filter(|item| item.progress > 0.)
                        .collect();
                    rows.push(row(CONTINUE_ID, CONTINUE_WATCHING, None, continuing));
                }
                Err(error) => {
                    // The server may have moved (new address): look again next time.
                    self.server = None;
                    local_error = Some(error);
                }
            }
        }
        self.available.push((WATCHLIST_ID.into(), WATCHLIST.into()));
        if shown(WATCHLIST_ID) {
            match self.watchlist(&token) {
                Ok(listed) => rows.push(row(WATCHLIST_ID, WATCHLIST, None, listed)),
                Err(error) => eprintln!("Luma spotlight: watchlist: {error}"),
            }
        }
        let (discovered, listed) = self.discover_rows(&token, &shown);
        self.available.extend(listed);
        self.available.extend([
            (
                TOP_RATED.to_string(),
                "Top rated in your library".to_string(),
            ),
            (
                MOST_PLAYED.to_string(),
                "Most played in your library".to_string(),
            ),
        ]);
        let reached_discover = !discovered.is_empty();
        rows.extend(discovered);
        if let Some(server) = &server
            && local_error.is_none()
        {
            rows.extend(self.library_rows(server, &token, &shown));
        }
        for row in &rows {
            eprintln!("Luma spotlight: {}: {} cards", row.title, row.items.len());
        }
        eprintln!(
            "Luma spotlight: {} rows in {} ms",
            rows.len(),
            loading.elapsed().as_millis()
        );
        rows.retain(|row| !row.items.is_empty());
        if rows.is_empty() {
            return Err(local_error
                .or((!reached_discover).then(|| "Lume couldn't reach Plex".to_string()))
                .unwrap_or_else(|| "Nothing to show yet".into()));
        }
        for item in rows.iter_mut().flat_map(|row| row.items.iter_mut()) {
            let file = posters.join(format!("{}.jpg", item.key));
            if file.exists() {
                item.poster = Some(file);
            }
        }
        if local_error.is_some() {
            rows.push(row(SERVER_AWAY, "", None, Vec::new()));
        }
        Ok(rows)
    }

    /// Fetches missing posters into `posters`, then removes the ones no longer shown.
    pub fn fill_posters(&mut self, rows: &mut [Row], posters: &Path) {
        let _ = std::fs::create_dir_all(posters);
        let token = self.token();
        let server = self.server.clone();
        let mut keep = Vec::new();
        for item in rows.iter_mut().flat_map(|row| row.items.iter_mut()) {
            let file = posters.join(format!("{}.jpg", item.key));
            if !file.exists()
                && let Some(path) = &item.poster_path
                && let Ok(bytes) = self.poster(server.as_deref(), token.as_deref(), path)
                && is_image(&bytes)
            {
                let _ = crate::picture_cache::write(&file, &bytes);
            }
            if file.exists() {
                item.poster = Some(file.clone());
                keep.push(file);
            }
        }
        if let Ok(entries) = std::fs::read_dir(posters) {
            for entry in entries.flatten() {
                if !keep.contains(&entry.path()) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    /// Finds which of Stephen's services each Discover title streams on, a few titles at a
    /// time, remembering the answers for a day in `cache` and the services' logos in `logos`.
    /// Returns whether any card gained services.
    pub fn fill_offers(&self, rows: &mut [Row], cache: &Path, logos: &Path) -> bool {
        let Some(token) = self.token() else {
            return false;
        };
        let started = Instant::now();
        let now = unix_now();
        let mut known: serde_json::Map<String, Value> = std::fs::read(cache)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        known.retain(|_, entry| {
            now.saturating_sub(entry["at"].as_u64().unwrap_or(0)) < OFFERS_STALE
        });
        let mut wanted: Vec<String> = rows
            .iter()
            .flat_map(|row| &row.items)
            .map(|item| item.key.clone())
            .filter(|key| discover_key(key) && !known.contains_key(key))
            .collect();
        wanted.sort();
        wanted.dedup();
        let asked = wanted.len();
        // Plex's ids for the titles, to find the ones on the user's own server.
        let guids: std::collections::HashMap<String, String> = rows
            .iter()
            .flat_map(|row| &row.items)
            .filter(|item| !item.guid.is_empty())
            .map(|item| (item.key.clone(), item.guid.clone()))
            .collect();
        let server = self.server.clone();
        let next = std::sync::Mutex::new(wanted.into_iter());
        let found = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..OFFER_WORKERS {
                scope.spawn(|| {
                    while let Some(key) = next.lock().ok().and_then(|mut keys| keys.next()) {
                        let path = format!("/library/metadata/{key}/availabilities");
                        // A failure is not remembered, so the next refresh asks again.
                        let Ok(reply) = self.get_json(&discover_base(), &token, &path) else {
                            continue;
                        };
                        // The same title on the user's server, found by Plex's id for it.
                        let library =
                            server
                                .as_deref()
                                .zip(guids.get(&key))
                                .and_then(|(server, guid)| {
                                    self.get_json(
                                        server,
                                        &token,
                                        &format!("/library/all?guid={guid}"),
                                    )
                                    .ok()?["MediaContainer"]["Metadata"][0]["ratingKey"]
                                        .as_str()
                                        .filter(|key| library_key(key))
                                        .map(str::to_owned)
                                });
                        if let Ok(mut found) = found.lock() {
                            found.push((key, offer_entries(&reply), library));
                        }
                    }
                });
            }
        });
        for (key, offers, library) in found.into_inner().unwrap_or_default() {
            known.insert(
                key,
                serde_json::json!({ "at": now, "offers": offers, "library": library }),
            );
        }
        if asked > 0
            && let Ok(bytes) = serde_json::to_vec(&known)
        {
            let _ = crate::picture_cache::write(cache, &bytes);
        }
        let _ = std::fs::create_dir_all(logos);
        let mut changed = false;
        for item in rows.iter_mut().flat_map(|row| row.items.iter_mut()) {
            let Some(entry) = known.get(&item.key) else {
                continue;
            };
            item.checked = true;
            let library = entry["library"].as_str().map(str::to_owned);
            if library != item.library_key {
                item.library_key = library;
                changed = true;
            }
            let Some(entries) = entry["offers"].as_array() else {
                continue;
            };
            let offers: Vec<Offer> = entries
                .iter()
                .filter_map(|entry| self.offer(entry, logos))
                .collect();
            if offers != item.offers {
                item.offers = offers;
                changed = true;
            }
        }
        eprintln!(
            "Luma spotlight: services for {asked} titles in {} ms",
            started.elapsed().as_millis()
        );
        changed
    }

    /// One remembered service as an Offer, saving its logo the first time.
    fn offer(&self, entry: &Value, logos: &Path) -> Option<Offer> {
        let platform = entry["platform"].as_str()?;
        let (_, brand, app_title) = service_of(platform)?;
        let file = logos.join(format!("{platform}.png"));
        if !file.exists()
            && let Some(url) = entry["logo"].as_str()
            && let Ok(bytes) = self.download(url)
        {
            let _ = crate::picture_cache::write(&file, &bytes);
        }
        Some(Offer {
            platform: platform.to_owned(),
            brand,
            app_title,
            logo: file.exists().then_some(file),
            title_params: entry["web"]
                .as_str()
                .and_then(|web| title_params(platform, web)),
        })
    }

    /// A logo from Plex's own image host; nothing else is fetched.
    fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://provider-static.plex.tv/") || url.len() > 300 {
            return Err("Not a Plex logo".into());
        }
        let mut response = self
            .agent
            .get(url)
            .call()
            .map_err(|_| "A logo couldn't be loaded")?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(POSTER_LIMIT)
            .read_to_end(&mut bytes)
            .map_err(|_| "A logo couldn't be loaded")?;
        Ok(bytes)
    }

    /// What Seerr needs to request a Discover title: whether it's a show, and its TMDB id.
    pub fn tmdb(&mut self, key: &str) -> Result<(bool, u64), String> {
        if !discover_key(key) {
            return Err("Only titles from Plex Discover can be requested".into());
        }
        let token = self
            .token()
            .ok_or("Add your Plex token on the phone page first")?;
        let reply = self.get_json(
            &discover_base(),
            &token,
            &format!("/library/metadata/{key}"),
        )?;
        tmdb_of(&reply["MediaContainer"]["Metadata"][0])
            .ok_or_else(|| "Plex doesn't know this title's TMDB id".into())
    }

    /// The showcase's details for one card: its description (Discover lists leave it out) and
    /// its background art, saved in `art_dir` (the newest 60 kept).
    pub fn details(
        &mut self,
        key: &str,
        art_path: Option<&str>,
        need_summary: bool,
        art_dir: &Path,
    ) -> (Option<String>, Option<PathBuf>) {
        let token = self.token();
        let summary = (need_summary && discover_key(key))
            .then_some(token.as_deref())
            .flatten()
            .and_then(|token| {
                self.get_json(&discover_base(), token, &format!("/library/metadata/{key}"))
                    .ok()
            })
            .and_then(|reply| {
                reply["MediaContainer"]["Metadata"][0]["summary"]
                    .as_str()
                    .map(str::to_owned)
            })
            .filter(|summary| !summary.is_empty());
        let _ = std::fs::create_dir_all(art_dir);
        let file = art_dir.join(format!("{key}.jpg"));
        if !file.exists()
            && let Some(path) = art_path
        {
            let server = self.server.clone();
            if let Ok(bytes) = self.backdrop(server.as_deref(), token.as_deref(), path) {
                let _ = crate::picture_cache::write(&file, &bytes);
                prune_newest(art_dir, 60);
            }
        }
        (summary, file.exists().then_some(file))
    }

    /// Background art about 1280 wide: TMDB's at w1280 (no token sent), others resized by the
    /// user's own server.
    fn backdrop(
        &self,
        server: Option<&str>,
        token: Option<&str>,
        path: &str,
    ) -> Result<Vec<u8>, String> {
        let request = if let Some(name) = path.strip_prefix("https://image.tmdb.org/t/p/original/")
        {
            self.agent
                .get(&format!("https://image.tmdb.org/t/p/w1280/{name}"))
        } else {
            let (Some(server), Some(token)) = (server, token) else {
                return Err("No server to resize the art".into());
            };
            self.agent
                .get(&format!("{server}/photo/:/transcode"))
                .query("width", "1280")
                .query("height", "720")
                .query("minSize", "1")
                .query("upscale", "1")
                .query("url", path)
                .header("X-Plex-Token", token)
                .header("X-Plex-Product", "Lume")
                .header("X-Plex-Client-Identifier", "lume-tv")
        };
        let mut response = request.call().map_err(|_| "Art couldn't be loaded")?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(4 * POSTER_LIMIT)
            .read_to_end(&mut bytes)
            .map_err(|_| "Art couldn't be loaded")?;
        Ok(bytes)
    }

    /// Plex's discovery rows for the services chosen in the user's Plex account, and every
    /// row offered (id, title), shown or not.
    fn discover_rows(
        &self,
        token: &str,
        shown: &dyn Fn(&str) -> bool,
    ) -> (Vec<Row>, Vec<(String, String)>) {
        let home = match self.get_json(&discover_base(), token, "/hubs/sections/home") {
            Ok(home) => home,
            Err(error) => {
                eprintln!("Luma spotlight: Plex Discover: {error}");
                return (Vec::new(), Vec::new());
            }
        };
        let hubs = discover_hubs(&home);
        let listed = hubs
            .iter()
            .map(|hub| (hub.id.clone(), hub.title.clone()))
            .collect();
        let rows = hubs
            .into_iter()
            .filter(|hub| shown(&hub.id))
            .filter_map(|hub| {
                let lists: Vec<Vec<Item>> = hub
                    .keys
                    .iter()
                    .filter_map(|key| {
                        let started = Instant::now();
                        self.get_json(&discover_base(), token, key)
                            .map_err(|error| {
                                eprintln!(
                                    "Luma spotlight: {} ({key}): {error} after {} ms",
                                    hub.title,
                                    started.elapsed().as_millis()
                                )
                            })
                            .ok()
                    })
                    .map(|list| items(&list))
                    .collect();
                (!lists.is_empty())
                    .then(|| row(&hub.id, &hub.title, hub.service, interleave(lists)))
            })
            .collect();
        (rows, listed)
    }

    /// The user's Plex watchlist, newest additions first (Plex's own order if it won't sort).
    fn watchlist(&self, token: &str) -> Result<Vec<Item>, String> {
        let path = "/library/sections/watchlist/all";
        let list = self
            .get_json(
                &discover_base(),
                token,
                &format!("{path}?sort=watchlistedAt:desc"),
            )
            .or_else(|_| self.get_json(&discover_base(), token, path))?;
        Ok(items(&list))
    }

    /// The user's whole watchlist (Plex lists it newest additions first) and its biggest
    /// genres, for the Watchlist tab.
    pub fn watchlist_all(&mut self) -> Result<Watchlist, String> {
        let token = self
            .token()
            .ok_or("Add your Plex token on the phone page first")?;
        // Known before the services lookup, which finds the user's own copies on it.
        let _ = self.server();
        let path = "/library/sections/watchlist/all";
        let mut titles = Vec::new();
        let mut start = 0;
        loop {
            let page =
                self.get_json_sized(&discover_base(), &token, path, start, WATCHLIST_PAGE)?;
            let entries = page["MediaContainer"]["Metadata"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            start += entries.len() as u64;
            titles.extend(entries.iter().filter_map(|value| {
                Some(Watched {
                    item: item(value)?,
                    show: value["type"].as_str() == Some("show"),
                    rating: value["audienceRating"].as_f64().unwrap_or(0.),
                    released: value["originallyAvailableAt"]
                        .as_str()
                        .filter(|date| date.len() == 10)
                        .unwrap_or_default()
                        .to_owned(),
                })
            }));
            let total = page["MediaContainer"]["totalSize"].as_u64();
            if entries.len() < WATCHLIST_PAGE
                || total.is_some_and(|total| start >= total)
                || titles.len() >= WATCHLIST_MAX
            {
                break;
            }
        }
        let genres = self.watchlist_genres(&token);
        Ok(Watchlist { titles, genres })
    }

    /// Every watchlist genre with all of its titles: Plex filters the watchlist by genre
    /// itself. Kept for a few hours, as genres rarely change.
    fn watchlist_genres(&mut self, token: &str) -> Vec<(String, String, Vec<String>)> {
        if let Some((read, genres)) = &self.genres
            && read.elapsed() < GENRES_STALE
        {
            return genres.clone();
        }
        let listed = match self.get_json_sized(
            &discover_base(),
            token,
            "/library/sections/watchlist/genre",
            0,
            100,
        ) {
            Ok(listed) => listed,
            Err(error) => {
                eprintln!("Luma watchlist: genres: {error}");
                return Vec::new();
            }
        };
        let keys_of = |reply: &Value| -> Vec<String> {
            reply["MediaContainer"]["Metadata"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|title| title["ratingKey"].as_str().map(str::to_owned))
                .collect()
        };
        let mut complete = true;
        let genres: Vec<(String, String, Vec<String>)> = listed["MediaContainer"]["Directory"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let id = genre_id(entry)?;
                let name = entry["title"]
                    .as_str()
                    .filter(|name| !name.is_empty())?
                    .to_owned();
                let path = format!("/library/sections/watchlist/all?genre={id}");
                // A page of the genre's titles: just their ids where Plex allows it.
                let page = |start: u64| {
                    self.get_json_sized(
                        &discover_base(),
                        token,
                        &format!("{path}&includeFields=ratingKey"),
                        start,
                        WATCHLIST_PAGE,
                    )
                    .ok()
                    .filter(|reply| {
                        !keys_of(reply).is_empty()
                            || reply["MediaContainer"]["totalSize"].as_u64() == Some(0)
                    })
                    .or_else(|| {
                        self.get_json_sized(&discover_base(), token, &path, start, WATCHLIST_PAGE)
                            .ok()
                    })
                };
                let mut keys = Vec::new();
                loop {
                    let Some(found) = page(keys.len() as u64) else {
                        complete = false;
                        return None;
                    };
                    let more = keys_of(&found);
                    let total = found["MediaContainer"]["totalSize"].as_u64();
                    let short = more.len() < WATCHLIST_PAGE;
                    keys.extend(more);
                    if short
                        || total.is_none_or(|total| keys.len() as u64 >= total)
                        || keys.len() >= WATCHLIST_MAX
                    {
                        break;
                    }
                }
                Some((id, name, keys))
            })
            .collect();
        if complete && !genres.is_empty() {
            self.genres = Some((Instant::now(), genres.clone()));
        }
        genres
    }

    /// From the user's own movie and TV libraries: top rated not yet watched, most played.
    fn library_rows(&self, server: &str, token: &str, shown: &dyn Fn(&str) -> bool) -> Vec<Row> {
        if !shown(TOP_RATED) && !shown(MOST_PLAYED) {
            return Vec::new();
        }
        let sections = match self.get_json(server, token, "/library/sections") {
            Ok(sections) => sections,
            Err(error) => {
                eprintln!("Luma spotlight: libraries: {error}");
                return Vec::new();
            }
        };
        let libraries: Vec<(String, &str)> = sections["MediaContainer"]["Directory"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|section| {
                let key = section["key"].as_str()?;
                let kind = match section["type"].as_str()? {
                    "movie" => "1",
                    "show" => "2",
                    _ => return None,
                };
                key.chars()
                    .all(|c| c.is_ascii_digit())
                    .then(|| (key.to_owned(), kind))
            })
            .collect();
        let gather = |query: &str, score: &dyn Fn(&Value) -> f64| {
            let mut found: Vec<(f64, Item)> = libraries
                .iter()
                .filter_map(|(key, kind)| {
                    self.get_json(
                        server,
                        token,
                        &format!("/library/sections/{key}/all?type={kind}&{query}"),
                    )
                    .map_err(|error| eprintln!("Luma spotlight: library {key}: {error}"))
                    .ok()
                })
                .flat_map(|list| {
                    list["MediaContainer"]["Metadata"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                })
                .filter_map(|value| Some((score(&value), item(&value)?)))
                .collect();
            found.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut seen = std::collections::HashSet::new();
            found
                .into_iter()
                .map(|(_, item)| item)
                .filter(|item| seen.insert(item.key.clone()))
                .take(ROW_LIMIT)
                .collect()
        };
        let rating = |value: &Value| {
            value["audienceRating"]
                .as_f64()
                .or(value["rating"].as_f64())
                .unwrap_or(0.)
        };
        let plays = |value: &Value| value["viewCount"].as_f64().unwrap_or(0.);
        let mut rows = Vec::new();
        if shown(TOP_RATED) {
            rows.push(row(
                TOP_RATED,
                "Top rated in your library",
                None,
                gather("unwatched=1&sort=audienceRating:desc", &rating),
            ));
        }
        if shown(MOST_PLAYED) {
            rows.push(row(
                MOST_PLAYED,
                "Most played in your library",
                None,
                gather("sort=viewCount:desc", &plays),
            ));
        }
        rows
    }

    /// A small poster (about 240 × 360). TMDB posters come straight from TMDB at a small
    /// size (no token sent); others are resized by the user's own server.
    fn poster(
        &self,
        server: Option<&str>,
        token: Option<&str>,
        path: &str,
    ) -> Result<Vec<u8>, String> {
        let request = if let Some(name) = path.strip_prefix("https://image.tmdb.org/t/p/original/")
        {
            self.agent
                .get(&format!("https://image.tmdb.org/t/p/w342/{name}"))
        } else {
            let (Some(server), Some(token)) = (server, token) else {
                return Err("No server to resize the poster".into());
            };
            self.agent
                .get(&format!("{server}/photo/:/transcode"))
                .query("width", "240")
                .query("height", "360")
                .query("minSize", "1")
                .query("upscale", "1")
                .query("url", path)
                .header("X-Plex-Token", token)
                .header("X-Plex-Product", "Lume")
                .header("X-Plex-Client-Identifier", "lume-tv")
        };
        let mut response = request.call().map_err(|_| "A poster couldn't be loaded")?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(POSTER_LIMIT)
            .read_to_end(&mut bytes)
            .map_err(|_| "A poster couldn't be loaded")?;
        Ok(bytes)
    }

    fn get_json(&self, server: &str, token: &str, path: &str) -> Result<Value, String> {
        self.get_json_sized(server, token, path, 0, ROW_LIMIT)
    }

    /// Like `get_json`, asking for up to `size` items from item `start` on.
    fn get_json_sized(
        &self,
        server: &str,
        token: &str,
        path: &str,
        start: u64,
        size: usize,
    ) -> Result<Value, String> {
        let unreachable = |error: ureq::Error| match error {
            ureq::Error::StatusCode(401) => "Plex didn't accept the token".to_string(),
            _ => "Lume couldn't reach Plex".to_string(),
        };
        let mut url = format!("{server}{path}");
        let mut hops = 0;
        let mut response = loop {
            let response = self
                .agent
                .get(&url)
                .query("X-Plex-Container-Start", start.to_string())
                .query("X-Plex-Container-Size", size.to_string())
                .header("Accept", "application/json")
                .header("X-Plex-Token", token)
                .header("X-Plex-Product", "Lume")
                .header("X-Plex-Client-Identifier", "lume-tv")
                .call()
                .map_err(unreachable)?;
            let mut response = response;
            if !response.status().is_redirection() {
                break response;
            }
            // Read the redirect's own reply to the end, so its connection is clean for the
            // next request.
            let _ = response
                .body_mut()
                .as_reader()
                .take(256 * 1024)
                .read_to_end(&mut Vec::new());
            // Plex's discovery service redirects to add the user's chosen services. Follow
            // only to the same host, so the token never goes anywhere else.
            let location = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned();
            let next = if location.starts_with('/') {
                format!("{server}{location}")
            } else {
                location
            };
            hops += 1;
            if hops > 3 || !next.starts_with(&format!("{server}/")) {
                return Err("Lume couldn't reach Plex".into());
            }
            url = next;
        };
        let limit = 4 * 1024 * 1024;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Plex sent something Lume couldn't read")?;
        if bytes.len() as u64 > limit {
            return Err("Plex's reply was too large".into());
        }
        serde_json::from_slice(&bytes).map_err(|_| "Plex sent something Lume couldn't read".into())
    }
}

/// Several lists as one: their items in turn, each title once, at most a row's worth.
fn interleave(lists: Vec<Vec<Item>>) -> Vec<Item> {
    let mut lists: Vec<std::vec::IntoIter<Item>> = lists.into_iter().map(Vec::into_iter).collect();
    let mut seen = std::collections::HashSet::new();
    let mut merged = Vec::new();
    while merged.len() < ROW_LIMIT {
        let mut any = false;
        for list in &mut lists {
            if let Some(item) = list.next() {
                any = true;
                if merged.len() < ROW_LIMIT && seen.insert(item.key.clone()) {
                    merged.push(item);
                }
            }
        }
        if !any {
            break;
        }
    }
    merged
}

/// The discovery rows Spotlight shows, in order. After the first three: trending on Netflix
/// and Apple TV (asked for even when unlisted), on each other listed service (minus the
/// skipped ones), then one row merging the broadcast networks.
fn discover_hubs(home: &Value) -> Vec<Hub> {
    let hubs = home["MediaContainer"]["Hub"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let safe_key = |key: &str| {
        key.starts_with("/hubs/sections/home/")
            && key.len() <= 120
            && key[20..]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
    };
    let listed = |hub: &Value| -> Option<Hub> {
        let key = hub["key"].as_str().filter(|key| safe_key(key))?;
        Some(Hub {
            id: hub["hubIdentifier"].as_str().unwrap_or(key).to_owned(),
            keys: vec![key.to_owned()],
            title: hub["title"].as_str().unwrap_or_default().to_owned(),
            service: hub["platform"].as_str().and_then(service_brand),
        })
    };
    let by_id = |id: &str| {
        hubs.iter()
            .find(|hub| hub["hubIdentifier"].as_str() == Some(id))
            .and_then(listed)
    };
    let trend_key = |platform: &str| format!("/hubs/sections/home/trend-{platform}");
    let trending: Vec<(&str, &Value)> = hubs
        .iter()
        .filter_map(|hub| {
            let id = hub["hubIdentifier"].as_str()?;
            id.starts_with("home.trend-").then(|| {
                (
                    hub["platform"]
                        .as_str()
                        .unwrap_or(&id["home.trend-".len()..]),
                    hub,
                )
            })
        })
        .collect();
    let listed_for = |platform: &str| {
        trending
            .iter()
            .find(|(listed, _)| *listed == platform)
            .and_then(|(_, hub)| listed(hub))
    };
    // Lists Lume doesn't know by name (seasonal ones like "Santa's Nice List") come right
    // after the first; trailers are left out (they play nowhere useful).
    let known = |id: &str| {
        id.starts_with("home.trend-")
            || DISCOVER_HUBS.contains(&id)
            || DISCOVER_LATE.contains(&id)
            || id.contains("trailer")
    };
    let others: Vec<Hub> = hubs
        .iter()
        .filter(|hub| {
            hub["hubIdentifier"].as_str().is_some_and(|id| !known(id))
                && hub["type"].as_str() != Some("clip")
        })
        .filter_map(listed)
        .collect();
    let mut rows: Vec<Hub> = DISCOVER_HUBS[..1]
        .iter()
        .filter_map(|id| by_id(id))
        .collect();
    rows.extend(others);
    rows.extend(DISCOVER_HUBS[1..3].iter().filter_map(|id| by_id(id)));
    for (platform, title) in WANTED_SERVICES {
        rows.push(listed_for(platform).unwrap_or_else(|| Hub {
            id: format!("home.trend-{platform}"),
            keys: vec![trend_key(platform)],
            title: title.to_owned(),
            service: service_brand(platform),
        }));
    }
    rows.extend(
        trending
            .iter()
            .filter(|(platform, _)| {
                !NETWORKS.contains(platform)
                    && !WANTED_SERVICES.iter().any(|(wanted, _)| wanted == platform)
            })
            .filter_map(|(_, hub)| listed(hub)),
    );
    rows.push(Hub {
        id: NETWORKS_ID.into(),
        keys: NETWORKS
            .iter()
            .map(|network| {
                listed_for(network)
                    .and_then(|hub| hub.keys.into_iter().next())
                    .unwrap_or_else(|| trend_key(network))
            })
            .collect(),
        title: NETWORK_TITLE.to_owned(),
        service: Some(YOUTUBE_TV),
    });
    rows.extend(DISCOVER_HUBS[3..].iter().filter_map(|id| by_id(id)));
    rows.extend(DISCOVER_LATE.iter().filter_map(|id| by_id(id)));
    rows
}

/// Whether downloaded bytes are a picture Lume can show (JPEG, PNG or WebP), so an error page
/// or a cut-off download is never kept as a poster.
fn is_image(bytes: &[u8]) -> bool {
    bytes.len() > 64
        && (bytes.starts_with(&[0xff, 0xd8, 0xff])
            || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")))
        && (bytes.len() as u64) < POSTER_LIMIT
}

/// One of the user's music playlists.
#[derive(Clone, Debug, PartialEq)]
pub struct Playlist {
    pub key: String,
    pub title: String,
    pub count: u64,
}

/// Fisher-Yates with a small xorshift generator.
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed | 1;
    for index in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        items.swap(index, (state % (index as u64 + 1)) as usize);
    }
}

/// One track of the user's music, and where its file is on their server. A radio song has no
/// file; `station` names the station instead.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// The file on the server ("/library/parts/123/456/file.flac").
    pub part: String,
    /// Its length in milliseconds (0 when unknown).
    pub duration: u64,
    /// The radio station playing it, for internet radio.
    pub station: String,
}

fn track(value: &Value) -> Option<Track> {
    let part = value["Media"][0]["Part"][0]["key"].as_str()?;
    (part.starts_with("/library/parts/")
        && part.len() < 300
        && !part.contains("..")
        && part.chars().all(|c| c.is_ascii_graphic()))
    .then(|| Track {
        title: value["title"].as_str().unwrap_or_default().to_owned(),
        artist: value["grandparentTitle"]
            .as_str()
            .or(value["originalTitle"].as_str())
            .unwrap_or_default()
            .to_owned(),
        part: part.to_owned(),
        duration: value["duration"].as_u64().unwrap_or(0),
        station: String::new(),
    })
}

/// Keeps the `keep` most recently changed files in `directory`, removing the rest.
fn prune_newest(directory: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in files.into_iter().skip(keep) {
        let _ = std::fs::remove_file(path);
    }
}

/// Continue watching keeps only what was watched in the last four weeks.
fn keep_recent(deck: &mut Value, now: u64) {
    let since = now.saturating_sub(RECENT_WATCHING) as i64;
    if let Some(list) = deck["MediaContainer"]["Metadata"].as_array_mut() {
        list.retain(|item| item["lastViewedAt"].as_i64().unwrap_or(0) >= since);
    }
}

/// A video in the server's Screensaver library, for the quick panel's Screensaver videos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreensaverVideo {
    /// Its ratingKey on the user's server.
    pub key: String,
    pub title: String,
    /// Its length, rounded up to whole minutes (0 when Plex doesn't say).
    pub minutes: u32,
}

/// The Screensaver library's videos and the server they are on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screensavers {
    /// The server's `machineIdentifier`, which a player app needs to find the videos.
    pub server: String,
    pub videos: Vec<ScreensaverVideo>,
}

/// The library names that hold screensaver videos, compared without case or outer spaces.
const SCREENSAVER_LIBRARIES: [&str; 2] = ["screensaver", "screensavers"];

/// The keys of the server's video libraries named "Screensaver" (or "Screensavers").
fn screensaver_sections(sections: &Value) -> Vec<String> {
    sections["MediaContainer"]["Directory"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|section| section["type"].as_str() == Some("movie"))
        .filter(|section| {
            section["title"].as_str().is_some_and(|title| {
                SCREENSAVER_LIBRARIES.contains(&title.trim().to_lowercase().as_str())
            })
        })
        .filter_map(|section| section["key"].as_str().filter(|key| library_key(key)))
        .map(str::to_owned)
        .collect()
}

/// A Screensaver library's videos, in the library's order.
fn screensaver_videos(list: &Value) -> Vec<ScreensaverVideo> {
    list["MediaContainer"]["Metadata"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|video| {
            let key = video["ratingKey"].as_str().filter(|key| library_key(key))?;
            let title = video["title"]
                .as_str()
                .map(str::trim)
                .filter(|title| !title.is_empty())?;
            let minutes = video["duration"]
                .as_u64()
                .map_or(0, |ms| ms.div_ceil(60_000));
            Some(ScreensaverVideo {
                key: key.to_owned(),
                title: title.to_owned(),
                minutes: u32::try_from(minutes).unwrap_or(u32::MAX),
            })
        })
        .collect()
}

/// The server's `machineIdentifier` from `/identity`, when it looks like one.
fn machine_identifier(identity: &Value) -> Option<String> {
    let id = identity["MediaContainer"]["machineIdentifier"].as_str()?;
    (!id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then(|| id.to_owned())
}

/// Whether a key names an item on the user's own server (a number), not a Discover title.
pub fn library_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 20 && key.chars().all(|c| c.is_ascii_digit())
}

/// A title's kind (true for a show) and TMDB id, from its Plex metadata.
fn tmdb_of(metadata: &Value) -> Option<(bool, u64)> {
    let show = match metadata["type"].as_str()? {
        "show" => true,
        "movie" => false,
        _ => return None,
    };
    let id = metadata["Guid"]
        .as_array()?
        .iter()
        .filter_map(|guid| guid["id"].as_str()?.strip_prefix("tmdb://")?.parse().ok())
        .next()?;
    Some((show, id))
}

/// Discover's ids are 24 hex digits; the home server's are numbers.
pub fn discover_key(key: &str) -> bool {
    key.len() == 24 && key.chars().all(|c| c.is_ascii_hexdigit())
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// A title's services among Stephen's, best first, each once: subscription or free only (no
/// rentals or purchases), with Plex's logo for each.
fn offer_entries(reply: &Value) -> Vec<Value> {
    let mut offers: Vec<(usize, Value)> = Vec::new();
    for offer in reply["MediaContainer"]["Availability"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if !matches!(offer["offerType"].as_str(), Some("subscription" | "free")) {
            continue;
        }
        let Some(platform) = offer["platform"].as_str() else {
            continue;
        };
        let Some((rank, _, _)) = service_of(platform) else {
            continue;
        };
        let web = offer["platformInfo"]["web"]["url"]
            .as_str()
            .filter(|url| url.len() < 400)
            .unwrap_or_default();
        // Plex can list a service twice (Apple TV as "apple-tv" with an Amazon link and as
        // "appletv" with Apple's own): keep the one whose link opens the title.
        if let Some(index) = offers.iter().position(|(seen, _)| *seen == rank) {
            let opens = |entry: &Value| {
                title_params(
                    entry["platform"].as_str().unwrap_or_default(),
                    entry["web"].as_str().unwrap_or_default(),
                )
                .is_some()
            };
            if !opens(&offers[index].1) && title_params(platform, web).is_some() {
                offers.remove(index);
            } else {
                continue;
            }
        }
        let logo = offer["platformColorThumb"]
            .as_str()
            .or(offer["platformIcon"].as_str())
            .unwrap_or_default();
        offers.push((
            rank,
            serde_json::json!({ "platform": platform, "logo": logo, "web": web }),
        ));
    }
    offers.sort_by_key(|(rank, _)| *rank);
    offers.into_iter().map(|(_, offer)| offer).collect()
}

/// The launch params that open a title in its app, from Plex's web link for it. Only forms
/// tested on Stephen's G5: Netflix, Prime Video, and Apple TV movies and shows.
fn title_params(platform: &str, web: &str) -> Option<Value> {
    let id_after = |marker: &str, allowed: &dyn Fn(char) -> bool| {
        let rest = &web[web.find(marker)? + marker.len()..];
        let id: String = rest.chars().take_while(|c| allowed(*c)).collect();
        (!id.is_empty() && id.len() <= 80).then_some(id)
    };
    match platform {
        "netflix" => {
            let id = id_after("netflix.com/title/", &|c| c.is_ascii_digit())
                .or_else(|| id_after("netflix.com/us/title/", &|c| c.is_ascii_digit()))?;
            Some(serde_json::json!({
                "contentTarget": format!("m=https://www.netflix.com/title/{id}&source_type=4")
            }))
        }
        "amazon-prime-video" | "amazon" => {
            let gti = id_after("amzn1.dv.gti.", &|c| c.is_ascii_hexdigit() || c == '-')?;
            Some(serde_json::json!({
                "contentTarget": format!("amzn1.dv.gti.{gti}"),
                "source": "lg"
            }))
        }
        "apple-tv" | "appletv" | "apple-tv-plus" => {
            let path = id_after("https://tv.apple.com/", &|c| {
                c.is_ascii_alphanumeric() || "-_./".contains(c)
            })?;
            path.split('/')
                .nth(1)
                .is_some_and(|kind| kind == "movie" || kind == "show")
                .then(|| serde_json::json!({ "contentTarget": format!("https://tv.apple.com/{path}") }))
        }
        _ => None,
    }
}

fn valid_token(token: &str) -> bool {
    (8..=200).contains(&token.len())
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.~".contains(c))
}

fn valid_server(server: &str) -> bool {
    let Some(rest) = server.strip_prefix("http://") else {
        return false;
    };
    rest.len() <= 100
        && !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c))
}

/// The items of a Plex list, movies and TV only.
fn items(value: &Value) -> Vec<Item> {
    value["MediaContainer"]["Metadata"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(item)
        .take(ROW_LIMIT)
        .collect()
}

fn item(value: &Value) -> Option<Item> {
    let text = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
    let number = |name: &str| value[name].as_i64();
    let key = text("ratingKey");
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let (title, subtitle, poster) = match value["type"].as_str()? {
        "movie" => (
            text("title"),
            number("year").map(|y| y.to_string()).unwrap_or_default(),
            text("thumb"),
        ),
        "episode" => {
            let mut parts = Vec::new();
            if let Some(season) = number("parentIndex") {
                parts.push(format!("S{season}"));
            }
            if let Some(episode) = number("index") {
                parts.push(format!("E{episode}"));
            }
            parts.push(text("title"));
            let show = text("grandparentThumb");
            (
                text("grandparentTitle"),
                parts.join(" · "),
                if show.is_empty() { text("thumb") } else { show },
            )
        }
        "season" => (text("parentTitle"), text("title"), text("thumb")),
        "show" => (
            text("title"),
            number("year").map(|y| y.to_string()).unwrap_or_default(),
            text("thumb"),
        ),
        _ => return None,
    };
    if title.is_empty() {
        return None;
    }
    let art = match value["type"].as_str() {
        Some("episode") => text("grandparentArt"),
        Some("season") => text("parentArt"),
        _ => String::new(),
    };
    let art = if art.is_empty() { text("art") } else { art };
    let mut facts = Vec::new();
    if let Some(year) = number("year").or(number("parentYear")) {
        facts.push(year.to_string());
    }
    let rating = text("contentRating");
    if !rating.is_empty() {
        facts.push(rating);
    }
    if let Some(minutes) = number("duration").map(|ms| (ms + 30_000) / 60_000)
        && minutes > 0
    {
        facts.push(if minutes >= 60 {
            format!("{} h {} min", minutes / 60, minutes % 60)
        } else {
            format!("{minutes} min")
        });
    }
    if let Some(score) = value["audienceRating"].as_f64().filter(|score| *score > 0.) {
        facts.push(format!("★ {score:.1}"));
    }
    let progress = match (number("viewOffset"), number("duration")) {
        (Some(offset), Some(duration)) if duration > 0 => {
            (offset as f32 / duration as f32).clamp(0., 1.)
        }
        _ => 0.,
    };
    // Plex's id for the title; Discover's key is that id, so it can stand in.
    let guid = Some(text("guid"))
        .filter(|guid| {
            guid.starts_with("plex://")
                && guid.len() < 80
                && guid[7..]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '/')
        })
        .or_else(|| {
            let kind = value["type"].as_str()?;
            (discover_key(&key) && matches!(kind, "movie" | "show" | "season"))
                .then(|| format!("plex://{kind}/{key}"))
        })
        .unwrap_or_default();
    Some(Item {
        key,
        title,
        subtitle,
        progress,
        poster_path: ((poster.starts_with('/') || poster.starts_with("https://"))
            && poster.len() < 300)
            .then_some(poster),
        poster: None,
        offers: Vec::new(),
        facts: facts.join(" · "),
        tagline: text("tagline"),
        summary: text("summary"),
        art_path: ((art.starts_with('/') || art.starts_with("https://")) && art.len() < 300)
            .then_some(art),
        art: None,
        guid,
        library_key: None,
        checked: false,
    })
}

/// Finds a Plex Media Server on the home network with Plex's own discovery (GDM): a broadcast
/// on UDP 32414 that servers answer with their port.
fn discover() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.set_broadcast(true).ok()?;
    socket
        .set_read_timeout(Some(Duration::from_millis(300)))
        .ok()?;
    let probe = b"M-SEARCH * HTTP/1.1\r\n\r\n";
    for target in ["255.255.255.255:32414", "239.0.0.250:32414"] {
        let _ = socket.send_to(probe, target);
    }
    let deadline = Instant::now() + Duration::from_millis(1500);
    let mut buffer = [0u8; 2048];
    while Instant::now() < deadline {
        let Ok((length, SocketAddr::V4(from))) = socket.recv_from(&mut buffer) else {
            continue;
        };
        let reply = String::from_utf8_lossy(&buffer[..length]);
        if let Some(port) = gdm_port(&reply) {
            return Some(format!("http://{}:{port}", from.ip()));
        }
    }
    None
}

/// The port of a Plex Media Server's discovery reply.
fn gdm_port(reply: &str) -> Option<u16> {
    if !reply.contains("plex/media-server") {
        return None;
    }
    reply.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("port")
            .then(|| value.trim().parse().ok())
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Screensaver videos** come from the server's library named "Screensaver" (or
    /// "Screensavers", any case): its videos, in the library's own order, with their length.
    #[test]
    fn screensaver_videos_come_from_the_library_named_screensaver() {
        let sections = serde_json::json!({"MediaContainer": {"Directory": [
            {"key": "1", "type": "movie", "title": "Movies"},
            {"key": "7", "type": "movie", "title": " screensavers "},
            {"key": "8", "type": "artist", "title": "Screensaver"},
            {"key": "../9", "type": "movie", "title": "Screensaver"},
            {"key": "12", "type": "movie", "title": "Screensaver"}
        ]}});
        assert_eq!(screensaver_sections(&sections), ["7", "12"]);
        let list = serde_json::json!({"MediaContainer": {"Metadata": [
            {"ratingKey": "501", "type": "movie", "title": "Holiday Village at Night", "duration": 11_400_000},
            {"ratingKey": "502", "type": "movie", "title": "Ski Resort Village", "duration": 59_000},
            {"ratingKey": "x/1", "type": "movie", "title": "Bad key", "duration": 1},
            {"ratingKey": "503", "type": "movie", "title": "  "}
        ]}});
        assert_eq!(
            screensaver_videos(&list),
            [
                ScreensaverVideo {
                    key: "501".into(),
                    title: "Holiday Village at Night".into(),
                    minutes: 190
                },
                ScreensaverVideo {
                    key: "502".into(),
                    title: "Ski Resort Village".into(),
                    minutes: 1
                },
            ]
        );
        let identity = serde_json::json!({"MediaContainer": {"machineIdentifier": "0f3c9a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f"}});
        assert_eq!(
            machine_identifier(&identity).as_deref(),
            Some("0f3c9a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f")
        );
        for bad in ["", "has space", "a\"b", &"x".repeat(65)] {
            let identity = serde_json::json!({"MediaContainer": {"machineIdentifier": bad}});
            assert_eq!(machine_identifier(&identity), None, "{bad}");
        }
    }

    #[test]
    fn the_watchlist_tab_sorts_groups_and_leaves_out_empty_rows() {
        let title = |key: &str, show: bool, rating: f64, released: &str| Watched {
            item: Item {
                key: key.into(),
                title: key.into(),
                ..Default::default()
            },
            show,
            rating,
            released: released.into(),
        };
        let mut owned = title("owned", false, 7.0, "2001-01-01");
        owned.item.library_key = Some("42".into());
        let mut streaming = title("streaming", true, 8.5, "2010-05-05");
        streaming.item.offers = vec![Offer {
            platform: "netflix".into(),
            brand: Some("netflix"),
            app_title: "Netflix",
            logo: None,
            title_params: None,
        }];
        streaming.item.checked = true;
        let mut elsewhere = title("elsewhere", false, 9.1, "1999-09-09");
        elsewhere.item.checked = true;
        let unchecked = title("unchecked", true, 0., "");
        let coming = title("coming", false, 0., "2027-03-01");
        let sooner = title("sooner", false, 0., "2026-12-25");
        let list = Watchlist {
            titles: vec![owned, streaming, elsewhere, unchecked, coming, sooner],
            genres: Vec::new(),
        };
        let (rows, available, _) = watchlist_rows(&list, "2026-12-05", &[], &[]);
        let keys = |id: &str| -> Vec<String> {
            rows.iter()
                .find(|row| row.id == id)
                .map(|row| row.items.iter().map(|item| item.key.clone()).collect())
                .unwrap_or_default()
        };
        // Newest additions first: Plex's own order.
        assert_eq!(
            keys(WL_NEW),
            [
                "owned",
                "streaming",
                "elsewhere",
                "unchecked",
                "coming",
                "sooner"
            ]
        );
        // Rated movies, best first; unrated left out.
        assert_eq!(keys(WL_TOP_MOVIES), ["elsewhere", "owned"]);
        assert_eq!(keys(WL_TOP_TV), ["streaming"]);
        // On a service and not owned; only titles looked up count as "nowhere else".
        assert_eq!(keys(WL_SERVICES), ["streaming"]);
        assert_eq!(keys(WL_NUVIO), ["elsewhere"]);
        // Not out yet, soonest first.
        assert_eq!(keys(WL_SOON), ["sooner", "coming"]);
        // An empty row is not shown, but can still be chosen in the row chooser.
        assert!(rows.iter().all(|row| !row.items.is_empty()));
        let ids: Vec<&str> = available.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(
            ids,
            [
                WL_NEW,
                WL_TOP_MOVIES,
                WL_TOP_TV,
                WL_SERVICES,
                WL_NUVIO,
                WL_SOON
            ]
        );
        // A row the user turned off stays off.
        let (rows, _, _) = watchlist_rows(&list, "2026-12-05", &[WL_NEW.into()], &[]);
        assert!(!rows.iter().any(|row| row.id == WL_NEW));
    }

    #[test]
    fn each_watchlist_title_sits_in_its_most_specific_genre() {
        // 12 titles: all Drama, ten Action, four Westerns, three Sci-Fi, two Documentaries
        // (too few for a row of their own; the third key is no longer on the watchlist).
        let titles: Vec<Watched> = (0..12)
            .map(|at| Watched {
                item: Item {
                    key: format!("t{at}"),
                    title: format!("t{at}"),
                    ..Default::default()
                },
                ..Default::default()
            })
            .collect();
        let keys = |list: &[usize]| list.iter().map(|at| format!("t{at}")).collect::<Vec<_>>();
        let list = Watchlist {
            titles,
            genres: vec![
                (
                    "drama".into(),
                    "Drama".into(),
                    keys(&(0..12).collect::<Vec<_>>()),
                ),
                (
                    "action".into(),
                    "Action".into(),
                    keys(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
                ),
                ("western".into(), "Western".into(), keys(&[0, 1, 2, 3])),
                ("scifi".into(), "Sci-Fi".into(), keys(&[4, 5, 6])),
                ("docs".into(), "Documentary".into(), keys(&[10, 11, 99])),
            ],
        };
        let shown = |hidden: &[String], on: &[String]| {
            let (rows, available, off) = watchlist_rows(&list, "2026-12-05", hidden, on);
            let genres: Vec<(String, Vec<String>)> = rows
                .into_iter()
                .filter(|row| row.id.starts_with(WL_GENRE))
                .map(|row| {
                    (
                        row.id.trim_start_matches(WL_GENRE).to_owned(),
                        row.items.into_iter().map(|item| item.key).collect(),
                    )
                })
                .collect();
            (genres, available, off)
        };
        let (genres, available, off) = shown(&[], &[]);
        // No title twice; the biggest own share first. Drama would keep only the two
        // documentaries, too few, so Lume leaves it off; those two then have no genre row.
        assert_eq!(
            genres,
            vec![
                ("western".to_string(), keys(&[0, 1, 2, 3])),
                ("action".to_string(), keys(&[7, 8, 9])),
                ("scifi".to_string(), keys(&[4, 5, 6])),
            ]
        );
        assert_eq!(off, ["watchlist.genre.drama", "watchlist.genre.docs"]);
        // Every genre is in the chooser, the ones showing first.
        let ids: Vec<&str> = available[6..].iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "watchlist.genre.western",
                "watchlist.genre.action",
                "watchlist.genre.scifi",
                "watchlist.genre.drama",
                "watchlist.genre.docs"
            ]
        );
        // Documentary turned on takes its titles; Western turned off passes its on to Action.
        let (genres, _, _) = shown(
            &["watchlist.genre.western".into()],
            &["watchlist.genre.docs".into()],
        );
        assert_eq!(
            genres,
            vec![
                ("action".to_string(), keys(&[0, 1, 2, 3, 7, 8, 9])),
                ("scifi".to_string(), keys(&[4, 5, 6])),
                ("docs".to_string(), keys(&[10, 11])),
            ]
        );
    }

    #[test]
    fn genre_ids_come_from_plex_genre_keys() {
        use serde_json::json;
        assert_eq!(
            genre_id(
                &json!({"fastKey": "/library/sections/watchlist/all?genre=5d9c046c705e7a001e6c8da3", "title": "Documentary"})
            ),
            Some("5d9c046c705e7a001e6c8da3".into())
        );
        assert_eq!(
            genre_id(&json!({"key": "5da05bf5af32ed001e0f5563"})),
            Some("5da05bf5af32ed001e0f5563".into())
        );
        assert_eq!(
            genre_id(&json!({"filter": "genre=abc123&type=1"})),
            Some("abc123".into())
        );
        assert_eq!(genre_id(&json!({"key": "/library/../x"})), None);
        assert_eq!(genre_id(&json!({"title": "Drama"})), None);
    }

    #[test]
    fn only_real_pictures_are_kept_as_posters() {
        let mut png = Vec::new();
        image::RgbImage::new(4, 6)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(is_image(&png));
        let mut jpeg = Vec::new();
        image::RgbImage::new(4, 6)
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        assert!(is_image(&jpeg));
        assert!(!is_image(
            b"<html><body>Unauthorized</body></html> and some more text to pad it"
        ));
        assert!(!is_image(&[0xff, 0xd8, 0xff]));
        // A PNG saved under a .jpg name still opens, read by what it holds (as the screen does).
        let file = std::env::temp_dir().join(format!("lume-poster-{}.jpg", std::process::id()));
        std::fs::write(&file, &png).unwrap();
        let opened = image::ImageReader::open(&file)
            .and_then(|reader| reader.with_guessed_format())
            .map_err(image::ImageError::IoError)
            .and_then(|reader| reader.decode())
            .unwrap();
        assert_eq!((opened.width(), opened.height()), (4, 6));
        let _ = std::fs::remove_file(file);
    }
    use serde_json::json;

    #[test]
    fn plex_lists_become_spotlight_items() {
        let deck = json!({"MediaContainer": {"Metadata": [
            {"type": "episode", "ratingKey": "101", "title": "Pilot", "grandparentTitle": "Slow Horses",
             "parentIndex": 2, "index": 5, "grandparentThumb": "/library/metadata/90/thumb/1",
             "viewOffset": 600000, "duration": 2400000},
            {"type": "movie", "ratingKey": "202", "title": "Dune", "year": 2021,
             "thumb": "/library/metadata/202/thumb/2"},
            {"type": "track", "ratingKey": "303", "title": "Song"},
            {"type": "movie", "ratingKey": "../x", "title": "Bad key"}
        ]}});
        let list = items(&deck);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "Slow Horses");
        assert_eq!(list[0].subtitle, "S2 · E5 · Pilot");
        assert!((list[0].progress - 0.25).abs() < 1e-6);
        assert_eq!(
            list[0].poster_path.as_deref(),
            Some("/library/metadata/90/thumb/1")
        );
        assert_eq!(list[1].title, "Dune");
        assert_eq!(list[1].subtitle, "2021");
        assert_eq!(list[1].progress, 0.);
        let season = json!({"MediaContainer": {"Metadata": [
            {"type": "season", "ratingKey": "404", "title": "Season 3", "parentTitle": "Bluey",
             "thumb": "/library/metadata/404/thumb/3"}
        ]}});
        assert_eq!(items(&season)[0].title, "Bluey");
        assert_eq!(items(&season)[0].subtitle, "Season 3");
        assert!(items(&json!({})).is_empty());
    }

    #[test]
    fn discovery_rows_follow_lumes_order_and_skip_ads() {
        let home = json!({"MediaContainer": {"Hub": [
            {"hubIdentifier": "home.recently-released-trailers", "key": "/hubs/sections/home/recently-released-trailers", "title": "New Trailers"},
            {"hubIdentifier": "home.top_watchlisted", "key": "/hubs/sections/home/top_watchlisted", "title": "Most Watchlisted This Week"},
            {"hubIdentifier": "home.trending-for-you", "key": "/hubs/sections/home/trending-for-you", "title": "Trending on Your Services"},
            {"hubIdentifier": "home.trend-amazon-prime-video", "key": "/hubs/sections/home/trend-amazon-prime-video", "title": "Trending on Prime Video", "platform": "amazon-prime-video"},
            {"hubIdentifier": "home.trend-amc", "key": "/hubs/sections/home/trend-amc", "title": "Trending on AMC", "platform": "amc"},
            {"hubIdentifier": "home.trend-nbc", "key": "/hubs/sections/home/trend-nbc-x", "title": "Trending on NBC", "platform": "nbc"},
            {"hubIdentifier": "home.watchlist-available", "key": "/hubs/sections/home/watchlist-available", "title": "Available on Your Services"},
            {"hubIdentifier": "home.recommended-on-services", "key": "/hubs/sections/home/recommended-on-services", "title": "Recommended on Your Services"},
            {"hubIdentifier": "home.new-for-you", "key": "https://elsewhere.example/x", "title": "New on Your Services"},
            {"hubIdentifier": "home.festive-favorites", "key": "/hubs/sections/home/festive-favorites", "title": "Santa’s Nice List"}
        ]}});
        let hubs = discover_hubs(&home);
        let titles: Vec<&str> = hubs.iter().map(|hub| hub.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Trending on Your Services",
                "Santa’s Nice List",
                "Recommended on Your Services",
                "Trending on Netflix",
                "Trending on Apple TV",
                "Trending on Prime Video",
                "Trending on AMC",
                "Trending on Network TV",
                "Available on Your Services",
                "Most Watchlisted This Week"
            ]
        );
        assert_eq!(hubs[3].keys, ["/hubs/sections/home/trend-netflix"]);
        // Rows carry ids for the row chooser: Plex's own, or Lume's.
        assert_eq!(hubs[3].id, "home.trend-netflix");
        assert_eq!(hubs[6].id, "home.trend-amc");
        assert_eq!(hubs[7].id, NETWORKS_ID);
        // AMC is offered but hidden until turned on.
        assert!(DEFAULT_HIDDEN.contains(&"home.trend-amc"));
        assert_eq!(hubs[3].service, Some("netflix"));
        assert_eq!(hubs[4].service, Some("apple-tv"));
        assert_eq!(hubs[5].service, Some("prime-video"));
        assert_eq!(hubs[7].service, Some(YOUTUBE_TV));
        assert_eq!(hubs[7].keys.len(), 4);
        assert_eq!(
            hubs[7].keys[0], "/hubs/sections/home/trend-nbc-x",
            "a listed network keeps its own list"
        );
        assert_eq!(hubs[7].keys[1], "/hubs/sections/home/trend-abc");
        let card = |key: &str| Item {
            key: key.into(),
            title: key.into(),
            subtitle: String::new(),
            progress: 0.,
            poster_path: None,
            poster: None,
            offers: Vec::new(),
            ..Default::default()
        };
        let merged = interleave(vec![
            vec![card("a1"), card("same"), card("a3")],
            vec![card("b1"), card("same")],
        ]);
        let keys: Vec<&str> = merged.iter().map(|item| item.key.as_str()).collect();
        assert_eq!(keys, ["a1", "b1", "same", "a3"]);
        let list = json!({"MediaContainer": {"Metadata": [
            {"ratingKey": "6b0a39ff7c1ba206aa77cd4a", "type": "placeholder", "url": "https://discover.provider.plex.tv/ad/tile"},
            {"ratingKey": "5d9c0855ffd9ef001e991de0", "type": "show", "title": "Bob's Burgers", "year": 2011,
             "thumb": "https://image.tmdb.org/t/p/original/iIHsQe3Qjs3NH62HdamyQEPeqTR.jpg"}
        ]}});
        let cards = items(&list);
        assert_eq!(cards.len(), 1, "the ad tile is skipped");
        assert_eq!(cards[0].title, "Bob's Burgers");
        assert_eq!(cards[0].subtitle, "2011");
        assert!(
            cards[0]
                .poster_path
                .as_deref()
                .unwrap()
                .starts_with("https://image.tmdb.org/")
        );
    }

    #[test]
    fn availabilities_become_stephens_services_best_first() {
        let reply = json!({"MediaContainer": {"Availability": [
            {"offerType": "subscription", "platform": "paramount-amazon-channel"},
            {"offerType": "subscription", "platform": "cbs", "platformColorThumb": "https://provider-static.plex.tv/cbs.png"},
            {"offerType": "free", "platform": "youtube"},
            {"offerType": "buy", "platform": "netflix"},
            {"offerType": "subscription", "platform": "appletv", "platformIcon": "https://provider-static.plex.tv/a.png"},
            {"offerType": "subscription", "platform": "apple-tv", "platformInfo": {"web": {"url": "https://tv.apple.com/us/movie/x/umc.cmc.1"}}},
        ]}});
        let offers = offer_entries(&reply);
        let platforms: Vec<&str> = offers
            .iter()
            .map(|offer| offer["platform"].as_str().unwrap())
            .collect();
        // Netflix only to buy: left out. Apple TV once, though Plex lists it twice.
        assert_eq!(platforms, ["apple-tv", "cbs", "youtube"]);
        // Of the two Apple TV entries, the one whose link opens the title.
        assert_eq!(
            offers[0]["web"],
            "https://tv.apple.com/us/movie/x/umc.cmc.1"
        );
        assert!(discover_key("5d9c08742192ba001f311a5d"));
        assert_eq!(
            title_params("netflix", "https://www.netflix.com/us/title/81661161"),
            Some(
                json!({"contentTarget": "m=https://www.netflix.com/title/81661161&source_type=4"})
            )
        );
        assert_eq!(
            title_params(
                "amazon-prime-video",
                "https://www.amazon.com/gp/video/detail?gti=amzn1.dv.gti.60971356-22c2-448e-ae08-fbe5ce96389e&linkCode=ll2"
            ),
            Some(
                json!({"contentTarget": "amzn1.dv.gti.60971356-22c2-448e-ae08-fbe5ce96389e", "source": "lg"})
            )
        );
        assert_eq!(
            title_params(
                "apple-tv",
                "https://tv.apple.com/us/movie/dune/umc.cmc.2l7qj9p33t3jww1roxi8cgiw5?itscg=30200"
            ),
            Some(
                json!({"contentTarget": "https://tv.apple.com/us/movie/dune/umc.cmc.2l7qj9p33t3jww1roxi8cgiw5"})
            )
        );
        assert_eq!(
            title_params(
                "apple-tv",
                "https://tv.apple.com/us/show/yellowjackets/umc.cmc.3r0gi7bohabc183116w6r7t0z?a=1"
            ),
            Some(
                json!({"contentTarget": "https://tv.apple.com/us/show/yellowjackets/umc.cmc.3r0gi7bohabc183116w6r7t0z"})
            )
        );
        // Anything else from Apple, and services with no known form, open the app's home.
        assert_eq!(
            title_params("apple-tv", "https://tv.apple.com/us/channel/x"),
            None
        );
        assert_eq!(
            title_params("disney-plus", "https://www.disneyplus.com/video/x"),
            None
        );
        assert_eq!(
            title_params("netflix", "https://www.netflix.com/browse"),
            None
        );
        assert!(!discover_key("101"));
    }

    #[test]
    fn continue_watching_keeps_the_last_four_weeks() {
        let now = 1_800_000_000;
        let day = 24 * 60 * 60;
        let mut deck = json!({"MediaContainer": {"Metadata": [
            {"ratingKey": "1", "lastViewedAt": now - 2 * day},
            {"ratingKey": "2", "lastViewedAt": now - 40 * day},
            {"ratingKey": "3"},
        ]}});
        keep_recent(&mut deck, now as u64);
        assert_eq!(
            deck["MediaContainer"]["Metadata"].as_array().unwrap().len(),
            1
        );
        assert_eq!(deck["MediaContainer"]["Metadata"][0]["ratingKey"], "1");
    }

    #[test]
    fn titles_carry_plexs_id_to_find_them_on_the_users_server() {
        let listed = item(
            &json!({"ratingKey": "5d9c084fec357c001f9ab4d8", "type": "show",
            "title": "One Piece", "guid": "plex://show/5d9c084fec357c001f9ab4d8"}),
        )
        .unwrap();
        assert_eq!(listed.guid, "plex://show/5d9c084fec357c001f9ab4d8");
        // Without a guid, Discover's key stands in.
        let bare = item(
            &json!({"ratingKey": "5d9c084fec357c001f9ab4d9", "type": "movie",
            "title": "Dune"}),
        )
        .unwrap();
        assert_eq!(bare.guid, "plex://movie/5d9c084fec357c001f9ab4d9");
        // Anything odd is left out.
        let odd = item(&json!({"ratingKey": "1", "type": "movie", "title": "X",
            "guid": "plex://movie/1?x=y&z"}))
        .unwrap();
        assert_eq!(odd.guid, "");
    }

    #[test]
    fn gdm_replies_and_inputs_are_checked() {
        let reply = "HTTP/1.0 200 OK\r\nContent-Type: plex/media-server\r\nName: Office Mac\r\nPort: 32400\r\n";
        assert_eq!(gdm_port(reply), Some(32400));
        assert_eq!(
            gdm_port("HTTP/1.0 200 OK\r\nContent-Type: plex/player\r\nPort: 32500\r\n"),
            None
        );
        assert!(valid_token("abcDEF123-_xyz"));
        assert!(!valid_token("short"));
        assert!(!valid_token("has space in it"));
        assert!(valid_server("http://10.0.0.5:32400"));
        assert!(!valid_server("https://10.0.0.5:32400"));
        assert!(!valid_server("http://evil/path?x"));
    }
}
