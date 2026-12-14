//! Background music: the user's Plex library shuffled, one of their Plex playlists, or an
//! internet radio station, played while Lume is on screen. A worker thread fetches and
//! decodes; SDL's audio callback plays what it decoded, fading in when Lume shows and out the
//! moment it doesn't.
use crate::{model::MusicSource, plex::Track};
use sdl2::audio::{AudioCallback, AudioDevice, AudioSpecDesired};
use std::{
    collections::VecDeque,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, RecvTimeoutError, sync_channel},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::DecoderOptions,
    formats::FormatOptions,
    io::{MediaSource, MediaSourceStream, ReadOnlySource},
    meta::MetadataOptions,
    probe::Hint,
};

/// Everything plays at this rate, in stereo.
const RATE: u32 = 48_000;
/// How much decoded audio the worker keeps ready, in samples (both channels).
const AHEAD: usize = RATE as usize * 2 * 4;
/// A fade in or out takes this long.
const FADE_SECONDS: f32 = 0.6;
/// The largest track file fetched.
const FILE_LIMIT: u64 = 200 * 1024 * 1024;
/// Heard but not taking music for this long, the audio output is opened again.
const STALL_REOPEN: Duration = Duration::from_secs(3);
/// After fading out, the stream is paused once it has been silent this long.
const PAUSE_AFTER: Duration = Duration::from_secs(2);

/// After an app opens, how long the music waits, faded out, for the app to take the screen.
const LAUNCH_QUIET: Duration = Duration::from_secs(5);
/// After this long faded out, a radio stream lets go; it starts live again when heard.
const RADIO_IDLE: Duration = Duration::from_secs(5);
/// A radio stream that sends nothing for this long is opened again.
const RADIO_STALL: Duration = Duration::from_secs(15);

/// Internet radio stations: id, name and style. All are SomaFM's listener-supported,
/// ad-free 128k MP3 streams.
pub const STATIONS: [(&str, &str, &str); 10] = [
    ("groovesalad", "Groove Salad", "Ambient and downtempo"),
    ("dronezone", "Drone Zone", "Atmospheric ambient"),
    ("lush", "Lush", "Mellow vocals"),
    ("secretagent", "Secret Agent", "Spy lounge"),
    ("deepspaceone", "Deep Space One", "Deep ambient"),
    ("sonicuniverse", "Sonic Universe", "Modern jazz"),
    ("seventies", "Left Coast 70s", "70s rock"),
    ("u80s", "Underground 80s", "80s new wave"),
    ("bootliquor", "Boot Liquor", "Americana"),
    ("christmas", "Christmas Lounge", "Holiday chill"),
];

/// A station's name and style, if Lume knows it.
pub fn station(id: &str) -> Option<(&'static str, &'static str)> {
    STATIONS
        .iter()
        .find(|(known, _, _)| *known == id)
        .map(|(_, name, style)| (*name, *style))
}

/// The station after (or before) this one, round the list.
pub fn next_station(id: &str, forward: bool) -> &'static str {
    let at = STATIONS
        .iter()
        .position(|(known, _, _)| *known == id)
        .unwrap_or(0);
    let count = STATIONS.len();
    STATIONS[if forward {
        (at + 1) % count
    } else {
        (at + count - 1) % count
    }]
    .0
}

fn stream_url(id: &str) -> String {
    // A stand-in stream for the desktop preview's tests.
    if let Ok(url) = std::env::var("LUMA_RADIO_URL") {
        return url.replace("{id}", id);
    }
    format!("https://ice2.somafm.com/{id}-128-mp3")
}

/// What the worker and the audio callback share.
#[derive(Default)]
struct Shared {
    samples: Mutex<VecDeque<f32>>,
    /// The loudness to fade toward (0 silent, 1 full), as f32 bits.
    target: AtomicU32,
    /// The loudness now, as f32 bits.
    gain: AtomicU32,
    /// The worker stops when this is set.
    stop: AtomicBool,
    /// Where each decoded track starts, in samples played since the stream opened.
    starts: Mutex<VecDeque<(u64, Track)>>,
    /// Samples played since the stream opened (silence not counted).
    played: AtomicU64,
    /// Tracks to play next, in order, dropping what is decoded: Skip and Back.
    jump: Mutex<Option<Vec<Track>>>,
    /// Why music can't play, if it can't.
    problem: Mutex<Option<String>>,
    /// Faded out and paused: radio lets its stream go after a moment.
    idle: AtomicBool,
}

impl Shared {
    fn target(&self) -> f32 {
        f32::from_bits(self.target.load(Ordering::Relaxed))
    }
}

