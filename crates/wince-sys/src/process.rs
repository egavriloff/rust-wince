use crate::types::*;

#[repr(C)]
pub struct PROCESS_INFORMATION {
    pub hProcess: HANDLE,
    pub hThread: HANDLE,
    pub dwProcessId: DWORD,
    pub dwThreadId: DWORD,
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(core::mem::size_of::<PROCESS_INFORMATION>() == 16);
    assert!(core::mem::align_of::<PROCESS_INFORMATION>() == 4);
    assert!(core::mem::offset_of!(PROCESS_INFORMATION, hProcess) == 0);
    assert!(core::mem::offset_of!(PROCESS_INFORMATION, hThread) == 4);
    assert!(core::mem::offset_of!(PROCESS_INFORMATION, dwProcessId) == 8);
    assert!(core::mem::offset_of!(PROCESS_INFORMATION, dwThreadId) == 12);
};

unsafe extern "system" {
    pub fn CreateProcessW(
        lpApplicationName: LPCWSTR,
        lpCommandLine: LPWSTR,
        lpProcessAttributes: LPSECURITY_ATTRIBUTES,
        lpThreadAttributes: LPSECURITY_ATTRIBUTES,
        bInheritHandles: BOOL,
        dwCreationFlags: DWORD,
        lpEnvironment: LPVOID,
        lpCurrentDirectory: LPCWSTR,
        lpStartupInfo: LPVOID,
        lpProcessInformation: *mut PROCESS_INFORMATION,
    ) -> BOOL;

    pub fn GetExitCodeProcess(hProcess: HANDLE, lpExitCode: LPDWORD) -> BOOL;

    pub fn TerminateProcess(hProcess: HANDLE, uExitCode: UINT) -> BOOL;
}

/// CE 5.x kfuncs.h inline (SYS_HANDLE_BASE + SH_CURPROC).
/// Borrowed pseudo-handle, never close it.
pub const fn GetCurrentProcess() -> HANDLE {
    (64 + 2) as HANDLE
}
