use crate::opus::OpusStream;
use crate::ytm;
use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

const RANGE_BYTES: u64 = 1024 * 1024;
const WINDOW_BYTES: u64 = 8 * 1024 * 1024;
const KEPT_BEHIND: u64 = 1024 * 1024;
const BUFFERED_AHEAD: u64 = WINDOW_BYTES - KEPT_BEHIND - RANGE_BYTES;
const FULL_POLL: Duration = Duration::from_millis(10);
const PAUSED_POLL: Duration = Duration::from_millis(250);
const WINDOW_POLL: Duration = Duration::from_millis(200);
const MAX_STALLS: u32 = 5;
const QUEUED_CHUNKS: usize = 24;
const PRE_ROLL_MS: u64 = 80;
const SILENCE_SAMPLES: usize = 512;
const URL_LIFETIME: Duration = Duration::from_secs(3 * 60 * 60);
const URL_CACHE_ENTRIES: usize = 64;
const SELFTEST_FAR_SEEK_MS: u64 = 20 * 60 * 1000;
const DEVICE_POLL: Duration = Duration::from_secs(2);
const RELEASE_AFTER: Duration = Duration::from_secs(10);
const LOAD_RETRIES: u32 = 3;
const RAMP_MS: u32 = 20;
const STALL_AFTER: Duration = Duration::from_millis(700);
const RECOVERED_AFTER_MS: u64 = 5000;
const NO_OUTPUT: &str = "No audio output device was found";

fn retry_delay(retry: u32) -> Option<Duration> {
    (1..=LOAD_RETRIES).contains(&retry).then(|| Duration::from_secs(1 << (retry - 1)))
}

type Wake = Arc<dyn Fn() + Send + Sync>;
type Gate = Arc<dyn Fn() -> bool + Send + Sync>;
type Chunks = Arc<Mutex<Receiver<Chunk>>>;
type Urls = Arc<Mutex<HashMap<String, (Instant, ytm::Stream)>>>;

#[derive(Default)]
struct Shared {
    generation: AtomicU64,
    epoch: AtomicU64,
    position_ms: AtomicU64,
    duration_ms: AtomicU64,
    buffered: AtomicU32,
    loading: AtomicBool,
    buffering: AtomicBool,
    paused: AtomicBool,
    ended: AtomicBool,
    failed: AtomicBool,
    even_volume: AtomicBool,
    fading_out: AtomicBool,
    fade_ms: AtomicU32,
    error: Mutex<Option<ytm::StreamError>>,
    carry: Mutex<Option<Carry>>,
    #[cfg(feature = "capture")]
    play_pressed: Mutex<Option<Instant>>,
}

struct Carry {
    samples: Vec<f32>,
    rate: u32,
    channels: u16,
    gain: f32,
    epoch: u64,
}

struct StreamState {
    cancelled: AtomicBool,
    buffered: AtomicU32,
    duration_ms: AtomicU64,
    current: Gate,
}

impl StreamState {
    fn new(current: Gate) -> Arc<Self> {
        Arc::new(Self {
            cancelled: AtomicBool::new(false),
            buffered: AtomicU32::new(0),
            duration_ms: AtomicU64::new(0),
            current,
        })
    }

    fn live(&self) -> bool {
        !self.cancelled.load(Relaxed) && (self.current)()
    }
}

struct Recovery {
    attempts: u32,
    from_ms: Option<u64>,
}

impl Recovery {
    fn new() -> Self {
        Self {
            attempts: 0,
            from_ms: None,
        }
    }

    fn begin(&mut self, from_ms: u64) -> bool {
        if self.attempts >= LOAD_RETRIES {
            return false;
        }
        self.attempts += 1;
        self.from_ms = Some(from_ms);
        true
    }

    fn played(&mut self, start_ms: u64) {
        if self.from_ms.is_some_and(|from| start_ms >= from + RECOVERED_AFTER_MS) {
            self.reset();
        }
    }

    fn reset(&mut self) {
        (self.attempts, self.from_ms) = (0, None);
    }
}

fn bump_epoch(epoch: &AtomicU64, known: u64) -> u64 {
    match epoch.compare_exchange(known, known + 1, Relaxed, Relaxed) {
        Ok(_) => known + 1,
        Err(actual) => actual,
    }
}

struct Chunk {
    samples: Vec<f32>,
    start_ms: u64,
    epoch: u64,
    rate: u32,
    channels: u16,
    gain: f32,
    end: bool,
}

enum Cmd {
    Load {
        video_id: String,
        generation: u64,
        epoch: u64,
        retry: u32,
    },
    Reopen {
        video_id: String,
        generation: u64,
        retry: u32,
    },
    Opened(Track),
    Failed {
        generation: u64,
        message: ytm::StreamError,
    },
    Seek {
        ms: u64,
        epoch: u64,
    },
}

#[derive(Default)]
struct Window {
    start: u64,
    bytes: VecDeque<u8>,
    reader: u64,
}

impl Window {
    fn end(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }
}

struct Fetch {
    window: Mutex<Window>,
    changed: Condvar,
    len: u64,
    failed: AtomicBool,
    state: Arc<StreamState>,
}

impl Fetch {
    fn start(yt: &ytm::Client, url: String, len: u64, state: Arc<StreamState>) -> Arc<Fetch> {
        let (agent, user_agent) = (yt.agent.clone(), yt.player_agent());
        let window = Window {
            bytes: VecDeque::with_capacity(len.min(WINDOW_BYTES) as usize),
            ..Window::default()
        };
        let fetch = Arc::new(Fetch {
            window: Mutex::new(window),
            changed: Condvar::new(),
            len,
            failed: AtomicBool::new(false),
            state,
        });
        let worker = fetch.clone();
        std::thread::spawn(move || {
            let complete = worker.download(&agent, &url, &user_agent);
            worker.failed.store(!complete, Relaxed);
            worker.changed.notify_all();
        });
        fetch
    }

    fn current(&self) -> bool {
        self.state.live()
    }

    fn next_range(&self) -> Option<u64> {
        let windowed = self.len > WINDOW_BYTES;
        let mut window = self.window.lock().unwrap();
        while self.current() {
            if windowed {
                if window.reader < window.start || window.reader > window.end() + RANGE_BYTES {
                    window.bytes.clear();
                    window.start = window.reader;
                }
                let played = window
                    .reader
                    .saturating_sub(window.start + KEPT_BEHIND)
                    .min(window.bytes.len() as u64);
                window.bytes.drain(..played as usize);
                window.start += played;
            }
            let end = window.end();
            if end < self.len && (!windowed || end < window.reader + BUFFERED_AHEAD) {
                return Some(end);
            }
            if !windowed {
                return None;
            }
            window = self.changed.wait_timeout(window, WINDOW_POLL).unwrap().0;
        }
        None
    }

