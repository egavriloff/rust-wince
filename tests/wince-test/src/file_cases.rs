use wince::{
    fs::{self, File, FileTimes},
    io::{ErrorKind, Read, Result, Seek, Write},
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

pub fn resize(dir: &Path) -> Result<()> {
    let p = dir.join("size");
    let mut f = File::create_new(&p)?;
    assert!(File::create_new(&p).is_err());
    f.write_all(b"abcde")?;
    f.set_len(2)?;
    assert_eq!(f.stream_position()?, 5);
    assert_eq!(f.metadata()?.len(), 2);
    f.set_len(8)?;
    f.sync_data()?;
    assert_eq!(f.stream_position()?, 5);
    assert_eq!(f.metadata()?.len(), 8);
    assert_eq!(
        f.set_len(u64::MAX).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    drop(f);
    let mut read = File::open(&p)?;
    assert!(read.set_len(1).is_err());
    assert_eq!(read.stream_position()?, 0);
    let mut bytes = [0; 2];
    read.read_exact(&mut bytes)?;
    assert_eq!(&bytes, b"ab");
    drop(read);
    fs::remove_file(p)
}
pub fn duplicate(dir: &Path) -> Result<()> {
    let p = dir.join("shared");
    let mut f = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&p)?;
    f.write_all(b"abcd")?;
    f.rewind()?;
    let copy = f.try_clone()?;
    let mut b = [0; 2];
    (&copy).read_exact(&mut b)?;
    assert_eq!(&b, b"ab");
    assert_eq!(f.stream_position()?, 2);
    drop(f);
    assert!(File::open(&p).is_err());
    (&copy).read_exact(&mut b)?;
    assert_eq!(&b, b"cd");
    drop(copy);
    let mut reopened = File::open(&p)?;
    reopened.read_exact(&mut b)?;
    assert_eq!(&b, b"ab");
    drop(reopened);
    fs::remove_file(p)
}
pub fn permissions(dir: &Path) -> Result<()> {
    let p = dir.join("attr");
    fs::write(&p, b"x")?;
    let mut perm = p.metadata()?.permissions();
    perm.set_readonly(true);
    fs::set_permissions(&p, perm.clone())?;
    let observed = p.metadata();
    perm.set_readonly(false);
    fs::set_permissions(&p, perm)?;
    assert!(observed?.permissions().readonly());
    assert!(!p.metadata()?.is_readonly());
    fs::remove_file(&p)?;
    assert!(fs::set_permissions(&p, dir.metadata()?.permissions()).is_err());
    Ok(())
}
pub fn times(dir: &Path) -> Result<()> {
    let p = dir.join("time");
    let f = File::create_new(&p)?;
    // Whole even seconds within the FAT date range.
    let t = UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    f.set_modified(t)?;
    assert_eq!(f.metadata()?.modified()?, t);
    drop(f);
    let next = t + Duration::from_secs(120);
    fs::set_times(&p, FileTimes::new().set_modified(next).set_accessed(t))?;
    let m = p.metadata()?;
    assert_eq!(m.modified()?, next);
    assert_eq!(File::open(&p)?.metadata()?.modified()?, next);
    for stamp in [m.accessed(), m.created()] {
        if let Err(e) = stamp {
            assert_eq!(e.kind(), ErrorKind::Unsupported)
        }
    }
    Ok(())
}
pub fn options(dir: &Path) -> Result<()> {
    let p = dir.join("mode");
    let mut opts = File::options();
    assert_eq!(opts.open(&p).unwrap_err().kind(), ErrorKind::InvalidInput);
    opts.append(true).truncate(true);
    assert_eq!(opts.open(&p).unwrap_err().kind(), ErrorKind::InvalidInput);
    opts.create_new(true).share_mode(4);
    assert_eq!(opts.open(&p).unwrap_err().kind(), ErrorKind::InvalidInput);
    let mut f = opts.share_mode(0).open(&p)?;
    assert!(File::open(&p).is_err());
    f.write_all(b"a")?;
    f.rewind()?;
    f.write_all(b"b")?;
    drop(f);
    assert_eq!(fs::read(&p)?, b"ab");
    Ok(())
}
pub fn literals(dir: &Path) -> Result<()> {
    let tree = dir.join("a/b");
    fs::DirBuilder::new().recursive(true).create(&tree)?;
    assert!(fs::exists(&tree)?);
    let p = tree.join("😀.txt");
    fs::write(&p, "ok")?;
    let entry = tree.read_dir()?.next().ok_or(ErrorKind::NotFound)??;
    assert!(entry.file_type()?.is_file());
    assert_eq!(entry.file_name(), "😀.txt");
    assert_eq!(fs::read(entry.path())?, b"ok");
    fs::write(tree.join("second"), b"next")?;
    let entries = tree.read_dir()?.collect::<Result<alloc::vec::Vec<_>>>()?;
    assert_eq!(entries.len(), 2);
    // The iterator and its native search handle are gone. The records
    // must keep both their original names and their native metadata.
    let first = entries.iter().find(|e| e.file_name() == "😀.txt").unwrap();
    let second = entries.iter().find(|e| e.file_name() == "second").unwrap();
    assert_eq!(first.path(), p);
    assert_eq!(first.metadata()?.len(), 2);
    assert_eq!(fs::read(second.path())?, b"next");
    for name in ["*", "?.txt", "bad\0name"] {
        assert_eq!(
            fs::metadata(tree.join(name)).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
    assert!(fs::create_dir_all(p.join("child")).is_err());
    assert_eq!(
        fs::remove_dir_all(tree.join("../b")).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert!(p.try_exists()?);
    fs::remove_dir_all(dir.join("a"))
}