struct Player(Arc<Shared>);

impl AudioCallback for Player {
    type Channel = f32;

    fn callback(&mut self, out: &mut [f32]) {
        let target = self.0.target();
        let mut gain = f32::from_bits(self.0.gain.load(Ordering::Relaxed));
        let step = 1. / (FADE_SECONDS * RATE as f32);
        // Faded out: hold the music where it is rather than playing it unheard.
        if target <= 0. && gain <= 0. {
            out.fill(0.);
            return;
        }
        let mut samples = self
            .0
            .samples
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for frame in out.chunks_mut(2) {
            gain = if gain < target {
                (gain + step).min(target)
            } else {
                (gain - step).max(target)
            };
            // A gentle curve, so the fade sounds even.
            let level = gain * gain;
            for sample in frame {
                *sample = match samples.pop_front() {
                    Some(value) => {
                        self.0.played.fetch_add(1, Ordering::Relaxed);
                        value * level
                    }
                    None => 0.,
                };
            }
        }
        self.0.gain.store(gain.to_bits(), Ordering::Relaxed);
    }
}

/// Keeps the music down from the moment the TV says an app opened until the app has taken the
/// screen. The TV answers the launch while Lume is still in front, so without this the music
/// faded back in for a moment between the launch and the app appearing.
#[derive(Debug, Default)]
pub struct LaunchQuiet {
    until: Option<Instant>,
}

impl LaunchQuiet {
    /// An app opened at `now`.
    pub fn opened(&mut self, now: Instant) {
        self.until = Some(now + LAUNCH_QUIET);
    }

    /// Whether the music stays down now, with Lume `in_front` or not. The hold ends once Lume
    /// has left the screen (coming back later is heard as usual), or after [`LAUNCH_QUIET`] if
    /// the app never took the screen.
    pub fn holds(&mut self, in_front: bool, now: Instant) -> bool {
        match self.until {
            Some(until) if in_front && now < until => true,
            _ => {
                self.until = None;
                false
            }
        }
    }
}

/// Owned by the main loop: opens the audio stream and the worker when music should play.
#[derive(Default)]
pub struct Music {
    device: Option<AudioDevice<Player>>,
    shared: Option<Arc<Shared>>,
    silent_since: Option<Instant>,
    /// Tracks heard, oldest first, for Back.
    history: Vec<Track>,
    /// The source the worker plays.
    source: MusicSource,
    /// The samples played when the output last moved on, and since when it hasn't.
    stalled: Option<(u64, Instant)>,
    /// The output was paused (faded out under an app, or paused by the user).
    paused: bool,
}

/// Opens the TV's audio output, playing from `shared`.
fn open_output(sdl: &sdl2::Sdl, shared: &Arc<Shared>) -> Result<AudioDevice<Player>, String> {
    sdl.audio().and_then(|audio| {
        audio.open_playback(
            None,
            &AudioSpecDesired {
                freq: Some(RATE as i32),
                channels: Some(2),
                samples: Some(2048),
            },
            |_| Player(shared.clone()),
        )
    })
}

/// What plays now, for the screen.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    /// Seconds into the track, and its length (0 when unknown).
    pub position: u32,
    pub duration: u32,
    /// The radio station, for internet radio (empty otherwise).
    pub station: String,
}

