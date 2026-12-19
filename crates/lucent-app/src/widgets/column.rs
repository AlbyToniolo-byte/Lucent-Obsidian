//! Tiles on a left / right bar. The column is one narrow tile wide, so a tile stacks what it shows side by side on a
//! top / bottom bar (the icon over its reading), and a widget with more to show grows down the column instead of along
//! the strip: `DockWidget::side_height`, squeezed back to one cell when the whole column would not fit the screen.
//! A widget knows it is there by `Ui::side` (its stored size); `span` is `One` then.

use lucent_render::Rgba;

use super::tile_height;
use super::ui::Ui;
use crate::ui::paint::Align;
use crate::ui::theme::Size;

/// Every tile's width on a side bar (the medium bar's 56 px, scaled with its text): one clean column.
pub fn width(size: &Size) -> f32 {
    (56.0 * size.font / 13.0).round()
}

fn icon(size: &Size) -> f32 {
    size.font * 1.25
}

/// The reading's font: a step over the small text, it is the only text of the tile.
fn font(size: &Size) -> f32 {
    size.small + 1.0
}

/// Height of one text line of a stacked tile.
pub fn line(size: &Size) -> f32 {
    font(size) * 1.3
}

/// Height of one « icon over reading » cell.
pub fn cell(size: &Size) -> f32 {
    (icon(size) + 2.0 + line(size) + 4.0).max(tile_height(size)).round()
}

/// Height of one « charge ring over reading » cell.
pub fn ring_cell(size: &Size) -> f32 {
    (super::ring_size(size) + 3.0 + font(size) * 0.95 + 10.0).round()
}

/// Height of a two-column grid of `n` buttons.
pub fn grid_height(n: usize) -> f32 {
    n.div_ceil(2) as f32 * 30.0 + 6.0
}

/// Button `i` of `n` in a two-column grid filling `r` (an odd last one takes its whole row).
pub fn grid(ui: &Ui, r: [f32; 4], i: usize, n: usize) -> [f32; 4] {
    const PAD: f32 = 4.0;
    const GAP: f32 = 2.0;
    let rows = n.div_ceil(2).max(1) as f32;
    let (w, h) = ((r[2] - 2.0 * PAD - GAP) / 2.0, (r[3] - 2.0 * PAD - (rows - 1.0) * GAP) / rows);
    let w = if i + 1 == n && n % 2 == 1 { r[2] - 2.0 * PAD } else { w };
    let off = if i % 2 == 0 { PAD } else { PAD + w + GAP };
    [ui.at(r, off, w), r[1] + PAD + (i / 2) as f32 * (h + GAP), w, h]
}

/// Row `i` of `n` equal ones in `r`.
pub fn row(r: [f32; 4], i: usize, n: usize) -> [f32; 4] {
    let h = r[3] / n.max(1) as f32;
    [r[0], r[1] + i as f32 * h, r[2], h]
}

