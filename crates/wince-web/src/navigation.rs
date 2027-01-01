//! Bounded navigation stack independent of address editing and pending loads.
use alloc::vec::Vec;

pub struct History<T> {
    entries: Vec<T>,
    index: usize,
}

impl<T: PartialEq> History<T> {
    pub fn new(home: T) -> Self {
        Self {
            entries: alloc::vec![home],
            index: 0,
        }
    }
    pub fn current(&self) -> &T {
        &self.entries[self.index]
    }
    pub fn can_back(&self) -> bool {
        self.index > 0
    }
    pub fn can_forward(&self) -> bool {
        self.index + 1 < self.entries.len()
    }
    pub fn back(&mut self) -> Option<&T> {
        if !self.can_back() {
            return None;
        }
        self.index -= 1;
        Some(self.current())
    }
    pub fn forward(&mut self) -> Option<&T> {
        if !self.can_forward() {
            return None;
        }
        self.index += 1;
        Some(self.current())
    }
    pub fn push(&mut self, location: T) {
        if &location == self.current() {
            return;
        }
        self.entries.truncate(self.index + 1);
        if self.entries.len() == 64 {
            self.entries.remove(0);
        }
        self.entries.push(location);
        self.index = self.entries.len() - 1;
    }
    pub fn replace(&mut self, location: T) {
        self.entries[self.index] = location;
    }
    pub fn visited(&self) -> impl Iterator<Item = &T> {
        self.entries.iter().rev()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traversal_and_branching() {
        let mut h = History::new("home");
        h.push("a");
        h.push("b");
        assert_eq!(h.back(), Some(&"a"));
        assert_eq!(h.forward(), Some(&"b"));
        assert_eq!(h.back(), Some(&"a"));
        h.push("c");
        assert!(!h.can_forward());
        assert_eq!(h.visited().copied().collect::<Vec<_>>(), ["c", "a", "home"]);
    }
}
