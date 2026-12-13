//! SettingsModal: Lucent's settings in a glass Panel of its own, opened from the dock menu, the Start menu
//! (« Paramètres Lucent ») or `--open-settings`. A sidebar (smart search over every setting, in the current language
//! and English, then the ten tabs) beside a scrolled pane of sections. Every change is saved at once and reaches every
//! dock live (main.rs `apply_settings`): theme, size, language with its right-to-left flip, glass, modules.
//!
//! Text fields commit on Enter, Tab or a click elsewhere; Escape drops the edit first, a second Escape closes. Keys
//! go straight to the DPAPI store (`Act::Secret`) and are never shown back.
//!
//! Every row comes from one table (`table`): drawn, searched and jumped to from the same entries.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use lucent_core::graphics;
use lucent_core::i18n::{Lang, Text, tr as native, ui as tr, ui_dyn, ui_fill};
use lucent_core::providers::prayer_times;
use lucent_core::storage::settings::{MAX_BAR_HEIGHT, MIN_BAR_HEIGHT, Settings, WorldClock};
use lucent_render::{Gpu, Quad, Rgba};
use windows::Win32::Foundation::RECT;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;

use crate::panel::{Frame, Panel, Style};
use crate::picker;
use crate::ui::paint::Align;
use crate::ui::theme::{self, with_alpha};
use crate::widgets::data::{list, num, text};
use crate::widgets::format;
use crate::widgets::caret::Caret;
use crate::widgets::ui::{KeyIn, Ui, glyph, inside};
use crate::widgets::{Act, Data, Item, Need};

const W: f32 = 1000.0;
const H: f32 = 680.0;
const RADIUS: f32 = 20.0;
const EDGE: f32 = 18.0;
const SIDE: f32 = 232.0;
/// A row's inset from its section's edge (no card around the rows: they line up with the section title).
const INSET: f32 = 4.0;
const PILL_H: f32 = 28.0;
/// A slider's dial: arc, value, − / +.
const DIAL_H: f32 = 170.0;
const FIELD_H: f32 = 32.0;
/// `Ui::scroll` ids: the pane, the search results.
const PANE: u64 = 10;
const RESULTS: u64 = 11;
const NAV_SCROLL: u64 = 12;
/// A search jump outlines its row this long.
const FLASH: Duration = Duration::from_millis(1400);
/// City / mosque search starts this long after the last key.
const DEBOUNCE: Duration = Duration::from_millis(300);

pub const SUPPORT_URL: &str = "https://ko-fi.com/ayoubyone";
pub const ISSUES_URL: &str = "https://github.com/AlbyToniolo-byte/lucent-obsidian/issues/new";
pub const DISCORD_URL: &str = "https://discord.gg/y2U57CQ5CC";
pub const GITHUB_URL: &str = "https://github.com/Ayoub-Yone/Lucent-Obsidian";
/// Discord's own app icon (its installer's app.ico), an icon key like the tab icons.
pub const DISCORD_ICON: &str = "settings:discord";
const CREDITS_URL: &str = "https://github.com/AlbyToniolo-byte/lucent-obsidian/blob/main/CREDITS.md";
const THANKS_URL: &str = "https://github.com/AlbyToniolo-byte/lucent-obsidian#thanks";
/// GitHub users who reported bugs (the README's « Thanks » list).
const BUG_REPORTERS: &[&str] = &["antocaffa", "Danat3", "danielc1304", "DejaVuDarren", "dxrksin", "F1nty-tech", "gethetheh", "IMMENSE-BUILDER", "Itsdawid14", "knmaomao", "Mete682", "mitoisgrowing", "ppholl", "SifouByte", "tideter", "TotallyNotSeif", "worldwide22", "xoteqh", "zoyadzaka"];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tab {
    General,
    /// The Lucent menu's option rows (WinGlass's own « Menu Lucent » page).
    Sysmenu,
    Appearance,
    /// Everything that follows the music (bulge, ambiance, lyrics, transport, volume).
    Music,
    /// Game mode and the performance switches that matter while playing.
    Gaming,
    Widgets,
    Modules,
    Calendar,
    Accounts,
    Integrations,
    Automations,
    Advanced,
    About,
}

/// The sidebar (`NAV` in SettingsModal.tsx), the report tab replaced by About (version, updates, report, credits).
const NAV: [(&str, &[Tab]); 5] = [
    ("settings.group.general", &[Tab::General, Tab::Sysmenu]),
    ("settings.group.appearance", &[Tab::Appearance, Tab::Music, Tab::Gaming]),
    ("settings.group.widgets", &[Tab::Widgets, Tab::Modules, Tab::Calendar]),
    ("settings.group.integrations", &[Tab::Accounts, Tab::Integrations]),
    ("settings.group.system", &[Tab::Automations, Tab::Advanced, Tab::About]),
];

/// The tab's plain Lucide icon (SettingsModal `NAV`), by `ui::lucide` name.
fn nav_icon(tab: Tab) -> &'static str {
    match tab {
        Tab::General => "settings-2",
        Tab::Sysmenu => "layout-list",
        Tab::Appearance => "palette",
        Tab::Music => "music",
        Tab::Gaming => "gamepad-2",
        Tab::Widgets => "layout-grid",
        Tab::Modules => "puzzle",
        Tab::Calendar => "calendar-days",
        Tab::Accounts => "key-round",
        Tab::Integrations => "plug",
        Tab::Automations => "zap",
        Tab::Advanced => "sliders-horizontal",
        Tab::About => "info",
    }
}

/// The PNG behind a `settings:<name>` icon key (decoded on the icon thread): only Discord's app icon now.
pub fn nav_png(key: &str) -> Option<&'static [u8]> {
    (key == DISCORD_ICON).then_some(include_bytes!("../assets/settings/discord.png").as_slice())
}

impl Tab {
    /// A tab by its SettingsModal id (`--open-settings appearance`).
    pub fn parse(id: &str) -> Option<Tab> {
        Some(match id {
            "general" => Tab::General,
            "sysmenu" => Tab::Sysmenu,
            "appearance" => Tab::Appearance,
            "music" | "musique" => Tab::Music,
            "gaming" | "jeu" => Tab::Gaming,
            "widgets" => Tab::Widgets,
            "modules" => Tab::Modules,
            "calendar" => Tab::Calendar,
            "accounts" => Tab::Accounts,
            "integrations" => Tab::Integrations,
            "automations" => Tab::Automations,
            "advanced" => Tab::Advanced,
            "about" | "report" => Tab::About,
            _ => return None,
        })
    }
}

pub fn tab_label(lang: Lang, tab: Tab) -> &'static str {
    let key = match tab {
        Tab::About => return native(lang, Text::About),
        Tab::Music => return lucent_core::i18n::bi(lang, "Musique", "Music"),
        Tab::Gaming => return lucent_core::i18n::bi(lang, "Mode gaming", "Gaming"),
        Tab::General => "settings.tab.general",
        Tab::Sysmenu => "settings.sysmenuTools",
        Tab::Appearance => "settings.tab.appearance",
        Tab::Widgets => "settings.tab.widgets",
        Tab::Modules => "settings.tab.modules",
        Tab::Calendar => "settings.tab.calendar",
        Tab::Accounts => "settings.tab.accounts",
        Tab::Integrations => "settings.tab.integrations",
        Tab::Automations => "settings.tab.automations",
        Tab::Advanced => "settings.tab.advanced",
    };
    tr(lang, key)
}

// ---------------------------------------------------------------- the table

#[derive(Clone, Copy, Debug)]
enum Label {
    Key(&'static str),
    Native(Text),
    /// Proper names (accounts, brands).
    Raw(&'static str),
    /// « Clock {n} ».
    Clock(usize),
    /// The Discord row (its own table, `discord_label`).
    Discord,
    /// The per-screen bars section and its switch (`screens_text`).
    /// The control takes the whole row.
    None,
}

impl Label {
    fn text(self, lang: Lang) -> String {
        match self {
            Label::Key(k) => tr(lang, k).to_string(),
            Label::Native(t) => native(lang, t).to_string(),
            Label::Raw(s) => s.to_string(),
            Label::Clock(n) => ui_fill(lang, "settings.clockN", &[("n", &(n + 1).to_string())]),
            Label::Discord => discord_label(lang).to_string(),
            Label::None => String::new(),
        }
    }
}

/// Per-screen bars: 0 the section, 1 the switch, 2 « All bars », 3 « Screen » (followed by its number).
fn screens_text(lang: Lang, which: usize) -> &'static str {
    let t: [&str; 4] = match lang {
        Lang::Fr => ["Barres par écran", "Une barre différente sur chaque écran", "Toutes les barres", "Écran"],
        Lang::Es => ["Barras por pantalla", "Una barra distinta en cada pantalla", "Todas las barras", "Pantalla"],
        Lang::De => ["Leisten je Bildschirm", "Eine eigene Leiste auf jedem Bildschirm", "Alle Leisten", "Bildschirm"],
        Lang::Tr => ["Ekran başına çubuklar", "Her ekranda farklı bir çubuk", "Tüm çubuklar", "Ekran"],
        Lang::Ar => ["شريط لكل شاشة", "شريط مختلف على كل شاشة", "كل الأشرطة", "الشاشة"],
        Lang::Ja => ["画面ごとのバー", "画面ごとに別のバー", "すべてのバー", "画面"],
        Lang::Pt => ["Barras por ecrã", "Uma barra diferente em cada ecrã", "Todas as barras", "Ecrã"],
        Lang::It => ["Barre per schermo", "Una barra diversa su ogni schermo", "Tutte le barre", "Schermo"],
        Lang::Ru => ["Панели по экранам", "Своя панель на каждом экране", "Все панели", "Экран"],
        Lang::Uk => ["Панелі за екранами", "Окрема панель на кожному екрані", "Усі панелі", "Екран"],
        Lang::Ko => ["화면별 바", "화면마다 다른 바", "모든 바", "화면"],
        Lang::Zh => ["每个屏幕的栏", "每个屏幕使用不同的栏", "所有栏", "屏幕"],
        Lang::Nl => ["Balken per scherm", "Een andere balk op elk scherm", "Alle balken", "Scherm"],
        Lang::Fa => ["نوار برای هر صفحه", "نواری متفاوت روی هر صفحه", "همهٔ نوارها", "صفحه"],
        Lang::Pl => ["Paski na ekran", "Inny pasek na każdym ekranie", "Wszystkie paski", "Ekran"],
        _ => ["Bars per screen", "A different bar on each screen", "All bars", "Screen"],
    };
    t[which]
}

/// « Discord · every wallpaper from the video » in each language.
fn discord_label(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "Discord · tous les fonds d'écran de la vidéo",
        Lang::En => "Discord · every wallpaper from the video",
        Lang::Es => "Discord · todos los fondos de pantalla del vídeo",
        Lang::De => "Discord · alle Hintergrundbilder aus dem Video",
        Lang::Tr => "Discord · videodaki tüm duvar kâğıtları",
        Lang::Ar => "ديسكورد · كل خلفيات الشاشة من الفيديو",
        Lang::Ja => "Discord · 動画に登場したすべての壁紙",
        Lang::Pt => "Discord · todos os papéis de parede do vídeo",
        Lang::It => "Discord · tutti gli sfondi del video",
        Lang::Ru => "Discord · все обои из видео",
        Lang::Uk => "Discord · усі шпалери з відео",
        Lang::Ko => "Discord · 영상 속 모든 배경화면",
        Lang::Zh => "Discord · 视频中的所有壁纸",
        Lang::Nl => "Discord · alle achtergronden uit de video",
        Lang::Fa => "دیسکورد · همهٔ تصاویر پس‌زمینهٔ ویدیو",
        Lang::Pl => "Discord · wszystkie tapety z filmu",
    }
}

type GetB = fn(&Settings) -> bool;
type SetB = fn(&mut Settings, bool);
type GetS = fn(&Settings) -> String;
type SetS = fn(&mut Settings, &str);
type GetF = fn(&Settings) -> f64;
type SetF = fn(&mut Settings, f64);
type Name = fn(Lang, &str) -> String;
type Dot = fn(&str) -> Rgba;
type Fmt = fn(Lang, f64) -> String;
type InfoFn = fn(&Ctx) -> String;

#[derive(Clone, Copy)]
struct Field {
    get: GetS,
    set: SetS,
    placeholder: &'static str,
}

/// What a button does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Cmd {
    Picker,
    Wizard,
    Restore,
    Quit,
    ResetHistory,
    Url(&'static str),
    DataFolder,
    StartImage,
    ResetStartImage,
    /// Delete a stored secret.
    Forget(&'static str),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Custom {
    Modules,
    Recipes,
    Weather,
    Prayer,
    Update,
    Diagnostics,
    Launcher,
    /// « All bars · Screen 1 · Screen 2 »: which bar Appearance edits.
    Screens,
    /// The theme list as small bars (true: the old colours).
    Themes(bool),
    /// The window animation styles, each a small desktop whose window plays its motion when picked.
    Motions,
    /// The Lucent menu's options (`MENU_OPTS`), each a tile that shows or hides it.
    MenuOpts,
    /// This version's notes from CHANGELOG.md.
    Changelog,
}

#[derive(Clone, Copy)]
enum Ctl {
    Toggle(GetB, SetB),
    /// Segmented pills (wrapped onto lines when they do not fit): stored values, their names, an optional swatch.
    Seg { values: &'static [&'static str], get: GetS, set: SetS, name: Name, dot: Option<Dot> },
    Slider { get: GetF, set: SetF, min: f64, max: f64, step: f64, fmt: Fmt },
    Text(Field),
    Pair(Field, Field),
    /// A DPAPI secret by name.
    Secret(&'static str),
    Actions(&'static [(Label, Cmd)]),
    /// An automation: its switch and « Test ».
    Rule(&'static str, GetB, SetB),
    Info(InfoFn, Option<(Label, Cmd)>),
    Custom(Custom),
}

#[derive(Clone, Copy)]
struct Row {
    tab: Tab,
    sec: usize,
    label: Label,
    hint: Option<&'static str>,
    ctl: Ctl,
    show: GetB,
}

#[derive(Clone, Copy)]
struct Sec {
    tab: Tab,
    title: Label,
    desc: Option<&'static str>,
}

struct Table {
    rows: Vec<Row>,
    secs: Vec<Sec>,
}

/// The Gaming page's first sub-tab: games and apps to start. Its other sections make the second one.
const LAUNCHER: &str = "Launcher";
const GAME_COLS: usize = 6;
const GAME_H: f32 = 98.0;

fn is_launcher(sec: &Sec) -> bool {
    matches!(sec.title, Label::Raw(LAUNCHER))
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(build)
}

struct B {
    t: Table,
    tab: Tab,
}

impl B {
    fn sec(&mut self, title: Label, desc: Option<&'static str>) {
        self.t.secs.push(Sec { tab: self.tab, title, desc });
    }

    fn row(&mut self, label: Label, hint: Option<&'static str>, ctl: Ctl) -> &mut Row {
        let sec = self.t.secs.len() - 1;
        self.t.rows.push(Row { tab: self.tab, sec, label, hint, ctl, show: |_| true });
        self.t.rows.last_mut().expect("just pushed")
    }
}

fn seg(values: &'static [&'static str], get: GetS, set: SetS, name: Name) -> Ctl {
    Ctl::Seg { values, get, set, name, dot: None }
}

const DOCK_SIZE_PRESETS: &[&str] = &["xs", "compact", "medium", "large"];

fn set_dock_size_preset(settings: &mut Settings, preset: &str) {
    let extra = settings.dock_extra_height();
    settings.size = preset.into();
    settings.set_dock_extra_height(extra);
}

fn set_dock_height_from_dial(settings: &mut Settings, height: f64) {
    if let Some(preset) = DOCK_SIZE_PRESETS.iter().copied().find(|id| f64::from(theme::size(id).height) == height) {
        set_dock_size_preset(settings, preset);
    } else {
        settings.set_dock_content_height(height);
    }
}

/// A key's text, or `fallback` when the dictionaries have no such key.
fn dk(lang: Lang, key: &str, fallback: &str) -> String {
    ui_dyn(lang, key).unwrap_or(fallback).to_string()
}

fn parse(v: &str) -> Option<f64> {
    v.trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite())
}

fn show_num(v: f64) -> String {
    if v == v.trunc() { format!("{v:.0}") } else { v.to_string() }
}

fn px(lang: Lang, v: f64) -> String {
    format!("{} px", format::int(lang, v))
}

/// Any colour of the spectrum as the accent: hue in degrees -> vivid `#RRGGBB` (HSV, saturation 0.85, value 1).
fn hue_hex(h: f64) -> String {
    let c = [5.0, 3.0, 1.0].map(|n: f64| {
        let k = (n + h.rem_euclid(360.0) / 60.0) % 6.0;
        let f = 1.0 - 0.85 * (k.min(4.0 - k).min(1.0)).max(0.0);
        (f * 255.0).round() as u8
    });
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// The accent's hue in degrees (210, system blue, for a colour without one).
fn accent_hue(s: &Settings) -> f64 {
    let Some([r, g, b, _]) = theme::hex(&s.accent) else { return 210.0 };
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = (max - min) as f64;
    if d < 1e-4 {
        return 210.0;
    }
    let (r, g, b) = (r as f64, g as f64, b as f64);
    let h = if max as f64 == r { ((g - b) / d).rem_euclid(6.0) } else if max as f64 == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h * 60.0).round()
}

fn deg(_: Lang, v: f64) -> String {
    format!("{}°", v.round())
}

fn pct(lang: Lang, v: f64) -> String {
    format::percent(lang, v * 100.0)
}

const LANG_CODES: [&str; 16] = ["fr", "en", "es", "de", "tr", "ar", "ja", "pt", "it", "ru", "uk", "ko", "zh", "nl", "fa", "pl"];

/// Each language in its own name (`LANGUAGES` in translations.ts).
fn lang_name(code: &str) -> &'static str {
    match code {
        "fr" => "Français",
        "en" => "English",
        "es" => "Español",
        "de" => "Deutsch",
        "tr" => "Türkçe",
        "ar" => "العربية",
        "ja" => "日本語",
        "pt" => "Português",
        "it" => "Italiano",
        "ru" => "Русский",
        "uk" => "Українська",
        "ko" => "한국어",
        "zh" => "简体中文",
        "nl" => "Nederlands",
        "fa" => "فارسی",
        "pl" => "Polski",
        _ => "",
    }
}

/// The solid colours (« Colore pieno »): the stones, then the brighter ones from before them (Lucent 2.x, « 2.x »).
const THEMES: [&str; 18] = [
    "beige", "obsidian", "cobalt", "purple", "teal", "frost", "rose", "orange", "cerulean",
    "old-beige", "old-obsidian", "old-cobalt", "old-purple", "old-teal", "old-frost", "old-rose", "old-orange", "old-cerulean",
];
/// The material comes first: glass (live, with optics), a solid colour, pure black, or the outline alone.
const MATERIALS: [&str; 4] = ["glass", "solid", "black", "outline"];

fn material_of(s: &Settings) -> &'static str {
    match s.theme.as_str() {
        "liquid-glass" | "matte-glass" => "glass",
        "black" => "black",
        "transparent" => "outline",
        _ => "solid",
    }
}

/// A new material keeps what it can: glass goes back to its style's glass, a solid colour to the first stone.
fn set_material(s: &mut Settings, v: &str) {
    if material_of(s) == v {
        return;
    }
    s.theme = match v {
        "glass" => style_of_glass(s),
        "black" => "black",
        "outline" => "transparent",
        _ => THEMES[1],
    }
    .into();
}

/// The glass a material switch lands on: the matte one for the « smoked » optics, else liquid glass.
fn style_of_glass(s: &Settings) -> &'static str {
    if s.glass_tint == "smoke" && (s.glass_frost_level - 0.55).abs() < 0.005 { "matte-glass" } else { "liquid-glass" }
}
const TINTS: [&str; 8] = ["clear", "azure", "violet", "mint", "smoke", "rose", "amber", "ocean"];
/// shortcut: a few system accent swatches instead of the WebView's free colour input; a custom colour saved by the
/// Tauri app is kept (no swatch selected) until one is picked.
const ACCENTS: [&str; 8] = ["#0A84FF", "#5E5CE6", "#BF5AF2", "#FF375F", "#FF9F0A", "#FFD60A", "#30D158", "#64D2FF"];

/// `GLASS_STYLES` (ThemeEngine.ts): theme, frost, refraction, tint.
/// `aura` (Optimized only): frosted glass, the colours behind diffused, almost no lens (a frosted nav-bar look).
const STYLE_IDS: [&str; 7] = ["calibrated", "optical", "frost", "smoked", "lagoon", "blush", "aura"];
/// The styles as offered: the presets and « Custom », lit when the sliders match none of them.
const STYLE_SEG: [&str; 8] = ["calibrated", "optical", "frost", "smoked", "lagoon", "blush", "aura", "custom"];
const STYLES: [(&str, f64, f64, &str); 7] = [
    ("liquid-glass", 0.2, 1.0, "clear"),
    ("liquid-glass", 0.0, 1.4, "clear"),
    ("liquid-glass", 0.85, 0.8, "clear"),
    ("matte-glass", 0.55, 1.0, "smoke"),
    ("liquid-glass", 0.3, 1.2, "ocean"),
    ("liquid-glass", 0.35, 1.1, "rose"),
    ("liquid-glass", 0.5, 0.7, "clear"),
];

/// The theme draws the glass shader (Liquid / Matte glass): frost, refraction, tint and the styles act on it. Every
/// other theme (the stones, the old colours, black, transparent) paints a flat surface and ignores them.
pub(crate) fn glass_theme(s: &Settings) -> bool {
    theme::theme(&s.theme, &s.accent).body != theme::Body::Pure
}

/// The style whose optics the settings match (none once fine-tuned, none on a solid theme), whichever glass is chosen.
pub(crate) fn style_of(s: &Settings) -> Option<&'static str> {
    let near = |a: f64, b: f64| (a - b).abs() < 0.005;
    STYLE_IDS.iter().zip(STYLES).find(|(_, (t, f, r, tint))| s.theme == *t && near(s.glass_frost_level, *f) && near(s.glass_refraction, *r) && s.glass_tint == *tint).map(|(id, _)| *id)
}

/// Sets the style's glass and optics (« Smoked » is the matte glass); « Custom » keeps the sliders as they are.
pub(crate) fn apply_style(s: &mut Settings, id: &str) {
    if let Some(i) = STYLE_IDS.iter().position(|x| *x == id) {
        let (t, f, r, tint) = STYLES[i];
        s.theme = t.into();
        s.glass_frost_level = f;
        s.glass_refraction = r;
        s.glass_tint = tint.into();
    }
}