impl Ui<'_> {
    /// `text` centred across `r` on `cy`, shrunk to fit it (then ellipsized, under 8 px).
    pub fn fit(&mut self, text: &str, size: f32, weight: u16, r: [f32; 4], cy: f32, color: Rgba) {
        let room = r[2] - 6.0;
        let w = self.measure(text, size, weight);
        let size = if w > room { (size * room / w * 0.98).max(8.0) } else { size };
        self.label_ltr(text, size, weight, r[0] + 3.0, room, cy, Align::Center, color);
    }

    /// The reading of a stacked tile under the place of its icon, which the caller draws: its centre and size.
    pub fn stacked(&mut self, r: [f32; 4], value: &str, color: Rgba) -> (f32, f32, f32) {
        self.stacked_under(r, icon(self.cx.size), value, color)
    }

    /// The same under a charge ring, smaller when the column is squeezed.
    pub fn stacked_ring(&mut self, r: [f32; 4], value: &str, color: Rgba) -> (f32, f32, f32) {
        let size = self.cx.size;
        let room = r[3] - font(size) * 0.95 - 3.0 - 4.0;
        self.stacked_under(r, super::ring_size(size).min(room), value, color)
    }

    fn stacked_under(&mut self, r: [f32; 4], s: f32, value: &str, color: Rgba) -> (f32, f32, f32) {
        let size = self.cx.size;
        // Centred by what is seen: the digits, not their line box.
        let digits = font(size) * 0.95;
        let top = r[1] + (r[3] - s - 3.0 - digits) / 2.0;
        self.fit(value, font(size), 600, r, top + s + 3.0 + digits / 2.0, color);
        (r[0] + r[2] / 2.0, top + s / 2.0, s)
    }

    pub fn stacked_glyph(&mut self, r: [f32; 4], g: char, tint: Rgba, value: &str, color: Rgba) {
        let (x, y, s) = self.stacked(r, value, color);
        self.glyph(g, s, x, y, tint);
    }

    /// The same under a provider's brand tile; returns its rect.
    pub fn stacked_brand(&mut self, r: [f32; 4], id: &str, value: &str, color: Rgba) -> [f32; 4] {
        let (x, y, s) = self.stacked(r, value, color);
        let s = s + 2.0;
        super::brand::brand(self, id, x - s / 2.0, y - s / 2.0, s);
        [x - s / 2.0, y - s / 2.0, s, s]
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::super::{Data, KNOWN, Span, Widgets, make};
    use super::*;

    /// About as wide as Segoe UI.
    pub(crate) struct Segoe;
    impl crate::dock::Measure for Segoe {
        fn measure(&mut self, text: &str, style: lucent_render::TextStyle) -> [f32; 2] {
            let em: f32 = if style.icons { text.chars().count() as f32 } else { text.chars().map(|c| if ".,:;|il '!".contains(c) { 0.26 } else if "mwMW%@".contains(c) { 0.83 } else { 0.55 }).sum() };
            [em * style.size, style.size * 1.33]
        }
        fn has_icons(&self) -> bool {
            true
        }
    }

    /// Long, ordinary readings for every widget.
    pub(crate) fn sample() -> Data {
        let mut d = Data::default();
        let at = |h: i64| (chrono::Local::now() + chrono::Duration::minutes(h * 60 + 20)).to_rfc3339();
        for (topic, v) in [
            ("telemetry:sample", json!({ "cpuPercent": 100, "gpuPercent": 100, "ramUsedGb": 28.8, "ramTotalGb": 32, "cpuTempC": 100, "netDownBps": 999.9 * 1048576.0, "netUpBps": 88.8 * 1048576.0, "batteryPercent": 100, "diskFreeGb": 888.8, "diskTotalGb": 1800, "keyboardLayout": "ITA", "networkType": "wifi" })),
            ("audio:state", json!({ "available": true, "muted": false, "volume": 100 })),
            ("brightness", json!([{ "id": "a", "name": "A", "percent": 100, "value": 100, "brightness": 100 }])),
            ("mic", json!({ "available": true, "muted": false, "inUse": ["Teams"], "level": 0.7 })),
            ("media:state", json!({ "available": true, "title": "A long song title", "artist": "Somebody", "status": "Playing", "canNext": true, "canPrevious": true, "canSeek": true, "durationMs": 200000 })),
            ("screen-time", json!({ "totalSeconds": 40000 })),
            ("batteries", json!([{ "name": "Mouse", "kind": "mouse", "battery": 100 }, { "name": "Pods", "kind": "headset", "battery": 9 }])),
            ("desktops", json!({ "names": ["", "", ""], "current": 1 })),
            ("shelf", json!([{ "path": "a" }, { "path": "b" }])),
            ("top", json!({ "cpu": [{ "name": "Visual Studio Code", "percent": 88 }], "memory": [{ "name": "Visual Studio Code", "bytes": 8.8e9 }] })),
            ("notifications", json!({ "notes": [{ "app": "Mail", "title": "Hello" }] })),
            ("tapo", json!({ "on": true, "brightness": 100, "hue": 200, "saturation": 90, "kelvin": 0 })),
            ("sun", json!({ "today": { "sunrise": 1, "sunset": 4102444800000i64 } })),
        ] {
            d.apply(topic, v);
        }
        for (id, data) in [
            ("claude", json!({ "tiers": [{ "key": "session", "percent": 100 }] })),
            ("weather", json!({ "current": -10, "code": 61, "city": "Padova", "isDay": true })),
            ("calendar", json!({ "events": [{ "title": "Meeting", "start": at(0), "end": at(1) }, { "title": "Call", "start": at(2), "end": at(3) }] })),
            ("github", json!({ "login": "x", "notifications": 12, "weeks": (0..30).map(|w| (0..7).map(|k| (w * k) % 9).collect::<Vec<_>>()).collect::<Vec<_>>() })),
            ("gmail", json!({ "unread": 1234 })),
            ("youtube", json!({ "handle": "x", "followers": 123456 })),
            ("leetcode", json!({ "solved": 1234, "streak": 12 })),
            ("api_counter", json!({ "value": 1234567 })),
            ("stripe", json!({ "total30d": 123456, "currency": "EUR", "daily": [1, 2, 3] })),
            ("steam", json!({ "friends": [] })),
        ] {
            d.apply("provider:update", json!({ "id": id, "status": "ok", "data": data }));
        }
        d
    }

    /// Every widget, at every bar size, as tall as it asks and squeezed into one cell: nothing leaves its tile.
    #[test]
    fn side_tiles_keep_their_content_inside() {
        let mut out = Vec::new();
        for (size_id, position) in [("xs", "left"), ("compact", "right"), ("medium", "left"), ("large", "right")] {
            let size = crate::ui::theme::size(size_id);
            let settings = lucent_core::storage::settings::Settings { position: position.into(), ..Default::default() };
            let theme = crate::ui::theme::theme("obsidian", "");
            for lang in [lucent_core::i18n::Lang::It, lucent_core::i18n::Lang::Ar] {
                let parts = super::super::CxParts { settings: &settings, theme: &theme, size: &size, lang, now: chrono::Local::now(), card_radius: 14.0, icons: &Default::default(), pictures: &Default::default() };
                for (data, &(id, span)) in [sample(), Data::default()].iter().flat_map(|d| KNOWN.iter().map(move |k| (d, k))) {
                    let Some(mut w) = make(id) else { continue };
                    let cx = parts.cx(data, "i");
                    let span = Span::parse(span).unwrap();
                    let tall = w.side_height(&cx, span, cell(&size));
                    assert!(tall > 0.0 && tall < 400.0, "{id}: {tall}");
                    for h in [tall, tile_height(&size)] {
                        let r = [100.0, 100.0, width(&size), h];
                        let mut p = crate::ui::paint::Painter::new(1.0, (400.0, 600.0));
                        let (mut m, mut input, mut acts) = (Segoe, Default::default(), Vec::new());
                        let mut ui = Ui::new(&mut p, &mut m, &mut input, &mut acts, &cx, 1.0);
                        ui.side = Some(span);
                        w.tile(&mut ui, r, Span::One);
                        let mut inside = |b: [f32; 4], what: &str| {
                            let m = 2.5;
                            let ok = b[0] >= r[0] - m && b[1] >= r[1] - m && b[0] + b[2] <= r[0] + r[2] + m && b[1] + b[3] <= r[1] + h + m;
                            if !ok {
                                out.push(format!("{id} {size_id} {lang:?}: {what} {b:?} outside {r:?}"));
                            }
                        };
                        for q in &p.quads {
                            inside(q.rect, "shape");
                        }
                        for t in &p.texts {
                            let [tw, _] = crate::dock::Measure::measure(&mut Segoe, &t.text, t.style);
                            // The line box has room above and below the digits.
                            inside([t.x, t.y + t.style.size * 0.33, tw, t.style.size * 0.7], &t.text);
                        }
                    }
                }
            }
        }
        assert!(out.is_empty(), "{}", out.join("\n"));
    }

    #[test]
    fn a_side_bar_gives_every_tile_the_same_width() {
        let items = super::super::layout(None, &[]);
        let mut w = Widgets::new(items);
        w.data = sample();
        w.side = true;
        let (settings, size) = (Default::default(), crate::ui::theme::size("medium"));
        let theme = crate::ui::theme::theme("obsidian", "");
        let parts = super::super::CxParts { settings: &settings, theme: &theme, size: &size, lang: lucent_core::i18n::Lang::En, now: chrono::Local::now(), card_radius: 14.0, icons: &Default::default(), pictures: &Default::default() };
        w.measure(&parts, &mut Segoe);
        assert!(w.widths.iter().all(|&x| x == 0.0 || x == 56.0), "{:?}", w.widths);
        assert_eq!(w.heights.len(), w.widths.len());
        w.side = false;
        w.measure(&parts, &mut Segoe);
        assert!(w.heights.is_empty());
    }
}
