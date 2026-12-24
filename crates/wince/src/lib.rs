#![no_std]

extern crate alloc;
extern crate wince_runtime;

mod dialog;

pub mod io;

pub use dialog::message_box;
pub use wince_macros::main;
