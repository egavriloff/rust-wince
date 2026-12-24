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
