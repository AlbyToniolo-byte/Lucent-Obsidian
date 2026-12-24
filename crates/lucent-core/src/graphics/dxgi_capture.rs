//! IDXGIOutputDuplication capture of the desktop region directly behind the dock.
//!
//! * Only the dock's bounding rectangle is copied (CopySubresourceRegion into a small staging
//!   texture), never the full desktop.
//! * Zero per-frame heap allocations: one staging `ID3D11Texture2D` and one pixel buffer are
//!   allocated up front and reused; they are only re-created when the dock rect changes size.
//!   Rows are copied as-is (BGRA): wgpu accepts this layout directly.
//! * Idle gating: frames whose `AccumulatedFrames` is zero, that only moved the cursor, or whose
//!   dirty/move rects miss the dock between safety checks are released without readback, so a
//!   static desktop costs no GPU copies and no IPC.
//! * Full pause: while the theme is not liquid glass, or the dock is hidden (fullscreen app, auto-hide),
//!   the duplication and D3D device are released and the thread parks on a condition variable
//!   (0% CPU, 0% GPU) until something changes. A failing duplication (DXGI_ERROR_ACCESS_LOST: mode
//!   change, secure desktop, another app's exclusive fullscreen) is released and retried with a growing
//!   back-off (`backoff`), never re-created in a tight loop.
//! * The dock window is excluded from capture (WDA_EXCLUDEFROMCAPTURE) only while its live glass is on
//!   screen, so the shader sees what is *behind* the dock rather than the dock itself. Hidden (fullscreen
//!   app, auto-hide) the exclusion is dropped (WDA_NONE): NVIDIA ShadowPlay / the NVIDIA App treat any
//!   window with a capture affinity as protected content and stopped recording games because of the
//!   hidden dock. WDA_MONITOR is never used. Before Windows 10
//!   2004 (8.1, early 10) that flag acts as WDA_MONITOR (a black window in its own capture), so
//!   nothing is captured there: the dock and Settings keep their frosted fallback surfaces.
//! * The native dock and overlay panels read BGRA frames on `glass:frame`. Panels use their own
//!   capture slots (`set_overlay_rect`) even when the main dock is parked.
//! * « Verre liquide sur tous les écrans » (off by default): each extra dock (`dock-1`…, one per other
//!   monitor) gets its own thread, D3D device and duplication of its own output (`extra_loop`), excluded
//!   from capture like the main dock. Same idle gating, at most 60 fps (15 in eco mode); it polls
//!   every 250 ms instead of parking while its dock is hidden. Off: threads end, exclusions are dropped.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use parking_lot::{Condvar, Mutex};
use crate::events::Sink;
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice,
    ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_MOVE_RECT, DXGI_OUTPUT_DESC,
    IDXGIAdapter1, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetSystemMetrics, GetWindowDisplayAffinity, IsWindow, IsWindowVisible, SM_CMONITORS, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WINDOW_DISPLAY_AFFINITY};
use windows::core::Interface;

use super::FrameBuffer;

/// Last logged AcquireNextFrame failure code (0 = none), so a failing loop logs once.
static LAST_ERROR: AtomicI32 = AtomicI32::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);
/// « Visible dans les captures »: the dock glass refracts one snapshot instead of the live desktop.
static SNAPSHOT: AtomicBool = AtomicBool::new(false);
/// The snapshot for the current rect is taken: the dock is capturable again and nothing is duplicated.
static SNAP_DONE: AtomicBool = AtomicBool::new(false);
/// Screen region the snapshot was read from (a full-width band, so a wider pill still fits): a new rect inside it
/// re-points the same still instead of taking a new one, so the glass keeps the background of the moment it was turned on.
static SNAP_READ: Lazy<Mutex<Option<RECT>>> = Lazy::new(|| Mutex::new(None));
/// When the dock's exclusion last went on (DWM applies it on a later composition).
static EXCLUDED_AT: Lazy<Mutex<Instant>> = Lazy::new(|| Mutex::new(Instant::now()));
/// Wait this long after excluding a dock before capturing behind it, so it is not in the picture.
const EXCLUDE_SETTLE: Duration = Duration::from_millis(150);
/// Dock hidden behind a fullscreen app: nothing to composite, so nothing to capture.
static PAUSED: AtomicBool = AtomicBool::new(false);
/// « Show the bar in screenshots »: on (a new number each time it is turned on or off), and until when a screenshot is
/// being taken. Meanwhile every window of Lucent's is capturable and its glass keeps its last live picture.
static SHOTS: AtomicU64 = AtomicU64::new(0);
static SHOT_UNTIL: Lazy<Mutex<Option<Instant>>> = Lazy::new(|| Mutex::new(None));
/// After a screenshot key: time for the Snipping Tool to come up, which then holds it itself.
const SHOT_KEY: Duration = Duration::from_secs(4);
/// After the Snipping Tool left the front.
const SHOT_TOOL: Duration = Duration::from_millis(1500);
static FORCE_FULL: AtomicBool = AtomicBool::new(true);
static SEQ: AtomicU64 = AtomicU64::new(0);
static CAPTURE_RECT: Lazy<Mutex<Option<RECT>>> = Lazy::new(|| Mutex::new(None));
static LATEST: Lazy<Mutex<FrameBuffer>> = Lazy::new(|| Mutex::new(FrameBuffer::empty()));
static STATUS: Lazy<Mutex<String>> = Lazy::new(|| Mutex::new("idle".into()));
/// Parks the capture thread while there is nothing to do.
static WAKE: Lazy<(Mutex<()>, Condvar)> = Lazy::new(|| (Mutex::new(()), Condvar::new()));

/// Dock window the capture exclusion is applied to (0 = unknown).
static DOCK_HWND: AtomicIsize = AtomicIsize::new(0);

/// Where frame announcements go (set once by `start`).
static SINK: once_cell::sync::OnceCell<Sink> = once_cell::sync::OnceCell::new();

fn notify(target: &str, seq: u64) {
    if let Some(sink) = SINK.get() {
        sink.emit_to(target, "glass:frame", seq.into());
    }
}

const MAX_FPS: u64 = 60;
/// « Mode économie » or Windows battery saver: the dock's glass refreshes at most this often.
const ECO_MAX_FPS: u64 = 15;

