//! Exercise the real supervisor and journal with a deterministic OS substitute.
use crate::supervisor;
use std::cell::RefCell;

#[derive(Default)]
struct State {
    events: Vec<String>,
    launches: usize,
    fail_sync: Option<usize>,
    lose_child: bool,
    collision: bool,
    header: String,
}
thread_local! {static STATE:RefCell<State>=RefCell::new(State::default());}

pub mod cases {
    pub struct Case {
        pub id: &'static str,
        pub expected: &'static str,
        pub ms: u32,
    }
    impl Case {
        pub fn module(&self) -> &'static str {
            self.id.split('.').next().unwrap()
        }
    }
    pub static CASES: &[Case] = &[
        Case {
            id: "runner.assert.v1",
            expected: "fail",
            ms: 5000,
        },
        Case {
            id: "io.copy.v1",
            expected: "pass",
            ms: 5000,
        },
        Case {
            id: "io.lines.v1",
            expected: "pass",
            ms: 5000,
        },
    ];
}

pub mod child {
    pub fn directory(_: &str, run: &str) -> String {
        format!("root-{run}")
    }
    pub fn result_path(root: &str, n: u32) -> String {
        format!("{root}/{n}")
    }
}

pub mod native {
    use super::{STATE, cases::CASES};
    use crate::protocol::{Attempt, Process};
    pub type Os<T> = Result<T, u32>;
    pub fn executable() -> Os<String> {
        Ok("test.exe".into())
    }
    pub fn platform() -> Os<String> {
        Ok("Host fixture".into())
    }
    pub fn tick() -> u32 {
        0
    }
    pub fn create_dir(_: &str) -> Os<()> {
        STATE.with_borrow_mut(|s| {
            if std::mem::take(&mut s.collision) {
                Err(183)
            } else {
                Ok(())
            }
        })
    }
    pub fn remove_file(_: &str) -> Os<()> {
        Ok(())
    }
    pub struct Owned;
    impl Owned {
        pub fn create(_: &str) -> Os<Self> {
            Ok(Self)
        }
        pub fn event(&self, bytes: &[u8]) -> Os<()> {
            STATE.with_borrow_mut(|s| {
                if s.fail_sync == Some(s.events.len()) {
                    return Err(112);
                }
                s.events.push(String::from_utf8(bytes.to_vec()).unwrap());
                Ok(())
            })
        }
        pub fn read(_: &str) -> Os<Vec<u8>> {
            STATE.with_borrow(|s| {
                let index = s.launches - 1;
                let body = if index == 0 {
                    "fail - expected \"failure\" 😀\n"
                } else {
                    "pass - \n"
                };
                Ok(format!("{}{body}", s.header).into_bytes())
            })
        }
        pub fn close(self) -> Os<()> {
            Ok(())
        }
    }
    pub struct Spawn {
        pub child: Option<Owned>,
        pub thread_error: Option<u32>,
        pub pid: u32,
    }
    pub fn spawn(_: &str, command: &str) -> Os<Spawn> {
        let attempt = Attempt::parse(command).unwrap();
        STATE.with_borrow_mut(|s| {
            assert!(s.events.last().unwrap().contains("\"event\":\"start\""));
            assert_eq!(CASES[s.launches].id, attempt.id);
            s.header = attempt.header();
            s.launches += 1;
        });
        Ok(Spawn {
            child: Some(Owned),
            thread_error: None,
            pid: 42,
        })
    }
    impl Process for Owned {
        fn wait(&self, _: u32) -> Os<bool> {
            STATE.with_borrow(|s| Ok(!s.lose_child))
        }
        fn terminate(&self) -> Os<()> {
            Err(5)
        }
        fn exit(&self) -> Os<u32> {
            STATE.with_borrow(|s| Ok(if s.launches == 1 { 1 } else { 0 }))
        }
    }
}

#[test]
fn journal_and_exclusive_creation() {
    STATE.with_borrow_mut(|s| s.collision = true);
    let (text, ok) = supervisor::start("").unwrap();
    assert!(ok && text.contains("root-00000001"));
    STATE.with_borrow(|s| {
        assert_eq!(s.launches, 3);
        assert_eq!(s.events.len(), 8);
        assert!(s.events[7].contains("\"passed\":2"));
        if let Some(path) = std::env::var_os("WINCE_SAMPLE") {
            std::fs::write(path, s.events.concat()).unwrap();
        }
    })
}

#[test]
fn interrupted_journal_stops_before_next_spawn() {
    for index in 0..=4 {
        STATE.with_borrow_mut(|s| {
            *s = State {
                fail_sync: Some(index),
                ..State::default()
            }
        });
        assert!(supervisor::start("").unwrap_err().contains("112"));
        STATE.with_borrow(|s| {
            assert_eq!(s.events.len(), index);
            assert_eq!(s.launches, index / 2);
        });
    }
}
#[test]
fn cannot_reap_stops_scheduling() {
    STATE.with_borrow_mut(|s| s.lose_child = true);
    assert!(!supervisor::start("").unwrap().1);
    STATE.with_borrow(|s| {
        assert_eq!(s.launches, 1);
        assert_eq!(s.events.len(), 3);
        assert!(s.events[2].contains("unconfirmed"));
    })
}
#[test]
fn rejects_empty_selection_and_infinite_timeouts() {
    for command in [
        "--module missing",
        "--module io --module runner",
        "--timeout-ms 4294967295",
        "--timeout-ms 0",
    ] {
        assert!(supervisor::start(command).is_err())
    }
}
