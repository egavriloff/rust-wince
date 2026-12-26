//! Separate chaining with dense key/value storage and cached hashes.
use super::TryReserveError;
pub use crate::hash::{DefaultHasher, RandomState};
use alloc::vec::{self, Vec};
use core::{
    borrow::Borrow,
    fmt,
    hash::{BuildHasher, Hash},
    iter::Map,
    mem,
    ops::Index,
    slice,
};

const END: usize = usize::MAX;
#[derive(Clone)]
struct Link {
    hash: usize,
    next: usize,
}

// links[i] describes pairs[i]. Buckets and next fields hold indices or END.
// Rebuilding never invokes user code, even when keys have interior mutability.
#[derive(Clone)]
struct Table<K, V> {
    pairs: Vec<(K, V)>,
    links: Vec<Link>,
    heads: Vec<usize>,
}
impl<K, V> Table<K, V> {
    fn capacity(&self) -> usize {
        self.heads
            .len()
            .min(self.links.capacity())
            .min(self.pairs.capacity())
    }
    fn rebuild(&mut self, n: usize) {
        self.heads.resize(n, END);
        self.heads.fill(END);
        for (i, link) in self.links.iter_mut().enumerate() {
            link.next = mem::replace(&mut self.heads[link.hash % n], i);
        }
    }
    fn reserve(&mut self, n: usize) -> Result<(), TryReserveError> {
        if n <= self.capacity() - self.pairs.len() {
            return Ok(());
        }
        // Grow all buffers before publishing any new indices.
        self.links.try_reserve(n)?;
        self.pairs.try_reserve(n)?;
        let size = self
            .links
            .capacity()
            .min(self.pairs.capacity())
            .max(self.heads.len());
        self.heads.try_reserve(size - self.heads.len())?;
        self.rebuild(size);
        Ok(())
    }
    fn push(&mut self, hash: usize, k: K, v: V) -> usize {
        self.reserve(1).expect("hash table capacity");
        let i = self.pairs.len();
        let bucket = hash % self.heads.len();
        let next = mem::replace(&mut self.heads[bucket], i);
        self.links.push(Link { hash, next });
        self.pairs.push((k, v));
        i
    }
    fn redirect(&mut self, i: usize, to: usize) {
        let bucket = self.links[i].hash % self.heads.len();
        let mut previous = self.heads[bucket];
        if previous == i {
            self.heads[bucket] = to;
            return;
        }
        while self.links[previous].next != i {
            previous = self.links[previous].next
        }
        self.links[previous].next = to;
    }
    fn remove(&mut self, i: usize) -> (K, V) {
        self.redirect(i, self.links[i].next);
        let last = self.links.len() - 1;
        if last != i {
            self.redirect(last, i)
        }
        self.links.swap_remove(i);
        self.pairs.swap_remove(i)
    }
}

/// Expected constant time lookup. Iteration visits only live entries.
/// As in std, equal keys must hash equally and remain stable while stored.
#[derive(Clone)]
pub struct HashMap<K, V, S = RandomState> {
    table: Table<K, V>,
    builder: S,
}
pub type Iter<'a, K, V> = Map<slice::Iter<'a, (K, V)>, fn(&(K, V)) -> (&K, &V)>;
pub type IterMut<'a, K, V> = Map<slice::IterMut<'a, (K, V)>, fn(&mut (K, V)) -> (&K, &mut V)>;
pub type Keys<'a, K, V> = Map<slice::Iter<'a, (K, V)>, fn(&(K, V)) -> &K>;
pub type Values<'a, K, V> = Map<slice::Iter<'a, (K, V)>, fn(&(K, V)) -> &V>;
pub type ValuesMut<'a, K, V> = Map<slice::IterMut<'a, (K, V)>, fn(&mut (K, V)) -> &mut V>;
pub type IntoIter<K, V> = vec::IntoIter<(K, V)>;
pub type Drain<'a, K, V> = vec::Drain<'a, (K, V)>;
pub type IntoKeys<K, V> = Map<IntoIter<K, V>, fn((K, V)) -> K>;
pub type IntoValues<K, V> = Map<IntoIter<K, V>, fn((K, V)) -> V>;