// DXGI blocks on a still desktop. Check for the first change promptly, but bound duplicate readbacks
// (DWM may report the dock itself as dirty) and keep continuous animation at 60 uploads per second.
fn capture_interval(eco: bool, published: bool) -> Duration {
    let fps = if eco { ECO_MAX_FPS } else if published { MAX_FPS } else { 240 };
    Duration::from_secs_f64(1.0 / fps as f64)
}

/// Extra desktop captured around the pill (physical px, clamped to the monitor) so the blur can
/// pull in colour from outside the pill instead of smearing its own edge pixels.
const BLUR_MARGIN: i32 = 64;
/// Safety net for the parked thread; every state change also notifies it explicitly.
const PARK_TIMEOUT: Duration = Duration::from_secs(5);
/// How long AcquireNextFrame blocks (in the kernel) waiting for the desktop to change.
const ACQUIRE_TIMEOUT_MS: u32 = 250;
/// Same with several monitors: that wait cannot be interrupted, and a dock that just went to another monitor would
/// wait for it to end before its new background is read.
const ACQUIRE_TIMEOUT_MOVES_MS: u32 = 25;

/// Run `f` on the latest frame, if there is one.
pub fn with_latest<T>(f: impl FnOnce(&FrameBuffer) -> T) -> Option<T> {
    let frame = LATEST.lock();
    (frame.seq != 0).then(|| f(&frame))
}

pub fn status() -> String {
    STATUS.lock().clone()
}

fn set_status(s: &str) {
    let mut status = STATUS.lock();
    if *status != s {
        *status = s.to_string();
    }
}

fn wake() {
    let _guard = WAKE.0.lock();
    WAKE.1.notify_all();
}

fn dock_target() -> Option<RECT> {
    let frozen = SNAPSHOT.load(Ordering::SeqCst) && SNAP_DONE.load(Ordering::SeqCst);
    if shot_active() || !ENABLED.load(Ordering::SeqCst) || PAUSED.load(Ordering::SeqCst) || frozen {
        return None;
    }
    *CAPTURE_RECT.lock()
}

/// Screen-space physical rect behind the dock pill.
pub fn set_rect(rect: RECT) {
    let mut current = CAPTURE_RECT.lock();
    if *current != Some(rect) {
        *current = Some(rect);
        FORCE_FULL.store(true, Ordering::SeqCst);
        drop(current);
        if SNAPSHOT.load(Ordering::SeqCst) && SNAP_DONE.load(Ordering::SeqCst) {
            if let Some(seq) = SNAP_READ.lock().and_then(|read| republish(&LATEST, &read, &rect)) {
                notify("dock", seq);
                return;
            }
        }
        rearm_snapshot();
        wake();
    }
}

/// Pause while the dock is hidden (fullscreen app, auto-hide): the duplication is released and the
/// dock is capturable again; resume re-excludes it and takes a fresh full frame once that settled.
pub fn set_paused(paused: bool) {
    if PAUSED.swap(paused, Ordering::SeqCst) != paused {
        FORCE_FULL.store(true, Ordering::SeqCst);
        // Snapshot mode takes a new still on every reveal: what is behind the dock changed while it was away (an app
        // window, then the desktop), and the old still showed that window over the desktop.
        if !paused {
            rearm_snapshot();
        }
        apply_affinity();
        wake();
    }
}

/// The dock's affinity: excluded from capture only while its live glass is shown (enabled, not paused,
/// not a finished snapshot), WDA_NONE otherwise. Idempotent.
fn wanted_affinity(enabled: bool, paused: bool, frozen: bool) -> WINDOW_DISPLAY_AFFINITY {
    if enabled && !paused && !frozen { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }
}

/// Called when the app prepares the hidden dock or this module reapplies its exclusion.
pub fn mark_dock_excluded() {
    *EXCLUDED_AT.lock() = Instant::now();
}

fn apply_affinity() {
    let raw = DOCK_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    let shot = shot_active();
    let frozen = shot || (SNAPSHOT.load(Ordering::SeqCst) && SNAP_DONE.load(Ordering::SeqCst));
    let wanted = wanted_affinity(ENABLED.load(Ordering::SeqCst), PAUSED.load(Ordering::SeqCst), frozen);
    if set_affinity(raw, wanted) && wanted == WDA_EXCLUDEFROMCAPTURE {
        mark_dock_excluded();
    }
}

/// Called from the 500 ms watcher: re-assert the wanted affinity if a style change dropped it.
/// (Extra docks re-assert their own on every pass of their capture thread.)
pub fn verify_affinity() {
    apply_affinity();
}

fn shot_active() -> bool {
    SHOT_UNTIL.lock().is_some()
}

/// « Show the bar in screenshots » on / off. On: a thread watches for the Snipping Tool and ends each hold.
pub fn set_screenshots(on: bool) {
    static ON: AtomicBool = AtomicBool::new(false);
    let on = on && live_supported();
    if ON.swap(on, Ordering::SeqCst) == on {
        return;
    }
    let turn = SHOTS.fetch_add(1, Ordering::SeqCst) + 1;
    if on {
        let _ = std::thread::Builder::new().name("lucent-screenshots".into()).spawn(move || watch_screenshots(turn));
    } else {
        end_shot();
    }
}

/// A screenshot key went down.
pub fn screenshot_key() {
    hold_shot(SHOT_KEY);
}

/// Lucent's windows show in captures for `time` from now, their glass on the last picture: live, it would show the bar
/// itself. With « Visible dans les captures » they already do.
fn hold_shot(time: Duration) {
    if SNAPSHOT.load(Ordering::SeqCst) {
        return;
    }
    let until = Instant::now() + time;
    let held = {
        let mut shot = SHOT_UNTIL.lock();
        let held = shot.is_some();
        *shot = Some(shot.map_or(until, |u| u.max(until)));
        held
    };
    if held {
        return;
    }
    apply_affinity();
    for slot in EXTRAS.lock().values() {
        set_affinity(slot.hwnd, WDA_NONE);
    }
    wake();
}

/// Excluded again, and live glass from a fresh picture (the extra docks and the cards do it in their own loop).
fn end_shot() {
    if SHOT_UNTIL.lock().take().is_none() {
        return;
    }
    FORCE_FULL.store(true, Ordering::SeqCst);
    apply_affinity();
    wake();
}

