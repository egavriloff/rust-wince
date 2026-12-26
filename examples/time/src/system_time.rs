use super::checks::check_system;
use alloc::format;
pub fn test() -> wince::io::Result<()> {
    let timestamp = check_system()?;
    wince::text_dialog(
        "SystemTime tests",
        &format!(
            "Unix timestamp: {}\r\n\r\nAll SystemTime tests passed!",
            timestamp.as_secs()
        ),
    )
}
