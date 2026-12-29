//! Hardware tiles (SystemWidgets.tsx): CPU, RAM, GPU, temperature, network, battery, storage, Top CPU / Top RAM, the
//! keyboard layout and Quick Toggles, with the shared « Moniteur système » flyout.

use std::time::Instant;

use lucent_render::Rgba;
use serde_json::Value;

use super::data::{flag, list, num, text};
use super::format;
use super::ui::{AMBER, GREEN, PURPLE, RED, Ui, glyph, text_w};
use super::{Act, Cx, DockWidget, Need, Span, span_width};
use crate::dock::Measure;
use crate::ui::paint::Align;
use crate::ui::theme::Size;

pub fn make(id: &str) -> Option<Box<dyn DockWidget>> {
    let metric = |kind| Some(Box::new(Metric { kind, clear: ClearRam::default() }) as Box<dyn DockWidget>);
    match id {
        "cpu" => metric(Kind::Cpu),
        "ram" => metric(Kind::Ram),
        "gpu" => metric(Kind::Gpu),
        "cpu-temp" => metric(Kind::Temp),
        "network" => metric(Kind::Network),
        // A desktop has none: the tile would read "Plugged in" forever, so it never exists there.
        "battery" if lucent_core::win32::power::has_battery() => metric(Kind::Battery),
        "storage" => metric(Kind::Storage),
        "top-cpu" => Some(Box::new(Top { cpu: true, clear: ClearRam::default() })),
        "top-ram" => Some(Box::new(Top { cpu: false, clear: ClearRam::default() })),
        "keyboard" => Some(Box::new(Keyboard)),
        "quick-toggles" => Some(Box::new(Toggles::default())),
        "wifi" => Some(Box::new(Wifi::default())),
        _ => None,
    }
}

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
/// Flyout type sizes (fixed px, as in the WebView flyouts).
const T: f32 = 12.5;
const TS: f32 = 11.5;
const TX: f32 = 10.5;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Cpu,
    Ram,
    Gpu,
    Temp,
    Network,
    Battery,
    Storage,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Cpu => "metric.cpu",
            Kind::Ram => "metric.ram",
            Kind::Gpu => "metric.gpu",
            Kind::Temp => "metric.temp",
            Kind::Network => "metric.network",
            Kind::Battery => "metric.battery",
            Kind::Storage => "metric.storage",
        }
    }

    fn color(self, cx: &Cx) -> Rgba {
        match self {
            Kind::Cpu | Kind::Storage => cx.theme.accent,
            Kind::Ram => PURPLE,
            Kind::Temp => AMBER,
            Kind::Gpu | Kind::Network => GREEN,
            Kind::Battery => cx.data.sample().map_or(GREEN, |s| super::devices::battery_color(num(s, "batteryPercent").unwrap_or(100.0), flag(s, "charging"))),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Kind::Cpu => "cpuPercent",
            Kind::Ram => "ramUsedGb",
            Kind::Gpu => "gpuPercent",
            Kind::Temp => "cpuTempC",
            Kind::Network => "netDownBps",
            Kind::Battery => "batteryPercent",
            Kind::Storage => "diskFreeGb",
        }
    }

    /// The reading, "–" when the PC has none.
    fn format(self, cx: &Cx, s: &Value) -> String {
        let l = cx.lang;
        let dash = || "–".to_string();
        match self {
            Kind::Cpu => num(s, "cpuPercent").map_or_else(dash, |v| format::percent(l, v)),
            Kind::Ram => num(s, "ramUsedGb").map_or_else(dash, |v| format::gb(l, (v * 10.0).round() / 10.0)),
            Kind::Gpu => num(s, "gpuPercent").map_or_else(dash, |v| format::percent(l, v)),
            Kind::Temp => num(s, "cpuTempC").map_or_else(dash, |v| format!("{}°C", v.round())),
            Kind::Network => num(s, "netDownBps").map_or_else(dash, |v| format::bps(l, v)),
            Kind::Battery => num(s, "batteryPercent").map_or_else(|| cx.t("metric.plugged").to_string(), |v| format::percent(l, v)),
            Kind::Storage => num(s, "diskFreeGb").map_or_else(dash, |v| format::gb(l, v)),
        }
    }

    /// The widest reading (`WIDEST`): the value slot of a 1x1 capsule never grows.
    fn widest(self, cx: &Cx) -> String {
        let w = serde_json::json!({ "cpuPercent": 100, "gpuPercent": 100, "ramUsedGb": 88.8, "cpuTempC": 100, "netDownBps": 999.9 * 1048576.0,
            "batteryPercent": 100, "diskFreeGb": 888.8 });
        self.format(cx, &w)
    }

    fn glyph(self, s: Option<&Value>) -> char {
        match self {
            Kind::Cpu => glyph::CPU,
            Kind::Ram => glyph::RAM,
            Kind::Gpu => glyph::GPU,
            Kind::Temp => glyph::TEMP,
            Kind::Storage => glyph::DRIVE,
            Kind::Network => match s.map(|s| text(s, "networkType")) {
                Some("ethernet") => glyph::ETHERNET,
                _ => glyph::WIFI,
            },
            // Drawn as a ring (`battery_ring`).
            Kind::Battery => glyph::BATTERY,
        }
    }
}

impl Kind {
    /// The tile's 16 px icon centred on (`x`, `cy`): the user's CPU / GPU / RAM / network icons (`metric_png`), the
    /// Segoe glyph for the rest (and until the picture is loaded).
    fn icon(self, ui: &mut Ui, s: Option<&Value>, x: f32, cy: f32, color: Rgba) {
        let key = match self {
            Kind::Cpu => Some("metric:cpu"),
            Kind::Gpu => Some("metric:gpu"),
            Kind::Ram => Some("metric:ram"),
            Kind::Network => Some("metric:network"),
            _ => None,
        };
        if key.is_some_and(|k| ui.loaded_mask(k, [x - 8.0, cy - crate::widgets::ls(8.0), 16.0, 16.0], color)) {
            return;
        }
        ui.glyph(self.glyph(s), 16.0, x, cy, color);
    }
}

/// The tile icons cut from the user's render (`scripts/gen_metric_icons.py`), white masks.
const METRIC_ICONS: [(&str, &[u8]); 5] = [
    ("metric:cpu", include_bytes!("../../assets/metrics/cpu.png")),
    ("metric:gpu", include_bytes!("../../assets/metrics/gpu.png")),
    ("metric:ram", include_bytes!("../../assets/metrics/ram.png")),
    ("metric:network", include_bytes!("../../assets/metrics/network.png")),
    // The media tiles' glass note (`scripts/gen_music_icon.py`).
    ("metric:music", include_bytes!("../../assets/metrics/music.png")),
];

pub fn metric_png(key: &str) -> Option<&'static [u8]> {
    METRIC_ICONS.iter().find(|(k, _)| *k == key).map(|(_, png)| *png)
}

/// The PC's charge ring with the laptop in it.
fn battery_ring(ui: &mut Ui, x: f32, cy: f32, d: f32) {
    bare_battery_ring(ui, x, cy, d);
    super::devices::ring_icon(ui, "computer", x, cy, d);
}

/// The ring alone: a 1x1 tile puts the percentage in it instead of the laptop.
fn bare_battery_ring(ui: &mut Ui, x: f32, cy: f32, d: f32) {
    let last = ui.cx.data.sample();
    let color = Kind::Battery.color(ui.cx);
    let level = last.and_then(|s| num(s, "batteryPercent")).map(|p| p as f32 / 100.0);
    ui.ring(x, cy, d, level, last.is_some_and(|s| flag(s, "charging")), color);
}

