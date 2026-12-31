use alloc::{format, string::String, vec::Vec};
use core::{ffi::c_void, ptr::null_mut};
use wince::ffi::WideCString;
use wince::io::{Error, ErrorKind};
use wince_sys::coredll::{GetLastError, SetLastError};
use wince_sys::env::{FreeLibrary, GetProcAddressW, LoadLibraryW};
use wince_sys::types::{BOOL, DWORD, HANDLE, LPCWSTR, LPWSTR};
use wince_sys::window::GetModuleHandleW;

use crate::{Result, diagnostic};

struct Module(HANDLE);

impl Module {
    fn load(path: &str) -> Result<Self> {
        let name = WideCString::new(path).ok_or(Error::from(ErrorKind::InvalidInput))?;
        // SAFETY: the terminated system path is live through the call.
        let module = unsafe {
            SetLastError(0);
            LoadLibraryW(name.as_ptr())
        };
        if module.is_null() {
            return Err(format!(
                "LoadLibraryW {path}: {}",
                diagnostic(&Error::last_os_error())
            )
            .into());
        }
        Ok(Self(module))
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: each successful load supplies a single reference.
        unsafe { FreeLibrary(self.0) };
    }
}

fn lookup(module: HANDLE, symbol: &str) -> Result<*mut c_void> {
    let name = WideCString::new(symbol).unwrap();
    // SAFETY: the owning loader reference or borrowed COREDLL remains alive.
    let address = unsafe {
        SetLastError(0);
        GetProcAddressW(module, name.as_ptr())
    };
    if address.is_null() {
        Err(format!(
            "GetProcAddressW {symbol}: {}",
            diagnostic(&Error::last_os_error())
        )
        .into())
    } else {
        Ok(address)
    }
}

type HashCertificate =
    unsafe extern "system" fn(DWORD, DWORD, DWORD, *const u8, DWORD, *mut u8, *mut DWORD) -> BOOL;
type ProcessXml = unsafe extern "system" fn(LPCWSTR, DWORD, *mut LPWSTR) -> i32;
type DeleteArray = unsafe extern "C" fn(*mut c_void);

pub fn sha1(der: &[u8]) -> Result<[u8; 20]> {
    const CALG_SHA1: DWORD = 0x8004;
    let size = DWORD::try_from(der.len()).map_err(|_| Error::from(ErrorKind::InvalidInput))?;
    let module = Module::load(r"\Windows\crypt32.dll")?;
    let address = lookup(module.0, "CryptHashCertificate")?;
    let mut digest = [0u8; 20];
    let mut len = digest.len() as DWORD;
    // SAFETY: the WM6 SDK declares this export with this ABI. Input and
    // output are live for exactly their declared lengths.
    let ok = unsafe {
        let hash = core::mem::transmute::<_, HashCertificate>(address);
        SetLastError(0);
        hash(
            0,
            CALG_SHA1,
            0,
            der.as_ptr(),
            size,
            digest.as_mut_ptr(),
            &mut len,
        )
    };
    if ok == 0 {
        return Err(format!(
            "CryptHashCertificate SHA-1: {}",
            diagnostic(&Error::last_os_error())
        )
        .into());
    }
    if len != digest.len() as DWORD {
        return Err(Error::from(ErrorKind::InvalidData).into());
    }
    Ok(digest)
}

pub struct Response {
    pub hresult: i32,
    pub last_error: u32,
    pub text: Option<String>,
    pub truncated: bool,
}

struct CspOutput {
    data: LPWSTR,
    delete: DeleteArray,
}

impl Drop for CspOutput {
    fn drop(&mut self) {
        if !self.data.is_null() {
            // SAFETY: DMProcessConfigXML returns caller-owned C++ array
            // storage. Resolve the matching CE CRT operator before the call.
            unsafe { (self.delete)(self.data.cast()) };
        }
    }
}

pub fn process(document: &str) -> Result<Response> {
    const CFGFLAG_PROCESS: DWORD = 1;
    const RESPONSE_LIMIT: usize = 64 * 1024;
    let xml = WideCString::new(document).ok_or(Error::from(ErrorKind::InvalidData))?;
    let shell = Module::load(r"\Windows\aygshell.dll")?;
    let name = WideCString::new("coredll.dll").unwrap();
    // SAFETY: name is terminated. The system module handle is borrowed.
    let coredll = unsafe {
        SetLastError(0);
        GetModuleHandleW(name.as_ptr())
    };
    if coredll.is_null() {
        return Err(format!(
            "GetModuleHandleW COREDLL: {}",
            diagnostic(&Error::last_os_error())
        )
        .into());
    }
    let entry = lookup(shell.0, "DMProcessConfigXML")?;
    let release = lookup(coredll, "??_V@YAXPAX@Z")?;
    // SAFETY: these names and signatures match the WM6 SDK's Config
    // Manager API and the 32-bit COREDLL CRT operator delete[](void*).
    let request = unsafe { core::mem::transmute::<_, ProcessXml>(entry) };
    let delete = unsafe { core::mem::transmute::<_, DeleteArray>(release) };
    let mut output = CspOutput {
        data: null_mut(),
        delete,
    };
    // SAFETY: terminated input, writable out slot, live AYGSHELL reference.
    let (hresult, last_error) = unsafe {
        SetLastError(0);
        let status = request(xml.as_ptr(), CFGFLAG_PROCESS, &mut output.data);
        (status, GetLastError())
    };
    if output.data.is_null() {
        return Ok(Response {
            hresult,
            last_error,
            text: None,
            truncated: false,
        });
    }
    let mut units = Vec::new();
    for index in 0..RESPONSE_LIMIT {
        // SAFETY: the owned response is a NUL-terminated WCHAR array.
        // Reading stops at the terminator or the diagnostic size limit.
        let unit = unsafe { *output.data.add(index) };
        if unit == 0 {
            return Ok(Response {
                hresult,
                last_error,
                text: Some(String::from_utf16_lossy(&units)),
                truncated: false,
            });
        }
        units.push(unit);
    }
    Ok(Response {
        hresult,
        last_error,
        text: Some(String::from_utf16_lossy(&units)),
        truncated: true,
    })
}
