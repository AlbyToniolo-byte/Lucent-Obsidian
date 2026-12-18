//! The dock's glass context menu (ContextMenu.tsx): localized entries and their geometry, CSS px in the window.
//! Rows 28 px inset 6 px in a 20 px-radius panel, separators 1 px with 4 px around, at least 230 px wide; it opens
//! above the cursor (bottom dock) toward the reading end and stays inside the window.

use lucent_core::i18n::{self, Dock, Lang};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    NewWindow,
    /// « Exécuter en tant qu'administrateur » (Windows asks through its UAC prompt).
    RunAsAdmin,
    Close,
    /// « Fin de tâche »: ends the app's processes, like Task Manager. Asks once more in place, as unsaved work is lost.
    EndTask,
    EndTaskConfirm,
    /// A browser: the menu becomes the list of its profiles (`profile_entries`); one of them, by index; a new one.
    Profiles,
    Profile(u8),
    NewProfile,
    Pin,
    Unpin,
    /// The widget picker.
    AddWidgets,
    Settings,
    Quit,
    /// « Retirer <widget> » (Lucent's widget menu): the widget melts out of the bar.
    RemoveWidget,
    /// « Verrouiller les widgets » / « Déverrouiller »: no dragging, resizing or removing.
    LockWidgets,
    /// Start button: pick a picture or GIF for it, or go back to the Lucent mark.
    StartPicture,
    StartPictureReset,
    /// Start button: its shape.
    StartSquare,
    StartCircle,
    StartOval,
    /// Pin choices: the dock, Lucent's Start menu, or both.
    PinStart,
    UnpinStart,
    PinBoth,
    /// Image widget: pick its picture; float a copy of it over every window.
    FramePicture,
    FloatPicture,
    /// Start button: pick a picture and float it.
    FloatNew,
    /// « Désinstaller »: asks once more in place (the row becomes « Oui, désinstaller X »).
    Uninstall,
    UninstallConfirm,
    /// « Changer l'icône… » / « Icône d'origine » on a dock app.
    AppIcon,
    AppIconReset,
    /// « Gestionnaire des tâches » (right click on the bar, like the Windows taskbar).
    TaskManager,
    /// Undo the last change made to the bar (layout, settings, pins).
    Undo,
    /// A search result's app: show it in Explorer.
    OpenLocation,
    /// A Start pin: « Couleur de la tuile » turns the menu into the colour list (`pin_color_entries`).
    TileColor,
    /// One colour of that list: an index in `PIN_COLORS`, past its end « none ».
    PinColor(u8),
    /// A background app's own right-click menu (hidden icons).
    AppMenu,
    /// Start menu power choices; Restart / Shut down ask once more in place (the row becomes the question).
    Lock,
    Sleep,
    Restart,
    Shutdown,
    RestartConfirm,
    ShutdownConfirm,
    /// Windows' own Win+X tools, by index in `WINX`; signing out asks once more in place.
    WinX(u8),
    SignOut,
    SignOutConfirm,
    /// A widget: the menu becomes the list of its sizes; one of them, by index in its catalog entry.
    WidgetSize,
    Size(u8),
}

/// The Win+X tools in Windows' order, by the end of their `winx.` text key (`lucent_core::win32::winx` runs them).
/// Each group starts with a separator. Restart and shut down stay behind the power button.
pub const WINX: [(&str, &str, bool); 16] = [
    ("apps", "winx.apps", false),
    ("power-options", "winx.power-options", false),
    ("eventvwr", "winx.eventvwr", false),
    ("system", "winx.system", false),
    ("devmgmt", "winx.devmgmt", false),
    ("network", "winx.network", false),
    ("diskmgmt", "winx.diskmgmt", false),
    ("compmgmt", "winx.compmgmt", false),
    ("terminal", "winx.terminal", false),
    ("terminal-admin", "winx.terminal-admin", false),
    ("taskmgr", "winx.taskmgr", true),
    ("settings", "winx.settings", false),
    ("explorer", "winx.explorer", false),
    ("search", "winx.search", false),
    ("run", "winx.run", false),
    ("desktop", "winx.desktop", true),
];

/// Tile colours offered for a Start pin (#41), in the order of the colour list.
pub const PIN_COLORS: [&str; 8] = ["#4f7cff", "#2bb39a", "#3fae5a", "#e0a030", "#e5673b", "#e04d6a", "#9a63e0", "#7d8590"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub action: Action,
    pub label: &'static str,
    /// Segoe Fluent Icons / MDL2 Assets code point.
    pub icon: char,
    pub enabled: bool,
    pub separator_before: bool,
}

