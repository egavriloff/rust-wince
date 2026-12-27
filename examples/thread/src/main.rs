#![cfg_attr(target_arch = "arm", no_std)]
#![no_main]

extern crate alloc;

mod checks;
use checks::*;

#[wince::main]
fn main() {
    basic();
    join_string();
    counters();
    detach();
    stress();
    wince::message_box("Thread, detach and stress tests passed!");
}
