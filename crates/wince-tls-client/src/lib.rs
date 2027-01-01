//! Single-threaded Rust bindings for the wince-tls.dll v1 C ABI.
#![no_std]

use core::{ffi::c_void, fmt, marker::PhantomData, mem, ptr, slice, str};
use wince::ffi::WideCString;
use wince::fs::{File, OpenOptions};
use wince::io::{self, ErrorKind};
use wince::path::{Path, PathBuf};
use wince_sys::coredll::{FILE_SHARE_READ, GetLastError};
use wince_sys::env::{FreeLibrary, GetModuleFileNameW, GetProcAddressW, LoadLibraryW};
use wince_sys::window::HINSTANCE;

pub const ABI_VERSION: u32 = 1;
pub const INSTALLED_DLL: &str = r"\Windows\wince-tls.dll";
pub const INSTALLED_CA: &str = r"\Program Files\WinCERuntime\ca-bundle.pem";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuntimeVersion(u32);

impl fmt::Display for RuntimeVersion {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "{}.{}.{}",
            self.0 >> 16,
            (self.0 >> 8) & 255,
            self.0 & 255
        )
    }
}
pub const CERTIFICATE_ERROR: i32 = -5;
pub const EXPIRED: u32 = 1;
pub const HOSTNAME_MISMATCH: u32 = 4;
pub const UNTRUSTED_CA: u32 = 8;
const BUFFER_MAX: usize = 1024 * 1024;

#[repr(u32)]
#[derive(Clone, Copy)]
pub enum Mode {
    Client = 1,
    Server = 2,
}

#[repr(u32)]
#[derive(Clone, Copy)]
pub enum Protocol {
    Both = 0,
    Tls12 = 12,
    Tls13 = 13,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Detail {
    backend_code: i32,
    os_error: u32,
    verify_flags: u32,
    message: [u8; 160],
}

impl Detail {
    const EMPTY: Self = Self {
        backend_code: 0,
        os_error: 0,
        verify_flags: 0,
        message: [0; 160],
    };
}

#[derive(Clone, Copy)]
pub struct Error {
    pub status: i32,
    detail: Detail,
}

impl Error {
    pub fn backend_code(&self) -> i32 {
        self.detail.backend_code
    }

    pub fn os_error(&self) -> u32 {
        self.detail.os_error
    }

    pub fn verify_flags(&self) -> u32 {
        self.detail.verify_flags
    }

    pub fn message(&self) -> &str {
        text(&self.detail.message)
    }

    fn invalid() -> Self {
        Self {
            status: -1,
            detail: Detail::EMPTY,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "status={} backend={} os={} verify=0x{:08x} {}",
            self.status,
            self.backend_code(),
            self.os_error(),
            self.verify_flags(),
            self.message()
        )
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, out)
    }
}

fn text(bytes: &[u8]) -> &str {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    str::from_utf8(&bytes[..len]).unwrap_or("<non-UTF-8>")
}

/// Mbed TLS heap payload bytes, excluding allocator metadata and caller buffers.
#[repr(C)]
#[derive(Default, Debug)]
pub struct MemoryUsage {
    pub live_bytes: u32,
    pub peak_bytes: u32,
}

#[repr(C)]
pub struct ConnectionInfo {
    pub protocol: u32,
    pub cipher_suite: u32,
    pub verify_flags: u32,
    peer_verified: u32,
    cipher_name: [u8; 64],
}

impl ConnectionInfo {
    pub fn peer_verified(&self) -> bool {
        self.peer_verified == 1
    }

    pub fn cipher_name(&self) -> &str {
        text(&self.cipher_name)
    }
}

type Ctx = *mut c_void;
type Status = unsafe extern "C" fn(*mut Detail) -> i32;
type ContextStatus = unsafe extern "C" fn(Ctx, *mut Detail) -> i32;
type Data = unsafe extern "C" fn(Ctx, *const u8, u32, *mut Detail) -> i32;
type Version = unsafe extern "C" fn() -> u32;
type GetApi = unsafe extern "C" fn(u32) -> *const Api;