impl<K, V> HashMap<K, V> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_capacity(n: usize) -> Self {
        Self::with_capacity_and_hasher(n, RandomState::new())
    }
}
impl<K, V, S> HashMap<K, V, S> {
    pub const fn with_hasher(builder: S) -> Self {
        Self {
            builder,
            table: Table {
                pairs: Vec::new(),
                links: Vec::new(),
                heads: Vec::new(),
            },
        }
    }
    pub fn with_capacity_and_hasher(n: usize, builder: S) -> Self {
        let mut m = Self::with_hasher(builder);
        m.reserve(n);
        m
    }
    pub fn hasher(&self) -> &S {
        &self.builder
    }
    pub fn len(&self) -> usize {
        self.table.pairs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn capacity(&self) -> usize {
        self.table.capacity()
    }
    pub fn try_reserve(&mut self, n: usize) -> Result<(), TryReserveError> {
        self.table.reserve(n)
    }
    pub fn reserve(&mut self, n: usize) {
        self.try_reserve(n).expect("hash table capacity")
    }
    pub fn shrink_to_fit(&mut self) {
        self.shrink_to(0)
    }
    pub fn shrink_to(&mut self, min: usize) {
        let size = self.len().max(min);
        if size < self.capacity() {
            self.table.rebuild(size);
            self.table.heads.shrink_to_fit();
            self.table.links.shrink_to(size);
            self.table.pairs.shrink_to(size);
        }
    }
    pub fn iter(&self) -> Iter<'_, K, V> {
        self.table.pairs.iter().map(|(k, v)| (k, v))
    }
    pub fn iter_mut(&mut self) -> IterMut<'_, K, V> {
        self.table.pairs.iter_mut().map(|(k, v)| (&*k, v))
    }
    pub fn keys(&self) -> Keys<'_, K, V> {
        self.table.pairs.iter().map(|p| &p.0)
    }
    pub fn values(&self) -> Values<'_, K, V> {
        self.table.pairs.iter().map(|p| &p.1)
    }
    pub fn values_mut(&mut self) -> ValuesMut<'_, K, V> {
        self.table.pairs.iter_mut().map(|p| &mut p.1)
    }
    pub fn into_keys(self) -> IntoKeys<K, V> {
        self.into_iter().map(|p| p.0)
    }
    pub fn into_values(self) -> IntoValues<K, V> {
        self.into_iter().map(|p| p.1)
    }
    pub fn drain(&mut self) -> Drain<'_, K, V> {
        self.table.heads.fill(END);
        self.table.links.clear();
        self.table.pairs.drain(..)
    }
    pub fn clear(&mut self) {
        drop(self.drain())
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        let mut i = 0;
        while i < self.len() {
            let (k, v) = &mut self.table.pairs[i];
            if keep(k, v) {
                i += 1
            } else {
                self.table.remove(i);
            }
        }
    }
}
impl<K: Hash + Eq, V, S: BuildHasher> HashMap<K, V, S> {
    fn find<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> (usize, Option<usize>)
    where
        K: Borrow<Q>,
    {
        let hash = self.builder.hash_one(key) as usize;
        let t = &self.table;
        if !t.heads.is_empty() {
            let mut i = t.heads[hash % t.heads.len()];
            while i != END {
                let link = &t.links[i];
                if link.hash == hash && t.pairs[i].0.borrow() == key {
                    return (hash, Some(i));
                }
                i = link.next;
            }
        }
        (hash, None)
    }
    pub fn get_key_value<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<(&K, &V)>
    where
        K: Borrow<Q>,
    {
        let (k, v) = &self.table.pairs[self.find(key).1?];
        Some((k, v))
    }
    pub fn get<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        Some(self.get_key_value(key)?.1)
    }
    pub fn get_mut<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let i = self.find(key).1?;
        Some(&mut self.table.pairs[i].1)
    }
    pub fn contains_key<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.get(key).is_some()
    }
    pub fn remove_entry<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<(K, V)>
    where
        K: Borrow<Q>,
    {
        let i = self.find(key).1?;
        Some(self.table.remove(i))
    }
    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        Some(self.remove_entry(key)?.1)
    }
    pub fn entry(&mut self, key: K) -> Entry<'_, K, V> {
        let (hash, index) = self.find(&key);
        let table = &mut self.table;
        match index {
            Some(i) => Entry::Occupied(OccupiedEntry { table, i }),
            None => Entry::Vacant(VacantEntry { table, key, hash }),
        }
    }
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        match self.entry(key) {
            Entry::Occupied(mut e) => Some(e.insert(value)),
            Entry::Vacant(e) => {
                e.insert(value);
                None
            }
        }
    }
    pub(super) fn replace_key(&mut self, key: K, value: V) -> Option<K> {
        let (hash, index) = self.find(&key);
        if let Some(i) = index {
            return Some(mem::replace(&mut self.table.pairs[i].0, key));
        }
        self.table.push(hash, key, value);
        None
    }
}

