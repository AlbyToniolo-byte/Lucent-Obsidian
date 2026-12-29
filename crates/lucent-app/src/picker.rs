//! WidgetPickerModal: the catalog of all 55 widgets in a glass Panel of its own, opened from the dock's context menu
//! (« Add Widgets… »), laid out as WinGlass's one pane. Category chips, a live search (Escape clears it, a second Escape closes), one card per widget
//! (localized name and description, category badge, « n in dock », size chips, Add / Remove) and, behind the
//! last chip, the dock's widgets in order with move and remove controls. Every change is saved to `kv.layout` (the
//! Tauri app's format) and the docks reload at once (main.rs `apply_layout`). The search is the WebView's smart one
//! (`lucent_core::search`: synonyms, typos, any order), and each card shows the real tile live, drawn from the dock's
//! data at the dock's size, input off.

use std::collections::HashMap;
use std::time::Instant;

use lucent_core::i18n::{Lang, ui as tr, ui_dyn, ui_fill};
use lucent_render::{Gpu, Quad, Rgba};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;

use crate::panel::{Frame, Panel, Style};
use crate::ui::paint::Align;
use crate::widgets::caret::Caret;
use crate::ui::theme::with_alpha;
use crate::widgets::ui::{KeyIn, RED, Ui, glyph, inside};
use crate::widgets::{Data, DockWidget, Item, Need, Span, span_width, tile_height};

const W: f32 = 860.0;
const H: f32 = 640.0;
const RADIUS: f32 = 26.0;
/// Padding of the modal (WinGlass's px-5).
const EDGE: f32 = 20.0;
const CARD_R: f32 = 20.0;
/// A card without its preview band (padding, name, one line of description, the size row).
const CARD_BASE: f32 = 100.0;
const GAP: f32 = 12.0;

/// One registry entry (WidgetRegistry.ts `BASE_WIDGETS`): English name / description are the fallbacks of
/// `widget.<id>.name` / `.desc`.
pub struct Def {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub category: &'static str,
    pub sizes: &'static [&'static str],
    pub keywords: &'static str,
}

pub const CATEGORIES: [&str; 9] = ["Apps", "AI", "Media", "Productivity", "Revenue", "Social", "Developer", "System", "Utilities"];

