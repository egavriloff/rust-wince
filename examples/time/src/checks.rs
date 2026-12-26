use super::check;
use wince::thread;
use wince::time::{Duration, Instant};

pub fn instant() -> wince::io::Result<Duration> {
    let start = Instant::now();

    thread::yield_now();
    thread::sleep(Duration::from_secs(1));

    let end = Instant::now();
    let elapsed = end.duration_since(start);

    check(end >= start)?;
    check(elapsed >= Duration::from_millis(900))?;
    check(start.elapsed() >= elapsed)?;

    check(end - start == elapsed)?;
    check(start + elapsed == end)?;
    check(end - elapsed == start)?;

    check(start.checked_duration_since(end).is_none())?;
    check(start.duration_since(end) == Duration::ZERO)?;
    check(start.saturating_duration_since(end) == Duration::ZERO)?;

    let offset = Duration::from_secs(5);

    check(start.checked_add(offset) == Some(start + offset))?;
    check((start + offset).checked_sub(offset) == Some(start))?;

    let mut instant = start;

    instant += offset;
    check(instant == start + offset)?;

    instant -= offset;
    check(instant == start)?;

    Ok(elapsed)
}
use wince::time::{SystemTime, UNIX_EPOCH};
pub fn check_system() -> wince::io::Result<Duration> {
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

    Ok(timestamp)
}
