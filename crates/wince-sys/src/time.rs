use crate::types::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SYSTEMTIME {
    pub wYear: WORD,
    pub wMonth: WORD,
    pub wDayOfWeek: WORD,
    pub wDay: WORD,
    pub wHour: WORD,
    pub wMinute: WORD,
    pub wSecond: WORD,
    pub wMilliseconds: WORD,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LARGE_INTEGER_PARTS {
    pub LowPart: DWORD,
    pub HighPart: i32,
}

#[repr(C)]
pub union LARGE_INTEGER {
    pub parts: LARGE_INTEGER_PARTS,
    pub QuadPart: i64,
}

const _: () = {
    assert!(core::mem::size_of::<SYSTEMTIME>() == 16);
    assert!(core::mem::size_of::<LARGE_INTEGER>() == 8);
};

unsafe extern "system" {
    pub fn QueryPerformanceCounter(lpPerformanceCount: *mut LARGE_INTEGER) -> BOOL;

    pub fn QueryPerformanceFrequency(lpFrequency: *mut LARGE_INTEGER) -> BOOL;

    pub fn GetSystemTime(lpSystemTime: *mut SYSTEMTIME);

    pub fn SystemTimeToFileTime(lpSystemTime: *const SYSTEMTIME, lpFileTime: *mut FILETIME)
    -> BOOL;

    pub fn FileTimeToSystemTime(lpFileTime: *const FILETIME, lpSystemTime: *mut SYSTEMTIME)
    -> BOOL;
}