/// Generated from src/widgets/WidgetRegistry.ts (the parity test below re-reads it).
pub const CATALOG: &[Def] = &[
    Def { id: "apps", name: "Pinned & Running Apps", desc: "Taskbar pins and open windows with focus dots", category: "Apps", sizes: &["auto"], keywords: "taskbar windows launcher pinned" },
    Def { id: "ai-chat", name: "AI Chat", desc: "Talk to Claude, ChatGPT, Gemini, DeepSeek or Antigravity and switch AI mid-conversation", category: "AI", sizes: &["1x1", "2x1"], keywords: "chat conversation assistant ask question claude chatgpt gemini antigravity discuter ia" },
    Def { id: "claude", name: "Claude", desc: "Session, weekly and Opus usage limits", category: "AI", sizes: &["1x1", "2x1", "3x1"], keywords: "anthropic limits usage opus" },
    Def { id: "chatgpt", name: "ChatGPT", desc: "5-hour and weekly Codex/ChatGPT limits", category: "AI", sizes: &["1x1", "2x1", "3x1"], keywords: "openai codex gpt usage" },
    Def { id: "gemini", name: "Gemini", desc: "Pro and Flash quota with reset timers", category: "AI", sizes: &["1x1", "2x1", "3x1"], keywords: "google quota flash pro" },
    Def { id: "antigravity", name: "Antigravity", desc: "Gemini and Claude/GPT 5-hour and weekly quota from the agy CLI", category: "AI", sizes: &["1x1", "2x1", "3x1"], keywords: "google agy agent ide quota" },
    Def { id: "grok", name: "Grok", desc: "xAI prepaid credits against your budget", category: "AI", sizes: &["1x1", "2x1", "3x1"], keywords: "xai credits" },
    Def { id: "deepseek", name: "DeepSeek", desc: "API balance against your budget", category: "AI", sizes: &["1x1", "2x1", "3x1"], keywords: "balance credits" },
    Def { id: "glm", name: "GLM", desc: "Z.ai coding plan 5-hour & MCP quota", category: "AI", sizes: &["1x1", "2x1", "3x1"], keywords: "zhipu z.ai quota" },
    Def { id: "media-frame", name: "Image Frame", desc: "Your GIF, WebP or picture in a glass frame, like an AIO cooler screen", category: "Media", sizes: &["auto"], keywords: "gif image photo webp aio cadre picture loop" },
    Def { id: "media", name: "Now Playing", desc: "Album art and playback controls for any app", category: "Media", sizes: &["1x1", "2x1", "3x1"], keywords: "music spotify smtc player" },
    Def { id: "screen-time", name: "Screen Time", desc: "Foreground time today with hourly bars", category: "Productivity", sizes: &["1x1", "2x1", "3x1"], keywords: "usage focus apps domains" },
    Def { id: "calendar", name: "Calendar", desc: "Next event and live countdown from ICS feeds", category: "Productivity", sizes: &["1x1", "2x1", "3x1"], keywords: "agenda ics meetings google outlook" },
    Def { id: "pomodoro", name: "Pomodoro", desc: "25-minute focus rounds with breaks", category: "Productivity", sizes: &["1x1", "2x1"], keywords: "focus timer" },
    Def { id: "todos", name: "Todos", desc: "Checkable tasks saved locally", category: "Productivity", sizes: &["1x1", "2x1", "3x1"], keywords: "tasks checklist" },
    Def { id: "day-timeline", name: "Day Timeline", desc: "Today's events on a line, with a marker for now", category: "Productivity", sizes: &["2x1", "3x1"], keywords: "agenda schedule today journée fil planning" },
    Def { id: "notifications", name: "Notifications", desc: "Windows' notification center: read, open or clear what apps sent you", category: "Productivity", sizes: &["1x1", "2x1"], keywords: "notification center centre action alerts messages cloche bell toast" },
    Def { id: "clipboard", name: "Clipboard", desc: "Recent texts and images; click one to paste it again", category: "Productivity", sizes: &["1x1", "2x1"], keywords: "copy paste history presse-papiers copier coller historique" },
    Def { id: "notes", name: "Quick Notes", desc: "Popover scratchpad saved as you type", category: "Productivity", sizes: &["1x1", "2x1"], keywords: "scratchpad memo" },
    Def { id: "stripe", name: "Stripe", desc: "30-day revenue, goal ring and sparkline", category: "Revenue", sizes: &["1x1", "2x1", "3x1"], keywords: "payments mrr sales" },
    Def { id: "polar", name: "Polar", desc: "30-day revenue from Polar metrics", category: "Revenue", sizes: &["1x1", "2x1", "3x1"], keywords: "payments sales" },
    Def { id: "dodo", name: "Dodo Payments", desc: "30-day succeeded payments", category: "Revenue", sizes: &["1x1", "2x1", "3x1"], keywords: "payments sales" },
    Def { id: "datafast", name: "DataFast", desc: "Attributed revenue from analytics", category: "Revenue", sizes: &["1x1", "2x1", "3x1"], keywords: "analytics revenue" },
    Def { id: "gmail", name: "Gmail", desc: "Unread count and today's new mail", category: "Social", sizes: &["1x1", "2x1"], keywords: "email inbox" },
    Def { id: "x", name: "X", desc: "Live follower counter", category: "Social", sizes: &["1x1", "2x1"], keywords: "twitter followers" },
    Def { id: "youtube", name: "YouTube", desc: "Live subscriber counter", category: "Social", sizes: &["1x1", "2x1"], keywords: "subscribers channel" },
    Def { id: "instagram", name: "Instagram", desc: "Live follower counter", category: "Social", sizes: &["1x1", "2x1"], keywords: "followers ig" },
    Def { id: "tiktok", name: "TikTok", desc: "Live follower counter", category: "Social", sizes: &["1x1", "2x1"], keywords: "followers tiktok" },
    Def { id: "steam", name: "Steam Friends", desc: "Friends online and the games they play", category: "Social", sizes: &["1x1", "2x1", "3x1"], keywords: "friends games online amici amis giochi" },
    Def { id: "github", name: "GitHub", desc: "52-week contribution heatmap + notifications", category: "Developer", sizes: &["1x1", "2x1", "3x1"], keywords: "contributions commits notifications" },
    Def { id: "leetcode", name: "LeetCode", desc: "Problems solved and daily streak", category: "Developer", sizes: &["1x1", "2x1"], keywords: "algorithms streak" },
    Def { id: "api-counter", name: "API Counter", desc: "Any JSON endpoint metric", category: "Developer", sizes: &["1x1", "2x1"], keywords: "webhook metric json" },
    Def { id: "quick-toggles", name: "Quick Toggles", desc: "Wi-Fi, Bluetooth, Hotspot and Focus", category: "System", sizes: &["2x1", "3x1"], keywords: "wifi bluetooth hotspot dnd radio" },
    Def { id: "wifi", name: "Wi-Fi", desc: "The network in use, its signal, and the network list", category: "System", sizes: &["1x1", "2x1"], keywords: "wifi wi-fi wlan réseau network internet signal" },
    Def { id: "cpu", name: "CPU", desc: "Processor load sparkline", category: "System", sizes: &["1x1", "2x1", "3x1"], keywords: "processor load" },
    Def { id: "ram", name: "Memory", desc: "RAM in use", category: "System", sizes: &["1x1", "2x1", "3x1"], keywords: "ram memory" },
    Def { id: "mic", name: "Microphone", desc: "Mute switch, live level and which app is listening", category: "System", sizes: &["1x1", "2x1"], keywords: "microphone micro mute sourdine couper call appel" },
    Def { id: "top-cpu", name: "Top CPU", desc: "The apps using the most processor right now", category: "System", sizes: &["2x1", "3x1"], keywords: "processes processus task manager gestionnaire" },
    Def { id: "top-ram", name: "Top RAM", desc: "The apps using the most memory right now", category: "System", sizes: &["2x1", "3x1"], keywords: "processes processus memory mémoire" },
    Def { id: "gpu", name: "GPU", desc: "Graphics load and video memory", category: "System", sizes: &["1x1", "2x1", "3x1"], keywords: "graphics vram video carte graphique" },
    Def { id: "cpu-temp", name: "CPU Temp", desc: "Needs LibreHardwareMonitor open on most PCs", category: "System", sizes: &["1x1", "2x1", "3x1"], keywords: "temperature thermal" },
    Def { id: "network", name: "Network", desc: "Upload and download throughput", category: "System", sizes: &["1x1", "2x1", "3x1"], keywords: "bandwidth speed internet" },
    Def { id: "device-battery", name: "Device batteries", desc: "Mouse, keyboard, headset and controller charge", category: "System", sizes: &["1x1", "2x1", "3x1"], keywords: "battery mouse keyboard headset controller bluetooth logitech souris clavier casque manette" },
    Def { id: "tapo-strip", name: "Tapo LED Strip", desc: "Power, colour and brightness of a Tapo L900 strip", category: "System", sizes: &["1x1", "2x1"], keywords: "tapo led strip ruban light luce l900 rgb" },
    Def { id: "battery", name: "Battery", desc: "Charge level and charging state", category: "System", sizes: &["1x1", "2x1"], keywords: "power charge" },
    Def { id: "storage", name: "Free Storage", desc: "Free space on the system drive", category: "System", sizes: &["1x1", "2x1"], keywords: "disk space drive" },
    Def { id: "hidden-tray", name: "Hidden Icons", desc: "The ^ chevron: background tray apps (Riot, Discord, AMD…) in a popup", category: "System", sizes: &["auto"], keywords: "tray notification area systray background icônes cachées zone de notification riot discord" },
    Def { id: "usb", name: "USB Eject", desc: "Removable and external drives with one-click safe removal", category: "System", sizes: &["auto"], keywords: "usb eject éjecter clé drive safely remove retirer" },
    Def { id: "brightness", name: "Brightness", desc: "Screen brightness: laptop panel and DDC/CI monitors", category: "System", sizes: &["1x1", "2x1"], keywords: "luminosité écran display monitor ddc backlight" },
    Def { id: "volume", name: "Volume", desc: "System volume, mute and output device", category: "System", sizes: &["1x1", "2x1"], keywords: "sound audio speaker mute son haut-parleur sourdine" },
    Def { id: "keyboard", name: "Keyboard Layout", desc: "Active input language (ENG / FRA)", category: "System", sizes: &["1x1"], keywords: "language input ime" },
    Def { id: "clock", name: "Clock", desc: "Local time and date", category: "Utilities", sizes: &["1x1", "2x1"], keywords: "time date" },
    Def { id: "search", name: "Search", desc: "Search and launch installed apps, or open a URL", category: "Utilities", sizes: &["1x1", "2x1", "3x1"], keywords: "launcher start find" },
    Def { id: "world-clocks", name: "World Clocks", desc: "NYC, LDN, TYO analog + digital", category: "Utilities", sizes: &["1x1", "2x1", "3x1"], keywords: "time zones clocks" },
    Def { id: "weather", name: "Weather", desc: "Conditions, hourly and 7-day forecast (Open-Meteo)", category: "Utilities", sizes: &["1x1", "2x1", "3x1"], keywords: "forecast temperature météo prévisions" },
    Def { id: "prayer", name: "Prayer Times", desc: "Next prayer, countdown and adhan alerts (Mawaqit or city)", category: "Utilities", sizes: &["1x1", "2x1", "3x1"], keywords: "prière salat adhan mawaqit mosquée mosque islam aladhan" },
    Def { id: "games", name: "Gaming Hub", desc: "Every game on this PC (Steam, Epic, Riot, Battle.net…), one click to play, and game mode", category: "Apps", sizes: &["1x1", "2x1"], keywords: "games jeux gaming hub steam epic riot valorant manette mode jeu" },
    Def { id: "launcher", name: "Games", desc: "Opens your games page in one click", category: "Apps", sizes: &["1x1", "2x1"], keywords: "jeux games launcher lanceur gaming" },
    Def { id: "recent", name: "Recently Opened", desc: "Your latest files and folders, one click to reopen", category: "Utilities", sizes: &["1x1", "2x1"], keywords: "recent files fichiers récents documents" },
    Def { id: "sun", name: "Sunrise & Sunset", desc: "From your weather location, computed on this PC", category: "Utilities", sizes: &["1x1", "2x1", "3x1"], keywords: "sun soleil lever coucher daylight jour" },
    Def { id: "folders", name: "Quick Folders", desc: "Downloads, Screenshots, Recent, Recycle Bin", category: "Utilities", sizes: &["1x1", "2x1", "3x1"], keywords: "explorer files downloads" },
    Def { id: "stopwatch", name: "Stopwatch", desc: "Start, pause and reset", category: "Utilities", sizes: &["1x1", "2x1"], keywords: "timer lap" },
    Def { id: "desktops", name: "Virtual Desktops", desc: "Task View desktops: click a dot to switch, wheel to move, add one", category: "System", sizes: &["1x1", "2x1", "3x1"], keywords: "bureaux virtuels task view workspaces espaces desktop" },
    Def { id: "folder", name: "App Folder", desc: "Group apps in one tile, with your own picture or GIF", category: "Productivity", sizes: &["auto"], keywords: "dossier folder apps group gif image" },
    Def { id: "links", name: "Lucent links", desc: "The Lucent GitHub page, one click away", category: "Utilities", sizes: &["1x1", "2x1"], keywords: "github website site lien links lucent support community communauté" },
    Def { id: "desk-widgets", name: "Desktop widgets", desc: "Large weather, calendar, clock and photo cards on your desktop, under every app", category: "Utilities", sizes: &["1x1", "2x1"], keywords: "desktop bureau widgets cartes cards météo calendrier photo" },
    Def { id: "shelf", name: "File Shelf", desc: "Drop files on it to keep them at hand, copy them out to paste anywhere", category: "Productivity", sizes: &["1x1", "2x1"], keywords: "étagère drop glisser files fichiers yoink dropover" },
];

