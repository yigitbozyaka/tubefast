use crate::app::{
    Action, App, Covers, Load, OVERLAY_OPACITY_MIN, QUEUE_WIDTH_DEFAULT, Repeat, Route, Translation, Words, usable_opacity,
    usable_queue_width,
};
use crate::art::Art;
use crate::discord::Headline;
use crate::hotkeys::{self, Command};
use crate::library::{
    Catalog, DropTarget, FOLDER_COLORS, Folder, ItemKind, LibrarySort, LibraryTab, LibraryView, SIDEBAR_COLLAPSED_WIDTH,
    SIDEBAR_WIDTH_DEFAULT, SidebarMode, SidebarSlot, usable_sidebar_width,
};
#[cfg(all(unix, not(target_os = "macos")))]
use crate::overlay_wayland;
use crate::playback::{Sleep, SleepChoice};
use crate::scale;
use crate::translate;
use crate::ytm::{Item, Layout, Section};
use crate::{APP_NAME, VERSION};
use eframe::egui::ecolor::Hsva;
use eframe::egui::epaint::{RectShape, Shadow};
use eframe::egui::style::ScrollStyle;
use eframe::egui::text::{CCursor, LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Galley, Id, Key, Margin, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};
use egui_phosphor::regular as icon;
use std::ops::Range;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

const DIMMED_RESULTS: f32 = 0.45;
const BASE: Color32 = rgb(0x121010);
const PANEL: Color32 = rgb(0x0B0A0A);
const RAISED: Color32 = rgb(0x1F1B1B);
const TEXT: Color32 = rgb(0xF3EEEA);
const MUTED: Color32 = Color32::from_rgba_premultiplied(166, 166, 166, 166);
const FAINT: Color32 = Color32::from_rgba_premultiplied(122, 122, 122, 122);
const ACCENT: Color32 = rgb(0xF4623F);
const ON_ACCENT: Color32 = rgb(0x1A0A05);
const FLOATING: Color32 = rgb(0x211D1D);
const DISC: Color32 = rgb(0x080707);
const VINYL: Color32 = rgb(0x1A1616);
const BAR_SURFACE: Color32 = rgb(0x181414);
const TRACK: Color32 = rgb(0x2B2625);
const TRACK_BUFFERED: Color32 = rgb(0x544B49);
const FOLDER_PALETTE: [Color32; FOLDER_COLORS] = [MUTED, ACCENT, rgb(0xE8B949), rgb(0x4EC286), rgb(0x5A9CF8), rgb(0xB383F5)];

const HEADING_GAP: f32 = 5.0;
const TEXT_OPTICAL_LIFT: f32 = 0.04;
const SIDEBAR_CHIP_INSET: f32 = 14.0;
const SIDEBAR_CHIP_PAD: f32 = 7.0;
const SIDEBAR_CHIP_GAP: f32 = 5.0;
const SIDEBAR_CHIP_PAD_TIGHT: f32 = 4.0;
const SIDEBAR_CHIP_GAP_TIGHT: f32 = 3.0;
const LIBRARY_TAB_PADDING: f32 = 13.0;
const SIDEBAR_ITEM_ROW: f32 = 52.0;
const SIDEBAR_COMPACT_ROW: f32 = 36.0;
const SIDEBAR_FOLDER_ROW: f32 = 38.0;
const SIDEBAR_FOLDER_COMPACT_ROW: f32 = 34.0;
const QUEUE_ROOM: f32 = 804.0;
const QUEUE_DISMISSED: &str = "queue-dismissed";
const PANEL_TOGGLE_TOP: f32 = 36.0;
const PANEL_TOGGLE_INSET: f32 = 30.0;
const PANEL_TOGGLE_SIDE: f32 = 40.0;
const RAIL_BRAND_HEIGHT: f32 = 66.0;
const RAIL_GROUP_GAP: f32 = 18.0;
const BAR_HEIGHT: f32 = 84.0;
const ACCOUNT_HEIGHT: f32 = 68.0;
const UPDATE_HEIGHT: f32 = 50.0;
const NOTES_WIDTH: f32 = 268.0;
const TOPBAR_HEIGHT: f32 = 2.0 * PANEL_TOGGLE_TOP;
const AMBIENT_HEIGHT: f32 = 380.0;
const HERO_ART: f32 = 216.0;
const HERO_TOP: f32 = 24.0;
const HERO_RECORD: f32 = 34.0;
const HERO_RECORD_ROOM: f32 = 620.0;
const BAR_ART: f32 = 56.0;
const BAR_MARGIN: f32 = 20.0;
const BAR_RECORD_REST: f32 = 5.0;
const BAR_RECORD_OUT: f32 = 14.0;
const BAR_GLOW_WIDTH: f32 = 620.0;
const VOLUME_WIDTH: f32 = 96.0;
const VOLUME_STEP: f32 = 0.05;
const SEEK_STEP_MS: i64 = 5_000;
const NEEDLE: Vec2 = vec2(3.0, 18.0);
const PLAYHEAD: Vec2 = vec2(3.0, 11.0);
const PLAYHEAD_HELD: f32 = 13.0;
const NAV_GROUP: usize = 2;
const NAV_GROUP_GAP: f32 = 8.0;
const NAV_GLIDE: f32 = 0.14;
const SHELF_SLOT: f32 = 60.0;
const SHELF_SLEEVE: f32 = 40.0;
const ROW_HEIGHT: f32 = 56.0;
const ROW_RADIUS: f32 = 8.0;
const ART_RADIUS: f32 = 6.0;
const RECORD_PEEK: f32 = 12.0;
const RECORD_SHARE: f32 = 0.47;
const HEADLINE_MIN: f32 = 30.0;
const HEADLINE_STEP: f32 = 6.0;
const HEADLINE_KERNING_SLACK: f32 = 0.95;
const SPREAD_RADIUS: u8 = 14;
const SPREAD_FADE: f32 = 0.75;
const SPREAD_TITLE_OVERLAP: f32 = 0.22;
const SPREAD_LINE_OVERLAP: f32 = 0.04;
const PILL_HEIGHT: f32 = 42.0;
const SEARCH_WIDTH: f32 = 520.0;
const SEARCH_CLEARANCE: f32 = PANEL_TOGGLE_INSET + PANEL_TOGGLE_SIDE / 2.0 + 12.0;
const CARD_MIN: f32 = 164.0;
const CARD_GAP: f32 = 20.0;
const CARD_TEXT: f32 = 62.0;
const COMPACT_MIN: f32 = 320.0;
const COMPACT_ROWS: usize = 3;
const PAGE_MARGIN: i8 = 32;
const HOVER_TIME: f32 = 0.1;
const MENU_WIDTH: f32 = 248.0;
const SLEEP_MINUTES: [u64; 4] = [15, 30, 45, 60];
const BAR_CENTER_CLEARANCE: f32 = 132.0;
const QUEUE_ROW: f32 = 52.0;
const QUEUE_ART: f32 = 96.0;
const STICKY_HEIGHT: f32 = 60.0;
const STAGE_ART: f32 = 512.0;
const STAGE_LUMINANCE: f32 = 0.045;
const WASH_LUMINANCE: f32 = 0.055;
const AMBIENT_LUMINANCE: f32 = 0.05;
const SIDE_LUMINANCE: f32 = 0.025;
const TOPBAR_FADE: f32 = 26.0;
const PRESS_SCALE: f32 = 0.96;
const PRESS_IN: f32 = 0.07;
const PRESS_OUT: f32 = 0.12;
const LYRIC_SIZE: f32 = 24.0;
const LYRIC_DIM: f32 = 0.5;
const LYRIC_FADE: f32 = 64.0;
const PAGE_FADE: f64 = 0.12;
const SETTINGS_WIDTH: f32 = 640.0;
const SETTING_ROW: f32 = 48.0;
const HOTKEY_ROW: f32 = 56.0;
const STATUS_ROW: f32 = 26.0;
const SECTION_GAP: f32 = 32.0;
const HOME_SECTION_GAP: f32 = 44.0;
const HOME_CARD_GAP: f32 = 18.0;
const HOME_COMPACT_ROW: f32 = 68.0;
const HOME_COMPACT_ART: f32 = 52.0;
const CONTINUE_ART: f32 = 88.0;
const CONTINUE_HEIGHT: f32 = 120.0;
const CONTINUE_WIDTH: f32 = 560.0;
const OVERLAY_TITLE: &str = "Tubefast overlay";
const OVERLAY_CLOSE_DIM: f32 = 0.22;
pub const OVERLAY_WIDTH: f32 = 340.0;
const OVERLAY_HOME: [f32; 2] = [24.0, 24.0];
const OVERLAY_ROWS: usize = 4;
const OVERLAY_ROW: f32 = 48.0;
const OVERLAY_PAD: f32 = 14.0;
const OVERLAY_ART: f32 = 56.0;
const SLIDER_WIDTH: f32 = 160.0;
const CARD_PAD: f32 = 6.0;
const CARD_RADIUS: f32 = 12.0;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn veil(opacity: f32) -> Color32 {
    Color32::from_white_alpha((opacity.clamp(0.0, 1.0) * 255.0) as u8)
}

fn shade(opacity: f32) -> Color32 {
    Color32::from_black_alpha((opacity.clamp(0.0, 1.0) * 255.0) as u8)
}

static FAMILIES: LazyLock<[FontFamily; 5]> =
    LazyLock::new(|| ["medium", "bold", "display", "icons", "icons-fill"].map(|name| FontFamily::Name(name.into())));

fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

fn medium(size: f32) -> FontId {
    FontId::new(size, FAMILIES[0].clone())
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FAMILIES[1].clone())
}

fn display(size: f32) -> FontId {
    FontId::new(size, FAMILIES[2].clone())
}

fn glyph(size: f32) -> FontId {
    FontId::new(size, FAMILIES[3].clone())
}

fn solid(size: f32) -> FontId {
    FontId::new(size, FAMILIES[4].clone())
}

fn system_font(file: &str) -> Option<&'static [u8]> {
    let fonts = if cfg!(target_os = "macos") {
        std::path::PathBuf::from("/System/Library/Fonts")
    } else {
        std::path::Path::new(&std::env::var_os("WINDIR")?).join("Fonts")
    };
    mapped(&fonts.join(file))
}

fn mapped(path: &std::path::Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    Some(&Box::leak(Box::new(map))[..])
}

/// Fonts each system ships for the scripts the fonts above lack, in fallback order. Every Noto font follows them, the sans ones first.
const FALLBACK_FONTS: [&str; 45] = [
    // Linux
    "NotoSansCJK-Regular.ttc",
    "NotoSansCJK-VF.ttc",
    "DroidSansFallbackFull.ttf",
    "wqy-microhei.ttc",
    "NanumGothic.ttf",
    "Loma.ttf",
    "Lohit-Devanagari.ttf",
    "DejaVuSans.ttf",
    "FreeSans.ttf",
    // macOS
    "SFArabic.ttf",
    "GeezaPro.ttc",
    "SFHebrew.ttf",
    "SFArmenian.ttf",
    "SFGeorgian.ttf",
    "KohinoorBangla.ttc",
    "KohinoorGujarati.ttc",
    "KohinoorTelugu.ttc",
    "MuktaMahee.ttc",
    "Tamil Sangam MN.ttc",
    "Kannada Sangam MN.ttc",
    "Malayalam Sangam MN.ttc",
    "Oriya Sangam MN.ttc",
    "Sinhala Sangam MN.ttc",
    "Khmer Sangam MN.ttf",
    "Lao Sangam MN.ttf",
    "Myanmar Sangam MN.ttc",
    "KefaIII.ttf",
    "Kailasa.ttc",
    "Arial Unicode.ttf",
    "STIXTwoMath.otf",
    // Windows
    "msjh.ttc",
    "YuGothR.ttc",
    "ebrima.ttf",
    "mmrtext.ttf",
    "himalaya.ttf",
    "monbaiti.ttf",
    "gadugi.ttf",
    "javatext.ttf",
    "msyi.ttf",
    "taile.ttf",
    "ntailu.ttf",
    "phagspa.ttf",
    "seguihis.ttf",
    "simsunb.ttf",
    "seguisym.ttf",
];

fn fallback_fonts() -> Vec<(String, &'static [u8])> {
    let mut dirs: Vec<std::path::PathBuf> = [
        "/usr/share/fonts",
        "/usr/local/share/fonts",
        "/System/Library/Fonts",
        "/Library/Fonts",
    ]
    .map(Into::into)
    .into();
    for (var, below) in [
        ("HOME", ".local/share/fonts"),
        ("HOME", ".fonts"),
        ("HOME", "Library/Fonts"),
        ("WINDIR", "Fonts"),
    ] {
        dirs.extend(std::env::var_os(var).map(|root| std::path::Path::new(&root).join(below)));
    }
    let mut found = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let noto = name.starts_with("Noto")
                && !name.contains("Italic")
                && ["-Regular.ttf", "-Regular.otf", "[wght].ttf"].iter().any(|end| name.ends_with(end));
            let listed = FALLBACK_FONTS.iter().position(|font| name.eq_ignore_ascii_case(font));
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                dirs.push(entry.path());
            } else if listed.is_some() || noto {
                let rank = listed.unwrap_or(FALLBACK_FONTS.len() + usize::from(!name.starts_with("NotoSans")));
                found.push((rank, name.to_lowercase(), entry.path()));
            }
        }
    }
    found.sort();
    found.dedup_by(|a, b| a.1 == b.1);
    found
        .into_iter()
        .filter_map(|(_, name, path)| Some((name, mapped(&path)?)))
        .collect()
}

const FONT_ATLAS_SIDE: usize = 2048;

struct SameFontAtlasInEveryWindow;

impl egui::Plugin for SameFontAtlasInEveryWindow {
    fn debug_name(&self) -> &'static str {
        "same font atlas in every window"
    }

    fn input_hook(&mut self, input: &mut egui::RawInput) {
        input.max_texture_side = input.max_texture_side.map(|side| side.min(FONT_ATLAS_SIDE));
    }
}

pub fn install(ctx: &egui::Context) {
    ctx.add_plugin(SameFontAtlasInEveryWindow);
    let mut fonts = FontDefinitions::default();
    let embedded: [(&str, &'static [u8]); 8] = [
        ("onest-400", include_bytes!("../assets/fonts/onest-latin-400.ttf")),
        ("onest-400-ext", include_bytes!("../assets/fonts/onest-latin-ext-400.ttf")),
        ("onest-500", include_bytes!("../assets/fonts/onest-latin-500.ttf")),
        ("onest-500-ext", include_bytes!("../assets/fonts/onest-latin-ext-500.ttf")),
        ("onest-600", include_bytes!("../assets/fonts/onest-latin-600.ttf")),
        ("onest-600-ext", include_bytes!("../assets/fonts/onest-latin-ext-600.ttf")),
        (
            "shoulders-800",
            include_bytes!("../assets/fonts/big-shoulders-display-latin-800.ttf"),
        ),
        (
            "shoulders-800-ext",
            include_bytes!("../assets/fonts/big-shoulders-display-latin-ext-800.ttf"),
        ),
    ];
    for (name, bytes) in embedded {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    fonts
        .font_data
        .insert("phosphor".to_owned(), Arc::new(egui_phosphor::Variant::Regular.font_data()));
    fonts
        .font_data
        .insert("phosphor-fill".to_owned(), Arc::new(egui_phosphor::Variant::Fill.font_data()));
    let system: &[_] = if cfg!(target_os = "macos") {
        &[
            ("segoe", "SFNS.ttf"),
            ("segoe-bold", "SFNS.ttf"),
            ("yahei", "Hiragino Sans GB.ttc"),
            ("malgun", "AppleSDGothicNeo.ttc"),
            ("thai", "ThonburiUI.ttc"),
            ("indic", "Kohinoor.ttc"),
            ("symbols", "Apple Symbols.ttf"),
        ]
    } else {
        &[
            ("segoe", "segoeui.ttf"),
            ("segoe-bold", "segoeuib.ttf"),
            ("yahei", "msyh.ttc"),
            ("malgun", "malgun.ttf"),
            ("thai", "leelawui.ttf"),
            ("indic", "Nirmala.ttc"),
            ("indic-legacy", "Nirmala.ttf"),
            ("symbols", "seguisym.ttf"),
        ]
    };
    for &(name, file) in system {
        if let Some(bytes) = system_font(file) {
            fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        }
    }
    let fallback = fallback_fonts();
    for (name, bytes) in &fallback {
        fonts.font_data.insert(name.clone(), Arc::new(FontData::from_static(bytes)));
    }
    let known = fonts.font_data.clone();
    let stack = |own: [&str; 2], system: &str| -> Vec<String> {
        let fallbacks = [
            system,
            "NotoEmoji-Regular",
            "emoji-icon-font",
            "yahei",
            "malgun",
            "thai",
            "indic",
            "indic-legacy",
            "symbols",
            "Ubuntu-Light",
        ];
        own.into_iter()
            .chain(fallbacks)
            .chain(fallback.iter().map(|(name, _)| name.as_str()))
            .filter(|name| known.contains_key(*name))
            .map(str::to_owned)
            .collect()
    };
    fonts
        .families
        .insert(FontFamily::Proportional, stack(["onest-400", "onest-400-ext"], "segoe"));
    fonts
        .families
        .insert(FAMILIES[0].clone(), stack(["onest-500", "onest-500-ext"], "segoe"));
    fonts
        .families
        .insert(FAMILIES[1].clone(), stack(["onest-600", "onest-600-ext"], "segoe-bold"));
    fonts
        .families
        .insert(FAMILIES[2].clone(), stack(["shoulders-800", "shoulders-800-ext"], "segoe-bold"));
    fonts.families.insert(FAMILIES[3].clone(), vec!["phosphor".to_owned()]);
    fonts.families.insert(FAMILIES[4].clone(), vec!["phosphor-fill".to_owned()]);
    ctx.set_fonts(fonts);

    ctx.style_mut(|style| {
        let visuals = &mut style.visuals;
        *visuals = egui::Visuals::dark();
        visuals.panel_fill = BASE;
        visuals.window_fill = FLOATING;
        visuals.extreme_bg_color = PANEL;
        visuals.override_text_color = Some(TEXT);
        visuals.window_stroke = Stroke::new(1.0, veil(0.08));
        visuals.window_corner_radius = 10.into();
        visuals.menu_corner_radius = 13.into();
        visuals.popup_shadow = Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: shade(0.5),
        };
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.45);
        visuals.selection.stroke = Stroke::new(1.0, TEXT);
        visuals.text_cursor.stroke = Stroke::new(1.5, ACCENT);
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        for (widget, fill) in [
            (&mut visuals.widgets.inactive, Color32::TRANSPARENT),
            (&mut visuals.widgets.hovered, veil(0.08)),
            (&mut visuals.widgets.active, veil(0.12)),
            (&mut visuals.widgets.open, veil(0.08)),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::NONE;
            widget.fg_stroke = Stroke::new(1.0, TEXT);
            widget.corner_radius = 6.into();
            widget.expansion = 0.0;
        }
        style.spacing.item_spacing = Vec2::ZERO;
        style.spacing.button_padding = vec2(12.0, 8.0);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.scroll = ScrollStyle {
            bar_width: 8.0,
            floating_width: 4.0,
            dormant_handle_opacity: 0.0,
            ..ScrollStyle::floating()
        };
        style.interaction.selectable_labels = false;
        style.animation_time = HOVER_TIME;
        style.text_styles = [
            (TextStyle::Body, sans(14.0)),
            (TextStyle::Button, medium(13.5)),
            (TextStyle::Small, sans(12.0)),
            (TextStyle::Heading, bold(20.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
    });
}

pub fn app_icon() -> egui::IconData {
    const SIZE: usize = 128;
    const SAMPLES: usize = 3;
    let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
    for pixel in 0..SIZE * SIZE {
        let (mut covered, mut sum) = (0.0, [0.0; 3]);
        for sample in 0..SAMPLES * SAMPLES {
            let x = (pixel % SIZE) as f32 + ((sample % SAMPLES) as f32 + 0.5) / SAMPLES as f32;
            let y = (pixel / SIZE) as f32 + ((sample / SAMPLES) as f32 + 0.5) / SAMPLES as f32;
            let radius = (x / SIZE as f32 * 2.0 - 1.0).hypot(y / SIZE as f32 * 2.0 - 1.0);
            if radius < 0.96 {
                let color = if radius < 0.17 || (0.53..0.57).contains(&radius) {
                    PANEL
                } else {
                    ACCENT
                };
                covered += 1.0;
                sum = [sum[0] + color.r() as f32, sum[1] + color.g() as f32, sum[2] + color.b() as f32];
            }
        }
        let alpha = covered / (SAMPLES * SAMPLES) as f32 * 255.0;
        rgba.extend(sum.map(|channel| (channel / f32::max(covered, 1.0)) as u8));
        rgba.push(alpha as u8);
    }
    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

struct Cx<'a> {
    art: &'a Art,
    covers: &'a Covers,
    playing: &'a str,
    paused: bool,
    liked: &'a [Item],
    single: bool,
    loading_sections: Vec<usize>,
    out: &'a mut Vec<Action>,
}

impl Cx<'_> {
    fn is_liked(&self, item: &Item) -> bool {
        item.is_song() && self.liked.iter().any(|liked| liked.video_id == item.video_id)
    }

    fn is_playing(&self, item: &Item) -> bool {
        item.is_song() && item.video_id == self.playing
    }

    fn activate(&mut self, items: &[Item], index: usize) {
        let item = &items[index];
        if self.is_playing(item) {
            self.out.push(Action::Toggle);
        } else if item.is_song() {
            let (queue, at) = if self.single {
                (vec![item.clone()], 0)
            } else {
                (items.to_vec(), index)
            };
            self.out.push(Action::Play(queue, at));
        } else if !item.browse_id.is_empty() {
            self.out.push(Action::Go(Route::Browse(item.browse_id.clone())));
        }
    }
}

struct Scrub {
    idle: bool,
    bar: Rect,
    played: f32,
    buffered: f32,
    hover: f32,
    aim: Option<(f32, u64)>,
}

#[cfg(windows)]
pub struct TitleBar {
    window: isize,
    painted: Option<Color32>,
}

#[cfg(windows)]
impl TitleBar {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let window = match cc.window_handle().map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Win32(window)) => window.hwnd.get(),
            _ => 0,
        };
        Self { window, painted: None }
    }

    fn paint(&mut self, color: Color32) {
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
        };
        if self.window == 0 || self.painted == Some(color) {
            return;
        }
        self.painted = Some(color);
        let packed = |color: Color32| color.r() as u32 | (color.g() as u32) << 8 | (color.b() as u32) << 16;
        let attributes = [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, 1),
            (DWMWA_CAPTION_COLOR, packed(color)),
            (DWMWA_TEXT_COLOR, packed(TEXT)),
        ];
        for (attribute, value) in attributes {
            unsafe { DwmSetWindowAttribute(self.window as _, attribute as u32, (&raw const value).cast(), 4) };
        }
    }
}

#[cfg(not(windows))]
pub struct TitleBar;

#[cfg(not(windows))]
impl TitleBar {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self
    }

    fn paint(&mut self, _color: Color32) {}
}

fn queue_dismissed(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(Id::new(QUEUE_DISMISSED)).unwrap_or(false))
}

fn toggle_queue(ctx: &egui::Context, out: &mut Vec<Action>) {
    if queue_dismissed(ctx) {
        ctx.data_mut(|data| data.remove_temp::<bool>(Id::new(QUEUE_DISMISSED)));
    } else {
        out.push(Action::ToggleQueue);
    }
}

pub fn draw(app: &mut App, ctx: &egui::Context) -> Vec<Action> {
    let mut out = Vec::new();
    let plain = |fill: Color32| Frame::new().fill(fill);
    let scrub = egui::TopBottomPanel::bottom("player")
        .exact_height(BAR_HEIGHT)
        .show_separator_line(false)
        .frame(plain(PANEL))
        .show(ctx, |ui| player_bar(app, ui, &mut out))
        .inner;
    let mut frame = PANEL;
    let forget_scroll = |heading: bool| ctx.data_mut(|data| data.remove_temp::<String>(Id::new(("queue-scrolled", heading))));
    if app.expanded && app.now_playing().is_some() {
        forget_scroll(true);
        if app.saved.lyrics_open {
            forget_scroll(false);
        }
        frame = egui::CentralPanel::default()
            .frame(plain(PANEL))
            .show(ctx, |ui| now_playing(app, ui, &mut out))
            .inner;
    } else {
        let target_width = if app.saved.sidebar.collapsed {
            SIDEBAR_COLLAPSED_WIDTH
        } else {
            usable_sidebar_width(app.saved.sidebar.width)
        };
        let resizing = ctx.data(|data| data.get_temp::<bool>(Id::new("sidebar-resizing")).unwrap_or(false));
        let sidebar_width = if resizing {
            ctx.animate_value_with_time(Id::new("sidebar-width"), target_width, 0.0)
        } else {
            ctx.animate_value_with_time(Id::new("sidebar-width"), target_width, 0.14)
        };
        egui::SidePanel::left("sidebar")
            .exact_width(sidebar_width)
            .resizable(false)
            .show_separator_line(false)
            .frame(plain(PANEL))
            .show(ctx, |ui| sidebar(app, ui, &mut out));
        let queue_wanted = app.queue_shown();
        let queue_width = usable_queue_width(app.saved.queue_width);
        let queue_fits = queue_wanted && ctx.content_rect().width() >= QUEUE_ROOM + queue_width;
        let route_seen = Id::new("queue-route");
        let route_now = Id::new(app.route());
        let moved = ctx.data_mut(|data| data.get_temp::<Id>(route_seen).is_some_and(|seen| seen != route_now));
        ctx.data_mut(|data| data.insert_temp(route_seen, route_now));
        if queue_fits || !queue_wanted {
            ctx.data_mut(|data| data.remove_temp::<bool>(Id::new(QUEUE_DISMISSED)));
        } else if moved {
            ctx.data_mut(|data| data.insert_temp(Id::new(QUEUE_DISMISSED), true));
        }
        let queue_instead = queue_wanted && !queue_fits && !queue_dismissed(ctx);
        forget_scroll(false);
        let beside = Id::new("queue-beside");
        if !queue_wanted || ctx.data(|data| data.get_temp::<bool>(beside)) != Some(queue_fits) {
            ctx.data_mut(|data| data.insert_temp(beside, queue_fits));
            forget_scroll(true);
        }
        egui::SidePanel::right("queue")
            .exact_width(queue_width)
            .resizable(false)
            .show_separator_line(false)
            .frame(plain(PANEL))
            .show_animated(ctx, queue_fits, |ui| queue_panel(app, ui, true, &mut out));
        let window_right = ctx.content_rect().right();
        egui::CentralPanel::default().frame(plain(BASE)).show(ctx, |ui| {
            if queue_instead {
                queue_panel(app, ui, false, &mut out);
            } else {
                content(app, ui, &mut out);
            }
            if !queue_fits && !queue_instead {
                let slot = panel_toggle_slot(ui.max_rect().top(), window_right);
                if panel_toggle(ui, slot, Id::new("queue-expand"), icon::CARET_LINE_LEFT, "Show now playing panel").clicked() {
                    toggle_queue(ctx, &mut out);
                }
            }
        });
    }
    app.title_bar.paint(frame);
    paint_scrubber(ctx, &scrub);
    sign_in_dialog(app, ctx, &mut out);
    folder_dialog(app, ctx, &mut out);
    tag_dialog(app, ctx, &mut out);
    notice(app, ctx, &mut out);
    release_notes(app, ctx, &mut out);
    out
}

#[derive(Clone, PartialEq)]
pub struct OverlayEntry {
    pub index: usize,
    pub title: String,
    pub subtitle: String,
    pub cover: String,
}

#[derive(Clone, PartialEq)]
pub struct OverlayView {
    pub controls: bool,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub track: Option<OverlayEntry>,
    pub next_up: Vec<OverlayEntry>,
}

impl OverlayView {
    fn of(app: &App) -> Self {
        let entry = |index: usize, item: &Item| OverlayEntry {
            index,
            title: item.title.clone(),
            subtitle: item.subtitle.clone(),
            cover: app.saved.covers.of(item).to_owned(),
        };
        let upcoming = overlay_upcoming(app);
        let rows = if app.saved.overlay_next_up {
            app.saved.queue.len().saturating_sub(upcoming).min(OVERLAY_ROWS)
        } else {
            0
        };
        Self {
            controls: app.saved.overlay_controls,
            playing: app.playing(),
            position_ms: app.player.position_ms(),
            duration_ms: app.player.duration_ms(),
            track: app
                .saved
                .current
                .and_then(|current| Some(entry(current, app.saved.queue.get(current)?))),
            next_up: (upcoming..upcoming + rows)
                .map(|index| entry(index, &app.saved.queue[index]))
                .collect(),
        }
    }

    pub fn height(&self) -> f32 {
        overlay_height(self.next_up.len(), self.controls)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn draw_overlay_card(ctx: &egui::Context, view: &OverlayView, art: &Art, opacity: f32) -> Vec<Action> {
    let mut out = Vec::new();
    egui::CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
        ui.multiply_opacity(opacity);
        overlay_card(view, art, ui, &mut out);
    });
    out
}

pub fn overlay(app: &App, ctx: &egui::Context) -> Vec<Action> {
    let mut out = Vec::new();
    let open = app.saved.overlay && app.overlay_open;
    #[cfg(all(unix, not(target_os = "macos")))]
    if hotkeys::layer_overlay() {
        return layer_overlay(app, open);
    }
    if !open {
        forget_overlay_window();
        return out;
    }
    let home = app.overlay_origin.unwrap_or(OVERLAY_HOME);
    let saved = app.saved.overlay_position.unwrap_or(OVERLAY_HOME);
    let builder = egui::ViewportBuilder::default()
        .with_title(OVERLAY_TITLE)
        .with_inner_size([OVERLAY_WIDTH, OverlayView::of(app).height()])
        .with_position(home)
        .with_decorations(false)
        .with_always_on_top()
        .with_transparent(!cfg!(windows))
        .with_taskbar(false)
        .with_resizable(false)
        .with_active(false);
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("overlay"), builder, |ctx, _| {
        style_overlay_window(ctx, usable_opacity(app.saved.overlay_opacity));
        egui::CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            if !cfg!(windows) {
                ui.multiply_opacity(usable_opacity(app.saved.overlay_opacity));
            }
            overlay_card(&OverlayView::of(app), &app.art, ui, &mut out);
        });
        let (outer, closing) = ctx.input(|input| (input.viewport().outer_rect, input.viewport().close_requested()));
        let near = |target: [f32; 2]| outer.is_some_and(|outer| (outer.min - pos2(target[0], target[1])).length() <= 1.0);
        if app.overlay_snapping {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos2(OVERLAY_HOME[0], OVERLAY_HOME[1])));
            ctx.request_repaint();
            if near(OVERLAY_HOME) {
                out.push(Action::OverlaySnapped);
            }
        } else if let (Some(outer), false) = (outer, near(saved)) {
            out.push(Action::OverlayMoved([outer.min.x, outer.min.y]));
        }
        if closing {
            out.push(Action::ToggleOverlay);
        }
    });
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn layer_overlay(app: &App, open: bool) -> Vec<Action> {
    if !open {
        if let Some(Some(handle)) = app.layer_overlay.get() {
            handle.hide();
        }
        return Vec::new();
    }
    let started = app
        .layer_overlay
        .get_or_init(|| overlay_wayland::Handle::start(app.http_agent(), app.art_store()));
    let Some(handle) = started else {
        return vec![Action::ToggleOverlay];
    };
    handle.show(overlay_wayland::Frame {
        view: OverlayView::of(app),
        opacity: usable_opacity(app.saved.overlay_opacity),
        position: app.saved.overlay_position.unwrap_or(OVERLAY_HOME),
    });
    let mut out = handle.actions();
    if app.overlay_snapping {
        out.push(Action::OverlaySnapped);
    }
    out
}

#[cfg(windows)]
static OVERLAY_WINDOW: std::sync::Mutex<(isize, u8)> = std::sync::Mutex::new((0, 0));

#[cfg(windows)]
fn own_overlay_window() -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
    let title: Vec<u16> = OVERLAY_TITLE.encode_utf16().chain([0]).collect();
    let mut window = std::ptr::null_mut();
    loop {
        window = unsafe { FindWindowExW(std::ptr::null_mut(), window, std::ptr::null(), title.as_ptr()) };
        if window.is_null() {
            return None;
        }
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == unsafe { GetCurrentProcessId() } {
            return Some(window);
        }
    }
}

#[cfg(windows)]
fn style_overlay_window(ctx: &egui::Context, opacity: f32) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    };
    let alpha = (opacity * 255.0) as u8;
    let mut styled = OVERLAY_WINDOW.lock().unwrap();
    if styled.0 != 0 && styled.1 == alpha {
        return;
    }
    let window = if styled.0 != 0 { Some(styled.0 as _) } else { own_overlay_window() };
    let Some(window) = window else {
        ctx.request_repaint();
        return;
    };
    unsafe {
        if styled.0 == 0 {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE | WS_EX_LAYERED) as isize);
            let corners = DWMWCP_ROUND;
            DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const corners).cast(), 4);
        }
        SetLayeredWindowAttributes(window, 0, alpha, LWA_ALPHA);
    }
    *styled = (window as isize, alpha);
}

#[cfg(windows)]
fn forget_overlay_window() {
    *OVERLAY_WINDOW.lock().unwrap() = (0, 0);
}

#[cfg(not(windows))]
fn style_overlay_window(_: &egui::Context, _: f32) {}

#[cfg(not(windows))]
fn forget_overlay_window() {}

#[cfg(windows)]
fn cursor_in_points(ctx: &egui::Context) -> Option<Pos2> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut cursor = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut cursor) } != 0).then(|| pos2(cursor.x as f32, cursor.y as f32) / ctx.pixels_per_point())
}

#[cfg(not(windows))]
fn cursor_in_points(_: &egui::Context) -> Option<Pos2> {
    None
}

fn overlay_upcoming(app: &App) -> usize {
    app.saved.current.map_or(0, |current| current + 1)
}

fn overlay_base_height(controls: bool) -> f32 {
    2.0 * OVERLAY_PAD + OVERLAY_ART + 38.0 + if controls { 28.0 } else { 0.0 }
}

fn overlay_height(rows: usize, controls: bool) -> f32 {
    let queue_height = if rows > 0 { 28.0 + rows as f32 * OVERLAY_ROW } else { 0.0 };
    overlay_base_height(controls) + queue_height
}