const THEME_THUMB_H: f32 = 58.0;
const THEME_TILE_H: f32 = THEME_THUMB_H + 26.0;
const THEME_GAP: f32 = 10.0;
const THEME_MIN_W: f32 = 150.0;

fn theme_ids(_old: bool) -> &'static [&'static str] {
    &THEMES
}

const OPT_TILE_H: f32 = 40.0;
const OPT_GAP: f32 = 8.0;

/// Columns, tile width and total height of the Lucent menu's option tiles in `w` px: two columns, like the menu
/// itself, so a tile's place here is its place there.
fn opt_grid(w: f32) -> (usize, f32, f32) {
    let n = crate::widgets::start::MENU_OPTS.len();
    let cols = 2;
    let rows = n.div_ceil(cols) as f32;
    (cols, (w - (cols - 1) as f32 * OPT_GAP) / cols as f32, rows * OPT_TILE_H + (rows - 1.0) * OPT_GAP)
}

/// Columns, tile width and total height of `n` theme tiles in `w` px.
fn theme_grid(n: usize, w: f32) -> (usize, f32, f32) {
    let cols = (((w + THEME_GAP) / (THEME_MIN_W + THEME_GAP)).floor() as usize).clamp(1, n.max(1));
    let rows = n.div_ceil(cols) as f32;
    (cols, (w - (cols - 1) as f32 * THEME_GAP) / cols as f32, rows * THEME_TILE_H + (rows - 1.0).max(0.0) * THEME_GAP)
}

/// One theme as the bar would look with it, over a sample desktop: the theme's own tokens, the glass's frost veil
/// and the glass tint from the renderer's own tables (glass themes only, like the dock), the dock's Start glyph, a few
/// app tiles with the running dot and a clock card. True when clicked.
fn theme_tile(ui: &mut Ui, cell: [f32; 4], id: &str, name: &str, s: &Settings) -> bool {
    let ui_t = ui.t().clone();
    let t = theme::theme(id, &s.accent);
    let glass = t.body != theme::Body::Pure;
    let on = s.theme == id;
    let [x, y, w, _] = cell;
    let th = THEME_THUMB_H;
    let hover = ui.hovered([x, y, w, th]);
    if on || hover {
        ui.quad(Quad::new(x - 3.0, y - 3.0, w + 6.0, th + 6.0, [0.0; 4]).radius(14.0).border(2.0, if on { ui_t.accent } else { ui_t.track }));
    }
    // A sample desktop (WinGlass's swatch gradient), so see-through themes show what is behind them.
    let (d0, d1, d2) = (theme::rgba(120, 160, 255, 1.0), theme::rgba(170, 120, 230, 1.0), theme::rgba(255, 140, 190, 1.0));
    ui.quad(Quad::new(x, y, w, th, d0).radius(11.0).ramp(2.0, [0.0, 0.5, 1.0], [d0, d1, d2]));
    let rad = (s.dock_radius as f32 * 30.0 / 48.0).clamp(5.0, 15.0);
    let b = [x + 9.0, y + (th - 30.0) / 2.0, w - 18.0, 30.0];
    let bar = |c: Rgba| Quad::new(b[0], b[1], b[2], b[3], c).radius(rad);
    if glass {
        // The frost: the desktop flattened by the blur (less as clarity rises), then the veil the shader lays on it.
        let f = lucent_render::frost_preset(&t.id, s.glass_frost_level as f32);
        ui.quad(bar(theme::rgba(170, 140, 220, 1.0)).opacity(0.85 * (1.0 - f.clarity / 0.9)));
        ui.quad(bar([f.tint_rgb[0], f.tint_rgb[1], f.tint_rgb[2], f.tint.min(0.6)]));
        if let Some(p) = theme::tint_palette(&s.glass_tint) {
            let c = |k: usize| [p[k][0], p[k][1], p[k][2], 0.45];
            ui.quad(bar(c(0)).ramp(1.0, [0.0, 0.5, 1.0], [c(0), c(1), c(2)]));
        }
    }
    let rim = if id == "transparent" { [1.0; 4] } else { t.border };
    ui.quad(bar(t.surface).border(1.0, rim));
    if t.sheen[0] > 0.0 {
        let wh = |a: f32| [1.0, 1.0, 1.0, a];
        ui.quad(bar(wh(0.0)).ramp(0.0, [0.0, t.sheen[2], 1.0], [wh(t.sheen[0]), wh(t.sheen[1]), wh(0.0)]));
    }
    // Start button: the glyph on the smoke (glass) or on the theme's lit tile (app-icon themes).
    let st = [b[0] + 5.0, b[1] + 5.0, 20.0, 20.0];
    let fill = if t.icon_theme { theme::lighten(t.surface, 0.04) } else if glass { [0.0, 0.0, 0.0, 0.36] } else { t.card };
    ui.quad(Quad::new(st[0], st[1], st[2], st[3], fill).radius(6.0));
    for q in crate::dock::brand_glyph(st, t.text, 1.0) {
        ui.quad(q);
    }
    // App tiles, the first one running (the accent dot), then the clock card at the end.
    let apps = [theme::rgba(0x2D, 0x8C, 0xFF, 1.0), theme::rgba(0xFF, 0x9F, 0x0A, 1.0), theme::rgba(0x30, 0xD1, 0x58, 1.0)];
    let card_w = 42.0;
    let room = ((b[2] - 31.0 - card_w - 6.0) / 21.0).floor().clamp(0.0, 3.0) as usize;
    for (k, c) in apps.iter().take(room).enumerate() {
        let ax = b[0] + 31.0 + k as f32 * 21.0;
        ui.quad(Quad::new(ax, b[1] + 6.0, 17.0, 17.0, *c).radius(4.0).ramp(0.0, [0.0, 0.5, 1.0], [theme::lighten(*c, 0.06), *c, theme::lighten(*c, -0.06)]));
        if k == 0 {
            ui.quad(Quad::new(ax + 4.5, b[1] + b[3] - 4.0, 8.0, 2.0, t.accent).radius(1.0));
        }
    }
    let cc = [b[0] + b[2] - card_w - 4.0, b[1] + 4.0, card_w, 22.0];
    ui.quad(Quad::new(cc[0], cc[1], cc[2], cc[3], t.card).radius(6.0));
    ui.label("20:19", 10.0, 600, cc[0], cc[2], cc[1] + cc[3] / 2.0, Align::Center, t.text);
    ui.label(name, 12.0, if on { 650 } else { 450 }, x, w, y + th + 14.0, Align::Center, if on { ui_t.text } else { ui_t.muted });
    ui.clicked([x - 3.0, y - 3.0, w + 6.0, THEME_TILE_H + 3.0])
}

/// The window animation styles (`window_animation_style`), « none » last.
const MOTIONS: [&str; 5] = ["genie", "pop", "glide", "windows", "none"];

/// The window of a motion preview at `k` (0 open, 1 in the dock): its slices (one for every style but the genie,
/// whose lower rows reach the dock first) and its opacity. `win` the open window, `slot` its icon in the dock.
fn motion_frame(id: &str, k: f32, win: [f32; 4], slot: [f32; 4]) -> (Vec<[f32; 4]>, f32) {
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let mix = |a: [f32; 4], b: [f32; 4], t: f32| [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t);
    let k = k.clamp(0.0, 1.0);
    match id {
        "genie" => {
            const SLICES: usize = 8;
            let h = win[3] / SLICES as f32;
            let slices = (0..SLICES)
                .map(|i| {
                    // The bottom slice leads, the top one follows.
                    let lag = (SLICES - 1 - i) as f32 / SLICES as f32 * 0.45;
                    let t = ease(((k - lag * (1.0 - k)) / (1.0 - lag * 0.5)).clamp(0.0, 1.0));
                    let row = [win[0], win[1] + i as f32 * h, win[2], h];
                    let end = [slot[0], slot[1] + i as f32 * slot[3] / SLICES as f32, slot[2], slot[3] / SLICES as f32];
                    mix(row, end, t)
                })
                .collect();
            (slices, 1.0 - ease(((k - 0.8) / 0.2).clamp(0.0, 1.0)))
        }
        // Shrinks straight into its icon.
        "pop" => (vec![mix(win, slot, ease(k))], 1.0 - ease(((k - 0.7) / 0.3).clamp(0.0, 1.0))),
        // Slides down to the dock as it fades, keeping its size.
        "glide" => {
            let to = [win[0], slot[1] + slot[3] - win[3] * 0.4, win[2], win[3]];
            (vec![mix(win, to, ease(k))], 1.0 - ease(k))
        }
        // Windows' own: a small shrink and fade in place.
        "windows" => {
            let s = 1.0 - 0.15 * ease(k);
            let (w, h) = (win[2] * s, win[3] * s);
            (vec![[win[0] + (win[2] - w) / 2.0, win[1] + (win[3] - h) / 2.0 + 4.0 * ease(k), w, h]], 1.0 - ease(k))
        }
        // None: gone at once.
        _ => (vec![win], if k < 0.5 { 1.0 } else { 0.0 }),
    }
}

/// One window animation style: a sample desktop, the bar and a window that closes into it then opens back out while
/// `play` runs (its progress over the cycle). True when clicked.
fn motion_tile(ui: &mut Ui, cell: [f32; 4], id: &str, name: &str, on: bool, play: Option<f32>) -> bool {
    let t = ui.t().clone();
    let [x, y, w, _] = cell;
    let th = THEME_THUMB_H;
    let hover = ui.hovered([x, y, w, th]);
    if on || hover {
        ui.quad(Quad::new(x - 3.0, y - 3.0, w + 6.0, th + 6.0, [0.0; 4]).radius(14.0).border(2.0, if on { t.accent } else { t.track }));
    }
    let (d0, d1, d2) = (theme::rgba(120, 160, 255, 1.0), theme::rgba(170, 120, 230, 1.0), theme::rgba(255, 140, 190, 1.0));
    ui.quad(Quad::new(x, y, w, th, d0).radius(11.0).ramp(2.0, [0.0, 0.5, 1.0], [d0, d1, d2]));
    let bar = [x + w * 0.25, y + th - 16.0, w * 0.5, 11.0];
    ui.quad(Quad::new(bar[0], bar[1], bar[2], bar[3], [1.0, 1.0, 1.0, 0.55]).radius(5.5));
    let slot = [x + w / 2.0 - 4.0, bar[1] + 2.0, 8.0, 7.0];
    ui.quad(Quad::new(slot[0], slot[1], slot[2], slot[3], theme::rgba(0x2D, 0x8C, 0xFF, 1.0)).radius(2.0));
    let win = [x + w * 0.22, y + 9.0, w * 0.56, th - 36.0];
    // Closing over the first half, opening back over the second.
    let k = play.map_or(0.0, |p| if p < 0.5 { p * 2.0 } else { 2.0 - p * 2.0 });
    let (slices, alpha) = motion_frame(id, k, win, slot);
    let one = slices.len() == 1;
    for r in slices {
        let q = Quad::new(r[0], r[1], r[2], r[3], [0.97, 0.97, 0.99, 0.95 * alpha]);
        ui.quad(if one { q.radius((r[3] * 0.12).min(6.0)) } else { q });
    }
    if k < 0.05 {
        // The title bar's three dots, while the window is whole.
        for (i, c) in [theme::rgba(255, 95, 87, 1.0), theme::rgba(254, 188, 46, 1.0), theme::rgba(40, 200, 64, 1.0)].iter().enumerate() {
            ui.quad(Quad::new(win[0] + 6.0 + i as f32 * 7.0, win[1] + 5.0, 4.0, 4.0, *c).radius(2.0));
        }
    }
    ui.label(name, 12.0, if on { 650 } else { 450 }, x, w, y + th + 14.0, Align::Center, if on { t.text } else { t.muted });
    ui.clicked([x - 3.0, y - 3.0, w + 6.0, THEME_TILE_H + 3.0])
}

fn tint_dot(v: &str) -> Rgba {
    theme::tint_palette(v).map_or([0.92, 0.94, 0.97, 1.0], |p| [p[0][0], p[0][1], p[0][2], 1.0])
}

/// JAKIM e-Solat zones by state (« SGR01 » + its districts), checked against e-Solat on 2026-12-12.
const JAKIM_STATES: &[&str] = &["JHR", "KDH", "KTN", "MLK", "NGS", "PHG", "PLS", "PNG", "PRK", "SBH", "SGR", "SWK", "TRG", "WLY"];
const JAKIM_JHR: &[&str] = &["JHR01", "JHR02", "JHR03", "JHR04"];
const JAKIM_KDH: &[&str] = &["KDH01", "KDH02", "KDH03", "KDH04", "KDH05", "KDH06", "KDH07"];
const JAKIM_KTN: &[&str] = &["KTN01", "KTN02"];
const JAKIM_MLK: &[&str] = &["MLK01"];
const JAKIM_NGS: &[&str] = &["NGS01", "NGS02", "NGS03"];
const JAKIM_PHG: &[&str] = &["PHG01", "PHG02", "PHG03", "PHG04", "PHG05", "PHG06", "PHG07"];
const JAKIM_PLS: &[&str] = &["PLS01"];
const JAKIM_PNG: &[&str] = &["PNG01"];
const JAKIM_PRK: &[&str] = &["PRK01", "PRK02", "PRK03", "PRK04", "PRK05", "PRK06", "PRK07"];
const JAKIM_SBH: &[&str] = &["SBH01", "SBH02", "SBH03", "SBH04", "SBH05", "SBH06", "SBH07", "SBH08", "SBH09"];
const JAKIM_SGR: &[&str] = &["SGR01", "SGR02", "SGR03"];
const JAKIM_SWK: &[&str] = &["SWK01", "SWK02", "SWK03", "SWK04", "SWK05", "SWK06", "SWK07", "SWK08", "SWK09"];
const JAKIM_TRG: &[&str] = &["TRG01", "TRG02", "TRG03", "TRG04"];
const JAKIM_WLY: &[&str] = &["WLY01", "WLY02"];

fn jakim_state_name(code: &str) -> &'static str {
    match code {
        "JHR" => "Johor",
        "KDH" => "Kedah",
        "KTN" => "Kelantan",
        "MLK" => "Melaka",
        "NGS" => "Negeri Sembilan",
        "PHG" => "Pahang",
        "PLS" => "Perlis",
        "PNG" => "Pulau Pinang",
        "PRK" => "Perak",
        "SBH" => "Sabah",
        "SGR" => "Selangor",
        "SWK" => "Sarawak",
        "TRG" => "Terengganu",
        "WLY" => "Wilayah Persekutuan",
        _ => "",
    }
}

/// « SGR01 · Gombak, Petaling… »: the zone code and its districts.
fn jakim_zone_name(code: &str) -> &'static str {
    match code {
        "JHR01" => "JHR01 · Pulau Aur, Pemanggil",
        "JHR02" => "JHR02 · Johor Bahru, Kota Tinggi, Mersing, Kulai",
        "JHR03" => "JHR03 · Kluang, Pontian",
        "JHR04" => "JHR04 · Batu Pahat, Muar, Segamat, Tangkak",
        "KDH01" => "KDH01 · Kota Setar, Kubang Pasu, Pokok Sena",
        "KDH02" => "KDH02 · Kuala Muda, Yan, Pendang",
        "KDH03" => "KDH03 · Padang Terap, Sik",
        "KDH04" => "KDH04 · Baling",
        "KDH05" => "KDH05 · Bandar Baharu, Kulim",
        "KDH06" => "KDH06 · Langkawi",
        "KDH07" => "KDH07 · Puncak Gunung Jerai",
        "KTN01" => "KTN01 · Kota Bharu, Bachok, Machang, Pasir Mas, Tumpat, Kuala Krai",
        "KTN02" => "KTN02 · Gua Musang, Jeli, Lojing",
        "MLK01" => "MLK01 · Melaka",
        "NGS01" => "NGS01 · Tampin, Jempol",
        "NGS02" => "NGS02 · Jelebu, Kuala Pilah, Rembau",
        "NGS03" => "NGS03 · Port Dickson, Seremban",
        "PHG01" => "PHG01 · Pulau Tioman",
        "PHG02" => "PHG02 · Kuantan, Pekan, Muadzam Shah",
        "PHG03" => "PHG03 · Jerantut, Temerloh, Maran, Bera",
        "PHG04" => "PHG04 · Bentong, Lipis, Raub",
        "PHG05" => "PHG05 · Genting Sempah, Janda Baik, Bukit Tinggi",
        "PHG06" => "PHG06 · Cameron Highlands, Genting Highlands, Bukit Fraser",
        "PHG07" => "PHG07 · Rompin",
        "PLS01" => "PLS01 · Kangar, Padang Besar, Arau",
        "PNG01" => "PNG01 · Pulau Pinang",
        "PRK01" => "PRK01 · Tapah, Slim River, Tanjung Malim",
        "PRK02" => "PRK02 · Kuala Kangsar, Sg. Siput, Ipoh, Batu Gajah, Kampar",
        "PRK03" => "PRK03 · Lenggong, Pengkalan Hulu, Grik",
        "PRK04" => "PRK04 · Temengor, Belum",
        "PRK05" => "PRK05 · Teluk Intan, Bagan Datuk, Seri Iskandar, Lumut, Sitiawan",
        "PRK06" => "PRK06 · Selama, Taiping, Bagan Serai, Parit Buntar",
        "PRK07" => "PRK07 · Bukit Larut",
        "SBH01" => "SBH01 · Sandakan (Timur), Sukau",
        "SBH02" => "SBH02 · Beluran, Telupid, Sandakan (Barat)",
        "SBH03" => "SBH03 · Lahad Datu, Kunak, Semporna, Tawau (Timur)",
        "SBH04" => "SBH04 · Tawau, Balong, Merotai, Kalabakan",
        "SBH05" => "SBH05 · Kudat, Kota Marudu, Pitas, Pulau Banggi",
        "SBH06" => "SBH06 · Gunung Kinabalu",
        "SBH07" => "SBH07 · Kota Kinabalu, Ranau, Kota Belud, Tuaran, Papar",
        "SBH08" => "SBH08 · Keningau, Tambunan, Nabawan, Pensiangan",
        "SBH09" => "SBH09 · Beaufort, Kuala Penyu, Sipitang, Tenom",
        "SGR01" => "SGR01 · Gombak, Petaling, Sepang, Hulu Langat, Hulu Selangor, Shah Alam",
        "SGR02" => "SGR02 · Kuala Selangor, Sabak Bernam",
        "SGR03" => "SGR03 · Klang, Kuala Langat",
        "SWK01" => "SWK01 · Limbang, Lawas, Sundar, Trusan",
        "SWK02" => "SWK02 · Miri, Niah, Bekenu, Sibuti, Marudi",
        "SWK03" => "SWK03 · Bintulu, Belaga, Tatau, Sebauh",
        "SWK04" => "SWK04 · Sibu, Mukah, Dalat, Song, Kanowit, Kapit",
        "SWK05" => "SWK05 · Sarikei, Matu, Julau, Daro, Bintangor",
        "SWK06" => "SWK06 · Sri Aman, Lubok Antu, Betong, Saratok",
        "SWK07" => "SWK07 · Serian, Simunjan, Samarahan, Sebuyau",
        "SWK08" => "SWK08 · Kuching, Bau, Lundu, Sematan",
        "SWK09" => "SWK09 · Kampung Patarikan",
        "TRG01" => "TRG01 · Kuala Terengganu, Marang, Kuala Nerus",
        "TRG02" => "TRG02 · Besut, Setiu",
        "TRG03" => "TRG03 · Hulu Terengganu",
        "TRG04" => "TRG04 · Dungun, Kemaman",
        "WLY01" => "WLY01 · Kuala Lumpur, Putrajaya",
        "WLY02" => "WLY02 · Labuan",
        _ => "",
    }
}

/// Aladhan methods offered for a city (`PRAYER_METHODS`).
fn method_name(id: &str) -> &'static str {
    match id {
        "3" => "MWL",
        "12" => "UOIF (France)",
        "2" => "ISNA",
        "4" => "Umm al-Qura",
        "17" => "JAKIM (Malaysia)",
        _ => "",
    }
}

fn clock_label<const N: usize>(s: &Settings) -> String {
    s.world_clocks.get(N).map(|c| c.label.clone()).unwrap_or_default()
}

fn clock_zone<const N: usize>(s: &Settings) -> String {
    s.world_clocks.get(N).map(|c| c.time_zone.clone()).unwrap_or_default()
}

fn clock_mut<const N: usize>(s: &mut Settings) -> &mut WorldClock {
    while s.world_clocks.len() <= N {
        s.world_clocks.push(WorldClock { label: String::new(), time_zone: String::new() });
    }
    &mut s.world_clocks[N]
}

fn set_clock_label<const N: usize>(s: &mut Settings, v: &str) {
    clock_mut::<N>(s).label = v.trim().into();
}

fn set_clock_zone<const N: usize>(s: &mut Settings, v: &str) {
    clock_mut::<N>(s).time_zone = v.trim().into();
}

