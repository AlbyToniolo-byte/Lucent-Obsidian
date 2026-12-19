//! « Batteries des appareils »: the charge of each device Windows or the device tells (connected Bluetooth ones,
//! Logitech HID++ ones, Razer and standard-HID mice), drawn like WinGlass's « Mouse Battery » 1x1 (DeviceWidgets.tsx): the
//! device glyph and the percentage in the charge's colour, the tile only as wide as they are.

use lucent_render::{Quad, Rgba};
use serde_json::Value;

use super::data::{flag, num, text};
use super::format;
use super::ui::{Ui, glyph, text_w};
use super::{Act, Cx, DockWidget, Need, Span};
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

struct Devices;

/// The widest percentage, so the tile keeps its width as the charge changes.
const WIDEST: &str = "100%";

/// Room around and between the glyph and the percentage.
const PAD: f32 = 8.0;
const GAP: f32 = 6.0;
const GLYPH: f32 = 16.0;

impl Devices {
    /// One device in the slot `r` (`dev` None = the empty state): its glyph (unless `icon` is false: the 1x1 tile
    /// shows the number alone) and its percentage in the charge's colour, so the tile is no wider than that.
    fn slot(ui: &mut Ui, r: [f32; 4], dev: Option<&Value>, icon: bool) {
        let cx = ui.cx;
        let cy = r[1] + r[3] / 2.0;
        // A device that tells no charge (`battery` null) shows a dash, like the empty state.
        let level = dev.and_then(|v| num(v, "battery")).map(|p| p.clamp(0.0, 100.0));
        let charging = dev.is_some_and(|v| flag(v, "charging"));
        let color = level.map_or(cx.theme.muted, |p| battery_color(p, charging));
        let value = match (dev, level) {
            (Some(d), Some(p)) => format!("{}{}", if flag(d, "about") { "~" } else { "" }, format::percent(cx.lang, p)),
            _ => "–".to_string(),
        };
        if ui.side.is_some() {
            let (x, y, s) = ui.stacked(r, &value, color);
            ui.loaded_mask(glyph_key(dev.map_or("mouse", |v| text(v, "kind"))), [x - s / 2.0, y - s / 2.0, s, s], color);
            return;
        }
        let lead = if icon { GLYPH + GAP } else { 0.0 };
        if icon {
            let key = glyph_key(dev.map_or("mouse", |v| text(v, "kind")));
            ui.loaded_mask(key, [ui.at(r, PAD, GLYPH), cy - GLYPH / 2.0, GLYPH, GLYPH], color);
        }
        let w = r[2] - 2.0 * PAD - lead;
        ui.label_ltr(&value, cx.size.font, 600, ui.at(r, PAD + lead, w), w, cy, Align::Center, color);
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
    fn side_height(&mut self, cx: &Cx, span: Span, cell: f32) -> f32 {
        cell * Self::shown(cx, span) as f32
    }

    fn width(&mut self, cx: &Cx, m: &mut dyn Measure, span: Span, size: &Size) -> f32 {
        let lead = if span == Span::One { 0.0 } else { GLYPH + GAP };
        let slot = 2.0 * PAD + lead + text_w(m, WIDEST, size.font, 600);
        slot * Self::shown(cx, span) as f32
    }

    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        if ui.card(r, true) {
            ui.act(Act::Open("ms-settings:bluetooth".into()));
        }
        let list: Vec<Value> = ui.cx.data.get("batteries").as_array().cloned().unwrap_or_default();
        if let Some(span) = ui.side {
            let n = Self::shown(ui.cx, span).min((r[3] / super::column::cell(ui.cx.size)).round() as usize).max(1);
            for i in 0..n {
                Self::slot(ui, super::column::row(r, i, n), list.get(i), true);
            }
            return;
        }
        let shown = Self::shown(ui.cx, span);
        let step = r[2] / shown as f32;
        for i in 0..shown {
            // Reading order: the first device at the reading start.
            let k = if ui.rtl() { shown - 1 - i } else { i };
            let b = [r[0] + step * k as f32, r[1], step, r[3]];
            Self::slot(ui, b, list.get(i), span != Span::One);
            // Hovered: the device's name; at 1x1 every device with its charge, since only the first one shows.
            if ui.hovered(b) && !list.is_empty() {
                let entry = |d: &Value| match num(d, "battery") {
                    Some(p) => format!("{} {}{}", text(d, "name"), if flag(d, "about") { "~" } else { "" }, format::percent(ui.cx.lang, p.clamp(0.0, 100.0))),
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
        // shortcut: ten devices fit the card; scroll it if anyone has more.
        for d in devices.iter().take(10) {
            let b = [r[0], y, r[2], 42.0];
            let (g, cy) = (22.0, y + 21.0);
            match text(d, "kind") {
                // No drawing for these: a controller would be wrong.
                "phone" | "computer" | "other" => ui.glyph(glyph::BLUETOOTH, 18.0, ui.at(b, 2.0, g) + g / 2.0, cy, text_c),
                kind => {
                    ui.loaded_mask(glyph_key(kind), [ui.at(b, 2.0, g), cy - g / 2.0, g, g], text_c);
                }
            }
            let (x, w) = (34.0, r[2] - 34.0);
            let level = num(d, "battery");
            let cw = if level.is_some() { 52.0 } else { 0.0 };
            ui.label(text(d, "name"), 12.5, 600, ui.at(b, x, w - cw), w - cw, y + 13.0, Align::Start, text_c);
            match level {
                Some(pct) => {
                    let c = battery_color(pct, flag(d, "charging"));
                    let shown = format!("{}{}", if flag(d, "about") { "~" } else { "" }, format::percent(cx.lang, pct));
                    ui.label_ltr(&shown, 12.5, 600, ui.at(b, r[2] - cw, cw), cw, y + 13.0, if cx.rtl { Align::Start } else { Align::End }, text_c);
                    ui.progress([ui.at(b, x, w), y + 27.0, w, 4.0], pct as f32 / 100.0, c);
                }
                None => {
                    ui.label(cx.t("devices.noLevel"), 11.0, 400, ui.at(b, x, w), w, y + 29.0, Align::Start, muted_c);
                }
            }
            y += 42.0;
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
}