fn overlay_card(view: &OverlayView, art: &Art, ui: &mut Ui, out: &mut Vec<Action>) {
    let rows = view.next_up.len();
    let controls = view.controls;
    let height = overlay_height(rows, controls);
    let area = ui.max_rect();
    let card = Rect::from_min_size(area.min, vec2(area.width(), height));
    ui.painter().rect(card, 8.0, PANEL, Stroke::new(1.0, veil(0.1)), StrokeKind::Inside);
    let drag = ui.interact(card, Id::new("overlay-drag"), Sense::drag());
    let grip = Id::new("overlay-grip");
    let outer = ui.ctx().input(|input| input.viewport().outer_rect);
    if drag.drag_started() && !cfg!(windows) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if let (true, Some(cursor), Some(outer)) = (drag.drag_started(), cursor_in_points(ui.ctx()), outer) {
        ui.data_mut(|data| data.insert_temp(grip, cursor - outer.min));
    }
    if let (true, Some(cursor), Some(offset)) = (
        drag.dragged(),
        cursor_in_points(ui.ctx()),
        ui.data(|data| data.get_temp::<Vec2>(grip)),
    ) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::OuterPosition(cursor - offset));
    }
    let inner = card.shrink(OVERLAY_PAD);
    let close = Rect::from_center_size(pos2(inner.right() - 12.0, inner.top() + 12.0), Vec2::splat(28.0));
    let over_card = ui
        .ctx()
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pointer| card.contains(pointer));
    let seen = ui.ctx().animate_bool_with_time(Id::new("overlay-hover"), over_card, HOVER_TIME);
    let close_tone = MUTED.gamma_multiply(egui::lerp(OVERLAY_CLOSE_DIM..=1.0, seen));
    if icon_button(
        ui,
        close,
        Id::new("overlay-close"),
        icon::X,
        glyph(14.0),
        close_tone,
        "Hide overlay",
    )
    .clicked()
    {
        out.push(Action::ToggleOverlay);
    }
    let cover = Rect::from_min_size(inner.min, Vec2::splat(OVERLAY_ART));
    let (left, width) = (cover.right() + 12.0, inner.right() - cover.right() - 52.0);
    match &view.track {
        Some(track) => {
            artwork(ui, art, &track.cover, cover, 8.0);
            let (title, byline) = (pos2(left, cover.center().y - 10.0), pos2(left, cover.center().y + 10.0));
            label(ui, title, Align2::LEFT_CENTER, &track.title, medium(14.0), TEXT, width);
            label(ui, byline, Align2::LEFT_CENTER, &track.subtitle, sans(12.5), MUTED, width);
        }
        None => {
            ui.painter().rect_filled(cover, 8.0, RAISED);
            let at = pos2(left, cover.center().y);
            label(ui, at, Align2::LEFT_CENTER, "Nothing playing", medium(14.0), MUTED, width);
        }
    }

    let (duration, position) = (view.duration_ms, view.position_ms);
    let played = if duration > 0 {
        (position as f32 / duration as f32).min(1.0)
    } else {
        0.0
    };
    let bar = Rect::from_min_size(pos2(inner.left(), cover.bottom() + 14.0), vec2(inner.width(), 4.0));
    ui.painter().rect_filled(bar, 2.0, veil(0.16));
    ui.painter()
        .rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * played, bar.height())), 2.0, ACCENT);
    let (start, end) = (pos2(bar.left(), bar.bottom() + 10.0), pos2(bar.right(), bar.bottom() + 10.0));
    label(ui, start, Align2::LEFT_CENTER, &clock(position), sans(11.5), FAINT, 60.0);
    label(ui, end, Align2::RIGHT_CENTER, &clock(duration), sans(11.5), FAINT, 60.0);

    if controls {
        overlay_controls(view, ui, out, pos2(bar.center().x, bar.bottom() + 40.0));
    }

    if rows == 0 {
        return;
    }
    let heading = pos2(inner.left(), card.top() + overlay_base_height(controls) + 14.0);
    label(ui, heading, Align2::LEFT_CENTER, "Next up", bold(12.0), FAINT, inner.width());
    for (at, entry) in view.next_up.iter().enumerate() {
        let top = heading.y + 14.0 + at as f32 * OVERLAY_ROW;
        let slot = Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), OVERLAY_ROW));
        let response = ui.interact(slot, Id::new(("overlay-row", entry.index)), Sense::click());
        let hover = hover_of(ui, &response);
        let (below, width) = queue_row(ui, art, &entry.cover, &entry.title, slot.shrink2(vec2(0.0, 4.0)), hover, TEXT);
        label(ui, below, Align2::LEFT_CENTER, &entry.subtitle, sans(12.5), MUTED, width);
        describe(&response, &entry.title);
        if response.clicked() {
            out.push(Action::Jump(entry.index));
        }
    }
}

fn overlay_controls(view: &OverlayView, ui: &Ui, out: &mut Vec<Action>, middle: Pos2) {
    let around = |offset: f32, size: f32| Rect::from_center_size(middle + vec2(offset, 0.0), Vec2::splat(size));
    let tone = if view.track.is_some() { TEXT } else { FAINT };
    if icon_button(
        ui,
        around(-52.0, 36.0),
        Id::new("overlay-previous"),
        icon::SKIP_BACK,
        solid(18.0),
        tone,
        "Previous",
    )
    .clicked()
    {
        out.push(Action::Previous);
    }
    let (symbol, hint) = if view.playing {
        (icon::PAUSE, "Pause")
    } else {
        (icon::PLAY, "Play")
    };
    if icon_button(ui, around(0.0, 40.0), Id::new("overlay-toggle"), symbol, solid(22.0), tone, hint).clicked() {
        out.push(Action::Toggle);
    }
    if icon_button(
        ui,
        around(52.0, 36.0),
        Id::new("overlay-next"),
        icon::SKIP_FORWARD,
        solid(18.0),
        tone,
        "Next",
    )
    .clicked()
    {
        out.push(Action::Next);
    }
}

fn fit(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping {
        max_width: width.max(1.0),
        max_rows: rows,
        break_anywhere: rows == 1,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

fn label(ui: &Ui, at: Pos2, anchor: Align2, text: &str, font: FontId, color: Color32, width: f32) -> Rect {
    let galley = fit(ui, text, font, color, width, 1);
    let rect = anchor.anchor_size(at, galley.size());
    ui.painter().galley(rect.min, galley, color);
    rect
}

fn centered_text_origin(center: Pos2, size: Vec2, scale: f32) -> Pos2 {
    let at = center - size / 2.0 - vec2(0.0, size.y * TEXT_OPTICAL_LIFT);
    pos2((at.x * scale).round() / scale, (at.y * scale).round() / scale)
}

fn centered_galley(ui: &Ui, rect: Rect, galley: Arc<Galley>, color: Color32) {
    let origin = centered_text_origin(rect.center(), galley.size(), ui.ctx().pixels_per_point());
    ui.painter().galley_with_override_text_color(origin, galley, color);
}

fn artist_spans<'a>(item: &'a Item, subtitle: &str) -> Vec<(Range<usize>, &'a str)> {
    if item.artists.is_empty() && !item.artist_id.is_empty() {
        return vec![(0..subtitle.chars().count(), &item.artist_id)];
    }
    let mut searched = 0;
    let mut spans = Vec::new();
    for (name, browse_id) in &item.artists {
        let later = subtitle[searched..].find(name.as_str()).map(|at| searched + at);
        let Some(start) = later.or_else(|| subtitle.find(name.as_str())) else {
            continue;
        };
        searched = start + name.len();
        let first = subtitle[..start].chars().count();
        spans.push((first..first + name.chars().count(), browse_id.as_str()));
    }
    spans
}

fn text_link(ui: &Ui, id: Id, rect: Rect, origin: Pos2, galley: &Arc<Galley>, hint: &str) -> bool {
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    if hover > 0.0 {
        ui.painter()
            .with_clip_rect(rect)
            .galley_with_override_text_color(origin, galley.clone(), MUTED.lerp_to_gamma(TEXT, hover));
        let line = Stroke::new(1.0, TEXT.gamma_multiply(hover));
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, line);
    }
    describe(&response, hint);
    response.clicked()
}

fn span_rect(galley: &Galley, origin: Pos2, chars: Range<usize>) -> Rect {
    let edge = |at: usize| galley.pos_from_cursor(CCursor::new(at));
    Rect::from_min_max(edge(chars.start).min, edge(chars.end).max).translate(origin.to_vec2() + galley.rect.min.to_vec2())
}

fn album_span(extra: &str, shown: usize) -> Option<Range<usize>> {
    let total = extra.chars().count();
    let start = extra.rfind(" • ").map_or(0, |at| extra[..at + " • ".len()].chars().count());
    let visible = if shown < total { shown.saturating_sub(1) } else { total };
    (start < visible).then_some(start..visible)
}

fn artist_links(ui: &Ui, out: &mut Vec<Action>, item: &Item, id: Id, origin: Pos2, galley: &Arc<Galley>, text: &str) {
    if item.is_artist {
        return;
    }
    for (index, (chars, browse_id)) in artist_spans(item, text).into_iter().enumerate() {
        let rect = span_rect(galley, origin, chars);
        if rect.width() < 1.0 {
            continue;
        }
        if text_link(ui, id.with(index), rect, origin, galley, "Go to artist") {
            out.push(Action::Go(Route::Browse(browse_id.to_owned())));
        }
    }
}

fn byline(ui: &Ui, out: &mut Vec<Action>, item: &Item, id: Id, at: Pos2, font: FontId, width: f32) -> Rect {
    let galley = fit(ui, &item.subtitle, font, MUTED, width, 1);
    let rect = Align2::LEFT_CENTER.anchor_size(at, galley.size());
    ui.painter().galley(rect.min, galley.clone(), MUTED);
    artist_links(ui, out, item, id, rect.min, &galley, &item.subtitle);
    rect
}

fn paragraph(ui: &mut Ui, text: &str, font: FontId, color: Color32, rows: usize) {
    let galley = fit(ui, text, font, color, ui.available_width(), rows);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), Sense::hover());
    ui.painter().galley(rect.min, galley, color);
}

fn eyebrow(ui: &mut Ui, text: &str, inset: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let at = pos2(rect.left() + inset, rect.center().y);
    label(ui, at, Align2::LEFT_CENTER, text, display(18.0), MUTED, rect.width() - inset);
}

fn hover_of(ui: &Ui, response: &Response) -> f32 {
    ui.ctx()
        .animate_bool_with_time(response.id, response.hovered() || response.has_focus(), HOVER_TIME)
}

fn press(ui: &Ui, response: &Response) -> f32 {
    let down = response.is_pointer_button_down_on();
    let time = if down { PRESS_IN } else { PRESS_OUT };
    ui.ctx()
        .animate_value_with_time(response.id.with("press"), if down { PRESS_SCALE } else { 1.0 }, time)
}

fn scaled(rect: Rect, scale: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * scale)
}

fn pressed_symbol(ui: &Ui, center: Pos2, symbol: &str, font: FontId, color: Color32, squeeze: f32) {
    let galley = ui.painter().layout_no_wrap(symbol.to_owned(), font, color);
    let origin = Align2::CENTER_CENTER.anchor_size(center, galley.size()).min;
    let mut shape = Shape::galley(origin, galley, color);
    if squeeze != 1.0 {
        let about_center = egui::emath::TSTransform::new(center.to_vec2() * (1.0 - squeeze), squeeze);
        shape.transform(about_center);
    }
    ui.painter().add(shape);
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: f32) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.5, ACCENT), StrokeKind::Inside);
    }
}

fn arrow_steps(ui: &Ui, response: &Response) -> i64 {
    if !response.has_focus() {
        return 0;
    }
    let filter = egui::EventFilter {
        horizontal_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
    ui.input(|input| {
        let pressed = |key: Key| {
            if input.modifiers.is_none() {
                input.num_presses(key) as i64
            } else {
                0
            }
        };
        pressed(Key::ArrowRight) - pressed(Key::ArrowLeft)
    })
}

fn selection(rect: Rect, hover: f32) -> Shape {
    let needle = Rect::from_center_size(pos2(rect.left() + NEEDLE.x / 2.0, rect.center().y), NEEDLE);
    Shape::Vec(vec![
        Shape::rect_filled(rect, ROW_RADIUS, veil(0.075 + 0.025 * hover)),
        Shape::rect_filled(needle, NEEDLE.x / 2.0, ACCENT),
    ])
}

fn playhead(painter: &egui::Painter, at: Pos2, held: f32, color: Color32) {
    let size = PLAYHEAD + (Vec2::splat(PLAYHEAD_HELD) - PLAYHEAD) * held;
    let rect = Rect::from_center_size(at, size);
    painter.rect_filled(rect.expand(1.5), size.x / 2.0 + 1.5, shade(0.45));
    painter.rect_filled(rect, size.x / 2.0, color);
}

fn value_bubble(ctx: &egui::Context, id: Id, tip: Pos2, text: String, opacity: f32) {
    if opacity <= 0.0 {
        return;
    }
    let mut painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, id));
    painter.set_opacity(opacity);
    let text = painter.layout_no_wrap(text, medium(12.5), TEXT);
    let size = text.size() + vec2(20.0, 12.0);
    let room = ctx.content_rect().x_range().shrink(size.x / 2.0 + 8.0);
    let bubble = Rect::from_center_size(pos2(room.clamp(tip.x), tip.y - size.y / 2.0), size);
    painter.rect(bubble, 9.0, FLOATING, Stroke::new(1.0, veil(0.1)), StrokeKind::Inside);
    painter.galley(bubble.center() - text.size() / 2.0, text, TEXT);
}

fn describe(response: &Response, name: &str) {
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    point_at(response);
}

fn point_at(response: &Response) {
    if response.hovered() {
        response.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

fn icon_button(ui: &Ui, rect: Rect, id: Id, symbol: &str, font: FontId, color: Color32, hint: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    let squeeze = press(ui, &response);
    ui.painter()
        .circle_filled(rect.center(), rect.width() / 2.0 * squeeze, veil(0.09 * hover));
    let tone = if color == MUTED || color == FAINT {
        color.lerp_to_gamma(TEXT, hover)
    } else {
        color
    };
    pressed_symbol(ui, rect.center(), symbol, font, tone, squeeze);
    focus_ring(ui, &response, rect, rect.width() / 2.0);
    describe(&response, hint);
    response.on_hover_text(hint)
}

fn text_button(ui: &Ui, right_center: Pos2, id: Id, text: &str) -> Response {
    let galley = fit(ui, text, medium(13.0), MUTED, 120.0, 1);
    let slot = Align2::RIGHT_CENTER
        .anchor_size(right_center, galley.size())
        .expand2(vec2(10.0, 6.0));
    let response = ui.interact(slot, id, Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(slot, 14.0, veil(0.07 * hover));
    ui.painter()
        .galley_with_override_text_color(slot.shrink2(vec2(10.0, 6.0)).min, galley, MUTED.lerp_to_gamma(TEXT, hover));
    describe(&response, text);
    response
}

fn pill(ui: &Ui, at: Pos2, id: Id, symbol: &str, text: &str, primary: bool) -> Response {
    let galley = fit(ui, text, bold(14.0), if primary { ON_ACCENT } else { TEXT }, 240.0, 1);
    let rect = Rect::from_min_size(at, vec2(galley.size().x + 62.0, PILL_HEIGHT));
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    let body = if response.is_pointer_button_down_on() {
        rect.shrink(1.0)
    } else {
        rect
    };
    let fill = if primary {
        ACCENT.lerp_to_gamma(Color32::WHITE, 0.12 * hover)
    } else {
        veil(0.09 + 0.05 * hover)
    };
    let ink = if primary { ON_ACCENT } else { TEXT };
    ui.painter().rect_filled(body, 21.0, fill);
    ui.painter().text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::CENTER_CENTER,
        symbol,
        solid(16.0),
        ink,
    );
    ui.painter()
        .galley(pos2(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0), galley, ink);
    describe(&response, text);
    response
}

fn record(ui: &Ui, center: Pos2, radius: f32, symbol: &str, hover: f32, shown: f32) {
    let body = ACCENT.lerp_to_gamma(Color32::WHITE, 0.12 * hover).gamma_multiply(shown);
    let groove = Stroke::new(1.0, ON_ACCENT.gamma_multiply(0.3 * shown));
    ui.painter().circle_filled(center, radius, body);
    ui.painter().circle_stroke(center, radius * 0.84, groove);
    let ink = ON_ACCENT.gamma_multiply(shown);
    ui.painter()
        .text(center, Align2::CENTER_CENTER, symbol, solid((radius * 0.86).round()), ink);
}

fn record_frame(sleeve: Rect, out: f32) -> (Pos2, f32) {
    let radius = sleeve.height() * RECORD_SHARE;
    (pos2(sleeve.right() - radius + out, sleeve.center().y), radius)
}

fn sleeved_record(ui: &Ui, sleeve: Rect, out: f32) {
    if out < 0.5 {
        return;
    }
    let (center, radius) = record_frame(sleeve, out);
    ui.painter().circle(center, radius, DISC, Stroke::new(1.0, veil(0.22)));
    for groove in 1..=3 {
        let inner = radius - out * groove as f32 / 4.0;
        ui.painter().circle_stroke(center, inner, Stroke::new(1.0, veil(0.08)));
    }
}

fn vinyl(ui: &Ui, center: Pos2, radius: f32, label: Color32) {
    let painter = ui.painter();
    painter.circle(center, radius, VINYL, Stroke::new(1.0, veil(0.16)));
    for groove in [0.88, 0.76, 0.64, 0.52] {
        painter.circle_stroke(center, radius * groove, Stroke::new(1.0, shade(0.34)));
    }
    let mut sheen = egui::Mesh::default();
    for middle in [-0.9_f32, -0.9 + std::f32::consts::PI] {
        let hub = sheen.vertices.len() as u32;
        sheen.colored_vertex(center, veil(0.04));
        for step in 0..=8_u32 {
            let across = step as f32 / 4.0 - 1.0;
            let edge = center + Vec2::angled(middle + across * 0.42) * (radius - 1.0);
            sheen.colored_vertex(edge, veil(0.2 * (1.0 - across * across)));
            if step > 0 {
                sheen.add_triangle(hub, hub + step, hub + step + 1);
            }
        }
    }
    painter.add(Shape::mesh(sheen));
    painter.circle_filled(center, radius * 0.37, label);
    painter.circle_stroke(center, radius * 0.27, Stroke::new(1.0, shade(0.22)));
    painter.circle_filled(center, radius * 0.07, PANEL);
}

fn cue(ui: &Ui, cover: Rect, hover: f32) {
    if hover <= 0.0 {
        return;
    }
    ui.painter().rect_filled(cover, 5.0, shade(0.55 * hover));
    let ink = TEXT.gamma_multiply(hover);
    ui.painter()
        .text(cover.center(), Align2::CENTER_CENTER, icon::PLAY, solid(17.0), ink);
}

fn headline_size(title: &str) -> f32 {
    match title.chars().count() {
        0..=16 => 76.0,
        17..=34 => 58.0,
        _ => 44.0,
    }
}

fn headline_surely_overflows(ui: &Ui, title: &str, size: f32, width: f32, room: f32) -> bool {
    let font = display(size);
    let (natural, row) = ui.fonts_mut(|fonts| {
        let natural: f32 = title.chars().map(|letter| fonts.glyph_width(&font, letter)).sum();
        (natural * HEADLINE_KERNING_SLACK, fonts.row_height(&font))
    });
    let rows = if natural > width { 2.0 } else { 1.0 };
    natural > 2.0 * width || rows * row > room + 1.0
}

fn headline(ui: &Ui, title: &str, width: f32, room: f32, lay: impl Fn(f32) -> Arc<Galley>) -> Arc<Galley> {
    let mut size = headline_size(title);
    while size > HEADLINE_MIN && headline_surely_overflows(ui, title, size, width, room) {
        size = (size - HEADLINE_STEP).max(HEADLINE_MIN);
    }
    let mut galley = lay(size);
    while (galley.size().y > room || galley.elided) && size > HEADLINE_MIN {
        size = (size - HEADLINE_STEP).max(HEADLINE_MIN);
        galley = lay(size);
    }
    galley
}

fn artwork(ui: &Ui, art: &Art, url: &str, rect: Rect, radius: impl Into<CornerRadius>) {
    match art.get(ui.ctx(), url, rect.width()) {
        Some(picture) => egui::Image::from_texture((picture.id, rect.size()))
            .corner_radius(radius)
            .paint_at(ui, rect),
        None => drop(ui.painter().rect_filled(rect, radius, RAISED)),
    }
}

fn bars(ui: &Ui, center: Pos2, moving: bool) {
    let time = if moving { ui.input(|input| input.time) } else { 0.9 };
    for bar in 0..3 {
        let wave = (time * (5.2 + bar as f64 * 1.9) + bar as f64 * 2.1).sin() as f32;
        let x = center.x + (bar as f32 - 1.0) * 5.0;
        let top = center.y + 7.0 - (4.0 + 5.0 * (1.0 + wave));
        ui.painter()
            .rect_filled(Rect::from_min_max(pos2(x - 1.5, top), pos2(x + 1.5, center.y + 7.0)), 1.0, ACCENT);
    }
    if moving && ui.input(|input| input.focused) {
        ui.ctx().request_repaint_after(Duration::from_millis(66));
    }
}

fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

fn menu_row(ui: &mut Ui, symbol: &str, font: FontId, tint: Color32, text: &str) -> Response {
    wide_row(ui, vec2(MENU_WIDTH, 38.0), symbol, font, tint, text)
}

fn wide_row(ui: &mut Ui, size: Vec2, symbol: &str, font: FontId, tint: Color32, text: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(rect, 7.0, veil(0.08 * hover));
    let tone = if tint == ACCENT { tint } else { tint.lerp_to_gamma(TEXT, hover) };
    ui.painter()
        .text(pos2(rect.left() + 22.0, rect.center().y), Align2::CENTER_CENTER, symbol, font, tone);
    label(
        ui,
        pos2(rect.left() + 46.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        medium(13.5),
        TEXT,
        rect.width() - 58.0,
    );
    describe(&response, text);
    response
}

fn switch_row(ui: &mut Ui, size: Vec2, symbol: &str, text: &str, on: bool) -> bool {
    let response = wide_row(ui, size, symbol, glyph(17.0), MUTED, text);
    let lit = ui.ctx().animate_bool_with_time(response.id.with("switch"), on, HOVER_TIME);
    let track = Rect::from_center_size(pos2(response.rect.right() - 27.0, response.rect.center().y), vec2(30.0, 18.0));
    ui.painter().rect_filled(track, 9.0, veil(0.16).lerp_to_gamma(ACCENT, lit));
    let knob = pos2(egui::lerp(track.left() + 9.0..=track.right() - 9.0, lit), track.center().y);
    ui.painter().circle_filled(knob, 6.0, TEXT.lerp_to_gamma(ON_ACCENT, lit));
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, text));
    response.clicked()
}

fn menu_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(MENU_WIDTH, 11.0), Sense::hover());
    ui.painter().hline(
        rect.shrink2(vec2(8.0, 0.0)).x_range(),
        rect.center().y,
        Stroke::new(1.0, veil(0.08)),
    );
}

fn song_actions(ui: &mut Ui, cx: &mut Cx, item: &Item) {
    ui.set_width(MENU_WIDTH);
    let (head, _) = ui.allocate_exact_size(vec2(MENU_WIDTH, 56.0), Sense::hover());
    let art = Rect::from_min_size(pos2(head.left() + 8.0, head.center().y - 20.0), Vec2::splat(40.0));
    artwork(ui, cx.art, cx.covers.of(item), art, 5.0);
    let (left, width) = (art.right() + 12.0, head.right() - art.right() - 20.0);
    label(
        ui,
        pos2(left, head.center().y - 9.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(13.5),
        TEXT,
        width,
    );
    label(
        ui,
        pos2(left, head.center().y + 9.0),
        Align2::LEFT_CENTER,
        &item.subtitle,
        sans(12.5),
        MUTED,
        width,
    );
    menu_divider(ui);

    let mut choice = None;
    if menu_row(ui, icon::ARROW_BEND_DOWN_RIGHT, glyph(17.0), MUTED, "Play next").clicked() {
        choice = Some(Action::PlayNext(item.clone()));
    }
    if menu_row(ui, icon::LIST_PLUS, glyph(17.0), MUTED, "Add to queue").clicked() {
        choice = Some(Action::Enqueue(item.clone()));
    }
    let (font, tint, text) = if cx.is_liked(item) {
        (solid(17.0), ACCENT, "Remove from Liked songs")
    } else {
        (glyph(17.0), MUTED, "Add to Liked songs")
    };
    if menu_row(ui, icon::HEART, font, tint, text).clicked() {
        choice = Some(Action::Like(item.clone()));
    }
    if menu_row(ui, icon::SHARE_NETWORK, glyph(17.0), MUTED, "Share").clicked() {
        choice = Some(Action::Share(item.clone()));
    }
    if !item.artist_id.is_empty() || !item.album_id.is_empty() {
        menu_divider(ui);
    }
    if !item.artist_id.is_empty() && menu_row(ui, icon::MICROPHONE_STAGE, glyph(17.0), MUTED, "Go to artist").clicked() {
        choice = Some(Action::Go(Route::Browse(item.artist_id.clone())));
    }
    if !item.album_id.is_empty() && menu_row(ui, icon::VINYL_RECORD, glyph(17.0), MUTED, "Go to album").clicked() {
        choice = Some(Action::Go(Route::Browse(item.album_id.clone())));
    }
    if let Some(action) = choice {
        cx.out.push(action);
        ui.close();
    }
}

fn song_menu(response: &Response, cx: &mut Cx, item: &Item) {
    if item.is_song() {
        response.context_menu(|ui| song_actions(ui, cx, item));
    }
}

fn track_row(ui: &mut Ui, cx: &mut Cx, items: &[Item], index: usize, number: Option<usize>) {
    let item = &items[index];
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let more_slot = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), Vec2::splat(30.0));
    let more = item
        .is_song()
        .then(|| ui.interact(more_slot, response.id.with("more"), Sense::click()));
    let more_open = more.as_ref().is_some_and(|more| egui::Popup::menu(more).is_open());
    let engaged = response.hovered() || response.context_menu_opened() || more_open;
    let hover = ui.ctx().animate_bool_with_time(response.id, engaged, HOVER_TIME);
    let playing = cx.is_playing(item);
    let mid = rect.center().y;
    let squeeze = press(ui, &response);
    let fill = if playing {
        ACCENT.gamma_multiply(0.1 + 0.05 * hover)
    } else {
        veil(0.06 * hover)
    };
    ui.painter().rect_filled(scaled(rect, squeeze), ROW_RADIUS, fill);
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, ROW_RADIUS, Stroke::new(1.0, MUTED), StrokeKind::Inside);
    }

    let mut left = rect.left() + 12.0;
    match number {
        Some(number) => {
            let slot = pos2(left + 12.0, mid);
            if playing {
                bars(ui, slot, !cx.paused);
            } else {
                let resting = if item.is_song() { 1.0 - hover } else { 1.0 };
                let (count, ink) = (number.to_string(), FAINT.gamma_multiply(resting));
                ui.painter().text(slot, Align2::CENTER_CENTER, count, display(19.0), ink);
                if resting < 1.0 {
                    let ink = TEXT.gamma_multiply(hover);
                    ui.painter().text(slot, Align2::CENTER_CENTER, icon::PLAY, solid(15.0), ink);
                }
            }
            left += 40.0;
        }
        None => {
            let art = scaled(Rect::from_min_size(pos2(left, mid - 20.0), Vec2::splat(40.0)), squeeze);
            artwork(ui, cx.art, cx.covers.of(item), art, if item.is_artist { 20.0 } else { 5.0 });
            if playing {
                ui.painter().rect_filled(art, 5.0, shade(0.6));
                bars(ui, art.center(), !cx.paused);
            } else if item.is_song() {
                cue(ui, art, hover);
            }
            left += 54.0;
        }
    }

    let mut right = rect.right() - 14.0;
    if let Some(more) = &more {
        if hover > 0.0 {
            let lift = hover_of(ui, more);
            ui.painter().circle_filled(more_slot.center(), 15.0, veil(0.09 * lift));
            ui.painter().text(
                more_slot.center(),
                Align2::CENTER_CENTER,
                icon::DOTS_THREE,
                glyph(19.0),
                MUTED.gamma_multiply(hover).lerp_to_gamma(TEXT, lift),
            );
        }
        describe(more, "More");
        egui::Popup::menu(more).gap(4.0).show(|ui| song_actions(ui, cx, item));
        right -= 36.0;
        label(ui, pos2(right, mid), Align2::RIGHT_CENTER, &item.duration, sans(13.0), MUTED, 60.0);
        right -= 52.0;
        let liked = cx.is_liked(item);
        if liked || hover > 0.0 {
            let slot = Rect::from_center_size(pos2(right - 14.0, mid), Vec2::splat(30.0));
            let (font, color) = if liked {
                (solid(16.0), ACCENT)
            } else {
                (glyph(16.0), MUTED.gamma_multiply(hover))
            };
            let hint = if liked { "Remove from Liked songs" } else { "Add to Liked songs" };
            if icon_button(ui, slot, response.id.with("like"), icon::HEART, font, color, hint).clicked() {
                cx.out.push(Action::Like(item.clone()));
            }
        }
        right -= 40.0;
    } else {
        ui.painter()
            .text(pos2(right - 6.0, mid), Align2::CENTER_CENTER, icon::CARET_RIGHT, glyph(14.0), FAINT);
        right -= 28.0;
    }
    if rect.width() > 700.0 && !item.extra.is_empty() {
        let column = rect.width() * 0.26;
        let galley = fit(ui, &item.extra, sans(13.0), MUTED, column - 12.0, 1);
        let album = Align2::LEFT_CENTER.anchor_size(pos2(right - column, mid), galley.size());
        ui.painter().galley(album.min, galley.clone(), MUTED);
        let shown = galley.rows.iter().map(|row| row.char_count_excluding_newline()).sum();
        let span = album_span(&item.extra, shown).filter(|_| !item.album_id.is_empty() && !item.is_artist);
        if let Some(span) = span {
            let name = span_rect(&galley, album.min, span);
            if text_link(ui, response.id.with("album"), name, album.min, &galley, "Go to album") {
                cx.out.push(Action::Go(Route::Browse(item.album_id.clone())));
            }
        }
        right -= column + 20.0;
    }

    let title = if playing { playing_ink() } else { TEXT };
    label(
        ui,
        pos2(left, mid - 10.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        title,
        right - left,
    );
    let artist = response.id.with("artist");
    byline(ui, cx.out, item, artist, pos2(left, mid + 10.0), sans(13.0), right - left);

    describe(&response, &item.title);
    if response.clicked() {
        cx.activate(items, index);
    }
    song_menu(&response, cx, item);
}

