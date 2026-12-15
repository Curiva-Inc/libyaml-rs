//! Input mutations.

use crate::Rng;

const INTERESTING: &[u8] = &[
    0, 9, 10, 13, 0x20, 0x7f, 0x80, 0xc0, 0xc2, 0xe0, 0xed, 0xf0, 0xf4, 0xf8, 0xff, b':', b'-',
    b'?', b'#', b'&', b'*', b'!', b'|', b'>', b'\'', b'"', b'%', b'@', b'`', b'[', b']', b'{',
    b'}', b',', b'\\', b'.',
];

const SNIPPETS: &[&str] = &[
    "---",
    "...",
    "- ",
    "? ",
    ": ",
    "[",
    "]",
    "{",
    "}",
    ", ",
    "&a ",
    "*a",
    "!t ",
    "!!str ",
    "!<x> ",
    "%YAML 1.1\n",
    "%TAG !a! b\n",
    "\"",
    "'",
    "|\n ",
    ">-\n ",
    "\n  ",
    "\t",
    "\r\n",
    "\u{85}",
    "\u{2028}",
    "\u{feff}",
    "\\x41",
    "\\u263A",
    "\\U0001F600",
    "\\",
    "<<",
    "# c\n",
];

/// One structure-unaware or snippet-based mutation of `data`; at most `max_len` bytes result.
pub fn mutate(rng: &mut Rng, data: &[u8], others: &[Vec<u8>], max_len: usize) -> Vec<u8> {
    let mut v = data.to_vec();
    let rounds = 1 + rng.below(4);
    for _ in 0..rounds {
        match rng.below(14) {
            0 if !v.is_empty() => {
                let i = rng.below(v.len());
                v[i] ^= 1 << rng.below(8);
            }
            1 if !v.is_empty() => {
                let i = rng.below(v.len());
                v[i] = *rng.pick(INTERESTING);
            }
            2 => {
                let i = rng.below(v.len() + 1);
                v.insert(i, *rng.pick(INTERESTING));
            }
            3 if !v.is_empty() => {
                let i = rng.below(v.len());
                v.remove(i);
            }
            4 if !v.is_empty() => {
                // Delete a chunk.
                let a = rng.below(v.len());
                let n = 1 + rng.below((v.len() - a).min(64));
                v.drain(a..a + n);
            }
            5 if !v.is_empty() => {
                // Duplicate a chunk.
                let a = rng.below(v.len());
                let n = 1 + rng.below((v.len() - a).min(64));
                let chunk: Vec<u8> = v[a..a + n].to_vec();
                let at = rng.below(v.len() + 1);
                for (k, b) in chunk.into_iter().enumerate() {
                    v.insert(at + k, b);
                }
            }
            6 => {
                let s = *rng.pick(SNIPPETS);
                let at = rng.below(v.len() + 1);
                for (k, b) in s.bytes().enumerate() {
                    v.insert(at + k, b);
                }
            }
            7 if !v.is_empty() => {
                let n = rng.below(v.len());
                v.truncate(n);
            }
            8 if !others.is_empty() => {
                // Splice a piece of another seed.
                let o = rng.pick(others);
                if !o.is_empty() {
                    let a = rng.below(o.len());
                    let n = 1 + rng.below((o.len() - a).min(200));
                    let at = rng.below(v.len() + 1);
                    for (k, &b) in o[a..a + n].iter().enumerate() {
                        v.insert(at + k, b);
                    }
                }
            }
            9 => {
                // Repeat the whole input or a line many times (long inputs, deep structure).
                let times = 2 + rng.below(40);
                let one = v.clone();
                for _ in 0..times {
                    v.extend_from_slice(&one);
                    if v.len() > max_len {
                        break;
                    }
                }
            }
            10 => {
                // A long key or a long scalar.
                let n = [1000usize, 1023, 1024, 1025, 1500, 5000, 20000][rng.below(7)];
                let ch = *rng.pick(b"ak -x");
                let at = rng.below(v.len() + 1);
                let mut ins = vec![ch; n];
                if rng.chance(2) {
                    ins.extend_from_slice(b": v\n");
                }
                v.splice(at..at, ins);
            }
            11 => {
                // Deep nesting.
                let n = [10usize, 100, 1000, 5000, 20000][rng.below(5)];
                let (open, close): (&[u8], &[u8]) = match rng.below(3) {
                    0 => (b"[", b"]"),
                    1 => (b"{a:", b"}"),
                    _ => (b"- ", b""),
                };
                let at = rng.below(v.len() + 1);
                let mut ins = Vec::new();
                for _ in 0..n {
                    ins.extend_from_slice(open);
                }
                for _ in 0..n {
                    ins.extend_from_slice(close);
                }
                v.splice(at..at, ins);
            }
            12 => v = reencode(rng, &v),
            _ if !v.is_empty() => {
                // Swap two bytes.
                let i = rng.below(v.len());
                let j = rng.below(v.len());
                v.swap(i, j);
            }
            _ => {}
        }
        if v.len() > max_len {
            v.truncate(max_len);
        }
    }
    v
}

/// Re-encode (lossily, as UTF-8 text) into UTF-16LE/BE, with or without a BOM; sometimes break the result.
pub fn reencode(rng: &mut Rng, v: &[u8]) -> Vec<u8> {
    let s = String::from_utf8_lossy(v);
    let be = rng.chance(2);
    let mut out = Vec::new();
    if rng.below(3) != 0 {
        out.extend_from_slice(if be { &[0xfe, 0xff] } else { &[0xff, 0xfe] });
    }
    for u in s.encode_utf16() {
        let b = if be { u.to_be_bytes() } else { u.to_le_bytes() };
        out.extend_from_slice(&b);
    }
    match rng.below(6) {
        0 if !out.is_empty() => {
            out.pop();
        }
        1 if out.len() > 4 => {
            let i = rng.below(out.len() - 1) & !1;
            out[i + usize::from(!be)] = 0xd8 | (rng.below(8) as u8);
        }
        _ => {}
    }
    out
}
