use crate::app::{Action, Repeat, Saved};
use crate::player::Player;
use crate::ytm::{Client, Item};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const RESTART_AFTER_MS: u64 = 3000;
const PLAYED_KEPT: usize = 50;
const RADIO_MARGIN: usize = 2;
const SLEEP_FADE: Duration = Duration::from_secs(5);
const MINUTE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sleep {
    Off,
    After(Instant),
    EndOfSong,
    Fading(Instant),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SleepChoice {
    Minutes(u64),
    EndOfSong,
    Off,
}

impl Sleep {
    pub fn minutes_left(self, now: Instant) -> Option<u64> {
        match self {
            Sleep::After(at) => Some(at.saturating_duration_since(now).as_secs().div_ceil(60).max(1)),
            Sleep::Fading(_) => Some(1),
            _ => None,
        }
    }

    pub fn next_label_change(self, now: Instant) -> Option<Duration> {
        match self {
            Sleep::After(at) => {
                let left = at.saturating_duration_since(now);
                let into_minute = Duration::from_secs(left.as_secs() % 60) + Duration::from_nanos(u64::from(left.subsec_nanos()));
                Some(if into_minute.is_zero() { MINUTE } else { into_minute } + Duration::from_millis(50))
            }
            _ => None,
        }
    }

    fn due(self) -> Option<Instant> {
        match self {
            Sleep::After(at) | Sleep::Fading(at) => Some(at),
            _ => None,
        }
    }
}

pub enum Signal {
    Changed,
    Pressed(Box<Action>),
    Radio(String, Vec<Item>),
}

#[cfg(all(unix, not(target_os = "macos")))]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    queue: Vec<Item>,
    #[serde(default)]
    unshuffled: Vec<Item>,
    current: Option<usize>,
    position_ms: u64,
    shuffle: bool,
    repeat: Repeat,
    volume: f32,
}

#[cfg(all(unix, not(target_os = "macos")))]
impl Snapshot {
    #[cfg(test)]
    pub fn for_test(queue: Vec<Item>, current: Option<usize>, position_ms: u64) -> Self {
        Self {
            queue,
            unshuffled: Vec::new(),
            current,
            position_ms,
            shuffle: false,
            repeat: Repeat::Off,
            volume: 0.5,
        }
    }

    pub fn apply_to(self, saved: &mut Saved) {
        saved.current = self.current.filter(|current| *current < self.queue.len());
        saved.queue = self.queue;
        saved.unshuffled = self.unshuffled;
        saved.position_ms = self.position_ms;
        saved.shuffle = self.shuffle;
        saved.repeat = self.repeat;
        saved.volume = self.volume;
    }
}

pub type Replaced = (Vec<Item>, Option<usize>, u64, Vec<Item>);

pub struct Playback {
    pub player: Player,
    queue: Vec<Item>,
    unshuffled: Vec<Item>,
    current: Option<usize>,
    repeat: Repeat,
    shuffle: bool,
    resume_at: Option<u64>,
    curated: bool,
    radio_seed: String,
    started: Vec<Item>,
    problem: Option<String>,
    unavailable: HashSet<String>,
    backwards: bool,
    unshuffled_at: Option<usize>,
    version: u64,
    sleep: Sleep,
    awaiting_radio: bool,
    radio: fn(&Client, &str) -> Option<Vec<Item>>,
    yt: Arc<Client>,
    signals: Sender<Signal>,
}

fn youtube_radio(yt: &Client, seed: &str) -> Option<Vec<Item>> {
    yt.radio(seed).ok()
}

pub fn run(playback: Playback, signals: Receiver<Signal>) -> Arc<Mutex<Playback>> {
    let shared = Arc::new(Mutex::new(playback));
    let worker = shared.clone();
    std::thread::spawn(move || {
        loop {
            let due = worker.lock().unwrap().sleep.due();
            let received = match due {
                Some(at) => signals.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => signals.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let mut playback = worker.lock().unwrap();
            match received {
                Ok(Signal::Changed) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Signal::Pressed(action)) => playback.press(*action),
                Ok(Signal::Radio(seed, items)) => playback.add_radio(&seed, items),
                Err(RecvTimeoutError::Disconnected) => break,
            }
            playback.tick_sleep(Instant::now());
            playback.follow_player();
            drop(playback);
            crate::wake::wake();
        }
    });
    shared
}

impl Playback {
    pub fn new(player: Player, yt: Arc<Client>, signals: Sender<Signal>, saved: &Saved) -> Self {
        player.set_even_volume(saved.normalize_volume);
        Self {
            player,
            queue: saved.queue.clone(),
            unshuffled: if saved.shuffle { saved.unshuffled.clone() } else { Vec::new() },
            current: saved.current,
            repeat: saved.repeat,
            shuffle: saved.shuffle,
            resume_at: saved.current.map(|_| saved.position_ms),
            curated: !saved.queue.is_empty(),
            radio_seed: String::new(),
            started: Vec::new(),
            problem: None,
            unavailable: HashSet::new(),
            backwards: false,
            unshuffled_at: None,
            version: 0,
            sleep: Sleep::Off,
            awaiting_radio: false,
            radio: youtube_radio,
            yt,
            signals,
        }
    }

    pub fn sleep(&self) -> Sleep {
        self.sleep
    }

    pub fn set_sleep(&mut self, choice: SleepChoice) {
        self.settle();
        self.stop_fade();
        self.sleep = match choice {
            SleepChoice::Minutes(minutes) => Sleep::After(Instant::now() + MINUTE * minutes as u32),
            SleepChoice::EndOfSong => Sleep::EndOfSong,
            SleepChoice::Off => Sleep::Off,
        };
        self.preload_next();
        let _ = self.signals.send(Signal::Changed);
    }

    fn tick_sleep(&mut self, now: Instant) {
        match self.sleep {
            Sleep::After(at) if at <= now => {
                self.settle();
                if self.playing() {
                    self.player.fade_out(SLEEP_FADE);
                    self.sleep = Sleep::Fading(now + SLEEP_FADE);
                } else {
                    self.sleep = Sleep::Off;
                }
                self.preload_next();
            }
            Sleep::Fading(at) if at <= now => self.finish_sleep(),
            _ => {}
        }
    }

    fn finish_sleep(&mut self) {
        self.sleep = Sleep::Off;
        self.player.set_paused(true);
        self.player.restore_level();
        self.preload_next();
    }

    fn stop_fade(&mut self) {
        if matches!(self.sleep, Sleep::Fading(_)) {
            self.sleep = Sleep::Off;
            self.player.restore_level();
            self.preload_next();
        }
    }

    pub fn jump(&mut self, index: usize) {
        self.settle();
        self.stop_fade();
        self.play_index(index);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            queue: self.queue.clone(),
            unshuffled: self.unshuffled.clone(),
            current: self.current,
            position_ms: self.position_ms(),
            shuffle: self.shuffle,
            repeat: self.repeat,
            volume: self.player.volume(),
        }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn queue(&self) -> &[Item] {
        &self.queue
    }

