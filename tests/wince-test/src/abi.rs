//! Each probe runs in its own supervised process. No user interaction.
use core::{
    mem::MaybeUninit,
    ptr::{null, null_mut},
};
use wince::io::{Error, Result};
use wince_sys::{coredll::CloseHandle, thread::*, types::*, window::*};

// Encode only SP mod 8 and the incoming return-state bit in the journal.
// A high bit catches accidental truncation or BOOL conversion.
const MARK: u32 = 0x8765_4320;
fn observation(sp: usize, lr: usize) -> u32 {
    super::stack_alignment();
    assert_eq!(sp & 3, 0);
    MARK | (sp as u32 & 4) | (lr as u32 & 1)
}

fn note(code: u32) -> &'static str {
    match code ^ MARK {
        0 => "incoming SP mod 8 = 0, ARM return",
        1 => "incoming SP mod 8 = 0, Thumb return",
        4 => "incoming SP mod 8 = 4, ARM return",
        5 => "incoming SP mod 8 = 4, Thumb return",
        _ => crate::child::mismatch("callback return", format_args!("{code:#x}")),
    }
}

#[unsafe(naked)]
unsafe extern "system" fn worker(_: LPVOID) -> DWORD {
    wince_runtime::arm_callback!(worker_body)
}

// Only r0 is supplied by CE. The three unused register slots are ignored.
unsafe extern "system" fn worker_body(
    arg: LPVOID,
    _: MaybeUninit<usize>,
    _: MaybeUninit<usize>,
    _: MaybeUninit<usize>,
    sp: usize,
    lr: usize,
) -> DWORD {
    assert_eq!(arg as usize, 0x1234);
    observation(sp, lr)
}

pub fn thread_entry() -> Result<&'static str> {
    // SAFETY: static code, opaque integer token never dereferenced. No worker
    // borrows caller storage, even if a native wait fails.
    unsafe {
        let handle = CreateThread(
            null_mut(),
            0,
            Some(worker),
            0x1234usize as LPVOID,
            0,
            null_mut(),
        );
        if handle.is_null() {
            return Err(Error::last_os_error());
        }
        let mut code = 0;
        let result = match WaitForSingleObject(handle, 5000) {
            WAIT_OBJECT_0 => check(GetExitCodeThread(handle, &mut code)),
            WAIT_FAILED => Err(Error::last_os_error()),
            WAIT_TIMEOUT => Err(wince::io::ErrorKind::TimedOut.into()),
            _ => Err(wince::io::ErrorKind::Other.into()),
        };
        let closed = check(CloseHandle(handle));
        result?;
        closed?;
        Ok(note(code))
    }
}
fn check(ok: BOOL) -> Result<()> {
    if ok == FALSE {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}

const OUTER: UINT = 0x0401;
const INNER: UINT = 0x0402;

#[unsafe(naked)]
unsafe extern "system" fn wnd(_: HWND, _: UINT, _: WPARAM, _: LPARAM) -> LRESULT {
    wince_runtime::arm_callback!(wnd_body)
}

unsafe extern "system" fn wnd_body(
    hwnd: HWND,
    msg: UINT,
    w: WPARAM,
    l: LPARAM,
    sp: usize,
    lr: usize,
) -> LRESULT {
    let code = observation(sp, lr);
    // SAFETY: CE lends the live window and message parameters for dispatch.
    // The nested send carries only integers. No mutable state spans reentry.
    unsafe {
        match msg {
            OUTER => {
                assert_eq!((w, l), (0xf1234567, -37));
                let nested = SendMessageW(hwnd, INNER, 0x12345678, -99);
                note(nested as u32);
            }
            INNER => assert_eq!((w, l), (0x12345678, -99)),
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
    }
    code as i32 as isize
}

// Check the complete CE call and nested callback chain as well as the
// synthetic adapter below. Leave the caller’s real platform register live.
// On any changed nonvolatile return zero, an invalid probe response.
#[unsafe(naked)]
unsafe extern "system" fn checked_send(_: HWND, _: UINT, _: WPARAM, _: LPARAM) -> LRESULT {
    core::arch::naked_asm!(
        "push {{r4-r11, r12, lr}}",
        "bl {send}",
        "ldr r12, [sp]", "cmp r4, r12",
        "ldr r12, [sp, #4]", "cmpeq r5, r12",
        "ldr r12, [sp, #8]", "cmpeq r6, r12",
        "ldr r12, [sp, #12]", "cmpeq r7, r12",
        "ldr r12, [sp, #16]", "cmpeq r8, r12",
        "ldr r12, [sp, #20]", "cmpeq r9, r12",
        "ldr r12, [sp, #24]", "cmpeq r10, r12",
        "ldr r12, [sp, #28]", "cmpeq r11, r12",
        "movne r0, #0",
        "pop {{r4-r11, r12, lr}}",
        "bx lr",
        send = sym SendMessageW,
    )
}

pub fn dispatch() -> Result<&'static str> {
    let name = wince::ffi::WideCString::new("RustWinceAbiProbe").unwrap();
    // SAFETY: static procedure and live class name. Own the hidden window
    // and class on this thread. Release in reverse order on every return.
    unsafe {
        let instance = GetModuleHandleW(null());
        if instance.is_null() {
            return Err(Error::last_os_error());
        }
        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::last_os_error());
        }
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            0,
            0,
            16,
            16,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        let result = if hwnd.is_null() {
            Err(Error::last_os_error())
        } else {
            let code = checked_send(hwnd, OUTER, 0xf1234567, -37);
            check(DestroyWindow(hwnd)).map(|_| code)
        };
        let unregistered = check(UnregisterClassW(name.as_ptr(), instance));
        let code = result?;
        unregistered?;
        Ok(note(code as u32))
    }
}