#[repr(C)]
struct Io {
    user: *mut c_void,
    send: unsafe extern "C" fn(*mut c_void, *const u8, u32, *mut u32) -> i32,
    recv: unsafe extern "C" fn(*mut c_void, *mut u8, u32, *mut u32) -> i32,
}

#[repr(C)]
struct Api {
    size: u32,
    initialize: Status,
    shutdown: Status,
    entropy_check: Status,
    self_test: Status,
    create: unsafe extern "C" fn(u32, u32, *mut Ctx, *mut Detail) -> i32,
    destroy: unsafe extern "C" fn(Ctx),
    load_ca: Data,
    load_identity: unsafe extern "C" fn(Ctx, *const u8, u32, *const u8, u32, *mut Detail) -> i32,
    set_hostname: Data,
    attach: unsafe extern "C" fn(Ctx, *const Io, *mut Detail) -> i32,
    handshake: ContextStatus,
    read: unsafe extern "C" fn(Ctx, *mut u8, u32, *mut u32, *mut Detail) -> i32,
    write: unsafe extern "C" fn(Ctx, *const u8, u32, *mut u32, *mut Detail) -> i32,
    close_notify: ContextStatus,
    info: unsafe extern "C" fn(Ctx, *mut ConnectionInfo, *mut Detail) -> i32,
    verify_certificate:
        unsafe extern "C" fn(*const u8, u32, *const u8, u32, *const u8, u32, *mut Detail) -> i32,
    memory_usage: unsafe extern "C" fn(*mut MemoryUsage, *mut Detail) -> i32,
}

const _: () = {
    assert!(mem::size_of::<Detail>() == 172);
    assert!(mem::size_of::<ConnectionInfo>() == 80);
    #[cfg(target_pointer_width = "32")]
    {
        assert!(mem::size_of::<Api>() == 72);
        assert!(mem::size_of::<Io>() == 12);
    }
};

#[derive(Debug)]
pub enum LoadError {
    Path,
    File(io::Error),
    NotInstalled,
    Load(u32),
    ModulePath,
    WrongModule(PathBuf),
    RuntimeVersion,
    Missing(&'static str, u32),
    Version(u32),
    Table,
    Unload(u32),
}

impl fmt::Display for LoadError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path => out.write_str("TLS needs an absolute CE DLL path"),
            Self::File(error) => write!(out, "Cannot access TLS DLL ({error})"),
            Self::NotInstalled => out.write_str("Install WinCERuntime.cab on the device"),
            Self::Load(code) => write!(out, "Cannot load TLS DLL (CE error {code})"),
            Self::ModulePath => out.write_str("CE did not report a complete TLS DLL path"),
            Self::WrongModule(path) => write!(out, "CE returned an unexpected TLS DLL at {path}"),
            Self::Missing(name, code) => write!(out, "TLS DLL is missing {name} (CE error {code})"),
            Self::Version(actual) => {
                write!(out, "Incompatible TLS ABI {actual}; expected {ABI_VERSION}")
            }
            Self::Table => out.write_str("Invalid TLS ABI 1 function table"),
            Self::RuntimeVersion => out.write_str("Invalid WinCE Runtime version"),
            Self::Unload(code) => write!(out, "Cannot unload TLS DLL (CE error {code})"),
        }
    }
}

pub struct Module {
    handle: HINSTANCE,
    path: PathBuf,
    _file: Option<File>,
}

impl Module {
    /// Open the shared TLS DLL installed by WinCERuntime.cab.
    pub fn open_installed() -> Result<Self, LoadError> {
        let path = Path::new(INSTALLED_DLL);
        // Keep the installed DLL open for shared reads while it is in use.
        // On CE this denies write access and deletion, including by installers.
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
            .map_err(|error| {
                if error.kind() == ErrorKind::NotFound {
                    LoadError::NotInstalled
                } else {
                    LoadError::File(error)
                }
            })?;
        // SAFETY: this fixed system path is reserved for the trusted package.
        let mut module = unsafe { Self::open(path) }?;
        module._file = Some(file);
        Ok(module)
    }

