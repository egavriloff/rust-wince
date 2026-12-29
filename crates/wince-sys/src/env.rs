use crate::types::*;
use crate::window::HINSTANCE;

unsafe extern "system" {
    pub fn GetModuleFileNameW(hModule: HINSTANCE, lpFilename: LPWSTR, nSize: DWORD) -> DWORD;

    pub fn GetCommandLineW() -> LPWSTR;

    pub fn GetTempPathW(nBufferLength: DWORD, lpBuffer: LPWSTR) -> DWORD;
}

#[repr(C)]
pub struct OSVERSIONINFOW {
    pub dwOSVersionInfoSize: DWORD,
    pub dwMajorVersion: DWORD,
    pub dwMinorVersion: DWORD,
    pub dwBuildNumber: DWORD,
    pub dwPlatformId: DWORD,
    pub szCSDVersion: [WCHAR; 128],
}

const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<OSVERSIONINFOW>() == 276 && align_of::<OSVERSIONINFOW>() == 4);
    assert!(offset_of!(OSVERSIONINFOW, dwOSVersionInfoSize) == 0);
    assert!(offset_of!(OSVERSIONINFOW, dwMajorVersion) == 4);
    assert!(offset_of!(OSVERSIONINFOW, dwMinorVersion) == 8);
    assert!(offset_of!(OSVERSIONINFOW, dwBuildNumber) == 12);
    assert!(offset_of!(OSVERSIONINFOW, dwPlatformId) == 16);
    assert!(offset_of!(OSVERSIONINFOW, szCSDVersion) == 20);
};

unsafe extern "system" {
    pub fn GetVersionExW(info: *mut OSVERSIONINFOW) -> BOOL;
}

unsafe extern "system" {
    pub fn GetProcAddressW(module: HINSTANCE, name: LPCWSTR) -> *mut core::ffi::c_void;
}

// wincrypt.h, dynamically resolved on CE. HCRYPTPROV is ULONG here.
pub type HCRYPTPROV = DWORD;
pub const PROV_RSA_FULL: DWORD = 1;
pub const CRYPT_VERIFYCONTEXT: DWORD = 0xf0000000;
pub type CryptAcquireContextW =
    unsafe extern "system" fn(*mut HCRYPTPROV, LPCWSTR, LPCWSTR, DWORD, DWORD) -> BOOL;
pub type CryptGenRandom = unsafe extern "system" fn(HCRYPTPROV, DWORD, *mut BYTE) -> BOOL;
pub type CryptReleaseContext = unsafe extern "system" fn(HCRYPTPROV, DWORD) -> BOOL;

unsafe extern "system" {
    pub fn LoadLibraryW(filename: LPCWSTR) -> HINSTANCE;
    pub fn FreeLibrary(module: HINSTANCE) -> BOOL;
}