/// What the menu was opened on.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// An app, by dock id.
    App(String),
    /// A widget tile, by its index on this dock.
    Widget(usize),
    /// The Start button.
    Start,
    Dock,
    /// A search result's app, by its launch path.
    Path(String),
    /// A Start menu app: its launch target and name.
    StartApp { target: String, name: String },
    /// A hidden icon (notification area app): its tray id and its pin name.
    Tray { id: String, pin: String },
    /// The Start menu's power button.
    Power,
    /// The Start menu's Windows tools button (Win+X).
    WinX,
}

pub const ROW_H: f32 = 28.0;
pub const PAD_Y: f32 = 6.0;
pub const ROW_INSET: f32 = 6.0;
pub const SEP_H: f32 = 9.0;
pub const MIN_W: f32 = 230.0;
pub const RADIUS: f32 = 20.0;
/// Label start inside a row: 8 px padding, 16 px icon box, 8 px gap.
pub const LABEL_X: f32 = 32.0;

impl Action {
    /// The Lucide icon of the original app's menus (`lucide-react`); the Segoe glyph stays as the fallback.
    pub fn lucide(self) -> Option<&'static str> {
        Some(match self {
            Action::Open => "external-link",
            Action::NewWindow => "app-window",
            Action::RunAsAdmin => "shield",
            Action::Close => "x",
            Action::EndTask | Action::EndTaskConfirm => "circle-x",
            Action::Profiles | Action::Profile(_) => "user-round",
            Action::NewProfile => "plus",
            Action::SignOut | Action::SignOutConfirm => "power",
            Action::WidgetSize => "ruler",
            Action::Pin | Action::PinStart | Action::PinBoth => "pin",
            Action::Unpin | Action::UnpinStart => "pin-off",
            Action::AddWidgets => "layout-grid",
            Action::Settings => "settings",
            Action::Quit => "power",
            Action::RemoveWidget => "trash-2",
            Action::LockWidgets => "lock",
            Action::StartPicture => "image-plus",
            Action::StartPictureReset => "image",
            Action::FramePicture => "image-plus",
            Action::FloatPicture | Action::FloatNew => "picture-in-picture-2",
            Action::Uninstall | Action::UninstallConfirm => "trash-2",
            Action::AppIcon => "image-plus",
            Action::AppIconReset => "image",
            Action::TaskManager => "activity",
            Action::Undo => "undo-2",
            Action::OpenLocation => "folder",
            Action::TileColor => "palette",
            Action::AppMenu => "list",
            Action::Lock => "lock",
            Action::Sleep => "moon",
            Action::Restart | Action::RestartConfirm => "rotate-cw",
            Action::Shutdown | Action::ShutdownConfirm => "power",
            Action::StartSquare | Action::StartCircle | Action::StartOval | Action::PinColor(_) | Action::Size(_) | Action::WinX(_) => return None,
        })
    }
}

fn entry(action: Action, label: &'static str, icon: char, enabled: bool, separator_before: bool) -> Entry {
    Entry { action, label, icon, enabled, separator_before }
}

/// On an app icon: Open (New window once it runs), Close window(s), then the pin choices (dock, Start menu, both).
#[cfg(test)]
pub fn app_entries(lang: Lang, windows: usize, can_launch: bool, pinned: bool) -> Vec<Entry> {
    app_entries_with(lang, windows, can_launch, pinned, None, false, false)
}