    fn download(&self, agent: &ureq::Agent, url: &str, user_agent: &str) -> bool {
        let mut stalls = 0;
        let mut block = [0u8; 16 * 1024];
        while let Some(from) = self.next_range() {
            let mut at = from;
            let to = (from + RANGE_BYTES).min(self.len) - 1;
            let request = agent.get(&format!("{url}&range={from}-{to}")).set("User-Agent", user_agent);
            if let Ok(response) = request.call() {
                let mut body = response.into_reader();
                while let Ok(read) = body.read(&mut block) {
                    if read == 0 || !self.current() {
                        break;
                    }
                    at += read as u64;
                    self.state.buffered.store((at * 1000 / self.len) as u32, Relaxed);
                    self.window.lock().unwrap().bytes.extend(&block[..read]);
                    self.changed.notify_all();
                }
            }
            if at > from {
                stalls = 0;
                continue;
            }
            stalls += 1;
            if stalls >= MAX_STALLS {
                return false;
            }
            std::thread::sleep(Duration::from_millis(400 * stalls as u64));
        }
        true
    }
}

struct Reader {
    fetch: Arc<Fetch>,
    at: u64,
    seekable: Arc<AtomicBool>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.fetch.state.cancelled.store(true, Relaxed);
        self.fetch.changed.notify_all();
    }
}

impl Read for Reader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut window = self.fetch.window.lock().unwrap();
        loop {
            window.reader = self.at;
            if self.at >= window.start && self.at < window.end() {
                let offset = (self.at - window.start) as usize;
                let mut count = 0;
                for (slot, byte) in out.iter_mut().zip(window.bytes.range(offset..)) {
                    *slot = *byte;
                    count += 1;
                }
                self.at += count as u64;
                window.reader = self.at;
                drop(window);
                self.fetch.changed.notify_all();
                return Ok(count);
            }
            if !self.fetch.current() {
                return Err(io::Error::other("cancelled"));
            }
            if self.at >= self.fetch.len {
                return Ok(0);
            }
            if self.fetch.failed.load(Relaxed) {
                return Err(io::Error::other("The connection was lost while streaming"));
            }
            self.fetch.changed.notify_all();
            window = self.fetch.changed.wait_timeout(window, WINDOW_POLL).unwrap().0;
        }
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(offset) => offset as i64,
            SeekFrom::Current(delta) => self.at as i64 + delta,
            SeekFrom::End(delta) => self.fetch.len as i64 + delta,
        };
        self.at = target.clamp(0, self.fetch.len as i64) as u64;
        Ok(self.at)
    }
}

impl MediaSource for Reader {
    fn is_seekable(&self) -> bool {
        self.seekable.load(Relaxed)
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.fetch.len)
    }
}

struct Track {
    video_id: String,
    generation: u64,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    id: u32,
    time_base: Option<TimeBase>,
    buffer: Option<SampleBuffer<f32>>,
    trim_ms: Option<u64>,
    finished: bool,
    gain: f32,
    state: Arc<StreamState>,
}

impl Track {
    fn open(yt: &ytm::Client, urls: &Urls, video_id: &str, generation: u64) -> Result<Track, String> {
        Self::open_if(yt, urls, video_id, generation, &(Arc::new(|| true) as Gate))
            .map_err(|error| error.message)?
            .ok_or_else(|| "Stream resolution was cancelled".to_owned())
    }

    fn open_if(yt: &ytm::Client, urls: &Urls, video_id: &str, generation: u64, gate: &Gate) -> Result<Option<Track>, ytm::StreamError> {
        let current = || gate();
        let Some(mut stream) = resolve_if(yt, urls, video_id, &current)? else {
            return Ok(None);
        };
        if !current() {
            return Ok(None);
        }
        let fallback = stream.fallback.take();
        match Self::open_stream(yt, stream, video_id, generation, StreamState::new(gate.clone())) {
            Ok(track) if current() => Ok(Some(track)),
            Ok(_) => Ok(None),
            Err(_) if !current() => Ok(None),
            Err(message) => match fallback {
                Some(aac) if current() => Self::open_stream(yt, *aac, video_id, generation, StreamState::new(gate.clone()))
                    .map(Some)
                    .map_err(Into::into),
                Some(_) => Ok(None),
                None => Err(message.into()),
            },
        }
    }

    fn open_stream(
        yt: &ytm::Client,
        stream: ytm::Stream,
        video_id: &str,
        generation: u64,
        state: Arc<StreamState>,
    ) -> Result<Track, String> {
        let ytm::Stream {
            url,
            len,
            duration_ms,
            opus,
            gain,
            ..
        } = stream;
        state.duration_ms.store(duration_ms, Relaxed);
        let seekable = Arc::new(AtomicBool::new(false));
        let fetch = Fetch::start(yt, url, len, state.clone());
        let reader = Reader {
            fetch,
            at: 0,
            seekable: seekable.clone(),
        };
        let source = MediaSourceStream::new(Box::new(reader), Default::default());
        let mut hint = Hint::new();
        hint.with_extension(if opus { "webm" } else { "m4a" });
        let format = symphonia::default::get_probe()
            .format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
            .map_err(|e| e.to_string())?
            .format;
        seekable.store(true, Relaxed);
        let track = format.default_track().ok_or("This stream has no audio track")?;
        let (id, time_base) = (track.id, track.codec_params.time_base);
        let options = DecoderOptions::default();
        let decoder: Box<dyn Decoder> = if opus {
            Box::new(OpusStream::try_new(&track.codec_params, &options).map_err(|e| e.to_string())?)
        } else {
            symphonia::default::get_codecs()
                .make(&track.codec_params, &options)
                .map_err(|e| e.to_string())?
        };
        Ok(Track {
            video_id: video_id.to_owned(),
            generation,
            format,
            decoder,
            id,
            time_base,
            buffer: None,
            trim_ms: None,
            finished: false,
            gain,
            state,
        })
    }

    fn next_chunk(&mut self, epoch: u64) -> Result<Option<Chunk>, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(DecodeError::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id() != self.id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(DecodeError::DecodeError(_)) => continue,
                Err(e) => return Err(e.to_string()),
            };
            let spec = *decoded.spec();
            let channels = spec.channels.count();
            let buffer = match &mut self.buffer {
                Some(buffer) if buffer.capacity() >= decoded.frames() * channels => buffer,
                slot => slot.insert(SampleBuffer::new(decoded.frames() as u64, spec)),
            };
            buffer.copy_interleaved_ref(decoded);
            let time = self.time_base.map(|base| base.calc_time(packet.ts()));
            let mut start_ms = time.map_or(0, |t| t.seconds * 1000 + (t.frac * 1000.0) as u64);
            let samples = buffer.samples();
            let mut from = 0;
            if let Some(target) = self.trim_ms {
                let end_ms = start_ms + (samples.len() / channels) as u64 * 1000 / spec.rate as u64;
                if end_ms <= target {
                    continue;
                }
                self.trim_ms = None;
                if start_ms < target {
                    from = ((target - start_ms) * spec.rate as u64 / 1000) as usize * channels;
                    start_ms = target;
                }
            }
            return Ok(Some(Chunk {
                samples: samples[from.min(samples.len())..].to_vec(),
                start_ms,
                epoch,
                rate: spec.rate,
                channels: spec.channels.count() as u16,
                gain: self.gain,
                end: false,
            }));
        }
    }

    fn seek(&mut self, ms: u64) -> Result<(), String> {
        let from = ms.saturating_sub(PRE_ROLL_MS);
        let time = Time::new(from / 1000, (from % 1000) as f64 / 1000.0);
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.id),
                },
            )
            .map_err(|error| error.to_string())?;
        self.decoder.reset();
        self.trim_ms = self.time_base.map(|_| ms);
        self.finished = false;
        Ok(())
    }
}

