//! Mice whose charge neither Bluetooth nor Logitech HID++ tells (see `bluetooth`, `hidpp`), read on the HID collections
//! that share a container (physical device) with a Mouse-class node:
//! - Razer: the vendor protocol reverse-engineered by OpenRazer (no Synapse). Every command is a 90-byte feature report
//!   (report id 0, so 91 bytes on the wire): `[0] status [1] transaction id [2..4] remaining packets [4] protocol
//!   [5] data size [6] class [7] command [8..88] arguments [88] CRC (XOR of bytes 2..87) [89] reserved`.
//!   Battery = 0x07/0x80 (0..255), charging = 0x07/0x84.
//! - Any other brand: the standard HID « Battery Strength » usage (page 0x06, usage 0x20), from a feature or input report.
//!
//! Every report goes through an overlapped IOCTL with a timeout, so a sleeping mouse never blocks the poller. A mouse that
//! stops answering while its receiver is still plugged in (asleep) keeps its last reading.

use std::collections::HashSet;
use std::time::Duration;

use parking_lot::Mutex;
use windows::Win32::Devices::DeviceAndDriverInstallation::{DIGCF_PRESENT, GUID_DEVCLASS_MOUSE, HDEVINFO, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_REPORT_TYPE, HIDP_VALUE_CAPS, HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetPreparsedData, HidP_Feature, HidP_GetCaps,
    HidP_GetUsageValue, HidP_GetValueCaps, HidP_Input, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::PCWSTR;

use super::hidpp::{HidBattery, HidIface, Owned, collections, container_id};

const RAZER_VID: u16 = 0x1532;
/// Logitech devices are `hidpp`'s.
const LOGITECH_VID: u16 = 0x046D;
/// hidclass IOCTLs behind HidD_SetFeature / GetFeature / GetInputReport / GetProductString (hidclass.h, FILE_DEVICE_KEYBOARD).
const IOCTL_HID_SET_FEATURE: u32 = 0xB0191;
const IOCTL_HID_GET_FEATURE: u32 = 0xB0192;
const IOCTL_HID_GET_INPUT_REPORT: u32 = 0xB01A2;
const IOCTL_HID_GET_PRODUCT_STRING: u32 = 0xB01BF;
const TIMEOUT: Duration = Duration::from_millis(300);

/// Recent Razer models answer on 0x1F; older ones on 0xFF or 0x3F.
const TRANSACTION_IDS: [u8; 3] = [0x1F, 0xFF, 0x3F];
const REPORT_LEN: usize = 90;
const BATTERY: (u8, u8) = (0x07, 0x80);
const CHARGING: (u8, u8) = (0x07, 0x84);

const BATTERY_PAGE: u16 = 0x06;
const BATTERY_STRENGTH: u16 = 0x20;

/// The 90-byte Razer request for `class`/`command` with `size` argument bytes.
fn request(tid: u8, (class, command): (u8, u8), size: u8) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[1] = tid;
    r[5] = size;
    r[6] = class;
    r[7] = command;
    r[88] = r[2..88].iter().fold(0, |crc, b| crc ^ b);
    r
}

/// The arguments of a successful Razer answer (status 0x02, same class and command), else `None`.
fn answer(resp: &[u8], (class, command): (u8, u8)) -> Option<&[u8]> {
    (resp.len() >= 88 && resp[0] == 0x02 && resp[6] == class && resp[7] == command).then(|| &resp[8..88])
}

/// Raw Razer battery byte (0..255) -> percent.
fn razer_percent(raw: u8) -> u8 {
    (f32::from(raw) / 255.0 * 100.0).round() as u8
}

/// Raw `value` in `min..=max` -> percent.
fn scaled(value: i64, min: i64, max: i64) -> Option<u8> {
    (max > min).then(|| ((value.clamp(min, max) - min) * 100 / (max - min)) as u8)
}

/// One HID collection, opened with no access rights (enough for reports; Windows refuses read access to mice) and
/// overlapped, with its own event.
struct Dev {
    h: HANDLE,
    event: HANDLE,
}

impl Drop for Dev {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.event);
            let _ = CloseHandle(self.h);
        }
    }
}

struct Preparsed(PHIDP_PREPARSED_DATA);
impl Drop for Preparsed {
    fn drop(&mut self) {
        unsafe {
            let _ = HidD_FreePreparsedData(self.0);
        }
    }
}

impl Dev {
    fn open(path: &[u16]) -> Option<Dev> {
        unsafe {
            let h = CreateFileW(PCWSTR(path.as_ptr()), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None).ok()?;
            let Ok(event) = CreateEventW(None, true, false, PCWSTR::null()) else {
                let _ = CloseHandle(h);
                return None;
            };
            Some(Dev { h, event })
        }
    }

