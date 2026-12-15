//! Hand-written event streams covering every state and style, plus invalid sequences, compared with the C emitter.
mod emitter_common;
use emitter_common::*;
use yaml::*;

const SCALARS: &[&str] = &[
    "", " ", "a", "a b", " a", "a ", "a\nb", "a\n\nb", "a\n", "\n", "\n\n", "\na", "- a", "-", "-a", "? x", "?", ": x", ":", ":x",
    "x: y", "x #y", "x#y", "#x", "a,b", ",a", "[a]", "{a}", "&a", "*a", "!a", "|", ">", "'", "\"", "%a", "@a", "`a", "---",
    "--- x", "...", "---x", "a\tb", "\t", "\ta", "é", "日本語", "😀", "\u{FEFF}", "a\u{FEFF}b", "\0", "a\0b", "\x07\x08\x1b\x7f",
    "\u{85}", "a\u{85}b", "\u{2028}", "\u{2029}", "a\u{2028}b", "\u{A0}", "a  b", "a \nb", "a\n b", " \n", "\n ", "a\r\nb", "a\rb", "\r",
    "\u{FFFE}", "\u{FFFF}", "\u{FFFD}", "\u{10FFFF}", "\u{D7FF}", "\u{E000}", "x'y", "x\"y\\z", "null", "key: value", "a:b",
    "a: b", "a :b", "a #b", "\u{80}", "\u{9f}", "\u{ff}", "\u{100}", "\u{FFFD}x", "a\n\n\n", "\n\n\na", "  a  ", "a\n  b\n    c\n",
    "text with spaces and many words to exceed the preferred width of the emitter so that folding of lines happens here ok",
    "text with  double  spaces  and  many  words  to  exceed  the  preferred  width  of  the  emitter  so  that  folding  happens",
    "a b c d e f g h i j k l m n o p q r s t u v w x y z a b c d e f g h i j k l m n o p q r s t u v w x y z a b c d e f",
    "line one\nline two\nline three with a longer text that goes past the width of forty characters\n\nlast",
    "x\n\n\n\ny z\n \n w",
];

const STYLES: &[ScalarStyle] = &[
    ScalarStyle::Any,
    ScalarStyle::Plain,
    ScalarStyle::SingleQuoted,
    ScalarStyle::DoubleQuoted,
    ScalarStyle::Literal,
    ScalarStyle::Folded,
];

fn doc(inner: Vec<Cmd>) -> Vec<Cmd> {
    let mut v = vec![ss(Encoding::Any), ds(true)];
    v.extend(inner);
    v.push(de(true));
    v.push(se());
    v
}

fn wrap_templates(sc: Cmd, sc2: Cmd) -> Vec<Vec<Cmd>> {
    let s = || sc.clone();
    let s2 = || sc2.clone();
    vec![
        doc(vec![s()]),
        doc(vec![seq(SequenceStyle::Block), s(), s2(), seq_end()]),
        doc(vec![seq(SequenceStyle::Flow), s(), s2(), seq_end()]),
        doc(vec![
            map(MappingStyle::Block),
            s(),
            s2(),
            s2(),
            s(),
            map_end(),
        ]),
        doc(vec![
            map(MappingStyle::Flow),
            s(),
            s2(),
            s2(),
            s(),
            map_end(),
        ]),
        doc(vec![
            map(MappingStyle::Block),
            s2(),
            seq(SequenceStyle::Block),
            s(),
            seq_end(),
            map_end(),
        ]),
        doc(vec![
            seq(SequenceStyle::Block),
            map(MappingStyle::Block),
            s(),
            s2(),
            map_end(),
            seq(SequenceStyle::Block),
            s(),
            seq_end(),
            seq_end(),
        ]),
    ]
}

