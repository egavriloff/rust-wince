use alloc::{format, string::String, vec::Vec};
use core::{fmt::Write as _, ptr::null_mut};
use wince::certificates::{Access, CertStore, Location, system_stores};
use wince::ffi::WideCString;
use wince::io::{Error, ErrorKind, Result};
use wince::path::Path;
use wince_sys::coredll::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, SetLastError};
use wince_sys::env::{FreeLibrary, GetProcAddressW, GetVersionExW, LoadLibraryW, OSVERSIONINFOW};
use wince_sys::types::{FALSE, HANDLE, TRUE};
use wince_sys::window::GetModuleHandleW;

use crate::protocol::{Observation, json_string, number};

pub fn trust() -> Observation {
    let coredll = WideCString::new("coredll.dll").unwrap();
    let name = WideCString::new("CeGetCurrentTrust").unwrap();
    let mut observation = Observation::default();
    // SAFETY: both names are terminated and the module handle is borrowed.
    let module = unsafe {
        SetLastError(0);
        GetModuleHandleW(coredll.as_ptr())
    };
    if module.is_null() {
        observation.trust_error = Some(unsafe { GetLastError() });
        return observation;
    }
    let raw = unsafe {
        SetLastError(0);
        GetProcAddressW(module, name.as_ptr())
    };
    if raw.is_null() {
        observation.trust_error = Some(unsafe { GetLastError() });
    } else {
        // SAFETY: this CE export takes no arguments and returns a DWORD.
        let query = unsafe { core::mem::transmute::<_, unsafe extern "system" fn() -> u32>(raw) };
        observation.trust = Some(unsafe { query() });
    }
    observation
}

/// The absolute path must name the known fixture or an absent control.
pub unsafe fn probe(path: &WideCString, call_exports: bool, obs: &mut Observation) {
    // SAFETY: the passed fixture path is terminated and lives through the call.
    let module = unsafe {
        SetLastError(0);
        LoadLibraryW(path.as_ptr())
    };
    if module.is_null() {
        obs.load_error = Some(unsafe { GetLastError() });
        return;
    }
    // The missing-file control never calls exports, even if a ROM resolves it.
    if call_exports {
        let marker = WideCString::new("WinceSigningMarker").unwrap();
        let missing = WideCString::new("WinceSigningMissing").unwrap();
        // SAFETY: the names are terminated and the owned module is live.
        let address = unsafe {
            SetLastError(0);
            GetProcAddressW(module, marker.as_ptr())
        };
        if address.is_null() {
            obs.marker_error = Some(unsafe { GetLastError() });
        } else {
            // SAFETY: the known fixture's zero-argument ARM export returns u32.
            let function =
                unsafe { core::mem::transmute::<_, unsafe extern "system" fn() -> u32>(address) };
            obs.marker = Some(unsafe { function() });
        }
        let address = unsafe {
            SetLastError(0);
            GetProcAddressW(module, missing.as_ptr())
        };
        if address.is_null() {
            obs.missing_export_error = Some(unsafe { GetLastError() });
        }
    }
    // SAFETY: release exactly the reference returned by successful LoadLibraryW.
    let released = unsafe {
        SetLastError(0);
        FreeLibrary(module)
    };
    if released == FALSE {
        obs.free_error = Some(unsafe { GetLastError() });
    }
}

pub struct Guard(HANDLE);
impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: this is an owned event reference closed once.
        unsafe { CloseHandle(self.0) };
    }
}

pub fn guard() -> Result<Guard> {
    let name = WideCString::new("rust-wince-execution-trust-v1").unwrap();
    // SAFETY: the terminated name lives through the call. A named event
    // tracks the lifetime of the only active supervisor on this device.
    let (handle, error) = unsafe {
        SetLastError(0);
        let handle = wince_sys::sync::CreateEventW(null_mut(), TRUE, FALSE, name.as_ptr());
        (handle, GetLastError())
    };
    if handle.is_null() {
        return Err(Error::from_raw_os_error(error as i32));
    }
    let guard = Guard(handle);
    if error == ERROR_ALREADY_EXISTS {
        return Err(ErrorKind::AlreadyExists.into());
    }
    Ok(guard)
}