/// Icon + value capsule width (`WidgetCard fit="value"`: 4 px 8 px padding, 16 px icon, 8 px gap).
pub fn fit_width(m: &mut dyn Measure, widest: &str, size: &Size) -> f32 {
    8.0 + 16.0 + 8.0 + text_w(m, widest, size.font, 600) + 8.0 + 2.0
}

/// « Libérer la RAM »: the trim runs on a worker; the button says what was freed for 4 s.
#[derive(Default)]
struct ClearRam {
    busy: Option<(Instant, Value)>,
    done: Option<(Instant, f64)>,
}

impl ClearRam {
    /// The button, its end edge at `end`; returns its rect.
    fn button(&mut self, ui: &mut Ui, end: f32, cy: f32) {
        let latest = ui.cx.data.get("ram:cleared").clone();
        if let Some((at, before)) = &self.busy {
            if latest != *before {
                self.done = latest.as_f64().map(|b| (Instant::now(), b));
                self.busy = None;
            } else if at.elapsed().as_secs() > 15 {
                self.busy = None;
            }
        }
        if self.done.is_some_and(|(at, _)| at.elapsed().as_secs_f32() >= 4.0) {
            self.done = None;
        }
        let label = if self.busy.is_some() {
            ui.cx.t("monitor.clearing").to_string()
        } else if let Some((at, bytes)) = self.done {
            ui.wake_in(4.0 - at.elapsed().as_secs_f32());
            ui.cx.tf("monitor.cleared", &[("size", &format::gb(ui.cx.lang, bytes / GIB))])
        } else {
            ui.cx.t("monitor.clearRam").to_string()
        };
        let from_end = !ui.rtl();
        let (_, clicked) = ui.pill_button(end, cy, &label, TX, from_end);
        if clicked && self.busy.is_none() {
            self.busy = Some((Instant::now(), latest));
            self.done = None;
            ui.act(Act::ClearRam);
        }
    }
}

/// One `MonitorBlock`: a card with an icon, a title and a value in its header; returns the content top.
fn block(ui: &mut Ui, r: [f32; 4], g: char, color: Rgba, title: &str, value: &str) -> f32 {
    ui.panel(r);
    let (x, w, cy) = (r[0] + 10.0, r[2] - 20.0, r[1] + 10.0 + 8.0);
    let gx = ui.at([x, 0.0, w, 0.0], 0.0, 13.0);
    ui.glyph(g, 13.0, gx + 6.5, cy, color);
    let text_c = ui.t().text;
    let vw = if value.is_empty() { 0.0 } else { text_w(ui.m, value, TS, 600) };
    let vx = ui.at([x, 0.0, w, 0.0], w - vw, vw);
    ui.label_ltr(value, TS, 600, vx, vw + 1.0, cy, Align::Start, text_c);
    let tx = ui.at([x, 0.0, w, 0.0], 19.0, w - 19.0 - vw - 6.0);
    ui.label(title, TS, 600, tx, w - 19.0 - vw - 6.0, cy, Align::Start, text_c);
    r[1] + 10.0 + 16.0 + 6.0
}

