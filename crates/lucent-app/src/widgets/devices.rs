//! « Batteries des appareils »: the charge of each device Windows or the device tells (connected Bluetooth ones,
//! Logitech HID++ ones, Razer and standard-HID mice), drawn like WinGlass's « Mouse Battery » (DeviceWidgets.tsx): the
//! device glyph and the percentage in the charge's colour, the device's name (or « charging ») muted under it.

use lucent_render::Rgba;
use serde_json::Value;

use super::data::{flag, num, text};
use super::format;
use super::ui::Ui;
use super::{Act, DockWidget, Need, Span};
use crate::ui::paint::Align;
use crate::ui::theme::rgba;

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

impl Devices {
    /// One device in the slot `r`; `dev` None = the empty state. `wide`: glyph, percentage and the name under it (WinGlass
    /// 2x1); else the glyph and the percentage on one line, or the percentage alone when `alone` (WinGlass 1x1).
    fn slot(ui: &mut Ui, r: [f32; 4], dev: Option<&Value>, wide: bool, alone: bool) {
        let cx = ui.cx;
        let (font, small, muted) = (cx.size.font, cx.size.small, cx.theme.muted);
        let cy = r[1] + r[3] / 2.0;
        let pct = dev.and_then(|v| num(v, "battery")).unwrap_or(0.0).clamp(0.0, 100.0);
        let charging = dev.is_some_and(|v| flag(v, "charging"));
        let color = if dev.is_some() { battery_color(pct, charging) } else { muted };
        let value = dev.map_or_else(|| "–".to_string(), |_| format::percent(cx.lang, pct));
        if alone {
            ui.label_ltr(&value, font, 600, r[0], r[2], cy, Align::Center, color);
            return;
        }
        let pad = 10.0;
        let key = glyph_key(dev.map_or("mouse", |v| text(v, "kind")));
        ui.loaded_mask(key, [ui.at(r, pad, 16.0), cy - 8.0, 16.0, 16.0], color);
        let (w, x) = (r[2] - pad * 2.0 - 24.0, ui.at(r, pad + 24.0, r[2] - pad * 2.0 - 24.0));
        if !wide {
            ui.label_ltr(&value, font, 600, x, w, cy, Align::End, color);
            return;
        }
        let status = match dev {
            None => cx.t("devices.none").to_string(),
            Some(_) if charging => cx.t("devices.charging").to_string(),
            Some(v) => text(v, "name").to_string(),
        };
        ui.label_ltr(&value, font, 600, x, w, cy - small * 0.55, Align::Start, color);
        ui.label(&status, small, 400, x, w, cy + font * 0.6, Align::Start, muted);
    }
}

impl DockWidget for Devices {
    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        if ui.card(r, true) {
            ui.act(Act::Open("ms-settings:bluetooth".into()));
        }
        let list: Vec<Value> = ui.cx.data.get("batteries").as_array().cloned().unwrap_or_default();
        let slots = match span {
            Span::Three => 3,
            Span::Two => 2,
            _ => 1,
        };
        let shown = list.len().clamp(1, slots);
        let step = r[2] / shown as f32;
        // A slot as wide as a 2x1 tile takes the name line (WinGlass's 2x1); narrower ones the glyph and percentage.
        let wide = step >= r[3] * 4.0;
        for i in 0..shown {
            // Reading order: the first device at the reading start.
            let k = if ui.rtl() { shown - 1 - i } else { i };
            Self::slot(ui, [r[0] + step * k as f32, r[1], step, r[3]], list.get(i), wide, span == Span::One);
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
