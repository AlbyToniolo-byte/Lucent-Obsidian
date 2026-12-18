//! Integrated launcher (SearchWidget.tsx): installed apps (lucent-core `app_search`), typed local paths, a URL,
//! power commands (Lock / Sleep / Restart / Shut down / New desktop; Restart and Shut down need a second Enter) and
//! a web search row. « #text » lists only clipboard texts (Enter pastes), « > ipconfig » runs the line in a Command
//! Prompt that stays open (Ctrl+Shift+Enter: as administrator), « timer 10m » and « remind 18:00 text » schedule a
//! Windows notification. ↑ / ↓ select · Enter opens · Esc closes. The open flyout takes the keyboard (`wants_focus`:
//! the dock window drops WS_EX_NOACTIVATE while it is open). Open windows are found by their title, and « kill » lists the
//! apps that stopped responding (a second Enter ends one).

use chrono::{DateTime, Local};
use lucent_core::win32::app_search::fold;
use lucent_core::win32::power::PowerAction;
use serde_json::Value;

use super::answer::{self, Answer};
use super::data::{flag, list, text};
use super::caret::{self, Caret};
use super::search_history::{self, Target};
use super::say::{self, Say};
use super::ui::{KeyIn, RED, Ui, glyph};
use crate::dock::Button;
use super::{Act, Cx, DockWidget, Need, Span, span_width};
use crate::dock::Measure;
use crate::ui::paint::Align;
use crate::ui::theme::{Size, with_alpha};

pub fn make(id: &str) -> Option<Box<dyn DockWidget>> {
    (id == "search").then(|| Box::new(Search::default()) as Box<dyn DockWidget>)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmd {
    Power(PowerAction),
    NewDesktop,
}

impl Cmd {
    fn act(self) -> Act {
        match self {
            Cmd::Power(p) => Act::Power(p),
            Cmd::NewDesktop => Act::NewDesktop,
        }
    }
}

const ACTIONS: &[(Cmd, &str, char, &[&str])] = &[
    (Cmd::Power(PowerAction::Lock), "sysmenu.lock", '\u{E72E}', &["lock", "verrouiller", "bloquear", "sperren", "kilitle", "blocca", "vergrendelen"]),
    (Cmd::Power(PowerAction::Sleep), "sysmenu.sleep", glyph::MOON, &["sleep", "veille", "suspend", "suspendre", "energiesparen", "uyku", "slaapstand"]),
    (Cmd::Power(PowerAction::Restart), "sysmenu.restart", glyph::REFRESH, &["restart", "reboot", "redémarrer", "reiniciar", "neu starten", "riavvia", "opnieuw opstarten", "herstarten"]),
    (Cmd::Power(PowerAction::Shutdown), "sysmenu.shutdown", glyph::POWER, &["shutdown", "shut down", "power off", "éteindre", "arrêter", "apagar", "herunterfahren", "spegni", "afsluiten", "uitschakelen"]),
    (Cmd::NewDesktop, "palette.newDesktop", glyph::DESKTOPS, &["new desktop", "nouveau bureau", "virtual desktop", "bureau virtuel", "nuevo escritorio", "nieuw bureaublad"]),
];

/// Words that list the apps that stopped responding.
const KILL_WORDS: &[&str] = &[
    "kill", "end task", "not responding", "unresponsive", "frozen", "ne répond pas", "tuer", "fin de tâche", "bloqué", "termina attività", "non risponde", "bloccata", "bloccato",
    "no responde", "finalizar tarea", "reagiert nicht", "task beenden", "não responde", "taak beëindigen", "reageert niet", "vastgelopen", "nie odpowiada", "не отвечает",
];

pub(super) fn kill_word(q: &str) -> bool {
    matches_word(q, KILL_WORDS)
}

/// A command word matches from 3 letters on, either way round (« redém » and « redémarrer maintenant »).
fn matches_word(q: &str, words: &[&str]) -> bool {
    let q = fold(q);
    q.chars().count() >= 3 && words.iter().any(|w| {
        let f = fold(w);
        f.starts_with(&q) || q.starts_with(&f)
    })
}

/// `C:\…`, `C:`, `d:/…`, `~\…`, `%VAR%…` (network shares are not listed).
fn looks_like_path(q: &str) -> bool {
    let b = q.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'\\' || b[2] == b'/')) || q.starts_with('~') || q.starts_with('%')
}

/// `example.com`, `https://a.b/c` (no spaces, a dot-separated host).
fn looks_like_url(q: &str) -> bool {
    if q.is_empty() || q.contains(' ') {
        return false;
    }
    let rest = q.strip_prefix("https://").or_else(|| q.strip_prefix("http://")).unwrap_or(q);
    let host = rest.split('/').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'))
}

/// `encodeURIComponent`.
pub(super) fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// A typed quick command (WinGlass quickCommands.ts).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Quick {
    /// Seconds.
    Timer(u64),
    Remind(DateTime<Local>, String),
    Run(String),
}