type Account = (&'static str, &'static [(&'static str, &'static str)], Option<&'static str>);

/// `AI_ACCOUNTS` / `OTHER_ACCOUNTS`: name, (secret, label) fields, note.
const AI_ACCOUNTS: [Account; 6] = [
    ("Claude", &[("claude_session_key", "account.claude.session"), ("claude_oauth_token", "account.claude.oauth")], Some("account.claude.note")),
    ("ChatGPT", &[("chatgpt_access_token", "account.chatgpt.token"), ("chatgpt_account_id", "account.chatgpt.account")], Some("account.chatgpt.note")),
    ("Gemini", &[("gemini_oauth_token", "account.gemini.token"), ("gemini_project_id", "account.gemini.project")], None),
    ("Grok (xAI)", &[("xai_management_key", "account.grok.key"), ("xai_team_id", "account.grok.team")], None),
    ("DeepSeek", &[("deepseek_api_key", "account.apiKey")], None),
    ("GLM (Z.ai)", &[("glm_api_key", "account.glm.key")], None),
];
const OTHER_ACCOUNTS: [Account; 11] = [
    ("Stripe", &[("stripe_api_key", "account.stripe.key")], None),
    ("Polar", &[("polar_access_token", "account.polar.token")], None),
    ("Dodo Payments", &[("dodo_api_key", "account.apiKey")], None),
    ("DataFast", &[("datafast_api_key", "account.datafast.key")], None),
    ("Gmail", &[("gmail_oauth_token", "account.gmail.oauth"), ("gmail_app_password", "account.gmail.appPassword")], None),
    ("X", &[("x_bearer_token", "account.x.token")], None),
    ("YouTube", &[("youtube_api_key", "account.youtube.key")], None),
    ("Instagram", &[("instagram_access_token", "account.instagram.token")], None),
    ("GitHub", &[("github_token", "account.github.token")], None),
    ("Steam", &[("steam_api_key", "account.steam.key"), ("steam_id", "account.steam.id")], None),
    // The LED strip widget (local network): the Tapo account and the strip's address.
    ("Tapo", &[("tapo_email", "account.tapo.email"), ("tapo_password", "account.tapo.password"), ("tapo_ip", "account.tapo.ip")], None),
];

/// A starter recipe (`STARTER_RECIPES` in recipes.ts): look + layout in one click.
pub struct Recipe {
    pub id: &'static str,
    theme: &'static str,
    size: &'static str,
    position: &'static str,
    tint: &'static str,
    frost: Option<f64>,
    bulge: Option<bool>,
    auto_hide: bool,
    /// Widget id and size of each tile.
    pub layout: &'static [(&'static str, &'static str)],
}

pub const RECIPES: [Recipe; 3] = [
    Recipe {
        id: "minimal-dock",
        theme: "liquid-glass",
        size: "medium",
        position: "bottom",
        tint: "clear",
        frost: Some(0.2),
        bulge: Some(true),
        auto_hide: true,
        layout: &[("apps", "auto"), ("hidden-tray", "auto"), ("clock", "1x1")],
    },
    Recipe {
        id: "power-dev",
        theme: "obsidian",
        size: "compact",
        position: "top",
        tint: "smoke",
        frost: None,
        bulge: None,
        auto_hide: false,
        layout: &[
            ("search", "2x1"),
            ("apps", "auto"),
            ("desktops", "2x1"),
            ("github", "3x1"),
            ("claude", "2x1"),
            ("cpu", "1x1"),
            ("gpu", "1x1"),
            ("ram", "1x1"),
            ("clipboard", "1x1"),
            ("hidden-tray", "auto"),
            ("clock", "1x1"),
        ],
    },
    Recipe {
        id: "win11-strip",
        theme: "matte-glass",
        size: "compact",
        position: "bottom",
        tint: "clear",
        frost: Some(0.6),
        bulge: Some(false),
        auto_hide: false,
        // No « Réseau » tile: live network speed is not a taskbar's job (Settings › Modules adds it back).
        layout: &[("search", "2x1"), ("apps", "auto"), ("media", "2x1"), ("hidden-tray", "auto"), ("volume", "1x1"), ("battery", "1x1"), ("clock", "1x1")],
    },
];

impl Recipe {
    pub fn name(&self, lang: Lang) -> String {
        dk(lang, &format!("recipes.{}.name", self.id), self.id)
    }

    pub fn desc(&self, lang: Lang) -> String {
        dk(lang, &format!("recipes.{}.desc", self.id), "")
    }

    /// Its look (`applyRecipe`: whitelisted appearance keys only).
    pub fn apply(&self, s: &mut Settings) {
        s.theme = self.theme.into();
        s.size = self.size.into();
        s.position = self.position.into();
        s.glass_tint = self.tint.into();
        if let Some(f) = self.frost {
            s.glass_frost_level = f;
        }
        if let Some(b) = self.bulge {
            s.glass_bulge = b;
        }
        s.clear_mode = false;
        s.auto_hide_dock = self.auto_hide;
    }

    /// Its layout with fresh instance ids; a desktop (no battery) gets no power tile.
    pub fn items(&self) -> Vec<Item> {
        let stamp = chrono::Utc::now().timestamp_millis();
        let battery = lucent_core::win32::power::has_battery();
        self.layout
            .iter()
            .filter(|(w, _)| *w != "battery" || battery)
            .enumerate()
            .map(|(i, (w, span))| Item { instance: format!("{w}-{stamp:x}{i:x}"), widget: (*w).into(), span: picker::span_of(span) })
            .collect()
    }
}

fn data_dir() -> String {
    std::env::var("APPDATA").map(|a| format!("{a}\\lucent")).unwrap_or_default()
}

/// False for « forget a secret » when that secret is not stored: nothing to remove.
fn stored(cmd: Cmd, c: &Ctx) -> bool {
    !matches!(cmd, Cmd::Forget(name) if !c.secrets.iter().any(|s| s == name))
}

fn calendar_status(c: &Ctx) -> String {
    let p = c.data.provider("calendar");
    match text(p, "status") {
        "ok" | "simulated" => ui_fill(c.lang, "settings.upcomingEvents", &[("count", &list(&p["data"], "events").len().to_string())]),
        "error" => format!("{} · {}", tr(c.lang, "settings.status.error"), text(p, "error")),
        _ if c.secrets.iter().any(|s| s == "ics_urls") => tr(c.lang, "common.loading").into(),
        _ => tr(c.lang, "settings.status.unconfigured").into(),
    }
}

#[allow(clippy::too_many_lines)]
fn build() -> Table {
    use Label::{Clock, Key as K, Native, Raw};
    let mut b = B { t: Table { rows: Vec::new(), secs: Vec::new() }, tab: Tab::General };
    let dock_height = Ctl::Slider {
        get: Settings::dock_content_height,
        set: set_dock_height_from_dial,
        min: MIN_BAR_HEIGHT,
        max: MAX_BAR_HEIGHT,
        step: 1.0,
        fmt: px,
    };
    macro_rules! toggle {
        ($($f:ident).+) => {
            Ctl::Toggle(|s| s.$($f).+, |s, v| s.$($f).+ = v)
        };
    }
    macro_rules! text {
        ($ph:expr, $($f:ident).+) => {
            Ctl::Text(Field { get: |s| s.$($f).+.clone(), set: |s, v| s.$($f).+ = v.trim().into(), placeholder: $ph })
        };
    }
    // A number field, clamped; anything that is not a number leaves the setting as it was.
    macro_rules! number {
        ($ph:expr, $lo:expr, $hi:expr, $t:ty, $($f:ident).+) => {
            Field {
                get: |s| show_num(s.$($f).+ as f64),
                set: |s, v| {
                    if let Some(x) = parse(v) {
                        s.$($f).+ = x.clamp($lo as f64, $hi as f64) as $t;
                    }
                },
                placeholder: $ph,
            }
        };
    }

    // ------------------------------------------------ General
    b.sec(K("settings.dock"), None);
    b.row(Label::None, None, Ctl::Custom(Custom::Screens));
    // shortcut: left / right columns are not drawn by the native dock yet (a horizontal capsule only); they stay out
    // of the choice until the vertical layout lands.
    b.row(K("settings.position"), Some("settings.dragHint"), seg(&["bottom", "top", "left", "right"], |s| s.position.clone(), |s, v| s.position = v.into(), |l, v| dk(l, &format!("menu.{v}"), v)));
    b.row(
        K("settings.visibility"),
        Some("settings.autoHideDockHint"),
        seg(
            &["always", "auto"],
            |s| {
                // Desktop-only has its own toggle below. Leave Always visible available to click.
                if s.auto_hide_dock { "auto" } else if s.desktop_only { "desktop" } else { "always" }.into()
            },
            |s, v| {
                // An auto-hiding bar keeps no band of the screen: picking it gives the reserve up, and the other way round.
                s.auto_hide_dock = v == "auto";
                if s.auto_hide_dock {
                    s.window_overlap = "float".into();
                } else {
                    s.desktop_only = false;
                }
            },
            |l, v| tr(l, if v == "auto" { "settings.autoHideShort" } else { "settings.alwaysVisible" }).into(),
        ),
    );
    b.row(K("settings.visibleOnDesktop"), Some("settings.visibleOnDesktopHint"), toggle!(dock_visible_on_desktop)).show = |s| s.auto_hide_dock;
    b.row(
        K("settings.autoHideStyle"),
        None,
        seg(&["slide", "scale", "fade"], |s| s.auto_hide_style.clone(), |s, v| s.auto_hide_style = v.into(), |l, v| {
            tr(l, match v {
                "fade" => "settings.autoHideFade",
                "scale" => "settings.autoHideScale",
                _ => "settings.autoHideSlide",
            })
            .into()
        }),
    )
    .show = |s| s.auto_hide_dock;
    b.row(K("settings.dwellReveal"), None, toggle!(fullscreen_dwell_reveal)).show = |s| s.hide_on_fullscreen;
    b.row(
        K("settings.windowOverlap"),
        Some("settings.windowOverlapHint"),
        seg(&["float", "reserve"], |s| s.window_overlap.clone(), |s, v| {
            s.window_overlap = v.into();
            if v == "reserve" {
                s.auto_hide_dock = false;
            }
        }, |l, v| tr(l, if v == "reserve" { "settings.overlapReserve" } else { "settings.overlapFloat" }).into()),
    );
    b.row(
        K("settings.barStyle"),
        Some("settings.barStyleHint"),
        seg(
            &["floating", "full", "adaptive"],
            |s| (if s.adaptive_bar { "adaptive" } else if s.full_width { "full" } else { "floating" }).into(),
            |s, v| (s.full_width, s.adaptive_bar) = (v == "full", v == "adaptive"),
            |l, v| {
                tr(l, match v {
                    "full" => "settings.barFull",
                    "adaptive" => "settings.barAdaptive",
                    _ => "settings.barFloating",
                })
                .into()
            },
        ),
    );
    b.row(K("settings.dockOffset"), Some("settings.dockOffsetHint"), Ctl::Slider { get: |s| s.dock_offset.min(48.0), set: |s, v| s.dock_offset = v, min: 0.0, max: 48.0, step: 1.0, fmt: px });
    b.row(K("settings.hideFullscreen"), Some("settings.hideFullscreenHint"), toggle!(hide_on_fullscreen));
    b.row(K("settings.unreadBadges"), Some("settings.unreadBadgesHint"), toggle!(unread_badges));
    b.row(K("settings.macosWindowAnimation"), Some("settings.macosWindowAnimationHint"), toggle!(macos_window_animation));
    b.row(
        K("settings.windowAnimationStyle"),
        None,
        Ctl::Custom(Custom::Motions),
    )
    .show = |s| s.macos_window_animation;
    b.row(
        K("settings.animSpeed"),
        Some("settings.animSpeedHint"),
        seg(&["fast", "normal", "smooth"], |s| s.window_animation_speed.clone(), |s, v| s.window_animation_speed = v.into(), |l, v| dk(l, &format!("anim.speed.{v}"), v)),
    )
    .show = |s| s.macos_window_animation;

    b.sec(K("settings.taskbar"), Some("settings.taskbarDesc"));
    b.row(
        K("settings.nativeTaskbar"),
        None,
        seg(&["completely_hidden", "auto_hide", "native"], |s| s.taskbar_mode.clone(), |s, v| s.taskbar_mode = v.into(), |l, v| {
            tr(
                l,
                match v {
                    "completely_hidden" => "settings.taskbar.hidden",
                    "auto_hide" => "settings.taskbar.autoHide",
                    _ => "settings.taskbar.keep",
                },
            )
            .into()
        }),
    );

    b.sec(K("settings.group.general"), None);
    b.row(K("settings.language"), Some("settings.languageHint"), seg(&LANG_CODES, |s| Lang::parse(&s.language).code().into(), |s, v| s.language = v.into(), |_, v| lang_name(v).into()));
    b.row(K("settings.font"), None, seg(&lucent_render::FONTS, |s| s.font.clone(), |s, v| s.font = v.into(), |_, v| v.into()));
    b.row(
        K("settings.dateFormat"),
        Some("settings.dateFormatHint"),
        seg(&["auto", "dmy", "mdy", "ymd"], |s| s.date_format.clone(), |s, v| s.date_format = v.into(), |l, v| match v {
            "dmy" => "DD/MM/YYYY".into(),
            "mdy" => "MM/DD/YYYY".into(),
            "ymd" => "YYYY-MM-DD".into(),
            _ => tr(l, "settings.timeAuto").into(),
        }),
    );
    b.row(
        K("settings.timeFormat"),
        Some("settings.timeFormatHint"),
        seg(&["auto", "12h", "24h"], |s| s.time_format.clone(), |s, v| s.time_format = v.into(), |l, v| {
            tr(
                l,
                match v {
                    "12h" => "settings.time12",
                    "24h" => "settings.time24",
                    _ => "settings.timeAuto",
                },
            )
            .into()
        }),
    );
    // shortcut: only the setting is saved here; writing the Run key needs the user's go-ahead and lands in Step 4b.
    b.row(K("settings.launchAtLogin"), None, toggle!(launch_at_login));
    // One lone Win press cannot do both.
    b.row(
        K("settings.winKeyMenu"),
        Some("settings.winKeyMenuHint"),
        Ctl::Toggle(|s| s.win_key_menu, |s, v| {
            s.win_key_menu = v;
            s.win_key_search &= !v;
        }),
    );
    b.row(
        K("settings.winKeySearch"),
        Some("settings.winKeySearchHint"),
        Ctl::Toggle(|s| s.win_key_search, |s, v| {
            s.win_key_search = v;
            s.win_key_menu &= !v;
        }),
    );
    b.row(K("settings.altTab"), Some("settings.altTabHint"), toggle!(alt_tab));
    b.row(K("settings.appHotkeys"), Some("settings.appHotkeysHint"), toggle!(app_hotkeys));
    b.row(K("settings.altTabHover"), None, toggle!(alt_tab_hover)).show = |s| s.alt_tab;
    b.row(K("settings.adminKeys"), Some("settings.adminKeysHint"), toggle!(admin_keys)).show = |s| s.alt_tab || s.win_key_menu;
    b.row(K("settings.searchHotkey"), Some("settings.searchHotkeyHint"), toggle!(search_hotkey));
    // The Lucent menu's options as a grid of tiles: a lit tile is shown in the menu, a click hides or shows it.
    b.tab = Tab::Sysmenu;
    b.sec(K("settings.sysmenuTools"), Some("settings.sysmenuToolsHint"));
    b.row(Label::None, None, Ctl::Custom(Custom::MenuOpts));

    // ------------------------------------------------ Appearance
    b.tab = Tab::Appearance;
    // One choice first (the material); then only what that material uses, so no row is there for nothing.
    b.sec(K("settings.material"), Some("settings.materialHint"));
    b.row(Label::None, None, seg(&MATERIALS, |s| material_of(s).into(), set_material, |l, v| dk(l, &format!("settings.material.{v}"), v)));
    b.row(K("settings.surface"), None, Ctl::Custom(Custom::Themes(false))).show = |s| material_of(s) == "solid";
    b.sec(K("settings.glassCard"), None);
    b.row(K("settings.glassStyle"), Some("settings.glassStyleHint"), seg(&STYLE_SEG, |s| style_of(s).unwrap_or("custom").into(), apply_style, |l, v| dk(l, &format!("style.{v}"), if v == "aura" { "Aura" } else { v }))).show = glass_theme;
    // Same ranges as SettingsModal's dials and the core's load-time clamps (50..200 %); moving one makes the style « Custom ».
    b.row(K("settings.frost"), None, Ctl::Slider { get: |s| s.glass_frost_level, set: |s, v| s.glass_frost_level = v, min: 0.0, max: 1.0, step: 0.05, fmt: pct }).show = glass_theme;
    b.row(K("settings.refraction"), Some("settings.refractionHint"), Ctl::Slider { get: |s| s.glass_refraction, set: |s, v| s.glass_refraction = v, min: 0.5, max: 2.0, step: 0.05, fmt: pct }).show = glass_theme;
    b.row(
        K("settings.glassTint"),
        Some("settings.glassTintHint"),
        Ctl::Seg { values: &TINTS, get: |s| s.glass_tint.clone(), set: |s, v| s.glass_tint = v.into(), name: |l, v| dk(l, &format!("tint.{v}"), v), dot: Some(tint_dot) },
    )
    .show = glass_theme;
    b.sec(K("settings.shapeColor"), None);
    b.row(K("settings.dockRadius"), Some("settings.dockRadiusHint"), Ctl::Slider { get: |s| s.dock_radius, set: |s, v| s.dock_radius = v, min: 8.0, max: 34.0, step: 1.0, fmt: px });
    b.row(
        K("settings.size"),
        None,
        seg(
            DOCK_SIZE_PRESETS,
            |s| s.size.split_once('/').map_or(s.size.as_str(), |(size, _)| size).into(),
            set_dock_size_preset,
            |l, v| dk(l, &format!("size.{v}"), v),
        ),
    );
    b.row(K("settings.dockHeight"), None, dock_height);
    b.row(
        K("settings.accent"),
        None,
        Ctl::Seg { values: &ACCENTS, get: |s| s.accent.to_ascii_uppercase(), set: |s, v| s.accent = v.into(), name: |_, _| String::new(), dot: Some(|v| theme::hex(v).unwrap_or([1.0; 4])) },
    );
    // The whole spectrum under the swatches: a rainbow track, any hue.
    b.row(Label::None, None, Ctl::Slider { get: accent_hue, set: |s, v| s.accent = hue_hex(v), min: 0.0, max: 359.0, step: 1.0, fmt: deg });
    b.row(K("sysmenu.bulge"), Some("sysmenu.bulgeHint"), toggle!(glass_bulge));
    b.sec(K("settings.glassAdvanced"), None);
    b.row(K("settings.barBackground"), Some("settings.barBackgroundHint"), seg(&["single", "separate"], |s| if s.clear_mode { "separate" } else { "single" }.into(), |s, v| s.clear_mode = v == "separate", |l, v| dk(l, &format!("settings.barBackground.{v}"), v)));
    b.row(K("sysmenu.captureVisible"), Some("settings.captureVisibleHint"), toggle!(capture_visible)).show = glass_theme;
    b.sec(Native(Text::StartButton), None);
    b.row(Label::None, None, Ctl::Actions(&[(K("startbtn.change"), Cmd::StartImage), (K("startbtn.reset"), Cmd::ResetStartImage)]));
    b.row(K("frame.fit"), None, seg(&["cover", "contain"], |s| s.start_button_fit.clone(), |s, v| s.start_button_fit = v.into(), |l, v| dk(l, &format!("frame.{v}"), v))).show = |s| s.start_button_image_path.is_some();
    b.row(
        Native(Text::ButtonWidth),
        None,
        Ctl::Slider { get: |s| s.start_button_width, set: |s, v| s.start_button_width = v, min: 1.0, max: 20.0, step: 0.25, fmt: |l, v| format!("×{}", format::max_decimal(l, v, 2)) },
    );

    // ------------------------------------------------ Widgets
    // ------------------------------------------------ Music
    b.tab = Tab::Music;
    b.sec(K("settings.music"), None);
    b.row(K("settings.soundWave"), None, toggle!(sound_wave));
    b.row(K("settings.musicBulge"), None, Ctl::Slider { get: |s| s.music_bulge, set: |s, v| s.music_bulge = v, min: 0.05, max: 2.0, step: 0.05, fmt: |_, v| format!("{} %", (v * 100.0).round()) });
    b.row(K("sysmenu.ambiance"), Some("settings.ambianceHintUi"), toggle!(music_ambiance));
    b.row(K("settings.showLyrics"), Some("settings.showLyricsHint"), toggle!(show_lyrics));
    b.row(K("settings.accentControls"), None, toggle!(accent_controls));
    b.row(K("settings.volumeStep"), None, Ctl::Slider { get: |s| s.volume_step, set: |s, v| s.volume_step = v, min: 1.0, max: 20.0, step: 1.0, fmt: |_, v| format!("{} %", v.round()) });

    // ------------------------------------------------ Gaming
    b.tab = Tab::Gaming;
    b.sec(Raw(LAUNCHER), None);
    b.row(Label::None, None, Ctl::Custom(Custom::Launcher));
    b.sec(K("settings.gamePerformance"), None);
    b.row(K("settings.gameMode"), None, toggle!(game_mode));
    b.row(K("settings.ecoMode"), Some("settings.ecoModeHint"), toggle!(eco_mode));

    b.tab = Tab::Widgets;
    b.sec(K("settings.addWidgets"), Some("settings.addWidgetsDesc"));
    b.row(Label::None, None, Ctl::Custom(Custom::Screens));
    b.row(Label::None, None, Ctl::Actions(&[(K("menu.addWidgets"), Cmd::Picker)]));
    b.sec(K("settings.dock"), None);
    b.row(K("settings.lockWidgets"), Some("settings.lockWidgetsHint"), toggle!(lock_widgets));
    b.row(K("settings.lockBarSize"), Some("settings.lockBarSizeHint"), toggle!(lock_bar_size));
    b.row(K("settings.iconMagnify"), Some("settings.iconMagnifyHint"), toggle!(icon_magnify));
    b.row(K("settings.dimMinimized"), Some("settings.dimMinimizedHint"), toggle!(dim_minimized));
    b.row(K("settings.minimizedOpacity"), None, Ctl::Slider { get: |s| s.minimized_opacity, set: |s, v| s.minimized_opacity = v, min: 0.2, max: 1.0, step: 0.04, fmt: pct }).show = |s| s.dim_minimized;
    b.row(K("settings.appsScope"), Some("settings.appsScopeHint"), seg(&["all", "monitor"], |s| s.apps_scope.clone(), |s, v| s.apps_scope = v.into(), |l, v| dk(l, &format!("settings.appsScope.{v}"), v)));
    b.row(
        K("settings.appsMax"),
        Some("settings.appsMaxHint"),
        seg(&["0", "4", "6", "8", "10", "12"], |s| s.apps_max.to_string(), |s, v| s.apps_max = v.parse().unwrap_or(0), |l, v| if v == "0" { tr(l, "settings.appsMax.all").into() } else { v.into() }),
    );
    b.row(
        K("settings.appVolumeStep"),
        Some("settings.appVolumeStepHint"),
        seg(&["1", "2", "5"], |s| s.app_volume_step.to_string(), |s, v| s.app_volume_step = v.parse().unwrap_or(2), |l, v| format::percent(l, v.parse().unwrap_or(0.0))),
    );
    b.sec(K("settings.weather"), Some("settings.weatherDesc"));
    b.row(K("weather.searchCity"), None, Ctl::Custom(Custom::Weather));
    b.row(K("settings.cityLabel"), None, text!("Paris", providers.weather_city));
    b.row(
        K("settings.latLon"),
        None,
        Ctl::Pair(number!("48.85", -90.0, 90.0, f64, providers.weather_latitude), number!("2.35", -180.0, 180.0, f64, providers.weather_longitude)),
    );
    b.row(
        K("settings.units"),
        None,
        seg(&["c", "f"], |s| (if s.providers.weather_fahrenheit { "f" } else { "c" }).into(), |s, v| s.providers.weather_fahrenheit = v == "f", |_, v| (if v == "f" { "°F" } else { "°C" }).into()),
    );
    b.sec(K("prayer.name"), Some("prayer.setup"));
    b.row(
        Label::None,
        None,
        seg(&["mawaqit", "city"], |s| s.prayer.source.clone(), |s, v| s.prayer.source = v.into(), |l, v| tr(l, if v == "city" { "prayer.sourceCity" } else { "prayer.sourceMawaqit" }).into()),
    );
    b.row(Label::None, None, Ctl::Custom(Custom::Prayer));
    b.row(K("prayer.method"), None, seg(&["3", "12", "2", "4", "17"], |s| s.prayer.method.to_string(), |s, v| s.prayer.method = v.parse().unwrap_or(3), |_, v| method_name(v).into())).show = |s| s.prayer.source == "city";
    // JAKIM (Malaysia): the official zone, read from e-Solat; a state first, then its zones.
    b.row(K("prayer.jakimZone"), Some("prayer.jakimZoneHint"), seg(JAKIM_STATES, |s| s.prayer.jakim_zone.get(..3).unwrap_or("").into(), |s, v| if !s.prayer.jakim_zone.starts_with(v) { s.prayer.jakim_zone = format!("{v}01") }, |_, v| jakim_state_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17;
    b.row(Label::None, None, seg(JAKIM_JHR, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("JHR");
    b.row(Label::None, None, seg(JAKIM_KDH, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("KDH");
    b.row(Label::None, None, seg(JAKIM_KTN, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("KTN");
    b.row(Label::None, None, seg(JAKIM_MLK, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("MLK");
    b.row(Label::None, None, seg(JAKIM_NGS, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("NGS");
    b.row(Label::None, None, seg(JAKIM_PHG, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("PHG");
    b.row(Label::None, None, seg(JAKIM_PLS, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("PLS");
    b.row(Label::None, None, seg(JAKIM_PNG, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("PNG");
    b.row(Label::None, None, seg(JAKIM_PRK, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("PRK");
    b.row(Label::None, None, seg(JAKIM_SBH, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("SBH");
    b.row(Label::None, None, seg(JAKIM_SGR, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("SGR");
    b.row(Label::None, None, seg(JAKIM_SWK, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("SWK");
    b.row(Label::None, None, seg(JAKIM_TRG, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("TRG");
    b.row(Label::None, None, seg(JAKIM_WLY, |s| s.prayer.jakim_zone.clone(), |s, v| s.prayer.jakim_zone = v.into(), |_, v| jakim_zone_name(v).into())).show = |s| s.prayer.source == "city" && s.prayer.method == 17 && s.prayer.jakim_zone.starts_with("WLY");
    b.row(
        K("prayer.reminder"),
        None,
        seg(&["0", "5", "10", "15"], |s| s.prayer.reminder_minutes.to_string(), |s, v| s.prayer.reminder_minutes = v.parse().unwrap_or(0), |l, v| {
            if v == "0" { tr(l, "prayer.off").into() } else { ui_fill(l, "prayer.minutesShort", &[("minutes", v)]) }
        }),
    );
    b.row(K("prayer.chime"), None, toggle!(prayer.chime));
    b.row(K("prayer.native"), None, toggle!(prayer.native_toasts));
    b.sec(K("settings.worldClocks"), Some("settings.worldClocksDesc"));
    b.row(Clock(0), None, Ctl::Pair(Field { get: clock_label::<0>, set: set_clock_label::<0>, placeholder: "NYC" }, Field { get: clock_zone::<0>, set: set_clock_zone::<0>, placeholder: "America/New_York" }));
    b.row(Clock(1), None, Ctl::Pair(Field { get: clock_label::<1>, set: set_clock_label::<1>, placeholder: "LDN" }, Field { get: clock_zone::<1>, set: set_clock_zone::<1>, placeholder: "Europe/London" }));
    b.row(Clock(2), None, Ctl::Pair(Field { get: clock_label::<2>, set: set_clock_label::<2>, placeholder: "TYO" }, Field { get: clock_zone::<2>, set: set_clock_zone::<2>, placeholder: "Asia/Tokyo" }));
    b.sec(K("settings.quickToggles"), None);
    macro_rules! qt {
        ($id:literal, $label:expr) => {
            b.row($label, None, Ctl::Toggle(|s| s.quick_toggles.iter().any(|x| x == $id), |s, v| {
                s.quick_toggles.retain(|x| x != $id);
                if v {
                    // Kept in the catalogue's order.
                    s.quick_toggles.push($id.into());
                    let order = |x: &String| crate::widgets::system::QUICK_TOGGLES.iter().position(|q| q == x).unwrap_or(99);
                    s.quick_toggles.sort_by_key(order);
                }
            }))
        };
    }
    qt!("wifi", Raw("Wi-Fi"));
    qt!("bluetooth", Raw("Bluetooth"));
    qt!("hotspot", K("settings.toggleHotspot"));
    qt!("focus", K("settings.toggleFocus"));
    qt!("mic", K("settings.toggleMic"));
    qt!("saver", K("settings.toggleSaver"));
    qt!("dark", K("settings.toggleDark"));
    b.sec(K("settings.pomodoro"), None);
    b.row(K("settings.pomodoroMinutes"), None, Ctl::Pair(number!("25", 1, 180, u32, pomodoro_focus_minutes), number!("5", 1, 60, u32, pomodoro_break_minutes)));

    // ------------------------------------------------ Modules & recipes
    b.tab = Tab::Modules;
    b.sec(K("recipes.title"), Some("recipes.desc"));
    b.row(Label::None, None, Ctl::Custom(Custom::Recipes));
    b.sec(K("modules.title"), Some("modules.desc"));
    b.row(Label::None, None, Ctl::Custom(Custom::Modules));

    // ------------------------------------------------ Calendar
    b.tab = Tab::Calendar;
    b.sec(K("settings.ics"), Some("settings.icsDesc"));
    b.row(K("settings.saveFeeds"), Some("settings.icsStored"), Ctl::Secret("ics_urls"));
    b.row(Label::None, None, Ctl::Info(calendar_status, Some((K("settings.removeFeeds"), Cmd::Forget("ics_urls")))));
    b.row(K("settings.simulationMode"), None, toggle!(simulation));

    // ------------------------------------------------ Accounts & keys
    b.tab = Tab::Accounts;
    b.sec(K("settings.aiLimits"), Some("settings.keysNotice"));
    b.row(K("settings.localCli"), Some("settings.localCliHint"), toggle!(providers.use_local_cli_credentials));
    for (name, fields, note) in AI_ACCOUNTS {
        b.sec(Raw(name), note);
        for (secret, label) in fields {
            b.row(K(label), None, Ctl::Secret(secret));
        }
    }
    b.sec(K("settings.otherAccounts"), None);
    for (name, fields, note) in OTHER_ACCOUNTS {
        b.sec(Raw(name), note);
        for (secret, label) in fields {
            b.row(K(label), None, Ctl::Secret(secret));
        }
    }

    // ------------------------------------------------ Integrations
    b.tab = Tab::Integrations;
    b.sec(K("settings.handles"), None);
    b.row(K("settings.leetcodeUser"), None, text!("username", providers.leetcode_username));
    b.row(K("settings.githubUser"), Some("settings.githubUserHint"), text!("octocat", providers.github_username));
    b.row(K("settings.xHandle"), None, text!("@handle", providers.x_username));
    b.row(K("settings.youtubeChannel"), Some("settings.youtubeChannelHint"), text!("UC… / @handle", providers.youtube_channel_id));
    b.row(K("settings.instagramId"), Some("settings.instagramIdHint"), text!("1784…", providers.instagram_user_id));
    b.row(K("settings.tiktokHandle"), Some("settings.tiktokHandleHint"), text!("@handle", providers.tiktok_username));
    b.row(K("settings.gmailAddress"), Some("settings.gmailAddressHint"), text!("you@gmail.com", providers.gmail_address));
    b.sec(K("settings.apiCounter"), Some("settings.apiCounterDesc"));
    b.row(K("settings.endpointUrl"), None, text!("https://…", providers.api_counter_url));
    b.row(K("settings.jsonPath"), None, text!("data.count", providers.api_counter_json_path));
    b.row(K("settings.label"), None, text!("Signups", providers.api_counter_label));
    b.row(K("settings.bearerToken"), None, Ctl::Secret("api_counter_token"));
    b.sec(K("settings.goals"), None);
    b.row(K("settings.revenueGoal"), Some("settings.revenueGoalHint"), Ctl::Text(number!("0", 0, 1.0e12, f64, providers.revenue_goal)));
    b.row(K("settings.deepseekBudget"), Some("settings.deepseekBudgetHint"), Ctl::Text(number!("0", 0, 1.0e9, f64, providers.deepseek_budget)));
    b.row(K("settings.grokBudget"), None, Ctl::Text(number!("0", 0, 1.0e9, f64, providers.grok_budget)));

    // ------------------------------------------------ Automations & shortcuts
    b.tab = Tab::Automations;
    b.sec(K("settings.rule1"), Some("settings.rule1Desc"));
    b.row(K("common.enabled"), None, Ctl::Rule("preMeetingPause", |s| s.automations.pre_meeting_pause.enabled, |s, v| s.automations.pre_meeting_pause.enabled = v));
    b.row(K("settings.minutesBefore"), None, Ctl::Text(number!("2", 0, 120, u32, automations.pre_meeting_pause.minutes)));
    b.sec(K("settings.rule2"), Some("settings.rule2Desc"));
    b.row(K("common.enabled"), None, Ctl::Rule("aiLimitWarning", |s| s.automations.ai_limit_warning.enabled, |s, v| s.automations.ai_limit_warning.enabled = v));
    b.row(
        K("settings.threshold"),
        None,
        Ctl::Slider { get: |s| s.automations.ai_limit_warning.threshold_percent, set: |s, v| s.automations.ai_limit_warning.threshold_percent = v, min: 50.0, max: 99.0, step: 1.0, fmt: format::percent },
    );
    b.row(
        K("settings.critical"),
        None,
        Ctl::Slider { get: |s| s.automations.ai_limit_warning.critical_percent, set: |s, v| s.automations.ai_limit_warning.critical_percent = v, min: 50.0, max: 100.0, step: 1.0, fmt: format::percent },
    );
    b.row(K("settings.horizon"), None, Ctl::Text(number!("6", 0, 168, f64, automations.ai_limit_warning.horizon_hours)));
    b.sec(K("settings.rule3"), Some("settings.rule3Desc"));
    b.row(K("common.enabled"), None, Ctl::Rule("revenueMilestone", |s| s.automations.revenue_milestone.enabled, |s, v| s.automations.revenue_milestone.enabled = v));
    b.row(
        K("settings.milestones"),
        Some("settings.milestonesHint"),
        Ctl::Text(Field {
            get: |s| s.automations.revenue_milestone.milestones.iter().map(|m| show_num(*m)).collect::<Vec<_>>().join(", "),
            set: |s, v| s.automations.revenue_milestone.milestones = v.split([',', ';']).filter_map(parse).filter(|m| *m > 0.0).collect(),
            placeholder: "1000, 5000, 10000",
        }),
    );
    b.sec(K("settings.rule4"), Some("settings.rule4Desc"));
    b.row(K("common.enabled"), None, Ctl::Rule("renewalReminder", |s| s.automations.renewal_reminder.enabled, |s, v| s.automations.renewal_reminder.enabled = v));
    b.row(K("settings.lookAhead"), None, Ctl::Text(number!("24", 1, 720, f64, automations.renewal_reminder.hours)));
    b.row(
        K("settings.keywords"),
        None,
        Ctl::Text(Field {
            get: |s| s.automations.renewal_reminder.keywords.join(", "),
            set: |s, v| s.automations.renewal_reminder.keywords = v.split(',').map(str::trim).filter(|k| !k.is_empty()).map(String::from).collect(),
            placeholder: "renewal, subscription",
        }),
    );
    b.sec(K("settings.testing"), None);
    b.row(K("settings.resetHistory"), Some("settings.resetHistoryHint"), Ctl::Actions(&[(K("common.reset"), Cmd::ResetHistory)]));
    b.sec(Native(Text::Shortcuts), None);
    b.row(K("settings.winKeyMenu"), None, Ctl::Info(|_| "Win".into(), None));
    b.row(K("settings.appHotkeys"), None, Ctl::Info(|_| "Win + 1 … 0".into(), None));
    b.row(K("settings.searchHotkey"), None, Ctl::Info(|_| "Alt + Space".into(), None));
    b.row(K("settings.restoreNow"), Some("settings.restoreNowHint"), Ctl::Info(|_| "Ctrl + Alt + Shift + R".into(), None));

    // ------------------------------------------------ Advanced
    b.tab = Tab::Advanced;
    b.sec(K("settings.gpu"), Some("settings.gpuHint"));
    b.row(
        K("settings.gpuMode"),
        None,
        seg(
            &["auto", "integrated", "discrete"],
            |s| s.gpu_preference.clone(),
            |s, v| s.gpu_preference = v.into(),
            |l, v| tr(l, match v { "integrated" => "settings.gpuIntegrated", "discrete" => "settings.gpuDiscrete", _ => "settings.gpuAuto" }).into(),
        ),
    );
    b.row(K("settings.gpuActive"), None, Ctl::Info(|_| crate::diag::gpu_line(), None));
    b.sec(K("settings.setupGuide"), Some("settings.setupGuideHint"));
    b.row(Label::None, None, Ctl::Actions(&[(K("settings.replaySetup"), Cmd::Wizard)]));
    b.sec(K("settings.testing"), None);
    b.row(K("settings.simulation"), Some("settings.simulationHint"), toggle!(simulation));
    b.row(K("settings.dnd"), Some("settings.dndHint"), toggle!(do_not_disturb));
    b.sec(K("settings.data"), None);
    b.row(K("settings.pollMinutes"), None, Ctl::Text(number!("5", 1, 120, u32, providers.poll_minutes)));
    b.row(K("settings.storage"), Some("settings.storageHint"), Ctl::Info(|_| data_dir(), Some((K("report.open"), Cmd::DataFolder))));
    // shortcut: the capture status is the core's English diagnostic line, as in the Tauri app.
    b.row(K("settings.glassCapture"), Some("settings.glassCaptureHint"), Ctl::Info(|_| graphics::status(), None));
    b.sec(K("settings.safety"), None);
    b.row(K("settings.restoreNow"), Some("settings.restoreNowHint"), Ctl::Actions(&[(K("common.restore"), Cmd::Restore)]));
    b.row(K("settings.restoreQuit"), None, Ctl::Actions(&[(K("common.quit"), Cmd::Quit)]));

    // ------------------------------------------------ About
    b.tab = Tab::About;
    b.sec(Native(Text::UpdatesTitle), None);
    b.row(Label::None, None, Ctl::Custom(Custom::Update));
    b.row(Label::None, None, Ctl::Custom(Custom::Changelog));
    b.sec(Native(Text::DiagTitle), Some("report.snapshotHint"));
    b.row(Label::None, None, Ctl::Custom(Custom::Diagnostics));
    b.sec(Raw("Lucent Obsidian"), None);
    b.row(K("report.title"), Some("report.rowHint"), Ctl::Actions(&[(K("report.open"), Cmd::Url(ISSUES_URL))]));
    b.row(K("settings.supportLabel"), Some("settings.supportHint"), Ctl::Actions(&[(Raw("Ko-fi"), Cmd::Url(SUPPORT_URL))]));
    // The server holds every wallpaper seen in the Lucent video.
    b.row(Label::Discord, None, Ctl::Actions(&[(Raw("discord.gg/y2U57CQ5CC"), Cmd::Url(DISCORD_URL))]));
    b.row(Raw("GitHub"), None, Ctl::Actions(&[(Raw("github.com/Ayoub-Yone/Lucent-Obsidian"), Cmd::Url(GITHUB_URL))]));
    b.row(K("settings.thanks"), None, Ctl::Info(|_| BUG_REPORTERS.join(" · "), Some((K("report.open"), Cmd::Url(THANKS_URL)))));
    b.row(Native(Text::Credits), None, Ctl::Info(|_| "Orchard Core · BSD 3-Clause".into(), Some((K("report.open"), Cmd::Url(CREDITS_URL)))));
    b.t
}

/// A row's title: its label, or its section's when the control takes the whole row.
fn row_title(lang: Lang, i: usize) -> String {
    let tb = table();
    match tb.rows[i].label {
        Label::None => tb.secs[tb.rows[i].sec].title.text(lang),
        l => l.text(lang),
    }
}

/// The fork's release notes, shipped in the app (Italian, like the GitHub releases).
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// The « - » lines of `version`'s « ## » section in `log`, without the dash. Pure.
fn changelog(log: &str, version: &str) -> Vec<String> {
    log.lines()
        .skip_while(|l| l.strip_prefix("## ").map(str::trim) != Some(version))
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .filter_map(|l| l.trim().strip_prefix("- ").map(str::to_string))
        .collect()
}

/// This version's notes as « • » lines wrapped to `w`.
fn changelog_rows(ui: &mut Ui, w: f32) -> Vec<String> {
    changelog(CHANGELOG, crate::update::VERSION).iter().flat_map(|b| wrap_lines(ui, &format!("• {b}"), 12.0, w)).collect()
}

/// The release notes of the `update` topic: its first 6 non-empty lines (Markdown bullets as « • »), each ellipsized
/// by its label. Pure.
fn update_notes(v: &serde_json::Value) -> Vec<String> {
    if !matches!(text(v, "state"), "available" | "downloading" | "verified" | "failed") {
        return Vec::new();
    }
    text(&v["release"], "notes")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(6)
        .map(|l| match l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            Some(rest) => format!("• {rest}"),
            None => l.trim_start_matches('#').trim().to_string(),
        })
        .collect()
}

/// Rows matching the sidebar search, best first: titles, hints and section names, in `lang` and English.
fn search(lang: Lang, q: &str) -> Vec<usize> {
    let tb = table();
    let all: Vec<usize> = (0..tb.rows.len()).collect();
    let mut hits = lucent_core::search::filter(all, q, |&i| {
        let r = &tb.rows[i];
        let sec = tb.secs[r.sec].title;
        let mut v = vec![row_title(lang, i), row_title(Lang::En, i), sec.text(lang), sec.text(Lang::En)];
        if let Some(h) = r.hint {
            v.push(tr(lang, h).into());
            v.push(tr(Lang::En, h).into());
        }
        v
    });
    // One entry per title and tab (the four « Enabled » switches stay apart: their sections differ).
    let mut seen = std::collections::HashSet::new();
    hits.retain(|&i| seen.insert((row_title(lang, i), tb.rows[i].tab, tb.rows[i].sec)));
    hits.truncate(30);
    hits
}

// ---------------------------------------------------------------- the panel

/// What Settings needs to read besides the settings.
struct Ctx<'a> {
    lang: Lang,
    data: &'a Data,
    secrets: &'a [String],
}

/// What a frame of Settings asked of the app.
pub enum Do {
    /// Appearance now edits this bar (0 = all bars).
    Target(usize),
    Picker,
    Wizard,
    RestoreTaskbar,
    Quit,
    ResetHistory,
    /// Settings › Automations « Test »: the rule's toast with sample data.
    Test(&'static str),
    /// A recipe's layout, to save and load.
    Layout(Vec<Item>),
    /// « Install and restart »: the verified installer.
    Install(std::path::PathBuf),
}

pub struct Out {
    pub frame: Frame,
    /// The settings after this frame's edits, to save and apply.
    pub changed: Option<Settings>,
    pub close: bool,
    pub cmds: Vec<Do>,
}

#[derive(Default)]
struct Pending {
    changed: bool,
    close: bool,
    cmds: Vec<Do>,
    acts: Vec<Act>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Focus {
    Search,
    /// A text field: row, which of a pair.
    Field(usize, u8),
    Place(Custom),
    Modules,
    Launcher,
}

/// A city or mosque found by the place search.
enum Place {
    City { name: String, lat: f64, lon: f64 },
    Mosque { slug: String, name: String },
}

/// A row's size: inline (control at the reading end) or the control below its label.
#[derive(Clone, Copy, Debug)]
struct Geo {
    h: f32,
    /// Two dials share a line: 1 = left half, 2 = right half (adds no height).
    pair: u8,
    below: bool,
    ctl: (f32, f32),
    label_w: f32,
}

struct State {
    /// Screens with a bar, and the one Appearance edits (0 = all bars, n = screen n).
    screens: usize,
    target: usize,
    tab: Tab,
    shown_tab: Option<Tab>,
    query: String,
    focus: Option<Focus>,
    edit: String,
    /// Caret of the focused field (one field has the keyboard at a time).
    caret: Caret,
    /// The focused control this frame: a press outside it commits the edit and blurs.
    zone: Option<[f32; 4]>,
    refocused: bool,
    grip: [f32; 4],
    /// Everything drawn this frame that answers the pointer: a press outside all of them drags the window.
    hot: Vec<[f32; 4]>,
    jump: Option<usize>,
    flash: Option<(usize, Instant)>,
    /// The window animation tile playing its motion, since then.
    motion: Option<(usize, Instant)>,
    place: String,
    place_due: Option<Instant>,
    modules: String,
    /// Gaming: the « Launcher » sub-tab shows; the app looked for there, and the last one asked.
    launcher: bool,
    app: String,
    app_asked: String,
    confirm: Option<usize>,
    tested: Option<(&'static str, String)>,
    secrets: Vec<String>,
    hwnd: isize,
    /// Wrapped lines by text and width (hints, descriptions): measured once.
    wraps: HashMap<(String, u32), Vec<String>>,
}

pub struct SettingsPanel {
    pub panel: Panel,
    st: State,
    /// Draw again then (a search debounce, the end of a jump outline).
    pub wake: Option<Instant>,
    access: crate::a11y::Access,
}

impl SettingsPanel {
    /// Centred on `work` (the main dock's monitor work area, physical px), at most 1000 x 680 CSS px.
    #[allow(clippy::too_many_arguments)]
    pub fn new(event_loop: &ActiveEventLoop, gpus: &mut Vec<Gpu>, work: RECT, scale: f64, lang: Lang, exclude: bool, secrets: Vec<String>, tab: Tab) -> Result<SettingsPanel, String> {
        let room = |a: i32, b: i32| ((b - a) as f64 / scale) as f32 - 40.0;
        let card = (W.min(room(work.left, work.right)).max(640.0), H.min(room(work.top, work.bottom)).max(420.0));
        let (w, h) = ((card.0 as f64 * scale) as i32, (card.1 as f64 * scale) as i32);
        let pos = ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2);
        let mut panel = Panel::new(event_loop, gpus, pos, card, RADIUS, lang, "LucentObsidianSettings", exclude)?;
        // Screen readers: the adapter must exist before the window is first shown.
        let access = crate::a11y::Access::new(event_loop, &panel.window);
        panel.show();
        // Text fields take the keyboard: Settings may be activated while it is open.
        crate::overlay::set_focusable(panel.hwnd, true);
        let hwnd = panel.hwnd.0 as isize;
        let st = State {
            screens: 1,
            target: 0,
            tab,
            shown_tab: None,
            query: String::new(),
            focus: None,
            edit: String::new(),
            caret: Caret::default(),
            zone: None,
            refocused: false,
            grip: [0.0; 4],
            hot: Vec::new(),
            jump: None,
            flash: None,
            motion: None,
            place: String::new(),
            place_due: None,
            modules: String::new(),
            launcher: true,
            app: String::new(),
            app_asked: String::new(),
            confirm: None,
            tested: None,
            secrets,
            hwnd,
            wraps: HashMap::new(),
        };
        Ok(SettingsPanel { panel, st, wake: None, access })
    }

    /// Opened again (another « Settings »): to the front, on that tab.
    /// The screens with a bar, and the bar these settings edit (0 = all).
    pub fn set_screens(&mut self, screens: usize, target: usize) {
        if (self.st.screens, self.st.target) != (screens, target) {
            (self.st.screens, self.st.target) = (screens, target);
            self.panel.redraw();
        }
    }

    pub fn show_tab(&mut self, tab: Option<Tab>) {
        if let Some(t) = tab {
            self.st.tab = t;
            self.st.launcher = true;
        }
        crate::overlay::set_focusable(self.panel.hwnd, true);
        self.panel.redraw();
    }

    /// The line Settings shows under a rule after its « Test ».
    pub fn note_test(&mut self, rule: &'static str, line: String) {
        self.st.tested = Some((rule, line));
        self.panel.redraw();
    }

    pub fn set_locale(&mut self, lang: Lang) {
        self.st.wraps.clear();
        self.panel.set_locale(lang);
    }

    /// Input for the Settings window; a press on the title drags it.
    pub fn window_event(&mut self, event: &WindowEvent, key: Option<KeyIn>) {
        self.access.event(&self.panel.window, event);
        if let WindowEvent::Moved(p) = event {
            self.panel.moved((p.x, p.y));
            return;
        }
        if let WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } = event {
            // The title and an 8 px rim along every edge of the card move the window.
            let (c, (w, h)) = (self.panel.input.cursor, self.panel.card);
            let rim = !inside([crate::dock::PAD + 8.0, crate::dock::PAD + 8.0, w - 16.0, h - 16.0], c);
            // Every empty spot moves it too (titles, gaps between cards, the sidebar below the tabs).
            let empty = !self.st.hot.iter().any(|&r| inside(r, c));
            if rim || empty || inside(self.st.grip, c) {
                let _ = self.panel.window.drag_window();
                return;
            }
        }
        if self.panel.window_event(event, key) {
            self.panel.redraw();
        }
    }

    /// `style.settings` = the app's; `data` = the main dock's (search results, secrets, calendar status).
    pub fn draw(&mut self, style: &Style, data: &Data) -> Out {
        let lang = style.lang;
        let mut s = style.settings.clone();
        let mut p = Pending::default();
        if let Some(names) = data.get("secrets").as_array() {
            self.st.secrets = names.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        }
        // The screen reader focused or pressed a control.
        if let Ok(mut q) = self.access.requests.lock() {
            for (i, click) in q.drain(..) {
                self.panel.input.kb_focus = Some(i);
                self.panel.input.kb_activate |= click;
            }
        }
        for k in std::mem::take(&mut self.panel.input.keys) {
            // No field typing: Tab / Shift+Tab walk the controls, Space / Enter press, Left / Right move a slider.
            if self.st.focus.is_none() {
                let inp = &mut self.panel.input;
                let n = inp.kb_total.max(1);
                match &k {
                    KeyIn::Tab => { inp.kb_focus = Some(inp.kb_focus.map_or(0, |i| (i + 1) % n)); continue; }
                    KeyIn::BackTab => { inp.kb_focus = Some(inp.kb_focus.map_or(n - 1, |i| (i + n - 1) % n)); continue; }
                    KeyIn::Enter if inp.kb_focus.is_some() => { inp.kb_activate = true; continue; }
                    KeyIn::Text(t) if t == " " && inp.kb_focus.is_some() => { inp.kb_activate = true; continue; }
                    KeyIn::Left if inp.kb_focus.is_some() => { inp.kb_step = -1.0; continue; }
                    KeyIn::Right if inp.kb_focus.is_some() => { inp.kb_step = 1.0; continue; }
                    KeyIn::Escape if inp.kb_focus.is_some() => { inp.kb_focus = None; continue; }
                    _ => {}
                }
            }
            self.st.key(k, &mut s, &mut p, lang);
        }
        // The canvas stays dark whatever the dock theme is (SettingsModal's obsidian tokens), with the user's accent.
        let dark = theme::theme("obsidian", &s.accent);
        let look = Style { settings: style.settings, theme: &dark, size: style.size, lang };
        let st = &mut self.st;
        let mut frame = self.panel.draw(&look, data, |ui, r| st.paint(ui, r, &mut s, data, &mut p, lang));
        frame.acts.append(&mut p.acts);
        let title = lucent_core::i18n::ui_dyn(lang, "settings.title").unwrap_or("Lucent");
        self.access.update(title, &frame.a11y, self.panel.scale, self.panel.input.kb_focus);
        if frame.moving || p.changed {
            self.panel.redraw();
        }
        self.wake = [self.st.place_due, self.st.flash.map(|(_, at)| at + FLASH)].into_iter().flatten().min();
        Out { frame, changed: p.changed.then_some(s), close: p.close, cmds: p.cmds }
    }
}

/// `text` broken into lines at most `w` wide (weight 400).
pub fn wrap_lines(ui: &mut Ui, text: &str, size: f32, w: f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(last) = out.last_mut() {
            let joined = format!("{last} {word}");
            if ui.measure(&joined, size, 400) <= w {
                *last = joined;
                continue;
            }
        }
        // A word wider than the line (Chinese and Japanese have no spaces) breaks between characters.
        let mut cur = String::new();
        for ch in word.chars() {
            cur.push(ch);
            if cur.chars().count() > 1 && ui.measure(&cur, size, 400) > w {
                cur.pop();
                out.push(std::mem::take(&mut cur));
                cur.push(ch);
            }
        }
        out.push(cur);
    }
    out
}

/// Pill widths laid out on lines at most `w` wide: (offset, line) per pill, and the number of lines.
fn wrap(widths: &[f32], w: f32) -> (Vec<(f32, usize)>, usize) {
    let (mut x, mut line) = (0.0f32, 0usize);
    let mut out = Vec::with_capacity(widths.len());
    for &pw in widths {
        if x > 0.0 && x + pw > w {
            x = 0.0;
            line += 1;
        }
        out.push((x, line));
        x += pw + 6.0;
    }
    (out, line + 1)
}

fn pill_w(ui: &mut Ui, label: &str, dot: bool) -> f32 {
    if label.is_empty() {
        return PILL_H;
    }
    ui.measure(label, 12.0, 600) + 24.0 + if dot { 16.0 } else { 0.0 }
}

fn pills_h(lines: usize) -> f32 {
    lines as f32 * PILL_H + lines.saturating_sub(1) as f32 * 6.0
}

/// Pills `(label, swatch, on)` in `area`, wrapped onto lines; `end`: a single line packed toward the reading end.
/// The one clicked.
fn pills(ui: &mut Ui, area: [f32; 4], items: &[(String, Option<Rgba>, bool)], end: bool) -> Option<usize> {
    let t = ui.t().clone();
    let widths: Vec<f32> = items.iter().map(|(l, d, _)| pill_w(ui, l, d.is_some())).collect();
    let (pos, lines) = wrap(&widths, area[2]);
    let total = widths.iter().sum::<f32>() + 6.0 * widths.len().saturating_sub(1) as f32;
    let shift = if end && lines == 1 { (area[2] - total).max(0.0) } else { 0.0 };
    let mut hit = None;
    for (k, ((label, dot, on), (off, line))) in items.iter().zip(pos).enumerate() {
        let w = widths[k];
        let b = [ui.at(area, shift + off, w), area[1] + line as f32 * (PILL_H + 6.0), w, PILL_H];
        // Like WinGlass's `.lgs-seg`: the chosen one lighter, ringed, in bold text ink; the others faint with muted text.
        let fill = if *on { with_alpha(t.text, 0.18) } else if ui.hovered(b) { with_alpha(t.text, 0.1) } else { with_alpha(t.text, 0.05) };
        let mut q = Quad::new(b[0], b[1], w, PILL_H, fill).radius(PILL_H / 2.0);
        if *on {
            q = q.border(1.0, with_alpha(t.text, 0.28));
        }
        ui.quad(q);
        let ink = if *on { t.text } else { t.muted };
        let mut start = 0.0;
        if let Some(c) = dot {
            let d = 12.0;
            let dx = if label.is_empty() { (w - d) / 2.0 } else { 11.0 };
            let x = ui.at(b, dx, d);
            ui.quad(Quad::new(x, b[1] + (PILL_H - d) / 2.0, d, d, *c).radius(d / 2.0).border(if *on { 2.0 } else { 1.0 }, with_alpha(ink, if *on { 0.95 } else { 0.3 })));
            start = dx + d - 6.0;
        }
        if !label.is_empty() {
            ui.label(label, 12.0, if *on { 600 } else { 450 }, ui.at(b, start, w - start), w - start, b[1] + PILL_H / 2.0, Align::Center, ink);
        }
        if ui.clicked(b) {
            hit = Some(k);
        }
    }
    hit
}

impl State {
    fn wrap_text(&mut self, ui: &mut Ui, text: &str, size: f32, w: f32) -> Vec<String> {
        let key = (format!("{size}|{text}"), w.to_bits());
        if let Some(l) = self.wraps.get(&key) {
            return l.clone();
        }
        let out = wrap_lines(ui, text, size, w);
        if self.wraps.len() > 600 {
            self.wraps.clear();
        }
        self.wraps.insert(key, out.clone());
        out
    }

    fn go(&mut self, i: usize) {
        self.tab = table().rows[i].tab;
        self.launcher = is_launcher(&table().secs[table().rows[i].sec]);
        self.jump = Some(i);
        self.query.clear();
        self.focus = None;
        self.confirm = None;
    }

    /// The edit of row `i` into the settings (a secret goes to the DPAPI store).
    fn commit(&mut self, i: usize, sub: u8, s: &mut Settings, p: &mut Pending) {
        let v = std::mem::take(&mut self.edit);
        let f = match table().rows[i].ctl {
            Ctl::Text(f) => f,
            Ctl::Pair(a, b) => {
                if sub == 0 {
                    a
                } else {
                    b
                }
            }
            Ctl::Secret(name) => {
                if !v.trim().is_empty() {
                    p.acts.push(Act::Secret(name, v));
                }
                return;
            }
            _ => return,
        };
        let before = (f.get)(s);
        (f.set)(s, &v);
        if (f.get)(s) != before {
            p.changed = true;
        }
    }

    /// Focus leaves: a text field keeps its edit, a secret not saved with Enter / Save is dropped.
    fn blur(&mut self, s: &mut Settings, p: &mut Pending) {
        if let Some(Focus::Field(i, sub)) = self.focus {
            if matches!(table().rows[i].ctl, Ctl::Secret(_)) {
                self.edit.clear();
            } else {
                self.commit(i, sub, s, p);
            }
        }
        self.focus = None;
    }

    fn focus_on(&mut self, f: Focus, initial: String, s: &mut Settings, p: &mut Pending) {
        if self.focus != Some(f) {
            self.blur(s, p);
            self.focus = Some(f);
            self.edit = initial;
            self.caret = Caret::default();
        }
        self.refocused = true;
    }

    fn key(&mut self, k: KeyIn, s: &mut Settings, p: &mut Pending, lang: Lang) {
        match self.focus {
            Some(Focus::Field(i, sub)) => match k {
                KeyIn::Enter | KeyIn::Tab => {
                    self.commit(i, sub, s, p);
                    self.focus = None;
                }
                KeyIn::Escape => {
                    self.edit.clear();
                    self.focus = None;
                }
                // A key is never copied out of its field (an HTML password input refuses it too).
                KeyIn::Copy | KeyIn::Cut if matches!(table().rows[i].ctl, Ctl::Secret(_)) => {}
                k => {
                    self.caret.key(&mut self.edit, &k);
                }
            },
            Some(f) => {
                if k == KeyIn::Enter {
                    match f {
                        Focus::Search => {
                            if let Some(&i) = search(lang, &self.query).first() {
                                self.go(i);
                            }
                        }
                        Focus::Place(_) => self.place_due = Some(Instant::now()),
                        _ => {}
                    }
                    return;
                }
                let buf = match f {
                    Focus::Search => &mut self.query,
                    Focus::Place(_) => &mut self.place,
                    Focus::Launcher => &mut self.app,
                    _ => &mut self.modules,
                };
                match k {
                    // Escape clears the field first, then leaves it.
                    KeyIn::Escape if buf.is_empty() => self.focus = None,
                    KeyIn::Escape => buf.clear(),
                    k => {
                        if !self.caret.key(buf, &k) {
                            return;
                        }
                    }
                }
                if matches!(f, Focus::Place(_)) {
                    self.place_due = Some(Instant::now() + DEBOUNCE);
                }
            }
            None if k == KeyIn::Escape => p.close = true,
            None => {}
        }
    }

    fn paint(&mut self, ui: &mut Ui, r: [f32; 4], s: &mut Settings, data: &Data, p: &mut Pending, lang: Lang) {
        self.zone = None;
        self.refocused = false;
        self.hot.clear();
        let secrets = std::mem::take(&mut self.secrets);
        let c = Ctx { lang, data, secrets: &secrets };
        self.sidebar(ui, r, s, p, lang);
        self.pane(ui, r, s, &c, p);
        self.secrets = secrets;
        // A press outside the focused control commits its edit and leaves it.
        if let Some((x, y, _)) = ui.input.press {
            if !self.refocused && self.focus.is_some() && !self.zone.is_some_and(|z| inside(z, (x, y))) {
                self.blur(s, p);
            }
        }
        if self.place_due.is_some_and(|d| Instant::now() >= d) {
            self.place_due = None;
            self.search_place(s, p, lang);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, r: [f32; 4], s: &mut Settings, p: &mut Pending, lang: Lang) {
        let t = ui.t().clone();
        // WinGlass's matte surfaces (index.css `.lgs-side` / `.lgs-main`): a dark 82 % sidebar over the window's frost,
        // a nearly opaque flat canvas beside it.
        let col = [ui.at(r, 0.0, SIDE), r[1], SIDE, r[3]];
        let pane_col = [ui.at(r, SIDE, r[2] - SIDE), r[1], r[2] - SIDE, r[3]];
        ui.clipped(col, |ui| ui.quad(Quad::new(r[0], r[1], r[2], r[3], theme::rgba(20, 23, 31, 0.82)).radius(RADIUS)));
        ui.clipped(pane_col, |ui| ui.quad(Quad::new(r[0], r[1], r[2], r[3], theme::rgba(14, 16, 22, 0.96)).radius(RADIUS)));
        ui.quad(Quad::new(ui.at(r, SIDE - 1.0, 1.0), r[1], 1.0, r[3], t.track));
        let sb = [ui.at(r, 8.0, SIDE - 16.0), r[1] + 8.0, SIDE - 16.0, r[3] - 16.0];
        let pad = 14.0;
        let iw = sb[2] - 2.0 * pad;
        let title = tr(lang, "settings.title");
        let ty = sb[1] + 28.0;
        let tw = ui.measure(title, 17.0, 600).min(iw);
        let tx = ui.at(sb, pad, tw);
        ui.label(title, 17.0, 600, tx, tw, ty, Align::Start, t.text);
        self.grip = [tx - 6.0, ty - 16.0, tw + 12.0, 32.0];
        let f = [ui.at(sb, pad, iw), ty + 24.0, iw, FIELD_H];
        let focused = self.focus == Some(Focus::Search);
        ui.text_field(f, &self.query, tr(lang, "settings.search"), focused.then_some(&mut self.caret), 12.5);
        self.hot.push(f);
        if focused {
            self.zone = Some(f);
        }
        if ui.clicked(f) {
            self.focus_on(Focus::Search, String::new(), s, p);
        }
        let top = f[1] + FIELD_H + 12.0;
        let bottom = sb[1] + sb[3] - 40.0;
        let area = [sb[0] + 6.0, top, sb[2] - 12.0, bottom - top];
        if !self.query.trim().is_empty() {
            let hits = search(lang, &self.query);
            if hits.is_empty() {
                ui.label(tr(lang, "settings.noMatch"), 12.0, 400, area[0], area[2], top + 16.0, Align::Center, t.muted);
            }
            let mut go = None;
            self.hot.push(area);
            ui.scroll(RESULTS, area, hits.len() as f32 * 44.0, |ui, off| {
                for (n, &i) in hits.iter().enumerate() {
                    let y = area[1] + n as f32 * 44.0 - off;
                    let row = [area[0], y, area[2], 42.0];
                    if ui.row(row) {
                        go = Some(i);
                    }
                    let w = area[2] - 20.0;
                    let x = ui.at(row, 10.0, w);
                    ui.label(&row_title(lang, i), 12.5, 500, x, w, y + 15.0, Align::Start, t.text);
                    ui.label(tab_label(lang, table().rows[i].tab), 10.5, 400, x, w, y + 30.0, Align::Start, t.faint);
                }
            });
            if let Some(i) = go {
                self.go(i);
            }
        } else {
            let mut pick = None;
            // Every tab, scrolled when the window is too short for them all (« Informazioni » went under the version).
            let nav_h: f32 = NAV.iter().map(|(_, items)| 26.0 + 34.0 * items.len() as f32).sum();
            self.hot.push(area);
            ui.scroll(NAV_SCROLL, area, nav_h, |ui, off| {
                let mut y = top - off;
                for (group, items) in NAV {
                    ui.label(tr(lang, group), 12.0, 500, ui.at(sb, pad, iw), iw, y + 8.0, Align::Start, t.faint);
                    y += 20.0;
                    for &tab in items.iter() {
                        let row = [area[0], y, area[2], 32.0];
                        self.hot.push(row);
                        let on = tab == self.tab;
                        // The current page: a quiet fill with an ink bar at the start edge (`.lgs-nav-item`).
                        if on {
                            ui.quad(Quad::new(row[0], row[1], row[2], row[3], with_alpha(t.text, 0.09)).radius(8.0));
                            ui.quad(Quad::new(ui.at(row, 0.0, 2.0), y + 8.0, 2.0, row[3] - 16.0, t.text).radius(1.0));
                        } else if ui.hovered(row) {
                            ui.quad(Quad::new(row[0], row[1], row[2], row[3], with_alpha(t.text, 0.05)).radius(8.0));
                        }
                        let ink = if on { t.text } else { t.faint };
                        ui.loaded_mask(&crate::ui::icons::lucide_key(nav_icon(tab)), [ui.at(row, 12.0, 16.0), y + 8.0, 16.0, 16.0], ink);
                        let lw = row[2] - 46.0;
                        ui.label(tab_label(lang, tab), 13.0, if on { 600 } else { 500 }, ui.at(row, 38.0, lw), lw, y + 16.0, Align::Start, if on { t.text } else { t.muted });
                        // A row cut by the scroll answers only inside the list.
                        if ui.clicked(row) && inside(area, ui.input.cursor) {
                            pick = Some(tab);
                        }
                        y += 34.0;
                    }
                    y += 6.0;
                }
            });
            if let Some(tab) = pick {
                self.tab = tab;
                self.confirm = None;
            }
        }
        // Version, and the update check beside it.
        let fy = sb[1] + sb[3] - 22.0;
        let v = format!("v{}", env!("CARGO_PKG_VERSION"));
        ui.label(&v, 11.0, 500, ui.at(sb, pad, iw - 30.0), iw - 30.0, fy, Align::Start, t.faint);
        let b = [ui.at(sb, sb[2] - pad - 26.0, 26.0), fy - 13.0, 26.0, 26.0];
        self.hot.push(b);
        if ui.icon_button(b, glyph::REFRESH, 11.0, t.muted, None) {
            // The check runs where its answer shows.
            p.acts.push(Act::UpdateCheck);
            self.tab = Tab::About;
            self.confirm = None;
        }
    }

    fn sec_desc(&self, sec: &Sec, s: &Settings, lang: Lang) -> Option<String> {
        let d = sec.desc?;
        Some(if d == "modules.desc" {
            let total = picker::CATALOG.len();
            let on = picker::CATALOG.iter().filter(|m| !s.disabled_modules.iter().any(|x| x == m.id)).count();
            ui_fill(lang, d, &[("on", &on.to_string()), ("total", &total.to_string())])
        } else {
            tr(lang, d).to_string()
        })
    }

    fn hint(&self, row: &Row, lang: Lang) -> Option<(String, bool)> {
        if let (Ctl::Rule(rule, ..), Some((tested, line))) = (row.ctl, &self.tested) {
            if rule == *tested {
                return Some((line.clone(), true));
            }
        }
        row.hint.map(|h| (tr(lang, h).to_string(), false))
    }

    fn place_results(&self, kind: Custom, s: &Settings, c: &Ctx) -> (Vec<(String, String, Place)>, bool) {
        let q = self.place.trim();
        if q.chars().count() < 2 {
            return (Vec::new(), false);
        }
        if kind == Custom::Prayer && s.prayer.source == "mawaqit" {
            if let Some(slug) = prayer_times::mawaqit_slug(q) {
                return (vec![(slug.clone(), "mawaqit.net".into(), Place::Mosque { name: slug.clone(), slug })], false);
            }
            let v = c.data.get("mosques");
            if text(v, "query") != q {
                return (Vec::new(), false);
            }
            let found = list(v, "list").iter().map(|m| (text(m, "name").to_string(), text(m, "location").to_string(), Place::Mosque { slug: text(m, "slug").into(), name: text(m, "name").into() })).collect();
            return (found, !v["error"].is_null());
        }
        let v = c.data.get("geocode");
        let target = if kind == Custom::Prayer { "prayer" } else { "weather" };
        if text(v, "target") != target || text(v, "query") != q {
            return (Vec::new(), false);
        }
        let found = list(v, "places")
            .iter()
            .map(|pl| {
                let sub = [text(pl, "admin"), text(pl, "country")].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", ");
                let place = Place::City { name: text(pl, "name").into(), lat: num(pl, "latitude").unwrap_or(0.0), lon: num(pl, "longitude").unwrap_or(0.0) };
                (text(pl, "name").to_string(), sub, place)
            })
            .collect();
        (found, !v["error"].is_null())
    }

    fn search_place(&self, s: &Settings, p: &mut Pending, lang: Lang) {
        let Some(Focus::Place(kind)) = self.focus else { return };
        let q = self.place.trim().to_string();
        if q.chars().count() < 2 {
            return;
        }
        match kind {
            Custom::Prayer if s.prayer.source == "mawaqit" => {
                if prayer_times::mawaqit_slug(&q).is_none() {
                    p.acts.push(Act::Mosques(q));
                }
            }
            Custom::Prayer => p.acts.push(Act::Geocode("prayer", q, lang.code())),
            _ => p.acts.push(Act::Geocode("weather", q, lang.code())),
        }
    }

    /// The control's own size when it sits beside its label.
    fn natural(&mut self, ui: &mut Ui, row: &Row, s: &Settings, c: &Ctx) -> (f32, f32) {
        let lang = c.lang;
        match row.ctl {
            Ctl::Toggle(..) => (46.0, 26.0),
            Ctl::Rule(..) => (46.0 + 10.0 + pill_w(ui, tr(lang, "common.test"), false), PILL_H),
            // The accent hue keeps its rainbow track; every other slider is a dial on its own line.
            Ctl::Slider { get, .. } if get as usize == (accent_hue as GetF) as usize => (250.0, 20.0),
            Ctl::Slider { .. } => (f32::MAX, DIAL_H),
            Ctl::Text(_) => (260.0, FIELD_H),
            Ctl::Pair(..) => (308.0, FIELD_H),
            Ctl::Secret(_) => (300.0, FIELD_H),
            Ctl::Seg { values, name, dot, .. } => {
                let w: f32 = values.iter().map(|v| pill_w(ui, &name(lang, v), dot.is_some())).sum();
                (w + 6.0 * values.len().saturating_sub(1) as f32, PILL_H)
            }
            Ctl::Actions(list) => {
                let w: f32 = list.iter().map(|(l, _)| pill_w(ui, &l.text(lang), false)).sum();
                (w + 6.0 * list.len().saturating_sub(1) as f32, PILL_H)
            }
            Ctl::Info(f, btn) => {
                let btn = btn.filter(|b| stored(b.1, c));
                let tw = ui.measure(&f(c), 12.0, 400).min(320.0);
                let bw = btn.map_or(0.0, |(l, _)| pill_w(ui, &l.text(lang), false) + 8.0);
                (tw + bw, PILL_H)
            }
            Ctl::Custom(k) => (f32::MAX, self.custom_h(k, s, c)),
        }
    }

    /// The control's height across the whole row.
    fn below_h(&mut self, ui: &mut Ui, row: &Row, w: f32, s: &Settings, c: &Ctx) -> f32 {
        let lang = c.lang;
        match row.ctl {
            Ctl::Seg { values, name, dot, .. } => {
                let widths: Vec<f32> = values.iter().map(|v| pill_w(ui, &name(lang, v), dot.is_some())).collect();
                pills_h(wrap(&widths, w).1)
            }
            Ctl::Actions(list) => {
                let widths: Vec<f32> = list.iter().map(|(l, _)| pill_w(ui, &l.text(lang), false)).collect();
                pills_h(wrap(&widths, w).1)
            }
            Ctl::Custom(Custom::Themes(old)) => theme_grid(theme_ids(old).len(), w).2,
            Ctl::Custom(Custom::Motions) => theme_grid(MOTIONS.len(), w).2,
            Ctl::Custom(Custom::MenuOpts) => opt_grid(w).2,
            Ctl::Custom(Custom::Changelog) => match changelog_rows(ui, w).len() {
                0 => 0.0,
                n => 30.0 + n as f32 * 18.0,
            },
            Ctl::Custom(k) => self.custom_h(k, s, c),
            _ => self.natural(ui, row, s, c).1,
        }
    }

    fn custom_h(&self, k: Custom, s: &Settings, c: &Ctx) -> f32 {
        match k {
            Custom::Modules => {
                let n = picker::search(&self.modules, None, c.lang, &[]).len();
                FIELD_H + 10.0 + n.div_ceil(2) as f32 * 42.0
            }
            Custom::Launcher => {
                let n = c.data.get("games").as_array().map_or(0, Vec::len);
                let found = self.apps_found(c).len() as f32;
                FIELD_H + 12.0 + if found > 0.0 { found * 36.0 + 8.0 } else { 0.0 } + (n.div_ceil(GAME_COLS) as f32 * GAME_H).max(48.0)
                    + if c.data.get("games:hidden").as_u64().unwrap_or(0) > 0 { PILL_H + 10.0 } else { 0.0 }
            }
            Custom::Recipes => RECIPES.len() as f32 * 62.0 + if self.confirm.is_some() { 74.0 } else { 0.0 },
            Custom::Update => {
                let v = c.data.get("update");
                let notes = update_notes(v).len() as f32;
                46.0 + if notes > 0.0 { notes * 18.0 + 6.0 } else { 0.0 } + if text(v, "state") == "downloading" { 14.0 } else { 0.0 }
            }
            Custom::Diagnostics => crate::diag::summary(s, c.lang).len() as f32 * 22.0 + 10.0 + PILL_H,
            Custom::Screens => if s.bars_per_screen && self.screens > 1 { PILL_H } else { 0.0 },
            // Always laid out below its label at the full width (`below_h`).
            Custom::Themes(old) => theme_grid(theme_ids(old).len(), 480.0).2,
            Custom::Motions => theme_grid(MOTIONS.len(), 480.0).2,
            Custom::MenuOpts => opt_grid(480.0).2,
            // Measured in `below_h` (it needs the text width).
            Custom::Changelog => 0.0,
            Custom::Weather | Custom::Prayer => {
                let mut h = 22.0 + FIELD_H;
                if self.focus == Some(Focus::Place(k)) {
                    let (found, error) = self.place_results(k, s, c);
                    h += found.len().min(5) as f32 * 34.0 + if found.is_empty() { 0.0 } else { 4.0 } + if error { 22.0 } else { 0.0 };
                }
                h
            }
        }
    }

    fn geo(&mut self, ui: &mut Ui, row: &Row, cw: f32, s: &Settings, c: &Ctx) -> Geo {
        let inner = cw - 2.0 * INSET;
        let labelled = !matches!(row.label, Label::None);
        let natural = self.natural(ui, row, s, c);
        let below = !labelled || natural.0 > inner * 0.58;
        let label_w = if below { inner } else { inner - natural.0 - 18.0 };
        let hint_lines = match self.hint(row, c.lang) {
            Some((h, _)) => self.wrap_text(ui, &h, 11.5, label_w).len(),
            None => 0,
        };
        let text_h = if labelled { 18.0 + hint_lines as f32 * 15.0 } else { 0.0 };
        if below {
            let ch = self.below_h(ui, row, inner, s, c);
            let h = 14.0 + if labelled { text_h + 10.0 } else { 0.0 } + ch + 14.0;
            Geo { h, pair: 0, below, ctl: (inner, ch), label_w }
        } else {
            let h = (text_h + 26.0).max(natural.1 + 22.0).max(50.0);
            Geo { h, pair: 0, below, ctl: natural, label_w }
        }
    }

    fn pane(&mut self, ui: &mut Ui, r: [f32; 4], s: &mut Settings, c: &Ctx, p: &mut Pending) {
        let lang = c.lang;
        let t = ui.t().clone();
        let off0 = SIDE + 14.0;
        let pw = r[2] - off0 - EDGE;
        let pane = [ui.at(r, off0, pw), r[1], pw, r[3]];
        let hy = r[1] + 36.0;
        let title = tab_label(lang, self.tab);
        ui.label(title, 24.0, 600, ui.at(pane, 0.0, pw - 48.0), pw - 48.0, hy, Align::Start, t.text);
        let close = [ui.at(pane, pw - 32.0, 32.0), hy - 16.0, 32.0, 32.0];
        self.hot.push(close);
        if ui.icon_button(close, glyph::CLOSE, 13.0, t.muted, None) {
            p.close = true;
        }
        // Title bar over the pane, closed by a hairline (the template's header).
        ui.quad(Quad::new(ui.at(r, SIDE, r[2] - SIDE), r[1] + 60.0, r[2] - SIDE, 1.0, t.track));
        let mut area = [pane[0], r[1] + 72.0, pw, r[3] - 72.0 - 8.0];
        if self.tab == Tab::Gaming {
            let tabs = [(LAUNCHER.to_string(), None, self.launcher), (lucent_core::i18n::bi(lang, "Performances", "Performance").to_string(), None, !self.launcher)];
            let bar = [area[0], area[1], pw, PILL_H];
            self.hot.push(bar);
            if let Some(k) = pills(ui, bar, &tabs, false) {
                self.launcher = k == 0;
                self.shown_tab = None;
                ui.moving = true;
            }
            area[1] += PILL_H + 10.0;
            area[3] -= PILL_H + 10.0;
        }
        // Room for the scroll thumb at the reading end.
        let cw = pw - 10.0;
        let tb = table();
        // Sizes first: the cards are drawn behind their rows.
        let mut blocks: Vec<(String, Vec<String>, Vec<(usize, Geo)>)> = Vec::new();
        let tab = self.tab;
        for (si, sec) in tb.secs.iter().enumerate().filter(|(_, x)| x.tab == tab && (tab != Tab::Gaming || is_launcher(x) == self.launcher)).collect::<Vec<_>>() {
            let desc = self.sec_desc(sec, s, lang).map(|d| self.wrap_text(ui, &d, 12.0, cw - 4.0)).unwrap_or_default();
            let mut rows = Vec::new();
            // The screen picker is empty (one bar for every screen): no blank row with its divider.
            let screens = s.bars_per_screen && self.screens > 1;
            let shown: Vec<usize> = tb.rows.iter().enumerate().filter(|(_, x)| x.sec == si && (x.show)(s) && (screens || !matches!(x.ctl, Ctl::Custom(Custom::Screens)))).map(|(i, _)| i).collect();
            let is_dial = |me: &mut Self, ui: &mut Ui, i: usize| matches!(tb.rows[i].ctl, Ctl::Slider { .. }) && me.natural(ui, &tb.rows[i], s, c).0 == f32::MAX;
            let mut k = 0;
            while k < shown.len() {
                let i = shown[k];
                // Two dials in a row sit side by side, each on half the card.
                if k + 1 < shown.len() && is_dial(self, ui, i) && is_dial(self, ui, shown[k + 1]) {
                    let mut a = self.geo(ui, &tb.rows[i], cw / 2.0, s, c);
                    let mut b = self.geo(ui, &tb.rows[shown[k + 1]], cw / 2.0, s, c);
                    let h = a.h.max(b.h);
                    (a.h, a.pair, b.h, b.pair) = (h, 1, h, 2);
                    rows.push((i, a));
                    rows.push((shown[k + 1], b));
                    k += 2;
                    continue;
                }
                rows.push((i, self.geo(ui, &tb.rows[i], cw, s, c)));
                k += 1;
            }
            blocks.push((sec.title.text(lang), desc, rows));
        }
        let head_h = |desc: &Vec<String>| 30.0 + desc.len() as f32 * 16.0 + if desc.is_empty() { 0.0 } else { 6.0 };
        let content: f32 = blocks.iter().map(|(_, d, rows)| head_h(d) + rows.iter().filter(|(_, g)| g.pair != 2).map(|(_, g)| g.h).sum::<f32>() + 18.0).sum();
        let id = ui.id(PANE);
        if self.shown_tab != Some(self.tab) {
            self.shown_tab = Some(self.tab);
            if self.tab == Tab::Gaming {
                p.acts.push(Act::Poke(Need::Games));
                p.acts.push(Act::GameHidden);
            }
            ui.input.scroll.remove(&id);
        }
        let card_x = ui.at(area, 0.0, cw);
        // The scroll thumb's strip at the reading end.
        self.hot.push([ui.at(area, cw - 2.0, 14.0), area[1], 14.0, area[3]]);
        let mut cards = Vec::new();
        ui.scroll(PANE, area, content, |ui, off| {
            let mut y = area[1] - off;
            for (title, desc, rows) in &blocks {
                let tx = ui.at(area, 4.0, cw - 8.0);
                ui.label(title, 15.0, 600, tx, cw - 8.0, y + 16.0, Align::Start, t.text);
                for (n, l) in desc.iter().enumerate() {
                    ui.label(l, 12.0, 400, tx, cw - 4.0, y + 36.0 + n as f32 * 16.0, Align::Start, t.muted);
                }
                y += head_h(desc);
                let card_h: f32 = rows.iter().filter(|(_, g)| g.pair != 2).map(|(_, g)| g.h).sum();
                if card_h > 0.0 {
                    // No card behind the rows (WinGlass draws them on the flat canvas); still their hit area, clipped to the visible pane: a card scrolled up must not cover the title bar.
                    let (top, bottom) = (y.max(area[1]), (y + card_h).min(area[1] + area[3]));
                    if bottom > top {
                        cards.push([card_x, top, cw, bottom - top]);
                    }
                }
                for &(i, g) in rows {
                    let half = cw / 2.0;
                    let rect = match g.pair {
                        1 => [ui.at([card_x, y, cw, g.h], 0.0, half), y, half, g.h],
                        2 => [ui.at([card_x, y, cw, g.h], half, half), y, half, g.h],
                        _ => [card_x, y, cw, g.h],
                    };
                    // Every row on a hairline, the first one included (SettingsModal `Row`'s top border).
                    if g.pair != 2 {
                        ui.hairline(card_x + INSET, y, cw - 2.0 * INSET);
                    }
                    if g.pair == 2 {
                        ui.quad(Quad::new(card_x + half - 0.5, y + 14.0, 1.0, g.h - 28.0, t.track));
                    }
                    if self.jump == Some(i) {
                        self.jump = None;
                        self.flash = Some((i, Instant::now()));
                        ui.input.scroll.insert(id, (y + off - area[1] - 8.0).max(0.0));
                        ui.moving = true;
                    }
                    if self.flash.is_some_and(|(f, at)| f == i && at.elapsed() < FLASH) {
                        ui.quad(Quad::new(rect[0] + 3.0, rect[1] + 3.0, rect[2] - 6.0, rect[3] - 6.0, [0.0; 4]).radius(8.0).border(1.5, t.accent));
                    }
                    // Rows out of view are still laid out (their sizes), not drawn.
                    if y + g.h >= area[1] && y <= area[1] + area[3] {
                        self.row(ui, i, &tb.rows[i], g, rect, s, c, p);
                    }
                    if g.pair != 1 {
                        y += g.h;
                    }
                }
                y += 18.0;
            }
        });
        self.hot.extend(cards);
        // A jump to a row its tab hides (a switch it depends on is off) lands on the tab.
        self.jump = None;
        if self.flash.is_some_and(|(_, at)| at.elapsed() >= FLASH) {
            self.flash = None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, ui: &mut Ui, i: usize, row: &Row, g: Geo, rect: [f32; 4], s: &mut Settings, c: &Ctx, p: &mut Pending) {
        let lang = c.lang;
        let t = ui.t().clone();
        let inner = [rect[0] + INSET, rect[1], rect[2] - 2.0 * INSET, rect[3]];
        let labelled = !matches!(row.label, Label::None);
        if labelled {
            let hint = self.hint(row, lang);
            let lines = hint.as_ref().map(|(h, _)| self.wrap_text(ui, h, 11.5, g.label_w)).unwrap_or_default();
            let th = 18.0 + lines.len() as f32 * 15.0;
            let top = if g.below { rect[1] + 14.0 } else { rect[1] + (rect[3] - th) / 2.0 };
            let x = ui.at(inner, 0.0, g.label_w);
            ui.label(&row.label.text(lang), 13.0, 500, x, g.label_w, top + 9.0, Align::Start, t.text);
            let color = if hint.as_ref().is_some_and(|(_, tested)| *tested) { t.accent } else { t.muted };
            for (n, l) in lines.iter().enumerate() {
                ui.label(l, 11.5, 400, x, g.label_w, top + 18.0 + 7.5 + n as f32 * 15.0, Align::Start, color);
            }
        }
        let ctl = if g.below {
            [ui.at(inner, 0.0, inner[2]), rect[1] + rect[3] - 14.0 - g.ctl.1, inner[2], g.ctl.1]
        } else {
            [ui.at(inner, inner[2] - g.ctl.0, g.ctl.0), rect[1] + (rect[3] - g.ctl.1) / 2.0, g.ctl.0, g.ctl.1]
        };
        self.control(ui, i, row, ctl, g.below, s, c, p);
    }

    #[allow(clippy::too_many_arguments)]
    fn control(&mut self, ui: &mut Ui, i: usize, row: &Row, r: [f32; 4], below: bool, s: &mut Settings, c: &Ctx, p: &mut Pending) {
        let lang = c.lang;
        let t = ui.t().clone();
        let cy = r[1] + r[3] / 2.0;
        match row.ctl {
            Ctl::Toggle(get, set) => {
                let on = get(s);
                if ui.toggle_large(r[0], cy, on) {
                    set(s, !on);
                    p.changed = true;
                }
            }
            Ctl::Rule(rule, get, set) => {
                let on = get(s);
                if ui.toggle_large(ui.at(r, r[2] - 46.0, 46.0), cy, on) {
                    set(s, !on);
                    p.changed = true;
                }
                let label = tr(lang, "common.test").to_string();
                let w = pill_w(ui, &label, false);
                if pills(ui, [ui.at(r, 0.0, w), r[1], w, PILL_H], &[(label, None, false)], false).is_some() {
                    p.cmds.push(Do::Test(rule));
                }
            }
            Ctl::Seg { values, get, set, name, dot } => {
                let cur = get(s);
                let items: Vec<(String, Option<Rgba>, bool)> = values.iter().map(|v| (name(lang, v), dot.map(|d| d(v)), *v == cur)).collect();
                if let Some(k) = pills(ui, r, &items, !below) {
                    if values[k] != cur {
                        set(s, values[k]);
                        p.changed = true;
                    }
                }
            }
            Ctl::Slider { get, set, min, max, step, fmt } if get as usize != (accent_hue as GetF) as usize => {
                if let Some(nv) = dial(ui, 100 + i as u64, r, get(s), min, max, step, &fmt(lang, get(s)), t.accent) {
                    set(s, nv);
                    p.changed = true;
                }
            }
            Ctl::Slider { get, set, min, max, step, fmt } => {
                let v = get(s);
                let vw = 56.0;
                let tw = r[2] - vw - 12.0;
                let track = [ui.at(r, 0.0, tw), cy - 2.0, tw, 4.0];
                let frac = ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
                let rtl = ui.rtl();
                let rainbow = get as usize == (accent_hue as GetF) as usize;
                if let Some(f) = ui.slider(100 + i as u64, track, frac, if rainbow { [0.0; 4] } else { t.accent }, rtl, (step / (max - min)) as f32) {
                    let nv = ((min + f as f64 * (max - min)) / step).round() * step;
                    let nv = nv.clamp(min, max);
                    if (nv - v).abs() > 1e-9 {
                        set(s, nv);
                        p.changed = true;
                    }
                }
                if rainbow {
                    // Six 60° bands, red -> red, then the knob in the chosen colour.
                    let bw = tw / 6.0;
                    for k in 0..6 {
                        let h = |d: f64| theme::hex(&hue_hex(k as f64 * 60.0 + d)).unwrap_or([1.0; 4]);
                        let x = track[0] + if rtl { tw - (k + 1) as f32 * bw } else { k as f32 * bw };
                        let (a, z) = if rtl { (h(60.0), h(0.0)) } else { (h(0.0), h(60.0)) };
                        ui.quad(Quad::new(x - 0.5, cy - 4.0, bw + 1.0, 8.0, a).radius(if k == 0 || k == 5 { 4.0 } else { 0.0 }).ramp(1.0, [0.0, 0.5, 1.0], [a, h(30.0), z]));
                    }
                    let f = ((get(s) - min) / (max - min)).clamp(0.0, 1.0) as f32;
                    let kx = track[0] + if rtl { (1.0 - f) * tw } else { f * tw };
                    let c = theme::hex(&s.accent).unwrap_or([1.0; 4]);
                    ui.quad(Quad::new(kx - 8.0, cy - 8.0, 16.0, 16.0, c).radius(8.0).border(2.5, [1.0; 4]));
                }
                let value = fmt(lang, get(s));
                ui.label_ltr(&value, 12.0, 500, ui.at(r, r[2] - vw, vw), vw, cy, if rtl { Align::Start } else { Align::End }, t.muted);
            }
            Ctl::Text(f) => self.field(ui, i, 0, f, r, s, p),
            Ctl::Pair(a, b) => {
                let w = (r[2] - 8.0) / 2.0;
                self.field(ui, i, 0, a, [ui.at(r, 0.0, w), r[1], w, r[3]], s, p);
                self.field(ui, i, 1, b, [ui.at(r, w + 8.0, w), r[1], w, r[3]], s, p);
            }
            Ctl::Secret(name) => {
                let focused = self.focus == Some(Focus::Field(i, 0));
                let stored = c.secrets.iter().any(|n| n == name);
                let save = tr(lang, "common.save").to_string();
                let sw = pill_w(ui, &save, false);
                let saving = focused && !self.edit.trim().is_empty();
                let fw = r[2] - if saving { sw + 6.0 } else if stored { 34.0 } else { 0.0 };
                let fr = [ui.at(r, 0.0, fw), r[1], fw, r[3]];
                // Never shown back: dots while typing, « stored encrypted » once saved.
                let dots = if focused { "•".repeat(self.edit.chars().count()) } else { String::new() };
                let placeholder = tr(lang, if stored { "settings.secret.stored" } else { "settings.secret.paste" });
                ui.text_field(fr, &dots, placeholder, focused.then_some(&mut self.caret), 12.5);
                if focused {
                    self.zone = Some(r);
                }
                if ui.clicked(fr) && !focused {
                    self.focus_on(Focus::Field(i, 0), String::new(), s, p);
                }
                if saving {
                    let b = [ui.at(r, r[2] - sw, sw), cy - PILL_H / 2.0, sw, PILL_H];
                    if pills(ui, b, &[(save, None, true)], false).is_some() {
                        self.commit(i, 0, s, p);
                        self.focus = None;
                    }
                } else if stored && !focused {
                    let b = [ui.at(r, r[2] - 28.0, 28.0), cy - 14.0, 28.0, 28.0];
                    if ui.icon_button(b, glyph::DELETE, 11.0, t.muted, None) {
                        p.acts.push(Act::Secret(name, String::new()));
                    }
                }
            }
            Ctl::Actions(list) => {
                let items: Vec<(String, Option<Rgba>, bool)> = list.iter().map(|(l, _)| (l.text(lang), None, false)).collect();
                if let Some(k) = pills(ui, r, &items, !below) {
                    self.run(list[k].1, s, p, lang);
                }
            }
            Ctl::Info(f, btn) => {
                let btn = btn.filter(|b| stored(b.1, c));
                let bw = btn.map_or(0.0, |(l, _)| pill_w(ui, &l.text(lang), false) + 8.0);
                let tw = r[2] - bw;
                let line = f(c);
                ui.label(&line, 12.0, 400, ui.at(r, 0.0, tw), tw, cy, if below { Align::Start } else { Align::End }, t.muted);
                if let Some((l, cmd)) = btn {
                    let w = bw - 8.0;
                    if pills(ui, [ui.at(r, r[2] - w, w), cy - PILL_H / 2.0, w, PILL_H], &[(l.text(lang), None, false)], false).is_some() {
                        self.run(cmd, s, p, lang);
                    }
                }
            }
            Ctl::Custom(k) => self.custom(ui, k, r, s, c, p),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn field(&mut self, ui: &mut Ui, i: usize, sub: u8, f: Field, r: [f32; 4], s: &mut Settings, p: &mut Pending) {
        let focused = self.focus == Some(Focus::Field(i, sub));
        // While typing, the field scrolls to keep the caret in view.
        let shown = if focused { self.edit.clone() } else { (f.get)(s) };
        ui.text_field(r, &shown, f.placeholder, focused.then_some(&mut self.caret), 12.5);
        if focused {
            self.zone = Some(r);
        }
        if ui.clicked(r) && !focused {
            let initial = (f.get)(s);
            self.focus_on(Focus::Field(i, sub), initial, s, p);
        }
    }

    fn run(&mut self, cmd: Cmd, s: &mut Settings, p: &mut Pending, lang: Lang) {
        match cmd {
            Cmd::Picker => p.cmds.push(Do::Picker),
            Cmd::Wizard => p.cmds.push(Do::Wizard),
            Cmd::Restore => p.cmds.push(Do::RestoreTaskbar),
            Cmd::Quit => p.cmds.push(Do::Quit),
            Cmd::ResetHistory => p.cmds.push(Do::ResetHistory),
            Cmd::Url(u) => p.acts.push(Act::Open(u.into())),
            Cmd::DataFolder => p.acts.push(Act::Open(data_dir())),
            Cmd::StartImage => p.acts.push(Act::StartImage(self.hwnd, tr(lang, "startbtn.change").trim_end_matches('…').to_string())),
            Cmd::ResetStartImage => {
                if s.start_button_image_path.take().is_some() {
                    p.changed = true;
                }
            }
            Cmd::Forget(name) => p.acts.push(Act::Secret(name, String::new())),
        }
    }

    /// Installed apps for the launcher's « add » field.
    fn apps_found<'d>(&self, c: &Ctx<'d>) -> Vec<&'d serde_json::Value> {
        let r = c.data.get("search");
        if self.app.trim().is_empty() || text(r, "query") != self.app {
            return Vec::new();
        }
        r.get("hits").and_then(serde_json::Value::as_array).into_iter().flatten().filter(|h| !text(h, "path").is_empty()).take(5).collect()
    }

    /// Gaming › Launcher: an app to add (by name, or its .exe / shortcut), then every game found and app added, one
    /// click to start.
    fn launcher_block(&mut self, ui: &mut Ui, r: [f32; 4], s: &mut Settings, c: &Ctx, p: &mut Pending) {
        let t = ui.t().clone();
        let browse = lucent_core::i18n::bi(c.lang, "Choisir un .exe ou un raccourci…", "Choose an .exe or a shortcut…");
        let bw = pill_w(ui, browse, false);
        if pills(ui, [ui.at(r, r[2] - bw, bw), r[1] + (FIELD_H - PILL_H) / 2.0, bw + 1.0, PILL_H], &[(browse.into(), None, true)], false).is_some() {
            p.acts.push(Act::GamePick(self.hwnd, browse.trim_end_matches('…').into()));
        }
        let fw = r[2] - bw - 12.0;
        let f = [ui.at(r, 0.0, fw), r[1], fw, FIELD_H];
        let focused = self.focus == Some(Focus::Launcher);
        ui.text_field(f, &self.app, lucent_core::i18n::bi(c.lang, "Ajouter une app installée", "Add an installed app"), focused.then_some(&mut self.caret), 12.5);
        if ui.clicked(f) {
            self.focus_on(Focus::Launcher, String::new(), s, p);
        }
        if self.app != self.app_asked {
            self.app_asked = self.app.clone();
            if !self.app.trim().is_empty() {
                p.acts.push(Act::Search(self.app.clone()));
            }
        }
        let mut y = r[1] + FIELD_H + 12.0;
        let found = self.apps_found(c);
        for h in &found {
            let row = [r[0], y, r[2], 34.0];
            let hit = ui.row(row);
            ui.app_icon(text(h, "path"), [ui.at(row, 8.0, 22.0), y + 6.0, 22.0, 22.0]);
            ui.label(text(h, "name"), 12.5, 500, ui.at(row, 40.0, row[2] - 76.0), row[2] - 76.0, y + 17.0, Align::Start, t.text);
            ui.glyph(glyph::ADD, 12.0, ui.at(row, row[2] - 28.0, 20.0) + 10.0, y + 17.0, t.muted);
            if hit {
                p.acts.push(Act::GameAdd(text(h, "path").into(), text(h, "name").into()));
                self.app.clear();
            }
            y += 36.0;
        }
        if !found.is_empty() {
            y += 8.0;
        }
        if focused {
            self.zone = Some([r[0], r[1], r[2], y - r[1]]);
        }
        let data = c.data.get("games");
        let games = data.as_array().map_or(&[][..], Vec::as_slice);
        if games.is_empty() {
            let line = if data.is_null() {
                lucent_core::i18n::bi(c.lang, "Recherche des jeux…", "Looking for games…")
            } else {
                lucent_core::i18n::bi(c.lang, "Aucun jeu trouvé. Ajoute une app ci-dessus.", "No games found. Add an app above.")
            };
            ui.label(line, 12.0, 400, r[0], r[2], y + 24.0, Align::Center, t.muted);
        }
        let w = r[2] / GAME_COLS as f32;
        for (i, g) in games.iter().enumerate() {
            let b = [ui.at(r, (i % GAME_COLS) as f32 * w, w) + 2.0, y + (i / GAME_COLS) as f32 * GAME_H, w - 4.0, GAME_H - 4.0];
            let launch = text(g, "launch");
            // Taken out of the launcher, never uninstalled.
            let x = [ui.at(b, b[2] - 24.0, 22.0), b[1] + 2.0, 22.0, 22.0];
            let hit = ui.row(b);
            if ui.icon_button(x, glyph::CLOSE, 9.0, t.muted, None) {
                p.acts.push(Act::GameRemove(launch.into(), text(g, "args").into()));
            } else if hit {
                p.acts.push(Act::PlayGame(launch.into(), text(g, "args").into()));
            }
            let icon = [b[0] + (b[2] - 48.0) / 2.0, b[1] + 10.0, 48.0, 48.0];
            match text(g, "icon") {
                "" => ui.glyph(glyph::GAME, 24.0, icon[0] + 24.0, icon[1] + 24.0, t.muted),
                key => ui.app_icon(key, icon),
            }
            ui.label(text(g, "name"), 11.5, 500, b[0] + 4.0, b[2] - 8.0, b[1] + 76.0, Align::Center, t.text);
        }
        if let Some(n) = c.data.get("games:hidden").as_u64().filter(|n| *n > 0) {
            let y = y + (games.len().div_ceil(GAME_COLS) as f32 * GAME_H).max(48.0) + 10.0;
            let label = if n == 1 {
                lucent_core::i18n::bi(c.lang, "Réafficher le jeu enlevé", "Show the removed game again").to_string()
            } else {
                lucent_core::i18n::bi(c.lang, "Réafficher les {n} jeux enlevés", "Show the {n} removed games again").replace("{n}", &n.to_string())
            };
            if pills(ui, [r[0], y, r[2], PILL_H], &[(label, None, false)], false).is_some() {
                p.acts.push(Act::GameRestore);
            }
        }
    }

    /// Settings › About › Updates: the version, the state of the last check / download (`update` topic), the release
    /// notes, the download bar and the one action that fits the state.
    fn update_block(&mut self, ui: &mut Ui, r: [f32; 4], c: &Ctx, p: &mut Pending) {
        let lang = c.lang;
        let t = ui.t().clone();
        let v = c.data.get("update");
        let state = text(v, "state");
        let rel = &v["release"];
        let mb = |b: f64| format::decimal(lang, b / 1_048_576.0, 1);
        let (status, bad) = match state {
            "checking" => (native(lang, Text::UpdateChecking).to_string(), false),
            "latest" => (tr(lang, "update.upToDate").to_string(), false),
            "no-release" => (native(lang, Text::UpdateNoRelease).to_string(), false),
            "error" | "failed" => (format!("{} · {}", tr(lang, "update.failed"), text(v, "error")), true),
            "available" => (native(lang, Text::UpdateAvailable).replace("{version}", text(rel, "version")), false),
            "downloading" => {
                let got = num(v, "received").unwrap_or(0.0);
                (match num(v, "total") { Some(total) => format!("{} / {} MB", mb(got), mb(total)), None => format!("{} MB", mb(got)) }, false)
            }
            "verified" => (format!("{} · {}", native(lang, Text::UpdateAvailable).replace("{version}", text(rel, "version")), native(lang, Text::UpdateVerified)), false),
            _ => (String::new(), false),
        };
        // The one action of this state, at the reading end of the first line.
        let action = match state {
            "available" | "failed" => Some(native(lang, Text::UpdateDownload).to_string()),
            "verified" => Some(native(lang, Text::UpdateInstall).to_string()),
            "checking" | "downloading" => None,
            _ => Some(tr(lang, "update.check").to_string()),
        };
        let aw = action.as_deref().map_or(0.0, |a| pill_w(ui, a, false) + 12.0);
        let tw = r[2] - aw;
        let title = format!("Lucent Obsidian {}", crate::update::VERSION);
        ui.label(&title, 13.0, 600, ui.at(r, 0.0, tw), tw, r[1] + 12.0, Align::Start, t.text);
        // Found by the background check: a green dot and « update available » after the version.
        if matches!(state, "available" | "downloading" | "verified" | "failed") {
            let x = ui.measure(&title, 13.0, 600) + 10.0;
            let note = native(lang, Text::UpdateAvailable).replace("{version}", text(&v["release"], "version"));
            ui.quad(Quad::new(ui.at(r, x, 8.0), r[1] + 8.0, 8.0, 8.0, theme::rgba(0x34, 0xC7, 0x59, 1.0)).radius(4.0));
            ui.label(&note, 11.5, 600, ui.at(r, x + 14.0, (tw - x - 14.0).max(0.0)), (tw - x - 14.0).max(0.0), r[1] + 12.0, Align::Start, theme::rgba(0x34, 0xC7, 0x59, 1.0));
        }
        ui.label(&status, 11.5, 400, ui.at(r, 0.0, tw), tw, r[1] + 32.0, Align::Start, if bad { theme::rgba(0xFF, 0x6B, 0x6B, 1.0) } else { t.muted });
        if let Some(a) = action {
            if pills(ui, [r[0], r[1], r[2], PILL_H], &[(a, None, state == "verified" || state == "available")], true).is_some() {
                match state {
                    "available" | "failed" => p.acts.push(Act::UpdateDownload),
                    "verified" => p.cmds.push(Do::Install(std::path::PathBuf::from(text(v, "path")))),
                    _ => p.acts.push(Act::UpdateCheck),
                }
            }
        }
        let mut y = r[1] + 46.0;
        if state == "downloading" {
            let frac = match (num(v, "received"), num(v, "total")) {
                (Some(g), Some(t)) if t > 0.0 => (g / t) as f32,
                _ => 0.0,
            };
            ui.progress([r[0], y, r[2], 6.0], frac, t.accent);
            y += 14.0;
        }
        for line in update_notes(v) {
            ui.label(&line, 12.0, 400, ui.at(r, 0.0, r[2]), r[2], y + 9.0, Align::Start, t.text);
            y += 18.0;
        }
    }

    fn custom(&mut self, ui: &mut Ui, k: Custom, r: [f32; 4], s: &mut Settings, c: &Ctx, p: &mut Pending) {
        let lang = c.lang;
        let t = ui.t().clone();
        match k {
            Custom::Modules => {
                let f = [r[0], r[1], r[2], FIELD_H];
                let focused = self.focus == Some(Focus::Modules);
                ui.text_field(f, &self.modules, tr(lang, "modules.filter"), focused.then_some(&mut self.caret), 12.5);
                if focused {
                    self.zone = Some(f);
                }
                if ui.clicked(f) {
                    self.focus_on(Focus::Modules, String::new(), s, p);
                }
                let col = (r[2] - 16.0) / 2.0;
                for (n, d) in picker::search(&self.modules, None, lang, &[]).iter().enumerate() {
                    let y = r[1] + FIELD_H + 10.0 + (n / 2) as f32 * 42.0;
                    let cell = [ui.at(r, (n % 2) as f32 * (col + 16.0), col), y, col, 42.0];
                    let on = !s.disabled_modules.iter().any(|m| m == d.id);
                    let lw = col - 58.0;
                    ui.label(picker::name(lang, d), 12.5, 500, ui.at(cell, 0.0, lw), lw, y + 21.0, Align::Start, if on { t.text } else { t.muted });
                    if ui.toggle_large(ui.at(cell, col - 46.0, 46.0), y + 21.0, on) {
                        if on {
                            s.disabled_modules.push(d.id.into());
                        } else {
                            s.disabled_modules.retain(|m| m != d.id);
                        }
                        p.changed = true;
                    }
                }
            }
            Custom::Update => self.update_block(ui, r, c, p),
            Custom::Changelog => {
                let t = ui.t().clone();
                let rows = changelog_rows(ui, r[2]);
                if !rows.is_empty() {
                    let title = format!("{} · {}", lucent_core::i18n::bi(c.lang, "Nouveautés", "What's new"), crate::update::VERSION);
                    ui.label(&title, 13.0, 600, ui.at(r, 0.0, r[2]), r[2], r[1] + 12.0, Align::Start, t.text);
                    for (n, line) in rows.iter().enumerate() {
                        ui.label(line, 12.0, 400, ui.at(r, 0.0, r[2]), r[2], r[1] + 39.0 + n as f32 * 18.0, Align::Start, t.text);
                    }
                }
            }
            Custom::Themes(old) => {
                let ids = theme_ids(old);
                let (cols, tw, _) = theme_grid(ids.len(), r[2]);
                for (n, id) in ids.iter().enumerate() {
                    let cell = [ui.at(r, (n % cols) as f32 * (tw + THEME_GAP), tw), r[1] + (n / cols) as f32 * (THEME_TILE_H + THEME_GAP), tw, THEME_TILE_H];
                    let base = dk(lang, &format!("theme.{}.name", id.trim_start_matches("old-")), id);
                    let name = if id.starts_with("old-") { format!("{base} 2.x") } else { base };
                    if theme_tile(ui, cell, id, &name, s) && s.theme != *id {
                        s.theme = (*id).into();
                        p.changed = true;
                    }
                }
            }
            Custom::Motions => {
                let (cols, tw, _) = theme_grid(MOTIONS.len(), r[2]);
                // One full cycle (close into the dock, open back out) at the chosen speed.
                let cycle = match s.window_animation_speed.as_str() {
                    "fast" => 1.0,
                    "smooth" => 2.0,
                    _ => 1.4,
                };
                let playing = self.motion.and_then(|(n, at)| Some((n, at.elapsed().as_secs_f32() / cycle)).filter(|(_, k)| *k < 1.0));
                if playing.is_some() {
                    ui.moving = true;
                }
                for (n, id) in MOTIONS.iter().enumerate() {
                    let cell = [ui.at(r, (n % cols) as f32 * (tw + THEME_GAP), tw), r[1] + (n / cols) as f32 * (THEME_TILE_H + THEME_GAP), tw, THEME_TILE_H];
                    let on = s.window_animation_style == *id;
                    let k = playing.filter(|(m, _)| *m == n).map(|(_, k)| k);
                    if motion_tile(ui, cell, id, &dk(lang, &format!("anim.{id}"), id), on, k) {
                        // Picked again: it plays again.
                        self.motion = Some((n, Instant::now()));
                        if !on {
                            s.window_animation_style = (*id).into();
                            p.changed = true;
                        }
                    }
                }
            }
            Custom::MenuOpts => {
                let (cols, tw, _) = opt_grid(r[2]);
                let mut opts = crate::widgets::start::ordered_opts(&s.sysmenu_order);
                let cells: Vec<[f32; 4]> = (0..opts.len()).map(|n| [ui.at(r, (n % cols) as f32 * (tw + OPT_GAP), tw), r[1] + (n / cols) as f32 * (OPT_TILE_H + OPT_GAP), tw, OPT_TILE_H]).collect();
                // A press on a tile that moves 6 px drags it: the others make room live, the release saves the order.
                let (cur, input) = (ui.input.cursor, &ui.input);
                let from = input.press_at.filter(|p| p.2 == crate::dock::Button::Left).and_then(|(x, y, _)| cells.iter().position(|c| inside(*c, (x, y))));
                let moved = input.press_at.is_some_and(|(x, y, _)| (cur.0 - x).hypot(cur.1 - y) > 6.0);
                let drag = from.filter(|_| ui.enabled && moved && (input.down || input.release.is_some()));
                let over = drag.map(|a| cells.iter().position(|c| inside(*c, cur)).unwrap_or(a));
                if let (Some(a), Some(b)) = (drag, over) {
                    let o = opts.remove(a);
                    opts.insert(b, o);
                    if ui.input.release.is_some() && a != b {
                        s.sysmenu_order = opts.iter().map(|o| o.0.to_string()).collect();
                        p.changed = true;
                    }
                }
                // The dragged tile is drawn last (over the others); its landing slot is an accent-ringed hole.
                let lifted = over.filter(|_| drag.is_some());
                if let Some(k) = lifted {
                    let c = cells[k];
                    ui.quad(Quad::new(c[0], c[1], c[2], c[3], with_alpha(t.accent, 0.08)).radius(12.0).border(1.5, with_alpha(t.accent, 0.6)));
                }
                for n in (0..opts.len()).filter(|&n| Some(n) != lifted).chain(lifted) {
                    let (id, key, g) = opts[n];
                    let b = if lifted == Some(n) { [cur.0 - tw / 2.0, cur.1 - OPT_TILE_H / 2.0, tw, OPT_TILE_H] } else { cells[n] };
                    let on = !s.sysmenu_hidden.iter().any(|h| h == id);
                    // The pills' look (`pills`): shown = lighter and ringed in text ink, hidden = faint with muted ink.
                    let fill = if on { with_alpha(t.text, 0.16) } else if ui.hovered(b) { with_alpha(t.text, 0.09) } else { with_alpha(t.text, 0.04) };
                    let mut q = Quad::new(b[0], b[1], b[2], b[3], fill).radius(12.0);
                    if lifted == Some(n) {
                        // Lifted: opaque enough to read over the tiles under it, ringed in the accent.
                        q = Quad::new(b[0], b[1], b[2], b[3], t.card_hover).radius(12.0).border(1.5, t.accent);
                    } else if on {
                        q = q.border(1.0, with_alpha(t.text, 0.24));
                    }
                    ui.quad(q);
                    let ink = if on { t.text } else { t.muted };
                    let cy = b[1] + OPT_TILE_H / 2.0;
                    ui.glyph(g, 14.0, ui.at(b, 12.0, 16.0) + 8.0, cy, ink);
                    let lw = tw - 64.0;
                    ui.label(tr(lang, key), 12.0, if on { 600 } else { 450 }, ui.at(b, 36.0, lw), lw, cy, Align::Start, ink);
                    // The grip says the tile moves (GripperBarHorizontal), brighter under the pointer.
                    let grip = if ui.hovered(b) || lifted == Some(n) { with_alpha(t.text, 0.7) } else { with_alpha(t.text, 0.3) };
                    ui.glyph('\u{E76F}', 12.0, ui.at(b, tw - 24.0, 14.0) + 7.0, cy, grip);
                    if ui.clicked(b) && !moved {
                        s.sysmenu_hidden.retain(|h| h != id);
                        if on {
                            s.sysmenu_hidden.push(id.into());
                        }
                        p.changed = true;
                    }
                }
            }
            Custom::Launcher => self.launcher_block(ui, r, s, c, p),
            Custom::Screens => {
                if !s.bars_per_screen || self.screens < 2 {
                    return;
                }
                let mut items = vec![(screens_text(lang, 2).to_string(), None, self.target == 0)];
                items.extend((1..=self.screens).map(|n| (format!("{} {n}", screens_text(lang, 3)), None, self.target == n)));
                if let Some(i) = pills(ui, [r[0], r[1], r[2], PILL_H], &items, false) {
                    p.cmds.push(Do::Target(i));
                }
            }
            Custom::Diagnostics => {
                let rows = crate::diag::summary(s, lang);
                let lw = 130.0f32.min(r[2] * 0.3);
                for (n, (label, value)) in rows.iter().enumerate() {
                    let cy = r[1] + n as f32 * 22.0 + 11.0;
                    ui.label(label, 12.0, 500, ui.at(r, 0.0, lw), lw, cy, Align::Start, t.muted);
                    let vw = r[2] - lw - 12.0;
                    ui.label(value, 12.0, 500, ui.at(r, lw + 12.0, vw), vw, cy, Align::Start, t.text);
                }
                let y = r[1] + rows.len() as f32 * 22.0 + 10.0;
                if pills(ui, [r[0], y, r[2], PILL_H], &[(native(lang, Text::DiagExport).to_string(), None, true)], true).is_some() {
                    p.acts.push(Act::DiagExport(self.hwnd, lang.code()));
                }
            }
            Custom::Recipes => {
                let apply = tr(lang, "recipes.apply").to_string();
                let aw = pill_w(ui, &apply, false);
                for (n, rc) in RECIPES.iter().enumerate() {
                    let y = r[1] + n as f32 * 62.0;
                    let box_ = [r[0], y, r[2], 56.0];
                    // Concentric inside the card (16 - 16 → the 8 px floor).
                    ui.quad(Quad::new(box_[0], box_[1], box_[2], box_[3], t.card_hover).radius(8.0));
                    let tw = r[2] - aw - 36.0;
                    let x = ui.at(box_, 12.0, tw);
                    ui.label(&rc.name(lang), 13.0, 600, x, tw, y + 19.0, Align::Start, t.text);
                    ui.label(&rc.desc(lang), 11.5, 400, x, tw, y + 38.0, Align::Start, t.muted);
                    let b = [ui.at(box_, r[2] - 12.0 - aw, aw), y + 14.0, aw, PILL_H];
                    if pills(ui, b, &[(apply.clone(), None, self.confirm == Some(n))], false).is_some() {
                        self.confirm = Some(n);
                    }
                }
                if let Some(n) = self.confirm {
                    let rc = &RECIPES[n];
                    let y = r[1] + RECIPES.len() as f32 * 62.0 + 4.0;
                    let name = rc.name(lang);
                    ui.label(&ui_fill(lang, "recipes.confirmTitle", &[("name", &name)]), 13.0, 600, r[0], r[2], y + 10.0, Align::Start, t.text);
                    ui.label(tr(lang, "recipes.confirmHint"), 11.5, 400, r[0], r[2], y + 28.0, Align::Start, t.muted);
                    let items = [(apply.clone(), None, true), (tr(lang, "sysmenu.cancel").to_string(), None, false)];
                    match pills(ui, [r[0], y + 40.0, r[2], PILL_H], &items, false) {
                        Some(0) => {
                            rc.apply(s);
                            p.changed = true;
                            p.cmds.push(Do::Layout(rc.items()));
                            self.confirm = None;
                        }
                        Some(_) => self.confirm = None,
                        None => {}
                    }
                }
            }
            Custom::Weather | Custom::Prayer => {
                let prayer = k == Custom::Prayer;
                let mawaqit = prayer && s.prayer.source == "mawaqit";
                let current = if !prayer {
                    let pr = &s.providers;
                    if pr.weather_city.is_empty() { String::new() } else { format!("{} · {}, {}", pr.weather_city, format::decimal(lang, pr.weather_latitude, 2), format::decimal(lang, pr.weather_longitude, 2)) }
                } else if mawaqit {
                    s.prayer.mosque_name.clone()
                } else {
                    s.prayer.city.clone()
                };
                ui.label(&current, 12.0, 500, r[0], r[2], r[1] + 9.0, Align::Start, t.muted);
                let f = [r[0], r[1] + 22.0, r[2], FIELD_H];
                let focus = Focus::Place(k);
                let focused = self.focus == Some(focus);
                let placeholder = tr(lang, if !prayer { "weather.searchCity" } else if mawaqit { "prayer.searchMosque" } else { "prayer.searchCity" });
                ui.text_field(f, if focused { &self.place } else { "" }, placeholder, focused.then_some(&mut self.caret), 12.5);
                if ui.clicked(f) && !focused {
                    self.place.clear();
                    self.focus_on(focus, String::new(), s, p);
                }
                if !focused {
                    return;
                }
                self.zone = Some(r);
                let (found, error) = self.place_results(k, s, c);
                let mut pick = None;
                for (n, (title, sub, _)) in found.iter().take(5).enumerate() {
                    let row = [r[0], f[1] + FIELD_H + 4.0 + n as f32 * 34.0, r[2], 32.0];
                    if ui.row(row) {
                        pick = Some(n);
                    }
                    let w = r[2] / 2.0 - 12.0;
                    ui.label(title, 12.5, 500, ui.at(row, 10.0, w), w, row[1] + 16.0, Align::Start, t.text);
                    ui.label(sub, 11.5, 400, ui.at(row, r[2] / 2.0, w), w, row[1] + 16.0, Align::End, t.faint);
                }
                if error {
                    let y = f[1] + FIELD_H + 4.0 + found.len().min(5) as f32 * 34.0 + 11.0;
                    let note = if mawaqit { tr(lang, "prayer.pasteLink") } else { tr(lang, "settings.status.error") };
                    ui.label(note, 11.5, 400, r[0], r[2], y, Align::Start, t.muted);
                }
                if let Some(n) = pick {
                    match found.into_iter().nth(n).map(|x| x.2) {
                        Some(Place::City { name, lat, lon }) if prayer => {
                            s.prayer.source = "city".into();
                            s.prayer.city = name;
                            (s.prayer.latitude, s.prayer.longitude) = (lat, lon);
                        }
                        Some(Place::City { name, lat, lon }) => {
                            s.providers.weather_city = name;
                            (s.providers.weather_latitude, s.providers.weather_longitude) = (lat, lon);
                        }
                        Some(Place::Mosque { slug, name }) => {
                            s.prayer.source = "mawaqit".into();
                            s.prayer.mosque_slug = slug;
                            s.prayer.mosque_name = name;
                        }
                        None => return,
                    }
                    p.changed = true;
                    self.place.clear();
                    self.focus = None;
                    self.refocused = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_always_visible_clears_desktop_only_without_changing_fullscreen() {
        let row = table().rows.iter().find(|r| matches!(r.label, Label::Key("settings.visibility"))).unwrap();
        let Ctl::Seg { get, set, .. } = row.ctl else { panic!("visibility selector missing") };
        for hide_on_fullscreen in [false, true] {
            for auto_hide_dock in [false, true] {
                let mut s = Settings { desktop_only: true, auto_hide_dock, hide_on_fullscreen, ..Settings::default() };
                assert_ne!(get(&s), "always");
                set(&mut s, "always");
                assert_eq!(get(&s), "always");
                assert!(!s.auto_hide_dock && !s.desktop_only);
                assert_eq!(s.hide_on_fullscreen, hide_on_fullscreen);
            }
        }
    }

    #[test]
    fn old_themes_have_their_own_colour_and_start_button() {
        for &id in THEMES.iter().filter(|id| id.starts_with("old-")) {
            let (old, new) = (theme::theme(id, "#0A84FF"), theme::theme(id.trim_start_matches("old-"), "#0A84FF"));
            assert!(old.id == id && old.icon_theme && old.surface != new.surface, "{id}");
            assert!(crate::widgets::brand::capsule_png(id).and_then(crate::ui::icons::icon_mips).is_some() && crate::widgets::brand::stone_image(id).is_none(), "{id}");
        }
    }

    fn has(key: &str) -> bool {
        ui_dyn(Lang::En, key).is_some()
    }

    #[test]
    fn every_label_hint_and_choice_has_its_text() {
        let tb = table();
        for sec in &tb.secs {
            if let Label::Key(k) = sec.title {
                assert!(has(k), "section {k}");
            }
            if let Some(d) = sec.desc {
                assert!(has(d), "section description {d}");
            }
        }
        for row in &tb.rows {
            if let Label::Key(k) = row.label {
                assert!(has(k), "row {k}");
            }
            if let Some(h) = row.hint {
                assert!(has(h), "hint {h}");
            }
            match row.ctl {
                Ctl::Seg { values, name, dot, .. } => {
                    for v in values {
                        let n = name(Lang::En, v);
                        // Numbers, swatches and font names may show as they are; words must come from the dictionaries.
                        let plain = lucent_render::FONTS.contains(v) || v.chars().all(|ch| ch.is_ascii_digit()) || dot.is_some() && n.is_empty();
                        assert!(plain || (n != *v && !n.is_empty()), "choice {v} has no text ({n})");
                    }
                }
                Ctl::Actions(list) => list.iter().for_each(|(l, _)| assert!(matches!(l, Label::Raw(_)) || !matches!(l, Label::Key(k) if !has(k)), "{l:?}")),
                Ctl::Info(_, Some((Label::Key(k), _))) => assert!(has(k), "{k}"),
                Ctl::Secret(name) => assert!(lucent_core::storage::secrets::KNOWN_SECRETS.contains(&name), "{name}"),
                _ => {}
            }
        }
        // Raw text is the same in every language: names only (French settings showed up in all of them).
        let names: Vec<&str> = AI_ACCOUNTS.iter().map(|a| a.0).chain(OTHER_ACCOUNTS.iter().map(|a| a.0)).chain([LAUNCHER, "Lucent Obsidian", "Wi-Fi", "Bluetooth"]).collect();
        for l in tb.secs.iter().map(|s| s.title).chain(tb.rows.iter().map(|r| r.label)) {
            if let Label::Raw(text) = l {
                assert!(names.contains(&text), "« {text} » is not translated");
            }
        }
        for k in ["common.test", "common.save", "settings.secret.stored", "settings.secret.paste", "settings.title", "settings.search", "settings.noMatch", "modules.filter", "recipes.apply", "recipes.confirmTitle", "recipes.confirmHint", "sysmenu.cancel", "prayer.pasteLink", "prayer.searchMosque", "prayer.searchCity", "weather.searchCity"] {
            assert!(has(k), "{k}");
        }
        for (g, _) in NAV {
            assert!(has(g), "{g}");
        }
        for r in &RECIPES {
            assert!(has(&format!("recipes.{}.name", r.id)) && has(&format!("recipes.{}.desc", r.id)), "recipe {}", r.id);
        }
    }

    #[test]
    fn every_tab_has_rows_and_every_secret_is_reachable() {
        let tb = table();
        for (_, items) in NAV {
            for tab in items.iter() {
                assert!(tb.rows.iter().any(|r| r.tab == *tab), "{tab:?} is empty");
            }
        }
        for name in lucent_core::storage::secrets::KNOWN_SECRETS {
            assert!(tb.rows.iter().any(|r| matches!(r.ctl, Ctl::Secret(n) if n == *name)), "{name} has no field");
        }
        for r in &tb.rows {
            assert_eq!(tb.secs[r.sec].tab, r.tab, "a section spans two tabs");
        }
    }

    #[test]
    fn glass_styles_round_trip() {
        let mut s = Settings::default();
        for id in STYLE_IDS {
            apply_style(&mut s, id);
            assert_eq!(style_of(&s), Some(id));
        }
        s.glass_frost_level = 0.42;
        assert_eq!(style_of(&s), None);
    }

    #[test]
    fn styles_and_materials_never_disagree() {
        let mut s = Settings::default();
        // A style is its glass and its optics: « Smoked » is the matte glass, the others liquid glass.
        apply_style(&mut s, "smoked");
        assert_eq!((s.theme.as_str(), style_of(&s), material_of(&s)), ("matte-glass", Some("smoked"), "glass"));
        apply_style(&mut s, "lagoon");
        assert_eq!((s.theme.as_str(), style_of(&s)), ("liquid-glass", Some("lagoon")));
        // Moving a slider makes it « Custom » (no preset lit), still glass.
        s.glass_refraction = 1.9;
        assert_eq!((style_of(&s), material_of(&s)), (None, "glass"));
        // Every other material is opaque, and none shows a style.
        for (m, theme) in [("solid", "obsidian"), ("black", "black"), ("outline", "transparent")] {
            set_material(&mut s, m);
            assert_eq!((material_of(&s), s.theme.as_str()), (m, theme));
            assert!(!glass_theme(&s) && style_of(&s).is_none(), "{m}");
        }
        // Back to glass: the optics were kept.
        set_material(&mut s, "glass");
        assert_eq!((s.theme.as_str(), s.glass_refraction), ("liquid-glass", 1.9));
        // The solid grid holds only solid colours, the 2.x ones included.
        assert!(THEMES.iter().all(|id| material_of(&Settings { theme: (*id).into(), ..Settings::default() }) == "solid"));
        assert!(THEMES.iter().all(|id| !glass_theme(&Settings { theme: (*id).into(), ..Settings::default() })));
    }

    #[test]
    fn every_motion_closes_into_the_dock_and_opens_whole() {
        let (win, slot) = ([10.0, 10.0, 100.0, 50.0], [55.0, 80.0, 8.0, 7.0]);
        for id in MOTIONS {
            let (open, a) = motion_frame(id, 0.0, win, slot);
            assert_eq!(a, 1.0, "{id}");
            let top = open.iter().map(|r| r[1]).fold(f32::MAX, f32::min);
            let bottom = open.iter().map(|r| r[1] + r[3]).fold(0.0, f32::max);
            assert!((top - 10.0).abs() < 0.01 && (bottom - 60.0).abs() < 0.01, "{id} starts as the window");
            assert_eq!(motion_frame(id, 1.0, win, slot).1, 0.0, "{id} ends hidden");
        }
        let (gone, _) = motion_frame("genie", 1.0, win, slot);
        assert!(gone.iter().all(|r| (r[0] - 55.0).abs() < 0.01 && r[2] <= 8.01), "the genie ends in its icon");
    }

    #[test]
    fn theme_tiles_fill_the_row() {
        assert_eq!(theme_grid(13, 480.0), (3, (480.0 - 20.0) / 3.0, 5.0 * THEME_TILE_H + 4.0 * THEME_GAP));
        let (cols, w, _) = theme_grid(9, 100.0);
        assert_eq!((cols, w), (1, 100.0));
    }

    #[test]
    fn pills_wrap_onto_new_lines() {
        let (pos, lines) = wrap(&[40.0, 40.0, 40.0], 100.0);
        assert_eq!(lines, 2);
        assert_eq!(pos, vec![(0.0, 0), (46.0, 0), (0.0, 1)]);
        // A pill wider than the line still gets one of its own.
        assert_eq!(wrap(&[150.0, 20.0], 100.0).1, 2);
        assert_eq!(wrap(&[], 100.0).1, 1);
    }

    #[test]
    fn changelog_takes_one_version_section() {
        let log = "# T\n\n## 3.0.2\n- b\n- c\n\n## 3.0.1\n- a\n";
        assert_eq!(changelog(log, "3.0.2"), ["b", "c"]);
        assert_eq!(changelog(log, "3.0.1"), ["a"]);
        assert!(changelog(log, "9.9.9").is_empty());
        assert!(!changelog(CHANGELOG, crate::update::VERSION).is_empty(), "CHANGELOG.md has no section for this version");
    }

    #[test]
    fn search_finds_settings_in_both_languages() {
        let first = |lang, q| search(lang, q).first().map(|&i| table().rows[i].label).map(|l| l.text(Lang::En));
        assert_eq!(first(Lang::Fr, "plein écran").as_deref(), Some(tr(Lang::En, "settings.hideFullscreen")));
        assert_eq!(first(Lang::Fr, "fullscreen").as_deref(), Some(tr(Lang::En, "settings.hideFullscreen")));
        assert!(search(Lang::En, "deepseek").iter().any(|&i| matches!(table().rows[i].ctl, Ctl::Secret("deepseek_api_key"))));
        assert!(search(Lang::En, "zzzzqqq").is_empty());
    }

    #[test]
    fn glass_size_presets_and_dial_share_the_dock_height() {
        let rows = &table().rows;
        let preset_row = rows.iter().position(|row| row.tab == Tab::Appearance && matches!(row.label, Label::Key("settings.size"))).unwrap();
        let Ctl::Seg { values, get: selected, set: select, .. } = rows[preset_row].ctl else { panic!("expected size presets") };
        let Ctl::Slider { get: height, set: drag, min, max, step, .. } = rows[preset_row + 1].ctl else { panic!("expected size dial below presets") };
        assert_eq!((min, max, step), (30.0, 96.0, 1.0));

        let mut settings = Settings { size: "61/12".into(), ..Settings::default() };
        assert_eq!(height(&settings), 61.0);
        for (&preset, px) in values.iter().zip([34.0, 40.0, 48.0, 58.0]) {
            select(&mut settings, preset);
            assert_eq!(height(&settings), px);
            assert_eq!(selected(&settings), preset);
            assert_eq!(settings.dock_extra_height(), 12.0);

            drag(&mut settings, px + step);
            assert_eq!(height(&settings), px + step);
            assert!(!values.contains(&selected(&settings).as_str()));
            drag(&mut settings, px);
            assert_eq!(selected(&settings), preset);
            assert_eq!(settings.dock_extra_height(), 12.0);
        }
    }

    #[test]
    fn recipes_use_known_widgets_and_sizes() {
        for r in &RECIPES {
            let items = r.items();
            // A desktop has no battery: that tile never makes it out of the recipe.
            let layout: Vec<(&str, &str)> = r.layout.iter().copied().filter(|(w, _)| *w != "battery" || lucent_core::win32::power::has_battery()).collect();
            assert_eq!(items.len(), layout.len());
            for (it, (w, span)) in items.iter().zip(layout) {
                let d = picker::CATALOG.iter().find(|d| d.id == w).unwrap_or_else(|| panic!("{w}"));
                assert!(d.sizes.contains(&span), "{w} {span}");
                assert!(it.instance.starts_with(w));
            }
            let mut s = Settings::default();
            r.apply(&mut s);
            assert_eq!(s.theme, r.theme);
        }
    }

    #[test]
    fn number_fields_ignore_what_is_not_a_number() {
        let tb = table();
        let poll = tb.rows.iter().find(|r| matches!(r.label, Label::Key("settings.pollMinutes"))).expect("poll row");
        let Ctl::Text(f) = poll.ctl else { panic!("poll is a field") };
        let mut s = Settings::default();
        (f.set)(&mut s, "abc");
        assert_eq!(s.providers.poll_minutes, Settings::default().providers.poll_minutes);
        (f.set)(&mut s, "500");
        assert_eq!(s.providers.poll_minutes, 120);
        (f.set)(&mut s, " 7 ");
        assert_eq!((f.get)(&s), "7");
    }

    #[test]
    fn slider_ends_survive_the_load_clamps() {
        // A radius slider down to 0 showed « 7 px » that the next load clamped back to 8.
        for row in &table().rows {
            let Ctl::Slider { get, set, min, max, .. } = row.ctl else { continue };
            for v in [min, max] {
                let mut s = Settings::default();
                set(&mut s, v);
                let (back, _) = Settings::parse(&serde_json::to_string(&s).unwrap());
                assert_eq!(get(&back), v, "{:?}", row.label.text(Lang::En));
            }
        }
    }
}

#[cfg(test)]
mod accent_spectrum {
    use super::*;

    #[test]
    fn hues_round_trip_through_the_hex_accent() {
        assert_eq!(hue_hex(0.0), "#FF2626");
        let mut s = Settings::default();
        for h in [0.0, 37.0, 120.0, 200.0, 285.0, 359.0] {
            s.accent = hue_hex(h);
            assert!((accent_hue(&s) - h).abs() <= 1.0, "{h} -> {} -> {}", s.accent, accent_hue(&s));
        }
    }
}

/// A slider drawn as a dial (the Tauri Settings' radius / refraction cards): a 270° arc open at the bottom, filled in
/// the accent with a soft glow, a white knob, the value in its centre and − / + under it. Drag along the arc, wheel,
/// arrows or the buttons. Returns the new value (snapped to `step`).
#[allow(clippy::too_many_arguments)]
fn dial(ui: &mut Ui, n: u64, r: [f32; 4], v: f64, min: f64, max: f64, step: f64, value: &str, accent: [f32; 4]) -> Option<f64> {
    use std::f32::consts::PI;
    let t = ui.t().clone();
    let (cx, cy, rad, w) = (r[0] + r[2] / 2.0, r[1] + 66.0, 52.0, 9.0);
    let (a0, sweep) = (0.75 * PI, 1.5 * PI);
    let frac = ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
    let id = ui.id(n);
    let hit = [cx - rad - 16.0, cy - rad - 16.0, 2.0 * rad + 32.0, 2.0 * rad + 32.0];
    if ui.enabled && ui.input.press.is_some_and(|(x, y, _)| inside(hit, (x, y))) {
        ui.input.active = Some(id);
    }
    let mut f = None;
    if ui.input.active == Some(id) {
        let (x, y) = ui.input.cursor;
        // Angle from the arc's start, clockwise on screen; the dead zone at the bottom snaps to the nearer end.
        let mut a = (y - cy).atan2(x - cx) - a0;
        a = a.rem_euclid(2.0 * PI);
        f = Some(if a <= sweep { a / sweep } else if a < sweep + (2.0 * PI - sweep) / 2.0 { 1.0 } else { 0.0 });
    }
    let unit = (step / (max - min)) as f32;
    let wheel = ui.wheel(hit);
    if wheel != 0.0 && f.is_none() {
        f = Some(frac + wheel.signum() * unit);
    }
    if ui.kb_stop(hit) && ui.input.kb_step != 0.0 && f.is_none() {
        f = Some(frac + ui.input.kb_step * unit);
    }
    // − / + under the dial.
    let by = r[1] + r[3] - 16.0;
    for (k, label) in [(-1.0f32, "−"), (1.0, "+")] {
        let b = [cx + k * 17.0 - 13.0, by - 13.0, 26.0, 26.0];
        ui.quad(Quad::new(b[0], b[1], 26.0, 26.0, if ui.hovered(b) { t.card_hover } else { t.track }).radius(13.0));
        ui.label_ltr(label, 15.0, 600, b[0], 26.0, by, Align::Center, t.text);
        if ui.clicked(b) {
            f = Some(frac + k * unit);
        }
    }
    let shown = f.map_or(frac, |f| f.clamp(0.0, 1.0));
    // The arc as overlapping round dots (no arc primitive): track, the fill, the knob.
    let dot = |ui: &mut Ui, at: f32, d: f32, c: [f32; 4], soft: f32| {
        let a = a0 + at * sweep;
        let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
        let q = Quad::new(x - d / 2.0, y - d / 2.0, d, d, c).radius(d / 2.0);
        ui.quad(if soft > 0.0 { q.soft(soft) } else { q });
    };
    let steps = 120;
    for k in 0..=steps {
        dot(ui, k as f32 / steps as f32, w, t.track, 0.0);
    }
    let lit = (shown * steps as f32).round() as i32;
    for k in 0..=lit {
        dot(ui, k as f32 / steps as f32, w, accent, 0.0);
    }
    dot(ui, shown, w + 7.0, [0.0, 0.0, 0.0, 0.3], 3.0);
    dot(ui, shown, w + 5.0, [1.0; 4], 0.0);
    ui.label_ltr(value, 24.0, 700, cx - rad, 2.0 * rad, cy, Align::Center, t.text);
    let nv = f.map(|f| ((min + f.clamp(0.0, 1.0) as f64 * (max - min)) / step).round() * step)?.clamp(min, max);
    ((nv - v).abs() > 1e-9).then_some(nv)
}
