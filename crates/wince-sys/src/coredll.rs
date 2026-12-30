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

unsafe extern "system" {
    pub fn GetLastError() -> DWORD;

    pub fn CreateFileW(
        lpFileName: LPCWSTR,
        dwDesiredAccess: DWORD,
        dwShareMode: DWORD,
        lpSecurityAttributes: LPSECURITY_ATTRIBUTES,
        dwCreationDisposition: DWORD,
        dwFlagsAndAttributes: DWORD,
        hTemplateFile: HANDLE,
    ) -> HANDLE;

    pub fn ReadFile(
        hFile: HANDLE,
        lpBuffer: LPVOID,
        nNumberOfBytesToRead: DWORD,
        lpNumberOfBytesRead: LPDWORD,
        lpOverlapped: LPVOID,
    ) -> BOOL;

    pub fn WriteFile(
        hFile: HANDLE,
        lpBuffer: LPCVOID,
        nNumberOfBytesToWrite: DWORD,
        lpNumberOfBytesWritten: LPDWORD,
        lpOverlapped: LPVOID,
    ) -> BOOL;

    pub fn FlushFileBuffers(hFile: HANDLE) -> BOOL;
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;
}

pub const GENERIC_READ: DWORD = 0x80000000;
pub const GENERIC_WRITE: DWORD = 0x40000000;

pub const FILE_SHARE_READ: DWORD = 0x00000001;
pub const FILE_SHARE_WRITE: DWORD = 0x00000002;

pub const CREATE_NEW: DWORD = 1;
pub const CREATE_ALWAYS: DWORD = 2;
pub const OPEN_EXISTING: DWORD = 3;
pub const OPEN_ALWAYS: DWORD = 4;
pub const TRUNCATE_EXISTING: DWORD = 5;

pub const FILE_ATTRIBUTE_NORMAL: DWORD = 0x00000080;

pub const ERROR_FILE_NOT_FOUND: DWORD = 2;
pub const ERROR_PATH_NOT_FOUND: DWORD = 3;
pub const ERROR_ACCESS_DENIED: DWORD = 5;
pub const ERROR_INVALID_HANDLE: DWORD = 6;
pub const ERROR_NOT_ENOUGH_MEMORY: DWORD = 8;
pub const ERROR_OUTOFMEMORY: DWORD = 14;
pub const ERROR_SHARING_VIOLATION: DWORD = 32;
pub const ERROR_HANDLE_EOF: DWORD = 38;
pub const ERROR_FILE_EXISTS: DWORD = 80;
pub const ERROR_INVALID_PARAMETER: DWORD = 87;
pub const ERROR_DISK_FULL: DWORD = 112;
pub const ERROR_ALREADY_EXISTS: DWORD = 183;

unsafe extern "system" {
    pub fn SetLastError(dwErrCode: DWORD);

    pub fn SetFilePointer(
        hFile: HANDLE,
        lDistanceToMove: i32,
        lpDistanceToMoveHigh: *mut i32,
        dwMoveMethod: DWORD,
    ) -> DWORD;
}

pub const FILE_BEGIN: DWORD = 0;
pub const FILE_CURRENT: DWORD = 1;
pub const FILE_END: DWORD = 2;

pub const INVALID_SET_FILE_POINTER: DWORD = 0xFFFFFFFF;
pub const ERROR_SUCCESS: DWORD = 0;

unsafe extern "system" {
    pub fn CreateDirectoryW(
        lpPathName: LPCWSTR,
        lpSecurityAttributes: LPSECURITY_ATTRIBUTES,
    ) -> BOOL;

    pub fn RemoveDirectoryW(lpPathName: LPCWSTR) -> BOOL;
    pub fn DeleteFileW(lpFileName: LPCWSTR) -> BOOL;

    pub fn MoveFileW(lpExistingFileName: LPCWSTR, lpNewFileName: LPCWSTR) -> BOOL;

    pub fn FindFirstFileW(lpFileName: LPCWSTR, lpFindFileData: *mut WIN32_FIND_DATAW) -> HANDLE;

    pub fn FindNextFileW(hFindFile: HANDLE, lpFindFileData: *mut WIN32_FIND_DATAW) -> BOOL;

    pub fn FindClose(hFindFile: HANDLE) -> BOOL;

    pub fn GetFileAttributesW(lpFileName: LPCWSTR) -> DWORD;
}

pub const FILE_ATTRIBUTE_READONLY: DWORD = 0x00000001;
pub const FILE_ATTRIBUTE_HIDDEN: DWORD = 0x00000002;
pub const FILE_ATTRIBUTE_SYSTEM: DWORD = 0x00000004;
pub const FILE_ATTRIBUTE_DIRECTORY: DWORD = 0x00000010;
pub const FILE_ATTRIBUTE_ARCHIVE: DWORD = 0x00000020;

pub const INVALID_FILE_ATTRIBUTES: DWORD = 0xFFFFFFFF;
pub const ERROR_NO_MORE_FILES: DWORD = 18;

unsafe extern "system" {
    pub fn CopyFileW(
        lpExistingFileName: LPCWSTR,
        lpNewFileName: LPCWSTR,
        bFailIfExists: BOOL,
    ) -> BOOL;
}

pub const DUPLICATE_SAME_ACCESS: DWORD = 2;

unsafe extern "system" {
    pub fn SetEndOfFile(file: HANDLE) -> BOOL;
    pub fn GetFileInformationByHandle(file: HANDLE, info: *mut BY_HANDLE_FILE_INFORMATION) -> BOOL;
    pub fn SetFileAttributesW(path: LPCWSTR, attributes: DWORD) -> BOOL;
    pub fn SetFileTime(
        file: HANDLE,
        created: *const FILETIME,
        accessed: *const FILETIME,
        modified: *const FILETIME,
    ) -> BOOL;
    pub fn DuplicateHandle(
        source_process: HANDLE,
        source: HANDLE,
        target_process: HANDLE,
        target: *mut HANDLE,
        access: DWORD,
        inherit: BOOL,
        options: DWORD,
    ) -> BOOL;
}

unsafe extern "system" {
    pub fn RegOpenKeyExW(
        key: HANDLE,
        subkey: LPCWSTR,
        options: DWORD,
        access: DWORD,
        result: *mut HANDLE,
    ) -> i32;
    pub fn RegQueryValueExW(
        key: HANDLE,
        value: LPCWSTR,
        reserved: *mut DWORD,
        value_type: *mut DWORD,
        data: *mut BYTE,
        size: *mut DWORD,
    ) -> i32;
    pub fn RegCloseKey(key: HANDLE) -> i32;
}
