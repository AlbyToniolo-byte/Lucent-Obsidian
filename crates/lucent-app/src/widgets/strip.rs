//! Tapo LED strip (DeviceWidgets.tsx `TapoStripWidget`): a TP-Link L900 on the local network, through lucent-core
//! `providers::tapo_strip` (`Act::Tapo`, answered as `tapo`). Writes are optimistic: the tile shows the asked state
//! at once and keeps it until the strip agrees (or a short hold), so a drag never jumps back.

use std::time::Instant;

use lucent_core::providers::tapo_strip::StripAction;
use lucent_render::{Quad, Rgba};
use serde_json::Value;

use super::data::{num, text};
use super::format;
use super::ui::{RED, Ui, glyph};
use super::{Act, Cx, DockWidget, Span};
use crate::ui::paint::Align;
use crate::ui::theme;

pub fn make(id: &str) -> Option<Box<dyn DockWidget>> {
    (id == "tapo-strip").then(|| Box::new(Strip::default()) as Box<dyn DockWidget>)
}

/// The strip also changes from the Tapo app, Alexa or a hotkey: re-read now and then.
const REREAD_S: f32 = 60.0;
/// A local write wins over the strip's answers this long at most.
const HOLD_S: f32 = 3.0;
const BULB: char = '\u{EA80}';

/// The TapoStrip panel's presets: 8 colours, warm white, cool white.
const PRESETS: [(&str, &str, StripAction); 10] = [
    ("strip.preset.red", "#ff3b30", StripAction::Color { hue: 0, saturation: 100 }),
    ("strip.preset.orange", "#ff9500", StripAction::Color { hue: 30, saturation: 100 }),
    ("strip.preset.yellow", "#ffd60a", StripAction::Color { hue: 55, saturation: 100 }),
    ("strip.preset.green", "#34c759", StripAction::Color { hue: 120, saturation: 100 }),
    ("strip.preset.cyan", "#32d4f0", StripAction::Color { hue: 185, saturation: 100 }),
    ("strip.preset.blue", "#0a64ff", StripAction::Color { hue: 230, saturation: 100 }),
    ("strip.preset.purple", "#a050ff", StripAction::Color { hue: 275, saturation: 100 }),
    ("strip.preset.pink", "#ff4fa0", StripAction::Color { hue: 325, saturation: 90 }),
    ("strip.preset.warmWhite", "#ffc98a", StripAction::White { kelvin: 2700 }),
    ("strip.preset.coolWhite", "#eef4ff", StripAction::White { kelvin: 6500 }),
];

/// `StripState` without its name.
#[derive(Clone, Copy, Debug, PartialEq)]
struct State {
    on: bool,
    brightness: u8,
    hue: u16,
    saturation: u16,
    /// 0 = a colour (hue / saturation) is shown.
    kelvin: u16,
}

impl State {
    fn read(v: &Value) -> Option<State> {
        Some(State {
            on: v.get("on")?.as_bool()?,
            brightness: num(v, "brightness")? as u8,
            hue: num(v, "hue").unwrap_or(0.0) as u16,
            saturation: num(v, "saturation").unwrap_or(100.0) as u16,
            kelvin: num(v, "kelvin").unwrap_or(0.0) as u16,
        })
    }

    /// `applyLocally`: what the strip will show once `a` is applied.
    fn with(self, a: &StripAction) -> State {
        match *a {
            StripAction::Power { on } => State { on, ..self },
            StripAction::Brightness { value } => State { on: true, brightness: value, ..self },
            StripAction::Color { hue, saturation } => State { on: true, hue, saturation: saturation.into(), kelvin: 0, ..self },
            StripAction::White { kelvin } => State { on: true, kelvin, ..self },
        }
    }

    /// `stripColor`: white from warm (2500 K) to cool (6500 K), else the hue a touch lighter than the LEDs.
    fn color(self) -> Rgba {
        if !self.on {
            return [0x5a as f32 / 255.0, 0x5a as f32 / 255.0, 0x5a as f32 / 255.0, 1.0];
        }
        if self.kelvin != 0 {
            let k = ((self.kelvin as f32 - 2500.0) / 4000.0).clamp(0.0, 1.0);
            let mix = |a: f32, b: f32| (a + (b - a) * k) / 255.0;
            return [mix(255.0, 238.0), mix(194.0, 244.0), mix(122.0, 255.0), 1.0];
        }
        hsl(self.hue as f32, self.saturation as f32 / 100.0, 0.6)
    }

