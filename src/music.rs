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
        atomic::{AtomicBool, AtomicU32, Ordering},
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
    /// The track playing, for the screen.
    playing: Mutex<Option<Track>>,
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
                *sample = samples.pop_front().unwrap_or(0.) * level;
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

    /// The track playing, if any.
    pub fn playing(&self) -> Option<Track> {
        self.shared
            .as_ref()
            .and_then(|shared| shared.playing.lock().ok()?.clone())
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
    loop {
        if shared.stop.load(Ordering::Relaxed) {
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
            if shared.stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if !announced {
            *shared.playing.lock().unwrap() = Some(track.clone());
            announced = true;
        }
        if let Ok(mut samples) = shared.samples.lock() {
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
