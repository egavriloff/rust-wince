use crate::{child, native};
use alloc::{format, vec::Vec};
use core::{
    hint::black_box,
    sync::atomic::{AtomicU8, AtomicU16, AtomicU32, Ordering::*, fence},
};
use wince::{
    env, fs,
    io::{ErrorKind, Result, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::Duration,
};

// These checks are explicit failures, including inside worker closures.
// A panic from the SDK or an unwrap goes through the runtime panic reporter.
macro_rules! assert {
    ($condition:expr $(,)?) => {
        if !$condition {
            $crate::child::fail(stringify!($condition))
        }
    };
}
macro_rules! assert_eq {
    ($lhs:expr,$rhs:expr $(,)?) => {
        match (&$lhs, &$rhs) {
            (left, right) if left != right => {
                $crate::child::mismatch(stringify!($lhs), format_args!("{:?} != {:?}", left, right))
            }
            _ => (),
        }
    };
}
#[track_caller]
fn check(ok: bool) -> Result<()> {
    if !ok {
        child::fail("check failed")
    }
    Ok(())
}

#[path = "../../../examples/env/src/checks.rs"]
mod args;
#[path = "../../../examples/atomic/src/checks.rs"]
mod atomic;
#[path = "../../../examples/io/src/checks.rs"]
mod buffered;
#[path = "../../../examples/io/src/edge_cases.rs"]
mod edge;
#[path = "../../../examples/sync/src/checks.rs"]
mod sync;
#[path = "../../../examples/thread/src/checks.rs"]
mod threads;
#[path = "../../../examples/time/src/checks.rs"]
mod time;
#[path = "../../../examples/ffi/src/checks.rs"]
mod wide;

#[cfg(target_arch = "arm")]
#[path = "abi.rs"]
mod abi;
#[path = "collections_cases.rs"]
mod collections_cases;
#[path = "concurrency.rs"]
mod concurrency;
#[path = "expansion.rs"]
mod expansion;
#[path = "file_cases.rs"]
mod file_cases;
#[path = "net_cases.rs"]
mod net_cases;

pub struct Case {
    pub id: &'static str,
    pub ms: u32,
    pub expected: &'static str,
    pub test: fn(&str) -> Result<&'static str>,
}
impl Case {
    pub fn module(&self) -> &'static str {
        self.id.split('.').next().unwrap()
    }
}

macro_rules! case {
    ($id:literal,$ms:literal,$outcome:literal,with_note $test:expr) => {
        Case {
            id: $id,
            ms: $ms,
            expected: $outcome,
            test: $test,
        }
    };
    ($id:literal,$ms:literal,$outcome:literal,$test:expr) => {
        case!(
            $id,
            $ms,
            $outcome,
            with_note | dir | {
                let result: Result<()> = ($test)(dir);
                result.map(|()| "")
            }
        )
    };
    ($id:literal,|$dir:ident| $body:expr) => {
        case!($id, 30000, "pass", |$dir| $body)
    };
    ($id:literal,$body:expr) => {
        case!($id, 30000, "pass", |_| {
            $body;
            Ok(())
        })
    };
}