pub fn def(id: &str) -> Option<&'static Def> {
    CATALOG.iter().find(|d| d.id == id)
}

/// A widget's display name by id (« Météo »); "Widget" for an id the catalog does not know.
pub fn widget_name(lang: Lang, id: &str) -> &'static str {
    def(id).map_or("Widget", |d| name(lang, d))
}

pub fn name(lang: Lang, d: &Def) -> &'static str {
    ui_dyn(lang, &format!("widget.{}.name", d.id)).unwrap_or(d.name)
}

fn desc(lang: Lang, d: &Def) -> &'static str {
    ui_dyn(lang, &format!("widget.{}.desc", d.id)).unwrap_or(d.desc)
}

fn category(lang: Lang, c: &str) -> &'static str {
    ui_dyn(lang, &format!("category.{c}")).unwrap_or("")
}

/// `searchWidgets`: in the category, not turned off in Settings, matching the localized or English name /
/// description / category or the keywords (`smartFilter`: best first).
pub fn search(query: &str, cat: Option<&str>, lang: Lang, disabled: &[String]) -> Vec<&'static Def> {
    let in_cat: Vec<&'static Def> = CATALOG.iter().filter(|d| cat.is_none_or(|c| d.category == c) && !disabled.iter().any(|x| x == d.id)).collect();
    if query.trim().is_empty() {
        return in_cat;
    }
    lucent_core::search::filter(in_cat, query, |d| {
        [name(lang, d), desc(lang, d), category(lang, d.category), d.name, d.desc, d.category, d.keywords].iter().map(|s| s.to_string()).collect()
    })
}

