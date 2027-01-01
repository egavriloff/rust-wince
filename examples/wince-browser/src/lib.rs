#![cfg_attr(target_arch = "arm", no_std)]
#![cfg_attr(not(test), no_main)]
extern crate alloc;

#[cfg(not(test))]
mod app;
#[cfg(not(test))]
mod load;
#[cfg(not(test))]
mod render;

#[cfg(not(test))]
#[wince::main]
fn main() {
    app::run();
}