pub static CASES: &[Case] = &[
    case!("runner.success.v1", ()),
    case!("runner.assert.v1", 5000, "fail", |_| {
        assert_eq!(black_box(1), 2);
        Ok(())
    }),
    case!("runner.panic.v1", 5000, "panic", |_| panic!(
        "intentional panic"
    )),
    case!("runner.worker.v1", 5000, "panic", |_| {
        thread::spawn(|| panic!("worker panic")).join().unwrap();
        Ok(())
    }),
    case!("runner.nonzero.v1", 5000, "abnormal_exit", |_| {
        wince::process::exit(42)
    }),
    case!("runner.hang.v1", 2000, "timeout", |_| loop {
        thread::sleep(Duration::from_secs(1))
    }),
    case!("runner.missing.v1", 5000, "abnormal_exit", |_| {
        wince::process::exit(0)
    }),
    case!("runner.wrong_exit.v1", 5000, "abnormal_exit", |_| {
        child::wrong_exit()
    }),
    case!("runner.malformed.v1", 5000, "abnormal_exit", |_| {
        child::malformed()
    }),
    case!("runner.unknown.v1", 5000, "abnormal_exit", |_| child::fail(
        "unknown dispatch"
    )),
    case!("runner.skip.v1", 5000, "skip", |_| child::skip()),
    case!("runner.repeat1.v1", ()),
    case!("runner.repeat2.v1", ()),
    case!("runner.repeat3.v1", ()),
    case!("runtime.alloc.v1", allocation()),
    case!("certificates.memory_store.v1", |_dir| {
        certificate_memory_store()
    }),
    case!("runtime.realloc.v1", growth()),
    case!("runtime.cross_free.v1", cross_free()),
    case!("intrinsics.division.v1", division()),
    case!("intrinsics.float.v1", floats()),
    case!("intrinsics.memory.v1", memory()),
    #[cfg(target_arch = "arm")]
    case!("intrinsics.stack_alignment.v1", stack_alignment()),
    case!("atomic.rmw.v1", atomic::basic()),
    case!("atomic.mismatch.v1", mismatch()),
    case!("atomic.lanes.v1", lanes()),
    case!("atomic.seq_cst.v1", store_load()),
    case!("atomic.acquire.v1", publication(false)),
    case!("atomic.failed_cas.v1", publication(true)),
    case!("arc.weak.v1", atomic::weak()),
    case!(
        "ffi.cstr.v1",
        assert_eq!(alloc::ffi::CString::new("CE").unwrap().as_c_str(), c"CE")
    ),
    case!("ffi.roundtrip.v1", wide::basic()),
    case!("ffi.nul.v1", wide::nul()),
    case!("ffi.surrogate.v1", wide::surrogate()),
    case!("ffi.owned.v1", wide::owned()),
    case!("ffi.until.v1", wide::until()),
    case!("path.parts.v1", parts()),
    case!("path.push.v1", push()),
    case!("path.lexical.v1", lexical()),
    case!("fs.metadata.v1", |dir| metadata(Path::new(dir))),
    case!("fs.rename.v1", |dir| rename(Path::new(dir))),
    case!("fs.copy.v1", |dir| copy(Path::new(dir))),
    case!("fs.enumerate.v1", |dir| enumerate(Path::new(dir))),
    case!("fs.nested.v1", |dir| nested(Path::new(dir))),
    case!("fs.empty_tree.v1", |dir| empty_tree(Path::new(dir))),
    case!("fs.enumerate_errors.v1", |dir| enumerate_errors(Path::new(
        dir
    ))),
    case!("fs.exclusive.v1", |dir| exclusive(Path::new(dir))),
    case!("fs.append.v1", |dir| append(Path::new(dir))),
    case!("io.read_line.v1", |dir| buffered::read_line(&format!(
        r"{dir}\data"
    ))),
    case!("io.until.v1", |dir| buffered::until(&format!(
        r"{dir}\data"
    ))),
    case!("io.write.v1", |dir| buffered::write(&format!(
        r"{dir}\data"
    ))),
    case!("io.lines.v1", |dir| buffered::lines(&format!(
        r"{dir}\data"
    ))),
    case!("io.string.v1", |dir| buffered::text(&format!(
        r"{dir}\data"
    ))),
    case!("io.seek_read.v1", |dir| buffered::seek_read(&format!(
        r"{dir}\data"
    ))),
    case!("io.seek_write.v1", |dir| buffered::seek_write(&format!(
        r"{dir}\data"
    ))),
    case!("io.copy.v1", |dir| buffered::copy(
        &format!(r"{dir}\data"),
        &format!(r"{dir}\copy")
    )),
    case!("io.partial_read.v1", edge::test_read()?),
    case!("io.partial_write.v1", edge::test_write()?),
    case!("io.zero_capacity.v1", edge::test_zero_capacity()?),
    case!(
        "io.errors.v1",
        assert_eq!(
            wince::io::Error::from_raw_os_error(112).kind(),
            ErrorKind::StorageFull
        )
    ),
    case!("io.cursor.v1", expansion::cursor()?),
    case!("io.adapters.v1", expansion::adapters()?),
    case!("io.streams.v1", expansion::streams()?),
    case!("io.vectored.v1", expansion::vectored()?),
    case!("io.line_writer.v1", expansion::line_writer()?),
    case!("io.recovery.v1", expansion::recovery()?),
    case!("ffi.os_strings.v1", expansion::os_strings()),
    case!("path.components.v1", expansion::components()),
    case!("path.edit.v1", expansion::path_edit()),
    case!("fs.resize.v1", |dir| file_cases::resize(Path::new(dir))),
    case!("fs.duplicate.v1", |dir| file_cases::duplicate(Path::new(
        dir
    ))),
    case!("fs.permissions.v1", |dir| file_cases::permissions(
        Path::new(dir)
    )),
    case!("fs.times.v1", |dir| file_cases::times(Path::new(dir))),
    case!("fs.options.v1", |dir| file_cases::options(Path::new(dir))),
    case!("fs.literals.v1", |dir| file_cases::literals(Path::new(dir))),
    case!("time.instant.v1", time::instant()?),
    case!("time.system.v1", time::check_system()?),
    case!("thread.identity.v1", concurrency::identity()),
    #[cfg(target_arch = "arm")]
    case!("thread.stack.v1", concurrency::stack()),
    case!("thread.rejected.v1", concurrency::rejected()),
    case!("thread.tokens.v1", concurrency::tokens()),
    case!("thread.race.v1", concurrency::race()),
    case!("thread.scoped.v1", concurrency::scoped()),
    case!("mutex.extraction.v1", concurrency::extraction()),
    case!("once.waits.v1", concurrency::waits()),
    case!("barrier.generations.v1", concurrency::generations()),
    case!("lazy.concurrent.v1", concurrency::lazy()),
    case!("tls.isolation.v1", concurrency::isolation()),
    case!("tls.destruction.v1", concurrency::destruction()),
    case!("thread.join.v1", threads::basic()),
    case!("thread.string.v1", threads::join_string()),
    case!("thread.count.v1", threads::counters()),
    case!("thread.detach.v1", threads::detach()),
    case!("thread.stress.v1", 120000, "pass", |_| {
        threads::stress();
        Ok(())
    }),
    case!("mutex.recursive.v1", sync::test_mutex()),
    case!("mutex.contention.v1", sync::test_mutex_concurrent()),
    case!("condvar.one.v1", sync::test_condvar(1)),
    case!("condvar.all.v1", sync::test_condvar(4)),
    case!("condvar.timeout.v1", sync::test_timeout()),
    case!("condvar.predicate.v1", sync::test_wait_while()),
    case!("condvar.notify.v1", sync::test_timeout_notify()),
    case!("rwlock.guards.v1", sync::test_rwlock()),
    case!("rwlock.concurrent.v1", 120000, "pass", |_| {
        sync::test_rwlock_concurrent();
        Ok(())
    }),
    case!("once.concurrent.v1", sync::test_once()),
    case!("once_lock.publish.v1", sync::test_once_lock()),
    case!("once_lock.take.v1", sync::test_once_values()),
    case!("once_lock.drop.v1", sync::test_once_drop()),
    case!("mpsc.timeout.v1", sync::test_mpsc()),
    case!("mpsc.deadline.v1", deadline()),
    case!("mpsc.fifo.v1", sync::test_mpsc_fifo()),
    case!("mpsc.disconnect.v1", sync::test_mpsc_disconnect()),
    case!("mpsc.delayed.v1", sync::test_mpsc_delayed()),
    case!("mpsc.concurrent.v1", sync::test_mpsc_concurrent()),
    case!("bounded.full.v1", sync::test_bounded_channel()),
    case!("bounded.disconnect.v1", sync::test_bounded_disconnect()),
    case!("bounded.blocking.v1", sync::test_bounded_concurrent()),
    case!("bounded.blocked_drop.v1", sync::test_bounded_blocked_drop()),
    case!("bounded.concurrent.v1", sync::test_bounded_many()),
    case!("rendezvous.handoff.v1", sync::test_rendezvous()),
    case!(
        "rendezvous.disconnect.v1",
        sync::test_rendezvous_disconnect()
    ),
    case!("rendezvous.timeout.v1", sync::test_rendezvous_timeout()),
    case!("rendezvous.try_send.v1", sync::test_rendezvous_concurrent()),
    case!("rendezvous.concurrent.v1", 120000, "pass", |_| {
        sync::test_rendezvous_many();
        Ok(())
    }),
    case!("rendezvous.race.v1", sync::test_rendezvous_race()),
    case!("env.parser.v1", args::test_parser()),
    case!("env.paths.v1", paths()?),
    case!("env.args.v1", arguments()?),
    case!("process.invalid.v1", |dir| invalid(dir)),
    case!("process.spawn.v1", process(false)?),
    case!("process.kill.v1", process(true)?),
    case!("collections.collisions.v1", collections_cases::collisions()),
    case!("collections.entry.v1", collections_cases::entry()),
    case!("collections.drops.v1", collections_cases::drops()),
    case!("collections.sets.v1", collections_cases::sets()),
    case!("collections.hashing.v1", collections_cases::hashing()),
    case!("env.os.v1", os_args()?),
    case!("process.wide.v1", wide_process()?),
    case!("net.addresses.v1", net_cases::addresses()),
    case!("net.lifecycle.v1", net_cases::lifecycle()?),
    case!("net.transfer.v1", net_cases::transfer()?),
    case!("net.half_close.v1", net_cases::half_close()?),
    case!("net.errors.v1", net_cases::errors()?),
    case!("net.resolve.v1", net_cases::resolve()?),
    case!("net.udp.v1", net_cases::udp()?),
    case!("net.udp_connected.v1", net_cases::udp_connected()?),
    case!("net.connect_timeout.v1", net_cases::connect_timeout()?),
    case!(
        "net.tcp_timeout.v1",
        net_cases::report(net_cases::tcp_timeout())
    ),
    case!(
        "net.tcp_backpressure.v1",
        net_cases::report(net_cases::tcp_backpressure())
    ),
    case!(
        "net.udp_timeout.v1",
        net_cases::report(net_cases::udp_timeout())
    ),
    case!("net.nonblocking.v1", net_cases::nonblocking()?),
    case!(
        "net.options.v1",
        30000,
        "pass",
        with_note | _ | Ok(net_cases::report(net_cases::options()))
    ),
    case!("net.clones.v1", net_cases::clones()?),
    case!(
        "net.shared_timeout.v1",
        net_cases::report(net_cases::shared_timeout())
    ),
    #[cfg(target_arch = "arm")]
    case!("abi.registers.v1", abi::registers()),
    #[cfg(target_arch = "arm")]
    case!(
        "abi.worker.v1",
        30000,
        "pass",
        with_note | _ | abi::thread_entry()
    ),
    #[cfg(target_arch = "arm")]
    case!(
        "abi.window.v1",
        30000,
        "pass",
        with_note | _ | abi::dispatch()
    ),
    case!("atomic.fence_publication.v1", fence_publication()),
    case!("atomic.contended_lanes.v1", contended_lanes()),
    case!("ffi.push_once.v1", expansion::push_once()),
    case!("net.policy_race.v1", net_cases::policy_race()?),
];