    /// The full path reported by CE for the loaded module.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read the version from the loaded image, including a module already in memory.
    /// Older portable ABI 1 builds may lack this additive export.
    pub fn runtime_version(&self) -> Result<Option<RuntimeVersion>, LoadError> {
        let address = match self.symbol("WinceRuntimeVersion") {
            Err(LoadError::Missing(..)) => return Ok(None),
            result => result?,
        };
        // SAFETY: trusted companion export with the documented discovery signature.
        let version = unsafe { mem::transmute::<*mut c_void, Version>(address)() };
        if version == 0 {
            return Err(LoadError::RuntimeVersion);
        }
        Ok(Some(RuntimeVersion(version)))
    }

    /// Load a trusted wince-tls companion DLL by absolute path.
    ///
    /// # Safety
    /// The caller must trust both the binary and the directory used to resolve
    /// it. If it advertises ABI v1, it must implement the v1 C contract.
    pub unsafe fn open(path: &Path) -> Result<Self, LoadError> {
        if !path.is_absolute() {
            return Err(LoadError::Path);
        }
        let name = WideCString::from_vec(path.as_os_str().encode_wide().collect())
            .ok_or(LoadError::Path)?;
        let metadata = wince::fs::metadata(path).map_err(LoadError::File)?;
        if !metadata.is_file() {
            return Err(LoadError::Path);
        }
        // SAFETY: name is terminated and lives through the call.
        let module = unsafe { LoadLibraryW(name.as_ptr()) };
        if module.is_null() {
            return Err(LoadError::Load(unsafe { GetLastError() }));
        }
        let mut module = Self {
            handle: module,
            path: PathBuf::new(),
            _file: None,
        };
        let mut output = [0u16; 260];
        // SAFETY: a live loader reference and an exclusive writable UTF-16 buffer.
        let len =
            unsafe { GetModuleFileNameW(module.handle, output.as_mut_ptr(), output.len() as u32) }
                as usize;
        if len == 0 || len >= output.len() || output[len] != 0 || output[..len].contains(&0) {
            return Err(LoadError::ModulePath);
        }
        module.path = PathBuf::from(wince::ffi::OsString::from_wide(&output[..len]));
        // CE paths are case insensitive. Refuse an alias to another loaded image.
        let fold = |unit: u16| match unit {
            65..=90 => unit + 32,
            _ => unit,
        };
        if !path
            .as_os_str()
            .encode_wide()
            .map(fold)
            .eq(output[..len].iter().copied().map(fold))
        {
            return Err(LoadError::WrongModule(mem::take(&mut module.path)));
        }
        Ok(module)
    }

    pub fn resolve(&self) -> Result<Exports<'_>, LoadError> {
        let version = self.symbol("WinceTlsVersion")?;
        let get_api = self.symbol("WinceTlsGetApi")?;
        // SAFETY: Module::open requires the exact trusted export signatures.
        Ok(unsafe {
            Exports {
                version: mem::transmute::<*mut c_void, Version>(version),
                get_api: mem::transmute::<*mut c_void, GetApi>(get_api),
                _module: self,
            }
        })
    }

    fn symbol(&self, name: &'static str) -> Result<*mut c_void, LoadError> {
        let wide = WideCString::new(name).ok_or(LoadError::Path)?;
        // SAFETY: owned live loader reference and terminated UTF-16 name.
        let address = unsafe { GetProcAddressW(self.handle, wide.as_ptr()) };
        if address.is_null() {
            return Err(LoadError::Missing(name, unsafe { GetLastError() }));
        }
        Ok(address)
    }

    pub fn unload(mut self) -> Result<(), LoadError> {
        let handle = mem::replace(&mut self.handle, ptr::null_mut());
        // SAFETY: no outstanding exports or contexts can borrow self here.
        if unsafe { FreeLibrary(handle) } == 0 {
            return Err(LoadError::Unload(unsafe { GetLastError() }));
        }
        Ok(())
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: this is the owned reference and no exports remain borrowed.
            unsafe { FreeLibrary(self.handle) };
        }
    }
}

pub struct Exports<'module> {
    version: Version,
    get_api: GetApi,
    _module: &'module Module,
}

