//! Native strings use WTF-8 internally so UTF-8 borrows cost nothing and
//! lone UTF-16 surrogates survive a round trip. Lengths are encoded bytes.
//! Interior zeros are allowed here and rejected at native C-string boundaries.
use alloc::{
    borrow::{Cow, ToOwned},
    string::String,
    vec::Vec,
};
use core::{borrow::Borrow, fmt, ops::Deref};

#[repr(transparent)]
#[derive(Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct OsStr([u8]);

#[derive(Clone, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct OsString(Vec<u8>);

impl OsStr {
    pub fn new<S: AsRef<Self> + ?Sized>(s: &S) -> &Self {
        s.as_ref()
    }
    // Only called on UTF-8, our own encoding, or slices at ASCII boundaries.
    pub(crate) fn encoded(bytes: &[u8]) -> &Self {
        // SAFETY: transparent slice wrapper, shared for the input lifetime.
        unsafe { &*(bytes as *const [u8] as *const Self) }
    }
    pub fn as_encoded_bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn to_str(&self) -> Option<&str> {
        core::str::from_utf8(&self.0).ok()
    }
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        match self.to_str() {
            Some(s) => Cow::Borrowed(s),
            None => Cow::Owned(
                char::decode_utf16(self.encode_wide())
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect(),
            ),
        }
    }
    pub fn to_os_string(&self) -> OsString {
        OsString(self.0.to_vec())
    }
    pub fn encode_wide(&self) -> EncodeWide<'_> {
        EncodeWide {
            bytes: &self.0,
            low: None,
        }
    }
}
#[derive(Clone, Debug)]
pub struct EncodeWide<'a> {
    bytes: &'a [u8],
    low: Option<u16>,
}
impl Iterator for EncodeWide<'_> {
    type Item = u16;
    fn next(&mut self) -> Option<u16> {
        if let Some(low) = self.low.take() {
            return Some(low);
        }
        let (&first, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        if first.is_ascii() {
            return Some(first as u16);
        }
        // WTF-8 has the same leading-byte widths as UTF-8, including
        // three-byte encodings for isolated surrogates.
        let width = first.leading_ones() as usize;
        let mut code = (first & (0x7f >> width)) as u32;
        for &b in &rest[..width - 1] {
            code = code << 6 | (b & 63) as u32
        }
        self.bytes = &rest[width - 1..];
        if code <= 0xffff {
            return Some(code as u16);
        }
        code -= 0x10000;
        self.low = Some(0xdc00 | (code as u16 & 1023));
        Some(0xd800 | (code >> 10) as u16)
    }
}
impl OsString {
    pub const fn new() -> Self {
        Self(Vec::new())
    }
    pub fn with_capacity(capacity: usize) -> Self {
        Self(Vec::with_capacity(capacity))
    }
    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }
    pub fn reserve(&mut self, n: usize) {
        self.0.reserve(n)
    }
    pub fn reserve_exact(&mut self, n: usize) {
        self.0.reserve_exact(n)
    }
    pub fn try_reserve(&mut self, n: usize) -> Result<(), alloc::collections::TryReserveError> {
        self.0.try_reserve(n)
    }
    pub fn try_reserve_exact(
        &mut self,
        n: usize,
    ) -> Result<(), alloc::collections::TryReserveError> {
        self.0.try_reserve_exact(n)
    }
    pub fn shrink_to_fit(&mut self) {
        self.0.shrink_to_fit()
    }
    pub fn shrink_to(&mut self, min: usize) {
        self.0.shrink_to(min)
    }
    pub fn clear(&mut self) {
        self.0.clear()
    }
    pub(crate) fn truncate(&mut self, n: usize) {
        self.0.truncate(n)
    }
    pub fn from_wide(units: &[u16]) -> Self {
        let mut bytes = Vec::with_capacity(units.len());
        for c in char::decode_utf16(units.iter().copied()) {
            match c {
                Ok(c) => bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
                Err(e) => {
                    let u = e.unpaired_surrogate();
                    bytes.extend_from_slice(&[
                        0xed,
                        0x80 | ((u >> 6) as u8 & 63),
                        0x80 | (u as u8 & 63),
                    ]);
                }
            }
        }
        Self(bytes)
    }
    pub fn push<S: AsRef<OsStr>>(&mut self, s: S) {
        // A stateful AsRef can return a different view on each call.
        let s = s.as_ref();
        let bytes = s.as_encoded_bytes();
        // Combining adjacent high/low surrogates restores canonical UTF-8.
        if self.0.len() >= 3 {
            let at = self.0.len() - 3;
            if matches!(&self.0[at..], [0xed, 0xa0..=0xaf, _])
                && matches!(bytes, [0xed, 0xb0..=0xbf, _, ..])
            {
                let high = OsStr::encoded(&self.0[at..]).encode_wide().next().unwrap();
                let low = s.encode_wide().next().unwrap();
                self.0.truncate(at);
                self.0.extend_from_slice(&Self::from_wide(&[high, low]).0);
                self.0.extend_from_slice(&bytes[3..]);
                return;
            }
        }
        self.0.extend_from_slice(bytes)
    }
    pub fn as_os_str(&self) -> &OsStr {
        OsStr::encoded(&self.0)
    }
    pub fn into_string(self) -> Result<String, Self> {
        String::from_utf8(self.0).map_err(|e| Self(e.into_bytes()))
    }
}
impl Deref for OsString {
    type Target = OsStr;
    fn deref(&self) -> &OsStr {
        self.as_os_str()
    }
}
impl Borrow<OsStr> for OsString {
    fn borrow(&self) -> &OsStr {
        self
    }
}
impl ToOwned for OsStr {
    type Owned = OsString;
    fn to_owned(&self) -> OsString {
        self.to_os_string()
    }
}
impl AsRef<OsStr> for OsStr {
    fn as_ref(&self) -> &OsStr {
        self
    }
}
impl AsRef<OsStr> for OsString {
    fn as_ref(&self) -> &OsStr {
        self
    }
}
impl AsRef<OsStr> for str {
    fn as_ref(&self) -> &OsStr {
        OsStr::encoded(self.as_bytes())
    }
}
impl AsRef<OsStr> for String {
    fn as_ref(&self) -> &OsStr {
        self.as_str().as_ref()
    }
}
impl From<String> for OsString {
    fn from(s: String) -> Self {
        Self(s.into_bytes())
    }
}
impl<T: AsRef<OsStr> + ?Sized> From<&T> for OsString {
    fn from(s: &T) -> Self {
        s.as_ref().to_os_string()
    }
}
impl fmt::Debug for OsStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.to_string_lossy().fmt(f)
    }
}
impl fmt::Debug for OsString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_os_str().fmt(f)
    }
}
impl PartialEq<str> for OsStr {
    fn eq(&self, s: &str) -> bool {
        self.0 == *s.as_bytes()
    }
}
impl PartialEq<&str> for OsString {
    fn eq(&self, s: &&str) -> bool {
        self.as_os_str() == *s
    }
}
impl PartialEq<OsStr> for OsString {
    fn eq(&self, s: &OsStr) -> bool {
        self.as_os_str() == s
    }
}
