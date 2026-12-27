use crate::{
    cases::CASES,
    native::{self, Owned},
    protocol::*,
};
use alloc::{format, string::String};
use core::{
    ffi::c_void,
    fmt::{self, Write},
    panic::PanicInfo,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};

const _: () = assert!(wince_runtime::PANIC_EXIT == 101);

static CHANNEL: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

// Avoid allocator, formatting arbitrary panic payloads, and locks even on a
// worker panic. Preserve UTF-8 boundaries and a mandatory terminal newline.
struct Line {
    bytes: [u8; 768],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for ch in s.chars() {
            let ch = if ch.is_control() { ' ' } else { ch };
            if self.len + ch.len_utf8() >= self.bytes.len() {
                break;
            }
            self.len += ch.encode_utf8(&mut self.bytes[self.len..]).len();
        }
        Ok(())
    }
}

fn send(kind: &str, error: Option<u32>, message: fmt::Arguments<'_>) -> bool {
    let h = CHANNEL.swap(ptr::null_mut(), Ordering::AcqRel);
    if h.is_null() {
        return false;
    }
    // SAFETY: single atomic transfer from Owned::into_raw below, never reused.
    let mut file = unsafe { Owned::from_raw(h) };
    let mut line = Line {
        bytes: [0; 768],
        len: 0,
    };
    let _ = write!(line, "{kind} ");
    if let Some(code) = error {
        let _ = write!(line, "{code} ");
    } else {
        let _ = line.write_str("- ");
    }
    let _ = line.write_fmt(message);
    line.bytes[line.len] = b'\n';
    let written = file.event(&line.bytes[..=line.len]);
    file.close().is_ok() && written.is_ok()
}

fn panic_record(info: &PanicInfo<'_>) {
    let text = info.message().as_str().unwrap_or("dynamic panic");
    if let Some(loc) = info.location() {
        send("panic", None, format_args!("{loc} {text}"));
    } else {
        send("panic", None, format_args!("{text}"));
    }
}

fn finish(kind: &str, code: u32, error: Option<u32>, msg: fmt::Arguments<'_>) -> ! {
    wince_runtime::exit(if send(kind, error, msg) {
        code
    } else {
        IO_ERROR
    })
}

pub fn io_failure(error: wince::io::Error, detail: fmt::Arguments<'_>) -> ! {
    finish("fail", 1, error.raw_os_error().map(|n| n as u32), detail)
}

#[track_caller]
pub fn fail(message: &str) -> ! {
    finish(
        "fail",
        1,
        None,
        format_args!("{} {message}", core::panic::Location::caller()),
    )
}

#[track_caller]
pub fn mismatch(expression: &str, values: fmt::Arguments<'_>) -> ! {
    finish(
        "fail",
        1,
        None,
        format_args!("{} {expression}: {values}", core::panic::Location::caller()),
    )
}

pub fn infrastructure(error: Option<u32>, what: &str) -> ! {
    finish(
        "infrastructure_error",
        IO_ERROR,
        error,
        format_args!("{what}"),
    )
}

pub fn directory(exe: &str, run: &str) -> String {
    let (parent, _) = exe.rsplit_once('\\').unwrap();
    format!(r"{parent}\wt-{run}")
}

pub fn result_path(root: &str, number: u32) -> String {
    format!(r"{root}\{number}.result")
}

pub fn run(attempt: Attempt<'_>) -> ! {
    let Some(case) = CASES.iter().find(|c| c.id == attempt.id) else {
        wince_runtime::exit(REJECTED)
    };
    let exe = native::executable().unwrap_or_else(|_| wince_runtime::exit(IO_ERROR));
    let root = directory(&exe, attempt.run);
    let mut file = Owned::create(&result_path(&root, attempt.number))
        .unwrap_or_else(|_| wince_runtime::exit(IO_ERROR));
    if file.event(attempt.header().as_bytes()).is_err() {
        wince_runtime::exit(IO_ERROR)
    }
    CHANNEL.store(file.into_raw(), Ordering::Release);
    wince_runtime::set_panic_reporter(panic_record);
    install_filter();

    let scratch = format!(r"{root}\s{}", attempt.number);
    let storage = case.module() == "fs"
        || case.id == "process.invalid.v1"
        || (case.module() == "io"
            && !matches!(
                case.id,
                "io.partial_read.v1"
                    | "io.partial_write.v1"
                    | "io.zero_capacity.v1"
                    | "io.errors.v1"
                    | "io.cursor.v1"
                    | "io.adapters.v1"
                    | "io.streams.v1"
                    | "io.vectored.v1"
                    | "io.line_writer.v1"
                    | "io.recovery.v1"
            ));
    if storage && let Err(code) = native::create_dir(&scratch) {
        infrastructure(Some(code), "exclusive scratch creation");
    }

    let result = (case.test)(&scratch);
    // Only the child that created this empty subtree can remove it. On
    // abnormal exit leave it for inspection, never scavenge on a later run.
    if storage
        && result.is_ok()
        && let Err(e) = wince::fs::remove_dir_all(scratch.as_str())
    {
        infrastructure(e.raw_os_error().map(|n| n as u32), "scratch cleanup");
    }
    let note = match result {
        Ok(note) => note,
        Err(e) => io_failure(e, format_args!("{e}")),
    };
    finish("pass", 0, None, format_args!("{note}"))
}

pub fn wrong_exit() -> ! {
    finish("pass", 42, None, format_args!(""))
}
pub fn malformed() -> ! {
    finish("invalid", 0, None, format_args!("bad result"))
}
pub fn skip() -> ! {
    finish("skip", 77, None, format_args!("intentional skip"))
}

// Some CE import libraries omit this API. Resolve it only on ROMs exporting
// the exact symbol. Never guess a fault from an exception-like exit DWORD.
fn install_filter() {
    use wince_sys::{
        env::GetProcAddressW, process::SetUnhandledExceptionFilter, window::GetModuleHandleW,
    };
    let module: alloc::vec::Vec<_> = "coredll.dll\0".encode_utf16().collect();
    let name: alloc::vec::Vec<_> = "SetUnhandledExceptionFilter\0".encode_utf16().collect();
    // SAFETY: NUL-terminated inputs, COREDLL is borrowed for process life.
    // The filter and returned function use the winbase.h system signatures.
    unsafe {
        let handle = GetModuleHandleW(module.as_ptr());
        if !handle.is_null() {
            let address = GetProcAddressW(handle, name.as_ptr());
            if !address.is_null() {
                let install =
                    core::mem::transmute::<*mut c_void, SetUnhandledExceptionFilter>(address);
                install(Some(exception));
            }
        }
    }
}

#[cfg(target_arch = "arm")]
#[unsafe(naked)]
pub(crate) unsafe extern "system" fn exception(
    _: *const wince_sys::process::EXCEPTION_POINTERS,
) -> i32 {
    wince_runtime::arm_callback!(exception_body)
}

#[cfg(not(target_arch = "arm"))]
use exception_body as exception;

unsafe extern "system" fn exception_body(
    info: *const wince_sys::process::EXCEPTION_POINTERS,
) -> i32 {
    // SAFETY: CE lends the pointers through this callback. Only read the
    // ExceptionCode prefix of EXCEPTION_RECORD. Return CONTINUE_SEARCH if absent.
    if let Some(info) = unsafe { info.as_ref() }
        && !info.ExceptionRecord.is_null()
    {
        let code = unsafe { info.ExceptionRecord.read() };
        finish(
            "crash",
            code,
            Some(code),
            format_args!("unhandled exception {code:#x}"),
        )
    }
    0
}
