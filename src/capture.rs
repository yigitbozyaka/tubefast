use super::{Action, App, Load, Route, Words};
use crate::app::Repeat;
use crate::playback::{Playback, SleepChoice};
use eframe::egui::{self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2, ViewportCommand};
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SCRIPT_VARIABLE: &str = "TUBEFAST_CAPTURE";
const BENCH_VARIABLE: &str = "TUBEFAST_BENCH";
const OVERALL_TIMEOUT: Duration = Duration::from_secs(180);
const SETTLE_LIMIT: Duration = Duration::from_secs(15);
const SETTLE_QUIET: Duration = Duration::from_millis(600);
const SETTLE_MINIMUM: Duration = Duration::from_millis(400);
const PAGE_LIMIT: Duration = Duration::from_secs(20);
const SCREENSHOT_LIMIT: Duration = Duration::from_secs(10);
const FRAMES_BETWEEN_STEPS: u32 = 3;
const BENCH_SCROLL_STEP: f32 = 70.0;
const HANDOFF_LIMIT: Duration = Duration::from_secs(60);
const HANDOFF_FROM_END_MS: u64 = 12_000;
const HANDOFF_HEARD_MS: u64 = 3_000;
const BENCH_SCROLL_TURN_FRAMES: u32 = 40;
const START_POINTER: Pos2 = Pos2::new(680.0, 430.0);