    pub fn unshuffled(&self) -> &[Item] {
        &self.unshuffled
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn position_ms(&self) -> u64 {
        self.resume_at.unwrap_or_else(|| self.player.position_ms())
    }

    pub fn take_started(&mut self) -> Vec<Item> {
        std::mem::take(&mut self.started)
    }

    pub fn take_problem(&mut self) -> Option<String> {
        self.problem.take()
    }

    fn changed(&mut self) {
        self.version += 1;
    }

    fn edited(&mut self) {
        self.changed();
        self.preload_next();
    }

    fn playing(&self) -> bool {
        self.current.is_some() && !self.player.paused()
    }

    fn adopt(&mut self, index: usize) {
        if self.repeat != Repeat::One {
            self.commit_track(index);
        }
    }

    fn reconcile(&mut self) {
        if let Some(index) = self.player.take_committed() {
            self.adopt(index);
            self.preload_next();
        }
    }

    fn settle(&mut self) {
        self.awaiting_radio = false;
        self.withdraw_candidate();
    }

    fn withdraw_candidate(&mut self) {
        if let Some(index) = self.player.withdraw_next() {
            self.adopt(index);
        }
    }

    fn follow_player(&mut self) {
        self.player.service();
        let error = self.player.take_error();
        self.reconcile();
        if let Some(error) = error {
            let backwards = self.backwards;
            let next = if error.unavailable {
                self.current.and_then(|current| {
                    let video_id = self.queue[current].video_id.clone();
                    self.started.retain(|item| item.video_id != video_id);
                    self.unavailable.insert(video_id);
                    next_available(&self.queue, current, self.repeat, &self.unavailable, backwards)
                })
            } else {
                None
            };
            if let Some(next) = next {
                let held = self.player.wants_pause();
                self.play_index(next);
                if held {
                    self.player.set_paused(true);
                }
                self.backwards = backwards;
            } else {
                self.player.set_paused(true);
            }
            self.problem = Some(with_retry_hint(&error.message));
        } else if !self.player.loading() && !self.player.failed() {
            self.unavailable.clear();
        }
        let ended = self.player.take_ended();
        self.reconcile();
        if ended {
            if self.sleep == Sleep::EndOfSong {
                match self.successor() {
                    Some(next) => self.play_index(next),
                    None => self.player.seek(0),
                }
                self.finish_sleep();
            } else if matches!(self.sleep, Sleep::Fading(_)) {
                self.player.seek(0);
                self.finish_sleep();
            } else if self.repeat == Repeat::One {
                self.player.seek(0);
            } else {
                self.next(true);
            }
        }
    }

    pub fn press(&mut self, action: Action) {
        self.reconcile();
        let skipping = matches!(action, Action::Next | Action::Previous);
        if skipping {
            self.settle();
        }
        if !matches!(action, Action::Volume(_)) {
            self.stop_fade();
        }
        if matches!(action, Action::Toggle | Action::Pause(_) | Action::Seek(_)) {
            self.awaiting_radio = false;
        }
        if matches!(action, Action::Toggle | Action::Next | Action::Previous | Action::Pause(false)) {
            self.unavailable.clear();
        }
        match action {
            Action::Toggle => self.toggle(),
            Action::Pause(paused) => {
                if paused == self.playing() {
                    self.toggle();
                }
            }
            Action::Next => self.next(false),
            Action::Previous => self.previous(),
            Action::Seek(ms) => self.player.seek(ms),
            Action::Volume(volume) => self.player.set_volume(volume.clamp(0.0, 1.0)),
            _ => {}
        }
        if skipping {
            self.preload_next();
        }
    }

    pub fn play(&mut self, items: Vec<Item>, index: usize) -> Option<Replaced> {
        self.settle();
        self.stop_fade();
        self.unavailable.clear();
        let mut at = selected_song(&items, index);
        let songs: Vec<Item> = items.into_iter().filter(Item::is_song).collect();
        let before = std::mem::replace(&mut self.queue, songs);
        let before_unshuffled = std::mem::take(&mut self.unshuffled);
        let upcoming = self.current.map_or(0, |current| current + 1);
        let mut replaced = None;
        if self.curated && upcoming < before.len() && !same_songs(&before, &self.queue) {
            replaced = Some((before, self.current, self.position_ms(), before_unshuffled));
        }
        self.curated = self.queue.len() > 1;
        let mut unshuffled_at = None;
        if self.shuffle && !self.queue.is_empty() {
            self.unshuffled = self.queue.clone();
            unshuffled_at = Some(at);
            self.queue.swap(0, at);
            at = 0;
            shuffle(&mut self.queue[1..]);
        }
        self.radio_seed.clear();
        self.changed();
        self.play_index(at);
        self.unshuffled_at = unshuffled_at;
        replaced
    }

    pub fn play_index(&mut self, index: usize) {
        self.awaiting_radio = false;
        if let Some(item) = self.commit_track(index) {
            self.player.load(&item.video_id);
        }
        self.preload_next();
    }

    fn commit_track(&mut self, index: usize) -> Option<Item> {
        if index >= self.queue.len() {
            return None;
        }
        let going_back = self.current.is_some_and(|current| index < current);
        let played = if self.repeat == Repeat::All || going_back {
            0
        } else {
            index.saturating_sub(PLAYED_KEPT)
        };
        self.queue.drain(..played);
        let index = index - played;
        let item = self.queue[index].clone();
        self.resume_at = None;
        self.backwards = false;
        self.unshuffled_at = None;
        self.current = Some(index);
        self.changed();
        if index + RADIO_MARGIN >= self.queue.len() && self.radio_seed != item.video_id {
            self.radio_seed = item.video_id.clone();
            let (yt, signals, seed, radio) = (self.yt.clone(), self.signals.clone(), item.video_id.clone(), self.radio);
            std::thread::spawn(move || {
                if let Some(items) = radio(&yt, &seed) {
                    let _ = signals.send(Signal::Radio(seed, items));
                }
            });
        }
        self.started.push(item.clone());
        Some(item)
    }

    fn add_radio(&mut self, seed: &str, items: Vec<Item>) {
        if seed != self.radio_seed {
            return;
        }
        let ran_out = std::mem::take(&mut self.awaiting_radio);
        self.withdraw_candidate();
        for item in items {
            if !self.queue.iter().any(|queued| queued.video_id == item.video_id) {
                if !self.unshuffled.is_empty() {
                    self.unshuffled.push(item.clone());
                }
                self.queue.push(item);
            }
        }
        self.edited();
        if ran_out && let Some(next) = self.successor() {
            self.play_index(next);
        }
    }

    fn successor(&self) -> Option<usize> {
        let current = self.current?;
        if current + 1 < self.queue.len() {
            Some(current + 1)
        } else {
            (self.repeat == Repeat::All && self.queue.len() > 1).then_some(0)
        }
    }

    fn next(&mut self, automatic: bool) {
        let Some(current) = self.current else { return };
        if current + 1 < self.queue.len() {
            self.play_index(current + 1);
        } else if self.repeat == Repeat::All {
            self.play_index(0);
        } else if automatic {
            self.player.seek(0);
            self.player.set_paused(true);
            self.awaiting_radio = true;
        }
    }

    fn previous(&mut self) {
        match self.current {
            Some(current) if current > 0 && self.player.position_ms() < RESTART_AFTER_MS => {
                self.play_index(current - 1);
                self.backwards = true;
            }
            Some(_) => self.player.seek(0),
            None => {}
        }
    }

    fn toggle(&mut self) {
        let plan = toggle_plan(self.current.is_some(), self.resume_at, self.player.loading(), self.player.failed());
        match (plan, self.current) {
            (Toggle::Retry, Some(current)) => {
                let position = self.player.position_ms();
                self.play_index(current);
                self.player.seek(position);
            }
            (Toggle::Resume(position), Some(current)) => {
                self.play_index(current);
                self.player.seek(position);
            }
            (Toggle::Flip, _) => self.player.set_paused(!self.player.paused()),
            _ => {}
        }
    }

    pub fn play_next(&mut self, item: Item) {
        self.settle();
        let at = self.current.map_or(0, |current| current + 1).min(self.queue.len());
        self.curated = true;
        if !self.unshuffled.is_empty() {
            let playing = self.current.and_then(|current| self.queue.get(current));
            let after = playing
                .and_then(|playing| self.unshuffled.iter().position(|song| song.video_id == playing.video_id))
                .map_or(self.unshuffled.len(), |position| position + 1);
            self.unshuffled.insert(after, item.clone());
        }
        self.queue.insert(at, item);
        self.edited();
        if self.current.is_none() {
            self.play_index(0);
        }
    }

    pub fn enqueue(&mut self, item: Item) {
        self.settle();
        self.curated = true;
        if !self.unshuffled.is_empty() {
            self.unshuffled.push(item.clone());
        }
        self.queue.push(item);
        self.edited();
        if self.current.is_none() {
            self.play_index(0);
        }
    }

    pub fn remove(&mut self, index: usize) {
        self.settle();
        if index < self.queue.len() && self.current != Some(index) {
            let removed = self.queue.remove(index);
            if let Some(at) = self.unshuffled.iter().position(|song| song.video_id == removed.video_id) {
                self.unshuffled.remove(at);
            }
            if let Some(current) = self.current.as_mut().filter(|current| index < **current) {
                *current -= 1;
            }
            self.changed();
        }
        self.preload_next();
    }

    pub fn extend(&mut self, fresh: impl IntoIterator<Item = Item>) {
        let fresh: Vec<Item> = fresh.into_iter().collect();
        self.withdraw_candidate();
        if !self.unshuffled.is_empty() {
            self.unshuffled.extend(fresh.iter().cloned());
        }
        self.queue.extend(fresh);
        if self.shuffle {
            let upcoming = self.current.map_or(0, |current| current + 1).min(self.queue.len());
            shuffle(&mut self.queue[upcoming..]);
        }
        self.edited();
    }

    pub fn restore(&mut self, (queue, current, position, unshuffled): Replaced) {
        self.settle();
        self.queue = queue;
        self.unshuffled = match (self.shuffle, unshuffled.is_empty()) {
            (false, _) => Vec::new(),
            (true, true) => self.queue.clone(),
            (true, false) => unshuffled,
        };
        self.curated = true;
        self.edited();
        if let Some(current) = current {
            self.play_index(current);
            self.player.seek(position);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        self.settle();
        self.shuffle ^= true;
        if self.shuffle {
            self.unshuffled = self.queue.clone();
            let upcoming = self.current.map_or(0, |current| current + 1).min(self.queue.len());
            shuffle(&mut self.queue[upcoming..]);
        } else {
            self.restore_order();
        }
        self.unshuffled_at = self.shuffle.then_some(self.current).flatten();
        self.edited();
    }

    fn restore_order(&mut self) {
        let order = std::mem::take(&mut self.unshuffled);
        let playing = self.current.and_then(|current| self.queue.get(current));
        let found = playing.map(|playing| {
            let played = self.queue[..=self.current.unwrap_or_default()]
                .iter()
                .filter(|item| item.video_id == playing.video_id)
                .count();
            occurrence_in(&order, &playing.video_id, self.unshuffled_at, played)
        });
        if order.is_empty() || found == Some(None) {
            return;
        }
        self.current = found.flatten().or(self.current);
        self.unshuffled_at = None;
        self.queue = order;
    }

    fn preload_next(&self) {
        let successor = self.current.and_then(|current| {
            let next = automatic_successor(self.queue.len(), current, self.repeat)?;
            let item = self.queue.get(next)?;
            if next != current {
                self.player.preload(&item.video_id);
            }
            Some((item.video_id.as_str(), next))
        });
        let stopping_here = matches!(self.sleep, Sleep::EndOfSong | Sleep::Fading(_));
        self.player.plan_next(successor.filter(|_| !stopping_here));
    }

    pub fn cycle_repeat(&mut self) {
        self.settle();
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.edited();
    }

    pub fn reorder(&mut self, from: usize, gap: usize) {
        self.settle();
        let upcoming = self.current.map_or(0, |current| current + 1);
        if reorder(&mut self.queue, upcoming, from, gap) {
            self.curated = true;
            self.changed();
        }
        self.preload_next();
    }
}

#[derive(Debug, PartialEq)]
enum Toggle {
    Ignore,
    Flip,
    Retry,
    Resume(u64),
}

fn toggle_plan(has_current: bool, resume_at: Option<u64>, loading: bool, failed: bool) -> Toggle {
    match (has_current, resume_at) {
        (false, _) => Toggle::Ignore,
        (true, _) if loading => Toggle::Flip,
        (true, None) if failed => Toggle::Retry,
        (true, Some(position)) => Toggle::Resume(position),
        (true, None) => Toggle::Flip,
    }
}

fn automatic_successor(len: usize, current: usize, repeat: Repeat) -> Option<usize> {
    match repeat {
        Repeat::One if current < len => Some(current),
        _ if current + 1 < len => Some(current + 1),
        Repeat::All if len > 0 => Some(0),
        _ => None,
    }
}

fn selected_song(items: &[Item], index: usize) -> usize {
    match items.get(index) {
        Some(item) if item.is_song() => items[..index].iter().filter(|before| before.is_song()).count(),
        _ => 0,
    }
}

fn same_songs(before: &[Item], after: &[Item]) -> bool {
    if before.len() != after.len() {
        return false;
    }
    let mut counts: HashMap<&str, isize> = HashMap::new();
    for item in before {
        *counts.entry(item.video_id.as_str()).or_default() += 1;
    }
    for item in after {
        *counts.entry(item.video_id.as_str()).or_default() -= 1;
    }
    counts.values().all(|count| *count == 0)
}

fn occurrence_in(order: &[Item], video_id: &str, hint: Option<usize>, played: usize) -> Option<usize> {
    if let Some(hint) = hint.filter(|hint| order.get(*hint).is_some_and(|item| item.video_id == video_id)) {
        return Some(hint);
    }
    let mut matches = order
        .iter()
        .enumerate()
        .filter(|(_, item)| item.video_id == video_id)
        .map(|(at, _)| at);
    let first = matches.clone().next();
    matches.nth(played.saturating_sub(1)).or(first)
}

fn next_available(queue: &[Item], current: usize, repeat: Repeat, unavailable: &HashSet<String>, backwards: bool) -> Option<usize> {
    let len = queue.len();
    let steps = match (repeat, backwards) {
        (Repeat::All, _) => len.saturating_sub(1),
        (_, true) => current,
        (_, false) => len.saturating_sub(current + 1),
    };
    (1..=steps)
        .map(|step| {
            if backwards {
                (current + len - step) % len
            } else {
                (current + step) % len
            }
        })
        .find(|index| !unavailable.contains(&queue[*index].video_id))
}

fn with_retry_hint(message: &str) -> String {
    let transient = ["Could not reach", "connection was lost", "timed out", "HTTP 5", "HTTP 429"];
    let message = message.trim_end_matches('.');
    if transient.iter().any(|sign| message.contains(sign)) {
        format!("{message}. Press play to try again.")
    } else {
        format!("{message}.")
    }
}

fn reorder(queue: &mut Vec<Item>, upcoming: usize, from: usize, gap: usize) -> bool {
    let to = if gap > from { gap - 1 } else { gap };
    if from == to || from.min(to) < upcoming || from.max(to) >= queue.len() {
        return false;
    }
    let item = queue.remove(from);
    queue.insert(to, item);
    true
}

fn shuffle(items: &mut [Item]) {
    let mut state = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |elapsed| elapsed.as_nanos() as u64)
        | 1;
    for index in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        items.swap(index, (state % (index as u64 + 1)) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn song(id: &str) -> Item {
        Item {
            video_id: id.to_owned(),
            ..Item::default()
        }
    }

    use crate::player::fake::{LEAD, Listener, Shelf, Song, player, until};

    struct Rig {
        playback: Playback,
        listener: Listener,
        shelf: Arc<Shelf>,
        signals: mpsc::Receiver<Signal>,
    }

    const SONGS: &str = "abcd";
    const LENGTH: usize = 1100;

    fn ramp_of(id: char) -> Song {
        let number = SONGS.find(id).unwrap() as u32 + 1;
        Song::ramp(number, if id == 'a' { 400 } else { LENGTH })
    }

    fn no_radio(_: &Client, _: &str) -> Option<Vec<Item>> {
        None
    }

    fn rig(queue: &str, current: usize, repeat: Repeat) -> Rig {
        let catalogue: Vec<(String, Song)> = SONGS.chars().map(|id| (id.to_string(), ramp_of(id))).collect();
        let shelf = Shelf::with(&catalogue.iter().map(|(id, song)| (id.as_str(), *song)).collect::<Vec<_>>());
        let (signals, inbox) = mpsc::channel();
        let wake = signals.clone();
        let player = player(&shelf, move || {
            let _ = wake.send(Signal::Changed);
        });
        let listener = Listener::of(&player);
        let saved = Saved {
            queue: songs(queue),
            current: Some(current),
            repeat,
            ..Saved::default()
        };
        let mut playback = Playback::new(player, Arc::new(Client::new(String::new())), signals, &saved);
        playback.radio = no_radio;
        playback.play_index(current);
        playback.player.pretend_to_play();
        Rig {
            playback,
            listener,
            shelf,
            signals: inbox,
        }
    }

    fn song_of(sample: f32) -> Option<char> {
        (sample > 0.0).then(|| SONGS.chars().nth((sample as usize - 1) / 100_000 - 1).unwrap())
    }

    fn heard_songs(samples: &[f32]) -> String {
        let mut heard: Vec<char> = samples.iter().filter_map(|sample| song_of(*sample)).collect();
        heard.dedup();
        heard.into_iter().collect()
    }

    fn through_the_boundary(rig: &mut Rig) -> (char, Vec<f32>) {
        rig.listener.prepared();
        let heard = rig.listener.hear(LEAD + 800 + 40);
        let next = song_of(heard[LEAD + 800]).expect("the next song follows without silence");
        assert_eq!(heard[LEAD + 800..], ramp_of(next).samples()[..40]);
        rig.playback.follow_player();
        (next, heard)
    }

    #[test]
    fn gapless_handoff_continues_behind_the_prefix_and_is_recorded_once() {
        let mut rig = rig("abc", 0, Repeat::Off);
        rig.listener.prepared();
        assert_eq!(order(&rig.playback.take_started()), "a");
        let version = rig.playback.version();
        let first = rig.listener.hear(LEAD + 800 + 600);
        rig.listener.decoded();
        rig.playback.follow_player();
        rig.playback.follow_player();
        assert_eq!(rig.playback.current(), Some(1));
        assert_eq!(rig.playback.version(), version + 1);
        assert_eq!(order(&rig.playback.take_started()), "b");
        assert_eq!(rig.listener.planned(), Some(2));
        assert_eq!(rig.playback.player.status().duration_ms(), 1100);
        assert!(!rig.playback.player.loading() && !rig.playback.player.failed());
        let rest = rig.listener.hear(2 * LENGTH - 600);
        assert_eq!([&first[LEAD + 800..], &rest[..]].concat(), ramp_of('b').samples());
        assert_eq!((rig.shelf.opens("a"), rig.shelf.opens("b")), (1, 1));
    }

    #[test]
    fn gapless_a_seek_next_or_replacement_at_the_end_never_promotes_the_old_candidate() {
        let mut seeking = rig("ab", 0, Repeat::Off);
        seeking.listener.prepared();
        seeking.listener.hear(LEAD + 799);
        seeking.playback.press(Action::Seek(200));
        assert!(!seeking.listener.has_candidate());
        seeking.listener.prepared();
        let after = seeking.listener.hear(1 + LEAD + 400 + 40);
        assert_eq!(heard_songs(&after), "ab");
        let resumed = after.iter().position(|sample| *sample == ramp_of('a').samples()[400]);
        let resumed = resumed.expect("the song goes on from the target");
        assert_eq!(after[resumed..resumed + 400], ramp_of('a').samples()[400..]);
        assert_eq!(seeking.shelf.opens("b"), 2);

        let mut skipping = rig("ab", 0, Repeat::Off);
        skipping.listener.prepared();
        skipping.listener.hear(LEAD + 799);
        skipping.playback.press(Action::Next);
        assert_eq!(skipping.listener.committed(), None);
        skipping.listener.decoded();
        let after = skipping.listener.hear(1 + LEAD + 40);
        let start = after.iter().position(|sample| song_of(*sample) == Some('b')).unwrap();
        assert_eq!(after[start..start + 8], ramp_of('b').samples()[..8]);
        skipping.playback.follow_player();
        assert_eq!(playing(&skipping.playback), "b");
        assert_eq!(order(&skipping.playback.take_started()), "ab");

        let mut replacing = rig("ab", 0, Repeat::Off);
        replacing.listener.prepared();
        replacing.listener.hear(LEAD + 799);
        replacing.playback.play(songs("cd"), 0);
        replacing.listener.decoded();
        let after = replacing.listener.hear(1 + LEAD + 40);
        assert!(!heard_songs(&after).contains('b'));
        assert_eq!(heard_songs(&after[1..]), "c");
        assert_eq!(playing(&replacing.playback), "c");

        let mut late = rig("abc", 0, Repeat::Off);
        late.listener.prepared();
        late.listener.hear(LEAD + 800);
        assert_eq!(late.listener.committed(), Some(1));
        late.playback.press(Action::Next);
        assert_eq!(playing(&late.playback), "c");
        assert_eq!(order(&late.playback.take_started()), "abc");
    }

    #[test]
    fn gapless_queue_edits_hand_off_to_the_song_that_is_next_now() {
        type Edit = fn(&mut Playback);
        let cases: [(&str, Repeat, Edit, char); 6] = [
            ("abc", Repeat::Off, |playback| playback.play_next(song("d")), 'd'),
            ("abc", Repeat::Off, |playback| playback.remove(1), 'c'),
            ("abc", Repeat::Off, |playback| playback.reorder(2, 1), 'c'),
            ("a", Repeat::Off, |playback| playback.enqueue(song("b")), 'b'),
            (
                "a",
                Repeat::Off,
                |playback| {
                    playback.radio_seed = "a".to_owned();
                    playback.add_radio("a", songs("c"));
                },
                'c',
            ),
            ("ab", Repeat::One, |playback| playback.cycle_repeat(), 'b'),
        ];
        for (queue, repeat, edit, expected) in cases {
            let mut rig = rig(queue, 0, repeat);
            rig.listener.decoded();
            edit(&mut rig.playback);
            let (next, _) = through_the_boundary(&mut rig);
            assert_eq!(next, expected);
            assert_eq!(playing(&rig.playback), expected.to_string());
            assert_eq!(rig.shelf.opens(&expected.to_string()), 1);
        }

        let mut shuffled = rig("abcd", 0, Repeat::Off);
        shuffled.listener.prepared();
        shuffled.playback.toggle_shuffle();
        let expected = shuffled.playback.queue()[1].video_id.clone();
        let (next, _) = through_the_boundary(&mut shuffled);
        assert_eq!(next.to_string(), expected);
        assert_eq!(
            (shuffled.playback.current(), playing(&shuffled.playback)),
            (Some(1), expected.as_str())
        );

        let mut repeated = rig("abac", 1, Repeat::Off);
        repeated.listener.prepared();
        repeated.listener.hear(LEAD + 2 * LENGTH + 40);
        repeated.playback.follow_player();
        assert_eq!((repeated.playback.current(), playing(&repeated.playback)), (Some(2), "a"));
        assert_eq!(order(repeated.playback.queue()), "abac");
    }

    #[test]
    fn gapless_repeat_the_queue_end_and_the_sleep_timer_work_with_no_window() {
        let mut once = rig("a", 0, Repeat::One);
        once.playback.take_started();
        let playback = run(once.playback, once.signals);
        for round in 0..2 {
            once.listener.prepared();
            let lead = if round == 0 { LEAD } else { 0 };
            let heard = once.listener.hear(lead + 800);
            assert_eq!(heard[lead..], ramp_of('a').samples());
            until("the repeat is taken in", || once.listener.planned() == Some(0));
        }
        assert_eq!(playback.lock().unwrap().current(), Some(0));
        assert!(playback.lock().unwrap().take_started().is_empty());
        until("each repeat was prepared once", || once.shelf.opens("a") == 4);

        let mut wrapping = rig("ab", 1, Repeat::All);
        wrapping.playback.queue = songs("ba");
        wrapping.playback.play_index(1);
        let playback = run(wrapping.playback, wrapping.signals);
        wrapping.listener.prepared();
        let heard = wrapping.listener.hear(LEAD + 800 + 40);
        assert_eq!(heard_songs(&heard), "ab");
        until("the queue wraps", || playback.lock().unwrap().current() == Some(0));
        assert_eq!(playing(&playback.lock().unwrap()), "b");

        let mut last = rig("a", 0, Repeat::Off);
        last.playback.player.pretend_to_play();
        let playback = run(last.playback, last.signals);
        last.listener.decoded();
        assert!(!last.listener.has_candidate());
        let heard = last.listener.hear(LEAD + 800 + LEAD);
        assert!(heard[LEAD + 800..].iter().all(|sample| *sample == 0.0));
        until("the last song stops", || playback.lock().unwrap().player.paused());
        assert_eq!(playback.lock().unwrap().current(), Some(0));
        assert_eq!(last.listener.committed(), None);

        let mut asleep = rig("ab", 0, Repeat::Off);
        asleep.listener.prepared();
        asleep.playback.player.pretend_to_play();
        asleep.playback.set_sleep(SleepChoice::EndOfSong);
        assert!(!asleep.listener.has_candidate());
        let playback = run(asleep.playback, asleep.signals);
        let heard = asleep.listener.hear(LEAD + 800);
        assert_eq!(heard_songs(&heard), "a");
        assert_eq!(asleep.listener.committed(), None);
        assert!(asleep.listener.hear(LEAD - 1).iter().all(|sample| *sample == 0.0));
        until("the timer stops on the next song", || {
            let playback = playback.lock().unwrap();
            playback.sleep() == Sleep::Off && playback.current() == Some(1) && playback.player.paused()
        });
        until("the next song is loaded the normal way", || asleep.shelf.opens("b") == 2);

        let mut fading = rig("ab", 0, Repeat::Off);
        fading.listener.prepared();
        fading.playback.player.pretend_to_play();
        fading.playback.set_sleep(SleepChoice::Minutes(1));
        let Sleep::After(at) = fading.playback.sleep() else {
            panic!("expected a running timer")
        };
        fading.playback.tick_sleep(at);
        assert!(!fading.listener.has_candidate());
        let heard = fading.listener.hear(LEAD + 800 + 40);
        assert!(heard.iter().all(|sample| *sample < ramp_of('b').first));
        fading.playback.follow_player();
        assert_eq!((fading.playback.sleep(), playing(&fading.playback)), (Sleep::Off, "a"));
        assert!(fading.playback.player.paused());
    }

    #[test]
    fn gapless_a_song_is_prepared_about_ten_seconds_before_its_end() {
        let shelf = Shelf::with(&[("a", Song::ramp(1, 20_000)), ("b", ramp_of('b'))]);
        let (signals, _inbox) = mpsc::channel();
        let player = player(&shelf, || {});
        let mut listener = Listener::of(&player);
        let saved = Saved {
            queue: songs("ab"),
            current: Some(0),
            ..Saved::default()
        };
        let mut playback = Playback::new(player, Arc::new(Client::new(String::new())), signals, &saved);
        playback.radio = no_radio;
        playback.play_index(0);
        playback.player.pretend_to_play();
        let status = playback.player.status();
        let listen_to = |listener: &mut Listener, ms: u64| {
            until("the song has played this far", || {
                listener.hear(100);
                status.position_ms() >= ms
            });
        };
        listen_to(&mut listener, 6_000);
        assert_eq!(shelf.opens("b"), 0);
        listen_to(&mut listener, 10_500);
        until("the next song is asked for", || shelf.opens("b") == 1);
    }

    #[test]
    fn gapless_a_missing_failed_late_or_contended_candidate_falls_back_to_one_normal_load() {
        for trouble in ["missing", "failed", "late", "contended"] {
            let mut rig = rig("abc", 0, Repeat::Off);
            rig.playback.take_started();
            match trouble {
                "failed" => {
                    rig.listener.decoded();
                    rig.listener.discard_candidate();
                    rig.shelf.fail_once("b");
                    rig.playback.preload_next();
                    until("the preparation has failed", || !rig.shelf.failure_pending("b"));
                }
                "late" => {
                    rig.listener.decoded();
                    rig.listener.discard_candidate();
                    rig.shelf.hold("b");
                    let before = rig.shelf.opens("b");
                    rig.playback.preload_next();
                    until("the preparation is stuck", || rig.shelf.opens("b") > before);
                }
                _ => {
                    rig.listener.prepared();
                    if trouble == "missing" {
                        rig.listener.discard_candidate();
                    }
                }
            }
            rig.listener.decoded();
            let version = rig.playback.version();
            let heard = if trouble == "contended" {
                let mut heard = rig.listener.hear(LEAD + 799);
                heard.extend(rig.listener.hear_while_contended(1 + LEAD));
                heard
            } else {
                rig.listener.hear(LEAD + 800 + LEAD)
            };
            assert!(heard[LEAD + 800..].iter().all(|sample| *sample == 0.0), "{trouble}");
            assert_eq!(rig.listener.committed(), None, "{trouble}");
            rig.playback.follow_player();
            rig.shelf.release("b");
            rig.playback.follow_player();
            assert_eq!(rig.playback.current(), Some(1), "{trouble}");
            assert_eq!(rig.playback.version(), version + 1, "{trouble}");
            assert_eq!(order(&rig.playback.take_started()), "b", "{trouble}");
            rig.listener.decoded();
            let after = rig.listener.hear(LEAD + 80);
            let start = after.iter().position(|sample| *sample != 0.0).unwrap();
            assert_eq!(after[start..start + 8], ramp_of('b').samples()[..8], "{trouble}");
            assert!(!rig.playback.player.take_ended(), "{trouble}");
        }
    }

    #[test]
    fn the_end_of_song_sleep_stays_paused_when_the_next_song_is_unavailable() {
        let mut rig = rig("abc", 0, Repeat::Off);
        rig.listener.prepared();
        rig.playback.set_sleep(SleepChoice::EndOfSong);
        rig.shelf.fail_once("b");
        rig.playback.player.end_at(400);
        rig.playback.follow_player();
        assert_eq!(playing(&rig.playback), "b");
        let status = rig.playback.player.status();
        until("the next song turns out to be unavailable", || status.failed());
        rig.playback.follow_player();
        assert_eq!(playing(&rig.playback), "c");
        assert!(rig.playback.player.wants_pause());
    }

    #[test]
    fn radio_arriving_after_the_last_song_ended_carries_on() {
        let ended = || {
            let mut rig = rig("a", 0, Repeat::Off);
            rig.playback.player.end_at(400);
            rig.playback.follow_player();
            assert!(rig.playback.player.wants_pause());
            rig
        };
        let mut carried = ended();
        carried.playback.add_radio("a", songs("b"));
        assert_eq!(playing(&carried.playback), "b");
        assert!(!carried.playback.player.wants_pause());

        type Intervention = fn(&mut Playback);
        let interventions: [Intervention; 4] = [
            |playback| playback.press(Action::Pause(true)),
            |playback| playback.press(Action::Seek(0)),
            |playback| playback.enqueue(song("c")),
            |playback| {
                playback.set_sleep(SleepChoice::Minutes(1));
                let Sleep::After(at) = playback.sleep() else {
                    panic!("expected a running timer")
                };
                playback.tick_sleep(at);
            },
        ];
        for intervene in interventions {
            let mut left = ended();
            intervene(&mut left.playback);
            left.playback.add_radio("a", songs("b"));
            assert_eq!(playing(&left.playback), "a");
            assert!(left.playback.player.wants_pause());
        }
    }

    #[test]
    fn unavailable_tracks_advance_even_with_repeat_one() {
        let queue = vec![song("a"), song("b"), song("c")];
        let unavailable = HashSet::from(["a".to_owned(), "b".to_owned()]);
        for repeat in [Repeat::Off, Repeat::One, Repeat::All] {
            assert_eq!(next_available(&queue, 0, repeat, &unavailable, false), Some(2));
        }
    }

    #[test]
    fn only_repeat_all_wraps_past_an_unavailable_last_track() {
        let queue = vec![song("a"), song("b"), song("c")];
        let unavailable = HashSet::from(["c".to_owned()]);
        assert_eq!(next_available(&queue, 2, Repeat::All, &unavailable, false), Some(0));
        assert_eq!(next_available(&queue, 2, Repeat::Off, &unavailable, false), None);
        assert_eq!(next_available(&queue, 2, Repeat::One, &unavailable, false), None);
    }

    #[test]
    fn unavailable_tracks_are_skipped_backwards_after_previous() {
        let queue = vec![song("a"), song("b"), song("c")];
        let unavailable = HashSet::from(["b".to_owned(), "c".to_owned()]);
        assert_eq!(next_available(&queue, 2, Repeat::Off, &unavailable, true), Some(0));
        assert_eq!(next_available(&queue, 0, Repeat::Off, &unavailable, true), None);
        assert_eq!(next_available(&queue, 0, Repeat::All, &unavailable, true), None);
        let unavailable = HashSet::from(["a".to_owned(), "b".to_owned()]);
        assert_eq!(next_available(&queue, 1, Repeat::All, &unavailable, true), Some(2));
        assert_eq!(next_available(&queue, 1, Repeat::Off, &unavailable, true), None);
    }

    #[test]
    fn an_unavailable_queue_stops_instead_of_repeating_forever() {
        let queue = vec![song("a"), song("b"), song("a")];
        let unavailable = HashSet::from(["a".to_owned(), "b".to_owned()]);
        for repeat in [Repeat::Off, Repeat::One, Repeat::All] {
            for current in 0..queue.len() {
                assert_eq!(next_available(&queue, current, repeat, &unavailable, false), None);
                assert_eq!(next_available(&queue, current, repeat, &unavailable, true), None);
            }
            assert_eq!(next_available(&queue[..1], 0, repeat, &unavailable, false), None);
        }
    }

    #[test]
    fn a_finished_song_repeats_while_the_window_draws_nothing() {
        let yt = Arc::new(Client::new(String::new()));
        let (signals, inbox) = mpsc::channel();
        let wake = signals.clone();
        let player = Player::new(yt.clone(), move || {
            let _ = wake.send(Signal::Changed);
        });
        let saved = Saved {
            queue: vec![song("a")],
            current: Some(0),
            repeat: Repeat::One,
            ..Saved::default()
        };
        let playback = run(Playback::new(player, yt, signals, &saved), inbox);
        playback.lock().unwrap().player.end_at(90_000);
        let deadline = Instant::now() + Duration::from_secs(5);
        while playback.lock().unwrap().player.position_ms() != 0 {
            assert!(Instant::now() < deadline, "the ended song was never restarted");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_skipped_unavailable_song_never_reaches_the_recent_list() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abc"), 0);
        playback.player.fail_unavailable("This video is unavailable");
        playback.follow_player();
        assert_eq!(playing(&playback), "b");
        assert_eq!(order(&playback.take_started()), "b");
    }

    fn silent_playback(saved: &Saved) -> (Playback, mpsc::Receiver<Signal>) {
        let yt = Arc::new(Client::new(String::new()));
        let (signals, inbox) = mpsc::channel();
        let wake = signals.clone();
        let player = Player::new(yt.clone(), move || {
            let _ = wake.send(Signal::Changed);
        });
        (Playback::new(player, yt, signals, saved), inbox)
    }

    fn songs(ids: &str) -> Vec<Item> {
        ids.chars().map(|id| song(&id.to_string())).collect()
    }

    fn order(queue: &[Item]) -> String {
        queue.iter().map(|item| item.video_id.as_str()).collect()
    }

    fn playing(playback: &Playback) -> &str {
        &playback.queue()[playback.current().unwrap()].video_id
    }

    fn queue_position(playback: &Playback, id: &str) -> usize {
        playback.queue().iter().position(|item| item.video_id == id).unwrap()
    }

    #[test]
    fn turning_shuffle_off_brings_back_the_normal_order() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abcdef"), 2);
        playback.toggle_shuffle();
        assert_eq!(playing(&playback), "c");
        playback.toggle_shuffle();
        assert_eq!(order(playback.queue()), "abcdef");
        assert_eq!(playback.current(), Some(2));
        assert!(playback.unshuffled().is_empty());
    }

    #[test]
    fn a_list_started_while_shuffled_returns_to_its_normal_order() {
        let saved = Saved {
            shuffle: true,
            ..Saved::default()
        };
        let (mut playback, _inbox) = silent_playback(&saved);
        playback.play(songs("abcdef"), 3);
        assert_eq!(playing(&playback), "d");
        assert_eq!(playback.queue().len(), 6);
        playback.toggle_shuffle();
        assert_eq!(order(playback.queue()), "abcdef");
        assert_eq!(playback.current(), Some(3));
    }

    #[test]
    fn edits_made_while_shuffled_survive_turning_shuffle_off() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abcdefgh"), 0);
        playback.toggle_shuffle();
        playback.remove(queue_position(&playback, "e"));
        playback.enqueue(song("x"));
        playback.play_next(song("y"));
        assert_eq!(playback.queue()[1].video_id, "y");
        playback.toggle_shuffle();
        assert_eq!(order(playback.queue()), "aybcdfghx");
        assert_eq!(playback.current(), Some(0));
    }

    #[test]
    fn more_pages_arriving_while_shuffled_keep_their_original_order() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abcd"), 0);
        playback.toggle_shuffle();
        playback.extend(songs("efg"));
        assert_eq!(playback.queue().len(), 7);
        playback.toggle_shuffle();
        assert_eq!(order(playback.queue()), "abcdefg");
    }

