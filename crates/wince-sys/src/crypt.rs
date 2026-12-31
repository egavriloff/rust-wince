//! Windows CE CryptoAPI declarations for dynamic lookup in CRYPT32.
use core::ffi::c_void;

use crate::env::HCRYPTPROV;
use crate::types::*;

pub type HCERTSTORE = HANDLE;
pub type PCCERT_CONTEXT = *const CERT_CONTEXT;

#[repr(C)]
pub struct CERT_CONTEXT {
    pub dwCertEncodingType: DWORD,
    pub pbCertEncoded: *const BYTE,
    pub cbCertEncoded: DWORD,
    pub pCertInfo: *const c_void,
    pub hCertStore: HCERTSTORE,
}

pub const X509_ASN_ENCODING: DWORD = 1;
pub const CERT_STORE_PROV_MEMORY: usize = 2;
pub const CERT_STORE_PROV_SYSTEM_W: usize = 10;
pub const CERT_STORE_CREATE_NEW_FLAG: DWORD = 0x2000;
pub const CERT_STORE_OPEN_EXISTING_FLAG: DWORD = 0x4000;
pub const CERT_STORE_READONLY_FLAG: DWORD = 0x8000;
pub const CERT_SYSTEM_STORE_CURRENT_USER: DWORD = 0x0001_0000;
pub const CERT_SYSTEM_STORE_LOCAL_MACHINE: DWORD = 0x0002_0000;
pub const CERT_STORE_CTRL_COMMIT: DWORD = 3;
pub const CERT_ACCESS_STATE_PROP_ID: DWORD = 14;
pub const CERT_ACCESS_STATE_WRITE_PERSIST_FLAG: DWORD = 1;
pub const CERT_STORE_ADD_NEW: DWORD = 1;
pub const CRYPT_E_NOT_FOUND: DWORD = 0x8009_2004;

pub type CertOpenStore =
    unsafe extern "system" fn(*const u8, DWORD, HCRYPTPROV, DWORD, LPCVOID) -> HCERTSTORE;
pub type CertGetCertificateContextProperty =
    unsafe extern "system" fn(PCCERT_CONTEXT, DWORD, LPVOID, *mut DWORD) -> BOOL;
pub type CertControlStore = unsafe extern "system" fn(HCERTSTORE, DWORD, DWORD, LPCVOID) -> BOOL;
pub type CertCloseStore = unsafe extern "system" fn(HCERTSTORE, DWORD) -> BOOL;
pub type CertEnumCertificatesInStore =
    unsafe extern "system" fn(HCERTSTORE, PCCERT_CONTEXT) -> PCCERT_CONTEXT;
pub type CertFreeCertificateContext = unsafe extern "system" fn(PCCERT_CONTEXT) -> BOOL;
pub type CertAddEncodedCertificateToStore = unsafe extern "system" fn(
    HCERTSTORE,
    DWORD,
    *const BYTE,
    DWORD,
    DWORD,
    *mut PCCERT_CONTEXT,
) -> BOOL;

#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<CERT_CONTEXT>() == 20 && align_of::<CERT_CONTEXT>() == 4);
    assert!(offset_of!(CERT_CONTEXT, dwCertEncodingType) == 0);
    assert!(offset_of!(CERT_CONTEXT, pbCertEncoded) == 4);
    assert!(offset_of!(CERT_CONTEXT, cbCertEncoded) == 8);
    assert!(offset_of!(CERT_CONTEXT, pCertInfo) == 12);
    assert!(offset_of!(CERT_CONTEXT, hCertStore) == 16);
};

pub const CERT_NAME_SIMPLE_DISPLAY_TYPE: DWORD = 4;
pub const CERT_NAME_ISSUER_FLAG: DWORD = 1;
pub type CertGetNameStringW =
    unsafe extern "system" fn(PCCERT_CONTEXT, DWORD, DWORD, LPVOID, LPWSTR, DWORD) -> DWORD;
pub type CertDeleteCertificateFromStore = unsafe extern "system" fn(PCCERT_CONTEXT) -> BOOL;
pub type CertEnumSystemStoreCallback =
    unsafe extern "system" fn(LPCVOID, DWORD, LPVOID, LPVOID, LPVOID) -> BOOL;
pub type CertEnumSystemStore =
    unsafe extern "system" fn(DWORD, LPVOID, LPVOID, CertEnumSystemStoreCallback) -> BOOL;