/// The span a card previews: the one chosen if it fits `room` (CSS px of tile), else the largest that does.
fn preview_span(d: &Def, chosen: &str, room: f32, size: &crate::ui::theme::Size) -> Span {
    let fits = |s: &str| span_of(s) == Span::Auto || span_width(size, span_of(s)) <= room;
    span_of(if fits(chosen) { chosen } else { d.sizes.iter().rev().find(|s| fits(s)).copied().unwrap_or(d.sizes[0]) })
}

/// The registry's `defaultSize` (the dock's `KNOWN`).
pub fn default_span(d: &Def) -> &'static str {
    crate::widgets::KNOWN.iter().find(|(id, _)| *id == d.id).map_or(d.sizes[0], |(_, s)| s)
}

pub fn span_of(s: &str) -> Span {
    match s {
        "1x1" => Span::One,
        "2x1" => Span::Two,
        "3x1" => Span::Three,
        _ => Span::Auto,
    }
}

pub struct Picker {
    pub panel: Panel,
    query: String,
    caret: Caret,
    cat: Option<&'static str>,
    /// The stored layout, modules turned off in Settings included (`kv.layout` keeps them).
    items: Vec<Item>,
    /// Size chosen on a card before Add.
    spans: HashMap<&'static str, &'static str>,
    seq: u32,
    /// The title: a press there drags the modal.
    grip: [f32; 4],
    /// One widget per card shown so far, for its live preview.
    previews: HashMap<&'static str, Box<dyn DockWidget>>,
    /// The cards in view at the last frame: their previews' feeds run while the picker is open.
    seen: Vec<&'static str>,
    /// A preview's next change (a clock's minute): draw again then.
    pub wake: Option<Instant>,
    /// The pane lists the dock's widgets in order instead of the catalog.
    dock_view: bool,
}

/// What a frame of the picker asked for.
pub struct Out {
    pub frame: Frame,
    /// The new layout to save and load.
    pub layout: Option<Vec<Item>>,
    pub close: bool,
}