/// « Moniteur système »: the last minute of telemetry plus the 2 s details snapshot. Returns the height used.
fn monitor(ui: &mut Ui, r: [f32; 4], clear: &mut ClearRam) -> f32 {
    let cx = ui.cx;
    let (text_c, muted, faint, accent) = (cx.theme.text, cx.theme.muted, cx.theme.faint, cx.theme.accent);
    let l = cx.lang;
    let Some(last) = cx.data.sample() else {
        ui.label(cx.t("common.loading"), 12.0, 400, r[0], r[2], r[1] + 30.0, Align::Center, muted);
        return 60.0;
    };
    let details = cx.data.get("details");
    let mut y = r[1];
    ui.label(cx.t("monitor.title"), 13.0, 600, r[0], r[2] * 0.6, y + 8.0, Align::Start, text_c);
    let lw = r[2] * 0.4;
    ui.label(cx.t("monitor.lastMinute"), 11.0, 400, ui.at(r, r[2] - lw, lw), lw, y + 8.0, Align::End, faint);
    y += 24.0;
    let gap = 6.0;
    let col = (r[2] - gap) / 2.0;
    let cell = |i: usize| ui_col(r, col, gap, i);
    let chart = col - 20.0;

    // CPU | RAM
    let cores: Vec<f32> = list(details, "cores").iter().filter_map(Value::as_f64).map(|v| v as f32).collect();
    let h1: f32 = 10.0 + 16.0 + 6.0 + 34.0 + if cores.is_empty() { 0.0 } else { 6.0 + 22.0 } + 10.0;
    let h_ram = 10.0 + 16.0 + 6.0 + 34.0 + 6.0 + 18.0 + 10.0;
    let row_h = h1.max(h_ram);
    let x0 = cell(0);
    let top = block(ui, [x0, y, col, row_h], glyph::CPU, accent, cx.t("metric.cpu"), &format::percent(l, num(last, "cpuPercent").unwrap_or(0.0)));
    ui.spark([x0 + 10.0, top, chart, 34.0], &cx.data.series("cpuPercent"), Some(100.0), accent);
    if !cores.is_empty() {
        let n = cores.len() as f32;
        let bw = ((chart - 2.0 * (n - 1.0)) / n).max(2.0);
        for (i, c) in cores.iter().enumerate() {
            let h = (c.max(8.0) / 100.0) * 22.0;
            let color = if *c >= 90.0 { RED } else if *c >= 70.0 { AMBER } else { accent };
            ui.quad(lucent_render::Quad::new(x0 + 10.0 + i as f32 * (bw + 2.0), top + 34.0 + 6.0 + 22.0 - h, bw, h, color).radius(2.0_f32.min(bw / 2.0)));
        }
    }
    let x1 = cell(1);
    let (used, total) = (num(last, "ramUsedGb").unwrap_or(0.0), num(last, "ramTotalGb").unwrap_or(0.0));
    let top = block(ui, [x1, y, col, row_h], glyph::RAM, PURPLE, cx.t("metric.ram"), &format!("{} / {}", format::gb(l, used), format::gb(l, total)));
    ui.spark([x1 + 10.0, top, chart, 34.0], &cx.data.series("ramUsedGb"), Some(total as f32), PURPLE);
    let cy = top + 34.0 + 6.0 + 9.0;
    let pct = format::percent(l, num(last, "ramPercent").unwrap_or(0.0));
    let pw = text_w(ui.m, &pct, TX, 400);
    ui.label_ltr(&pct, TX, 400, ui.at([x1 + 10.0, 0.0, chart, 0.0], 0.0, pw), pw + 1.0, cy, Align::Start, faint);
    let end = if ui.rtl() { x1 + 10.0 } else { x1 + 10.0 + chart };
    clear.button(ui, end, cy);
    y += row_h + gap;

    // GPU | Network
    let gpu = num(last, "gpuPercent");
    let vram = num(last, "vramUsedGb").zip(num(last, "vramTotalGb"));
    let h_gpu: f32 = 10.0 + 16.0 + 6.0 + 34.0 + if vram.is_some() { 6.0 + 4.0 + 4.0 + 14.0 } else { 0.0 } + 10.0;
    let h_net = 10.0 + 16.0 + 6.0 + 20.0 + 4.0 + 14.0 + 6.0 + 14.0 + 10.0;
    let row_h = if gpu.is_some() { h_gpu.max(h_net) } else { h_net };
    let mut k = 0;
    if let Some(g) = gpu {
        let x = cell(0);
        let name = details.get("gpuName").and_then(Value::as_str).unwrap_or(cx.t("metric.gpu"));
        let top = block(ui, [x, y, col, row_h], glyph::GPU, GREEN, name, &format::percent(l, g));
        ui.spark([x + 10.0, top, chart, 34.0], &cx.data.series("gpuPercent"), Some(100.0), GREEN);
        if let Some((u, t)) = vram {
            ui.progress([x + 10.0, top + 40.0, chart, 4.0], (u / t.max(1e-9)) as f32, GREEN);
            let s = cx.tf("monitor.vram", &[("used", &format::gb(l, u)), ("total", &format::gb(l, t))]);
            ui.label(&s, TX, 400, x + 10.0, chart, top + 40.0 + 4.0 + 4.0 + 7.0, Align::Start, faint);
        }
        k = 1;
    }
    let x = cell(k);
    let top = block(ui, [x, y, col, row_h], '↓', GREEN, cx.t("metric.network"), "");
    ui.spark([x + 10.0, top, chart, 20.0], &cx.data.series("netDownBps"), None, GREEN);
    ui.spark([x + 10.0, top + 24.0, chart, 14.0], &cx.data.series("netUpBps"), None, accent);
    let cy = top + 24.0 + 14.0 + 6.0 + 7.0;
    let down = format!("↓ {}", format::bps(l, num(last, "netDownBps").unwrap_or(0.0)));
    let up = format!("↑ {}", format::bps(l, num(last, "netUpBps").unwrap_or(0.0)));
    let dw = text_w(ui.m, &down, TX, 400) + 8.0;
    ui.label_ltr(&down, TX, 400, ui.at([x + 10.0, 0.0, chart, 0.0], 0.0, dw), dw, cy, Align::Start, GREEN);
    ui.label_ltr(&up, TX, 400, ui.at([x + 10.0, 0.0, chart, 0.0], dw, chart - dw), chart - dw, cy, if ui.rtl() { Align::End } else { Align::Start }, accent);
    y += row_h + gap;

    // Apps using the most memory (wide)
    let top_mem = list(details, "topMemory");
    let rows = top_mem.len().max(1) as f32;
    let h = 10.0 + 16.0 + 6.0 + rows * 18.0 + 10.0;
    let wide = [r[0], y, r[2], h];
    let top = block(ui, wide, glyph::RAM, PURPLE, cx.t("monitor.topApps"), "");
    let inner = [r[0] + 10.0, 0.0, r[2] - 20.0, 0.0];
    if top_mem.is_empty() {
        ui.label(cx.t("common.loading"), 11.0, 400, inner[0], inner[2], top + 9.0, Align::Start, faint);
    }
    let max = top_mem.first().and_then(|p| num(p, "bytes")).unwrap_or(1.0).max(1.0);
    for (i, p) in top_mem.iter().enumerate() {
        let cy = top + i as f32 * 18.0 + 9.0;
        let bytes = num(p, "bytes").unwrap_or(0.0);
        ui.label(text(p, "name"), TS, 400, ui.at(inner, 0.0, 120.0), 120.0, cy, Align::Start, text_c);
        let v = format::gb(l, bytes / GIB);
        ui.label_ltr(&v, TS, 400, ui.at(inner, inner[2] - 56.0, 56.0), 56.0, cy, if ui.rtl() { Align::Start } else { Align::End }, muted);
        let bw = inner[2] - 120.0 - 56.0 - 16.0;
        ui.progress([ui.at(inner, 128.0, bw), cy - crate::widgets::ls(2.0), bw, 4.0], (bytes / max) as f32, PURPLE);
    }
    y += h + gap;

    // Disks (wide)
    let drives = list(details, "drives");
    let fallback = [serde_json::json!({ "root": "", "freeGb": num(last, "diskFreeGb"), "totalGb": num(last, "diskTotalGb") })];
    let drives: &[Value] = if drives.is_empty() { &fallback } else { drives };
    let h = 10.0 + 16.0 + 6.0 + drives.len() as f32 * 20.0 + 10.0;
    let top = block(ui, [r[0], y, r[2], h], glyph::DRIVE, accent, cx.t("monitor.disks"), "");
    for (i, d) in drives.iter().enumerate() {
        let cy = top + i as f32 * 20.0 + 9.0;
        let (free, total) = (num(d, "freeGb").unwrap_or(0.0), num(d, "totalGb").unwrap_or(0.0));
        let used = if total > 0.0 { 1.0 - free / total } else { 0.0 };
        ui.label_ltr(text(d, "root"), TS, 600, ui.at(inner, 0.0, 22.0), 22.0, cy, Align::Start, text_c);
        let s = cx.tf("storage.freeOf", &[("free", &format::gb(l, free)), ("total", &format::gb(l, total))]);
        let sw = text_w(ui.m, &s, TS, 400).min(inner[2] * 0.5);
        ui.label(&s, TS, 400, ui.at(inner, inner[2] - sw, sw), sw + 1.0, cy, Align::End, muted);
        let bw = inner[2] - 30.0 - sw - 8.0;
        ui.progress([ui.at(inner, 30.0, bw), cy - crate::widgets::ls(2.0), bw, 4.0], used as f32, if used > 0.9 { RED } else { accent });
    }
    y += h;
    y - r[1]
}

/// Grid column `i` of a two-column flyout (mirrored right to left).
fn ui_col(r: [f32; 4], col: f32, gap: f32, i: usize) -> f32 {
    r[0] + i as f32 * (col + gap)
}

struct Metric {
    kind: Kind,
    clear: ClearRam,
}

impl DockWidget for Metric {
    /// The network's two rates take a line each.
    fn side_height(&mut self, cx: &Cx, span: Span, cell: f32) -> f32 {
        match self.kind {
            Kind::Network => cell + super::column::line(cx.size),
            Kind::Battery if span == Span::One => super::column::ring_cell(cx.size),
            _ => super::column::side(span, cell),
        }
    }

