//! Format checks and comparison of backend-produced Authenticode digests.
//! OpenSSL authenticates the signed content. osslsigncode hashes the artifact.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::Profile;

#[derive(Clone, Copy)]
pub enum Format {
    Pe,
    Cab,
}

impl Format {
    pub fn read(path: &Path) -> Result<Self, String> {
        let inspect = || -> std::io::Result<Option<Self>> {
            let mut file = File::open(path)?;
            let mut magic = [0; 4];
            file.read_exact(&mut magic)?;
            if &magic == b"MSCF" {
                return Ok(Some(Self::Cab));
            }
            if &magic[..2] != b"MZ" {
                return Ok(None);
            }
            let mut offset = [0; 4];
            file.seek(SeekFrom::Start(0x3c))?;
            file.read_exact(&mut offset)?;
            file.seek(SeekFrom::Start(u32::from_le_bytes(offset).into()))?;
            let mut headers = [0; 26];
            file.read_exact(&mut headers)?;
            let machine = u16::from_le_bytes([headers[4], headers[5]]);
            // IMAGE_FILE_MACHINE_ARM / THUMB / ARMNT, PE32.
            Ok((&headers[..4] == b"PE\0\0"
                && matches!(machine, 0x01c0 | 0x01c2 | 0x01c4)
                && headers[24..26] == [0x0b, 0x01])
            .then_some(Self::Pe))
        };
        inspect()
            .map_err(|error| format!("Could not read artifact header: {error}"))?
            .ok_or_else(|| "Expected a Microsoft CAB or ARM PE32 image".to_owned())
    }

    fn oid(self) -> &'static [u8] {
        match self {
            Self::Pe => b"\x2b\x06\x01\x04\x01\x82\x37\x02\x01\x0f",
            Self::Cab => b"\x2b\x06\x01\x04\x01\x82\x37\x02\x01\x19",
        }
    }
}

/// Validate the finalizer's unsigned PE input without invoking signing tools.
pub fn require_unsigned_pe(path: &Path) -> Result<(), String> {
    if !matches!(Format::read(path)?, Format::Pe) {
        return Err("Build finalization requires an ARM PE32 executable or DLL".to_owned());
    }
    let inspect = || -> std::io::Result<bool> {
        let mut file = File::open(path)?;
        let mut offset = [0; 4];
        file.seek(SeekFrom::Start(0x3c))?;
        file.read_exact(&mut offset)?;
        let header = u64::from(u32::from_le_bytes(offset));
        file.seek(SeekFrom::Start(header + 20))?;
        let mut size = [0; 2];
        file.read_exact(&mut size)?;
        let size = usize::from(u16::from_le_bytes(size));
        let mut optional = [0; 136];
        if size < 96 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        file.seek(SeekFrom::Start(header + 24))?;
        let available = size.min(optional.len());
        file.read_exact(&mut optional[..available])?;
        let directories = u32::from_le_bytes(optional[92..96].try_into().unwrap());
        if directories <= 4 {
            return Ok(false);
        }
        if size < optional.len() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(optional[128..136].iter().any(|&byte| byte != 0))
    };
    match inspect() {
        Ok(false) => Ok(()),
        Ok(true) => Err("Build finalization requires an unsigned PE input".to_owned()),
        Err(error) => Err(format!("Could not read the PE optional header: {error}")),
    }
}

type Bytes<'a> = &'a [u8];
const BAD_DER: &str = "Invalid or unsupported Authenticode DER";

/// Consume one definite-length DER value. No decoding of certificates,
/// signature algorithms, keys or cryptographic data takes place here.
fn take<'a>(input: &mut Bytes<'a>, tag: u8) -> Result<Bytes<'a>, &'static str> {
    let &[actual, size, ref rest @ ..] = *input else {
        return Err(BAD_DER);
    };
    if actual != tag {
        return Err(BAD_DER);
    }
    let (length, rest) = if size < 128 {
        (usize::from(size), rest)
    } else {
        let count = usize::from(size & 127);
        if count == 0 || count > size_of::<usize>() {
            return Err(BAD_DER);
        }
        let (length_bytes, rest) = rest.split_at_checked(count).ok_or(BAD_DER)?;
        let length = length_bytes
            .iter()
            .fold(0usize, |n, &b| (n << 8) | usize::from(b));
        if length < 128 || length_bytes[0] == 0 {
            return Err(BAD_DER);
        }
        (length, rest)
    };
    let (value, rest) = rest.split_at_checked(length).ok_or(BAD_DER)?;
    *input = rest;
    Ok(value)
}

fn only(input: Bytes<'_>, tag: u8) -> Result<Bytes<'_>, &'static str> {
    let mut rest = input;
    let value = take(&mut rest, tag)?;
    if !rest.is_empty() {
        return Err(BAD_DER);
    }
    Ok(value)
}

fn indirect_data<'a>(der: Bytes<'a>, profile: Option<Profile>) -> Result<Bytes<'a>, &'static str> {
    let mut source = der;
    let mut info = take(&mut source, 0x30)?;
    // Some osslsigncode releases leave bytes from the input after the
    // generated extract-data envelope. Only the first value is output data.
    if profile.is_some() && !source.is_empty() {
        return Err(BAD_DER);
    }
    if take(&mut info, 0x06)? != b"\x2a\x86\x48\x86\xf7\x0d\x01\x07\x02" {
        return Err(BAD_DER);
    }
    let mut signed = only(only(info, 0xa0)?, 0x30)?;
    take(&mut signed, 0x02)?;
    let algorithms = take(&mut signed, 0x31)?;
    if let Some(profile) = profile {
        check_algorithm(only(algorithms, 0x30)?, profile)?;
    }
    let mut indirect = take(&mut signed, 0x30)?;
    if take(&mut indirect, 0x06)? != b"\x2b\x06\x01\x04\x01\x82\x37\x02\x01\x04" {
        return Err(BAD_DER);
    }
    only(only(indirect, 0xa0)?, 0x30)
}

fn check_algorithm(mut algorithm: Bytes<'_>, profile: Profile) -> Result<(), &'static str> {
    if take(&mut algorithm, 0x06)? != profile.digest_oid() {
        return Err("Signature digest does not match the selected profile");
    }
    if !algorithm.is_empty() && !only(algorithm, 0x05)?.is_empty() {
        return Err(BAD_DER);
    }
    Ok(())
}

fn digest(
    mut data: Bytes<'_>,
    format: Format,
    profile: Profile,
) -> Result<Bytes<'_>, &'static str> {
    let mut data_type = take(&mut data, 0x30)?;
    if take(&mut data_type, 0x06)? != format.oid() {
        return Err("Signature content type does not match the artifact");
    }
    let mut digest_info = only(data, 0x30)?;
    check_algorithm(take(&mut digest_info, 0x30)?, profile)?;
    only(digest_info, 0x04)
}

pub fn compare(
    signature: &[u8],
    verified: &[u8],
    expected: &[u8],
    format: Format,
    profile: Profile,
) -> Result<(), &'static str> {
    if indirect_data(signature, Some(profile))? != verified {
        return Err("Verified PKCS#7 content does not match the Authenticode content");
    }
    let calculated = digest(indirect_data(expected, None)?, format, profile)?;
    if digest(verified, format, profile)? != calculated {
        return Err("Artifact digest does not match the signature");
    }
    Ok(())
}
