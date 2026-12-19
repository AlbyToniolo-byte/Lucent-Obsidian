//! « Amis Steam »: friends online and in game (SteamWidget.tsx; data from core `api_poller::fetch_steam`, which only
//! reads the Steam Web API: it never signs the user in). Favourites and « only favourites » are kept in the note
//! `steam:favorites`, the same JSON as the WebView app; offline friends stay folded until asked for.
//! Avatars come as data URLs (the provider downloads them) and load as icon layers; initials stand in until then.

use lucent_render::{Quad, Rgba};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::data::{list, text};
use super::provider::{self, Mark};
use super::ui::{Ui, glyph};
use super::{Act, Cx, DockWidget, Need, Span};
use crate::ui::paint::Align;
use crate::ui::theme::rgba;

pub fn make(id: &str) -> Option<Box<dyn DockWidget>> {
    (id == "steam").then(|| Box::new(Steam::default()) as Box<dyn DockWidget>)
}

const NOTE: &str = "steam:favorites";
const BLUE: Rgba = rgba(0x57, 0xCB, 0xDE, 1.0);
const GREEN: Rgba = rgba(0x90, 0xBA, 0x3C, 1.0);
const STAR: Rgba = rgba(0xFF, 0xC4, 0x00, 1.0);
const ROW_H: f32 = 40.0;
const FLYOUT_W: f32 = 290.0;

#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Config {
    favorites: Vec<String>,
    only_favorites: bool,
}

/// The friends shown (online, offline) and whether the favourites filter applies: « only favourites » with none
/// picked yet shows everyone, so there is someone to star.
fn split<'a>(friends: &'a [Value], c: &Config) -> (Vec<&'a Value>, Vec<&'a Value>, bool) {
    let only = c.only_favorites && !c.favorites.is_empty();
    let pool = friends.iter().filter(|f| !only || c.favorites.iter().any(|id| id == text(f, "id")));
    let (offline, online) = pool.partition(|f| text(f, "state") == "offline");
    (online, offline, only)
}

/// Steam's own colours: in game green, online blue, away / busy faded blue.
fn state_color(f: &Value) -> Rgba {
    match text(f, "state") {
        "offline" => rgba(0x6B, 0x6F, 0x78, 1.0),
        _ if f["game"].is_string() => GREEN,
        "online" => BLUE,
        _ => rgba(0x57, 0xCB, 0xDE, 0.5),
    }
}

fn state_label(cx: &Cx, f: &Value) -> String {
    if let Some(g) = f["game"].as_str() {
        return g.to_string();
    }
    cx.t(match text(f, "state") {
        "offline" => "steam.state.offline",
        "busy" => "steam.state.busy",
        "away" => "steam.state.away",
        _ => "steam.state.online",
    })
    .to_string()
}

fn fade(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}

/// The friend's picture (else initial) on a rounded square, and the state dot on its bottom end corner.
fn avatar(ui: &mut Ui, f: &Value, x: f32, y: f32, s: f32, a: f32) {
    let src = text(f, "avatar");
    if !src.is_empty() {
        ui.icons.push(src.to_string());
    }
    if let Some(layer) = ui.cx.icons.peek(src).filter(|_| !src.is_empty()) {
        ui.quad(Quad::new(x, y, s, s, [0.0; 4]).radius(5.0).icon(layer).opacity(a));
    } else {
        let (bg, ink) = (ui.t().card_hover, ui.t().text);
        ui.quad(Quad::new(x, y, s, s, fade(bg, a)).radius(5.0));
        let initial: String = text(f, "name").chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        ui.label_ltr(&initial, s * 0.45, 700, x, s, y + s / 2.0, Align::Center, fade(ink, a));
    }
    let d = s * 0.36;
    let dx = if ui.cx.rtl { x - d * 0.15 } else { x + s - d * 0.85 };
    ui.quad(Quad::new(dx, y + s - d * 0.85, d, d, fade(state_color(f), a)).radius(d / 2.0).border(2.0, rgba(20, 22, 30, 0.9)));
}

#[derive(Default)]
struct Steam {
    asked: bool,
    raw: Option<String>,
    config: Config,
    show_offline: bool,
}

impl Steam {
    fn sync(&mut self, ui: &mut Ui) {
        if !self.asked {
            self.asked = true;
            ui.act(Act::LoadNote(NOTE.into()));
        }
        if let Some(raw) = ui.cx.data.get(&format!("note:{NOTE}")).as_str() {
            if self.raw.as_deref() != Some(raw) {
                self.raw = Some(raw.to_string());
                self.config = serde_json::from_str(raw).unwrap_or_default();
            }
        }
    }