    fn preset_active(self, a: &StripAction) -> bool {
        match *a {
            StripAction::White { kelvin } => self.kelvin == kelvin,
            StripAction::Color { hue, saturation } => self.kelvin == 0 && self.hue == hue && self.saturation == u16::from(saturation),
            _ => false,
        }
    }
}

/// CSS `hsl()`, hue in degrees, saturation and lightness 0..1.
fn hsl(h: f32, s: f32, l: f32) -> Rgba {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0), 1.0]
}

#[derive(Default)]
struct Strip {
    local: Option<(State, Instant)>,
    read_at: Option<Instant>,
}

impl Strip {
    /// The last local write while it holds, else the strip's last answer.
    fn shown(&mut self, cx: &Cx) -> Option<State> {
        let real = State::read(cx.data.get("tapo"));
        if let Some((s, at)) = self.local {
            if real == Some(s) || at.elapsed().as_secs_f32() > HOLD_S {
                self.local = None;
            } else {
                return Some(s);
            }
        }
        real
    }

    fn send(&mut self, ui: &mut Ui, s: State, a: StripAction) {
        self.local = Some((s.with(&a), Instant::now()));
        ui.act(Act::Tapo(Some(a)));
        ui.wake_in(HOLD_S + 0.1);
    }

    fn power(&mut self, ui: &mut Ui, r: [f32; 4], s: Option<State>, size: f32) {
        let color = s.filter(|s| s.on).map_or(ui.cx.theme.muted, State::color);
        let what = if s.is_some_and(|s| s.on) { "strip.turnOff" } else { "strip.turnOn" };
        ui.a11y_text(ui.cx.t(what), r[0], r[2], r[1] + r[3] / 2.0, ui.cx.size.small);
        if ui.icon_button(r, glyph::POWER, size, color, None) {
            if let Some(s) = s {
                self.send(ui, s, StripAction::Power { on: !s.on });
            }
        }
    }
}