impl Music {
    /// Called every frame. `on` is the setting, `source` where the music comes from,
    /// `audible` whether Lume is on screen now, and `level` the music level (0 to 1).
    pub fn sync(
        &mut self,
        sdl: &sdl2::Sdl,
        preferences: &Path,
        on: bool,
        source: &MusicSource,
        audible: bool,
        level: f32,
    ) {
        // A new source: stop the old one now and start afresh.
        if *source != self.source {
            if let Some(shared) = self.shared.take() {
                shared.stop.store(true, Ordering::Relaxed);
            }
            self.device = None;
            self.history.clear();
            self.silent_since = None;
            self.source = source.clone();
        }
        if !on {
            // Off: fade out, then let go of everything.
            if let Some(shared) = &self.shared {
                shared.target.store(0f32.to_bits(), Ordering::Relaxed);
                if f32::from_bits(shared.gain.load(Ordering::Relaxed)) <= 0. {
                    shared.stop.store(true, Ordering::Relaxed);
                    self.device = None;
                    self.shared = None;
                }
            }
            return;
        }
        if self.shared.is_none() {
            let shared = Arc::new(Shared::default());
            match open_output(sdl, &shared) {
                Ok(device) => self.device = Some(device),
                Err(error) => {
                    eprintln!("Luma music: no audio output: {error}");
                    *shared.problem.lock().unwrap() = Some("No audio output".into());
                }
            }
            let worker = shared.clone();
            let directory = preferences.to_path_buf();
            let source = self.source.clone();
            std::thread::spawn(move || match source {
                MusicSource::Radio { id } => radio(worker, &id),
                source => play(&worker, &directory, &source),
            });
            self.shared = Some(shared);
        }
        let Some(shared) = self.shared.clone() else {
            return;
        };
        let target = if audible { level.clamp(0., 1.) } else { 0. };
        shared.target.store(target.to_bits(), Ordering::Relaxed);
        let gain = f32::from_bits(shared.gain.load(Ordering::Relaxed));
        shared
            .idle
            .store(target <= 0. && gain <= 0., Ordering::Relaxed);
        if self.device.is_none() {
            // Let go while faded out (under an app, or paused): heard again, connect afresh,
            // the way a restart would. An app in between (Netflix) can leave an output that
            // stayed open playing into nothing.
            if self.paused && target > 0. {
                self.paused = false;
                self.silent_since = None;
                self.stalled = None;
                match open_output(sdl, &shared) {
                    Ok(device) => {
                        device.resume();
                        self.device = Some(device);
                    }
                    Err(error) => eprintln!("Luma music: no audio output: {error}"),
                }
            }
            return;
        }
        // Heard, with music ready, yet the output has stopped taking it (another app took
        // the TV's sound): open the output again.
        let played = shared.played.load(Ordering::Relaxed);
        let waiting = shared
            .samples
            .lock()
            .is_ok_and(|samples| !samples.is_empty());
        let stuck = audible && waiting && gain > 0.;
        match self.stalled {
            Some((at, since)) if stuck && at == played => {
                if since.elapsed() >= STALL_REOPEN {
                    eprintln!("Luma music: the audio output stopped; opening it again");
                    self.stalled = None;
                    self.device = None;
                    match open_output(sdl, &shared) {
                        Ok(device) => {
                            device.resume();
                            self.device = Some(device);
                        }
                        Err(error) => eprintln!("Luma music: no audio output: {error}"),
                    }
                    return;
                }
            }
            _ => self.stalled = stuck.then(|| (played, Instant::now())),
        }
        if target > 0. {
            self.silent_since = None;
            if let Some(device) = &self.device {
                device.resume();
            }
        } else if gain <= 0. {
            // Faded out: let go of the output (the decoded audio waits) once it has been quiet
            // a moment, so nothing of Lume's holds the TV's sound under the app the user opened.
            let since = *self.silent_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= PAUSE_AFTER {
                self.device = None;
                self.paused = true;
                eprintln!("Luma music: let go of the audio output");
            }
        }
    }

    /// The track playing and how far in, if any.
    pub fn now_playing(&mut self) -> Option<NowPlaying> {
        let shared = self.shared.as_ref()?;
        let played = shared.played.load(Ordering::Relaxed);
        let mut starts = shared.starts.lock().ok()?;
        // Tracks that have finished go to the history.
        while starts.len() > 1 && starts[1].0 <= played {
            if let Some((_, track)) = starts.pop_front() {
                self.history.push(track);
            }
        }
        if self.history.len() > 50 {
            self.history.remove(0);
        }
        let (start, track) = starts.front().filter(|(start, _)| *start <= played)?;
        Some(NowPlaying {
            title: track.title.clone(),
            artist: track.artist.clone(),
            position: ((played - start) / 2 / RATE as u64) as u32,
            duration: (track.duration / 1000) as u32,
            station: track.station.clone(),
        })
    }

    /// The next track now.
    pub fn skip(&mut self) {
        let Some(shared) = &self.shared else {
            return;
        };
        let upcoming = self.upcoming(shared);
        // The track decoding ahead (if it isn't the one playing) goes next.
        if let Ok(mut jump) = shared.jump.lock() {
            *jump = Some(upcoming.into_iter().skip(1).collect());
        }
    }

    /// Back: the start of this track, or the one before when just begun.
    pub fn back(&mut self) {
        let Some(shared) = self.shared.clone() else {
            return;
        };
        let position = self.now_playing().map_or(0, |now| now.position);
        let mut next = self.upcoming(&shared);
        if position < 3
            && let Some(previous) = self.history.pop()
        {
            next.insert(0, previous);
        }
        if let Ok(mut jump) = shared.jump.lock() {
            *jump = Some(next);
        }
    }

