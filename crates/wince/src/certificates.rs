//! CE public certificate stores. Store membership is a snapshot observation.
//! Windows Mobile installation and execution authorization depend on the ROM
//! security policy, the specific store, and the caller's security role.

use core::ffi::c_void;
use core::ptr::{null, null_mut};

use wince_sys::coredll::SetLastError;
use wince_sys::crypt::*;
use wince_sys::env::{FreeLibrary, GetProcAddressW, LoadLibraryW};
use wince_sys::types::{DWORD, HANDLE};

use crate::ffi::{WideCStr, WideCString};
use crate::io::{Error, ErrorKind, Result};

struct Library(HANDLE);

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: this is our owned loader reference. No functions from it
        // remain in use after the CertStore owning it closes its handle.
        unsafe { FreeLibrary(self.0) };
    }
}

struct Api {
    _library: Library,
    open: CertOpenStore,
    close: CertCloseStore,
    enumerate: CertEnumCertificatesInStore,
    free: CertFreeCertificateContext,
    add: CertAddEncodedCertificateToStore,
}

impl Api {
    fn load() -> Result<Self> {
        let path = WideCString::new(r"\Windows\crypt32.dll").unwrap();
        // SAFETY: path is a terminated UTF-16 string valid through the call.
        let module = unsafe { LoadLibraryW(path.as_ptr()) };
        if module.is_null() {
            return Err(Error::last_os_error());
        }
        let library = Library(module);
        let lookup = |name| {
            let name = WideCString::new(name).unwrap();
            // SAFETY: the module reference and the terminated name are live.
            let address = unsafe { GetProcAddressW(module, name.as_ptr()) };
            if address.is_null() {
                Err(Error::last_os_error())
            } else {
                Ok(address)
            }
        };
        // SAFETY: each checked address is the named CE wincrypt.h export,
        // paired with its exact ABI. The owned module outlives all calls.
        Ok(unsafe {
            Self {
                open: core::mem::transmute::<_, CertOpenStore>(lookup("CertOpenStore")?),
                close: core::mem::transmute::<_, CertCloseStore>(lookup("CertCloseStore")?),
                enumerate: core::mem::transmute::<_, CertEnumCertificatesInStore>(lookup(
                    "CertEnumCertificatesInStore",
                )?),
                free: core::mem::transmute::<_, CertFreeCertificateContext>(lookup(
                    "CertFreeCertificateContext",
                )?),
                add: core::mem::transmute::<_, CertAddEncodedCertificateToStore>(lookup(
                    "CertAddEncodedCertificateToStore",
                )?),
                _library: library,
            }
        })
    }
}

/// CryptoAPI store location. Available locations and store names vary by ROM.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Location {
    CurrentUser,
    LocalMachine,
}

/// Request permission to inspect or explicitly add a public certificate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

/// An owned store handle. Certificate contexts are released before closing it.
pub struct CertStore {
    api: Api,
    handle: HCERTSTORE,
    access: Access,
}

impl CertStore {
    /// Create an isolated store for certificate parsing and enumeration.
    pub fn memory() -> Result<Self> {
        Self::open(CERT_STORE_PROV_MEMORY, 0, null(), Access::ReadWrite)
    }

    /// Open an existing named system store. This requests no store creation.
    /// Access checks and provider availability are determined by the ROM.
    pub fn system(name: &WideCStr, location: Location, access: Access) -> Result<Self> {
        if name.as_slice().is_empty() {
            return Err(ErrorKind::InvalidInput.into());
        }
        let location = match location {
            Location::CurrentUser => CERT_SYSTEM_STORE_CURRENT_USER,
            Location::LocalMachine => CERT_SYSTEM_STORE_LOCAL_MACHINE,
        };
        Self::open(
            CERT_STORE_PROV_SYSTEM_W,
            location | CERT_STORE_OPEN_EXISTING_FLAG,
            name.as_ptr().cast(),
            access,
        )
    }

