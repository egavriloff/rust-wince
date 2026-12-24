#![no_std]
#![no_main]

#[wince::main]
fn main() {
    wince::message_box("Hello, Windows CE!");
}
