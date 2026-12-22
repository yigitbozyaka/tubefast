use crate::cache::Store;
use crate::ytm;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureId, TextureOptions};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const WORKERS: usize = 4;
const MAX_QUEUED_JOBS: usize = 32;
const MAX_FAILED: usize = 128;
const BUDGET_BYTES: usize = 16 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 6 * 1024 * 1024;
const RETRY_AFTER: Duration = Duration::from_secs(20);
// ponytail: the 8 px size is the blur, stretched with linear filtering
const SIZES: [u32; 5] = [8, 64, 128, 256, 512];

type Sized = (String, u32);
type Job = (Sized, u64);
type Jobs = Arc<(Mutex<VecDeque<Job>>, Condvar)>;
type Decoded = Option<(ColorImage, Color32)>;
type Loaded = (Sized, Option<Decoded>);

#[derive(Clone, Copy)]
pub struct Picture {
    pub id: TextureId,
    pub tint: Color32,
}

enum Slot {
    Loading,
    Failed(Instant),
    Ready {
        texture: TextureHandle,
        tint: Color32,
        used: u64,
        bytes: usize,
    },
}

#[derive(Default)]
struct Cache {
    slots: HashMap<Sized, Slot>,
    frame: u64,
    bytes: usize,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Art {
    cache: RefCell<Cache>,
    jobs: Jobs,
    closed: Arc<AtomicBool>,
    loaded: Receiver<Loaded>,
    disk: Option<Arc<Store>>,
}

impl Art {
    pub fn new(wake: impl Fn() + Send + Sync + 'static, agent: ureq::Agent, disk: Option<Arc<Store>>) -> Self {
        Self::start(Some((Arc::new(wake), agent, disk)))
    }

    #[cfg(any(test, all(unix, not(target_os = "macos"))))]
    pub fn idle() -> Self {
        Self::start(None)
    }

    fn start(workers: Option<(Wake, ureq::Agent, Option<Arc<Store>>)>) -> Self {
        let jobs = Jobs::default();
        let closed = Arc::new(AtomicBool::new(false));
        let (sender, loaded) = mpsc::channel();
        let store = workers.as_ref().and_then(|(_, _, disk)| disk.clone());
        if let Some((wake, agent, disk)) = workers {
            if let Some(disk) = &disk {
                disk.prune_later();
            }
            for _ in 0..WORKERS {
                let (wake, agent, jobs, sender, closed) = (wake.clone(), agent.clone(), jobs.clone(), sender.clone(), closed.clone());
                let disk = disk.clone();
                std::thread::spawn(move || work(wake, agent, disk, jobs, sender, closed));
            }
        }
        Self {
            cache: RefCell::default(),
            jobs,
            closed,
            loaded,
            disk: store,
        }
    }

    #[cfg(feature = "capture")]
    pub fn loading(&self) -> bool {
        self.cache.borrow().slots.values().any(|slot| matches!(slot, Slot::Loading))
    }

    pub fn begin_frame(&self, ctx: &egui::Context) {
        let mut cache = self.cache.borrow_mut();
        cache.frame += 1;
        let frame = cache.frame;
        let mut failed_loaded = false;
        while let Ok((key, result)) = self.loaded.try_recv() {
            let Some(result) = result else {
                if matches!(cache.slots.get(&key), Some(Slot::Loading)) {
                    cache.slots.remove(&key);
                }
                continue;
            };
            let slot = match result {
                Some((image, tint)) => {
                    let bytes = image.width() * image.height() * 4;
                    cache.bytes += bytes;
                    Slot::Ready {
                        texture: ctx.load_texture(&key.0, image, TextureOptions::LINEAR),
                        tint,
                        used: frame,
                        bytes,
                    }
                }
                None => {
                    failed_loaded = true;
                    Slot::Failed(Instant::now())
                }
            };
            cache.slots.insert(key, slot);
        }
        if failed_loaded {
            prune_failed(&mut cache);
        }
        if cache.bytes > BUDGET_BYTES {
            let mut idle: Vec<(u64, usize, Sized)> = cache
                .slots
                .iter()
                .filter_map(|(key, slot)| match slot {
                    Slot::Ready { used, bytes, .. } if used + 1 < frame => Some((*used, *bytes, key.clone())),
                    _ => None,
                })
                .collect();
            idle.sort_unstable();
            for (_, bytes, key) in idle {
                if cache.bytes <= BUDGET_BYTES * 3 / 4 {
                    break;
                }
                cache.slots.remove(&key);
                cache.bytes -= bytes;
            }
        }
    }

