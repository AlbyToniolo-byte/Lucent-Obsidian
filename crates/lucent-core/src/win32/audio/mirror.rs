//! Each output owns its WASAPI clients on one MTA thread. Dropping the sender stops it.
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
    IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::core::{HSTRING, Result as WinResult};

enum Control {
    Delay(u32),
    Mute(bool),
}

pub(super) struct Mirror(Sender<Control>);

impl Mirror {
    pub(super) fn start(
        source: String,
        dest: String,
        delay_ms: u32,
        muted: bool,
        failed: impl FnOnce(String) + Send + 'static,
    ) -> Result<Self, String> {
        if source == dest {
            return Err("Cannot mirror an output to itself".into());
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("lucent-mirror".into()).spawn(move || {
            // Release every COM object before leaving the apartment.
            let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().and_then(|_| {
                let result = stream(&source, &dest, delay_ms, muted, rx);
                unsafe { CoUninitialize() };
                result
            });
            if let Err(e) = result {
                failed(e.to_string());
            }
        }).map_err(|e| e.to_string())?;
        Ok(Self(tx))
    }

    pub(super) fn set_delay(&self, ms: u32) {
        let _ = self.0.send(Control::Delay(ms));
    }

    pub(super) fn set_muted(&self, muted: bool) {
        let _ = self.0.send(Control::Mute(muted));
    }
}

// Buffers contain whole frames. Pad the front on a delay increase and discard
// oldest frames on a decrease or if independent hardware clocks drift apart.
fn resize_delay(queue: &mut VecDeque<u8>, old: usize, new: usize) {
    if new > old {
        for _ in old..new {
            queue.push_front(0);
        }
    } else {
        queue.drain(..(old - new).min(queue.len()));
    }
}

fn stream(source: &str, dest: &str, delay_ms: u32, mut muted: bool, rx: Receiver<Control>) -> WinResult<()> {
    // All buffers below are owned by their WASAPI clients until ReleaseBuffer.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let input: IAudioClient = devices.GetDevice(&HSTRING::from(source))?.Activate(CLSCTX_ALL, None)?;
        let output: IAudioClient = devices.GetDevice(&HSTRING::from(dest))?.Activate(CLSCTX_ALL, None)?;
        // Keep the exact source mix (including its channel mask). Let the shared
        // engine convert it to the destination rate and channel layout.
        let format = input.GetMixFormat()?;
        let rate = (*format).nSamplesPerSec as usize;
        let frame = (*format).nBlockAlign as usize;
        let init = input.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 800_000, 0, format, None)
            .and_then(|_| output.Initialize(AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                400_000, 0, format, None));
        CoTaskMemFree(Some(format.cast()));
        init?;

        let capture: IAudioCaptureClient = input.GetService()?;
        let render: IAudioRenderClient = output.GetService()?;
        let capacity = output.GetBufferSize()?;
        let bytes = |ms: u32| rate * ms as usize / 1000 * frame;
        let mut delay = bytes(delay_ms.min(500));
        let mut queue = VecDeque::with_capacity(bytes(700));
        input.Start()?;
        if !muted {
            output.Start()?;
        }