    fn width(&mut self, cx: &Cx, m: &mut dyn Measure, span: Span, size: &Size) -> f32 {
        if span == Span::One && self.kind == Kind::Battery {
            return super::devices::alone_width(size);
        }
        if span == Span::One && self.kind != Kind::Storage { fit_width(m, &self.kind.widest(cx), size) } else { span_width(size, span) }
    }

    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        let cx = ui.cx;
        if ui.card(r, true) {
            ui.toggle_flyout = true;
        }
        let last = cx.data.sample();
        let color = self.kind.color(cx);
        let (text_c, muted) = (cx.theme.text, cx.theme.muted);
        let (font, small) = (cx.size.font, cx.size.small);
        let cy = r[1] + r[3] / 2.0;
        let icon_c = if self.kind == Kind::Network && last.is_some_and(|s| text(s, "networkType") == "disconnected") { RED } else { color };
        if ui.side.is_some() {
            let line = super::column::line(cx.size);
            if self.kind == Kind::Network {
                let rate = |k: &str| format::bps(cx.lang, last.and_then(|s| num(s, k)).unwrap_or(0.0));
                // The icon goes first when the column is squeezed.
                let lead = if r[3] > super::column::cell(cx.size) + line / 2.0 { 18.0 } else { 0.0 };
                let top = r[1] + (r[3] - lead - 2.0 * line) / 2.0;
                if lead > 0.0 {
                    self.kind.icon(ui, last, r[0] + r[2] / 2.0, top + 8.0, icon_c);
                }
                ui.fit(&format!("↓ {}", rate("netDownBps")), small, 600, r, top + lead + line * 0.5, text_c);
                ui.fit(&format!("↑ {}", rate("netUpBps")), small, 400, r, top + lead + line * 1.5, muted);
                return;
            }
            let value = last.map_or_else(|| "–".to_string(), |s| self.kind.format(cx, s));
            if self.kind == Kind::Battery {
                let (x, y, d) = ui.stacked_ring(r, &value, text_c);
                battery_ring(ui, x, y, d);
                return;
            }
            let (x, y, _) = ui.stacked(r, &value, text_c);
            self.kind.icon(ui, last, x, y, icon_c);
            return;
        }
        if self.kind == Kind::Storage {
            let Some(s) = last else { return };
            let pad = 10.0;
            ui.glyph(glyph::DRIVE, 16.0, ui.at(r, pad, 16.0) + 8.0, cy, color);
            let x = ui.at(r, pad + 24.0, r[2] - pad * 2.0 - 24.0);
            let w = r[2] - pad * 2.0 - 24.0;
            ui.label(&self.kind.format(cx, s), font, 600, x, w, cy - crate::widgets::ls(4.0), Align::Start, text_c);
            let (free, total) = (num(s, "diskFreeGb").unwrap_or(0.0), num(s, "diskTotalGb").unwrap_or(0.0));
            let used = if total > 0.0 { 1.0 - free / total } else { 0.0 };
            ui.progress([x, cy + font * 0.5 + 2.0, w, 4.0], used as f32, if used > 0.9 { RED } else { color });
            return;
        }
        let value = last.map_or_else(|| "–".to_string(), |s| self.kind.format(cx, s));
        // The battery's ring takes the place of the icon, and more room than it.
        let d = super::ring_size(cx.size);
        if span == Span::One && self.kind == Kind::Battery {
            // The number in the ring's colour.
            super::devices::alone(ui, r, &value, color, bare_battery_ring);
            return;
        }
        if span == Span::One {
            self.kind.icon(ui, last, ui.at(r, 8.0, 16.0) + 8.0, cy, icon_c);
            if self.kind == Kind::Network {
                let s = last.cloned().unwrap_or_default();
                let down = format!("↓ {}", format::bps(cx.lang, num(&s, "netDownBps").unwrap_or(0.0)));
                let up = format!("↑ {}", format::bps(cx.lang, num(&s, "netUpBps").unwrap_or(0.0)));
                let w = r[2] - 40.0;
                let x = ui.at(r, 32.0, w);
                ui.label_ltr(&down, small, 600, x, w, cy - small * 0.6, Align::End, text_c);
                ui.label_ltr(&up, small, 400, x, w, cy + small * 0.6, Align::End, muted);
            } else {
                // StableValue: the value ends where the widest reading would, so the capsule never moves.
                let w = r[2] - 40.0;
                ui.label_ltr(&value, font, 600, ui.at(r, 32.0, w), w, cy, Align::End, text_c);
            }
            return;
        }
        let pad = 10.0;
        let spark_w = if span == Span::Three { 170.0 } else { 72.0 };
        let lead = if self.kind == Kind::Battery {
            battery_ring(ui, ui.at(r, super::devices::PAD, d) + d / 2.0, cy, d);
            super::devices::PAD + d + 8.0
        } else {
            self.kind.icon(ui, last, ui.at(r, pad, 16.0) + 8.0, cy, icon_c);
            pad + 24.0
        };
        let tw = r[2] - pad - lead - spark_w - 8.0;
        let tx = ui.at(r, lead, tw);
        if self.kind == Kind::Network {
            let s = last.cloned().unwrap_or_default();
            let down = format!("↓ {}", format::bps(cx.lang, num(&s, "netDownBps").unwrap_or(0.0)));
            let up = format!("↑ {}", format::bps(cx.lang, num(&s, "netUpBps").unwrap_or(0.0)));
            ui.label(&down, small, 600, tx, tw, cy - small * 0.6, Align::Start, text_c);
            ui.label(&up, small, 400, tx, tw, cy + small * 0.6, Align::Start, muted);
        } else {
            ui.label(&value, font, 600, tx, tw, cy - small * 0.55, Align::Start, text_c);
            ui.label(cx.t(self.kind.label()), small, 400, tx, tw, cy + font * 0.6, Align::Start, muted);
        }
        let values: Vec<f32> = cx.data.series(self.kind.key());
        let values = &values[values.len().saturating_sub(40)..];
        let max = match self.kind {
            Kind::Cpu | Kind::Gpu | Kind::Battery => Some(100.0),
            Kind::Ram => last.and_then(|s| num(s, "ramTotalGb")).map(|v| v as f32),
            _ => None,
        };
        // Charts read left to right in every language.
        let sx = if cx.rtl { r[0] + pad } else { r[0] + r[2] - pad - spark_w };
        ui.spark([sx, cy - crate::widgets::ls(11.0), spark_w, 22.0], values, max, color);
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(if self.kind == Kind::Battery { 260.0 } else { 400.0 })
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        if self.kind == Kind::Battery {
            return battery_flyout(ui, r);
        }
        monitor(ui, r, &mut self.clear)
    }

    fn needs(&self, open: bool) -> &'static [Need] {
        if open { &[Need::Telemetry, Need::Details] } else { &[Need::Telemetry] }
    }
}

#[cfg(test)]
pub(crate) fn battery_tile() -> Box<dyn DockWidget> {
    Box::new(Metric { kind: Kind::Battery, clear: ClearRam::default() })
}

/// Battery flyout: charge, then Windows' battery saver switch and a link to its settings.
fn battery_flyout(ui: &mut Ui, r: [f32; 4]) -> f32 {
    let cx = ui.cx;
    let (text_c, muted) = (cx.theme.text, cx.theme.muted);
    let last = cx.data.sample();
    let value = last.map_or_else(|| "–".to_string(), |s| Kind::Battery.format(cx, s));
    let d = super::devices::BIG_RING;
    let mut y = r[1] + 4.0;
    battery_ring(ui, r[0] + r[2] / 2.0, y + d / 2.0, d);
    y += d + 16.0;
    ui.label_ltr(&value, 18.0, 600, r[0], r[2], y, Align::Center, text_c);
    y += 32.0;
    let on = lucent_core::win32::power::battery_saver();
    ui.label(lucent_core::i18n::ui(cx.lang, "battery.saver"), cx.size.font, 600, ui.at(r, 0.0, r[2] - 44.0), r[2] - 44.0, y, Align::Start, text_c);
    if ui.toggle(ui.at(r, r[2] - 34.0, 34.0), y, on) {
        ui.act(Act::BatterySaver(!on));
    }
    y += 18.0;
    ui.label(lucent_core::i18n::ui(cx.lang, "battery.saverHint"), cx.size.small, 400, r[0], r[2], y, Align::Start, muted);
    y += 22.0;
    let (_, open) = ui.pill_button(ui.at(r, 0.0, 0.0), y, lucent_core::i18n::ui(cx.lang, "battery.settings"), cx.size.small, cx.rtl);
    if open {
        ui.act(Act::Open("ms-settings:batterysaver".into()));
    }
    // The switch reads Windows' state, which follows a click a moment later.
    ui.wake_in(1.0);
    y + 12.0 - r[1]
}

/// « Top processeur » / « Top mémoire »: the heaviest apps inline; click = system monitor.
struct Top {
    cpu: bool,
    clear: ClearRam,
}

