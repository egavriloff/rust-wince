#[derive(Clone, Copy, Default, Hash, Debug, PartialEq, Eq)]
pub struct ExitStatus(pub(super) u32);

impl ExitStatus {
    pub fn success(&self) -> bool {
        self.0 == 0
    }

    pub fn code(&self) -> Option<i32> {
        Some(self.0 as i32)
    }
}

impl ExitStatus {
    /// CE extension preserving the unsigned DWORD, including 259 after a signaled wait.
    pub fn into_raw(self) -> u32 {
        self.0
    }
    pub fn from_raw(code: u32) -> Self {
        Self(code)
    }
}
impl core::fmt::Display for ExitStatus {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "exit code: {}", self.0)
    }
}
