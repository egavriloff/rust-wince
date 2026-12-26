use super::OnceLock;
use core::{cell::UnsafeCell, ops::Deref};

/// Initialized on first force. Recursive force can deadlock. A panic aborts.
pub struct LazyLock<T, F = fn() -> T> {
    value: OnceLock<T>,
    init: UnsafeCell<Option<F>>,
}

// Only the winning initializer takes F. No shared reference to F escapes.
// T can be shared after publication and dropped on another thread.
unsafe impl<T: Send + Sync, F: Send> Sync for LazyLock<T, F> {}

impl<T, F: FnOnce() -> T> LazyLock<T, F> {
    pub const fn new(f: F) -> Self {
        Self {
            value: OnceLock::new(),
            init: UnsafeCell::new(Some(f)),
        }
    }
    pub fn force(this: &Self) -> &T {
        this.value.get_or_init(|| {
            // SAFETY: OnceLock grants exclusive initializer access.
            let f = unsafe { (*this.init.get()).take().unwrap() };
            f()
        })
    }
    pub fn force_mut(this: &mut Self) -> &mut T {
        Self::force(this);
        this.value.get_mut().unwrap()
    }
    pub fn get(this: &Self) -> Option<&T> {
        this.value.get()
    }
    pub fn get_mut(this: &mut Self) -> Option<&mut T> {
        this.value.get_mut()
    }
}
impl<T, F: FnOnce() -> T> Deref for LazyLock<T, F> {
    type Target = T;
    fn deref(&self) -> &T {
        Self::force(self)
    }
}
impl<T: Default> Default for LazyLock<T> {
    fn default() -> Self {
        Self::new(T::default)
    }
}