/// `app_entries` plus the Start menu pins (`in_start`: None = no Start menu choice offered), the browser's profiles and
/// the program's place on disk (`local`).
pub fn app_entries_with(lang: Lang, windows: usize, can_launch: bool, pinned: bool, in_start: Option<bool>, profiles: bool, local: bool) -> Vec<Entry> {
    let mut e = vec![if windows > 0 {
        entry(Action::NewWindow, i18n::dock(lang, Dock::NewWindow), '\u{E78B}', can_launch, false)
    } else {
        entry(Action::Open, i18n::dock(lang, Dock::Open), '\u{E8A7}', can_launch, false)
    }];
    if profiles {
        e.push(entry(Action::Profiles, i18n::ui(lang, "apps.profiles"), '\u{E77B}', true, false));
    }
    if can_launch {
        e.push(entry(Action::RunAsAdmin, i18n::ui(lang, "menu.runAsAdmin"), '\u{E7EF}', true, false));
    }
    if local {
        e.push(entry(Action::OpenLocation, i18n::ui(lang, "apps.openLocation"), '\u{E838}', true, false));
    }
    if windows > 0 {
        let label = i18n::dock(lang, if windows == 1 { Dock::CloseWindow } else { Dock::CloseWindows });
        e.push(entry(Action::Close, label, '\u{E711}', true, false));
        e.push(entry(Action::EndTask, i18n::ui(lang, "menu.endTask"), '\u{E74D}', true, false));
    }
    e.push(if pinned {
        entry(Action::Unpin, i18n::dock(lang, Dock::Unpin), '\u{E77A}', true, true)
    } else {
        entry(Action::Pin, i18n::dock(lang, Dock::Pin), '\u{E718}', can_launch, true)
    });
    match in_start {
        Some(true) => e.push(entry(Action::UnpinStart, i18n::ui(lang, "menu.unpinStart"), '\u{E77A}', true, false)),
        Some(false) => {
            e.push(entry(Action::PinStart, i18n::ui(lang, "menu.pinStart"), '\u{E840}', can_launch, false));
            if !pinned {
                e.push(entry(Action::PinBoth, i18n::ui(lang, "menu.pinBoth"), '\u{E718}', can_launch, false));
            }
        }
        None => {}
    }
    if can_launch {
        e.push(entry(Action::Uninstall, i18n::ui(lang, "apps.uninstall"), '', true, true));
    }
    e
}

/// On a widget (Lucent's « Retirer Cadre image » menu): remove it, then the bar's own entries.
/// `frame`: an Image widget (Some), with a picture file it can float (true). `size`: the « size » row's text, for a
/// widget that has several.
pub fn widget_entries(lang: Lang, name: &'static str, frame: Option<bool>, size: Option<&'static str>, locked: bool) -> Vec<Entry> {
    let mut e = Vec::new();
    if let Some(has_file) = frame {
        e.push(entry(Action::FramePicture, i18n::ui(lang, "menu.framePicture"), '\u{EB9F}', true, false));
        if has_file {
            e.push(entry(Action::FloatPicture, i18n::ui(lang, "menu.floatPicture"), '\u{E8A7}', true, false));
        }
    }
    if let Some(label) = size.filter(|_| !locked) {
        e.push(entry(Action::WidgetSize, label, '\u{E740}', true, false));
    }
    if !locked {
        e.push(entry(Action::RemoveWidget, name, '\u{E74D}', true, frame.is_some()));
    }
    e.push(entry(Action::LockWidgets, i18n::ui(lang, if locked { "settings.unlockWidgets" } else { "settings.lockWidgets" }), '\u{E72E}', true, false));
    let mut rest = dock_entries(lang);
    rest[0].separator_before = true;
    e.extend(rest);
    e
}

/// The Start button's shapes, the current one checked. A side bar has no room for the oval.
pub fn shape_entries(lang: Lang, round: bool, width: f64, side: bool) -> Vec<Entry> {
    let now = if !round { Action::StartSquare } else if width > 1.0 && !side { Action::StartOval } else { Action::StartCircle };
    let rows = [(Action::StartSquare, "Bouton carré", "Square button"), (Action::StartCircle, "Bouton rond", "Circle button"), (Action::StartOval, "Bouton ovale", "Oval button")];
    let shown = if side { 2 } else { 3 };
    rows[..shown].iter().enumerate().map(|(i, &(a, fr, en))| entry(a, i18n::bi(lang, fr, en), if a == now { '\u{E73E}' } else { ' ' }, true, i == 0)).collect()
}

/// On the Start button: its picture, then the bar's own entries.
pub fn start_entries(lang: Lang, has_picture: bool) -> Vec<Entry> {
    let mut e = vec![entry(Action::StartPicture, i18n::ui(lang, "menu.startPicture"), '\u{EB9F}', true, false)];
    if has_picture {
        e.push(entry(Action::StartPictureReset, i18n::ui(lang, "menu.startPictureReset"), '\u{E7A7}', true, false));
    }
    e.push(entry(Action::FloatNew, i18n::ui(lang, "menu.floatNew"), '\u{E8A7}', true, false));
    let mut rest = dock_entries(lang);
    rest[0].separator_before = true;
    e.extend(rest);
    e
}

