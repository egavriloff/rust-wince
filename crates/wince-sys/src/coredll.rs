use crate::types::*;

unsafe extern "system" {
    pub fn GetProcessHeap() -> HANDLE;

    pub fn HeapAlloc(hHeap: HANDLE, dwFlags: DWORD, dwBytes: SIZE_T) -> LPVOID;

    pub fn HeapFree(hHeap: HANDLE, dwFlags: DWORD, lpMem: LPVOID) -> BOOL;

    pub fn GetTickCount() -> DWORD;

    pub fn Sleep(dwMilliseconds: DWORD);

    pub fn MessageBoxW(hWnd: HWND, lpText: LPCWSTR, lpCaption: LPCWSTR, uType: UINT) -> i32;
}

pub const HEAP_ZERO_MEMORY: DWORD = 0x00000008;
pub const MB_OK: UINT = 0x00000000;
