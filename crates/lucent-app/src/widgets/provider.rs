//! What every HTTPS-provider widget shares (`useProvider` + `ProviderState`): the provider's data once it has
//! some, else a tile saying it is loading, failed or needs setting up.

use serde_json::Value;

use super::data::text;
use super::ui::{AMBER, Ui, glyph};
use super::{Act, Cx, Span};
use crate::ui::paint::Align;

pub struct View<'a> {
    pub status: &'a str,
    pub data: Option<&'a Value>,
    pub error: Option<&'a str>,
}

pub fn view<'a>(cx: &Cx<'a>, id: &str) -> View<'a> {
    let r = cx.data.provider(id);
    if r.is_null() {
        return View { status: "loading", data: None, error: None };
    }
    View { status: text(r, "status"), data: r.get("data").filter(|d| !d.is_null()), error: r.get("error").and_then(Value::as_str) }
}

/// What a provider tile shows at its start: a Fluent icon or the provider's brand tile.
#[derive(Clone, Copy)]
pub enum Mark<'a> {
    Glyph(char),
    Brand(&'a str),
}

impl View<'_> {
    /// Simulation mode (`isSample` in the WebView): sample data, sample titles.
    pub fn sample(&self) -> bool {
        self.status == "simulated"
    }
}

/// Data and simulation flag, or draw the provider's status in place of its tile.
pub fn brand_data<'a>(ui: &mut Ui<'a>, r: [f32; 4], span: Span, id: &str, name: &str) -> Option<(&'a Value, bool)> {
    let v = view(ui.cx, id);
    if let Some(data) = v.data {
        return Some((data, v.sample()));
    }
    state_tile(ui, r, span, id, Mark::Brand(id), name, &v);
    None
}

/// The unconfigured / error / loading tile. A click on an error tile refetches.
// shortcut: « Set up » cannot open Settings yet (the Settings window is Step 3b); the click refetches instead.
pub fn state_tile(ui: &mut Ui, r: [f32; 4], span: Span, id: &str, mark: Mark, name: &str, v: &View) {
    let cx = ui.cx;
    let loading = v.status == "loading";
    if ui.card(r, !loading) {
        ui.act(Act::Refresh(id.to_string()));
    }
    let cy = r[1] + r[3] / 2.0;
    let (text_c, muted) = (cx.theme.text, cx.theme.muted);
    if ui.side.is_some() {
        let (line, c) = match v.status {
            "loading" => ("…", muted),
            "error" => ("!", AMBER),
            _ => (cx.t("common.setup"), muted),
        };
        match mark {
            Mark::Glyph(g) => ui.stacked_glyph(r, g, text_c, line, c),
            Mark::Brand(b) => {
                ui.stacked_brand(r, b, line, c);
            }
        }
        return;
    }
    let gs = match mark {
        Mark::Glyph(g) => {
            ui.glyph(g, 18.0, ui.at(r, 10.0, 18.0) + 9.0, cy, text_c);
            18.0
        }
        Mark::Brand(b) => {
            let s = 22.0_f32.min(r[3] - 8.0);
            super::brand::brand(ui, b, ui.at(r, 10.0, s), cy - s / 2.0, s);
            s
        }
    };
    let x = 10.0 + gs + 8.0;
    let w = r[2] - x - 8.0;
    if span == Span::One {
        return;
    }
    ui.label(name, cx.size.font, 600, ui.at(r, x, w), w, cy - crate::widgets::ls(7.0), Align::Start, text_c);
    let y = cy + crate::widgets::ls(8.0);
    let (line, color, offset) = match v.status {
        "loading" => (cx.t("common.loading"), muted, 0.0),
        "error" => {
            ui.glyph(glyph::FLAG, 9.0, ui.at(r, x, 10.0) + 5.0, y, AMBER);
            (v.error.unwrap_or(cx.t("common.error")), AMBER, 14.0)
        }
        _ => (cx.t("common.setup"), muted, 0.0),
    };
    ui.label(line, cx.size.small, 400, ui.at(r, x + offset, w - offset), w - offset, y, Align::Start, color);
}

/// One line of differently coloured parts from `x` (offset from the reading start of `r`) within `w`, centred on `cy`;
/// a part that does not fit is ellipsized and the rest dropped.
#[allow(clippy::too_many_arguments)]
pub fn parts(ui: &mut Ui, r: [f32; 4], x: f32, w: f32, cy: f32, size: f32, weight: u16, parts: &[(&str, lucent_render::Rgba)]) {
    let space = ui.measure(" ", size, weight);
    let mut off = 0.0;
    for (t, c) in parts {
        let room = w - off;
        if room <= 1.0 {
            break;
        }
        off += ui.label(t, size, weight, ui.at(r, x + off, room), room, cy, Align::Start, *c) + space;
    }
}

/// The provider's brand tile at the reading start of `r`, `s` px, vertically centred; returns the offset after it.
pub fn mark(ui: &mut Ui, r: [f32; 4], id: &str, s: f32) -> f32 {
    super::brand::brand(ui, id, ui.at(r, 10.0, s), r[1] + (r[3] - s) / 2.0, s);
    10.0 + s + 8.0
}

/// A count badge (`-end-1.5 -top-1.5`) on the top end corner of a `s` px mark at offset 10.
pub fn badge(ui: &mut Ui, r: [f32; 4], s: f32, label: &str, fill: lucent_render::Rgba) {
    let bw = (ui.measure(label, 9.0, 700) + 8.0).max(15.0);
    let top = r[1] + (r[3] - s) / 2.0 - 6.0;
    let x = ui.at(r, 10.0 + s + 6.0 - bw, bw);
    ui.quad(lucent_render::Quad::new(x, top, bw, 15.0, fill).radius(7.5));
    ui.label_ltr(label, 9.0, 700, x, bw, top + 7.5, Align::Center, [1.0; 4]);
}
