use super::check;
use alloc::format;
use wince::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn test() -> wince::io::Result<()> {
    let now = SystemTime::now();
    let timestamp = now.duration_since(UNIX_EPOCH).unwrap();

    let delta = Duration::from_secs(60);
    let future = now + delta;
    let past = now - delta;

    check(future.duration_since(now).unwrap() == delta)?;
    check(now.duration_since(past).unwrap() == delta)?;
    check(now.duration_since(future).unwrap_err().duration() == delta)?;

    check(now.checked_add(delta) == Some(future))?;
    check(now.checked_sub(delta) == Some(past))?;

    let mut time = now;
    time += delta;
    check(time == future)?;
    time -= delta;
    check(time == now)?;

    let before_epoch = UNIX_EPOCH - delta;
    check(UNIX_EPOCH.duration_since(before_epoch).unwrap() == delta)?;

    check(past.elapsed().is_ok())?;
    check(future.elapsed().is_err())?;

    check(UNIX_EPOCH.checked_sub(Duration::MAX).is_none())?;
    check(UNIX_EPOCH.checked_add(Duration::MAX).is_none())?;

    wince::text_dialog(
        "SystemTime tests",
        &format!(
            "Unix timestamp: {}\r\n\r\nAll SystemTime tests passed!",
            timestamp.as_secs()
        ),
    )
}
