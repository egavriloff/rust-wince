//! Sets backed by the same table as HashMap.
use super::{HashMap, TryReserveError, hash_map};
use crate::hash::RandomState;
use core::{
    borrow::Borrow,
    fmt,
    hash::{BuildHasher, Hash},
    iter::{Chain, Map},
};

#[derive(Clone)]
pub struct HashSet<T, S = RandomState> {
    map: HashMap<T, (), S>,
}
pub type Iter<'a, T> = hash_map::Keys<'a, T, ()>;
pub type IntoIter<T> = hash_map::IntoKeys<T, ()>;
pub type Drain<'a, T> = Map<hash_map::Drain<'a, T, ()>, fn((T, ())) -> T>;

impl<T> HashSet<T> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_capacity(n: usize) -> Self {
        Self {
            map: HashMap::with_capacity(n),
        }
    }
}
impl<T, S> HashSet<T, S> {
    pub const fn with_hasher(builder: S) -> Self {
        Self {
            map: HashMap::with_hasher(builder),
        }
    }
    pub fn with_capacity_and_hasher(n: usize, builder: S) -> Self {
        Self {
            map: HashMap::with_capacity_and_hasher(n, builder),
        }
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
    pub fn capacity(&self) -> usize {
        self.map.capacity()
    }
    pub fn reserve(&mut self, n: usize) {
        self.map.reserve(n)
    }
    pub fn try_reserve(&mut self, n: usize) -> Result<(), TryReserveError> {
        self.map.try_reserve(n)
    }
    pub fn shrink_to(&mut self, n: usize) {
        self.map.shrink_to(n)
    }
    pub fn shrink_to_fit(&mut self) {
        self.map.shrink_to_fit()
    }
    pub fn hasher(&self) -> &S {
        self.map.hasher()
    }
    pub fn clear(&mut self) {
        self.map.clear()
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.map.retain(|k, _| keep(k))
    }
    pub fn drain(&mut self) -> Drain<'_, T> {
        self.map.drain().map(|p| p.0)
    }
    pub fn iter(&self) -> Iter<'_, T> {
        self.map.keys()
    }
}

