//! « Batteries des appareils »: the charge of each device Windows or the device tells (connected Bluetooth ones,
//! Logitech HID++ ones, Razer and standard-HID mice): a ring filled to the charge, in the charge's colour, the device's
//! drawing inside and the percentage next to it (under it on a side bar and in the flyout). The PC's own battery tile
//! (system.rs) is drawn the same.

use lucent_render::{Quad, Rgba};
use serde_json::Value;

use super::data::{flag, num, text};
use super::format;
use super::ui::{Ui, text_w};
use super::{Act, Cx, DockWidget, Need, Span, ring_size};
use crate::dock::Measure;
use crate::ui::paint::Align;
use crate::ui::theme::{Size, rgba};

pub fn make(id: &str) -> Option<Box<dyn DockWidget>> {
    (id == "device-battery").then(|| Box::new(Devices) as Box<dyn DockWidget>)
}

/// The glyphs, white masks tinted with the charge's colour (`scripts/gen_device_icons.py`).
const GLYPHS: [(&str, &[u8]); 4] = [
    ("devices:mouse", include_bytes!("../../assets/devices/mouse.png")),
    ("devices:keyboard", include_bytes!("../../assets/devices/keyboard.png")),
    ("devices:audio", include_bytes!("../../assets/devices/audio.png")),
    ("devices:controller", include_bytes!("../../assets/devices/controller.png")),
];

pub fn glyph_png(key: &str) -> Option<&'static [u8]> {
    GLYPHS.iter().find(|(k, _)| *k == key).map(|(_, png)| *png)
}

/// A device kind (`bluetooth::kind_of` vocabulary) -> its glyph; the render's « other device » is the gamepad.
fn glyph_key(kind: &str) -> &'static str {
    match kind {
        "keyboard" => "devices:keyboard",
        "audio" => "devices:audio",
        "mouse" => "devices:mouse",
        _ => "devices:controller",
    }
}

/// WinGlass's `batteryColor` (the MouseBattery tray tool's): charging blue, over 50 % green, over 20 % yellow, else red.
pub fn battery_color(pct: f64, charging: bool) -> Rgba {
    if charging {
        rgba(96, 205, 255, 1.0)
    } else if pct > 50.0 {
        rgba(108, 203, 95, 1.0)
    } else if pct > 20.0 {
        rgba(252, 225, 0, 1.0)
    } else {
        rgba(255, 99, 71, 1.0)
    }
}

/// The device's drawing in the middle of a ring of diameter `d`.
pub fn ring_icon(ui: &mut Ui, kind: &str, x: f32, cy: f32, d: f32) {
    let s = d * 0.5;
    let key = match kind {
        "computer" => crate::ui::icons::lucide_key("laptop-minimal"),
        "phone" => crate::ui::icons::lucide_key("smartphone"),
        // No drawing for it: a controller would be wrong.
        "other" => crate::ui::icons::lucide_key("bluetooth"),
        _ => glyph_key(kind).to_string(),
    };
    let color = ui.cx.theme.text;
    ui.loaded_mask(&key, [x - s / 2.0, cy - s / 2.0, s, s], color);
}

/// The widest percentage, so the tile keeps its width as the charge changes.
const WIDEST: &str = "100%";

/// Room before the ring (about its margin above and below), between it and the percentage, and after that.
pub const PAD: f32 = 5.0;
const GAP: f32 = 6.0;
const END: f32 = 9.0;
/// The flyouts' ring.
pub const BIG_RING: f32 = 60.0;

/// Width of a « ring + reading » slot, 2 px over the text: an exact fit loses its end to rounding.
pub fn slot_width(m: &mut dyn Measure, widest: &str, size: &Size) -> f32 {
    PAD + ring_size(size) + GAP + text_w(m, widest, size.font, 600) + 2.0 + END
}

/// Diameter of a 1x1 tile's ring: 2 px from the tile's edges, larger than beside a reading, so the
/// percentage inside stays readable on the low bars.
fn alone_ring(size: &Size) -> f32 {
    super::tile_height(size) - 4.0
}

/// Width of a 1x1 ring tile: the ring alone, its reading inside, the same margin on both sides.
pub fn alone_width(size: &Size) -> f32 {
    2.0 * PAD + alone_ring(size)
}