fn shortcut_text(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("\u{2318}{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

fn playing_ink() -> Color32 {
    ACCENT.lerp_to_gamma(TEXT, 0.18)
}

fn card(ui: &Ui, cx: &mut Cx, items: &[Item], index: usize, cell: Rect, id: Id) {
    let item = &items[index];
    let response = ui.interact(cell, id, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        id,
        response.hovered() || response.has_focus() || response.context_menu_opened(),
        0.14,
    );
    let playing = cx.is_playing(item);
    let flat = Rect::from_min_size(cell.min, Vec2::splat(cell.width()));
    let art = scaled(flat, press(ui, &response));
    let radius = if item.is_artist { art.width() / 2.0 } else { ART_RADIUS };
    let lit = if playing { 1.0 } else { hover };
    if !item.is_artist {
        sleeved_record(ui, art, RECORD_PEEK * lit);
    }
    artwork(ui, cx.art, cx.covers.of(item), art, radius);
    if lit > 0.0 {
        ui.painter().rect_filled(art, radius, shade(0.28 * lit));
        if item.is_song() {
            let badge = pos2(art.right() - 32.0, art.bottom() - 26.0 - 6.0 * lit);
            let symbol = if playing && !cx.paused { icon::PAUSE } else { icon::PLAY };
            record(ui, badge, 22.0, symbol, 0.0, lit);
        }
    }
    if response.has_focus() {
        ui.painter().rect_stroke(art, radius, Stroke::new(1.5, TEXT), StrokeKind::Inside);
    }
    let title = if playing { playing_ink() } else { TEXT };
    label(
        ui,
        pos2(cell.left(), flat.bottom() + 22.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        title,
        cell.width(),
    );
    let below = pos2(cell.left(), flat.bottom() + 42.0);
    byline(ui, cx.out, item, id.with("artist"), below, sans(13.0), cell.width());
    describe(&response, &item.title);
    if response.clicked() {
        cx.activate(items, index);
    }
    song_menu(&response, cx, item);
}

fn compact(ui: &Ui, cx: &mut Cx, items: &[Item], index: usize, cell: Rect, id: Id, large: bool) {
    let item = &items[index];
    let response = ui.interact(cell, id, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        id,
        response.hovered() || response.has_focus() || response.context_menu_opened(),
        HOVER_TIME,
    );
    let playing = cx.is_playing(item);
    let squeeze = press(ui, &response);
    ui.painter().rect_filled(scaled(cell, squeeze), ROW_RADIUS, veil(0.06 * hover));
    let side = if large { HOME_COMPACT_ART } else { 48.0 };
    let art = scaled(
        Rect::from_min_size(pos2(cell.left() + 8.0, cell.center().y - side / 2.0), Vec2::splat(side)),
        squeeze,
    );
    artwork(ui, cx.art, cx.covers.of(item), art, if item.is_artist { side / 2.0 } else { 6.0 });
    if playing {
        ui.painter().rect_filled(art, 6.0, shade(0.6));
        bars(ui, art.center(), !cx.paused);
    } else if item.is_song() {
        cue(ui, art, hover);
    }
    let (left, width) = (art.right() + 14.0, cell.right() - art.right() - 26.0);
    let title = if playing { playing_ink() } else { TEXT };
    label(
        ui,
        pos2(left, cell.center().y - 10.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        title,
        width,
    );
    let below = pos2(left, cell.center().y + 10.0);
    byline(ui, cx.out, item, id.with("artist"), below, sans(13.0), width);
    describe(&response, &item.title);
    if response.clicked() {
        cx.activate(items, index);
    }
    song_menu(&response, cx, item);
}

fn columns(width: f32, minimum: f32, gap: f32) -> (usize, f32) {
    let count = (((width + gap) / (minimum + gap)).floor() as usize).max(1);
    (count, ((width - gap * (count - 1) as f32) / count as f32).floor())
}

fn grid(ui: &mut Ui, count: usize, columns: usize, cell: Vec2, gap: Vec2, mut paint: impl FnMut(&Ui, usize, Rect)) {
    let rows = count.div_ceil(columns);
    let height = rows as f32 * cell.y + rows.saturating_sub(1) as f32 * gap.y;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    for index in 0..count {
        let offset = vec2(
            (index % columns) as f32 * (cell.x + gap.x),
            (index / columns) as f32 * (cell.y + gap.y),
        );
        let rect = Rect::from_min_size(area.min + offset, cell);
        if ui.is_rect_visible(rect) {
            paint(ui, index, rect);
        }
    }
}

#[derive(Clone, Copy)]
struct SectionState {
    numbered: bool,
    fetchable: bool,
    loading: bool,
}

#[derive(Clone, Copy)]
struct SectionLook {
    title: f32,
    home: bool,
    lead: bool,
}

impl SectionLook {
    const PLAIN: Self = Self {
        title: 26.0,
        home: false,
        lead: false,
    };

    fn gap(self) -> f32 {
        if self.home { HOME_CARD_GAP } else { CARD_GAP }
    }
}

fn continue_card(ui: &Ui, cx: &mut Cx, items: &[Item], cell: Rect, id: Id) {
    let item = &items[0];
    let response = ui.interact(cell, id, Sense::click());
    let hover = hover_of(ui, &response);
    let playing = cx.is_playing(item);
    ui.painter().rect_filled(cell, CARD_RADIUS + 2.0, veil(0.05 + 0.04 * hover));
    ui.painter().rect_stroke(
        cell,
        CARD_RADIUS + 2.0,
        Stroke::new(1.0, veil(0.06 + 0.05 * hover)),
        StrokeKind::Inside,
    );
    let art = Rect::from_min_size(cell.min + vec2(16.0, 16.0), Vec2::splat(CONTINUE_ART));
    artwork(
        ui,
        cx.art,
        cx.covers.of(item),
        art,
        if item.is_artist { CONTINUE_ART / 2.0 } else { ART_RADIUS },
    );
    let button = Rect::from_center_size(pos2(cell.right() - 16.0 - 20.0, cell.center().y), Vec2::splat(40.0));
    let left = art.right() + 18.0;
    let width = (button.left() - left - 14.0).max(60.0);
    let title = if playing { playing_ink() } else { TEXT };
    label(
        ui,
        pos2(left, cell.center().y - 12.0),
        Align2::LEFT_CENTER,
        &item.title,
        display(30.0),
        title,
        width,
    );
    byline(
        ui,
        cx.out,
        item,
        id.with("artist"),
        pos2(left, cell.center().y + 14.0),
        sans(14.0),
        width,
    );
    let symbol = if playing && !cx.paused { icon::PAUSE } else { icon::PLAY };
    record(ui, button.center(), 20.0, symbol, hover, 1.0);
    describe(&response, &item.title);
    if response.clicked() {
        cx.activate(items, 0);
    }
    song_menu(&response, cx, &items[0]);
}

fn section_view(ui: &mut Ui, cx: &mut Cx, section: &Section, id: Id, state: SectionState, look: SectionLook) -> bool {
    let SectionState {
        numbered,
        fetchable,
        loading,
    } = state;
    let (title, layout, items) = (section.title.as_str(), section.layout, section.items.as_slice());
    let width = ui.available_width();
    let (cards, card_width) = columns(width, CARD_MIN, look.gap());
    let (cells, cell_width) = columns(width, COMPACT_MIN, 12.0);
    let visible = match layout {
        Layout::Cards => cards,
        Layout::Compact => cells * COMPACT_ROWS,
        Layout::Tracks | Layout::Top => section.brief.unwrap_or(usize::MAX),
    };
    let lead = look.lead && layout != Layout::Top && !items.is_empty();
    let skip = usize::from(lead);
    let rest = items.len() - skip;
    let remote = fetchable && section.all.is_some();
    let foldable = remote || rest > visible;
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    if !title.is_empty() || foldable {
        let (row, _) = ui.allocate_exact_size(vec2(width, look.title + 12.0), Sense::hover());
        label(
            ui,
            row.left_center(),
            Align2::LEFT_CENTER,
            title,
            display(look.title),
            TEXT,
            width - 120.0,
        );
        if loading {
            egui::Spinner::new()
                .color(ACCENT)
                .paint_at(ui, Rect::from_center_size(row.right_center() - vec2(16.0, 0.0), Vec2::splat(16.0)));
        } else if foldable {
            let text = if open { "Show less" } else { "Show all" };
            if text_button(ui, row.right_center(), id.with("fold"), text).clicked() {
                open = !open;
                ui.data_mut(|data| data.insert_temp(id, open));
            }
        }
        ui.add_space(12.0);
    }
    let shown = if open { rest } else { rest.min(visible) };
    if lead {
        let height = lead_height(width);
        spread(ui, cx, items, id.with("lead"), height);
        ui.add_space(if shown > 0 { 20.0 } else { 0.0 });
    }
    match layout {
        Layout::Cards if look.home && !lead && items.len() == 1 => {
            let (cell, _) = ui.allocate_exact_size(vec2(width.min(CONTINUE_WIDTH), CONTINUE_HEIGHT), Sense::hover());
            continue_card(ui, cx, items, cell, id.with(0));
        }
        Layout::Cards => {
            let cell = vec2(card_width, card_width + CARD_TEXT);
            grid(ui, shown, cards, cell, vec2(look.gap(), 14.0), |ui, index, rect| {
                card(ui, cx, items, index + skip, rect, id.with(index + skip))
            });
        }
        Layout::Compact => {
            let cell = vec2(cell_width, if look.home { HOME_COMPACT_ROW } else { 64.0 });
            grid(ui, shown, cells, cell, vec2(12.0, 2.0), |ui, index, rect| {
                compact(ui, cx, items, index + skip, rect, id.with(index + skip), look.home)
            });
        }
        Layout::Tracks => {
            for index in skip..skip + shown {
                track_row(ui, cx, items, index, numbered.then_some(index + 1));
            }
        }
        Layout::Top => {
            let height = top_result_height(width);
            spread(ui, cx, items, id.with("top"), height);
            ui.add_space(8.0);
            for index in 1..shown {
                track_row(ui, cx, items, index, None);
            }
        }
    }
    remote && open
}

struct Spread {
    art: Rect,
    left: f32,
    top: f32,
    bottom: f32,
    title_width: f32,
    line_width: f32,
}

impl Spread {
    fn of(panel: Rect) -> Self {
        let pad = if panel.height() < 230.0 { 20.0 } else { 28.0 };
        let side = panel.height();
        let art = Rect::from_min_max(pos2(panel.right() - side, panel.top()), panel.max);
        let left = panel.left() + pad;
        Self {
            art,
            left,
            top: panel.top() + pad,
            bottom: panel.bottom() - pad,
            title_width: art.left() + side * SPREAD_TITLE_OVERLAP - left,
            line_width: art.left() + side * SPREAD_LINE_OVERLAP - left,
        }
    }
}

fn lead_height(width: f32) -> f32 {
    (width * 0.41).clamp(216.0, 320.0).round()
}

fn top_result_height(width: f32) -> f32 {
    (width * 0.3).clamp(196.0, 232.0).round()
}

fn spread(ui: &mut Ui, cx: &mut Cx, items: &[Item], id: Id, height: f32) {
    let item = &items[0];
    let (panel, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if !ui.is_rect_visible(panel) {
        return;
    }
    let response = ui.interact(panel, id, Sense::click());
    let engaged = response.hovered() || response.has_focus() || response.context_menu_opened();
    let hover = ui.ctx().animate_bool_with_time(id, engaged, HOVER_TIME);
    let place = Spread::of(panel);
    let cover = cx.covers.of(item);
    let picture = cx.art.get(ui.ctx(), cover, place.art.width());
    let field = mood(ui, "spread", picture.map(|art| art.tint), RAISED, WASH_LUMINANCE);
    ui.painter().rect_filled(panel, SPREAD_RADIUS, field);
    if let Some(picture) = picture {
        let art = place.art;
        let split = art.left() + art.width() * SPREAD_FADE;
        let mut fade = egui::Mesh::with_texture(picture.id);
        fade.add_rect_with_uv(
            Rect::from_min_max(art.min, pos2(split, art.bottom())),
            Rect::from_min_max(Pos2::ZERO, pos2(SPREAD_FADE, 1.0)),
            Color32::WHITE,
        );
        for vertex in &mut fade.vertices {
            if vertex.pos.x == art.left() {
                vertex.color = Color32::TRANSPARENT;
            }
        }
        ui.painter().add(Shape::mesh(fade));
        let overlap = 1.0 / ui.ctx().pixels_per_point();
        let end = Rect::from_min_max(pos2(split - overlap, art.top()), art.max);
        let uv_left = (end.left() - art.left()) / art.width();
        egui::Image::from_texture((picture.id, art.size()))
            .uv(Rect::from_min_max(pos2(uv_left, 0.0), pos2(1.0, 1.0)))
            .corner_radius(CornerRadius {
                ne: SPREAD_RADIUS,
                se: SPREAD_RADIUS,
                ..CornerRadius::ZERO
            })
            .paint_at(ui, end);
    }
    ui.painter().rect_filled(panel, SPREAD_RADIUS, veil(0.04 * hover));
    let edge = if response.has_focus() {
        Stroke::new(1.5, TEXT)
    } else {
        Stroke::new(1.0, veil(0.06 + 0.08 * hover))
    };
    ui.painter().rect_stroke(panel, SPREAD_RADIUS, edge, StrokeKind::Inside);

    let (symbol, text) = if !item.is_song() {
        (icon::CARET_RIGHT, "Open")
    } else if cx.is_playing(item) && !cx.paused {
        (icon::PAUSE, "Pause")
    } else {
        (icon::PLAY, "Play")
    };
    let button_top = place.bottom - PILL_HEIGHT;
    let button = pill(ui, pos2(place.left, button_top), id.with("open"), symbol, text, item.is_song());
    if item.is_song() {
        let slot = Rect::from_center_size(button.rect.right_center() + vec2(30.0, 0.0), Vec2::splat(PILL_HEIGHT));
        ui.painter().circle_filled(slot.center(), PILL_HEIGHT / 2.0, veil(0.09));
        let more = icon_button(ui, slot, id.with("more"), icon::DOTS_THREE, glyph(21.0), TEXT, "More");
        egui::Popup::menu(&more).gap(4.0).show(|ui| song_actions(ui, cx, item));
        song_menu(&button, cx, item);
    }
    let line = pos2(place.left, button_top - 26.0);
    byline(ui, cx.out, item, id.with("artist"), line, sans(14.5), place.line_width);
    let title_bottom = line.y - 14.0;
    let title = headline(ui, &item.title, place.title_width, title_bottom - place.top, |size| {
        fit(ui, &item.title, display(size), TEXT, place.title_width, 2)
    });
    ui.painter().galley(pos2(place.left, title_bottom - title.size().y), title, TEXT);
    describe(&response, &item.title);
    if response.clicked() || button.clicked() {
        cx.activate(items, 0);
    }
    song_menu(&response, cx, item);
}

fn hero(ui: &mut Ui, cx: &mut Cx, item: &Item, symbol: Option<&str>, playable: bool, saved: Option<(bool, bool)>) -> bool {
    ui.add_space(HERO_TOP);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HERO_ART), Sense::hover());
    let art = Rect::from_min_size(rect.min, Vec2::splat(HERO_ART));
    let out = if item.is_artist || rect.width() < HERO_RECORD_ROOM {
        0.0
    } else {
        HERO_RECORD
    };
    sleeved_record(ui, art, out);
    match symbol {
        Some(symbol) => {
            ui.painter().rect_filled(art, 10.0, ACCENT);
            for share in [0.46, 0.39, 0.32] {
                let groove = Stroke::new(1.5, ON_ACCENT.gamma_multiply(0.18));
                ui.painter().circle_stroke(art.center(), HERO_ART * share, groove);
            }
            ui.painter()
                .text(art.center(), Align2::CENTER_CENTER, symbol, solid(80.0), ON_ACCENT);
        }
        None => artwork(ui, cx.art, &item.thumb, art, if item.is_artist { HERO_ART / 2.0 } else { 10.0 }),
    }
    let left = art.right() + out + 30.0;
    let width = (rect.right() - left).max(120.0);
    let mut bottom = rect.bottom();

    let mut at = pos2(left, bottom - 42.0);
    let mut play_clicked = false;
    if playable {
        let play = pill(ui, at, ui.id().with("hero-play"), icon::PLAY, "Play", true);
        at.x = play.rect.right() + 10.0;
        play_clicked = play.clicked();
    }
    if let Some((in_library, in_sidebar)) = saved {
        let slot = Rect::from_min_size(at, Vec2::splat(42.0));
        let (font, color, hint) = if in_library {
            (solid(19.0), ACCENT, "Remove from library")
        } else {
            (glyph(19.0), MUTED, "Save to library")
        };
        if icon_button(ui, slot, ui.id().with("hero-pin"), icon::BOOKMARK_SIMPLE, font, color, hint).clicked() {
            cx.out.push(Action::Pin(item.clone()));
        }
        at.x = slot.right() + 10.0;
        let pin_slot = Rect::from_min_size(at, Vec2::splat(42.0));
        let (pin_font, pin_color, pin_hint) = if in_sidebar {
            (solid(18.0), ACCENT, "Remove from sidebar")
        } else {
            (glyph(18.0), MUTED, "Add to sidebar")
        };
        if icon_button(
            ui,
            pin_slot,
            ui.id().with("hero-sidebar-pin"),
            icon::PUSH_PIN,
            pin_font,
            pin_color,
            pin_hint,
        )
        .clicked()
        {
            cx.out.push(Action::ToggleSidebarPin(item.clone()));
        }
        at.x = pin_slot.right() + 10.0;
    }
    let share = Rect::from_min_size(at, Vec2::splat(42.0));
    if symbol.is_none()
        && icon_button(
            ui,
            share,
            ui.id().with("hero-share"),
            icon::SHARE_NETWORK,
            glyph(19.0),
            MUTED,
            "Copy link",
        )
        .clicked()
    {
        cx.out.push(Action::Share(item.clone()));
    }
    bottom -= 60.0;

    for (text, font, color, linked) in [(&item.subtitle, sans(14.0), MUTED, false), (&item.extra, medium(15.0), TEXT, true)] {
        if !text.is_empty() {
            let galley = fit(ui, text, font, color, width, 1);
            let line = Align2::LEFT_BOTTOM.anchor_size(pos2(left, bottom), galley.size());
            ui.painter().galley(line.min, galley.clone(), color);
            if linked {
                artist_links(ui, cx.out, item, ui.id().with("hero-artist"), line.min, &galley, text);
            }
            bottom = line.top() - 5.0;
        }
    }
    let room = bottom - rect.top();
    let title = headline(ui, &item.title, width, room, |size| {
        fit(ui, &item.title, display(size), TEXT, width, 2)
    });
    ui.painter().galley(pos2(left, bottom - title.size().y), title, TEXT);
    play_clicked
}

fn skeleton(ui: &mut Ui, lead: bool) {
    let pulse = veil(0.05 + 0.025 * (ui.input(|input| input.time) * 3.2).sin() as f32);
    ui.ctx().request_repaint_after(Duration::from_millis(60));
    let (count, side) = columns(ui.available_width(), CARD_MIN, CARD_GAP);
    for block in 0..2 {
        let (heading, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
        ui.painter()
            .rect_filled(Rect::from_min_size(heading.min + vec2(0.0, 5.0), vec2(190.0, 22.0)), 6.0, pulse);
        ui.add_space(12.0);
        if lead && block == 0 {
            let height = lead_height(ui.available_width());
            let (panel, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            ui.painter().rect_filled(panel, SPREAD_RADIUS, pulse);
            ui.add_space(HOME_SECTION_GAP);
            continue;
        }
        grid(
            ui,
            count,
            count,
            vec2(side, side + CARD_TEXT),
            vec2(CARD_GAP, 0.0),
            |ui, _, cell| {
                ui.painter()
                    .rect_filled(Rect::from_min_size(cell.min, Vec2::splat(side)), ART_RADIUS, pulse);
                ui.painter().rect_filled(
                    Rect::from_min_size(cell.min + vec2(0.0, side + 14.0), vec2(side * 0.7, 13.0)),
                    4.0,
                    pulse,
                );
                ui.painter().rect_filled(
                    Rect::from_min_size(cell.min + vec2(0.0, side + 35.0), vec2(side * 0.45, 12.0)),
                    4.0,
                    pulse,
                );
            },
        );
        ui.add_space(32.0);
    }
}

fn message(ui: &mut Ui, symbol: &str, title: &str, hint: &str) -> Rect {
    ui.add_space(72.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 132.0), Sense::hover());
    let center = rect.center_top();
    ui.painter().circle_filled(center + vec2(0.0, 34.0), 34.0, veil(0.06));
    ui.painter()
        .circle_stroke(center + vec2(0.0, 34.0), 28.0, Stroke::new(1.0, veil(0.08)));
    ui.painter()
        .text(center + vec2(0.0, 34.0), Align2::CENTER_CENTER, symbol, glyph(30.0), MUTED);
    label(
        ui,
        center + vec2(0.0, 92.0),
        Align2::CENTER_CENTER,
        title,
        display(28.0),
        TEXT,
        rect.width(),
    );
    label(
        ui,
        center + vec2(0.0, 121.0),
        Align2::CENTER_CENTER,
        hint,
        sans(14.0),
        MUTED,
        rect.width(),
    );
    rect
}

fn local(ui: &mut Ui, cx: &mut Cx, title: &str, symbol: &str, items: &[Item], empty: [&str; 2], clearable: bool) {
    let count = if items.len() == 1 {
        "1 song".to_owned()
    } else {
        format!("{} songs", items.len())
    };
    let header = Item {
        title: title.to_owned(),
        subtitle: count,
        ..Item::default()
    };
    let play_row_end = pos2(ui.max_rect().right(), ui.cursor().top() + HERO_TOP + HERO_ART - 21.0);
    if hero(ui, cx, &header, Some(symbol), !items.is_empty(), None) {
        cx.out.push(Action::Play(items.to_vec(), 0));
    }
    if clearable && !items.is_empty() && text_button(ui, play_row_end, ui.id().with("clear"), "Clear history").clicked() {
        cx.out.push(Action::ClearHistory);
    }
    ui.add_space(28.0);
    if items.is_empty() {
        message(ui, symbol, empty[0], empty[1]);
    }
    for index in 0..items.len() {
        track_row(ui, cx, items, index, None);
    }
}

fn page(ui: &mut Ui, cx: &mut Cx, load: Option<&Load>, pinned: &[Item], sidebar: &crate::library::SidebarLayout, query: Option<&str>) {
    match load {
        Some(Load::Ready(page)) => {
            if let Some(header) = &page.header {
                let saved = pinned.iter().any(|item| item.browse_id == header.browse_id);
                let in_sidebar = sidebar.shows_in_sidebar(&header.browse_id);
                let playable = page.sections.iter().flat_map(|section| &section.items).any(Item::is_song);
                if hero(ui, cx, header, None, playable, Some((saved, in_sidebar))) {
                    cx.out.push(Action::Play(page.songs(), 0));
                }
                ui.add_space(8.0);
            }
            if let (true, Some(query)) = (page.sections.is_empty(), query) {
                message(
                    ui,
                    icon::MAGNIFYING_GLASS,
                    &format!("Nothing found for \"{query}\""),
                    "Check the spelling or try fewer words.",
                );
            }
            for (index, section) in page.sections.iter().enumerate() {
                let home = page.header.is_none() && query.is_none();
                ui.add_space(match (index == 0 && page.header.is_none(), home) {
                    (true, _) => 4.0,
                    (false, true) => HOME_SECTION_GAP,
                    _ => 36.0,
                });
                let look = if home {
                    SectionLook {
                        title: if index == 0 { 38.0 } else { 30.0 },
                        home: true,
                        lead: index == 0 && cx.single,
                    }
                } else {
                    SectionLook::PLAIN
                };
                let numbered = section.layout == Layout::Tracks
                    && page
                        .header
                        .as_ref()
                        .is_some_and(|header| !header.is_artist && section.items.iter().all(|item| item.thumb == header.thumb));
                let id = ui.id().with(index);
                let loading = cx.loading_sections.contains(&index);
                if section_view(
                    ui,
                    cx,
                    section,
                    id,
                    SectionState {
                        numbered,
                        fetchable: page.header.as_ref().is_some_and(|header| header.is_artist),
                        loading,
                    },
                    look,
                ) {
                    cx.out.push(Action::ShowAll(index));
                }
            }
            if page.partial {
                ui.add_space(30.0);
                skeleton(ui, false);
            }
        }
        Some(Load::Failed(error)) => {
            let rect = message(ui, icon::WARNING_CIRCLE, "This page did not load", error);
            ui.add_space(12.0);
            let (row, _) = ui.allocate_exact_size(vec2(rect.width(), 42.0), Sense::hover());
            if pill(
                ui,
                pos2(row.center().x - 70.0, row.top()),
                ui.id().with("retry"),
                icon::ARROW_CLOCKWISE,
                "Try again",
                false,
            )
            .clicked()
            {
                cx.out.push(Action::Reload);
            }
        }
        _ => skeleton(ui, cx.single && query.is_none()),
    }
}

fn mood_target(tint: Option<Color32>, floor: Color32, luminance: f32) -> Color32 {
    let target = tint.map_or(floor, |tint| {
        let mut color = Hsva::from(tint);
        if color.v < 0.2 || color.s < 0.08 {
            return floor.lerp_to_gamma(tint, 0.6);
        }
        color.s = color.s.clamp(0.55, 0.8);
        color.v = 1.0;
        let linear = egui::Rgba::from(Color32::from(color));
        let scale = luminance.min(WASH_LUMINANCE) / luminance_of(linear);
        Color32::from(egui::Rgba::from_rgb(
            (linear.r() * scale).min(1.0),
            (linear.g() * scale).min(1.0),
            (linear.b() * scale).min(1.0),
        ))
    });
    dimmed(target, WASH_LUMINANCE)
}

fn mood(ui: &Ui, name: &str, tint: Option<Color32>, floor: Color32, brightness: f32) -> Color32 {
    let target = mood_target(tint, floor, brightness);
    let channel = |index: usize, value: u8| ui.ctx().animate_value_with_time(Id::new((name, index)), value as f32, 0.6) as u8;
    Color32::from_rgb(channel(0, target.r()), channel(1, target.g()), channel(2, target.b()))
}

fn luminance_of(linear: egui::Rgba) -> f32 {
    0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
}

fn luminance(color: Color32) -> f32 {
    luminance_of(egui::Rgba::from(color))
}

fn dimmed(color: Color32, limit: f32) -> Color32 {
    let scale = limit / luminance(color);
    if scale >= 1.0 {
        return color;
    }
    let linear = egui::Rgba::from(color);
    Color32::from(egui::Rgba::from_rgb(linear.r() * scale, linear.g() * scale, linear.b() * scale))
}

fn wash(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if top != bottom {
        gradient(painter, rect, [top, top, bottom, bottom]);
    }
}

fn fade_across(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    gradient(painter, rect, [left, right, left, right]);
}

fn gradient(painter: &egui::Painter, rect: Rect, corners: [Color32; 4]) {
    let mut mesh = egui::Mesh::default();
    let places = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()];
    for (place, color) in places.into_iter().zip(corners) {
        mesh.colored_vertex(place, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn entrance(ui: &Ui, scene: Id) -> f32 {
    let now = ui.input(|input| input.time);
    let started = ui.data_mut(|data| {
        let shown = data.get_temp_mut_or_insert_with(Id::new("entrance"), || (scene, f64::NEG_INFINITY));
        if shown.0 != scene {
            *shown = (scene, now);
        }
        shown.1
    });
    let progress = ((now - started) / PAGE_FADE).min(1.0) as f32;
    if progress < 1.0 {
        ui.ctx().request_repaint();
    }
    progress * (2.0 - progress)
}

fn sticky(ui: &Ui, strip: Rect, title: &str, playable: bool) -> bool {
    ui.interact(strip, Id::new("sticky"), Sense::click());
    let mid = strip.bottom() - STICKY_HEIGHT / 2.0;
    let mut left = strip.left() + PAGE_MARGIN as f32;
    let mut clicked = false;
    if playable {
        let slot = Rect::from_center_size(pos2(left + 20.0, mid), Vec2::splat(40.0));
        let play = ui.interact(slot, Id::new("sticky-play"), Sense::click());
        let hover = hover_of(ui, &play);
        let pressed = if play.is_pointer_button_down_on() { 1.0 } else { 0.0 };
        record(ui, slot.center(), 19.0 + hover - pressed, icon::PLAY, hover, 1.0);
        describe(&play, "Play");
        clicked = play.clicked();
        left = slot.right() + 16.0;
    }
    let width = strip.right() - left - PAGE_MARGIN as f32;
    label(ui, pos2(left, mid), Align2::LEFT_CENTER, title, display(28.0), TEXT, width);
    ui.painter()
        .hline(strip.x_range(), strip.bottom() - 0.5, Stroke::new(1.0, veil(0.07)));
    clicked
}

fn topbar(app: &mut App, ui: &mut Ui, out: &mut Vec<Action>) {
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), TOPBAR_HEIGHT), Sense::hover());
    let mid = bar.center().y;
    let mut left = bar.left() + 24.0;
    let steps = [
        (icon::CARET_LEFT, app.at > 0, Action::Back, "Back"),
        (icon::CARET_RIGHT, app.at + 1 < app.history.len(), Action::Forward, "Forward"),
    ];
    for (symbol, enabled, action, hint) in steps {
        let slot = Rect::from_center_size(pos2(left + 18.0, mid), Vec2::splat(36.0));
        if !enabled {
            ui.painter()
                .text(slot.center(), Align2::CENTER_CENTER, symbol, glyph(17.0), FAINT.gamma_multiply(0.5));
        } else if icon_button(ui, slot, Id::new(hint), symbol, glyph(17.0), MUTED, hint).clicked() {
            out.push(action);
        }
        left += 40.0;
    }
    left += 10.0;

    let field = Rect::from_min_size(
        pos2(left, mid - 21.0),
        vec2((bar.right() - SEARCH_CLEARANCE - left).min(SEARCH_WIDTH), 42.0),
    );
    let background = ui.painter().add(Shape::Noop);
    ui.painter().text(
        pos2(field.left() + 22.0, mid),
        Align2::CENTER_CENTER,
        icon::MAGNIFYING_GLASS,
        glyph(17.0),
        MUTED,
    );
    let input = Rect::from_min_max(pos2(field.left() + 44.0, field.top()), pos2(field.right() - 64.0, field.bottom()));
    let layout = egui::Layout::left_to_right(Align::Center);
    let response = ui
        .scope_builder(UiBuilder::new().max_rect(input).layout(layout), |ui| {
            let edit = egui::TextEdit::singleline(&mut app.query)
                .id(Id::new("search"))
                .frame(false)
                .margin(Margin::ZERO)
                .desired_width(input.width())
                .font(sans(14.5))
                .text_color(TEXT)
                .hint_text(RichText::new("Search music or paste a YouTube link").color(FAINT));
            ui.add(edit)
        })
        .inner;
    if std::mem::take(&mut app.focus_search) {
        response.request_focus();
        let id = response.id;
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            let end = egui::text::CCursor::new(app.query.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
            state.store(ui.ctx(), id);
        }
    }
    if response.changed() {
        app.typed = Some(Instant::now());
    }
    let query = app.query.trim();
    if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) && !query.is_empty() {
        app.typed = None;
        out.push(Action::Go(Route::Search(query.to_owned())));
    }
    let focus = ui.ctx().animate_bool_with_time(Id::new("search-focus"), response.has_focus(), 0.12);
    let stroke = Stroke::new(1.0 + 0.5 * focus, veil(0.08).lerp_to_gamma(ACCENT, focus));
    ui.painter().set(
        background,
        RectShape::new(field, 21.0, veil(0.07 + 0.02 * focus), stroke, StrokeKind::Inside),
    );
    if response.has_focus() && crate::links::parse(query).is_some() {
        let key = pos2(field.right() - 52.0, mid);
        ui.painter()
            .text(key, Align2::CENTER_CENTER, icon::ARROW_ELBOW_DOWN_LEFT, glyph(16.0), ACCENT);
    }
    let trailing = pos2(field.right() - 24.0, mid);
    if app.query.is_empty() {
        let hint = ui.painter().layout_no_wrap(shortcut_text("K"), medium(11.5), FAINT);
        let slot = pos2(field.right() - 12.0, mid);
        let cap = Align2::RIGHT_CENTER.anchor_size(slot, vec2(hint.size().x + 14.0, 22.0));
        ui.painter().rect_filled(cap, 6.0, veil(0.07));
        centered_galley(ui, cap, hint, FAINT);
    } else if icon_button(
        ui,
        Rect::from_center_size(trailing, Vec2::splat(30.0)),
        Id::new("search-clear"),
        icon::X,
        glyph(14.0),
        MUTED,
        "Clear",
    )
    .clicked()
    {
        app.query.clear();
        app.typed = None;
        response.request_focus();
    }
    ui.allocate_rect(bar, Sense::hover());
}

fn content(app: &mut App, ui: &mut Ui, out: &mut Vec<Action>) {
    let area = ui.max_rect();
    let route = app.route().clone();
    let header = match app.pages.get(&route) {
        Some(Load::Ready(page)) => match &page.header {
            Some(header) => Some((header.thumb.as_str(), HERO_ART)),
            None if route == Route::Home => {
                let side = lead_height(area.width() - 2.0 * PAGE_MARGIN as f32);
                let lead = page.sections.first().and_then(|section| section.items.first());
                lead.map(|item| (app.saved.covers.of(item), side))
            }
            None => None,
        },
        _ => None,
    };
    let playing = app.now_playing().map(|item| (app.saved.covers.of(item), BAR_ART));
    let picture = |source: Option<(&str, f32)>| source.and_then(|(thumb, size)| app.art.get(ui.ctx(), thumb, size));
    let tint = picture(header).or_else(|| picture(playing)).map(|picture| picture.tint);
    let glow = mood(ui, "ambient", tint, BASE, AMBIENT_LUMINANCE);
    let haze = Rect::from_min_size(area.min, vec2(area.width(), AMBIENT_HEIGHT.min(area.height())));
    wash(ui.painter(), haze, glow, BASE);
    topbar(app, ui, out);

    let loading = matches!(app.pages.get(&route), Some(Load::Loading));
    let dimmed = match &route {
        Route::Search(_) if loading => app
            .stale_results
            .clone()
            .filter(|earlier| matches!(app.pages.get(earlier), Some(Load::Ready(_)))),
        _ => None,
    };
    let scene = if matches!(route, Route::Search(_)) && (dimmed.is_some() || !loading) {
        Id::new("search-results")
    } else {
        Id::new((&route, loading))
    };
    let shown = entrance(ui, scene);
    let headline = match (&route, app.pages.get(&route)) {
        (Route::Liked, _) => Some(("Liked songs".to_owned(), !app.saved.liked.is_empty())),
        (Route::Recent, _) => Some(("Recently played".to_owned(), !app.saved.recent.is_empty())),
        (Route::Browse(_), Some(Load::Ready(page))) => page.header.as_ref().map(|header| {
            let playable = page.sections.iter().flat_map(|section| &section.items).any(Item::is_song);
            (header.title.clone(), playable)
        }),
        _ => None,
    };
    let margin = Margin {
        left: PAGE_MARGIN,
        right: PAGE_MARGIN,
        top: 8,
        bottom: 56,
    };
    let scrolled = egui::ScrollArea::vertical().id_salt(&route).auto_shrink(false).show(ui, |ui| {
        Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_opacity(shown);
            if route == Route::Library {
                library_page(app, ui, out);
                return;
            }
            let mut cx = Cx {
                art: &app.art,
                covers: &app.saved.covers,
                playing: app.now_playing().map_or("", |item| item.video_id.as_str()),
                paused: app.player.paused(),
                liked: &app.saved.liked,
                single: matches!(route, Route::Search(_) | Route::Home),
                loading_sections: app
                    .fetching_all
                    .iter()
                    .filter(|(fetching, _)| *fetching == route)
                    .map(|(_, at)| *at)
                    .collect(),
                out: &mut *out,
            };
            match &route {
                Route::Library => {}
                Route::Liked => {
                    let empty = ["No liked songs yet", "Tap the heart on any track to keep it here."];
                    local(ui, &mut cx, "Liked songs", icon::HEART, &app.saved.liked, empty, false);
                }
                Route::Recent => {
                    let empty = ["Nothing played yet", "Tracks you listen to are remembered here."];
                    local(
                        ui,
                        &mut cx,
                        "Recently played",
                        icon::CLOCK_COUNTER_CLOCKWISE,
                        &app.saved.recent,
                        empty,
                        true,
                    );
                }
                Route::Settings => settings(ui, app, cx.out),
                Route::Search(_) if dimmed.is_some() => {
                    let earlier = dimmed.as_ref().unwrap_or(&route);
                    let query = match earlier {
                        Route::Search(query) => Some(query.as_str()),
                        _ => None,
                    };
                    ui.set_opacity(shown * DIMMED_RESULTS);
                    page(ui, &mut cx, app.pages.get(earlier), &app.saved.pinned, &app.saved.sidebar, query);
                }
                Route::Search(query) => page(
                    ui,
                    &mut cx,
                    app.pages.get(&route),
                    &app.saved.pinned,
                    &app.saved.sidebar,
                    Some(query),
                ),
                Route::Home | Route::Browse(_) => {
                    page(ui, &mut cx, app.pages.get(&route), &app.saved.pinned, &app.saved.sidebar, None);
                }
            }
        });
    });

    let edge = scrolled.inner_rect.top() - ui.visuals().clip_rect_margin;
    let backdrop = glow.lerp_to_gamma(BASE, ((edge - haze.top()) / haze.height()).clamp(0.0, 1.0));
    let fade = Rect::from_min_size(
        pos2(area.left(), edge),
        vec2(area.width(), TOPBAR_FADE + ui.visuals().clip_rect_margin),
    );
    wash(ui.painter(), fade, backdrop, Color32::TRANSPARENT);

    let past_hero = scrolled.state.offset.y > HERO_TOP + HERO_ART - 36.0;
    let stuck = ui
        .ctx()
        .animate_bool_with_time(Id::new("sticky"), headline.is_some() && past_hero, 0.16);
    let Some((title, playable)) = headline.filter(|_| stuck > 0.0) else {
        return;
    };
    let overlap = ui.visuals().clip_rect_margin;
    let strip = Rect::from_min_size(
        pos2(area.left(), area.top() + TOPBAR_HEIGHT - overlap),
        vec2(area.width(), STICKY_HEIGHT + overlap),
    );
    let mut pane = ui.new_child(UiBuilder::new().id_salt("sticky").max_rect(strip));
    pane.set_clip_rect(strip);
    pane.set_opacity(stuck);
    pane.painter().rect_filled(strip, 0.0, BASE);
    wash(pane.painter(), haze, glow, BASE);
    if sticky(&pane, strip, &title, playable) {
        let songs = match (&route, app.pages.get(&route)) {
            (Route::Liked, _) => app.saved.liked.clone(),
            (Route::Recent, _) => app.saved.recent.clone(),
            (_, Some(Load::Ready(page))) => page.songs(),
            _ => Vec::new(),
        };
        out.push(Action::Play(songs, 0));
    }
}

fn section(ui: &mut Ui, title: &str, height: f32, body: impl FnOnce(&mut Ui)) -> Rect {
    let full = ui.available_width();
    let width = full.min(SETTINGS_WIDTH);
    eyebrow(ui, title, (full - width) / 2.0 + 4.0);
    let (slot, _) = ui.allocate_exact_size(vec2(full, height), Sense::hover());
    let card = Rect::from_center_size(slot.center(), vec2(width, height));
    ui.painter().rect_filled(card, CARD_RADIUS, veil(0.05));
    let mut inner = ui.new_child(UiBuilder::new().id_salt(title).max_rect(card.shrink(CARD_PAD)));
    inner.set_clip_rect(card.intersect(ui.clip_rect()));
    body(&mut inner);
    ui.add_space(SECTION_GAP);
    card
}

fn keycaps(ui: &Ui, right_center: Pos2, parts: &[String], tint: Color32) -> f32 {
    let mut right = right_center.x;
    for part in parts.iter().rev() {
        let galley = ui.painter().layout_no_wrap(part.clone(), bold(12.0), tint);
        let size = vec2((galley.size().x + 18.0).max(30.0), 28.0);
        let cap = Rect::from_min_size(pos2(right - size.x, right_center.y - size.y / 2.0), size);
        let (fill, edge) = if tint == ACCENT {
            (ACCENT.gamma_multiply(0.14), ACCENT.gamma_multiply(0.6))
        } else {
            (veil(0.09), veil(0.13))
        };
        ui.painter().rect(cap, 7.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        ui.painter().galley(cap.center() - galley.size() / 2.0, galley, tint);
        right = cap.left() - 6.0;
    }
    right + 6.0
}

fn hotkey_row(ui: &mut Ui, app: &App, command: Command, enabled: bool, out: &mut Vec<Action>) {
    let portal = hotkeys::through_portal();
    let sense = if enabled && !portal { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HOTKEY_ROW), sense);
    let recording = app.recording == Some(command);
    let taken = app.hotkey_taken.contains(&command);
    let hover = if enabled && !portal { hover_of(ui, &response) } else { 0.0 };
    let lit = ui
        .ctx()
        .animate_bool_with_time(response.id.with("recording"), recording, HOVER_TIME);
    ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.06 * hover.max(lit)));
    let middle = rect.center().y;
    let symbol = match command {
        Command::PlayPause => icon::PLAY_PAUSE,
        Command::Next => icon::SKIP_FORWARD,
        Command::Previous => icon::SKIP_BACK,
        Command::VolumeUp => icon::SPEAKER_HIGH,
        Command::VolumeDown => icon::SPEAKER_LOW,
        Command::Overlay => icon::PICTURE_IN_PICTURE,
    };
    let tone = MUTED.lerp_to_gamma(TEXT, hover);
    ui.painter()
        .text(pos2(rect.left() + 22.0, middle), Align2::CENTER_CENTER, symbol, glyph(17.0), tone);
    let edge = pos2(rect.right() - 14.0, middle);
    let caps_left = match (recording, app.saved.hotkey_combos[command as usize]) {
        _ if portal => match hotkeys::portal_trigger(command) {
            Some(trigger) => keycaps(ui, edge, &trigger.split('+').map(str::to_owned).collect::<Vec<_>>(), TEXT),
            None => label(ui, edge, Align2::RIGHT_CENTER, "Set in system settings", sans(13.0), FAINT, 160.0).left(),
        },
        (true, _) => keycaps(ui, edge, &["Press keys\u{2026}".to_owned()], ACCENT),
        (false, Some(combo)) => keycaps(ui, edge, &combo.parts(), TEXT),
        (false, None) => label(ui, edge, Align2::RIGHT_CENTER, "Not set", sans(13.0), FAINT, 120.0).left(),
    };
    let note = match (recording, taken) {
        (true, _) => "Hold Ctrl, Alt or Shift with a key. Esc cancels, Backspace clears.",
        (false, true) => "In use by another app",
        (false, false) => "",
    };
    let shown = ui
        .ctx()
        .animate_bool_with_time(response.id.with("note"), !note.is_empty(), HOVER_TIME);
    let (left, width) = (rect.left() + 46.0, caps_left - rect.left() - 58.0);
    let name = pos2(left, middle - 9.0 * shown);
    label(ui, name, Align2::LEFT_CENTER, command.name(), medium(13.5), TEXT, width);
    if shown > 0.0 {
        let color = if taken && !recording { ACCENT } else { MUTED };
        let at = pos2(left, middle + 11.0);
        label(ui, at, Align2::LEFT_CENTER, note, sans(12.0), color.gamma_multiply(shown), width);
    }
    if enabled {
        describe(&response, command.name());
        if response.clicked() {
            out.push(Action::Record((!recording).then_some(command)));
        }
    }
}