    /// The track playing and those already decoded after it, in order.
    fn upcoming(&self, shared: &Shared) -> Vec<Track> {
        let played = shared.played.load(Ordering::Relaxed);
        let starts = shared
            .starts
            .lock()
            .map(|starts| starts.clone())
            .unwrap_or_default();
        let mut tracks: Vec<Track> = Vec::new();
        for (index, (_, track)) in starts.iter().enumerate() {
            let playing_or_later = starts.get(index + 1).is_none_or(|(next, _)| *next > played);
            if playing_or_later {
                tracks.push(track.clone());
            }
        }
        tracks
    }

    /// Why music can't play, if it can't.
    pub fn problem(&self) -> Option<String> {
        self.shared
            .as_ref()
            .and_then(|shared| shared.problem.lock().ok()?.clone())
    }
}

/// The worker for Plex: fetches tracks (the library at random, or a playlist shuffled) and
/// decodes them, one after another, keeping a few seconds ready ahead of the player.
fn play(shared: &Shared, preferences: &Path, source: &MusicSource) {
    let mut plex = crate::plex::Client::new(preferences);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .new_agent();
    let mut queue: VecDeque<Track> = VecDeque::new();
    let mut failures = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        // Skip or Back: drop what is decoded and play these first.
        if let Some(first) = shared.jump.lock().ok().and_then(|mut jump| jump.take()) {
            if let Ok(mut samples) = shared.samples.lock() {
                samples.clear();
            }
            if let Ok(mut starts) = shared.starts.lock() {
                starts.clear();
            }
            for track in first.into_iter().rev() {
                queue.push_front(track);
            }
        }
        if queue.is_empty() {
            let tracks = match source {
                MusicSource::Playlist { key, .. } => plex.playlist_tracks(key, seed()),
                _ => plex.random_tracks(),
            };
            match tracks {
                Ok(tracks) => queue.extend(tracks),
                Err(error) => {
                    eprintln!("Luma music: {error}");
                    *shared.problem.lock().unwrap() = Some(error);
                    if wait(shared, Duration::from_secs(30)) {
                        return;
                    }
                    continue;
                }
            }
        }
        let Some(track) = queue.pop_front() else {
            continue;
        };
        let Some((server, token)) = plex.connection() else {
            if wait(shared, Duration::from_secs(30)) {
                return;
            }
            continue;
        };
        let started = Instant::now();
        match fetch(&agent, &server, &token, &track.part) {
            Ok(bytes) => {
                eprintln!(
                    "Luma music: {} · {} ({} KB in {} ms)",
                    track.title,
                    track.artist,
                    bytes.len() / 1024,
                    started.elapsed().as_millis()
                );
                *shared.problem.lock().unwrap() = None;
                let mut hint = Hint::new();
                if let Some(extension) = PathBuf::from(&track.part)
                    .extension()
                    .and_then(|extension| extension.to_str())
                {
                    hint.with_extension(extension);
                }
                let source = Box::new(Cursor::new(bytes));
                if let Err(error) = decode(shared, source, hint, &track, &|| None) {
                    eprintln!("Luma music: {}: {error}", track.title);
                    failures += 1;
                } else {
                    failures = 0;
                }
            }
            Err(error) => {
                eprintln!("Luma music: {}: {error}", track.title);
                failures += 1;
            }
        }
        if failures >= 5 {
            *shared.problem.lock().unwrap() = Some("Tracks couldn't be played".into());
            if wait(shared, Duration::from_secs(60)) {
                return;
            }
            failures = 0;
        }
    }
}