/// `value` in the middle of a ring of diameter `d` (1x1 tiles, where it takes the drawing's place): the number alone,
/// without « % » (the ring already says it is a charge), one size for every level, shrunk only if it would touch the
/// stroke.
pub fn inside(ui: &mut Ui, x: f32, cy: f32, d: f32, value: &str, color: Rgba) {
    let value = value.replace('%', "");
    let value = value.trim();
    // The inner edge is at 0.8 d; the digits are short, so they can reach close to it at mid-height.
    let room = d * 0.7;
    let size = (d * 0.34).max(8.0).min(ui.cx.size.font);
    let w = ui.measure(value, size, 600);
    let size = if w > room { size * room / w } else { size };
    ui.label_ltr(value, size, 600, x - d / 2.0, d, cy, Align::Center, color);
}

/// A 1x1 tile on a top / bottom bar: the ring (drawn by `ring`, without the device) centred in `r`, its reading inside.
pub fn alone(ui: &mut Ui, r: [f32; 4], value: &str, color: Rgba, ring: impl FnOnce(&mut Ui, f32, f32, f32)) {
    let (d, x, cy) = (alone_ring(ui.cx.size), r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    ring(ui, x, cy, d);
    inside(ui, x, cy, d, value, color);
}

/// A ring (drawn by `ring` at its centre and diameter) and its reading in `r`, one over the other on a side bar.
pub fn slot(ui: &mut Ui, r: [f32; 4], value: &str, color: Rgba, ring: impl FnOnce(&mut Ui, f32, f32, f32)) {
    if ui.side.is_some() {
        let (x, y, d) = ui.stacked_ring(r, value, color);
        ring(ui, x, y, d);
        return;
    }
    let (d, cy) = (ring_size(ui.cx.size), r[1] + r[3] / 2.0);
    ring(ui, ui.at(r, PAD, d) + d / 2.0, cy, d);
    let lead = PAD + d + GAP;
    let w = r[2] - lead - END;
    ui.label_ltr(value, ui.cx.size.font, 600, ui.at(r, lead, w), w, cy, Align::Center, color);
}

struct Devices;

impl Devices {
    fn level(dev: &Value) -> Option<f64> {
        num(dev, "battery").map(|p| p.clamp(0.0, 100.0))
    }

    /// Its percentage; a device that tells no charge (`battery` null) shows a dash, like the empty state.
    fn reading(cx: &Cx, dev: Option<&Value>) -> String {
        match dev.and_then(|d| Some((d, Self::level(d)?))) {
            Some((d, p)) => format!("{}{}", if flag(d, "about") { "~" } else { "" }, format::percent(cx.lang, p)),
            None => "–".to_string(),
        }
    }

    /// `dev` None = the empty state: a mouse in an empty ring. `drawing` false: the ring alone (1x1, its reading inside).
    fn ring(ui: &mut Ui, dev: Option<&Value>, x: f32, cy: f32, d: f32, drawing: bool) {
        let level = dev.and_then(Self::level);
        let charging = level.is_some() && dev.is_some_and(|v| flag(v, "charging"));
        ui.ring(x, cy, d, level.map(|p| p as f32 / 100.0), charging, battery_color(level.unwrap_or(0.0), charging));
        if drawing {
            ring_icon(ui, dev.map_or("mouse", |v| text(v, "kind")), x, cy, d);
        }
    }

    /// One device in `r`; `alone`: a 1x1 tile on a top / bottom bar, the percentage in the ring instead of the drawing.
    fn slot(ui: &mut Ui, r: [f32; 4], dev: Option<&Value>, alone_tile: bool) {
        let value = Self::reading(ui.cx, dev);
        let t = ui.cx.theme;
        let color = if dev.and_then(Self::level).is_some() { t.text } else { t.muted };
        if alone_tile {
            // The number in the ring's own colour (green, yellow, red, blue while charging); muted with no level.
            let level = dev.and_then(Self::level);
            let charging = level.is_some() && dev.is_some_and(|v| flag(v, "charging"));
            let color = level.map_or(t.muted, |p| battery_color(p, charging));
            alone(ui, r, &value, color, |ui, x, cy, d| Self::ring(ui, dev, x, cy, d, false));
        } else {
            slot(ui, r, &value, color, |ui, x, cy, d| Self::ring(ui, dev, x, cy, d, true));
        }
    }

    /// Devices shown: one per slot of the span, no more than there are.
    fn shown(cx: &Cx, span: Span) -> usize {
        let slots = match span {
            Span::Three => 3,
            Span::Two => 2,
            _ => 1,
        };
        cx.data.get("batteries").as_array().map_or(0, Vec::len).clamp(1, slots)
    }
}

impl DockWidget for Devices {
    /// One device under the other.
    fn side_height(&mut self, cx: &Cx, span: Span, _cell: f32) -> f32 {
        super::column::ring_cell(cx.size) * Self::shown(cx, span) as f32
    }

    fn width(&mut self, cx: &Cx, m: &mut dyn Measure, span: Span, size: &Size) -> f32 {
        // An Xbox pad's level is approximate: room for its « ~ ».
        if span == Span::One {
            return alone_width(size);
        }
        let about = cx.data.get("batteries").as_array().is_some_and(|l| l.iter().any(|d| flag(d, "about")));
        slot_width(m, if about { "~100%" } else { WIDEST }, size) * Self::shown(cx, span) as f32
    }

    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        if ui.card(r, true) {
            ui.act(Act::Open("ms-settings:bluetooth".into()));
        }
        let list: Vec<Value> = ui.cx.data.get("batteries").as_array().cloned().unwrap_or_default();
        if let Some(span) = ui.side {
            let n = Self::shown(ui.cx, span).min((r[3] / super::column::cell(ui.cx.size)).floor() as usize).max(1);
            for i in 0..n {
                Self::slot(ui, super::column::row(r, i, n), list.get(i), false);
            }
            return;
        }
        let shown = Self::shown(ui.cx, span);
        let step = r[2] / shown as f32;
        for i in 0..shown {
            // Reading order: the first device at the reading start.
            let k = if ui.rtl() { shown - 1 - i } else { i };
            let b = [r[0] + step * k as f32, r[1], step, r[3]];
            Self::slot(ui, b, list.get(i), span == Span::One);
            // Hovered: the device's name; at 1x1 every device with its charge, since only the first one shows.
            if ui.hovered(b) && !list.is_empty() {
                let entry = |d: &Value| match Self::level(d) {
                    Some(_) => format!("{} {}", text(d, "name"), Self::reading(ui.cx, Some(d))),
                    None => text(d, "name").to_string(),
                };
                ui.hint = Some(if span == Span::One { list.iter().map(entry).collect::<Vec<_>>().join("  ·  ") } else { list.get(i).map_or(String::new(), |d| text(d, "name").to_string()) });
            }
        }
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(300.0)
    }

    fn opened(&mut self, acts: &mut Vec<Act>) {
        acts.push(Act::Poke(Need::Batteries));
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        let cx = ui.cx;
        let (text_c, muted_c, track) = (cx.theme.text, cx.theme.muted, cx.theme.track);
        let data = cx.data.get("batteries");
        let mut y = r[1];
        ui.label(cx.t("widget.device-battery.name"), cx.size.font, 600, r[0], r[2], y + 10.0, Align::Start, text_c);
        y += 28.0;
        let devices = data.as_array().map_or(&[][..], Vec::as_slice);
        if devices.is_empty() {
            let key = if data.is_null() { "common.loading" } else { "devices.emptyHint" };
            y += 4.0;
            y += ui.wrapped(cx.t(key), 12.0, 400, r[0], r[2], y, 17.0, muted_c) + 10.0;
        }
        // shortcut: nine devices fit the card; scroll it if anyone has more.
        let shown = &devices[..devices.len().min(9)];
        for row in shown.chunks(3) {
            // One or two devices share the whole width: more room for their names.
            let w = r[2] / row.len() as f32;
            for (i, d) in row.iter().enumerate() {
                let x = ui.at(r, w * i as f32, w);
                Self::ring(ui, Some(d), x + w / 2.0, y + 4.0 + BIG_RING / 2.0, BIG_RING, true);
                let color = if Self::level(d).is_some() { text_c } else { muted_c };
                ui.label_ltr(&Self::reading(cx, Some(d)), 15.0, 600, x, w, y + BIG_RING + 18.0, Align::Center, color);
                ui.label(text(d, "name"), 11.0, 400, x + 4.0, w - 8.0, y + BIG_RING + 35.0, Align::Center, muted_c);
            }
            y += BIG_RING + 50.0;
        }
        if shown.iter().any(|d| Self::level(d).is_none()) {
            y += ui.wrapped(&format!("– {}", cx.t("devices.noLevel")), 11.0, 400, r[0], r[2], y, 15.0, muted_c) + 4.0;
        }
        ui.quad(Quad::new(r[0], y + 4.0, r[2], 1.0, track));
        y += 10.0;
        let b = [r[0], y, r[2], 30.0];
        if ui.row(b) {
            ui.act(Act::Open("ms-settings:bluetooth".into()));
            ui.close_flyout = true;
        }
        ui.label(cx.t("devices.settings"), cx.size.small, 500, ui.at(b, 8.0, b[2] - 16.0), b[2] - 16.0, y + 15.0, Align::Start, text_c);
        y + 30.0 - r[1]
    }

    fn needs(&self, _open: bool) -> Vec<Need> {
        vec![Need::Batteries]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_glyph_and_the_colour_warns_when_low() {
        for k in ["mouse", "keyboard", "audio", "controller", "other", "phone"] {
            assert!(glyph_png(glyph_key(k)).is_some(), "{k}");
        }
        assert_eq!(battery_color(80.0, false), rgba(108, 203, 95, 1.0));
        assert_eq!(battery_color(25.0, false), rgba(252, 225, 0, 1.0));
        assert_eq!(battery_color(10.0, false), rgba(255, 99, 71, 1.0));
        assert_eq!(battery_color(10.0, true), rgba(96, 205, 255, 1.0));
    }

    /// The device tile and the PC's own (which a desktop never makes) on both kinds of bar, at every size.
    #[test]
    fn the_rings_show_the_charge_and_stay_in_their_tile() {
        use crate::widgets::column;
        use serde_json::json;
        let mut data = crate::widgets::Data::default();
        data.apply("batteries", json!([{ "name": "Mouse", "kind": "mouse", "battery": 25 }, { "name": "Pods", "kind": "audio", "battery": 40, "charging": true }, { "name": "Pad", "kind": "controller", "battery": null }]));
        let mut full = crate::widgets::Data::default();
        full.apply("batteries", json!([{ "name": "Pad", "kind": "controller", "battery": 100, "about": true }, { "name": "Mouse", "kind": "mouse", "battery": 100 }]));
        full.apply("telemetry:sample", json!({ "batteryPercent": 100, "charging": true }));
        data.apply("telemetry:sample", json!({ "batteryPercent": 15, "charging": false }));
        let (settings, theme) = (Default::default(), crate::ui::theme::theme("obsidian", ""));
        for id in ["xs", "compact", "medium", "large"] {
            let size = crate::ui::theme::size(id);
            let parts = crate::widgets::CxParts { settings: &settings, theme: &theme, size: &size, lang: lucent_core::i18n::Lang::En, now: chrono::Local::now(), card_radius: 14.0, icons: &Default::default(), pictures: &Default::default() };
            for (data, side, pc) in [&data, &full].into_iter().flat_map(|d| [(d, false, false), (d, false, true), (d, true, false), (d, true, true)]) {
                let cx = parts.cx(data, "i");
                let mut w: Box<dyn DockWidget> = if pc { crate::widgets::system::battery_tile() } else { Box::new(Devices) };
                // The PC's tile is offered up to 2x1 (picker.rs).
                for &span in if pc { &[Span::One, Span::Two][..] } else { &[Span::One, Span::Two, Span::Three][..] } {
                    let mut m = column::tests::Segoe;
                    let r = if side { [50.0, 50.0, column::width(&size), w.side_height(&cx, span, column::cell(&size))] } else { [50.0, 50.0, w.width(&cx, &mut m, span, &size), crate::widgets::tile_height(&size)] };
                    let mut p = crate::ui::paint::Painter::new(1.0, (900.0, 600.0));
                    let (mut input, mut acts) = (Default::default(), Vec::new());
                    let mut ui = Ui::new(&mut p, &mut m, &mut input, &mut acts, &cx, 1.0);
                    ui.side = side.then_some(span);
                    w.tile(&mut ui, r, if side { Span::One } else { span });
                    // A 1x1 tile on a top / bottom bar: no drawing in the ring, its percentage there instead.
                    let drawings = ui.icons.iter().filter(|k| !k.contains("zap")).count();
                    assert_eq!(drawings == 0, !side && span == Span::One, "{id} {span:?} side {side}: {:?}", ui.icons);
                    if !side && span == Span::One {
                        let ring = p.quads.iter().find(|q| q.tex[3] == 3.0).map(|q| q.rect).unwrap();
                        let t = p.texts.iter().find(|t| t.text.contains(|c: char| c.is_ascii_digit())).expect("percentage");
                        assert!(!t.text.contains('%'), "{id}: {}", t.text);
                        // In the colour of the charge drawn around it.
                        if let Some(fill) = p.quads.iter().filter(|q| q.tex[3] == 3.0).nth(1) {
                            assert_eq!(t.color, fill.fill[0], "{id}: {}", t.text);
                        }
                        let tw = Measure::measure(&mut column::tests::Segoe, &t.text, t.style)[0];
                        let (cx0, mid) = (ring[0] + ring[2] / 2.0, t.x + tw / 2.0);
                        assert!((mid - cx0).abs() < 1.0 && tw <= ring[2] * 0.71, "{id}: {} {tw} in {ring:?}", t.text);
                    }
                    let arcs: Vec<&Quad> = p.quads.iter().filter(|q| q.tex[3] == 3.0).collect();
                    assert!(arcs.len() >= 2, "{id} {span:?}");
                    for q in &arcs {
                        assert!(q.rect[2] == q.rect[3] && q.rect[2] > 12.0, "{id} {span:?}: {:?}", q.rect);
                        assert!(q.rect[0] >= r[0] && q.rect[1] >= r[1] && q.rect[0] + q.rect[2] <= r[0] + r[2] && q.rect[1] + q.rect[3] <= r[1] + r[3], "{id} {span:?}: {:?} in {r:?}", q.rect);
                    }
                    for t in &p.texts {
                        assert!(!t.text.contains('…') || !t.text.contains(|c: char| c.is_ascii_digit()), "{id} {span:?}: {}", t.text);
                        let w = Measure::measure(&mut column::tests::Segoe, &t.text, t.style)[0];
                        assert!(t.x >= r[0] && t.x + w <= r[0] + r[2] + 0.5, "{id} {span:?}: {} in {r:?}", t.text);
                    }
                }
            }
        }
        // The fill: a quarter in yellow from the top; charging, in blue, opened for the bolt; no level, the track alone.
        let size = crate::ui::theme::size("medium");
        let parts = crate::widgets::CxParts { settings: &settings, theme: &theme, size: &size, lang: lucent_core::i18n::Lang::En, now: chrono::Local::now(), card_radius: 14.0, icons: &Default::default(), pictures: &Default::default() };
        let cx = parts.cx(&data, "i");
        let mut p = crate::ui::paint::Painter::new(1.0, (900.0, 600.0));
        let (mut m, mut input, mut acts) = (column::tests::Segoe, Default::default(), Vec::new());
        let mut ui = Ui::new(&mut p, &mut m, &mut input, &mut acts, &cx, 1.0);
        Devices.tile(&mut ui, [0.0, 0.0, 300.0, 38.0], Span::Three);
        let arcs: Vec<_> = p.quads.iter().filter(|q| q.tex[3] == 3.0).map(|q| (q.uv[0], q.uv[1], q.fill[0])).collect();
        assert_eq!(arcs.len(), 5);
        assert_eq!(arcs[1], (0.0, 0.25, battery_color(25.0, false)));
        assert!(arcs[3].0 > 0.0 && arcs[3].1 < 0.5 && arcs[3].2 == battery_color(40.0, true));
        assert_eq!(arcs[4], (0.0, 1.0, theme.track));
    }
}