fn discord_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let open = ui.ctx().animate_bool_with_time(Id::new("discord-open"), app.saved.discord, 0.16);
    let extra = STATUS_ROW + 4.0 * SETTING_ROW;
    let height = 2.0 * CARD_PAD + SETTING_ROW + extra * open;
    section(ui, "Discord", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::DISCORD_LOGO, "Show on Discord", app.saved.discord) {
            out.push(Action::ShowOnDiscord(!app.saved.discord));
        }
        if open == 0.0 {
            return;
        }
        ui.multiply_opacity(open);
        let status = match app.discord_linked {
            Some(true) if app.playing() => "Connected to Discord",
            Some(true) => "Shows while a song is playing",
            Some(false) => "Discord is not running",
            None => "",
        };
        let (line, response) = ui.allocate_exact_size(vec2(size.x, STATUS_ROW), Sense::hover());
        let at = pos2(line.left() + 46.0, line.center().y);
        label(ui, at, Align2::LEFT_CENTER, status, sans(12.0), MUTED, size.x - 58.0);
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, status));
        for (headline, text) in [
            (Headline::App, "Listening to Tubefast"),
            (Headline::Artist, "Listening to the artist"),
            (Headline::Song, "Listening to the song"),
        ] {
            let chosen = app.saved.discord_headline == headline;
            let symbol = if chosen { icon::CHECK } else { "" };
            let row = wide_row(ui, size, symbol, glyph(15.0), ACCENT, text);
            row.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, text));
            if row.clicked() {
                out.push(Action::DiscordHeadline(headline));
            }
        }
        let (row, _) = ui.allocate_exact_size(size, Sense::hover());
        if app.saved.discord_headline == Headline::Custom {
            let at = pos2(row.left() + 22.0, row.center().y);
            ui.painter().text(at, Align2::CENTER_CENTER, icon::CHECK, glyph(15.0), ACCENT);
        }
        let field = Rect::from_min_max(
            pos2(row.left() + 38.0, row.top() + 5.0),
            pos2(row.right() - 8.0, row.bottom() - 5.0),
        );
        ui.painter().rect_filled(field, 7.0, veil(0.07));
        let mut name = app.saved.discord_name.clone();
        let edit = egui::TextEdit::singleline(&mut name)
            .id(Id::new("discord-name"))
            .frame(false)
            .margin(Margin::ZERO)
            .font(medium(13.5))
            .text_color(TEXT)
            .vertical_align(Align::Center)
            .hint_text(RichText::new("Your own text").color(FAINT));
        let typed = ui.put(field.shrink2(vec2(10.0, 0.0)), edit);
        typed.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Your own text"));
        if typed.changed() || typed.gained_focus() {
            out.push(Action::DiscordName(name));
        }
    });
}

fn translation_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let height = 2.0 * CARD_PAD + 2.0 * SETTING_ROW;
    let card = section(ui, "Lyrics translation", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        let (row, _) = ui.allocate_exact_size(size, Sense::hover());
        let field_id = Id::new("deepl-key");
        let focused = ui.memory(|memory| memory.has_focus(field_id));
        let lit = ui
            .ctx()
            .animate_bool_with_time(field_id.with("lit"), focused || ui.rect_contains_pointer(row), HOVER_TIME);
        ui.painter().rect_filled(row, 7.0, veil(0.08 * lit));
        ui.painter().text(
            pos2(row.left() + 22.0, row.center().y),
            Align2::CENTER_CENTER,
            icon::KEY,
            glyph(17.0),
            MUTED,
        );
        let field = Rect::from_min_max(pos2(row.left() + 46.0, row.top()), pos2(row.right() - 12.0, row.bottom()));
        let mut key = app.translation_draft.clone();
        let edit = egui::TextEdit::singleline(&mut key)
            .id(field_id)
            .password(true)
            .frame(false)
            .margin(Margin::ZERO)
            .font(medium(13.5))
            .text_color(TEXT)
            .vertical_align(Align::Center)
            .hint_text(RichText::new("DeepL API key").color(FAINT));
        let typed = ui.put(field, edit);
        typed.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "DeepL API key"));
        if typed.changed() {
            out.push(Action::TranslationKeyTyped(key));
        }
        if typed.lost_focus() {
            out.push(Action::TranslationKeyKept);
        }
        let chosen = app.saved.translation_language.as_str();
        let name = format!("Translate to {}", translate::language_name(chosen));
        let picker = wide_row(ui, size, icon::TRANSLATE, glyph(17.0), MUTED, &name);
        ui.painter().text(
            pos2(picker.rect.right() - 22.0, picker.rect.center().y),
            Align2::CENTER_CENTER,
            icon::CARET_DOWN,
            glyph(14.0),
            FAINT,
        );
        egui::Popup::menu(&picker).gap(4.0).show(|ui| {
            ui.set_width(MENU_WIDTH);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (code, language) in translate::LANGUAGES {
                    let selected = code == chosen;
                    let symbol = if selected { icon::CHECK } else { "" };
                    let row = menu_row(ui, symbol, glyph(15.0), ACCENT, language);
                    row.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, language));
                    if row.clicked() && !selected {
                        out.push(Action::TranslationLanguage(code.to_owned()));
                    }
                }
            });
        });
    });
    let text = "Your own DeepL key. Lyrics go to DeepL only while Show translation is on in the lyrics panel.";
    let at = pos2(card.left() + 4.0, card.bottom() + SECTION_GAP / 2.0);
    label(ui, at, Align2::LEFT_CENTER, text, sans(12.0), FAINT, card.width());
}

fn notice_section(ui: &mut Ui, title: &str, symbol: &str, reason: &str) {
    let text_width = ui.available_width().min(SETTINGS_WIDTH) - 2.0 * CARD_PAD - 58.0;
    let galley = fit(ui, reason, medium(13.5), MUTED, text_width, 8);
    let row_height = SETTING_ROW.max(galley.size().y + 24.0);
    section(ui, title, 2.0 * CARD_PAD + row_height, |ui| {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::hover());
        let at = pos2(row.left() + 22.0, row.center().y);
        ui.painter().text(at, Align2::CENTER_CENTER, symbol, glyph(17.0), MUTED);
        let at = pos2(row.left() + 46.0, row.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, MUTED);
    });
}

fn hotkey_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    if let Some(reason) = hotkeys::unavailable() {
        notice_section(ui, "Global hotkeys", icon::KEYBOARD, reason);
        return;
    }
    let height = 2.0 * CARD_PAD + SETTING_ROW + hotkeys::listed().len() as f32 * HOTKEY_ROW;
    let card = section(ui, "Global hotkeys", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::KEYBOARD, "Enable global hotkeys", app.saved.hotkeys) {
            out.push(Action::GlobalHotkeys(!app.saved.hotkeys));
        }
        let on = ui.ctx().animate_bool_with_time(Id::new("hotkeys-on"), app.saved.hotkeys, 0.16);
        ui.multiply_opacity(egui::lerp(0.4..=1.0, on));
        for command in hotkeys::listed() {
            hotkey_row(ui, app, command, app.saved.hotkeys, out);
        }
    });
    let reset_at = pos2(card.right() - 10.0, card.top() - 15.0);
    if !hotkeys::through_portal()
        && app.saved.hotkey_combos != hotkeys::standard_combos()
        && text_button(ui, reset_at, Id::new("hotkeys-reset"), "Reset to defaults").clicked()
    {
        out.push(Action::ResetHotkeys);
    }
    let text = if hotkeys::through_portal() {
        "The keys are chosen in your desktop's system settings, under Shortcuts. Hotkeys keep working while Tubefast is minimized."
    } else {
        "Hotkeys keep working while Tubefast is minimized. Each one needs Ctrl, Alt or Shift."
    };
    let at = pos2(card.left() + 4.0, card.bottom() + SECTION_GAP / 2.0);
    label(ui, at, Align2::LEFT_CENTER, text, sans(12.0), FAINT, card.width());
}

fn audio_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let card = section(ui, "Audio", 2.0 * CARD_PAD + SETTING_ROW, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::WAVEFORM, "Even volume", app.saved.normalize_volume) {
            out.push(Action::EvenVolume(!app.saved.normalize_volume));
        }
    });
    let text = "Turns loud songs down so every song plays at a similar volume.";
    let at = pos2(card.left() + 4.0, card.bottom() + SECTION_GAP / 2.0);
    label(ui, at, Align2::LEFT_CENTER, text, sans(12.0), FAINT, card.width());
}

fn window_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let card = section(ui, "Window", 2.0 * CARD_PAD + 2.0 * SETTING_ROW, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::APP_WINDOW, "Minimize to tray on close", app.saved.hide_on_close) {
            out.push(Action::HideOnClose(!app.saved.hide_on_close));
        }
        if let Some(scale) = scale_row(ui, size, app.saved.ui_scale.unwrap_or(1.0), app.relative_fit()) {
            out.push(Action::UiScale(scale));
        }
    });
    let text = "Window scale is relative to your desktop's scaling.";
    let at = pos2(card.left() + 4.0, card.bottom() + SECTION_GAP / 2.0);
    label(ui, at, Align2::LEFT_CENTER, text, sans(12.0), FAINT, card.width());
}

fn scale_row(ui: &mut Ui, size: Vec2, chosen: f32, fit: f32) -> Option<f32> {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = rect.center().y;
    ui.painter().text(
        pos2(rect.left() + 22.0, middle),
        Align2::CENTER_CENTER,
        icon::TEXT_AA,
        glyph(17.0),
        MUTED,
    );
    let options: Vec<(String, f32)> = scale::RELATIVE.map(|value| (scale::label(value), value)).into();
    let each = 54.0;
    let row_width = each * options.len() as f32;
    let name_width = rect.right() - row_width - 70.0 - rect.left();
    label(
        ui,
        pos2(rect.left() + 46.0, middle),
        Align2::LEFT_CENTER,
        "Scale",
        medium(13.5),
        TEXT,
        name_width.max(0.0),
    );
    let right = rect.right() - 12.0;
    for (index, (text, value)) in options.iter().enumerate() {
        let segment =
            Rect::from_min_size(pos2(right - row_width + each * index as f32, middle - 14.0), vec2(each, 28.0)).shrink2(vec2(2.0, 0.0));
        let allowed = *value <= fit + 0.01;
        let lit = allowed && (chosen - value).abs() < 0.01;
        let response = ui.interact(
            segment,
            Id::new(("scale", index)),
            if allowed { Sense::click() } else { Sense::hover() },
        );
        let hover = hover_of(ui, &response);
        let fill = match (allowed, lit) {
            (false, _) => veil(0.03),
            (_, true) => ACCENT.lerp_to_gamma(Color32::WHITE, 0.12 * hover),
            (_, false) => veil(0.09 + 0.05 * hover),
        };
        ui.painter().rect_filled(segment, 8.0, fill);
        let ink = match (allowed, lit) {
            (false, _) => FAINT,
            (_, true) => ON_ACCENT,
            (_, false) => TEXT,
        };
        ui.painter().text(segment.center(), Align2::CENTER_CENTER, text, sans(12.5), ink);
        if allowed {
            response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, lit, text));
            if response.clicked() {
                return Some(*value);
            }
        } else {
            let reason = format!("{text}, not enough room on this screen");
            response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, false, false, &reason));
        }
    }
    None
}

fn updates_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    if !app.beta_supported {
        return;
    }
    let choice = if app.beta_choice() { SETTING_ROW } else { 0.0 };
    let card = section(ui, "Updates", 2.0 * CARD_PAD + SETTING_ROW + choice, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::FLASK, "Beta updates", app.saved.beta_updates) {
            out.push(Action::BetaUpdates(!app.saved.beta_updates));
        }
        if app.beta_choice() {
            let (row, _) = ui.allocate_exact_size(size, Sense::hover());
            let middle = row.center().y;
            let stay = text_button(ui, pos2(row.right() - 14.0, middle), Id::new("beta-stay"), "Stay on this build");
            let leave = text_button(ui, pos2(row.right() - 154.0, middle), Id::new("beta-leave"), "Go back to stable");
            if stay.clicked() {
                out.push(Action::StayOnBeta);
            }
            if leave.clicked() {
                out.push(Action::LeaveBeta);
            }
            let text = "This is a beta build. Stay on it, or go back now?";
            label(
                ui,
                pos2(row.left() + 46.0, middle),
                Align2::LEFT_CENTER,
                text,
                medium(13.5),
                MUTED,
                row.width() - 340.0,
            );
        }
    });
    let text = if app.beta_choice() {
        "Staying waits for the next stable release. Going back installs the latest stable now, after backing up your data.".to_owned()
    } else {
        format!("Also offers early builds of every change, which can be rough. You are on {VERSION}.")
    };
    let at = pos2(card.left() + 4.0, card.bottom() + SECTION_GAP / 2.0);
    label(ui, at, Align2::LEFT_CENTER, &text, sans(12.0), FAINT, card.width());
}

fn slider_row(ui: &mut Ui, size: Vec2, symbol: &str, text: &str, value: f32, enabled: bool) -> Option<f32> {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = rect.center().y;
    ui.painter()
        .text(pos2(rect.left() + 22.0, middle), Align2::CENTER_CENTER, symbol, glyph(17.0), MUTED);
    let track = Rect::from_center_size(pos2(rect.right() - 27.0 - SLIDER_WIDTH / 2.0, middle), vec2(SLIDER_WIDTH, 4.0));
    let name_width = track.left() - rect.left() - 100.0;
    label(
        ui,
        pos2(rect.left() + 46.0, middle),
        Align2::LEFT_CENTER,
        text,
        medium(13.5),
        TEXT,
        name_width,
    );
    let fraction = (value - OVERLAY_OPACITY_MIN) / (1.0 - OVERLAY_OPACITY_MIN);
    let reach = pos2(track.left() + track.width() * fraction, middle);
    ui.painter().rect_filled(track, 2.0, veil(0.16));
    ui.painter()
        .rect_filled(Rect::from_min_max(track.min, pos2(reach.x, track.bottom())), 2.0, ACCENT);
    ui.painter().circle_filled(reach, 7.0, TEXT);
    let percent = format!("{}%", (value * 100.0).round());
    label(
        ui,
        pos2(track.left() - 14.0, middle),
        Align2::RIGHT_CENTER,
        &percent,
        sans(12.5),
        MUTED,
        60.0,
    );
    if !enabled {
        return None;
    }
    let grab = ui.interact(track.expand2(vec2(10.0, 12.0)), Id::new(("slider", text)), Sense::click_and_drag());
    describe(&grab, text);
    let pointer = grab.interact_pointer_pos().filter(|_| grab.dragged() || grab.clicked())?;
    let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
    Some(egui::lerp(OVERLAY_OPACITY_MIN..=1.0, fraction))
}

fn overlay_unavailable() -> Option<&'static str> {
    let forced_x11 = std::env::var("WINIT_UNIX_BACKEND").is_ok_and(|backend| backend == "x11");
    let on_wayland = cfg!(all(unix, not(target_os = "macos"))) && std::env::var_os("WAYLAND_DISPLAY").is_some() && !forced_x11;
    (on_wayland && !hotkeys::layer_overlay())
        .then_some("This desktop does not let apps stay on top of other windows on Wayland, so the overlay is not available here")
}

fn overlay_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    if let Some(reason) = overlay_unavailable() {
        notice_section(ui, "Overlay", icon::PICTURE_IN_PICTURE, reason);
        return;
    }
    let height = 2.0 * CARD_PAD + 4.0 * SETTING_ROW;
    let card = section(ui, "Overlay", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::PICTURE_IN_PICTURE, "Enable overlay", app.saved.overlay) {
            out.push(Action::OverlayEnabled(!app.saved.overlay));
        }
        let on = ui.ctx().animate_bool_with_time(Id::new("overlay-on"), app.saved.overlay, 0.16);
        ui.multiply_opacity(egui::lerp(0.4..=1.0, on));
        if let Some(opacity) = slider_row(
            ui,
            size,
            icon::CIRCLE_HALF,
            "Opacity",
            usable_opacity(app.saved.overlay_opacity),
            app.saved.overlay,
        ) {
            out.push(Action::OverlayOpacity(opacity));
        }
        if switch_row(ui, size, icon::PLAY_CIRCLE, "Show playback controls", app.saved.overlay_controls) {
            out.push(Action::OverlayControls(!app.saved.overlay_controls));
        }
        if switch_row(ui, size, icon::LIST_BULLETS, "Show next up", app.saved.overlay_next_up) {
            out.push(Action::OverlayNextUp(!app.saved.overlay_next_up));
        }
    });
    let reset_at = pos2(card.right() - 10.0, card.top() - 15.0);
    if app.saved.overlay_position.is_some() && text_button(ui, reset_at, Id::new("overlay-reset"), "Reset position").clicked() {
        out.push(Action::OverlayResetPosition);
    }
    let text = "Opens with the Show / hide overlay hotkey, which needs global hotkeys on. Drag it to move it.";
    let at = pos2(card.left() + 4.0, card.bottom() + SECTION_GAP / 2.0);
    label(ui, at, Align2::LEFT_CENTER, text, sans(12.0), FAINT, card.width());
}

fn library_card(ui: &Ui, app: &App, item: &Item, cell: Rect, id: Id, out: &mut Vec<Action>) {
    let art = Rect::from_min_size(cell.min, Vec2::splat(cell.width()));
    let radius = if item.is_artist { art.width() / 2.0 } else { ART_RADIUS };
    let pinned = app.saved.sidebar.shows_in_sidebar(&item.browse_id);
    let pin_rect = Rect::from_center_size(pos2(art.right() - 22.0, art.top() + 22.0), Vec2::splat(32.0));
    let response = ui.interact(cell, id, Sense::click());
    let pin_hover = ui.rect_contains_pointer(pin_rect);
    let hover = ui.ctx().animate_bool_with_time(
        id,
        response.hovered() || response.has_focus() || response.context_menu_opened() || pin_hover,
        0.14,
    );

    if !item.is_artist {
        sleeved_record(ui, art, RECORD_PEEK * hover);
    }
    artwork(ui, &app.art, &item.thumb, art, radius);
    if hover > 0.0 {
        ui.painter().rect_filled(art, radius, shade(0.24 * hover));
    }
    if response.has_focus() {
        ui.painter().rect_stroke(art, radius, Stroke::new(1.5, TEXT), StrokeKind::Inside);
    }

    let badge_alpha = if pinned { 1.0 } else { hover };
    let mut pin_clicked = false;
    if badge_alpha > 0.01 {
        let pin_resp = ui.interact(pin_rect, id.with("pin"), Sense::click());
        let p_hover = hover_of(ui, &pin_resp);
        let bg = if pinned {
            ACCENT.lerp_to_gamma(Color32::WHITE, 0.12 * p_hover)
        } else {
            shade(0.68).lerp_to_gamma(FLOATING, 0.25 * p_hover)
        };
        ui.painter().circle_filled(pin_rect.center(), 15.0, bg.gamma_multiply(badge_alpha));
        let (font, ink, hint) = if pinned {
            (solid(14.0), ON_ACCENT, "Remove from sidebar")
        } else {
            (glyph(14.0), TEXT, "Add to sidebar")
        };
        ui.painter().text(
            pin_rect.center(),
            Align2::CENTER_CENTER,
            icon::PUSH_PIN,
            font,
            ink.gamma_multiply(badge_alpha),
        );
        describe(&pin_resp, hint);
        if pin_resp.on_hover_text(hint).clicked() {
            pin_clicked = true;
            out.push(Action::ToggleSidebarPin(item.clone()));
        }
    }

    label(
        ui,
        pos2(cell.left(), art.bottom() + 20.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        TEXT,
        cell.width(),
    );
    let kind_text = if item.is_artist {
        "Artist"
    } else if item.subtitle.is_empty() {
        ItemKind::of(item).label()
    } else {
        item.subtitle.as_str()
    };
    let tags = app.saved.sidebar.tags_of(&item.browse_id);
    let sub_line = if tags.is_empty() {
        kind_text.to_owned()
    } else {
        let joined: Vec<String> = tags.iter().take(2).map(|tag| format!("#{tag}")).collect();
        format!("{kind_text} · {}", joined.join(" "))
    };
    label(
        ui,
        pos2(cell.left(), art.bottom() + 40.0),
        Align2::LEFT_CENTER,
        &sub_line,
        sans(12.5),
        MUTED,
        cell.width(),
    );
    describe(&response, &item.title);
    if response.clicked() && !pin_clicked {
        out.push(Action::Go(Route::Browse(item.browse_id.clone())));
    }
    response.context_menu(|ui| sidebar_item_menu(ui, app, item, None, out));
}

fn library_row(ui: &mut Ui, app: &App, item: &Item, id: Id, out: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let pin_slot = Rect::from_center_size(pos2(rect.right() - 22.0, rect.center().y), Vec2::splat(32.0));
    let tag_slot = Rect::from_center_size(pos2(rect.right() - 58.0, rect.center().y), Vec2::splat(32.0));
    let buttons_hot = ui.rect_contains_pointer(pin_slot) || ui.rect_contains_pointer(tag_slot);
    let hover = ui.ctx().animate_bool_with_time(
        id,
        response.hovered() || response.has_focus() || response.context_menu_opened() || buttons_hot,
        HOVER_TIME,
    );
    ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.055 * hover));
    let art = Rect::from_min_size(pos2(rect.left() + 10.0, rect.center().y - 20.0), Vec2::splat(40.0));
    artwork(ui, &app.art, &item.thumb, art, if item.is_artist { 20.0 } else { 5.0 });

    let mut right_bound = tag_slot.left() - 10.0;
    let tags = app.saved.sidebar.tags_of(&item.browse_id);
    for tag in tags.iter().rev().take(3) {
        let text = format!("#{tag}");
        let galley = fit(ui, &text, sans(11.5), MUTED, 100.0, 1);
        let pill_w = galley.size().x + 14.0;
        if right_bound - pill_w < art.right() + 180.0 {
            break;
        }
        let pill_rect = Rect::from_min_size(pos2(right_bound - pill_w, rect.center().y - 11.0), vec2(pill_w, 22.0));
        ui.painter().rect_filled(pill_rect, 11.0, veil(0.07));
        centered_galley(ui, pill_rect, galley, MUTED);
        right_bound = pill_rect.left() - 6.0;
    }
    if let Some(folder_id) = app.saved.sidebar.folder_of(&item.browse_id)
        && let Some(folder) = app.saved.sidebar.folder(folder_id)
    {
        let tint = folder_color(folder.color);
        let galley = fit(ui, &folder.name, medium(11.5), tint, 110.0, 1);
        let pill_w = galley.size().x + 26.0;
        if right_bound - pill_w >= art.right() + 140.0 {
            let pill_rect = Rect::from_min_size(pos2(right_bound - pill_w, rect.center().y - 11.0), vec2(pill_w, 22.0));
            ui.painter().rect_filled(pill_rect, 11.0, tint.gamma_multiply(0.14));
            ui.painter().text(
                pos2(pill_rect.left() + 11.0, pill_rect.center().y),
                Align2::CENTER_CENTER,
                icon::FOLDER_SIMPLE,
                solid(11.0),
                tint,
            );
            ui.painter().galley(
                pos2(pill_rect.left() + 20.0, pill_rect.center().y - galley.size().y / 2.0),
                galley,
                tint,
            );
            right_bound = pill_rect.left() - 8.0;
        }
    }

    let left = art.right() + 14.0;
    let width = (right_bound - left).max(60.0);
    label(
        ui,
        pos2(left, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        TEXT,
        width,
    );
    let kind = ItemKind::of(item).label();
    let sub = if item.subtitle.is_empty() || item.subtitle.eq_ignore_ascii_case(kind) {
        kind.to_owned()
    } else {
        format!("{kind} · {}", item.subtitle)
    };
    label(
        ui,
        pos2(left, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        &sub,
        sans(12.5),
        MUTED,
        width,
    );

    let mut action_clicked = false;
    if hover > 0.05 || !tags.is_empty() {
        let tag_alpha = if tags.is_empty() { hover } else { 0.65 + 0.35 * hover };
        let tag_tone = if tags.is_empty() { MUTED } else { TEXT }.gamma_multiply(tag_alpha);
        if icon_button(ui, tag_slot, id.with("tag"), icon::TAG, glyph(15.0), tag_tone, "Edit tags").clicked() {
            action_clicked = true;
            out.push(Action::OpenTagEditor(item.clone()));
        }
    }
    let pinned = app.saved.sidebar.shows_in_sidebar(&item.browse_id);
    if pinned || hover > 0.05 {
        let (font, tone, hint) = if pinned {
            (solid(16.0), ACCENT, "Remove from sidebar")
        } else {
            (glyph(16.0), MUTED.gamma_multiply(hover), "Add to sidebar")
        };
        if icon_button(ui, pin_slot, id.with("pin"), icon::PUSH_PIN, font, tone, hint).clicked() {
            action_clicked = true;
            out.push(Action::ToggleSidebarPin(item.clone()));
        }
    }

    describe(&response, &item.title);
    if response.clicked() && !action_clicked {
        out.push(Action::Go(Route::Browse(item.browse_id.clone())));
    }
    response.context_menu(|ui| sidebar_item_menu(ui, app, item, None, out));
}

fn library_items_view(ui: &mut Ui, app: &App, items: &[&Item], salt: &str, out: &mut Vec<Action>) {
    match app.saved.sidebar.library_view {
        LibraryView::Grid => {
            let (cols, card_w) = columns(ui.available_width(), CARD_MIN, CARD_GAP);
            grid(
                ui,
                items.len(),
                cols,
                vec2(card_w, card_w + CARD_TEXT),
                vec2(CARD_GAP, 26.0),
                |ui, index, cell| {
                    library_card(
                        ui,
                        app,
                        items[index],
                        cell,
                        Id::new(("lib-card", salt, index, &items[index].browse_id)),
                        out,
                    );
                },
            );
        }
        LibraryView::List => {
            for (index, item) in items.iter().copied().enumerate() {
                library_row(ui, app, item, Id::new(("lib-row", salt, index, &item.browse_id)), out);
            }
        }
    }
}

fn library_section_header(ui: &mut Ui, title: &str, count: usize, action_text: Option<&str>, id: Id) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let title_galley = fit(ui, title, display(28.0), TEXT, row.width() - 120.0, 1);
    let title_width = title_galley.size().x;
    ui.painter()
        .galley(pos2(row.left(), row.center().y - title_galley.size().y / 2.0), title_galley, TEXT);
    label(
        ui,
        pos2(row.left() + title_width + 10.0, row.center().y + 1.0),
        Align2::LEFT_CENTER,
        &count.to_string(),
        sans(14.0),
        FAINT,
        48.0,
    );
    action_text.is_some_and(|text| text_button(ui, row.right_center(), id, text).clicked())
}

