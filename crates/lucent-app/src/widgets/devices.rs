//! « Batteries des appareils »: the charge of each device Windows or the device tells (connected Bluetooth ones,
//! Logitech HID++ ones, Razer and standard-HID mice), drawn like WinGlass's « Mouse Battery » 1x1 (DeviceWidgets.tsx): the
//! device glyph and the percentage in the charge's colour, the tile only as wide as they are.

use lucent_render::Rgba;
use serde_json::Value;

use super::data::{flag, num, text};
use super::format;
use super::ui::{Ui, text_w};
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
        let pct = dev.and_then(|v| num(v, "battery")).unwrap_or(0.0).clamp(0.0, 100.0);
        let charging = dev.is_some_and(|v| flag(v, "charging"));
        let color = if dev.is_some() { battery_color(pct, charging) } else { cx.theme.muted };
        let value = dev.map_or_else(|| "–".to_string(), |_| format::percent(cx.lang, pct));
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
        let shown = Self::shown(ui.cx, span);
        let step = r[2] / shown as f32;
        for i in 0..shown {
            // Reading order: the first device at the reading start.
            let k = if ui.rtl() { shown - 1 - i } else { i };
            Self::slot(ui, [r[0] + step * k as f32, r[1], step, r[3]], list.get(i), span != Span::One);
        }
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
