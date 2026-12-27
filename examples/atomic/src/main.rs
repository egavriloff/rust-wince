#![cfg_attr(target_arch = "arm", no_std)]
#![no_main]

extern crate alloc;

mod checks;
use checks::*;

#[wince::main]
fn main() {
    basic();
    weak();
    wince::message_box("Atomic, Arc and Weak tests passed!");
}