#[derive(Debug, PartialEq)]
enum Step {
    Size(f32, f32),
    Scale(f32),
    Wait(u64),
    Settle,
    Search(String),
    Play(String),
    Go(Route),
    Click(Pos2),
    Hover(Pos2),
    Press(Pos2),
    Scroll(Pos2, f32),
    Key(String),
    Type(String),
    NowPlaying,
    Lyrics,
    Queue,
    Sleep(u64),
    Fill(usize),
    Album(String),
    Handoff(Disturbance),
    Shot(PathBuf),
    Bench { name: String, seconds: f32, scrolling: bool },
    Rss,
    Mark(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Disturbance {
    None,
    Next,
    SeekBack,
    Edit,
}

impl Disturbance {
    fn parse(word: &str) -> Option<Self> {
        match word {
            "" => Some(Self::None),
            "next" => Some(Self::Next),
            "seek" => Some(Self::SeekBack),
            "edit" => Some(Self::Edit),
            _ => None,
        }
    }

    fn before_end_ms(self) -> u64 {
        match self {
            Self::None => 0,
            Self::Next => 3_000,
            Self::SeekBack => 2_000,
            Self::Edit => 5_000,
        }
    }
}

struct Handoff {
    first: Option<usize>,
    duration_ms: u64,
    disturbed: bool,
}

fn number(word: Option<&str>, line: &str) -> Result<f32, String> {
    word.and_then(|word| word.parse().ok())
        .ok_or_else(|| format!("bad number in '{line}'"))
}

fn parse_line(line: &str) -> Result<Step, String> {
    let (name, rest) = line
        .split_once(char::is_whitespace)
        .map_or((line, ""), |(name, rest)| (name, rest.trim()));
    let mut words = rest.split_whitespace();
    let point =
        |words: &mut std::str::SplitWhitespace| Ok::<_, String>(Pos2::new(number(words.next(), line)?, number(words.next(), line)?));
    Ok(match name {
        "size" => Step::Size(number(words.next(), line)?, number(words.next(), line)?),
        "scale" => Step::Scale(number(words.next(), line)?),
        "wait" => Step::Wait(number(words.next(), line)? as u64),
        "settle" => Step::Settle,
        "search" => Step::Search(rest.to_owned()),
        "play" => Step::Play(rest.to_owned()),
        "home" => Step::Go(Route::Home),
        "liked" => Step::Go(Route::Liked),
        "library" => Step::Go(Route::Library),
        "settings" => Step::Go(Route::Settings),
        "click" => Step::Click(point(&mut words)?),
        "hover" => Step::Hover(point(&mut words)?),
        "press" => Step::Press(point(&mut words)?),
        "scroll" => Step::Scroll(point(&mut words)?, number(words.next(), line)?),
        "key" => Step::Key(rest.to_owned()),
        "type" => Step::Type(rest.to_owned()),
        "nowplaying" => Step::NowPlaying,
        "lyrics" => Step::Lyrics,
        "queue" => Step::Queue,
        "sleep" => Step::Sleep(number(words.next(), line)? as u64),
        "fill" => Step::Fill(number(words.next(), line)? as usize),
        "album" if !rest.is_empty() => Step::Album(rest.to_owned()),
        "handoff" => Step::Handoff(Disturbance::parse(rest).ok_or_else(|| format!("unknown handoff in '{line}'"))?),
        "shot" if !rest.is_empty() => Step::Shot(PathBuf::from(rest)),
        "bench" => Step::Bench {
            name: words.next().ok_or_else(|| format!("bench needs a name in '{line}'"))?.to_owned(),
            seconds: number(words.next(), line)?,
            scrolling: words.next() == Some("scroll"),
        },
        "rss" => Step::Rss,
        "mark" if !rest.is_empty() => Step::Mark(rest.to_owned()),
        _ => return Err(format!("unknown step '{line}'")),
    })
}

fn parse_script(text: &str) -> Result<VecDeque<Step>, String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(parse_line)
        .collect()
}

fn key_with_modifiers(spec: &str) -> Option<(Key, Modifiers)> {
    let mut modifiers = Modifiers::NONE;
    let mut parts: Vec<&str> = spec.split('+').collect();
    let name = parts.pop()?;
    for part in parts {
        match part.to_ascii_lowercase().as_str() {
            "cmd" | "command" => {
                modifiers.command = true;
                modifiers.mac_cmd = true;
            }
            "ctrl" => modifiers.ctrl = true,
            "shift" => modifiers.shift = true,
            "alt" => modifiers.alt = true,
            _ => return None,
        }
    }
    let mut capitalized = name.to_ascii_lowercase();
    capitalized[..1].make_ascii_uppercase();
    Key::from_name(name)
        .or_else(|| Key::from_name(&capitalized))
        .map(|key| (key, modifiers))
}

struct Running {
    step: Step,
    since: Instant,
    stage: u32,
    quiet_since: Option<Instant>,
}

enum Progress {
    Done,
    Continue,
}

pub struct Capture {
    steps: VecDeque<Step>,
    running: Option<Running>,
    began: Instant,
    update_started: Instant,
    events: Vec<Event>,
    pointer: Pos2,
    cooldown: u32,
    size: Vec2,
    zoom: f32,
    samples: Option<Vec<f32>>,
    bench_file: Option<PathBuf>,
    handoff: Option<Handoff>,
}

impl Capture {
    pub fn from_environment() -> Option<Self> {
        let path = std::env::var_os(SCRIPT_VARIABLE)?;
        let parsed = std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| parse_script(&text));
        match parsed {
            Ok(steps) => Some(Self {
                steps,
                running: None,
                began: Instant::now(),
                update_started: Instant::now(),
                events: Vec::new(),
                pointer: START_POINTER,
                cooldown: FRAMES_BETWEEN_STEPS,
                size: Vec2::new(crate::app::WINDOW_SIZE[0], crate::app::WINDOW_SIZE[1]),
                zoom: 1.0,
                samples: None,
                bench_file: std::env::var_os(BENCH_VARIABLE).map(PathBuf::from),
                handoff: None,
            }),
            Err(error) => {
                eprintln!("capture: cannot use script {}: {error}", path.to_string_lossy());
                std::process::exit(2);
            }
        }
    }

