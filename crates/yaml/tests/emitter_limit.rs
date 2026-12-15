//! String-output size limits (the C string write handler's partial-copy behaviour), chunk boundaries of the 16 KiB
//! output buffer, and emission after a write error.
mod emitter_common;
use emitter_common::*;
use yaml::*;

fn big_stream(enc: Encoding, n: usize) -> Vec<Cmd> {
    let mut v = vec![ss(enc), ds(true), seq(SequenceStyle::Block)];
    for i in 0..n {
        v.push(scalar(&format!("item {} é😀 text", i), ScalarStyle::Any));
    }
    v.extend([seq_end(), de(true), se()]);
    v
}

#[test]
fn string_limits() {
    let mut cases = Vec::new();
    let mut limits: Vec<usize> = vec![0, 1, 2, 3, 4, 5, 6, 7, 10, 20, 50, 100, 1000];
    for base in [16384usize, 32768, 49152, 65536] {
        for d in [-4i64, -3, -2, -1, 0, 1, 2, 3] {
            limits.push((base as i64 + d) as usize);
        }
    }
    let encs = [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be];
    let streams: Vec<Vec<Cmd>> = vec![
        big_stream(Encoding::Any, 0),
        big_stream(Encoding::Any, 5),
        big_stream(Encoding::Any, 3000),
        big_stream(Encoding::Utf16Le, 3000),
        big_stream(Encoding::Utf16Be, 40),
        vec![
            ss(Encoding::Any),
            ds(true),
            scalar("a", ScalarStyle::Plain),
            de(true),
            se(),
            ss(Encoding::Any),
        ],
    ];
    for s in &streams {
        for &l in &limits {
            for enc in [None, Some(encs[0]), Some(encs[1]), Some(encs[2])] {
                for canonical in [false, true] {
                    // the whole stream, then keep emitting / flushing after a possible failure
                    let mut cmds = s.clone();
                    cmds.push(Cmd::Flush);
                    cmds.push(Cmd::Flush);
                    cases.push((
                        Opts {
                            limit: l,
                            enc,
                            canonical,
                            ..Default::default()
                        },
                        cmds,
                    ));
                }
            }
        }
    }
    // an event stream that fails in the middle and is then continued by a second document
    for &l in &limits {
        let mut cmds = big_stream(Encoding::Any, 2500);
        cmds.pop();
        cmds.extend([
            ds(true),
            scalar("again", ScalarStyle::Plain),
            de(true),
            se(),
            Cmd::Flush,
        ]);
        cases.push((
            Opts {
                limit: l,
                ..Default::default()
            },
            cmds,
        ));
    }
    let n = cases.len();
    let rep = compare_cases(cases);
    println!(
        "limits: {} cases, compared {}, skipped {}, mismatches {}",
        n, rep.compared, rep.skipped, rep.mismatches
    );
    for e in &rep.examples {
        println!("{}", e);
    }
    assert_eq!(rep.mismatches, 0);
}