#[test]
fn scalar_matrix() {
    // every scalar x every style x implicit flags x tag form, in several contexts, with sampled options
    let tags: [Option<&str>; 4] = [
        None,
        Some("tag:yaml.org,2002:str"),
        Some("!local"),
        Some("tag:example.com,2000:x/y z%"),
    ];
    let grid = option_grid();
    let mut cases = Vec::new();
    let mut k = 0usize;
    let mut tmpl = 0usize;
    for (si, s) in SCALARS.iter().enumerate() {
        for style in STYLES {
            for (pi, qi) in [(true, true), (true, false), (false, true), (false, false)] {
                for tag in tags {
                    for t in wrap_templates(
                        scalar_full(None, tag, s, pi, qi, *style),
                        scalar_full(None, None, "k", true, true, ScalarStyle::Plain),
                    ) {
                        // option sets per stream chosen by a deterministic pseudo-random walk over the grid; unless
                        // EMITTER_FULL=1 only every third (scalar, style, flags, tag, template) combination is used
                        tmpl += 1;
                        if !tmpl.is_multiple_of(stride(3)) {
                            continue;
                        }
                        for _ in 0..3 {
                            k = k
                                .wrapping_mul(6364136223846793005)
                                .wrapping_add(1442695040888963407 + si);
                            cases.push((grid[(k >> 33) % grid.len()].clone(), t.clone()));
                        }
                    }
                }
            }
        }
    }
    // plus every scalar x style (plain implicit) over the whole grid, in the simplest context
    let sample = stride(12);
    for (si, s) in SCALARS.iter().enumerate() {
        for (sti, style) in STYLES.iter().enumerate() {
            let t = doc(vec![scalar(s, *style)]);
            for o in grid.iter().skip((si * 6 + sti) % sample).step_by(sample) {
                cases.push((o.clone(), t.clone()));
            }
        }
    }
    let n = cases.len();
    let r = compare_cases(cases);
    println!(
        "scalar_matrix: {} cases, compared {}, skipped {}, mismatches {}",
        n, r.compared, r.skipped, r.mismatches
    );
    for e in &r.examples {
        println!("{}", e);
    }
    assert_eq!(r.mismatches, 0);
}

