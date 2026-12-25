use crate::types::*;

#[repr(C)]
pub struct CRITICAL_SECTION {
    pub LockCount: DWORD,
    pub OwnerThread: HANDLE,
    pub hCrit: HANDLE,
    pub needtrap: DWORD,
    pub dwContentions: DWORD,
}

pub type LPCRITICAL_SECTION = *mut CRITICAL_SECTION;

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(core::mem::size_of::<CRITICAL_SECTION>() == 20);
    assert!(core::mem::align_of::<CRITICAL_SECTION>() == 4);
};

unsafe extern "system" {
    pub fn InitializeCriticalSection(lpCriticalSection: LPCRITICAL_SECTION);

    pub fn DeleteCriticalSection(lpCriticalSection: LPCRITICAL_SECTION);

    pub fn EnterCriticalSection(lpCriticalSection: LPCRITICAL_SECTION);

    pub fn LeaveCriticalSection(lpCriticalSection: LPCRITICAL_SECTION);

    pub fn TryEnterCriticalSection(lpCriticalSection: LPCRITICAL_SECTION) -> BOOL;
}

pub const EVENT_PULSE: DWORD = 1;
pub const EVENT_RESET: DWORD = 2;
pub const EVENT_SET: DWORD = 3;

unsafe extern "system" {
    pub fn CreateEventW(
        lpEventAttributes: LPSECURITY_ATTRIBUTES,
        bManualReset: BOOL,
        bInitialState: BOOL,
        lpName: LPCWSTR,
    ) -> HANDLE;

    pub fn EventModify(hEvent: HANDLE, dwOperation: DWORD) -> BOOL;
}

#[inline]
pub unsafe fn SetEvent(hEvent: HANDLE) -> BOOL {
    unsafe { EventModify(hEvent, EVENT_SET) }
}

#[inline]
pub unsafe fn ResetEvent(hEvent: HANDLE) -> BOOL {
    unsafe { EventModify(hEvent, EVENT_RESET) }
}

#[inline]
pub unsafe fn PulseEvent(hEvent: HANDLE) -> BOOL {
    unsafe { EventModify(hEvent, EVENT_PULSE) }
}
