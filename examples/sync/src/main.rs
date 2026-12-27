#![cfg_attr(target_arch = "arm", no_std)]
#![no_main]

extern crate alloc;

mod checks;
use checks::*;

#[wince::main]
fn main() {
    test_mutex();
    test_mutex_concurrent();
    test_condvar(1);
    test_condvar(4);
    test_timeout();
    test_wait_while();
    test_timeout_notify();
    test_rwlock();
    test_rwlock_concurrent();
    test_once();
    test_once_lock();
    test_once_values();
    test_once_drop();
    test_mpsc();
    test_mpsc_fifo();
    test_mpsc_disconnect();
    test_mpsc_delayed();
    test_mpsc_concurrent();
    test_bounded_channel();
    test_bounded_disconnect();
    test_bounded_concurrent();
    test_bounded_blocked_drop();
    test_bounded_many();
    test_rendezvous();
    test_rendezvous_disconnect();
    test_rendezvous_timeout();
    test_rendezvous_concurrent();
    test_rendezvous_many();
    test_rendezvous_race();
    wince::message_box("All synchronization tests passed!");
}
