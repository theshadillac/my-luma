//! Pictures Lume downloads and keeps (Spotlight posters, backdrops and service logos, Discover
//! previews). Each is written under a temporary name and renamed once complete, so a crash or
//! power cut never leaves half a picture under the real name; one that still fails to decode is
//! deleted by the renderer so the next refresh fetches it again.

use std::{
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

/// The folders (by name, inside Lume's data folder) that hold only downloaded pictures.
const FOLDERS: [&str; 5] = [
    "spotlight",
    "watchlist",
    "spotlight-logos",
    "spotlight-art",
    "discover",
];

/// Writes `bytes` to `path` whole: a temporary file in the same folder, then a rename.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Unique per writer: service logos can be fetched by several threads at once.
    let temporary = path.with_file_name(format!(
        ".{name}.{}-{}.part",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let result = std::fs::write(&temporary, bytes).and_then(|()| std::fs::rename(&temporary, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

/// Whether `path` is a downloaded picture Lume can fetch again (never a wallpaper or icon).
pub fn refetchable(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .and_then(|folder| folder.to_str())
        .is_some_and(|folder| FOLDERS.contains(&folder))
        && path
            .extension()
            .is_some_and(|extension| extension == "jpg" || extension == "png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_written_whole_and_only_downloads_count_as_refetchable() {
        let folder = std::env::temp_dir()
            .join(format!("lume-picture-cache-{}", std::process::id()))
            .join("spotlight");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("123.jpg");
        write(&file, b"first").unwrap();
        write(&file, b"second").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"second");
        let names: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(names, ["123.jpg"], "no temporary files left behind");
        assert!(refetchable(&file));
        assert!(refetchable(Path::new("/data/spotlight-logos/netflix.png")));
        assert!(refetchable(Path::new("/data/discover/abc.jpg")));
        assert!(!refetchable(Path::new("/data/wallpapers/abc.jpg")));
        assert!(!refetchable(Path::new("/data/spotlight-offers-4.json")));
        assert!(!refetchable(Path::new("/data/spotlight/notes.txt")));
        std::fs::remove_dir_all(folder.parent().unwrap()).unwrap();
    }
}
