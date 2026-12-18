//! Dock text through cosmic-text (HarfBuzz-compatible shaping, bidi) and glyphon (glyph atlas on the GPU).
//!
//! Whole strings are shaped as one run with no letter spacing, so Arabic / Persian letters join; the paragraph
//! direction comes from the text itself (bidi), and the caller mirrors the layout. Only a curated set of Windows
//! fonts is loaded (memory-mapped): Segoe UI Variable (else the embedded Inter) for the UI, Segoe UI for Latin, Cyrillic, Greek, Arabic and Persian, Yu Gothic, Microsoft
//! YaHei and Malgun Gothic for CJK (cosmic-text's Windows fallback names), and Segoe Fluent Icons / MDL2 Assets
//! for menu glyphs. Sizes are physical px: the caller multiplies by the DPI scale.

use std::collections::HashMap;
use std::path::PathBuf;

use glyphon::cosmic_text::{CacheKeyFlags, FeatureTag, FontFeatures};
use glyphon::{Attrs, Buffer, Cache, Color, ColorMode, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight, fontdb};

/// Font files read from `%WINDIR%\Fonts` when present.
const FONT_FILES: [&str; 15] = [
    "segoeui.ttf",
    // Segoe UI Variable (Windows 11): the UI face, as WinGlass sets it (« Segoe UI Variable Text »).
    "SegUIVar.ttf",
    "seguisb.ttf",
    "segoeuib.ttf",
    "seguisym.ttf",
    "tahoma.ttf",
    "YuGothR.ttc",
    "YuGothM.ttc",
    "msyh.ttc",
    "msyhbd.ttc",
    "malgun.ttf",
    "malgunbd.ttf",
    // Menu glyphs: Windows 11, then Windows 10.
    "SegoeIcons.ttf",
    "segmdl2.ttf",
    "meiryo.ttc",
];

/// The interface fonts Settings offers, by family name (Inter is built in, the others come with Windows).
/// The first is the default: Segoe UI Variable when installed, else Inter (this fork's choice, docs/FORK.md).
pub const FONTS: [&str; 10] = ["Segoe UI Variable", "Inter", "Segoe UI", "Bahnschrift", "Calibri", "Verdana", "Trebuchet MS", "Georgia", "Consolas", "Comic Sans MS"];

/// Files of a font of `FONTS` not already in `FONT_FILES`.
fn font_files(family: &str) -> &'static [&'static str] {
    match family {
        "Bahnschrift" => &["bahnschrift.ttf"],
        "Calibri" => &["calibri.ttf", "calibrib.ttf"],
        "Verdana" => &["verdana.ttf", "verdanab.ttf"],
        "Trebuchet MS" => &["trebuc.ttf", "trebucbd.ttf"],
        "Georgia" => &["georgia.ttf", "georgiab.ttf"],
        "Consolas" => &["consola.ttf", "consolab.ttf"],
        "Comic Sans MS" => &["comic.ttf", "comicbd.ttf"],
        _ => &[],
    }
}

static FONT: std::sync::Mutex<&str> = std::sync::Mutex::new(FONTS[0]);

/// The interface font of every `Text` made from now on (`set_locale` remakes one); an unknown name is the default.
pub fn set_font(family: &str) {
    let f = FONTS.into_iter().find(|f| *f == family).unwrap_or(FONTS[0]);
    *FONT.lock().unwrap_or_else(|e| e.into_inner()) = f;
    // The first selection precedes window and GPU setup. Text::new can still load synchronously if spawning fails.
    if FONT_DB.get().is_none() {
        let _ = std::thread::Builder::new().name("lucent-fonts".into()).spawn(|| {
            FONT_DB.get_or_init(load_font_db);
        });
    }
}

/// Which face a string is set in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Font size, physical px.
    pub size: f32,
    pub weight: u16,
    /// The icon font (Segoe Fluent Icons / MDL2 Assets) instead of Segoe UI.
    pub icons: bool,
}

/// Leading marker for the display face (the embedded Inter, for the lyrics line).
/// shortcut: a marker char instead of a `TextStyle` field (11 call sites), move to a field if more faces come.
pub const DISPLAY: char = '';

