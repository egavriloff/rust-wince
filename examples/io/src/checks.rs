use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use wince::fs::{self, File};
use wince::io::{BufRead, BufReader, BufWriter, ErrorKind, Read, Result, Seek, SeekFrom, Write};

use super::check;
pub fn seek_read(path: &str) -> Result<()> {
    fs::write(path, b"0123456789abcdef")?;

    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(8, file);

    let mut bytes = [0u8; 3];
    reader.read_exact(&mut bytes)?;
    check(&bytes == b"012")?;

    check(reader.buffer().len() == 5)?;
    check(reader.stream_position()? == 3)?;
    check(reader.buffer().len() == 5)?;

    check(reader.seek(SeekFrom::Current(2))? == 5)?;

    let mut bytes = [0u8; 2];
    reader.read_exact(&mut bytes)?;
    check(&bytes == b"56")?;

    check(reader.seek(SeekFrom::Current(-3))? == 4)?;
    reader.read_exact(&mut bytes)?;
    check(&bytes == b"45")?;

    check(reader.seek(SeekFrom::End(-2))? == 14)?;
    reader.read_exact(&mut bytes)?;
    check(&bytes == b"ef")?;

    reader.rewind()?;
    check(reader.stream_position()? == 0)?;

    drop(reader);

    Ok(())
}
pub fn seek_write(path: &str) -> Result<()> {
    let file = File::create(path)?;
    let mut writer = BufWriter::with_capacity(8, file);

    writer.write_all(b"abc")?;
    check(writer.buffer() == b"abc")?;

    check(writer.seek(SeekFrom::Start(1))? == 1)?;
    check(writer.buffer().is_empty())?;

    writer.write_all(b"Z")?;
    check(writer.seek(SeekFrom::End(0))? == 3)?;

    writer.write_all(b"!")?;
    writer.flush()?;
    drop(writer);

    check(fs::read_to_string(path)? == "aZc!")?;

    Ok(())
}
pub fn read_line(path: &str) -> Result<()> {
    let content = "First line\nВторая строка\nLast line";

    fs::write(path, content)?;

    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(8, file);

    check(reader.capacity() == 8)?;

    let mut line = String::new();

    let count = reader.read_line(&mut line)?;
    check(count == "First line\n".len())?;
    check(line == "First line\n")?;

    line.clear();

    let count = reader.read_line(&mut line)?;
    check(count == "Вторая строка\n".len())?;
    check(line == "Вторая строка\n")?;

    line.clear();

    let count = reader.read_line(&mut line)?;
    check(count == "Last line".len())?;
    check(line == "Last line")?;

    line.clear();

    check(reader.read_line(&mut line)? == 0)?;
    check(line.is_empty())?;

    drop(reader);

    Ok(())
}
pub fn until(path: &str) -> Result<()> {
    let content = "First line\nВторая строка\nLast line";

    fs::write(path, content)?;

    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(8, file);

    let mut bytes = Vec::new();

    let count = reader.read_until(b'\n', &mut bytes)?;
    check(count == "First line\n".len())?;
    check(bytes == b"First line\n")?;

    bytes.clear();

    reader.read_to_end(&mut bytes)?;
    check(bytes == "Вторая строка\nLast line".as_bytes())?;

    drop(reader);

    Ok(())
}
pub fn write(path: &str) -> Result<()> {
    let file = File::create(path)?;
    let mut writer = BufWriter::with_capacity(8, file);

    check(writer.capacity() == 8)?;

    writer.write_all(b"abc")?;
    check(writer.buffer() == b"abc")?;

    writer.write_all(b"def")?;
    check(writer.buffer() == b"abcdef")?;

    writer.write_all(b"ghi")?;
    check(writer.buffer() == b"ghi")?;

    writer.flush()?;
    check(writer.buffer().is_empty())?;

    writer.write_all(b"0123456789")?;
    check(writer.buffer().is_empty())?;

    writer.write_all(b"END")?;
    check(writer.buffer() == b"END")?;

    drop(writer);

    check(fs::read_to_string(path)? == "abcdefghi0123456789END")?;

    Ok(())
}
pub fn lines(path: &str) -> Result<()> {
    let content = "First\r\nВторая\n\nLast";

    fs::write(path, content)?;

    let file = File::open(path)?;
    let reader = BufReader::with_capacity(8, file);
    let mut lines = reader.lines();

    for expected in ["First", "Вторая", "", "Last"] {
        let line = lines.next().ok_or(ErrorKind::UnexpectedEof)??;

        check(line == expected)?;
    }

    check(lines.next().is_none())?;

    drop(lines);

    Ok(())
}
pub fn text(path: &str) -> Result<()> {
    let content = "First\r\nВторая\n\nLast";

    fs::write(path, content)?;

    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut text = String::from("Prefix: ");

    let count = reader.read_to_string(&mut text)?;

    check(count == content.len())?;
    check(text == format!("Prefix: {}", content))?;

    drop(reader);

    Ok(())
}
pub fn copy(path: &str, copy_path: &str) -> Result<()> {
    let content = "First\r\nВторая\n\nLast";

    fs::write(path, content)?;

    let file = File::open(path)?;
    let mut reader = BufReader::new(file);

    let file = File::create(copy_path)?;
    let mut writer = BufWriter::new(file);

    let count = wince::io::copy(&mut reader, &mut writer)?;

    check(count == content.len() as u64)?;

    writer.flush()?;

    drop(writer);
    drop(reader);

    check(fs::read_to_string(copy_path)? == content)?;

    Ok(())
}
