pub use core::time::Duration;

mod instant;

pub use instant::Instant;

mod system_time;

pub use system_time::{SystemTime, SystemTimeError, UNIX_EPOCH};