/// One string to draw this frame. `x` / `y`: top-left of its line box, px in the target.
#[derive(Clone, Debug)]
pub struct TextDraw {
    pub text: String,
    pub style: TextStyle,
    pub x: f32,
    pub y: f32,
    /// Straight sRGB colour with alpha, 0..1.
    pub color: [f32; 4],
    /// Clip rect `[left, top, right, bottom]` px.
    pub clip: [f32; 4],
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    text: String,
    size: u32,
    weight: u16,
    icons: bool,
}

impl Key {
    fn of(text: &str, style: TextStyle) -> Key {
        Key { text: text.to_string(), size: style.size.to_bits(), weight: style.weight, icons: style.icons }
    }
}

pub struct Text {
    fonts: FontSystem,
    swash: SwashCache,
    atlas: TextAtlas,
    /// One per layer (`GlassRenderer::render`): the strings under the menu, then its own.
    renderers: [TextRenderer; 2],
    viewport: Viewport,
    /// Shaped buffers by string + style, with their measured `[width, line height]`.
    buffers: HashMap<Key, (Buffer, [f32; 2])>,
    /// A frame's strings are being shaped: the cache must not be cleared under them.
    preparing: bool,
    icon_family: Option<String>,
    /// The interface font (`set_font`): Segoe UI Variable (else Inter) by default.
    family: String,
    /// `han_family` of the UI language.
    han: &'static str,
    prepared: [bool; 2],
}

/// The curated font database (missing files are skipped: Windows N editions, older builds).
/// Read once per process: every dock's `Text` clones it, and a clone shares the font data (`Arc` sources), so a
/// second monitor's dock does not load the CJK fonts (tens of MB) again.
static FONT_DB: std::sync::OnceLock<(fontdb::Database, Option<String>, String)> = std::sync::OnceLock::new();

/// Family name of the embedded Inter variable font.
pub const INTER: &str = "Inter Variable";

/// Text set at most this size (physical px) is hinted: body text at 100-125 %, where unhinted stems blur to grey.
/// shortcut: a size threshold instead of the monitor scale (`Text` does not know it), pass the scale if it misjudges.
const HINT_MAX_PX: f32 = 17.0;

fn fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join("Fonts")
}

