//! Unread counts read from window titles, the way web and Electron apps announce them: "(3) Discord | #general",
//! "(12) WhatsApp", "Telegram (5)", "• Slack". Browsers are skipped: their title is the open tab's, not theirs.
//! Ported from WinGlass (`src/lib/unread.ts`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    Count(u32),
    /// Unread, no number ("• Slack").
    Dot,
}

const BROWSERS: [&str; 8] = ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "zen"];

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// 1 to 4 ASCII digits.
fn count(s: &str) -> Option<u32> {
    if (1..=4).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) { s.parse().ok() } else { None }
}

pub fn from_title(title: &str, app_name: &str) -> Option<Unread> {
    let t = title.trim();
    // "(3) …" / "[12+] …": an opening bracket, the count, an optional +, a closing bracket, a space.
    if let Some((inside, after)) = t.strip_prefix(['(', '[']).and_then(|r| r.split_once([')', ']'])) {
        if let Some(n) = count(inside.strip_suffix('+').unwrap_or(inside)).filter(|_| after.starts_with(char::is_whitespace)) {
            return Some(Unread::Count(n));
        }
    }
    // "Telegram (5)": only when what precedes the count is the app's own name, not "report (2).docx".
    if let Some((head, n)) = t.strip_suffix(')').and_then(|s| s.rsplit_once('(')) {
        if let (Some(n), Some(name)) = (count(n), head.strip_suffix(char::is_whitespace)) {
            if name.ends_with(|c: char| !c.is_whitespace()) && norm(name) == norm(app_name) {
                return Some(Unread::Count(n));
            }
        }
    }
    let mut c = t.chars();
    (matches!(c.next(), Some('•' | '●')) && c.next().is_some_and(char::is_whitespace)).then_some(Unread::Dot)
}

/// The app's badge: the highest count among its windows, else a dot; none for browsers or a count of 0.
pub fn for_app<'a>(titles: impl IntoIterator<Item = &'a str>, app_name: &str, exe_path: Option<&str>) -> Option<Unread> {
    let file = exe_path.unwrap_or("").rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    if BROWSERS.contains(&file.strip_suffix(".exe").unwrap_or(&file)) {
        return None;
    }
    let mut best = None;
    for title in titles {
        match (from_title(title, app_name), best) {
            (Some(Unread::Count(n)), Some(Unread::Count(b))) => best = Some(Unread::Count(n.max(b))),
            (Some(Unread::Count(n)), _) => best = Some(Unread::Count(n)),
            (Some(Unread::Dot), None) => best = Some(Unread::Dot),
            _ => {}
        }
    }
    best.filter(|b| *b != Unread::Count(0))
}

#[cfg(test)]
mod tests {
    use super::Unread::{Count, Dot};
    use super::*;

    #[test]
    fn counts_from_titles() {
        assert_eq!(from_title("(3) Discord | #general", "Discord"), Some(Count(3)));
        assert_eq!(from_title("[12+] Inbox", "Mail"), Some(Count(12)));
        assert_eq!(from_title("  (12) WhatsApp ", "WhatsApp"), Some(Count(12)));
        assert_eq!(from_title("Telegram (5)", "Telegram"), Some(Count(5)));
        assert_eq!(from_title("• Slack", "Slack"), Some(Dot));
        assert_eq!(from_title("● Slack", "Slack"), Some(Dot));
        // Not counts: a file name, five digits, no space after the bracket, someone else's name.
        assert_eq!(from_title("report (2).docx - Word", "Word"), None);
        assert_eq!(from_title("(12345) x", "x"), None);
        assert_eq!(from_title("(3)Discord", "Discord"), None);
        assert_eq!(from_title("(3)", "Discord"), None);
        assert_eq!(from_title("Notes (2)", "Telegram"), None);
        assert_eq!(from_title("Telegram  (2)", "Telegram"), None);
        assert_eq!(from_title("(a) b", "b"), None);
        assert_eq!(from_title("", "x"), None);
        assert_eq!(from_title("•Slack", "Slack"), None);
    }

    #[test]
    fn app_badge_takes_the_highest_count() {
        let exe = Some(r"C:\Apps\Discord\app-1.0\Discord.exe");
        assert_eq!(for_app(["• a", "(2) b", "(7) c"], "Discord", exe), Some(Count(7)));
        assert_eq!(for_app(["• a", "plain"], "Discord", exe), Some(Dot));
        assert_eq!(for_app(["(0) a"], "Discord", exe), None);
        assert_eq!(for_app(["plain"], "Discord", None), None);
        // A browser's title is its tab's.
        assert_eq!(for_app(["(3) Gmail"], "Google Chrome", Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe")), None);
        assert_eq!(for_app(["(3) Gmail"], "Firefox", Some("/usr/bin/firefox")), None);
    }
}
