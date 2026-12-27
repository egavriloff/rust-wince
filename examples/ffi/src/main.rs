#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

mod checks;
use checks::*;

#[wince::main]
fn main() {
    basic();
    nul();
    surrogate();
    owned();
    until();
    wince::message_box("All FFI tests passed!");
}