fn allocation() {
    #[repr(align(256))]
    struct Aligned([u8; 257]);
    let data = black_box(alloc::boxed::Box::new(Aligned([42; 257])));
    assert_eq!(data.0.as_ptr() as usize % 256, 0);
    assert_eq!(data.0[256], 42);
}
fn growth() {
    let mut v = Vec::new();
    for i in 0..4096u32 {
        v.push(i);
    }
    assert!(v.iter().copied().eq(0..4096));
    let zero = alloc::vec![0u8;8193];
    assert!(black_box(zero).iter().all(|n| *n == 0));
}
fn cross_free() {
    let v = alloc::vec![99u32;1024];
    thread::spawn(move || {
        assert_eq!(v[999], 99);
        drop(v)
    })
    .join()
    .unwrap();
}
fn division() {
    let x = black_box(u64::MAX);
    let y = black_box(1u64 << 32);
    assert_eq!(x / y, 0xffffffff);
    assert_eq!(x % y, 0xffffffff);
    assert_eq!(black_box(i64::MIN) / black_box(3), -3074457345618258602);
    assert_eq!(black_box(-17i64) % black_box(5), -2);
    assert_eq!(
        black_box(u128::MAX) / black_box(1u128 << 64),
        u64::MAX as u128
    );
    assert_eq!(
        black_box(0x100000001u64).wrapping_mul(black_box(3)),
        0x300000003
    );
    assert_eq!(x >> black_box(63), 1);
}
fn floats() {
    assert_eq!(black_box(21.0f64) / black_box(0.5), 42.0);
    assert_eq!(black_box(4294967297u64) as f64, 4294967297.0);
    assert!((black_box(0f32) / black_box(0f32)).is_nan());
    assert!((black_box(1.0f64) / black_box(0.0)).is_infinite());
}
#[cfg(target_arch = "arm")]
#[inline(never)]
fn stack_alignment() {
    let remainder: u32;
    // SAFETY: reads SP without changing registers other than the output.
    unsafe {
        core::arch::asm!("and {remainder}, sp, #7",
            remainder = out(reg) remainder, options(nomem, nostack, preserves_flags));
    }
    assert_eq!(remainder, 0);
}