fn cached(urls: &Urls, video_id: &str) -> bool {
    urls.lock()
        .unwrap()
        .get(video_id)
        .is_some_and(|(at, _)| at.elapsed() < URL_LIFETIME)
}

fn resolve_if(yt: &ytm::Client, urls: &Urls, video_id: &str, current: &impl Fn() -> bool) -> Result<Option<ytm::Stream>, ytm::StreamError> {
    if !current() {
        return Ok(None);
    }
    if let Some((at, stream)) = urls.lock().unwrap().get(video_id)
        && at.elapsed() < URL_LIFETIME
    {
        return Ok(Some(stream.clone()));
    }
    let Some(stream) = yt.stream_if_current(video_id, current)? else {
        return Ok(None);
    };
    if !current() {
        return Ok(None);
    }
    let mut urls = urls.lock().unwrap();
    if !current() {
        return Ok(None);
    }
    if urls.len() >= URL_CACHE_ENTRIES {
        urls.clear();
    }
    urls.insert(video_id.to_owned(), (Instant::now(), stream.clone()));
    Ok(Some(stream))
}

struct PcmSource {
    chunks: Chunks,
    samples: Vec<f32>,
    at: usize,
    rate: u32,
    channels: u16,
    starved: Option<Instant>,
    track_gain: f32,
    epoch: u64,
    silent: bool,
    level: f32,
    target: f32,
    step: f32,
    shared: Arc<Shared>,
    wake: Wake,
}

impl PcmSource {
    fn new(chunks: Chunks, shared: Arc<Shared>, wake: Wake) -> Self {
        let carried = shared
            .carry
            .lock()
            .unwrap()
            .take()
            .filter(|carry| carry.epoch == shared.epoch.load(Relaxed));
        let mut source = Self {
            chunks,
            samples: vec![0.0; SILENCE_SAMPLES],
            at: 0,
            rate: 44_100,
            channels: 2,
            starved: None,
            track_gain: 1.0,
            epoch: 0,
            silent: true,
            level: 1.0,
            target: 1.0,
            step: 0.0,
            shared,
            wake,
        };
        if let Some(carry) = carried {
            source.samples = carry.samples;
            source.rate = carry.rate;
            source.channels = carry.channels;
            source.track_gain = carry.gain;
            source.epoch = carry.epoch;
            source.silent = false;
            source.level = 0.0;
            source.aim();
        }
        source
    }

    fn aim(&mut self) {
        let fading = self.shared.fading_out.load(Relaxed);
        let gain = if self.shared.even_volume.load(Relaxed) {
            self.track_gain
        } else {
            1.0
        };
        self.target = if fading { 0.0 } else { gain };
        let ramp_ms = if fading {
            self.shared.fade_ms.load(Relaxed).max(RAMP_MS)
        } else {
            RAMP_MS
        };
        let ramp_samples = (self.rate as u64 * self.channels as u64 * ramp_ms as u64 / 1000).max(1);
        self.step = 1.0 / ramp_samples as f32;
    }

    fn refill(&mut self) {
        let was_silent = self.silent;
        self.refill_samples();
        self.silent = self.starved.is_some();
        self.aim();
        if was_silent && !self.silent && !self.shared.fading_out.load(Relaxed) {
            self.level = self.target;
        }
    }

    fn refill_samples(&mut self) {
        self.at = 0;
        while let Ok(chunk) = self.chunks.lock().unwrap().try_recv() {
            if chunk.epoch != self.shared.epoch.load(Relaxed) {
                continue;
            }
            if chunk.end {
                self.starved = None;
                self.shared.buffering.store(false, Relaxed);
                self.shared.ended.store(true, Relaxed);
                (self.wake)();
                break;
            }
            if chunk.samples.is_empty() {
                continue;
            }
            self.starved = None;
            self.shared.buffering.store(false, Relaxed);
            self.shared.position_ms.store(chunk.start_ms, Relaxed);
            #[cfg(feature = "capture")]
            if let Some(pressed) = self.shared.play_pressed.lock().unwrap().take() {
                crate::phase(&format!(
                    "play to first sample took {:.0} ms",
                    pressed.elapsed().as_secs_f32() * 1000.0
                ));
            }
            self.epoch = chunk.epoch;
            self.rate = chunk.rate;
            self.channels = chunk.channels;
            self.track_gain = chunk.gain;
            self.samples = chunk.samples;
            return;
        }
        self.samples.clear();
        self.samples.resize(SILENCE_SAMPLES, 0.0);
        let since = *self.starved.get_or_insert_with(Instant::now);
        if since.elapsed() >= STALL_AFTER && !self.shared.paused.load(Relaxed) && !self.shared.buffering.swap(true, Relaxed) {
            (self.wake)();
        }
    }
}

impl Drop for PcmSource {
    fn drop(&mut self) {
        if !self.silent && self.at < self.samples.len() {
            *self.shared.carry.lock().unwrap() = Some(Carry {
                samples: self.samples.split_off(self.at),
                rate: self.rate,
                channels: self.channels,
                gain: self.track_gain,
                epoch: self.epoch,
            });
        }
    }
}

impl Iterator for PcmSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.samples.len() {
            self.refill();
        }
        let sample = self.samples[self.at];
        self.at += 1;
        if self.level != self.target {
            self.level = if self.level < self.target {
                (self.level + self.step).min(self.target)
            } else {
                (self.level - self.step).max(self.target)
            };
        }
        Some(sample * self.level)
    }
}

impl rodio::Source for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        Some(self.samples.len())
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

fn spawn_open(
    video_id: String,
    generation: u64,
    retry: u32,
    shared: &Arc<Shared>,
    replies: &Sender<Cmd>,
    yt: &Arc<ytm::Client>,
    urls: &Urls,
) {
    let (replies, shared, yt, urls) = (replies.clone(), shared.clone(), yt.clone(), urls.clone());
    std::thread::spawn(move || {
        let gate: Gate = {
            let shared = shared.clone();
            Arc::new(move || shared.generation.load(Relaxed) == generation)
        };
        let mut attempt = retry;
        let opened = loop {
            if !gate() {
                return;
            }
            if let Some(delay) = retry_delay(attempt) {
                std::thread::sleep(delay);
                if !gate() {
                    return;
                }
            }
            let opened = Track::open_if(&yt, &urls, &video_id, generation, &gate).or_else(|message| {
                if message.unavailable {
                    return Err(message);
                }
                urls.lock().unwrap().remove(&video_id);
                if gate() && yt.refresh_clients() {
                    Track::open_if(&yt, &urls, &video_id, generation, &gate)
                } else {
                    Err(message)
                }
            });
            attempt += 1;
            if opened.is_ok() || opened.as_ref().is_err_and(|error| error.unavailable) || retry_delay(attempt).is_none() {
                break opened;
            }
        };
        if !gate() {
            return;
        }
        let reply = match opened {
            Ok(Some(track)) => Cmd::Opened(track),
            Ok(None) => return,
            Err(message) => {
                urls.lock().unwrap().remove(&video_id);
                Cmd::Failed { generation, message }
            }
        };
        let _ = replies.send(reply);
    });
}

