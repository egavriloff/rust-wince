use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};
mod asm;
mod atomics;
mod builtins;
mod config;
mod shortcut;
#[cfg(unix)]
mod signing;

const TARGET: &str = "armv5te-unknown-linux-gnueabi";
const CROSS: &str = "arm-wince-mingw32ce";
const DEFAULT_SYSROOT: &str = "/opt/wince/rust-sysroot";
const WINCE_LIB: &str = "/opt/wince/arm-wince-mingw32ce/lib";

fn run(command: &mut Command) -> Result<(), String> {
    let status = command.status().map_err(|error| error.to_string())?;

    if !status.success() {
        return Err(format!("Command failed: {:?}", command));
    }

    Ok(())
}

fn build(package: &str, high_resolution: bool) -> Result<std::path::PathBuf, String> {
    let root = env::current_dir().map_err(|error| error.to_string())?;

    let sysroot = env::var("WINCE_RUST_SYSROOT").unwrap_or_else(|_| DEFAULT_SYSROOT.to_owned());

    let output_dir = root.join("target/wince/bin");
    let build_dir = root.join("target/wince/build").join(package);

    fs::create_dir_all(&output_dir).map_err(|error| error.to_string())?;

    fs::create_dir_all(&build_dir).map_err(|error| error.to_string())?;

    let assembly = build_dir.join("program.s");
    let converted = build_dir.join("program-wince.s");
    let object = build_dir.join("program.obj");
    let executable = build_dir.join("program.exe");

    let output = output_dir.join(format!("{package}.exe"));

    let rustflags = format!(
        "--sysroot {sysroot} \
         -C relocation-model=static -C llvm-args=--arm-assume-misaligned-load-store -C target-feature=+strict-align \
         -C embed-bitcode=yes"
    );

    println!("Compiling {package}...");

    run(Command::new("cargo")
        .current_dir(&root)
        .env("RUSTFLAGS", rustflags)
        .args([
            "rustc",
            "--target",
            TARGET,
            "--release",
            "-p",
            package,
            "--lib",
            "--",
        ])
        .arg(format!("--emit=asm={},link", assembly.display()))
        .args([
            "-C",
            "lto=fat",
            "-C",
            "codegen-units=1",
            "-C",
            "force-unwind-tables=no",
        ]))?;

    println!("Converting assembly...");

    asm::convert_file(&assembly, &converted)?;

    println!("Assembling...");

    run(Command::new(format!("{CROSS}-as"))
        .arg("-march=armv5te")
        .arg("-o")
        .arg(&object)
        .arg(&converted))?;

    println!("Linking...");

    let mut linker = Command::new(format!("{CROSS}-ld"));
    linker
        .args(["--entry", "entry", "--gc-sections", "-o"])
        .arg(&executable)
        .arg(&object);
    if high_resolution {
        let resource = build_dir.join("hi-res.rc");
        let resource_object = build_dir.join("hi-res.obj");
        fs::write(&resource, "\"HI_RES_AWARE\" CEUX { 1 }\n").map_err(|error| error.to_string())?;
        run(Command::new(format!("{CROSS}-windres"))
            .args([
                "--preprocessor",
                "clang-16 -E -x c -DRC_INVOKED",
                "-O",
                "coff",
                "-i",
            ])
            .arg(&resource)
            .arg("-o")
            .arg(&resource_object))?;
        linker
            .args([
                "--major-subsystem-version",
                "5",
                "--minor-subsystem-version",
                "2",
            ])
            .arg(&resource_object);
    }
    run(linker.args(["-L", WINCE_LIB, "-lcompiler_builtins", "-lcoredll", "-lws2"]))?;

    println!("Stripping executable...");

    run(Command::new(format!("{CROSS}-strip"))
        .args(["--strip-all", "-o"])
        .arg(&output)
        .arg(&executable))?;

    let size = fs::metadata(&output)
        .map_err(|error| error.to_string())?
        .len();

    println!("Built: {} ({} bytes)", output.display(), size);

    Ok(output)
}

fn execute() -> Result<(), String> {
    let mut args = env::args().skip(1).peekable();

    if args.peek().is_some_and(|arg| arg == "wince") {
        args.next();
    }

    match args.next().as_deref() {
        Some("build") => {}
        #[cfg(unix)]
        Some(command @ ("cert" | "sign" | "verify")) => return signing::execute(command, args),
        Some("shortcut") => return shortcut::execute(args),
        Some("cert-manager-shortcuts") => return shortcut::cert_manager(args),
        Some("execution-trust-shortcuts") => return shortcut::execution_trust(args),
        Some("privileged-trust-shortcuts") => return shortcut::privileged_trust(args),
        Some("privileged-persistence-shortcuts") => return shortcut::privileged_persistence(args),
        Some("--help" | "help") => {
            println!(
                "cargo wince build -p <package> --release [--hi-res] [--signed-out <path> [--sign-with <identity>] [--sign-profile <profile>] [--signing-home <directory>]]"
            );
            println!("cargo wince build-builtins\n{}", shortcut::USAGE);
            #[cfg(unix)]
            println!("{}", signing::USAGE);
            return Ok(());
        }
        Some("build-builtins") => {
            let sysroot =
                env::var("WINCE_RUST_SYSROOT").unwrap_or_else(|_| DEFAULT_SYSROOT.to_owned());

            return builtins::build(Path::new(&sysroot), Path::new(WINCE_LIB));
        }
        _ => {
            return Err(
                "Usage: cargo wince build -p <package> --release [--hi-res] | build-builtins"
                    .to_owned(),
            );
        }
    }

    let mut package = None;
    let mut high_resolution = false;

    #[cfg(unix)]
    let (mut identity, mut signed_out, mut profile, mut signing_home) = (None, None, None, None);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-p" | "--package" => {
                package = Some(args.next().ok_or("Missing package name")?);
            }
            "--release" => {}
            "--hi-res" => high_resolution = true,
            #[cfg(unix)]
            "--sign-with" | "--signed-out" | "--sign-profile" | "--signing-home" => {
                let slot = match arg.as_str() {
                    "--sign-with" => &mut identity,
                    "--signed-out" => &mut signed_out,
                    "--sign-profile" => &mut profile,
                    _ => &mut signing_home,
                };
                if slot.is_some() {
                    return Err(format!("Duplicate option {arg}"));
                }
                *slot = Some(
                    args.next()
                        .filter(|value| !value.starts_with("--"))
                        .ok_or_else(|| format!("{arg} requires a value"))?,
                );
            }
            _ => {
                return Err(format!("Unknown argument: {arg}"));
            }
        }
    }

    let package = package.ok_or("Package is required")?;

    if package.is_empty()
        || !package
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Invalid package name".to_owned());
    }

    if !Path::new("Cargo.toml").is_file() {
        return Err("Run cargo-wince from the workspace root".to_owned());
    }

    #[cfg(unix)]
    {
        if signed_out.is_none()
            && (identity.is_some() || profile.is_some() || signing_home.is_some())
        {
            return Err("Build signing options require --signed-out".to_owned());
        }
        let executable = build(&package, high_resolution)?;
        if let Some(output) = signed_out {
            signing::sign(
                &executable,
                Path::new(&output),
                identity.as_deref(),
                profile.as_deref(),
                signing_home.as_deref(),
            )?;
        }
    }
    #[cfg(not(unix))]
    build(&package, high_resolution)?;
    Ok(())
}

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}