const TIMER_WORDS: &[&str] = &["timer", "minuteur", "temporizador", "zeitgeber", "zamanlayıcı"];
const REMIND_WORDS: &[&str] = &["remind", "reminder", "ricorda", "ricordami", "promemoria", "rappel", "rappelle", "recordar", "recuérdame", "erinnere", "erinnerung", "herinner", "lembrar", "lembra", "hatırlat"];
const MAX_SECS: u64 = 7 * 24 * 3600;

/// « 10 » (minutes), « 10m », « 90s », « 1h30 », « 1h 30m », « 1:30 » (h:mm) -> seconds.
fn parse_duration(t: &str) -> Option<u64> {
    let s: String = t.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    if digits(&s) {
        return s.parse::<u64>().ok().map(|m| m * 60);
    }
    if let Some((h, m)) = s.split_once(':') {
        return if digits(h) && digits(m) && m.len() == 2 { Some((h.parse::<u64>().ok()? * 60 + m.parse::<u64>().ok()?) * 60) } else { None };
    }
    // « 1h30 »: a number after hours with no unit is minutes.
    let s = match s.split_once('h') {
        Some((h, m)) if digits(h) && digits(m) => format!("{s}m"),
        _ => s,
    };
    let (mut total, mut rest, mut last) = (0u64, s.as_str(), None);
    while !rest.is_empty() {
        let n = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let v: u64 = rest[..n].parse().ok()?;
        rest = &rest[n..];
        let (rank, unit, len) = if rest.starts_with("min") { (1, 60, 3) } else if rest.starts_with('h') { (0, 3600, 1) } else if rest.starts_with('m') { (1, 60, 1) } else if rest.starts_with('s') { (2, 1, 1) } else { return None };
        if last.is_some_and(|l| rank <= l) {
            return None;
        }
        last = Some(rank);
        total = total.checked_add(v.checked_mul(unit)?)?;
        rest = &rest[len..];
    }
    last.map(|_| total)
}

/// « 18:00 », « 18.30 », « 9 » (o'clock): the next such time after `now`; or a duration (« 20m ») from now.
fn parse_when(token: &str, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let (h, m) = token.split_once([':', '.']).map_or((token, None), |(h, m)| (h, Some(m)));
    if token.len() <= 5 && (1..=2).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_digit()) && m.is_none_or(|m| m.len() == 2 && m.bytes().all(|b| b.is_ascii_digit())) {
        let (h, m): (u32, u32) = (h.parse().ok()?, m.map_or(Some(0), |m| m.parse().ok())?);
        let at = now.date_naive().and_hms_opt(h, m, 0)?.and_local_timezone(Local).earliest()?;
        return Some(if at <= now { at + chrono::Duration::days(1) } else { at });
    }
    let d = if token.contains(['h', 'm', 's']) { parse_duration(token)? } else { return None };
    Some(now + chrono::Duration::seconds(d as i64))
}