#[unsafe(naked)]
unsafe extern "system" fn echo(_: u32, _: u32, _: u32, _: u32) -> usize {
    wince_runtime::arm_callback!(echo_body)
}

unsafe extern "system" fn echo_body(
    a: u32,
    b: u32,
    c: u32,
    thumb: u32,
    sp: usize,
    lr: usize,
) -> usize {
    let skew: usize;
    // SAFETY: sample SP without touching memory or calling out with test r9.
    unsafe {
        core::arch::asm!("and {}, sp, #7", out(reg) skew, options(nomem, nostack, preserves_flags))
    }
    if skew == 0 && (a, b, c, thumb) == (11, 22, 33, (lr & 1) as u32) {
        sp
    } else {
        0
    }
}

// SAFETY: internal ARM caller takes only skew 0/4 and state 0/1. Save
// caller registers, seed every nonvolatile, and compare the echoed entry
// SP against the live return SP. No OS calls with synthetic r9. The Thumb
// landing pad switches immediately back to ARM (aligned PC + 4).
#[unsafe(naked)]
unsafe extern "C" fn invoke(_: usize, _: usize) -> u32 {
    core::arch::naked_asm!(
        "push {{r4-r11, r12, lr}}",
        "sub sp, sp, r0",
        "push {{r0, r1}}",
        "mov r4, #4", "mov r5, #5", "mov r6, #6", "mov r7, #7",
        "mov r8, #8", "mov r9, #9", "mov r10, #10", "mov r11, #11",
        "mov r3, r1", "mov r0, #11", "mov r1, #22", "mov r2, #33",
        "cmp r3, #0", "bne 3f",
        "bl {echo}", "b 4f",
        "3:", "adr lr, 2f", "add lr, lr, #1", "b {echo}",
        ".thumb", "2:", "bx pc", "nop", ".arm",
        "4:", "cmp r0, sp",
        "cmpeq r4, #4", "cmpeq r5, #5", "cmpeq r6, #6", "cmpeq r7, #7",
        "cmpeq r8, #8", "cmpeq r9, #9", "cmpeq r10, #10", "cmpeq r11, #11",
        "moveq r0, #1", "movne r0, #0",
        "pop {{r1, r2}}", "add sp, sp, r1",
        "pop {{r4-r11, r12, lr}}", "bx lr",
        echo = sym echo,
    )
}

pub fn registers() {
    for skew in [0, 4] {
        for thumb in [0, 1] {
            // SAFETY: only the word-aligned skews and return states above.
            assert_eq!(unsafe { invoke(skew, thumb) }, 1);
        }
    }
    // SAFETY: the installed filter accepts absent exception information.
    assert_eq!(unsafe { crate::child::exception(null()) }, 0);
}