    pub fn begin_update(&mut self) {
        self.update_started = Instant::now();
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn report(&self, line: &str) {
        println!("{line}");
        if let Some(file) = &self.bench_file
            && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(file)
        {
            let _ = writeln!(file, "{line}");
        }
    }

    pub fn end_update(&mut self, app: &mut App, ctx: &egui::Context, playback: &mut Playback) {
        let update_ms = self.update_started.elapsed().as_secs_f32() * 1000.0;
        if let Some(samples) = &mut self.samples {
            samples.push(update_ms);
        }
        ctx.request_repaint();
        if self.began.elapsed() > OVERALL_TIMEOUT {
            eprintln!("capture: overall timeout");
            std::process::exit(2);
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return;
        }
        let running = match self.running.take().or_else(|| self.steps.pop_front().map(Self::start)) {
            Some(running) => running,
            None => {
                eprintln!("capture: finished");
                std::process::exit(0);
            }
        };
        let mut running = running;
        match self.advance(&mut running, app, ctx, playback) {
            Progress::Done => self.cooldown = FRAMES_BETWEEN_STEPS,
            Progress::Continue => self.running = Some(running),
        }
    }

    fn start(step: Step) -> Running {
        eprintln!("capture: {step:?}");
        Running {
            step,
            since: Instant::now(),
            stage: 0,
            quiet_since: None,
        }
    }

    fn resize(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.size * self.zoom));
    }

    fn busy(app: &App) -> bool {
        app.pages.values().any(|load| matches!(load, Load::Loading))
            || app.art.loading()
            || app.player.loading()
            || matches!(app.lyrics, Some((_, Words::Loading)))
    }

    fn play_album(&self, query: &str, app: &mut App, playback: &mut Playback) {
        let album = app.yt.search(query).ok().and_then(|page| {
            let mut items = page.sections.into_iter().flat_map(|section| section.items);
            items.find(|item| item.browse_id.starts_with("MPRE"))
        });
        let songs = album
            .and_then(|album| app.yt.browse(&album.browse_id, &|_| {}).ok())
            .map(|page| page.songs())
            .unwrap_or_default();
        if songs.len() < 2 {
            eprintln!("capture: no album for '{query}'");
            return;
        }
        if playback.shuffle() {
            app.apply(Action::ToggleShuffle, playback);
        }
        while playback.repeat() != Repeat::Off {
            app.apply(Action::CycleRepeat, playback);
        }
        app.apply(Action::Play(songs, 0), playback);
    }

    fn follow_handoff(&mut self, disturbance: Disturbance, app: &mut App, playback: &mut Playback) -> Progress {
        let (position_ms, duration_ms) = (app.player.position_ms(), app.player.duration_ms());
        let Some(handoff) = &mut self.handoff else {
            if !app.player.loading() && duration_ms > HANDOFF_FROM_END_MS && position_ms > 0 {
                self.handoff = Some(Handoff {
                    first: playback.current(),
                    duration_ms,
                    disturbed: false,
                });
                app.apply(Action::Seek(duration_ms - HANDOFF_FROM_END_MS), playback);
            }
            return Progress::Continue;
        };
        if playback.current() != handoff.first {
            if position_ms < HANDOFF_HEARD_MS || app.player.loading() {
                return Progress::Continue;
            }
            let now = playback.current().and_then(|current| playback.queue().get(current));
            let line = format!(
                "handoff {disturbance:?}: now playing index {:?} '{}'",
                playback.current(),
                now.map_or("", |item| item.title.as_str())
            );
            self.handoff = None;
            self.report(&line);
            return Progress::Done;
        }
        let due = disturbance != Disturbance::None && position_ms + disturbance.before_end_ms() >= handoff.duration_ms;
        if due && !std::mem::replace(&mut handoff.disturbed, true) {
            let back_to = handoff.duration_ms - HANDOFF_FROM_END_MS;
            match disturbance {
                Disturbance::Next => app.apply(Action::Next, playback),
                Disturbance::SeekBack => app.apply(Action::Seek(back_to), playback),
                Disturbance::Edit => {
                    if let Some(item) = playback.queue().get(3).cloned() {
                        app.apply(Action::PlayNext(item), playback);
                    }
                }
                Disturbance::None => {}
            }
            self.report(&format!("handoff {disturbance:?}: pressed at {position_ms} ms of {duration_ms} ms"));
        }
        Progress::Continue
    }

    fn advance(&mut self, running: &mut Running, app: &mut App, ctx: &egui::Context, playback: &mut Playback) -> Progress {
        let waited = running.since.elapsed();
        let stage = running.stage;
        running.stage += 1;
        match &running.step {
            Step::Size(width, height) => {
                self.size = Vec2::new(*width, *height);
                self.resize(ctx);
            }
            Step::Scale(pixels) => {
                let Some(native) = app.native_pixels else {
                    running.stage = stage;
                    return Progress::Continue;
                };
                app.saved.ui_scale = crate::scale::sanitized(pixels / app.desktop_scale(native));
                app.zoom_immediate = true;
                self.zoom = app.saved.ui_scale.unwrap_or(1.0);
                self.resize(ctx);
            }
            Step::Wait(ms) => {
                if waited < Duration::from_millis(*ms) {
                    running.stage = stage;
                    return Progress::Continue;
                }
            }
            Step::Settle => {
                running.stage = stage;
                let quiet = !Self::busy(app) && waited >= SETTLE_MINIMUM;
                running.quiet_since = if quiet {
                    running.quiet_since.or(Some(Instant::now()))
                } else {
                    None
                };
                let settled = running.quiet_since.is_some_and(|since| since.elapsed() >= SETTLE_QUIET);
                if !settled && waited < SETTLE_LIMIT {
                    return Progress::Continue;
                }
            }
            Step::Search(text) => {
                app.query = text.clone();
                app.apply(Action::Go(Route::Search(text.clone())), playback);
            }
            Step::Play(text) => {
                let route = Route::Search(text.clone());
                if stage == 0 {
                    app.query = text.clone();
                    app.apply(Action::Go(route), playback);
                    return Progress::Continue;
                }
                running.stage = stage;
                match app.pages.get(&route) {
                    Some(Load::Ready(page)) => {
                        let songs = page.songs();
                        if songs.is_empty() {
                            eprintln!("capture: no songs for '{text}'");
                        } else {
                            app.apply(Action::Play(songs, 0), playback);
                        }
                    }
                    Some(Load::Failed(reason)) => eprintln!("capture: search failed: {reason}"),
                    _ if waited < PAGE_LIMIT => return Progress::Continue,
                    _ => eprintln!("capture: search timed out"),
                }
            }
            Step::Go(route) => app.apply(Action::Go(route.clone()), playback),
            Step::Click(at) => match stage {
                0 => {
                    self.events.push(Event::PointerMoved(*at));
                    return Progress::Continue;
                }
                1 => {
                    self.events.push(self.button(*at, true));
                    return Progress::Continue;
                }
                _ => {
                    self.events.push(self.button(*at, false));
                    self.pointer = *at;
                    return Progress::Done;
                }
            },
            Step::Press(at) => match stage {
                0 => {
                    self.events.push(Event::PointerMoved(*at));
                    return Progress::Continue;
                }
                1 => {
                    self.events.push(self.button(*at, true));
                    return Progress::Continue;
                }
                _ => {
                    self.pointer = *at;
                    return Progress::Done;
                }
            },
            Step::Hover(at) => {
                self.pointer = *at;
                self.events.push(Event::PointerMoved(*at));
            }
            Step::Scroll(at, delta) => match stage {
                0 => {
                    self.events.push(Event::PointerMoved(*at));
                    return Progress::Continue;
                }
                _ => {
                    self.events.push(Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta: Vec2::new(0.0, *delta),
                        modifiers: Modifiers::NONE,
                    });
                    return Progress::Done;
                }
            },
            Step::Key(spec) => {
                let Some((key, modifiers)) = key_with_modifiers(spec) else {
                    eprintln!("capture: unknown key '{spec}'");
                    return Progress::Done;
                };
                let event = |pressed| Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers,
                };
                if stage == 0 {
                    self.events.push(event(true));
                    return Progress::Continue;
                }
                self.events.push(event(false));
            }
            Step::Type(text) => self.events.push(Event::Text(text.clone())),
            Step::NowPlaying => app.apply(Action::Expand(true), playback),
            Step::Lyrics => {
                app.apply(Action::Expand(true), playback);
                app.apply(Action::ShowLyrics(true), playback);
            }
            Step::Queue => {
                if !app.queue_shown() {
                    app.apply(Action::ToggleQueue, playback);
                }
            }
            Step::Sleep(minutes) => {
                let choice = if *minutes == 0 {
                    SleepChoice::Off
                } else {
                    SleepChoice::Minutes(*minutes)
                };
                app.apply(Action::Sleep(choice), playback);
            }
            Step::Fill(count) => {
                let songs: Vec<_> = app.saved.queue.iter().cloned().cycle().take(*count).collect();
                if !songs.is_empty() {
                    app.apply(Action::Play(songs, 0), playback);
                }
            }
            Step::Album(query) => self.play_album(query, app, playback),
            Step::Handoff(disturbance) => {
                let disturbance = *disturbance;
                if waited < HANDOFF_LIMIT {
                    if let Progress::Continue = self.follow_handoff(disturbance, app, playback) {
                        return Progress::Continue;
                    }
                } else {
                    self.report(&format!("handoff {disturbance:?}: timed out"));
                }
            }
            Step::Shot(path) => {
                if stage == 0 {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
                    return Progress::Continue;
                }
                let image = ctx.input(|input| {
                    input.events.iter().find_map(|event| match event {
                        Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                });
                match image {
                    Some(image) => Self::save(path, &image),
                    None if waited < SCREENSHOT_LIMIT => return Progress::Continue,
                    None => eprintln!("capture: screenshot timed out"),
                }
            }
            Step::Bench { name, seconds, scrolling } => {
                if stage == 0 {
                    self.samples = Some(Vec::new());
                }
                if waited < Duration::from_secs_f32(*seconds) {
                    if *scrolling {
                        let direction = if (stage / BENCH_SCROLL_TURN_FRAMES).is_multiple_of(2) {
                            -1.0
                        } else {
                            1.0
                        };
                        self.events.push(Event::PointerMoved(self.pointer));
                        self.events.push(Event::MouseWheel {
                            unit: MouseWheelUnit::Point,
                            delta: Vec2::new(0.0, direction * BENCH_SCROLL_STEP),
                            modifiers: Modifiers::NONE,
                        });
                    }
                    return Progress::Continue;
                }
                let samples = self.samples.take().unwrap_or_default();
                self.report(&bench_line(name, samples));
            }
            Step::Mark(name) => self.report(&format!("mark {name}: {:.0} ms since start", crate::milliseconds_since_start())),
            Step::Rss => self.report(&format!("rss {} MB", resident_megabytes())),
        }
        Progress::Done
    }

    fn button(&self, at: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn save(path: &PathBuf, image: &egui::ColorImage) {
        let bytes: Vec<u8> = image.pixels.iter().flat_map(|pixel| pixel.to_array()).collect();
        let saved = image::RgbaImage::from_raw(image.width() as u32, image.height() as u32, bytes)
            .ok_or_else(|| "bad image size".to_owned())
            .and_then(|image| image.save(path).map_err(|error| error.to_string()));
        match saved {
            Ok(()) => eprintln!("capture: saved {} ({}x{})", path.display(), image.width(), image.height()),
            Err(error) => eprintln!("capture: cannot save {}: {error}", path.display()),
        }
    }
}