pub enum Entry<'a, K, V> {
    Occupied(OccupiedEntry<'a, K, V>),
    Vacant(VacantEntry<'a, K, V>),
}
pub struct OccupiedEntry<'a, K, V> {
    table: &'a mut Table<K, V>,
    i: usize,
}
pub struct VacantEntry<'a, K, V> {
    table: &'a mut Table<K, V>,
    key: K,
    hash: usize,
}
impl<'a, K, V> Entry<'a, K, V> {
    pub fn key(&self) -> &K {
        match self {
            Self::Occupied(e) => e.key(),
            Self::Vacant(e) => e.key(),
        }
    }
    pub fn and_modify(mut self, f: impl FnOnce(&mut V)) -> Self {
        if let Self::Occupied(e) = &mut self {
            f(e.get_mut())
        }
        self
    }
    pub fn or_insert(self, v: V) -> &'a mut V {
        self.or_insert_with(|| v)
    }
    pub fn or_default(self) -> &'a mut V
    where
        V: Default,
    {
        self.or_insert_with(V::default)
    }
    pub fn or_insert_with(self, f: impl FnOnce() -> V) -> &'a mut V {
        self.or_insert_with_key(|_| f())
    }
    pub fn or_insert_with_key(self, f: impl FnOnce(&K) -> V) -> &'a mut V {
        match self {
            Self::Occupied(e) => e.into_mut(),
            Self::Vacant(e) => {
                let v = f(e.key());
                e.insert(v)
            }
        }
    }
    pub fn insert_entry(self, v: V) -> OccupiedEntry<'a, K, V> {
        match self {
            Self::Occupied(mut e) => {
                e.insert(v);
                e
            }
            Self::Vacant(e) => e.insert_entry(v),
        }
    }
}
impl<'a, K, V> OccupiedEntry<'a, K, V> {
    pub fn key(&self) -> &K {
        &self.table.pairs[self.i].0
    }
    pub fn get(&self) -> &V {
        &self.table.pairs[self.i].1
    }
    pub fn get_mut(&mut self) -> &mut V {
        &mut self.table.pairs[self.i].1
    }
    pub fn into_mut(self) -> &'a mut V {
        &mut self.table.pairs[self.i].1
    }
    pub fn insert(&mut self, v: V) -> V {
        mem::replace(self.get_mut(), v)
    }
    pub fn remove_entry(self) -> (K, V) {
        self.table.remove(self.i)
    }
    pub fn remove(self) -> V {
        self.remove_entry().1
    }
}
impl<'a, K, V> VacantEntry<'a, K, V> {
    pub fn key(&self) -> &K {
        &self.key
    }
    pub fn into_key(self) -> K {
        self.key
    }
    pub fn insert(self, v: V) -> &'a mut V {
        self.insert_entry(v).into_mut()
    }
    pub fn insert_entry(self, v: V) -> OccupiedEntry<'a, K, V> {
        let i = self.table.push(self.hash, self.key, v);
        OccupiedEntry {
            table: self.table,
            i,
        }
    }
}

impl<K, V, S: Default> Default for HashMap<K, V, S> {
    fn default() -> Self {
        Self::with_hasher(S::default())
    }
}
impl<K: fmt::Debug, V: fmt::Debug, S> fmt::Debug for HashMap<K, V, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self).finish()
    }
}
impl<K: Eq + Hash, V: PartialEq, S: BuildHasher> PartialEq for HashMap<K, V, S> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}
impl<K: Eq + Hash, V: Eq, S: BuildHasher> Eq for HashMap<K, V, S> {}
impl<K: Eq + Hash + Borrow<Q>, Q: Eq + Hash + ?Sized, V, S: BuildHasher> Index<&Q>
    for HashMap<K, V, S>
{
    type Output = V;
    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("missing key")
    }
}
impl<K, V, S> IntoIterator for HashMap<K, V, S> {
    type Item = (K, V);
    type IntoIter = IntoIter<K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.table.pairs.into_iter()
    }
}
impl<'a, K, V, S> IntoIterator for &'a HashMap<K, V, S> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a, K, V, S> IntoIterator for &'a mut HashMap<K, V, S> {
    type Item = (&'a K, &'a mut V);
    type IntoIter = IterMut<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
impl<K: Eq + Hash, V, S: BuildHasher> Extend<(K, V)> for HashMap<K, V, S> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}
impl<'a, K: Eq + Hash + Copy, V: Copy, S: BuildHasher> Extend<(&'a K, &'a V)> for HashMap<K, V, S> {
    fn extend<I: IntoIterator<Item = (&'a K, &'a V)>>(&mut self, iter: I) {
        self.extend(iter.into_iter().map(|(&k, &v)| (k, v)))
    }
}
impl<K: Eq + Hash, V, S: BuildHasher + Default> FromIterator<(K, V)> for HashMap<K, V, S> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut map = Self::default();
        map.extend(iter);
        map
    }
}
impl<K: Eq + Hash, V, const N: usize> From<[(K, V); N]> for HashMap<K, V> {
    fn from(items: [(K, V); N]) -> Self {
        items.into_iter().collect()
    }
}