pub fn ce_version() -> (String, String) {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: core::mem::size_of::<OSVERSIONINFOW>() as u32,
        dwMajorVersion: 0,
        dwMinorVersion: 0,
        dwBuildNumber: 0,
        dwPlatformId: 0,
        szCSDVersion: [0; 128],
    };
    // SAFETY: initialized writable CE version structure with the exact size.
    if unsafe { GetVersionExW(&mut info) } == FALSE {
        let error = code(&Error::last_os_error());
        return (
            format!("\"native_error\":{}", number(error)),
            format!("GetVersionExW error {error:?}"),
        );
    }
    let end = info
        .szCSDVersion
        .iter()
        .position(|&n| n == 0)
        .unwrap_or(info.szCSDVersion.len());
    let service = String::from_utf16_lossy(&info.szCSDVersion[..end]);
    let (major, minor, build, platform) = (
        info.dwMajorVersion,
        info.dwMinorVersion,
        info.dwBuildNumber,
        info.dwPlatformId,
    );
    (
        format!(
            "\"major\":{major},\"minor\":{minor},\"build\":{build},\"platform_id\":{platform},\"service\":{}",
            json_string(&service)
        ),
        format!("CE {major}.{minor}.{build}, platform {platform}, {service}"),
    )
}

pub fn code(error: &Error) -> Option<u32> {
    error.raw_os_error().map(|value| value as u32)
}

fn cert_error(error: wince::certificates::Error) -> (String, String) {
    (
        format!(
            "\"error\":{},\"native_error\":{}",
            json_string(&format!("{error}")),
            number(error.raw_os_error().map(|value| value as u32))
        ),
        format!("{error}"),
    )
}

pub fn store_names(location: Location) -> (String, String) {
    match system_stores(location) {
        Ok(stores) => {
            let names: Vec<_> = stores
                .iter()
                .map(|store| String::from_utf16_lossy(store.as_slice()))
                .collect();
            let encoded: Vec<_> = names.iter().map(|name| json_string(name)).collect();
            (
                format!("\"names\":[{}]", encoded.join(",")),
                names.join(", "),
            )
        }
        Err(error) => cert_error(error),
    }
}

pub fn store(
    location: Location,
    name: &str,
    ca: Option<&[u8]>,
    leaf: Option<&[u8]>,
) -> (String, String) {
    let query = || {
        let wide = WideCString::new(name).unwrap();
        let mut store = CertStore::system(&wide, location, Access::ReadOnly)?;
        let (mut count, mut ca_match, mut leaf_match) = (0, false, false);
        store.for_each_der(|der| {
            count += 1;
            ca_match |= ca == Some(der);
            leaf_match |= leaf == Some(der);
        })?;
        let ca_match = ca.map(|_| ca_match);
        let leaf_match = leaf.map(|_| leaf_match);
        let flag = |value| match value {
            Some(true) => "true",
            Some(false) => "false",
            None => "null",
        };
        Ok((
            format!(
                "\"count\":{count},\"exact_ca_der\":{},\"exact_leaf_der\":{}",
                flag(ca_match),
                flag(leaf_match)
            ),
            format!("{count} certificates; exact CA {ca_match:?}, exact leaf {leaf_match:?}"),
        ))
    };
    query().unwrap_or_else(cert_error)
}

pub fn policy() -> (String, String) {
    use wince_sys::coredll::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW};
    let path = WideCString::new(r"Security\Policies\Policies").unwrap();
    let mut key = null_mut();
    // SAFETY: borrowed HKLM, terminated fixed path, and writable handle.
    // CE RegOpenKeyEx reserves the options and access arguments as zero.
    let open = unsafe { RegOpenKeyExW(0x8000_0002usize as HANDLE, path.as_ptr(), 0, 0, &mut key) };
    if open != 0 || key.is_null() {
        return (
            format!("\"open_status\":{open},\"values\":null"),
            format!("policy open returned {open}, values unavailable"),
        );
    }
    let mut json = String::from("\"open_status\":0,\"values\":[");
    let mut text = String::new();
    for (index, id) in [4097, 4101, 4102, 4122, 4123].into_iter().enumerate() {
        let name = WideCString::new(&format!("{id:08x}")).unwrap();
        let (mut ty, mut size, mut value) = (0u32, 4u32, 0u32);
        // SAFETY: live key, terminated name, and a writable four-byte buffer
        // whose input length matches its size. CE returns the status directly.
        let status = unsafe {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                null_mut(),
                &mut ty,
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        };
        let observed = (status == 0 && ty == 4 && size == 4).then_some(value);
        if index != 0 {
            json.push(',');
        }
        let _ = write!(
            json,
            "{{\"id\":{id},\"value\":{},\"status\":{status},\"type\":{ty},\"size\":{size}}}",
            number(observed)
        );
        let _ = write!(text, " {id}={observed:?} (status {status})");
    }
    // SAFETY: RegOpenKeyExW returned one owned registry key.
    let close = unsafe { RegCloseKey(key) };
    let _ = write!(json, "],\"close_status\":{close}");
    let _ = write!(text, " close status {close}");
    (json, text)
}

pub fn wide(path: &Path) -> Result<WideCString> {
    WideCString::from_vec(path.as_os_str().encode_wide().collect())
        .ok_or(ErrorKind::InvalidInput.into())
}