fn watch_screenshots(turn: u64) {
    use crate::win32::apps_enum::{process_image_path, window_pid};
    let (mut front, mut tool) = (0isize, false);
    while SHOTS.load(Ordering::SeqCst) == turn {
        let window = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        if window.0 as isize != front {
            front = window.0 as isize;
            tool = is_snipping_tool(&process_image_path(window_pid(window)).unwrap_or_default());
        }
        if tool {
            hold_shot(SHOT_TOOL);
        }
        let over = SHOT_UNTIL.lock().is_some_and(|until| Instant::now() >= until);
        if over {
            end_shot();
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// The Snipping Tool, or the older Windows 10 one behind Win+Shift+S.
fn is_snipping_tool(exe: &str) -> bool {
    let exe = exe.to_ascii_lowercase();
    ["\\snippingtool.exe", "\\screenclippinghost.exe"].iter().any(|name| exe.ends_with(name))
}

/// Set `wanted` on `raw` if it differs; true when it changed.
fn set_affinity(raw: isize, wanted: WINDOW_DISPLAY_AFFINITY) -> bool {
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    unsafe {
        let mut current = 0u32;
        if GetWindowDisplayAffinity(hwnd, &mut current).is_ok() && current == wanted.0 {
            return false;
        }
        SetWindowDisplayAffinity(hwnd, wanted).is_ok()
    }
}

/// Delay before retrying a duplication that failed `failures` times in a row: 250 ms doubling up to 5 s.
/// DXGI_ERROR_ACCESS_LOST repeats for as long as a secure desktop / exclusive fullscreen app holds the
/// output; re-creating the device and duplication every 250 ms then fought other capture software.
fn backoff(failures: u32) -> Duration {
    Duration::from_millis((250u64 << failures.saturating_sub(1).min(5)).min(5_000))
}

// ------------------------------------------------------------------ extra docks (other monitors)

/// « Verre liquide sur tous les écrans ».
static EXTRA_ENABLED: AtomicBool = AtomicBool::new(false);
/// One live capture per extra dock, by window label.
static EXTRAS: Lazy<Mutex<HashMap<String, Arc<ExtraSlot>>>> = Lazy::new(|| Mutex::new(HashMap::new()));

struct ExtraSlot {
    hwnd: isize,
    rect: Mutex<RECT>,
    frame: Mutex<FrameBuffer>,
    force: AtomicBool,
}

pub fn set_extra_enabled(enabled: bool) {
    let enabled = enabled && live_supported();
    if EXTRA_ENABLED.swap(enabled, Ordering::SeqCst) == enabled || enabled {
        return;
    }
    // Off: each thread sees its slot gone and ends; the docks show in captures again.
    let slots: Vec<Arc<ExtraSlot>> = EXTRAS.lock().drain().map(|(_, s)| s).collect();
    for slot in slots {
        set_affinity(slot.hwnd, WDA_NONE);
    }
}

/// An extra dock reported its pill (screen px): start its capture, or move it.
pub fn set_extra_rect(label: &str, hwnd: isize, rect: RECT) {
    if !EXTRA_ENABLED.load(Ordering::SeqCst) {
        return;
    }
    set_overlay_rect(label, hwnd, rect);
}

/// A floating card with live glass (the mini player): its own capture behind `rect`, whatever « tous les écrans » says.
/// Like every live glass it needs a liquid-glass theme and « Visible dans les captures » off.
pub fn set_overlay_rect(label: &str, hwnd: isize, rect: RECT) {
    if !live_supported() {
        return;
    }
    let mut map = EXTRAS.lock();
    if let Some(slot) = map.get(label).filter(|s| s.hwnd == hwnd) {
        let mut current = slot.rect.lock();
        if *current != rect {
            *current = rect;
            slot.force.store(true, Ordering::SeqCst);
        }
        return;
    }
    // New dock, or its window was rebuilt (monitor change): a fresh slot; the old thread sees it replaced.
    let slot = Arc::new(ExtraSlot { hwnd, rect: Mutex::new(rect), frame: Mutex::new(FrameBuffer::empty()), force: AtomicBool::new(true) });
    map.insert(label.to_string(), slot.clone());
    drop(map);
    let label = label.to_string();
    let _ = std::thread::Builder::new().name(format!("lucent-dxgi-{label}")).spawn(move || extra_loop(label, slot));
}

/// A floating card closed or left live glass: end its capture (its thread sees the slot gone).
pub fn clear_overlay(label: &str) {
    if let Some(slot) = EXTRAS.lock().remove(label) {
        set_affinity(slot.hwnd, WDA_NONE);
    }
}

/// Run `f` on an extra dock's latest frame, if there is one.
pub fn with_extra<T>(label: &str, f: impl FnOnce(&FrameBuffer) -> T) -> Option<T> {
    let slot = EXTRAS.lock().get(label).cloned()?;
    let frame = slot.frame.lock();
    (frame.seq != 0).then(|| f(&frame))
}

fn extra_loop(label: String, slot: Arc<ExtraSlot>) {
    let hwnd = HWND(slot.hwnd as *mut core::ffi::c_void);
    let mut capture: Option<Capture> = None;
    let mut failures = 0u32;
    // Floating cards (island, pinned widgets) keep glass in snapshot mode: one still per placement, then capturable
    // (like Settings). Extra docks stay on their theme surface there.
    let overlay = !label.starts_with("dock");
    let mut snapped = false;
    loop {
        let current = EXTRAS.lock().get(&label).is_some_and(|s| Arc::ptr_eq(s, &slot));
        if !current || !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            let mut map = EXTRAS.lock();
            if map.get(&label).is_some_and(|s| Arc::ptr_eq(s, &slot)) {
                map.remove(&label);
            }
            return;
        }
        // Nothing to draw: not liquid glass, snapshot mode, or the dock hidden (fullscreen on its screen).
        let snap = SNAPSHOT.load(Ordering::SeqCst);
        if !snap || slot.force.load(Ordering::SeqCst) {
            snapped = false;
        }
        if snap && overlay && snapped {
            // Still taken: shows in captures, nothing duplicated until the card moves.
            capture = None;
            set_affinity(slot.hwnd, WDA_NONE);
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        let glass = ENABLED.load(Ordering::SeqCst) && (!snap || overlay);
        let active = glass && unsafe { IsWindowVisible(hwnd) }.as_bool();
        // A screenshot is being taken: shown in it, on the last picture.
        if active && !snap && shot_active() {
            capture = None;
            set_affinity(slot.hwnd, WDA_NONE);
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        // Excluded only while its live glass is on screen (see the module notes on NVIDIA capture).
        if set_affinity(slot.hwnd, if active { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) && active {
            // DWM applies the exclusion on a later composition: a capture now would still contain the dock.
            capture = None;
            std::thread::sleep(EXCLUDE_SETTLE);
            continue;
        }
        if !active {
            capture = None;
            slot.force.store(true, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        let rect = *slot.rect.lock();
        let (cx, cy) = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        if capture.as_ref().is_none_or(|c| !contains_point(&c.desktop, cx, cy)) {
            match Capture::create(&rect) {
                Ok(c) => {
                    capture = Some(c);
                    slot.force.store(true, Ordering::SeqCst);
                }
                Err(err) if err == NO_OUTPUT => {
                    capture = None;
                    std::thread::sleep(OFF_SCREEN_RETRY);
                    continue;
                }
                Err(_) => {
                    capture = None;
                    failures += 1;
                    std::thread::sleep(backoff(failures).max(Duration::from_millis(1000)));
                    continue;
                }
            }
        }
        let Some(cap) = capture.as_mut() else { continue };
        let Some((local, pill)) = cap.local_rect(&inflate(&rect, BLUR_MARGIN)).zip(cap.local_rect(&rect)) else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let mut published = false;
        let started = Instant::now();
        let force = slot.force.load(Ordering::SeqCst);
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        let reusable = !snap && cap.dock_read.is_some_and(|read| contains_rect(&read, &pill));
        match unsafe { cap.duplication.AcquireNextFrame(acquire_timeout(force, reusable), &mut info, &mut resource) } {
            Ok(()) => failures = 0,
            Err(err) if err.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                if force {
                    // Static desktop: the frame held is still current, republished if the pill fits in it (see
                    // `republish`). Otherwise a new duplication, whose first frame is the whole image.
                    match cap.dock_read.and_then(|read| republish(&slot.frame, &read, &pill)) {
                        Some(seq) => {
                            slot.force.store(false, Ordering::SeqCst);
                            notify(&label, seq);
                        }
                        None => capture = None,
                    }
                }
                continue;
            }
            Err(_) => {
                capture = None;
                failures += 1;
                std::thread::sleep(backoff(failures));
                continue;
            }
        }
        // A screenshot is being taken: the bar itself may be in this frame (released below all the same).
        if let Some(texture) = resource.as_ref().filter(|_| !shot_active()).and_then(|r| r.cast::<ID3D11Texture2D>().ok()) {
            let watch = cap.dock_read.map_or(local, |read| union(&read, &local));
            if force || cap.dock_changed(&info, &watch) {
                if let Ok(seq) = cap.read_region(&texture, &local, inner_rect(&local, &pill), &slot.frame) {
                    cap.dock_read = Some(local);
                    cap.read_at = Instant::now();
                    if force {
                        slot.force.store(false, Ordering::SeqCst);
                        snapped = snap && overlay;
                    }
                    if let Some(seq) = seq {
                        published = true;
                        notify(&label, seq);
                    }
                }
            }
        }
        drop(resource);
        unsafe {
            let _ = cap.duplication.ReleaseFrame();
        }
        // Extra docks follow the desktop at 60 fps like the main one (frames identical to the last are still dropped,
        // so a still wallpaper costs nothing); eco mode keeps them at 15 (an animated wallpaper re-reads, sends and
        // re-blurs a frame every tick: ~40 % of one core at 30 fps in a debug build).
        let budget = capture_interval(crate::win32::os::eco(), published);
        if let Some(rest) = budget.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// Snapshot mode: exclude the dock again and take a fresh snapshot (new rect, resume, mode switch).
fn rearm_snapshot() {
    if SNAPSHOT.load(Ordering::SeqCst) && SNAP_DONE.swap(false, Ordering::SeqCst) {
        FORCE_FULL.store(true, Ordering::SeqCst);
        apply_affinity();
    }
}

/// Snapshot mode: the Windows taskbar was just hidden, the still may have it behind the bar. Taken again once it is gone.
pub fn retake_snapshot_soon() {
    static PENDING: AtomicBool = AtomicBool::new(false);
    if !SNAPSHOT.load(Ordering::SeqCst) || PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new().name("lucent-resnap".into()).spawn(|| {
        std::thread::sleep(Duration::from_millis(700));
        PENDING.store(false, Ordering::SeqCst);
        rearm_snapshot();
        wake();
    });
    if spawned.is_err() {
        PENDING.store(false, Ordering::SeqCst);
    }
}

/// « Visible dans les captures » on / off.
pub fn set_snapshot(enabled: bool) {
    if SNAPSHOT.swap(enabled, Ordering::SeqCst) == enabled {
        return;
    }
    SNAP_DONE.store(false, Ordering::SeqCst);
    *SNAP_READ.lock() = None;
    FORCE_FULL.store(true, Ordering::SeqCst);
    apply_affinity();
    wake();
}

fn inflate(rect: &RECT, by: i32) -> RECT {
    RECT { left: rect.left - by, top: rect.top - by, right: rect.right + by, bottom: rect.bottom + by }
}

/// Bounding box of two rects.
fn union(a: &RECT, b: &RECT) -> RECT {
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

/// A forced refresh on a static desktop (the pill resized or moved a few px, nothing presented since): when the new
/// pill lies inside `read`, the region the frame already holds, point `inner` at it and publish that frame again.
/// Re-creating the D3D device and duplication instead re-captured everything for each small move and flickered on
/// multi-monitor setups. `None`: the pill reaches past it, or there is no frame.
fn republish(frame: &Mutex<FrameBuffer>, read: &RECT, pill: &RECT) -> Option<u64> {
    if !contains_rect(read, pill) {
        return None;
    }
    let mut frame = frame.lock();
    let (w, h) = ((read.right - read.left) as u32, (read.bottom - read.top) as u32);
    if frame.seq == 0 || frame.width != w || frame.height != h {
        return None;
    }
    frame.inner = inner_rect(read, pill);
    frame.seq = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    Some(frame.seq)
}

/// Where the pill sits inside the captured (padded, monitor-clamped) region: `[x, y, w, h]`.
fn inner_rect(captured: &RECT, pill: &RECT) -> [u32; 4] {
    let x = (pill.left - captured.left).max(0);
    let y = (pill.top - captured.top).max(0);
    let w = (pill.right.min(captured.right) - pill.left.max(captured.left)).max(1);
    let h = (pill.bottom.min(captured.bottom) - pill.top.max(captured.top)).max(1);
    [x as u32, y as u32, w as u32, h as u32]
}

/// The live backdrop needs WDA_EXCLUDEFROMCAPTURE (Windows 10 2004+).
pub fn live_supported() -> bool {
    crate::win32::os::version().capture_exclusion()
}

/// Toggle capture and the dock's capture exclusion together. `dock_hwnd`: the dock window, when known.
pub fn set_enabled(dock_hwnd: Option<isize>, enabled: bool) {
    let enabled = enabled && live_supported();
    let was = ENABLED.swap(enabled, Ordering::SeqCst);
    // Bars made again (after sleep, a monitor or « dock on every screen » change) with the glass still on: the new
    // window must be the one excluded from capture, or the glass captured the dock itself and froze.
    let new_hwnd = dock_hwnd.is_some_and(|raw| DOCK_HWND.swap(raw, Ordering::SeqCst) != raw);
    if was == enabled {
        if new_hwnd && enabled {
            SNAP_DONE.store(false, Ordering::SeqCst);
            FORCE_FULL.store(true, Ordering::SeqCst);
            apply_affinity();
            wake();
        }
        return;
    }
    // Snapshot mode: the still frame is dropped when liquid glass is left (below), so coming back must take a new
    // one. A leftover SNAP_DONE kept the dock "frozen" on an empty frame: no glass, no bulge, CSS fallback.
    SNAP_DONE.store(false, Ordering::SeqCst);
    *SNAP_READ.lock() = None;
    FORCE_FULL.store(true, Ordering::SeqCst);
    apply_affinity();
    if !enabled {
        // Leaving liquid glass: drop the frame and give its memory back.
        let mut frame = LATEST.lock();
        frame.seq = 0;
        frame.bgra = Vec::new();
    }
    wake();
}

struct Capture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    desktop: RECT,
    staging: Option<(ID3D11Texture2D, u32, u32)>,
    metadata: Vec<u8>,
    /// Output-local region the dock frame was last read from (`None` once it may be stale): see `republish`.
    dock_read: Option<RECT>,
    /// When the dock region was last read: `STALE_READ` later a presented frame re-reads it whatever its dirty rects
    /// say (Wallpaper Engine's transitions left the glass on the previous wallpaper).
    read_at: Instant,
    foreground: HWND,
}

/// See `Capture::read_at`. Frames identical to the published one are still dropped, so a still desktop costs nothing.
const STALE_READ: Duration = Duration::from_millis(100);

fn contains_rect(read: &RECT, pill: &RECT) -> bool {
    pill.left >= read.left && pill.top >= read.top && pill.right <= read.right && pill.bottom <= read.bottom
}

/// Give a new duplication time for its first frame. A static desktop with reusable pixels needs only a short check.
fn acquire_timeout(forced: bool, reusable: bool) -> u32 {
    if !forced {
        ACQUIRE_TIMEOUT_MS
    } else if reusable {
        8
    } else {
        100
    }
}

fn contains_point(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn intersects(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// PCI vendor / device id of the GPU that scans out the monitor under `rect`: a renderer on any other adapter
/// (the APU's iGPU next to a discrete card) pays a cross-adapter copy on every present.
pub fn adapter_ids_for(rect: &RECT) -> Option<(u32, u32)> {
    let (adapter, _, _) = find_output(rect)?;
    let desc = unsafe { adapter.GetDesc1() }.ok()?;
    Some((desc.VendorId, desc.DeviceId))
}

/// The dock's rect is on no screen: slid off the edge by auto-hide. Not a failure: retried shortly, with no backoff.
/// Counted as one, the backoff reached 5 s over a few hides and a dock revealed over a window kept its old picture
/// (flat, not glass) for seconds; on the desktop, where it never hides, it stayed glass.
const NO_OUTPUT: &str = "no DXGI output under the dock";
const OFF_SCREEN_RETRY: Duration = Duration::from_millis(100);

fn find_output(target: &RECT) -> Option<(IDXGIAdapter1, IDXGIOutput1, DXGI_OUTPUT_DESC)> {
    let cx = (target.left + target.right) / 2;
    let cy = (target.top + target.bottom) / 2;
    // The output under the dock's centre, else the one it overlaps most (a centre just off every output, as with a
    // reserved band or a rect taken mid-move, logged « no DXGI output under the dock » forever).
    let mut best: Option<(i64, IDXGIAdapter1, windows::Win32::Graphics::Dxgi::IDXGIOutput, DXGI_OUTPUT_DESC)> = None;
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                if let Ok(desc) = output.GetDesc() {
                    if desc.AttachedToDesktop.as_bool() {
                        if contains_point(&desc.DesktopCoordinates, cx, cy) {
                            let output1: IDXGIOutput1 = output.cast().ok()?;
                            return Some((adapter, output1, desc));
                        }
                        let area = overlap(&desc.DesktopCoordinates, target);
                        if area > 0 && best.as_ref().is_none_or(|b| area > b.0) {
                            best = Some((area, adapter.clone(), output.clone(), desc));
                        }
                    }
                }
                o += 1;
            }
            a += 1;
        }
    }
    let (_, adapter, output, desc) = best?;
    Some((adapter, output.cast().ok()?, desc))
}

/// Area two rects share (0 when apart).
fn overlap(a: &RECT, b: &RECT) -> i64 {
    let w = (a.right.min(b.right) - a.left.max(b.left)).max(0) as i64;
    let h = (a.bottom.min(b.bottom) - a.top.max(b.top)).max(0) as i64;
    w * h
}

impl Capture {
    fn create(target: &RECT) -> Result<Capture, String> {
        let (adapter, output, desc) = find_output(target).ok_or(NO_OUTPUT)?;
        if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED {
            return Err("rotated displays are not supported by liquid glass".into());
        }
        unsafe {
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(|e| format!("D3D11CreateDevice: {e}"))?;
            let device = device.ok_or("no D3D11 device")?;
            let context = context.ok_or("no D3D11 context")?;
            let duplication = output.DuplicateOutput(&device).map_err(|e| format!("DuplicateOutput: {e}"))?;
            Ok(Capture { device, context, duplication, desktop: desc.DesktopCoordinates, staging: None, metadata: Vec::new(), dock_read: None, read_at: Instant::now(), foreground: HWND::default() })
        }
    }

    /// Dock rect clamped to this output, in output-relative coordinates.
    fn local_rect(&self, screen: &RECT) -> Option<RECT> {
        let left = screen.left.max(self.desktop.left) - self.desktop.left;
        let top = screen.top.max(self.desktop.top) - self.desktop.top;
        let right = screen.right.min(self.desktop.right) - self.desktop.left;
        let bottom = screen.bottom.min(self.desktop.bottom) - self.desktop.top;
        if right - left < 4 || bottom - top < 4 { None } else { Some(RECT { left, top, right, bottom }) }
    }

    /// On a window switch or a present without damage information, inspect the pixels immediately.
    fn dock_changed(&mut self, info: &DXGI_OUTDUPL_FRAME_INFO, watch: &RECT) -> bool {
        if info.AccumulatedFrames == 0 || info.LastPresentTime == 0 {
            return false;
        }
        let foreground = unsafe { GetForegroundWindow() };
        std::mem::replace(&mut self.foreground, foreground) != foreground || info.TotalMetadataBufferSize == 0 || self.read_at.elapsed() >= STALE_READ || self.region_changed(info, watch)
    }

    /// True if any dirty or move rect of the current frame touches `local`.
    fn region_changed(&mut self, info: &DXGI_OUTDUPL_FRAME_INFO, local: &RECT) -> bool {
        let size = info.TotalMetadataBufferSize as usize;
        if size == 0 {
            return false;
        }
        if self.metadata.len() < size {
            self.metadata.resize(size, 0);
        }
        unsafe {
            let mut required = 0u32;
            if self
                .duplication
                .GetFrameMoveRects(size as u32, self.metadata.as_mut_ptr() as *mut DXGI_OUTDUPL_MOVE_RECT, &mut required)
                .is_ok()
            {
                let count = required as usize / std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>();
                let moves = std::slice::from_raw_parts(self.metadata.as_ptr() as *const DXGI_OUTDUPL_MOVE_RECT, count);
                if moves.iter().any(|m| intersects(&m.DestinationRect, local)) {
                    return true;
                }
            }
            let mut required = 0u32;
            if self
                .duplication
                .GetFrameDirtyRects(size as u32, self.metadata.as_mut_ptr() as *mut RECT, &mut required)
                .is_ok()
            {
                let count = required as usize / std::mem::size_of::<RECT>();
                let dirty = std::slice::from_raw_parts(self.metadata.as_ptr() as *const RECT, count);
                return dirty.iter().any(|d| intersects(d, local));
            }
        }
        // Metadata unreadable: be safe and refresh.
        true
    }

    fn staging_for(&mut self, w: u32, h: u32) -> Result<ID3D11Texture2D, String> {
        if let Some((tex, sw, sh)) = &self.staging {
            if *sw == w && *sh == h {
                return Ok(tex.clone());
            }
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut tex: Option<ID3D11Texture2D> = None;
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut tex)) }.map_err(|e| format!("CreateTexture2D: {e}"))?;
        let tex = tex.ok_or("no staging texture")?;
        self.staging = Some((tex.clone(), w, h));
        Ok(tex)
    }

    /// Copy the dock region into the shared, reused frame buffer. Returns the new sequence number,
    /// or `None` when the pixels are identical to the frame already published.
    ///
    /// The identity check is what keeps the capture idle: the dock repainting its own glass makes
    /// DWM report the dock rect as dirty even though the dock is excluded from the captured image,
    /// so without it every published frame would trigger a repaint, which triggers a "changed"
    /// frame, and so on at `MAX_FPS` forever.
    fn read_region(&mut self, frame_tex: &ID3D11Texture2D, local: &RECT, inner: [u32; 4], target: &Mutex<FrameBuffer>) -> Result<Option<u64>, String> {
        let w = (local.right - local.left) as u32;
        let h = (local.bottom - local.top) as u32;
        let staging = self.staging_for(w, h)?;
        let region = D3D11_BOX {
            left: local.left as u32,
            top: local.top as u32,
            front: 0,
            right: local.right as u32,
            bottom: local.bottom as u32,
            back: 1,
        };
        unsafe {
            self.context.CopySubresourceRegion(&staging, 0, 0, 0, 0, frame_tex, 0, Some(&region));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).map_err(|e| format!("Map: {e}"))?;
            let row_bytes = w as usize * 4;
            let mut frame = target.lock();
            let src = mapped.pData as *const u8;
            let row = |y: usize| std::slice::from_raw_parts(src.add(y * mapped.RowPitch as usize), row_bytes);
            let origin = [self.desktop.left + local.left, self.desktop.top + local.top];
            let same_size = frame.seq != 0 && frame.origin == origin && frame.inner == inner && frame.width == w && frame.height == h && frame.bgra.len() == row_bytes * h as usize;
            if same_size && frame.bgra.chunks_exact(row_bytes).enumerate().all(|(y, old)| old == row(y)) {
                self.context.Unmap(&staging, 0);
                return Ok(None);
            }
            // No-op (no allocation) unless the dock rect changed size.
            frame.bgra.resize(row_bytes * h as usize, 0);
            for (y, out) in frame.bgra.chunks_exact_mut(row_bytes).enumerate() {
                out.copy_from_slice(row(y));
            }
            self.context.Unmap(&staging, 0);
            frame.width = w;
            frame.height = h;
            frame.inner = inner;
            frame.origin = origin;
            frame.seq = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(Some(frame.seq))
        }
    }
}

pub fn start(sink: Sink) {
    let _ = SINK.set(sink);
    std::thread::Builder::new()
        .name("lucent-dxgi".into())
        .spawn(move || {
            let mut capture: Option<Capture> = None;
            let mut failures = 0u32;
            loop {
                let Some(anchor) = dock_target() else {
                    // Fully paused: release the duplication + device and park until woken.
                    capture = None;
                    set_status(&if PAUSED.load(Ordering::SeqCst) && ENABLED.load(Ordering::SeqCst) { "paused (dock hidden)".to_string() } else { format!("idle (glass {}, rect {})", if ENABLED.load(Ordering::SeqCst) { "on" } else { "off" }, if CAPTURE_RECT.lock().is_some() { "set" } else { "none" }) });
                    let mut guard = WAKE.0.lock();
                    if dock_target().is_none() {
                        WAKE.1.wait_for(&mut guard, PARK_TIMEOUT);
                    }
                    continue;
                };

                let stale = capture.as_ref().is_some_and(|c| {
                    let cx = (anchor.left + anchor.right) / 2;
                    let cy = (anchor.top + anchor.bottom) / 2;
                    !contains_point(&c.desktop, cx, cy)
                });
                if capture.is_none() || stale {
                    match Capture::create(&anchor) {
                        Ok(c) => {
                            capture = Some(c);
                            FORCE_FULL.store(true, Ordering::SeqCst);
                            set_status("running");
                        }
                        Err(err) if err == NO_OUTPUT => {
                            capture = None;
                            std::thread::sleep(OFF_SCREEN_RETRY);
                            continue;
                        }
                        Err(err) => {
                            set_status(&format!("error: {err}"));
                            capture = None;
                            failures += 1;
                            std::thread::sleep(backoff(failures).max(Duration::from_millis(1000)));
                            continue;
                        }
                    }
                }
                let Some(cap) = capture.as_mut() else { continue };
                // Dock: a margin around the pill; `inner` tells the shader where the pill is.
                // Snapshot mode reads the whole screen width once: later pill sizes re-point that still (`set_rect`).
                let snap = SNAPSHOT.load(Ordering::SeqCst);
                let mut wide = inflate(&anchor, BLUR_MARGIN);
                if snap {
                    (wide.left, wide.right) = (cap.desktop.left, cap.desktop.right);
                }
                let (Some(local), Some(pill)) = (cap.local_rect(&wide), cap.local_rect(&anchor)) else {
                    cap.dock_read = None;
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                };

                let mut published = false;
                let started = Instant::now();
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut resource: Option<IDXGIResource> = None;
                // A forced refresh (new rect, resume) cannot wait for the desktop to change: a static
                // desktop never presents again, so the duplication is re-created below; its first
                // AcquireNextFrame always returns the complete current image.
                let dock_force = FORCE_FULL.load(Ordering::SeqCst);
                // Give DWM time to apply a fresh exclusion (start, resume, snapshot) before taking the picture.
                // A dock still hidden (it is shown on its first picture) cannot be in that picture: no wait.
                let dock_shown = || unsafe { IsWindowVisible(HWND(DOCK_HWND.load(Ordering::SeqCst) as *mut core::ffi::c_void)) }.as_bool();
                if dock_force && EXCLUDED_AT.lock().elapsed() < EXCLUDE_SETTLE && dock_shown() {
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
                let reusable = !snap && cap.dock_read.is_some_and(|read| contains_rect(&read, &pill));
                let several = unsafe { GetSystemMetrics(SM_CMONITORS) } > 1;
                let timeout = if !dock_force && several { ACQUIRE_TIMEOUT_MOVES_MS } else { acquire_timeout(dock_force, reusable) };
                match unsafe { cap.duplication.AcquireNextFrame(timeout, &mut info, &mut resource) } {
                    Ok(()) => failures = 0,
                    Err(err) if err.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                        // Static desktop: the frame held is still current, republished if the new pill fits in it.
                        // (Snapshot mode needs its real capture: the exclusion flips around it.)
                        if dock_force && !SNAPSHOT.load(Ordering::SeqCst) {
                            if let Some(seq) = cap.dock_read.and_then(|read| republish(&LATEST, &read, &pill)) {
                                FORCE_FULL.store(false, Ordering::SeqCst);
                                notify("dock", seq);
                                continue;
                            }
                        }
                        if dock_force {
                            capture = None;
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        continue;
                    }
                    Err(err) => {
                        // DXGI_ERROR_ACCESS_LOST (mode change, secure desktop, UAC) or similar.
                        // Logged once per distinct code: a GPU reset or device removal leaves a trace in exit.log.
                        let code = err.code().0;
                        if LAST_ERROR.swap(code, Ordering::Relaxed) != code {
                            crate::win32::exit_log(&format!("dxgi: AcquireNextFrame failed 0x{:08X}", code as u32));
                        }
                        // Released at once (another app may want the output); retried after a growing pause.
                        capture = None;
                        failures += 1;
                        let wait = backoff(failures);
                        set_status(&format!("lost (0x{:08X}), retry in {} ms", code as u32, wait.as_millis()));
                        std::thread::sleep(wait);
                        continue;
                    }
                }

                // A screenshot is being taken: the bar itself may be in this frame (released below all the same).
                let texture = resource.as_ref().filter(|_| !shot_active()).and_then(|r| r.cast::<ID3D11Texture2D>().ok());
                if let Some(texture) = texture.as_ref() {
                    // After a republish the frame still holds the older region: a change in either refreshes it.
                    let watch = cap.dock_read.map_or(local, |read| union(&read, &local));
                    if dock_force || cap.dock_changed(&info, &watch) {
                        match cap.read_region(texture, &local, inner_rect(&local, &pill), &LATEST) {
                            Ok(seq) => {
                                cap.dock_read = Some(local);
                                cap.read_at = Instant::now();
                                if dock_force {
                                    FORCE_FULL.store(false, Ordering::SeqCst);
                                }
                                if let Some(seq) = seq {
                                    published = true;
                                    notify("dock", seq);
                                }
                                // Snapshot taken: the dock shows in captures again, the duplication parks.
                                if dock_force && SNAPSHOT.load(Ordering::SeqCst) {
                                    let d = cap.desktop;
                                    *SNAP_READ.lock() = Some(RECT { left: local.left + d.left, top: local.top + d.top, right: local.right + d.left, bottom: local.bottom + d.top });
                                    SNAP_DONE.store(true, Ordering::SeqCst);
                                    apply_affinity();
                                }
                            }
                            Err(err) => set_status(&format!("error: {err}")),
                        }
                    }
                }
                drop(texture);
                drop(resource);
                unsafe {
                    let _ = cap.duplication.ReleaseFrame();
                }
                let frame_budget = capture_interval(crate::win32::os::eco(), published);
                let spent = started.elapsed();
                if spent < frame_budget {
                    std::thread::sleep(frame_budget - spent);
                }
            }
        })
        .expect("spawn DXGI capture thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_dock_reuses_pixels_without_shortening_the_first_capture() {
        assert_eq!(acquire_timeout(true, true), 8);
        assert_eq!(acquire_timeout(true, false), 100);
        assert_eq!(acquire_timeout(false, true), ACQUIRE_TIMEOUT_MS);
    }

    #[test]
    fn capture_budget_keeps_eco_at_fifteen_fps() {
        assert_eq!(capture_interval(false, false), Duration::from_secs_f64(1.0 / 240.0));
        assert_eq!(capture_interval(true, false), capture_interval(true, true));
        assert_eq!(capture_interval(true, true), Duration::from_secs_f64(1.0 / 15.0));
        assert_eq!(capture_interval(false, true), Duration::from_secs_f64(1.0 / 60.0));
    }

    #[test]
    fn the_dock_is_only_excluded_from_capture_while_its_live_glass_shows() {
        assert_eq!(wanted_affinity(true, false, false), WDA_EXCLUDEFROMCAPTURE);
        // Hidden behind a fullscreen game / auto-hidden: capturable, so NVIDIA ShadowPlay keeps recording.
        assert_eq!(wanted_affinity(true, true, false), WDA_NONE);
        // Snapshot taken, or another theme.
        assert_eq!(wanted_affinity(true, false, true), WDA_NONE);
        assert_eq!(wanted_affinity(false, false, false), WDA_NONE);
    }

    #[test]
    fn a_screenshot_freezes_the_glass_until_it_ends() {
        hold_shot(Duration::from_secs(60));
        assert!(shot_active() && dock_target().is_none(), "nothing is captured with the bar in the picture");
        // A shorter hold never cuts a longer one.
        hold_shot(Duration::ZERO);
        assert!(SHOT_UNTIL.lock().is_some_and(|until| until > Instant::now() + Duration::from_secs(30)));
        end_shot();
        assert!(!shot_active() && FORCE_FULL.load(Ordering::SeqCst));
        assert!(is_snipping_tool(r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch\SnippingTool\SnippingTool.exe"));
        assert!(!is_snipping_tool("") && !is_snipping_tool(r"C:\Tools\notsnippingtool.exe"));
    }

    #[test]
    fn failed_duplications_back_off_instead_of_spinning() {
        let waits: Vec<u128> = (1..=8).map(|n| backoff(n).as_millis()).collect();
        assert_eq!(waits, [250, 500, 1000, 2000, 4000, 5000, 5000, 5000]);
        assert_eq!(backoff(0).as_millis(), 250);
    }

    #[test]
    fn a_pill_inside_the_held_region_republishes_that_frame() {
        let read = RECT { left: 100, top: 900, right: 1300, bottom: 1080 };
        let old = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
        let frame = Mutex::new(FrameBuffer { seq: old, width: 1200, height: 180, inner: [64, 64, 1072, 52], origin: [100, 900], bgra: vec![0; 1200 * 180 * 4] });
        // Three px wider on the right: same pixels, the pill now ends further inside them.
        let pill = RECT { left: 164, top: 964, right: 1239, bottom: 1016 };
        let seq = republish(&frame, &read, &pill).expect("republished");
        assert!(seq > old && frame.lock().seq == seq);
        assert_eq!(frame.lock().inner, [64, 64, 1075, 52]);
        // Past the held region, or no frame at all: a real capture is needed.
        assert!(republish(&frame, &read, &RECT { right: 1301, ..pill }).is_none());
        assert!(republish(&frame, &read, &RECT { top: 899, ..pill }).is_none());
        frame.lock().seq = 0;
        assert!(republish(&frame, &read, &pill).is_none());
        assert_eq!(union(&read, &RECT { left: 50, top: 950, right: 1200, bottom: 1100 }), RECT { left: 50, top: 900, right: 1300, bottom: 1100 });
    }

    #[test]
    fn inner_rect_locates_the_pill_inside_the_padded_capture() {
        // Margin fully available on every side.
        let pill = RECT { left: 400, top: 700, right: 2157, bottom: 758 };
        assert_eq!(inner_rect(&inflate(&pill, 48), &pill), [48, 48, 1757, 58]);
        // Dock near the bottom of a 1440px monitor: the margin below is clamped to 10px.
        let pill = RECT { left: 401, top: 1372, right: 2158, bottom: 1430 };
        let captured = RECT { left: 353, top: 1324, right: 2206, bottom: 1440 };
        assert_eq!(inner_rect(&captured, &pill), [48, 48, 1757, 58]);
        assert_eq!(captured.bottom - captured.top, 116);
        // Dock flush with the top-left corner: no margin above or to the left.
        let pill = RECT { left: 0, top: 0, right: 800, bottom: 58 };
        assert_eq!(inner_rect(&RECT { left: 0, top: 0, right: 848, bottom: 106 }, &pill), [0, 0, 800, 58]);
    }

    /// Live, needs two monitors: how long after the dock moves to the other one its first picture from there comes.
    /// `cargo test -p lucent-core --release picture_after_a_screen_change -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn picture_after_a_screen_change() {
        struct Quiet;
        impl crate::events::EventSink for Quiet {
            fn emit(&self, _: &str, _: serde_json::Value) {}
            fn emit_to(&self, _: &str, _: &str, _: serde_json::Value) {}
        }
        let mut screens = Vec::new();
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
            for adapter in (0..).map_while(|a| factory.EnumAdapters1(a).ok()) {
                for output in (0..).map_while(|o| adapter.EnumOutputs(o).ok()) {
                    let d = output.GetDesc().unwrap();
                    if d.AttachedToDesktop.as_bool() {
                        println!("{:?} on adapter {:x}", d.DesktopCoordinates, adapter.GetDesc1().unwrap().DeviceId);
                        screens.push(d.DesktopCoordinates);
                    }
                }
            }
        }
        assert!(screens.len() > 1, "one monitor only");
        let pill = |r: &RECT| RECT { left: r.left + 500, top: r.bottom - 70, right: r.right - 500, bottom: r.bottom - 10 };
        start(Arc::new(Quiet));
        ENABLED.store(true, Ordering::SeqCst);
        let mut times = Vec::new();
        for turn in 0..21 {
            let screen = screens[turn % 2];
            // Not in step with the capture thread's waits.
            std::thread::sleep(Duration::from_millis(400 + 37 * turn as u64));
            let at = Instant::now();
            set_rect(pill(&screen));
            while !with_latest(|f| contains_point(&screen, f.origin[0], f.origin[1])).unwrap_or(false) {
                assert!(at.elapsed() < Duration::from_secs(5), "{}", status());
                std::thread::sleep(Duration::from_millis(1));
            }
            times.push(at.elapsed().as_millis());
        }
        times.remove(0);
        times.sort();
        println!("ms: {times:?}, median {}", times[times.len() / 2]);
    }
}
