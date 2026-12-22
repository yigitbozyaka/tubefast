use crate::ytm::Section;
use ring::digest;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FOLDER: &str = "cache";
const ART_FOLDER: &str = "art";
const HOME_FILE: &str = "home.json";
const ART_LIMIT_BYTES: u64 = 64 * 1024 * 1024;
const HOME_LIMIT_BYTES: u64 = 2 * 1024 * 1024;
const HOME_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const HOME_SCHEMA: u32 = 1;
const TOUCH_AFTER: Duration = Duration::from_secs(24 * 3600);
const STRAY_TEMP_AGE: Duration = Duration::from_secs(3600);
const TEMP_MARK: &str = ".tmp-";

#[derive(Serialize, Deserialize)]
struct HomeFile {
    schema: u32,
    saved_at: u64,
    sections: Vec<Section>,
}

pub struct Store {
    art: PathBuf,
    home: PathBuf,
    art_limit: u64,
    epoch: AtomicU64,
    art_bytes_stored: AtomicU64,
    temp_serial: AtomicU64,
    pruning: Mutex<()>,
    writing: Mutex<()>,
}

fn now_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

fn file_name(url: &str) -> String {
    let hash = digest::digest(&digest::SHA256, url.as_bytes());
    hash.as_ref()[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Store {
    pub fn open() -> Option<Arc<Self>> {
        Some(Arc::new(Self::in_folder(
            &eframe::storage_dir(crate::app_id())?.join(FOLDER),
            ART_LIMIT_BYTES,
        )))
    }

    fn in_folder(folder: &Path, art_limit: u64) -> Self {
        Self {
            art: folder.join(ART_FOLDER),
            home: folder.join(HOME_FILE),
            art_limit,
            epoch: AtomicU64::new(0),
            art_bytes_stored: AtomicU64::new(0),
            temp_serial: AtomicU64::new(0),
            pruning: Mutex::default(),
            writing: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub fn in_folder_for_tests(folder: &Path) -> Arc<Self> {
        Arc::new(Self::in_folder(folder, ART_LIMIT_BYTES))
    }

    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    fn art_path(&self, url: &str) -> PathBuf {
        self.art.join(file_name(url))
    }

    pub fn read_art(&self, url: &str) -> Option<Vec<u8>> {
        let path = self.art_path(url);
        let bytes = fs::read(&path).ok()?;
        touch_if_old(&path);
        Some(bytes)
    }

    pub fn forget_art(&self, url: &str) {
        let _ = fs::remove_file(self.art_path(url));
    }

    pub fn write_art(&self, epoch: u64, url: &str, bytes: &[u8]) {
        if bytes.is_empty() || bytes.len() as u64 > self.art_limit / 4 || self.epoch() != epoch {
            return;
        }
        if self.write_atomically(&self.art, &file_name(url), bytes).is_err() {
            return;
        }
        if self.epoch() != epoch {
            self.forget_art(url);
        }
        let written = bytes.len() as u64;
        if self.art_bytes_stored.fetch_add(written, Ordering::SeqCst) + written > self.art_limit {
            self.prune();
        }
    }

    fn write_atomically(&self, folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        fs::create_dir_all(folder)?;
        let serial = self.temp_serial.fetch_add(1, Ordering::SeqCst);
        let temp = folder.join(format!("{name}{TEMP_MARK}{}-{serial}", std::process::id()));
        let written = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, folder.join(name)));
        if written.is_err() {
            let _ = fs::remove_file(&temp);
        }
        written
    }

    pub fn prune_later(self: &Arc<Self>) {
        let store = self.clone();
        std::thread::spawn(move || store.prune());
    }

    fn prune(&self) {
        let _held = self.pruning.lock().unwrap_or_else(PoisonError::into_inner);
        let Ok(entries) = fs::read_dir(&self.art) else { return };
        self.art_bytes_stored.store(0, Ordering::SeqCst);
        let now = SystemTime::now();
        let mut files = Vec::new();
        let mut total = 0u64;
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let modified = meta.modified().unwrap_or(UNIX_EPOCH);
            if entry.file_name().to_string_lossy().contains(TEMP_MARK) {
                if now.duration_since(modified).is_ok_and(|age| age > STRAY_TEMP_AGE) {
                    let _ = fs::remove_file(entry.path());
                }
                continue;
            }
            total += meta.len();
            files.push((modified, meta.len(), entry.path()));
        }
        if total > self.art_limit {
            files.sort();
            for (_, size, path) in files {
                if total <= self.art_limit * 3 / 4 {
                    break;
                }
                if fs::remove_file(path).is_ok() {
                    total -= size;
                }
            }
        }
        self.art_bytes_stored.fetch_add(total, Ordering::SeqCst);
    }

    pub fn invalidate(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }

    pub fn wipe(&self) {
        let _held = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = fs::remove_dir_all(&self.art);
        let _ = fs::remove_file(&self.home);
        self.art_bytes_stored.store(0, Ordering::SeqCst);
    }

    pub fn read_home(&self) -> Option<Vec<Section>> {
        if fs::metadata(&self.home).ok()?.len() > HOME_LIMIT_BYTES {
            return None;
        }
        let file: HomeFile = serde_json::from_slice(&fs::read(&self.home).ok()?).ok()?;
        let age = now_seconds().saturating_sub(file.saved_at);
        let usable = file.schema == HOME_SCHEMA && age <= HOME_MAX_AGE.as_secs() && !file.sections.is_empty();
        if !usable {
            let _ = fs::remove_file(&self.home);
            return None;
        }
        Some(file.sections)
    }

    pub fn write_home(&self, epoch: u64, sections: Vec<Section>) {
        let _held = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        if sections.is_empty() || self.epoch() != epoch {
            return;
        }
        let file = HomeFile {
            schema: HOME_SCHEMA,
            saved_at: now_seconds(),
            sections,
        };
        let Ok(bytes) = serde_json::to_vec(&file) else { return };
        if bytes.len() as u64 > HOME_LIMIT_BYTES {
            return;
        }
        let (Some(folder), Some(name)) = (self.home.parent(), self.home.file_name()) else {
            return;
        };
        let _ = self.write_atomically(folder, &name.to_string_lossy(), &bytes);
    }

    #[cfg(test)]
    pub fn art_bytes(&self) -> u64 {
        fs::read_dir(&self.art)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| entry.metadata().ok())
                    .map(|meta| meta.len())
                    .sum()
            })
            .unwrap_or(0)
    }
}

