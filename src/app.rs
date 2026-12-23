use crate::art::Art;
use crate::auth;
use crate::cache::Store;
use crate::discord::{Discord, Headline};
use crate::hotkeys::{self, Combo, Command, Hotkeys};
use crate::library::{
    self, Catalog, DropTarget, ItemKind, LibrarySort, LibraryTab, LibraryView, SidebarLayout, SidebarMode, SidebarSlot,
    usable_sidebar_width,
};
use crate::links::{self, Link};
use crate::media::Media;
use crate::playback::{self, Playback, Replaced, Signal, Sleep, SleepChoice};
use crate::player::{Player, Status};
use crate::requests::{self, Ledger, SearchGate, Ticket, Typing};
use crate::translate::{self, Failure};
use crate::tray::{self, Closing, Tray};
use crate::ui;
use crate::update::{self, LATEST_RELEASE, Plan};
use crate::wake;
use crate::ytm::{
    Account, Client, FIRST_PUBLIC_ORDER, Item, LibraryParts, LibrarySource, Lyrics, Page, QUICK_PICKS, Section, Target, VIDEO_FRAME_HOST,
};
use crate::{APP_NAME, VERSION};
use eframe::egui::{self, Key, Modifiers, PointerButton};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RECENT_LIMIT: usize = 100;
const CACHED_PAGES: usize = 24;
const PAGES_KEPT_ON_TRIM: usize = 8;
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(200);
const TRANSLATIONS_KEPT: usize = 30;
const NOTICE_TIME: Duration = Duration::from_secs(6);
const UPDATE_NOTICE_TIME: Duration = Duration::from_secs(20);
const RELEASE_NOTES: &str = include_str!("../RELEASE_NOTES.md");
const PROGRESS_TICK: Duration = Duration::from_millis(250);
const HOME_SEEDS: usize = 3;
const COVER_LOOKUPS: usize = 2;
const QUEUED_COVERS: usize = 30;
const REMEMBERED_COVERS: usize = 1500;
pub const OVERLAY_OPACITY_MIN: f32 = 0.3;
const OVERLAY_OPACITY_DEFAULT: f32 = 0.9;
const WINDOW_KEY: &str = "window";
pub const WINDOW_SIZE: [f32; 2] = [1360.0, 860.0];
pub const QUEUE_WIDTH_DEFAULT: f32 = 336.0;
pub const QUEUE_WIDTH_MIN: f32 = 280.0;
pub const QUEUE_WIDTH_MAX: f32 = 480.0;
pub const WINDOW_MIN: [f32; 2] = [940.0, 600.0];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Library,
    Search(String),
    Browse(String),
    Liked,
    Recent,
    Settings,
}

pub enum Load {
    Loading,
    Ready(Box<Page>),
    Failed(String),
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub volume: f32,
    pub liked: Vec<Item>,
    pub signed_out_liked: Option<Vec<Item>>,
    pub recent: Vec<Item>,
    pub pinned: Vec<Item>,
    pub sidebar: SidebarLayout,
    pub visitor: String,
    pub queue_open: bool,
    pub queue_width: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub account: Option<Account>,
    pub covers: Covers,
    pub queue: Vec<Item>,
    pub unshuffled: Vec<Item>,
    pub current: Option<usize>,
    pub position_ms: u64,
    pub lyrics_open: bool,
    pub lyrics_romanized: bool,
    pub lyrics_translated: bool,
    pub translation_language: String,
    pub discord: bool,
    pub discord_headline: Headline,
    pub discord_name: String,
    pub hotkeys: bool,
    pub hide_on_close: bool,
    #[serde(deserialize_with = "hotkeys::padded_combos")]
    pub hotkey_combos: [Option<Combo>; hotkeys::COUNT],
    pub overlay: bool,
    pub overlay_opacity: f32,
    pub overlay_position: Option<[f32; 2]>,
    pub overlay_controls: bool,
    pub overlay_next_up: bool,
    pub normalize_volume: bool,
    pub notes_seen: String,
    pub browser: String,
    pub beta_updates: bool,
    pub beta_stay: bool,
    pub ui_scale: Option<f32>,
}

pub enum Words {
    Loading,
    Ready(Lyrics),
    Missing,
    Failed,
}

pub enum Translation {
    Loading,
    Ready(Vec<Option<String>>),
    Failed(Failure),
}

pub struct Notice {
    pub text: String,
    pub action: Option<(&'static str, Action)>,
    until: Instant,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Covers {
    known: HashMap<String, String>,
    #[serde(skip)]
    wanted: RefCell<Vec<String>>,
}

impl Covers {
    pub fn of<'a>(&'a self, item: &'a Item) -> &'a str {
        if item.video_id.is_empty() || !item.thumb.contains(VIDEO_FRAME_HOST) {
            return &item.thumb;
        }
        match self.known.get(&item.video_id) {
            Some(cover) if !cover.is_empty() => cover,
            Some(_) => &item.thumb,
            None => {
                self.wanted.borrow_mut().push(item.video_id.clone());
                &item.thumb
            }
        }
    }
}

#[derive(Default)]
pub struct SignIn {
    pub cookie: String,
    pub busy: bool,
    pub status: String,
    pub browsers: Vec<auth::Installed>,
    pub chosen: usize,
    pub picking: bool,
}

pub struct FolderEditor {
    pub id: Option<String>,
    pub name: String,
    pub color: u8,
    pub focus: bool,
}

pub struct TagEditor {
    pub item: Item,
    pub draft: String,
    pub focus: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            volume: 0.8,
            liked: Vec::new(),
            signed_out_liked: None,
            recent: Vec::new(),
            pinned: Vec::new(),
            sidebar: SidebarLayout::default(),
            visitor: String::new(),
            queue_open: true,
            queue_width: QUEUE_WIDTH_DEFAULT,
            shuffle: false,
            repeat: Repeat::Off,
            account: None,
            covers: Covers::default(),
            queue: Vec::new(),
            unshuffled: Vec::new(),
            current: None,
            position_ms: 0,
            lyrics_open: false,
            lyrics_romanized: false,
            lyrics_translated: false,
            translation_language: translate::system_language(),
            discord: false,
            discord_headline: Headline::App,
            discord_name: String::new(),
            hotkeys: false,
            hide_on_close: false,
            hotkey_combos: hotkeys::standard_combos(),
            overlay: false,
            overlay_opacity: OVERLAY_OPACITY_DEFAULT,
            overlay_position: None,
            overlay_controls: true,
            overlay_next_up: true,
            normalize_volume: true,
            notes_seen: String::new(),
            browser: String::new(),
            beta_updates: false,
            beta_stay: false,
            ui_scale: None,
        }
    }
}

impl Saved {
    fn leave_account(&mut self) {
        self.account = None;
        if let Some(liked) = self.signed_out_liked.take() {
            self.liked = liked;
        }
    }
}

fn submitted(route: Route) -> Route {
    let Route::Search(text) = &route else { return route };
    match links::parse(text) {
        Some(Link::Song(id)) => Route::Search(links::song_url(&id)),
        Some(Link::Page(id)) => Route::Browse(id),
        None => route,
    }
}

fn find(yt: &Client, query: &str) -> Result<Page, String> {
    match links::parse(query) {
        Some(Link::Song(id)) => yt.song(&id),
        _ => yt.search(query),
    }
}

fn share_link(item: &Item) -> String {
    if item.is_song() {
        return links::song_url(&item.video_id);
    }
    if !item.browse_id.is_empty() {
        return format!("https://music.youtube.com/browse/{}", item.browse_id);
    }
    if !item.artist_id.is_empty() {
        return format!("https://music.youtube.com/channel/{}", item.artist_id);
    }
    if !item.album_id.is_empty() {
        return format!("https://music.youtube.com/browse/{}", item.album_id);
    }
    String::new()
}

#[derive(Clone)]
pub enum Action {
    Go(Route),
    Back,
    Forward,
    Reload,
    ShowAll(usize),
    Play(Vec<Item>, usize),
    Jump(usize),
    PlayNext(Item),
    Enqueue(Item),
    Remove(usize),
    Toggle,
    Next,
    Previous,
    Seek(u64),
    Volume(f32),
    Like(Item),
    Share(Item),
    Pin(Item),
    ToggleSidebarPin(Item),
    SidebarMode(SidebarMode),
    SidebarCompact(bool),
    SidebarCollapsed(bool),
    SidebarWidth(f32),
    SidebarShowLiked(bool),
    SidebarShowRecent(bool),
    SidebarShowFilters(bool),
    SidebarKindFilter(Option<ItemKind>),
    SidebarToggleSearch,
    SidebarReorder(SidebarSlot, DropTarget),
    SidebarMoveStep(SidebarSlot, isize),
    SidebarReset,
    ToggleFolder(String),
    OpenFolderEditor(Option<String>),
    CloseFolderEditor,
    SaveFolder {
        id: Option<String>,
        name: String,
        color: u8,
    },
    SetFolderColor(String, u8),
    DeleteFolder(String),
    AddToFolder(String, Item),
    RemoveFromFolder(String, String),
    OpenTagEditor(Item),
    CloseTagEditor,
    AddTag(String, String),
    RemoveTag(String, String),
    LibraryTab(LibraryTab),
    LibraryView(LibraryView),
    LibrarySort(LibrarySort),
    LibraryTag(Option<String>),
    LibraryFolder(Option<String>),
    ToggleQueue,
    QueueWidth(f32),
    ToggleShuffle,
    CycleRepeat,
    OpenSignIn,
    CloseSignIn,
    BrowserSignIn,
    CookieSignIn,
    PickBrowser(usize),
    ClosePicker,
    SignOut,
    SwitchAccount(Account),
    Undo,
    GetUpdate,
    BetaUpdates(bool),
    StayOnBeta,
    LeaveBeta,
    OpenRelease,
    CloseNotes,
    #[cfg_attr(not(any(windows, unix)), allow(dead_code))]
    Pause(bool),
    Move(usize, usize),
    Expand(bool),
    ShowLyrics(bool),
    RomanizeLyrics(bool),
    TranslateLyrics(bool),
    TranslationLanguage(String),
    TranslationKeyTyped(String),
    TranslationKeyKept,
    ClearHistory,
    RestoreHistory(Vec<Item>),
    ShowOnDiscord(bool),
    DiscordHeadline(Headline),
    DiscordName(String),
    VolumeBy(f32),
    GlobalHotkeys(bool),
    HideOnClose(bool),
    UiScale(f32),
    ScaleStep(i8),
    Record(Option<Command>),
    ResetHotkeys,
    ToggleOverlay,
    OverlayEnabled(bool),
    OverlayOpacity(f32),
    OverlayMoved([f32; 2]),
    OverlayResetPosition,
    OverlaySnapped,
    OverlayControls(bool),
    OverlayNextUp(bool),
    EvenVolume(bool),
    Sleep(SleepChoice),
}

enum Event {
    Page(Route, Ticket, Result<Box<Page>, String>),
    Part(Ticket, usize, Vec<Section>),
    CachedHome(Ticket, Vec<Section>),
    FullSection(Route, Ticket, usize, Target, Vec<Item>),
    KeptFailed(String),
    SignedIn(Result<(Account, String), String>),
    AccountRestored(String, Result<Account, String>),
    Library(Ticket, LibraryParts),
    Accounts(Ticket, Vec<Account>),
    Liked(Ticket, Vec<Item>),
    LikeRejected(u64, Item, String),
    Cover(String, Option<String>),
    Release(String),
    Updated(Result<PathBuf, String>),
    Lyrics(String, Result<Option<Lyrics>, String>),
    Translation(String, String, Result<Vec<Option<String>>, Failure>),
    Discord(bool),
    Pressed(Action),
}

#[cfg(feature = "capture")]
#[path = "capture.rs"]
mod capture;