fn memory() {
    let mut a = black_box(*b"0123456789");
    a.copy_within(1..black_box(8), 3);
    assert_eq!(&a, b"0121234567");
    a.copy_within(3..black_box(10), 1);
    a.copy_within(1..black_box(1), 0);
    assert_eq!(&a, b"0123456767");
}
fn mismatch() {
    let x = AtomicU32::new(black_box(17));
    assert_eq!(x.compare_exchange(0, 42, AcqRel, Acquire), Err(17));
    assert_eq!(x.load(Acquire), 17);
    x.store(99, Release);
    fence(SeqCst);
    assert_eq!(x.load(SeqCst), 99);
}
fn lanes() {
    #[repr(C, align(4))]
    struct Lanes(AtomicU8, AtomicU8, AtomicU16);
    let v = Lanes(AtomicU8::new(7), AtomicU8::new(255), AtomicU16::new(0xabcd));
    assert_eq!(v.1.fetch_add(1, SeqCst), 255);
    assert_eq!(v.2.compare_exchange(0, 1, AcqRel, Acquire), Err(0xabcd));
    assert_eq!(v.2.swap(1, SeqCst), 0xabcd);
    assert_eq!(v.0.load(Acquire), 7);
    assert_eq!(v.1.load(Acquire), 0);
}
fn store_load() {
    // The total order must prohibit both threads reading the initial zero.
    let pair = Arc::new((
        AtomicU32::new(0),
        AtomicU32::new(0),
        AtomicU32::new(0),
        AtomicU32::new(0),
    ));
    let worker = pair.clone();
    let thread = thread::spawn(move || {
        for i in 1..=256 {
            while worker.2.load(Acquire) != i {
                thread::yield_now()
            }
            worker.1.store(1, SeqCst);
            let observed = worker.0.load(SeqCst);
            worker.3.store(observed, Relaxed);
            worker.2.store(0, Release);
        }
    });
    for i in 1..=256 {
        pair.0.store(0, Relaxed);
        pair.1.store(0, Relaxed);
        pair.2.store(i, Release);
        pair.0.store(1, SeqCst);
        let observed = pair.1.load(SeqCst);
        while pair.2.load(Acquire) != 0 {
            thread::yield_now()
        }
        assert!(observed == 1 || pair.3.load(Relaxed) == 1);
    }
    thread.join().unwrap();
}

