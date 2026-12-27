use core::panic::PanicInfo;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};
use wince_sys::coredll::Sleep;
use wince_sys::process::{GetCurrentProcess, TerminateProcess};

pub const PANIC_EXIT: u32 = 101;

type Reporter = fn(&PanicInfo<'_>);
static REPORTER: AtomicPtr<()> = AtomicPtr::new(ptr::null_mut());

/// Install a one-shot, process-wide diagnostic callback before starting workers.
/// Must not allocate, lock, unwind or format arbitrary user values. A second
/// panic can terminate the process before the first diagnostic is complete.
pub fn set_panic_reporter(report: Reporter) {
    REPORTER.store(report as *mut (), Ordering::Release);
}

/// CE's ExitProcess is an inline TerminateProcess on a pseudo-handle.
/// Never resume user code, even when the OS rejects or defers termination.
pub fn exit(code: u32) -> ! {
    loop {
        // SAFETY: pseudo-handle refers to this process and needs no release.
        unsafe {
            TerminateProcess(GetCurrentProcess(), code);
            Sleep(1000);
        }
    }
}

#[cfg(target_arch = "arm")]
#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    let report = REPORTER.swap(ptr::null_mut(), Ordering::AcqRel);
    if !report.is_null() {
        // SAFETY: only static function pointers of this exact type are stored.
        // On ARM32 code/data pointers have the same size, including state bit.
        let report = unsafe { core::mem::transmute::<*mut (), Reporter>(report) };
        report(info);
    }
    exit(PANIC_EXIT)
}
