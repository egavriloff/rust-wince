//! Bounded HTTP content decoding and RGB raster decoding. Alpha is retained
//! in the raster and composited against the paint background by the frontend.
use alloc::{vec, vec::Vec};
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;

pub const MAX_PIXELS: usize = 512 * 1024;
const MAX_AXIS: usize = 2048;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DecodeError;

#[derive(Debug)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

fn crc32(bytes: &[u8]) -> u32 {
    const fn table() -> [u32; 256] {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 8 {
                crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    }
    const TABLE: [u32; 256] = table();
    !bytes
        .iter()
        .fold(!0, |crc, &b| (crc >> 8) ^ TABLE[(crc as u8 ^ b) as usize])
}

/// Decode identity, zlib-wrapped deflate and a single gzip member.
pub fn content(
    bytes: Vec<u8>,
    encoding: Option<&str>,
    limit: usize,
) -> Result<Vec<u8>, DecodeError> {
    match encoding
        .map(str::trim)
        .unwrap_or("identity")
        .to_ascii_lowercase()
        .as_str()
    {
        "identity" if bytes.len() <= limit => Ok(bytes),
        "gzip" | "x-gzip" => gzip(&bytes, limit),
        "deflate" => decompress_to_vec_zlib_with_limit(&bytes, limit).map_err(|_| DecodeError),
        _ => Err(DecodeError),
    }
}

fn gzip(bytes: &[u8], limit: usize) -> Result<Vec<u8>, DecodeError> {
    if bytes.len() < 18 || bytes[..3] != [31, 139, 8] || bytes[3] & 0xe0 != 0 {
        return Err(DecodeError);
    }
    let footer = bytes.len() - 8;
    let flags = bytes[3];
    let mut pos = 10;
    if flags & 4 != 0 {
        let n = u16::from_le_bytes(
            bytes
                .get(pos..pos + 2)
                .ok_or(DecodeError)?
                .try_into()
                .map_err(|_| DecodeError)?,
        ) as usize;
        pos += 2 + n;
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            pos += bytes
                .get(pos..footer)
                .ok_or(DecodeError)?
                .iter()
                .position(|&b| b == 0)
                .ok_or(DecodeError)?
                + 1;
        }
    }
    if flags & 2 != 0 {
        let check = u16::from_le_bytes(
            bytes
                .get(pos..pos + 2)
                .ok_or(DecodeError)?
                .try_into()
                .map_err(|_| DecodeError)?,
        );
        if check != crc32(&bytes[..pos]) as u16 {
            return Err(DecodeError);
        }
        pos += 2;
    }
    let size =
        u32::from_le_bytes(bytes[footer + 4..].try_into().map_err(|_| DecodeError)?) as usize;
    if size > limit {
        return Err(DecodeError);
    }
    let data = bytes.get(pos..footer).ok_or(DecodeError)?;
    let mut out = vec![0; size];
    use miniz_oxide::inflate::{
        TINFLStatus,
        core::{
            DecompressorOxide, decompress, inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
        },
    };
    let (status, used, written) = decompress(
        &mut DecompressorOxide::new(),
        data,
        &mut out,
        0,
        TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
    );
    if status != TINFLStatus::Done
        || used != data.len()
        || written != size
        || u32::from_le_bytes(
            bytes[footer..footer + 4]
                .try_into()
                .map_err(|_| DecodeError)?,
        ) != crc32(&out)
    {
        return Err(DecodeError);
    }
    Ok(out)
}

fn extent(w: usize, h: usize) -> Result<usize, DecodeError> {
    if w == 0 || h == 0 || w > MAX_AXIS || h > MAX_AXIS {
        return Err(DecodeError);
    }
    w.checked_mul(h)
        .filter(|&n| n <= MAX_PIXELS)
        .ok_or(DecodeError)
}

pub fn decode(bytes: &[u8]) -> Result<Image, DecodeError> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(&bytes[8..])
    } else if bytes.starts_with(b"\xff\xd8") {
        jpeg(bytes)
    } else {
        Err(DecodeError)
    }
}

