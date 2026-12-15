//! Hash maps and sets for the integer keys of connectivity: point keys
//! ([`Key`](crate::uf::Key)), grid cells and our own indices (#3946).
//!
//! These keys are coordinates on our own 1 µm grid and positions in our own
//! lists, never text read from a file, so the fast non-keyed Fx hasher is safe
//! here and saves the std hasher's cost on every drag step and drop. A map
//! keyed by a name, a `String` or a file id keeps std's `HashMap`. Iteration
//! order is as arbitrary as std's: a caller that shows, saves or numbers what
//! it iterates sorts first.

/// A hash map over integer point, cell or index keys.
pub type PointMap<K, V> = rustc_hash::FxHashMap<K, V>;

/// A hash set over integer point, cell or index keys.
pub type PointSet<K> = rustc_hash::FxHashSet<K>;