fn quick_tile(ui: &Ui, rect: Rect, id: Id, symbol: &str, tint: Color32, title: &str, subtitle: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(rect, 10.0, veil(0.05 + 0.04 * hover));
    ui.painter()
        .rect_stroke(rect, 10.0, Stroke::new(1.0, veil(0.06 + 0.06 * hover)), StrokeKind::Inside);
    let badge = Rect::from_min_size(pos2(rect.left() + 12.0, rect.center().y - 20.0), Vec2::splat(40.0));
    ui.painter().rect_filled(badge, 8.0, tint.gamma_multiply(0.16));
    ui.painter().text(badge.center(), Align2::CENTER_CENTER, symbol, solid(19.0), tint);
    let (left, width) = (badge.right() + 12.0, (rect.right() - badge.right() - 22.0).max(40.0));
    label(
        ui,
        pos2(left, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        medium(14.0),
        TEXT,
        width,
    );
    label(
        ui,
        pos2(left, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        subtitle,
        sans(12.5),
        MUTED,
        width,
    );
    describe(&response, title);
    response
}

fn library_page(app: &mut App, ui: &mut Ui, out: &mut Vec<Action>) {
    let catalog = app.catalog();
    let filter = app.library_filter.clone();
    let active_tag = app.library_tag.clone();
    let mut playlists: Vec<&Item> = Vec::new();
    let mut albums: Vec<&Item> = Vec::new();
    let mut artists: Vec<&Item> = Vec::new();
    for item in catalog.iter() {
        if !app.saved.sidebar.matches_item(item, &filter, None, active_tag.as_deref()) {
            continue;
        }
        match ItemKind::of(item) {
            ItemKind::Playlist => playlists.push(item),
            ItemKind::Album => albums.push(item),
            ItemKind::Artist => artists.push(item),
        }
    }
    app.saved.sidebar.sort_items(&mut playlists);
    app.saved.sidebar.sort_items(&mut albums);
    app.saved.sidebar.sort_items(&mut artists);

    let total_playlists = catalog.iter().filter(|item| ItemKind::of(item) == ItemKind::Playlist).count();
    let total_albums = catalog.iter().filter(|item| ItemKind::of(item) == ItemKind::Album).count();
    let total_artists = catalog.iter().filter(|item| ItemKind::of(item) == ItemKind::Artist).count();

    ui.add_space(6.0);
    let stats = format!(
        "{total_playlists} playlists · {total_albums} albums · {total_artists} artists · {} liked",
        app.saved.liked.len()
    );
    let title_galley = fit(ui, "Library", display(56.0), TEXT, 240.0, 1);
    let stats_galley = fit(ui, &stats, sans(13.5), MUTED, (ui.available_width() - 320.0).max(120.0), 1);
    let head_height = title_galley.size().y + HEADING_GAP + stats_galley.size().y;
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), head_height), Sense::hover());
    let stats_top = head.top() + title_galley.size().y + HEADING_GAP;
    ui.painter().galley(head.left_top(), title_galley, TEXT);
    ui.painter().galley(pos2(head.left(), stats_top), stats_galley, MUTED);

    let mut right = head.right();
    let toggle_rect = Rect::from_min_size(pos2(right - 72.0, head.center().y - 18.0), vec2(72.0, 36.0));
    ui.painter().rect_filled(toggle_rect, 18.0, veil(0.06));
    let views = [
        (LibraryView::Grid, icon::SQUARES_FOUR, "Grid view", toggle_rect.left() + 18.0),
        (LibraryView::List, icon::LIST_BULLETS, "List view", toggle_rect.right() - 18.0),
    ];
    for (view, symbol, hint, cx_pos) in views {
        let active = app.saved.sidebar.library_view == view;
        let slot = Rect::from_center_size(pos2(cx_pos, toggle_rect.center().y), Vec2::splat(30.0));
        if active {
            ui.painter().circle_filled(slot.center(), 14.0, veil(0.14));
        }
        let tone = if active { TEXT } else { MUTED };
        if icon_button(ui, slot, Id::new(("lib-view", hint)), symbol, glyph(16.0), tone, hint).clicked() {
            out.push(Action::LibraryView(view));
        }
    }
    right = toggle_rect.left() - 10.0;

    let sort_label = app.saved.sidebar.library_sort.label();
    let sort_galley = fit(ui, sort_label, medium(13.0), TEXT, 140.0, 1);
    let sort_w = sort_galley.size().x + 42.0;
    let sort_rect = Rect::from_min_size(pos2(right - sort_w, head.center().y - 18.0), vec2(sort_w, 36.0));
    let sort_btn = ui.interact(sort_rect, Id::new("lib-sort"), Sense::click());
    let sort_hover = hover_of(ui, &sort_btn);
    ui.painter().rect_filled(sort_rect, 18.0, veil(0.06 + 0.05 * sort_hover));
    ui.painter().text(
        pos2(sort_rect.left() + 18.0, sort_rect.center().y),
        Align2::CENTER_CENTER,
        icon::ARROWS_DOWN_UP,
        glyph(14.0),
        MUTED.lerp_to_gamma(TEXT, sort_hover),
    );
    ui.painter().galley(
        pos2(sort_rect.left() + 30.0, sort_rect.center().y - sort_galley.size().y / 2.0),
        sort_galley,
        TEXT,
    );
    describe(&sort_btn, "Sort library");
    egui::Popup::menu(&sort_btn).gap(4.0).align(egui::RectAlign::BOTTOM_END).show(|ui| {
        ui.set_width(MENU_WIDTH);
        for option in LibrarySort::EVERY {
            let active = app.saved.sidebar.library_sort == option;
            if menu_row(ui, if active { icon::CHECK } else { "" }, glyph(15.0), ACCENT, option.label()).clicked() {
                out.push(Action::LibrarySort(option));
                ui.close();
            }
        }
    });
    right = sort_rect.left() - 10.0;

    let folder_galley = fit(ui, "New folder", medium(13.0), TEXT, 110.0, 1);
    let folder_w = folder_galley.size().x + 42.0;
    let folder_rect = Rect::from_min_size(pos2(right - folder_w, head.center().y - 18.0), vec2(folder_w, 36.0));
    let folder_btn = ui.interact(folder_rect, Id::new("lib-new-folder"), Sense::click());
    let folder_hover = hover_of(ui, &folder_btn);
    ui.painter().rect_filled(folder_rect, 18.0, veil(0.08 + 0.05 * folder_hover));
    ui.painter().text(
        pos2(folder_rect.left() + 18.0, folder_rect.center().y),
        Align2::CENTER_CENTER,
        icon::FOLDER_SIMPLE_PLUS,
        glyph(15.0),
        ACCENT,
    );
    ui.painter().galley(
        pos2(folder_rect.left() + 30.0, folder_rect.center().y - folder_galley.size().y / 2.0),
        folder_galley,
        TEXT,
    );
    describe(&folder_btn, "New folder");
    if folder_btn.clicked() {
        out.push(Action::OpenFolderEditor(None));
    }

    ui.add_space(16.0);
    let (tabs_row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let mut tx = tabs_row.left() - LIBRARY_TAB_PADDING;
    let captions: Vec<(LibraryTab, String)> = LibraryTab::EVERY
        .into_iter()
        .map(|kind| {
            let badge = match kind {
                LibraryTab::All => None,
                LibraryTab::Playlists => Some(total_playlists),
                LibraryTab::Albums => Some(total_albums),
                LibraryTab::Artists => Some(total_artists),
                LibraryTab::Liked => Some(app.saved.liked.len()),
                LibraryTab::Folders => Some(app.saved.sidebar.folders.len()),
            };
            let caption = match badge {
                Some(n) if n > 0 => format!("{}  {n}", kind.label()),
                _ => kind.label().to_owned(),
            };
            (kind, caption)
        })
        .collect();
    let galleys: Vec<_> = captions
        .iter()
        .map(|(_, caption)| fit(ui, caption, medium(13.5), TEXT, 170.0, 1))
        .collect();
    let tabs_width: f32 = galleys.iter().map(|galley| galley.size().x + 2.0 * LIBRARY_TAB_PADDING + 6.0).sum();
    let wanted_filter_w = 210.0_f32.min((tabs_row.width() * 0.28).max(140.0));
    let filter_beside = tabs_row.width() - tabs_width - 14.0 >= wanted_filter_w.min(160.0);
    let field = if filter_beside {
        let filter_w = wanted_filter_w.min(tabs_row.width() - tabs_width - 14.0);
        Rect::from_min_size(pos2(tabs_row.right() - filter_w, tabs_row.center().y - 17.0), vec2(filter_w, 34.0))
    } else {
        ui.add_space(8.0);
        let (filter_row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        Rect::from_min_size(
            pos2(filter_row.left(), filter_row.center().y - 17.0),
            vec2(260.0_f32.min(filter_row.width()), 34.0),
        )
    };
    for ((kind, caption), galley) in captions.iter().zip(galleys) {
        let kind = *kind;
        let active = app.library_tab == kind;
        let pill_w = galley.size().x + 2.0 * LIBRARY_TAB_PADDING;
        let rect = Rect::from_min_size(pos2(tx, tabs_row.center().y - 16.0), vec2(pill_w, 32.0));
        let response = ui.interact(rect, Id::new(("lib-tab", kind)), Sense::click());
        let hover = hover_of(ui, &response);
        let fill = if active { ACCENT.gamma_multiply(0.18) } else { veil(0.06 * hover) };
        let ink = if active { ACCENT } else { MUTED.lerp_to_gamma(TEXT, hover) };
        ui.painter().rect_filled(rect, 16.0, fill);
        centered_galley(ui, rect, galley, ink);
        describe(&response, caption);
        if response.clicked() {
            out.push(Action::LibraryTab(kind));
        }
        tx += pill_w + 6.0;
    }

    let bg = ui.painter().add(Shape::Noop);
    ui.painter().text(
        pos2(field.left() + 16.0, field.center().y),
        Align2::CENTER_CENTER,
        icon::MAGNIFYING_GLASS,
        glyph(14.0),
        FAINT,
    );
    let input = Rect::from_min_max(pos2(field.left() + 32.0, field.top()), pos2(field.right() - 28.0, field.bottom()));
    let filter_resp = ui
        .scope_builder(
            UiBuilder::new().max_rect(input).layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.library_filter)
                        .id(Id::new("library-filter"))
                        .frame(false)
                        .margin(Margin::ZERO)
                        .desired_width(input.width())
                        .font(sans(13.5))
                        .text_color(TEXT)
                        .hint_text(RichText::new("Filter library...").color(FAINT)),
                )
            },
        )
        .inner;
    let focus = ui
        .ctx()
        .animate_bool_with_time(Id::new("library-filter-focus"), filter_resp.has_focus(), 0.12);
    ui.painter().set(
        bg,
        RectShape::new(
            field,
            17.0,
            veil(0.06 + 0.02 * focus),
            Stroke::new(1.0, veil(0.08 + 0.32 * focus)),
            StrokeKind::Inside,
        ),
    );
    if !app.library_filter.is_empty() {
        let clear = Rect::from_center_size(pos2(field.right() - 14.0, field.center().y), Vec2::splat(24.0));
        if icon_button(
            ui,
            clear,
            Id::new("library-filter-clear"),
            icon::X,
            glyph(12.0),
            MUTED,
            "Clear filter",
        )
        .clicked()
        {
            app.library_filter.clear();
        }
    }

    let all_tags = app.saved.sidebar.all_tags();
    if !all_tags.is_empty() && app.library_tab != LibraryTab::Liked {
        ui.add_space(10.0);
        let mut chips: Vec<(String, bool, Action, String)> = vec![(
            "All tags".to_owned(),
            app.library_tag.is_none(),
            Action::LibraryTag(None),
            "all".to_owned(),
        )];
        for tag in &all_tags {
            let selected = app.library_tag.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(tag));
            let next = if selected { None } else { Some(tag.clone()) };
            chips.push((format!("#{tag}"), selected, Action::LibraryTag(next), tag.clone()));
        }
        let galleys: Vec<_> = chips.iter().map(|(text, ..)| fit(ui, text, medium(12.0), TEXT, 140.0, 1)).collect();
        let bar_width = ui.available_width();
        let (mut x, mut line) = (0.0_f32, 0_usize);
        let mut places = Vec::with_capacity(chips.len());
        for galley in &galleys {
            let w = galley.size().x + 20.0;
            if x > 0.0 && x + w > bar_width {
                x = 0.0;
                line += 1;
            }
            places.push((x, line, w));
            x += w + 6.0;
        }
        let (tag_bar, _) = ui.allocate_exact_size(vec2(bar_width, 30.0 * (line + 1) as f32 - 2.0), Sense::hover());
        for (((text, selected, action, key), galley), (x, line, w)) in chips.into_iter().zip(galleys).zip(places) {
            let rect = Rect::from_min_size(pos2(tag_bar.left() + x, tag_bar.top() + 30.0 * line as f32 + 2.0), vec2(w, 24.0));
            let resp = ui.interact(rect, Id::new(("lib-tag-chip", key)), Sense::click());
            let hover = hover_of(ui, &resp);
            let fill = if selected {
                ACCENT.gamma_multiply(0.2)
            } else {
                veil(0.05 + 0.04 * hover)
            };
            let ink = if selected { ACCENT } else { MUTED.lerp_to_gamma(TEXT, hover) };
            ui.painter().rect_filled(rect, 12.0, fill);
            centered_galley(ui, rect, galley, ink);
            describe(&resp, &text);
            if resp.clicked() {
                out.push(action);
            }
        }
    }

    ui.add_space(16.0);
    match app.library_tab {
        LibraryTab::All => {
            let shortcut_count = 2 + app.saved.sidebar.folders.len();
            let (cols, tile_w) = columns(ui.available_width(), 220.0, 14.0);
            grid(ui, shortcut_count, cols, vec2(tile_w, 64.0), vec2(14.0, 12.0), |ui, index, cell| {
                if index == 0 {
                    let sub = format!("{} songs", app.saved.liked.len());
                    if quick_tile(ui, cell, Id::new("lib-quick-liked"), icon::HEART, ACCENT, "Liked songs", &sub).clicked() {
                        out.push(Action::Go(Route::Liked));
                    }
                } else if index == 1 {
                    let sub = format!("{} tracks", app.saved.recent.len());
                    if quick_tile(
                        ui,
                        cell,
                        Id::new("lib-quick-recent"),
                        icon::CLOCK_COUNTER_CLOCKWISE,
                        MUTED,
                        "Recently played",
                        &sub,
                    )
                    .clicked()
                    {
                        out.push(Action::Go(Route::Recent));
                    }
                } else if let Some(folder) = app.saved.sidebar.folders.get(index - 2) {
                    let sub = if folder.items.len() == 1 {
                        "1 item".to_owned()
                    } else {
                        format!("{} items", folder.items.len())
                    };
                    let resp = quick_tile(
                        ui,
                        cell,
                        Id::new(("lib-quick-folder", &folder.id)),
                        icon::FOLDER_SIMPLE,
                        folder_color(folder.color),
                        &folder.name,
                        &sub,
                    );
                    if resp.clicked() {
                        out.push(Action::LibraryFolder(Some(folder.id.clone())));
                    }
                    resp.context_menu(|ui| folder_menu(ui, folder, None, out));
                }
            });

            if playlists.is_empty() && albums.is_empty() && artists.is_empty() {
                ui.add_space(32.0);
                if filter.trim().is_empty() && active_tag.is_none() {
                    let hint = if app.saved.account.is_some() {
                        "Bookmark any playlist, album, or artist to save it here, then pin your favorites to the sidebar."
                    } else {
                        "Sign in to sync your YouTube Music library, or bookmark albums, playlists, and artists locally."
                    };
                    message(ui, icon::BOOKS, "No saved collections yet", hint);
                } else {
                    message(
                        ui,
                        icon::MAGNIFYING_GLASS,
                        "Nothing matches this filter",
                        "Try another keyword or clear active tags.",
                    );
                }
                return;
            }

            let sections = [
                ("Playlists", &playlists, LibraryTab::Playlists, "playlists"),
                ("Albums", &albums, LibraryTab::Albums, "albums"),
                ("Artists", &artists, LibraryTab::Artists, "artists"),
            ];
            for (title, items, target_tab, salt) in sections {
                if items.is_empty() {
                    continue;
                }
                ui.add_space(28.0);
                let show_more = (items.len() > 12).then_some("See all");
                if library_section_header(ui, title, items.len(), show_more, Id::new(("lib-more", salt))) {
                    out.push(Action::LibraryTab(target_tab));
                }
                ui.add_space(10.0);
                let preview = &items[..items.len().min(12)];
                library_items_view(ui, app, preview, salt, out);
            }
        }
        LibraryTab::Playlists => {
            if playlists.is_empty() {
                message(
                    ui,
                    icon::PLAYLIST,
                    "No playlists here",
                    "Save playlists or adjust your filters to see them.",
                );
            } else {
                library_items_view(ui, app, &playlists, "tab-playlists", out);
            }
        }
        LibraryTab::Albums => {
            if albums.is_empty() {
                message(
                    ui,
                    icon::VINYL_RECORD,
                    "No albums here",
                    "Save albums or adjust your filters to see them.",
                );
            } else {
                library_items_view(ui, app, &albums, "tab-albums", out);
            }
        }
        LibraryTab::Artists => {
            if artists.is_empty() {
                message(
                    ui,
                    icon::MICROPHONE_STAGE,
                    "No artists here",
                    "Save artists or adjust your filters to see them.",
                );
            } else {
                library_items_view(ui, app, &artists, "tab-artists", out);
            }
        }
        LibraryTab::Liked => {
            let q = filter.trim().to_ascii_lowercase();
            let songs: Vec<Item> = app
                .saved
                .liked
                .iter()
                .filter(|song| {
                    q.is_empty() || song.title.to_ascii_lowercase().contains(&q) || song.subtitle.to_ascii_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            if songs.is_empty() {
                let (title, hint) = if app.saved.liked.is_empty() {
                    ("No liked songs yet", "Tap the heart on any track to keep it here.")
                } else {
                    ("No matching liked songs", "Try another search word.")
                };
                message(ui, icon::HEART, title, hint);
            } else {
                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                if pill(ui, bar.min, Id::new("lib-liked-play"), icon::PLAY, "Play", true).clicked() {
                    out.push(Action::Play(songs.clone(), 0));
                }
                label(
                    ui,
                    pos2(bar.left() + 124.0, bar.center().y),
                    Align2::LEFT_CENTER,
                    &format!("{} songs", songs.len()),
                    sans(13.5),
                    MUTED,
                    160.0,
                );
                ui.add_space(12.0);
                let mut cx = Cx {
                    art: &app.art,
                    covers: &app.saved.covers,
                    playing: app.now_playing().map_or("", |item| item.video_id.as_str()),
                    paused: app.player.paused(),
                    liked: &app.saved.liked,
                    single: false,
                    loading_sections: Vec::new(),
                    out,
                };
                for index in 0..songs.len() {
                    track_row(ui, &mut cx, &songs, index, None);
                }
            }
        }
        LibraryTab::Folders => {
            if let Some(folder_id) = app.library_folder.clone()
                && let Some(folder) = app.saved.sidebar.folder(&folder_id).cloned()
            {
                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                let back_rect = Rect::from_min_size(pos2(bar.left(), bar.center().y - 16.0), vec2(118.0, 32.0));
                let back = ui.interact(back_rect, Id::new("folder-back"), Sense::click());
                let back_hover = hover_of(ui, &back);
                ui.painter().rect_filled(back_rect, 16.0, veil(0.06 * back_hover));
                ui.painter().text(
                    pos2(back_rect.left() + 14.0, back_rect.center().y),
                    Align2::CENTER_CENTER,
                    icon::CARET_LEFT,
                    glyph(14.0),
                    MUTED.lerp_to_gamma(TEXT, back_hover),
                );
                label(
                    ui,
                    pos2(back_rect.left() + 26.0, back_rect.center().y),
                    Align2::LEFT_CENTER,
                    "All folders",
                    medium(13.0),
                    MUTED.lerp_to_gamma(TEXT, back_hover),
                    88.0,
                );
                describe(&back, "All folders");
                if back.clicked() {
                    out.push(Action::LibraryFolder(None));
                }

                ui.add_space(8.0);
                let (fhead, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
                let tint = folder_color(folder.color);
                let badge = Rect::from_min_size(pos2(fhead.left(), fhead.center().y - 24.0), Vec2::splat(48.0));
                ui.painter().rect_filled(badge, 10.0, tint.gamma_multiply(0.16));
                ui.painter()
                    .text(badge.center(), Align2::CENTER_CENTER, icon::FOLDER_OPEN, solid(24.0), tint);
                label(
                    ui,
                    pos2(badge.right() + 16.0, fhead.center().y - 9.0),
                    Align2::LEFT_CENTER,
                    &folder.name,
                    bold(22.0),
                    TEXT,
                    (fhead.width() - 320.0).max(120.0),
                );
                label(
                    ui,
                    pos2(badge.right() + 16.0, fhead.center().y + 12.0),
                    Align2::LEFT_CENTER,
                    &format!("{} items in this folder", folder.items.len()),
                    sans(13.0),
                    MUTED,
                    240.0,
                );

                let del_slot = Rect::from_center_size(pos2(fhead.right() - 18.0, fhead.center().y), Vec2::splat(34.0));
                if icon_button(
                    ui,
                    del_slot,
                    Id::new("folder-del"),
                    icon::TRASH,
                    glyph(16.0),
                    MUTED,
                    "Delete folder",
                )
                .clicked()
                {
                    out.push(Action::DeleteFolder(folder.id.clone()));
                }
                let edit_slot = Rect::from_center_size(pos2(del_slot.left() - 22.0, fhead.center().y), Vec2::splat(34.0));
                if icon_button(
                    ui,
                    edit_slot,
                    Id::new("folder-edit"),
                    icon::PENCIL_SIMPLE,
                    glyph(16.0),
                    MUTED,
                    "Rename / color",
                )
                .clicked()
                {
                    out.push(Action::OpenFolderEditor(Some(folder.id.clone())));
                }
                let add_rect = Rect::from_min_size(pos2(edit_slot.left() - 122.0, fhead.center().y - 17.0), vec2(110.0, 34.0));
                let add_btn = ui.interact(add_rect, Id::new("folder-add-item"), Sense::click());
                let add_hover = hover_of(ui, &add_btn);
                ui.painter()
                    .rect_filled(add_rect, 17.0, ACCENT.gamma_multiply(0.16 + 0.08 * add_hover));
                ui.painter().text(
                    pos2(add_rect.left() + 18.0, add_rect.center().y),
                    Align2::CENTER_CENTER,
                    icon::PLUS,
                    glyph(14.0),
                    ACCENT,
                );
                label(
                    ui,
                    pos2(add_rect.left() + 30.0, add_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Add item",
                    medium(13.0),
                    ACCENT,
                    72.0,
                );
                describe(&add_btn, "Add item to folder");
                egui::Popup::menu(&add_btn).gap(4.0).align(egui::RectAlign::BOTTOM_END).show(|ui| {
                    ui.set_width(MENU_WIDTH);
                    let available: Vec<&Item> = catalog
                        .iter()
                        .filter(|item| !folder.items.iter().any(|id| id == &item.browse_id))
                        .collect();
                    if available.is_empty() {
                        Frame::new().inner_margin(Margin::same(10)).show(ui, |ui| {
                            paragraph(ui, "Every library item is already in this folder.", sans(12.5), FAINT, 2);
                        });
                        return;
                    }
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for candidate in available {
                            let symbol = match ItemKind::of(candidate) {
                                ItemKind::Playlist => icon::PLAYLIST,
                                ItemKind::Album => icon::VINYL_RECORD,
                                ItemKind::Artist => icon::MICROPHONE_STAGE,
                            };
                            if menu_row(ui, symbol, glyph(15.0), MUTED, &candidate.title).clicked() {
                                out.push(Action::AddToFolder(folder.id.clone(), candidate.clone()));
                                ui.close();
                            }
                        }
                    });
                });

                ui.add_space(18.0);
                let mut folder_items: Vec<&Item> = folder
                    .items
                    .iter()
                    .filter_map(|id| app.saved.sidebar.resolve(id, &catalog))
                    .filter(|item| app.saved.sidebar.matches_item(item, &filter, None, active_tag.as_deref()))
                    .collect();
                app.saved.sidebar.sort_items(&mut folder_items);
                if folder_items.is_empty() {
                    message(
                        ui,
                        icon::FOLDER_SIMPLE,
                        "This folder is empty",
                        "Drag items onto it in the sidebar or click Add item above.",
                    );
                } else {
                    library_items_view(ui, app, &folder_items, &folder.id, out);
                }
                return;
            }

            if app.saved.sidebar.folders.is_empty() {
                message(
                    ui,
                    icon::FOLDER_SIMPLE_PLUS,
                    "No folders yet",
                    "Group playlists, albums, and artists into folders to keep your sidebar organized.",
                );
            } else {
                let folders = app.saved.sidebar.folders.clone();
                let (cols, tile_w) = columns(ui.available_width(), 240.0, 16.0);
                grid(
                    ui,
                    folders.len() + 1,
                    cols,
                    vec2(tile_w, 76.0),
                    vec2(16.0, 14.0),
                    |ui, index, cell| {
                        if let Some(folder) = folders.get(index) {
                            let sub = if folder.items.len() == 1 {
                                "1 item".to_owned()
                            } else {
                                format!("{} items", folder.items.len())
                            };
                            let resp = quick_tile(
                                ui,
                                cell,
                                Id::new(("lib-folder-card", &folder.id)),
                                icon::FOLDER_SIMPLE,
                                folder_color(folder.color),
                                &folder.name,
                                &sub,
                            );
                            if resp.clicked() {
                                out.push(Action::LibraryFolder(Some(folder.id.clone())));
                            }
                            resp.context_menu(|ui| folder_menu(ui, folder, None, out));
                        } else if quick_tile(
                            ui,
                            cell,
                            Id::new("lib-folder-create-tile"),
                            icon::FOLDER_SIMPLE_PLUS,
                            ACCENT,
                            "New folder",
                            "Create a sidebar group",
                        )
                        .clicked()
                        {
                            out.push(Action::OpenFolderEditor(None));
                        }
                    },
                );
            }
        }
    }
}

fn folder_dialog(app: &mut App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(editor) = &mut app.folder_editor else { return };
    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(28));
    let title = if editor.id.is_some() { "Edit folder" } else { "New folder" };
    let modal = egui::Modal::new(Id::new("folder-dialog"))
        .frame(frame)
        .backdrop_color(shade(0.6))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
            ui.painter().text(head.left_center(), Align2::LEFT_CENTER, title, bold(20.0), TEXT);
            let close_slot = Rect::from_center_size(pos2(head.right() - 14.0, head.center().y), Vec2::splat(30.0));
            let closed = icon_button(ui, close_slot, Id::new("folder-close"), icon::X, glyph(15.0), MUTED, "Close").clicked();
            ui.add_space(16.0);

            let (field_rect, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
            let bg = ui.painter().add(Shape::Noop);
            let input_rect = field_rect.shrink2(vec2(14.0, 0.0));
            let response = ui
                .scope_builder(
                    UiBuilder::new()
                        .max_rect(input_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut editor.name)
                                .id(Id::new("folder-name-input"))
                                .frame(false)
                                .margin(Margin::ZERO)
                                .desired_width(input_rect.width())
                                .font(sans(14.0))
                                .text_color(TEXT)
                                .hint_text(RichText::new("Folder name (e.g. Chill, Workout)").color(FAINT)),
                        )
                    },
                )
                .inner;
            if std::mem::take(&mut editor.focus) {
                response.request_focus();
            }
            let focus = ui
                .ctx()
                .animate_bool_with_time(Id::new("folder-input-focus"), response.has_focus(), 0.12);
            ui.painter().set(
                bg,
                RectShape::new(
                    field_rect,
                    10.0,
                    veil(0.06),
                    Stroke::new(1.0, veil(0.08 + 0.35 * focus)),
                    StrokeKind::Inside,
                ),
            );
            let submitted = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));

            ui.add_space(16.0);
            eyebrow(ui, "Color", 0.0);
            if let Some(color) = color_swatches(ui, width, editor.color, Id::new("folder-dialog-color")) {
                editor.color = color;
            }
            ui.add_space(20.0);
            let (actions, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
            let save = pill(ui, actions.min, Id::new("folder-save"), icon::CHECK, "Save", true);
            let cancel = pill(
                ui,
                pos2(save.rect.right() + 10.0, actions.top()),
                Id::new("folder-cancel"),
                icon::X,
                "Cancel",
                false,
            );
            (closed || cancel.clicked(), save.clicked() || submitted)
        });
    let (closed, saved) = modal.inner;
    if saved {
        out.push(Action::SaveFolder {
            id: editor.id.clone(),
            name: editor.name.clone(),
            color: editor.color,
        });
    } else if closed || modal.should_close() {
        out.push(Action::CloseFolderEditor);
    }
}

fn tag_dialog(app: &mut App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(editor) = &mut app.tag_editor else { return };
    let browse_id = editor.item.browse_id.clone();
    let title = editor.item.title.clone();
    let current_tags = app.saved.sidebar.tags_of(&browse_id).to_vec();
    let suggestions: Vec<String> = app
        .saved
        .sidebar
        .all_tags()
        .into_iter()
        .filter(|tag| !current_tags.iter().any(|existing| existing.eq_ignore_ascii_case(tag)))
        .collect();

    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(28));
    let modal = egui::Modal::new(Id::new("tag-dialog"))
        .frame(frame)
        .backdrop_color(shade(0.6))
        .show(ctx, |ui| {
            ui.set_width(380.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
            ui.painter().text(head.left_center(), Align2::LEFT_CENTER, "Tags", bold(20.0), TEXT);
            let close_slot = Rect::from_center_size(pos2(head.right() - 14.0, head.center().y), Vec2::splat(30.0));
            let closed = icon_button(ui, close_slot, Id::new("tag-close"), icon::X, glyph(15.0), MUTED, "Close").clicked();
            paragraph(ui, &title, sans(13.5), MUTED, 1);
            ui.add_space(14.0);

            let (row, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
            let field = Rect::from_min_max(row.min, pos2(row.right() - 78.0, row.bottom()));
            let bg = ui.painter().add(Shape::Noop);
            let input_rect = field.shrink2(vec2(12.0, 0.0));
            let response = ui
                .scope_builder(
                    UiBuilder::new()
                        .max_rect(input_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut editor.draft)
                                .id(Id::new("tag-input"))
                                .frame(false)
                                .margin(Margin::ZERO)
                                .desired_width(input_rect.width())
                                .font(sans(13.5))
                                .text_color(TEXT)
                                .hint_text(RichText::new("Add a tag (e.g. focus, chill)").color(FAINT)),
                        )
                    },
                )
                .inner;
            if std::mem::take(&mut editor.focus) {
                response.request_focus();
            }
            let focus = ui
                .ctx()
                .animate_bool_with_time(Id::new("tag-input-focus"), response.has_focus(), 0.12);
            ui.painter().set(
                bg,
                RectShape::new(
                    field,
                    10.0,
                    veil(0.06),
                    Stroke::new(1.0, veil(0.08 + 0.35 * focus)),
                    StrokeKind::Inside,
                ),
            );
            let add_rect = Rect::from_min_max(pos2(field.right() + 8.0, row.top()), row.max);
            let add_btn = ui.interact(add_rect, Id::new("tag-add-btn"), Sense::click());
            let add_hover = hover_of(ui, &add_btn);
            ui.painter()
                .rect_filled(add_rect, 10.0, ACCENT.lerp_to_gamma(Color32::WHITE, 0.12 * add_hover));
            label(
                ui,
                add_rect.center(),
                Align2::CENTER_CENTER,
                "Add",
                bold(13.0),
                ON_ACCENT,
                add_rect.width(),
            );
            describe(&add_btn, "Add tag");
            let enter = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let has_draft = !editor.draft.trim().is_empty();
            if enter && !has_draft {
                response.request_focus();
            }
            if (add_btn.clicked() || enter) && has_draft {
                out.push(Action::AddTag(browse_id.clone(), editor.draft.clone()));
            }

            if !current_tags.is_empty() {
                ui.add_space(16.0);
                eyebrow(ui, "Applied tags", 0.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for tag in &current_tags {
                        let text = format!("#{tag}  ×");
                        let galley = fit(ui, &text, medium(12.5), ACCENT, 160.0, 1);
                        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, 28.0), Sense::click());
                        let hover = hover_of(ui, &resp);
                        ui.painter().rect_filled(rect, 14.0, ACCENT.gamma_multiply(0.16 + 0.08 * hover));
                        centered_galley(ui, rect, galley, ACCENT);
                        describe(&resp, &format!("Remove tag {tag}"));
                        if resp.clicked() {
                            out.push(Action::RemoveTag(browse_id.clone(), tag.clone()));
                        }
                    }
                });
            }

            if !suggestions.is_empty() {
                ui.add_space(14.0);
                eyebrow(ui, "Quick add", 0.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for tag in suggestions.iter().take(12) {
                        let text = format!("+ #{tag}");
                        let galley = fit(ui, &text, sans(12.0), MUTED, 150.0, 1);
                        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 18.0, 26.0), Sense::click());
                        let hover = hover_of(ui, &resp);
                        ui.painter().rect_filled(rect, 13.0, veil(0.06 + 0.05 * hover));
                        centered_galley(ui, rect, galley, MUTED.lerp_to_gamma(TEXT, hover));
                        describe(&resp, &format!("Add tag {tag}"));
                        if resp.clicked() {
                            out.push(Action::AddTag(browse_id.clone(), tag.clone()));
                        }
                    }
                });
            }
            closed
        });
    if modal.inner || modal.should_close() {
        out.push(Action::CloseTagEditor);
    }
}

fn settings(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let full = ui.available_width();
    let width = full.min(SETTINGS_WIDTH);
    ui.add_space(8.0);
    let (title, _) = ui.allocate_exact_size(vec2(full, 76.0), Sense::hover());
    let at = pos2(title.left() + (full - width) / 2.0, title.bottom() - 12.0);
    label(ui, at, Align2::LEFT_BOTTOM, "Settings", display(56.0), TEXT, width);
    audio_section(ui, app, out);
    discord_section(ui, app, out);
    translation_section(ui, app, out);
    hotkey_section(ui, app, out);
    window_section(ui, app, out);
    overlay_section(ui, app, out);
    updates_section(ui, app, out);
}

fn nav_item(ui: &mut Ui, symbol: &str, text: &str, active: bool, trailing: &str) -> Response {
    let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let rect = nav_plate(slot);
    let hover = hover_of(ui, &response);
    if !active {
        ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.045 * hover));
    }
    let tone = if active { TEXT } else { MUTED.lerp_to_gamma(TEXT, hover) };
    let font = if active { solid(19.0) } else { glyph(19.0) };
    ui.painter()
        .text(pos2(rect.left() + 24.0, rect.center().y), Align2::CENTER_CENTER, symbol, font, tone);
    label(
        ui,
        pos2(rect.left() + 48.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        if active { bold(14.0) } else { medium(14.0) },
        tone,
        rect.width() - 96.0,
    );
    label(
        ui,
        pos2(rect.right() - 11.0, rect.center().y),
        Align2::RIGHT_CENTER,
        trailing,
        sans(12.0),
        FAINT.lerp_to_gamma(MUTED, hover),
        40.0,
    );
    focus_ring(ui, &response, rect, ROW_RADIUS);
    describe(&response, text);
    response
}

fn nav_plate(slot: Rect) -> Rect {
    slot.shrink2(vec2(12.0, 2.0))
}

fn mark(ui: &Ui, center: Pos2, radius: f32) {
    ui.painter().circle_filled(center, radius, ACCENT);
    ui.painter().circle_stroke(center, radius * 0.55, Stroke::new(radius * 0.09, PANEL));
    ui.painter().circle_filled(center, radius * 0.18, PANEL);
}

fn folder_color(index: u8) -> Color32 {
    FOLDER_PALETTE[(index as usize) % FOLDER_PALETTE.len()]
}

fn sidebar_drop_target(
    slots: &[SidebarSlot],
    rects: &[Rect],
    from: usize,
    pointer_y: f32,
) -> (DropTarget, Option<(f32, bool)>, Option<usize>) {
    let dragging_folder = slots[from].is_folder();
    if !dragging_folder {
        for (index, slot) in slots.iter().enumerate() {
            if let SidebarSlot::Folder { folder_id, .. } = slot {
                let rect = rects[index];
                let pad = rect.height() * 0.22;
                if pointer_y >= rect.top() + pad && pointer_y <= rect.bottom() - pad {
                    return (DropTarget::IntoFolder(folder_id.clone()), None, Some(index));
                }
            }
        }
    }
    let gap = rects.iter().position(|rect| pointer_y < rect.center().y).unwrap_or(slots.len());
    let line_y = if gap == 0 {
        rects[0].top()
    } else if gap == slots.len() {
        rects[slots.len() - 1].bottom()
    } else {
        (rects[gap - 1].bottom() + rects[gap].top()) / 2.0
    };
    if !dragging_folder {
        if let Some(SidebarSlot::FolderItem { folder_id, item_index, .. }) = slots.get(gap) {
            return (DropTarget::InFolder(folder_id.clone(), *item_index), Some((line_y, true)), None);
        }
        if gap > 0
            && let SidebarSlot::FolderItem { folder_id, item_index, .. } = &slots[gap - 1]
            && pointer_y <= rects[gap - 1].bottom() - 2.0
        {
            return (DropTarget::InFolder(folder_id.clone(), item_index + 1), Some((line_y, true)), None);
        }
    }
    let next_root = slots[gap..].iter().enumerate().find_map(|(offset, slot)| match slot {
        SidebarSlot::Folder { root_index, .. } | SidebarSlot::RootItem { root_index, .. } => Some((gap + offset, *root_index)),
        SidebarSlot::FolderItem { .. } => None,
    });
    let dest = next_root.map(|(_, root)| root).unwrap_or_else(|| {
        slots[..gap]
            .iter()
            .rev()
            .find_map(|slot| match slot {
                SidebarSlot::Folder { root_index, .. } | SidebarSlot::RootItem { root_index, .. } => Some(*root_index + 1),
                SidebarSlot::FolderItem { .. } => None,
            })
            .unwrap_or(0)
    });
    let root_line_y = if dragging_folder && matches!(slots.get(gap), Some(SidebarSlot::FolderItem { .. })) {
        match next_root {
            Some((slot_idx, _)) => (rects[slot_idx - 1].bottom() + rects[slot_idx].top()) / 2.0,
            None => rects[slots.len() - 1].bottom(),
        }
    } else {
        line_y
    };
    (DropTarget::Root(dest), Some((root_line_y, false)), None)
}

fn panel_toggle_slot(top: f32, right: f32) -> Rect {
    Rect::from_center_size(
        pos2(right - PANEL_TOGGLE_INSET, top + PANEL_TOGGLE_TOP),
        Vec2::splat(PANEL_TOGGLE_SIDE),
    )
}

fn panel_toggle(ui: &Ui, rect: Rect, id: Id, symbol: &str, hint: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(rect, 10.0, veil(0.06 * hover));
    let tone = MUTED.lerp_to_gamma(TEXT, hover);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, symbol, glyph(20.0), tone);
    focus_ring(ui, &response, rect, 10.0);
    describe(&response, hint);
    response.on_hover_text(hint)
}

fn nav_rail_item(ui: &mut Ui, symbol: &str, text: &str, active: bool) -> Response {
    let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let rect = Rect::from_center_size(slot.center(), Vec2::splat(40.0));
    let hover = hover_of(ui, &response);
    if active {
        ui.painter().add(selection(rect, hover));
    } else {
        ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.06 * hover));
    }
    let tone = if active { TEXT } else { MUTED.lerp_to_gamma(TEXT, hover) };
    let font = if active { solid(20.0) } else { glyph(20.0) };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, symbol, font, tone);
    focus_ring(ui, &response, rect, ROW_RADIUS);
    describe(&response, text);
    response.on_hover_text(text)
}