    fn save(&mut self, ui: &mut Ui, config: Config) {
        let text = serde_json::to_string(&config).unwrap_or_default();
        ui.act(Act::NoteSave(NOTE.into(), text.clone()));
        self.raw = Some(text);
        self.config = config;
    }
}

impl DockWidget for Steam {
    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        self.sync(ui);
        let cx = ui.cx;
        let v = provider::view(cx, "steam");
        let Some(d) = v.data else {
            provider::state_tile(ui, r, span, "steam", Mark::Brand("steam"), "Steam", &v);
            return;
        };
        if ui.card(r, true) {
            ui.toggle_flyout = true;
        }
        let (online, _, _) = split(list(d, "friends"), &self.config);
        let playing: Vec<&&Value> = online.iter().filter(|f| f["game"].is_string()).collect();
        let n = online.len().to_string();
        let count_c = if online.is_empty() { cx.theme.text } else { BLUE };
        let cy = r[1] + r[3] / 2.0;
        if ui.side.is_some() {
            ui.stacked_brand(r, "steam", &n, count_c);
            return;
        }
        let x = provider::mark(ui, r, "steam", 22.0);
        if span == Span::One {
            let w = r[2] - x - 8.0;
            ui.label_ltr(&n, cx.size.font + 3.0, 600, ui.at(r, x, w), w, cy, if cx.rtl { Align::End } else { Align::Start }, count_c);
            return;
        }
        let shown = online.len().min(if span == Span::Three { 6 } else { 3 });
        let faces = shown as f32 * 24.0;
        let w = r[2] - x - 10.0 - if shown > 0 { faces + 6.0 } else { 0.0 };
        ui.label(&cx.tf("steam.online", &[("count", &n)]), cx.size.font, 600, ui.at(r, x, w), w, cy - crate::widgets::ls(7.0), Align::Start, count_c);
        let (sub, sub_c) = match playing.as_slice() {
            [one] => (text(one, "game").to_string(), GREEN),
            [] if online.is_empty() => (cx.t("steam.nobody").to_string(), cx.theme.muted),
            [] => (cx.t("steam.nobodyPlaying").to_string(), cx.theme.muted),
            many => (cx.tf("steam.playing", &[("count", &many.len().to_string())]), GREEN),
        };
        ui.label(&sub, cx.size.small, 400, ui.at(r, x, w), w, cy + crate::widgets::ls(8.0), Align::Start, sub_c);
        for (i, f) in online.iter().take(shown).enumerate() {
            let fx = ui.at(r, r[2] - 10.0 - faces + i as f32 * 24.0, 22.0);
            avatar(ui, f, fx, cy - 11.0, 22.0, 1.0);
        }
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(FLYOUT_W)
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        self.sync(ui);
        let cx = ui.cx;
        let Some(d) = provider::view(cx, "steam").data else { return 0.0 };
        let (online, offline, only) = split(list(d, "friends"), &self.config);
        let (text_c, muted, faint) = (cx.theme.text, cx.theme.muted, cx.theme.faint);
        let mut y = r[1];

        // Header: the title and the « Favourites » filter pill.
        let on = self.config.only_favorites;
        let label = cx.t("steam.onlyFavorites");
        let pw = ui.measure(label, 11.0, 600) + 34.0;
        let pill = [ui.at(r, r[2] - pw, pw), y + 1.0, pw, 22.0];
        ui.label(cx.t("widget.steam.name"), cx.size.font, 600, ui.at(r, 4.0, r[2] - pw - 8.0), r[2] - pw - 8.0, y + 12.0, Align::Start, text_c);
        let fill = if on { rgba(0xFF, 0xC4, 0x00, 0.18) } else if ui.hovered(pill) { cx.theme.card_hover } else { cx.theme.track };
        ui.quad(Quad::new(pill[0], pill[1], pill[2], pill[3], fill).radius(11.0));
        let ink = if on { STAR } else { text_c };
        ui.glyph(if on { glyph::STAR_FILL } else { glyph::STAR }, 11.0, ui.at(pill, 14.0, 0.0), y + 12.0, ink);
        ui.label(label, 11.0, 600, ui.at(pill, 26.0, pw - 30.0), pw - 30.0, y + 12.0, Align::Start, ink);
        if ui.clicked(pill) {
            let c = Config { only_favorites: !on, ..self.config.clone() };
            self.save(ui, c);
        }
        y += 30.0;
        if on && !only {
            y += ui.wrapped(cx.t("steam.pickFavorites"), cx.size.small, 400, r[0] + 8.0, r[2] - 16.0, y, 15.0, muted) + 4.0;
        }