#[test]
fn structure_matrix() {
    let grid = option_grid();
    let a = |x: &'static str| Some(x);
    let sc = |v: &str| scalar(v, ScalarStyle::Plain);
    let mut streams: Vec<Vec<Cmd>> = vec![
        // empty collections as values / keys / roots
        doc(vec![seq(SequenceStyle::Block), seq_end()]),
        doc(vec![map(MappingStyle::Block), map_end()]),
        doc(vec![
            map(MappingStyle::Block),
            seq(SequenceStyle::Block),
            seq_end(),
            map(MappingStyle::Block),
            map_end(),
            map_end(),
        ]),
        doc(vec![
            map(MappingStyle::Block),
            sc("k"),
            seq(SequenceStyle::Block),
            seq_end(),
            sc("j"),
            map(MappingStyle::Any),
            map_end(),
            map_end(),
        ]),
        doc(vec![
            seq(SequenceStyle::Any),
            seq(SequenceStyle::Any),
            seq_end(),
            map(MappingStyle::Any),
            map_end(),
            seq_end(),
        ]),
        // anchors and aliases
        doc(vec![
            seq(SequenceStyle::Block),
            scalar_full(a("x1"), None, "v", true, true, ScalarStyle::Plain),
            alias("x1"),
            seq_end(),
        ]),
        doc(vec![
            map(MappingStyle::Block),
            alias("x1"),
            alias("x2"),
            map_end(),
        ]),
        doc(vec![
            map(MappingStyle::Flow),
            alias("x1"),
            alias("x2"),
            map_end(),
        ]),
        doc(vec![alias("only")]),
        doc(vec![
            map_full(a("m"), None, true, MappingStyle::Block),
            sc("k"),
            seq_full(a("s"), None, true, SequenceStyle::Block),
            sc("1"),
            seq_end(),
            map_end(),
        ]),
        doc(vec![
            map_full(a("m"), None, true, MappingStyle::Block),
            alias("a"),
            alias("b"),
            map_end(),
        ]),
        doc(vec![
            seq_full(a("s"), None, true, SequenceStyle::Flow),
            seq_end(),
        ]),
        // tags
        doc(vec![
            seq_full(
                None,
                Some("tag:yaml.org,2002:seq"),
                false,
                SequenceStyle::Block,
            ),
            seq_end(),
        ]),
        doc(vec![
            seq_full(None, Some("!foo"), false, SequenceStyle::Block),
            sc("a"),
            seq_end(),
        ]),
        doc(vec![
            seq_full(None, Some("!!seq"), false, SequenceStyle::Block),
            sc("a"),
            seq_end(),
        ]),
        doc(vec![
            map_full(
                None,
                Some("tag:yaml.org,2002:map"),
                false,
                MappingStyle::Block,
            ),
            sc("a"),
            sc("b"),
            map_end(),
        ]),
        doc(vec![
            map_full(
                None,
                Some("tag:yaml.org,2002:map"),
                true,
                MappingStyle::Block,
            ),
            sc("a"),
            sc("b"),
            map_end(),
        ]),
        doc(vec![
            map_full(None, Some("!x"), false, MappingStyle::Block),
            seq_full(None, Some("!y"), false, SequenceStyle::Block),
            seq_end(),
            sc("b"),
            map_end(),
        ]),
        doc(vec![
            map_full(None, Some("!x"), false, MappingStyle::Block),
            seq_full(None, Some("!y"), false, SequenceStyle::Block),
            seq_end(),
            sc("b"),
            map_end(),
        ]),
        doc(vec![scalar_full(
            a("anc"),
            Some("!t"),
            "v",
            false,
            false,
            ScalarStyle::Plain,
        )]),
        doc(vec![scalar_full(
            a("anc"),
            Some("!t%é <>#"),
            "v",
            false,
            false,
            ScalarStyle::Plain,
        )]),
        doc(vec![scalar_full(
            None,
            Some("tag:yaml.org,2002:str"),
            "v",
            false,
            false,
            ScalarStyle::Literal,
        )]),
        // long simple keys (128 limit)
        doc(vec![
            map(MappingStyle::Block),
            sc(&"k".repeat(128)),
            sc("v"),
            sc(&"k".repeat(129)),
            sc("v"),
            map_end(),
        ]),
        doc(vec![
            map(MappingStyle::Block),
            scalar_full(
                a("anchor"),
                Some("!tag"),
                &"k".repeat(110),
                true,
                true,
                ScalarStyle::Plain,
            ),
            sc("v"),
            map_end(),
        ]),
        // multi documents, directives, open-ended
        vec![
            ss(Encoding::Any),
            ds(true),
            sc("a"),
            de(true),
            ds(true),
            sc("b"),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(false),
            sc("a"),
            de(false),
            ds(false),
            sc("b"),
            de(false),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar("a\n\n", ScalarStyle::Literal),
            de(true),
            ds(true),
            sc("b"),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar("a\n\n", ScalarStyle::Literal),
            de(true),
            ds_full(Some((1, 1)), &[], true),
            sc("b"),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar("a\n\n", ScalarStyle::Literal),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar("a\n", ScalarStyle::Literal),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar("a", ScalarStyle::Folded),
            de(true),
            ds_full(None, &[("!e!", "tag:example.com,2000:")], true),
            scalar_full(
                None,
                Some("tag:example.com,2000:x"),
                "v",
                false,
                false,
                ScalarStyle::Plain,
            ),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(Some((1, 1)), &[], true),
            sc("a"),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(
                Some((1, 2)),
                &[("!a!", "tag:a,2000:"), ("!b!", "!bb")],
                true,
            ),
            scalar_full(
                None,
                Some("tag:a,2000:z"),
                "v",
                false,
                false,
                ScalarStyle::Plain,
            ),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!", "tag:x,2000:"), ("!!", "tag:y,2000:")], true),
            scalar_full(
                None,
                Some("tag:x,2000:z"),
                "v",
                false,
                false,
                ScalarStyle::Plain,
            ),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!e!", "é%")], true),
            scalar_full(None, Some("é%z"), "v", false, false, ScalarStyle::Plain),
            de(true),
            se(),
        ],
        vec![ss(Encoding::Utf16Le), ds(true), sc("a"), de(true), se()],
        vec![
            ss(Encoding::Utf16Be),
            ds(true),
            sc("日本😀"),
            de(true),
            se(),
        ],
        vec![ss(Encoding::Utf8), ds(true), sc("日本😀"), de(true), se()],
        vec![ss(Encoding::Any), se()],
        vec![ss(Encoding::Any)],
    ];
    // big streams to cross the 16 KiB flush boundary at many alignments
    for n in [1usize, 50, 400, 3000] {
        let mut v = vec![ss(Encoding::Any), ds(true), seq(SequenceStyle::Block)];
        for i in 0..n {
            v.push(scalar(
                &format!("item number {} with some text é", i),
                ScalarStyle::Any,
            ));
        }
        v.extend([seq_end(), de(true), se()]);
        streams.push(v);
        let mut v = vec![ss(Encoding::Any), ds(true), map(MappingStyle::Flow)];
        for i in 0..n {
            v.push(scalar(&format!("k{}", i), ScalarStyle::DoubleQuoted));
            v.push(scalar(&format!("日本語 {}", i), ScalarStyle::DoubleQuoted));
        }
        v.extend([map_end(), de(true), se()]);
        streams.push(v);
    }
    for pad in 0..40 {
        let v = vec![
            ss(Encoding::Any),
            ds(true),
            scalar(&"x".repeat(16300 + pad), ScalarStyle::SingleQuoted),
            de(true),
            se(),
        ];
        streams.push(v);
        let v = vec![
            ss(Encoding::Utf16Le),
            ds(true),
            scalar(&"é😀".repeat(8100 + pad), ScalarStyle::DoubleQuoted),
            de(true),
            se(),
        ];
        streams.push(v);
        let v = vec![
            ss(Encoding::Utf16Be),
            ds(true),
            scalar(
                &"é\u{FFFD}\u{10000}".repeat(5500 + pad),
                ScalarStyle::Literal,
            ),
            de(true),
            se(),
        ];
        streams.push(v);
    }
    let mut cases = Vec::new();
    let small = streams.len();
    for (i, s) in streams.iter().enumerate() {
        if i < small && s.len() < 60 {
            for o in grid.iter().skip(i % stride(6)).step_by(stride(6)) {
                cases.push((o.clone(), s.clone()));
            }
        } else {
            for o in grid.iter().step_by(stride(7)) {
                cases.push((o.clone(), s.clone()));
            }
        }
    }
    let n = cases.len();
    let r = compare_cases(cases);
    println!(
        "structure_matrix: {} streams, {} cases, compared {}, skipped {}, mismatches {}",
        streams.len(),
        n,
        r.compared,
        r.skipped,
        r.mismatches
    );
    for e in &r.examples {
        println!("{}", e);
    }
    assert_eq!(r.mismatches, 0);
}

