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
    let status = command
        .env_remove("WINCE_SIGN_PASSWORD_FILE")
        .env_remove("WINCE_SIGN_ISSUER_PASSWORD_FILE")
        .status()
        .map_err(|error| error.to_string())?;

    if !status.success() {
        return Err(format!("Command failed: {:?}", command));
    }

    Ok(())
}

fn build(
    package: &str,
    high_resolution: bool,
    dll_definition: Option<&Path>,
    native_archive: Option<&Path>,
    publish: impl FnOnce(&Path, &Path) -> Result<(), String>,
) -> Result<std::path::PathBuf, String> {
    let root = env::current_dir().map_err(|error| error.to_string())?;

    let sysroot = env::var("WINCE_RUST_SYSROOT").unwrap_or_else(|_| DEFAULT_SYSROOT.to_owned());

    let output_dir = root.join("target/wince/bin");
    let build_dir = root.join("target/wince/build").join(package);

    fs::create_dir_all(&output_dir).map_err(|error| error.to_string())?;

    fs::create_dir_all(&build_dir).map_err(|error| error.to_string())?;

    let assembly = build_dir.join("program.s");
    let converted = build_dir.join("program-wince.s");
    let object = build_dir.join("program.obj");
    let (extension, entry) = if dll_definition.is_some() {
        ("dll", "dll_entry")
    } else {
        ("exe", "entry")
    };
    let image = build_dir.join(format!("program.{extension}"));
    let stripped = build_dir.join(format!("program-stripped.{extension}"));

    let output = output_dir.join(format!("{package}.{extension}"));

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
        .args(["--entry", entry, "--gc-sections", "-o"])
        .arg(&image)
        .arg(&object);
    if let Some(definition) = dll_definition {
        linker
            .args(["--shared", "--exclude-all-symbols", "--fatal-warnings"])
            .arg(definition);
    }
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
    if let Some(archive) = native_archive {
        linker
            .args(["--whole-archive"])
            .arg(archive)
            .arg("--no-whole-archive");
    }
    run(linker.args(["-L", WINCE_LIB, "-lcompiler_builtins", "-lcoredll", "-lws2"]))?;

    println!("Stripping PE image...");

    run(Command::new(format!("{CROSS}-strip"))
        .args(["--strip-all", "-o"])
        .arg(&stripped)
        .arg(&image))?;

    publish(&stripped, &output)?;
    let size = fs::metadata(&output)
        .map_err(|error| error.to_string())?
        .len();

    println!("Built: {} ({} bytes)", output.display(), size);

    Ok(output)
}

fn publish_unsigned(input: &Path, output: &Path) -> Result<(), String> {
    fs::rename(input, output).map_err(|error| format!("{}: {error}", output.display()))
}

