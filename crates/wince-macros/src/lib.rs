use proc_macro::TokenStream;

#[proc_macro_attribute]
pub fn main(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        return "compile_error!(\"wince::main takes no arguments\");"
            .parse()
            .unwrap();
    }

    let mut output = item;

    let entry: TokenStream = r#"
        // The CE loader can supply a word-aligned stack. The Rust ARM
        // target requires eight-byte alignment before entering compiled code.
        #[cfg(target_arch = "arm")]
        #[unsafe(naked)]
        #[unsafe(no_mangle)]
        pub extern "C" fn entry() -> u32 {
            ::core::arch::naked_asm!(
                "push {{r4, lr}}",
                "mov r4, sp",
                "bic r12, r4, #7",
                "mov sp, r12",
                "bl {body}",
                "mov sp, r4",
                "pop {{r4, lr}}",
                "bx lr",
                body = sym __wince_rust_entry,
            )
        }

        #[cfg(not(target_arch = "arm"))]
        #[unsafe(no_mangle)]
        pub extern "C" fn entry() -> u32 {
            __wince_rust_entry()
        }

        extern "C" fn __wince_rust_entry() -> u32 {
            let main_fn: fn() = main;
            main_fn();
            0
        }
    "#
    .parse()
    .unwrap();

    output.extend(entry);
    output
}
