//! Allocation-backed collections for small CE applications.
//! Default hash seeds may be predictable if CryptoAPI fails. See
//! [RandomState](crate::hash::RandomState) for fail-closed construction.
pub use alloc::collections::{
    BTreeMap, BTreeSet, BinaryHeap, LinkedList, TryReserveError, VecDeque, binary_heap, btree_map,
    btree_set, linked_list, vec_deque,
};
pub mod hash_map;
pub mod hash_set;
pub use hash_map::HashMap;
pub use hash_set::HashSet;