    #[test]
    fn the_normal_order_survives_a_restart_while_shuffled() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abcdef"), 1);
        playback.toggle_shuffle();
        let saved = Saved {
            queue: playback.queue().to_vec(),
            unshuffled: playback.unshuffled().to_vec(),
            current: playback.current(),
            shuffle: playback.shuffle(),
            ..Saved::default()
        };
        let (mut restarted, _restarted_inbox) = silent_playback(&saved);
        restarted.toggle_shuffle();
        assert_eq!(order(restarted.queue()), "abcdef");
        assert_eq!(playing(&restarted), "b");
    }

    #[test]
    fn a_shuffled_queue_without_a_saved_normal_order_stays_as_it_is() {
        let saved = Saved {
            queue: songs("cabd"),
            current: Some(1),
            shuffle: true,
            ..Saved::default()
        };
        let (mut playback, _inbox) = silent_playback(&saved);
        playback.enqueue(song("x"));
        playback.toggle_shuffle();
        assert_eq!(order(playback.queue()), "cabdx");
        assert_eq!(playback.current(), Some(1));
    }

    #[test]
    fn undoing_a_replaced_queue_while_shuffled_keeps_its_normal_order() {
        let saved = Saved {
            shuffle: true,
            ..Saved::default()
        };
        let (mut playback, _inbox) = silent_playback(&saved);
        playback.play(songs("abcdef"), 0);
        let replaced = playback.play(songs("uvwxyz"), 0).expect("the first queue still had songs to play");
        playback.restore(replaced);
        assert_eq!(playback.queue().len(), 6);
        assert_eq!(playing(&playback), "a");
        playback.toggle_shuffle();
        assert_eq!(order(playback.queue()), "abcdef");
    }

    #[test]
    fn the_retry_hint_follows_only_transient_failures() {
        assert_eq!(
            with_retry_hint("Could not reach YouTube. Check your connection."),
            "Could not reach YouTube. Check your connection. Press play to try again."
        );
        assert_eq!(with_retry_hint("Sign in to confirm your age"), "Sign in to confirm your age.");
    }

    #[test]
    fn reorders_only_the_upcoming_part_of_the_queue() {
        let order = |queue: &[Item]| queue.iter().map(|item| item.video_id.as_str()).collect::<String>();
        let mut queue: Vec<Item> = "abcde".chars().map(|id| song(&id.to_string())).collect();
        assert!(reorder(&mut queue, 1, 1, 4));
        assert_eq!(order(&queue), "acdbe");
        assert!(reorder(&mut queue, 1, 4, 1));
        assert_eq!(order(&queue), "aecdb");
        assert!(reorder(&mut queue, 1, 1, 5));
        assert_eq!(order(&queue), "acdbe");
        for (from, gap) in [(2, 2), (2, 3), (0, 3), (3, 0), (9, 2), (2, 9)] {
            assert!(!reorder(&mut queue, 1, from, gap));
        }
        assert_eq!(order(&queue), "acdbe");
    }

    #[test]
    fn jumping_back_to_a_played_song_keeps_the_whole_queue() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abcdef"), 0);
        playback.play_index(4);
        playback.play_index(1);
        assert_eq!(order(playback.queue()), "abcdef");
        assert_eq!(playing(&playback), "b");
        playback.play_index(5);
        assert_eq!(order(playback.queue()), "abcdef");
        assert_eq!(playing(&playback), "f");
    }

    #[test]
    fn jumping_back_never_trims_what_played_long_ago() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        let many: String = ('a'..='z').chain('A'..='Z').chain('0'..='9').chain(['-', '_', '.', ',']).collect();
        playback.play(songs(&many), 0);
        let last = many.len() - 1;
        playback.play_index(last);
        assert_eq!(playback.queue().len(), many.len() - (last - PLAYED_KEPT));
        let before = playback.queue().len();
        playback.play_index(0);
        assert_eq!(playback.queue().len(), before);
        assert_eq!(playback.current(), Some(0));
    }

    #[test]
    fn removing_a_played_song_keeps_the_current_one_playing() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abcde"), 3);
        playback.remove(1);
        assert_eq!(order(playback.queue()), "acde");
        assert_eq!(playing(&playback), "d");
        playback.remove(2);
        assert_eq!(order(playback.queue()), "acde");
        assert_eq!(playing(&playback), "d");
    }

    #[test]
    fn pause_while_loading_is_remembered_but_a_restored_queue_still_resumes() {
        assert_eq!(toggle_plan(true, None, true, false), Toggle::Flip);
        assert_eq!(toggle_plan(true, None, false, false), Toggle::Flip);
        assert_eq!(toggle_plan(true, None, false, true), Toggle::Retry);
        assert_eq!(toggle_plan(true, Some(4000), false, false), Toggle::Resume(4000));
        assert_eq!(toggle_plan(false, None, true, false), Toggle::Ignore);
    }

    #[test]
    fn the_automatic_successor_follows_repeat_and_the_end_of_the_queue() {
        assert_eq!(automatic_successor(3, 0, Repeat::Off), Some(1));
        assert_eq!(automatic_successor(3, 2, Repeat::Off), None);
        assert_eq!(automatic_successor(3, 2, Repeat::All), Some(0));
        assert_eq!(automatic_successor(3, 1, Repeat::One), Some(1));
        assert_eq!(automatic_successor(0, 0, Repeat::All), None);
    }

    #[test]
    fn a_duplicate_song_plays_the_occurrence_that_was_clicked() {
        let mut items = songs("abcab");
        items.insert(2, Item::default());
        assert_eq!(selected_song(&items, 4), 3);
        assert_eq!(selected_song(&items, 1), 1);
        assert_eq!(selected_song(&items, 2), 0);
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abcab"), 3);
        assert_eq!(playback.current(), Some(3));
        let shuffled = Saved {
            shuffle: true,
            ..Saved::default()
        };
        let (mut playback, _inbox) = silent_playback(&shuffled);
        playback.play(songs("abcab"), 3);
        assert_eq!(playing(&playback), "a");
        playback.toggle_shuffle();
        assert_eq!(order(playback.queue()), "abcab");
        assert_eq!(playback.current(), Some(3));
    }

    #[test]
    fn shuffling_and_unshuffling_keeps_the_playing_duplicate() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("abcab"), 3);
        playback.toggle_shuffle();
        playback.toggle_shuffle();
        assert_eq!(order(playback.queue()), "abcab");
        assert_eq!(playback.current(), Some(3));
    }

    #[test]
    fn the_same_list_respects_how_often_a_song_appears() {
        assert!(same_songs(&songs("abca"), &songs("aabc")));
        assert!(!same_songs(&songs("abca"), &songs("abcb")));
        assert!(!same_songs(&songs("abc"), &songs("abca")));
        let many: String = std::iter::repeat_n('a', 20_000).collect();
        assert!(same_songs(&songs(&many), &songs(&many)));
    }

    #[test]
    fn the_occurrence_search_prefers_a_valid_hint_then_the_played_count() {
        let order = songs("abcab");
        assert_eq!(occurrence_in(&order, "a", Some(3), 1), Some(3));
        assert_eq!(occurrence_in(&order, "a", Some(1), 1), Some(0));
        assert_eq!(occurrence_in(&order, "a", None, 2), Some(3));
        assert_eq!(occurrence_in(&order, "a", None, 3), Some(0));
        assert_eq!(occurrence_in(&order, "z", None, 1), None);
    }

    #[test]
    fn committing_a_track_does_not_start_the_player() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.queue = songs("abc");
        let item = playback.commit_track(1).unwrap();
        assert_eq!(item.video_id, "b");
        assert_eq!(playback.current(), Some(1));
        assert_eq!(order(&playback.take_started()), "b");
        assert!(playback.commit_track(9).is_none());
        assert!(!playback.player.loading());
    }

    #[test]
    fn the_sleep_label_counts_whole_minutes_and_repaints_once_a_minute() {
        let now = Instant::now();
        let sleep = Sleep::After(now + Duration::from_secs(150));
        assert_eq!(sleep.minutes_left(now), Some(3));
        assert_eq!(Sleep::After(now + Duration::from_secs(60)).minutes_left(now), Some(1));
        assert_eq!(Sleep::EndOfSong.minutes_left(now), None);
        let next = sleep.next_label_change(now).unwrap();
        assert!(next > Duration::from_secs(29) && next < Duration::from_secs(31));
        assert!(Sleep::Off.next_label_change(now).is_none() && Sleep::EndOfSong.next_label_change(now).is_none());
        let on_the_minute = Sleep::After(now + Duration::from_secs(120)).next_label_change(now).unwrap();
        assert!(on_the_minute > Duration::from_secs(59));
    }

    #[test]
    fn a_sleep_timer_fades_then_pauses_and_restores_the_level() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("ab"), 0);
        playback.player.pretend_to_play();
        playback.set_sleep(SleepChoice::Minutes(1));
        let at = match playback.sleep() {
            Sleep::After(at) => at,
            other => panic!("expected a running timer, got {other:?}"),
        };
        playback.tick_sleep(at - Duration::from_secs(1));
        assert!(matches!(playback.sleep(), Sleep::After(_)));
        playback.tick_sleep(at);
        let Sleep::Fading(until) = playback.sleep() else {
            panic!("the fade should have started")
        };
        assert!(playback.player.fading());
        playback.tick_sleep(until);
        assert_eq!(playback.sleep(), Sleep::Off);
        assert!(playback.player.paused() && !playback.player.fading());
        assert_eq!(playing(&playback), "a");
    }

    #[test]
    fn touching_the_player_during_the_fade_cancels_the_timer() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("ab"), 0);
        playback.player.pretend_to_play();
        playback.set_sleep(SleepChoice::Minutes(1));
        let Sleep::After(at) = playback.sleep() else {
            panic!("expected a running timer")
        };
        playback.tick_sleep(at);
        assert!(playback.player.fading());
        playback.press(Action::Next);
        assert_eq!(playback.sleep(), Sleep::Off);
        assert!(!playback.player.fading());
        assert_eq!(playing(&playback), "b");
    }

    #[test]
    fn the_end_of_the_song_stops_before_repeat_and_the_queue_move_on() {
        let saved = Saved {
            queue: songs("ab"),
            current: Some(0),
            repeat: Repeat::One,
            ..Saved::default()
        };
        let (mut playback, _inbox) = silent_playback(&saved);
        playback.play_index(0);
        playback.set_sleep(SleepChoice::EndOfSong);
        playback.player.end_at(90_000);
        playback.follow_player();
        assert_eq!(playback.sleep(), Sleep::Off);
        assert!(playback.player.paused());
        assert_eq!(playing(&playback), "b");
        playback.set_sleep(SleepChoice::EndOfSong);
        playback.player.end_at(90_000);
        playback.follow_player();
        assert_eq!(playing(&playback), "b");
        assert_eq!(playback.sleep(), Sleep::Off);
    }

    #[test]
    fn the_end_of_the_song_moves_to_the_next_song_paused() {
        let saved = Saved {
            queue: songs("abc"),
            current: Some(0),
            ..Saved::default()
        };
        let (mut playback, _inbox) = silent_playback(&saved);
        playback.play_index(1);
        playback.player.pretend_to_play();
        playback.set_sleep(SleepChoice::EndOfSong);
        playback.player.end_at(90_000);
        playback.follow_player();
        assert_eq!(playback.sleep(), Sleep::Off);
        assert_eq!(playing(&playback), "c");
        assert!(playback.player.paused());
    }

    #[test]
    fn the_end_of_the_last_song_without_repeat_stays_on_it() {
        let saved = Saved {
            queue: songs("ab"),
            current: Some(1),
            ..Saved::default()
        };
        let (mut playback, _inbox) = silent_playback(&saved);
        playback.play_index(1);
        playback.set_sleep(SleepChoice::EndOfSong);
        playback.player.end_at(90_000);
        playback.follow_player();
        assert_eq!(playing(&playback), "b");
        assert!(playback.player.paused());
    }

    #[test]
    fn a_timer_that_fires_while_paused_just_clears() {
        let (mut playback, _inbox) = silent_playback(&Saved::default());
        playback.play(songs("a"), 0);
        playback.player.set_paused(true);
        playback.set_sleep(SleepChoice::Minutes(1));
        let Sleep::After(at) = playback.sleep() else {
            panic!("expected a running timer")
        };
        playback.tick_sleep(at);
        assert_eq!(playback.sleep(), Sleep::Off);
    }
}
