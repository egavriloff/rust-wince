use crate::types::*;

pub const DEVICE_SEARCH_BY_LEGACY_NAME: DWORD = 0;

#[repr(C)]
pub struct DEVMGR_DEVICE_INFORMATION {
    pub dwSize: DWORD,
    pub hDevice: HANDLE,
    pub hParentDevice: HANDLE,
    pub szLegacyName: [WCHAR; 6],
    pub szDeviceKey: [WCHAR; MAX_PATH],
    pub szDeviceName: [WCHAR; MAX_PATH],
    pub szBusName: [WCHAR; MAX_PATH],
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<DEVMGR_DEVICE_INFORMATION>() == 1584);
    assert!(align_of::<DEVMGR_DEVICE_INFORMATION>() == 4);
    assert!(offset_of!(DEVMGR_DEVICE_INFORMATION, hDevice) == 4);
    assert!(offset_of!(DEVMGR_DEVICE_INFORMATION, hParentDevice) == 8);
    assert!(offset_of!(DEVMGR_DEVICE_INFORMATION, szLegacyName) == 12);
    assert!(offset_of!(DEVMGR_DEVICE_INFORMATION, szDeviceKey) == 24);
    assert!(offset_of!(DEVMGR_DEVICE_INFORMATION, szDeviceName) == 544);
    assert!(offset_of!(DEVMGR_DEVICE_INFORMATION, szBusName) == 1064);
};

unsafe extern "system" {
    pub fn FindFirstDevice(
        search: DWORD,
        param: LPCVOID,
        info: *mut DEVMGR_DEVICE_INFORMATION,
    ) -> HANDLE;
    pub fn FindNextDevice(search: HANDLE, info: *mut DEVMGR_DEVICE_INFORMATION) -> BOOL;
}
