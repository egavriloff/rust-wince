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
