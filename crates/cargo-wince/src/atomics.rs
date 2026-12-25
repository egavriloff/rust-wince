use std::fs;
use std::path::Path;

pub fn patch(root: &Path) -> Result<(), String> {
    let path = root.join("src/sync/arm_linux.rs");
    let source = fs::read_to_string(&path).map_err(|error| error.to_string())?;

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

    let patched = format!("{}{}{}", &source[..start], replacement, &source[end..]);

    fs::write(path, patched).map_err(|error| error.to_string())
}