fn publication(cas: bool) {
    // Use atomic payloads so the probe itself remains data-race free.
    let pair = Arc::new((AtomicU32::new(0), AtomicU32::new(0)));
    let reader = pair.clone();
    let worker = thread::spawn(move || {
        for i in 1..=256 {
            loop {
                let value = if cas {
                    reader
                        .0
                        .compare_exchange(u32::MAX, 0, AcqRel, Acquire)
                        .unwrap_err()
                } else {
                    reader.0.load(Acquire)
                };
                if value == i {
                    break;
                }
                thread::yield_now()
            }
            assert_eq!(reader.1.load(Relaxed), !i);
            reader.0.store(0, Release);
        }
    });
    for i in 1..=256u32 {
        while pair.0.load(Acquire) != 0 {
            thread::yield_now()
        }
        pair.1.store(!i, Relaxed);
        pair.0.store(i, Release);
    }
    worker.join().unwrap();
}
fn deadline() {
    use wince::sync::mpsc::{RecvTimeoutError, channel};
    let (_tx, rx) = channel::<u8>();
    assert_eq!(
        rx.recv_deadline(wince::time::Instant::now()),
        Err(RecvTimeoutError::Timeout)
    );
}

fn parts() {
    let p = Path::new(r"\Storage Card\notes.md");
    assert!(p.is_absolute());
    assert_eq!(p.file_name(), Some("notes.md"));
    assert_eq!(p.file_stem(), Some("notes"));
    assert_eq!(p.extension(), Some("md"));
    assert_eq!(p.parent(), Some(Path::new(r"\Storage Card")));
}
fn push() {
    let mut p = PathBuf::from(r"\Storage Card");
    p.push("documents");
    p.push("notes.md");
    assert_eq!(p.as_str(), r"\Storage Card\documents\notes.md");
    assert!(p.pop());
    assert_eq!(p.as_str(), r"\Storage Card\documents");
    p.push(r"\root");
    assert_eq!(p.as_str(), r"\root");
}
fn lexical() {
    assert!(Path::new("x//y") != Path::new("x/y"));
    assert_eq!(Path::new("x/.").file_name(), None);
    assert_eq!(Path::new("\\").parent(), None);
}
fn metadata(dir: &Path) -> Result<()> {
    let p = dir.join("file");
    assert!(dir.exists() && dir.try_exists()? && dir.is_dir() && !dir.is_file());
    assert!(!p.exists() && !p.try_exists()?);
    fs::write(&p, "hello")?;
    assert!(p.exists() && p.try_exists()? && p.is_file() && !p.is_dir());
    assert_eq!(p.metadata()?.len(), 5);
    assert!(fs::metadata(dir)?.is_dir());
    fs::remove_file(p)
}
fn rename(dir: &Path) -> Result<()> {
    let p = dir.join("original.md");
    let q = dir.join("заметки.md");
    fs::write(&p, "Hello")?;
    fs::rename(&p, &q)?;
    assert!(!p.try_exists()?);
    assert_eq!(fs::read_to_string(q)?, "Hello");
    Ok(())
}
fn copy(dir: &Path) -> Result<()> {
    let p = dir.join("original");
    let q = dir.join("copy");
    fs::write(&p, "Hello")?;
    for _ in 0..2 {
        assert_eq!(fs::copy(&p, &q)?, 5);
        assert_eq!(fs::read(&q)?, b"Hello");
        fs::write(&q, "Old content")?;
    }
    Ok(())
}
fn enumerate(dir: &Path) -> Result<()> {
    assert!(fs::read_dir(dir)?.next().is_none());
    let p = dir.join("заметки.md");
    fs::write(&p, "hi")?;
    let mut entries = fs::read_dir(dir)?;
    let entry = entries.next().ok_or(ErrorKind::NotFound)??;
    assert_eq!(entry.file_name(), "заметки.md");
    assert!(entry.metadata()?.is_file());
    assert_eq!(entry.path(), p);
    assert_eq!(entry.path().extension(), Some("md"));
    assert!(entries.next().is_none());
    Ok(())
}
fn nested(dir: &Path) -> Result<()> {
    let root = dir.join("nested");
    let deep = root.join("level2").join("level3");
    fs::create_dir(&root)?;
    fs::create_dir_all(&deep)?;
    fs::create_dir_all(&deep)?;
    assert!(deep.is_dir());
    fs::write(root.join("first"), "a")?;
    fs::write(deep.join("second"), "b")?;
    assert_eq!(fs::read_to_string(deep.join("second"))?, "b");
    fs::remove_dir_all(&root)?;
    assert_eq!(
        fs::metadata(root).err().unwrap().kind(),
        ErrorKind::NotFound
    );
    Ok(())
}
fn empty_tree(dir: &Path) -> Result<()> {
    let empty = dir.join("empty");
    fs::create_dir(&empty)?;
    let mut entries = fs::read_dir(&empty)?;
    assert!(entries.next().is_none());
    assert!(entries.next().is_none());
    drop(entries);
    fs::remove_dir_all(&empty)?;
    assert!(!empty.try_exists()?);

    let tree = dir.join("tree");
    let branch = tree.join("branch");
    fs::create_dir_all(branch.join("leaf"))?;
    fs::create_dir(tree.join("sibling"))?;
    fs::write(branch.join("file"), "contents")?;
    fs::remove_dir_all(&tree)?;
    assert!(!tree.try_exists()?);
    Ok(())
}
fn enumerate_errors(dir: &Path) -> Result<()> {
    assert!(matches!(
        fs::read_dir(dir.join("missing")),
        Err(e) if e.kind() == ErrorKind::NotFound
    ));
    let file = dir.join("file");
    fs::write(&file, "contents")?;
    assert!(matches!(
        fs::read_dir(&file),
        Err(e) if e.kind() == ErrorKind::InvalidInput
    ));
    assert!(matches!(
        fs::remove_dir_all(&file),
        Err(e) if e.kind() == ErrorKind::InvalidInput
    ));
    assert_eq!(fs::read(&file)?, b"contents");
    Ok(())
}
fn exclusive(dir: &Path) -> Result<()> {
    let p = dir.join("journal");
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    let mut f = options.open(&p)?;
    f.write_all(b"kept")?;
    f.sync_all()?;
    assert!(options.open(&p).is_err());
    assert!(fs::create_dir(dir).is_err());
    drop(f);
    assert_eq!(fs::read(p)?, b"kept");
    Ok(())
}
fn append(dir: &Path) -> Result<()> {
    let p = dir.join("append");
    let mut options = fs::File::options();
    options.append(true).create(true);
    let mut a = options.open(&p)?;
    let mut b = options.open(&p)?;
    a.write_all(b"A")?;
    b.write_all(b"B")?;
    a.write_all(b"C")?;
    a.sync_all()?;
    b.sync_all()?;
    drop((a, b));
    assert_eq!(fs::read(p)?, b"ABC");
    Ok(())
}
fn paths() -> Result<()> {
    assert_eq!(env::current_exe()?.as_str(), native::executable().unwrap());
    assert!(env::temp_dir()?.is_absolute());
    Ok(())
}
fn arguments() -> Result<()> {
    let raw = env::raw_command_line()?;
    assert_eq!(raw, native::command().unwrap());
    let mut args = env::args()?;
    assert_eq!(args.next().unwrap(), native::executable().unwrap());
    assert!(args.eq(raw.split_ascii_whitespace()));
    Ok(())
}

