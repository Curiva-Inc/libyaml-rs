//! The input corpus of `upstream-tests`: suite files, libyaml's own examples and a fixed-seed mutator.

use std::path::{Path, PathBuf};

/// xorshift64*: fixed-seed, reproducible.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// A number in `0..n` (n > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// All files called `name` under `dir`, sorted.
pub fn find_named(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn walk(d: &Path, name: &str, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut ents: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        ents.sort_by_key(|e| e.file_name());
        for e in ents {
            let p = e.path();
            if p.is_dir() {
                if e.file_name() != ".git" {
                    walk(&p, name, out);
                }
            } else if e.file_name() == name {
                out.push(p);
            }
        }
    }
    walk(dir, name, &mut out);
    out
}

/// All regular files directly in `dir`, sorted.
pub fn list_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut v: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    v.sort();
    v
}

const STRUCTURAL: &[u8] = b":-?[]{}&*!|>'\"%@`#,\t\n -.~\\/0 ";

const SNIPPETS: &[&[u8]] = &[
    b"\xc3\xa9",
    b"\xe2\x82\xac",
    b"\xf0\x9f\x98\x80",
    b"\xff",
    b"\xed\xa0\x80",
    b"\xef\xbf\xbe",
    b"\xc0\x80",
    b"\x00",
    b"\x07",
    b"\xef\xbb\xbf",
    b"\xc2\x85",
    b"\xe2\x80\xa8",
    b"\r\n",
    b"\r",
    b"\n---\n",
    b"\n...\n",
    b"%YAML 1.1\n",
    b"%TAG !e! tag:example.com,2000:\n",
    b"&a ",
    b"*a ",
    b"!!str ",
    b"!<tag:x> ",
    b"? ",
    b": ",
    b"- ",
];

fn utf16(data: &[u8], big: bool, bom: bool) -> Vec<u8> {
    let s = String::from_utf8_lossy(data);
    let mut out = Vec::new();
    if bom {
        out.extend_from_slice(if big { &[0xFE, 0xFF] } else { &[0xFF, 0xFE] });
    }
    for u in s.encode_utf16() {
        let b = if big {
            u.to_be_bytes()
        } else {
            u.to_le_bytes()
        };
        out.extend_from_slice(&b);
    }
    out
}

fn mutate_once(data: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut d = data.to_vec();
    let n = d.len();
    match rng.below(15) {
        0 => {
            if n > 0 {
                d.truncate(rng.below(n));
            }
        }
        1 => {
            if n > 0 {
                let i = rng.below(n);
                d[i] ^= 1 << rng.below(8);
            }
        }
        2 => {
            if n > 0 {
                let i = rng.below(n);
                d[i] = STRUCTURAL[rng.below(STRUCTURAL.len())];
            }
        }
        3 => {
            let i = rng.below(n + 1);
            d.insert(i, STRUCTURAL[rng.below(STRUCTURAL.len())]);
        }
        4 => {
            if n > 0 {
                let i = rng.below(n);
                let len = 1 + rng.below(8);
                let j = (i + len).min(n);
                d.drain(i..j);
            }
        }
        5 => {
            if n > 0 {
                let i = rng.below(n);
                let len = 1 + rng.below(64);
                let j = (i + len).min(n);
                let chunk = d[i..j].to_vec();
                let at = rng.below(n + 1);
                for (k, b) in chunk.iter().enumerate() {
                    d.insert(at + k, *b);
                }
            }
        }
        6 => return utf16(&d, false, true),
        7 => return utf16(&d, true, true),
        8 => return utf16(&d, rng.below(2) == 0, false),
        9 => {
            let mut lines: Vec<&[u8]> = d.split_inclusive(|&c| c == b'\n').collect();
            if lines.len() >= 2 {
                let a = rng.below(lines.len());
                let b = rng.below(lines.len());
                lines.swap(a, b);
            }
            return lines.concat();
        }
        10 => {
            let mut v = b"\xef\xbb\xbf".to_vec();
            v.extend_from_slice(&d);
            return v;
        }
        11 => {
            let i = rng.below(n + 1);
            let s = SNIPPETS[rng.below(SNIPPETS.len())];
            for (k, b) in s.iter().enumerate() {
                d.insert(i + k, *b);
            }
        }
        12 => {
            let crlf = rng.below(2) == 0;
            let mut v = Vec::new();
            for &c in &d {
                if c == b'\n' {
                    v.extend_from_slice(if crlf { b"\r\n" } else { b"\r" });
                } else {
                    v.push(c);
                }
            }
            return v;
        }
        13 => {
            let nls: Vec<usize> = d
                .iter()
                .enumerate()
                .filter(|(_, &c)| c == b'\n')
                .map(|(i, _)| i)
                .collect();
            if !nls.is_empty() {
                let at = nls[rng.below(nls.len())] + 1;
                let sp = if rng.below(4) == 0 { b'\t' } else { b' ' };
                for k in 0..(1 + rng.below(6)) {
                    d.insert(at + k, sp);
                }
            }
        }
        _ => {
            if n > 0 {
                let i = rng.below(n);
                d[i] = rng.next() as u8;
            }
        }
    }
    d
}

/// One mutant of `data` (one to three stacked mutations).
pub fn mutate(data: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut d = mutate_once(data, rng);
    for _ in 0..rng.below(3) {
        if d.len() > 4 << 20 {
            break;
        }
        d = mutate_once(&d, rng);
    }
    d
}

/// Line-level mutation of a yaml-test-suite event file (keeps lines intact so that the C emitter-test-suite's own
/// parsing quirks, not random garbage, are what gets compared).
pub fn mutate_events(data: &[u8], pool: &[Vec<u8>], rng: &mut Rng) -> Vec<u8> {
    let mut lines: Vec<Vec<u8>> = data
        .split_inclusive(|&c| c == b'\n')
        .map(|l| l.to_vec())
        .collect();
    if lines.is_empty() {
        return data.to_vec();
    }
    for _ in 0..(1 + rng.below(2)) {
        let n = lines.len();
        match rng.below(6) {
            0 => {
                lines.remove(rng.below(n));
            }
            1 => {
                let i = rng.below(n);
                let l = lines[i].clone();
                lines.insert(i, l);
            }
            2 => {
                if n >= 2 {
                    let i = rng.below(n - 1);
                    lines.swap(i, i + 1);
                }
            }
            3 => {
                if !pool.is_empty() {
                    let l = pool[rng.below(pool.len())].clone();
                    lines.insert(rng.below(n + 1), l);
                }
            }
            4 => {
                let i = rng.below(n);
                if lines[i].len() > 1 {
                    let k = rng.below(lines[i].len() - 1);
                    let c = b"abz09 :|>'\"\\\n"[rng.below(12)];
                    if c != b'\n' {
                        lines[i][k] = c;
                    }
                }
            }
            _ => {
                let i = rng.below(n);
                let cut = rng.below(lines[i].len().max(1));
                lines[i].truncate(cut);
                lines[i].push(b'\n');
            }
        }
        if lines.is_empty() {
            return Vec::new();
        }
    }
    lines.concat()
}
