use std::fs;
use std::path::Path;

pub fn patch(root: &Path) -> Result<(), String> {
    let path = root.join("src/sync/arm_linux.rs");
    let source = fs::read_to_string(&path).map_err(|error| error.to_string())?;

    fs::write(path, adapt(&source)?).map_err(|error| error.to_string())
}

fn adapt(source: &str) -> Result<String, String> {
    let start = source
        .find("unsafe fn __kuser_cmpxchg(")
        .ok_or("Missing __kuser_cmpxchg")?;

    let end = source
        .find("// Word-align a pointer")
        .ok_or("Missing atomic helper boundary")?;

    if start >= end {
        return Err("Invalid atomic helper boundaries".into());
    }

    let original = &source[start..end];

    if !original.contains("0xffff0fc0") || !original.contains("0xffff0fa0") {
        return Err("Unsupported atomic helper implementation".into());
    }

    let replacement = r#"unsafe fn __kuser_cmpxchg(
    oldval: u32,
    newval: u32,
    ptr: *mut u32,
) -> bool {
    unsafe { InterlockedCompareExchange(ptr, newval, oldval) == oldval }
}

unsafe fn __kuser_memory_barrier() {
    let mut value = 0u32;
    unsafe { InterlockedExchange(&mut value, 0) };
}

unsafe extern "system" {
    fn InterlockedCompareExchange(
        destination: *mut u32,
        exchange: u32,
        comparand: u32,
    ) -> u32;

    fn InterlockedExchange(
        destination: *mut u32,
        value: u32,
    ) -> u32;
}

"#;

    let mut patched = format!("{}{}{}", &source[..start], replacement, &source[end..]);

    // LLVM uses the full-barrier __sync libcalls even for loads (CAS 0,0).
    // Bracket both loops, including the relaxed-load mismatch early return.
    // Keep retries and the original subword extraction/merge intact. As for
    // __sync_synchronize, this requires a full CE InterlockedExchange fence.
    for (anchor, replacement) in [
        (
            "let aligned_ptr = align_ptr(ptr);",
            "unsafe { __kuser_memory_barrier() }; let aligned_ptr = align_ptr(ptr);",
        ),
        (
            "return g(curval, newval);",
            "unsafe { __kuser_memory_barrier() }; return g(curval, newval);",
        ),
        (
            "return curval;",
            "unsafe { __kuser_memory_barrier() }; return curval;",
        ),
        (
            "return oldval;",
            "unsafe { __kuser_memory_barrier() }; return oldval;",
        ),
    ] {
        let expected = if anchor.starts_with("let ") { 2 } else { 1 };
        if patched.matches(anchor).count() != expected {
            return Err(format!("Unsupported ARM atomic path: {anchor}"));
        }
        patched = patched.replace(anchor, replacement);
    }
    Ok(patched)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROBE: &str = "unsafe fn __kuser_cmpxchg(0xffff0fc0 0xffff0fa0
// Word-align a pointer
let aligned_ptr = align_ptr(ptr);
return g(curval, newval);
let aligned_ptr = align_ptr(ptr);
return curval;
return oldval;";

    #[test]
    fn brackets_rmw_and_both_compare_returns() {
        let output = adapt(PROBE).unwrap();
        assert!(!output.contains("0xffff"));
        assert!(output.contains("InterlockedCompareExchange(ptr, newval, oldval)"));
        assert_eq!(
            output
                .matches("__kuser_memory_barrier() }; let aligned_ptr")
                .count(),
            2
        );
        for ret in ["curval;", "oldval;", "g(curval, newval);"] {
            assert!(output.contains(&format!("__kuser_memory_barrier() }}; return {ret}")));
        }
    }

    #[test]
    fn rejects_drift() {
        for marker in [
            "0xffff0fc0",
            "0xffff0fa0",
            "return curval;",
            "return oldval;",
            "return g",
            "align_ptr(ptr)",
        ] {
            assert!(adapt(&PROBE.replacen(marker, "", 1)).is_err());
        }
        assert!(adapt(&format!("{PROBE} return curval;")).is_err());
    }
}
