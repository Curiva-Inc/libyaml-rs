//! Fuzz harnesses written as plain `std` loops (no libFuzzer, no external crates).
//!
//! * [`Rng`]: xorshift64* with a fixed, user-given seed (every run is reproducible).
//! * [`corpus`]: seeds from the yaml-test-suite checkout (if present) and a built-in set.
//! * [`mutate`]: byte-level and structure-aware mutations.
//! * [`roundtrip`]: events -> emit -> reparse and document -> dump -> reload equality checks.
//! * [`targets`]: the code under test. Each target returns normally for every input; a panic is a bug.
//! * [`run`]: the driver: iterations, panic capture, crash files under `fuzz-findings/`.

pub mod corpus;
pub mod mutate;
pub mod roundtrip;
pub mod run;
pub mod targets;

/// xorshift64*.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // Avoid the all-zero state; mix the seed once.
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in `0..n` (`n > 0`).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    pub fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}
