use alloc::{format, string::String, vec::Vec};
use core::fmt::Write as _;
use wince::fs::{self, File};
use wince::io::{ErrorKind, Result, Write as _};
use wince::path::{Path, PathBuf};
use wince::time::SystemTime;

use crate::protocol::json_string;

pub struct Report {
    pub dir: PathBuf,
    text: File,
    journal: File,
    events: Vec<String>,
    mode: &'static str,
}

pub const RESULTS: &str = "TrustResults";

impl Report {
    pub fn new(bundle: &Path, mode: &'static str) -> Result<Self> {
        let root = bundle.join(RESULTS);
        fs::create_dir_all(&root)?;
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok();
        // SAFETY: this API reads the millisecond tick counter without arguments.
        let tick = unsafe { wince_sys::coredll::GetTickCount() };
        let seconds = timestamp.map_or(0, |time| time.as_secs());
        for attempt in 0..100 {
            let dir = root.join(format!("{seconds:010}-{tick:08x}-{attempt:02}"));
            match fs::create_dir(&dir) {
                Ok(()) => {
                    let mut report = Self {
                        text: File::options()
                            .write(true)
                            .create_new(true)
                            .open(dir.join("report.txt"))?,
                        journal: File::options()
                            .write(true)
                            .create_new(true)
                            .open(dir.join("report.jsonl"))?,
                        events: Vec::new(),
                        dir,
                        mode,
                    };
                    let time = timestamp.map_or_else(|| "null".into(), |_| format!("{seconds}"));
                    report.record("run", mode, &format!("\"utc_unix_seconds\":{time},\"tick_ms\":{tick}"),
                        &format!("Device UTC Unix seconds {time}, tick {tick}. Authorization source unmeasured."))?;
                    return Ok(report);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    pub fn record(&mut self, kind: &str, name: &str, data: &str, text: &str) -> Result<()> {
        let event = format!(
            "{{\"event\":{},\"name\":{},{} }}",
            json_string(kind),
            json_string(name),
            data
        );
        writeln!(self.text, "{kind} {name}  {text}")?;
        self.text.sync_all()?;
        writeln!(self.journal, "{event}")?;
        self.journal.sync_all()?;
        self.events.push(event);
        Ok(())
    }

    pub fn finish(mut self, complete: bool) -> Result<PathBuf> {
        self.record(
            "finish",
            self.mode,
            &format!("\"complete\":{complete}"),
            if complete {
                "Recording complete."
            } else {
                "Recording incomplete."
            },
        )?;
        let mut document = format!(
            "{{\n  \"schema\":1,\n  \"mode\":{},\n  \"complete\":{complete},\n  \"device_authorization_source\":\"unmeasured\",\n  \"events\":[\n",
            json_string(self.mode)
        );
        document.push_str(&self.events.join(",\n"));
        let _ = writeln!(document, "\n  ]\n}}");
        let temporary = self.dir.join("report.tmp");
        write_sync(&temporary, document.as_bytes())?;
        fs::rename(&temporary, self.dir.join("report.json"))?;
        Ok(self.dir)
    }
}

pub fn write_sync(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = File::options().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
