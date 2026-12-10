//! Native Windows toasts and the prayer chime, with no UI toolkit (the Tauri app shows its native toasts through
//! tauri-plugin-notification and its chime through WebAudio; this is the same pair for the native app).

use std::sync::OnceLock;

use windows::core::{HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// The app identifier the installer gives the Start menu shortcut.
const APP_ID: &str = "com.ayoubyone.lucent";
/// What tauri-plugin-notification falls back to for a build run from cargo's `target\`: Windows shows a toast only
/// for an AUMID some shortcut carries, and a dev build has none.
const POWERSHELL_APP_ID: &str = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

fn app_id() -> &'static str {
    let dev = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.to_string_lossy().to_lowercase()))
        .is_some_and(|d| d.ends_with(r"target\debug") || d.ends_with(r"target\release"));
    if dev { POWERSHELL_APP_ID } else { APP_ID }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// The toast document: title + body, silent (the chime, when asked, is ours).
pub fn toast_xml(title: &str, body: &str) -> String {
    format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><audio silent="true"/></toast>"#,
        escape(title),
        escape(body)
    )
}

/// Show a Windows notification (Action Center). Runs on its own short thread: WinRT wants an initialised apartment
/// and the caller may be the UI thread. Failures are logged, never fatal.
pub fn toast(title: &str, body: &str) {
    let xml = toast_xml(title, body);
    let _ = std::thread::Builder::new().name("lucent-toast".into()).spawn(move || {
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let shown = (|| -> windows::core::Result<()> {
            let doc = XmlDocument::new()?;
            doc.LoadXml(&HSTRING::from(xml))?;
            let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id()))?;
            notifier.Show(&ToastNotification::CreateToastNotification(&doc)?)
        })();
        if let Err(e) = shown {
            eprintln!("lucent: native toast failed: {e}");
        }
        if com.is_ok() {
            unsafe { CoUninitialize() };
        }
    });
}

const RATE: u32 = 22_050;

/// PrayerScheduler's chime as a 16-bit mono WAV: two sine tones (E5 then B5, 0.38 s apart), each rising to 0.1 in
/// 50 ms then decaying exponentially to 0.0001 at 1.8 s, cut at 1.9 s.
pub fn chime_wav() -> Vec<u8> {
    let tones = [(659.25f64, 0.0f64), (987.77, 0.38)];
    let n = ((0.38 + 1.9) * RATE as f64) as usize;
    let gain = |t: f64| {
        if !(0.0..1.9).contains(&t) {
            0.0
        } else if t < 0.05 {
            0.1 * t / 0.05
        } else if t < 1.8 {
            0.1 * 0.001f64.powf((t - 0.05) / 1.75)
        } else {
            0.0001
        }
    };
    let data_len = (n * 2) as u32;
    let mut wav = Vec::with_capacity(44 + n * 2);
    for part in [&b"RIFF"[..], &(36 + data_len).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes()] {
        wav.extend_from_slice(part);
    }
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        let t = i as f64 / RATE as f64;
        let v: f64 = tones.iter().map(|(f, start)| gain(t - start) * (std::f64::consts::TAU * f * (t - start)).sin()).sum();
        wav.extend_from_slice(&((v.clamp(-1.0, 1.0) * i16::MAX as f64) as i16).to_le_bytes());
    }
    wav
}

/// Play the chime without blocking (the WAV lives for the whole run: `SND_ASYNC` reads it while playing).
pub fn chime() {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = WAV.get_or_init(chime_wav);
    // No audio device: PlaySound fails quietly and the toasts are enough.
    let _ = unsafe { PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

/// The quick timer ran out: Windows' alarm sound from the user's sound scheme (silent under « No sounds »), a beep if
/// the scheme has none.
pub fn alarm() {
    use windows::Win32::Media::Audio::SND_ALIAS;
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
    unsafe {
        if !PlaySoundW(windows::core::w!("Notification.Looping.Alarm"), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT).as_bool() {
            let _ = MessageBeep(MB_ICONASTERISK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_toast_escapes_its_text() {
        let x = toast_xml("Fajr <5 min>", "Tom & \"Jerry\"");
        assert!(x.contains("<text>Fajr &lt;5 min&gt;</text>") && x.contains("Tom &amp; &quot;Jerry&quot;"));
    }

    #[test]
    fn the_chime_is_a_valid_two_tone_wav() {
        let w = chime_wav();
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        let sample = |t: f64| i16::from_le_bytes(w[44 + 2 * (t * RATE as f64) as usize..][..2].try_into().unwrap());
        let peak = |from: f64, to: f64| ((from * RATE as f64) as usize..(to * RATE as f64) as usize).map(|i| sample(i as f64 / RATE as f64).unsigned_abs()).max().unwrap();
        assert!(peak(0.05, 0.1) > 2500, "first tone at full gain");
        assert!(peak(2.2, 2.27) < 50, "both tones decayed");
        assert_eq!(sample(0.0), 0);
    }
}
