//! The Windows tools of the Win+X menu, opened from the Lucent menu. Only the fixed ids of `command` run: never a path
//! or a command line that came from elsewhere.

use super::{apps_enum, desktops};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// What a tool starts: (shell verb, target, arguments). None for an unknown id and for the two that are not programs
/// (`search`, `desktop`).
pub fn command(id: &str) -> Option<(&'static str, &'static str, Option<&'static str>)> {
    Some(match id {
        "apps" => ("open", "ms-settings:appsfeatures", None),
        "power-options" => ("open", "powercfg.cpl", None),
        "eventvwr" => ("open", "eventvwr.msc", None),
        "system" => ("open", "ms-settings:about", None),
        "devmgmt" => ("open", "devmgmt.msc", None),
        "network" => ("open", "ncpa.cpl", None),
        "diskmgmt" => ("open", "diskmgmt.msc", None),
        "compmgmt" => ("open", "compmgmt.msc", None),
        "terminal" => ("open", "wt.exe", None),
        "terminal-admin" => ("runas", "wt.exe", None),
        "taskmgr" => ("open", "taskmgr.exe", None),
        "settings" => ("open", "ms-settings:", None),
        "explorer" => ("open", "explorer.exe", None),
        "run" => ("open", "rundll32.exe", Some("shell32.dll,#61")),
        _ => return None,
    })
}

pub fn run(id: &str) -> Result<(), String> {
    match id {
        // `ms-search:` is not a registered protocol: the shell answers its own shortcut instead.
        "search" => desktops::win_s(),
        "desktop" => apps_enum::toggle_desktop(),
        _ => {
            let (verb, target, args) = command(id).ok_or_else(|| format!("unknown Windows tool '{id}'"))?;
            apps_enum::shell_exec_sta(verb, target, args, SW_SHOWNORMAL)
        }
    }
}