/// On the Start button or the bar itself.
/// A search result's app (WinGlass's context menu on a result).
pub fn path_entries(lang: Lang) -> Vec<Entry> {
    let e = |action, key, icon| Entry { action, label: i18n::ui(lang, key), icon, enabled: true, separator_before: false };
    vec![e(Action::RunAsAdmin, "apps.runAsAdmin", '\u{E7EF}'), e(Action::OpenLocation, "apps.openLocation", '\u{E838}')]
}

/// A Start menu app: pin / unpin there, pin to the dock, run as administrator, open its location, uninstall.
/// `games`: Lucent's own Jeux (Start only, nothing to uninstall); `local`: a path on disk (not a Store app id).
pub fn start_app_entries(lang: Lang, pinned: bool, games: bool, local: bool) -> Vec<Entry> {
    let mut e = vec![if pinned {
        entry(Action::UnpinStart, i18n::ui(lang, "menu.unpinStart"), '\u{E77A}', true, false)
    } else {
        entry(Action::PinStart, i18n::ui(lang, "menu.pinStart"), '\u{E840}', true, false)
    }];
    if pinned {
        e.push(entry(Action::TileColor, i18n::bi(lang, "Couleur de la tuile", "Tile colour"), '\u{E790}', true, false));
    }
    if !games {
        e.push(entry(Action::Pin, i18n::dock(lang, Dock::Pin), '\u{E718}', true, false));
    }
    if local {
        e.push(entry(Action::RunAsAdmin, i18n::ui(lang, "apps.runAsAdmin"), '\u{E7EF}', true, true));
        e.push(entry(Action::OpenLocation, i18n::ui(lang, "apps.openLocation"), '\u{E838}', true, false));
    }
    if !games {
        e.push(entry(Action::Uninstall, i18n::ui(lang, "apps.uninstall"), '\u{E74D}', true, true));
    }
    e
}

/// The tile colours of a Start pin (its menu after « Couleur de la tuile »), then « none ». The row's icon is the colour.
pub fn pin_color_entries(lang: Lang) -> Vec<Entry> {
    let names = [("Bleu", "Blue"), ("Sarcelle", "Teal"), ("Vert", "Green"), ("Ambre", "Amber"), ("Orange", "Orange"), ("Framboise", "Raspberry"), ("Violet", "Purple"), ("Gris", "Grey"), ("Aucune", "None")];
    names.iter().enumerate().map(|(k, (fr, en))| entry(Action::PinColor(k as u8), i18n::bi(lang, fr, en), ' ', true, k == PIN_COLORS.len())).collect()
}

/// A browser's profiles, then « New profile ».
pub fn profile_entries(lang: Lang, names: &[String]) -> Vec<Entry> {
    let mut e: Vec<Entry> = names.iter().enumerate().map(|(k, n)| entry(Action::Profile(k as u8), intern(n.clone()), '\u{E77B}', true, false)).collect();
    e.push(entry(Action::NewProfile, i18n::ui(lang, "apps.newProfile"), '\u{E710}', true, true));
    e
}

