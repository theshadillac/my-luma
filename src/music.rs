//! Background music: shuffled tracks from the user's Plex music library, played while Lume is
//! on screen. A worker thread fetches and decodes; SDL's audio callback plays what it decoded,
//! fading in when Lume shows and out the moment it doesn't.
use crate::plex::Track;
use sdl2::audio::{AudioCallback, AudioDevice, AudioSpecDesired};
use std::{
    collections::VecDeque,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use symphonia::core::{
    audio::SampleBuffer, codecs::DecoderOptions, formats::FormatOptions, io::MediaSourceStream,
    meta::MetadataOptions, probe::Hint,
};

/// Everything plays at this rate, in stereo.
const RATE: u32 = 48_000;
/// How much decoded audio the worker keeps ready, in samples (both channels).
const AHEAD: usize = RATE as usize * 2 * 4;
/// A fade in or out takes this long.
const FADE_SECONDS: f32 = 0.6;
/// The largest track file fetched.
const FILE_LIMIT: u64 = 200 * 1024 * 1024;
/// After fading out, the stream is paused once it has been silent this long.
const PAUSE_AFTER: Duration = Duration::from_secs(2);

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

/// Owned by the main loop: opens the audio stream and the worker when music should play.
#[derive(Default)]
pub struct Music {
    device: Option<AudioDevice<Player>>,
    shared: Option<Arc<Shared>>,
    silent_since: Option<Instant>,
    /// Tracks heard, oldest first, for Back.
    history: Vec<Track>,
}

/// What plays now, for the screen.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    /// Seconds into the track, and its length (0 when unknown).
    pub position: u32,
    pub duration: u32,
}

impl Music {
    /// Called every frame. `on` is the setting, `audible` whether Lume is on screen now, and
    /// `level` the music level (0 to 1).
    pub fn sync(
        &mut self,
        sdl: &sdl2::Sdl,
        preferences: &Path,
        on: bool,
        audible: bool,
        level: f32,
    ) {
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
            let opened = sdl.audio().and_then(|audio| {
                audio.open_playback(
                    None,
                    &AudioSpecDesired {
                        freq: Some(RATE as i32),
                        channels: Some(2),
                        samples: Some(2048),
                    },
                    |_| Player(shared.clone()),
                )
            });
            match opened {
                Ok(device) => self.device = Some(device),
                Err(error) => {
                    eprintln!("Luma music: no audio output: {error}");
                    *shared.problem.lock().unwrap() = Some("No audio output".into());
                }
            }
            let worker = shared.clone();
            let directory = preferences.to_path_buf();
            std::thread::spawn(move || play(&worker, &directory));
            self.shared = Some(shared);
        }
        let (Some(shared), Some(device)) = (&self.shared, &self.device) else {
            return;
        };
        let target = if audible { level.clamp(0., 1.) } else { 0. };
        shared.target.store(target.to_bits(), Ordering::Relaxed);
        let gain = f32::from_bits(shared.gain.load(Ordering::Relaxed));
        if target > 0. {
            self.silent_since = None;
            device.resume();
        } else if gain <= 0. {
            // Faded out: pause the stream (the decoded audio waits) once it has been quiet a
            // moment, so nothing plays under the app the user opened.
            let since = *self.silent_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= PAUSE_AFTER {
                device.pause();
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

/// The worker: fetches random tracks from Plex and decodes them, one after another, keeping a
/// few seconds ready ahead of the player.
fn play(shared: &Shared, preferences: &Path) {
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
            match plex.random_tracks() {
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
                if let Err(error) = decode(shared, bytes, &track) {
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
        .map_err(|_| "The track couldn't be loaded")?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(FILE_LIMIT)
        .read_to_end(&mut bytes)
        .map_err(|_| "The track couldn't be loaded")?;
    Ok(bytes)
}

/// Decodes a track into the shared buffer as 48 kHz stereo, waiting while plenty is ready.
fn decode(shared: &Shared, bytes: Vec<u8>, track: &Track) -> Result<(), String> {
    let mut hint = Hint::new();
    if let Some(extension) = PathBuf::from(&track.part)
        .extension()
        .and_then(|extension| extension.to_str())
    {
        hint.with_extension(extension);
    }
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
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
        loop {
            let queued = shared.samples.lock().map_or(0, |samples| samples.len());
            if queued < AHEAD {
                break;
            }
            if shared.stop.load(Ordering::Relaxed) || jumping() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Ok(mut samples) = shared.samples.lock() {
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
        }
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
