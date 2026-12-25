use alloc::vec::Vec;
use core::ops::Deref;

use super::WideCStr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WideCString {
    inner: Vec<u16>,
}

impl WideCString {
    pub fn new(text: &str) -> Option<Self> {
        Self::from_vec(text.encode_utf16().collect())
    }

    pub fn from_vec(mut inner: Vec<u16>) -> Option<Self> {
        if inner.contains(&0) {
            return None;
        }

        inner.push(0);
        Some(Self { inner })
    }

    pub fn from_vec_with_nul(inner: Vec<u16>) -> Option<Self> {
        WideCStr::from_slice_with_nul(&inner)?;
        Some(Self { inner })
    }

    pub fn as_c_str(&self) -> &WideCStr {
        // SAFETY: All constructors enforce the nul invariant.
        unsafe { WideCStr::from_slice_with_nul_unchecked(&self.inner) }
    }

    pub fn into_vec(mut self) -> Vec<u16> {
        self.inner.pop();
        self.inner
    }

    pub fn into_vec_with_nul(self) -> Vec<u16> {
        self.inner
    }
}

impl Deref for WideCString {
    type Target = WideCStr;

    fn deref(&self) -> &WideCStr {
        self.as_c_str()
    }
}

impl AsRef<WideCStr> for WideCString {
    fn as_ref(&self) -> &WideCStr {
        self.as_c_str()
    }
}
