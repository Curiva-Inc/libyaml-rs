//! Deterministic mutator over the corpus (fixed-seed xorshift64*).

use crate::corpus::Input;
use std::collections::HashSet;

/// xorshift64* PRNG. Deterministic for a given seed.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // Mix the seed so that 0 and small seeds are fine.
        let mut r = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
        if r.0 == 0 {
            r.0 = 0x2545_F491_4F6C_DD1D;
        }
        r.next();
        r
    }
    #[allow(clippy::should_implement_trait)] // a PRNG step, not an iterator
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Uniform-ish in `0..n` (`n` > 0).
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 11) % n as u64) as usize
    }
    pub fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

pub const INTERESTING_BYTES: &[u8] = &[
    0, 9, 10, 13, 0x20, 0x7f, 0x80, 0xc0, 0xff, b':', b'-', b'?', b'#', b'&', b'*', b'!', b'|',
    b'>', b'\'', b'"', b'%', b'@', b'`', b'[', b']', b'{', b'}', b',',
];

pub const TOKENS: &[&str] = &[
    "---\n",
    "...\n",
    "--- ",
    "... ",
    "%YAML 1.1\n",
    "%YAML 1.2\n",
    "%TAG !e! tag:e.com,2000:\n",
    "!!str ",
    "!!map ",
    "!!seq ",
    "!<tag:x> ",
    "!e!x ",
    "! ",
    "&a ",
    "&b ",
    "*a",
    "*b",
    "? ",
    ": ",
    "- ",
    "[",
    "]",
    "{",
    "}",
    ", ",
    "|\n ",
    ">\n ",
    "|-\n ",
    ">+\n ",
    "|2\n  ",
    "'",
    "\"",
    "\\",
    "\\n",
    "\\x41",
    "\\u0041",
    "\\U0001F600",
    "\n",
    "\r\n",
    "\r",
    "\u{85}",
    "\u{2028}",
    "\u{2029}",
    "\u{feff}",
    "\t",
    "  ",
    "    ",
    "# c\n",
    " #",
    ":\n",
    "- - ",
    "? ? ",
    "a: ",
    "\u{e9}",
    "\u{20ac}",
    "\u{1F600}",
    "%41",
    "%00",
    "<",
    ">",
    "!<",
    "~",
];

fn chunk_bounds(rng: &mut Rng, len: usize, max: usize) -> (usize, usize) {
    if len == 0 {
        return (0, 0);
    }
    let a = rng.below(len);
    let n = 1 + rng.below(max.min(len - a).max(1));
    (a, (a + n).min(len))
}

