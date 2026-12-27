#![no_std]

// Host Cargo checks use the platform runtime. These hooks belong to CE.
#[cfg(target_arch = "arm")]
mod allocator;
#[cfg(target_arch = "arm")]
mod memory;
mod panic;
pub use panic::{PANIC_EXIT, exit, set_panic_reporter};

/// ARMv5TE CE entry for callbacks taking at most four register words and
/// returning one word. Use only in a naked system function. No stack
/// arguments, floats, aggregates or unwinding. The body must follow the
/// Rust target's base ARM PCS and preserve r4. It may inspect the original
/// SP and LR as extra fifth and sixth words (ABI probes only).
#[cfg(target_arch = "arm")]
#[doc(hidden)]
#[macro_export]
macro_rules! arm_callback {
    ($body:path) => {
        core::arch::naked_asm!(
            // CE must provide a word-aligned, writable stack. Keep r0-r3
            // untouched. Save even the platform register r9 across Rust.
            "mov r12, sp",
            "push {{r4-r11, lr}}",
            "mov r4, sp",
            "bic r5, r4, #7",
            "mov sp, r5",
            "push {{r12, lr}}",
            "bl {body}",
            "mov sp, r4",
            "pop {{r4-r11, lr}}",
            "bx lr",
            body = sym $body,
        )
    };
}
