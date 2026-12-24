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
        #[unsafe(no_mangle)]
        pub extern "C" fn entry() -> u32 {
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