        let listed: Vec<&Value> = if self.show_offline { online.iter().chain(offline.iter()).copied().collect() } else { online.clone() };
        if listed.is_empty() {
            ui.label(cx.t("steam.nobody"), 12.0, 400, ui.at(r, 8.0, r[2] - 16.0), r[2] - 16.0, y + 14.0, Align::Start, muted);
            y += 28.0;
        } else {
            let content = listed.len() as f32 * ROW_H;
            let view = [r[0], y, r[2], content.min(ROW_H * 9.5)];
            let mut toggle: Option<String> = None;
            ui.scroll(1, view, content, |ui, off| {
                for (i, f) in listed.iter().enumerate() {
                    let top = view[1] - off + i as f32 * ROW_H;
                    if top + ROW_H < view[1] || top > view[1] + view[3] {
                        continue;
                    }
                    let id = text(f, "id");
                    let fav = self.config.favorites.iter().any(|x| x == id);
                    let a = if text(f, "state") == "offline" { 0.55 } else { 1.0 };
                    let star = [ui.at(view, view[2] - 32.0, 28.0), top + 6.0, 28.0, 28.0];
                    let row = [ui.at(view, 0.0, view[2] - 36.0), top + 2.0, view[2] - 36.0, ROW_H - 4.0];
                    if ui.row(row) {
                        ui.act(Act::OpenTarget(format!("steam://friends/message/{id}")));
                        ui.close_flyout = true;
                    }
                    avatar(ui, f, ui.at(view, 8.0, 28.0), top + 6.0, 28.0, a);
                    let (tx, tw) = (46.0, view[2] - 46.0 - 40.0);
                    ui.label(text(f, "name"), 12.5, 600, ui.at(view, tx, tw), tw, top + 13.0, Align::Start, fade(text_c, a));
                    let sc = if a < 1.0 { fade(muted, a) } else { state_color(f) };
                    ui.label(&state_label(cx, f), cx.size.small, 400, ui.at(view, tx, tw), tw, top + 27.0, Align::Start, sc);
                    let (g, c) = if fav { (glyph::STAR_FILL, STAR) } else { (glyph::STAR, fade(text_c, 0.5)) };
                    if ui.icon_button(star, g, 14.0, c, None) {
                        toggle = Some(id.to_string());
                    }
                }
            });
            if let Some(id) = toggle {
                let mut c = self.config.clone();
                if c.favorites.contains(&id) {
                    c.favorites.retain(|x| *x != id);
                } else {
                    c.favorites.push(id);
                }
                self.save(ui, c);
            }
            y += view[3];
        }

        if !offline.is_empty() {
            let row = [r[0], y + 2.0, r[2], 24.0];
            if ui.row(row) {
                self.show_offline = !self.show_offline;
            }
            let line = if self.show_offline { cx.t("steam.hideOffline").to_string() } else { cx.tf("steam.offline", &[("count", &offline.len().to_string())]) };
            ui.label(&line, cx.size.small, 400, ui.at(r, 8.0, r[2] - 16.0), r[2] - 16.0, y + 14.0, Align::Start, faint);
            y += 28.0;
        }
        y - r[1]
    }

    fn needs(&self, _open: bool) -> Vec<Need> {
        vec![Need::Providers]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn favourites_filter_and_offline_split() {
        let friends = [
            json!({ "id": "1", "name": "Marco", "state": "online", "game": "Elden Ring" }),
            json!({ "id": "2", "name": "Sara", "state": "away", "game": null }),
            json!({ "id": "3", "name": "Paolo", "state": "offline", "game": null }),
        ];
        let ids = |v: &[&Value]| v.iter().map(|f| text(f, "id").to_string()).collect::<Vec<_>>();
        let (on, off, only) = split(&friends, &Config::default());
        assert_eq!((ids(&on), ids(&off), only), (vec!["1".to_string(), "2".to_string()], vec!["3".to_string()], false));
        // « Only favourites » with none picked shows everyone.
        let (on, _, only) = split(&friends, &Config { favorites: vec![], only_favorites: true });
        assert_eq!((on.len(), only), (2, false));
        let (on, off, only) = split(&friends, &Config { favorites: vec!["3".into(), "2".into()], only_favorites: true });
        assert_eq!((ids(&on), ids(&off), only), (vec!["2".to_string()], vec!["3".to_string()], true));
    }

    #[test]
    fn the_note_reads_the_webview_json() {
        let c: Config = serde_json::from_str(r#"{"favorites":["76561"],"onlyFavorites":true}"#).unwrap();
        assert_eq!(c, Config { favorites: vec!["76561".into()], only_favorites: true });
        assert_eq!(serde_json::to_string(&c).unwrap(), r#"{"favorites":["76561"],"onlyFavorites":true}"#);
        assert_eq!(serde_json::from_str::<Config>("{}").unwrap(), Config::default());
    }
}
