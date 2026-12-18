//! Windows-button power section: lock, sleep, restart, shut down. Restart and shut down are only
//! sent after the in-menu confirmation step. `LUCENT_POWER_DRY_RUN=1` logs the action to
//! exit.log instead of running it (end-to-end checks never power the machine off).

use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Sleep,
    Restart,
    Shutdown,
    /// Ends the session: the caller confirms it first, as the two above.
    SignOut,
}

impl PowerAction {
    pub fn parse(raw: &str) -> Option<PowerAction> {
        match raw {
            "lock" => Some(PowerAction::Lock),
            "sleep" => Some(PowerAction::Sleep),
            "restart" => Some(PowerAction::Restart),
            "shutdown" => Some(PowerAction::Shutdown),
            _ => None,
        }
    }

    /// `shutdown.exe` arguments (restart / shut down only). The normal session-end path runs, so
    /// WM_QUERYENDSESSION restores the taskbar before Windows goes down.
    fn shutdown_args(self) -> Option<&'static [&'static str]> {
        match self {
            PowerAction::Restart => Some(&["/r", "/t", "0"]),
            PowerAction::Shutdown => Some(&["/s", "/t", "0"]),
            PowerAction::SignOut => Some(&["/l"]),
            PowerAction::Lock | PowerAction::Sleep => None,
        }
    }
}

fn dry_run() -> bool {
    std::env::var("LUCENT_POWER_DRY_RUN").is_ok_and(|v| v == "1")
}

pub fn run(action: PowerAction) -> Result<(), String> {
    if dry_run() {
        super::exit_log(&format!("power action (dry run): {action:?}"));
        return Ok(());
    }
    if let Some(args) = action.shutdown_args() {
        return Command::new("shutdown.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("shutdown.exe: {e}"));
    }
    unsafe {
        match action {
            PowerAction::Lock => LockWorkStation().map_err(|e| e.to_string()),
            // Sleep (not hibernate), wake events allowed.
            _ => {
                if SetSuspendState(false, false, false) {
                    Ok(())
                } else {
                    Err("SetSuspendState failed".into())
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PowerAction;

    #[test]
    fn only_known_actions_parse_and_only_restart_shutdown_use_shutdown_exe() {
        assert_eq!(PowerAction::parse("lock"), Some(PowerAction::Lock));
        assert_eq!(PowerAction::parse("sleep"), Some(PowerAction::Sleep));
        assert_eq!(PowerAction::parse("hibernate"), None);
        assert_eq!(PowerAction::parse("Shutdown"), None);
        assert_eq!(PowerAction::Restart.shutdown_args(), Some(&["/r", "/t", "0"][..]));
        assert_eq!(PowerAction::Shutdown.shutdown_args(), Some(&["/s", "/t", "0"][..]));
        assert_eq!(PowerAction::SignOut.shutdown_args(), Some(&["/l"][..]));
        assert_eq!(PowerAction::Lock.shutdown_args(), None);
        assert_eq!(PowerAction::Sleep.shutdown_args(), None);
    }
}

/// The PC actually has a battery (a laptop, tablet or handheld). A desktop reports "no system battery" on mains
/// power, and its tile would only ever read "Plugged in": the widget stays out of the bar and the picker.
pub fn has_battery() -> bool {
    // BATTERY_FLAG_NO_BATTERY: the one flag of SYSTEM_POWER_STATUS::BatteryFlag a desktop reports.
    const NO_BATTERY: u8 = 128;
    let mut status = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut status) }.is_ok() && status.BatteryFlag != NO_BATTERY
}

/// Windows' battery saver (Energy saver) is on right now.
pub fn battery_saver() -> bool {
    let mut status = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut status) }.is_ok() && status.SystemStatusFlag == 1
}

/// Turns battery saver on or off through its threshold: 100 % starts it at once (on battery), 20 % is Windows' default.
// shortcut: no public API toggles it directly; on mains power Windows only applies it once the PC runs on battery.
pub fn set_battery_saver(on: bool) -> Result<(), String> {
    let level = if on { "100" } else { "20" };
    for args in [&["/setdcvalueindex", "SCHEME_CURRENT", "SUB_ENERGYSAVER", "ESBATTTHRESHOLD", level][..], &["/setactive", "SCHEME_CURRENT"][..]] {
        let ok = Command::new("powercfg").args(args).creation_flags(CREATE_NO_WINDOW.0).status().map_err(|e| e.to_string())?.success();
        if !ok {
            return Err(format!("powercfg {}", args.join(" ")));
        }
    }
    Ok(())
}

/// « Rester éveillé » (Lucent menu): while on, a parked thread holds "system and display required", so the PC does
/// not sleep and the screen stays on, until it is turned off or Lucent quits. Ported from WinGlass.
static AWAKE: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>> = std::sync::Mutex::new(None);

pub fn keep_awake() -> bool {
    AWAKE.lock().is_ok_and(|a| a.is_some())
}

pub fn set_keep_awake(on: bool) {
    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    let Ok(mut awake) = AWAKE.lock() else { return };
    if on && awake.is_none() {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let started = std::thread::Builder::new().name("lucent-keep-awake".into()).spawn(move || {
            // The state belongs to this thread: it lasts until the thread resets it or exits.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
            let _ = rx.recv();
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        });
        if started.is_ok() {
            *awake = Some(tx);
        }
    } else if !on && let Some(tx) = awake.take() {
        let _ = tx.send(());
    }
}

/// Empties every drive's Recycle Bin; Windows asks for confirmation itself.
pub fn empty_recycle_bin() -> Result<(), String> {
    match unsafe { windows::Win32::UI::Shell::SHEmptyRecycleBinW(None, windows::core::PCWSTR::null(), 0) } {
        Ok(()) => Ok(()),
        // E_UNEXPECTED: already empty; ERROR_CANCELLED: the user said no to Windows' confirmation.
        Err(e) if matches!(e.code().0 as u32, 0x8000_FFFF | 0x8007_04C7) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