// Only bootstrap paths select executables. A broken SDK path query must
// not redirect a probe to a different application.
fn invalid(dir: &str) -> Result<()> {
    for name in ["", "a\0b", &format!(r"{dir}\missing.exe")] {
        if let Ok(mut child) = Command::new(name).spawn() {
            stop(&mut child);
            child::fail("invalid program accepted")
        }
    }
    if let Ok(mut child) = Command::new(native::executable().unwrap())
        .arg("a\0b")
        .spawn()
    {
        stop(&mut child);
        child::fail("embedded nul accepted")
    }
    Ok(())
}

const ARGS: [&str; 7] = [
    "--probe",
    "hello",
    "hello world",
    "Привет мир",
    "",
    "a\"b",
    "\\Storage Card\\",
];
pub fn probe() {
    if native::command().as_deref() == Some("\"--probe\" \"sleep\"") {
        thread::sleep(Duration::from_secs(4));
        wince::process::exit(9)
    }
    if !env::args().is_ok_and(|args| args.skip(1).eq(ARGS)) {
        wince::process::exit(65)
    }
    // Return through the ordinary entry macro to check the normal zero exit.
}

fn stop(c: &mut wince::process::Child) -> wince::process::ExitStatus {
    let kill = c.kill();
    match c.wait_timeout(Duration::from_secs(3)) {
        Ok(Some(status)) => {
            if let Err(e) = kill {
                child::fail(&format!("kill: {e}"))
            }
            status
        }
        Err(e) => child::infrastructure(e.raw_os_error().map(|n| n as u32), "helper reap error"),
        Ok(None) => child::infrastructure(
            kill.err().and_then(|e| e.raw_os_error()).map(|n| n as u32),
            "helper reap timed out",
        ),
    }
}