impl DockWidget for Strip {
    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        let cx = ui.cx;
        let since = self.read_at.map_or(REREAD_S, |t| t.elapsed().as_secs_f32());
        if since >= REREAD_S {
            self.read_at = Some(Instant::now());
            ui.act(Act::Tapo(None));
        }
        ui.wake_in((REREAD_S - since).max(1.0));
        let v = cx.data.get("tapo");
        let s = self.shown(cx);
        let error = text(v, "error");
        let unconfigured = error == "unconfigured";
        let name = Some(text(v, "name")).filter(|n| !n.is_empty()).unwrap_or(cx.t("widget.tapo-strip.name"));
        let clicked = ui.card(r, true);
        let cy = r[1] + r[3] / 2.0;
        let pad = 10.0;
        let lit = s.filter(|s| s.on);
        let side = ui.side.is_some();
        let bulb = lit.map_or(cx.theme.muted, State::color);
        if !side {
            ui.glyph(BULB, 18.0, ui.at(r, pad, 18.0) + 9.0, cy, bulb);
        }
        let button = if span == Span::One { 0.0 } else { 30.0 };
        let x = pad + 26.0;
        let w = r[2] - x - pad - button;
        let small = cx.size.small;
        let sub = if unconfigured {
            cx.t("common.setup").to_string()
        } else if !error.is_empty() {
            cx.t("strip.unreachable").to_string()
        } else {
            match s {
                None => cx.t("common.loading").to_string(),
                Some(s) if s.on => format::percent(cx.lang, s.brightness.into()),
                Some(_) => cx.t("strip.off").to_string(),
            }
        };
        let name_size = if span == Span::One { small } else { cx.size.font };
        let sub_c = if !error.is_empty() && !unconfigured { RED } else { cx.theme.muted };
        if side {
            ui.stacked_glyph(r, BULB, bulb, &sub, sub_c);
        } else {
            ui.label(name, name_size, 600, ui.at(r, x, w), w, cy - crate::widgets::ls(7.0), Align::Start, cx.theme.text);
            ui.label(&sub, small, 400, ui.at(r, x, w), w, cy + crate::widgets::ls(8.0), Align::Start, sub_c);
        }
        if span != Span::One && s.is_some() {
            let b = [ui.at(r, r[2] - pad - 26.0, 28.0), cy - 14.0, 28.0, 28.0];
            self.power(ui, b, s, 14.0);
            if ui.clicked(b) {
                return;
            }
        }
        if clicked {
            if unconfigured {
                ui.act(Act::Launch(super::act::ACCOUNTS.into()));
            } else {
                ui.toggle_flyout = true;
            }
        }
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(300.0)
    }

    fn opened(&mut self, acts: &mut Vec<Act>) {
        acts.push(Act::Tapo(None));
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        let cx = ui.cx;
        let small = cx.size.small;
        let v = cx.data.get("tapo");
        let s = self.shown(cx);
        let color = s.map_or(cx.theme.muted, State::color);
        let name = Some(text(v, "name")).filter(|n| !n.is_empty()).unwrap_or(cx.t("widget.tapo-strip.name"));
        // Header: the colour dot, the strip's name, power.
        let cy = r[1] + 14.0;
        let dot = ui.at(r, 0.0, 12.0);
        if s.is_some_and(|s| s.on) {
            ui.quad(Quad::new(dot - 4.0, cy - 10.0, 20.0, 20.0, [color[0], color[1], color[2], 0.45]).radius(10.0).soft(6.0));
        }
        ui.quad(Quad::new(dot, cy - 6.0, 12.0, 12.0, color).radius(6.0));
        ui.label(name, 13.0, 600, ui.at(r, 20.0, r[2] - 60.0), r[2] - 60.0, cy, Align::Start, cx.theme.text);
        self.power(ui, [ui.at(r, r[2] - 32.0, 32.0), cy - 16.0, 32.0, 32.0], s, 16.0);
        // Presets: two rows of five.
        let mut y = r[1] + 40.0;
        let (gap, h) = (8.0, 30.0);
        let pw = (r[2] - gap * 4.0) / 5.0;
        for (i, (key, css, a)) in PRESETS.iter().enumerate() {
            let pr = [ui.at(r, (i % 5) as f32 * (pw + gap), pw), y + (i / 5) as f32 * (h + gap), pw, h];
            let fill = theme::hex(css).unwrap_or([1.0; 4]);
            if s.is_some_and(|s| s.preset_active(a)) {
                ui.quad(Quad::new(pr[0] - 3.0, pr[1] - 3.0, pr[2] + 6.0, pr[3] + 6.0, [0.0; 4]).radius(11.0).border(2.0, cx.theme.text));
            }
            ui.quad(Quad::new(pr[0], pr[1], pr[2], pr[3], fill).radius(8.0));
            if ui.hovered(pr) {
                ui.quad(Quad::new(pr[0], pr[1], pr[2], pr[3], [1.0, 1.0, 1.0, 0.18]).radius(8.0));
            }
            // Swatches have no text: the reader names them.
            ui.a11y_text(cx.t(key), pr[0], pr[2], pr[1] + pr[3] / 2.0, small);
            if let Some(s) = s.filter(|_| ui.clicked(pr)) {
                self.send(ui, s, a.clone());
            }
        }
        y += 2.0 * h + gap + 14.0;
        // Colour: a rainbow track, any hue at full saturation.
        let rtl = cx.rtl;
        ui.label(cx.t("strip.hue"), small, 400, r[0], r[2], y + 7.0, Align::Start, cx.theme.text);
        let track = [r[0] + 7.0, y + 22.0, r[2] - 14.0, 4.0];
        let hue = s.map_or(0.0, |s| if s.kelvin != 0 { 0.0 } else { s.hue as f32 });
        if let Some(f) = ui.slider(1, track, hue / 360.0, [0.0; 4], rtl, 10.0 / 360.0) {
            if let Some(s) = s {
                self.send(ui, s, StripAction::Color { hue: (f * 360.0).round() as u16, saturation: 100 });
            }
        }
        let (tw, tcy) = (track[2], track[1] + 2.0);
        let bw = tw / 6.0;
        for k in 0..6 {
            let c = |d: f32| hsl(k as f32 * 60.0 + d, 1.0, 0.6);
            let x = track[0] + if rtl { tw - (k + 1) as f32 * bw } else { k as f32 * bw };
            let (a, z) = if rtl { (c(60.0), c(0.0)) } else { (c(0.0), c(60.0)) };
            ui.quad(Quad::new(x - 0.5, tcy - 4.0, bw + 1.0, 8.0, a).radius(if k == 0 || k == 5 { 4.0 } else { 0.0 }).ramp(1.0, [0.0, 0.5, 1.0], [a, c(30.0), z]));
        }
        let shown_hue = s.map_or(0.0, |s| if s.kelvin != 0 { 0.0 } else { s.hue as f32 });
        let f = shown_hue / 360.0;
        let kx = track[0] + if rtl { (1.0 - f) * tw } else { f * tw };
        ui.quad(Quad::new(kx - 8.0, tcy - 8.0, 16.0, 16.0, hsl(shown_hue, 1.0, 0.6)).radius(8.0).border(2.5, [1.0; 4]));
        y += 40.0;
        // Brightness, 1..100 %.
        let pct = s.map_or_else(|| "—".to_string(), |s| format::percent(cx.lang, s.brightness.into()));
        let pw = super::ui::text_w(ui.m, &pct, small, 400);
        ui.label(cx.t("strip.brightness"), small, 400, ui.at(r, 0.0, r[2] - pw - 8.0), r[2] - pw - 8.0, y + 7.0, Align::Start, cx.theme.text);
        ui.label_ltr(&pct, small, 400, ui.at(r, r[2] - pw, pw), pw + 1.0, y + 7.0, Align::Start, cx.theme.muted);
        let b = s.map_or(50.0, |s| s.brightness as f32);
        let accent = s.filter(|s| s.on).map_or(cx.theme.accent, State::color);
        if let Some(f) = ui.slider(2, [r[0] + 7.0, y + 22.0, r[2] - 14.0, 4.0], (b - 1.0) / 99.0, accent, rtl, 0.05) {
            if let Some(s) = s {
                self.send(ui, s, StripAction::Brightness { value: (1.0 + f * 99.0).round() as u8 });
            }
        }
        y += 40.0;
        if !text(v, "error").is_empty() {
            ui.label(cx.t("strip.unreachable"), small, 400, r[0], r[2], y + 7.0, Align::Start, RED);
            y += 18.0;
        }
        y + 4.0 - r[1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_show_at_once_and_colours_follow_the_strip() {
        let s = State { on: false, brightness: 40, hue: 230, saturation: 100, kelvin: 0 };
        let red = s.with(&StripAction::Color { hue: 0, saturation: 100 });
        assert!(red.on && red.preset_active(&PRESETS[0].2) && !red.preset_active(&PRESETS[1].2));
        let warm = red.with(&StripAction::White { kelvin: 2700 });
        assert!(warm.preset_active(&PRESETS[8].2) && !warm.preset_active(&PRESETS[0].2));
        assert_eq!(warm.with(&StripAction::Power { on: false }).color()[0], 0x5a as f32 / 255.0);
        let close = |a: Rgba, b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3);
        assert!(close(hsl(0.0, 1.0, 0.5), [1.0, 0.0, 0.0]));
        assert!(close(hsl(120.0, 1.0, 0.5), [0.0, 1.0, 0.0]));
        assert!(close(hsl(240.0, 1.0, 0.5), [0.0, 0.0, 1.0]));
        assert!(close(hsl(360.0, 0.0, 0.6), [0.6, 0.6, 0.6]));
        // Cool white is the strip's coolest: the tray tool's bluish white.
        assert!(close(State { kelvin: 6500, ..warm }.color(), [238.0 / 255.0, 244.0 / 255.0, 1.0]));
    }
}