/// One mutation of `data` (may use `other` for splicing). Output is capped at `cap` bytes.
pub fn mutate_once(rng: &mut Rng, data: &mut Vec<u8>, other: &[u8], cap: usize) {
    match rng.below(14) {
        0 => {
            // Flip a bit/byte.
            if !data.is_empty() {
                let i = rng.below(data.len());
                data[i] ^= 1 << rng.below(8);
            }
        }
        1 | 2 => {
            // Set a byte to an interesting value.
            if !data.is_empty() {
                let i = rng.below(data.len());
                data[i] = *rng.pick(INTERESTING_BYTES);
            }
        }
        3 => {
            // Insert an interesting byte.
            let i = rng.below(data.len() + 1);
            data.insert(i, *rng.pick(INTERESTING_BYTES));
        }
        4 => {
            // Insert a token.
            let i = rng.below(data.len() + 1);
            let t = rng.pick(TOKENS).as_bytes();
            data.splice(i..i, t.iter().copied());
        }
        5 => {
            // Delete a chunk.
            let (a, b) = chunk_bounds(rng, data.len(), 8);
            data.drain(a..b);
        }
        6 => {
            // Duplicate a chunk.
            let (a, b) = chunk_bounds(rng, data.len(), 64);
            let chunk = data[a..b].to_vec();
            let at = rng.below(data.len() + 1);
            data.splice(at..at, chunk);
        }
        7 => {
            // Swap two chunks.
            if data.len() > 4 {
                let (a, b) = chunk_bounds(rng, data.len(), 16);
                let (c, d) = chunk_bounds(rng, data.len(), 16);
                if b <= c {
                    let x = data[a..b].to_vec();
                    let y = data[c..d].to_vec();
                    let mut out = data[..a].to_vec();
                    out.extend(&y);
                    out.extend(&data[b..c]);
                    out.extend(&x);
                    out.extend(&data[d..]);
                    *data = out;
                }
            }
        }
        8 => {
            // Truncate.
            if !data.is_empty() {
                let n = rng.below(data.len());
                data.truncate(n);
            }
        }
        9 => {
            // Splice with another corpus file.
            if !other.is_empty() && !data.is_empty() {
                let a = rng.below(data.len());
                let b = rng.below(other.len());
                data.truncate(a);
                data.extend_from_slice(&other[b..]);
            }
        }
        10 => {
            // Repeat a line N times.
            let lines: Vec<(usize, usize)> = {
                let mut v = Vec::new();
                let mut s = 0;
                for (i, c) in data.iter().enumerate() {
                    if *c == b'\n' {
                        v.push((s, i + 1));
                        s = i + 1;
                    }
                }
                if s < data.len() {
                    v.push((s, data.len()));
                }
                v
            };
            if !lines.is_empty() {
                let (a, b) = *rng.pick(&lines);
                let n = *rng.pick(&[2usize, 3, 5, 10, 50, 300, 1100]);
                let line = data[a..b].to_vec();
                let mut rep = Vec::new();
                for _ in 0..n {
                    if rep.len() + line.len() > 60_000 {
                        break;
                    }
                    rep.extend_from_slice(&line);
                }
                data.splice(b..b, rep);
            }
        }
        11 => {
            // Indentation shift: add or remove spaces at the start of some lines.
            let add = rng.chance(2);
            let k = 1 + rng.below(4);
            let every = 1 + rng.below(3);
            let mut out = Vec::with_capacity(data.len() + 16);
            let mut line_start = true;
            let mut n = 0;
            let mut skip = 0;
            for &c in data.iter() {
                if line_start {
                    n += 1;
                    if n % every == 0 {
                        if add {
                            out.extend(std::iter::repeat_n(b' ', k));
                        } else {
                            skip = k;
                        }
                    }
                    line_start = false;
                }
                if skip > 0 && c == b' ' {
                    skip -= 1;
                    continue;
                }
                skip = 0;
                out.push(c);
                if c == b'\n' {
                    line_start = true;
                }
            }
            *data = out;
        }
        12 => {
            // Replace a chunk with a token.
            let (a, b) = chunk_bounds(rng, data.len(), 4);
            let t = rng.pick(TOKENS).as_bytes();
            data.splice(a..b, t.iter().copied());
        }
        _ => {
            // Overwrite a few bytes with random bytes.
            if !data.is_empty() {
                let i = rng.below(data.len());
                let n = 1 + rng.below(3);
                for k in 0..n {
                    if i + k < data.len() {
                        data[i + k] = rng.next() as u8;
                    }
                }
            }
        }
    }
    data.truncate(cap);
}

/// A mutant of `base` with 1..=3 mutations.
pub fn mutate(rng: &mut Rng, base: &[u8], corpus: &[Input]) -> Vec<u8> {
    let mut data = base.to_vec();
    let n = 1 + rng.below(3);
    for _ in 0..n {
        let other = &corpus[rng.below(corpus.len())].data;
        mutate_once(rng, &mut data, other, 100_000);
    }
    data
}

/// Number of mutants wanted: the env var `YAML_DIFFTEST_MUTANTS` or `default`.
pub fn mutant_count(default: usize) -> usize {
    crate::harness::env_usize("YAML_DIFFTEST_MUTANTS", default)
}

/// `count` distinct mutants derived from the small and medium inputs of the corpus (deterministic for a seed).
/// Inputs larger than 20 KB and the deeply nested flow inputs are not mutation bases (the point is structure, not
/// size; deep flow nesting is quadratic in the C scanner too, so a mutant that keeps it is just slow).
pub fn mutants(seed: u64, count: usize, corpus: &[Input]) -> Vec<Input> {
    let bases: Vec<&Input> = corpus
        .iter()
        .filter(|i| !i.data.is_empty() && i.data.len() <= 20_000 && !i.name.contains("deep-flow"))
        .collect();
    assert!(!bases.is_empty());
    let all: Vec<Input> = bases.iter().map(|i| (*i).clone()).collect();
    let mut rng = Rng::new(seed);
    let mut seen: HashSet<Vec<u8>> = corpus.iter().map(|i| i.data.clone()).collect();
    let mut out = Vec::with_capacity(count);
    let mut attempts = 0usize;
    while out.len() < count && attempts < count * 20 + 1000 {
        attempts += 1;
        let base = &all[rng.below(all.len())];
        let data = mutate(&mut rng, &base.data, &all);
        if seen.insert(data.clone()) {
            out.push(Input::new(
                format!("mutant/{seed}/{}<{}", out.len(), base.name),
                data,
            ));
        }
    }
    out
}
