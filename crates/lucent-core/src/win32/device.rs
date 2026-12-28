//! Device paths shared by disk and HID enumeration.
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    HDEVINFO, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA, SetupDiGetDeviceInterfaceDetailW,
};

pub(super) fn detail(set: HDEVINFO, iface: &SP_DEVICE_INTERFACE_DATA) -> Option<(Vec<u16>, SP_DEVINFO_DATA)> {
    unsafe {
        let mut required = 0;
        let _ = SetupDiGetDeviceInterfaceDetailW(set, iface, None, 0, Some(&mut required), None);
        if (required as usize) < size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() {
            return None;
        }
        // SetupAPI needs u32 alignment. DevicePath includes a terminating NUL.
        let mut storage = vec![0u32; (required as usize).div_ceil(4)];
        let detail = storage.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        let mut info = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        SetupDiGetDeviceInterfaceDetailW(set, iface, Some(detail), required, None, Some(&mut info)).ok()?;
        let offset = std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
        let path = std::slice::from_raw_parts(std::ptr::addr_of!((*detail).DevicePath).cast::<u16>(), (required as usize - offset) / 2);
        let end = path.iter().position(|&u| u == 0)?;
        Some((path[..=end].to_vec(), info))
    }
}