struct FailedSeek {
    video_id: String,
    generation: u64,
    ms: u64,
    message: String,
}

fn decode_loop(
    commands: Receiver<Cmd>,
    replies: Sender<Cmd>,
    pcm: SyncSender<Chunk>,
    shared: Arc<Shared>,
    yt: Arc<ytm::Client>,
    urls: Urls,
    wake: Wake,
) {
    let mut track: Option<Track> = None;
    let mut pending: Option<Chunk> = None;
    let mut resume: Option<u64> = None;
    let mut epoch = 0;
    let mut recovery = Recovery::new();
    loop {
        if let Some(chunk) = pending.take() {
            match pcm.try_send(chunk) {
                Ok(()) => {}
                Err(TrySendError::Full(chunk)) => pending = Some(chunk),
                Err(TrySendError::Disconnected(_)) => return,
            }
        }
        if let Some(playing) = &track {
            shared.buffered.store(playing.state.buffered.load(Relaxed), Relaxed);
        }
        let decoding = track.as_ref().is_some_and(|t| !t.finished);
        let command = if pending.is_some() {
            let wait = if shared.paused.load(Relaxed) { PAUSED_POLL } else { FULL_POLL };
            match commands.recv_timeout(wait) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else if decoding {
            match commands.try_recv() {
                Ok(command) => Some(command),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else {
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        };
        let current = |generation: u64| shared.generation.load(Relaxed) == generation;
        let mut failed_seek = None;
        match command {
            Some(Cmd::Load {
                video_id,
                generation,
                epoch: started,
                retry,
            }) if current(generation) => {
                recovery.reset();
                (track, pending, resume, epoch) = (None, None, None, started);
                spawn_open(video_id, generation, retry, &shared, &replies, &yt, &urls);
            }
            Some(Cmd::Reopen {
                video_id,
                generation,
                retry,
            }) if current(generation) => {
                (track, pending) = (None, None);
                spawn_open(video_id, generation, retry, &shared, &replies, &yt, &urls);
            }
            Some(Cmd::Opened(mut opened)) if current(opened.generation) => {
                shared.duration_ms.store(opened.state.duration_ms.load(Relaxed), Relaxed);
                if let Some(ms) = resume.take()
                    && let Err(message) = opened.seek(ms)
                {
                    failed_seek = Some(FailedSeek {
                        video_id: opened.video_id.clone(),
                        generation: opened.generation,
                        ms,
                        message,
                    });
                } else {
                    track = Some(opened);
                    shared.loading.store(false, Relaxed);
                    wake();
                }
            }
            Some(Cmd::Failed { generation, message }) if current(generation) => {
                shared.failed.store(true, Relaxed);
                *shared.error.lock().unwrap() = Some(message);
                shared.loading.store(false, Relaxed);
                wake();
            }
            Some(Cmd::Seek { ms, epoch: flushed }) => {
                (pending, epoch) = (None, flushed);
                match &mut track {
                    Some(track) => {
                        if let Err(message) = track.seek(ms) {
                            failed_seek = Some(FailedSeek {
                                video_id: track.video_id.clone(),
                                generation: track.generation,
                                ms,
                                message,
                            });
                        }
                    }
                    None => resume = Some(ms),
                }
            }
            _ => {}
        }
        if let Some(failure) = failed_seek {
            (track, pending) = (None, None);
            if current(failure.generation) {
                if recovery.begin(failure.ms) {
                    resume = Some(failure.ms);
                    shared.loading.store(true, Relaxed);
                    let _ = replies.send(Cmd::Reopen {
                        video_id: failure.video_id,
                        generation: failure.generation,
                        retry: 0,
                    });
                } else {
                    shared.failed.store(true, Relaxed);
                    *shared.error.lock().unwrap() = Some(format!("Could not jump to that position: {}", failure.message).into());
                    shared.loading.store(false, Relaxed);
                }
                wake();
            }
            continue;
        }
        if pending.is_some() {
            continue;
        }
        let Some(playing) = track.as_mut().filter(|t| !t.finished) else {
            continue;
        };
        match playing.next_chunk(epoch) {
            Ok(Some(chunk)) => {
                recovery.played(chunk.start_ms);
                pending = Some(chunk);
            }
            Ok(None) => {
                playing.finished = true;
                pending = Some(Chunk {
                    samples: Vec::new(),
                    start_ms: 0,
                    epoch,
                    rate: 0,
                    channels: 0,
                    gain: 1.0,
                    end: true,
                });
            }
            Err(message) => {
                if current(playing.generation) {
                    urls.lock().unwrap().remove(&playing.video_id);
                    let resume_ms = shared.position_ms.load(Relaxed);
                    if recovery.begin(resume_ms) {
                        epoch = bump_epoch(&shared.epoch, epoch);
                        resume = Some(resume_ms);
                        shared.loading.store(true, Relaxed);
                        let _ = replies.send(Cmd::Reopen {
                            video_id: playing.video_id.clone(),
                            generation: playing.generation,
                            retry: 1,
                        });
                    } else {
                        shared.failed.store(true, Relaxed);
                        *shared.error.lock().unwrap() = Some(message.into());
                    }
                    wake();
                }
                track = None;
            }
        }
    }
}

fn default_device() -> Option<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    rodio::cpal::default_host().default_output_device()?.name().ok()
}

enum Order {
    Play,
    Pause,
    Lost(u64),
    Quit,
}

enum Event {
    Opened(rodio::mixer::Mixer),
    Closed,
    Failed,
}

type Guard = Box<dyn std::any::Any>;

trait Backend: Send + 'static {
    fn open(&mut self, lost: Arc<dyn Fn() + Send + Sync>) -> Option<(rodio::mixer::Mixer, Guard)>;
    fn default_device(&mut self) -> Option<String>;
}

struct SystemOutput;

impl Backend for SystemOutput {
    fn open(&mut self, lost: Arc<dyn Fn() + Send + Sync>) -> Option<(rodio::mixer::Mixer, Guard)> {
        let notice_loss = move |error| {
            if matches!(error, rodio::cpal::StreamError::DeviceNotAvailable) {
                lost();
            }
        };
        let stream = rodio::OutputStreamBuilder::from_default_device()
            .and_then(|device| device.with_error_callback(notice_loss).open_stream_or_fallback())
            .or_else(|_| rodio::OutputStreamBuilder::open_default_stream());
        stream.ok().map(|mut stream| {
            stream.log_on_drop(false);
            (stream.mixer().clone(), Box::new(stream) as Guard)
        })
    }

    fn default_device(&mut self) -> Option<String> {
        default_device()
    }
}

#[derive(Clone, Copy)]
struct Timing {
    release_after: Duration,
    poll: Duration,
}

const SYSTEM_TIMING: Timing = Timing {
    release_after: RELEASE_AFTER,
    poll: DEVICE_POLL,
};

struct Output {
    orders: Sender<Order>,
    events: Receiver<Event>,
}

impl Output {
    fn start(backend: impl Backend, timing: Timing, wake: Wake) -> Self {
        let (orders, inbox) = mpsc::channel();
        let (outbox, events) = mpsc::channel();
        let loop_back = orders.clone();
        std::thread::spawn(move || host_output(backend, timing, inbox, loop_back, outbox, wake));
        Self { orders, events }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Quit);
    }
}