#[test]
fn invalid_sequences_and_values() {
    let sc = |v: &str| scalar(v, ScalarStyle::Plain);
    let a = |x: &'static str| Some(x);
    let mut streams: Vec<Vec<Cmd>> = vec![
        vec![ds(true)],
        vec![sc("a")],
        vec![se()],
        vec![Cmd::NoEvent],
        vec![ss(Encoding::Any), ss(Encoding::Any)],
        vec![ss(Encoding::Any), sc("a")],
        vec![ss(Encoding::Any), de(true)],
        vec![ss(Encoding::Any), ds(true), de(true)],
        vec![ss(Encoding::Any), ds(true), se()],
        vec![ss(Encoding::Any), ds(true), seq_end()],
        vec![ss(Encoding::Any), ds(true), map_end()],
        vec![
            ss(Encoding::Any),
            ds(true),
            seq(SequenceStyle::Block),
            map_end(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            map(MappingStyle::Block),
            seq_end(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            map(MappingStyle::Block),
            sc("a"),
            map_end(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            map(MappingStyle::Flow),
            sc("a"),
            map_end(),
        ],
        vec![ss(Encoding::Any), ds(true), sc("a"), sc("b")],
        vec![ss(Encoding::Any), ds(true), sc("a"), de(true), sc("b")],
        vec![ss(Encoding::Any), ds(true), sc("a"), de(true), se(), se()],
        vec![
            ss(Encoding::Any),
            ds(true),
            sc("a"),
            de(true),
            se(),
            ds(true),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            sc("a"),
            de(true),
            se(),
            Cmd::NoEvent,
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            seq(SequenceStyle::Block),
            ds(true),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            seq(SequenceStyle::Block),
            Cmd::NoEvent,
            seq_end(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            seq(SequenceStyle::Block),
            se(),
            seq_end(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(None, None, "a", false, false, ScalarStyle::Plain),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(None, Some("!x"), "a", false, false, ScalarStyle::Plain),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(None, Some(""), "a", false, false, ScalarStyle::Plain),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(None, Some(""), "a", true, true, ScalarStyle::Plain),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            seq_full(None, Some(""), false, SequenceStyle::Block),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            map_full(None, Some(""), false, MappingStyle::Block),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(a(""), None, "a", true, true, ScalarStyle::Plain),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(a("a b"), None, "a", true, true, ScalarStyle::Plain),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(a("a:b"), None, "a", true, true, ScalarStyle::Plain),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(a("a_b-C9"), None, "a", true, true, ScalarStyle::Plain),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar_full(a("é"), None, "a", true, true, ScalarStyle::Plain),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            seq_full(a(""), None, true, SequenceStyle::Block),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            seq_full(a("x y"), None, true, SequenceStyle::Block),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            map_full(a(""), None, true, MappingStyle::Block),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            map_full(a("x y"), None, true, MappingStyle::Block),
        ],
        vec![ss(Encoding::Any), ds(true), alias("")],
        vec![ss(Encoding::Any), ds(true), alias("a b")],
        vec![ss(Encoding::Any), ds(true), alias("a*")],
        vec![ss(Encoding::Any), ds_full(Some((1, 0)), &[], true)],
        vec![ss(Encoding::Any), ds_full(Some((1, 3)), &[], true)],
        vec![ss(Encoding::Any), ds_full(Some((2, 1)), &[], true)],
        vec![ss(Encoding::Any), ds_full(Some((0, 0)), &[], true)],
        vec![
            ss(Encoding::Any),
            ds_full(Some((1, 1)), &[], true),
            sc("a"),
            de(true),
            ds_full(Some((1, 2)), &[], true),
            sc("b"),
            de(true),
            se(),
        ],
        vec![ss(Encoding::Any), ds_full(None, &[("", "x")], true)],
        vec![ss(Encoding::Any), ds_full(None, &[("a!", "x")], true)],
        vec![ss(Encoding::Any), ds_full(None, &[("!a", "x")], true)],
        vec![ss(Encoding::Any), ds_full(None, &[("!a b!", "x")], true)],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!a_b-1!", "x")], true),
            sc("a"),
            de(true),
            se(),
        ],
        vec![ss(Encoding::Any), ds_full(None, &[("!é!", "x")], true)],
        vec![ss(Encoding::Any), ds_full(None, &[("!", "")], true)],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!a!", "x"), ("!a!", "y")], true),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!", "x"), ("!!", "y")], true),
            sc("a"),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!a!", "x"), ("!a!", "y")], true),
            ds_full(None, &[("!a!", "x")], true),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!a!", "x")], true),
            ds_full(None, &[("!a!", "x")], true),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!a!", "x")], true),
            sc("a"),
            ds_full(None, &[("!a!", "x")], true),
        ],
        vec![
            ss(Encoding::Any),
            ds_full(None, &[("!a!", "x")], true),
            sc("a"),
            de(true),
            ds_full(None, &[("!a!", "x")], true),
            sc("a"),
            de(true),
            se(),
        ],
    ];
    // retry after an error: emit more events after a failure
    streams.push(vec![
        ss(Encoding::Any),
        ds(true),
        seq(SequenceStyle::Block),
        scalar_full(None, None, "a", false, false, ScalarStyle::Plain),
        sc("b"),
        seq_end(),
        de(true),
        se(),
    ]);
    streams.push(vec![
        ss(Encoding::Any),
        ds(true),
        seq(SequenceStyle::Block),
        alias(""),
        alias("x"),
        seq_end(),
        de(true),
        se(),
    ]);
    streams.push(vec![
        ss(Encoding::Any),
        ds_full(Some((1, 7)), &[], true),
        ds(true),
        sc("a"),
        de(true),
        se(),
    ]);
    streams.push(vec![
        ss(Encoding::Any),
        ds(true),
        Cmd::NoEvent,
        sc("a"),
        de(true),
        se(),
    ]);
    streams.push(vec![
        ss(Encoding::Any),
        ds(true),
        se(),
        sc("a"),
        de(true),
        se(),
    ]);
    streams.push(vec![
        ss(Encoding::Any),
        sc("a"),
        ds(true),
        sc("a"),
        de(true),
        se(),
    ]);
    // (no flush before the stream start: the C asserts that the encoding is set)
    streams.push(vec![
        ss(Encoding::Any),
        Cmd::Flush,
        ds(true),
        sc("a"),
        Cmd::Flush,
        de(true),
        Cmd::Flush,
        se(),
        Cmd::Flush,
    ]);
    streams.push(vec![
        // (the C asserts on close/flush before open/stream start and on a second open)
        Cmd::Open,
        Cmd::Close,
        Cmd::Close,
    ]);
    let grid = option_grid();
    let mut cases = Vec::new();
    for (i, s) in streams.iter().enumerate() {
        for o in grid.iter().skip(i % stride(2)).step_by(stride(2)) {
            cases.push((o.clone(), s.clone()));
        }
    }
    let n = cases.len();
    let r = compare_cases(cases);
    println!(
        "invalid: {} streams, {} cases, compared {}, skipped {}, mismatches {}",
        streams.len(),
        n,
        r.compared,
        r.skipped,
        r.mismatches
    );
    for e in &r.examples {
        println!("{}", e);
    }
    assert_eq!(r.mismatches, 0);
}

