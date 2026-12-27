//! Shared by the host harness and the isolated CE child.
use alloc::{string::String, vec, vec::Vec};
use wince::{
    ffi::{OsStr, OsString},
    io::{
        self, BufReader, BufWriter, Cursor, ErrorKind, IoSlice, IoSliceMut, LineWriter, Result,
        prelude::*,
    },
    path::{Component, Path, PathBuf},
};

#[cfg_attr(test, test)]
pub fn cursor() -> Result<()> {
    let mut c = Cursor::new(vec![1, 2]);
    c.seek(SeekFrom::End(2))?;
    c.write_all(&[5])?;
    assert_eq!(c.get_ref(), &[1, 2, 0, 0, 5]);
    assert_eq!(
        c.seek(SeekFrom::Current(-6)).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(c.position(), 5);
    c.set_position(u64::MAX);
    assert!(c.seek_relative(1).is_err());
    assert_eq!(c.write(b"x").unwrap_err().kind(), ErrorKind::InvalidInput);
    assert!(c.fill_buf()?.is_empty());
    c.rewind()?;
    c.split_mut().1[0] = 9;
    assert_eq!(c.into_inner()[0], 9);
    let mut fixed = Cursor::new([0; 2]);
    assert_eq!(
        fixed.write_all(b"abc").unwrap_err().kind(),
        ErrorKind::WriteZero
    );
    assert_eq!(fixed.into_inner(), *b"ab");
    Ok(())
}
use wince::io::SeekFrom;

#[cfg_attr(test, test)]
pub fn adapters() -> Result<()> {
    struct Interrupted(bool);
    impl Read for Interrupted {
        fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
            if !self.0 {
                self.0 = true;
                return Err(ErrorKind::Interrupted.into());
            }
            if buf.is_empty() {
                return Ok(0);
            }
            buf[0] = 42;
            Ok(1)
        }
    }
    assert_eq!(Interrupted(false).bytes().next(), Some(Ok(42)));
    let mut chain = (&b"ab"[..]).chain(&b"cd"[..]);
    assert_eq!(chain.read(&mut [])?, 0);
    let mut take = chain.by_ref().take(3);
    assert_eq!(take.by_ref().bytes().collect::<Result<Vec<_>>>()?, b"abc");
    assert_eq!(take.limit(), 0);
    assert!(take.fill_buf()?.is_empty());
    take.set_limit(1);
    assert_eq!(take.fill_buf()?, b"d");
    take.consume(1);
    assert!(take.into_inner().fill_buf()?.is_empty());
    Ok(())
}

#[cfg_attr(test, test)]
pub fn streams() -> Result<()> {
    assert_eq!(
        io::read_to_string(io::repeat(0)).unwrap_err().kind(),
        ErrorKind::OutOfMemory
    );
    let mut direct = BufReader::with_capacity(2, Cursor::new(b"abcd"));
    assert_eq!(direct.fill_buf()?, b"ab");
    direct.consume(2);
    direct.read_exact(&mut [0; 2])?;
    direct.seek_relative(-1)?;
    assert_eq!(direct.fill_buf()?, b"d");
    assert_eq!(io::empty().seek(SeekFrom::End(-2))?, 0);
    assert_eq!(
        io::copy(&mut io::repeat(7).take(100), &mut io::sink())?,
        100
    );
    assert_eq!(
        io::read_to_string(io::empty().chain(io::repeat(b'z').take(3)))?,
        "zzz"
    );
    let mut r = BufReader::with_capacity(2, Cursor::new(b"ab,c,,d,"));
    assert_eq!(r.skip_until(b',')?, 3);
    r.seek_relative(-1)?;
    assert_eq!(r.stream_position()?, 2);
    assert_eq!(r.buffer(), b",c");
    assert_eq!(r.skip_until(b',')?, 1);
    assert_eq!(
        BufRead::split(r, b',').collect::<Result<Vec<_>>>()?,
        [vec![b'c'], vec![], vec![b'd']]
    );
    Ok(())
}

#[derive(Debug, Default)]
struct Limited(Vec<u8>);
impl Write for Limited {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if self.0.len() >= 2 {
            return Err(ErrorKind::StorageFull.into());
        }
        let n = (2 - self.0.len()).min(buf.len());
        self.0.extend_from_slice(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> Result<()> {
        Err(ErrorKind::Other.into())
    }
}
impl Read for Limited {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if self.0.is_empty() {
            return Err(ErrorKind::Other.into());
        }
        let n = self.0.as_slice().read(buf)?;
        self.0.drain(..n);
        Ok(n)
    }
}