impl Exports<'_> {
    pub fn check_abi(&self) -> Result<Checked<'_>, LoadError> {
        // SAFETY: resolved trusted ABI discovery functions, with DLL alive.
        let actual = unsafe { (self.version)() };
        check_version(actual)?;
        let table = unsafe { (self.get_api)(ABI_VERSION) };
        // SAFETY: the trusted discovery function returns a live table or null.
        unsafe { check_table(table) }.map(Checked)
    }
}

fn check_version(actual: u32) -> Result<(), LoadError> {
    if actual == ABI_VERSION {
        Ok(())
    } else {
        Err(LoadError::Version(actual))
    }
}

// The discovery contract supplies an immutable table, with at least the size
// field readable on non-null results. The caller keeps its module alive.
unsafe fn check_table<'module>(table: *const Api) -> Result<&'module Api, LoadError> {
    if table.is_null() || !table.is_aligned() {
        return Err(LoadError::Table);
    }
    // SAFETY: checked alignment and the discovery contract above.
    if unsafe { table.cast::<u32>().read() } as usize != mem::size_of::<Api>() {
        return Err(LoadError::Table);
    }
    // Inspect the function pointers as raw values before forming an Api
    // reference, whose fields require non-null function pointers.
    let start = mem::offset_of!(Api, initialize);
    let count = (mem::size_of::<Api>() - start) / mem::size_of::<*const c_void>();
    // SAFETY: ABI 1 advertises a full table of this size and layout.
    let slots =
        unsafe { slice::from_raw_parts(table.byte_add(start).cast::<*const c_void>(), count) };
    if slots.iter().any(|slot| slot.is_null()) {
        return Err(LoadError::Table);
    }
    // SAFETY: the trusted ABI supplies the signatures, and every slot is non-null.
    Ok(unsafe { &*table })
}

pub struct Checked<'a>(&'a Api);

impl Checked<'_> {
    pub fn initialize(&self) -> Result<Runtime<'_>, Error> {
        // SAFETY: table is validated and live. The DLL arbitrates the sole runtime.
        call(|err| unsafe { (self.0.initialize)(err) })?;
        Ok(Runtime {
            api: self.0,
            active: true,
            _thread: PhantomData,
        })
    }
}

pub struct Runtime<'a> {
    api: &'a Api,
    active: bool,
    _thread: PhantomData<*mut ()>,
}

impl Runtime<'_> {
    pub fn entropy_check(&self) -> Result<(), Error> {
        // SAFETY: live, thread-bound runtime and writable error output.
        call(|err| unsafe { (self.api.entropy_check)(err) })
    }

    pub fn memory_usage(&self) -> Result<MemoryUsage, Error> {
        let mut usage = MemoryUsage::default();
        // SAFETY: live, thread-bound runtime and exclusive output storage.
        call(|err| unsafe { (self.api.memory_usage)(&mut usage, err) })?;
        Ok(usage)
    }

    pub fn self_test(&self) -> Result<(), Error> {
        // SAFETY: live, thread-bound runtime and writable error output.
        call(|err| unsafe { (self.api.self_test)(err) })
    }

    /// Check a supplied certificate chain against explicit trust and DNS name.
    pub fn verify_certificate(&self, ca: &[u8], chain: &[u8], host: &str) -> Result<(), Error> {
        let (ca_len, chain_len, host_len) = (length(ca)?, length(chain)?, length(host.as_bytes())?);
        // SAFETY: immutable nonempty input ranges and exclusive error output.
        call(|err| unsafe {
            (self.api.verify_certificate)(
                ca.as_ptr(),
                ca_len,
                chain.as_ptr(),
                chain_len,
                host.as_ptr(),
                host_len,
                err,
            )
        })
    }

    pub fn create(&self, mode: Mode, protocol: Protocol) -> Result<Context<'_>, Error> {
        let mut ctx = ptr::null_mut();
        // SAFETY: live runtime, valid enum values and exclusive output buffers.
        call(|err| unsafe { (self.api.create)(mode as u32, protocol as u32, &mut ctx, err) })?;
        if ctx.is_null() {
            return Err(Error::invalid());
        }
        Ok(Context {
            api: self.api,
            ctx,
            _runtime: PhantomData,
        })
    }

    pub fn shutdown(mut self) -> Result<(), Error> {
        self.active = false;
        // SAFETY: contexts borrow self and have been released before shutdown.
        call(|err| unsafe { (self.api.shutdown)(err) })
    }
}