/// Load `family` into `db`; the family to use: Inter when Windows does not have it.
fn load_family(db: &mut fontdb::Database, family: &'static str) -> &'static str {
    for file in font_files(family) {
        let _ = db.load_font_file(fonts_dir().join(file));
    }
    if db.faces().any(|f| f.families.iter().any(|(n, _)| n == family)) { family } else { INTER }
}

/// Most Windows fonts come in regular and bold only, and cosmic-text leaves a family for another font rather than
/// take its nearest weight: ask for one the family has.
fn family_weight(family: &str, weight: u16) -> Weight {
    Weight(if font_files(family).len() == 2 { if weight >= 600 { 700 } else { 400 } } else { weight })
}

fn load_font_db() -> (fontdb::Database, Option<String>, String) {
    let mut db = fontdb::Database::new();
    let dir = fonts_dir();
    for file in FONT_FILES {
        let _ = db.load_font_file(dir.join(file));
    }
    // Inter (SIL OFL 1.1, fonts/Inter-LICENSE.txt), built into the exe: the UI face where Segoe UI Variable is
    // missing (Windows 10) and the lyrics' display face. Scripts it lacks (Arabic, Thai, CJK…) fall back to the
    // Windows fonts above.
    db.load_font_data(include_bytes!("../fonts/InterVariable.ttf").to_vec());
    let has = |name: &str| db.faces().any(|f| f.families.iter().any(|(n, _)| n == name));
    let icons = ["Segoe Fluent Icons", "Segoe MDL2 Assets"].into_iter().find(|n| has(n)).map(str::to_string);
    // SegUIVar.ttf names its family « Segoe UI Variable » or after a named instance (« … Text / Small / Display »).
    let segoe = db.faces().flat_map(|f| f.families.iter().map(|(n, _)| n.clone())).filter(|n| n.starts_with("Segoe UI Variable")).min_by_key(|n| (n != "Segoe UI Variable Text", n.len()));
    let ui = segoe.unwrap_or_else(|| INTER.to_string());
    db.set_sans_serif_family(ui.clone());
    (db, icons, ui)
}

impl Text {
    /// `locale`: BCP 47 tag of the UI language ("ja", "ko", "zh-CN", ...): picks the CJK fallback for Han text.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, locale: &str) -> Text {
        let (mut db, icon_family, ui_family) = FONT_DB.get_or_init(load_font_db).clone();
        // The first of `FONTS` is this fork's default: Segoe UI Variable when installed, else Inter.
        let pick = *FONT.lock().unwrap_or_else(|e| e.into_inner());
        let family = if pick == FONTS[0] { ui_family } else { load_family(&mut db, pick).to_string() };
        let fonts = FontSystem::new_with_locale_and_db(locale.to_string(), db);
        let cache = Cache::new(device);
        // Web: blend in gamma space like the WebView did (the swapchain is a non-sRGB UNORM format).
        let mut atlas = TextAtlas::with_color_mode(device, queue, &cache, format, ColorMode::Web);
        let renderers = std::array::from_fn(|_| TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None));
        let viewport = Viewport::new(device, &cache);
        Text { fonts, swash: SwashCache::new(), atlas, renderers, viewport, buffers: HashMap::new(), preparing: false, icon_family, family, han: han_family(locale), prepared: [false; 2] }
    }

    /// Whether menu glyphs can be drawn (an icon font is installed).
    pub fn has_icons(&self) -> bool {
        self.icon_family.is_some()
    }

    fn shaped(&mut self, text: &str, style: TextStyle) -> &(Buffer, [f32; 2]) {
        let key = Key::of(text, style);
        if !self.buffers.contains_key(&key) {
            // Bounded: the dock shows a handful of strings; a language or DPI change starts over. Never while a
            // frame is being prepared: its strings shaped a moment ago would be gone (that panicked the app).
            if self.buffers.len() > 256 && !self.preparing {
                self.buffers.clear();
            }
            let line = (style.size * 1.3).ceil();
            let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(style.size, line));
            let (text, display) = match text.strip_prefix(DISPLAY) {
                Some(t) => (t, true),
                None => (text, false),
            };
            let family = match (&self.icon_family, style.icons) {
                (Some(name), true) => Family::Name(name),
                _ if display => Family::Name(&self.family),
                _ if has_han(text) => Family::Name(self.han),
                _ => Family::Name(&self.family),
            };
            // Small text is hinted (crisp stems, like WinGlass's DirectWrite text); larger text keeps its outlines
            // unsnapped, the smooth look hinting would make jagged there.
            let flags = if style.size <= HINT_MAX_PX { CacheKeyFlags::empty() } else { CacheKeyFlags::DISABLE_HINTING };
            // Tabular digits (WinGlass: `font-feature-settings: "tnum"`): counters and clocks never jitter.
            let mut features = FontFeatures::new();
            features.enable(FeatureTag::new(b"tnum"));
            let weight = if family == Family::Name(&self.family) { family_weight(&self.family, style.weight) } else { Weight(style.weight) };
            let attrs = Attrs::new().family(family).weight(weight).cache_key_flags(flags).font_features(features);
            buffer.set_size(None, None);
            buffer.set_text(text, &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.fonts, false);
            let width = buffer.layout_runs().map(|r| r.line_w).fold(0.0f32, f32::max).ceil();
            // Sized to the text: a right-to-left line is aligned to the buffer's right edge.
            buffer.set_size(Some(width + 1.0), Some(line));
            buffer.shape_until_scroll(&mut self.fonts, false);
            self.buffers.insert(key.clone(), (buffer, [width, line]));
        }
        &self.buffers[&key]
    }

    /// `[width, line height]` of `text`, px.
    pub fn measure(&mut self, text: &str, style: TextStyle) -> [f32; 2] {
        self.shaped(text, style).1
    }

    /// Shape and upload this frame's strings; those from `over` on are the top layer.
    pub(crate) fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2], draws: &[TextDraw], over: usize) {
        // Room for this frame first, so nothing it shapes is dropped before it is drawn.
        if self.buffers.len() + draws.len() > 256 {
            self.buffers.clear();
        }
        self.preparing = true;
        for d in draws {
            self.shaped(&d.text, d.style);
        }
        self.preparing = false;
        self.viewport.update(queue, Resolution { width: size[0], height: size[1] });
        let (under, top) = draws.split_at(over);
        for (n, layer) in [under, top].into_iter().enumerate() {
            let areas = layer.iter().filter_map(|d| {
                let (buffer, _) = self.buffers.get(&Key::of(&d.text, d.style))?;
                let c = d.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                Some(TextArea {
                    buffer,
                    left: d.x,
                    top: d.y,
                    scale: 1.0,
                    bounds: TextBounds { left: d.clip[0].floor() as i32, top: d.clip[1].floor() as i32, right: d.clip[2].ceil() as i32, bottom: d.clip[3].ceil() as i32 },
                    default_color: Color::rgba(c[0], c[1], c[2], c[3]),
                    custom_glyphs: &[],
                })
            });
            self.prepared[n] = self.renderers[n].prepare(device, queue, &mut self.fonts, &mut self.atlas, &self.viewport, areas, &mut self.swash).is_ok() && !layer.is_empty();
        }
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, layer: usize) {
        if self.prepared[layer] {
            let _ = self.renderers[layer].render(&self.atlas, &self.viewport, pass);
        }
    }

    /// After the frame: glyphs no longer used can leave the atlas.
    pub(crate) fn trim(&mut self) {
        self.atlas.trim();
    }
}