fn host_output(
    mut backend: impl Backend,
    timing: Timing,
    inbox: Receiver<Order>,
    loop_back: Sender<Order>,
    outbox: Sender<Event>,
    wake: Wake,
) {
    let mut held: Option<Guard> = None;
    let mut generation = 0u64;
    let mut active = false;
    let mut idle_since: Option<Instant> = None;
    let mut device: Option<String> = None;
    let mut probe_at = Instant::now();
    let tell = |event: Event| {
        let _ = outbox.send(event);
        wake();
    };
    loop {
        let received = if held.is_some() {
            let next = idle_since.map_or(probe_at, |since| (since + timing.release_after).min(probe_at));
            inbox.recv_timeout(next.saturating_duration_since(Instant::now()))
        } else {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let mut open_now = false;
        match received {
            Ok(Order::Play) => {
                active = true;
                idle_since = None;
                open_now = held.is_none();
            }
            Ok(Order::Pause) => {
                active = false;
                if held.is_some() && idle_since.is_none() {
                    idle_since = Some(Instant::now());
                }
            }
            Ok(Order::Lost(seen)) if seen == generation && held.is_some() => {
                held = None;
                tell(Event::Closed);
                open_now = active;
            }
            Ok(Order::Lost(_)) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Order::Quit) | Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        if held.is_some() {
            if idle_since.is_some_and(|since| now >= since + timing.release_after) {
                held = None;
                idle_since = None;
                tell(Event::Closed);
            } else if now >= probe_at {
                probe_at = now + timing.poll;
                if backend.default_device() != device {
                    held = None;
                    tell(Event::Closed);
                    open_now = active;
                }
            }
        }
        if open_now {
            generation += 1;
            let (seen, sender) = (generation, Mutex::new(loop_back.clone()));
            let lost = Arc::new(move || {
                let _ = sender.lock().unwrap().send(Order::Lost(seen));
            });
            match backend.open(lost) {
                Some((mixer, guard)) => {
                    held = Some(guard);
                    device = backend.default_device();
                    probe_at = Instant::now() + timing.poll;
                    idle_since = (!active).then(Instant::now);
                    tell(Event::Opened(mixer));
                }
                None => tell(Event::Failed),
            }
        }
    }
}

#[derive(Clone)]
pub struct Status(Arc<Shared>);

impl Status {
    pub fn paused(&self) -> bool {
        self.0.paused.load(Relaxed)
    }

    pub fn position_ms(&self) -> u64 {
        self.0.position_ms.load(Relaxed)
    }

    pub fn duration_ms(&self) -> u64 {
        self.0.duration_ms.load(Relaxed)
    }

    pub fn buffered(&self) -> f32 {
        self.0.buffered.load(Relaxed) as f32 / 1000.0
    }

    pub fn loading(&self) -> bool {
        self.0.loading.load(Relaxed) || (self.0.buffering.load(Relaxed) && !self.0.paused.load(Relaxed))
    }

    pub fn failed(&self) -> bool {
        self.0.failed.load(Relaxed)
    }
}

pub struct Player {
    commands: Sender<Cmd>,
    shared: Arc<Shared>,
    sink: Option<rodio::Sink>,
    chunks: Chunks,
    wake: Wake,
    volume: f32,
    wanted_paused: AtomicBool,
    output: Option<Output>,
    no_output: bool,
    yt: Arc<ytm::Client>,
    urls: Urls,
}

impl Player {
    pub fn new(yt: Arc<ytm::Client>, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let wake: Wake = Arc::new(wake);
        let shared = Arc::new(Shared::default());
        shared.paused.store(true, Relaxed);
        shared.even_volume.store(true, Relaxed);
        let urls = Urls::default();
        let (commands, inbox) = mpsc::channel();
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let worker = (commands.clone(), shared.clone(), yt.clone(), urls.clone(), wake.clone());
        std::thread::spawn(move || decode_loop(inbox, worker.0, pcm, worker.1, worker.2, worker.3, worker.4));
        Self {
            commands,
            shared,
            sink: None,
            chunks: Arc::new(Mutex::new(chunks)),
            wake,
            volume: if cfg!(feature = "capture") { 0.0 } else { 1.0 },
            wanted_paused: AtomicBool::new(true),
            output: None,
            no_output: true,
            yt,
            urls,
        }
    }

    pub fn status(&self) -> Status {
        Status(self.shared.clone())
    }

    pub fn use_system_output(&mut self) {
        self.attach_output(SystemOutput, SYSTEM_TIMING);
    }

    fn attach_output(&mut self, backend: impl Backend, timing: Timing) {
        self.output = Some(Output::start(backend, timing, self.wake.clone()));
        self.no_output = false;
    }

    pub fn service(&mut self) {
        while let Some(event) = self.output.as_ref().and_then(|output| output.events.try_recv().ok()) {
            match event {
                Event::Opened(mixer) => {
                    self.no_output = false;
                    self.connect(&mixer);
                }
                Event::Closed => self.sink = None,
                Event::Failed => {
                    self.no_output = true;
                    self.sink = None;
                    self.shared.paused.store(true, Relaxed);
                    self.fail(NO_OUTPUT);
                }
            }
        }
    }

    fn connect(&mut self, mixer: &rodio::mixer::Mixer) {
        self.sink = None;
        let sink = rodio::Sink::connect_new(mixer);
        sink.pause();
        sink.set_volume(self.volume * self.volume);
        sink.append(PcmSource::new(self.chunks.clone(), self.shared.clone(), self.wake.clone()));
        let paused = self.wanted_paused.load(Relaxed);
        self.shared.paused.store(paused, Relaxed);
        if !paused {
            sink.play();
        }
        self.sink = Some(sink);
    }

    fn fail(&self, message: &str) {
        *self.shared.error.lock().unwrap() = Some(message.to_owned().into());
        (self.wake)();
    }

    pub fn load(&self, video_id: &str) {
        let generation = self.shared.generation.fetch_add(1, Relaxed) + 1;
        let epoch = self.shared.epoch.fetch_add(1, Relaxed) + 1;
        self.shared.position_ms.store(0, Relaxed);
        self.shared.duration_ms.store(0, Relaxed);
        self.shared.buffered.store(0, Relaxed);
        self.shared.ended.store(false, Relaxed);
        self.shared.loading.store(true, Relaxed);
        self.shared.failed.store(false, Relaxed);
        self.shared.buffering.store(false, Relaxed);
        self.shared.error.lock().unwrap().take();
        let _ = self.commands.send(Cmd::Load {
            video_id: video_id.to_owned(),
            generation,
            epoch,
            retry: 0,
        });
        self.set_paused(false);
    }

    pub fn preload(&self, video_id: &str) {
        if cached(&self.urls, video_id) {
            return;
        }
        let (yt, urls, video_id, shared) = (self.yt.clone(), self.urls.clone(), video_id.to_owned(), self.shared.clone());
        let generation = shared.generation.load(Relaxed);
        std::thread::spawn(move || resolve_if(&yt, &urls, &video_id, &|| shared.generation.load(Relaxed) == generation));
    }

    pub fn seek(&self, ms: u64) {
        let epoch = self.shared.epoch.fetch_add(1, Relaxed) + 1;
        self.shared.position_ms.store(ms, Relaxed);
        self.shared.ended.store(false, Relaxed);
        let _ = self.commands.send(Cmd::Seek { ms, epoch });
    }

    pub fn set_paused(&self, paused: bool) {
        self.wanted_paused.store(paused, Relaxed);
        #[cfg(feature = "capture")]
        if !paused && self.shared.paused.load(Relaxed) {
            self.shared.play_pressed.lock().unwrap().get_or_insert_with(Instant::now);
        }
        self.shared.paused.store(paused || self.no_output, Relaxed);
        if let Some(output) = &self.output {
            let _ = output.orders.send(if paused { Order::Pause } else { Order::Play });
        }
        if let Some(sink) = &self.sink {
            if paused { sink.pause() } else { sink.play() }
        }
    }

    pub fn paused(&self) -> bool {
        self.shared.paused.load(Relaxed)
    }

    pub fn set_volume(&mut self, volume: f32) {
        #[cfg(feature = "capture")]
        let volume = {
            let _ = volume;
            0.0
        };
        self.volume = volume;
        if let Some(sink) = &self.sink {
            sink.set_volume(volume * volume);
        }
    }

    pub fn set_even_volume(&self, even: bool) {
        self.shared.even_volume.store(even, Relaxed);
    }

    pub fn fade_out(&self, over: Duration) {
        self.shared.fade_ms.store(over.as_millis() as u32, Relaxed);
        self.shared.fading_out.store(true, Relaxed);
    }

    pub fn restore_level(&self) {
        self.shared.fading_out.store(false, Relaxed);
    }

    pub fn failed(&self) -> bool {
        self.shared.failed.load(Relaxed)
    }

    pub fn loading(&self) -> bool {
        self.shared.loading.load(Relaxed)
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn position_ms(&self) -> u64 {
        self.shared.position_ms.load(Relaxed)
    }

    #[cfg(test)]
    pub fn pretend_to_play(&self) {
        self.shared.paused.store(false, Relaxed);
    }

    #[cfg(test)]
    pub fn fading(&self) -> bool {
        self.shared.fading_out.load(Relaxed)
    }

    #[cfg(test)]
    pub fn end_at(&self, position_ms: u64) {
        self.shared.position_ms.store(position_ms, Relaxed);
        self.shared.ended.store(true, Relaxed);
        (self.wake)();
    }

    #[cfg(test)]
    pub fn fail_unavailable(&self, message: &str) {
        *self.shared.error.lock().unwrap() = Some(ytm::StreamError {
            message: message.to_owned(),
            unavailable: true,
        });
        (self.wake)();
    }

    pub fn take_ended(&self) -> bool {
        self.shared.ended.swap(false, Relaxed)
    }

    pub fn take_error(&self) -> Option<ytm::StreamError> {
        self.shared.error.lock().unwrap().take()
    }
}

pub fn selftest(query: &str) -> Result<String, String> {
    let started = Instant::now();
    let yt = ytm::Client::new(String::new());
    let song = yt.search(query)?.songs().into_iter().next().ok_or("search returned no songs")?;
    let searched = started.elapsed();
    let radio = yt.radio(&song.video_id)?;
    let opening = Instant::now();
    let mut track = Track::open(&yt, &Urls::default(), &song.video_id, 0)?;
    let opened = opening.elapsed();
    let mut frames = 0u64;
    let mut peak = 0f32;
    let mut rate = 0;
    while frames < 3 * 44_100 {
        let chunk = track.next_chunk(0)?.ok_or("stream ended early")?;
        frames += (chunk.samples.len() / chunk.channels.max(1) as usize) as u64;
        peak = chunk.samples.iter().fold(peak, |peak, sample| peak.max(sample.abs()));
        rate = chunk.rate;
    }
    if peak <= 0.001 {
        return Err("decoded audio is silent".to_owned());
    }
    let duration = track.state.duration_ms.load(Relaxed);
    let far = if duration > SELFTEST_FAR_SEEK_MS + 60_000 {
        SELFTEST_FAR_SEEK_MS
    } else {
        60_000
    };
    let seeking = Instant::now();
    for target in [60_000, 5_000, far, 5_000] {
        track.seek(target)?;
        let landed = track.next_chunk(0)?.ok_or("seek ran past the end")?.start_ms;
        if landed.abs_diff(target) > 1000 {
            return Err(format!("seek to {target} ms landed at {landed} ms"));
        }
    }
    Ok(format!(
        "ok: \"{}\" by {} | search {searched:.0?} | open {opened:.0?} | {rate} Hz, peak {peak:.2} | seeks to 60s, 5s, {}s, 5s in {:.0?} | radio {} tracks | duration {duration} ms",
        song.title,
        song.subtitle,
        far / 1000,
        seeking.elapsed(),
        radio.len(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_preload_does_not_resolve_or_cache_a_stream() {
        let yt = ytm::Client::new(String::new());
        let urls = Urls::default();
        assert!(resolve_if(&yt, &urls, "stale", &|| false).unwrap().is_none());
        assert!(urls.lock().unwrap().is_empty());
    }

    #[test]
    fn retries_back_off_and_stop() {
        assert_eq!(retry_delay(0), None);
        assert_eq!(retry_delay(1), Some(Duration::from_secs(1)));
        assert_eq!(retry_delay(LOAD_RETRIES), Some(Duration::from_secs(4)));
        assert_eq!(retry_delay(LOAD_RETRIES + 1), None);
    }

    #[test]
    fn a_reopened_output_keeps_playing_the_queued_audio() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let chunks: Chunks = Arc::new(Mutex::new(chunks));
        let open = || PcmSource::new(chunks.clone(), shared.clone(), Arc::new(|| {}));
        let queue = |start_ms| {
            let chunk = Chunk {
                samples: vec![0.5; 4],
                start_ms,
                epoch: 0,
                rate: 48_000,
                channels: 2,
                gain: 1.0,
                end: false,
            };
            pcm.try_send(chunk).is_ok()
        };
        assert!(queue(1000) && queue(2000));
        let mut first = open();
        assert_eq!(first.by_ref().take(SILENCE_SAMPLES + 4).filter(|sample| *sample == 0.5).count(), 4);
        drop(first);
        let mut second = open();
        assert_eq!(second.by_ref().take(SILENCE_SAMPLES + 4).filter(|sample| *sample == 0.5).count(), 4);
        assert_eq!(shared.position_ms.load(Relaxed), 2000);
        assert!(queue(3000));
    }

    fn lone_chunk(epoch: u64, start_ms: u64) -> Chunk {
        Chunk {
            samples: vec![0.5; 4],
            start_ms,
            epoch,
            rate: 48_000,
            channels: 2,
            gain: 1.0,
            end: false,
        }
    }

    #[test]
    fn each_track_keeps_its_own_gain_and_the_switch_works_while_playing() {
        let shared = Arc::new(Shared::default());
        shared.even_volume.store(true, Relaxed);
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let mut source = PcmSource::new(Arc::new(Mutex::new(chunks)), shared.clone(), Arc::new(|| {}));
        let quiet = |gain: f32, start_ms| Chunk {
            samples: vec![1.0; 4_000],
            gain,
            ..lone_chunk(0, start_ms)
        };
        pcm.try_send(quiet(0.5, 0)).unwrap();
        pcm.try_send(quiet(0.25, 100)).unwrap();
        let heard: Vec<f32> = source.by_ref().skip(SILENCE_SAMPLES).take(8_000).collect();
        assert_eq!(heard[0], 0.5);
        assert_eq!(heard[3_999], 0.5);
        assert!(heard[4_000] < 0.5 && heard[4_000] > 0.25);
        assert_eq!(heard[7_999], 0.25);
        shared.even_volume.store(false, Relaxed);
        pcm.try_send(quiet(0.25, 200)).unwrap();
        let after: Vec<f32> = source.by_ref().take(4_000).collect();
        assert_eq!(after[3_999], 1.0);
    }

    #[test]
    fn the_sleep_fade_reaches_silence_and_comes_back_after_restoring() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let mut source = PcmSource::new(Arc::new(Mutex::new(chunks)), shared.clone(), Arc::new(|| {}));
        let loud = |start_ms| Chunk {
            samples: vec![1.0; 9_600],
            ..lone_chunk(0, start_ms)
        };
        pcm.try_send(loud(0)).unwrap();
        pcm.try_send(loud(100)).unwrap();
        pcm.try_send(loud(200)).unwrap();
        assert_eq!(source.by_ref().skip(SILENCE_SAMPLES).take(1).next(), Some(1.0));
        shared.fade_ms.store(50, Relaxed);
        shared.fading_out.store(true, Relaxed);
        let faded: Vec<f32> = source.by_ref().take(9_599 + 9_600).collect();
        assert!(faded[9_599 + 2_000] < 1.0 && faded[9_599 + 2_000] > 0.0);
        assert_eq!(*faded.last().unwrap(), 0.0);
        shared.fading_out.store(false, Relaxed);
        pcm.try_send(loud(300)).unwrap();
        let back: Vec<f32> = source.by_ref().take(9_600 + 500).collect();
        assert_eq!(*back.last().unwrap(), 1.0);
    }

    #[test]
    fn recovery_drops_the_audio_already_queued() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let mut source = PcmSource::new(Arc::new(Mutex::new(chunks)), shared.clone(), Arc::new(|| {}));
        for start in [1000, 1020, 1040] {
            pcm.try_send(lone_chunk(0, start)).unwrap();
        }
        let epoch = bump_epoch(&shared.epoch, 0);
        assert_eq!(epoch, 1);
        pcm.try_send(lone_chunk(epoch, 900)).unwrap();
        assert_eq!(source.by_ref().take(SILENCE_SAMPLES * 2).filter(|sample| *sample == 0.5).count(), 4);
        assert_eq!(shared.position_ms.load(Relaxed), 900);
    }

    #[test]
    fn a_recovery_never_overrides_a_newer_seek_or_load() {
        let epoch = AtomicU64::new(7);
        assert_eq!(bump_epoch(&epoch, 6), 7);
        assert_eq!(epoch.load(Relaxed), 7);
        assert_eq!(bump_epoch(&epoch, 7), 8);
        assert_eq!(epoch.load(Relaxed), 8);
    }

    #[test]
    fn recovery_attempts_are_bounded_and_reset_after_playing_on() {
        let mut recovery = Recovery::new();
        assert!((0..LOAD_RETRIES).all(|_| recovery.begin(10_000)));
        assert!(!recovery.begin(10_000));
        recovery.played(10_000 + RECOVERED_AFTER_MS - 1);
        assert!(!recovery.begin(10_000));
        recovery.played(10_000 + RECOVERED_AFTER_MS);
        assert!(recovery.begin(20_000));
    }

    #[test]
    fn a_stream_is_cancelled_by_its_own_flag_or_its_owner_not_by_other_tracks() {
        let generation = Arc::new(AtomicU64::new(1));
        let gate: Gate = {
            let generation = generation.clone();
            Arc::new(move || generation.load(Relaxed) == 1)
        };
        let (first, second) = (StreamState::new(gate.clone()), StreamState::new(gate));
        assert!(first.live() && second.live());
        first.cancelled.store(true, Relaxed);
        assert!(!first.live() && second.live());
        generation.store(2, Relaxed);
        assert!(!second.live());
    }

    fn idle_fetch(bytes: &[u8], len: u64, state: Arc<StreamState>) -> Arc<Fetch> {
        Arc::new(Fetch {
            window: Mutex::new(Window {
                start: 0,
                bytes: bytes.iter().copied().collect(),
                reader: 0,
            }),
            changed: Condvar::new(),
            len,
            failed: AtomicBool::new(false),
            state,
        })
    }

    #[test]
    fn reading_stops_with_an_error_once_the_stream_is_cancelled() {
        let state = StreamState::new(Arc::new(|| true));
        let mut reader = Reader {
            fetch: idle_fetch(b"abcd", 8, state.clone()),
            at: 0,
            seekable: Arc::default(),
        };
        let mut out = [0u8; 4];
        assert_eq!(reader.read(&mut out).unwrap(), 4);
        state.cancelled.store(true, Relaxed);
        assert!(reader.read(&mut out).is_err());
        assert_eq!(state.buffered.load(Relaxed), 0);
    }

    #[test]
    fn a_dropped_reader_cancels_only_its_own_stream() {
        let (first, second) = (StreamState::new(Arc::new(|| true)), StreamState::new(Arc::new(|| true)));
        let reader = Reader {
            fetch: idle_fetch(b"", 8, first.clone()),
            at: 0,
            seekable: Arc::default(),
        };
        drop(reader);
        assert!(!first.live() && second.live());
    }

    use std::sync::atomic::AtomicUsize;

    type LostNotice = Arc<dyn Fn() + Send + Sync>;

    #[derive(Clone, Default)]
    struct Fake {
        opens: Arc<AtomicUsize>,
        closes: Arc<AtomicUsize>,
        device: Arc<Mutex<Option<String>>>,
        lost: Arc<Mutex<Option<LostNotice>>>,
    }

    struct Held(Arc<AtomicUsize>);

    impl Drop for Held {
        fn drop(&mut self) {
            self.0.fetch_add(1, Relaxed);
        }
    }

    impl Backend for Fake {
        fn open(&mut self, lost: Arc<dyn Fn() + Send + Sync>) -> Option<(rodio::mixer::Mixer, Guard)> {
            self.opens.fetch_add(1, Relaxed);
            *self.lost.lock().unwrap() = Some(lost);
            Some((rodio::mixer::mixer(2, 44_100).0, Box::new(Held(self.closes.clone()))))
        }

        fn default_device(&mut self) -> Option<String> {
            self.device.lock().unwrap().clone()
        }
    }

    const QUICK: Timing = Timing {
        release_after: Duration::from_millis(80),
        poll: Duration::from_millis(20),
    };

    fn fake_output() -> (Output, Fake) {
        let fake = Fake::default();
        (Output::start(fake.clone(), QUICK, Arc::new(|| {})), fake)
    }

    fn next_event(output: &Output) -> Event {
        output.events.recv_timeout(Duration::from_secs(3)).expect("an output event")
    }

    fn opened(fake: &Fake) -> usize {
        fake.opens.load(Relaxed)
    }

    fn closed(fake: &Fake) -> usize {
        fake.closes.load(Relaxed)
    }

    #[test]
    fn the_output_is_released_after_the_pause_delay_and_not_before() {
        let (output, fake) = fake_output();
        assert_eq!(opened(&fake), 0);
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        output.orders.send(Order::Pause).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(closed(&fake), 0);
        assert!(matches!(next_event(&output), Event::Closed));
        assert_eq!((opened(&fake), closed(&fake)), (1, 1));
    }

    #[test]
    fn playing_again_before_the_delay_keeps_the_output() {
        let (output, fake) = fake_output();
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        output.orders.send(Order::Pause).unwrap();
        std::thread::sleep(Duration::from_millis(40));
        output.orders.send(Order::Play).unwrap();
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!((opened(&fake), closed(&fake)), (1, 0));
        assert!(output.events.try_recv().is_err());
    }

    #[test]
    fn a_device_change_while_released_waits_for_the_next_play() {
        let (output, fake) = fake_output();
        *fake.device.lock().unwrap() = Some("Speakers".to_owned());
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        output.orders.send(Order::Pause).unwrap();
        assert!(matches!(next_event(&output), Event::Closed));
        *fake.device.lock().unwrap() = Some("Headphones".to_owned());
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(opened(&fake), 1);
        assert!(output.events.try_recv().is_err());
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        assert_eq!(opened(&fake), 2);
    }

    #[test]
    fn a_device_change_while_playing_reopens_without_a_new_play() {
        let (output, fake) = fake_output();
        *fake.device.lock().unwrap() = Some("Speakers".to_owned());
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        *fake.device.lock().unwrap() = Some("Headphones".to_owned());
        assert!(matches!(next_event(&output), Event::Closed));
        assert!(matches!(next_event(&output), Event::Opened(_)));
        assert_eq!((opened(&fake), closed(&fake)), (2, 1));
    }

    #[test]
    fn a_lost_device_reopens_only_while_playing() {
        let (output, fake) = fake_output();
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        let lost = fake.lost.lock().unwrap().clone().unwrap();
        lost();
        assert!(matches!(next_event(&output), Event::Closed));
        assert!(matches!(next_event(&output), Event::Opened(_)));
        let lost = fake.lost.lock().unwrap().clone().unwrap();
        output.orders.send(Order::Pause).unwrap();
        lost();
        assert!(matches!(next_event(&output), Event::Closed));
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(opened(&fake), 2);
    }

    #[test]
    fn rapid_play_and_pause_open_the_output_once() {
        let (output, fake) = fake_output();
        for _ in 0..40 {
            output.orders.send(Order::Play).unwrap();
            output.orders.send(Order::Pause).unwrap();
        }
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        output.orders.send(Order::Pause).unwrap();
        assert!(matches!(next_event(&output), Event::Closed));
        assert_eq!((opened(&fake), closed(&fake)), (1, 1));
    }

    #[test]
    fn the_player_shows_playing_at_once_and_connects_when_the_output_opens() {
        let yt = Arc::new(ytm::Client::new(String::new()));
        let mut player = Player::new(yt, || {});
        let fake = Fake::default();
        player.attach_output(fake.clone(), QUICK);
        assert!(player.paused());
        player.set_paused(false);
        assert!(!player.paused());
        let mut waited = 0;
        while player.sink.is_none() && waited < 300 {
            player.service();
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(player.sink.is_some() && !player.paused());
        player.set_paused(true);
        while player.sink.is_some() && waited < 600 {
            player.service();
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(player.sink.is_none() && player.paused());
        player.set_paused(false);
        assert!(!player.paused());
        while player.sink.is_none() && waited < 900 {
            player.service();
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(player.sink.is_some());
        assert_eq!(opened(&fake), 2);
    }

    #[test]
    fn a_released_output_resumes_at_the_exact_sample_with_a_soft_start() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let chunks: Chunks = Arc::new(Mutex::new(chunks));
        let ramp: Vec<f32> = (0..4_000).map(|n| n as f32 / 4_000.0).collect();
        pcm.try_send(Chunk {
            samples: ramp.clone(),
            ..lone_chunk(0, 500)
        })
        .unwrap();
        let mut first = PcmSource::new(chunks.clone(), shared.clone(), Arc::new(|| {}));
        let heard: Vec<f32> = first.by_ref().skip(SILENCE_SAMPLES).take(1_000).collect();
        assert_eq!(heard.len(), 1_000);
        drop(first);
        let mut second = PcmSource::new(chunks, shared, Arc::new(|| {}));
        let resumed: Vec<f32> = second.by_ref().take(3_000).collect();
        assert!(resumed[0] < 0.001);
        assert!(resumed[1] > resumed[0] && resumed[1] < ramp[1_001]);
        assert_eq!(resumed[2_999], ramp[3_999]);
    }

    #[test]
    fn audio_left_over_from_before_a_seek_is_not_resumed() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let chunks: Chunks = Arc::new(Mutex::new(chunks));
        pcm.try_send(Chunk {
            samples: vec![0.5; 4_000],
            ..lone_chunk(0, 0)
        })
        .unwrap();
        let mut first = PcmSource::new(chunks.clone(), shared.clone(), Arc::new(|| {}));
        let _ = first.by_ref().take(SILENCE_SAMPLES + 10).count();
        drop(first);
        shared.epoch.fetch_add(1, Relaxed);
        let second = PcmSource::new(chunks, shared, Arc::new(|| {}));
        assert!(second.samples.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn a_cached_stream_is_not_preloaded_again() {
        let urls = Urls::default();
        assert!(!cached(&urls, "a"));
        let stream = ytm::Stream {
            url: String::new(),
            len: 1,
            duration_ms: 1,
            opus: true,
            gain: 1.0,
            fallback: None,
        };
        urls.lock().unwrap().insert("a".to_owned(), (Instant::now(), stream));
        assert!(cached(&urls, "a"));
    }
}