        loop {
            match rx.recv_timeout(Duration::from_millis(4)) {
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Ok(Control::Delay(ms)) => {
                    let next = bytes(ms.min(500));
                    if !queue.is_empty() {
                        resize_delay(&mut queue, delay, next);
                    }
                    delay = next;
                }
                Ok(Control::Mute(value)) if value != muted => {
                    muted = value;
                    if muted {
                        output.Stop()?;
                        output.Reset()?;
                        queue.clear();
                    } else {
                        output.Start()?;
                    }
                }
                _ => {}
            }

            let pending = output.GetCurrentPadding()?;
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if !muted && frames > 0 {
                    // Loopback can stop producing packets when the source is idle.
                    let gap = flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0;
                    if queue.is_empty() || gap {
                        let target = delay.saturating_sub(pending as usize * frame);
                        queue.resize(queue.len().max(target), 0);
                    }
                    let len = frames as usize * frame;
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        queue.resize(queue.len() + len, 0);
                    } else {
                        queue.extend(std::slice::from_raw_parts(data, len));
                    }
                }
                capture.ReleaseBuffer(frames)?;
            }
            if queue.is_empty() {
                continue;
            }

            let excess = queue.len().saturating_sub(delay + bytes(60));
            queue.drain(..excess);
            let free = capacity.saturating_sub(pending);
            let frames = free.min((queue.len() / frame) as u32);
            if frames != 0 {
                let data = render.GetBuffer(frames)?;
                let len = frames as usize * frame;
                let (first, second) = queue.as_slices();
                let n = len.min(first.len());
                std::ptr::copy_nonoverlapping(first.as_ptr(), data, n);
                std::ptr::copy_nonoverlapping(second.as_ptr(), data.add(n), len - n);
                #[cfg(not(test))]
                render.ReleaseBuffer(frames, 0)?;
                // Hardware tests must never forward the user's audio to another output.
                #[cfg(test)]
                {
                    render.ReleaseBuffer(frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
                    tests::RENDERED.fetch_add(frames, std::sync::atomic::Ordering::Relaxed);
                }
                queue.drain(..len);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    pub(super) static RENDERED: AtomicU32 = AtomicU32::new(0);

    #[test]
    #[ignore = "requires two active Windows outputs"]
    fn silent_loopback_to_second_device() {
        use windows::Win32::Media::Audio::{eConsole, eRender};
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let primary = devices.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
            let id = super::super::device_id(&primary);
            let outputs = super::super::list_devices(&devices, eRender, &id);
            let dest = outputs.iter().find(|d| !d.is_default).expect("second output");
            eprintln!("{} -> {}", super::super::device_name(&primary), dest.name);

            let client: IAudioClient = primary.Activate(CLSCTX_ALL, None).unwrap();
            let fmt = client.GetMixFormat().unwrap();
            let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 800_000, 0, fmt, None);
            CoTaskMemFree(Some(fmt.cast()));
            init.unwrap();
            let render: IAudioRenderClient = client.GetService().unwrap();
            let capacity = client.GetBufferSize().unwrap();
            let (tx, rx) = mpsc::channel();
            RENDERED.store(0, Ordering::Relaxed);
            let route = Mirror::start(id, dest.id.clone(), 0, true, move |e| tx.send(e).unwrap_or(())).unwrap();
            client.Start().unwrap();
            for i in 0..50 {
                if let Ok(e) = rx.try_recv() { panic!("{e}"); }
                if i == 10 {
                    assert_eq!(RENDERED.load(Ordering::Relaxed), 0);
                    route.set_delay(30);
                    route.set_muted(false);
                }
                let n = capacity - client.GetCurrentPadding().unwrap();
                if n > 0 {
                    render.GetBuffer(n).unwrap();
                    render.ReleaseBuffer(n, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32).unwrap();
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            drop(route);
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Err(RecvTimeoutError::Disconnected));
            let frames = RENDERED.load(Ordering::Relaxed);
            eprintln!("{frames} frames rendered");
            assert!(frames > 0);
        }
    }

    #[test]
    fn delay_edits_preserve_recent_frames() {
        let mut q = VecDeque::from([1, 2, 3, 4]);
        resize_delay(&mut q, 0, 2);
        assert_eq!(q, [0, 0, 1, 2, 3, 4]);
        resize_delay(&mut q, 6, 2);
        assert_eq!(q, [3, 4]);
        resize_delay(&mut q, 10, 0);
        assert!(q.is_empty());
    }

    #[test]
    fn refuses_feedback_before_opening_devices() {
        assert!(Mirror::start("a".into(), "a".into(), 0, false, |_| {}).is_err());
    }
}