fn sidebar_item_menu(ui: &mut Ui, app: &App, item: &Item, slot: Option<&SidebarSlot>, out: &mut Vec<Action>) {
    ui.set_width(MENU_WIDTH);
    let (head, _) = ui.allocate_exact_size(vec2(MENU_WIDTH, 52.0), Sense::hover());
    let art = Rect::from_min_size(pos2(head.left() + 8.0, head.center().y - 18.0), Vec2::splat(36.0));
    artwork(ui, &app.art, &item.thumb, art, if item.is_artist { 18.0 } else { 5.0 });
    let (left, width) = (art.right() + 10.0, head.right() - art.right() - 18.0);
    label(
        ui,
        pos2(left, head.center().y - 8.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(13.5),
        TEXT,
        width,
    );
    let kind = ItemKind::of(item).label();
    label(
        ui,
        pos2(left, head.center().y + 9.0),
        Align2::LEFT_CENTER,
        if item.subtitle.is_empty() { kind } else { &item.subtitle },
        sans(12.0),
        MUTED,
        width,
    );
    menu_divider(ui);

    let mut action = None;
    if menu_row(ui, icon::ARROW_UP_RIGHT, glyph(16.0), MUTED, "Open").clicked() {
        action = Some(Action::Go(Route::Browse(item.browse_id.clone())));
    }
    let in_sidebar = app.saved.sidebar.shows_in_sidebar(&item.browse_id);
    let (pin_symbol, pin_tint, pin_text) = if in_sidebar {
        (icon::PUSH_PIN_SLASH, ACCENT, "Remove from sidebar")
    } else {
        (icon::PUSH_PIN, MUTED, "Add to sidebar")
    };
    if menu_row(ui, pin_symbol, glyph(16.0), pin_tint, pin_text).clicked() {
        action = Some(Action::ToggleSidebarPin(item.clone()));
    }
    if let Some(slot) = slot {
        if menu_row(ui, icon::ARROW_UP, glyph(16.0), MUTED, "Move up").clicked() {
            action = Some(Action::SidebarMoveStep(slot.clone(), -1));
        }
        if menu_row(ui, icon::ARROW_DOWN, glyph(16.0), MUTED, "Move down").clicked() {
            action = Some(Action::SidebarMoveStep(slot.clone(), 1));
        }
    }
    let current_folder = app.saved.sidebar.folder_of(&item.browse_id);
    if let Some(folder_id) = current_folder
        && menu_row(ui, icon::FOLDER_SIMPLE_MINUS, glyph(16.0), MUTED, "Remove from folder").clicked()
    {
        action = Some(Action::RemoveFromFolder(folder_id.to_owned(), item.browse_id.clone()));
    }
    if !app.saved.sidebar.folders.is_empty() {
        menu_divider(ui);
        for folder in &app.saved.sidebar.folders {
            let inside = current_folder == Some(folder.id.as_str());
            let symbol = if inside { icon::CHECK } else { icon::FOLDER_SIMPLE };
            let tint = if inside { ACCENT } else { folder_color(folder.color) };
            let text = format!("Folder: {}", folder.name);
            if menu_row(ui, symbol, glyph(16.0), tint, &text).clicked() && !inside {
                action = Some(Action::AddToFolder(folder.id.clone(), item.clone()));
            }
        }
    }
    menu_divider(ui);
    if menu_row(ui, icon::TAG, glyph(16.0), MUTED, "Edit tags").clicked() {
        action = Some(Action::OpenTagEditor(item.clone()));
    }
    if menu_row(ui, icon::SHARE_NETWORK, glyph(16.0), MUTED, "Share").clicked() {
        action = Some(Action::Share(item.clone()));
    }
    let saved_locally = app.saved.pinned.iter().any(|saved| saved.browse_id == item.browse_id);
    if saved_locally && menu_row(ui, icon::BOOKMARK_SIMPLE, solid(16.0), ACCENT, "Remove from library").clicked() {
        action = Some(Action::Pin(item.clone()));
    }
    if let Some(chosen) = action {
        out.push(chosen);
        ui.close();
    }
}

fn color_swatches(ui: &mut Ui, width: f32, active: u8, id: Id) -> Option<u8> {
    let (row, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    let mut picked = None;
    let step = 30.0;
    let start = row.left() + 20.0;
    for index in 0..FOLDER_COLORS {
        let center = pos2(start + index as f32 * step, row.center().y);
        let hit = Rect::from_center_size(center, Vec2::splat(24.0));
        let response = ui.interact(hit, id.with(index), Sense::click());
        let hover = hover_of(ui, &response);
        let swatch = folder_color(index as u8);
        if active as usize == index {
            ui.painter().circle_stroke(center, 10.5, Stroke::new(1.5, TEXT));
        }
        ui.painter().circle_filled(center, 7.0 + 1.0 * hover, swatch);
        point_at(&response);
        if response.clicked() {
            picked = Some(index as u8);
        }
    }
    picked
}

fn folder_menu(ui: &mut Ui, folder: &Folder, slot: Option<&SidebarSlot>, out: &mut Vec<Action>) {
    ui.set_width(MENU_WIDTH);
    let mut action = None;
    let toggle_text = if folder.open { "Collapse folder" } else { "Expand folder" };
    let toggle_icon = if folder.open { icon::CARET_UP } else { icon::CARET_DOWN };
    if menu_row(ui, toggle_icon, glyph(16.0), MUTED, toggle_text).clicked() {
        action = Some(Action::ToggleFolder(folder.id.clone()));
    }
    if menu_row(ui, icon::FOLDER_OPEN, glyph(16.0), folder_color(folder.color), "Open in Library").clicked() {
        out.push(Action::LibraryFolder(Some(folder.id.clone())));
        action = Some(Action::Go(Route::Library));
    }
    if menu_row(ui, icon::PENCIL_SIMPLE, glyph(16.0), MUTED, "Rename / customize").clicked() {
        action = Some(Action::OpenFolderEditor(Some(folder.id.clone())));
    }
    if let Some(slot) = slot {
        if menu_row(ui, icon::ARROW_UP, glyph(16.0), MUTED, "Move up").clicked() {
            action = Some(Action::SidebarMoveStep(slot.clone(), -1));
        }
        if menu_row(ui, icon::ARROW_DOWN, glyph(16.0), MUTED, "Move down").clicked() {
            action = Some(Action::SidebarMoveStep(slot.clone(), 1));
        }
    }
    menu_divider(ui);
    if let Some(color) = color_swatches(ui, MENU_WIDTH, folder.color, Id::new(("folder-color", &folder.id))) {
        action = Some(Action::SetFolderColor(folder.id.clone(), color));
    }
    menu_divider(ui);
    if menu_row(ui, icon::TRASH, glyph(16.0), ACCENT, "Delete folder").clicked() {
        action = Some(Action::DeleteFolder(folder.id.clone()));
    }
    if let Some(chosen) = action {
        out.push(chosen);
        ui.close();
    }
}

struct SidebarRowStyle {
    active: bool,
    compact: bool,
    indented: bool,
    hover: f32,
    folder_tint: Option<Color32>,
    ghost: bool,
}

fn paint_sidebar_row(ui: &Ui, art: &Art, rect: Rect, item: &Item, style: SidebarRowStyle) {
    let shift = if style.indented { 14.0 } else { 0.0 };
    if style.indented
        && let Some(tint) = style.folder_tint
    {
        ui.painter()
            .vline(rect.left() + 10.0, rect.y_range(), Stroke::new(1.5, tint.gamma_multiply(0.35)));
    }
    let body = Rect::from_min_max(pos2(rect.left() + shift, rect.top()), rect.max);
    if !style.ghost {
        if style.active {
            ui.painter().add(selection(body, style.hover));
        } else {
            ui.painter().rect_filled(body, ROW_RADIUS, veil(0.045 * style.hover));
        }
    }
    let art_side = if style.compact { 24.0 } else { 38.0 };
    let frame = Rect::from_min_size(pos2(body.left() + 8.0, body.center().y - art_side / 2.0), Vec2::splat(art_side));
    let radius = if item.is_artist {
        art_side / 2.0
    } else if style.compact {
        4.0
    } else {
        5.0
    };
    artwork(ui, art, &item.thumb, frame, radius);
    let grip_space = if style.hover > 0.05 && !style.ghost { 22.0 } else { 10.0 };
    let (left, width) = (frame.right() + 10.0, (body.right() - frame.right() - 10.0 - grip_space).max(20.0));
    if style.compact {
        label(
            ui,
            pos2(left, body.center().y),
            Align2::LEFT_CENTER,
            &item.title,
            medium(13.0),
            TEXT,
            width,
        );
    } else {
        label(
            ui,
            pos2(left, body.center().y - 8.5),
            Align2::LEFT_CENTER,
            &item.title,
            medium(13.5),
            TEXT,
            width,
        );
        let subtitle = if item.is_artist {
            "Artist"
        } else if item.subtitle.is_empty() {
            ItemKind::of(item).label()
        } else {
            item.subtitle.as_str()
        };
        label(
            ui,
            pos2(left, body.center().y + 8.5),
            Align2::LEFT_CENTER,
            subtitle,
            sans(12.0),
            MUTED,
            width,
        );
    }
    if style.hover > 0.05 && !style.ghost {
        ui.painter().text(
            pos2(body.right() - 12.0, body.center().y),
            Align2::CENTER_CENTER,
            icon::DOTS_SIX_VERTICAL,
            glyph(13.0),
            FAINT.gamma_multiply(style.hover),
        );
    }
}

fn paint_sidebar_folder(ui: &Ui, rect: Rect, folder: &Folder, hover: f32, drop_highlight: bool, ghost: bool) {
    let tint = folder_color(folder.color);
    if !ghost {
        let fill = if drop_highlight {
            ACCENT.gamma_multiply(0.16)
        } else {
            veil(0.05 * hover)
        };
        ui.painter().rect_filled(rect, ROW_RADIUS, fill);
        if drop_highlight {
            ui.painter()
                .rect_stroke(rect, ROW_RADIUS, Stroke::new(1.5, ACCENT), StrokeKind::Inside);
        }
    }
    let caret = if folder.open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::CENTER_CENTER,
        caret,
        glyph(12.0),
        FAINT.lerp_to_gamma(TEXT, hover),
    );
    let icon_glyph = if folder.open { icon::FOLDER_OPEN } else { icon::FOLDER_SIMPLE };
    ui.painter().text(
        pos2(rect.left() + 30.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon_glyph,
        solid(17.0),
        tint,
    );
    let right_space = if drop_highlight { 56.0 } else { 36.0 };
    let (left, width) = (rect.left() + 46.0, (rect.right() - rect.left() - 46.0 - right_space).max(20.0));
    label(
        ui,
        pos2(left, rect.center().y),
        Align2::LEFT_CENTER,
        &folder.name,
        medium(13.5),
        TEXT,
        width,
    );
    if drop_highlight {
        label(
            ui,
            pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "Drop in",
            bold(11.0),
            ACCENT,
            48.0,
        );
    } else if hover > 0.35 && !ghost {
        ui.painter().text(
            pos2(rect.right() - 12.0, rect.center().y),
            Align2::CENTER_CENTER,
            icon::DOTS_SIX_VERTICAL,
            glyph(13.0),
            FAINT.gamma_multiply(hover),
        );
    } else if !folder.items.is_empty() {
        label(
            ui,
            pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            &folder.items.len().to_string(),
            sans(12.0),
            FAINT,
            26.0,
        );
    }
}

fn sidebar_collapsed(app: &App, ui: &mut Ui, area: Rect, catalog: &Catalog, out: &mut Vec<Action>) {
    let (brand, _) = ui.allocate_exact_size(vec2(area.width(), RAIL_BRAND_HEIGHT), Sense::hover());
    mark(ui, pos2(brand.center().x, brand.top() + PANEL_TOGGLE_TOP), 13.0);
    if nav_rail_item(ui, icon::SIDEBAR_SIMPLE, &format!("Expand sidebar ({})", shortcut_text("B")), false).clicked() {
        out.push(Action::SidebarCollapsed(false));
    }
    ui.add_space(RAIL_GROUP_GAP);

    let mut links = vec![(icon::HOUSE, "Home", Route::Home), (icon::BOOKS, "Library", Route::Library)];
    if app.saved.sidebar.show_liked {
        links.push((icon::HEART, "Liked songs", Route::Liked));
    }
    if app.saved.sidebar.show_recent {
        links.push((icon::CLOCK_COUNTER_CLOCKWISE, "Recently played", Route::Recent));
    }
    for (symbol, text, route) in links {
        if nav_rail_item(ui, symbol, text, *app.route() == route).clicked() {
            out.push(Action::Go(route));
        }
    }

    let (sep, _) = ui.allocate_exact_size(vec2(area.width(), 14.0), Sense::hover());
    ui.painter().hline(
        (sep.left() + 18.0)..=(sep.right() - 18.0),
        sep.center().y,
        Stroke::new(1.0, veil(0.08)),
    );

    let foot_height = 96.0;
    let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - foot_height), area.max);
    ui.painter().hline(foot.x_range(), foot.top(), Stroke::new(1.0, veil(0.06)));
    let avatar_slot = Rect::from_center_size(pos2(foot.center().x, foot.top() + 26.0), Vec2::splat(36.0));
    match &app.saved.account {
        Some(account) => {
            let response = ui.interact(avatar_slot, Id::new("rail-account"), Sense::click());
            artwork(
                ui,
                &app.art,
                &account.photo,
                Rect::from_center_size(avatar_slot.center(), Vec2::splat(30.0)),
                15.0,
            );
            describe(&response, &account.name);
            let response = response.on_hover_text(&account.name);
            egui::Popup::menu(&response).gap(4.0).align(egui::RectAlign::TOP_START).show(|ui| {
                ui.set_width(MENU_WIDTH);
                if app.accounts.len() > 1 {
                    for channel in &app.accounts {
                        let chosen = channel.page == account.page;
                        let symbol = if chosen { icon::CHECK } else { "" };
                        let row = menu_row(ui, symbol, glyph(15.0), ACCENT, &channel.name);
                        row.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, &channel.name));
                        if row.clicked() && !chosen {
                            out.push(Action::SwitchAccount(channel.clone()));
                            ui.close();
                        }
                    }
                    menu_divider(ui);
                }
                if menu_row(ui, icon::SIGN_OUT, glyph(16.0), MUTED, "Sign out").clicked() {
                    out.push(Action::SignOut);
                    ui.close();
                }
            });
        }
        None => {
            if icon_button(
                ui,
                avatar_slot,
                Id::new("rail-sign-in"),
                icon::USER_CIRCLE,
                glyph(24.0),
                MUTED,
                "Sign in",
            )
            .clicked()
            {
                out.push(Action::OpenSignIn);
            }
        }
    }
    let settings_slot = Rect::from_center_size(pos2(foot.center().x, foot.bottom() - 26.0), Vec2::splat(36.0));
    let settings_tone = if *app.route() == Route::Settings { ACCENT } else { MUTED };
    if icon_button(
        ui,
        settings_slot,
        Id::new("rail-settings"),
        icon::GEAR_SIX,
        glyph(18.0),
        settings_tone,
        "Settings",
    )
    .clicked()
    {
        out.push(Action::Go(Route::Settings));
    }

    let lift = if app.update.is_some() { 42.0 } else { 0.0 };
    if let Some(version) = &app.update {
        let slot = Rect::from_center_size(pos2(area.center().x, foot.top() - 21.0), Vec2::splat(34.0));
        if icon_button(
            ui,
            slot,
            Id::new("rail-update"),
            icon::ARROW_CIRCLE_UP,
            solid(20.0),
            ACCENT,
            &format!("Update to {version}"),
        )
        .clicked()
        {
            out.push(Action::GetUpdate);
        }
    }

    let slots = app.saved.sidebar.visible_slots(catalog, "", None);
    let height = (foot.top() - lift - ui.cursor().top()).max(0.0);
    egui::ScrollArea::vertical()
        .id_salt("sidebar-rail")
        .max_height(height)
        .auto_shrink(false)
        .show(ui, |ui| {
            for slot in &slots {
                match slot {
                    SidebarSlot::Folder { folder_id, .. } => {
                        let Some(folder) = app.saved.sidebar.folder(folder_id) else {
                            continue;
                        };
                        let (row, response) = ui.allocate_exact_size(vec2(area.width(), 46.0), Sense::click());
                        let box_rect = Rect::from_center_size(row.center(), Vec2::splat(38.0));
                        let hover = hover_of(ui, &response);
                        let tint = folder_color(folder.color);
                        ui.painter().rect_filled(box_rect, 8.0, tint.gamma_multiply(0.14 + 0.08 * hover));
                        ui.painter()
                            .text(box_rect.center(), Align2::CENTER_CENTER, icon::FOLDER_SIMPLE, solid(19.0), tint);
                        describe(&response, &folder.name);
                        let response = response.on_hover_text(format!("{} ({})", folder.name, folder.items.len()));
                        if response.clicked() {
                            out.push(Action::LibraryFolder(Some(folder.id.clone())));
                            out.push(Action::Go(Route::Library));
                        }
                        response.context_menu(|ui| folder_menu(ui, folder, Some(slot), out));
                    }
                    SidebarSlot::RootItem { browse_id, .. } | SidebarSlot::FolderItem { browse_id, .. } => {
                        let Some(item) = app.saved.sidebar.resolve(browse_id, catalog) else {
                            continue;
                        };
                        let (row, response) = ui.allocate_exact_size(vec2(area.width(), 46.0), Sense::click());
                        let active = matches!(app.route(), Route::Browse(id) if *id == item.browse_id);
                        let hover = hover_of(ui, &response);
                        let art = Rect::from_center_size(row.center(), Vec2::splat(38.0));
                        let radius = if item.is_artist { 19.0 } else { 7.0 };
                        if active || hover > 0.0 {
                            let stroke = if active { ACCENT } else { veil(0.25 * hover) };
                            ui.painter()
                                .rect_stroke(art.expand(2.5), radius + 2.0, Stroke::new(1.5, stroke), StrokeKind::Outside);
                        }
                        artwork(ui, &app.art, &item.thumb, art, radius);
                        describe(&response, &item.title);
                        let hint = if item.subtitle.is_empty() {
                            item.title.clone()
                        } else {
                            format!("{}\n{}", item.title, item.subtitle)
                        };
                        let response = response.on_hover_text(hint);
                        if response.clicked() {
                            out.push(Action::Go(Route::Browse(item.browse_id.clone())));
                        }
                        response.context_menu(|ui| sidebar_item_menu(ui, app, item, Some(slot), out));
                    }
                }
            }
            ui.add_space(10.0);
        });
}

fn sidebar(app: &mut App, ui: &mut Ui, out: &mut Vec<Action>) {
    let area = ui.max_rect();
    let catalog = app.catalog();
    let collapsed = app.saved.sidebar.collapsed;

    if collapsed {
        ui.painter().vline(area.right() - 0.5, area.y_range(), Stroke::new(1.0, veil(0.06)));
        sidebar_collapsed(app, ui, area, &catalog, out);
        return;
    }

    let edge = Rect::from_min_max(pos2(area.right() - 4.0, area.top()), pos2(area.right() + 3.0, area.bottom()));
    let resize = ui.interact(edge, Id::new("sidebar-resize"), Sense::click_and_drag());
    let resize_hover = hover_of(ui, &resize);
    let resizing = resize.dragged();
    ui.ctx().data_mut(|data| data.insert_temp(Id::new("sidebar-resizing"), resizing));
    if resize.hovered() || resizing {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if resizing && let Some(pointer) = ui.ctx().pointer_interact_pos() {
        out.push(Action::SidebarWidth(pointer.x - area.left()));
    }
    if resize.double_clicked() {
        out.push(Action::SidebarWidth(SIDEBAR_WIDTH_DEFAULT));
    }
    let line_color = if resizing {
        ACCENT.gamma_multiply(0.75)
    } else {
        veil(0.06).lerp_to_gamma(ACCENT.gamma_multiply(0.5), resize_hover)
    };
    ui.painter().vline(area.right() - 0.5, area.y_range(), Stroke::new(1.0, line_color));

    let (brand, _) = ui.allocate_exact_size(vec2(area.width(), 78.0), Sense::hover());
    let center = pos2(brand.left() + 36.0, brand.top() + PANEL_TOGGLE_TOP);
    mark(ui, center, 14.0);
    ui.painter()
        .text(pos2(center.x + 24.0, center.y), Align2::LEFT_CENTER, APP_NAME, display(29.0), TEXT);
    let collapse_slot = Rect::from_center_size(pos2(brand.right() - PANEL_TOGGLE_INSET, center.y), Vec2::splat(PANEL_TOGGLE_SIDE));
    if panel_toggle(
        ui,
        collapse_slot,
        Id::new("sidebar-collapse"),
        icon::SIDEBAR_SIMPLE,
        &format!("Collapse sidebar ({})", shortcut_text("B")),
    )
    .clicked()
    {
        out.push(Action::SidebarCollapsed(true));
    }

    let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
    let mut links = vec![
        (icon::HOUSE, "Home", Route::Home, String::new()),
        (icon::BOOKS, "Library", Route::Library, count(catalog.len())),
    ];
    if app.saved.sidebar.show_liked {
        links.push((icon::HEART, "Liked songs", Route::Liked, count(app.saved.liked.len())));
    }
    if app.saved.sidebar.show_recent {
        links.push((
            icon::CLOCK_COUNTER_CLOCKWISE,
            "Recently played",
            Route::Recent,
            count(app.saved.recent.len()),
        ));
    }
    let plate = ui.painter().add(Shape::Noop);
    for (index, (symbol, text, route, trailing)) in links.into_iter().enumerate() {
        if index == NAV_GROUP {
            ui.add_space(NAV_GROUP_GAP);
        }
        let active = *app.route() == route;
        let response = nav_item(ui, symbol, text, active, &trailing);
        if active {
            let rect = nav_plate(response.rect);
            let resting = rect.center().y - area.top();
            let glide = ui.ctx().animate_value_with_time(Id::new("nav-plate"), resting, NAV_GLIDE);
            let hover = hover_of(ui, &response);
            ui.painter()
                .set(plate, selection(rect.translate(vec2(0.0, glide - resting)), hover));
        }
        if response.clicked() {
            out.push(Action::Go(route));
        }
    }

    ui.add_space(18.0);
    let (header_row, _) = ui.allocate_exact_size(vec2(area.width(), 32.0), Sense::hover());
    let section_title = match app.saved.sidebar.mode {
        SidebarMode::Pinned => "Pinned",
        SidebarMode::All => "Library",
    };
    let title_hit = Rect::from_min_max(
        pos2(header_row.left() + 18.0, header_row.top()),
        pos2(header_row.right() - 102.0, header_row.bottom()),
    );
    let title_resp = ui.interact(title_hit, Id::new("sidebar-section-link"), Sense::click());
    let title_hover = hover_of(ui, &title_resp);
    let title_tone = MUTED.lerp_to_gamma(TEXT, title_hover);
    label(
        ui,
        pos2(header_row.left() + 24.0, header_row.center().y),
        Align2::LEFT_CENTER,
        section_title,
        display(18.0),
        title_tone,
        title_hit.width() - 6.0,
    );
    describe(&title_resp, "Open Library");
    if title_resp.on_hover_text("Open Library").clicked() {
        out.push(Action::Go(Route::Library));
    }

    let mut btn_x = header_row.right() - PANEL_TOGGLE_INSET;
    let customize_slot = Rect::from_center_size(pos2(btn_x, header_row.center().y), Vec2::splat(26.0));
    let customize_btn = icon_button(
        ui,
        customize_slot,
        Id::new("sidebar-customize"),
        icon::SLIDERS_HORIZONTAL,
        glyph(14.0),
        MUTED,
        "Customize sidebar",
    );
    egui::Popup::menu(&customize_btn)
        .gap(4.0)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.set_width(MENU_WIDTH);
            let pinned_mode = app.saved.sidebar.mode == SidebarMode::Pinned;
            if menu_row(
                ui,
                if pinned_mode { icon::CHECK } else { "" },
                glyph(15.0),
                ACCENT,
                "Pinned only (whitelist)",
            )
            .clicked()
            {
                out.push(Action::SidebarMode(SidebarMode::Pinned));
                ui.close();
            }
            if menu_row(
                ui,
                if !pinned_mode { icon::CHECK } else { "" },
                glyph(15.0),
                ACCENT,
                "All library items",
            )
            .clicked()
            {
                out.push(Action::SidebarMode(SidebarMode::All));
                ui.close();
            }
            menu_divider(ui);
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::LIST_BULLETS,
                "Compact rows",
                app.saved.sidebar.compact,
            ) {
                out.push(Action::SidebarCompact(!app.saved.sidebar.compact));
            }
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::FUNNEL_SIMPLE,
                "Type filter bar",
                app.saved.sidebar.show_filters,
            ) {
                out.push(Action::SidebarShowFilters(!app.saved.sidebar.show_filters));
            }
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::SIDEBAR_SIMPLE,
                "Collapse to rail",
                app.saved.sidebar.collapsed,
            ) {
                out.push(Action::SidebarCollapsed(!app.saved.sidebar.collapsed));
                ui.close();
            }
            menu_divider(ui);
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::HEART,
                "Show Liked songs",
                app.saved.sidebar.show_liked,
            ) {
                out.push(Action::SidebarShowLiked(!app.saved.sidebar.show_liked));
            }
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::CLOCK_COUNTER_CLOCKWISE,
                "Show Recently played",
                app.saved.sidebar.show_recent,
            ) {
                out.push(Action::SidebarShowRecent(!app.saved.sidebar.show_recent));
            }
            menu_divider(ui);
            if menu_row(ui, icon::BOOKS, glyph(16.0), MUTED, "Manage library").clicked() {
                out.push(Action::Go(Route::Library));
                ui.close();
            }
            if menu_row(ui, icon::ARROWS_COUNTER_CLOCKWISE, glyph(16.0), MUTED, "Reset sidebar").clicked() {
                out.push(Action::SidebarReset);
                ui.close();
            }
        });

    btn_x -= 28.0;
    let folder_slot = Rect::from_center_size(pos2(btn_x, header_row.center().y), Vec2::splat(26.0));
    if icon_button(
        ui,
        folder_slot,
        Id::new("sidebar-new-folder"),
        icon::FOLDER_SIMPLE_PLUS,
        glyph(15.0),
        MUTED,
        "New folder",
    )
    .clicked()
    {
        out.push(Action::OpenFolderEditor(None));
    }

    btn_x -= 28.0;
    let search_active = app.sidebar_search_open || !app.sidebar_filter.is_empty();
    let search_slot = Rect::from_center_size(pos2(btn_x, header_row.center().y), Vec2::splat(26.0));
    if icon_button(
        ui,
        search_slot,
        Id::new("sidebar-search-toggle"),
        icon::MAGNIFYING_GLASS,
        glyph(14.0),
        if search_active { ACCENT } else { MUTED },
        "Filter sidebar",
    )
    .clicked()
    {
        out.push(Action::SidebarToggleSearch);
    }

    if app.sidebar_search_open {
        let (bar, _) = ui.allocate_exact_size(vec2(area.width(), 36.0), Sense::hover());
        let field = bar.shrink2(vec2(14.0, 3.0));
        let background = ui.painter().add(Shape::Noop);
        ui.painter().text(
            pos2(field.left() + 14.0, field.center().y),
            Align2::CENTER_CENTER,
            icon::MAGNIFYING_GLASS,
            glyph(13.0),
            FAINT,
        );
        let input = Rect::from_min_max(pos2(field.left() + 28.0, field.top()), pos2(field.right() - 28.0, field.bottom()));
        let response = ui
            .scope_builder(
                UiBuilder::new().max_rect(input).layout(egui::Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.sidebar_filter)
                            .id(Id::new("sidebar-filter"))
                            .frame(false)
                            .margin(Margin::ZERO)
                            .desired_width(input.width())
                            .font(sans(13.0))
                            .text_color(TEXT)
                            .hint_text(RichText::new("Filter sidebar...").color(FAINT)),
                    )
                },
            )
            .inner;
        if std::mem::take(&mut app.sidebar_search_focus) {
            response.request_focus();
        }
        if response.has_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
            app.sidebar_filter.clear();
            app.sidebar_search_open = false;
        }
        let focus = ui
            .ctx()
            .animate_bool_with_time(Id::new("sidebar-filter-focus"), response.has_focus(), 0.12);
        ui.painter().set(
            background,
            RectShape::new(
                field,
                15.0,
                veil(0.06 + 0.02 * focus),
                Stroke::new(1.0, veil(0.08 + 0.32 * focus)),
                StrokeKind::Inside,
            ),
        );
        let clear = Rect::from_center_size(pos2(field.right() - 14.0, field.center().y), Vec2::splat(22.0));
        if icon_button(
            ui,
            clear,
            Id::new("sidebar-filter-clear"),
            icon::X,
            glyph(11.0),
            MUTED,
            "Close filter",
        )
        .clicked()
        {
            app.sidebar_filter.clear();
            app.sidebar_search_open = false;
        }
    }

    if app.saved.sidebar.show_filters {
        let (bar, _) = ui.allocate_exact_size(vec2(area.width(), 32.0), Sense::hover());
        let choices = [
            (None, "All"),
            (Some(ItemKind::Playlist), "Playlists"),
            (Some(ItemKind::Album), "Albums"),
            (Some(ItemKind::Artist), "Artists"),
        ];
        let galleys: Vec<_> = choices.iter().map(|(_, text)| fit(ui, text, medium(11.5), TEXT, 80.0, 1)).collect();
        let room = bar.width() - 2.0 * SIDEBAR_CHIP_INSET;
        let roomy =
            |pad: f32, gap: f32| galleys.iter().map(|galley| galley.size().x + 2.0 * pad).sum::<f32>() + gap * (galleys.len() - 1) as f32;
        let (pad, gap) = if roomy(SIDEBAR_CHIP_PAD, SIDEBAR_CHIP_GAP) <= room {
            (SIDEBAR_CHIP_PAD, SIDEBAR_CHIP_GAP)
        } else {
            (SIDEBAR_CHIP_PAD_TIGHT, SIDEBAR_CHIP_GAP_TIGHT)
        };
        let mut x = bar.left() + SIDEBAR_CHIP_INSET;
        for ((kind, text), galley) in choices.into_iter().zip(galleys) {
            let active = app.sidebar_kind == kind;
            let width = galley.size().x + 2.0 * pad;
            let chip = Rect::from_min_size(pos2(x, bar.center().y - 12.0), vec2(width, 24.0));
            let response = ui.interact(chip, Id::new(("sidebar-kind", text)), Sense::click());
            let hover = hover_of(ui, &response);
            let fill = if active {
                ACCENT.gamma_multiply(0.2)
            } else {
                veil(0.05 + 0.04 * hover)
            };
            let ink = if active { ACCENT } else { MUTED.lerp_to_gamma(TEXT, hover) };
            ui.painter().rect_filled(chip, 12.0, fill);
            centered_galley(ui, chip, galley, ink);
            describe(&response, text);
            if response.clicked() {
                out.push(Action::SidebarKindFilter(kind));
            }
            x += width + gap;
        }
    }

    let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - ACCOUNT_HEIGHT), area.max);
    account(app, ui, foot, out);
    let lift = if app.update.is_some() { UPDATE_HEIGHT } else { 0.0 };
    let offer = Rect::from_min_max(pos2(area.left(), foot.top() - lift), foot.right_top());
    update_offer(app, ui, offer, out);

    let slots = app.saved.sidebar.visible_slots(&catalog, &app.sidebar_filter, app.sidebar_kind);
    let filtering = !app.sidebar_filter.trim().is_empty() || app.sidebar_kind.is_some();

    if slots.is_empty() {
        empty_shelf(app, ui, filtering, !catalog.is_empty(), out);
        return;
    }

    let compact = app.saved.sidebar.compact;
    let item_height = if compact { SIDEBAR_COMPACT_ROW } else { SIDEBAR_ITEM_ROW };
    let folder_height = if compact { SIDEBAR_FOLDER_COMPACT_ROW } else { SIDEBAR_FOLDER_ROW };
    let height = (offer.top() - ui.cursor().top()).max(0.0);
    let can_drag = !filtering;

    egui::ScrollArea::vertical()
        .id_salt("sidebar-list")
        .max_height(height)
        .auto_shrink(false)
        .show(ui, |ui| {
            let pointer = ui.ctx().pointer_interact_pos();
            let grab_id = Id::new("sidebar-drag-grab");
            let sense = if can_drag { Sense::click_and_drag() } else { Sense::click() };
            let rows: Vec<(Rect, Response)> = slots
                .iter()
                .map(|slot| {
                    let h = if slot.is_folder() { folder_height } else { item_height };
                    ui.allocate_exact_size(vec2(ui.available_width(), h), sense)
                })
                .collect();
            let rects: Vec<Rect> = rows.iter().map(|(rect, _)| *rect).collect();

            let carried = can_drag
                .then(|| rows.iter().position(|(_, response)| response.dragged() || response.drag_stopped()))
                .flatten();
            if let (Some((slot_rect, _)), Some(pointer)) = (rows.iter().find(|(_, response)| response.drag_started()), pointer) {
                ui.data_mut(|data| data.insert_temp(grab_id, pointer.y - slot_rect.top()));
            }
            let held = ui.data(|data| data.get_temp::<f32>(grab_id)).unwrap_or(item_height / 2.0);
            let drag = carried.zip(pointer).map(|(from, pointer)| {
                let lifted_top = pointer.y - held;
                let lifted_mid = lifted_top + rects[from].height() / 2.0;
                let (target, line, folder_hit) = sidebar_drop_target(&slots, &rects, from, lifted_mid);
                (from, lifted_top, target, line, folder_hit)
            });

            let drop_folder = drag.as_ref().and_then(|(_, _, _, _, hit)| *hit);
            for (index, (slot_rect, response)) in rows.iter().enumerate() {
                if !ui.is_rect_visible(*slot_rect) {
                    continue;
                }
                let is_dragged = drag.as_ref().is_some_and(|(from, ..)| *from == index);
                let rect = slot_rect.shrink2(vec2(10.0, 1.0));
                let hover = if drag.is_some() { 0.0 } else { hover_of(ui, response) };
                match &slots[index] {
                    SidebarSlot::Folder { folder_id, .. } => {
                        let Some(folder) = app.saved.sidebar.folder(folder_id) else {
                            continue;
                        };
                        let highlight = drop_folder == Some(index);
                        if is_dragged {
                            ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.03));
                        } else {
                            paint_sidebar_folder(ui, rect, folder, hover, highlight, false);
                        }
                        describe(response, &folder.name);
                        if response.clicked() {
                            out.push(Action::ToggleFolder(folder.id.clone()));
                        }
                        response.context_menu(|ui| folder_menu(ui, folder, Some(&slots[index]), out));
                    }
                    SidebarSlot::RootItem { browse_id, .. } => {
                        let Some(item) = app.saved.sidebar.resolve(browse_id, &catalog) else {
                            continue;
                        };
                        let active = matches!(app.route(), Route::Browse(id) if *id == item.browse_id);
                        if is_dragged {
                            ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.03));
                        } else {
                            paint_sidebar_row(
                                ui,
                                &app.art,
                                rect,
                                item,
                                SidebarRowStyle {
                                    active,
                                    compact,
                                    indented: false,
                                    hover,
                                    folder_tint: None,
                                    ghost: false,
                                },
                            );
                        }
                        describe(response, &item.title);
                        if response.clicked() {
                            out.push(Action::Go(Route::Browse(item.browse_id.clone())));
                        }
                        response.context_menu(|ui| sidebar_item_menu(ui, app, item, Some(&slots[index]), out));
                    }
                    SidebarSlot::FolderItem { folder_id, browse_id, .. } => {
                        let Some(item) = app.saved.sidebar.resolve(browse_id, &catalog) else {
                            continue;
                        };
                        let tint = app.saved.sidebar.folder(folder_id).map(|folder| folder_color(folder.color));
                        let active = matches!(app.route(), Route::Browse(id) if *id == item.browse_id);
                        if is_dragged {
                            ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.03));
                        } else {
                            paint_sidebar_row(
                                ui,
                                &app.art,
                                rect,
                                item,
                                SidebarRowStyle {
                                    active,
                                    compact,
                                    indented: true,
                                    hover,
                                    folder_tint: tint,
                                    ghost: false,
                                },
                            );
                        }
                        describe(response, &item.title);
                        if response.clicked() {
                            out.push(Action::Go(Route::Browse(item.browse_id.clone())));
                        }
                        response.context_menu(|ui| sidebar_item_menu(ui, app, item, Some(&slots[index]), out));
                    }
                }
            }

            if let Some((from, lifted_top, target, line, _)) = drag {
                let (slot_rect, response) = &rows[from];
                if response.drag_stopped() {
                    out.push(Action::SidebarReorder(slots[from].clone(), target));
                    return;
                }
                if let Some((line_y, indented)) = line {
                    let left = slot_rect.left() + if indented { 28.0 } else { 14.0 };
                    let right = slot_rect.right() - 14.0;
                    ui.painter().hline(left..=right, line_y, Stroke::new(2.0, ACCENT));
                    ui.painter().circle_filled(pos2(left, line_y), 3.0, ACCENT);
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                let lifted = slot_rect
                    .translate(vec2(0.0, lifted_top - slot_rect.top()))
                    .shrink2(vec2(10.0, 1.0));
                let layer = egui::LayerId::new(egui::Order::Tooltip, grab_id);
                let ghost = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(lifted));
                let shadow = Shadow {
                    offset: [0, 8],
                    blur: 22,
                    spread: 0,
                    color: shade(0.55),
                };
                ghost.painter().add(shadow.as_shape(lifted, ROW_RADIUS));
                ghost.painter().rect_filled(lifted, ROW_RADIUS, FLOATING);
                ghost
                    .painter()
                    .rect_stroke(lifted, ROW_RADIUS, Stroke::new(1.0, veil(0.12)), StrokeKind::Inside);
                match &slots[from] {
                    SidebarSlot::Folder { folder_id, .. } => {
                        if let Some(folder) = app.saved.sidebar.folder(folder_id) {
                            paint_sidebar_folder(&ghost, lifted, folder, 0.0, false, true);
                        }
                    }
                    SidebarSlot::RootItem { browse_id, .. } | SidebarSlot::FolderItem { browse_id, .. } => {
                        if let Some(item) = app.saved.sidebar.resolve(browse_id, &catalog) {
                            paint_sidebar_row(
                                &ghost,
                                &app.art,
                                lifted,
                                item,
                                SidebarRowStyle {
                                    active: false,
                                    compact,
                                    indented: false,
                                    hover: 0.0,
                                    folder_tint: None,
                                    ghost: true,
                                },
                            );
                        }
                    }
                }
            }
            ui.add_space(12.0);
        });
}

fn empty_shelf(app: &App, ui: &mut Ui, filtering: bool, has_items: bool, out: &mut Vec<Action>) {
    let pinned = app.saved.sidebar.mode == SidebarMode::Pinned;
    if filtering || !pinned {
        let text = if filtering {
            "No matches"
        } else {
            "Albums, playlists and artists you save line up here."
        };
        Frame::new()
            .inner_margin(Margin::symmetric(24, 8))
            .show(ui, |ui| paragraph(ui, text, sans(12.5), FAINT, 3));
        return;
    }

    let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), SHELF_SLOT), Sense::click());
    let row = slot.shrink2(vec2(12.0, 2.0));
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(row, ROW_RADIUS, veil(0.045 * hover));
    let sleeve = Rect::from_center_size(
        pos2(row.left() + 8.0 + SHELF_SLEEVE / 2.0, row.center().y),
        Vec2::splat(SHELF_SLEEVE),
    );
    sleeved_record(ui, sleeve, 8.0 + 6.0 * hover);
    ui.painter().rect_filled(sleeve, ART_RADIUS, RAISED);
    ui.painter().text(
        sleeve.center(),
        Align2::CENTER_CENTER,
        icon::PUSH_PIN,
        glyph(17.0),
        MUTED.lerp_to_gamma(ACCENT, hover),
    );
    let left = sleeve.right() + 24.0;
    let width = row.right() - left - 6.0;
    let mid = row.center().y;
    label(
        ui,
        pos2(left, mid - 9.0),
        Align2::LEFT_CENTER,
        "Pin a favourite",
        medium(13.5),
        TEXT,
        width,
    );
    label(
        ui,
        pos2(left, mid + 9.0),
        Align2::LEFT_CENTER,
        "From your Library",
        sans(12.0),
        MUTED,
        width,
    );
    focus_ring(ui, &response, row, ROW_RADIUS);
    describe(&response, "Pin a favourite from your Library");
    if response.clicked() {
        out.push(Action::Go(Route::Library));
    }

    if has_items {
        let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
        let hover = hover_of(ui, &response);
        label(
            ui,
            pos2(left, slot.center().y),
            Align2::LEFT_CENTER,
            "Show all saved",
            sans(12.0),
            FAINT.lerp_to_gamma(TEXT, hover),
            width,
        );
        focus_ring(ui, &response, slot.shrink2(vec2(12.0, 1.0)), ROW_RADIUS);
        describe(&response, "Show all saved");
        if response.clicked() {
            out.push(Action::SidebarMode(SidebarMode::All));
        }
    }
}

fn update_offer(app: &App, ui: &Ui, slot: Rect, out: &mut Vec<Action>) {
    let Some(version) = &app.update else { return };
    let row = slot.shrink2(vec2(12.0, 4.0));
    let response = ui.interact(row, Id::new("update-offer"), Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter()
        .rect_filled(row, ROW_RADIUS, ACCENT.gamma_multiply(0.14 + 0.08 * hover));
    let mark = pos2(row.left() + 24.0, row.center().y);
    if app.updating {
        egui::Spinner::new()
            .color(ACCENT)
            .paint_at(ui, Rect::from_center_size(mark, Vec2::splat(16.0)));
    } else {
        ui.painter()
            .text(mark, Align2::CENTER_CENTER, icon::ARROW_CIRCLE_UP, solid(19.0), ACCENT);
    }
    let text = if app.updating {
        "Updating".to_owned()
    } else {
        format!("Update to {version}")
    };
    label(
        ui,
        pos2(row.left() + 48.0, row.center().y),
        Align2::LEFT_CENTER,
        &text,
        medium(13.5),
        TEXT,
        row.width() - 60.0,
    );
    describe(&response, &text);
    if response.clicked() {
        out.push(Action::GetUpdate);
    }
}

fn account(app: &App, ui: &Ui, foot: Rect, out: &mut Vec<Action>) {
    let rule = foot.x_range().shrink(BAR_MARGIN);
    ui.painter().hline(rule, foot.top(), Stroke::new(1.0, veil(0.07)));
    let mut row = foot.shrink2(vec2(12.0, 8.0));
    let slot = Rect::from_center_size(pos2(foot.right() - PANEL_TOGGLE_INSET, row.center().y), Vec2::splat(34.0));
    let tone = if *app.route() == Route::Settings { ACCENT } else { MUTED };
    if icon_button(ui, slot, Id::new("settings"), icon::GEAR_SIX, glyph(17.0), tone, "Settings").clicked() {
        out.push(Action::Go(Route::Settings));
    }
    row.max.x -= 38.0;
    let avatar = Rect::from_center_size(pos2(row.left() + 25.0, row.center().y), Vec2::splat(34.0));
    let (left, mid) = (avatar.right() + 12.0, row.center().y);
    match &app.saved.account {
        Some(account) => {
            let width = row.right() - left - 44.0;
            let switchable = app.accounts.len() > 1;
            if switchable {
                let area = Rect::from_min_max(row.min, pos2(row.right() - 40.0, row.bottom()));
                let response = ui.interact(area, Id::new("switch-account"), Sense::click());
                let hover = hover_of(ui, &response);
                ui.painter().rect_filled(area, ROW_RADIUS, veil(0.05 * hover));
                describe(&response, "Switch channel");
                egui::Popup::menu(&response).gap(4.0).align(egui::RectAlign::TOP_START).show(|ui| {
                    ui.set_width(MENU_WIDTH);
                    for channel in &app.accounts {
                        let chosen = channel.page == account.page;
                        let symbol = if chosen { icon::CHECK } else { "" };
                        let row = menu_row(ui, symbol, glyph(15.0), ACCENT, &channel.name);
                        row.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, &channel.name));
                        if row.clicked() && !chosen {
                            out.push(Action::SwitchAccount(channel.clone()));
                        }
                    }
                });
            }
            artwork(ui, &app.art, &account.photo, avatar, 17.0);
            label(
                ui,
                pos2(left, mid - 9.0),
                Align2::LEFT_CENTER,
                &account.name,
                medium(13.5),
                TEXT,
                width,
            );
            label(
                ui,
                pos2(left, mid + 9.0),
                Align2::LEFT_CENTER,
                if switchable { "Switch channel" } else { "Signed in" },
                sans(12.0),
                MUTED,
                width,
            );
            let slot = Rect::from_center_size(pos2(row.right() - 20.0, mid), Vec2::splat(34.0));
            if icon_button(ui, slot, Id::new("sign-out"), icon::SIGN_OUT, glyph(17.0), MUTED, "Sign out").clicked() {
                out.push(Action::SignOut);
            }
        }
        None => {
            let response = ui.interact(row, Id::new("sign-in"), Sense::click());
            let hover = hover_of(ui, &response);
            let width = row.right() - left - 8.0;
            ui.painter().rect_filled(row, ROW_RADIUS, veil(0.05 * hover));
            ui.painter()
                .circle_filled(avatar.center(), avatar.width() / 2.0, veil(0.08 + 0.04 * hover));
            ui.painter().text(
                avatar.center(),
                Align2::CENTER_CENTER,
                icon::USER,
                solid(17.0),
                MUTED.lerp_to_gamma(TEXT, hover),
            );
            focus_ring(ui, &response, row, ROW_RADIUS);
            label(ui, pos2(left, mid - 9.0), Align2::LEFT_CENTER, "Sign in", medium(13.5), TEXT, width);
            label(
                ui,
                pos2(left, mid + 9.0),
                Align2::LEFT_CENTER,
                "Mixes and playlists",
                sans(12.0),
                MUTED,
                width,
            );
            describe(&response, "Sign in");
            if response.clicked() {
                out.push(Action::OpenSignIn);
            }
        }
    }
}

