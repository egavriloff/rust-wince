//! Exercise the real certificate wrapper against a minimal CE loader fixture.
use crate::{
    certificates::{Access, CertStore, Location},
    ffi::WideCString,
    io::ErrorKind,
};
use core::ffi::c_void;
use std::cell::{Cell, RefCell};
use wince_sys::{
    coredll::SetLastError,
    crypt::{CERT_CONTEXT, PCCERT_CONTEXT},
    env::HCRYPTPROV,
    types::HANDLE,
};

std::thread_local! {
    static CREATED: Cell<bool> = const { Cell::new(false) };
    static OPENS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static CLOSES: Cell<u32> = const { Cell::new(0) };
    static COMMIT: Cell<Option<u32>> = const { Cell::new(None) };
    static CONTROLS: Cell<u32> = const { Cell::new(0) };
    static PROP_SIZE: Cell<u32> = const { Cell::new(4) };
    static CONTEXT_FREES: Cell<u32> = const { Cell::new(0) };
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
    } else if is_export(name, "CertEnumCertificatesInStore") {
        enumerate as *mut c_void
    } else if is_export(name, "CertFreeCertificateContext") {
        free as *mut c_void
    } else if is_export(name, "CertGetCertificateContextProperty") {
        access_property as *mut c_void
    } else if is_export(name, "CertControlStore") {
        if COMMIT.get().is_none() {
            unsafe { SetLastError(127) };
            core::ptr::null_mut()
        } else {
            control as *mut c_void
        }
    } else {
        // Store add is resolved eagerly but is never invoked by this fixture.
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

extern "system" fn control(handle: HANDLE, flags: u32, kind: u32, parameter: *const c_void) -> i32 {
    assert_eq!(
        (handle, flags, kind, parameter),
        (core::ptr::dangling_mut(), 0, 3, core::ptr::null())
    );
    CONTROLS.set(CONTROLS.get() + 1);
    let status = COMMIT.get().unwrap();
    unsafe { SetLastError(status) };
    i32::from(status == 0)
}

#[test]
fn commit_is_optional_and_preserves_provider_errors() {
    let name = WideCString::new("WinceTest").unwrap();
    let mut store = CertStore::create_system(&name, Location::CurrentUser).unwrap();
    assert_eq!(store.commit().unwrap_err().raw_os_error(), Some(127));
    COMMIT.set(Some(50));
    assert_eq!(store.commit().unwrap_err().raw_os_error(), Some(50));
    COMMIT.set(Some(0));
    store.commit().unwrap();
    store.close().unwrap();

    let mut read_only = CertStore::system(&name, Location::CurrentUser, Access::ReadOnly).unwrap();
    assert_eq!(
        read_only.commit().unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(CONTROLS.get(), 2);
}

static DER_FIXTURE: [u8; 2] = [7, 8];

extern "system" fn enumerate(handle: HANDLE, previous: PCCERT_CONTEXT) -> PCCERT_CONTEXT {
    if !previous.is_null() {
        free(previous);
        unsafe { SetLastError(0x80092004) };
        return core::ptr::null();
    }
    Box::into_raw(Box::new(CERT_CONTEXT {
        dwCertEncodingType: 1,
        pbCertEncoded: DER_FIXTURE.as_ptr(),
        cbCertEncoded: 2,
        pCertInfo: core::ptr::null(),
        hCertStore: handle,
    }))
}

extern "system" fn free(context: PCCERT_CONTEXT) -> i32 {
    // SAFETY: this fixture allocated the context with Box::into_raw.
    unsafe { drop(Box::from_raw(context.cast_mut())) };
    CONTEXT_FREES.set(CONTEXT_FREES.get() + 1);
    1
}

extern "system" fn access_property(
    context: PCCERT_CONTEXT,
    property: u32,
    value: *mut c_void,
    size: *mut u32,
) -> i32 {
    assert!(!context.is_null());
    assert_eq!(property, 14);
    // SAFETY: the tested wrapper supplies a writable DWORD and size.
    unsafe {
        assert_eq!(*size, 4);
        *value.cast::<u32>() = 1;
        *size = PROP_SIZE.get();
    }
    1
}

#[test]
fn access_state_checks_exact_der_and_validates_property_length() {
    let name = WideCString::new("WinceTest").unwrap();
    let mut store = CertStore::create_system(&name, Location::CurrentUser).unwrap();
    assert_eq!(store.access_state_der(&DER_FIXTURE).unwrap(), Some(1));
    assert_eq!(store.access_state_der(&[9]).unwrap(), None);
    PROP_SIZE.set(2);
    assert_eq!(
        store.access_state_der(&DER_FIXTURE).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
    assert_eq!(CONTEXT_FREES.get(), 3);
}
