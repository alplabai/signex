//! Hash maps and sets for the integer keys of connectivity: point keys
//! ([`Key`](crate::uf::Key)), grid cells and our own indices (#3946).
//!
//! Point keys and grid cells come from the coordinates in the sheet file, so a
//! crafted file chooses them. The hasher is foldhash's quality one with a
//! random seed per process and per map: a file made offline cannot know the
//! seed, so it cannot aim its keys at one bucket. foldhash is "minimally
//! DoS-resistant", which covers such a file; it makes no claim against an
//! attacker who can watch the hashes. It is much faster than std's SipHash on
//! these small keys. A map keyed by a name or a `String` keeps std's
//! `HashMap`. Iteration order is as arbitrary as std's: a caller that shows,
//! saves or numbers what it iterates sorts first.

/// A hash map over integer point, cell or index keys.
pub type PointMap<K, V> = std::collections::HashMap<K, V, foldhash::quality::RandomState>;

/// A hash set over integer point, cell or index keys.
pub type PointSet<K> = std::collections::HashSet<K, foldhash::quality::RandomState>;
