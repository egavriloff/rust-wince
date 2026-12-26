//! Hash builders for CE collections. No guarantee of cryptographic randomness.
#![allow(deprecated)] // core exposes keyed SipHash-2-4 through this stable type.
use core::fmt;
use core::hash::SipHasher;
pub use core::hash::{BuildHasher, BuildHasherDefault, Hash, Hasher};

/// Deterministic when constructed directly. Hash values are not a storage format.
#[derive(Clone, Debug, Default)]
pub struct DefaultHasher(SipHasher);
impl DefaultHasher {
    pub fn new() -> Self {
        Self(SipHasher::new())
    }
}
impl Hasher for DefaultHasher {
    fn finish(&self) -> u64 {
        self.0.finish()
    }
    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes)
    }
}

/// Keyed SipHash builder. On provider failure, new() uses a predictable
/// counter. Use try_new() to reject that fallback for untrusted keys.
#[derive(Clone)]
pub struct RandomState([u64; 2]);
impl RandomState {
    pub fn new() -> Self {
        Self::with_fallback(Self::try_new())
    }
    fn with_fallback(seed: Option<Self>) -> Self {
        use core::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(1);
        seed.unwrap_or_else(|| Self([NEXT.fetch_add(1, Ordering::Relaxed) as u64, 0]))
    }
    /// CE extension. None if provider discovery, acquisition, generation
    /// or release failed. Success says nothing about ROM entropy quality.
    pub fn try_new() -> Option<Self> {
        #[cfg(test)]
        return None;
        #[cfg(not(test))]
        provider()?.seed()
    }
}
impl Default for RandomState {
    fn default() -> Self {
        Self::new()
    }
}
impl fmt::Debug for RandomState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RandomState").finish_non_exhaustive()
    }
}
impl BuildHasher for RandomState {
    type Hasher = DefaultHasher;
    fn build_hasher(&self) -> DefaultHasher {
        DefaultHasher(SipHasher::new_with_keys(self.0[0], self.0[1]))
    }
}

use wince_sys::env::*;
struct Provider {
    acquire: CryptAcquireContextW,
    generate: CryptGenRandom,
    release: CryptReleaseContext,
}
impl Provider {
    fn seed(&self) -> Option<RandomState> {
        use core::ptr::null;
        let mut handle = 0;
        let mut keys = [0u64; 2];
        // SAFETY: provider functions have wincrypt.h signatures. Default
        // ephemeral context, live writable outputs, no retained pointers.
        // Release exactly once after successful acquisition, even on failure.
        unsafe {
            if (self.acquire)(
                &mut handle,
                null(),
                null(),
                PROV_RSA_FULL,
                CRYPT_VERIFYCONTEXT,
            ) == 0
            {
                return None;
            }
            let ok = (self.generate)(handle, 16, keys.as_mut_ptr().cast());
            let closed = (self.release)(handle, 0);
            (ok != 0 && closed != 0).then_some(RandomState(keys))
        }
    }
}
#[cfg(not(test))]
fn provider() -> Option<Provider> {
    use core::{ffi::c_void, mem::transmute, ptr::NonNull};
    use wince_sys::window::GetModuleHandleW;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<alloc::vec::Vec<_>>();
    // SAFETY: terminated names live through each call. Our imports keep
    // COREDLL loaded. Each checked address matches the named CE ABI alias.
    unsafe {
        let module = GetModuleHandleW(wide("coredll.dll").as_ptr());
        if module.is_null() {
            return None;
        }
        let lookup =
            |s| NonNull::new(GetProcAddressW(module, wide(s).as_ptr())).map(NonNull::as_ptr);
        Some(Provider {
            acquire: transmute::<*mut c_void, CryptAcquireContextW>(lookup(
                "CryptAcquireContextW",
            )?),
            generate: transmute::<*mut c_void, CryptGenRandom>(lookup("CryptGenRandom")?),
            release: transmute::<*mut c_void, CryptReleaseContext>(lookup("CryptReleaseContext")?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
    static RELEASES: AtomicU32 = AtomicU32::new(0);

    unsafe extern "system" fn acquire(
        out: *mut u32,
        _: *const u16,
        _: *const u16,
        _: u32,
        _: u32,
    ) -> i32 {
        // SAFETY: seed passes a writable provider slot.
        unsafe { out.write(7) };
        1
    }
    unsafe extern "system" fn fail_acquire(
        _: *mut u32,
        _: *const u16,
        _: *const u16,
        _: u32,
        _: u32,
    ) -> i32 {
        0
    }
    unsafe extern "system" fn fail_generate(_: u32, _: u32, _: *mut u8) -> i32 {
        0
    }
    unsafe extern "system" fn generate(handle: u32, n: u32, out: *mut u8) -> i32 {
        if handle != 7 || n != 16 {
            return 0;
        }
        // SAFETY: seed supplies two initialized u64s.
        unsafe { out.write_bytes(3, 16) };
        1
    }
    unsafe extern "system" fn release(handle: u32, flags: u32) -> i32 {
        RELEASES.fetch_add(1, Relaxed);
        (handle == 7 && flags == 0) as i32
    }
    unsafe extern "system" fn fail_release(_: u32, _: u32) -> i32 {
        0
    }

    #[test]
    fn provider_cleanup_and_fallback() {
        let mut p = Provider {
            acquire: fail_acquire,
            generate: fail_generate,
            release,
        };
        assert!(p.seed().is_none());
        assert_eq!(RELEASES.load(Relaxed), 0);
        p.acquire = acquire;
        assert!(p.seed().is_none());
        assert_eq!(RELEASES.load(Relaxed), 1);
        p.generate = generate;
        assert_eq!(p.seed().unwrap().0, [u64::from_ne_bytes([3; 8]); 2]);
        assert_eq!(RELEASES.load(Relaxed), 2);
        p.release = fail_release;
        assert!(p.seed().is_none());
        assert_ne!(
            RandomState::with_fallback(None).0,
            RandomState::with_fallback(None).0
        );
    }
}