fn sign_in_dialog(app: &mut App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(sign_in) = &mut app.sign_in else { return };
    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(30));
    let modal = egui::Modal::new(Id::new("sign-in-dialog"))
        .frame(frame)
        .backdrop_color(shade(0.6))
        .show(ctx, |ui| {
            ui.set_width(430.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 44.0), Sense::hover());
            ui.painter()
                .text(head.left_center(), Align2::LEFT_CENTER, "Sign in", display(38.0), TEXT);
            let slot = Rect::from_center_size(pos2(head.right() - 16.0, head.center().y), Vec2::splat(34.0));
            let closed = icon_button(ui, slot, Id::new("sign-in-close"), icon::X, glyph(16.0), MUTED, "Close").clicked();
            ui.add_space(8.0);
            paragraph(ui, "Your own home feed and playlists from YouTube Music.", sans(14.0), MUTED, 2);
            ui.add_space(24.0);

            let (row, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
            if pill(ui, row.min, Id::new("sign-in-browser"), icon::GLOBE, "Continue in browser", true).clicked() && !sign_in.busy {
                out.push(Action::BrowserSignIn);
            }
            ui.add_space(12.0);
            paragraph(
                ui,
                "Opens a separate Chrome, Edge, Brave, Firefox or a similar browser window. Sign in to Google there and it closes by itself.",
                sans(13.0),
                MUTED,
                3,
            );
            ui.add_space(22.0);

            eyebrow(ui, "Or paste your cookie (harder)", 0.0);
            let steps = [
                "1.  Open a private window, go to music.youtube.com and sign in.",
                "2.  Press F12, open Network and click a request to music.youtube.com.",
                "3.  Copy the whole cookie value under Request Headers, paste it here, then close that window without signing out.",
            ];
            for step in steps {
                paragraph(ui, step, sans(13.0), MUTED, 2);
                ui.add_space(5.0);
            }
            ui.add_space(7.0);
            let background = ui.painter().add(Shape::Noop);
            let field = egui::ScrollArea::vertical().max_height(74.0).auto_shrink(false).show(ui, |ui| {
                let edit = egui::TextEdit::multiline(&mut sign_in.cookie)
                    .frame(false)
                    .margin(Margin::same(10))
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .font(FontId::monospace(11.5))
                    .text_color(TEXT)
                    .hint_text(RichText::new("SID=...; SAPISID=...; LOGIN_INFO=...").color(FAINT));
                ui.add(edit);
            });
            ui.painter().set(
                background,
                RectShape::new(field.inner_rect, 10.0, veil(0.06), Stroke::new(1.0, veil(0.08)), StrokeKind::Inside),
            );
            ui.add_space(14.0);
            let (row, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
            if pill(
                ui,
                row.min,
                Id::new("sign-in-cookie"),
                icon::CLIPBOARD_TEXT,
                "Use this cookie",
                false,
            )
            .clicked()
                && !sign_in.busy
            {
                out.push(Action::CookieSignIn);
            }

            if !sign_in.status.is_empty() {
                ui.add_space(18.0);
                let indent = if sign_in.busy { 26.0 } else { 0.0 };
                let status = fit(ui, &sign_in.status, medium(13.0), TEXT, width - indent, 3);
                let (row, _) = ui.allocate_exact_size(vec2(width, status.size().y.max(18.0)), Sense::hover());
                if sign_in.busy {
                    egui::Spinner::new()
                        .color(ACCENT)
                        .paint_at(ui, Rect::from_min_size(row.min + vec2(0.0, 1.0), Vec2::splat(16.0)));
                }
                ui.painter().galley(row.min + vec2(indent, 0.0), status, TEXT);
            }
            ui.add_space(20.0);
            paragraph(ui, crate::auth::SESSION_KEPT, sans(12.0), FAINT, 2);
            closed
        });
    if modal.inner || modal.should_close() {
        out.push(Action::CloseSignIn);
    }
    browser_picker(app, ctx, out);
}

fn browser_picker(app: &App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(sign_in) = app.sign_in.as_ref().filter(|sign_in| sign_in.picking) else {
        return;
    };
    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(26));
    let modal = egui::Modal::new(Id::new("browser-picker"))
        .frame(frame)
        .backdrop_color(shade(0.5))
        .show(ctx, |ui| {
            ui.set_width(340.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
            ui.painter()
                .text(head.left_center(), Align2::LEFT_CENTER, "Choose a browser", display(30.0), TEXT);
            let slot = Rect::from_center_size(pos2(head.right() - 16.0, head.center().y), Vec2::splat(34.0));
            let closed = icon_button(ui, slot, Id::new("browser-picker-close"), icon::X, glyph(16.0), MUTED, "Close").clicked();
            ui.add_space(16.0);
            for (index, browser) in sign_in.browsers.iter().enumerate() {
                let (row, _) = ui.allocate_exact_size(vec2(width, 56.0), Sense::hover());
                let last_used = browser.name == app.saved.browser;
                if browser_tile(ui, row.min, width, browser.name, last_used).clicked() {
                    out.push(Action::PickBrowser(index));
                }
                ui.add_space(8.0);
            }
            closed
        });
    if modal.inner || modal.should_close() {
        out.push(Action::ClosePicker);
    }
}

fn browser_tile(ui: &Ui, at: Pos2, width: f32, name: &str, last_used: bool) -> Response {
    let rect = Rect::from_min_size(at, vec2(width, 56.0));
    let response = ui.interact(rect, Id::new(("browser-tile", name)), Sense::click());
    let hover = hover_of(ui, &response);
    let body = if response.is_pointer_button_down_on() {
        rect.shrink(1.0)
    } else {
        rect
    };
    ui.painter().rect_filled(body, 14.0, veil(0.06 + 0.06 * hover));
    let logo = Rect::from_center_size(pos2(rect.left() + 32.0, rect.center().y), Vec2::splat(28.0));
    browser_logo(ui, name, logo, TEXT);
    label(
        ui,
        pos2(rect.left() + 62.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        medium(14.5),
        TEXT,
        width - 170.0,
    );
    if last_used {
        label(
            ui,
            pos2(rect.right() - 18.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "Last used",
            sans(12.0),
            MUTED,
            90.0,
        );
    }
    describe(&response, name);
    response
}

fn logo_bytes(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "Chrome" => include_bytes!("../assets/browsers/chrome.png"),
        "Brave" | "Brave Origin" => include_bytes!("../assets/browsers/brave.png"),
        "Opera GX" => include_bytes!("../assets/browsers/operagx.png"),
        "Firefox" => include_bytes!("../assets/browsers/firefox.png"),
        "LibreWolf" => include_bytes!("../assets/browsers/librewolf.png"),
        "Zen" => include_bytes!("../assets/browsers/zen.png"),
        "Floorp" => include_bytes!("../assets/browsers/floorp.png"),
        _ => return None,
    })
}

fn browser_logo(ui: &Ui, name: &str, rect: Rect, ink: Color32) {
    let key = Id::new(("browser-logo", name));
    let cached = ui.ctx().data(|data| data.get_temp::<egui::TextureHandle>(key));
    let texture = cached.or_else(|| {
        let decoded = image::load_from_memory(logo_bytes(name)?).ok()?.to_rgba8();
        let size = [decoded.width() as usize, decoded.height() as usize];
        let handle = ui.ctx().load_texture(
            name,
            egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw()),
            egui::TextureOptions::LINEAR,
        );
        ui.ctx().data_mut(|data| data.insert_temp(key, handle.clone()));
        Some(handle)
    });
    match texture {
        Some(texture) => egui::Image::from_texture((texture.id(), rect.size())).tint(ink).paint_at(ui, rect),
        None => drop(
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, icon::GLOBE, solid(24.0), ink),
        ),
    }
}

fn queue_panel(app: &App, ui: &mut Ui, resizable: bool, out: &mut Vec<Action>) {
    let area = ui.max_rect();
    if resizable {
        let edge = Rect::from_min_max(pos2(area.left() - 3.0, area.top()), pos2(area.left() + 4.0, area.bottom()));
        let resize = ui.interact(edge, Id::new("queue-resize"), Sense::click_and_drag());
        if resize.hovered() || resize.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resize.dragged()
            && let Some(pointer) = ui.ctx().pointer_interact_pos()
        {
            out.push(Action::QueueWidth(ui.ctx().content_rect().right() - pointer.x));
        }
        if resize.double_clicked() {
            out.push(Action::QueueWidth(QUEUE_WIDTH_DEFAULT));
        }
    }
    queue_contents(app, ui, if resizable { PANEL } else { BASE }, out);
    let collapse_slot = panel_toggle_slot(area.top(), ui.ctx().content_rect().right());
    if panel_toggle(
        ui,
        collapse_slot,
        Id::new("queue-collapse"),
        icon::CARET_LINE_RIGHT,
        "Hide now playing panel",
    )
    .clicked()
    {
        out.push(Action::ToggleQueue);
    }
}

fn queue_contents(app: &App, ui: &mut Ui, floor: Color32, out: &mut Vec<Action>) {
    let area = ui.max_rect();
    let cover = app.now_playing().map(|item| app.saved.covers.of(item));
    let tint = cover
        .and_then(|cover| app.art.get(ui.ctx(), cover, BAR_ART))
        .map(|picture| picture.tint);
    let glow = mood(
        ui,
        "queue-glow",
        tint,
        floor,
        if floor == BASE { AMBIENT_LUMINANCE } else { SIDE_LUMINANCE },
    );
    let haze = Rect::from_min_size(area.min, vec2(area.width(), AMBIENT_HEIGHT.min(area.height())));
    wash(ui.painter(), haze, glow, floor);
    ui.painter().vline(area.left() + 0.5, area.y_range(), Stroke::new(1.0, veil(0.06)));
    let Some(item) = app.now_playing() else {
        Frame::new().inner_margin(Margin::same(20)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            message(
                ui,
                icon::VINYL_RECORD,
                "Nothing playing",
                "Pick a song and the queue lines up here.",
            );
        });
        return;
    };
    let header = Margin {
        left: 20,
        right: 20,
        top: 21,
        bottom: 0,
    };
    Frame::new().inner_margin(header).show(ui, |ui| {
        ui.set_width(ui.available_width());
        eyebrow(ui, "Now playing", 0.0);
        let (head, cover) = ui.allocate_exact_size(vec2(ui.available_width(), QUEUE_ART), Sense::click());
        let art = Rect::from_min_size(head.min, Vec2::splat(QUEUE_ART));
        let spinning = ui.ctx().animate_bool_with_time(Id::new("queue-record"), app.playing(), 0.3);
        sleeved_record(ui, art, RECORD_PEEK * spinning);
        artwork(ui, &app.art, app.saved.covers.of(item), art, ART_RADIUS);
        let lift = hover_of(ui, &cover);
        ui.painter().rect_filled(art, ART_RADIUS, shade(0.4 * lift));
        ui.painter().text(
            art.center(),
            Align2::CENTER_CENTER,
            icon::ARROWS_OUT_SIMPLE,
            glyph(22.0),
            TEXT.gamma_multiply(lift),
        );
        describe(&cover, "Now playing");
        if cover.clicked() {
            out.push(Action::Expand(true));
        }
        let left = art.right() + RECORD_PEEK + 14.0;
        let title = fit(ui, &item.title, display(25.0), TEXT, head.right() - left, 2);
        let top = head.center().y - (title.size().y + 22.0) / 2.0;
        let below = pos2(left, top + title.size().y + 12.0);
        ui.painter().galley(pos2(left, top), title, TEXT);
        byline(ui, out, item, Id::new("queue-artist"), below, sans(13.0), head.right() - left);
    });
    ui.add_space(26.0);
    let rows = Margin {
        left: 20,
        right: 20,
        top: 0,
        bottom: 20,
    };
    egui::ScrollArea::vertical()
        .id_salt("queue-rows")
        .auto_shrink(false)
        .show(ui, |ui| {
            Frame::new().inner_margin(rows).show(ui, |ui| {
                ui.set_width(ui.available_width());
                queue_rows(app, ui, true, out);
            });
        });
}

fn tab(ui: &Ui, at: Pos2, text: &str, active: bool) -> Response {
    let galley = fit(ui, text, display(23.0), TEXT, 160.0, 1);
    let rect = Rect::from_min_size(at, vec2(galley.size().x + 24.0, 36.0));
    let response = ui.interact(rect, Id::new(("tab", text)), Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.06 * hover));
    let ink = if active { TEXT } else { MUTED.lerp_to_gamma(TEXT, hover) };
    centered_galley(ui, rect, galley, ink);
    if active {
        let line = Rect::from_min_max(rect.left_bottom() + vec2(12.0, -2.0), rect.right_bottom() - vec2(12.0, 0.0));
        ui.painter().rect_filled(line, 1.0, ACCENT);
    }
    describe(&response, text);
    response
}

fn lyric_heights_key(track: Option<&str>, width: i32, romanized: bool, translated_into: Option<&str>, lines: usize) -> Id {
    Id::new(("lyrics-heights", track, width, romanized, translated_into, lines))
}

fn lyrics_view(app: &App, ui: &mut Ui, out: &mut Vec<Action>) {
    let lyrics = match app.lyrics.as_ref().map(|(_, words)| words) {
        Some(Words::Ready(lyrics)) => lyrics,
        Some(Words::Missing) => {
            message(
                ui,
                icon::SUBTITLES,
                "No lyrics for this song",
                "YouTube Music and lrclib do not have them yet.",
            );
            return;
        }
        Some(Words::Failed) => {
            message(ui, icon::WARNING_CIRCLE, "Lyrics did not load", "Open this tab again to retry.");
            return;
        }
        Some(Words::Loading) | None => {
            let pulse = veil(0.05 + 0.025 * (ui.input(|input| input.time) * 3.2).sin() as f32);
            ui.ctx().request_repaint_after(Duration::from_millis(60));
            for share in [0.7, 0.9, 0.55, 0.8, 0.65, 0.4] {
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                let bar = Rect::from_min_size(row.min + vec2(0.0, 10.0), vec2(row.width() * share, 20.0));
                ui.painter().rect_filled(bar, 6.0, pulse);
            }
            return;
        }
    };
    let position = app.player.position_ms();
    let sung = lyrics
        .synced
        .then(|| lyrics.lines.iter().rposition(|(start, _)| *start <= position))
        .flatten();
    let follow = Id::new("lyrics-follow");
    let moved = ui.data(|data| data.get_temp::<Option<usize>>(follow)) != Some(sung);
    ui.data_mut(|data| data.insert_temp(follow, sung));
    let width = ui.available_width();
    let track_key = Id::new(app.lyrics.as_ref().map(|(track, _)| track.as_str()));
    let manual_id = Id::new("lyrics-manual");
    let view = ui
        .data(|data| data.get_temp::<Rect>(Id::new("lyrics-body")))
        .unwrap_or_else(|| ui.clip_rect());
    let scrolling = ui.rect_contains_pointer(view) && ui.input(|input| input.raw_scroll_delta.y != 0.0);
    let on_scrollbar = ui.input(|input| {
        input.pointer.primary_down()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|at| view.contains(at) && at.x > view.right() - 16.0)
    });
    if (scrolling || on_scrollbar) && lyrics.synced {
        ui.data_mut(|data| data.insert_temp(manual_id, Some(track_key)));
    }
    let manual = ui.data(|data| data.get_temp::<Option<Id>>(manual_id)) == Some(Some(track_key));
    let romanized = app.saved.lyrics_romanized;
    if lyrics.romanized.iter().any(Option::is_some) && switch_row(ui, vec2(width, 38.0), icon::TRANSLATE, "Show romanization", romanized) {
        out.push(Action::RomanizeLyrics(!romanized));
    }
    let translated = app.saved.lyrics_translated;
    if !app.translation_key.is_empty() {
        if switch_row(ui, vec2(width, 38.0), icon::GLOBE, "Show translation", translated) {
            out.push(Action::TranslateLyrics(!translated));
        }
        let status = match &app.translation {
            Some((_, _, Translation::Loading)) if translated => Some("Translating...".to_owned()),
            Some((_, _, Translation::Failed(failure))) if translated => Some(failure.message()),
            _ => None,
        };
        if let Some(status) = status {
            ui.add_space(2.0);
            paragraph(ui, &status, sans(12.0), MUTED, 3);
            ui.add_space(6.0);
        }
    }
    let (language, translations) = match &app.translation {
        Some((_, language, Translation::Ready(lines))) if translated && !app.translation_key.is_empty() => {
            (Some(language.as_str()), Some(lines))
        }
        _ => (None, None),
    };
    let sense = if lyrics.synced { Sense::click() } else { Sense::hover() };
    let heights_key = lyric_heights_key(
        app.lyrics.as_ref().map(|(track, _)| track.as_str()),
        width as i32,
        romanized,
        language,
        lyrics.lines.len(),
    );
    let known: Option<Vec<f32>> = ui.data(|data| data.get_temp(heights_key));
    let mut measured = Vec::with_capacity(lyrics.lines.len());
    for (index, (start, line)) in lyrics.lines.iter().enumerate() {
        if line.is_empty() {
            ui.add_space(18.0);
            measured.push(0.0);
            continue;
        }
        let layout = |ui: &Ui| {
            let galley = fit(ui, line, bold(LYRIC_SIZE), TEXT, width, 4);
            let reading = lyrics
                .romanized
                .get(index)
                .and_then(Option::as_deref)
                .filter(|_| romanized)
                .map(|reading| fit(ui, reading, sans(15.0), TEXT, width, 3));
            let meaning = translations
                .and_then(|lines| lines.get(index))
                .and_then(Option::as_deref)
                .map(|meaning| fit(ui, meaning, sans(15.0), TEXT, width, 3));
            let height = galley.size().y
                + reading.as_ref().map_or(0.0, |reading| reading.size().y + 2.0)
                + meaning.as_ref().map_or(0.0, |meaning| meaning.size().y + 2.0)
                + 14.0;
            (galley, reading, meaning, height)
        };
        let remembered = known.as_ref().and_then(|heights| heights.get(index)).copied();
        let (rect, response, parts) = match remembered {
            Some(height) => {
                let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
                let parts = ui.is_rect_visible(rect).then(|| layout(ui));
                (rect, response, parts)
            }
            None => {
                let parts = layout(ui);
                let (rect, response) = ui.allocate_exact_size(vec2(width, parts.3), sense);
                (rect, response, Some(parts))
            }
        };
        measured.push(rect.height());
        let current = sung == Some(index);
        if current && moved && !manual {
            let lower = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y + view.height() * 0.24));
            ui.scroll_to_rect(lower, Some(Align::Center));
        }
        let Some((galley, reading, meaning, _)) = parts else { continue };
        let line_height = galley.size().y;
        let reading_height = reading.as_ref().map_or(0.0, |reading| reading.size().y + 2.0);
        let lit = ui
            .ctx()
            .animate_bool_with_time(response.id.with("lit"), current || !lyrics.synced, 0.25);
        let hover = hover_of(ui, &response);
        let edge = ((rect.center().y - view.top()) / LYRIC_FADE).min((view.bottom() - rect.center().y) / LYRIC_FADE);
        let ink = TEXT.gamma_multiply((LYRIC_DIM + (1.0 - LYRIC_DIM) * lit.max(0.5 * hover)) * edge.clamp(0.0, 1.0));
        ui.painter().galley_with_override_text_color(rect.min + vec2(0.0, 7.0), galley, ink);
        if let Some(reading) = reading {
            let tone = ink.gamma_multiply(0.7);
            ui.painter()
                .galley_with_override_text_color(rect.min + vec2(0.0, 9.0 + line_height), reading, tone);
        }
        if let Some(meaning) = meaning {
            let tone = ink.gamma_multiply(0.7);
            let below = 9.0 + line_height + reading_height;
            ui.painter()
                .galley_with_override_text_color(rect.min + vec2(0.0, below), meaning, tone);
        }
        if lyrics.synced {
            point_at(&response);
        }
        if response.clicked() {
            ui.data_mut(|data| data.insert_temp(manual_id, None::<Id>));
            out.push(Action::Seek(*start));
        }
    }
    if known.is_none() {
        ui.data_mut(|data| data.insert_temp(heights_key, measured));
    }
    if manual && lyrics.synced && sung.is_some() {
        let size = vec2(156.0, 36.0);
        let pill = Rect::from_center_size(pos2(view.center().x, view.bottom() - 16.0 - size.y / 2.0), size);
        let response = ui.interact(pill, Id::new("lyrics-resume"), Sense::click());
        let hover = hover_of(ui, &response);
        let painter = ui.painter();
        painter.add(
            Shadow {
                offset: [0, 4],
                blur: 14,
                spread: 0,
                color: shade(0.5),
            }
            .as_shape(pill, 18.0),
        );
        painter.rect_filled(pill, 18.0, FLOATING.lerp_to_gamma(Color32::WHITE, 0.06 * hover));
        painter.rect_stroke(pill, 18.0, Stroke::new(1.0, veil(0.12)), StrokeKind::Inside);
        painter.text(
            pill.center() + vec2(8.0, 0.0),
            Align2::CENTER_CENTER,
            "Follow lyrics",
            medium(13.5),
            TEXT,
        );
        painter.text(
            pill.left_center() + vec2(18.0, 0.0),
            Align2::CENTER_CENTER,
            icon::CARET_DOWN,
            glyph(14.0),
            ACCENT,
        );
        point_at(&response);
        describe(&response, "Follow lyrics");
        if response.clicked() {
            ui.data_mut(|data| {
                data.insert_temp(manual_id, None::<Id>);
                data.remove_temp::<Option<usize>>(follow);
            });
            ui.ctx().request_repaint();
        }
    }
    ui.add_space(12.0);
    paragraph(ui, &lyrics.source, sans(12.0), FAINT, 2);
    let next = sung.map_or(0, |index| index + 1);
    if let (true, Some((start, _))) = (lyrics.synced && app.playing(), lyrics.lines.get(next)) {
        let wait = start.saturating_sub(position).max(30);
        ui.ctx().request_repaint_after(Duration::from_millis(wait));
    }
}

fn queue_cover(slot: Rect) -> Rect {
    Rect::from_min_size(pos2(slot.left(), slot.center().y - 20.0), Vec2::splat(40.0))
}

fn queue_row(ui: &Ui, art: &Art, cover: &str, title: &str, slot: Rect, hover: f32, ink: Color32) -> (Pos2, f32) {
    ui.painter()
        .rect_filled(slot.expand2(vec2(8.0, 0.0)), ROW_RADIUS, veil(0.06 * hover));
    let frame = queue_cover(slot);
    artwork(ui, art, cover, frame, 5.0);
    let (left, width) = (frame.right() + 12.0, slot.right() - frame.right() - 44.0);
    label(
        ui,
        pos2(left, slot.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        medium(13.5),
        ink,
        width,
    );
    (pos2(left, slot.center().y + 9.0), width)
}

fn queue_rows(app: &App, ui: &mut Ui, heading: bool, out: &mut Vec<Action>) -> bool {
    let queue = &app.saved.queue;
    if queue.is_empty() {
        return false;
    }
    let current = app.saved.current.filter(|current| *current < queue.len());
    let upcoming = current.map_or(0, |current| current + 1);
    if heading {
        eyebrow(ui, "Queue", 0.0);
    }
    let pointer = ui.ctx().pointer_interact_pos();
    let grab = Id::new("queue-grab");
    let carrying = Id::new(("queue-carrying", heading));
    let count = queue.len();
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), count as f32 * QUEUE_ROW), Sense::hover());
    let slot_of = |index: usize| Rect::from_min_size(area.min + vec2(0.0, index as f32 * QUEUE_ROW), vec2(area.width(), QUEUE_ROW));
    let clip = ui.clip_rect();
    let first = (((clip.top() - area.top()) / QUEUE_ROW).floor().max(0.0) as usize).min(count);
    let last = (((clip.bottom() - area.top()) / QUEUE_ROW).ceil().max(0.0) as usize).min(count);
    let held_index = ui.data(|data| data.get_temp::<usize>(carrying)).filter(|index| *index < count);
    let visible = first.saturating_sub(1)..(last + 1).min(count);
    let rows: Vec<(usize, Rect, Response)> = visible
        .clone()
        .chain(held_index.filter(|index| !visible.contains(index)))
        .map(|index| {
            let sense = if index >= upcoming {
                Sense::click_and_drag()
            } else {
                Sense::click()
            };
            let slot = slot_of(index);
            (index, slot, ui.interact(slot, ui.id().with(("queue-row", index)), sense))
        })
        .collect();
    if let Some(current) = current {
        let seen = Id::new(("queue-scrolled", heading));
        let playing = &queue[current].video_id;
        if ui.data(|data| data.get_temp::<String>(seen)).as_ref() != Some(playing) {
            ui.data_mut(|data| data.insert_temp(seen, playing.clone()));
            ui.scroll_to_rect(slot_of(current), Some(Align::TOP));
        }
    }
    let carried = rows
        .iter()
        .find(|(.., row)| row.dragged() || row.drag_stopped())
        .map(|(index, ..)| *index);
    if let Some((index, slot, _)) = rows.iter().find(|(.., row)| row.drag_started())
        && let Some(pointer) = pointer
    {
        ui.data_mut(|data| {
            data.insert_temp(grab, pointer.y - slot.top());
            data.insert_temp(carrying, *index);
        });
    }
    if rows.iter().any(|(.., row)| row.drag_stopped()) || (held_index.is_some() && carried.is_none()) {
        ui.data_mut(|data| data.remove_temp::<usize>(carrying));
    }
    let held = ui.data(|data| data.get_temp::<f32>(grab)).unwrap_or(QUEUE_ROW / 2.0);
    let moving = carried.zip(pointer).filter(|_| upcoming < count).map(|(from, pointer)| {
        let lifted = pointer.y - held;
        let first = slot_of(upcoming).top();
        let over = ((lifted + QUEUE_ROW / 2.0 - first) / QUEUE_ROW).floor().max(0.0) as usize;
        (from, (upcoming + over).min(count - 1), lifted)
    });
    let glide = if moving.is_some() { 0.12 } else { 0.0 };
    for (index, slot, response) in &rows {
        let (index, slot) = (*index, *slot);
        let item = &queue[index];
        let aside = match moving {
            Some((from, to, _)) if from < index && index <= to => -QUEUE_ROW,
            Some((from, to, _)) if to <= index && index < from => QUEUE_ROW,
            _ => 0.0,
        };
        let aside = ui.ctx().animate_value_with_time(response.id.with("aside"), aside, glide);
        let slot = slot.translate(vec2(0.0, aside));
        if moving.is_some_and(|(from, ..)| from == index) || !ui.is_rect_visible(slot) {
            continue;
        }
        let hover = hover_of(ui, response);
        let is_current = current == Some(index);
        let mut row = ui.new_child(UiBuilder::new().id_salt(index).max_rect(slot));
        if index < upcoming && !is_current {
            row.set_opacity(0.55);
        }
        if is_current {
            ui.painter()
                .rect_filled(slot.expand2(vec2(8.0, 0.0)), ROW_RADIUS, ACCENT.gamma_multiply(0.14 + 0.08 * hover));
        }
        let ink = if is_current { playing_ink() } else { TEXT };
        let (below, width) = queue_row(&row, &app.art, app.saved.covers.of(item), &item.title, slot, hover, ink);
        if is_current {
            ui.painter().rect_filled(queue_cover(slot), 5.0, shade(0.6));
            bars(ui, queue_cover(slot).center(), false);
        } else {
            cue(&row, queue_cover(slot), hover);
        }
        byline(&row, out, item, response.id.with("artist"), below, sans(12.5), width);
        describe(response, &item.title);
        if hover > 0.0 && !is_current {
            let close = Rect::from_center_size(pos2(slot.right() - 12.0, slot.center().y), Vec2::splat(28.0));
            let tone = MUTED.gamma_multiply(hover);
            if icon_button(
                ui,
                close,
                response.id.with("remove"),
                icon::X,
                glyph(13.0),
                tone,
                "Remove from queue",
            )
            .clicked()
            {
                out.push(Action::Remove(index));
            }
        }
        if response.clicked() && !is_current {
            out.push(Action::Jump(index));
        }
    }

    let Some((from, to, lifted)) = moving else { return true };
    let slot = slot_of(from);
    let Some((.., response)) = rows.iter().find(|(index, ..)| *index == from) else {
        return true;
    };
    if response.drag_stopped() {
        let gap = if to > from { to + 1 } else { to };
        out.push(Action::Move(from, gap));
        return true;
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    let lifted = slot.translate(vec2(0.0, lifted - slot.top()));
    let plate = lifted.expand2(vec2(8.0, 0.0));
    let layer = egui::LayerId::new(egui::Order::Tooltip, grab);
    let ghost = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(lifted));
    let shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: shade(0.5),
    };
    ghost.painter().add(shadow.as_shape(plate, ROW_RADIUS));
    ghost.painter().rect_filled(plate, ROW_RADIUS, FLOATING);
    let item = &queue[from];
    let (below, width) = queue_row(&ghost, &app.art, app.saved.covers.of(item), &item.title, lifted, 0.0, TEXT);
    label(&ghost, below, Align2::LEFT_CENTER, &item.subtitle, sans(12.5), MUTED, width);
    true
}

fn now_playing(app: &App, ui: &mut Ui, out: &mut Vec<Action>) -> Color32 {
    let area = ui.max_rect();
    let Some(item) = app.now_playing() else { return PANEL };
    let shown = entrance(ui, Id::new("now-playing"));
    ui.set_opacity(shown);
    let cover = app.saved.covers.of(item);
    let column = (area.width() * 0.32).clamp(320.0, 420.0);
    let stage = Rect::from_min_max(area.min, pos2(area.right() - column - 24.0, area.bottom()));
    let side = (stage.width() - 96.0).min(stage.height() - 230.0).clamp(120.0, STAGE_ART);
    let tint = |size: f32| app.art.get(ui.ctx(), cover, size).map(|picture| picture.tint);
    let stage_tint = tint(side).or_else(|| tint(BAR_ART));
    let glow = mood(ui, "stage", stage_tint, PANEL, STAGE_LUMINANCE);
    let halo = mood(ui, "stage-halo", stage_tint, PANEL, WASH_LUMINANCE);
    wash(ui.painter(), area, glow, PANEL);

    let close = Rect::from_center_size(area.min + vec2(44.0, 42.0), Vec2::splat(38.0));
    if icon_button(ui, close, Id::new("stage-close"), icon::CARET_DOWN, glyph(19.0), MUTED, "Collapse").clicked() {
        out.push(Action::Expand(false));
    }

    let text_width = (stage.width() - 64.0).min(side.max(440.0));
    let centered = |text: &str, font: FontId, color: Color32, rows: usize| {
        let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.halign = Align::Center;
        job.wrap = TextWrapping {
            max_width: text_width,
            max_rows: rows,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        ui.painter().layout_job(job)
    };
    let artist = centered(&item.subtitle, sans(16.0), MUTED, 1);
    let room = stage.height() - side - artist.size().y - 110.0;
    let title = headline(ui, &item.title, text_width, room, |size| {
        centered(&item.title, display(size), TEXT, 2)
    });
    let block = side + 30.0 + title.size().y + 8.0 + artist.size().y;
    let top = (stage.center().y - block / 2.0).max(stage.top() + 56.0);
    let art = Rect::from_min_size(pos2(stage.center().x - side / 2.0, top), Vec2::splat(side));
    let shadow = Shadow {
        offset: [0, 22],
        blur: 56,
        spread: 0,
        color: shade(0.45),
    };
    let aura = Shadow {
        offset: [0, 0],
        blur: 255,
        spread: 60,
        color: halo,
    };
    ui.painter().add(aura.as_shape(art, 14.0));
    ui.painter().add(shadow.as_shape(art, 14.0));
    let spinning = ui.ctx().animate_bool_with_time(Id::new("stage-record"), app.playing(), 0.3);
    sleeved_record(ui, art, (side * 0.09).min(40.0) * spinning);
    artwork(ui, &app.art, cover, art, 14.0);
    let below = art.bottom() + 30.0;
    let lower = below + title.size().y + 8.0;
    ui.painter().galley(pos2(stage.center().x, below), title, TEXT);
    let origin = pos2(stage.center().x, lower);
    ui.painter().galley(origin, artist.clone(), MUTED);
    artist_links(ui, out, item, Id::new("stage-artist"), origin, &artist, &item.subtitle);

    let card = Rect::from_min_max(
        pos2(stage.right(), area.top() + 24.0),
        pos2(area.right() - 24.0, area.bottom() - 12.0),
    );
    ui.painter().rect_filled(card, SPREAD_RADIUS, shade(0.28));
    let lyrics = app.saved.lyrics_open;
    let mut at = card.min + vec2(14.0, 14.0);
    for (text, shows_lyrics) in [("Queue", false), ("Lyrics", true)] {
        let tab = tab(ui, at, text, lyrics == shows_lyrics);
        if tab.clicked() {
            out.push(Action::ShowLyrics(shows_lyrics));
        }
        at.x = tab.rect.right() + 6.0;
    }
    let body = Rect::from_min_max(pos2(card.left(), card.top() + 56.0), card.max);
    let side = if lyrics { 24 } else { 20 };
    let margin = Margin {
        left: side,
        right: side,
        top: 6,
        bottom: 14,
    };
    ui.data_mut(|data| data.insert_temp(Id::new("lyrics-body"), body));
    let mut list = ui.new_child(UiBuilder::new().id_salt("stage-card").max_rect(body));
    egui::ScrollArea::vertical()
        .id_salt(lyrics)
        .auto_shrink(false)
        .show(&mut list, |ui| {
            Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if lyrics {
                    lyrics_view(app, ui, out);
                } else if !queue_rows(app, ui, false, out) {
                    message(ui, icon::QUEUE, "Nothing queued", "Songs you add line up here.");
                }
            });
        });
    PANEL.lerp_to_gamma(glow, shown)
}