/// The worker for internet radio: opens the station's stream and decodes it as it arrives.
/// Songs are named from the stream's own titles. Faded out a moment, it lets the stream go and
/// waits; heard again, it opens the stream afresh, so what plays is live.
fn radio(shared: Arc<Shared>, id: &str) {
    let Some((name, _)) = station(id) else {
        return;
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .max_redirects(3)
        .proxy(None)
        .build()
        .new_agent();
    let mut failures = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        // Faded out: wait to be heard, then start live.
        if shared.idle.load(Ordering::Relaxed) {
            while shared.idle.load(Ordering::Relaxed) {
                if wait(&shared, Duration::from_millis(200)) {
                    return;
                }
            }
        }
        if let Ok(mut samples) = shared.samples.lock() {
            samples.clear();
        }
        if let Ok(mut starts) = shared.starts.lock() {
            starts.clear();
        }
        if let Ok(mut jump) = shared.jump.lock() {
            *jump = None;
        }
        let started = Instant::now();
        let opened = agent
            .get(&stream_url(id))
            .header("Icy-MetaData", "1")
            .header("User-Agent", "Lume")
            .call();
        let response = match opened {
            Ok(response) if response.status().is_success() => response,
            _ => {
                eprintln!("Luma music: {name} couldn't be reached");
                failures += 1;
                if failures >= 3 {
                    *shared.problem.lock().unwrap() = Some(format!("{name} couldn't be reached"));
                }
                if wait(
                    &shared,
                    Duration::from_secs(if failures >= 3 { 30 } else { 3 }),
                ) {
                    return;
                }
                continue;
            }
        };
        eprintln!(
            "Luma music: {name} live ({} ms)",
            started.elapsed().as_millis()
        );
        *shared.problem.lock().unwrap() = None;
        let interval = response
            .headers()
            .get("icy-metaint")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|interval| *interval > 0 && *interval <= 1 << 20)
            .unwrap_or(0);
        let title: Arc<Mutex<Option<String>>> = Arc::default();
        let (sender, receiver) = sync_channel::<Vec<u8>>(16);
        let mut reader = Icy {
            inner: response.into_body().into_reader(),
            interval,
            until: interval,
            title: title.clone(),
        };
        // The network is read on its own thread, so a stalled stream can't hold the worker.
        std::thread::spawn(move || {
            loop {
                let mut chunk = vec![0; 16 * 1024];
                match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => return,
                    Ok(read) => {
                        chunk.truncate(read);
                        if sender.send(chunk).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        let stream = Chunks {
            receiver: Mutex::new(receiver),
            current: Vec::new(),
            at: 0,
            shared: shared.clone(),
        };
        let first = Track {
            title: name.to_owned(),
            station: name.to_owned(),
            ..Track::default()
        };
        let heard: Mutex<Option<String>> = Mutex::new(None);
        let retitle = || {
            let now = title.lock().ok()?.clone()?;
            let mut heard = heard.lock().ok()?;
            if heard.as_deref() == Some(&now) {
                return None;
            }
            *heard = Some(now.clone());
            Some(song(&now, name))
        };
        let mut hint = Hint::new();
        hint.with_extension("mp3");
        let result = decode(
            &shared,
            Box::new(ReadOnlySource::new(stream)),
            hint,
            &first,
            &retitle,
        );
        if let Err(error) = &result {
            eprintln!("Luma music: {name}: {error}");
        }
        // A stream that fails or ends at once is tried again more slowly.
        let let_go = shared.idle.load(Ordering::Relaxed) || shared.stop.load(Ordering::Relaxed);
        if result.is_err() || (!let_go && started.elapsed() < Duration::from_secs(10)) {
            failures += 1;
            if failures >= 3 {
                *shared.problem.lock().unwrap() = Some(format!("{name} couldn't be played"));
            }
            if wait(
                &shared,
                Duration::from_secs(if failures >= 3 { 30 } else { 3 }),
            ) {
                return;
            }
        } else {
            failures = 0;
        }
    }
}

/// A radio song from the stream's "Artist - Title".
fn song(stream_title: &str, station: &str) -> Track {
    let (artist, title) = match stream_title.split_once(" - ") {
        Some((artist, title)) => (artist.trim(), title.trim()),
        None => ("", stream_title.trim()),
    };
    Track {
        title: if title.is_empty() { station } else { title }
            .chars()
            .take(200)
            .collect(),
        artist: artist.chars().take(200).collect(),
        station: station.to_owned(),
        ..Track::default()
    }
}

/// Reads an Icecast stream with its titles taken out: every `interval` bytes of audio come a
/// length byte and that many 16-byte blocks of "StreamTitle='…';".
struct Icy<R> {
    inner: R,
    interval: usize,
    until: usize,
    title: Arc<Mutex<Option<String>>>,
}

impl<R: Read> Read for Icy<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.interval == 0 {
            return self.inner.read(buffer);
        }
        if self.until == 0 {
            let mut length = [0u8; 1];
            self.inner.read_exact(&mut length)?;
            let mut block = vec![0u8; length[0] as usize * 16];
            self.inner.read_exact(&mut block)?;
            if let Some(title) = stream_title(&block)
                && let Ok(mut current) = self.title.lock()
            {
                *current = Some(title);
            }
            self.until = self.interval;
        }
        let most = buffer.len().min(self.until);
        let read = self.inner.read(&mut buffer[..most])?;
        self.until -= read;
        Ok(read)
    }
}

/// The song in an Icecast title block, if it names one.
fn stream_title(block: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(block);
    let start = text.find("StreamTitle='")? + "StreamTitle='".len();
    let rest = &text[start..];
    let end = rest.find("';").unwrap_or(rest.trim_end_matches('\0').len());
    let title = rest[..end].trim();
    (!title.is_empty()).then(|| title.to_owned())
}

/// The stream's audio as the network thread passes it on. Nothing for a while (or the worker
/// stopping) ends it, so the worker opens the stream again.
struct Chunks {
    receiver: Mutex<Receiver<Vec<u8>>>,
    current: Vec<u8>,
    at: usize,
    shared: Arc<Shared>,
}

impl Read for Chunks {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let started = Instant::now();
        while self.at >= self.current.len() {
            if self.shared.stop.load(Ordering::Relaxed) {
                return Ok(0);
            }
            let next = self
                .receiver
                .lock()
                .map_err(|_| std::io::ErrorKind::Other)?
                .recv_timeout(Duration::from_millis(250));
            match next {
                Ok(chunk) => {
                    self.current = chunk;
                    self.at = 0;
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(0),
                Err(RecvTimeoutError::Timeout) if started.elapsed() >= RADIO_STALL => {
                    return Err(std::io::ErrorKind::TimedOut.into());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        let count = buffer.len().min(self.current.len() - self.at);
        buffer[..count].copy_from_slice(&self.current[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

/// A seed for shuffling, from the clock.
fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |since| since.as_nanos() as u64)
}

/// Sleeps up to `time`; true when the worker should stop.
fn wait(shared: &Shared, time: Duration) -> bool {
    let until = Instant::now() + time;
    while Instant::now() < until {
        if shared.stop.load(Ordering::Relaxed) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    shared.stop.load(Ordering::Relaxed)
}

fn fetch(agent: &ureq::Agent, server: &str, token: &str, part: &str) -> Result<Vec<u8>, String> {
    let mut response = agent
        .get(&format!("{server}{part}"))
        .header("X-Plex-Token", token)
        .header("X-Plex-Product", "Lume")
        .header("X-Plex-Client-Identifier", "lume-tv")
        .call()
        .map_err(|error| match error {
            ureq::Error::StatusCode(code) => format!("Plex answered {code}"),
            _ => "Plex couldn't be reached".to_string(),
        })?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(FILE_LIMIT)
        .read_to_end(&mut bytes)
        .map_err(|_| "The track couldn't be loaded")?;
    Ok(bytes)
}

/// Decodes a track (or a radio stream) into the shared buffer as 48 kHz stereo, waiting while
/// plenty is ready. `retitle` gives the next song when a stream announces one; a stream also
/// stops once it has been faded out a moment, so it starts live when heard again.
fn decode(
    shared: &Shared,
    source: Box<dyn MediaSource>,
    hint: Hint,
    track: &Track,
    retitle: &dyn Fn() -> Option<Track>,
) -> Result<(), String> {
    let live = !track.station.is_empty();
    let source = MediaSourceStream::new(source, Default::default());
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|error| format!("unsupported file: {error}"))?;
    let mut format = probed.format;
    let stream = format
        .default_track()
        .ok_or("no audio in the file")?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&stream.codec_params, &DecoderOptions::default())
        .map_err(|error| format!("unsupported audio: {error}"))?;
    let mut resampler = Resampler::default();
    let mut announced = false;
    let jumping = || shared.jump.lock().is_ok_and(|jump| jump.is_some());
    loop {
        if shared.stop.load(Ordering::Relaxed) || jumping() {
            return Ok(());
        }
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            // The end of the file.
            Err(_) => return Ok(()),
        };
        if packet.track_id() != stream.id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else {
            continue;
        };
        let spec = *decoded.spec();
        let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buffer.copy_interleaved_ref(decoded);
        let channels = spec.channels.count().max(1);
        let stereo: Vec<f32> = buffer
            .samples()
            .chunks(channels)
            .flat_map(|frame| {
                let left = frame[0];
                let right = *frame.get(1).unwrap_or(&left);
                [left, right]
            })
            .collect();
        let ready = resampler.convert(&stereo, spec.rate);
        // Wait while plenty is already decoded.
        let mut idle_since: Option<Instant> = None;
        loop {
            let queued = shared.samples.lock().map_or(0, |samples| samples.len());
            if queued < AHEAD {
                break;
            }
            if shared.stop.load(Ordering::Relaxed) || jumping() {
                return Ok(());
            }
            if live && shared.idle.load(Ordering::Relaxed) {
                if idle_since.get_or_insert_with(Instant::now).elapsed() >= RADIO_IDLE {
                    return Ok(());
                }
            } else {
                idle_since = None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Ok(mut samples) = shared.samples.lock() {
            // The stream named a new song: it starts here.
            if let Some(next) = retitle() {
                let start = shared.played.load(Ordering::Relaxed) + samples.len() as u64;
                if let Ok(mut starts) = shared.starts.lock() {
                    starts.push_back((start, next));
                }
                announced = true;
            }
            if !announced {
                // The track starts after everything already waiting to be played.
                let start = shared.played.load(Ordering::Relaxed) + samples.len() as u64;
                if let Ok(mut starts) = shared.starts.lock() {
                    starts.push_back((start, track.clone()));
                }
                announced = true;
            }
            samples.extend(ready);
        }
    }
}

/// Linear resampling of stereo frames to 48 kHz, carrying its position across packets.
#[derive(Default)]
struct Resampler {
    position: f64,
    last: Option<[f32; 2]>,
}

impl Resampler {
    fn convert(&mut self, stereo: &[f32], rate: u32) -> Vec<f32> {
        if rate == RATE || rate == 0 {
            return stereo.to_vec();
        }
        let step = rate as f64 / RATE as f64;
        let frames: Vec<[f32; 2]> = self
            .last
            .into_iter()
            .chain(stereo.chunks(2).map(|frame| [frame[0], frame[1]]))
            .collect();
        let mut out = Vec::new();
        while self.position + 1. < frames.len() as f64 {
            let index = self.position as usize;
            let fraction = (self.position - index as f64) as f32;
            let (a, b) = (frames[index], frames[index + 1]);
            out.push(a[0] + (b[0] - a[0]) * fraction);
            out.push(a[1] + (b[1] - a[1]) * fraction);
            self.position += step;
        }
        // Keep the last frame for the next packet, and the position relative to it.
        self.position -= (frames.len() - 1) as f64;
        self.last = frames.last().copied();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_the_length_and_shape() {
        let mut resampler = Resampler::default();
        // One second of 44.1 kHz stereo, in two packets, becomes about one second at 48 kHz.
        let packet: Vec<f32> = (0..22_050).flat_map(|i| [i as f32, -(i as f32)]).collect();
        let mut out = resampler.convert(&packet, 44_100);
        out.extend(resampler.convert(&packet, 44_100));
        let frames = out.len() / 2;
        assert!((frames as i64 - 48_000).abs() < 4, "{frames} frames");
        // Left and right stay apart; values rise smoothly.
        assert!(out[0] >= 0. && out[1] <= 0.);
        assert!(out[200] > out[100]);
        // 48 kHz passes straight through.
        assert_eq!(
            Resampler::default().convert(&[0.5, -0.5], 48_000),
            [0.5, -0.5]
        );
    }

    fn track(name: &str) -> Track {
        Track {
            title: name.into(),
            artist: String::new(),
            part: format!("/library/parts/{name}"),
            duration: 200_000,
            ..Track::default()
        }
    }

    #[test]
    fn radio_titles_come_out_of_the_stream() {
        // Audio "abcd", a title block, then "efgh": the reader passes on only the audio.
        let title = b"StreamTitle='Boards of Canada - Dayvan Cowboy';";
        let blocks = title.len().div_ceil(16);
        let mut bytes = b"abcd".to_vec();
        bytes.push(blocks as u8);
        let mut block = title.to_vec();
        block.resize(blocks * 16, 0);
        bytes.extend(block);
        bytes.extend(b"efgh");
        bytes.push(0);
        let found: Arc<Mutex<Option<String>>> = Arc::default();
        let mut reader = Icy {
            inner: Cursor::new(bytes),
            interval: 4,
            until: 4,
            title: found.clone(),
        };
        let mut audio = Vec::new();
        reader.read_to_end(&mut audio).unwrap();
        assert_eq!(audio, b"abcdefgh");
        let heard = found.lock().unwrap().clone().unwrap();
        assert_eq!(heard, "Boards of Canada - Dayvan Cowboy");
        let song = song(&heard, "Groove Salad");
        assert_eq!(song.artist, "Boards of Canada");
        assert_eq!(song.title, "Dayvan Cowboy");
        assert_eq!(song.station, "Groove Salad");
        // A title with no artist, and an empty one.
        assert_eq!(super::song("Station ID", "Lush").title, "Station ID");
        assert_eq!(stream_title(b"StreamTitle='';\0\0"), None);
    }

    #[test]
    fn the_music_source_setting_reads_safely() {
        let read = |json: &str| {
            serde_json::from_str::<crate::model::Preferences>(&format!(
                "{{\"music_source\": {json}}}"
            ))
            .unwrap()
            .music_source
        };
        assert_eq!(read(r#"{"kind":"library"}"#), MusicSource::Library);
        assert_eq!(
            read(r#"{"kind":"playlist","key":"123","title":"Dinner"}"#),
            MusicSource::Playlist {
                key: "123".into(),
                title: "Dinner".into()
            }
        );
        assert_eq!(
            read(r#"{"kind":"radio","id":"lush"}"#),
            MusicSource::Radio { id: "lush".into() }
        );
        // Anything else plays the library.
        assert_eq!(
            read(r#"{"kind":"playlist","key":"../x","title":"x"}"#),
            MusicSource::Library
        );
        assert_eq!(
            read(r#"{"kind":"radio","id":"elsewhere"}"#),
            MusicSource::Library
        );
        assert_eq!(read(r#""spotify""#), MusicSource::Library);
        let saved = serde_json::to_string(&MusicSource::Radio { id: "lush".into() }).unwrap();
        assert_eq!(saved, r#"{"kind":"radio","id":"lush"}"#);
    }

    #[test]
    fn stations_go_round_the_list() {
        let first = STATIONS[0].0;
        let last = STATIONS[STATIONS.len() - 1].0;
        assert_eq!(next_station(last, true), first);
        assert_eq!(next_station(first, false), last);
        assert_eq!(next_station("gone", true), STATIONS[1].0);
        assert!(station("christmas").is_some());
        assert!(station("nope").is_none());
    }

    #[test]
    fn skip_and_back_pick_the_right_tracks() {
        let shared = Arc::new(Shared::default());
        let second = RATE as u64 * 2;
        // "a" played already; "b" plays (10 s in); "c" is decoded ahead.
        shared.starts.lock().unwrap().extend([
            (0, track("a")),
            (second * 100, track("b")),
            (second * 300, track("c")),
        ]);
        shared.played.store(second * 110, Ordering::Relaxed);
        let mut music = Music {
            shared: Some(shared.clone()),
            ..Default::default()
        };
        let now = music.now_playing().unwrap();
        assert_eq!(
            (now.title.as_str(), now.position, now.duration),
            ("b", 10, 200)
        );
        assert_eq!(music.history, [track("a")]);
        // Next: "c" goes on from its start (it was decoded ahead).
        music.skip();
        assert_eq!(shared.jump.lock().unwrap().take(), Some(vec![track("c")]));
        // Back, 10 s in: "b" again from the start, then "c".
        music.back();
        assert_eq!(
            shared.jump.lock().unwrap().take(),
            Some(vec![track("b"), track("c")])
        );
        // Back, just begun: the track before.
        shared.played.store(second * 101, Ordering::Relaxed);
        music.back();
        assert_eq!(
            shared.jump.lock().unwrap().take(),
            Some(vec![track("a"), track("b"), track("c")])
        );
    }

    #[test]
    fn music_stays_down_from_an_app_opening_until_lume_has_left_the_screen() {
        let start = Instant::now();
        let mut quiet = LaunchQuiet::default();
        assert!(!quiet.holds(true, start), "nothing opened: nothing held");
        quiet.opened(start);
        // The TV answered the launch; Lume is still in front for a moment.
        assert!(quiet.holds(true, start + Duration::from_millis(200)));
        // The app took the screen: the hold ends, and coming back is heard as usual.
        assert!(!quiet.holds(false, start + Duration::from_millis(600)));
        assert!(!quiet.holds(true, start + Duration::from_secs(60)));
        // An app that never takes the screen holds the music only so long.
        quiet.opened(start);
        assert!(quiet.holds(true, start + LAUNCH_QUIET - Duration::from_millis(1)));
        assert!(!quiet.holds(true, start + LAUNCH_QUIET));
        assert!(!quiet.holds(true, start + LAUNCH_QUIET + Duration::from_secs(1)));
    }

    #[test]
    fn the_player_fades_toward_its_target() {
        let shared = Arc::new(Shared::default());
        shared.samples.lock().unwrap().extend(vec![1.; 48_000 * 2]);
        shared.target.store(1f32.to_bits(), Ordering::Relaxed);
        let mut player = Player(shared.clone());
        let mut out = vec![0.; 4800];
        player.callback(&mut out);
        // A tenth of a second in: fading in, not yet full.
        assert!(out[0] < out[4799] && out[4799] < 1.);
        let mut rest = vec![0.; 96_000 - 4800];
        player.callback(&mut rest);
        assert_eq!(f32::from_bits(shared.gain.load(Ordering::Relaxed)), 1.);
        // Out of audio: silence, not noise.
        let mut more = vec![1.; 64];
        player.callback(&mut more);
        assert!(more.iter().all(|sample| *sample == 0.));
    }
}