impl Drop for Runtime<'_> {
    fn drop(&mut self) {
        if self.active {
            // SAFETY: contexts borrow self and have been released before drop.
            let _ = call(|err| unsafe { (self.api.shutdown)(err) });
        }
    }
}

pub struct Context<'a> {
    api: &'a Api,
    ctx: Ctx,
    _runtime: PhantomData<&'a Runtime<'a>>,
}

impl<'a> Context<'a> {
    pub fn load_ca(&mut self, data: &[u8]) -> Result<(), Error> {
        self.set(self.api.load_ca, data)
    }

    pub fn set_hostname(&mut self, hostname: &str) -> Result<(), Error> {
        self.set(self.api.set_hostname, hostname.as_bytes())
    }

    fn set(&mut self, function: Data, data: &[u8]) -> Result<(), Error> {
        let n = length(data)?;
        // SAFETY: owned context and an immutable input range valid through the call.
        call(|err| unsafe { function(self.ctx, data.as_ptr(), n, err) })
    }

    pub fn load_identity(&mut self, chain: &[u8], key: &[u8]) -> Result<(), Error> {
        let (chain_len, key_len) = (length(chain)?, length(key)?);
        // SAFETY: owned context and immutable chain and key ranges.
        call(|err| unsafe {
            (self.api.load_identity)(
                self.ctx,
                chain.as_ptr(),
                chain_len,
                key.as_ptr(),
                key_len,
                err,
            )
        })
    }

    pub fn attach<'io, T: Transport>(
        self,
        transport: &'io mut T,
    ) -> Result<Session<'a, 'io, T>, Error> {
        let io = Io {
            user: ptr::from_mut(transport).cast(),
            send: send::<T>,
            recv: recv::<T>,
        };
        // SAFETY: the DLL copies the table. The user pointer borrows transport
        // exclusively for the session even when the session itself moves.
        call(|err| unsafe { (self.api.attach)(self.ctx, &io, err) })?;
        Ok(Session {
            context: self,
            _transport: PhantomData,
        })
    }
}

impl Drop for Context<'_> {
    fn drop(&mut self) {
        // SAFETY: sole owner of this context. Destruction does not invoke I/O.
        unsafe { (self.api.destroy)(self.ctx) };
    }
}

#[derive(Clone, Copy, Debug)]
pub enum TransportError {
    Io(u32),
    Timeout(u32),
}

/// Blocking or deadline-bounded byte transport.
///
/// # Safety
/// Callbacks must not unwind, re-enter this DLL, or keep references to its
/// buffers. A successful send must make progress. Receive returns 0 at EOF.
pub unsafe trait Transport {
    fn send(&mut self, bytes: &[u8]) -> Result<usize, TransportError>;
    fn recv(&mut self, bytes: &mut [u8]) -> Result<usize, TransportError>;
}

unsafe extern "C" fn send<T: Transport>(
    user: *mut c_void,
    bytes: *const u8,
    n: u32,
    os: *mut u32,
) -> i32 {
    if n == 0 {
        return 0;
    }
    // SAFETY: synchronous callbacks get a live, exclusively borrowed
    // transport and valid backend storage under the v1 contract.
    let result = unsafe { (&mut *user.cast::<T>()).send(slice::from_raw_parts(bytes, n as usize)) };
    // SAFETY: v1 supplies a writable out parameter per call.
    unsafe { callback_result(result, n, os) }
}

unsafe extern "C" fn recv<T: Transport>(
    user: *mut c_void,
    bytes: *mut u8,
    n: u32,
    os: *mut u32,
) -> i32 {
    if n == 0 {
        return 0;
    }
    // SAFETY: synchronous callbacks get live, disjoint transport and buffer.
    let result = unsafe {
        // Safe Read implementations may inspect the original output bytes.
        bytes.write_bytes(0, n as usize);
        (&mut *user.cast::<T>()).recv(slice::from_raw_parts_mut(bytes, n as usize))
    };
    // SAFETY: v1 supplies a writable out parameter per call.
    unsafe { callback_result(result, n, os) }
}