    fn open(provider: usize, mut flags: DWORD, arg: *const c_void, access: Access) -> Result<Self> {
        let api = Api::load()?;
        if access == Access::ReadOnly {
            flags |= CERT_STORE_READONLY_FLAG;
        }
        // SAFETY: the provider is a documented numeric identifier. It takes
        // null for memory or a live, terminated UTF-16 store name for system.
        let handle = unsafe { (api.open)(provider as *const u8, 0, 0, flags, arg) };
        if handle.is_null() {
            return Err(Error::last_os_error());
        }
        Ok(Self {
            api,
            handle,
            access,
        })
    }

    /// Import one public X.509 DER certificate with ADD_NEW disposition.
    /// A duplicate or policy denial returns the native error without replacing
    /// any existing certificate or properties.
    pub fn add_der(&mut self, der: &[u8]) -> Result<()> {
        if self.access == Access::ReadOnly {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let size = DWORD::try_from(der.len()).map_err(|_| ErrorKind::InvalidInput)?;
        if size == 0 {
            return Err(ErrorKind::InvalidInput.into());
        }
        // SAFETY: the input is live for size bytes. No output context is
        // requested, and CryptoAPI copies the certificate on success.
        let ok = unsafe {
            (self.api.add)(
                self.handle,
                X509_ASN_ENCODING,
                der.as_ptr(),
                size,
                CERT_STORE_ADD_NEW,
                null_mut(),
            )
        };
        if ok == 0 {
            Err(Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Visit each available public certificate as DER, borrowing its bytes
    /// for the callback only. Enumeration errors preserve the native code.
    pub fn for_each_der(&mut self, mut visit: impl FnMut(&[u8])) -> Result<()> {
        self.any_der(|der| {
            visit(der);
            false
        })?;
        Ok(())
    }

    /// Check exact DER membership in this store. Success does not establish a
    /// chain, CAB installation rights, or privileged execution.
    pub fn contains_der(&mut self, expected: &[u8]) -> Result<bool> {
        self.any_der(|der| der == expected)
    }

    fn any_der(&mut self, mut matches: impl FnMut(&[u8]) -> bool) -> Result<bool> {
        let mut context = Context {
            ptr: null(),
            free: self.api.free,
        };
        loop {
            let previous = core::mem::replace(&mut context.ptr, null());
            // SAFETY: the store is live and CE consumes the preceding context
            // on both success and failure. Null starts the enumeration.
            context.ptr = unsafe {
                SetLastError(0);
                (self.api.enumerate)(self.handle, previous)
            };
            if context.ptr.is_null() {
                let error = Error::last_os_error();
                return if error.raw_os_error() == Some(CRYPT_E_NOT_FOUND as i32) {
                    Ok(false)
                } else {
                    Err(error)
                };
            }
            // SAFETY: CryptoAPI returned a live initialized CERT_CONTEXT.
            let cert = unsafe { &*context.ptr };
            let size = cert.cbCertEncoded as usize;
            if cert.pbCertEncoded.is_null() || size == 0 || size > isize::MAX as usize {
                return Err(ErrorKind::InvalidData.into());
            }
            // SAFETY: CE owns size readable bytes for the context lifetime.
            // Rust borrows them only during this callback.
            if matches(unsafe { core::slice::from_raw_parts(cert.pbCertEncoded, size) }) {
                return Ok(true);
            }
        }
    }
}

impl Drop for CertStore {
    fn drop(&mut self) {
        // SAFETY: the handle is owned, all contexts were released, and the
        // module remains loaded through the call.
        unsafe { (self.api.close)(self.handle, 0) };
    }
}

struct Context {
    ptr: PCCERT_CONTEXT,
    free: CertFreeCertificateContext,
}

impl Drop for Context {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: this context is still owned by the enumeration and its
            // module is live. Consumed contexts are cleared before each call.
            unsafe { (self.free)(self.ptr) };
        }
    }
}
