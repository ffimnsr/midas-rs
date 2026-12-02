//! Deterministic pseudo-random number generation for seed data.
//!
//! Streams are derived from the master seed plus stable names so table and
//! column iteration order never changes generated values. No `rand` dependency
//! is used.

/// FNV-1a 64-bit hash, used for stable name hashing.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
  let mut hash: u64 = 0xcbf29ce484222325;
  for byte in bytes {
    hash ^= u64::from(*byte);
    hash = hash.wrapping_mul(0x100000001b3);
  }
  hash
}

/// SplitMix64 stream used to expand a seed into the xoshiro state.
#[derive(Debug, Clone)]
pub struct SplitMix64 {
  state: u64,
}

impl SplitMix64 {
  /// Start a stream.
  pub fn new(seed: u64) -> Self {
    Self { state: seed }
  }

  /// Produce the next value.
  pub fn next_u64(&mut self) -> u64 {
    self.state = self.state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = self.state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
  }
}

/// xoshiro256** generator.
#[derive(Debug, Clone)]
pub struct Rng {
  state: [u64; 4],
}

impl Rng {
  /// Build a stream from a master seed and stable name parts.
  pub fn stream(master_seed: u64, parts: &[&str]) -> Self {
    let mut hasher = Vec::new();
    hasher.extend_from_slice(&master_seed.to_le_bytes());
    for part in parts {
      hasher.extend_from_slice(&(part.len() as u64).to_le_bytes());
      hasher.extend_from_slice(part.as_bytes());
    }
    let mut split = SplitMix64::new(fnv1a64(&hasher));
    Self {
      state: [
        split.next_u64(),
        split.next_u64(),
        split.next_u64(),
        split.next_u64(),
      ],
    }
  }

  /// Build a fresh, deterministic generator from one seed word.
  #[cfg(test)]
  pub fn from_seed(seed: u64) -> Self {
    let mut split = SplitMix64::new(seed);
    Self {
      state: [
        split.next_u64(),
        split.next_u64(),
        split.next_u64(),
        split.next_u64(),
      ],
    }
  }

  /// Produce the next 64-bit value.
  pub fn next_u64(&mut self) -> u64 {
    let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
    let t = self.state[1] << 17;
    self.state[2] ^= self.state[0];
    self.state[3] ^= self.state[1];
    self.state[1] ^= self.state[2];
    self.state[0] ^= self.state[3];
    self.state[2] ^= t;
    self.state[3] = self.state[3].rotate_left(45);
    result
  }

  /// Uniform value in `0.0..1.0`.
  pub fn next_f64(&mut self) -> f64 {
    const SCALE: f64 = 1.0 / ((1u64 << 53) as f64);
    ((self.next_u64() >> 11) as f64) * SCALE
  }

  /// Uniform integer in the inclusive range.
  pub fn range_i64(&mut self, min: i64, max: i64) -> i64 {
    if max <= min {
      return min;
    }
    let span = (max - min) as u128 + 1;
    let value = u128::from(self.next_u64()) % span;
    min + value as i64
  }

  /// Uniform integer in the inclusive range, expressed with `usize`.
  pub fn range_usize(&mut self, min: usize, max: usize) -> usize {
    if max <= min {
      return min;
    }
    min + (self.next_u64() as usize) % (max - min + 1)
  }

  /// Deterministic boolean with the given probability in basis points.
  pub fn chance_bp(&mut self, basis_points: u32) -> bool {
    if basis_points == 0 {
      return false;
    }
    if basis_points >= 10_000 {
      return true;
    }
    self.range_usize(0, 9_999) < basis_points as usize
  }

  /// Fisher-Yates shuffle driven by this stream.
  #[cfg(test)]
  pub fn shuffle<T>(&mut self, values: &mut [T]) {
    for index in (1..values.len()).rev() {
      let swap = self.range_usize(0, index);
      values.swap(index, swap);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn hashing_is_stable() {
    assert_eq!(fnv1a64(b"midas"), fnv1a64(b"midas"));
    assert_ne!(fnv1a64(b"midas"), fnv1a64(b"midaz"));
  }

  #[test]
  fn streams_are_deterministic_and_seed_sensitive() {
    let mut first = Rng::stream(1, &["public.users", "email"]);
    let mut second = Rng::stream(1, &["public.users", "email"]);
    let mut third = Rng::stream(2, &["public.users", "email"]);
    let mut other_column = Rng::stream(1, &["public.users", "name"]);

    let values: Vec<u64> = (0..8).map(|_| first.next_u64()).collect();
    let repeated: Vec<u64> = (0..8).map(|_| second.next_u64()).collect();
    assert_eq!(values, repeated);
    assert_ne!(values[0], third.next_u64());
    assert_ne!(values[0], other_column.next_u64());
  }

  #[test]
  fn ranges_are_bounded() {
    let mut rng = Rng::from_seed(7);
    for _ in 0..1_000 {
      let value = rng.range_i64(-5, 5);
      assert!((-5..=5).contains(&value));
      let value = rng.range_usize(3, 9);
      assert!((3..=9).contains(&value));
      let value = rng.next_f64();
      assert!((0.0..1.0).contains(&value));
    }
    assert_eq!(rng.range_i64(4, 4), 4);
  }

  #[test]
  fn chance_basis_points_are_exact_at_the_edges() {
    let mut rng = Rng::from_seed(1);
    for _ in 0..100 {
      assert!(!rng.chance_bp(0));
      assert!(rng.chance_bp(10_000));
    }
  }

  #[test]
  fn shuffle_is_deterministic() {
    let mut first: Vec<u32> = (0..20).collect();
    let mut second: Vec<u32> = (0..20).collect();
    Rng::from_seed(9).shuffle(&mut first);
    Rng::from_seed(9).shuffle(&mut second);
    assert_eq!(first, second);
    assert_ne!(first, (0..20).collect::<Vec<_>>());
  }
}