impl Picker {
    /// Centred on `work` (the main dock's monitor work area, physical px).
    pub fn new(event_loop: &ActiveEventLoop, gpus: &mut Vec<Gpu>, work: windows::Win32::Foundation::RECT, scale: f64, items: Vec<Item>, lang: Lang, exclude: bool) -> Result<Picker, String> {
        let (w, h) = ((W as f64 * scale) as i32, (H as f64 * scale) as i32);
        let pos = ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2);
        let mut panel = Panel::new(event_loop, gpus, pos, (W, H), RADIUS, lang, "LucentObsidianPicker", exclude)?;
        panel.show();
        // The search field takes the keyboard: the modal may be activated while it is open.
        crate::overlay::set_focusable(panel.hwnd, true);
        Ok(Picker { panel, query: String::new(), caret: Caret::default(), cat: None, items, spans: HashMap::new(), seq: 0, grip: [0.0; 4], previews: HashMap::new(), seen: Vec::new(), wake: None, dock_view: false })
    }

    /// Input for the picker's window; a press on the title drags it.
    pub fn window_event(&mut self, event: &WindowEvent, key: Option<KeyIn>) {
        if let WindowEvent::Moved(p) = event {
            self.panel.moved((p.x, p.y));
            return;
        }
        if let WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } = event {
            if inside(self.grip, self.panel.input.cursor) {
                let _ = self.panel.window.drag_window();
                return;
            }
        }
        if self.panel.window_event(event, key) {
            self.panel.redraw();
        }
    }

    fn add(&mut self, d: &Def, span: &str) {
        self.seq += 1;
        let item = Item { instance: format!("{}-{:x}{:x}", d.id, chrono::Utc::now().timestamp_millis(), self.seq), widget: d.id.into(), span: span_of(span) };
        // The app strip leads the dock (`newInstance` + `[item, ...current]`).
        if d.id == "apps" { self.items.insert(0, item) } else { self.items.push(item) }
    }

    /// The layout changed outside the picker (on the dock).
    pub fn set_items(&mut self, items: Vec<Item>) {
        self.items = items;
    }

    fn remove_last(&mut self, id: &str) {
        if let Some(i) = self.items.iter().rposition(|it| it.widget == id) {
            self.items.remove(i);
        }
    }

    /// `data` = the main dock's, for the previews.
    /// What the previews in view read: Top CPU or the microphone need not be on the dock (the Tauri picker mounted
    /// the real widgets, which polled for themselves).
    pub fn needs(&self) -> impl Iterator<Item = Need> + '_ {
        self.seen.iter().filter_map(|id| self.previews.get(id)).flat_map(|w| w.needs(false)).copied()
    }

    pub fn draw(&mut self, style: &Style, data: &Data, disabled: &[String]) -> Out {
        let lang = style.lang;
        let mut changed = false;
        let mut close = false;
        // Keys first: the cards below follow the query of this very frame.
        for k in std::mem::take(&mut self.panel.input.keys) {
            match k {
                // Escape clears the search first; a second one closes.
                KeyIn::Escape if self.query.is_empty() => close = true,
                KeyIn::Escape => self.query.clear(),
                k => {
                    self.caret.key(&mut self.query, &k);
                }
            }
        }
        let mut grip = [0.0; 4];
        // A search also finds the modules turned off in Settings: adding one turns it on again.
        let results = search(&self.query, self.cat, lang, if self.query.trim().is_empty() { disabled } else { &[] });
        let counts: HashMap<&'static str, usize> = self.items.iter().filter_map(|it| def(&it.widget)).fold(HashMap::new(), |mut m, d| {
            *m.entry(d.id).or_default() += 1;
            m
        });
        // Taken out for the closure, put back after.
        let query = std::mem::take(&mut self.query);
        let mut caret = self.caret;
        let mut cat = self.cat;
        let mut items = std::mem::take(&mut self.items);
        let mut spans = std::mem::take(&mut self.spans);
        let mut adds: Vec<(&'static Def, &'static str)> = Vec::new();
        let mut removes: Vec<&'static str> = Vec::new();
        let mut previews = std::mem::take(&mut self.previews);
        let mut seen = Vec::new();
        let dsize = style.size;
        let card_h = CARD_BASE + dsize.height;
        let mut wake: Option<f32> = None;
        let mut dock_view = self.dock_view;
        // The dark theme whatever the dock's, with the user's accent.
        let dark = crate::ui::theme::theme("obsidian", &style.settings.accent);
        let look = Style { settings: style.settings, theme: &dark, size: style.size, lang };
        let frame = self.panel.draw(&look, data, |ui, r| {
            let t = ui.t().clone();
            // WinGlass's one pane (WidgetPickerModal.tsx): a header row (title, search pill, close), a row of
            // category chips, then the catalog.
            let light_ink = t.text[0] + t.text[1] + t.text[2] > 1.5;
            let pane_fill = if light_ink { [0.11, 0.11, 0.12, 0.88] } else { [0.96, 0.96, 0.97, 0.9] };
            ui.quad(Quad::new(r[0], r[1], r[2], r[3], pane_fill).radius(RADIUS));
            let iw = r[2] - 2.0 * EDGE;
            let inner = [ui.at(r, EDGE, iw), r[1], iw, r[3]];
            let title = tr(lang, "picker.title");
            let hy = r[1] + 34.0;
            let tw = ui.measure(title, 17.0, 600).min(iw / 3.0);
            let tx = ui.at(inner, 0.0, tw);
            ui.label(title, 17.0, 600, tx, tw, hy, Align::Start, t.text);
            grip = [tx - 6.0, hy - 16.0, tw + 12.0, 32.0];
            let close_r = [ui.at(inner, iw - 32.0, 32.0), hy - 16.0, 32.0, 32.0];
            if ui.icon_button(close_r, glyph::CLOSE, 12.0, t.muted, None) {
                close = true;
            }
            // The search pill: magnifier, then the field.
            let fw = iw - tw - 12.0 - 32.0 - 12.0;
            let field = [ui.at(inner, tw + 12.0, fw), hy - 16.0, fw, 32.0];
            ui.quad(Quad::new(field[0], field[1], fw, 32.0, t.card).radius(16.0));
            ui.glyph(glyph::SEARCH, 12.0, ui.at(field, 12.0, 14.0) + 7.0, hy, t.muted);
            let placeholder = ui_fill(lang, "picker.search", &[("count", &CATALOG.len().to_string())]);
            ui.edit_line([ui.at(field, 34.0, fw - 46.0), field[1], fw - 46.0, 32.0], &query, &placeholder, Some(&mut caret), 13.0);
            // Category chips (the selected one in the ink, the others on the card), wrapping to a second row when the
            // language's names do not fit; the last chip lists the dock's own widgets in order.
            let shown: Vec<usize> = (0..items.len()).filter(|i| !disabled.contains(&items[*i].widget)).collect();
            // Categories whose widgets are all turned off in Settings › Modules are left out.
            let tabs: Vec<Option<&'static str>> = std::iter::once(None)
                .chain(CATEGORIES.iter().filter(|c| CATALOG.iter().any(|d| d.category == **c && !disabled.iter().any(|x| x == d.id))).map(|c| Some(*c)))
                .collect();
            if !tabs.contains(&cat) {
                cat = None;
            }
            let in_dock = ui_fill(lang, "picker.inDock", &[("count", &shown.len().to_string())]);
            let (mut cx0, mut cy0) = (0.0, hy + 16.0 + 12.0);
            for c in tabs.iter().map(Some).chain([None]) {
                let label = match c {
                    Some(c) => category(lang, c.unwrap_or("All")),
                    None => in_dock.as_str(),
                };
                let w = ui.measure(label, 12.0, 400) + 24.0;
                if cx0 > 0.0 && cx0 + w > iw {
                    (cx0, cy0) = (0.0, cy0 + 26.0 + 6.0);
                }
                let chip = [ui.at(inner, cx0, w), cy0, w, 26.0];
                let on = match c {
                    Some(c) => !dock_view && *c == cat,
                    None => dock_view,
                };
                let bg = if on { t.text } else if ui.hovered(chip) { t.card_hover } else { t.card };
                ui.quad(Quad::new(chip[0], chip[1], w, 26.0, bg).radius(13.0));
                ui.label(label, 12.0, 400, chip[0], w, cy0 + 13.0, Align::Center, if on { crate::ui::theme::ink_on(t.text) } else { t.text });
                if ui.clicked(chip) {
                    match c {
                        Some(c) => {
                            cat = *c;
                            dock_view = false;
                        }
                        None => dock_view = true,
                    }
                }
                cx0 += w + 6.0;
            }
            // A search always looks in the catalog.
            if !query.trim().is_empty() {
                dock_view = false;
            }
            let pw = iw;
            let pane = inner;
            let top = cy0 + 26.0 + 12.0;
            let bottom = r[1] + r[3] - EDGE;

            if dock_view {
                // One grouped list, Settings' inset card: name, move up / down, remove; hairlines between rows.
                let list = [pane[0], top, pw, bottom - top];
                let rh = 44.0;
                let mut action: Option<(usize, i32)> = None;
                ui.scroll(1, list, shown.len() as f32 * rh, |ui, scroll| {
                    if !shown.is_empty() {
                        ui.quad(Quad::new(list[0], list[1] - scroll, pw, shown.len() as f32 * rh, t.card).radius(CARD_R));
                    }
                    for (n, &i) in shown.iter().enumerate() {
                        let y = list[1] + n as f32 * rh - scroll;
                        let row = [list[0], y, pw, rh];
                        if n > 0 {
                            ui.quad(Quad::new(ui.at(row, 50.0, pw - 50.0), y, pw - 50.0, 1.0, t.track));
                        }
                        let Some(d) = def(&items[i].widget) else { continue };
                        let (tint, g) = cat_tile(Some(d.category));
                        let tile = [ui.at(row, 14.0, 24.0), y + 10.0, 24.0, 24.0];
                        ui.quad(Quad::new(tile[0], tile[1], 24.0, 24.0, tint).radius(6.0).border(1.0, [1.0, 1.0, 1.0, 0.12]));
                        ui.glyph(g, 12.0, tile[0] + 12.0, y + 22.0, [1.0; 4]);
                        let nw = pw - 50.0 - 100.0;
                        ui.label(name(lang, d), 13.0, 500, ui.at(row, 50.0, nw), nw, y + 22.0, Align::Start, t.text);
                        for (k, g, dir) in [(3.0, glyph::UP, -1), (2.0, glyph::DOWN, 1), (1.0, glyph::CLOSE, 0)] {
                            let can = match dir {
                                -1 => n > 0,
                                1 => n + 1 < shown.len(),
                                _ => true,
                            };
                            let b = [ui.at(row, pw - 30.0 * k - 6.0, 28.0), y + 8.0, 28.0, 28.0];
                            let ink = if dir == 0 { RED } else if can { t.muted } else { t.faint };
                            if ui.icon_button(b, g, 10.0, ink, None) && can {
                                action = Some((n, dir));
                            }
                        }
                    }
                });
                if let Some((n, dir)) = action {
                    match dir {
                        0 => {
                            items.remove(shown[n]);
                        }
                        d => items.swap(shown[n], shown[(n as i32 + d) as usize]),
                    }
                    changed = true;
                }
                return;
            }

            // The catalog: two columns of cards, the live tile on top like the macOS widget gallery.
            let cw = (pw - GAP) / 2.0;
            let grid = [pane[0], top, pw, bottom - top];
            if results.is_empty() {
                // An empty category with no search: its widgets are all turned off in Settings › Modules.
                let msg = if query.trim().is_empty() { lucent_core::i18n::ui(lang, "picker.categoryOff").to_string() } else { ui_fill(lang, "picker.noMatch", &[("query", &query)]) };
                ui.label(&msg, 13.0, 400, grid[0], pw, top + 60.0, Align::Center, t.muted);
            }
            let rows = results.len().div_ceil(2) as f32;
            ui.scroll(2, grid, rows * (card_h + GAP) - GAP, |ui, scroll| {
                for (k, d) in results.iter().enumerate() {
                    let (col, row) = ((k % 2) as f32, (k / 2) as f32);
                    let y = top + row * (card_h + GAP) - scroll;
                    if y > bottom || y + card_h < top {
                        continue;
                    }
                    let card = [ui.at(pane, col * (cw + GAP), cw), y, cw, card_h];
                    ui.quad(Quad::new(card[0], card[1], cw, card_h, t.card).radius(CARD_R));
                    let chosen = spans.get(d.id).copied().unwrap_or_else(|| default_span(d));
                    let pad = 12.0;
                    // The live preview: a slice of the dock with the real tile in it (inner radius = card − padding).
                    let dw = cw - 2.0 * pad;
                    let band = [ui.at(card, pad, dw), y + pad, dw, dsize.height + 12.0];
                    ui.quad(Quad::new(band[0], band[1], dw, band[3], [0.0, 0.0, 0.0, 0.18]).radius(CARD_R - pad + 4.0));
                    if !previews.contains_key(d.id) {
                        if let Some(w) = crate::widgets::make(d.id) {
                            previews.insert(d.id, w);
                        }
                    }
                    if let Some(widget) = previews.get_mut(d.id) {
                        seen.push(d.id);
                        let room = dw - 2.0 * dsize.padding - 12.0;
                        let span = preview_span(d, chosen, room, dsize);
                        let cx = ui.cx;
                        let tw = widget.width(cx, &mut *ui.m, span, dsize).clamp(1.0, room);
                        let th = tile_height(dsize);
                        let tile = [band[0] + (dw - tw) / 2.0, band[1] + (band[3] - th) / 2.0, tw, th];
                        let (enabled, moving, id_base, wake_before) = (ui.enabled, ui.moving, ui.id_base, ui.wake.take());
                        ui.enabled = false;
                        ui.id_base = 1_000_000 + k as u64 * 1_000;
                        ui.clipped(band, |ui| widget.tile(ui, tile, span));
                        // Previews never animate the modal (a loading pulse would redraw it at the display rate).
                        wake = [wake, ui.wake.take(), wake_before].into_iter().flatten().reduce(f32::min);
                        (ui.enabled, ui.moving, ui.id_base) = (enabled, moving, id_base);
                    }
                    // Name, then one line of description.
                    let ny = band[1] + band[3] + 16.0;
                    let count = counts.get(d.id).copied().unwrap_or(0);
                    let nw = dw - 34.0;
                    ui.label(name(lang, d), 13.0, 600, ui.at(card, pad, nw), nw, ny, Align::Start, t.text);
                    ui.label(desc(lang, d), 11.5, 400, ui.at(card, pad, dw), dw, ny + 18.0, Align::Start, t.muted);
                    // Add: the accent « + » disc at the end of the name line (the macOS gallery's).
                    let can_add = !(d.id == "apps" && count > 0);
                    let ab = [ui.at(card, cw - pad - 26.0, 26.0), ny - 13.0, 26.0, 26.0];
                    if can_add {
                        let hover = ui.hovered(ab);
                        ui.quad(Quad::new(ab[0], ab[1], 26.0, 26.0, if hover { with_alpha(t.accent, 0.85) } else { t.accent }).radius(13.0));
                        ui.glyph(glyph::ADD, 12.0, ab[0] + 13.0, ny, crate::ui::theme::ink_on(t.accent));
                        if ui.clicked(ab) {
                            adds.push((d, chosen));
                        }
                    }
                    // Bottom row: a segmented size control, then « n in dock » with remove.
                    let by = y + card_h - pad - 11.0;
                    let mut off = pad;
                    if d.sizes.len() > 1 {
                        let segs: Vec<f32> = d.sizes.iter().map(|s| ui.measure(s, 11.0, 500) + 16.0).collect();
                        let total: f32 = segs.iter().sum::<f32>() + 4.0;
                        let track_r = [ui.at(card, off, total), by - 11.0, total, 22.0];
                        ui.quad(Quad::new(track_r[0], track_r[1], total, 22.0, t.track).radius(11.0));
                        let mut sx = 2.0;
                        for (s, w) in d.sizes.iter().zip(segs) {
                            let c = [ui.at(card, off + sx, w), by - 9.0, w, 18.0];
                            let on = *s == chosen;
                            if on {
                                ui.quad(Quad::new(c[0], c[1], w, 18.0, t.card_hover).radius(9.0).border(1.0, [1.0, 1.0, 1.0, 0.10]));
                            }
                            ui.label_ltr(s, 11.0, if on { 600 } else { 500 }, c[0], w, by, Align::Center, if on { t.text } else { t.muted });
                            if ui.clicked(c) {
                                spans.insert(d.id, s);
                            }
                            sx += w;
                        }
                        off += total + 8.0;
                    }
                    if count > 0 {
                        let mut end = cw - pad;
                        let label = tr(lang, "common.remove");
                        if pill(ui, card, &mut end, by, label, None).1 {
                            removes.push(d.id);
                        }
                        let n = ui_fill(lang, "picker.inDock", &[("count", &count.to_string())]);
                        let room = end - off - 4.0;
                        if room > 30.0 {
                            ui.label(&n, 11.0, 500, ui.at(card, off + 2.0, room), room, by, Align::Start, t.faint);
                        }
                    }
                }
            });
        });
        self.dock_view = dock_view;
        self.query = query;
        self.caret = caret;
        self.cat = cat;
        self.items = items;
        self.spans = spans;
        self.grip = grip;
        self.previews = previews;
        self.seen = seen;
        // At least a second apart: a clock preview's minute, a countdown's tick.
        self.wake = [wake, frame.wake].into_iter().flatten().reduce(f32::min).map(|s| Instant::now() + std::time::Duration::from_secs_f32(s.max(1.0)));
        for (d, span) in adds {
            self.add(d, span);
            changed = true;
        }
        for id in removes {
            self.remove_last(id);
            changed = true;
        }
        if changed {
            self.panel.redraw();
        }
        Out { frame, layout: changed.then(|| self.items.clone()), close }
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

