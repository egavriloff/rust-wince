#![cfg_attr(all(target_arch = "arm", not(test)), no_std)]
#![cfg_attr(not(test), no_main)]

extern crate alloc;

#[cfg(test)]
extern crate self as wince;

mod protocol;

#[cfg(not(test))]
mod cases;
#[cfg(not(test))]
mod child;
#[cfg(test)]
mod host;
#[cfg(not(test))]
mod native;
#[cfg(test)]
use host::{cases, child, native};
mod supervisor;

#[cfg(not(test))]
#[wince::main]
fn main() {
    let Some(units) = native::command_units() else {
        wince_runtime::exit(protocol::REJECTED)
    };
    // Only the noninteractive wide probe accepts an ill-formed command tail.
    if units.starts_with(
        &"\"--probe\" \"wide\" "
            .encode_utf16()
            .collect::<alloc::vec::Vec<_>>(),
    ) {
        cases::wide_probe()
    }
    let Ok(command) = alloc::string::String::from_utf16(units) else {
        wince_runtime::exit(protocol::REJECTED)
    };
    let command = command.trim();
    if let Some(attempt) = protocol::Attempt::parse(command) {
        child::run(attempt)
    }
    if command.starts_with("\"--probe\"") {
        cases::probe();
        return;
    }
    // Unknown/malformed child commands must never recursively start a run.
    if !command.is_empty()
        && !command.starts_with("--module ")
        && !command.starts_with("--timeout-ms ")
    {
        wince_runtime::exit(protocol::REJECTED)
    }
    let _guard = match native::supervisor_guard() {
        Ok(guard) => guard,
        Err(wince_sys::coredll::ERROR_ALREADY_EXISTS) => wince_runtime::exit(protocol::REJECTED),
        Err(code) => {
            wince::message_box(&alloc::format!("Supervisor guard failed (error {code})"));
            wince_runtime::exit(protocol::IO_ERROR)
        }
    };
    let (text, ok) = supervisor::start(command).unwrap_or_else(|e| (e, false));
    wince::message_box(&text);
    if !ok {
        wince_runtime::exit(1)
    }
}

// Portable cases run unchanged against SDK sources with the host allocator
// and panic handler. The CE runtime hooks are only installed on ARM.
#[cfg(test)]
#[path = "../../../examples/env/src/checks.rs"]
mod args;
#[cfg(test)]
#[path = "../../../examples/io/src/edge_cases.rs"]
mod edge;
#[cfg(test)]
#[path = "../../../crates/wince/src/ffi/mod.rs"]
pub mod ffi;
#[cfg(test)]
#[path = "../../../crates/wince/src/io/mod.rs"]
pub mod io;
#[cfg(test)]
#[path = "../../../examples/ffi/src/checks.rs"]
mod wide;
#[cfg(test)]
fn check(value: bool) -> io::Result<()> {
    assert!(value);
    Ok(())
}

#[cfg(test)]
mod portable {
    use super::*;
    #[test]
    fn partial_read() {
        edge::test_read().unwrap()
    }
    #[test]
    fn partial_write() {
        edge::test_write().unwrap()
    }
    #[test]
    fn zero_capacity() {
        edge::test_zero_capacity().unwrap()
    }
    #[test]
    fn wide_roundtrip() {
        wide::basic();
        wide::owned()
    }
    #[test]
    fn wide_rejection() {
        wide::nul();
        wide::surrogate();
        wide::until()
    }
    #[test]
    fn arguments() {
        args::test_parser()
    }
    #[test]
    fn errors() {
        assert_eq!(
            io::Error::from_raw_os_error(112).kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(io::Error::from_raw_os_error(999).raw_os_error(), Some(999));
    }
}

#[cfg(test)]
mod expansion;
#[cfg(test)]
#[path = "../../../crates/wince/src/fs/mod.rs"]
pub mod fs;
#[cfg(test)]
#[path = "../../../crates/wince/src/path/mod.rs"]
pub mod path;
#[cfg(test)]
#[path = "../../../crates/wince/src/time/mod.rs"]
pub mod time;

#[cfg(test)]
mod certificate_host;
#[cfg(test)]
#[path = "../../../crates/wince/src/certificates.rs"]
pub mod certificates;
#[cfg(test)]
mod concurrency_host;
#[cfg(test)]
#[path = "../../../crates/wince/src/sync/mod.rs"]
pub mod sync;
#[cfg(test)]
#[path = "../../../crates/wince/src/thread/mod.rs"]
pub mod thread;

#[cfg(test)]
#[path = "../../../crates/wince/src/collections/mod.rs"]
pub mod collections;
#[cfg(test)]
mod collections_cases;
#[cfg(test)]
#[path = "../../../crates/wince/src/env/mod.rs"]
pub mod env;
#[cfg(test)]
#[path = "../../../crates/wince/src/hash.rs"]
pub mod hash;
#[cfg(test)]
#[path = "../../../crates/wince/src/net/mod.rs"]
pub mod net;
#[cfg(test)]
mod net_cases;
#[cfg(test)]
mod net_host;
#[cfg(test)]
#[path = "../../../crates/wince/src/process/mod.rs"]
pub mod process;
#[cfg(test)]
mod process_host;

#[cfg(test)]
#[path = "../../../examples/cert-manager/src/csp_xml.rs"]
mod csp_xml;