/// A widget's sizes (`1x1`, `2x1`…), the current one checked.
pub fn size_entries(sizes: &[&'static str], now: &str) -> Vec<Entry> {
    sizes.iter().enumerate().map(|(k, s)| entry(Action::Size(k as u8), intern(s.replace('x', " × ")), if *s == now { '\u{E73E}' } else { ' ' }, true, false)).collect()
}

/// Windows' Win+X tools, then signing out.
pub fn winx_entries(lang: Lang) -> Vec<Entry> {
    let mut e: Vec<Entry> = WINX.iter().enumerate().map(|(k, (_, key, sep))| entry(Action::WinX(k as u8), i18n::ui(lang, key), ' ', true, *sep)).collect();
    e.push(entry(Action::SignOut, i18n::ui(lang, "winx.signout"), '\u{E7E8}', true, false));
    e
}

pub fn dock_entries(lang: Lang) -> Vec<Entry> {
    vec![
        entry(Action::Undo, i18n::bi(lang, "Annuler la dernière action", "Undo last change"), '\u{E7A7}', true, false),
        entry(Action::AddWidgets, i18n::ui(lang, "menu.addWidgets"), '\u{E710}', true, false),
        entry(Action::TaskManager, i18n::ui(lang, "winx.taskmgr"), '\u{E9D9}', true, false),
        entry(Action::Settings, i18n::dock(lang, Dock::Settings), '\u{E713}', true, false), entry(Action::Quit, i18n::dock(lang, Dock::RestoreQuit), '\u{E7E8}', true, true)]
}

/// How tall a menu with these entries is, CSS px.
pub fn height(entries: &[Entry]) -> f32 {
    2.0 * PAD_Y + entries.iter().map(|e| ROW_H + if e.separator_before { SEP_H } else { 0.0 }).sum::<f32>()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub target: Target,
    pub entries: Vec<Entry>,
    /// Panel `[x, y, w, h]`.
    pub rect: [f32; 4],
    /// One row rect per entry.
    pub rows: Vec<[f32; 4]>,
    /// Separator lines.
    pub seps: Vec<[f32; 4]>,
    pub hover: Option<usize>,
}

impl Menu {
    /// `label_w`: the widest label (CSS px); `anchor`: the cursor; `bounds`: the window size; all CSS px.
    #[cfg(test)]
    pub fn new(target: Target, entries: Vec<Entry>, label_w: f32, anchor: (f32, f32), bounds: (f32, f32), rtl: bool) -> Menu {
        Menu::placed(target, entries, label_w, anchor, bounds, rtl, false)
    }

    /// `below`: a top dock opens its menu under the cursor.
    pub fn placed(target: Target, entries: Vec<Entry>, label_w: f32, anchor: (f32, f32), bounds: (f32, f32), rtl: bool, below: bool) -> Menu {
        let w = (2.0 * ROW_INSET + LABEL_X + label_w + 8.0).max(MIN_W).min(bounds.0 - 16.0);
        let h = height(&entries);
        let x = if rtl { anchor.0 - w } else { anchor.0 };
        let left = x.min(bounds.0 - w - 8.0).max(8.0);
        let top = if below { (anchor.1 + 4.0).min(bounds.1 - h - 8.0).max(8.0) } else { (anchor.1 - h - 4.0).max(8.0) };
        let (mut rows, mut seps) = (Vec::new(), Vec::new());
        let mut y = top + PAD_Y;
        for e in &entries {
            if e.separator_before {
                seps.push([left + 8.0, y + 4.0, w - 16.0, 1.0]);
                y += SEP_H;
            }
            rows.push([left + ROW_INSET, y, w - 2.0 * ROW_INSET, ROW_H]);
            y += ROW_H;
        }
        Menu { target, entries, rect: [left, top, w, h], rows, seps, hover: None }
    }

    /// Move the whole panel down by `dy` (the window grew above it).
    pub fn shift(&mut self, dy: f32) {
        self.rect[1] += dy;
        self.rows.iter_mut().chain(&mut self.seps).for_each(|r| r[1] += dy);
    }

    pub fn contains(&self, p: (f32, f32)) -> bool {
        inside(self.rect, p)
    }

    /// The enabled entry under `p`.
    pub fn row_at(&self, p: (f32, f32)) -> Option<usize> {
        self.rows.iter().position(|r| inside(*r, p)).filter(|&i| self.entries[i].enabled)
    }
}

/// A label built at run time (« Retirer Météo »), kept for the life of the process: one copy per distinct text.
pub fn intern(text: String) -> &'static str {
    static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = seen.iter().find(|s| **s == text) {
        return s;
    }
    let s: &'static str = Box::leak(text.into_boxed_str());
    seen.push(s);
    s
}

