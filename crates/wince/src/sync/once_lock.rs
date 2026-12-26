use core::cell::UnsafeCell;
use core::mem::MaybeUninit;

use super::Once;

pub struct OnceLock<T> {
    once: Once,
    value: UnsafeCell<MaybeUninit<T>>,
}

unsafe impl<T: Send> Send for OnceLock<T> {}
unsafe impl<T: Send + Sync> Sync for OnceLock<T> {}

impl<T> OnceLock<T> {
    pub const fn new() -> Self {
        Self {
            once: Once::new(),
            value: UnsafeCell::new(MaybeUninit::uninit()),
        }
    }

    pub fn get(&self) -> Option<&T> {
        if self.once.is_completed() {
            Some(unsafe { (*self.value.get()).assume_init_ref() })
        } else {
            None
        }
    }

    pub fn get_mut(&mut self) -> Option<&mut T> {
        if self.once.is_completed() {
            Some(unsafe { self.value.get_mut().assume_init_mut() })
        } else {
            None
        }
    }

    pub fn get_or_init<F>(&self, function: F) -> &T
    where
        F: FnOnce() -> T,
    {
        self.once.call_once(|| {
            let value = function();

            unsafe {
                (*self.value.get()).write(value);
            }
        });

        self.get().expect("OnceLock is not initialized")
    }

    pub fn set(&self, value: T) -> Result<(), T> {
        let mut value = Some(value);

        self.get_or_init(|| value.take().unwrap());

        match value {
            Some(value) => Err(value),
            None => Ok(()),
        }
    }

    pub fn take(&mut self) -> Option<T> {
        if !self.once.is_completed() {
            return None;
        }

        self.once = Once::new();

        Some(unsafe { self.value.get_mut().assume_init_read() })
    }

    pub fn into_inner(mut self) -> Option<T> {
        self.take()
    }
}

impl<T> Default for OnceLock<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Drop for OnceLock<T> {
    fn drop(&mut self) {
        if self.once.is_completed() {
            unsafe {
                self.value.get_mut().assume_init_drop();
            }
        }
    }
}

impl<T> OnceLock<T> {
    pub fn wait(&self) -> &T {
        self.once.wait();
        self.get().unwrap()
    }
}
impl<T> From<T> for OnceLock<T> {
    fn from(value: T) -> Self {
        let cell = Self::new();
        cell.get_or_init(|| value);
        cell
    }
}
impl<T: Clone> Clone for OnceLock<T> {
    fn clone(&self) -> Self {
        self.get().cloned().map(Self::from).unwrap_or_default()
    }
}
impl<T: PartialEq> PartialEq for OnceLock<T> {
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}
impl<T: Eq> Eq for OnceLock<T> {}
