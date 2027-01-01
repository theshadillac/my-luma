use super::*;
use std::time::{Duration, Instant};

fn folder(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "luma-backdrop-{name}-{}-{:?}",
        std::process::id(),
        Instant::now()
    ));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn wallpaper(directory: &Path, name: &str, paint: impl Fn(u32, u32) -> [u8; 3]) -> PathBuf {
    let path = directory.join(name);
    RgbImage::from_fn(1920, 1080, |x, y| image::Rgb(paint(x, y)))
        .save_with_format(&path, image::ImageFormat::Jpeg)
        .unwrap();
    path
}

#[test]
fn a_flat_picture_stays_flat_to_its_edges() {
    let flat = RgbImage::from_pixel(40, 20, image::Rgb([90, 120, 200]));
    let soft = blur(&flat, RADIUS, PASSES);
    assert!(soft.pixels().all(|pixel| pixel.0 == [90, 120, 200]));
}

#[test]
fn a_sharp_edge_turns_into_a_gradual_one() {
    let edge = RgbImage::from_fn(40, 4, |x, _| {
        image::Rgb(if x < 20 { [0; 3] } else { [255; 3] })
    });
    let soft = blur(&edge, RADIUS, PASSES);
    let row: Vec<u8> = (0..40).map(|x| soft.get_pixel(x, 1)[0]).collect();
    assert_eq!(row[0], 0);
    assert_eq!(row[39], 255);
    assert!(row.windows(2).all(|pair| pair[0] <= pair[1]), "{row:?}");
    assert!(
        (20..235).contains(&row[18]) && (20..235).contains(&row[21]),
        "{row:?}"
    );
}

#[test]
fn the_soft_copy_is_small_blurred_and_made_once_per_picture() {
    let directory = folder("once");
    let cache = directory.join("backdrop");
    let source = wallpaper(&directory, "stripes.jpg", |x, _| {
        if (x / 16) % 2 == 0 { [250; 3] } else { [10; 3] }
    });
    let copy = make(&source, &cache).unwrap();
    let image = image::open(&copy).unwrap().into_rgb8();
    assert_eq!((image.width(), image.height()), (WIDTH, HEIGHT));
    // Stripes narrower than the blur come out close to their average (away from the edges,
    // which repeat the stripe they end on).
    let (low, high) = image
        .enumerate_pixels()
        .filter(|(x, y, _)| (10..WIDTH - 10).contains(x) && (10..HEIGHT - 10).contains(y))
        .fold((255, 0), |(low, high), (_, _, pixel)| {
            (low.min(pixel[0]), high.max(pixel[0]))
        });
    assert!(low >= 100 && high <= 160, "{low}..{high}");
    // The same file again: the copy made before, not a new one.
    let made = fs::metadata(&copy).unwrap().modified().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(make(&source, &cache).unwrap(), copy);
    assert_eq!(fs::metadata(&copy).unwrap().modified().unwrap(), made);
    // A different picture gets a copy of its own.
    let other = wallpaper(&directory, "flat.jpg", |_, _| [30, 60, 90]);
    assert_ne!(make(&other, &cache).unwrap(), copy);
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn only_the_newest_copies_are_kept() {
    let directory = folder("prune");
    let cache = directory.join("backdrop");
    fs::create_dir_all(&cache).unwrap();
    for index in 0..KEEP + 3 {
        fs::write(cache.join(format!("old{index:02}.png")), b"x").unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    fs::write(cache.join("left.part"), b"x").unwrap();
    fs::write(cache.join("notes.txt"), b"x").unwrap();
    let source = wallpaper(&directory, "flat.jpg", |_, _| [30, 60, 90]);
    let copy = make(&source, &cache).unwrap();
    let pngs: Vec<_> = fs::read_dir(&cache)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "png"))
        .collect();
    assert_eq!(pngs.len(), KEEP);
    assert!(pngs.contains(&copy));
    assert!(!cache.join("old00.png").exists(), "the oldest goes first");
    assert!(cache.join(format!("old{:02}.png", KEEP + 2)).exists());
    assert!(!cache.join("left.part").exists());
    assert!(
        cache.join("notes.txt").exists(),
        "other files are left alone"
    );
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn the_service_answers_off_the_ui_thread_and_does_not_retry_a_broken_file() {
    let directory = folder("service");
    let source = wallpaper(&directory, "flat.jpg", |_, _| [30, 60, 90]);
    let mut service = Service::new(directory.join("backdrop"));
    let source_text = source.to_string_lossy().into_owned();
    service.request(&source_text);
    service.request(&source_text);
    let deadline = Instant::now() + Duration::from_secs(5);
    let (answered, result) = loop {
        if let Some(reply) = service.poll() {
            break reply;
        }
        assert!(Instant::now() < deadline, "no soft copy");
        std::thread::sleep(Duration::from_millis(2));
    };
    assert_eq!(answered, source_text);
    assert!(result.unwrap().is_file());
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        service.poll().is_none(),
        "asked twice while pending, made once"
    );
    let broken = directory.join("broken.jpg");
    fs::write(&broken, b"not a picture").unwrap();
    let broken = broken.to_string_lossy().into_owned();
    service.request(&broken);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some((source, result)) = service.poll() {
            assert_eq!(source, broken);
            assert!(result.is_err());
            break;
        }
        assert!(Instant::now() < deadline, "no answer for the broken file");
        std::thread::sleep(Duration::from_millis(2));
    }
    service.request(&broken);
    std::thread::sleep(Duration::from_millis(50));
    assert!(service.poll().is_none(), "a broken file is not tried again");
    let _ = fs::remove_dir_all(&directory);
}
