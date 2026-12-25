use alloc::string::String;

#[repr(transparent)]
pub struct WideCStr([u16]);

impl WideCStr {
    pub fn from_slice_with_nul(slice: &[u16]) -> Option<&Self> {
        let (last, prefix) = slice.split_last()?;

        if *last != 0 || prefix.contains(&0) {
            return None;
        }

        Some(unsafe { Self::from_slice_with_nul_unchecked(slice) })
    }

    /// # Safety
    ///
    /// The slice must contain exactly one nul at the end.
    pub(super) unsafe fn from_slice_with_nul_unchecked(slice: &[u16]) -> &Self {
        unsafe { &*(slice as *const [u16] as *const Self) }
    }

    pub fn from_slice_until_nul(slice: &[u16]) -> Option<&Self> {
        let end = slice.iter().position(|&unit| unit == 0)?;
        Self::from_slice_with_nul(&slice[..=end])
    }

    pub fn as_ptr(&self) -> *const u16 {
        self.0.as_ptr()
    }

    pub fn as_slice(&self) -> &[u16] {
        &self.0[..self.0.len() - 1]
    }

    pub fn as_slice_with_nul(&self) -> &[u16] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn to_string(&self) -> Result<String, alloc::string::FromUtf16Error> {
        String::from_utf16(self.as_slice())
    }

    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(self.as_slice())
    }
}