fn touch_if_old(path: &Path) {
    let old = fs::metadata(path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|modified| SystemTime::now().duration_since(modified).is_ok_and(|age| age > TOUCH_AFTER));
    if old && let Ok(file) = fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ytm::{Item, Layout};

    fn store(name: &str, limit: u64) -> Arc<Store> {
        let folder = std::env::temp_dir().join(format!("tubefast-cache-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Arc::new(Store::in_folder(&folder, limit))
    }

    fn section(title: &str) -> Section {
        Section {
            title: title.to_owned(),
            layout: Layout::Cards,
            items: vec![Item {
                title: "song".to_owned(),
                ..Item::default()
            }],
            all: None,
            brief: None,
        }
    }

    #[test]
    fn art_round_trips_and_paths_are_hashed() {
        let store = store("round", ART_LIMIT_BYTES);
        store.write_art(store.epoch(), "https://x/a.jpg?w=64", b"bytes");

        assert_eq!(store.read_art("https://x/a.jpg?w=64").as_deref(), Some(&b"bytes"[..]));
        assert!(store.read_art("https://x/a.jpg?w=65").is_none());
        assert_eq!(file_name("a").len(), 32);
        assert_ne!(file_name("a"), file_name("b"));
    }

    #[test]
    fn concurrent_writers_never_leave_a_torn_file() {
        let store = store("race", ART_LIMIT_BYTES);
        let threads: Vec<_> = (0..8u8)
            .map(|id| {
                let store = store.clone();
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        store.write_art(store.epoch(), "same", &vec![id; 4096]);
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }

        let bytes = store.read_art("same").unwrap();
        assert_eq!(bytes.len(), 4096);
        assert!(bytes.iter().all(|byte| *byte == bytes[0]));
        let leftovers = fs::read_dir(&store.art).unwrap().flatten().count();
        assert_eq!(leftovers, 1);
    }

    #[test]
    fn pruning_drops_the_oldest_files_over_the_quota() {
        let store = store("quota", 4000);
        for index in 0..6 {
            let url = format!("u{index}");
            store.write_art(store.epoch(), &url, &[1u8; 900]);
            let old = SystemTime::now() - Duration::from_secs(1000 - index * 100);
            let file = fs::OpenOptions::new().write(true).open(store.art_path(&url)).unwrap();
            file.set_modified(old).unwrap();
        }

        store.prune();

        assert!(store.art_bytes() <= 4000);
        assert!(store.read_art("u5").is_some());
        assert!(store.read_art("u0").is_none());
    }

    #[test]
    fn writing_past_the_quota_prunes_without_waiting_for_a_restart() {
        let store = store("cap", 4000);
        for index in 0..12 {
            store.write_art(store.epoch(), &format!("u{index}"), &[1u8; 900]);
            assert!(store.art_bytes() <= 4000);
        }
    }

    #[test]
    fn a_home_write_waiting_for_the_disk_gives_up_once_the_account_is_left() {
        let store = store("late-home", ART_LIMIT_BYTES);
        let epoch = store.epoch();
        let held = store.writing.lock().unwrap();
        let writer = {
            let store = store.clone();
            std::thread::spawn(move || store.write_home(epoch, vec![section("Late")]))
        };
        std::thread::sleep(Duration::from_millis(50));
        store.invalidate();
        drop(held);
        writer.join().unwrap();

        assert!(store.read_home().is_none());
    }

    #[test]
    fn read_only_folder_is_tolerated() {
        let store = store("readonly", ART_LIMIT_BYTES);
        let blocker = store.art.parent().unwrap().to_path_buf();
        fs::create_dir_all(blocker.parent().unwrap()).unwrap();
        fs::write(&blocker, b"a file where the folder should be").unwrap();

        store.write_art(store.epoch(), "x", b"data");
        store.write_home(store.epoch(), vec![section("Quick picks")]);

        assert!(store.read_art("x").is_none());
        assert!(store.read_home().is_none());
        store.prune();
        store.invalidate();
        store.wipe();
        let _ = fs::remove_file(&blocker);
    }

    #[test]
    fn home_round_trips_and_expires() {
        let store = store("home", ART_LIMIT_BYTES);
        store.write_home(store.epoch(), vec![section("Quick picks")]);

        let read = store.read_home().unwrap();
        assert_eq!(read[0].title, "Quick picks");

        let old = HomeFile {
            schema: HOME_SCHEMA,
            saved_at: now_seconds() - HOME_MAX_AGE.as_secs() - 10,
            sections: vec![section("Old")],
        };
        fs::write(&store.home, serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(store.read_home().is_none());
        assert!(!store.home.exists());

        let future = HomeFile {
            schema: HOME_SCHEMA + 1,
            saved_at: now_seconds(),
            sections: vec![section("New")],
        };
        fs::write(&store.home, serde_json::to_vec(&future).unwrap()).unwrap();
        assert!(store.read_home().is_none());
    }

    #[test]
    fn clearing_drops_everything_and_late_writes() {
        let store = store("clear", ART_LIMIT_BYTES);
        let before = store.epoch();
        store.write_art(before, "x", b"data");
        store.write_home(before, vec![section("Quick picks")]);

        store.invalidate();
        store.wipe();
        store.write_art(before, "y", b"late");
        store.write_home(before, vec![section("Late")]);

        assert!(store.read_art("x").is_none() && store.read_art("y").is_none());
        assert!(store.read_home().is_none());
    }
}
