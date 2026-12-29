#![no_std]

extern crate alloc;
extern crate wince_runtime;

mod dialog;

pub mod env;
pub mod ffi;
pub mod fs;
pub mod io;
pub mod net;
pub mod path;

pub use dialog::message_box;
pub use wince_macros::main;

mod text_dialog;

pub use text_dialog::text_dialog;

pub mod time;

pub mod thread;

pub mod sync;

pub mod process;

pub mod collections;
pub mod hash;

pub mod certificates;