    pub fn get(&self, ctx: &egui::Context, url: &str, points: f32) -> Option<Picture> {
        if url.is_empty() {
            return None;
        }
        let wanted = (points * ctx.pixels_per_point()).ceil() as u32;
        let px = SIZES.into_iter().find(|size| *size >= wanted).unwrap_or(SIZES[SIZES.len() - 1]);
        let key = (ytm::sized(url, px), px);
        let mut cache = self.cache.borrow_mut();
        let frame = cache.frame;
        match cache.slots.get_mut(&key) {
            Some(Slot::Ready { texture, tint, used, .. }) => {
                *used = frame;
                return Some(Picture {
                    id: texture.id(),
                    tint: *tint,
                });
            }
            Some(Slot::Loading) => return None,
            Some(Slot::Failed(at)) if at.elapsed() < RETRY_AFTER => return None,
            _ => {}
        }
        cache.slots.insert(key.clone(), Slot::Loading);
        let epoch = self.disk.as_ref().map_or(0, |disk| disk.epoch());
        let dropped = {
            let mut queue = self.jobs.0.lock().unwrap();
            let dropped = enqueue(&mut queue, (key, epoch));
            self.jobs.1.notify_one();
            dropped
        };
        if let Some((dropped, _)) = dropped
            && matches!(cache.slots.get(&dropped), Some(Slot::Loading))
        {
            cache.slots.remove(&dropped);
        }
        None
    }
}

fn enqueue(queue: &mut VecDeque<Job>, job: Job) -> Option<Job> {
    let dropped = (queue.len() >= MAX_QUEUED_JOBS).then(|| queue.pop_front()).flatten();
    queue.push_back(job);
    dropped
}

fn prune_failed(cache: &mut Cache) {
    let now = Instant::now();
    cache
        .slots
        .retain(|_, slot| !matches!(slot, Slot::Failed(at) if now.duration_since(*at) >= RETRY_AFTER));
    let mut failed: Vec<(Instant, Sized)> = cache
        .slots
        .iter()
        .filter_map(|(key, slot)| match slot {
            Slot::Failed(at) => Some((*at, key.clone())),
            _ => None,
        })
        .collect();
    if failed.len() > MAX_FAILED {
        failed.sort_unstable_by_key(|(at, _)| *at);
        let excess = failed.len() - MAX_FAILED;
        for (_, key) in failed.into_iter().take(excess) {
            cache.slots.remove(&key);
        }
    }
}

impl Drop for Art {
    fn drop(&mut self) {
        {
            let _queue = self.jobs.0.lock().unwrap();
            self.closed.store(true, Ordering::SeqCst);
        }
        self.jobs.1.notify_all();
    }
}

fn work(wake: Wake, agent: ureq::Agent, disk: Option<Arc<Store>>, jobs: Jobs, sender: Sender<Loaded>, closed: Arc<AtomicBool>) {
    loop {
        let (key, epoch) = {
            let mut queue = jobs.0.lock().unwrap();
            loop {
                if closed.load(Ordering::SeqCst) {
                    return;
                }
                match queue.pop_back() {
                    Some(job) => break job,
                    None => queue = jobs.1.wait(queue).unwrap(),
                }
            }
        };
        let result = serve(disk.as_ref(), &|url| download(&agent, url), &key, epoch);
        if sender.send((key, result)).is_err() {
            return;
        }
        wake();
    }
}

fn download(agent: &ureq::Agent, url: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    agent
        .get(url)
        .call()
        .ok()?
        .into_reader()
        .take(MAX_DOWNLOAD_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn from_disk(disk: &Store, url: &str) -> Option<image::DynamicImage> {
    let bytes = disk.read_art(url)?;
    let decoded = image::load_from_memory(&bytes).ok();
    if decoded.is_none() {
        disk.forget_art(url);
    }
    decoded
}

fn from_network(
    disk: Option<&Arc<Store>>,
    epoch: u64,
    download: &dyn Fn(&str) -> Option<Vec<u8>>,
    url: &str,
) -> Option<image::DynamicImage> {
    let bytes = download(url)?;
    let decoded = image::load_from_memory(&bytes).ok()?;
    if let Some(disk) = disk {
        disk.write_art(epoch, url, &bytes);
    }
    Some(decoded)
}

fn serve(disk: Option<&Arc<Store>>, download: &dyn Fn(&str) -> Option<Vec<u8>>, key: &Sized, epoch: u64) -> Option<Decoded> {
    if disk.is_some_and(|disk| disk.epoch() != epoch) {
        return None;
    }
    Some(load(disk, epoch, download, &key.0, key.1))
}

fn load(disk: Option<&Arc<Store>>, epoch: u64, download: &dyn Fn(&str) -> Option<Vec<u8>>, url: &str, px: u32) -> Decoded {
    let sharp = ytm::sharper(url, px);
    let candidates: Vec<&str> = sharp.as_deref().into_iter().chain([url]).collect();
    let stored = disk.and_then(|disk| candidates.iter().find_map(|candidate| from_disk(disk, candidate)));
    let decoded = stored.or_else(|| {
        candidates
            .iter()
            .find_map(|candidate| from_network(disk, epoch, download, candidate))
    })?;
    let side = decoded.width().min(decoded.height());
    let square = decoded.crop_imm((decoded.width() - side) / 2, (decoded.height() - side) / 2, side, side);
    let fitted = if side > px { square.thumbnail_exact(px, px) } else { square };
    let rgba = fitted.to_rgba8();
    let tint = dominant_vivid(&rgba);
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some((ColorImage::from_rgba_unmultiplied(size, &rgba), tint))
}

const HUE_BINS: usize = 24;
pub const NEUTRAL_TINT: Color32 = Color32::from_rgb(20, 21, 24);
const MIN_VIVID_SHARE: f32 = 0.004;

fn dominant_vivid(image: &image::RgbaImage) -> Color32 {
    let mut weight = [0f32; HUE_BINS];
    let mut sum = [[0f32; 3]; HUE_BINS];
    let step = (image.width() * image.height() / 4096).max(1) as usize;
    let mut count = 0f32;
    for pixel in image.pixels().step_by(step) {
        count += 1.0;
        if pixel[3] < 128 {
            continue;
        }
        let rgb = [pixel[0] as f32 / 255.0, pixel[1] as f32 / 255.0, pixel[2] as f32 / 255.0];
        let high = rgb[0].max(rgb[1]).max(rgb[2]);
        let low = rgb[0].min(rgb[1]).min(rgb[2]);
        let spread = high - low;
        let saturation = if high > 0.0 { spread / high } else { 0.0 };
        if high < 0.2 || saturation < 0.25 || (high > 0.9 && saturation < 0.35) {
            continue;
        }
        let hue = if high == rgb[0] {
            ((rgb[1] - rgb[2]) / spread).rem_euclid(6.0)
        } else if high == rgb[1] {
            (rgb[2] - rgb[0]) / spread + 2.0
        } else {
            (rgb[0] - rgb[1]) / spread + 4.0
        };
        let bin = ((hue / 6.0 * HUE_BINS as f32) as usize).min(HUE_BINS - 1);
        let strength = saturation * saturation * high;
        weight[bin] += strength;
        for (total, value) in sum[bin].iter_mut().zip(rgb) {
            *total += value * strength;
        }
    }
    let score = |bin: usize| weight[bin] + 0.5 * (weight[(bin + 1) % HUE_BINS] + weight[(bin + HUE_BINS - 1) % HUE_BINS]);
    let best = (0..HUE_BINS).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(0);
    if weight[best] / count.max(1.0) < MIN_VIVID_SHARE {
        return NEUTRAL_TINT;
    }
    let channel = |index: usize| (sum[best][index] / weight[best] * 255.0).round() as u8;
    Color32::from_rgb(channel(0), channel(1), channel(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artwork_queue_drops_oldest_when_full() {
        let job = |name: &str| ((name.to_owned(), 64), 0);
        let mut queue: VecDeque<Job> = (0..MAX_QUEUED_JOBS).map(|index| job(&index.to_string())).collect();

        let dropped = enqueue(&mut queue, job("new"));

        assert_eq!(dropped, Some(job("0")));
        assert_eq!(queue.len(), MAX_QUEUED_JOBS);
        assert_eq!(queue.pop_back(), Some(job("new")));
    }

    #[test]
    fn failed_art_entries_are_expired_and_capped() {
        let mut cache = Cache::default();
        for index in 0..=MAX_FAILED {
            cache.slots.insert((index.to_string(), 64), Slot::Failed(Instant::now()));
        }

        prune_failed(&mut cache);

        assert_eq!(cache.slots.len(), MAX_FAILED);

        let expired = Instant::now() - RETRY_AFTER - Duration::from_secs(1);
        cache.slots.insert(("expired".to_owned(), 64), Slot::Failed(expired));
        prune_failed(&mut cache);

        assert_eq!(cache.slots.len(), MAX_FAILED);
        assert!(!cache.slots.contains_key(&("expired".to_owned(), 64)));
    }

    fn image_of(pixels: &[([u8; 3], usize)]) -> image::RgbaImage {
        let all: Vec<[u8; 3]> = pixels
            .iter()
            .flat_map(|(color, count)| std::iter::repeat_n(*color, *count))
            .collect();
        image::RgbaImage::from_fn(all.len() as u32, 1, |x, _| {
            let color = all[x as usize];
            image::Rgba([color[0], color[1], color[2], 255])
        })
    }

    #[test]
    fn black_cover_with_gold_accent_gives_gold() {
        let tint = dominant_vivid(&image_of(&[([5, 5, 6], 800), ([230, 170, 40], 120), ([180, 190, 200], 80)]));

        assert!(tint.r() > 200 && tint.g() > 140 && tint.b() < 80);
    }

    #[test]
    fn covers_without_vivid_colour_give_a_dark_neutral() {
        for pixels in [[([4, 4, 4], 900)], [([245, 245, 245], 900)], [([128, 128, 128], 900)]] {
            assert_eq!(dominant_vivid(&image_of(&pixels)), NEUTRAL_TINT);
        }
    }

    #[test]
    fn saturated_cover_keeps_its_hue() {
        let tint = dominant_vivid(&image_of(&[([20, 60, 230], 500), ([250, 250, 250], 400)]));

        assert!(tint.b() > 200 && tint.r() < 60);
    }

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 40, 40, 255]))
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    fn disk(name: &str) -> Arc<Store> {
        let folder = std::env::temp_dir().join(format!("tubefast-art-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Store::in_folder_for_tests(&folder)
    }

    #[test]
    fn second_start_makes_no_requests_for_cached_art() {
        let disk = disk("warm");
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let download = |_: &str| {
            calls.fetch_add(1, Ordering::SeqCst);
            Some(png())
        };

        assert!(load(Some(&disk), disk.epoch(), &download, "https://example.com/a.png", 64).is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(load(Some(&disk), disk.epoch(), &download, "https://example.com/a.png", 64).is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn corrupt_disk_entry_is_deleted_and_fetched_once() {
        let disk = disk("corrupt");
        disk.write_art(disk.epoch(), "https://example.com/b.png", b"not an image");
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let download = |_: &str| {
            calls.fetch_add(1, Ordering::SeqCst);
            Some(png())
        };

        assert!(load(Some(&disk), disk.epoch(), &download, "https://example.com/b.png", 64).is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let healed = disk.read_art("https://example.com/b.png").unwrap();
        assert!(image::load_from_memory(&healed).is_ok());
    }

    #[test]
    fn a_cover_asked_for_before_sign_out_is_neither_fetched_nor_stored_after_it() {
        let disk = disk("signed-out");
        let asked = disk.epoch();
        let key = ("https://example.com/d.png".to_owned(), 64);
        disk.invalidate();
        disk.wipe();

        let served = serve(Some(&disk), &|_| panic!("an obsolete job reached the network"), &key, asked);

        assert!(served.is_none());
        assert_eq!(disk.art_bytes(), 0);
        assert!(serve(Some(&disk), &|_| Some(png()), &key, disk.epoch()).is_some_and(|art| art.is_some()));
    }

    #[test]
    fn undecodable_download_is_not_stored() {
        let disk = disk("junk");

        assert!(
            load(
                Some(&disk),
                disk.epoch(),
                &|_| Some(b"junk".to_vec()),
                "https://example.com/c.png",
                64
            )
            .is_none()
        );
        assert!(disk.read_art("https://example.com/c.png").is_none());
    }
}
