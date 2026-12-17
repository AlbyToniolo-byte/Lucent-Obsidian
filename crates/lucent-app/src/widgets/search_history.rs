//! Only successful launcher choices. Keep one folded initial per counter, never the typed text.
use std::collections::BTreeMap;

use lucent_core::host::HostRef;
use lucent_core::win32::{app_search, apps_enum};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};

use super::search::Item;

const KEY: &str = "search_history_v1";
static HISTORY: RwLock<Vec<Entry>> = RwLock::new(Vec::new());
static WRITE: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Target {
    App { name: String, path: String, folder: Option<String> },
    File { name: String, path: String, is_dir: bool },
    Reveal { name: String, path: String, is_dir: bool },
}

impl Target {
    fn path(&self) -> &str {
        match self {
            Self::App { path, .. } | Self::File { path, .. } | Self::Reveal { path, .. } => path,
        }
    }

    fn item(&self) -> Item {
        match self.clone() {
            Self::App { name, path, folder } => Item::App { name, path, folder },
            Self::File { name, path, is_dir } => Item::File { name, path, is_dir },
            Self::Reveal { name, path, is_dir } => Item::Path { name, path, is_dir, exact: true },
        }
    }

    pub fn open(self, host: &HostRef, initial: Option<char>, admin: bool) -> Result<(), String> {
        let path = self.path();
        let missing = match &self {
            Self::App { .. } => !matches!(path, super::act::GAMES_APP | super::act::ACCOUNTS) && !app_search::is_indexed(path),
            _ => !app_search::is_local_path(path) || matches!(std::path::Path::new(path).try_exists(), Ok(false)),
        };
        if missing {
            update(host, |entries| entries.retain(|e| e.target.path() != path))?;
            return Err("Search result no longer available".into());
        }
        match &self {
            Self::App { .. } if path == super::act::GAMES_APP => host.emit("open:games", serde_json::Value::Null),
            Self::App { .. } if path == super::act::ACCOUNTS => host.emit("open:accounts", serde_json::Value::Null),
            Self::App { .. } if admin => apps_enum::launch_admin(path)?,
            Self::App { .. } => apps_enum::launch(path)?,
            Self::File { is_dir: false, .. } => apps_enum::shell_open(path, None)?,
            _ => app_search::open_path(path)?,
        }
        update(host, |entries| record(entries, self, initial))
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    target: Target,
    counts: BTreeMap<char, u32>,
}

pub fn load(host: &HostRef) {
    *HISTORY.write() = host.db().kv_get(KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
}

pub fn clear(host: &HostRef) -> Result<(), String> {
    update(host, Vec::clear)
}

// Launch workers may finish together. Keep SQLite I/O outside the UI's lock.
fn update(host: &HostRef, change: impl FnOnce(&mut Vec<Entry>)) -> Result<(), String> {
    let _writer = WRITE.lock();
    let mut entries = HISTORY.read().clone();
    change(&mut entries);
    let json = serde_json::to_string(&entries).map_err(|e| e.to_string())?;
    host.db().kv_set(KEY, &json).map_err(|e| e.to_string())?;
    *HISTORY.write() = entries;
    host.emit("search:history", serde_json::Value::Null);
    Ok(())
}

fn record(entries: &mut Vec<Entry>, target: Target, initial: Option<char>) {
    // Revealing a file in Explorer must never change its learned double-click action.
    let mut counts = entries.iter().position(|e| e.target.path() == target.path()
        && std::mem::discriminant(&e.target) == std::mem::discriminant(&target))
        .map(|i| entries.remove(i).counts).unwrap_or_default();
    if let Some(c) = initial {
        let count = counts.entry(c).or_default();
        *count = count.saturating_add(1);
    }
    entries.insert(0, Entry { target, counts });
    entries.truncate(100);
}

pub fn recent() -> Vec<Item> {
    let mut seen = std::collections::HashSet::new();
    HISTORY.read().iter().filter(|e| seen.insert(e.target.path())).take(6).map(|e| e.target.item()).collect()
}

pub fn promote(q: &str, items: &mut Vec<Item>) {
    let folded = app_search::fold(q);
    let mut chars = folded.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        promote_initial(&HISTORY.read(), c, items);
    }
}

fn promote_initial(entries: &[Entry], c: char, items: &mut Vec<Item>) {
    // Newest first, so ties go to the last choice. It may fall outside the index's result limit.
    let Some(best) = entries.iter().rev().filter(|e| e.counts.contains_key(&c)).max_by_key(|e| e.counts[&c]) else { return };
    items.retain(|i| !matches!(i, Item::App { path, .. } | Item::File { path, .. } | Item::Path { path, .. } if path == best.target.path()));
    items.insert(0, best.target.item());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revealing_a_document_does_not_replace_opening_it() {
        let mut entries = Vec::new();
        let file = Target::File { name: "paper".into(), path: "paper.pdf".into(), is_dir: false };
        record(&mut entries, file.clone(), Some('p'));
        record(&mut entries, Target::Reveal { name: "paper".into(), path: "paper.pdf".into(), is_dir: false }, None);
        let mut items = Vec::new();
        promote_initial(&entries, 'p', &mut items);
        assert_eq!(items, [file.item()]);
    }

    #[test]
    fn frequency_survives_reload_and_recents_do_not_train_another_letter() {
        let app = |s: &str| Target::App { name: s.into(), path: s.into(), folder: None };
        let mut entries = Vec::new();
        for (name, c) in [("Spotify", 's'), ("Steam", 's'), ("Spotify", 's'), ("Steam", 't')] {
            record(&mut entries, app(name), Some(c));
        }
        record(&mut entries, app("Steam"), None);
        let json = serde_json::to_string(&entries).unwrap();
        let entries: Vec<Entry> = serde_json::from_str(&json).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].target, app("Steam"));
        let mut items = vec![app("Steam").item()];
        promote_initial(&entries, 's', &mut items);
        assert_eq!(items[0], app("Spotify").item());
        promote_initial(&entries, 't', &mut items);
        assert_eq!(items, [app("Steam").item(), app("Spotify").item()]);
    }
}
