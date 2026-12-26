mod child;
mod exit_status;
mod quoting;

pub use child::Child;
pub use exit_status::ExitStatus;

mod command;
pub use command::{Command, CommandArgs};

/// Terminate the entire CE process with the supplied DWORD bits. Does not
/// run destructors or flush files. Retries if the OS returns from termination.
#[cfg(not(test))]
pub fn exit(code: i32) -> ! {
    wince_runtime::exit(code as u32)
}
