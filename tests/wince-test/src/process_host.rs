//! Scripted process handles, isolated per host test thread.
use crate::{io::ErrorKind, process::Command};
use std::{cell::RefCell, time::Duration};
use wince_sys::{process::PROCESS_INFORMATION, thread::*, types::*};

#[derive(Default)]
struct Calls {
    fail_spawn: bool,
    missing: bool,
    fail_close: usize,
    waits: Vec<u32>,
    result: u32,
    fail_status: bool,
    kills: usize,
    closed: Vec<usize>,
}
thread_local! {static CALLS:RefCell<Calls>=RefCell::default();}
fn calls<T>(f: impl FnOnce(&mut Calls) -> T) -> T {
    CALLS.with_borrow_mut(f)
}
fn failure() -> i32 {
    // SAFETY: host fixture supplies the per-thread error slot.
    unsafe { wince_sys::coredll::SetLastError(5) };
    FALSE
}
pub fn close(h: HANDLE) -> i32 {
    calls(|c| {
        c.closed.push(h as usize);
        if c.fail_close == h as usize {
            failure()
        } else {
            TRUE
        }
    })
}
#[unsafe(no_mangle)]
unsafe extern "system" fn CreateProcessW(
    _: LPCWSTR,
    _: LPWSTR,
    _: LPVOID,
    _: LPVOID,
    _: BOOL,
    _: DWORD,
    _: LPVOID,
    _: LPCWSTR,
    _: LPVOID,
    out: *mut PROCESS_INFORMATION,
) -> BOOL {
    calls(|c| {
        if c.fail_spawn {
            return failure();
        }
        // SAFETY: Command::spawn passes a writable PROCESS_INFORMATION.
        unsafe {
            out.write(PROCESS_INFORMATION {
                hThread: 1 as HANDLE,
                hProcess: if c.missing {
                    INVALID_HANDLE_VALUE
                } else {
                    2 as HANDLE
                },
                dwProcessId: 10,
                dwThreadId: 11,
            })
        }
        TRUE
    })
}
#[unsafe(no_mangle)]
extern "system" fn WaitForSingleObject(_: HANDLE, ms: u32) -> u32 {
    calls(|c| {
        c.waits.push(ms);
        if c.result == WAIT_FAILED {
            failure();
        }
        c.result
    })
}
#[unsafe(no_mangle)]
unsafe extern "system" fn GetExitCodeProcess(_: HANDLE, out: *mut u32) -> BOOL {
    if calls(|c| c.fail_status) {
        return failure();
    }
    // SAFETY: Child passes a writable DWORD.
    unsafe { out.write(259) }
    TRUE
}
#[unsafe(no_mangle)]
extern "system" fn TerminateProcess(_: HANDLE, _: u32) -> BOOL {
    calls(|c| c.kills += 1);
    failure()
}

#[test]
fn bounded_and_cached() {
    let mut child = Command::new("x").spawn().unwrap();
    calls(|c| c.result = WAIT_TIMEOUT);
    assert_eq!(child.wait_timeout(Duration::from_nanos(1)).unwrap(), None);
    assert_eq!(
        child.wait_timeout(Duration::MAX).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(child.kill().unwrap_err().raw_os_error(), Some(5));
    calls(|c| c.result = WAIT_FAILED);
    assert_eq!(child.try_wait().unwrap_err().raw_os_error(), Some(5));
    calls(|c| {
        c.result = WAIT_OBJECT_0;
        c.fail_status = true
    });
    assert_eq!(child.try_wait().unwrap_err().raw_os_error(), Some(5));
    calls(|c| c.fail_status = false);
    let status = child.wait().unwrap();
    assert_eq!(status.into_raw(), 259);
    assert_eq!(child.try_wait().unwrap(), Some(status));
    child.kill().unwrap();
    child.close().unwrap();
    calls(|c| {
        assert_eq!(c.waits, [1, 0, 0, 0, 0, INFINITE]);
        assert_eq!(c.kills, 1);
        assert_eq!(c.closed, [1, 2]);
    });
}

#[test]
fn ownership_failures() {
    let mut cmd = Command::new("x");
    calls(|c| c.fail_spawn = true);
    assert_eq!(cmd.spawn().unwrap_err().raw_os_error(), Some(5));
    calls(|c| {
        c.fail_spawn = false;
        c.missing = true
    });
    assert_eq!(cmd.spawn().unwrap_err().kind(), ErrorKind::InvalidData);
    for handle in [1, 2] {
        calls(|c| {
            c.missing = false;
            c.fail_close = handle
        });
        assert_eq!(
            cmd.spawn().unwrap().close().unwrap_err().raw_os_error(),
            Some(5)
        );
    }
    drop(cmd.spawn().unwrap());
    calls(|c| {
        assert_eq!(c.closed, [1, 1, 2, 1, 2, 1, 2]);
        assert_eq!(c.kills, 0);
        assert!(c.waits.is_empty());
    })
}
