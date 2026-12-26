use super::{Thread, local};
use crate::{
    io::{Error, ErrorKind, Result},
    sync::{Mutex, OnceLock},
};
use alloc::{
    boxed::Box,
    string::String,
    sync::{Arc, Weak},
    vec::Vec,
};
use core::{marker::PhantomData, ptr::null_mut};
use wince_sys::{coredll::CloseHandle, thread::*, types::*};

struct Native(HANDLE);
// Thread handles permit concurrent waits. The final owner closes exactly
// once, never during a wait. Closing a running thread handle detaches it.
unsafe impl Send for Native {}
unsafe impl Sync for Native {}
impl Native {
    fn wait(&self, ms: u32) -> Result<bool> {
        // SAFETY: self keeps the handle open across the wait.
        match unsafe { WaitForSingleObject(self.0, ms) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT if ms != INFINITE => Ok(false),
            WAIT_FAILED => Err(Error::last_os_error()),
            _ => Err(ErrorKind::Other.into()),
        }
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        // SAFETY: last owner of a successful CreateThread handle.
        unsafe { CloseHandle(self.0) };
    }
}

struct Packet<T> {
    thread: Thread,
    // Publish once with release/acquire. Mutex makes a Send-only result
    // shareable without exposing &T. Extraction never initializes its CE lock.
    result: OnceLock<Mutex<T>>,
}
impl<T> Packet<T> {
    fn take(self: Arc<Self>) -> Result<T> {
        // After the signaled wait the worker has released its sole clone.
        Arc::try_unwrap(self)
            .ok()
            .and_then(|p| p.result.into_inner())
            .ok_or(Error::from(ErrorKind::Other))?
            .into_inner()
    }
}

/// Dropping detaches. Panic aborts the process, so join reports CE errors.
pub struct JoinHandle<T> {
    native: Arc<Native>,
    packet: Arc<Packet<T>>,
}
impl<T> JoinHandle<T> {
    pub fn thread(&self) -> &Thread {
        &self.packet.thread
    }
    pub fn is_finished(&self) -> bool {
        self.native.wait(0).expect("thread status wait failed")
    }
    pub fn join(self) -> Result<T> {
        self.native.wait(INFINITE)?;
        self.packet.take()
    }
}

struct Start<F, T> {
    run: F,
    packet: Arc<Packet<T>>,
    slot: u32,
}

// Preserve the incoming stack, r4 and return state. r0 carries the context
// through the alignment fix and the DWORD result back to CE.
#[cfg(target_arch = "arm")]
#[unsafe(naked)]
unsafe extern "system" fn trampoline<F: FnOnce() -> T, T>(_: LPVOID) -> DWORD {
    core::arch::naked_asm!(
        "push {{r4, lr}}",
        "mov r4, sp",
        "bic r12, r4, #7",
        "mov sp, r12",
        "bl {body}",
        "mov sp, r4",
        "pop {{r4, lr}}",
        "bx lr",
        body = sym run::<F, T>,
    )
}

#[cfg(not(target_arch = "arm"))]
use run as trampoline;

unsafe extern "system" fn run<F: FnOnce() -> T, T>(p: LPVOID) -> DWORD {
    // SAFETY: one successful creation transfers this exact box to one worker.
    let Start { run, packet, slot } = *unsafe { Box::from_raw(p.cast::<Start<F, T>>()) };
    local::worker(slot, packet.thread.clone(), move || {
        let value = run();
        assert!(packet.result.set(Mutex::new(value)).is_ok());
        drop(packet);
    });
    0
}

#[derive(Default, Debug)]
pub struct Builder {
    name: Option<String>,
    stack: usize,
}
impl Builder {
    pub fn new() -> Self {
        Self::default()
    }
    /// Rust metadata only. Spawn rejects embedded NUL.
    pub fn name(mut self, name: String) -> Self {
        self.name = Some(name);
        self
    }
    /// Request a CE stack reservation in bytes. Zero selects the image
    /// default. Actual granularity and limits are ROM-dependent. Reject
    /// requests that cannot round up to 64 KiB within a DWORD.
    pub fn stack_size(mut self, size: usize) -> Self {
        self.stack = size;
        self
    }