#[cfg_attr(test, test)]
pub fn vectored() -> Result<()> {
    let mut views = [IoSlice::new(b""), IoSlice::new(b"a"), IoSlice::new(b"bc")];
    let mut limited = Limited::default();
    assert_eq!(limited.write_vectored(&views)?, 1);
    assert_eq!(limited.write_vectored(&[])?, 0);
    let mut c = Cursor::new(Vec::new());
    assert_eq!(c.write_vectored(&views)?, 3);
    let mut rest = &mut views[..];
    IoSlice::advance_slices(&mut rest, 2);
    assert_eq!(&*rest[0], b"c");
    c.rewind()?;
    let (mut a, mut b) = ([0], [0; 2]);
    let mut dest = [
        IoSliceMut::new(&mut []),
        IoSliceMut::new(&mut a),
        IoSliceMut::new(&mut b),
    ];
    assert_eq!(limited.read_vectored(&mut dest)?, 1);
    assert_eq!(&*dest[2], &[0, 0]);
    assert_eq!(c.read_vectored(&mut dest)?, 3);
    let mut tail = &mut dest[..];
    IoSliceMut::advance_slices(&mut tail, 1);
    assert_eq!(&*tail[0], b"bc");
    assert_eq!(a, [b'a']);
    Ok(())
}

#[cfg_attr(test, test)]
pub fn line_writer() -> Result<()> {
    let mut w = LineWriter::with_capacity(16, Vec::new());
    write!(w, "x{}", 7)?;
    assert!(w.get_ref().is_empty());
    w.write_all(b"\nabc\ndef")?;
    assert_eq!(w.get_ref(), b"x7\nabc\n");
    assert_eq!(w.into_inner()?, b"x7\nabc\ndef");
    let mut w = LineWriter::new(Limited::default());
    w.write_all(b"abcd")?;
    let error = w.into_inner().unwrap_err();
    assert_eq!(error.error().kind(), ErrorKind::StorageFull);
    let mut w = error.into_inner();
    assert_eq!(w.get_ref().0, b"ab");
    w.get_mut().0.clear();
    assert_eq!(w.into_inner()?.0, b"cd");
    Ok(())
}

#[cfg_attr(test, test)]
pub fn recovery() -> Result<()> {
    let mut w = BufWriter::new(Limited::default());
    w.by_ref().write_all(b"abc")?;
    let (err, w) = w.into_inner().unwrap_err().into_parts();
    assert_eq!(err.kind(), ErrorKind::StorageFull);
    let (mut inner, rest) = w.into_parts();
    assert_eq!(rest.unwrap(), b"c");
    assert_eq!(
        write!(inner, "oops").unwrap_err().kind(),
        ErrorKind::StorageFull
    );
    let mut text = String::from("!");
    assert_eq!(
        inner.read_to_string(&mut text).unwrap_err().kind(),
        ErrorKind::Other
    );
    assert_eq!(text, "!ab");
    let mut w = BufWriter::new(Vec::new());
    w.write_all(b"keep")?;
    let (out, pending) = w.into_parts();
    assert!(out.is_empty());
    assert_eq!(pending.unwrap(), b"keep");
    Ok(())
}

#[cfg_attr(test, test)]
pub fn os_strings() {
    let units = [0xd800, 0, 0x263a, 0xd83d, 0xde00, 0xdfff];
    let s = OsString::from_wide(&units);
    assert!(s.to_str().is_none());
    assert_eq!(s.to_string_lossy(), "�\0☺😀�");
    let mut s = s.into_string().unwrap_err();
    assert_eq!(s.encode_wide().collect::<Vec<_>>(), units);
    s.clear();
    s.push(OsString::from_wide(&[0xd83d]));
    s.push(OsString::from_wide(&[0xde00]));
    assert_eq!(s.into_string().unwrap(), "😀");
    assert_eq!(OsStr::new("文本").encode_wide().count(), 2);
}