fn jpeg(bytes: &[u8]) -> Result<Image, DecodeError> {
    let options = DecoderOptions::new_safe()
        .set_max_width(MAX_AXIS)
        .set_max_height(MAX_AXIS)
        .set_strict_mode(true)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut jpg = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    jpg.decode_headers().map_err(|_| DecodeError)?;
    let info = jpg.info().ok_or(DecodeError)?;
    let (width, height) = (info.width as usize, info.height as usize);
    let expected = extent(width, height)? * 4;
    let rgba = jpg.decode().map_err(|_| DecodeError)?;
    if rgba.len() != expected {
        return Err(DecodeError);
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

fn be32(bytes: &[u8]) -> Result<u32, DecodeError> {
    Ok(u32::from_be_bytes(
        bytes.try_into().map_err(|_| DecodeError)?,
    ))
}

fn png(mut bytes: &[u8]) -> Result<Image, DecodeError> {
    let mut header = None;
    let mut compressed = Vec::new();
    let mut palette = &[][..];
    let mut transparency = &[][..];
    let mut ended = false;
    let mut chunks = 0;
    while !bytes.is_empty() {
        chunks += 1;
        if chunks > 4096 {
            return Err(DecodeError);
        }
        let count = be32(bytes.get(..4).ok_or(DecodeError)?)? as usize;
        let end = count
            .checked_add(12)
            .filter(|&n| n <= bytes.len())
            .ok_or(DecodeError)?;
        let name = &bytes[4..8];
        let data = &bytes[8..end - 4];
        if crc32(&bytes[4..end - 4]) != be32(&bytes[end - 4..end])? {
            return Err(DecodeError);
        }
        bytes = &bytes[end..];
        if header.is_none() && name != b"IHDR" {
            return Err(DecodeError);
        }
        match name {
            b"IHDR" if header.is_none() && count == 13 => {
                let w = be32(&data[..4])? as usize;
                let h = be32(&data[4..8])? as usize;
                extent(w, h)?;
                let depth = data[8] as usize;
                let mode = data[9];
                let channels = match (mode, depth) {
                    (0 | 3, 1 | 2 | 4 | 8) => 1,
                    (2, 8) => 3,
                    (4, 8) => 2,
                    (6, 8) => 4,
                    _ => return Err(DecodeError),
                };
                if data[10..] != [0, 0, 0] {
                    return Err(DecodeError);
                }
                header = Some((w, h, mode, depth, channels));
            }
            b"PLTE" if compressed.is_empty() && count > 0 && count <= 768 && count % 3 == 0 => {
                palette = data
            }
            b"tRNS" if compressed.is_empty() && count <= 256 => transparency = data,
            b"IDAT" => {
                if compressed.len().saturating_add(count) > 1024 * 1024 {
                    return Err(DecodeError);
                }
                compressed.extend_from_slice(data);
            }
            b"IEND" if count == 0 && bytes.is_empty() => {
                ended = true;
                break;
            }
            _ if name[0].is_ascii_uppercase() => return Err(DecodeError),
            _ => {}
        }
    }
    if !ended {
        return Err(DecodeError);
    }
    let (width, height, mode, depth, channels) = header.ok_or(DecodeError)?;
    let row = (width * channels * depth).div_ceil(8);
    let stride = row + 1;
    let size = stride * height;
    let mut scan = decompress_to_vec_zlib_with_limit(&compressed, size).map_err(|_| DecodeError)?;
    if scan.len() != size {
        return Err(DecodeError);
    }
    let bpp = (channels * depth).div_ceil(8);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let start = y * stride + 1;
        let filter = scan[start - 1];
        for x in 0..row {
            let a = if x >= bpp { scan[start + x - bpp] } else { 0 };
            let b = if y > 0 { scan[start + x - stride] } else { 0 };
            let c = if y > 0 && x >= bpp {
                scan[start + x - stride - bpp]
            } else {
                0
            };
            let predictor = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                4 => paeth(a, b, c),
                _ => return Err(DecodeError),
            };
            scan[start + x] = scan[start + x].wrapping_add(predictor);
        }
        let row = &scan[start..start + row];
        let mask = ((1u16 << depth) - 1) as u8;
        for x in 0..width {
            let sample =
                |index: usize| (row[index * depth / 8] >> (8 - depth - index * depth % 8)) & mask;
            let p = x * channels;
            let v = sample(p);
            let pixel = match mode {
                0 => {
                    let grey = (u16::from(v) * 255 / u16::from(mask)) as u8;
                    [
                        grey,
                        grey,
                        grey,
                        if transparency == [0, v] { 0 } else { 255 },
                    ]
                }
                2 => {
                    let (g, b) = (sample(p + 1), sample(p + 2));
                    [
                        v,
                        g,
                        b,
                        if transparency == [0, v, 0, g, 0, b] {
                            0
                        } else {
                            255
                        },
                    ]
                }
                3 => {
                    let i = usize::from(v);
                    let rgb = palette.get(3 * i..3 * i + 3).ok_or(DecodeError)?;
                    [
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        transparency.get(i).copied().unwrap_or(255),
                    ]
                }
                4 => [v, v, v, sample(p + 1)],
                6 => [v, sample(p + 1), sample(p + 2), sample(p + 3)],
                _ => return Err(DecodeError),
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let [da, db, dc] = [a, b, c].map(|n| (p - i16::from(n)).abs());
    if da <= db && da <= dc {
        a
    } else if db <= dc {
        b
    } else {
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raster_fixtures_and_corruption() {
        let png = include_bytes!("../../../tests/browser/bands.png");
        let jpg = include_bytes!("../../../tests/browser/bands.jpg");
        for wire in [&png[..], &jpg[..]] {
            let image = decode(wire).unwrap();
            assert_eq!((image.width, image.height), (116, 56));
            assert_eq!(image.rgba.len(), 116 * 56 * 4);
            assert!(image.rgba.chunks_exact(4).all(|p| p[3] == 255));
            assert!(decode(&wire[..16]).is_err());
        }
        let mut bad = png.to_vec();
        bad[29] ^= 0x10;
        assert!(decode(&bad).is_err());
    }

    #[test]
    fn gzip_and_deflate_bounds() {
        let gz = [
            31, 139, 8, 0, 0, 0, 0, 0, 0, 3, 203, 72, 205, 201, 201, 7, 0, 134, 166, 16, 54, 5, 0,
            0, 0,
        ];
        assert_eq!(content(gz.to_vec(), Some("gzip"), 5).unwrap(), b"hello");
        assert!(content(gz.to_vec(), Some("gzip"), 4).is_err());
        assert!(content(gz[..gz.len() - 1].to_vec(), Some("gzip"), 50).is_err());
        let deflate = miniz_oxide::deflate::compress_to_vec_zlib(b"bounded", 3);
        assert!(content(deflate.clone(), Some("deflate"), 2).is_err());
        assert_eq!(content(deflate, Some("deflate"), 7).unwrap(), b"bounded");
    }
}