fn player_bar(app: &App, ui: &mut Ui, out: &mut Vec<Action>) -> Scrub {
    let bar = ui.max_rect();
    let mid = bar.center().y + 3.0;
    let duration = app.player.duration_ms();
    let item = app.now_playing();
    let cover = item.map(|item| app.saved.covers.of(item));
    let tint = cover
        .and_then(|cover| app.art.get(ui.ctx(), cover, BAR_ART))
        .map(|picture| picture.tint);
    wash(ui.painter(), bar, mood(ui, "bar-glow", tint, BAR_SURFACE, SIDE_LUMINANCE), PANEL);
    let glow = Rect::from_min_size(bar.min, vec2(BAR_GLOW_WIDTH.min(bar.width() * 0.45), bar.height()));
    let cast = mood(ui, "bar-cover", tint, BAR_SURFACE, WASH_LUMINANCE);
    fade_across(ui.painter(), glow, cast.gamma_multiply(0.65), Color32::TRANSPARENT);
    let backdrop = ui.interact(bar, Id::new("bar-backdrop"), Sense::CLICK);
    if backdrop.clicked() && item.is_some() {
        out.push(Action::Expand(!app.expanded));
    }

    let zone = Rect::from_min_size(bar.min, vec2(bar.width(), 12.0));
    let sense = if duration > 0 { Sense::click_and_drag() } else { Sense::hover() };
    let scrubber = ui.interact(zone, Id::new("scrubber"), sense);
    if duration > 0 {
        point_at(&scrubber);
    }
    let fraction_at = |pointer: Pos2| ((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
    let pointed = scrubber.interact_pointer_pos().map(fraction_at);
    let aimed = pointed.or(scrubber.hover_pos().map(fraction_at)).filter(|_| duration > 0);
    let mut position = app.player.position_ms().min(duration);
    if let (true, Some(fraction)) = (scrubber.dragged() || scrubber.is_pointer_button_down_on(), pointed) {
        position = (fraction * duration as f32) as u64;
    }
    if let (true, Some(fraction)) = (scrubber.clicked() || scrubber.drag_stopped(), pointed) {
        out.push(Action::Seek((fraction * duration as f32) as u64));
    }
    let steps = arrow_steps(ui, &scrubber);
    if steps != 0 && duration > 0 {
        out.push(Action::Seek(position.saturating_add_signed(steps * SEEK_STEP_MS).min(duration)));
    }
    scrubber.widget_info(|| WidgetInfo::slider(duration > 0, position as f64 / 1000.0, "Seek"));
    let scrub = Scrub {
        bar,
        idle: item.is_none(),
        played: if duration > 0 { position as f32 / duration as f32 } else { 0.0 },
        buffered: if item.is_some() { app.player.buffered() } else { 0.0 },
        hover: ui.ctx().animate_bool_with_time(
            scrubber.id,
            duration > 0 && (scrubber.hovered() || scrubber.dragged() || scrubber.has_focus()),
            HOVER_TIME,
        ),
        aim: aimed.map(|fraction| (fraction, (fraction * duration as f32) as u64)),
    };

    match item {
        Some(item) => {
            let art = Rect::from_min_size(pos2(bar.left() + BAR_MARGIN, mid - BAR_ART / 2.0), Vec2::splat(BAR_ART));
            let spinning = ui.ctx().animate_bool_with_time(Id::new("bar-record"), app.playing(), 0.3);
            sleeved_record(ui, art, BAR_RECORD_REST + (BAR_RECORD_OUT - BAR_RECORD_REST) * spinning);
            artwork(ui, &app.art, app.saved.covers.of(item), art, ART_RADIUS);
            let left = art.right() + BAR_RECORD_OUT + 12.0;
            let width = (bar.center().x - 142.0 - left - 78.0).max(60.0);
            let title = label(
                ui,
                pos2(left, mid - 11.0),
                Align2::LEFT_CENTER,
                &item.title,
                display(20.0),
                TEXT,
                width,
            );
            let reach = left + fit(ui, &item.subtitle, sans(12.5), MUTED, width, 1).size().x;
            let zone = Rect::from_min_max(art.min, pos2(title.right().max(reach), art.bottom()));
            let open = ui.interact(zone, Id::new("bar-now-playing"), Sense::click());
            let lift = hover_of(ui, &open);
            let symbol = if app.expanded { icon::CARET_DOWN } else { icon::CARET_UP };
            ui.painter().rect_filled(art, ART_RADIUS, shade(0.55 * lift));
            ui.painter()
                .text(art.center(), Align2::CENTER_CENTER, symbol, glyph(20.0), TEXT.gamma_multiply(lift));
            focus_ring(ui, &open, art, ART_RADIUS);
            describe(&open, "Now playing");
            if open.clicked() {
                out.push(Action::Expand(!app.expanded));
            }
            let below = pos2(left, mid + 12.0);
            let artist = byline(ui, out, item, Id::new("bar-artist"), below, sans(12.5), width);
            let liked = app.saved.liked.iter().any(|liked| liked.video_id == item.video_id);
            let slot = Rect::from_center_size(pos2(title.right().max(artist.right()) + 26.0, mid), Vec2::splat(34.0));
            let (font, color, hint) = if liked {
                (solid(17.0), ACCENT, "Remove from Liked songs")
            } else {
                (glyph(17.0), MUTED, "Add to Liked songs")
            };
            if icon_button(ui, slot, Id::new("bar-like"), icon::HEART, font, color, hint).clicked() {
                out.push(Action::Like(item.clone()));
            }
            let share = Rect::from_center_size(pos2(slot.center().x + 34.0, mid), Vec2::splat(34.0));
            if icon_button(
                ui,
                share,
                Id::new("bar-share"),
                icon::SHARE_NETWORK,
                glyph(16.0),
                MUTED,
                "Copy playback URL",
            )
            .clicked()
            {
                out.push(Action::Share(item.clone()));
            }
        }
        None => {
            let middle = pos2(bar.left() + BAR_MARGIN + BAR_ART / 2.0, mid);
            vinyl(ui, middle, BAR_ART / 2.0, ACCENT.lerp_to_gamma(PANEL, 0.3));
            let left = middle.x + BAR_ART / 2.0 + 16.0;
            let width = (bar.center().x - 170.0 - left).max(60.0);
            label(
                ui,
                pos2(left, mid - 11.0),
                Align2::LEFT_CENTER,
                "Nothing playing",
                display(20.0),
                MUTED,
                width,
            );
            label(
                ui,
                pos2(left, mid + 12.0),
                Align2::LEFT_CENTER,
                "Pick a cover to start",
                sans(12.5),
                FAINT,
                width,
            );
        }
    }

    let center = pos2(bar.center().x, mid);
    let active = item.is_some();
    let play = Rect::from_center_size(center, Vec2::splat(46.0));
    let sense = if active { Sense::click() } else { Sense::hover() };
    let toggle = ui.interact(play, Id::new("bar-play"), sense);
    let lift = if active { hover_of(ui, &toggle) } else { 0.0 };
    let failed = app.player.failed() && !app.player.loading();
    let busy = app.player.loading() && app.playing();
    let symbol = if busy {
        ""
    } else if failed {
        icon::ARROW_CLOCKWISE
    } else if app.playing() {
        icon::PAUSE
    } else {
        icon::PLAY
    };
    if active {
        let radius = (22.0 + lift) * press(ui, &toggle);
        let shadow = Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: shade(0.4),
        };
        let plate = Rect::from_center_size(center, Vec2::splat(2.0 * radius));
        ui.painter().add(shadow.as_shape(plate, radius));
        record(ui, center, radius, symbol, lift, 1.0);
        focus_ring(ui, &toggle, plate.expand(3.0), radius + 3.0);
    } else {
        ui.painter().circle(center, 22.0, veil(0.03), Stroke::new(1.0, veil(0.1)));
        ui.painter()
            .text(center, Align2::CENTER_CENTER, symbol, solid(19.0), FAINT.gamma_multiply(0.75));
    }
    if busy {
        egui::Spinner::new()
            .color(ON_ACCENT)
            .paint_at(ui, Rect::from_center_size(center, Vec2::splat(18.0)));
    }
    let name = if failed {
        "Could not play. Try again"
    } else if app.playing() {
        "Pause"
    } else {
        "Play"
    };
    if active {
        describe(&toggle, name);
        if toggle.on_hover_text(name).clicked() {
            out.push(Action::Toggle);
        }
    } else {
        toggle.widget_info(|| WidgetInfo::labeled(WidgetType::Button, false, name));
    }
    let around = |offset: f32, size: f32| Rect::from_center_size(center + vec2(offset, 0.0), Vec2::splat(size));
    for (offset, id, symbol, hint, action) in [
        (-56.0, "bar-previous", icon::SKIP_BACK, "Previous", Action::Previous),
        (56.0, "bar-next", icon::SKIP_FORWARD, "Next", Action::Next),
    ] {
        let slot = around(offset, 36.0);
        if !active {
            let response = ui.interact(slot, Id::new(id), Sense::hover());
            ui.painter().text(
                slot.center(),
                Align2::CENTER_CENTER,
                symbol,
                solid(18.0),
                FAINT.gamma_multiply(0.75),
            );
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, false, hint));
        } else if icon_button(ui, slot, Id::new(id), symbol, solid(18.0), TEXT, hint).clicked() {
            out.push(action);
        }
    }
    let shuffle = if app.saved.shuffle { ACCENT } else { MUTED };
    if icon_button(
        ui,
        around(-104.0, 34.0),
        Id::new("bar-shuffle"),
        icon::SHUFFLE,
        glyph(17.0),
        shuffle,
        "Shuffle",
    )
    .clicked()
    {
        out.push(Action::ToggleShuffle);
    }
    engaged(ui, around(-104.0, 34.0), app.saved.shuffle);
    let (symbol, repeat, hint) = match app.saved.repeat {
        Repeat::Off => (icon::REPEAT, MUTED, "Repeat"),
        Repeat::All => (icon::REPEAT, ACCENT, "Repeat one"),
        Repeat::One => (icon::REPEAT_ONCE, ACCENT, "Stop repeating"),
    };
    if icon_button(ui, around(104.0, 34.0), Id::new("bar-repeat"), symbol, glyph(17.0), repeat, hint).clicked() {
        out.push(Action::CycleRepeat);
    }
    engaged(ui, around(104.0, 34.0), app.saved.repeat != Repeat::Off);

    let mut right = bar.right() - BAR_MARGIN - 2.0;
    let volume = app.saved.volume;
    let track = Rect::from_min_max(pos2(right - VOLUME_WIDTH, mid - 10.0), pos2(right, mid + 10.0));
    let slider = ui.interact(track, Id::new("bar-volume"), Sense::click_and_drag());
    point_at(&slider);
    let grip = ui
        .ctx()
        .animate_bool_with_time(slider.id, slider.hovered() || slider.dragged() || slider.has_focus(), HOVER_TIME);
    let steps = arrow_steps(ui, &slider);
    if steps != 0 {
        out.push(Action::Volume(volume + steps as f32 * VOLUME_STEP));
    }
    if let (true, Some(pointer)) = (
        slider.dragged() || slider.is_pointer_button_down_on(),
        slider.interact_pointer_pos(),
    ) {
        out.push(Action::Volume((pointer.x - track.left()) / track.width()));
    }
    let wheel = ui.input(|input| input.smooth_scroll_delta.y);
    if slider.hovered() && wheel != 0.0 {
        out.push(Action::Volume(volume + wheel * 0.002));
    }
    let line = Rect::from_center_size(track.center(), vec2(track.width(), 3.0 + grip));
    let level = Rect::from_min_size(line.min, vec2(line.width() * volume, line.height()));
    ui.painter().rect_filled(line, 2.0, veil(0.14));
    ui.painter().rect_filled(level, 2.0, MUTED.lerp_to_gamma(ACCENT, grip));
    playhead(ui.painter(), pos2(level.right(), mid), grip, TEXT);
    let percent = format!("{:.0}%", volume * 100.0);
    let tip = pos2(level.right(), mid - 16.0);
    value_bubble(ui.ctx(), Id::new("volume-level"), tip, percent, grip);
    slider.widget_info(|| WidgetInfo::slider(true, volume as f64, "Volume"));
    right -= VOLUME_WIDTH + 24.0;

    let symbol = if volume == 0.0 {
        icon::SPEAKER_X
    } else if volume < 0.5 {
        icon::SPEAKER_LOW
    } else {
        icon::SPEAKER_HIGH
    };
    let memory = Id::new("volume-before-mute");
    if icon_button(
        ui,
        Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)),
        Id::new("bar-mute"),
        symbol,
        glyph(18.0),
        MUTED,
        "Mute",
    )
    .clicked()
    {
        let restored = ui.data(|data| data.get_temp::<f32>(memory)).unwrap_or(0.8);
        ui.data_mut(|data| data.insert_temp(memory, if volume > 0.0 { volume } else { 0.8 }));
        out.push(Action::Volume(if volume > 0.0 { 0.0 } else { restored }));
    }
    right -= 38.0;
    let queue_open = app.queue_shown() && !queue_dismissed(ui.ctx());
    let queue = if queue_open { ACCENT } else { MUTED };
    if icon_button(
        ui,
        Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)),
        Id::new("bar-queue"),
        icon::QUEUE,
        glyph(18.0),
        queue,
        "Queue",
    )
    .clicked()
    {
        toggle_queue(ui.ctx(), out);
    }
    engaged(ui, Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)), queue_open);
    right -= 38.0;
    let singing = app.expanded && app.saved.lyrics_open;
    if icon_button(
        ui,
        Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)),
        Id::new("bar-lyrics"),
        icon::SUBTITLES,
        glyph(18.0),
        if singing { ACCENT } else { MUTED },
        "Lyrics",
    )
    .clicked()
    {
        out.push(Action::ShowLyrics(true));
        out.push(Action::Expand(!singing));
    }
    engaged(ui, Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)), singing);
    right = sleep_button(app, ui, right - 21.0, mid, out) - 13.0;
    if duration > 0 {
        let total = ui.painter().layout_no_wrap(format!("  /  {}", clock(duration)), sans(12.5), MUTED);
        let elapsed = ui.painter().layout_no_wrap(clock(position), medium(12.5), TEXT);
        let start = right - total.size().x - elapsed.size().x;
        if start > center.x + BAR_CENTER_CLEARANCE {
            let split = right - total.size().x;
            ui.painter().galley(pos2(start, mid - elapsed.size().y / 2.0), elapsed, TEXT);
            ui.painter().galley(pos2(split, mid - total.size().y / 2.0), total, MUTED);
        }
    }
    scrub
}

fn engaged(ui: &Ui, slot: Rect, on: bool) {
    if on {
        ui.painter().circle_filled(slot.center_bottom() - vec2(0.0, 3.5), 1.5, ACCENT);
    }
}

fn sleep_button(app: &App, ui: &mut Ui, edge: f32, mid: f32, out: &mut Vec<Action>) -> f32 {
    let minutes = app.sleep.minutes_left(Instant::now());
    let armed = app.sleep != Sleep::Off;
    let badge = minutes.map(|minutes| ui.painter().layout_no_wrap(minutes.to_string(), medium(12.5), ACCENT));
    let width = 34.0 + badge.as_ref().map_or(0.0, |badge| badge.size().x + 2.0);
    let slot = Rect::from_min_size(pos2(edge - width, mid - 17.0), vec2(width, 34.0));
    let response = ui.interact(slot, Id::new("bar-sleep"), Sense::click());
    let hover = hover_of(ui, &response);
    let squeeze = press(ui, &response);
    ui.painter().rect_filled(scaled(slot, squeeze), 17.0, veil(0.09 * hover));
    let tint = if armed { ACCENT } else { MUTED.lerp_to_gamma(TEXT, hover) };
    let symbol = if armed { icon::MOON_STARS } else { icon::MOON };
    pressed_symbol(ui, pos2(slot.left() + 17.0, mid), symbol, glyph(18.0), tint, squeeze);
    if let Some(badge) = badge {
        ui.painter()
            .galley(pos2(slot.left() + 31.0, mid - badge.size().y / 2.0), badge, ACCENT);
    }
    focus_ring(ui, &response, slot, 17.0);
    describe(&response, "Sleep timer");
    let response = response.on_hover_text("Sleep timer");
    egui::Popup::menu(&response).gap(8.0).align(egui::RectAlign::TOP_END).show(|ui| {
        ui.set_width(MENU_WIDTH);
        let mut choice = None;
        for minutes in SLEEP_MINUTES {
            if menu_row(ui, icon::TIMER, glyph(16.0), MUTED, &format!("{minutes} minutes")).clicked() {
                choice = Some(SleepChoice::Minutes(minutes));
            }
        }
        let at_end = app.sleep == Sleep::EndOfSong;
        let symbol = if at_end { icon::CHECK } else { icon::MUSIC_NOTE };
        if menu_row(ui, symbol, glyph(16.0), if at_end { ACCENT } else { MUTED }, "End of this song").clicked() {
            choice = Some(SleepChoice::EndOfSong);
        }
        if armed {
            menu_divider(ui);
            if menu_row(ui, icon::X, glyph(16.0), MUTED, "Turn off").clicked() {
                choice = Some(SleepChoice::Off);
            }
        }
        if let Some(choice) = choice {
            out.push(Action::Sleep(choice));
            ui.close();
        }
    });
    slot.left() - 4.0
}

fn paint_scrubber(ctx: &egui::Context, scrub: &Scrub) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    if scrub.idle {
        painter.hline(scrub.bar.x_range(), scrub.bar.top(), Stroke::new(1.0, veil(0.08)));
        return;
    }
    let height = 3.0 + 3.0 * scrub.hover;
    let across = |fraction: f32| scrub.bar.left() + scrub.bar.width() * fraction;
    let span = |from: f32, to: f32| {
        Rect::from_min_max(
            pos2(across(from), scrub.bar.top() - height / 2.0),
            pos2(across(to), scrub.bar.top() + height / 2.0),
        )
    };
    painter.rect_filled(span(0.0, 1.0), 0.0, TRACK);
    painter.rect_filled(span(0.0, scrub.buffered), 0.0, TRACK_BUFFERED);
    if let Some((aim, _)) = scrub.aim.filter(|(aim, _)| *aim > scrub.played) {
        painter.rect_filled(span(scrub.played, aim), 0.0, veil(0.18 * scrub.hover));
    }
    fade_across(&painter, span(0.0, scrub.played), ACCENT.lerp_to_gamma(PANEL, 0.45), ACCENT);
    let room = scrub.bar.x_range().shrink(PLAYHEAD_HELD / 2.0);
    playhead(&painter, pos2(room.clamp(across(scrub.played)), scrub.bar.top()), scrub.hover, TEXT);

    let Some((fraction, ms)) = scrub.aim else { return };
    let tip = pos2(across(fraction), scrub.bar.top() - 14.0);
    value_bubble(ctx, Id::new("scrub-time"), tip, clock(ms), scrub.hover);
}

fn notice(app: &App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(notice) = &app.notice else { return };
    egui::Area::new(Id::new("notice"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -(BAR_HEIGHT + 22.0)))
        .interactable(notice.action.is_some())
        .show(ctx, |ui| {
            let text = fit(ui, &notice.text, medium(13.5), PANEL, 420.0, 2);
            let button = notice.action.as_ref().map(|(name, _)| fit(ui, name, bold(13.0), TEXT, 160.0, 1));
            let button_width = button.as_ref().map_or(0.0, |name| name.size().x + 28.0 + 14.0);
            let height = (text.size().y + 24.0).max(44.0);
            let (toast, _) = ui.allocate_exact_size(vec2(20.0 + text.size().x + button_width + 20.0, height), Sense::hover());
            ui.painter().rect_filled(toast, 22.0, TEXT);
            ui.painter()
                .galley(pos2(toast.left() + 20.0, toast.center().y - text.size().y / 2.0), text, PANEL);
            let (Some(name), Some((hint, action))) = (button, &notice.action) else {
                return;
            };
            let slot = Rect::from_min_max(
                pos2(toast.right() - 8.0 - name.size().x - 28.0, toast.center().y - 15.0),
                pos2(toast.right() - 8.0, toast.center().y + 15.0),
            );
            let response = ui.interact(slot, Id::new("notice-action"), Sense::click());
            let hover = hover_of(ui, &response);
            ui.painter().rect_filled(slot, 15.0, PANEL.lerp_to_gamma(ACCENT, hover));
            let ink = TEXT.lerp_to_gamma(ON_ACCENT, hover);
            ui.painter()
                .galley_with_override_text_color(slot.center() - name.size() / 2.0, name, ink);
            describe(&response, hint);
            if response.clicked() {
                out.push(action.clone());
            }
        });
}

fn release_notes(app: &App, ctx: &egui::Context, out: &mut Vec<Action>) {
    if app.notes.is_empty() || app.expanded {
        return;
    }
    egui::Area::new(Id::new("release-notes"))
        .order(egui::Order::Foreground)
        .anchor(Align2::LEFT_BOTTOM, vec2(12.0, -(BAR_HEIGHT + ACCOUNT_HEIGHT + 8.0)))
        .show(ctx, |ui| {
            Frame::new()
                .fill(FLOATING)
                .stroke(Stroke::new(1.0, veil(0.1)))
                .corner_radius(12)
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(NOTES_WIDTH);
                    let (head, _) = ui.allocate_exact_size(vec2(NOTES_WIDTH, 24.0), Sense::hover());
                    let title = format!("What's new in {VERSION}");
                    label(
                        ui,
                        head.left_center(),
                        Align2::LEFT_CENTER,
                        &title,
                        bold(14.0),
                        TEXT,
                        NOTES_WIDTH - 32.0,
                    );
                    let slot = Rect::from_center_size(pos2(head.right() - 10.0, head.center().y), Vec2::splat(28.0));
                    if icon_button(ui, slot, Id::new("release-notes-close"), icon::X, glyph(14.0), MUTED, "Close").clicked() {
                        out.push(Action::CloseNotes);
                    }
                    ui.add_space(6.0);
                    for note in &app.notes {
                        paragraph(ui, &format!("•  {note}"), sans(13.0), MUTED, 3);
                        ui.add_space(4.0);
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_window_keeps_the_font_atlas_of_the_first() {
        let ctx = egui::Context::default();
        install(&ctx);
        let input = || egui::RawInput {
            max_texture_side: Some(16384),
            ..Default::default()
        };
        let _ = ctx.run(input(), |_| {});
        let mut second = input();
        second.viewport_id = egui::ViewportId::from_hash_of("second");
        second.viewports.insert(second.viewport_id, Default::default());
        let _ = ctx.run(second, |ctx| assert_eq!(ctx.input(|input| input.max_texture_side), FONT_ATLAS_SIDE));
        assert_eq!(ctx.fonts(|fonts| fonts.font_image_size()[0]), FONT_ATLAS_SIDE);
    }

    #[test]
    fn lyric_heights_are_measured_again_for_another_translation_language() {
        let turkish = lyric_heights_key(Some("song"), 320, false, Some("TR"), 40);
        assert_ne!(turkish, lyric_heights_key(Some("song"), 320, false, Some("DE"), 40));
        assert_ne!(turkish, lyric_heights_key(Some("song"), 320, false, None, 40));
    }

    #[test]
    fn the_overlay_shrinks_with_what_it_hides() {
        let full = overlay_height(OVERLAY_ROWS, true);
        let no_controls = overlay_height(OVERLAY_ROWS, false);
        let no_queue = overlay_height(0, true);
        let compact = overlay_height(0, false);
        assert!(compact < no_controls && compact < no_queue);
        assert!(no_controls < full && no_queue < full);
        assert_eq!(compact, overlay_base_height(false));
    }

    #[test]
    fn links_only_the_album_name_at_the_end_of_the_extra_column() {
        assert_eq!(album_span("458M plays • Ölürüm Sana", 24), Some(13..24));
        assert_eq!(album_span("Adımı Kalbine Yaz", 17), Some(0..17));
        assert_eq!(album_span("458M plays • Ölürüm Sana", 18), Some(13..17));
        assert_eq!(album_span("458M plays • Ölürüm Sana", 13), None);
        assert_eq!(album_span("458M plays • Ölürüm Sana", 8), None);
        assert_eq!(album_span("", 0), None);
    }

    #[test]
    fn links_each_artist_name_to_its_own_page() {
        let credit = |name: &str, id: &str| (name.to_owned(), id.to_owned());
        let mut song = Item {
            subtitle: "Çağrı Sinci, Şehinşah & Çağrı Sinci Jr • 4.9M plays".to_owned(),
            artists: vec![
                credit("Çağrı Sinci", "UC1"),
                credit("Şehinşah", "UC2"),
                credit("Çağrı Sinci Jr", "UC3"),
            ],
            ..Item::default()
        };
        let line = song.subtitle.clone();
        assert_eq!(artist_spans(&song, &line), [(0..11, "UC1"), (13..21, "UC2"), (24..38, "UC3")]);

        song.artists = vec![credit("Çağrı Sinci Jr", "UC3"), credit("Şehinşah", "UC2"), credit("Nobody", "UC9")];
        assert_eq!(artist_spans(&song, &line), [(24..38, "UC3"), (13..21, "UC2")]);

        song.artists.clear();
        assert!(artist_spans(&song, &line).is_empty());
        song.artist_id = "UC1".to_owned();
        assert_eq!(artist_spans(&song, &line), [(0..51, "UC1")]);
    }

    #[test]
    fn a_drop_among_filtered_rows_targets_the_real_root_position() {
        let make = |id: &str, title: &str| crate::ytm::Item {
            browse_id: id.to_owned(),
            title: title.to_owned(),
            subtitle: "Playlist".to_owned(),
            ..crate::ytm::Item::default()
        };
        let items = [
            make("VL0", "red"),
            make("VL1", "blue one"),
            make("VL2", "green"),
            make("VL3", "blue two"),
        ];
        let mut layout = crate::library::SidebarLayout::default();
        for item in &items {
            layout.pin_item(item);
        }
        let catalog = Catalog::build(&items, &[]);
        let slots = layout.visible_slots(&catalog, "blue", None);
        assert_eq!(slots.len(), 2);
        let rects = vec![
            Rect::from_min_size(pos2(0.0, 0.0), vec2(220.0, 50.0)),
            Rect::from_min_size(pos2(0.0, 50.0), vec2(220.0, 50.0)),
        ];
        let (target, ..) = sidebar_drop_target(&slots, &rects, 1, 10.0);
        assert_eq!(target, DropTarget::Root(1));
        layout.reorder(&slots[1], target, &catalog);
        let order: Vec<String> = layout
            .visible_slots(&catalog, "", None)
            .into_iter()
            .filter_map(|slot| match slot {
                SidebarSlot::RootItem { browse_id, .. } => Some(browse_id),
                _ => None,
            })
            .collect();
        assert_eq!(order, ["VL0", "VL3", "VL1", "VL2"]);
    }

    fn folder_drop_fixture(open: bool) -> (crate::library::SidebarLayout, Catalog, String) {
        let make = |id: &str| crate::ytm::Item {
            browse_id: id.to_owned(),
            title: id.to_owned(),
            subtitle: "Playlist".to_owned(),
            ..crate::ytm::Item::default()
        };
        let items = [make("VLa"), make("VLb"), make("VLc")];
        let mut layout = crate::library::SidebarLayout::default();
        let folder = layout.create_folder("Mix");
        layout.add_to_folder(&folder, &items[0]);
        layout.add_to_folder(&folder, &items[1]);
        layout.pin_item(&items[2]);
        layout.folders[0].open = open;
        (layout, Catalog::build(&items, &[]), folder)
    }

    fn drop_at(pointer_y: f32, open: bool) -> (Vec<String>, DropTarget, bool) {
        let (mut layout, catalog, folder) = folder_drop_fixture(open);
        let slots = layout.visible_slots(&catalog, "", None);
        let rects: Vec<Rect> = (0..slots.len())
            .map(|index| Rect::from_min_size(pos2(0.0, 36.0 * index as f32), vec2(220.0, 36.0)))
            .collect();
        let from = slots.len() - 1;
        let (target, ..) = sidebar_drop_target(&slots, &rects, from, pointer_y);
        layout.reorder(&slots[from], target.clone(), &catalog);
        let folder = layout.folder(&folder).unwrap();
        (folder.items.clone(), target, folder.open)
    }

    #[test]
    fn dropping_on_the_folder_header_appends_and_dropping_on_an_indicator_inserts_there() {
        let (items, target, _) = drop_at(18.0, true);
        assert!(matches!(target, DropTarget::IntoFolder(_)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);

        let (items, target, _) = drop_at(34.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 0)));
        assert_eq!(items, ["VLc", "VLa", "VLb"]);

        let (items, target, _) = drop_at(70.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 1)));
        assert_eq!(items, ["VLa", "VLc", "VLb"]);

        let (items, target, _) = drop_at(106.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 2)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);
    }

    #[test]
    fn dropping_on_a_collapsed_folder_appends_and_opens_it_while_its_lower_edge_stays_outside() {
        let (items, target, open) = drop_at(18.0, false);
        assert!(matches!(target, DropTarget::IntoFolder(_)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);
        assert!(open);

        let (items, target, open) = drop_at(34.0, false);
        assert!(matches!(target, DropTarget::Root(_)));
        assert_eq!(items, ["VLa", "VLb"]);
        assert!(!open);
    }

    #[test]
    fn chip_text_is_centered_on_whole_pixels_and_sits_a_hair_above_the_row_middle() {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let origin = centered_text_origin(pos2(100.3, 50.6), vec2(41.7, 15.0), scale);
            assert!(((origin.x * scale).fract()).abs() < 1e-3 || ((origin.x * scale).fract() - 1.0).abs() < 1e-3);
            assert!(((origin.y * scale).fract()).abs() < 1e-3 || ((origin.y * scale).fract() - 1.0).abs() < 1e-3);
            let middle = origin.y + 7.5;
            assert!(middle <= 50.6 + 0.5 / scale && middle >= 50.6 - 1.0 - 0.5 / scale);
            assert!((origin.x + 41.7 / 2.0 - 100.3).abs() <= 0.5 / scale + 1e-3);
        }
    }

    #[test]
    fn keeps_the_now_playing_tint_dark_enough_for_white_text() {
        let contrast = |ink: Color32, paper: Color32| (luminance(ink) + 0.05) / (luminance(paper) + 0.05);
        let pale = rgb(0x86917F);
        assert!(contrast(TEXT, pale) < 3.0);
        let tint = dimmed(pale, STAGE_LUMINANCE);
        assert!(contrast(TEXT, tint) > 4.5);
        assert!(tint.g() > tint.r() && tint.r() > tint.b());
        assert_eq!(dimmed(PANEL, STAGE_LUMINANCE), PANEL);
    }

    #[test]
    fn every_wash_keeps_text_and_accent_readable() {
        let contrast = |ink: Color32, paper: Color32| (luminance(ink) + 0.05) / (luminance(paper) + 0.05);
        let over = |ink: Color32, paper: Color32| {
            let alpha = ink.a() as f32 / 255.0;
            let mix = |front: u8, back: u8| {
                (front as f32 / alpha.max(0.01) * alpha + back as f32 * (1.0 - alpha))
                    .round()
                    .min(255.0) as u8
            };
            Color32::from_rgb(mix(ink.r(), paper.r()), mix(ink.g(), paper.g()), mix(ink.b(), paper.b()))
        };
        let tints = [
            None,
            Some(rgb(0xFFFFFF)),
            Some(rgb(0xFFF200)),
            Some(rgb(0x00FFFF)),
            Some(rgb(0xFF00FF)),
            Some(rgb(0x2040FF)),
            Some(rgb(0xE6AA28)),
            Some(rgb(0x141518)),
        ];
        for tint in tints {
            for (floor, brightness) in [
                (BASE, AMBIENT_LUMINANCE),
                (PANEL, SIDE_LUMINANCE),
                (PANEL, WASH_LUMINANCE),
                (BAR_SURFACE, SIDE_LUMINANCE),
                (BAR_SURFACE, WASH_LUMINANCE),
                (RAISED, WASH_LUMINANCE),
            ] {
                let paper = mood_target(tint, floor, brightness);
                assert!(contrast(TEXT, paper) >= 7.0, "{tint:?} text");
                assert!(contrast(over(MUTED, paper), paper) >= 4.5, "{tint:?} muted");
                assert!(contrast(ACCENT, paper) >= 3.0, "{tint:?} accent");
            }
        }
    }

    #[test]
    fn the_lead_keeps_its_text_inside_and_off_the_clear_part_of_the_cover() {
        for width in [380.0, 516.0, 716.0, 1052.0, 1800.0] {
            for height in [lead_height(width), top_result_height(width)] {
                let panel = Rect::from_min_size(pos2(32.0, 80.0), vec2(width, height));
                let place = Spread::of(panel);
                assert_eq!(place.art.width(), place.art.height());
                assert!(panel.contains_rect(place.art));
                assert!(place.left > panel.left() && place.top > panel.top() && place.bottom < panel.bottom());
                assert!(place.line_width >= 120.0 && place.title_width > place.line_width);
                assert!(place.left + place.title_width < place.art.left() + place.art.width() * SPREAD_FADE);
                assert!(place.bottom - PILL_HEIGHT - 40.0 - place.top >= 2.0 * HEADLINE_MIN * 1.2);
            }
        }
    }

    #[test]
    fn lead_text_stays_readable_over_a_white_cover() {
        let paper = mood_target(Some(Color32::WHITE), RAISED, WASH_LUMINANCE);
        let behind = |overlap: f32| Color32::WHITE.lerp_to_gamma(paper, 1.0 - overlap / SPREAD_FADE);
        let contrast = |ink: Color32, paper: Color32| (luminance(ink) + 0.05) / (luminance(paper) + 0.05);
        let line = behind(SPREAD_LINE_OVERLAP);
        let muted = line.lerp_to_gamma(Color32::WHITE, MUTED.a() as f32 / 255.0);
        assert!(contrast(TEXT, behind(SPREAD_TITLE_OVERLAP)) >= 3.0);
        assert!(contrast(muted, line) >= 4.5);
    }

    #[test]
    fn a_record_slides_out_sideways_only() {
        let sleeve = Rect::from_min_size(pos2(40.0, 60.0), Vec2::splat(164.0));
        for out in [0.0, RECORD_PEEK] {
            let (center, radius) = record_frame(sleeve, out);
            assert!((center.x + radius - sleeve.right() - out).abs() < 1e-3);
            assert!(center.y - radius > sleeve.top() && center.y + radius < sleeve.bottom());
            assert!(center.x - radius > sleeve.left());
        }
        const { assert!(RECORD_PEEK < HOME_CARD_GAP && RECORD_PEEK < CARD_GAP) };
    }

    #[test]
    fn draws_text_with_every_system_font_it_finds() {
        for (name, bytes) in fallback_fonts() {
            let mut fonts = FontDefinitions::empty();
            fonts.font_data.insert(name.clone(), Arc::new(FontData::from_static(bytes)));
            fonts.families.insert(FontFamily::Proportional, vec![name.clone()]);
            fonts.families.insert(FontFamily::Monospace, vec![name.clone()]);
            let ctx = egui::Context::default();
            ctx.set_fonts(fonts);
            let _ = ctx.run(Default::default(), |_| {});
            let text: String = "A1中한กकبאঅத"
                .chars()
                .filter(|c| ctx.fonts_mut(|fonts| fonts.has_glyph(&sans(16.0), *c)))
                .collect();
            let galley = ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.clone(), sans(16.0), TEXT));
            let blank = galley
                .rows
                .iter()
                .flat_map(|row| &row.glyphs)
                .any(|glyph| glyph.uv_rect.size == Vec2::ZERO);
            assert!(!blank, "{name} cannot draw {text:?}");
        }
    }

    #[test]
    fn sidebar_drop_target_resolves_root_and_folder_drops() {
        let slots = vec![
            SidebarSlot::Folder {
                root_index: 0,
                folder_id: "f1".to_owned(),
            },
            SidebarSlot::FolderItem {
                folder_id: "f1".to_owned(),
                item_index: 0,
                browse_id: "a".to_owned(),
            },
            SidebarSlot::RootItem {
                root_index: 1,
                browse_id: "b".to_owned(),
            },
        ];
        let rects = vec![
            Rect::from_min_size(pos2(0.0, 0.0), vec2(220.0, 40.0)),
            Rect::from_min_size(pos2(0.0, 40.0), vec2(220.0, 50.0)),
            Rect::from_min_size(pos2(0.0, 90.0), vec2(220.0, 50.0)),
        ];

        let (target, line, hit) = sidebar_drop_target(&slots, &rects, 2, 20.0);
        assert_eq!(target, DropTarget::IntoFolder("f1".to_owned()));
        assert_eq!(line, None);
        assert_eq!(hit, Some(0));

        let (target, line, hit) = sidebar_drop_target(&slots, &rects, 2, 50.0);
        assert_eq!(target, DropTarget::InFolder("f1".to_owned(), 0));
        assert_eq!(line, Some((40.0, true)));
        assert_eq!(hit, None);

        let (target, line, hit) = sidebar_drop_target(&slots, &rects, 1, 130.0);
        assert_eq!(target, DropTarget::Root(2));
        assert_eq!(line, Some((140.0, false)));
        assert_eq!(hit, None);

        let (target, line, hit) = sidebar_drop_target(&slots, &rects, 0, 50.0);
        assert_eq!(target, DropTarget::Root(1));
        assert_eq!(line, Some((90.0, false)));
        assert_eq!(hit, None);
    }
}