/// The face Han text is set in, one font for the whole string. cosmic-text's own fallback took Yu Gothic Medium
/// over YaHei Bold for a semibold « 简体中文 » and set 简 (not in Yu Gothic) in YaHei: two fonts in one word.
fn han_family(locale: &str) -> &'static str {
    if locale == "ja" { "Yu Gothic" } else { "Microsoft YaHei" }
}

fn has_han(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn han_text_is_set_in_one_face() {
        let (db, ..) = load_font_db();
        if !db.faces().any(|f| f.families.iter().any(|(n, _)| n == "Microsoft YaHei")) {
            return; // No CJK fonts on this machine.
        }
        let mut fonts = FontSystem::new_with_locale_and_db("en".to_string(), db);
        for text in ["简体中文", "日本語", "2026年12月6日"] {
            assert!(has_han(text));
            let mut b = Buffer::new(&mut fonts, Metrics::new(14.0, 18.0));
            b.set_text(text, &Attrs::new().family(Family::Name(han_family("en"))).weight(Weight(600)), Shaping::Advanced, None);
            b.shape_until_scroll(&mut fonts, false);
            // Every Han character in one weight of one font (digits may come from Segoe UI, as in a browser).
            let ids: Vec<_> = b.layout_runs().flat_map(|r| r.glyphs.iter().filter(|g| has_han(&text[g.start..g.end])).map(|g| g.font_id)).collect();
            let looks: std::collections::HashSet<_> = ids.iter().map(|&id| fonts.db().face(id).map(|f| (f.families[0].0.clone(), f.weight))).collect();
            assert_eq!(looks.len(), 1, "{text}: {looks:?}");
        }
        assert!(!has_han("Welcome to Lucent") && !has_han("العربية") && !has_han("한국어"));
    }
}


#[cfg(test)]
mod inter_face {
    #[test]
    fn every_font_offered_is_the_one_drawn() {
        use super::*;
        for family in FONTS.into_iter().skip(1) {
            let (mut db, _, _) = load_font_db();
            if load_family(&mut db, family) != family {
                continue; // Not on this machine.
            }
            let mut fonts = FontSystem::new_with_locale_and_db("en".to_string(), db);
            for weight in [400, 500, 600, 700] {
                let mut b = Buffer::new(&mut fonts, Metrics::new(14.0, 18.0));
                b.set_text("Music 12:30", &Attrs::new().family(Family::Name(family)).weight(family_weight(family, weight)), Shaping::Advanced, None);
                b.shape_until_scroll(&mut fonts, false);
                for g in b.layout_runs().flat_map(|r| r.glyphs.iter()) {
                    assert_eq!(fonts.db().face(g.font_id).expect("face").families[0].0, family, "{family} {weight}");
                }
            }
        }
    }

    #[test]
    fn the_embedded_inter_is_found_by_its_family_name() {
        super::set_font(super::FONTS[0]);
        let (db, ..) = super::FONT_DB.get_or_init(super::load_font_db);
        assert!(db.faces().any(|f| f.families.iter().any(|(n, _)| n == super::INTER)));
    }
}