pub(super) fn parse_quick(q: &str, now: DateTime<Local>) -> Option<Quick> {
    let q = q.trim();
    if let Some(c) = q.strip_prefix('>') {
        let c = c.trim();
        return (!c.is_empty()).then(|| Quick::Run(c.into()));
    }
    let mut words = q.split_whitespace();
    let first = words.next()?.to_lowercase();
    let rest: Vec<&str> = words.collect();
    if TIMER_WORDS.contains(&first.as_str()) {
        return parse_duration(&rest.join(" ")).filter(|s| (1..=MAX_SECS).contains(s)).map(Quick::Timer);
    }
    if REMIND_WORDS.contains(&first.as_str()) && rest.len() >= 2 {
        let at = parse_when(rest[0], now)?;
        return ((at - now).num_seconds() <= MAX_SECS as i64).then(|| Quick::Remind(at, rest[1..].join(" ")));
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Item {
    /// A computed answer, a dock setting said in words, a Windows settings page (`answer.rs`).
    Answer(Answer),
    /// A command said in words (`say.rs`).
    Say(Say),
    /// A widget of the catalog, added to the dock on Enter (its id).
    Widget(&'static str),
    /// A file or folder of the user's folders (`file_search`).
    File { name: String, path: String, is_dir: bool },
    Path { path: String, name: String, is_dir: bool, exact: bool },
    App { name: String, path: String, folder: Option<String> },
    Action(usize),
    /// An open window, by its title.
    Window { hwnd: i64, title: String, app: String, icon: String },
    /// An app that stopped responding: ended after a second Enter. None: every app answers.
    Hung(Option<(u32, String, String)>),
    Quick(Quick),
    /// A clipboard history text (« #… »): Enter pastes it.
    Clip { id: u64, text: String },
    Url(String),
    Web(String),
}

/// The query really says this command (a computed value, a setting in words, a path, a whole command word), not a guess
/// from its first letters: the Start menu runs it on Enter before a loosely matching app.
pub(super) fn said(item: &Item, q: &str) -> bool {
    match item {
        Item::Answer(Answer::Value { .. } | Answer::Tweak { .. }) | Item::Path { .. } | Item::Say(_) | Item::Quick(_) | Item::Clip { .. } | Item::Hung(Some(_)) => true,
        Item::Action(i) => ACTIONS[*i].3.iter().any(|w| fold(q.trim()).starts_with(&fold(w))),
        _ => false,
    }
}

#[derive(Default)]
pub(super) struct Search {
    pub(super) query: String,
    caret: Caret,
    selected: usize,
    /// Key of the row waiting for its confirming second Enter.
    armed: Option<String>,
    /// The tile is the magnifying glass only: the flyout carries the input.
    compact: bool,
    rates_asked: bool,
    /// Ctrl+Shift+Enter: the next run is as administrator (« > command »).
    pub(super) admin: bool,
}

/// The clipboard history's texts, while the Clipboard module is on (its widget keeps the history).
fn clips(cx: &Cx) -> Vec<(u64, String)> {
    if cx.settings.disabled_modules.iter().any(|m| m == "clipboard") {
        return Vec::new();
    }
    let all = cx.data.get("clipboard:changed").as_array().map(Vec::as_slice).unwrap_or_default();
    all.iter().filter(|c| text(c, "kind") == "text").filter_map(|c| Some((c.get("id")?.as_u64()?, text(c, "text").to_string()))).collect()
}

/// Why « # » lists nothing.
fn clips_note(cx: &Cx) -> &'static str {
    if cx.settings.disabled_modules.iter().any(|m| m == "clipboard") {
        "search.clipsDisabled"
    } else if cx.data.get("clipboard:changed").is_null() {
        "search.clipsOff"
    } else {
        "search.noClips"
    }
}

impl Search {
    pub(super) fn items(&self, cx: &Cx) -> Vec<Item> {
        let q = self.query.trim();
        if q.is_empty() {
            return search_history::recent();
        }
        // « #text »: only clipboard texts, from the first letter (a lone « # » lists the latest).
        if let Some(cq) = q.strip_prefix('#') {
            let cq = fold(cq.trim());
            return clips(cx).into_iter().filter(|(_, t)| fold(t).contains(&cq)).take(8).map(|(id, text)| Item::Clip { id, text }).collect();
        }
        let quick = parse_quick(q, Local::now());
        if let Some(run @ Quick::Run(_)) = quick {
            return vec![Item::Quick(run)];
        }
        let r = cx.data.get("search");
        // Results for another query (still typing) are not shown.
        let fresh = text(r, "query") == self.query;
        // « /name »: only files and folders.
        if q.starts_with('/') {
            let files: &[Value] = if fresh { list(r, "files") } else { &[] };
            return files.iter().map(|h| Item::File { name: text(h, "name").into(), path: text(h, "path").into(), is_dir: flag(h, "isDir") }).collect();
        }
        let hits: &[Value] = if fresh { list(r, "hits") } else { &[] };
        if looks_like_path(q) {
            return hits
                .iter()
                .map(|h| Item::Path { path: text(h, "path").into(), name: text(h, "name").into(), is_dir: flag(h, "isDir"), exact: flag(h, "exact") })
                .collect();
        }
        let rates: Option<std::collections::HashMap<String, f64>> = serde_json::from_value(cx.data.get("rates").clone()).ok();
        let fr = cx.lang == lucent_core::i18n::Lang::Fr;
        let answers = answer::answers(q, cx.lang, chrono::Utc::now(), rates.as_ref());
        // A setting both understood is listed once.
        let says: Vec<Say> = say::rows(q, fr).into_iter().filter(|s| !answers.iter().any(|a| matches!(a, Answer::Tweak { tweak, .. } if s.act == Act::Tweak(tweak.clone())))).collect();
        let said = |c: Cmd| says.iter().any(|s| s.act == c.act());
        let actions: Vec<Item> = ACTIONS.iter().enumerate().filter(|(_, a)| matches_word(q, a.3) && !said(a.0)).map(|(i, _)| Item::Action(i)).collect();
        let mut out: Vec<Item> = quick.map(Item::Quick).into_iter().chain(says.into_iter().map(Item::Say)).chain(answers.into_iter().map(Item::Answer)).collect();
        out.extend(hits
            .iter()
            .map(|h| Item::App { name: text(h, "name").into(), path: text(h, "path").into(), folder: h.get("folder").and_then(Value::as_str).map(str::to_string) })
            );
        if fresh {
            out.extend(list(r, "windows").iter().map(|w| Item::Window {
                hwnd: w.get("hwnd").and_then(Value::as_i64).unwrap_or_default(),
                title: text(w, "title").into(),
                app: text(w, "app").into(),
                icon: text(w, "iconKey").into(),
            }));
            if let Some(hung) = r.get("hung").and_then(Value::as_array) {
                let apps = hung.iter().filter_map(|h| Some((h.get("pid")?.as_u64()? as u32, text(h, "name").to_string(), text(h, "iconKey").to_string())));
                let rows: Vec<Item> = apps.map(|a| Item::Hung(Some(a))).collect();
                out.extend(if rows.is_empty() { vec![Item::Hung(None)] } else { rows });
            }
        }
        let files: &[Value] = if fresh { list(r, "files") } else { &[] };
        out.extend(files.iter().map(|h| Item::File { name: text(h, "name").into(), path: text(h, "path").into(), is_dir: flag(h, "isDir") }));
        // Widgets work right inside search: « weather » offers to put the weather on the dock.
        if q.chars().count() >= 3 {
            out.extend(crate::picker::search(q, None, cx.lang, &cx.settings.disabled_modules).into_iter().take(2).map(|d| Item::Widget(d.id)));
        }
        out.extend(actions);
        if looks_like_url(q) {
            out.push(Item::Url(q.to_string()));
        }
        search_history::promote(q, &mut out);
        out.push(Item::Web(q.to_string()));
        out
    }

    fn key_of(item: &Item) -> String {
        match item {
            Item::Path { path, .. } | Item::App { path, .. } => path.clone(),
            Item::Action(i) => format!("a{i}"),
            Item::Say(s) => format!("say:{:?}", s.act),
            Item::Answer(a) => format!("ans:{a:?}"),
            Item::Widget(id) => format!("w:{id}"),
            Item::File { path, .. } => format!("f:{path}"),
            Item::Window { hwnd, .. } => format!("win:{hwnd}"),
            Item::Hung(a) => format!("hung:{}", a.as_ref().map_or(0, |a| a.0)),
            Item::Quick(_) => "quick".into(),
            Item::Clip { id, .. } => format!("c:{id}"),
            Item::Url(_) => "url".into(),
            Item::Web(_) => "web".into(),
        }
    }

    /// Run a row. False: it waits for a second Enter (Restart, Shut down).
    pub(super) fn run(&mut self, ui: &mut Ui, item: &Item) -> bool {
        let admin = std::mem::take(&mut self.admin);
        let initial = fold(self.query.trim().trim_start_matches('/').trim()).chars().next().filter(|c| c.is_alphanumeric());
        match item {
            Item::Path { path, name, is_dir, .. } => ui.act(Act::SearchOpen(Target::Reveal { path: path.clone(), name: name.clone(), is_dir: *is_dir }, None, false)),
            Item::App { name, path, folder } => ui.act(Act::SearchOpen(Target::App { name: name.clone(), path: path.clone(), folder: folder.clone() }, initial, admin)),
            Item::Action(i) => {
                let cmd = ACTIONS[*i].0;
                let confirm = matches!(cmd, Cmd::Power(PowerAction::Restart | PowerAction::Shutdown));
                let key = Self::key_of(item);
                if confirm && self.armed.as_deref() != Some(&key) {
                    self.armed = Some(key);
                    return false;
                }
                ui.act(cmd.act());
            }
            Item::Window { hwnd, .. } => ui.act(Act::FocusWindow(*hwnd)),
            // Nothing to end: the row only says so.
            Item::Hung(None) => return false,
            Item::Hung(Some((pid, ..))) => {
                let key = Self::key_of(item);
                if self.armed.as_deref() != Some(&key) {
                    self.armed = Some(key);
                    return false;
                }
                ui.act(Act::EndHung(*pid));
            }
            Item::Say(s) => {
                let key = Self::key_of(item);
                if s.confirm && self.armed.as_deref() != Some(&key) {
                    self.armed = Some(key);
                    return false;
                }
                ui.act(s.act.clone());
            }
            Item::Answer(Answer::Value { copy, .. }) => ui.act(Act::CopyText(copy.clone())),
            Item::Answer(Answer::Tweak { tweak, .. }) => ui.act(Act::Tweak(tweak.clone())),
            Item::Answer(Answer::Page { uri, .. }) => ui.act(Act::Open((*uri).into())),
            Item::Quick(Quick::Run(c)) => ui.act(Act::RunTerminal(c.clone(), admin)),
            Item::Quick(Quick::Timer(secs)) => {
                let cx = ui.cx;
                let body = cx.tf("search.timerDoneBody", &[("time", &super::format::duration(cx.lang, *secs as f64))]);
                ui.act(Act::Remind(*secs, cx.t("search.timerDone").into(), body));
            }
            Item::Quick(Quick::Remind(at, text)) => {
                let secs = (*at - Local::now()).num_seconds().max(0) as u64;
                ui.act(Act::Remind(secs, ui.cx.t("search.reminder").into(), text.clone()));
            }
            Item::Clip { id, .. } => ui.act(Act::ClipPaste(*id)),
            Item::Widget(id) => ui.act(Act::AddWidget(id)),
            Item::File { name, path, is_dir } => ui.act(Act::SearchOpen(Target::File { name: name.clone(), path: path.clone(), is_dir: *is_dir }, initial, false)),
            Item::Url(u) => ui.act(Act::Open(if u.starts_with("http://") || u.starts_with("https://") { u.clone() } else { format!("https://{u}") })),
            Item::Web(q) => ui.act(Act::Open(format!("https://www.bing.com/search?q={}", encode(q)))),
        }
        true
    }

    /// One result row in `b` (the bar's search and the Start menu). True: clicked.
    pub(super) fn draw_item(&self, ui: &mut Ui, item: &Item, b: [f32; 4], selected: bool) -> bool {
        let cx = ui.cx;
        let (text_c, muted_c, track, hover) = (cx.theme.text, cx.theme.muted, cx.theme.track, cx.theme.card_hover);
        let (font, small) = (cx.size.font, cx.size.small);
        let is_armed = self.armed.as_deref() == Some(&Self::key_of(item));
        if selected {
            ui.quad(lucent_render::Quad::new(b[0], b[1], b[2], b[3], if is_armed { with_alpha(RED, 0.25) } else { hover }).radius(8.0));
        }
        let clicked = ui.row(b);
        let cy = b[1] + b[3] / 2.0;
        let icon = [ui.at(b, 8.0, 24.0), cy - crate::widgets::ls(12.0), 24.0, 24.0];
        let tx = 8.0 + 24.0 + 10.0;
        let tw = b[2] - tx - 8.0;
        let (title, sub, g): (String, String, Option<char>) = match item {
            Item::App { name, path, folder } => {
                ui.app_icon(path, icon);
                (name.clone(), folder.clone().unwrap_or_else(|| cx.t("search.app").into()), None)
            }
            Item::Path { name, path, is_dir, exact } => {
                let title = if *exact && *is_dir { cx.tf("search.openFolder", &[("name", name)]) } else { name.clone() };
                (title, path.clone(), Some(if *is_dir { glyph::FOLDER } else { glyph::DOC }))
            }
            Item::Action(k) => {
                let (_, label, g, _) = ACTIONS[*k];
                let title = if is_armed { cx.tf("palette.confirm", &[("action", cx.t(label))]) } else { cx.t(label).to_string() };
                (title, cx.t("palette.command").into(), Some(g))
            }
            Item::Window { title, app, icon: key, .. } => {
                ui.app_icon(key, icon);
                (title.clone(), app.clone(), None)
            }
            Item::Hung(None) => (cx.t("palette.noneHung").into(), String::new(), Some(glyph::CHECK)),
            Item::Hung(Some((_, name, key))) => {
                ui.app_icon(key, icon);
                let end = cx.tf("palette.endTask", &[("name", name)]);
                (if is_armed { cx.tf("palette.confirm", &[("action", &end)]) } else { end }, cx.t("palette.notResponding").into(), None)
            }
            Item::Say(s) => {
                let title = if is_armed { cx.tf("palette.confirm", &[("action", &s.title)]) } else { s.title.clone() };
                (title, cx.t("palette.command").into(), Some('\u{E945}'))
            }
            Item::Answer(Answer::Value { title, sub, .. }) => (title.clone(), sub.clone(), Some('\u{E8EF}')),
            Item::Answer(Answer::Tweak { title, sub, .. }) => (title.clone(), sub.clone(), Some('\u{E790}')),
            Item::Answer(Answer::Page { key, uri }) => {
                let sub = if uri.starts_with("ms-settings:") { cx.t("search.winSettings") } else { "" };
                (cx.t(key).into(), sub.into(), Some('\u{E713}'))
            }
            Item::Quick(Quick::Run(c)) => (cx.tf("search.run", &[("command", c)]), cx.t("palette.command").into(), Some('\u{E756}')),
            Item::Quick(Quick::Timer(secs)) => (cx.tf("search.timer", &[("time", &super::format::duration(cx.lang, *secs as f64))]), cx.t("palette.command").into(), Some(glyph::TIMER)),
            Item::Quick(Quick::Remind(at, text)) => {
                let time = super::format::start_time(cx.lang, &cx.settings.time_format, at.naive_local(), false, Local::now().date_naive());
                (cx.tf("search.remind", &[("time", &time), ("text", text)]), cx.t("palette.command").into(), Some(glyph::BELL))
            }
            Item::Clip { text, .. } => {
                let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
                (line, crate::picker::widget_name(cx.lang, "clipboard").into(), Some(glyph::PASTE))
            }
            Item::File { name, path, is_dir } => {
                let folder = std::path::Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                if *is_dir {
                    (name.clone(), folder, Some(glyph::FOLDER))
                } else {
                    // The shell's own thumbnail: a picture or a video shows its first frame.
                    ui.app_icon(path, icon);
                    (name.clone(), folder, None)
                }
            }
            Item::Widget(id) => {
                let name = crate::picker::widget_name(cx.lang, id);
                (lucent_core::i18n::bi(cx.lang, "Ajouter « {name} » au dock", "Add {name} to the dock").replace("{name}", &name), "Widget".into(), Some(glyph::ADD))
            }
            Item::Url(u) => (cx.tf("search.openUrl", &[("url", u)]), String::new(), Some(glyph::GLOBE)),
            Item::Web(q) => (cx.tf("search.web", &[("q", q)]), String::new(), Some(glyph::SEARCH)),
        };
        if let Some(g) = g {
            ui.quad(lucent_render::Quad::new(icon[0], icon[1], 24.0, 24.0, track).radius(6.0));
            ui.glyph(g, 13.0, icon[0] + 12.0, cy, if is_armed { RED } else { text_c });
        }
        if sub.is_empty() {
            ui.label(&title, font, 500, ui.at(b, tx, tw), tw, cy, Align::Start, text_c);
        } else {
            ui.label(&title, font, 500, ui.at(b, tx, tw), tw, cy - crate::widgets::ls(7.0), Align::Start, text_c);
            ui.label(&sub, small, 400, ui.at(b, tx, tw), tw, cy + crate::widgets::ls(8.0), Align::Start, muted_c);
        }
        clicked
    }

    fn clear_on_right_click(&mut self, ui: &mut Ui, field: [f32; 4]) {
        if !self.query.is_empty() && ui.clicked_with(field, Button::Right) {
            self.set_query(ui, String::new());
            ui.toggle_flyout = !ui.open;
        }
    }

    pub(super) fn set_query(&mut self, ui: &mut Ui, q: String) {
        self.query = q;
        self.selected = 0;
        self.armed = None;
        if !self.query.trim().is_empty() {
            ui.act(Act::Search(self.query.clone()));
            // Money: the day's rates, once per run (they change once a day).
            if answer::wants_rates(&self.query) && !self.rates_asked {
                self.rates_asked = true;
                ui.act(Act::Rates);
            }
        }
        ui.moving = true;
    }
}

impl DockWidget for Search {
    fn width(&mut self, _cx: &Cx, _m: &mut dyn Measure, span: Span, size: &Size) -> f32 {
        // 1x1: only the magnifying glass (`fit="icon"`).
        if span == Span::One { 8.0 + 24.0 + 8.0 } else { span_width(size, span) }
    }

    fn tile(&mut self, ui: &mut Ui, r: [f32; 4], span: Span) {
        let cx = ui.cx;
        let (muted, text_c, accent) = (cx.theme.muted, cx.theme.text, cx.theme.accent);
        if ui.card(r, true) {
            ui.toggle_flyout = true;
        }
        let cy = r[1] + r[3] / 2.0;
        self.compact = span == Span::One;
        if span == Span::One {
            ui.glyph(glyph::SEARCH, 15.0, r[0] + r[2] / 2.0, cy, muted);
            return;
        }
        self.clear_on_right_click(ui, r);
        ui.glyph(glyph::SEARCH, 15.0, ui.at(r, 8.0, 24.0) + 12.0, cy, muted);
        let x = 8.0 + 24.0 + 8.0;
        let w = r[2] - x - 10.0;
        let font = cx.size.font;
        if self.query.is_empty() {
            // SearchWidget.tsx: the placeholder in --lb-muted.
            ui.label(cx.t("search.placeholder"), font, 400, ui.at(r, x, w), w, cy, Align::Start, muted);
            if ui.open {
                let cx0 = ui.at(r, x, 1.5);
                ui.quad(lucent_render::Quad::new(cx0, cy - font * 0.6, 1.5, font * 1.2, accent));
            }
            return;
        }
        // The tile is the field: the caret sits where the keys put it and the selection shows, as in every other
        // field. Drawing it pinned to the end of the text made arrows and Ctrl+A look broken.
        self.caret.sync(&self.query);
        let full = ui.measure(&self.query, font, 400);
        let left = if ui.rtl() { r[0] + x + w - full } else { r[0] + x };
        let text_at = self.query.clone();
        let off = |ui: &mut Ui, i: usize| -> f32 {
            if i == 0 {
                0.0
            } else {
                ui.measure(&text_at[..caret::byte(&text_at, i)], font, 400)
            }
        };
        let x_of = |ui: &mut Ui, i: usize| -> f32 {
            if caret::is_rtl(&text_at) {
                left + full - off(ui, i)
            } else {
                left + off(ui, i)
            }
        };
        let h = (font * 1.3).min(r[3]);
        let (at, sel) = (self.caret.at, self.caret.selection());
        ui.clipped([r[0] + x, r[1], w, r[3]], |ui| {
            if let Some((a, b)) = sel {
                let (xa, xb) = (x_of(ui, a), x_of(ui, b));
                ui.quad(lucent_render::Quad::new(xa.min(xb), cy - h / 2.0, (xa - xb).abs(), h, with_alpha(accent, 0.35)).radius(2.0));
            }
            ui.text(&text_at, font, 400, left, cy, text_c);
            if ui.open {
                let cx0 = x_of(ui, at).clamp(r[0] + x, r[0] + x + w - 1.5);
                ui.quad(lucent_render::Quad::new(cx0, cy - font * 0.6, 1.5, font * 1.2, accent));
            }
        });
    }

    fn flyout_width(&self, _cx: &Cx) -> Option<f32> {
        Some(380.0)
    }

    fn opened(&mut self, _acts: &mut Vec<Act>) {
        self.selected = 0;
        self.armed = None;
    }

    fn flyout(&mut self, ui: &mut Ui, r: [f32; 4]) -> f32 {
        let cx = ui.cx;
        // Keys first: the rows below show their result this frame.
        for k in ui.keys() {
            let items = self.items(cx);
            let mut q = self.query.clone();
            if self.caret.key(&mut q, &k) {
                if q != self.query {
                    self.set_query(ui, q);
                }
                // The tile drew this frame with the caret it had before the key: ask for the next frame now, or
                // the bar shows the previous position until another key arrives (the caret looks one step behind).
                ui.wake_in(0.0);
                continue;
            }
            match k {
                KeyIn::Down if !items.is_empty() => {
                    self.selected = (self.selected + 1) % items.len();
                    self.armed = None;
                }
                KeyIn::Up if !items.is_empty() => {
                    self.selected = (self.selected + items.len() - 1) % items.len();
                    self.armed = None;
                }
                KeyIn::Enter | KeyIn::AdminEnter => {
                    self.admin = k == KeyIn::AdminEnter;
                    if let Some(item) = items.get(self.selected.min(items.len().saturating_sub(1))).cloned() {
                        if self.run(ui, &item) {
                            self.query.clear();
                            ui.close_flyout = true;
                        }
                    }
                }
                KeyIn::Escape => {
                    ui.close_flyout = true;
                }
                _ => {}
            }
        }
        let (muted_c, faint) = (cx.theme.muted, cx.theme.faint);
        let (font, small) = (cx.size.font, cx.size.small);
        let mut y = r[1];
        // The input row: the 1x1 tile has none of its own (wider tiles type in the tile).
        if self.compact {
            let field = [r[0], y, r[2], 34.0];
            self.clear_on_right_click(ui, field);
            ui.text_field(field, &self.query, cx.t("search.placeholder"), Some(&mut self.caret), font);
            y += 40.0;
        }
        let items = self.items(cx);
        let q = self.query.trim().to_string();
        if q.is_empty() {
            if items.is_empty() {
                ui.label(cx.t("search.hint"), small, 400, r[0], r[2], y + 8.0, Align::Start, faint);
                return y + 16.0 - r[1];
            }
            ui.label(cx.t("clipboard.recent"), small, 500, r[0], r[2], y + 10.0, Align::Start, muted_c);
            let (_, clear) = ui.pill_button(if cx.rtl { r[0] } else { r[0] + r[2] }, y + 10.0, cx.t("clipboard.clear"), 11.5, !cx.rtl);
            if clear {
                ui.act(Act::ClearSearchHistory);
                self.selected = 0;
            }
            y += 28.0;
        }
        let looks_path = looks_like_path(&q);
        let clip_q = q.starts_with('#');
        let none = if looks_path || clip_q { items.is_empty() } else { items.iter().all(|i| matches!(i, Item::Web(_) | Item::Url(_) | Item::Action(_) | Item::Answer(_) | Item::Say(_) | Item::Widget(_))) };
        if none && (clip_q || text(cx.data.get("search"), "query") == self.query) {
            let note = if looks_path { "search.noPath" } else if clip_q { clips_note(cx) } else { "search.noResults" };
            ui.label(cx.t(note), small, 400, r[0], r[2], y + 10.0, Align::Start, muted_c);
            y += 24.0;
        }
        self.selected = self.selected.min(items.len().saturating_sub(1));
        let row_h = 40.0;
        let list_h = (items.len() as f32 * row_h).min(row_h * 8.0);
        let mut clicked = None;
        let mut menu = None;
        let sel = self.selected;
        ui.scroll(1, [r[0], y, r[2], list_h], items.len() as f32 * row_h, |ui, off| {
            for (i, item) in items.iter().enumerate() {
                let ry = y + i as f32 * row_h - off;
                let b = [r[0], ry, r[2], row_h - 2.0];
                if ry + row_h < y || ry > y + list_h {
                    continue;
                }
                if self.draw_item(ui, item, b, i == sel) {
                    clicked = Some(i);
                }
                // Right click on an app: the bar's glass context menu (run as administrator, open its location).
                if let Item::App { path, .. } = item {
                    if ui.clicked_with(b, Button::Right) {
                        menu = Some(path.clone());
                    }
                }
            }
        });
        if let Some(path) = menu {
            ui.act(Act::PathMenu(path));
        }
        if let Some(i) = clicked {
            self.selected = i;
            if self.run(ui, &items[i]) {
                self.query.clear();
                ui.close_flyout = true;
            }
        }
        y += list_h + 6.0;
        let hint = if matches!(items.first(), Some(Item::Quick(Quick::Run(_)))) { format!("{} · {}", cx.t("search.hint"), cx.t("search.runAdminHint")) } else { cx.t("search.hint").into() };
        ui.label(&hint, small, 400, r[0], r[2], y + 8.0, Align::Start, faint);
        y + 16.0 - r[1]
    }

    fn needs(&self, open: bool) -> Vec<Need> {
        if open { vec![Need::AppIndex] } else { Vec::new() }
    }

    fn takes_right_click(&self, _p: (f32, f32)) -> bool {
        !self.compact && !self.query.is_empty()
    }

    fn wants_focus(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_populated_search_tile_overrides_the_dock_menu() {
        let mut search = Search::default();
        let p = (10.0, 10.0);
        assert!(!search.takes_right_click(p));
        search.query = "test".into();
        assert!(search.takes_right_click(p));
        search.compact = true;
        assert!(!search.takes_right_click(p));
    }

    #[test]
    fn paths_urls_and_commands_are_told_apart() {
        for p in [r"C:\Projects", "C:", "d:/x", "~", "%APPDATA%"] {
            assert!(looks_like_path(p), "{p}");
        }
        assert!(!looks_like_path(r"\\server\share") && !looks_like_path("chrome"));
        assert!(looks_like_url("example.com") && looks_like_url("https://a.b/c?d=1") && looks_like_url("localhost.test:8080/x"));
        assert!(!looks_like_url("hello world") && !looks_like_url("notepad") && !looks_like_url("a..b"));
        assert!(matches_word("redém", ACTIONS[2].3) && matches_word("shutdown now", ACTIONS[3].3));
        assert!(!matches_word("re", ACTIONS[2].3));
        assert_eq!(encode("a b&é"), "a%20b%26%C3%A9");
    }

    #[test]
    fn open_windows_and_hung_apps_are_listed() {
        let parts = crate::widgets::CxParts {
            settings: &Default::default(),
            theme: &crate::ui::theme::theme("dark", ""),
            size: &crate::ui::theme::size("medium"),
            lang: lucent_core::i18n::Lang::It,
            now: Local::now(),
            card_radius: 14.0,
            icons: &Default::default(),
            pictures: &Default::default(),
        };
        let rows = |q: &str, answer: Value| {
            let mut data = crate::widgets::Data::default();
            data.apply("search", answer);
            Search { query: q.into(), ..Default::default() }.items(&parts.cx(&data, "search"))
        };
        let window = serde_json::json!([{ "hwnd": 42, "title": "Bilancio - Excel", "app": "Excel", "iconKey": "x" }]);
        let found = rows("bilancio", serde_json::json!({ "query": "bilancio", "hits": [], "files": [], "windows": window, "hung": null }));
        assert!(found.contains(&Item::Window { hwnd: 42, title: "Bilancio - Excel".into(), app: "Excel".into(), icon: "x".into() }));
        assert!(!found.iter().any(|i| matches!(i, Item::Hung(_))), "only « kill » asks for hung apps");
        // An answer to an older query lists nothing.
        assert!(!rows("bilanci", serde_json::json!({ "query": "bilancio", "windows": window })).iter().any(|i| matches!(i, Item::Window { .. })));
        let hung = serde_json::json!([{ "pid": 7, "name": "Excel", "title": "Bilancio", "iconKey": "x" }]);
        let stuck = Item::Hung(Some((7, "Excel".into(), "x".into())));
        assert!(rows("kill", serde_json::json!({ "query": "kill", "hung": hung })).contains(&stuck));
        assert!(rows("kill", serde_json::json!({ "query": "kill", "hung": [] })).contains(&Item::Hung(None)));
        // Enter goes to a hung app at once (it still asks), never to « every app is responding ».
        assert!(said(&stuck, "kill") && !said(&Item::Hung(None), "kill"));
        assert!(kill_word("termina attività") && kill_word("Non risponde") && !kill_word("ki") && !kill_word("excel"));
    }

    #[test]
    fn quick_commands_are_parsed() {
        use chrono::TimeZone;
        for (t, s) in [("10", 600), ("10m", 600), ("90s", 90), ("1h30", 5400), ("1h 30m", 5400), ("1:30", 5400), ("2min", 120), ("1h5m10s", 3910)] {
            assert_eq!(parse_duration(t), Some(s), "{t}");
        }
        for t in ["", "abc", "10x", "30m1h", "1:3", "m"] {
            assert_eq!(parse_duration(t), None, "{t}");
        }
        let now = Local.with_ymd_and_hms(2026, 1, 15, 10, 0, 0).unwrap();
        assert_eq!(parse_quick("timer 10", now), Some(Quick::Timer(600)));
        assert_eq!(parse_quick("Minuteur 1h30", now), Some(Quick::Timer(5400)));
        assert_eq!(parse_quick("timer 8d", now), None);
        assert_eq!(parse_quick("timer 9999", now), Some(Quick::Timer(599_940)));
        assert_eq!(parse_quick("timer 99999", now), None);
        assert_eq!(parse_quick("ricorda 18:00 chiamare Marco", now), Some(Quick::Remind(Local.with_ymd_and_hms(2026, 1, 15, 18, 0, 0).unwrap(), "chiamare Marco".into())));
        // A time already gone today is tomorrow's.
        assert_eq!(parse_quick("remind 9 call", now), Some(Quick::Remind(Local.with_ymd_and_hms(2026, 1, 16, 9, 0, 0).unwrap(), "call".into())));
        assert_eq!(parse_quick("remind 20m tea", now), Some(Quick::Remind(now + chrono::Duration::minutes(20), "tea".into())));
        assert_eq!(parse_quick("remind 25:00 x", now), None);
        assert_eq!(parse_quick("remind 18:00", now), None);
        assert_eq!(parse_quick(">  ipconfig /all ", now), Some(Quick::Run("ipconfig /all".into())));
        assert_eq!(parse_quick(">", now), None);
        assert_eq!(parse_quick("timeline", now), None);
    }
}