pub struct Difference<'a, T, S> {
    iter: Iter<'a, T>,
    other: &'a HashSet<T, S>,
}
pub struct Intersection<'a, T, S> {
    iter: Iter<'a, T>,
    other: &'a HashSet<T, S>,
}
pub type Union<'a, T, S> = Chain<Iter<'a, T>, Difference<'a, T, S>>;
pub type SymmetricDifference<'a, T, S> = Chain<Difference<'a, T, S>, Difference<'a, T, S>>;
impl<'a, T: Eq + Hash, S: BuildHasher> Iterator for Difference<'a, T, S> {
    type Item = &'a T;
    fn next(&mut self) -> Option<Self::Item> {
        self.iter.find(|&v| !self.other.contains(v))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.iter.len()))
    }
}
impl<'a, T: Eq + Hash, S: BuildHasher> Iterator for Intersection<'a, T, S> {
    type Item = &'a T;
    fn next(&mut self) -> Option<Self::Item> {
        self.iter.find(|&v| self.other.contains(v))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.iter.len()))
    }
}
impl<T: Eq + Hash, S: BuildHasher> HashSet<T, S> {
    pub fn insert(&mut self, value: T) -> bool {
        self.map.insert(value, ()).is_none()
    }
    pub fn replace(&mut self, value: T) -> Option<T> {
        self.map.replace_key(value, ())
    }
    pub fn contains<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.map.contains_key(key)
    }
    pub fn get<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&T>
    where
        T: Borrow<Q>,
    {
        Some(self.map.get_key_value(key)?.0)
    }
    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.map.remove(key).is_some()
    }
    pub fn take<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<T>
    where
        T: Borrow<Q>,
    {
        Some(self.map.remove_entry(key)?.0)
    }
    pub fn is_subset(&self, other: &Self) -> bool {
        self.len() <= other.len() && self.iter().all(|k| other.contains(k))
    }
    pub fn is_superset(&self, other: &Self) -> bool {
        other.is_subset(self)
    }
    pub fn is_disjoint(&self, other: &Self) -> bool {
        self.intersection(other).next().is_none()
    }
    pub fn difference<'a>(&'a self, other: &'a Self) -> Difference<'a, T, S> {
        Difference {
            iter: self.iter(),
            other,
        }
    }
    pub fn intersection<'a>(&'a self, other: &'a Self) -> Intersection<'a, T, S> {
        let (small, large) = if self.len() <= other.len() {
            (self, other)
        } else {
            (other, self)
        };
        Intersection {
            iter: small.iter(),
            other: large,
        }
    }
    pub fn union<'a>(&'a self, other: &'a Self) -> Union<'a, T, S> {
        self.iter().chain(other.difference(self))
    }
    pub fn symmetric_difference<'a>(&'a self, other: &'a Self) -> SymmetricDifference<'a, T, S> {
        self.difference(other).chain(other.difference(self))
    }
}
impl<T, S: Default> Default for HashSet<T, S> {
    fn default() -> Self {
        Self::with_hasher(S::default())
    }
}
impl<T: fmt::Debug, S> fmt::Debug for HashSet<T, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self).finish()
    }
}
impl<T: Eq + Hash, S: BuildHasher> PartialEq for HashSet<T, S> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.is_subset(other)
    }
}
impl<T: Eq + Hash, S: BuildHasher> Eq for HashSet<T, S> {}
impl<T, S> IntoIterator for HashSet<T, S> {
    type Item = T;
    type IntoIter = IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.map.into_keys()
    }
}
impl<'a, T, S> IntoIterator for &'a HashSet<T, S> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<T: Eq + Hash, S: BuildHasher> Extend<T> for HashSet<T, S> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for k in iter {
            self.insert(k);
        }
    }
}
impl<'a, T: Eq + Hash + Copy, S: BuildHasher> Extend<&'a T> for HashSet<T, S> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) {
        self.extend(iter.into_iter().copied())
    }
}
impl<T: Eq + Hash, S: BuildHasher + Default> FromIterator<T> for HashSet<T, S> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut set = Self::default();
        set.extend(iter);
        set
    }
}
impl<T: Eq + Hash, const N: usize> From<[T; N]> for HashSet<T> {
    fn from(items: [T; N]) -> Self {
        items.into_iter().collect()
    }
}

/// CE extension modeled on the pinned Rust hash_set_entry API, which
/// remains unstable in std. Entries borrow the underlying table directly.
pub enum Entry<'a, T> {
    Occupied(OccupiedEntry<'a, T>),
    Vacant(VacantEntry<'a, T>),
}
pub struct OccupiedEntry<'a, T>(hash_map::OccupiedEntry<'a, T, ()>);
pub struct VacantEntry<'a, T>(hash_map::VacantEntry<'a, T, ()>);

impl<T: Hash + Eq, S: BuildHasher> HashSet<T, S> {
    pub fn entry(&mut self, value: T) -> Entry<'_, T> {
        match self.map.entry(value) {
            hash_map::Entry::Occupied(e) => Entry::Occupied(OccupiedEntry(e)),
            hash_map::Entry::Vacant(e) => Entry::Vacant(VacantEntry(e)),
        }
    }
}
impl<'a, T> Entry<'a, T> {
    pub fn get(&self) -> &T {
        match self {
            Self::Occupied(e) => e.get(),
            Self::Vacant(e) => e.get(),
        }
    }
    pub fn insert(self) -> OccupiedEntry<'a, T> {
        match self {
            Self::Occupied(e) => e,
            Self::Vacant(e) => OccupiedEntry(e.0.insert_entry(())),
        }
    }
    pub fn or_insert(self) {
        self.insert();
    }
}
impl<T> OccupiedEntry<'_, T> {
    pub fn get(&self) -> &T {
        self.0.key()
    }
    pub fn remove(self) -> T {
        self.0.remove_entry().0
    }
}
impl<T> VacantEntry<'_, T> {
    pub fn get(&self) -> &T {
        self.0.key()
    }
    pub fn into_value(self) -> T {
        self.0.into_key()
    }
    pub fn insert(self) {
        self.0.insert(());
    }
}
