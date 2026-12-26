#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitStatus(pub(super) u32);

impl ExitStatus {
    pub fn success(&self) -> bool {
        self.0 == 0
    }

    pub fn code(&self) -> Option<i32> {
        Some(self.0 as i32)
    }
}