pub fn inside(r: [f32; 4], p: (f32, f32)) -> bool {
    p.0 >= r[0] && p.0 < r[0] + r[2] && p.1 >= r[1] && p.1 < r[1] + r[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_menus_follow_the_app_state() {
        let actions = |e: Vec<Entry>| e.iter().map(|e| e.action).collect::<Vec<_>>();
        assert_eq!(actions(app_entries(Lang::En, 0, true, false)), [Action::Open, Action::RunAsAdmin, Action::Pin, Action::Uninstall]);
        assert_eq!(actions(app_entries(Lang::En, 2, true, true)), [Action::NewWindow, Action::RunAsAdmin, Action::Close, Action::EndTask, Action::Unpin, Action::Uninstall]);
        assert_eq!(app_entries(Lang::En, 2, true, true)[2].label, "Close all windows");
        assert_eq!(actions(start_app_entries(Lang::En, false, false, true)), [Action::PinStart, Action::Pin, Action::RunAsAdmin, Action::OpenLocation, Action::Uninstall]);
        assert_eq!(actions(start_app_entries(Lang::En, true, true, false)), [Action::UnpinStart, Action::TileColor]);
        let colors = pin_color_entries(Lang::It);
        assert_eq!(colors.len(), PIN_COLORS.len() + 1);
        assert_eq!(colors[0].label, "Blu");
        assert_eq!(app_entries(Lang::Fr, 0, true, false)[0].label, "Ouvrir");
        // Nothing can start it again (web app with no Start entry): Open and Pin are greyed out.
        assert!(app_entries(Lang::En, 0, false, false).iter().all(|e| !e.enabled));
        assert_eq!(dock_entries(Lang::Ar)[4].label, "استعادة شريط المهام والخروج");
        // A browser on disk: its profiles and its folder.
        let browser = app_entries_with(Lang::It, 0, true, false, None, true, true);
        assert_eq!(actions(browser.clone()), [Action::Open, Action::Profiles, Action::RunAsAdmin, Action::OpenLocation, Action::Pin, Action::Uninstall]);
        assert_eq!((browser[1].label, browser[3].label), ("Apri con il profilo", "Apri percorso file"));
    }

    #[test]
    fn lists_opened_from_a_menu_are_whole() {
        let p = profile_entries(Lang::It, &["Alberto".into(), "Lavoro".into()]);
        assert_eq!(p.iter().map(|e| (e.action, e.label)).collect::<Vec<_>>(), [(Action::Profile(0), "Alberto"), (Action::Profile(1), "Lavoro"), (Action::NewProfile, "Nuovo profilo (altro account)")]);
        let s = size_entries(&["1x1", "2x1"], "2x1");
        assert_eq!(s.iter().map(|e| (e.label, e.icon)).collect::<Vec<_>>(), [("1 × 1", ' '), ("2 × 1", '\u{E73E}')]);
        // Locked widgets keep their size.
        assert!(widget_entries(Lang::En, "Remove", None, Some("Size"), false).iter().any(|e| e.action == Action::WidgetSize));
        assert!(!widget_entries(Lang::En, "Remove", None, Some("Size"), true).iter().any(|e| e.action == Action::WidgetSize));
        // Every Win+X row has its text and something to run.
        let w = winx_entries(Lang::It);
        assert_eq!((w.len(), w.last().map(|e| e.action)), (WINX.len() + 1, Some(Action::SignOut)));
        assert!(w.iter().all(|e| !e.label.starts_with("winx.")));
        assert!(WINX.iter().all(|(id, ..)| *id == "search" || *id == "desktop" || lucent_core::win32::winx::command(id).is_some()));
    }

    #[test]
    fn the_panel_opens_above_the_cursor_and_stays_inside() {
        // 150 px of label still fits the 230 px minimum (12 + 32 + 150 + 8 = 202).
        let m = Menu::new(Target::Dock, dock_entries(Lang::En), 150.0, (100.0, 260.0), (1920.0, 311.0), false);
        assert_eq!(m.rect[2], 230.0);
        assert_eq!(m.rect[3], 12.0 + 28.0 + 28.0 + 28.0 + 28.0 + 9.0 + 28.0);
        assert_eq!(m.rect[1] + m.rect[3], 256.0);
        assert_eq!(m.rect[0], 100.0);
        assert_eq!(m.rows[4][1], m.rect[1] + 6.0 + 28.0 + 28.0 + 28.0 + 28.0 + 9.0);
        assert_eq!(m.row_at((150.0, m.rows[4][1] + 3.0)), Some(4));
        assert!(m.row_at((150.0, m.seps[0][1])).is_none(), "separators are not rows");
        // Right to left: opens toward the left; near the edge it is pushed back inside.
        let rtl = Menu::new(Target::Dock, dock_entries(Lang::Ar), 150.0, (1000.0, 260.0), (1920.0, 311.0), true);
        assert_eq!(rtl.rect[0] + rtl.rect[2], 1000.0);
        let edge = Menu::new(Target::Dock, dock_entries(Lang::En), 150.0, (1900.0, 20.0), (1920.0, 311.0), false);
        assert_eq!((edge.rect[0] + edge.rect[2], edge.rect[1]), (1912.0, 8.0));
    }
}