fn percentile(sorted: &[f32], fraction: f32) -> f32 {
    let at = ((sorted.len() as f32 - 1.0) * fraction).round() as usize;
    sorted.get(at).copied().unwrap_or(0.0)
}

fn bench_line(name: &str, mut samples: Vec<f32>) -> String {
    samples.sort_by(f32::total_cmp);
    format!(
        "bench {name}: frames={} median={:.2}ms p95={:.2}ms max={:.2}ms",
        samples.len(),
        percentile(&samples, 0.5),
        percentile(&samples, 0.95),
        samples.last().copied().unwrap_or(0.0)
    )
}

fn resident_megabytes() -> u64 {
    std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map_or(0, |kilobytes| kilobytes / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_lines_become_steps() {
        let steps =
            parse_script("# intro\nsize 1360 860\n\nplay daft punk\nclick 10.5 20\nbench home 3 scroll\nmark settled\nshot /tmp/a.png\n")
                .unwrap();

        assert_eq!(
            steps,
            VecDeque::from([
                Step::Size(1360.0, 860.0),
                Step::Play("daft punk".to_owned()),
                Step::Click(Pos2::new(10.5, 20.0)),
                Step::Bench {
                    name: "home".to_owned(),
                    seconds: 3.0,
                    scrolling: true
                },
                Step::Mark("settled".to_owned()),
                Step::Shot(PathBuf::from("/tmp/a.png")),
            ])
        );
        assert!(parse_script("click 1").is_err());
        assert!(parse_script("dance").is_err());
    }
}