pub struct App {
    #[cfg(feature = "capture")]
    capture: Option<capture::Capture>,
    #[cfg(feature = "capture")]
    first_update_seen: bool,
    #[cfg(feature = "capture")]
    first_update_ended: bool,
    #[cfg(feature = "capture")]
    home_phase_seen: bool,
    ctx: egui::Context,
    yt: Arc<Client>,
    events: Receiver<Event>,
    sender: Sender<Event>,
    autoplay: Option<String>,
    home_parts: Vec<(usize, Vec<Section>)>,
    home_cached: Option<Vec<Section>>,
    public_home_epoch: Option<u64>,
    disk: Option<Arc<Store>>,
    ledger: Ledger<Route>,
    searches: SearchGate<Route>,
    pub stale_results: Option<Route>,
    saver: auth::Saver,
    geometry: Option<String>,
    cancel_sign_in: Arc<AtomicBool>,
    restoring_account: bool,
    cover_queue: Vec<String>,
    cover_tried: HashSet<String>,
    pub fetching_all: HashSet<(Route, usize)>,
    cover_lookups: usize,
    media: Option<Media>,
    discord: Option<Discord>,
    hotkeys: Option<Hotkeys>,
    tray: Option<Tray>,
    window: isize,
    fitted: Option<egui::Vec2>,
    native_pixels: Option<f32>,
    zoom_pending: Option<(f32, Instant)>,
    zoom_immediate: bool,
    sized_for_zoom: f32,
    monitor_fit: Option<f32>,
    replaced: Option<Replaced>,
    growing: Option<(Route, usize, usize)>,
    playback: Arc<Mutex<Playback>>,
    synced: u64,
    pub sleep: Sleep,
    pub sign_in: Option<SignIn>,
    pub folder_editor: Option<FolderEditor>,
    pub tag_editor: Option<TagEditor>,
    pub sidebar_filter: String,
    pub sidebar_search_open: bool,
    pub sidebar_search_focus: bool,
    pub sidebar_kind: Option<ItemKind>,
    pub library_tab: LibraryTab,
    pub library_filter: String,
    pub library_tag: Option<String>,
    pub library_folder: Option<String>,
    catalog: Arc<Catalog>,
    library_loaded: Vec<LibrarySource>,
    pub library: Vec<Item>,
    pub accounts: Vec<Account>,
    pub player: Status,
    pub art: Art,
    pub history: Vec<Route>,
    pub at: usize,
    pub pages: HashMap<Route, Load>,
    pub query: String,
    pub typed: Option<Instant>,
    pub focus_search: bool,
    pub expanded: bool,
    pub lyrics: Option<(String, Words)>,
    pub translation: Option<(String, String, Translation)>,
    pub translation_key: String,
    pub translation_draft: String,
    translations: HashMap<(String, String), Vec<Option<String>>>,
    pub title_bar: ui::TitleBar,
    pub saved: Saved,
    pub notice: Option<Notice>,
    pub update: Option<String>,
    pub updating: bool,
    pub beta_supported: bool,
    pub discord_linked: Option<bool>,
    pub hotkey_taken: Vec<Command>,
    pub recording: Option<Command>,
    pub overlay_open: bool,
    pub overlay_origin: Option<[f32; 2]>,
    pub overlay_snapping: bool,
    pub queue_forced: bool,
    #[cfg(all(unix, not(target_os = "macos")))]
    pub layer_overlay: std::cell::OnceCell<Option<crate::overlay_wayland::Handle>>,
    pub notes: Vec<String>,
    restart: Option<PathBuf>,
    #[cfg(all(unix, not(target_os = "macos")))]
    parking: bool,
    #[cfg(all(unix, not(target_os = "macos")))]
    fresh_window: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, query: Option<String>, autoplay: bool, updated: bool) -> Self {
        #[cfg(feature = "capture")]
        crate::phase("creation callback");
        ui::install(&cc.egui_ctx);
        #[cfg(target_os = "macos")]
        cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(false));
        #[cfg(feature = "capture")]
        crate::phase("ui::install done");
        cc.egui_ctx.options_mut(|options| options.zoom_with_keyboard = false);
        wake::point_at_window(cc.egui_ctx.clone());
        let mut saved = starting_state(cc);
        #[cfg(feature = "capture")]
        crate::phase("starting_state done");
        let translation_key = auth::load_translation_key().unwrap_or_default();
        let returning_user = saved.account.is_some() || !saved.pinned.is_empty() || !saved.recent.is_empty() || !saved.liked.is_empty();
        saved.sidebar.migrate(&saved.pinned, returning_user);
        saved.sidebar.width = usable_sidebar_width(saved.sidebar.width);
        saved.queue_width = usable_queue_width(saved.queue_width);
        saved.ui_scale = saved.ui_scale.and_then(crate::scale::sanitized);
        let yt = Arc::new(Client::new(saved.visitor.clone()));
        yt.set_session(auth::load());
        #[cfg(feature = "capture")]
        crate::phase("auth::load done");
        let signed_in = yt.signed_in();
        if !signed_in {
            saved.leave_account();
        }
        let cached = if signed_in { saved.sidebar.cached_items(&[]) } else { Vec::new() };
        let catalog = Arc::new(Catalog::with_cache(&saved.pinned, &[], &cached));
        yt.act_as(saved.account.as_ref().map_or("", |account| &account.page));
        saved.current = saved.current.filter(|current| *current < saved.queue.len());
        let fresh_version = saved.notes_seen != VERSION && (updated || !saved.notes_seen.is_empty());
        saved.notes_seen = VERSION.to_owned();
        let ctx = cc.egui_ctx.clone();
        let (signals, signaled) = mpsc::channel();
        let mut player = Player::new(yt.clone(), {
            let signals = signals.clone();
            move || {
                let _ = signals.send(Signal::Changed);
            }
        });
        player.set_volume(saved.volume);
        player.use_system_output();
        let status = player.status();
        let playback = Playback::new(player, yt.clone(), signals.clone(), &saved);
        let playback = playback::run(playback, signaled);
        #[cfg(all(unix, not(target_os = "macos")))]
        tray::save_before_forced_exit({
            let playback = playback.clone();
            move || crate::parked::write_playback_of(&playback)
        });
        let (sender, events) = mpsc::channel();
        let media = Media::new(cc, move |action| {
            let _ = signals.send(Signal::Pressed(Box::new(action)));
        });
        #[cfg(feature = "capture")]
        crate::phase("media done");
        let discord = saved.discord.then(|| link_discord(&sender));
        let disk = Store::open();
        let mut app = Self {
            #[cfg(feature = "capture")]
            capture: capture::Capture::from_environment(),
            #[cfg(feature = "capture")]
            first_update_seen: false,
            #[cfg(feature = "capture")]
            first_update_ended: false,
            #[cfg(feature = "capture")]
            home_phase_seen: false,
            art: Art::new(wake::wake, yt.agent.clone(), disk.clone()),
            ctx,
            yt,
            events,
            sender,
            autoplay: query.clone().filter(|_| autoplay),
            home_parts: Vec::new(),
            home_cached: None,
            public_home_epoch: None,
            disk,
            ledger: Ledger::new(),
            searches: SearchGate::new(),
            stale_results: None,
            saver: auth::Saver::new(),
            geometry: cc.storage.and_then(|storage| storage.get_string(WINDOW_KEY)),
            cancel_sign_in: Arc::default(),
            restoring_account: false,
            cover_queue: Vec::new(),
            cover_tried: HashSet::new(),
            fetching_all: HashSet::new(),
            cover_lookups: 0,
            media,
            discord,
            hotkeys: None,
            tray: None,
            window: tray::window_of(cc),
            fitted: None,
            native_pixels: None,
            zoom_pending: None,
            zoom_immediate: true,
            sized_for_zoom: 1.0,
            monitor_fit: None,
            replaced: None,
            growing: None,
            playback,
            synced: 0,
            sleep: Sleep::Off,
            sign_in: None,
            folder_editor: None,
            tag_editor: None,
            sidebar_filter: String::new(),
            sidebar_search_open: false,
            sidebar_search_focus: false,
            sidebar_kind: None,
            library_tab: LibraryTab::All,
            library_filter: String::new(),
            library_tag: None,
            library_folder: None,
            catalog,
            library_loaded: Vec::new(),
            library: Vec::new(),
            accounts: Vec::new(),
            player: status,
            history: vec![Route::Home],
            at: 0,
            pages: HashMap::new(),
            query: String::new(),
            typed: None,
            focus_search: false,
            expanded: false,
            lyrics: None,
            translation: None,
            translation_draft: translation_key.clone(),
            translation_key,
            translations: HashMap::new(),
            title_bar: ui::TitleBar::new(cc),
            saved,
            notice: None,
            update: None,
            updating: false,
            beta_supported: matches!(update::plan(), Plan::InPlace),
            discord_linked: None,
            hotkey_taken: Vec::new(),
            recording: None,
            overlay_open: false,
            overlay_origin: None,
            overlay_snapping: false,
            queue_forced: false,
            #[cfg(all(unix, not(target_os = "macos")))]
            layer_overlay: std::cell::OnceCell::new(),
            notes: if fresh_version { release_notes(RELEASE_NOTES) } else { Vec::new() },
            restart: None,
            #[cfg(all(unix, not(target_os = "macos")))]
            parking: false,
            #[cfg(all(unix, not(target_os = "macos")))]
            fresh_window: false,
        };
        match query {
            Some(query) => {
                app.query = query.clone();
                app.go(Route::Search(query));
            }
            None => app.ensure(&Route::Home),
        }
        #[cfg(feature = "capture")]
        crate::phase("app built");
        app.restart_hotkeys();
        #[cfg(feature = "capture")]
        crate::phase("hotkeys done");
        app.restart_tray();
        #[cfg(feature = "capture")]
        crate::phase("tray done");
        app.load_library();
        auth::secure_session_storage();
        auth::remove_leftover_sign_in_profiles();
        app.restore_account();
        app.check_for_update(true);
        #[cfg(feature = "capture")]
        crate::phase("App::new end");
        app
    }

    pub fn beta_choice(&self) -> bool {
        self.beta_supported && update::is_beta(VERSION) && !self.saved.beta_updates && !self.saved.beta_stay
    }

    fn check_for_update(&self, refresh_clients: bool) {
        let beta = self.saved.beta_updates && self.beta_supported;
        self.background(move |yt| {
            if refresh_clients {
                yt.refresh_clients();
            }
            update::latest(&yt.agent, beta, VERSION).map(Event::Release)
        });
    }

    fn collect_saved(&mut self) {
        self.saved.visitor = self.yt.visitor();
        let playback = self.playback.clone();
        let mut playback = playback.lock().unwrap();
        self.sync(&mut playback);
        self.saved.position_ms = playback.position_ms();
    }

    fn publish_presence(&mut self) {
        let item = self.saved.current.and_then(|current| self.saved.queue.get(current));
        let playing = item.is_some() && !self.player.paused();
        let (position_ms, duration_ms) = (self.player.position_ms(), self.player.duration_ms());
        if let Some(media) = &mut self.media {
            #[cfg(all(unix, not(target_os = "macos")))]
            media.set_volume(self.saved.volume);
            media.show(item, playing, position_ms, duration_ms);
        }
        if let Some(discord) = self.discord.as_mut().filter(|_| !self.player.loading()) {
            let track = item.filter(|_| playing).map(|item| (item, self.saved.covers.of(item)));
            let (headline, name) = (self.saved.discord_headline, &self.saved.discord_name);
            discord.show(track, headline, name, position_ms, duration_ms);
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.offer(text, None, NOTICE_TIME);
    }

    fn offer(&mut self, text: impl Into<String>, action: Option<(&'static str, Action)>, lasts: Duration) {
        self.replaced = None;
        self.notice = Some(Notice {
            text: text.into(),
            action,
            until: Instant::now() + lasts,
        });
    }

    fn background(&self, work: impl FnOnce(&Client) -> Option<Event> + Send + 'static) {
        let (yt, sender) = (self.yt.clone(), self.sender.clone());
        std::thread::spawn(move || {
            if let Some(event) = work(&yt) {
                let _ = sender.send(event);
                wake::wake();
            }
        });
    }

    fn look_up_lyrics(&mut self) {
        if !self.expanded || !self.saved.lyrics_open {
            return;
        }
        let Some(song) = self.now_playing() else {
            return;
        };
        if self.lyrics.as_ref().is_some_and(|(known, _)| *known == song.video_id) {
            return;
        }
        if self.player.loading() {
            self.lyrics = None;
            return;
        }
        let (song, seconds) = (song.clone(), self.player.duration_ms() / 1000);
        self.lyrics = Some((song.video_id.clone(), Words::Loading));
        self.background(move |yt| {
            let found = yt.lyrics(&song, seconds);
            Some(Event::Lyrics(song.video_id, found))
        });
    }

    fn look_up_translation(&mut self) {
        let wanted = self.saved.lyrics_translated && self.saved.lyrics_open && self.expanded && !self.translation_key.is_empty();
        if !wanted {
            return;
        }
        let (video_id, lines) = match &self.lyrics {
            Some((video_id, Words::Ready(lyrics))) => (
                video_id.clone(),
                lyrics.lines.iter().map(|(_, line)| line.clone()).collect::<Vec<_>>(),
            ),
            _ => return,
        };
        let target = self.saved.translation_language.clone();
        if self
            .translation
            .as_ref()
            .is_some_and(|(known, language, _)| *known == video_id && *language == target)
        {
            return;
        }
        if let Some(done) = self.translations.get(&(video_id.clone(), target.clone())) {
            self.translation = Some((video_id, target, Translation::Ready(done.clone())));
            return;
        }
        let key = self.translation_key.clone();
        self.translation = Some((video_id.clone(), target.clone(), Translation::Loading));
        self.background(move |yt| {
            let found = match translate::read_cache(&video_id, &target, lines.len()) {
                Some(stored) => Ok(stored),
                None => {
                    let texts: Vec<&str> = lines.iter().map(String::as_str).collect();
                    let fresh = translate::translate(&yt.agent, &key, &texts, &target);
                    if let Ok(done) = &fresh {
                        translate::write_cache(&video_id, &target, done);
                    }
                    fresh
                }
            };
            Some(Event::Translation(video_id, target, found))
        });
    }

    fn look_up_covers(&mut self) {
        for video_id in self.saved.covers.wanted.take() {
            if self.cover_tried.insert(video_id.clone()) {
                self.cover_queue.push(video_id);
            }
        }
        if self.cover_queue.len() > QUEUED_COVERS {
            let skipped = self.cover_queue.remove(0);
            self.cover_tried.remove(&skipped);
        }
        while self.cover_lookups < COVER_LOOKUPS {
            let Some(video_id) = self.cover_queue.pop() else { break };
            self.cover_lookups += 1;
            self.background(move |yt| {
                let cover = yt.cover(&video_id).ok();
                Some(Event::Cover(video_id, cover))
            });
        }
    }

    fn load_library(&mut self) {
        if self.yt.signed_in() {
            let batch = self.ledger.begin(Route::Library);
            self.background(move |yt| yt.library().ok().map(|parts| Event::Library(batch, parts)));
            self.background(move |yt| yt.liked().ok().map(|items| Event::Liked(batch, items)));
            self.background(move |yt| yt.accounts().ok().map(|accounts| Event::Accounts(batch, accounts)));
        }
    }

    fn restore_account(&mut self) {
        let Some(session) = self
            .yt
            .session()
            .filter(|_| self.saved.account.is_none() && !self.restoring_account)
        else {
            return;
        };
        self.restoring_account = true;
        self.background(move |yt| Some(Event::AccountRestored(session, yt.current_account())));
    }

    fn refresh(&mut self) {
        self.ledger.start_over();
        self.searches.drop_waiting();
        self.fetching_all.clear();
        self.stale_results = None;
        self.pages.clear();
        self.library.clear();
        self.library_loaded.clear();
        self.rebuild_catalog();
        self.ensure(&self.route().clone());
        self.load_library();
        self.restore_account();
    }

    fn start_sign_in(&mut self, status: &str, cookie: impl FnOnce() -> Result<String, String> + Send + 'static) {
        if let Some(sign_in) = &mut self.sign_in {
            sign_in.busy = true;
            sign_in.status = status.to_owned();
        }
        self.background(move |yt| {
            let signed = cookie().and_then(|cookie| Ok((yt.sign_in(cookie.clone())?, yt.session().unwrap_or(cookie))));
            Some(Event::SignedIn(signed))
        });
    }

    fn launch_browser_sign_in(&mut self) {
        self.cancel_sign_in.store(true, Relaxed);
        self.cancel_sign_in = Arc::default();
        let cancel = self.cancel_sign_in.clone();
        let browser = self
            .sign_in
            .as_ref()
            .and_then(|sign_in| sign_in.browsers.get(sign_in.chosen).cloned());
        self.start_sign_in("Finish signing in in the browser window. It closes by itself.", move || {
            auth::browser_sign_in(&cancel, &browser.ok_or(auth::NO_BROWSER)?)
        });
    }

    fn sign_out(&mut self) {
        self.saver.submit(auth::forget);
        self.leave_session();
    }

    fn leave_session(&mut self) {
        if let Some(disk) = self.disk.clone() {
            disk.invalidate();
            self.saver.submit(move || disk.wipe());
        }
        self.yt.set_session(None);
        self.yt.act_as("");
        self.accounts.clear();
        self.saved.leave_account();
        self.refresh();
    }

    fn rebuild_home(&mut self) {
        if self.yt.signed_in() {
            return;
        }
        self.pages.remove(&Route::Home);
        self.ledger.forget(&Route::Home);
        if *self.route() == Route::Home {
            self.ensure(&Route::Home);
        }
    }

    fn home_page(&self, partial: bool) -> Page {
        let sections = self.home_parts.iter().flat_map(|(_, sections)| sections.iter().cloned()).collect();
        Self::home_page_of(sections, partial)
    }

    fn home_page_of(mut sections: Vec<Section>, partial: bool) -> Page {
        if let Some(at) = sections.iter().position(|section| section.title == QUICK_PICKS) {
            sections[..=at].rotate_right(1);
        }
        Page {
            header: None,
            sections,
            partial,
        }
    }

    pub fn route(&self) -> &Route {
        &self.history[self.at]
    }

    pub fn ui_scale(&self) -> Option<f32> {
        let native = self.native_pixels?;
        Some(crate::scale::compose(
            self.desktop_scale(native),
            self.saved.ui_scale,
            self.monitor_fit_or_unknown(),
        ))
    }

    pub fn relative_fit(&self) -> f32 {
        let absolute = crate::scale::largest_option_up_to(self.monitor_fit_or_unknown());
        (absolute / self.desktop_scale(self.native_pixels.unwrap_or(1.0))).clamp(crate::scale::RELATIVE_MIN, crate::scale::RELATIVE_MAX)
    }

    fn desktop_scale(&self, native: f32) -> f32 {
        if native > 1.0 { native } else { crate::scale::detected() }
    }

    fn monitor_fit_or_unknown(&self) -> f32 {
        self.monitor_fit.unwrap_or(crate::scale::UNKNOWN_FIT)
    }

    fn step_scale(&mut self, direction: i8) {
        let fit = self.relative_fit();
        let options: Vec<f32> = crate::scale::RELATIVE.into_iter().filter(|scale| *scale <= fit + 0.01).collect();
        let current = self.saved.ui_scale.unwrap_or(1.0);
        let next = if direction > 0 {
            options.into_iter().find(|scale| *scale > current + 0.01)
        } else {
            options.into_iter().rev().find(|scale| *scale < current - 0.01)
        };
        if let Some(scale) = next {
            self.saved.ui_scale = Some(scale);
            self.zoom_immediate = true;
            self.notify(format!("Interface scale {}", crate::scale::label(scale)));
        }
    }

    fn keep_window_on_screen(
        &mut self,
        ctx: &egui::Context,
        size: egui::Vec2,
        monitor: Option<egui::Vec2>,
        minimized: bool,
        resizable: bool,
    ) {
        let fit = |target: [f32; 2]| match monitor {
            Some(monitor) => egui::vec2(target[0].min(monitor.x * 0.95), target[1].min(monitor.y * 0.9)),
            None => egui::vec2(target[0], target[1]),
        };
        let (wanted, floor) = (fit(WINDOW_SIZE), fit(WINDOW_MIN));
        let overflows = monitor.is_some_and(|monitor| size.x > monitor.x + 1.0 || size.y > monitor.y + 1.0);
        if !overflows {
            self.fitted = None;
        }
        if !minimized && resizable && overflows {
            if self.fitted != Some(wanted) {
                self.fitted = Some(wanted);
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(floor));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(wanted));
            }
        } else if !minimized && (size.x < floor.x - 1.0 || size.y < floor.y - 1.0) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(wanted));
        }
    }

    pub fn queue_shown(&self) -> bool {
        self.saved.queue_open && (self.queue_forced || self.now_playing().is_some())
    }

    pub fn now_playing(&self) -> Option<&Item> {
        self.saved.queue.get(self.saved.current?)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn http_agent(&self) -> ureq::Agent {
        self.yt.agent.clone()
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn art_store(&self) -> Option<Arc<Store>> {
        self.disk.clone()
    }

    pub fn playing(&self) -> bool {
        self.saved.current.is_some() && !self.player.paused()
    }

    pub fn catalog(&self) -> Arc<Catalog> {
        Arc::clone(&self.catalog)
    }

    fn rebuild_catalog(&mut self) {
        let cached = if self.yt.signed_in() {
            self.saved.sidebar.cached_items(&self.library_loaded)
        } else {
            Vec::new()
        };
        self.catalog = Arc::new(Catalog::with_cache(&self.saved.pinned, &self.library, &cached));
    }

    fn ensure(&mut self, route: &Route) {
        if self.pages.contains_key(route) || matches!(route, Route::Library | Route::Liked | Route::Recent | Route::Settings) {
            return;
        }
        if self.pages.len() >= CACHED_PAGES {
            let kept = &self.history[self.history.len().saturating_sub(PAGES_KEPT_ON_TRIM)..];
            let evicted: Vec<Route> = self.pages.keys().filter(|cached| !kept.contains(cached)).cloned().collect();
            for gone in &evicted {
                self.pages.remove(gone);
                self.ledger.forget(gone);
                self.searches.withdraw(gone);
            }
        }
        self.pages.insert(route.clone(), Load::Loading);
        if *route == Route::Home {
            self.home_parts.clear();
            self.home_cached = None;
        }
        self.ledger.begin(route.clone());
        if *route == Route::Home {
            self.read_cached_home();
        }
        if matches!(route, Route::Search(_)) {
            let (start, displaced) = self.searches.admit(route.clone());
            if let Some(displaced) = displaced {
                self.pages.remove(&displaced);
                self.ledger.forget(&displaced);
            }
            if !start {
                return;
            }
        }
        self.start_load(route);
    }

    fn read_cached_home(&self) {
        let (Some(disk), Some(ticket)) = (self.disk.clone(), self.ledger.current(&Route::Home)) else {
            return;
        };
        if self.yt.signed_in() {
            return;
        }
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            if let Some(sections) = disk.read_home() {
                let _ = sender.send(Event::CachedHome(ticket, sections));
                wake::wake();
            }
        });
    }

    fn write_public_home(&mut self) {
        let (Some(disk), Some(epoch)) = (self.disk.clone(), self.public_home_epoch.take()) else {
            return;
        };
        if self.yt.signed_in() {
            return;
        }
        let sections = public_sections(&self.home_parts);
        self.saver.submit(move || disk.write_home(epoch, sections));
    }

    fn start_load(&mut self, route: &Route) {
        let Some(ticket) = self.ledger.current(route) else { return };
        if *route == Route::Home {
            self.public_home_epoch = self.disk.as_ref().filter(|_| !self.yt.signed_in()).map(|disk| disk.epoch());
        }
        let mut seeds: Vec<Item> = Vec::new();
        let wanted = if self.yt.signed_in() { 0 } else { HOME_SEEDS };
        for item in self.saved.recent.iter().chain(&self.saved.liked) {
            if seeds.len() < wanted && !seeds.iter().any(|seed| seed.subtitle == item.subtitle) {
                seeds.push(item.clone());
            }
        }
        let (yt, sender, route) = (self.yt.clone(), self.sender.clone(), route.clone());
        std::thread::spawn(move || {
            let emit = |order: usize, sections: Vec<Section>| {
                let _ = sender.send(Event::Part(ticket, order, sections));
                wake::wake();
            };
            let result = match &route {
                Route::Home => yt.home(&seeds, &emit).map(|()| Page::default()),
                Route::Search(query) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| find(&yt, query)))
                    .unwrap_or_else(|_| Err("The search stopped unexpectedly.".to_owned())),
                Route::Browse(id) => yt.browse(id, &|page| {
                    let _ = sender.send(Event::Page(route.clone(), ticket, Ok(Box::new(page.clone()))));
                    wake::wake();
                }),
                Route::Library | Route::Liked | Route::Recent | Route::Settings => return,
            };
            let _ = sender.send(Event::Page(route, ticket, result.map(Box::new)));
            wake::wake();
        });
    }

    fn go(&mut self, route: Route) {
        if *self.route() == route {
            return;
        }
        if matches!((self.route(), &route), (Route::Search(_), Route::Search(_))) {
            let leaving = self.route().clone();
            let has_results = matches!(self.pages.get(&leaving), Some(Load::Ready(_)));
            self.stale_results = requests::dimmed_results(&leaving, has_results, self.stale_results.take());
            self.history[self.at] = route;
        } else {
            self.stale_results = None;
            self.history.truncate(self.at + 1);
            self.history.push(route);
            self.at += 1;
        }
        self.ensure(&self.route().clone());
    }

    fn step(&mut self, at: usize) {
        self.at = at;
        self.stale_results = None;
        let route = self.route().clone();
        if let Route::Search(query) = &route {
            self.query = query.clone();
        }
        self.ensure(&route);
    }

    fn growing_list(&self, items: &[Item]) -> Option<(Route, usize, usize)> {
        let Some(Load::Ready(page)) = self.pages.get(self.route()) else {
            return None;
        };
        let first = items.first().map(|item| &item.video_id);
        let at = page
            .sections
            .iter()
            .position(|section| section.items.first().map(|item| &item.video_id) == first)?;
        page.partial.then(|| (self.route().clone(), at, page.sections[at].items.len()))
    }

    fn grow_queue(&mut self, route: &Route, page: &Page, playback: &mut Playback) {
        let Some((from, at, offered)) = &mut self.growing else { return };
        if from != route {
            return;
        }
        let Some(section) = page.sections.get(*at) else { return };
        let fresh = section.items.iter().skip(*offered).filter(|item| item.is_song()).cloned();
        *offered = section.items.len();
        playback.extend(fresh);
        if !page.partial {
            self.growing = None;
        }
    }

    fn play(&mut self, playback: &mut Playback, items: Vec<Item>, index: usize) {
        self.growing = None;
        if let Some(replaced) = playback.play(items, index) {
            self.offer("Queue replaced", Some(("Undo", Action::Undo)), NOTICE_TIME);
            self.replaced = Some(replaced);
        }
    }

    fn sync(&mut self, playback: &mut Playback) {
        self.saved.volume = playback.player.volume();
        self.sleep = playback.sleep();
        for item in playback.take_started() {
            self.saved.recent.retain(|recent| recent.video_id != item.video_id);
            self.saved.recent.insert(0, item);
        }
        self.saved.recent.truncate(RECENT_LIMIT);
        if let Some(message) = playback.take_problem() {
            self.notify(message);
        }
        if playback.version() != self.synced {
            self.synced = playback.version();
            self.saved.queue = playback.queue().to_vec();
            self.saved.unshuffled = playback.unshuffled().to_vec();
            self.saved.current = playback.current();
            self.saved.repeat = playback.repeat();
            self.saved.shuffle = playback.shuffle();
        }
    }

    fn drain(&mut self, playback: &mut Playback) -> Option<Duration> {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Part(ticket, order, sections) if self.ledger.is_current(&Route::Home, ticket) => {
                    self.home_parts.push((order, sections));
                    self.home_parts.sort_by_key(|(order, _)| *order);
                    if self.home_cached.is_none() {
                        self.pages.insert(Route::Home, Load::Ready(Box::new(self.home_page(true))));
                    }
                }
                Event::Part(..) => {}
                Event::CachedHome(ticket, sections)
                    if self.ledger.is_current(&Route::Home, ticket)
                        && !self.yt.signed_in()
                        && self.home_parts.is_empty()
                        && matches!(self.pages.get(&Route::Home), Some(Load::Loading)) =>
                {
                    self.pages
                        .insert(Route::Home, Load::Ready(Box::new(Self::home_page_of(sections.clone(), true))));
                    self.home_cached = Some(sections);
                }
                Event::CachedHome(..) => {}
                Event::FullSection(route, ticket, at, target, items) => {
                    if self.ledger.is_current(&route, ticket)
                        && let Some(Load::Ready(page)) = self.pages.get_mut(&route)
                    {
                        settle_section(page, at, &target, items);
                    }
                    self.fetching_all.remove(&(route, at));
                }
                Event::Page(route, ticket, result) => {
                    if matches!(route, Route::Search(_))
                        && let Some(next) = self.searches.finished()
                    {
                        self.start_load(&next);
                    }
                    if self.ledger.is_current(&route, ticket) {
                        self.settle_page(route, result, playback);
                    }
                }
                Event::KeptFailed(message) => self.notify(message),
                Event::Library(batch, _) if !self.ledger.is_current(&Route::Library, batch) => {}
                Event::Library(_, parts) => {
                    for (source, items) in &parts {
                        if items.is_some() && !self.library_loaded.contains(source) {
                            self.library_loaded.push(*source);
                        }
                    }
                    self.library = library::merge_library(&self.library, parts);
                    self.saved
                        .sidebar
                        .reconcile(&self.saved.pinned, &self.library, &self.library_loaded);
                    self.rebuild_catalog();
                }
                Event::Accounts(batch, accounts) if self.yt.signed_in() && self.ledger.is_current(&Route::Library, batch) => {
                    self.accounts = accounts;
                }
                Event::Accounts(..) => {}
                Event::Liked(batch, items) if self.yt.signed_in() && self.ledger.is_current(&Route::Library, batch) => {
                    let shown = std::mem::replace(&mut self.saved.liked, items);
                    self.saved.signed_out_liked.get_or_insert(shown);
                }
                Event::Liked(..) => {}
                Event::LikeRejected(session, item, message) => {
                    if self.yt.signed_in() && self.ledger.in_session(session) {
                        toggle(&mut self.saved.liked, item);
                    }
                    self.notify(message);
                }
                Event::Cover(video_id, cover) => {
                    self.cover_lookups -= 1;
                    if self.saved.covers.known.len() >= REMEMBERED_COVERS {
                        self.saved.covers.known.clear();
                    }
                    if let Some(cover) = cover {
                        self.saved.covers.known.insert(video_id, cover);
                    }
                }
                Event::SignedIn(Ok((account, cookie))) if self.sign_in.is_some() => {
                    let sender = self.sender.clone();
                    self.saver.submit(move || {
                        if let Err(message) = auth::store(&cookie) {
                            let _ = sender.send(Event::KeptFailed(message));
                            wake::wake();
                        }
                    });
                    self.saved.account = Some(account);
                    self.sign_in = None;
                    self.refresh();
                }
                Event::AccountRestored(asked_with, restored) => {
                    self.restoring_account = false;
                    let same_session = self.yt.session().is_some_and(|now| auth::same_login(&now, &asked_with));
                    match restored {
                        Ok(account) if same_session && self.saved.account.is_none() => self.saved.account = Some(account),
                        Err(message) if same_session => eprintln!("Could not confirm the saved YouTube sign-in: {message}"),
                        _ => {}
                    }
                }
                Event::SignedIn(Ok(_)) => self.yt.set_session(None),
                Event::SignedIn(Err(message)) => {
                    if let Some(sign_in) = &mut self.sign_in {
                        sign_in.busy = false;
                        sign_in.status = message;
                    }
                }
                Event::Discord(linked) => self.discord_linked = Some(linked),
                Event::Pressed(action) => self.apply(action, playback),
                Event::Lyrics(video_id, found) => {
                    if let Some((_, words)) = self.lyrics.as_mut().filter(|(wanted, _)| *wanted == video_id) {
                        *words = match found {
                            Ok(Some(lyrics)) => Words::Ready(lyrics),
                            Ok(None) => Words::Missing,
                            Err(_) => Words::Failed,
                        };
                    }
                }
                Event::Translation(video_id, target, found) => {
                    let current = self
                        .translation
                        .as_ref()
                        .is_some_and(|(known, language, _)| *known == video_id && *language == target);
                    if current {
                        let state = match found {
                            Ok(lines) => {
                                if self.translations.len() > TRANSLATIONS_KEPT {
                                    self.translations.clear();
                                }
                                self.translations.insert((video_id.clone(), target.clone()), lines.clone());
                                Translation::Ready(lines)
                            }
                            Err(failure) => Translation::Failed(failure),
                        };
                        self.translation = Some((video_id, target, state));
                    }
                }
                Event::Release(version) if update::is_beta(&version) && !self.saved.beta_updates => {}
                Event::Release(version) => {
                    self.offer(
                        format!("{APP_NAME} {version} is out"),
                        Some(("Update", Action::GetUpdate)),
                        UPDATE_NOTICE_TIME,
                    );
                    self.update = Some(version);
                }
                Event::Updated(Ok(program)) => {
                    self.restart = Some(program);
                    tray::begin_quit();
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Event::Updated(Err(reason)) => {
                    self.updating = false;
                    let page = Some(("Download page", Action::OpenRelease));
                    self.offer(format!("The update did not install: {reason}"), page, UPDATE_NOTICE_TIME);
                }
            }
        }
        if let Some(rejected) = self.yt.take_expired() {
            self.saver.submit(move || auth::forget_if_stored(&rejected));
            self.leave_session();
            self.notify("Your YouTube session ended. Sign in again.");
        }
        let mut repaint_after = None;
        if let Some(typed) = self.typed {
            match requests::typing_state(Some(typed), Instant::now(), SEARCH_DEBOUNCE) {
                Typing::Search => {
                    self.typed = None;
                    let query = self.query.trim().to_owned();
                    if !query.is_empty() && links::parse(&query).is_none() {
                        self.go(Route::Search(query));
                    }
                }
                Typing::Wait(left) => repaint_after = Some(left),
                Typing::Idle => {}
            }
        }
        if let Some(notice) = &self.notice {
            let left = notice.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.notice = None;
                self.replaced = None;
            } else {
                repaint_after = Some(repaint_after.map_or(left, |sooner| sooner.min(left)));
            }
        }
        repaint_after
    }

    fn settle_page(&mut self, route: Route, result: Result<Box<Page>, String>, playback: &mut Playback) {
        let current = route == *self.route();
        match (&route, result) {
            (Route::Home, result) => {
                let cached = self.home_cached.take().filter(|_| result.is_err() && self.home_parts.is_empty());
                let page = match cached {
                    Some(sections) => Self::home_page_of(sections, false),
                    None => self.home_page(false),
                };
                if result.is_ok() {
                    self.write_public_home();
                }
                let load = match result {
                    Err(message) if page.sections.is_empty() => Load::Failed(message),
                    _ => Load::Ready(Box::new(page)),
                };
                self.pages.insert(Route::Home, load);
            }
            (_, Ok(page)) => {
                let wanted = matches!(&route, Route::Search(query) if self.autoplay.as_ref() == Some(query));
                let first = page.songs().into_iter().next().filter(|_| wanted);
                self.grow_queue(&route, &page, playback);
                self.pages.insert(route, Load::Ready(page));
                if let Some(song) = first {
                    self.autoplay = None;
                    self.play(playback, vec![song], 0);
                }
            }
            (_, Err(message)) => match self.pages.get_mut(&route) {
                Some(Load::Ready(page)) => page.partial = false,
                _ => drop(self.pages.insert(route, Load::Failed(message))),
            },
        }
        if current {
            self.stale_results = None;
        }
    }

    fn restart_hotkeys(&mut self) {
        self.hotkeys = None;
        self.hotkey_taken.clear();
        if !self.saved.hotkeys || self.recording.is_some() {
            return;
        }
        let bindings = Command::ALL
            .into_iter()
            .filter_map(|command| Some((command, self.saved.hotkey_combos[command as usize]?)))
            .collect();
        let sender = self.sender.clone();
        let press = move |command: Command| {
            let _ = sender.send(Event::Pressed(command.action()));
            wake::wake();
        };
        if let Some((hotkeys, taken)) = Hotkeys::start(bindings, press) {
            self.hotkeys = Some(hotkeys);
            self.hotkey_taken = taken;
        }
    }

    fn restart_tray(&mut self) {
        self.tray = None;
        if !self.saved.hide_on_close {
            return;
        }
        self.tray = Tray::start(self.window, self.ctx.clone());
    }

    fn set_recording(&mut self, command: Option<Command>) {
        if self.recording != command {
            self.recording = command;
            self.restart_hotkeys();
        }
    }

    fn bind(&mut self, command: Command, combo: Option<Combo>) {
        for other in &mut self.saved.hotkey_combos {
            if combo.is_some() && *other == combo {
                *other = None;
            }
        }
        self.saved.hotkey_combos[command as usize] = combo;
        self.restart_hotkeys();
    }

    fn record(&mut self, ctx: &egui::Context) -> bool {
        if *self.route() != Route::Settings {
            self.set_recording(None);
        }
        let Some(command) = self.recording else {
            return false;
        };
        let pressed = ctx.input_mut(|input| {
            let pressed = input.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            });
            input
                .events
                .retain(|event| !matches!(event, egui::Event::Key { .. } | egui::Event::Text(_)));
            pressed
        });
        match pressed {
            Some((Key::Escape, _)) => self.set_recording(None),
            Some((Key::Backspace | Key::Delete, _)) => {
                self.set_recording(None);
                self.bind(command, None);
            }
            Some((key, modifiers)) => {
                if let Some(combo) = Combo::from_input(key, modifiers) {
                    self.set_recording(None);
                    self.bind(command, Some(combo));
                }
            }
            None => {}
        }
        true
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Vec<Action> {
        let mut out = Vec::new();
        let ctx_wants_keyboard = ctx.wants_keyboard_input();
        let free = !ctx_wants_keyboard && ctx.memory(|memory| memory.focused().is_none());
        ctx.input_mut(|input| {
            if input.consume_key(Modifiers::COMMAND, Key::K) || (free && input.consume_key(Modifiers::NONE, Key::Slash)) {
                self.focus_search = true;
            }
            if !ctx_wants_keyboard && input.consume_key(Modifiers::COMMAND, Key::B) {
                out.push(Action::SidebarCollapsed(!self.saved.sidebar.collapsed));
            }
            if input.consume_key(Modifiers::ALT, Key::ArrowLeft) || input.pointer.button_pressed(PointerButton::Extra1) {
                out.push(Action::Back);
            }
            if input.consume_key(Modifiers::ALT, Key::ArrowRight) || input.pointer.button_pressed(PointerButton::Extra2) {
                out.push(Action::Forward);
            }
            if input.consume_key(Modifiers::COMMAND, Key::R) || input.consume_key(Modifiers::NONE, Key::F5) {
                out.push(Action::Reload);
            }
            if input.consume_key(Modifiers::COMMAND, Key::ArrowRight) {
                out.push(Action::Next);
            }
            if input.consume_key(Modifiers::COMMAND, Key::ArrowLeft) {
                out.push(Action::Previous);
            }
            if free && input.consume_key(Modifiers::NONE, Key::Space) {
                out.push(Action::Toggle);
            }
            if free && input.consume_key(Modifiers::COMMAND, Key::Z) {
                out.push(Action::Undo);
            }
            if self.expanded && free && input.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(Action::Expand(false));
            }
            if input.consume_key(Modifiers::COMMAND, Key::Equals) || input.consume_key(Modifiers::COMMAND, Key::Plus) {
                out.push(Action::ScaleStep(1));
            }
            if input.consume_key(Modifiers::COMMAND, Key::Minus) {
                out.push(Action::ScaleStep(-1));
            }
            if input.consume_key(Modifiers::COMMAND, Key::Num0) {
                out.push(Action::UiScale(1.0));
            }
        });
        out
    }

    fn apply(&mut self, action: Action, playback: &mut Playback) {
        match action {
            Action::Go(route) => {
                self.expanded = false;
                self.go(submitted(route));
            }
            Action::Back if self.expanded => self.expanded = false,
            Action::Back if self.at > 0 => self.step(self.at - 1),
            Action::Forward if self.at + 1 < self.history.len() => self.step(self.at + 1),
            Action::Back | Action::Forward => {}
            Action::ShowAll(at) => {
                let route = self.route().clone();
                let target = match self.pages.get(&route) {
                    Some(Load::Ready(page)) => page.sections.get(at).and_then(|section| section.all.clone()),
                    _ => None,
                };
                if let Some(target) = target
                    && let Some(ticket) = self.ledger.current(&route)
                    && self.fetching_all.insert((route.clone(), at))
                {
                    self.background(move |yt| {
                        let items = yt.full_section(&target).unwrap_or_default();
                        Some(Event::FullSection(route, ticket, at, target, items))
                    });
                }
            }
            Action::Reload => {
                let route = self.route().clone();
                if route == Route::Library {
                    self.load_library();
                } else {
                    self.pages.remove(&route);
                    self.ensure(&route);
                }
            }
            Action::Play(items, index) => {
                let growing = self.growing_list(&items);
                self.play(playback, items, index);
                self.growing = growing;
            }
            Action::Jump(index) => playback.jump(index),
            Action::PlayNext(item) => playback.play_next(item),
            Action::Enqueue(item) => playback.enqueue(item),
            Action::Remove(index) => playback.remove(index),
            Action::Toggle | Action::Next | Action::Previous | Action::Seek(_) | Action::Pause(_) => playback.press(action),
            Action::Volume(volume) => {
                self.saved.volume = volume.clamp(0.0, 1.0);
                playback.player.set_volume(self.saved.volume);
            }
            Action::VolumeBy(step) => self.apply(Action::Volume(self.saved.volume + step), playback),
            Action::GlobalHotkeys(enabled) => {
                self.saved.hotkeys = enabled;
                self.recording = None;
                self.restart_hotkeys();
            }
            Action::HideOnClose(enabled) => {
                self.saved.hide_on_close = enabled;
                self.restart_tray();
            }
            Action::UiScale(scale) => {
                self.saved.ui_scale = crate::scale::sanitized(scale);
                self.zoom_immediate = true;
                let label = crate::scale::label(self.saved.ui_scale.unwrap_or(1.0));
                self.notify(format!("Interface scale {label}"));
            }
            Action::ScaleStep(direction) => self.step_scale(direction),
            Action::Record(command) => self.set_recording(command),
            Action::ResetHotkeys => {
                self.saved.hotkey_combos = hotkeys::standard_combos();
                self.recording = None;
                self.restart_hotkeys();
            }
            Action::ToggleOverlay => {
                self.overlay_open = overlay_after_toggle(self.saved.overlay, self.overlay_open);
                self.overlay_origin = self.saved.overlay_position;
            }
            Action::OverlayEnabled(enabled) => {
                self.saved.overlay = enabled;
                self.overlay_open = false;
            }
            Action::OverlayOpacity(opacity) => self.saved.overlay_opacity = usable_opacity(opacity),
            Action::OverlayMoved(position) => self.saved.overlay_position = Some(position),
            Action::OverlayResetPosition => {
                self.saved.overlay_position = None;
                self.overlay_origin = None;
                self.overlay_snapping = self.overlay_open;
            }
            Action::OverlaySnapped => self.overlay_snapping = false,
            Action::OverlayControls(shown) => self.saved.overlay_controls = shown,
            Action::OverlayNextUp(shown) => self.saved.overlay_next_up = shown,
            Action::EvenVolume(even) => {
                self.saved.normalize_volume = even;
                playback.player.set_even_volume(even);
            }
            Action::Sleep(choice) => playback.set_sleep(choice),
            Action::Like(item) => {
                let liked = !self.saved.liked.iter().any(|known| known.key() == item.key());
                toggle(&mut self.saved.liked, item.clone());
                if self.yt.signed_in() && item.is_song() {
                    let session = self.ledger.session();
                    self.background(move |yt| {
                        let problem = yt.rate(&item.video_id, liked).err()?;
                        Some(Event::LikeRejected(session, item, format!("Like not saved. {problem}")))
                    });
                }
            }
            Action::Share(item) => {
                let link = share_link(&item);
                if link.is_empty() {
                    return;
                }
                self.ctx.copy_text(link);
                self.notify("Copied share link");
            }
            Action::Pin(item) => {
                let was_saved = self.saved.pinned.iter().any(|known| known.key() == item.key());
                toggle(&mut self.saved.pinned, item.clone());
                self.rebuild_catalog();
                if was_saved {
                    if !self.library.iter().any(|remote| remote.browse_id == item.browse_id) {
                        self.saved.sidebar.unpin_item(&item.browse_id);
                    }
                    self.notify("Removed from library");
                } else {
                    let action = (!self.saved.sidebar.shows_in_sidebar(&item.browse_id))
                        .then_some(("Add to sidebar", Action::ToggleSidebarPin(item)));
                    self.notice = Some(Notice {
                        text: "Saved to library".to_owned(),
                        action,
                        until: Instant::now() + NOTICE_TIME,
                    });
                }
            }
            Action::ToggleSidebarPin(item) => {
                if self.catalog.get(&item.browse_id).is_none() && !item.is_song() && !item.browse_id.is_empty() {
                    self.saved.pinned.push(item.clone());
                    self.rebuild_catalog();
                }
                let pinned = self.saved.sidebar.toggle_sidebar_item(&item);
                self.notify(if pinned { "Added to sidebar" } else { "Removed from sidebar" });
            }
            Action::SidebarMode(mode) => self.saved.sidebar.mode = mode,
            Action::SidebarCompact(compact) => self.saved.sidebar.compact = compact,
            Action::SidebarCollapsed(collapsed) => {
                self.saved.sidebar.collapsed = collapsed;
                if collapsed {
                    self.sidebar_search_open = false;
                    self.sidebar_filter.clear();
                }
            }
            Action::SidebarWidth(width) => self.saved.sidebar.width = usable_sidebar_width(width),
            Action::SidebarShowLiked(show) => self.saved.sidebar.show_liked = show,
            Action::SidebarShowRecent(show) => self.saved.sidebar.show_recent = show,
            Action::SidebarShowFilters(show) => {
                self.saved.sidebar.show_filters = show;
                if !show {
                    self.sidebar_kind = None;
                }
            }
            Action::SidebarKindFilter(kind) => self.sidebar_kind = kind,
            Action::SidebarToggleSearch => {
                self.sidebar_search_open ^= true;
                if self.sidebar_search_open {
                    self.sidebar_search_focus = true;
                } else {
                    self.sidebar_filter.clear();
                }
            }
            Action::SidebarReorder(slot, target) => {
                let all = self.catalog();
                self.saved.sidebar.reorder(&slot, target, &all);
            }
            Action::SidebarMoveStep(slot, delta) => {
                let all = self.catalog();
                self.saved.sidebar.move_step(&slot, delta, &all);
            }
            Action::SidebarReset => {
                self.saved.sidebar.reset_sidebar();
                self.sidebar_filter.clear();
                self.sidebar_search_open = false;
                self.sidebar_kind = None;
                self.library_folder = None;
                self.notify("Sidebar reset to defaults");
            }
            Action::ToggleFolder(folder_id) => self.saved.sidebar.toggle_folder_open(&folder_id),
            Action::OpenFolderEditor(id) => {
                let (name, color) = id
                    .as_deref()
                    .and_then(|folder_id| self.saved.sidebar.folder(folder_id))
                    .map_or((String::new(), 0), |folder| (folder.name.clone(), folder.color));
                self.folder_editor = Some(FolderEditor {
                    id,
                    name,
                    color,
                    focus: true,
                });
            }
            Action::CloseFolderEditor => self.folder_editor = None,
            Action::SaveFolder { id, name, color } => {
                match id {
                    Some(folder_id) => {
                        self.saved.sidebar.rename_folder(&folder_id, &name);
                        self.saved.sidebar.set_folder_color(&folder_id, color);
                    }
                    None => {
                        let created = self.saved.sidebar.create_folder(&name);
                        self.saved.sidebar.set_folder_color(&created, color);
                    }
                }
                self.folder_editor = None;
            }
            Action::SetFolderColor(folder_id, color) => self.saved.sidebar.set_folder_color(&folder_id, color),
            Action::DeleteFolder(folder_id) => {
                if self.library_folder.as_deref() == Some(folder_id.as_str()) {
                    self.library_folder = None;
                }
                self.saved.sidebar.delete_folder(&folder_id);
                self.notify("Deleted folder");
            }
            Action::AddToFolder(folder_id, item) => {
                self.saved.sidebar.add_to_folder(&folder_id, &item);
                if let Some(folder) = self.saved.sidebar.folder(&folder_id) {
                    let name = folder.name.clone();
                    self.notify(format!("Added to {name}"));
                }
            }
            Action::RemoveFromFolder(folder_id, browse_id) => {
                self.saved.sidebar.remove_from_folder(&folder_id, &browse_id);
            }
            Action::OpenTagEditor(item) => {
                self.tag_editor = Some(TagEditor {
                    item,
                    draft: String::new(),
                    focus: true,
                });
            }
            Action::CloseTagEditor => self.tag_editor = None,
            Action::AddTag(browse_id, tag) => {
                self.saved.sidebar.add_tag(&browse_id, &tag);
                if let Some(editor) = &mut self.tag_editor {
                    editor.draft.clear();
                    editor.focus = true;
                }
            }
            Action::RemoveTag(browse_id, tag) => {
                self.saved.sidebar.remove_tag(&browse_id, &tag);
                if self.library_tag.as_deref().is_some_and(|active| {
                    active.eq_ignore_ascii_case(&tag)
                        && !self
                            .saved
                            .sidebar
                            .all_tags()
                            .iter()
                            .any(|existing| existing.eq_ignore_ascii_case(active))
                }) {
                    self.library_tag = None;
                }
            }
            Action::LibraryTab(tab) => {
                self.library_tab = tab;
                if tab != LibraryTab::Folders {
                    self.library_folder = None;
                }
            }
            Action::LibraryView(view) => self.saved.sidebar.library_view = view,
            Action::LibrarySort(sort) => self.saved.sidebar.library_sort = sort,
            Action::LibraryTag(tag) => self.library_tag = tag,
            Action::LibraryFolder(folder_id) => {
                self.library_folder = folder_id;
                if self.library_folder.is_some() {
                    self.library_tab = LibraryTab::Folders;
                }
            }
            Action::ToggleQueue => {
                let opening = !self.queue_shown();
                self.saved.queue_open = opening;
                self.queue_forced = opening;
            }
            Action::QueueWidth(width) => self.saved.queue_width = usable_queue_width(width),
            Action::ToggleShuffle => playback.toggle_shuffle(),
            Action::CycleRepeat => playback.cycle_repeat(),
            Action::OpenSignIn => {
                let browsers = auth::installed_browsers();
                let chosen = auth::chosen_index(&browsers, &self.saved.browser);
                self.sign_in = Some(SignIn {
                    browsers,
                    chosen,
                    ..SignIn::default()
                });
            }
            Action::PickBrowser(at) => {
                if let Some(sign_in) = &mut self.sign_in
                    && let Some(browser) = sign_in.browsers.get(at)
                {
                    sign_in.chosen = at;
                    sign_in.picking = false;
                    self.saved.browser = browser.name.to_owned();
                    self.launch_browser_sign_in();
                }
            }
            Action::ClosePicker => {
                if let Some(sign_in) = &mut self.sign_in {
                    sign_in.picking = false;
                }
            }
            Action::CloseSignIn => {
                self.cancel_sign_in.store(true, Relaxed);
                self.sign_in = None;
            }
            Action::BrowserSignIn => match &mut self.sign_in {
                Some(sign_in) if sign_in.browsers.len() > 1 => sign_in.picking = true,
                _ => self.launch_browser_sign_in(),
            },
            Action::CookieSignIn => {
                let pasted = self.sign_in.as_ref().map(|sign_in| sign_in.cookie.clone()).unwrap_or_default();
                self.start_sign_in("Checking with YouTube.", move || auth::clean_cookie(&pasted));
            }
            Action::SignOut => self.sign_out(),
            Action::SwitchAccount(account) => {
                self.yt.act_as(&account.page);
                self.saved.account = Some(account);
                self.refresh();
            }
            Action::Undo => {
                if let Some(replaced) = self.replaced.take() {
                    self.notice = None;
                    playback.restore(replaced);
                }
            }
            Action::GetUpdate => {
                let Some(version) = self.update.clone().filter(|_| !self.updating) else {
                    return;
                };
                match update::plan() {
                    Plan::InPlace => {
                        self.updating = true;
                        self.offer(
                            format!("Downloading {APP_NAME} {version}. It restarts by itself."),
                            None,
                            UPDATE_NOTICE_TIME,
                        );
                        self.background(move |yt| Some(Event::Updated(update::install(&yt.agent, &version))));
                    }
                    Plan::PackageManager(command) => {
                        self.offer(
                            format!("{APP_NAME} {version} is out. Update it with: {command}"),
                            None,
                            UPDATE_NOTICE_TIME,
                        );
                    }
                    Plan::DownloadPage => self.apply(Action::OpenRelease, playback),
                }
            }
            Action::BetaUpdates(enabled) => {
                self.saved.beta_updates = enabled;
                self.saved.beta_stay = false;
                if self.update.as_deref().is_some_and(update::is_beta) {
                    self.update = None;
                }
                self.check_for_update(false);
            }
            Action::StayOnBeta => self.saved.beta_stay = true,
            Action::LeaveBeta => {
                if self.updating {
                    return;
                }
                let Ok(live_state) = serde_json::to_vec(&self.saved) else {
                    self.notify("Your data could not be prepared for a backup, so nothing was changed.");
                    return;
                };
                self.updating = true;
                self.offer(
                    format!("Going back to the latest stable release. Your data is backed up first. {APP_NAME} restarts by itself."),
                    None,
                    UPDATE_NOTICE_TIME,
                );
                self.background(move |yt| Some(Event::Updated(update::downgrade_to_stable(&yt.agent, &live_state, VERSION))));
            }
            Action::OpenRelease => {
                self.notice = None;
                self.ctx.open_url(egui::OpenUrl::new_tab(LATEST_RELEASE));
            }
            Action::CloseNotes => self.notes.clear(),
            Action::Move(from, gap) => playback.reorder(from, gap),
            Action::Expand(open) => self.expanded = open && self.saved.current.is_some(),
            Action::RomanizeLyrics(romanized) => self.saved.lyrics_romanized = romanized,
            Action::TranslateLyrics(on) => {
                self.saved.lyrics_translated = on;
                if matches!(self.translation, Some((_, _, Translation::Failed(_)))) {
                    self.translation = None;
                }
            }
            Action::TranslationLanguage(code) => self.saved.translation_language = code,
            Action::TranslationKeyTyped(text) => self.translation_draft = text,
            Action::TranslationKeyKept => {
                let key = self.translation_draft.trim().to_owned();
                if key != self.translation_key {
                    let (kept, sender) = (key.clone(), self.sender.clone());
                    self.saver.submit(move || {
                        if let Err(message) = auth::store_translation_key(&kept) {
                            let _ = sender.send(Event::KeptFailed(message));
                            wake::wake();
                        }
                    });
                    self.translation_key = key;
                    self.translation = None;
                }
            }
            Action::ShowLyrics(open) => {
                self.saved.lyrics_open = open;
                if matches!(self.lyrics, Some((_, Words::Failed))) {
                    self.lyrics = None;
                }
            }
            Action::ClearHistory => {
                let undo = Action::RestoreHistory(std::mem::take(&mut self.saved.recent));
                self.offer("History cleared", Some(("Undo", undo)), NOTICE_TIME);
                self.rebuild_home();
            }
            Action::RestoreHistory(recent) => {
                self.saved.recent = recent;
                self.notice = None;
                self.rebuild_home();
            }
            Action::ShowOnDiscord(shown) => {
                self.saved.discord = shown;
                self.discord_linked = None;
                self.discord = shown.then(|| link_discord(&self.sender));
            }
            Action::DiscordHeadline(headline) => self.saved.discord_headline = headline,
            Action::DiscordName(name) => {
                self.saved.discord_name = name;
                self.saved.discord_headline = Headline::Custom;
            }
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
impl App {
    pub fn parking(&self) -> bool {
        self.parking
    }

    fn start_parking(&mut self) {
        self.parking = true;
        wake::point_at_parked();
    }

    fn let_go_of_the_window(&mut self) {
        self.art = Art::idle();
        self.ctx = egui::Context::default();
        self.set_recording(None);
        self.overlay_open &= hotkeys::layer_overlay();
        self.fitted = None;
    }

    pub fn attach(&mut self, cc: &eframe::CreationContext<'_>) {
        ui::install(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|options| options.zoom_with_keyboard = false);
        self.ctx = cc.egui_ctx.clone();
        self.zoom_immediate = true;
        wake::point_at_window(self.ctx.clone());
        self.art = Art::new(wake::wake, self.yt.agent.clone(), self.disk.clone());
        self.title_bar = ui::TitleBar::new(cc);
        self.window = tray::window_of(cc);
        self.geometry = cc.storage.and_then(|storage| storage.get_string(WINDOW_KEY));
        self.parking = false;
        self.fresh_window = true;
    }

    pub fn step_unseen(&mut self) -> (bool, bool) {
        let playback = self.playback.clone();
        let mut playback = playback.lock().unwrap();
        self.sync(&mut playback);
        self.drain(&mut playback);
        let layered = hotkeys::layer_overlay();
        let shown = layered && self.saved.overlay && self.overlay_open;
        let actions = if layered { ui::layer_overlay(self, shown) } else { Vec::new() };
        for action in actions {
            self.apply(action, &mut playback);
        }
        self.sync(&mut playback);
        drop(playback);
        self.look_up_covers();
        self.publish_presence();
        (self.playing() || self.player.loading(), shown)
    }

    pub fn keep_state(&mut self) {
        self.collect_saved();
        if let Some(files) = crate::parked::Files::of_profile() {
            files.write_state(&self.saved);
        }
    }

    pub fn finish_unseen(&mut self) {
        self.keep_state();
        self.saver.finish();
        if let Some(program) = &self.restart {
            update::restart(program, &crate::profile_arguments());
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if cfg!(windows) {
            egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        } else {
            egui::Color32::TRANSPARENT.to_normalized_gamma_f32()
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(feature = "capture")]
        if let Some(capture) = &mut self.capture {
            capture.begin_update();
            if !self.first_update_seen {
                self.first_update_seen = true;
                crate::phase("first update begins");
            }
        }
        wake::frame_drawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        if std::mem::take(&mut self.fresh_window) {
            tray::present_new_window(ctx);
        }
        if ctx.input(|input| input.viewport().close_requested()) {
            match tray::on_close_request(self.tray.is_some()) {
                Closing::Quit => {}
                Closing::Hide => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    if let Some(tray) = &self.tray {
                        tray.hide();
                    }
                }
                Closing::Park => {
                    #[cfg(all(unix, not(target_os = "macos")))]
                    self.start_parking();
                }
            }
        } else if cfg!(all(unix, not(target_os = "macos"))) && tray::quitting() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let (size, minimized, monitor, resizable, native) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                input.content_rect().size(),
                viewport.minimized == Some(true),
                viewport.monitor_size,
                viewport.maximized != Some(true) && viewport.fullscreen != Some(true),
                viewport.native_pixels_per_point,
            )
        });
        self.native_pixels = native;
        let zoom_settled = ctx.zoom_factor() == self.sized_for_zoom;
        if !zoom_settled {
            self.sized_for_zoom = ctx.zoom_factor();
            self.fitted = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(WINDOW_MIN.into()));
        }
        if zoom_settled
            && let Some(monitor) = monitor
            && native.is_some()
        {
            let pixels = ctx.pixels_per_point();
            self.monitor_fit = Some(crate::scale::largest_fit((monitor.x * pixels, monitor.y * pixels)));
        }
        let wanted_zoom = self.ui_scale().zip(native).map(|(absolute, native)| absolute / native);
        if let Some(scale) = wanted_zoom
            && ctx.zoom_factor() != scale
        {
            let since = self
                .zoom_pending
                .filter(|(held, _)| *held == scale)
                .map_or(Instant::now(), |(_, since)| since);
            if self.zoom_immediate || since.elapsed() > Duration::from_millis(300) {
                self.zoom_immediate = false;
                ctx.set_zoom_factor(scale);
                self.zoom_pending = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
                self.zoom_pending = Some((scale, since));
            }
        } else {
            self.zoom_pending = None;
        }
        if zoom_settled {
            self.keep_window_on_screen(ctx, size, monitor, minimized, resizable);
        }
        self.art.begin_frame(ctx);
        let playback = self.playback.clone();
        let mut playback = playback.lock().unwrap();
        self.sync(&mut playback);
        if let Some(after) = self.drain(&mut playback) {
            ctx.request_repaint_after(after);
        }
        let mut actions = if self.record(ctx) { Vec::new() } else { self.shortcuts(ctx) };
        actions.extend(ui::draw(self, ctx));
        actions.extend(ui::overlay(self, ctx));
        for action in actions {
            self.apply(action, &mut playback);
        }
        self.sync(&mut playback);
        #[cfg(feature = "capture")]
        if let Some(mut capture) = self.capture.take() {
            capture.end_update(self, ctx, &mut playback);
            self.capture = Some(capture);
            if !self.first_update_ended {
                self.first_update_ended = true;
                crate::phase("first update ends");
            }
            if !self.home_phase_seen && !self.home_parts.is_empty() {
                self.home_phase_seen = true;
                crate::phase("first frame with home content");
            }
        }
        drop(playback);
        self.look_up_covers();
        self.look_up_lyrics();
        self.look_up_translation();
        if self.playing() || self.player.loading() {
            ctx.request_repaint_after(PROGRESS_TICK);
        }
        if !minimized && let Some(after) = self.sleep.next_label_change(Instant::now()) {
            ctx.request_repaint_after(after);
        }
        self.publish_presence();
    }

    #[cfg(feature = "capture")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(capture) = &mut self.capture {
            raw_input.events.extend(capture.take_events());
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(all(unix, not(target_os = "macos")))]
        let used_again = self.parking;
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        let used_again = false;
        self.saver.settle(used_again);
        tray::release_activation();
        #[cfg(all(unix, not(target_os = "macos")))]
        if self.parking {
            self.let_go_of_the_window();
        }
        if let Some(program) = &self.restart {
            update::restart(program, &crate::profile_arguments());
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let minimized = self.ctx.input(|input| input.viewport().minimized == Some(true));
        match (&self.geometry, minimized) {
            (Some(geometry), true) => storage.set_string(WINDOW_KEY, geometry.clone()),
            (_, true) => {}
            (_, false) => self.geometry = storage.get_string(WINDOW_KEY),
        }
        self.collect_saved();
        eframe::set_value(storage, eframe::APP_KEY, &self.saved);
        #[cfg(all(unix, not(target_os = "macos")))]
        crate::parked::forget_superseded();
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn starting_state(cc: &eframe::CreationContext<'_>) -> Saved {
    crate::parked::recover(stored_state(cc))
}

fn stored_state(cc: &eframe::CreationContext<'_>) -> Option<Saved> {
    let storage = cc.storage?;
    let state = eframe::get_value(storage, eframe::APP_KEY);
    if state.is_none()
        && let Some(raw) = storage.get_string(eframe::APP_KEY)
    {
        update::keep_unreadable_state(&raw);
    }
    state
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn starting_state(cc: &eframe::CreationContext<'_>) -> Saved {
    stored_state(cc).unwrap_or_default()
}

impl Drop for App {
    fn drop(&mut self) {
        tray::release_activation();
    }
}

fn link_discord(sender: &Sender<Event>) -> Discord {
    let sender = sender.clone();
    Discord::start(move |linked| {
        let _ = sender.send(Event::Discord(linked));
        wake::wake();
    })
}

fn overlay_after_toggle(enabled: bool, open: bool) -> bool {
    enabled && !open
}

pub fn usable_queue_width(width: f32) -> f32 {
    if width.is_nan() {
        QUEUE_WIDTH_DEFAULT
    } else {
        width.clamp(QUEUE_WIDTH_MIN, QUEUE_WIDTH_MAX)
    }
}

pub fn usable_opacity(opacity: f32) -> f32 {
    if opacity.is_nan() {
        OVERLAY_OPACITY_DEFAULT
    } else {
        opacity.clamp(OVERLAY_OPACITY_MIN, 1.0)
    }
}

fn toggle(list: &mut Vec<Item>, item: Item) {
    match list.iter().position(|existing| existing.key() == item.key()) {
        Some(at) => drop(list.remove(at)),
        None => list.insert(0, item),
    }
}

fn release_notes(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.trim().trim_start_matches(['-', '*']).trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

fn public_sections(parts: &[(usize, Vec<Section>)]) -> Vec<Section> {
    parts
        .iter()
        .filter(|(order, _)| *order >= FIRST_PUBLIC_ORDER)
        .flat_map(|(_, sections)| sections.iter().cloned())
        .collect()
}

fn settle_section(page: &mut Page, at: usize, target: &Target, items: Vec<Item>) {
    if let Some(section) = page.sections.get_mut(at).filter(|section| section.all.as_ref() == Some(target)) {
        section.all = None;
        if !items.is_empty() {
            section.brief = Some(section.items.len());
            section.items = items;
        }
    }
}

#[cfg(test)]
impl App {
    fn offline(saved: Saved, disk: Option<Arc<Store>>) -> Self {
        let mut client = Client::new(String::new());
        client.agent = ureq::AgentBuilder::new()
            .resolver(|_: &str| -> std::io::Result<Vec<std::net::SocketAddr>> {
                loop {
                    std::thread::park();
                }
            })
            .build();
        let yt = Arc::new(client);
        let (signals, _) = mpsc::channel();
        let player = Player::new(yt.clone(), || {});
        let status = player.status();
        let playback = Arc::new(Mutex::new(Playback::new(player, yt.clone(), signals, &saved)));
        let (sender, events) = mpsc::channel();
        let ctx = egui::Context::default();
        Self {
            #[cfg(feature = "capture")]
            capture: None,
            #[cfg(feature = "capture")]
            first_update_seen: false,
            #[cfg(feature = "capture")]
            first_update_ended: false,
            #[cfg(feature = "capture")]
            home_phase_seen: false,
            title_bar: ui::TitleBar::new(&eframe::CreationContext::_new_kittest(ctx.clone())),
            ctx,
            yt,
            events,
            sender,
            autoplay: None,
            home_parts: Vec::new(),
            home_cached: None,
            public_home_epoch: None,
            disk,
            ledger: Ledger::new(),
            searches: SearchGate::new(),
            stale_results: None,
            saver: auth::Saver::new(),
            geometry: None,
            cancel_sign_in: Arc::default(),
            restoring_account: false,
            cover_queue: Vec::new(),
            cover_tried: HashSet::new(),
            fetching_all: HashSet::new(),
            cover_lookups: 0,
            media: None,
            discord: None,
            hotkeys: None,
            tray: None,
            window: 0,
            fitted: None,
            native_pixels: None,
            zoom_pending: None,
            zoom_immediate: true,
            sized_for_zoom: 1.0,
            monitor_fit: None,
            replaced: None,
            growing: None,
            playback,
            synced: 0,
            sleep: Sleep::Off,
            sign_in: None,
            folder_editor: None,
            tag_editor: None,
            sidebar_filter: String::new(),
            sidebar_search_open: false,
            sidebar_search_focus: false,
            sidebar_kind: None,
            library_tab: LibraryTab::All,
            library_filter: String::new(),
            library_tag: None,
            library_folder: None,
            catalog: Arc::new(Catalog::with_cache(&[], &[], &[])),
            library_loaded: Vec::new(),
            library: Vec::new(),
            accounts: Vec::new(),
            player: status,
            art: Art::idle(),
            history: vec![Route::Home],
            at: 0,
            pages: HashMap::new(),
            query: String::new(),
            typed: None,
            focus_search: false,
            expanded: false,
            lyrics: None,
            translation: None,
            translation_key: String::new(),
            translation_draft: String::new(),
            translations: HashMap::new(),
            saved,
            notice: None,
            update: None,
            updating: false,
            beta_supported: false,
            discord_linked: None,
            hotkey_taken: Vec::new(),
            recording: None,
            overlay_open: false,
            overlay_origin: None,
            overlay_snapping: false,
            queue_forced: false,
            #[cfg(all(unix, not(target_os = "macos")))]
            layer_overlay: std::cell::OnceCell::new(),
            notes: Vec::new(),
            restart: None,
            #[cfg(all(unix, not(target_os = "macos")))]
            parking: false,
            #[cfg(all(unix, not(target_os = "macos")))]
            fresh_window: false,
        }
    }

    fn deliver(&mut self, event: Event) {
        let _ = self.sender.send(event);
        let playback = self.playback.clone();
        self.drain(&mut playback.lock().unwrap());
    }

    fn act(&mut self, action: Action) {
        let playback = self.playback.clone();
        self.apply(action, &mut playback.lock().unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ytm::Layout;

    const SIGNED_IN_COOKIE: &str = "SAPISID=test";

    fn store(name: &str) -> Arc<Store> {
        let folder = std::env::temp_dir().join(format!("tubefast-app-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Store::in_folder_for_tests(&folder)
    }

    fn named(title: &str) -> Item {
        Item {
            title: title.into(),
            video_id: title.into(),
            subtitle: title.into(),
            ..Item::default()
        }
    }

    fn shelf(title: &str) -> Section {
        Section {
            title: title.into(),
            layout: Layout::Compact,
            items: vec![named("song")],
            all: None,
            brief: None,
        }
    }

    fn home_titles(app: &App) -> Vec<String> {
        match app.pages.get(&Route::Home) {
            Some(Load::Ready(page)) => page.sections.iter().map(|section| section.title.clone()).collect(),
            _ => Vec::new(),
        }
    }

    fn finish_home(app: &mut App, title: &str) {
        let ticket = app.ledger.current(&Route::Home).unwrap();
        app.deliver(Event::Part(ticket, FIRST_PUBLIC_ORDER, vec![shelf(title)]));
        app.deliver(Event::Page(Route::Home, ticket, Ok(Box::default())));
        app.saver.drain();
    }

    fn settle_typing(app: &mut App, text: &str) {
        app.query = text.into();
        app.typed = Instant::now().checked_sub(SEARCH_DEBOUNCE);
        assert!(app.typed.is_some());
        let playback = app.playback.clone();
        app.drain(&mut playback.lock().unwrap());
    }

    #[test]
    fn shared_links_open_what_they_were_copied_from() {
        let song = Item {
            video_id: "dQw4w9WgXcQ".into(),
            ..Item::default()
        };
        let link = share_link(&song);
        assert_eq!(submitted(Route::Search(link.clone())), Route::Search(link));
        assert_eq!(
            submitted(Route::Search("https://youtu.be/dQw4w9WgXcQ?si=x".into())),
            Route::Search(share_link(&song))
        );
        for id in ["VLPLabc", "MPREb_abc123", "UCuAXFkgsw1L7xaCfnd5JJOw"] {
            let page = Item {
                browse_id: id.into(),
                ..Item::default()
            };
            assert_eq!(submitted(Route::Search(share_link(&page))), Route::Browse(id.into()));
        }
        let artist = Item {
            artist_id: "UCuAXFkgsw1L7xaCfnd5JJOw".into(),
            ..Item::default()
        };
        assert_eq!(
            submitted(Route::Search(share_link(&artist))),
            Route::Browse(artist.artist_id.clone())
        );
        assert_eq!(submitted(Route::Search("daft punk".into())), Route::Search("daft punk".into()));
    }

    #[test]
    fn a_pasted_link_waits_for_enter() {
        let mut app = App::offline(Saved::default(), None);
        settle_typing(&mut app, "https://music.youtube.com/playlist?list=PLabc");
        assert!(app.typed.is_none());
        assert!(*app.route() == Route::Home);

        app.act(Action::Go(Route::Search(app.query.clone())));
        assert!(*app.route() == Route::Browse("VLPLabc".into()));

        settle_typing(&mut app, "daft punk");
        assert!(*app.route() == Route::Search("daft punk".into()));
    }

    #[test]
    fn a_linked_song_that_arrives_late_neither_plays_nor_takes_over() {
        let mut app = App::offline(Saved::default(), None);
        app.act(Action::Go(Route::Search("https://youtu.be/dQw4w9WgXcQ".into())));
        let linked = app.route().clone();
        let ticket = app.ledger.current(&linked).unwrap();
        app.act(Action::Go(Route::Liked));

        let page = Page {
            sections: vec![shelf("From your link")],
            ..Page::default()
        };
        app.deliver(Event::Page(linked.clone(), ticket, Ok(Box::new(page))));

        assert!(*app.route() == Route::Liked);
        assert!(app.now_playing().is_none());
        assert!(matches!(app.pages.get(&linked), Some(Load::Ready(_))));
    }

    #[test]
    fn reloading_a_search_that_waits_its_turn_still_loads_it() {
        let mut app = App::offline(Saved::default(), None);
        let [first, second, third] = ["a", "b", "c"].map(|query| Route::Search(query.into()));
        for route in [&first, &second, &third] {
            app.go(route.clone());
        }
        app.act(Action::Reload);

        let ticket = app.ledger.current(&first).unwrap();
        app.deliver(Event::Page(first, ticket, Ok(Box::default())));

        assert!(matches!(app.pages.get(&third), Some(Load::Loading)));
        assert!(app.ledger.current(&third).is_some());
    }

    #[test]
    fn clearing_history_drops_what_was_built_from_it_and_undo_brings_it_back() {
        let saved = Saved {
            recent: vec![named("Seed")],
            ..Saved::default()
        };
        let mut app = App::offline(saved, None);
        app.ensure(&Route::Home);
        let old = app.ledger.current(&Route::Home).unwrap();
        app.deliver(Event::Part(old, 0, vec![shelf("More like Seed")]));
        assert_eq!(home_titles(&app), ["More like Seed"]);

        app.act(Action::ClearHistory);
        app.deliver(Event::Part(old, 0, vec![shelf("More like Seed")]));

        assert!(home_titles(&app).is_empty());
        assert_ne!(app.ledger.current(&Route::Home), Some(old));
        assert!(matches!(app.pages.get(&Route::Home), Some(Load::Loading)));

        let cleared = app.ledger.current(&Route::Home).unwrap();
        app.act(Action::RestoreHistory(vec![named("Seed")]));

        assert_eq!(app.saved.recent.len(), 1);
        assert_ne!(app.ledger.current(&Route::Home), Some(cleared));
    }

    #[test]
    fn a_home_asked_for_while_signed_in_never_reaches_the_disk() {
        let disk = store("expired-home");
        let mut app = App::offline(Saved::default(), Some(disk.clone()));
        app.yt.set_session(Some(SIGNED_IN_COOKIE.into()));
        app.ensure(&Route::Home);
        app.yt.set_session(None);

        finish_home(&mut app, "Your mixes");

        assert!(disk.read_home().is_none());
    }

    #[test]
    fn a_home_asked_for_while_signed_out_is_kept_on_disk() {
        let disk = store("public-home");
        let mut app = App::offline(Saved::default(), Some(disk.clone()));
        app.ensure(&Route::Home);

        finish_home(&mut app, "Quick picks");

        assert_eq!(disk.read_home().unwrap()[0].title, "Quick picks");
    }

    #[test]
    fn an_older_library_reload_never_overwrites_a_newer_one() {
        let mut app = App::offline(Saved::default(), None);
        app.yt.set_session(Some(SIGNED_IN_COOKIE.into()));
        app.load_library();
        let older = app.ledger.current(&Route::Library).unwrap();
        app.load_library();
        let newer = app.ledger.current(&Route::Library).unwrap();

        app.deliver(Event::Liked(newer, vec![named("new")]));
        app.deliver(Event::Liked(older, vec![named("old")]));

        assert_eq!(app.saved.liked[0].title, "new");
    }

    #[test]
    fn a_like_rejected_for_the_previous_account_leaves_the_next_one_alone() {
        let mut app = App::offline(Saved::default(), None);
        app.yt.set_session(Some(SIGNED_IN_COOKIE.into()));
        let first_account = app.ledger.session();
        app.act(Action::SwitchAccount(Account {
            name: "second".into(),
            photo: String::new(),
            page: "2".into(),
        }));

        app.deliver(Event::LikeRejected(first_account, named("song"), "Like not saved.".into()));

        assert!(app.saved.liked.is_empty());
        let current = app.ledger.session();
        app.deliver(Event::LikeRejected(current, named("song"), "Like not saved.".into()));
        assert_eq!(app.saved.liked.len(), 1);
    }

    #[test]
    fn only_public_home_sections_are_kept_for_the_disk() {
        let section = |title: &str| Section {
            title: title.into(),
            layout: Layout::Compact,
            items: Vec::new(),
            all: None,
            brief: None,
        };
        let parts = vec![
            (0, vec![section("More like Seed")]),
            (2, vec![section("More like Other")]),
            (FIRST_PUBLIC_ORDER, vec![section("Explore")]),
            (FIRST_PUBLIC_ORDER + 100, vec![section("Quick picks")]),
        ];

        let titles: Vec<String> = public_sections(&parts).into_iter().map(|section| section.title).collect();

        assert_eq!(titles, ["Explore", "Quick picks"]);
    }

    #[test]
    fn full_list_replaces_only_its_own_section_and_failure_keeps_items() {
        let song = |title: &str| Item {
            title: title.into(),
            ..Item::default()
        };
        let target = Target {
            browse_id: "VLOLAK".into(),
            params: String::new(),
        };
        let section = |title: &str| Section {
            title: title.into(),
            layout: Layout::Tracks,
            items: vec![song("shown")],
            all: Some(target.clone()),
            brief: None,
        };
        let mut page = Page {
            sections: vec![section("Songs"), section("Albums")],
            ..Page::default()
        };
        let moved = Target {
            browse_id: "MPAD".into(),
            params: "x".into(),
        };
        settle_section(&mut page, 1, &moved, vec![song("a")]);
        assert_eq!(page.sections[1].items.len(), 1);
        assert!(page.sections[1].all.is_some());
        settle_section(&mut page, 1, &target, vec![song("a"), song("b")]);
        assert_eq!(page.sections[1].items.len(), 2);
        assert_eq!(page.sections[1].brief, Some(1));
        assert!(page.sections[1].all.is_none());
        assert_eq!(page.sections[0].items.len(), 1);
        assert!(page.sections[0].all.is_some());
        settle_section(&mut page, 0, &target, Vec::new());
        assert_eq!(page.sections[0].items.len(), 1);
        assert_eq!(page.sections[0].brief, None);
        assert!(page.sections[0].all.is_none());
    }

    #[test]
    fn old_saves_show_every_overlay_part() {
        let saved: Saved = serde_json::from_str(r#"{"volume":0.5,"overlay":true}"#).unwrap();
        assert!(saved.overlay_controls && saved.overlay_next_up);
        let saved: Saved = serde_json::from_str(r#"{"overlay_controls":false}"#).unwrap();
        assert!(!saved.overlay_controls && saved.overlay_next_up);
    }

    #[test]
    fn old_saves_get_default_sidebar_layout() {
        let saved: Saved = serde_json::from_str(r#"{"volume":0.5}"#).unwrap();
        assert_eq!(saved.sidebar.mode, SidebarMode::Pinned);
        assert!(saved.sidebar.show_liked && saved.sidebar.show_recent);
        assert!(!saved.sidebar.collapsed && !saved.sidebar.compact);
    }

    #[test]
    fn a_save_from_before_the_sidebar_work_migrates_to_the_view_the_user_had() {
        let mut saved: Saved = serde_json::from_str(r#"{"volume":0.5,"account":{"name":"A","photo":"","page":""}}"#).unwrap();
        saved.sidebar.migrate(&saved.pinned, true);
        assert_eq!(saved.sidebar.mode, SidebarMode::All);
        assert!(saved.sidebar.migrated);
        let reloaded: Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(reloaded.sidebar.mode, SidebarMode::All);
        assert!(reloaded.sidebar.migrated);
    }

    #[test]
    fn an_unknown_sidebar_value_does_not_reset_the_rest_of_the_save() {
        let saved: Saved = serde_json::from_str(r#"{"volume":0.5,"overlay":true,"sidebar":{"mode":"Sideways","compact":true}}"#).unwrap();
        assert_eq!(saved.volume, 0.5);
        assert!(saved.overlay);
        assert_eq!(saved.sidebar.mode, SidebarMode::Pinned);
        assert!(saved.sidebar.compact);
    }

    #[test]
    fn an_old_save_opens_the_now_playing_panel_at_its_default_width() {
        let saved: Saved = serde_json::from_str(r#"{"volume":0.5}"#).unwrap();
        assert!(saved.queue_open);
        assert_eq!(saved.queue_width, QUEUE_WIDTH_DEFAULT);
    }

    #[test]
    fn the_now_playing_panel_state_round_trips_and_its_width_stays_in_bounds() {
        let saved = Saved {
            queue_open: false,
            queue_width: 400.0,
            ..Saved::default()
        };
        let back: Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert!(!back.queue_open);
        assert_eq!(back.queue_width, 400.0);
        assert_eq!(usable_queue_width(f32::NAN), QUEUE_WIDTH_DEFAULT);
        assert_eq!(usable_queue_width(10.0), QUEUE_WIDTH_MIN);
        assert_eq!(usable_queue_width(9000.0), QUEUE_WIDTH_MAX);
    }

    #[test]
    fn the_overlay_only_opens_when_enabled() {
        assert!(!overlay_after_toggle(false, false));
        assert!(overlay_after_toggle(true, false));
        assert!(!overlay_after_toggle(true, true));
        assert!(!overlay_after_toggle(false, true));
    }

    #[test]
    fn broken_opacity_falls_back_into_range() {
        assert_eq!(usable_opacity(f32::NAN), OVERLAY_OPACITY_DEFAULT);
        assert_eq!(usable_opacity(-4.0), OVERLAY_OPACITY_MIN);
        assert_eq!(usable_opacity(7.0), 1.0);
        assert_eq!(usable_opacity(f32::INFINITY), 1.0);
        assert_eq!(usable_opacity(0.5), 0.5);
    }

    #[test]
    fn reads_release_notes_as_plain_lines() {
        let notes = release_notes("# 0.7.2\n\n- Faster search\n* Lyrics stay in sync\n   \n");
        assert_eq!(notes, ["Faster search", "Lyrics stay in sync"]);
    }

    #[derive(Default)]
    struct MemoryStorage(HashMap<String, String>);

    impl eframe::Storage for MemoryStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn flush(&mut self) {}
    }

    fn stored(ron: &str) -> MemoryStorage {
        let mut storage = MemoryStorage::default();
        eframe::Storage::set_string(&mut storage, eframe::APP_KEY, ron.to_owned());
        storage
    }

    #[test]
    fn a_save_from_a_newer_build_with_extra_fields_still_loads() {
        let storage = stored("(volume: 0.25, shuffle: true, a_setting_from_the_future: 7, beta_updates: true)");
        let saved: Saved = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
        assert_eq!((saved.volume, saved.shuffle, saved.beta_updates), (0.25, true, true));
    }

    #[test]
    fn a_save_from_before_beta_updates_loads_with_them_off() {
        let storage = stored("(volume: 0.25)");
        let saved: Saved = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
        assert!(!saved.beta_updates);
    }

    #[test]
    fn an_unreadable_save_is_reported_as_unreadable_instead_of_empty() {
        let storage = stored("(volume: not_a_number");
        assert!(eframe::get_value::<Saved>(&storage, eframe::APP_KEY).is_none());
        assert!(eframe::Storage::get_string(&storage, eframe::APP_KEY).is_some());
    }
}