impl DockWidget for Top {
    /// The heaviest app: its share, then its name.
    fn side_height(&mut self, cx: &Cx, _span: Span, cell: f32) -> f32 {
        cell + super::column::line(cx.size)
    }

    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        let cx = ui.cx;
        if ui.card(r, true) {
            ui.toggle_flyout = true;
        }
        let top = cx.data.get("top");
        let l = cx.lang;
        let rows: Vec<(String, String)> = if self.cpu {
            list(top, "cpu").iter().map(|p| (text(p, "name").to_string(), format::percent(l, num(p, "percent").unwrap_or(0.0)))).collect()
        } else {
            list(top, "memory").iter().map(|p| (text(p, "name").to_string(), format::gb(l, num(p, "bytes").unwrap_or(0.0) / GIB))).collect()
        };
        let shown = &rows[..rows.len().min(if span == Span::Three { 3 } else { 2 })];
        let color = if self.cpu { cx.theme.accent } else { PURPLE };
        let (text_c, muted) = (cx.theme.text, cx.theme.muted);
        let (font, small) = (cx.size.font, cx.size.small);
        let icon = if self.cpu { glyph::CPU } else { glyph::RAM };
        if ui.side.is_some() {
            let (name, value) = rows.first().map_or(("", "–"), |(n, v)| (n.as_str(), v.as_str()));
            let line = if r[3] > super::column::cell(cx.size) + 4.0 { super::column::line(cx.size) } else { 0.0 };
            ui.stacked_glyph([r[0], r[1], r[2], r[3] - line], icon, color, value, text_c);
            if line > 0.0 {
                ui.label(name, small, 400, r[0] + 4.0, r[2] - 8.0, r[1] + r[3] - line / 2.0 - 2.0, Align::Center, muted);
            }
            return;
        }
        let cy = r[1] + r[3] / 2.0;
        let pad = 10.0;
        ui.glyph(icon, 16.0, ui.at(r, pad, 16.0) + 8.0, cy, color);
        let label = cx.t(if self.cpu { "widget.top-cpu.name" } else { "widget.top-ram.name" });
        let mut w = r[2] - pad * 2.0 - 24.0;
        if shown.is_empty() {
            let s = if top.is_null() { cx.t("common.loading") } else { label };
            ui.label(s, small, 400, ui.at(r, pad + 24.0, w), w, cy, Align::Start, muted);
            return;
        }
        if let Some((name, v)) = shown.get(2) {
            // The third app sits apart at the reading end, behind a hairline.
            let w3 = (w * 0.4).min(text_w(ui.m, name, small, 400).max(text_w(ui.m, v, small, 400)) + 9.0);
            let x3 = ui.at(r, r[2] - pad - w3, w3);
            let line = if cx.rtl { x3 + w3 - 1.0 } else { x3 };
            ui.quad(lucent_render::Quad::new(line, cy - crate::widgets::ls(12.0), 1.0, 24.0, cx.theme.track));
            let inner = if cx.rtl { x3 } else { x3 + 8.0 };
            ui.label(name, small, 400, inner, w3 - 8.0, cy - small * 0.6, Align::Start, muted);
            ui.label_ltr(v, small, 400, ui.at([inner, 0.0, w3 - 8.0, 0.0], 0.0, w3 - 8.0), w3 - 8.0, cy + small * 0.6, if cx.rtl { Align::End } else { Align::Start }, muted);
            w -= w3 + 8.0;
        }
        let x = ui.at(r, pad + 24.0, w);
        for (i, (name, v)) in shown.iter().take(2).enumerate() {
            let (size, weight, c) = if i == 0 { (font, 600, text_c) } else { (small, 400, muted) };
            let y = if i == 0 { cy - small * 0.6 } else { cy + font * 0.6 };
            let vw = text_w(ui.m, v, size, weight);
            ui.label_ltr(v, size, weight, ui.at([x, 0.0, w, 0.0], w - vw, vw), vw + 1.0, y, Align::Start, c);
            ui.label(name, size, weight, ui.at([x, 0.0, w, 0.0], 0.0, w - vw - 6.0), w - vw - 6.0, y, Align::Start, c);
        }
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(400.0)
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        monitor(ui, r, &mut self.clear)
    }

    fn needs(&self, open: bool) -> &'static [Need] {
        if open { &[Need::TopProcesses, Need::Telemetry, Need::Details] } else { &[Need::TopProcesses] }
    }
}

/// The input language; click: the installed keyboards, a pick switches the foreground app to it.
struct Keyboard;

impl DockWidget for Keyboard {
    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], _span: Span) {
        let cx = ui.cx;
        if ui.card(r, true) {
            ui.toggle_flyout = true;
        }
        let code = cx.data.sample().map(|s| text(s, "keyboardLayout")).filter(|s| !s.is_empty()).unwrap_or("–");
        let cy = r[1] + r[3] / 2.0;
        if ui.side.is_some() {
            return ui.stacked_glyph(r, glyph::KEYBOARD, cx.theme.muted, code, cx.theme.text);
        }
        let w = text_w(ui.m, code, cx.size.font, 600);
        let total = 15.0 + 6.0 + w;
        let x = r[0] + (r[2] - total) / 2.0;
        let (gx, tx) = if cx.rtl { (x + total - 7.5, x) } else { (x + 7.5, x + 21.0) };
        ui.glyph(glyph::KEYBOARD, 15.0, gx, cy, cx.theme.muted);
        ui.label_ltr(code, cx.size.font, 600, tx, w + 1.0, cy, Align::Start, cx.theme.text);
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(280.0)
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        let cx = ui.cx;
        let (text_c, muted, accent) = (cx.theme.text, cx.theme.muted, cx.theme.accent);
        ui.label(cx.t("widget.keyboard.name"), 13.0, 600, r[0], r[2], r[1] + 9.0, Align::Start, text_c);
        let mut y = r[1] + 22.0;
        let layouts = cx.data.get("keyboards");
        let Some(items) = layouts.as_array() else {
            ui.label(cx.t("common.loading"), 12.0, 400, r[0], r[2], y + 24.0, Align::Center, muted);
            return 60.0;
        };
        for l in items {
            let row = [r[0], y, r[2], 30.0];
            let active = flag(l, "active");
            if ui.row(row) {
                if !active {
                    if let Some(h) = l.get("hkl").and_then(Value::as_i64) {
                        ui.act(Act::KeyboardLayout(h));
                    }
                }
                ui.close_flyout = true;
            }
            let cy = y + 15.0;
            let inner = [r[0] + 8.0, y, r[2] - 16.0, 30.0];
            ui.label(text(l, "code"), 11.0, 600, ui.at(inner, 0.0, 32.0), 32.0, cy, Align::Start, if active { accent } else { muted });
            ui.label(text(l, "name"), T, 600, ui.at(inner, 42.0, inner[2] - 42.0 - 22.0), inner[2] - 42.0 - 22.0, cy, Align::Start, text_c);
            if active {
                ui.glyph(glyph::CHECK, 15.0, ui.at(inner, inner[2] - 15.0, 15.0) + 7.5, cy, accent);
            }
            y += 30.0;
        }
        y - r[1]
    }

    fn needs(&self, open: bool) -> &'static [Need] {
        if open { &[Need::Telemetry, Need::KeyboardLayouts] } else { &[Need::Telemetry] }
    }
}

/// Wi-Fi, Bluetooth, hotspot and Focus pills. Wi-Fi / Bluetooth open their device list; the others switch.
#[derive(Default)]
struct Toggles {
    /// The list the flyout shows.
    panel: Radio,
    /// A clicked position, held until a sample agrees or 15 s passed (the radios are re-read every 5th sample).
    held: [Option<(bool, Instant)>; 3],
    dnd: Option<bool>,
    /// Mic, battery saver, dark mode: the clicked position until the system agrees (3 s at most).
    pending: [Option<(bool, Instant)>; 3],
    /// Dark mode, re-read at most once a second (a registry value).
    dark: Option<(Option<bool>, Instant)>,
}

/// Every switch the tile can show (Settings › Widgets picks them).
pub const QUICK_TOGGLES: [&str; 7] = ["wifi", "bluetooth", "hotspot", "focus", "mic", "saver", "dark"];