unsafe fn callback_result(result: Result<usize, TransportError>, n: u32, os: *mut u32) -> i32 {
    let (rc, error) = match result {
        Ok(count) if count <= n as usize => (count as i32, 0),
        Ok(_) => (-1, 0),
        Err(TransportError::Io(error)) => (-1, error),
        Err(TransportError::Timeout(error)) => (-2, error),
    };
    // SAFETY: v1 supplies the initialized writable output for the callback.
    unsafe { os.write(error) };
    rc
}

pub struct Session<'a, 'io, T> {
    context: Context<'a>,
    _transport: PhantomData<&'io mut T>,
}

impl<T> Session<'_, '_, T> {
    pub fn handshake(&mut self) -> Result<(), Error> {
        self.status(self.context.api.handshake)
    }

    pub fn close_notify(&mut self) -> Result<(), Error> {
        self.status(self.context.api.close_notify)
    }

    fn status(&mut self, function: ContextStatus) -> Result<(), Error> {
        // SAFETY: owned context, live transport and writable error output.
        call(|err| unsafe { function(self.context.ctx, err) })
    }

    pub fn info(&self) -> Result<ConnectionInfo, Error> {
        let mut info = ConnectionInfo {
            protocol: 0,
            cipher_suite: 0,
            verify_flags: 0,
            peer_verified: 0,
            cipher_name: [0; 64],
        };
        // SAFETY: owned context and exclusive output storage.
        call(|err| unsafe { (self.context.api.info)(self.context.ctx, &mut info, err) })?;
        Ok(info)
    }

    /// Read plaintext. Zero with a nonempty buffer means peer close_notify.
    pub fn read(&mut self, data: &mut [u8]) -> Result<usize, Error> {
        let n = length(data)?;
        let mut count = 0;
        // SAFETY: live context and exclusive writable output ranges.
        call(|err| unsafe {
            (self.context.api.read)(self.context.ctx, data.as_mut_ptr(), n, &mut count, err)
        })?;
        bounded_count(count, n)
    }

    pub fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        let n = length(data)?;
        let mut count = 0;
        // SAFETY: live context with immutable input and disjoint output storage.
        call(|err| unsafe {
            (self.context.api.write)(self.context.ctx, data.as_ptr(), n, &mut count, err)
        })?;
        if count == 0 {
            return Err(Error::invalid());
        }
        bounded_count(count, n)
    }
}

fn length(data: &[u8]) -> Result<u32, Error> {
    if data.is_empty() || data.len() > BUFFER_MAX {
        return Err(Error::invalid());
    }
    Ok(data.len() as u32)
}

fn bounded_count(count: u32, max: u32) -> Result<usize, Error> {
    if count > max {
        return Err(Error::invalid());
    }
    Ok(count as usize)
}

fn call(f: impl FnOnce(*mut Detail) -> i32) -> Result<(), Error> {
    let mut detail = Detail::EMPTY;
    match f(&mut detail) {
        0 => Ok(()),
        status => Err(Error { status, detail }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::ToString;

    extern crate std;

    #[test]
    fn rejects_incompatible_abi() {
        assert!(check_version(1).is_ok());
        assert!(matches!(check_version(2), Err(LoadError::Version(2))));
    }

    #[test]
    fn rejects_missing_or_null_table_entries() {
        assert!(matches!(
            unsafe { check_table(ptr::null()) },
            Err(LoadError::Table)
        ));
        let mut slots = [ptr::null::<c_void>(); 18];
        let table = slots.as_mut_ptr().cast::<Api>();
        // SAFETY: the backing array has the full ABI size and pointer alignment.
        unsafe { table.cast::<u32>().write(mem::size_of::<Api>() as u32) };
        assert!(matches!(
            unsafe { check_table(table) },
            Err(LoadError::Table)
        ));
    }

    #[test]
    fn displays_runtime_version() {
        assert_eq!(RuntimeVersion(0x0001_0203).to_string(), "1.2.3");
    }
}
