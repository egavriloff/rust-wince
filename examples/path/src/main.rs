#![cfg_attr(target_arch = "arm", no_std)]
#![no_main]

extern crate alloc;

use alloc::format;
use wince::path::{Path, PathBuf};

#[wince::main]
fn main() {
    let path = Path::new("\\Storage Card\\notes.md");

    let mut buffer = PathBuf::from("\\Storage Card");

    buffer.push("documents");
    buffer.push("notes.md");

    let joined = buffer.clone();

    let popped = buffer.pop();

    let valid = path.is_absolute()
        && path.file_name() == Some("notes.md")
        && path.file_stem() == Some("notes")
        && path.extension() == Some("md")
        && path.parent() == Some(Path::new("\\Storage Card"))
        && joined.as_str() == "\\Storage Card\\documents\\notes.md"
        && popped
        && buffer.as_str() == "\\Storage Card\\documents";

    wince::message_box(&format!(
        "Path test: {}\n\n\
         Name: {}\n\
         Stem: {}\n\
         Extension: {}\n\
         Parent: {}\n\n\
         Joined:\n{}\n\n\
         Popped:\n{}",
        if valid { "OK" } else { "FAILED" },
        path.file_name().unwrap_or(""),
        path.file_stem().unwrap_or(""),
        path.extension().unwrap_or(""),
        path.parent().unwrap_or(Path::new("")),
        joined,
        buffer,
    ));
}
