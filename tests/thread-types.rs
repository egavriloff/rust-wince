#![no_std]
#![allow(dead_code)]
extern crate alloc;
use wince::{sync::*, thread};

fn positive() {
    fn shared<T: Send + Sync>() {}
    shared::<thread::Thread>();
    shared::<thread::JoinHandle<core::cell::Cell<u8>>>();
    shared::<Mutex<core::cell::Cell<u8>>>();
    let mut x = 1;
    thread::scope(|s| {
        s.spawn(|| x += 1);
    });
}

#[cfg(escape)]
fn escape() {
    let _h = thread::scope(|s| s.spawn(|| 42));
}

#[cfg(short)]
fn short() {
    thread::scope(|s| {
        let mut x = 0;
        s.spawn(|| x += 1);
    });
}

#[cfg(nested)]
fn nested() {
    thread::scope(|s| {
        s.spawn(|| {
            let mut x = 0;
            s.spawn(|| x += 1);
        });
    });
}

#[cfg(send)]
fn send() {
    thread::spawn(|| alloc::rc::Rc::new(1));
}

#[cfg(guard)]
fn guard() {
    fn movable<T: Send>() {}
    movable::<MutexGuard<'static, usize>>();
}

#[cfg(lazy)]
fn lazy() {
    fn shared<T: Sync>() {}
    shared::<LazyLock<core::cell::Cell<u8>>>();
}

#[cfg(local)]
fn local() {
    wince::thread_local! {static KEY:u32=0;}
    let _v = KEY.with(|x| x);
}
