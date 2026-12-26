use alloc::string::String;
use core::{
    cell::Cell,
    hash::{BuildHasher, BuildHasherDefault, Hasher},
};
use wince::{
    collections::{HashMap, HashSet, hash_map::Entry},
    hash::{DefaultHasher, RandomState},
};

#[derive(Default)]
struct Collision;
impl Hasher for Collision {
    fn write(&mut self, _: &[u8]) {}
    fn finish(&self) -> u64 {
        7
    }
}

#[cfg_attr(test, test)]
pub fn collisions() {
    let mut m = HashMap::with_capacity_and_hasher(2, BuildHasherDefault::<Collision>::default());
    for i in 0..127 {
        assert_eq!(m.insert(i, i * 2), None)
    }
    for i in (0..127).step_by(3) {
        assert_eq!(m.remove(&i), Some(i * 2))
    }
    m.reserve(200);
    assert!(m.capacity() >= m.len() + 200);
    assert!(m.try_reserve(usize::MAX).is_err());
    let mut copy = m.clone();
    copy.insert(200, 1);
    m.shrink_to_fit();
    for i in 0..127 {
        assert_eq!(m.get(&i).copied(), (i % 3 != 0).then_some(i * 2))
    }
    assert_eq!(copy.remove(&200), Some(1));
    assert_eq!(copy, m);
}

#[cfg_attr(test, test)]
pub fn entry() {
    let mut m = HashMap::new();
    let key = || String::from("word");
    assert_eq!(*m.entry(key()).or_insert_with_key(String::len), 4);
    m.entry(key())
        .and_modify(|v| *v += 1)
        .or_insert_with(|| panic!());
    assert_eq!(m["word"], 5);
    assert_eq!(m.get_key_value("word").unwrap().0, key().as_str());
    let mut e = m.entry(key()).insert_entry(10);
    assert_eq!(e.insert(11), 10);
    assert_eq!(e.remove_entry(), (key(), 11));
    if let Entry::Vacant(e) = m.entry(key()) {
        *e.insert(1) += 1
    }
    assert_eq!(m.remove_entry("word"), Some((key(), 2)));
}

#[cfg_attr(test, test)]
pub fn drops() {
    struct Count<'a>(&'a Cell<u32>);
    impl Drop for Count<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1)
        }
    }
    let n = Cell::new(0);
    let mut m: HashMap<_, _> = (0..10).map(|i| (i, Count(&n))).collect();
    m.insert(0, Count(&n));
    m.retain(|i, _| i % 2 == 0);
    assert_eq!(n.get(), 6);
    let size = m.capacity();
    let mut drain = m.drain();
    assert_eq!(drain.len(), 5);
    drop(drain.next());
    drop(drain);
    assert_eq!(n.get(), 11);
    assert_eq!(m.capacity(), size);
    m.insert(1, Count(&n));
    drop(m);
    assert_eq!(n.get(), 12);
}

#[cfg_attr(test, test)]
pub fn sets() {
    let mut a = HashSet::from([1, 2, 2, 3]);
    let b = HashSet::from([2, 4]);
    assert_eq!(a.union(&b).count(), 4);
    assert_eq!(a.intersection(&b).copied().next(), Some(2));
    assert_eq!(a.symmetric_difference(&b).count(), 3);
    assert_eq!(a.replace(2), Some(2));
    assert!(a.remove(&2));
    assert!(a.is_disjoint(&b));
    assert_eq!(a.drain().count(), 2);
    assert!(a.is_empty());
    a.entry(7).or_insert();
    assert_eq!(a.entry(7).insert().remove(), 7);
    assert_eq!(a.entry(3).insert().remove(), 3);
    let mut strings = HashSet::from([String::from("a")]);
    assert_eq!(strings.take("a"), Some(String::from("a")));
}

#[cfg_attr(test, test)]
pub fn hashing() {
    let state = RandomState::new();
    assert_eq!(state.hash_one("key"), state.clone().hash_one("key"));
    assert_eq!(
        DefaultHasher::new().finish(),
        DefaultHasher::default().finish()
    );
    let mut map = HashMap::from([(1, 2), (3, 4)]);
    for (k, v) in &mut map {
        *v += k
    }
    assert_eq!(map.keys().len(), 2);
    assert_eq!(map.values().sum::<i32>(), 10);
    assert_eq!(map.into_values().sum::<i32>(), 10);
}

#[test]
fn differential() {
    let mut map = HashMap::new();
    let mut reference = std::collections::BTreeMap::new();
    let mut state = 1u32;
    for i in 0..5000 {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let k = (state >> 16) % 131;
        match state % 5 {
            0 | 1 => assert_eq!(map.remove(&k), reference.remove(&k)),
            2 => {
                *map.entry(k).or_default() += 1;
                *reference.entry(k).or_default() += 1;
            }
            _ => assert_eq!(map.insert(k, i), reference.insert(k, i)),
        }
        if i % 50 == 0 {
            map.shrink_to_fit();
            assert_eq!(map.len(), reference.len());
            assert!(reference.iter().all(|(k, v)| map.get(k) == Some(v)));
        }
    }
}
