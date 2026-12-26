use alloc::sync::Arc;

use core::sync::atomic::{AtomicUsize, Ordering, fence};

pub fn basic() {
    let value = AtomicUsize::new(10);

    assert_eq!(value.fetch_add(5, Ordering::SeqCst), 10);
    assert_eq!(value.fetch_sub(3, Ordering::SeqCst), 15);

    assert_eq!(
        value.compare_exchange(12, 42, Ordering::SeqCst, Ordering::SeqCst),
        Ok(12)
    );

    fence(Ordering::SeqCst);

    assert_eq!(value.load(Ordering::SeqCst), 42);
}

pub fn weak() {
    let shared = Arc::new(42u32);
    let weak = Arc::downgrade(&shared);

    assert_eq!(Arc::strong_count(&shared), 1);
    assert_eq!(Arc::weak_count(&shared), 1);

    let cloned = Arc::clone(&shared);

    assert_eq!(Arc::strong_count(&shared), 2);
    assert_eq!(*cloned, 42);

    drop(cloned);

    assert_eq!(Arc::strong_count(&shared), 1);
    assert_eq!(*weak.upgrade().unwrap(), 42);

    drop(shared);

    assert!(weak.upgrade().is_none());
}