#[cfg_attr(test, test)]
pub fn components() {
    let p = Path::new(r"/a//./b\../c/");
    let mut c = p.components();
    assert_eq!(c.next(), Some(Component::RootDir));
    assert_eq!(c.next_back(), Some(Component::Normal(OsStr::new("c"))));
    assert_eq!(c.next_back(), Some(Component::ParentDir));
    assert_eq!(c.as_path(), Path::new("a//./b"));
    assert!(p.starts_with(r"\a\b") && p.ends_with("../c"));
    assert_eq!(p.strip_prefix("/a/b").unwrap(), Path::new("../c"));
    assert_eq!(p.trim_prefix("a"), p);
    assert!(p.strip_prefix("/ab").is_err());
    assert_eq!(Path::new("./x").iter().next(), Some(OsStr::new(".")));
    assert_eq!(
        Path::new("a/b")
            .ancestors()
            .map(Path::as_str)
            .collect::<Vec<_>>(),
        ["a/b", "a", ""]
    );
    assert_eq!(Path::new("///").ancestors().count(), 1);
    assert_eq!(Path::new("").components().count(), 0);
}
#[cfg_attr(test, test)]
pub fn path_edit() {
    let mut p = PathBuf::with_capacity(32);
    p.push("root");
    p.push(".notes.tar.gz");
    assert_eq!(p.file_prefix(), Some(OsStr::new(".notes")));
    assert!(p.set_extension("xz") && p.add_extension("sig"));
    assert_eq!(p.as_str(), r"root\.notes.tar.xz.sig");
    assert!(p.set_extension(""));
    assert_eq!(p.extension(), Some("xz"));
    p.set_file_name(OsString::from_wide(&[0xd800]));
    assert!(p.to_str().is_none());
    let q = p.with_extension("txt");
    assert_eq!(q.extension(), Some("txt"));
    assert_eq!(q.file_stem_os().unwrap().encode_wide().next(), Some(0xd800));
    assert_eq!(q.with_file_name("new").as_str(), r"root\new");
    assert!(p.pop());
    assert_eq!(p.into_os_string(), "root");
    let mut root = PathBuf::from("/");
    assert!(!root.add_extension("no"));
    assert!(root.try_reserve(usize::MAX).is_err());
}

#[cfg(test)]
#[test]
fn unwind_recovery() {
    #[derive(Debug)]
    struct Panics;
    impl Write for Panics {
        fn write(&mut self, _: &[u8]) -> Result<usize> {
            panic!("inner write")
        }
        fn flush(&mut self) -> Result<()> {
            Ok(())
        }
    }
    let mut w = BufWriter::new(Panics);
    w.write_all(b"pending").unwrap();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.flush())).is_err());
    assert_eq!(w.into_parts().1.unwrap_err().into_inner(), b"pending");
}

#[cfg(test)]
#[test]
fn lexical_reference() {
    // Host std has the same single-root component model for forward slashes.
    for a in ["", ".", "..", "a", "β", "..."] {
        for b in ["", ".", "..", "二", ".dot"] {
            for c in ["", ".", "..", "c"] {
                let s = alloc::format!("{a}//{b}/{c}");
                let std_path = std::path::Path::new(&s);
                let path = Path::new(&s);
                let names = std_path
                    .iter()
                    .map(|n| match n.to_str().unwrap() {
                        "/" => "\\",
                        s => s,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    path.iter().map(|n| n.to_str().unwrap()).collect::<Vec<_>>(),
                    names
                );
                assert_eq!(
                    path.iter()
                        .rev()
                        .map(|n| n.to_str().unwrap())
                        .collect::<Vec<_>>(),
                    names.into_iter().rev().collect::<Vec<_>>()
                );
                assert_eq!(
                    path.parent().map(Path::as_str),
                    std_path.parent().map(|p| p.to_str().unwrap())
                );
            }
        }
    }
}

#[cfg(test)]
#[test]
fn all_wide_units() {
    let units = (0..=u16::MAX).collect::<Vec<_>>();
    let s = OsString::from_wide(&units);
    assert!(s.encode_wide().eq(units.iter().copied()));
    assert_eq!(s.to_string_lossy(), String::from_utf16_lossy(&units));
}

#[cfg(test)]
#[test]
#[should_panic(expected = "separator in extension")]
fn reject_separator() {
    PathBuf::from("a").set_extension("b/c");
}

#[cfg_attr(test, test)]
pub fn push_once() {
    use core::cell::Cell;
    struct Changing(Cell<bool>, OsString);
    impl AsRef<OsStr> for Changing {
        fn as_ref(&self) -> &OsStr {
            if self.0.replace(true) {
                OsStr::new("x")
            } else {
                &self.1
            }
        }
    }
    let low = Changing(Cell::new(false), OsString::from_wide(&[0xdc00, 97]));
    let mut name = OsString::from_wide(&[0xd800]);
    name.push(&low);
    assert_eq!(name.to_str(), Some("\u{10000}a"));
    assert!(name.encode_wide().eq([0xd800, 0xdc00, 97]));
    name.push(OsString::from_wide(&[0xd83d]));
    name.push(OsString::from_wide(&[0xde00]));
    assert_eq!(name.to_str(), Some("\u{10000}a😀"));
}