fn process(kill: bool) -> Result<()> {
    let mut command = Command::new(native::executable().unwrap());
    if kill {
        command.args(["--probe", "sleep"]);
    } else {
        command.args(ARGS);
    }
    let mut c = match command.spawn() {
        Ok(child) => child,
        Err(e) if e.kind() == ErrorKind::InvalidData => {
            child::infrastructure(None, "missing helper handle")
        }
        Err(e) => return Err(e),
    };
    // No early return between spawn and confirmed reap. Helpers never spawn,
    // show UI, or depend on a signal from this child to exit.
    let poll = c.try_wait();
    let limit = c.wait_timeout(Duration::MAX);
    let short = if kill {
        Some(c.wait_timeout(Duration::from_micros(1)))
    } else {
        None
    };
    let status = if kill {
        stop(&mut c)
    } else {
        match c.wait_timeout(Duration::from_secs(6)) {
            Ok(Some(s)) => s,
            _ => {
                stop(&mut c);
                child::fail("helper wait failed")
            }
        }
    };
    assert!(c.id() != 0);
    assert_eq!(limit.unwrap_err().kind(), ErrorKind::InvalidInput);
    if kill {
        assert_eq!(poll?, None);
        assert_eq!(short.unwrap()?, None);
        assert_eq!(status.code(), Some(1));
    } else {
        if let Some(early) = poll? {
            assert_eq!(early, status)
        }
        assert!(status.success());
        assert_eq!(status.code(), Some(0));
    }
    assert_eq!(c.wait_timeout(Duration::ZERO)?, Some(status));
    assert_eq!(c.try_wait()?, Some(status));
    assert_eq!(c.wait()?, status);
    c.kill()?;
    Ok(())
}

fn os_args() -> Result<()> {
    let mut args = env::args_os()?;
    assert_eq!(args.next().unwrap(), env::current_exe()?.into_os_string());
    assert!(args.eq(env::args()?.skip(1).map(wince::ffi::OsString::from)));
    assert!(
        env::raw_command_line_os()?
            .encode_wide()
            .eq(native::command().unwrap().encode_utf16())
    );
    assert!(env::temp_dir()?.as_os_str().encode_wide().all(|u| u != 0));
    Ok(())
}

fn wide_args() -> [wince::ffi::OsString; 4] {
    use wince::ffi::OsString;
    [
        "--probe".into(),
        "wide".into(),
        OsString::new(),
        OsString::from_wide(&[0xd800, 9, 92, 34, 32, 0xdc00, 92, 92]),
    ]
}

pub fn wide_probe() -> ! {
    let ok = env::args_os().is_ok_and(|args| args.skip(1).eq(wide_args()))
        && env::args().is_err_and(|e| e.kind() == ErrorKind::InvalidData)
        && env::raw_command_line_os().is_ok_and(|s| s.to_str().is_none());
    wince::process::exit(if ok { -17 } else { 65 })
}

