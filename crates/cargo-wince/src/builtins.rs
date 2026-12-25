use std::fs;
use std::path::Path;
use std::process::Command;

use crate::{CROSS, TARGET, asm, run};

pub fn build(sysroot: &Path, destination: &Path) -> Result<(), String> {
    let result = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .map_err(|error| error.to_string())?;

    if !result.status.success() {
        return Err("Failed to locate Rust sysroot".into());
    }

    let rust_root = String::from_utf8(result.stdout).map_err(|error| error.to_string())?;

    let source = Path::new(rust_root.trim())
        .join("lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/lib.rs");

    fs::create_dir_all(destination).map_err(|error| error.to_string())?;

    let assembly = destination.join("compiler_builtins.s");
    let converted = destination.join("compiler_builtins-wince.s");
    let object = destination.join("compiler_builtins.obj");
    let archive = destination.join("libcompiler_builtins.a");

    run(Command::new("rustc")
        .env("RUSTC_BOOTSTRAP", "1")
        .arg(source)
        .args([
            "--crate-name",
            "compiler_builtins",
            "--crate-type",
            "rlib",
            "--edition",
            "2024",
            "--target",
            TARGET,
            "--sysroot",
        ])
        .arg(sysroot)
        .args([
            "--cfg",
            "feature=\"arch\"",
            "--cfg",
            "feature=\"compiler-builtins\"",
            "--cfg",
            "feature=\"unmangled-names\"",
            "-C",
            "opt-level=3",
            "-C",
            "panic=abort",
            "-C",
            "relocation-model=static",
            "-C",
            "codegen-units=1",
            "-C",
            "force-unwind-tables=no",
        ])
        .arg(format!("--emit=asm={}", assembly.display())))?;

    let source = fs::read_to_string(&assembly).map_err(|error| error.to_string())?;

    fs::write(&converted, asm::convert_builtins(&source)?).map_err(|error| error.to_string())?;

    run(Command::new(format!("{CROSS}-as"))
        .args(["-march=armv5te", "--fatal-warnings", "-o"])
        .arg(&object)
        .arg(&converted))?;

    run(Command::new(format!("{CROSS}-ar"))
        .arg("rcs")
        .arg(&archive)
        .arg(&object))?;

    for path in [&assembly, &converted, &object] {
        fs::remove_file(path).map_err(|error| error.to_string())?;
    }

    println!("Built: {}", archive.display());

    Ok(())
}