/// The complete 7200-set option product over a handful of small streams of every flavour.
#[test]
fn full_grid_small_streams() {
    let sc = |v: &str| scalar(v, ScalarStyle::Plain);
    let streams: Vec<Vec<Cmd>> = vec![
        doc(vec![sc("a")]),
        doc(vec![scalar(
            "日本語 \u{85} é 😀 x",
            ScalarStyle::DoubleQuoted,
        )]),
        doc(vec![scalar(
            "a\n\nb c d e f g h i j k l m n o p q r s t u v w x y z a b c d e f g h",
            ScalarStyle::Folded,
        )]),
        doc(vec![scalar("a\n  b\n", ScalarStyle::Literal)]),
        doc(vec![
            seq(SequenceStyle::Block),
            seq(SequenceStyle::Flow),
            sc("a"),
            sc("b"),
            seq_end(),
            map(MappingStyle::Block),
            sc("k"),
            sc("v"),
            map_end(),
            seq_end(),
        ]),
        doc(vec![
            map(MappingStyle::Flow),
            sc("k"),
            seq(SequenceStyle::Any),
            sc("x y z"),
            seq_end(),
            map_end(),
        ]),
        doc(vec![
            map(MappingStyle::Block),
            scalar("a\nb", ScalarStyle::Any),
            sc("v"),
            sc("k"),
            scalar(
                "long text that should fold because it is wider than twenty chars",
                ScalarStyle::Any,
            ),
            map_end(),
        ]),
        vec![
            ss(Encoding::Any),
            ds_full(Some((1, 1)), &[("!e!", "tag:example.com,2000:")], false),
            scalar_full(
                None,
                Some("tag:example.com,2000:x"),
                "v",
                false,
                false,
                ScalarStyle::Plain,
            ),
            de(false),
            ds(true),
            sc("b"),
            de(true),
            se(),
        ],
        vec![
            ss(Encoding::Any),
            ds(true),
            seq(SequenceStyle::Block),
            alias(""),
            sc("b"),
            seq_end(),
            de(true),
            se(),
        ],
        vec![ss(Encoding::Any), ds(true), sc("a"), sc("b")],
    ];
    let mut cases = Vec::new();
    for s in &streams {
        for o in option_grid_full().into_iter().step_by(stride(5)) {
            cases.push((o, s.clone()));
        }
    }
    let n = cases.len();
    let r = compare_cases(cases);
    println!(
        "full grid: {} cases, compared {}, skipped {}, mismatches {}",
        n, r.compared, r.skipped, r.mismatches
    );
    for e in &r.examples {
        println!("{}", e);
    }
    assert_eq!(r.mismatches, 0);
}