fn wide_process() -> Result<()> {
    let exe = native::executable().unwrap();
    let mut command = Command::new(&exe);
    command.args(wide_args());
    assert_eq!(command.get_program(), exe.as_str());
    assert!(
        command
            .get_args()
            .eq(wide_args().iter().map(|s| s.as_os_str()))
    );
    for _ in 0..2 {
        let mut c = match command.spawn() {
            Ok(c) => c,
            Err(e) if e.kind() == ErrorKind::InvalidData => {
                child::infrastructure(None, "missing wide helper handle")
            }
            Err(e) => return Err(e),
        };
        let waited = c.wait_timeout(Duration::from_secs(6));
        if !matches!(waited, Ok(Some(_))) {
            stop(&mut c);
        }
        let repeated = c.try_wait();
        if let Err(e) = c.close() {
            child::infrastructure(e.raw_os_error().map(|n| n as u32), "wide helper close")
        }
        let status = waited?.ok_or(ErrorKind::Other)?;
        assert_eq!(repeated?, Some(status));
        assert_eq!(status.into_raw(), (-17i32) as u32);
        assert_eq!(status.code(), Some(-17));
    }
    Ok(())
}

// Relaxed payload words keep a failed publication observable without
// introducing a data race. Acknowledgement prevents overwriting a round.
fn fence_publication() {
    let pair = Arc::new((AtomicU32::new(0), AtomicU32::new(0)));
    let reader = pair.clone();
    let worker = thread::spawn(move || {
        for i in 1..=512u32 {
            while reader.0.load(Relaxed) != i {
                thread::yield_now();
            }
            fence(Acquire);
            assert_eq!(reader.1.load(Relaxed), !i);
            reader.0.store(0, Release);
        }
    });
    for i in 1..=512u32 {
        while pair.0.load(Acquire) != 0 {
            thread::yield_now();
        }
        pair.1.store(!i, Relaxed);
        fence(Release);
        pair.0.store(i, Relaxed);
    }
    worker.join().unwrap();
}

fn contended_lanes() {
    #[repr(C, align(4))]
    struct Word(AtomicU8, AtomicU8, AtomicU16);
    let word = Arc::new(Word(
        AtomicU8::new(0),
        AtomicU8::new(0x5a),
        AtomicU16::new(0),
    ));
    let start = Arc::new(wince::sync::Barrier::new(2));
    let ready = start.clone();
    let other = word.clone();
    let worker = thread::spawn(move || {
        ready.wait();
        for i in 0..1023u16 {
            assert_eq!(other.2.compare_exchange(i, i + 1, AcqRel, Acquire), Ok(i));
            if i % 8 == 0 {
                thread::yield_now()
            }
        }
    });
    start.wait();
    for i in 0..1023u16 {
        assert_eq!(word.0.fetch_add(1, SeqCst), i as u8);
        if i % 8 == 0 {
            thread::yield_now()
        }
    }
    worker.join().unwrap();
    assert_eq!(word.0.load(Acquire), 255);
    assert_eq!(word.1.load(Acquire), 0x5a);
    assert_eq!(word.2.load(Acquire), 1023);
}

fn certificate_memory_store() -> Result<()> {
    use wince::certificates::CertStore;

    let exe = env::current_exe()?;
    let directory = exe.parent().ok_or(ErrorKind::InvalidInput)?;
    let der = match fs::read(directory.join("memory-fixture.der")) {
        Ok(der) => der,
        Err(error) if error.kind() == ErrorKind::NotFound => child::skip(),
        Err(error) => return Err(error),
    };
    for _ in 0..2 {
        let mut store = CertStore::memory()?;
        assert!(!store.contains_der(&der)?);
        let empty = store.add_der(&[]).unwrap_err();
        assert_eq!(empty.kind(), ErrorKind::InvalidInput);
        assert!(empty.raw_os_error().is_none());
        let invalid = store.add_der(&[0x30, 0x00]).unwrap_err();
        assert_eq!(invalid.operation(), "CertAddEncodedCertificateToStore");
        assert!(invalid.raw_os_error().is_some());
        store.add_der(&der)?;
        assert!(store.add_der(&der).is_err());
        // This takes an early enumeration exit and releases its context.
        assert!(store.contains_der(&der)?);
        let mut count = 0;
        store.for_each_der(|found| {
            assert_eq!(found, der.as_slice());
            count += 1;
        })?;
        assert_eq!(count, 1);
        assert!(store.remove_der(&der)?);
        assert!(!store.contains_der(&der)?);
        assert!(!store.remove_der(&der)?);
        store.close()?;
    }
    Ok(())
}
