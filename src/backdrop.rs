//! The soft copy of the wallpaper behind Settings and the app drawer (fork, 1.31.0).
//!
//! A small, blurred copy of each wallpaper is made once, on a short-lived thread, and kept in
//! a folder of its own beside the settings. The renderer draws it stretched over the screen;
//! its linear filtering smooths the blur the rest of the way, so drawing it costs no more than
//! the wallpaper itself.

use image::RgbImage;
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::UNIX_EPOCH,
};

/// The soft copy's size: a tenth of the screen in each direction.
pub const WIDTH: u32 = 192;
pub const HEIGHT: u32 = 108;
/// Three box passes of this radius (at the copy's size) come close to a Gaussian blur of
/// about 30 screen pixels.
const RADIUS: usize = 3;
const PASSES: usize = 3;
/// Soft copies kept: day and night pictures and a rotating collection each get one.
const KEEP: usize = 12;

type Reply = (String, Result<PathBuf, String>);

pub struct Service {
    directory: PathBuf,
    /// The wallpaper whose copy is being made, and the last one that could not be read (not
    /// asked for again, so a broken file doesn't start a thread each frame).
    pending: Option<String>,
    failed: Option<String>,
    sender: mpsc::Sender<Reply>,
    receiver: mpsc::Receiver<Reply>,
}

impl Service {
    pub fn new(directory: PathBuf) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            directory,
            pending: None,
            failed: None,
            sender,
            receiver,
        }
    }

    /// Asks for the soft copy of the wallpaper at `source`, unless it is already being made
    /// or could not be read; answered through `poll`.
    pub fn request(&mut self, source: &str) {
        if self.pending.as_deref() == Some(source) || self.failed.as_deref() == Some(source) {
            return;
        }
        self.pending = Some(source.to_owned());
        let (source, directory, sender) = (
            source.to_owned(),
            self.directory.clone(),
            self.sender.clone(),
        );
        let spawned = thread::Builder::new()
            .name("luma-backdrop".into())
            .spawn(move || {
                let result = make(Path::new(&source), &directory);
                let _ = sender.send((source, result));
            });
        if let Err(error) = spawned {
            let source = self.pending.take().unwrap_or_default();
            let _ = self
                .sender
                .send((source, Err(format!("could not start: {error}"))));
        }
    }

    /// A finished copy: the wallpaper it was asked for, and the copy's path or what went wrong.
    pub fn poll(&mut self) -> Option<Reply> {
        let (source, result) = self.receiver.try_recv().ok()?;
        if self.pending.as_deref() == Some(source.as_str()) {
            self.pending = None;
        }
        if result.is_err() {
            self.failed = Some(source.clone());
        }
        Some((source, result))
    }
}

/// The soft copy of `source` in `directory`: made now, or the one made before for the same
/// file (named by its path, size and modification time).
pub fn make(source: &Path, directory: &Path) -> Result<PathBuf, String> {
    let metadata = fs::metadata(source).map_err(|error| format!("{error}"))?;
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|age| age.as_nanos())
        .hash(&mut hasher);
    let target = directory.join(format!("{:016x}.png", hasher.finish()));
    if target.is_file() {
        return Ok(target);
    }
    let image = image::ImageReader::open(source)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| format!("{error}"))?
        .decode()
        .map_err(|error| format!("{error}"))?;
    // The middle of the picture at the screen's shape, averaged down area by area (a filtered
    // resize this far down lets fine detail fold into stripes the blur can't remove).
    let (width, height) = (image.width(), image.height());
    let crop_width = width.min(height * WIDTH / HEIGHT).max(1);
    let crop_height = height.min(width * HEIGHT / WIDTH).max(1);
    let small = image
        .crop_imm(
            (width - crop_width) / 2,
            (height - crop_height) / 2,
            crop_width,
            crop_height,
        )
        .thumbnail_exact(WIDTH, HEIGHT)
        .into_rgb8();
    let soft = blur(&small, RADIUS, PASSES);
    fs::create_dir_all(directory).map_err(|error| format!("{error}"))?;
    let partial = target.with_extension("part");
    soft.save_with_format(&partial, image::ImageFormat::Png)
        .map_err(|error| format!("{error}"))?;
    fs::rename(&partial, &target).map_err(|error| format!("{error}"))?;
    prune(directory, &target);
    Ok(target)
}

/// Box blur, `passes` times, rows then columns; pixels past an edge repeat the edge, so the
/// copy keeps its brightness to the borders.
pub fn blur(image: &RgbImage, radius: usize, passes: usize) -> RgbImage {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let mut pixels: Vec<[f32; 3]> = image
        .pixels()
        .map(|pixel| [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32])
        .collect();
    let mut line = Vec::new();
    let mut run = |pixels: &mut Vec<[f32; 3]>,
                   count: usize,
                   length: usize,
                   at: &dyn Fn(usize, usize) -> usize| {
        for index in 0..count {
            line.clear();
            line.extend((0..length).map(|step| pixels[at(index, step)]));
            let window = (2 * radius + 1) as f32;
            for step in 0..length {
                let mut sum = [0f32; 3];
                for offset in 0..=2 * radius {
                    let sample = (step + offset).saturating_sub(radius).min(length - 1);
                    for channel in 0..3 {
                        sum[channel] += line[sample][channel];
                    }
                }
                pixels[at(index, step)] = sum.map(|value| value / window);
            }
        }
    };
    for _ in 0..passes {
        run(&mut pixels, height, width, &|row, column| {
            row * width + column
        });
        run(&mut pixels, width, height, &|column, row| {
            row * width + column
        });
    }
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let pixel = pixels[y as usize * width + x as usize];
        image::Rgb(pixel.map(|value| value.round().clamp(0., 255.) as u8))
    })
}

/// Keeps the newest soft copies (and `current`), removing older ones and leftovers of a copy
/// that was never finished. Only this folder's own `.png` and `.part` files are touched.
fn prune(directory: &Path, current: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut copies: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("part") if path.with_extension("png") != current => {
                let _ = fs::remove_file(&path);
            }
            Some("png") if path != current => {
                let modified = entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .unwrap_or(UNIX_EPOCH);
                copies.push((modified, path));
            }
            _ => {}
        }
    }
    copies.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in copies.into_iter().skip(KEEP - 1) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
#[path = "backdrop-tests.rs"]
mod tests;
