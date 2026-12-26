use core::ffi::c_void;

pub type BOOL = i32;
pub type BYTE = u8;
pub type WORD = u16;
pub type DWORD = u32;
pub type UINT = u32;
pub type WCHAR = u16;
pub type SIZE_T = usize;

pub type HANDLE = *mut c_void;
pub type HWND = HANDLE;
pub type LPVOID = *mut c_void;
pub type LPCVOID = *const c_void;
pub type LPWSTR = *mut WCHAR;
pub type LPCWSTR = *const WCHAR;

pub const FALSE: BOOL = 0;
pub const TRUE: BOOL = 1;

pub type LPDWORD = *mut DWORD;
pub type LPSECURITY_ATTRIBUTES = LPVOID;

pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;

pub const MAX_PATH: usize = 260;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FILETIME {
    pub dwLowDateTime: DWORD,
    pub dwHighDateTime: DWORD,
}

#[repr(C)]
pub struct WIN32_FIND_DATAW {
    pub dwFileAttributes: DWORD,
    pub ftCreationTime: FILETIME,
    pub ftLastAccessTime: FILETIME,
    pub ftLastWriteTime: FILETIME,
    pub nFileSizeHigh: DWORD,
    pub nFileSizeLow: DWORD,
    pub dwOID: DWORD,
    pub cFileName: [WCHAR; MAX_PATH],
}

/// CE winbase.h includes an additional object ID after the desktop fields.
#[repr(C)]
pub struct BY_HANDLE_FILE_INFORMATION {
    pub dwFileAttributes: DWORD,
    pub ftCreationTime: FILETIME,
    pub ftLastAccessTime: FILETIME,
    pub ftLastWriteTime: FILETIME,
    pub dwVolumeSerialNumber: DWORD,
    pub nFileSizeHigh: DWORD,
    pub nFileSizeLow: DWORD,
    pub nNumberOfLinks: DWORD,
    pub nFileIndexHigh: DWORD,
    pub nFileIndexLow: DWORD,
    pub dwOID: DWORD,
}

const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    type Find = WIN32_FIND_DATAW;
    assert!(size_of::<Find>() == 560 && align_of::<Find>() == 4);
    assert!(offset_of!(Find, dwFileAttributes) == 0);
    assert!(offset_of!(Find, ftCreationTime) == 4);
    assert!(offset_of!(Find, ftLastAccessTime) == 12);
    assert!(offset_of!(Find, ftLastWriteTime) == 20);
    assert!(offset_of!(Find, nFileSizeHigh) == 28);
    assert!(offset_of!(Find, nFileSizeLow) == 32);
    assert!(offset_of!(Find, dwOID) == 36);
    assert!(offset_of!(Find, cFileName) == 40);
    type F = BY_HANDLE_FILE_INFORMATION;
    assert!(size_of::<FILETIME>() == 8 && align_of::<FILETIME>() == 4);
    assert!(offset_of!(FILETIME, dwLowDateTime) == 0 && offset_of!(FILETIME, dwHighDateTime) == 4);
    assert!(size_of::<F>() == 56 && align_of::<F>() == 4);
    assert!(offset_of!(F, dwFileAttributes) == 0);
    assert!(offset_of!(F, ftCreationTime) == 4);
    assert!(offset_of!(F, ftLastAccessTime) == 12);
    assert!(offset_of!(F, ftLastWriteTime) == 20);
    assert!(offset_of!(F, dwVolumeSerialNumber) == 28);
    assert!(offset_of!(F, nFileSizeHigh) == 32);
    assert!(offset_of!(F, nFileSizeLow) == 36);
    assert!(offset_of!(F, nNumberOfLinks) == 40);
    assert!(offset_of!(F, nFileIndexHigh) == 44);
    assert!(offset_of!(F, nFileIndexLow) == 48);
    assert!(offset_of!(F, dwOID) == 52);
};