#[derive(Default, Clone, Copy, PartialEq)]
enum Radio {
    #[default]
    Wifi,
    Bluetooth,
}

pub(super) const RADIOS: [&str; 3] = ["wifi", "bluetooth", "hotspot"];

/// Keep a click visible until telemetry confirms it or the device times out.
fn pending_state(real: Option<bool>, held: &mut Option<(bool, Instant)>, seconds: u64) -> Option<bool> {
    match *held {
        Some((on, at)) if real != Some(on) && at.elapsed().as_secs() < seconds => Some(on),
        _ => {
            *held = None;
            real
        }
    }
}

pub(super) fn radio_state(cx: &Cx, name: &str, held: &mut Option<(bool, Instant)>) -> Option<bool> {
    let real = cx.data.sample().and_then(|s| s.get("radios")).and_then(|r| r.get(name)).and_then(Value::as_bool);
    pending_state(real, held, 15)
}

impl Toggles {
    fn state(&mut self, cx: &Cx, i: usize) -> Option<bool> {
        radio_state(cx, RADIOS[i], &mut self.held[i])
    }

    /// Mic (0), saver (1), dark (2): the real state, or the clicked one for 3 s while the system catches up.
    fn extra(&mut self, cx: &Cx, k: usize) -> Option<bool> {
        let real = match k {
            0 => cx.data.get("mic").get("muted").and_then(Value::as_bool).map(|m| !m),
            1 => Some(lucent_core::win32::power::battery_saver()),
            _ => {
                if self.dark.is_none_or(|(_, at)| at.elapsed().as_secs() >= 1) {
                    self.dark = Some((lucent_core::win32::color_mode::dark(), Instant::now()));
                }
                self.dark.and_then(|(v, _)| v).or(Some(false))
            }
        };
        pending_state(real, &mut self.pending[k], 3)
    }

    fn flip(&mut self, ui: &mut Ui, i: usize) {
        let next = !self.state(ui.cx, i).unwrap_or(false);
        self.held[i] = Some((next, Instant::now()));
        ui.act(if i == 2 { Act::Hotspot(next) } else { Act::Radio(RADIOS[i], next) });
    }
}

/// The switches chosen in Settings (the first four when none is).
fn chosen_toggles(cx: &Cx) -> Vec<&'static str> {
    let chosen: Vec<&str> = cx.settings.quick_toggles.iter().filter_map(|id| QUICK_TOGGLES.into_iter().find(|t| t == id)).collect();
    if chosen.is_empty() { vec!["wifi", "bluetooth", "hotspot", "focus"] } else { chosen }
}

/// A toggle's row in a tall side tile: its glyph over its name.
const TALL_PILL: f32 = 38.0;

impl DockWidget for Toggles {
    /// Two by two at 1x1; larger, one per row with its name, at 2x1 / 3x1.
    fn side_height(&mut self, cx: &Cx, span: Span, _cell: f32) -> f32 {
        let n = chosen_toggles(cx).len();
        if span == Span::One { super::column::grid_height(n) } else { n as f32 * TALL_PILL + 8.0 }
    }

    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        let cx = ui.cx;
        ui.card(r, false);
        let last = cx.data.sample();
        let pad = 4.0;
        // A tall side tile has the room for the names, one toggle per row.
        let tall = ui.side.is_some() && ui.caption.is_some() && r[3] >= chosen_toggles(cx).len() as f32 * TALL_PILL;
        let show_label = span == Span::Three || tall;
        let net = last.map_or("wifi", |s| text(s, "networkType"));
        let dnd = self.dnd.unwrap_or(cx.settings.do_not_disturb);
        let chosen = chosen_toggles(cx);
        let pills: Vec<(char, &str, Option<bool>, &str)> = chosen
            .iter()
            .map(|id| match *id {
                "wifi" => (if net == "ethernet" { glyph::ETHERNET } else { glyph::WIFI }, cx.t("toggle.wifi"), self.state(cx, 0), "wifi"),
                "bluetooth" => (glyph::BLUETOOTH, cx.t("toggle.bluetooth"), self.state(cx, 1), "bluetooth"),
                "hotspot" => (glyph::HOTSPOT, cx.t("toggle.hotspot"), self.state(cx, 2), "hotspot"),
                "focus" => (glyph::MOON, cx.t("toggle.focus"), Some(dnd), "focus"),
                "mic" => (glyph::MIC, lucent_core::i18n::bi(cx.lang, "Micro", "Mic"), self.extra(cx, 0), "mic"),
                "saver" => (glyph::BATTERY, lucent_core::i18n::bi(cx.lang, "Économie", "Saver"), self.extra(cx, 1), "saver"),
                _ => (glyph::SUN, lucent_core::i18n::bi(cx.lang, "Sombre", "Dark"), self.extra(cx, 2), "dark"),
            })
            .collect();
        let count = pills.len();
        let n = count as f32;
        let w = (r[2] - pad * 2.0 - (n - 1.0) * 4.0) / n;
        for (i, (g, label, on, id)) in pills.into_iter().enumerate() {
            let pr = if tall {
                let row = super::column::row([r[0] + 4.0, r[1] + 4.0, r[2] - 8.0, r[3] - 8.0], i, count);
                [row[0], row[1] + 1.0, row[2], row[3] - 2.0]
            } else if ui.side.is_some() {
                super::column::grid(ui, r, i, count)
            } else { [ui.at(r, pad + i as f32 * (w + 4.0), w), r[1] + pad, w, r[3] - pad * 2.0] };
            let (x, w) = (pr[0], pr[2]);
            let hover = ui.hovered(pr) && on.is_some();
            let fill = if on == Some(true) { cx.theme.accent } else if hover { cx.theme.card_hover } else { [0.0; 4] };
            ui.quad(lucent_render::Quad::new(pr[0], pr[1], pr[2], pr[3], fill).radius(10.0));
            let color = if on == Some(true) { [1.0; 4] } else if on.is_none() { cx.theme.faint } else { cx.theme.text };
            let cy = pr[1] + pr[3] / 2.0;
            if show_label {
                ui.glyph(g, 15.0, x + w / 2.0, cy - crate::widgets::ls(6.0), color);
                if tall {
                    ui.fit(label, cx.size.small - 1.0, 400, pr, cy + crate::widgets::ls(9.0), color);
                } else {
                    ui.label(label, cx.size.small - 1.0, 400, x + 2.0, w - 4.0, cy + crate::widgets::ls(9.0), Align::Center, color);
                }
            } else {
                ui.glyph(g, pr[3].min(16.0) - 1.0, x + w / 2.0, cy, color);
            }
            if on.is_some() && ui.clicked(pr) {
                let next = on != Some(true);
                match id {
                    "wifi" | "bluetooth" => {
                        let kind = if id == "wifi" { Radio::Wifi } else { Radio::Bluetooth };
                        // The same pill again closes the list; the other pill only switches it.
                        ui.toggle_flyout = !ui.open || self.panel == kind;
                        self.panel = kind;
                    }
                    "hotspot" => self.flip(ui, 2),
                    "focus" => {
                        self.dnd = Some(!dnd);
                        ui.act(Act::Dnd(!dnd));
                    }
                    "mic" => {
                        self.pending[0] = Some((next, Instant::now()));
                        ui.act(Act::MicMute(!next));
                    }
                    "saver" => {
                        self.pending[1] = Some((next, Instant::now()));
                        ui.act(Act::BatterySaver(next));
                    }
                    _ => {
                        self.pending[2] = Some((next, Instant::now()));
                        self.dark = None;
                        ui.act(Act::DarkMode(next));
                    }
                }
            }
        }
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(320.0)
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        let cx = ui.cx;
        let text_c = cx.theme.text;
        let i = if self.panel == Radio::Wifi { 0 } else { 1 };
        let on = self.state(cx, i);
        let title = cx.t(if i == 0 { "toggle.wifi" } else { "toggle.bluetooth" });
        ui.label(title, 13.0, 600, ui.at(r, 0.0, r[2] - 44.0), r[2] - 44.0, r[1] + 10.0, Align::Start, text_c);
        if let Some(v) = on {
            if ui.toggle(ui.at(r, r[2] - 34.0, 34.0), r[1] + 10.0, v) {
                self.flip(ui, i);
            }
        }
        radio_list(ui, r, r[1] + 28.0, i, on) - r[1]
    }

    fn needs(&self, open: bool) -> &'static [Need] {
        // shortcut: Mic is always polled (1 s) for the tile, cheap but not free; read it only when « mic » is chosen
        // if Need ever learns the settings.
        match (open, self.panel) {
            (false, _) => &[Need::Telemetry, Need::Mic],
            (true, Radio::Wifi) => &[Need::Telemetry, Need::Mic, Need::Wifi],
            _ => &[Need::Telemetry, Need::Mic, Need::Bluetooth],
        }
    }
}

