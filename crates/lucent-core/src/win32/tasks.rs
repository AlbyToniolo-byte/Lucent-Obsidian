//! Apps that stopped responding, and ending one the user confirmed (search « kill »).

use serde::Serialize;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsHungAppWindow};

use super::apps_enum;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HungApp {
    pub pid: u32,
    pub name: String,
    pub title: String,
    pub icon_key: String,
}

/// Programs never ended from Lucent: the shell would take the desktop with it, the others the session.
fn protected(exe: Option<&str>) -> bool {
    exe.and_then(|e| e.rsplit(['\\', '/']).next())
        .is_some_and(|n| ["explorer.exe", "dwm.exe", "winlogon.exe", "csrss.exe", "lucent.exe", "lucent-obsidian.exe"].iter().any(|p| n.eq_ignore_ascii_case(p)))
}

/// Dock apps with a window Windows reports as not responding (no message pumped for 5 s), one per process.
pub fn hung_apps() -> Vec<HungApp> {
    let mut out: Vec<HungApp> = Vec::new();
    for app in apps_enum::list_apps().into_iter().filter(|a| !protected(a.exe_path.as_deref())) {
        for w in &app.windows {
            let h = HWND(w.hwnd as isize as *mut _);
            if !unsafe { IsHungAppWindow(h).as_bool() } {
                continue;
            }
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if pid != 0 && pid != std::process::id() && !out.iter().any(|a| a.pid == pid) {
                out.push(HungApp { pid, name: app.name.clone(), title: w.title.clone(), icon_key: app.icon_key.clone() });
            }
        }
    }
    out
}

/// End a process listed as not responding. Checked again here: the app may have recovered, or its pid gone to another
/// program, while the user was confirming.
pub fn end_hung(pid: u32) -> Result<(), String> {
    if !hung_apps().iter().any(|a| a.pid == pid) {
        return Err("this app is responding again".into());
    }
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, false, pid).map_err(|e| format!("cannot end this app: {e}"))?;
        let out = TerminateProcess(process, 1).map_err(|e| format!("cannot end this app: {e}"));
        let _ = CloseHandle(process);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_and_lucent_are_never_ended() {
        assert!(protected(Some(r"C:\Windows\Explorer.EXE")) && protected(Some("lucent-obsidian.exe")));
        assert!(!protected(Some(r"C:\Program Files\App\app.exe")) && !protected(None));
        // A process that is not hung is refused, whoever asks.
        assert!(end_hung(std::process::id()).is_err());
    }
}
