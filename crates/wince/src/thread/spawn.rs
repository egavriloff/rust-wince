use alloc::boxed::Box;
use alloc::sync::Arc;
use core::cell::UnsafeCell;
use core::ptr::null_mut;

use crate::io::{Error, ErrorKind, Result};
use wince_sys::coredll::CloseHandle;
use wince_sys::thread::*;
use wince_sys::types::*;

struct Packet<T> {
    result: UnsafeCell<Option<T>>,
}

// The result is written by the worker and read only after joining.
unsafe impl<T: Send> Sync for Packet<T> {}

pub struct JoinHandle<T> {
    handle: HANDLE,
    packet: Arc<Packet<T>>,
}

unsafe impl<T: Send> Send for JoinHandle<T> {}
unsafe impl<T: Send> Sync for JoinHandle<T> {}

impl<T> JoinHandle<T> {
    pub fn join(self) -> Result<T> {
        let status = unsafe { WaitForSingleObject(self.handle, INFINITE) };

        match status {
            WAIT_OBJECT_0 => {}
            WAIT_FAILED => return Err(Error::last_os_error()),
            _ => return Err(ErrorKind::Other.into()),
        }

        unsafe { (*self.packet.result.get()).take() }.ok_or_else(|| ErrorKind::Other.into())
    }
}

impl<T> Drop for JoinHandle<T> {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle) };
    }
}

unsafe extern "system" fn trampoline<F, T>(parameter: LPVOID) -> DWORD
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let context = unsafe { Box::from_raw(parameter.cast::<(F, Arc<Packet<T>>)>()) };

    let (function, packet) = *context;
    let result = function();

    unsafe {
        *packet.result.get() = Some(result);
    }

    0
}

pub fn try_spawn<F, T>(function: F) -> Result<JoinHandle<T>>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let packet = Arc::new(Packet {
        result: UnsafeCell::new(None),
    });

    let context = Box::into_raw(Box::new((function, Arc::clone(&packet))));

    let handle = unsafe {
        CreateThread(
            null_mut(),
            0,
            Some(trampoline::<F, T>),
            context.cast(),
            0,
            null_mut(),
        )
    };

    if handle.is_null() {
        let error = Error::last_os_error();
        unsafe { drop(Box::from_raw(context)) };
        return Err(error);
    }

    Ok(JoinHandle { handle, packet })
}

pub fn spawn<F, T>(function: F) -> JoinHandle<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    try_spawn(function).expect("Failed to spawn thread")
}