// ---------------------------------------------------------------- Wi-Fi

/// Wi-Fi on its own (#40): the network in use and its signal on the tile, the network list in the flyout.
#[derive(Default)]
struct Wifi {
    /// A clicked switch position, held until a sample agrees or 15 s passed (as Quick Toggles).
    held: Option<(bool, Instant)>,
}

/// The Wi-Fi network in use does not reach the internet (nothing is said while the PC goes through a cable).
fn wifi_offline(cx: &Cx) -> bool {
    cx.data.sample().is_some_and(|s| text(s, "networkType") != "ethernet" && s.get("internet").and_then(Value::as_bool) == Some(false))
}

/// « ! » at the top right of the Wi-Fi glyph of size `g` centred on (`x`, `cy`): no internet.
fn offline_mark(ui: &mut Ui, x: f32, cy: f32, g: f32) {
    let (x, w, h) = (x + g * 0.55, 2.0, g * 0.4);
    ui.quad(lucent_render::Quad::new(x, cy - g * 0.5, w, h, AMBER).radius(1.0));
    ui.quad(lucent_render::Quad::new(x, cy - g * 0.5 + h + 1.5, w, 2.0, AMBER).radius(1.0));
}

/// Bars lit for a 0..=100 link quality (0..=4).
fn wifi_bars(signal: f64) -> usize {
    match signal {
        s if s >= 75.0 => 4,
        s if s >= 50.0 => 3,
        s if s >= 25.0 => 2,
        s if s > 0.0 => 1,
        _ => 0,
    }
}

impl DockWidget for Wifi {
    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        let cx = ui.cx;
        if ui.card(r, true) {
            ui.toggle_flyout = true;
        }
        let ethernet = cx.data.sample().is_some_and(|s| text(s, "networkType") == "ethernet");
        let on = radio_state(cx, "wifi", &mut self.held);
        let net = cx.data.get("wifi");
        let current = net.as_array().and_then(|l| l.iter().find(|n| flag(n, "connected")));
        let signal = current.and_then(|n| num(n, "signal")).unwrap_or(0.0);
        let lit = if on == Some(true) && current.is_some() { wifi_bars(signal) } else { 0 };
        let offline = on != Some(false) && current.is_some() && wifi_offline(cx);
        let bar_c = if offline { AMBER } else { cx.theme.accent };
        let color = if on == Some(false) && !ethernet { cx.theme.faint } else { cx.theme.text };
        let cy = r[1] + r[3] / 2.0;
        let one = span == Span::One;
        let title = if ethernet { "Ethernet".to_string() } else { current.map_or_else(|| cx.t("toggle.wifi").to_string(), |n| text(n, "ssid").to_string()) };
        let sub = if ethernet {
            cx.t("net.connectedShort").to_string()
        } else if on == Some(false) {
            cx.t("net.wifiOff").to_string()
        } else if offline {
            cx.t("net.noInternet").to_string()
        } else if current.is_some() {
            format!("{} %", signal.round())
        } else {
            cx.t("net.notConnected").to_string()
        };
        // The 1x1 tile has no room for the words.
        if offline && ui.hovered(r) {
            ui.hint = Some(format!("{title}  ·  {sub}"));
        }
        // A tall side tile: a larger glyph over its bars, then the network's name and the signal.
        if ui.tall(r) {
            let (size, line) = (cx.size, super::column::line(cx.size));
            let bars = if ethernet { 0.0 } else { 11.0 };
            // As large as the tile allows on the low bars.
            let g = (r[3] - 8.0 - bars - 6.0 - 2.0 * line).clamp(14.0, 26.0);
            let top = r[1] + (r[3] - g - bars - 6.0 - 2.0 * line) / 2.0;
            let x = r[0] + r[2] / 2.0;
            ui.glyph(if ethernet { glyph::ETHERNET } else { glyph::WIFI }, g, x, top + g / 2.0, color);
            if offline {
                offline_mark(ui, x, top + g / 2.0, g);
            }
            for k in 0..(if ethernet { 0 } else { 4 }) {
                let h = 3.0 + k as f32 * 2.0;
                let c = if k < lit { bar_c } else { cx.theme.track };
                ui.quad(lucent_render::Quad::new(x - 7.5 + k as f32 * 4.5, top + g + bars - h, 3.0, h, c).radius(1.0));
            }
            let y = top + g + bars + 6.0;
            ui.fit(&title, size.small + 1.0, 600, r, y + line / 2.0, cx.theme.text);
            ui.fit(&sub, size.small, 400, r, y + line * 1.5, cx.theme.muted);
            return;
        }
        let gx = if one { r[0] + r[2] / 2.0 } else { ui.at(r, 10.0, 18.0) + 9.0 };
        ui.glyph(if ethernet { glyph::ETHERNET } else { glyph::WIFI }, 17.0, gx, if one { cy - crate::widgets::ls(4.0) } else { cy }, color);
        if offline {
            offline_mark(ui, gx, if one { cy - crate::widgets::ls(4.0) } else { cy }, 17.0);
        }
        // Four signal bars under the glyph (1x1) or after the text (wider).
        if !ethernet {
            let bx = if one { gx - 9.0 } else { ui.at(r, r[2] - 26.0, 18.0) };
            let by = if one { cy + crate::widgets::ls(12.0) } else { cy + crate::widgets::ls(6.0) };
            for k in 0..4 {
                let h = 3.0 + k as f32 * 2.0;
                let c = if k < lit { bar_c } else { cx.theme.track };
                ui.quad(lucent_render::Quad::new(bx + k as f32 * 4.5, by - h, 3.0, h, c).radius(1.0));
            }
        }
        if !one {
            let x = 10.0 + 18.0 + 8.0;
            super::utility::two_lines(ui, r, x, r[2] - x - 34.0, &title, &sub);
        }
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(320.0)
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        let cx = ui.cx;
        let on = radio_state(cx, "wifi", &mut self.held);
        ui.label(cx.t("toggle.wifi"), 13.0, 600, ui.at(r, 0.0, r[2] - 44.0), r[2] - 44.0, r[1] + 10.0, Align::Start, cx.theme.text);
        if let Some(v) = on {
            if ui.toggle(ui.at(r, r[2] - 34.0, 34.0), r[1] + 10.0, v) {
                self.held = Some((!v, Instant::now()));
                ui.act(Act::Radio("wifi", !v));
            }
        }
        radio_list(ui, r, r[1] + 28.0, 0, on) - r[1]
    }

    fn needs(&self, _open: bool) -> &'static [Need] {
        // The list gives the network in use and its signal for the tile too.
        &[Need::Telemetry, Need::Wifi]
    }
}