    /// One IOCTL, given up (and cancelled) after `TIMEOUT`.
    fn ioctl(&self, code: u32, input: &[u8], output: &mut [u8]) -> bool {
        let mut ov = OVERLAPPED { hEvent: self.event, ..Default::default() };
        let mut got = 0u32;
        unsafe {
            let inp = (!input.is_empty()).then(|| input.as_ptr() as *const _);
            let out = (!output.is_empty()).then(|| output.as_mut_ptr() as *mut _);
            if let Err(e) = DeviceIoControl(self.h, code, inp, input.len() as u32, out, output.len() as u32, None, Some(&mut ov)) {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return false;
                }
            }
            if WaitForSingleObject(self.event, TIMEOUT.as_millis() as u32) != WAIT_OBJECT_0 {
                // Cancelled and waited for: the buffers must not be written after we return.
                let _ = CancelIoEx(self.h, Some(&ov));
                let _ = GetOverlappedResult(self.h, &ov, &mut got, true);
                return false;
            }
            GetOverlappedResult(self.h, &ov, &mut got, false).is_ok()
        }
    }

    /// Vendor id and capabilities. Served by hidclass from what it already holds (no device I/O), so the synchronous
    /// HidD calls are safe on this overlapped handle.
    fn info(&self) -> Option<(u16, Preparsed, HIDP_CAPS)> {
        let mut attrs = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        let mut pre = PHIDP_PREPARSED_DATA::default();
        if !unsafe { HidD_GetAttributes(self.h, &mut attrs) } || !unsafe { HidD_GetPreparsedData(self.h, &mut pre) } {
            return None;
        }
        let pre = Preparsed(pre);
        let mut caps = HIDP_CAPS::default();
        unsafe { HidP_GetCaps(pre.0, &mut caps) }.is_ok().then_some((attrs.VendorID, pre, caps))
    }

    fn product(&self) -> Option<String> {
        let mut buf = [0u8; 256];
        if !self.ioctl(IOCTL_HID_GET_PRODUCT_STRING, &[], &mut buf) {
            return None;
        }
        let units: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some(super::from_wide(&units).trim().to_string()).filter(|s| !s.is_empty())
    }

    /// Sends one Razer command and returns the 90 answer bytes (report id stripped).
    fn razer_query(&self, tid: u8, cmd: (u8, u8)) -> Option<[u8; REPORT_LEN]> {
        let mut out = [0u8; REPORT_LEN + 1];
        out[1..].copy_from_slice(&request(tid, cmd, 0x02));
        if !self.ioctl(IOCTL_HID_SET_FEATURE, &out, &mut []) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50)); // the device needs a moment to answer
        let mut back = [0u8; REPORT_LEN + 1];
        if !self.ioctl(IOCTL_HID_GET_FEATURE, &[], &mut back) {
            return None;
        }
        let mut resp = [0u8; REPORT_LEN];
        resp.copy_from_slice(&back[1..]);
        Some(resp)
    }

    fn razer(&self) -> Option<(u8, bool)> {
        let known = *RAZER_TID.lock();
        for tid in known.into_iter().chain(TRANSACTION_IDS.into_iter().filter(|t| Some(*t) != known)) {
            let Some(raw) = self.razer_query(tid, BATTERY).and_then(|r| answer(&r, BATTERY).map(|a| a[1])) else { continue };
            *RAZER_TID.lock() = Some(tid);
            let charging = self.razer_query(tid, CHARGING).is_some_and(|r| answer(&r, CHARGING).is_some_and(|a| a[1] != 0));
            return Some((razer_percent(raw), charging));
        }
        None
    }

    /// The Battery Strength value of this collection, from a feature or an input report.
    fn battery_strength(&self, pre: &Preparsed, caps: &HIDP_CAPS) -> Option<u8> {
        for (kind, count, len) in [(HidP_Feature, caps.NumberFeatureValueCaps, caps.FeatureReportByteLength), (HidP_Input, caps.NumberInputValueCaps, caps.InputReportByteLength)] {
            if count == 0 || len == 0 {
                continue;
            }
            let mut values = vec![HIDP_VALUE_CAPS::default(); usize::from(count)];
            let mut n = count;
            if unsafe { HidP_GetValueCaps(kind, values.as_mut_ptr(), &mut n, pre.0) }.is_err() {
                continue;
            }
            for v in values.iter().take(usize::from(n)) {
                let usage = unsafe { if v.IsRange { (v.Anonymous.Range.UsageMin..=v.Anonymous.Range.UsageMax).contains(&BATTERY_STRENGTH) } else { v.Anonymous.NotRange.Usage == BATTERY_STRENGTH } };
                if v.UsagePage == BATTERY_PAGE && usage {
                    if let Some(p) = self.read_value(pre, kind, len, v) {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    fn read_value(&self, pre: &Preparsed, kind: HIDP_REPORT_TYPE, len: u16, v: &HIDP_VALUE_CAPS) -> Option<u8> {
        let mut report = vec![0u8; usize::from(len)];
        report[0] = v.ReportID;
        if !self.ioctl(if kind == HidP_Feature { IOCTL_HID_GET_FEATURE } else { IOCTL_HID_GET_INPUT_REPORT }, &[], &mut report) {
            return None;
        }
        let mut value = 0u32;
        unsafe { HidP_GetUsageValue(kind, BATTERY_PAGE, Some(v.LinkCollection), BATTERY_STRENGTH, &mut value, pre.0, &report) }.ok().ok()?;
        scaled(i64::from(value), i64::from(v.LogicalMin), i64::from(v.LogicalMax))
    }
}

/// The Razer transaction id that answered last time.
static RAZER_TID: Mutex<Option<u8>> = Mutex::new(None);
/// Last reading per collection path, shown while that collection is present but its mouse sleeps.
static LAST: Mutex<Vec<(Vec<u16>, HidBattery)>> = Mutex::new(Vec::new());

/// Containers that hold a present Mouse-class node.
fn mouse_containers() -> HashSet<String> {
    let mut out = HashSet::new();
    let Ok(set) = (unsafe { SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_MOUSE), PCWSTR::null(), None, DIGCF_PRESENT) }) else { return out };
    let _set = Owned(set, |s: HDEVINFO| {
        let _ = unsafe { SetupDiDestroyDeviceInfoList(s) };
    });
    for index in 0..256u32 {
        let mut info = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        if unsafe { SetupDiEnumDeviceInfo(set, index, &mut info) }.is_err() {
            break;
        }
        out.extend(container_id(set, &info));
    }
    out
}

/// One entry per mouse, with its container, that a Razer or standard-HID collection reports a charge for.
pub fn batteries() -> Vec<(String, HidBattery)> {
    let mice = mouse_containers();
    if mice.is_empty() {
        return Vec::new();
    }
    let mut done = HashSet::new();
    let mut out = Vec::new();
    let mut present = Vec::new();
    let mut last = LAST.lock();
    for HidIface { path, container } in collections() {
        let Some(c) = container.filter(|c| mice.contains(c) && !done.contains(c)) else { continue };
        let Some(dev) = Dev::open(&path) else { continue };
        let Some((vid, pre, caps)) = dev.info() else { continue };
        let reading = match vid {
            LOGITECH_VID => continue,
            RAZER_VID if caps.UsagePage == 0x01 && usize::from(caps.FeatureReportByteLength) > REPORT_LEN => dev.razer(),
            _ => dev.battery_strength(&pre, &caps).map(|p| (p, false)),
        };
        present.push(path.clone());
        let b = match reading {
            Some((battery, charging)) => {
                let name = dev.product().unwrap_or_else(|| if vid == RAZER_VID { "Razer" } else { "Mouse" }.into());
                let b = HidBattery { name, kind: "mouse", battery, charging };
                last.retain(|(p, _)| *p != path);
                last.push((path, b.clone()));
                b
            }
            None => match last.iter().find(|(p, _)| *p == path) {
                Some((_, b)) => b.clone(),
                None => continue,
            },
        };
        done.insert(c.clone());
        out.push((c, b));
    }
    // Receiver unplugged: forget its mouse.
    last.retain(|(p, _)| present.contains(p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn razer_requests_match_the_openrazer_layout() {
        let r = request(0x1F, BATTERY, 0x02);
        assert_eq!((r[1], r[5], r[6], r[7]), (0x1F, 0x02, 0x07, 0x80));
        assert_eq!(r[88], 0x02 ^ 0x07 ^ 0x80);
    }

    #[test]
    fn only_successful_matching_razer_answers_count() {
        let mut resp = [0u8; REPORT_LEN];
        resp[0] = 0x02;
        resp[6] = 0x07;
        resp[7] = 0x80;
        resp[9] = 255;
        assert_eq!(answer(&resp, BATTERY).map(|a| a[1]), Some(255));
        assert!(answer(&resp, CHARGING).is_none(), "another command's answer");
        resp[0] = 0x01; // busy
        assert!(answer(&resp, BATTERY).is_none());
        assert!(answer(&[0x02; 10], BATTERY).is_none(), "too short");
    }

    #[test]
    fn razer_byte_becomes_a_rounded_percent() {
        assert_eq!(razer_percent(255), 100);
        assert_eq!(razer_percent(0), 0);
        assert_eq!(razer_percent(128), 50);
        assert_eq!(razer_percent(51), 20);
    }

    #[test]
    fn battery_strength_scales_to_its_range() {
        assert_eq!(scaled(50, 0, 100), Some(50));
        assert_eq!(scaled(255, 0, 255), Some(100));
        assert_eq!(scaled(300, 0, 255), Some(100));
        assert_eq!(scaled(5, 0, 0), None);
    }

    /// Live: Razer / standard-HID mice on this PC.
    #[test]
    #[ignore]
    fn live_mouse_battery() {
        println!("{:?}", batteries());
    }
}