    pub fn spawn<F, T>(self, f: F) -> Result<JoinHandle<T>>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        // SAFETY: no borrowed data can expire while detached.
        unsafe { self.start(f) }
    }

    // SAFETY: caller must guarantee F and T remain valid until native exit,
    // including if the returned handle is dropped or forgotten.
    unsafe fn start<F: FnOnce() -> T + Send, T: Send>(self, run: F) -> Result<JoinHandle<T>> {
        if self.name.as_ref().is_some_and(|s| s.contains('\0'))
            || self.stack > u32::MAX as usize - 65535
        {
            return Err(ErrorKind::InvalidInput.into());
        }
        let slot = local::index()?;
        let packet = Arc::new(Packet {
            thread: Thread::new(self.name),
            result: OnceLock::new(),
        });
        let context = Box::into_raw(Box::new(Start {
            run,
            packet: packet.clone(),
            slot,
        }));
        let flags = if self.stack == 0 {
            0
        } else {
            STACK_SIZE_PARAM_IS_A_RESERVATION
        };
        // SAFETY: optional arguments are null. The callback matches the
        // context type and may take ownership before CreateThread returns.
        let handle = unsafe {
            CreateThread(
                null_mut(),
                self.stack as DWORD,
                Some(trampoline::<F, T>),
                context.cast(),
                flags,
                null_mut(),
            )
        };
        if handle.is_null() {
            let error = Error::last_os_error();
            // SAFETY: no worker started. Reclaim closure and packet reference.
            unsafe { drop(Box::from_raw(context)) };
            return Err(error);
        }
        Ok(JoinHandle {
            native: Arc::new(Native(handle)),
            packet,
        })
    }

    pub fn spawn_scoped<'scope, 'env, F, T>(
        self,
        scope: &'scope Scope<'scope, 'env>,
        f: F,
    ) -> Result<ScopedJoinHandle<'scope, T>>
    where
        F: FnOnce() -> T + Send + 'scope,
        T: Send + 'scope,
    {
        // SAFETY: register before returning to the spawning scope participant.
        // The parent cannot finish draining until this participant returns.
        // Failure after creation panics (process abort, never unwinds).
        let handle = unsafe { self.start(f) }?;
        let native = Arc::downgrade(&handle.native);
        scope.workers.lock().unwrap().push(handle.native);
        Ok(ScopedJoinHandle {
            native,
            packet: handle.packet,
            workers: &scope.workers,
            lifetime: PhantomData,
        })
    }
}

pub fn try_spawn<F: FnOnce() -> T + Send + 'static, T: Send + 'static>(
    f: F,
) -> Result<JoinHandle<T>> {
    Builder::new().spawn(f)
}
pub fn spawn<F: FnOnce() -> T + Send + 'static, T: Send + 'static>(f: F) -> JoinHandle<T> {
    try_spawn(f).expect("Failed to spawn thread")
}

/// Invariance prevents shortening the scope to borrow a callback-local value.
pub struct Scope<'scope, 'env: 'scope> {
    workers: Mutex<Vec<Arc<Native>>>,
    lifetime: PhantomData<(&'scope mut &'scope (), &'env mut &'env ())>,
}
pub struct ScopedJoinHandle<'scope, T> {
    native: Weak<Native>,
    workers: &'scope Mutex<Vec<Arc<Native>>>,
    packet: Arc<Packet<T>>,
    lifetime: PhantomData<&'scope mut &'scope ()>,
}

/// Join every worker, including nested spawns and forgotten handles.
/// An unconfirmed wait aborts the process before any borrow can expire.
pub fn scope<'env, F, T>(f: F) -> T
where
    F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> T,
{
    let scope = Scope {
        workers: Mutex::new(Vec::new()),
        lifetime: PhantomData,
    };
    let result = f(&scope);
    loop {
        // Never hold the list lock while waiting. A worker can spawn again.
        let next = scope.workers.lock().unwrap().pop();
        let Some(native) = next else { break };
        native
            .wait(INFINITE)
            .expect("cannot confirm scoped worker exit");
    }
    result
}
impl<'scope, 'env> Scope<'scope, 'env> {
    pub fn spawn<F, T>(&'scope self, f: F) -> ScopedJoinHandle<'scope, T>
    where
        F: FnOnce() -> T + Send + 'scope,
        T: Send + 'scope,
    {
        Builder::new()
            .spawn_scoped(self, f)
            .expect("Failed to spawn scoped thread")
    }
}
impl<T> ScopedJoinHandle<'_, T> {
    pub fn thread(&self) -> &Thread {
        &self.packet.thread
    }
    pub fn is_finished(&self) -> bool {
        self.native
            .upgrade()
            .is_none_or(|n| n.wait(0).expect("thread status wait failed"))
    }
    pub fn join(self) -> Result<T> {
        // The scope releases its strong reference only after a successful wait.
        if let Some(native) = self.native.upgrade() {
            native.wait(INFINITE)?;
            // Release promptly even in a long-lived scope. The draining
            // parent may already hold this handle outside the registry.
            self.workers.lock()?.retain(|n| !Arc::ptr_eq(n, &native));
        }
        self.packet.take()
    }
}