/// The Wi-Fi networks (`i` 0) or Bluetooth devices (1) from `start` down, then « More settings »; the bottom y.
/// Shared by Quick Toggles and the Start menu's radio pills.
pub(super) fn radio_list(ui: &mut Ui, r: [f32; 4], start: f32, i: usize, on: Option<bool>) -> f32 {
        let cx = ui.cx;
        let (text_c, muted, faint) = (cx.theme.text, cx.theme.muted, cx.theme.faint);
        let mut y = start;
        let topic = if i == 0 { "wifi" } else { "bluetooth" };
        let v = cx.data.get(topic);
        if on == Some(false) {
            ui.label(cx.t(if i == 0 { "net.wifiOff" } else { "bt.off" }), 12.0, 400, r[0], r[2], y + 20.0, Align::Center, muted);
            y += 40.0;
        } else if let Some(e) = v.get("error").and_then(Value::as_str) {
            let msg = if e == "location" { cx.t("net.location") } else { e };
            ui.label(msg, 12.0, 400, r[0], r[2], y + 20.0, Align::Center, muted);
            y += 40.0;
        } else if v.as_array().is_some_and(Vec::is_empty) {
            ui.label(cx.t(if i == 0 { "net.empty" } else { "bt.empty" }), 12.0, 400, r[0], r[2], y + 20.0, Align::Center, muted);
            y += 40.0;
        } else if let Some(items) = v.as_array() {
            let rows = items.len().min(8);
            let list_h = rows as f32 * 36.0;
            ui.scroll(1, [r[0], y, r[2], list_h.min(36.0 * 6.0)], items.len() as f32 * 36.0, |ui, off| {
                for (k, it) in items.iter().enumerate() {
                    let ry = y + k as f32 * 36.0 - off;
                    let row = [r[0], ry, r[2], 34.0];
                    let name = if i == 0 { text(it, "ssid") } else { text(it, "name") };
                    let connected = flag(it, "connected");
                    if ui.row(row) {
                        if i == 0 && !connected {
                            ui.act(Act::WifiConnect(name.to_string()));
                        } else {
                            ui.act(Act::Open(if i == 0 { "ms-settings:network-wifi" } else { "ms-settings:bluetooth" }.into()));
                            ui.close_flyout = true;
                        }
                    }
                    let inner = [r[0] + 8.0, ry, r[2] - 16.0, 34.0];
                    let g = if i == 0 { glyph::WIFI } else { glyph::BLUETOOTH };
                    ui.glyph(g, 14.0, ui.at(inner, 0.0, 14.0) + 7.0, ry + 17.0, if connected { cx.theme.accent } else { muted });
                    let offline = i == 0 && connected && wifi_offline(cx);
                    let sub = if offline { cx.t("net.noInternet") } else if connected { cx.t("sysmenu.connected") } else if i == 0 && flag(it, "secured") { cx.t("net.secured") } else { "" };
                    let tw = inner[2] - 24.0;
                    let tx = ui.at(inner, 24.0, tw);
                    if sub.is_empty() {
                        ui.label(name, T, 600, tx, tw, ry + 17.0, Align::Start, text_c);
                    } else {
                        ui.label(name, T, 600, tx, tw, ry + 11.0, Align::Start, text_c);
                        ui.label(sub, TX, 400, tx, tw, ry + 25.0, Align::Start, if offline { AMBER } else { faint });
                    }
                }
            });
            y += list_h.min(36.0 * 6.0);
        } else {
            ui.label(cx.t("common.loading"), 12.0, 400, r[0], r[2], y + 20.0, Align::Center, muted);
            y += 40.0;
        }
        ui.hairline(r[0], y + 4.0, r[2]);
        let more = [r[0], y + 8.0, r[2], 28.0];
        if ui.row(more) {
            ui.act(Act::Open(if i == 0 { "ms-settings:network-wifi" } else { "ms-settings:bluetooth" }.into()));
            ui.close_flyout = true;
        }
        let label = if i == 0 { cx.tf("sysmenu.openSettings", &[("label", "Wi-Fi")]) } else { cx.t("bt.manage").to_string() };
        ui.label(&label, 12.0, 600, more[0] + 8.0, more[2] - 16.0, more[1] + 14.0, Align::Start, cx.theme.accent);
        y + 36.0
}

#[cfg(test)]
mod wifi_tests {
    use super::*;
    use crate::widgets::column;
    use serde_json::json;

    #[test]
    fn pending_click_ends_on_confirmation_or_timeout() {
        let mut held = Some((false, Instant::now()));
        assert_eq!(pending_state(None, &mut held, 15), Some(false));
        assert_eq!(pending_state(Some(true), &mut held, 15), Some(false));
        assert_eq!(pending_state(Some(false), &mut held, 15), Some(false));
        assert!(held.is_none());
        held = Some((true, Instant::now() - std::time::Duration::from_secs(3)));
        assert_eq!(pending_state(None, &mut held, 3), None);
        assert!(held.is_none());
    }

    /// No internet: the words on a wide tile, the amber mark on every tile, inside it; none with internet or on a cable.
    #[test]
    fn a_network_without_internet_is_marked() {
        let (settings, theme) = (Default::default(), crate::ui::theme::theme("obsidian", ""));
        for id in ["xs", "compact", "medium", "large"] {
            let size = crate::ui::theme::size(id);
            let parts = crate::widgets::CxParts { settings: &settings, theme: &theme, size: &size, lang: lucent_core::i18n::Lang::En, now: chrono::Local::now(), card_radius: 14.0, icons: &Default::default(), pictures: &Default::default() };
            for (kind, internet, marked) in [("wifi", json!(false), true), ("disconnected", json!(false), true), ("wifi", json!(true), false), ("wifi", json!(null), false), ("ethernet", json!(false), false)] {
                let mut data = crate::widgets::Data::default();
                data.apply("telemetry:sample", json!({ "networkType": kind, "internet": internet, "radios": { "wifi": true } }));
                data.apply("wifi", json!([{ "ssid": "Home", "signal": 80, "connected": true }]));
                let cx = parts.cx(&data, "i");
                let amber = lucent_render::Quad::new(0.0, 0.0, 1.0, 1.0, AMBER).fill;
                for span in [Span::One, Span::Two] {
                    let r = [50.0, 50.0, if span == Span::One { 46.0 } else { 150.0 }, crate::widgets::tile_height(&size)];
                    let mut p = crate::ui::paint::Painter::new(1.0, (400.0, 300.0));
                    let mut m = column::tests::Segoe;
                    let (mut input, mut acts) = (Default::default(), Vec::new());
                    let mut ui = Ui::new(&mut p, &mut m, &mut input, &mut acts, &cx, 1.0);
                    Wifi::default().tile(&mut ui, r, span);
                    let marks: Vec<_> = p.quads.iter().filter(|q| q.fill == amber).map(|q| q.rect).collect();
                    assert_eq!(!marks.is_empty(), marked, "{id} {kind} {internet} {span:?}");
                    assert!(marks.iter().all(|q| q[0] >= r[0] && q[1] >= r[1] && q[0] + q[2] <= r[0] + r[2] && q[1] + q[3] <= r[1] + r[3]), "{id} {span:?}: {marks:?} in {r:?}");
                    let words = p.texts.iter().any(|t| t.text.contains("No internet"));
                    assert_eq!(words, marked && span == Span::Two, "{id} {kind} {span:?}");
                }
            }
        }
    }
}