/// A category's icon tile (System Settings style: white glyph on a coloured rounded square); None = All.
fn cat_tile(c: Option<&str>) -> (Rgba, char) {
    match c {
        None => (rgb(0x0A, 0x84, 0xFF), glyph::LAYERS),
        Some("Apps") => (rgb(0x64, 0xA8, 0xF0), glyph::DESKTOPS),
        Some("AI") => (rgb(0xAF, 0x52, 0xDE), glyph::BOLT),
        Some("Media") => (rgb(0xFF, 0x37, 0x5F), glyph::MUSIC),
        Some("Productivity") => (rgb(0xFF, 0x9F, 0x0A), glyph::CHECK),
        Some("Revenue") => (rgb(0x30, 0xB0, 0x50), glyph::PULSE),
        Some("Social") => (rgb(0x5E, 0x5C, 0xE6), glyph::BELL),
        Some("Developer") => (rgb(0x63, 0x66, 0x70), glyph::CODE),
        Some("System") => (rgb(0x8E, 0x8E, 0x93), glyph::SETTINGS),
        _ => (rgb(0xFF, 0x6B, 0x22), glyph::TIMER),
    }
}

/// A pill ending at `end` (card-relative, moved past it): accent-filled with white text, or the quiet track one.
fn pill(ui: &mut Ui, card: [f32; 4], end: &mut f32, cy: f32, label: &str, fill: Option<Rgba>) -> (f32, bool) {
    let w = ui.measure(label, 12.0, 600) + 20.0;
    let b = [ui.at(card, *end - w, w), cy - 12.0, w, 24.0];
    let t = ui.t();
    let (bg, ink) = match fill {
        Some(f) => (f, crate::ui::theme::ink_on(f)),
        None => (if ui.hovered(b) { t.card_hover } else { t.track }, t.text),
    };
    ui.quad(Quad::new(b[0], b[1], w, 24.0, bg).radius(12.0));
    ui.label(label, 12.0, 600, b[0], w, cy, Align::Center, ink);
    *end -= w + 6.0;
    (w, ui.clicked(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_matches_the_dock() {
        assert_eq!(CATALOG.len(), 67);
        for d in CATALOG {
            assert!(CATEGORIES.contains(&d.category));
            assert!(crate::widgets::KNOWN.iter().any(|(id, _)| *id == d.id), "{} unknown to the dock", d.id);
            assert!(d.sizes.contains(&default_span(d)), "{} default size not offered", d.id);
        }
        assert_eq!(crate::widgets::KNOWN.len(), CATALOG.len());
    }

    #[test]
    fn every_widget_and_category_is_translated() {
        let langs = ["fr", "en", "es", "de", "tr", "ar", "ja", "pt", "it", "ru", "ko", "zh", "nl", "fa", "uk", "pl"].map(|c| Lang::parse(c));
        for l in langs {
            for d in CATALOG.iter().filter(|d| d.id != "folder") {
                for k in [format!("widget.{}.name", d.id), format!("widget.{}.desc", d.id), format!("category.{}", d.category)] {
                    assert!(lucent_core::i18n::ui_dyn(l, &k).is_some_and(|v| !v.is_empty()), "{k} in {}", l.code());
                }
            }
        }
    }

    #[test]
    fn search_folds_accents_takes_typos_and_synonyms() {
        let none: Vec<String> = Vec::new();
        assert!(search("meteo", None, Lang::Fr, &none).iter().any(|d| d.id == "weather"));
        assert!(search("MÉTÉO", None, Lang::Fr, &none).iter().any(|d| d.id == "weather"));
        assert!(search("usage opus", None, Lang::En, &none).iter().all(|d| d.id == "claude"));
        assert!(search("", Some("AI"), Lang::En, &none).iter().all(|d| d.category == "AI"));
        assert_eq!(search("", None, Lang::En, &none).len(), 67);
        assert!(!search("", None, Lang::En, &["weather".to_string()]).iter().any(|d| d.id == "weather"));
        // smartFilter: typos and synonyms, best first.
        assert_eq!(search("wether", None, Lang::En, &none).first().map(|d| d.id), Some("weather"));
        assert!(search("musique", None, Lang::En, &none).iter().any(|d| d.id == "media"));
    }
}