fn execute() -> Result<(), String> {
    let mut args = env::args().skip(1).peekable();

    if args.peek().is_some_and(|arg| arg == "wince") {
        args.next();
    }

    let command = args.next();
    match command.as_deref() {
        Some("build") => {}
        Some("convert-asm") => {
            let paths: Vec<_> = args.collect();
            let [input, output] = paths.as_slice() else {
                return Err("Usage: cargo wince convert-asm <input.s> <output.s>".to_owned());
            };
            return asm::convert_file(Path::new(input), Path::new(output));
        }
        #[cfg(unix)]
        Some("finalize") => {}
        #[cfg(unix)]
        Some(command @ ("cert" | "sign" | "verify")) => return signing::execute(command, args),
        Some("shortcut") => return shortcut::execute(args),
        Some("cert-manager-shortcuts") => return shortcut::cert_manager(args),
        Some("execution-trust-shortcuts") => return shortcut::execution_trust(args),
        Some("privileged-trust-shortcuts") => return shortcut::privileged_trust(args),
        Some("privileged-persistence-shortcuts") => return shortcut::privileged_persistence(args),
        Some("--help" | "help") => {
            println!(
                "cargo wince build -p <package> --release [--hi-res | --dll <exports.def>] [--native-archive <ce.a>] [--signed | --unsigned | --signed-out <path>]"
            );
            println!(
                "cargo wince convert-asm <input.s> <output.s>\ncargo wince build-builtins\n{}",
                shortcut::USAGE
            );
            #[cfg(unix)]
            println!(
                "cargo wince finalize <input-pe> <output-pe> [--signed | --unsigned]\n\
                 Build signing options: --sign-with <identity> --sign-profile <profile> --signing-home <directory>\n{}",
                signing::USAGE
            );
            return Ok(());
        }
        Some("build-builtins") => {
            let sysroot =
                env::var("WINCE_RUST_SYSROOT").unwrap_or_else(|_| DEFAULT_SYSROOT.to_owned());

            return builtins::build(Path::new(&sysroot), Path::new(WINCE_LIB));
        }
        _ => {
            return Err(
                "Usage: cargo wince build -p <package> --release [--hi-res | --dll <exports.def>] [--native-archive <ce.a>] | build-builtins"
                    .to_owned(),
            );
        }
    }

    let mut package = None;
    let mut high_resolution = false;
    let mut dll_definition = None;
    let mut native_archive = None;

    let finalize = command.as_deref() == Some("finalize");
    #[cfg(unix)]
    let mut signing = signing::BuildOptions::default();
    #[cfg(unix)]
    let mut signed_out = None;
    #[cfg(unix)]
    let mut pe_paths = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-p" | "--package" if !finalize => {
                package = Some(args.next().ok_or("Missing package name")?);
            }
            "--release" if !finalize => {}
            "--hi-res" if !finalize => high_resolution = true,
            "--native-archive" if !finalize => {
                if native_archive.is_some() {
                    return Err("Supply only one native archive".to_owned());
                }
                native_archive = Some(
                    args.next()
                        .filter(|value| !value.starts_with('-'))
                        .ok_or("--native-archive requires a CE COFF archive")?,
                );
            }
            "--dll" if !finalize => {
                if dll_definition.is_some() {
                    return Err("Supply only one DLL definition".to_owned());
                }
                dll_definition = Some(
                    args.next()
                        .filter(|value| !value.starts_with('-'))
                        .ok_or("--dll requires an exports definition file")?,
                );
            }
            #[cfg(unix)]
            "--signed" | "--unsigned" => {
                if signing.signed.replace(arg == "--signed").is_some() {
                    return Err("Supply only one of --signed and --unsigned".to_owned());
                }
            }
            #[cfg(unix)]
            "--sign-with" | "--signed-out" | "--sign-profile" | "--signing-home" => {
                let slot = match arg.as_str() {
                    "--sign-with" => &mut signing.identity,
                    "--signed-out" if !finalize => &mut signed_out,
                    "--signed-out" => return Err("finalize takes an output path".to_owned()),
                    "--sign-profile" => &mut signing.profile,
                    _ => &mut signing.home,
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
            #[cfg(unix)]
            path if finalize && !path.starts_with('-') => pe_paths.push(arg),
            _ => {
                return Err(format!("Unknown argument: {arg}"));
            }
        }
    }

    #[cfg(unix)]
    if finalize {
        let [input, output] = pe_paths.as_slice() else {
            return Err(
                "Usage: cargo wince finalize <input-pe> <output-pe> [--signed | --unsigned]"
                    .to_owned(),
            );
        };
        return signing.finalize(Path::new(input), Path::new(output), signing.enabled()?);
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
    let native_archive = native_archive.as_deref().map(Path::new);
    if let Some(archive) = native_archive {
        if archive.extension().is_none_or(|ext| ext != "a") || !archive.is_file() {
            return Err(format!("Invalid native archive: {}", archive.display()));
        }
    }
    let dll_definition = dll_definition.as_deref().map(Path::new);
    if let Some(definition) = dll_definition {
        if high_resolution {
            return Err("--hi-res requires an executable build".to_owned());
        }
        if definition.extension().is_none_or(|ext| ext != "def") || !definition.is_file() {
            return Err(format!(
                "Invalid DLL definition file: {}",
                definition.display()
            ));
        }
    }

    #[cfg(unix)]
    {
        if let Some(output) = signed_out {
            if signing.signed.is_some() {
                return Err(
                    "--signed-out cannot be combined with --signed or --unsigned".to_owned(),
                );
            }
            // Legacy additive output leaves the ordinary PE unsigned.
            let image = build(
                &package,
                high_resolution,
                dll_definition,
                native_archive,
                publish_unsigned,
            )?;
            signing::sign(
                &image,
                Path::new(&output),
                signing.identity.as_deref(),
                signing.profile.as_deref(),
                signing.home.as_deref(),
            )?;
        } else if signing.enabled()? {
            build(
                &package,
                high_resolution,
                dll_definition,
                native_archive,
                |input, output| signing.finalize(input, output, true),
            )?;
        } else {
            build(
                &package,
                high_resolution,
                dll_definition,
                native_archive,
                publish_unsigned,
            )?;
        }
    }
    #[cfg(not(unix))]
    build(
        &package,
        high_resolution,
        dll_definition,
        native_archive,
        publish_unsigned,
    )?;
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
