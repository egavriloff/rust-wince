use crate::types::*;

pub type LPTHREAD_START_ROUTINE = Option<unsafe extern "system" fn(LPVOID) -> DWORD>;

pub const INFINITE: DWORD = 0xFFFF_FFFF;
pub const WAIT_OBJECT_0: DWORD = 0;
pub const WAIT_TIMEOUT: DWORD = 258;
pub const WAIT_FAILED: DWORD = 0xFFFF_FFFF;

unsafe extern "system" {
    pub fn CreateThread(
        lpThreadAttributes: LPSECURITY_ATTRIBUTES,
        dwStackSize: DWORD,
        lpStartAddress: LPTHREAD_START_ROUTINE,
        lpParameter: LPVOID,
        dwCreationFlags: DWORD,
        lpThreadId: LPDWORD,
    ) -> HANDLE;

    pub fn WaitForSingleObject(hHandle: HANDLE, dwMilliseconds: DWORD) -> DWORD;

    pub fn GetExitCodeThread(hThread: HANDLE, lpExitCode: LPDWORD) -> BOOL;

    pub fn ExitThread(dwExitCode: DWORD) -> !;
}

pub const STACK_SIZE_PARAM_IS_A_RESERVATION: DWORD = 0x0001_0000;
pub const TLS_OUT_OF_INDEXES: DWORD = 0xffff_ffff;
pub const TLS_FUNCALLOC: DWORD = 0;

unsafe extern "system" {
    // CE kfuncs.h implements TlsAlloc as TlsCall(TLS_FUNCALLOC, 0).
    pub fn TlsCall(func: DWORD, val: DWORD) -> DWORD;
    pub fn TlsGetValue(index: DWORD) -> LPVOID;
    pub fn TlsSetValue(index: DWORD, value: LPVOID) -> BOOL;
}
