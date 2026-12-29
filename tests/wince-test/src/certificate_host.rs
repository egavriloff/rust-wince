//! Exercise the real certificate wrapper against a minimal CE loader fixture.
use crate::{
    certificates::{Access, CertStore, Location},
    ffi::WideCString,
    io::ErrorKind,
};
use core::ffi::c_void;
use std::cell::{Cell, RefCell};
use wince_sys::{coredll::SetLastError, env::HCRYPTPROV, types::HANDLE};

std::thread_local! {
    static CREATED: Cell<bool> = const { Cell::new(false) };
    static OPENS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static CLOSES: Cell<u32> = const { Cell::new(0) };
    static UNLOADS: Cell<u32> = const { Cell::new(0) };
}

#[unsafe(no_mangle)]
extern "system" fn LoadLibraryW(_: *const u16) -> HANDLE {
    core::ptr::dangling_mut()
}

#[unsafe(no_mangle)]
extern "system" fn FreeLibrary(_: HANDLE) -> i32 {
    UNLOADS.set(UNLOADS.get() + 1);
    // Ensure the wrapper captures the open error before unloading the DLL.
    unsafe { SetLastError(5) };
    1
}

#[unsafe(no_mangle)]
extern "system" fn GetProcAddressW(_: HANDLE, name: *const u16) -> *mut c_void {
    fn is_export(name: *const u16, expected: &str) -> bool {
        expected
            .encode_utf16()
            .chain([0])
            .enumerate()
            .all(|(index, unit)| {
                // SAFETY: comparison stops at the first mismatch or the terminator.
                unsafe { *name.add(index) == unit }
            })
    }

    if is_export(name, "CertOpenStore") {
        open as *mut c_void
    } else if is_export(name, "CertCloseStore") {
        close as *mut c_void
    } else {
        // The store operations are resolved eagerly but never invoked here.
        unused_export as *mut c_void
    }
}

extern "system" fn unused_export() {
    unreachable!("unexpected native call in store-open fixture");
}

extern "system" fn open(
    provider: *const u8,
    encoding: u32,
    crypt: HCRYPTPROV,
    flags: u32,
    parameter: *const c_void,
) -> HANDLE {
    assert_eq!((provider as usize, encoding, crypt), (10, 0, 0));
    // SAFETY: the live, terminated name supplied by this test is WinceTest.
    let name = unsafe { core::slice::from_raw_parts(parameter.cast::<u16>(), 10) };
    assert!(
        name.iter()
            .copied()
            .eq("WinceTest".encode_utf16().chain([0]))
    );
    OPENS.with_borrow_mut(|calls| calls.push(flags));
    let native = match (flags, CREATED.get()) {
        (0x12000, false) => {
            CREATED.set(true);
            0
        }
        (0x12000, true) => 183,
        (0x14000 | 0x1c000, true) => 0,
        (0x14000 | 0x1c000, false) => 2,
        _ => unreachable!("unexpected CertOpenStore flags {flags:#x}"),
    };
    unsafe { SetLastError(native) };
    if native == 0 {
        core::ptr::dangling_mut()
    } else {
        core::ptr::null_mut()
    }
}

extern "system" fn close(handle: HANDLE, flags: u32) -> i32 {
    assert_eq!(handle, core::ptr::dangling_mut());
    assert_eq!(flags, 0);
    CLOSES.set(CLOSES.get() + 1);
    1
}

#[test]
fn existing_and_create_modes_are_separate_and_keep_native_errors() {
    let name = WideCString::new("WinceTest").unwrap();
    let location = Location::CurrentUser;

    let missing = CertStore::system(&name, location, Access::ReadWrite)
        .err()
        .unwrap();
    assert_eq!(missing.kind(), ErrorKind::NotFound);
    assert_eq!(missing.raw_os_error(), Some(2));
    assert_eq!(missing.location(), Some(location));
    assert_eq!(missing.store_name(), Some("WinceTest"));
    assert_eq!(
        missing.to_string(),
        "open existing system store (CertOpenStore) for current-user/\"WinceTest\": NotFound (native 0x00000002)"
    );
    assert!(!CREATED.get());

    CertStore::create_system(&name, location)
        .unwrap()
        .close()
        .unwrap();
    let duplicate = CertStore::create_system(&name, location).err().unwrap();
    assert_eq!(duplicate.kind(), ErrorKind::AlreadyExists);
    assert_eq!(duplicate.raw_os_error(), Some(183));
    let mut read_only = CertStore::system(&name, location, Access::ReadOnly).unwrap();
    let denied = read_only.add_der(&[1]).unwrap_err();
    assert_eq!(denied.kind(), ErrorKind::PermissionDenied);
    assert_eq!(denied.store_name(), Some("WinceTest"));
    assert_eq!(denied.raw_os_error(), None);
    drop(read_only);
    assert_eq!(CLOSES.get(), 2);
    assert_eq!(UNLOADS.get(), 4);
    OPENS.with_borrow(|calls| assert_eq!(calls, &[0x14000, 0x12000, 0x12000, 0x1c000]));
}

#[test]
fn invalid_local_names_are_rejected_before_native_open() {
    for name in ["", r"remote\WinceTest"] {
        let name_wide = WideCString::new(name).unwrap();
        let error = CertStore::create_system(&name_wide, Location::CurrentUser)
            .err()
            .unwrap();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        assert_eq!(error.store_name(), Some(name));
        assert_eq!(error.raw_os_error(), None);
    }
    OPENS.with_borrow(|calls| assert!(calls.is_empty()));
    assert_eq!(UNLOADS.get(), 0);
}
