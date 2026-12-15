//! Document dumper (open/dump/close): random documents, including aliases and cycles, compared with the C dumper.
mod emitter_common;
use emitter_common::*;
use yaml::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const TAGS: &[Option<&str>] = &[
    None,
    None,
    None,
    Some("tag:yaml.org,2002:str"),
    Some("tag:yaml.org,2002:seq"),
    Some("tag:yaml.org,2002:map"),
    Some("!local"),
    Some("tag:yaml.org,2002:int"),
    Some("tag:ex.com,2000:t"),
    Some("!e!x"),
    Some(""),
];
const VALUES: &[&str] = &[
    "",
    "a",
    "b c",
    "x\ny",
    " lead",
    "trail ",
    "- d",
    "é",
    "😀",
    "null",
    "1",
    "k: v",
    "multi\nline\n",
    "#c",
];

fn random_doc(r: &mut Rng) -> DocSpec {
    let n = 1 + r.below(10);
    let mut nodes = Vec::new();
    for _ in 0..n {
        let tag = TAGS[r.below(TAGS.len())].map(str::to_string);
        let kind = ['S', 'S', 'Q', 'M'][r.below(4)];
        let mut node = NodeSpec {
            kind,
            tag,
            value: String::new(),
            style: 0,
            items: vec![],
            pairs: vec![],
        };
        match kind {
            'S' => {
                node.value = VALUES[r.below(VALUES.len())].to_string();
                node.style = r.below(6) as i32;
            }
            'Q' => {
                node.style = r.below(3) as i32;
                for _ in 0..r.below(4) {
                    node.items.push(1 + r.below(n) as i32);
                }
            }
            _ => {
                node.style = r.below(3) as i32;
                for _ in 0..r.below(3) {
                    node.pairs
                        .push((1 + r.below(n) as i32, 1 + r.below(n) as i32));
                }
            }
        }
        nodes.push(node);
    }
    let tds = match r.below(4) {
        0 => vec![("!e!".to_string(), "tag:ex.com,2000:".to_string())],
        1 => vec![
            ("!".to_string(), "tag:x,2000:".to_string()),
            ("!!".to_string(), "tag:y,2000:".to_string()),
        ],
        2 => vec![
            ("!a!".to_string(), "x".to_string()),
            ("!a!".to_string(), "y".to_string()),
        ],
        _ => vec![],
    };
    DocSpec {
        vd: [None, None, Some((1, 1)), Some((1, 2)), Some((1, 3))][r.below(5)],
        tds,
        start_implicit: r.below(2) == 0,
        end_implicit: r.below(2) == 0,
        nodes,
    }
}

#[test]
fn random_documents() {
    let mut r = Rng(12345);
    let grid = option_grid();
    let mut cases = Vec::new();
    let mut ndocs = 0;
    for _ in 0..6000 {
        let d = random_doc(&mut r);
        ndocs += 1;
        let seqs: Vec<Vec<Cmd>> = vec![
            vec![Cmd::Dump(d.clone()), Cmd::Close],
            vec![
                Cmd::Open,
                Cmd::Dump(d.clone()),
                Cmd::Dump(d.clone()),
                Cmd::Close,
            ],
            vec![Cmd::Dump(d.clone()), Cmd::Flush],
        ];
        for s in seqs {
            for _ in 0..6 {
                cases.push((grid[r.below(grid.len())].clone(), s.clone()));
            }
        }
    }
    // structural edge cases
    let empty = DocSpec::default();
    let scalar_doc = |v: &str| DocSpec {
        nodes: vec![NodeSpec {
            kind: 'S',
            tag: None,
            value: v.into(),
            style: 0,
            items: vec![],
            pairs: vec![],
        }],
        ..Default::default()
    };
    let selfseq = DocSpec {
        nodes: vec![NodeSpec {
            kind: 'Q',
            tag: None,
            value: String::new(),
            style: 0,
            items: vec![1, 1],
            pairs: vec![],
        }],
        ..Default::default()
    };
    let selfmap = DocSpec {
        nodes: vec![NodeSpec {
            kind: 'M',
            tag: None,
            value: String::new(),
            style: 0,
            items: vec![],
            pairs: vec![(1, 1)],
        }],
        ..Default::default()
    };
    let shared = DocSpec {
        nodes: vec![
            NodeSpec {
                kind: 'Q',
                tag: None,
                value: String::new(),
                style: 0,
                items: vec![2, 2, 3, 3, 1],
                pairs: vec![],
            },
            NodeSpec {
                kind: 'S',
                tag: None,
                value: "shared".into(),
                style: 0,
                items: vec![],
                pairs: vec![],
            },
            NodeSpec {
                kind: 'M',
                tag: None,
                value: String::new(),
                style: 0,
                items: vec![],
                pairs: vec![(2, 3), (3, 2)],
            },
        ],
        start_implicit: true,
        end_implicit: true,
        ..Default::default()
    };
    // enough shared nodes to need an anchor id above 99 ("id%03d" with 4 digits at 1000)
    let mut many = DocSpec {
        start_implicit: true,
        end_implicit: true,
        ..Default::default()
    };
    many.nodes.push(NodeSpec {
        kind: 'Q',
        tag: None,
        value: String::new(),
        style: 2,
        items: vec![],
        pairs: vec![],
    });
    for i in 0..1100 {
        many.nodes.push(NodeSpec {
            kind: 'S',
            tag: None,
            value: format!("v{}", i),
            style: 0,
            items: vec![],
            pairs: vec![],
        });
        many.nodes[0].items.push(2 + i);
        many.nodes[0].items.push(2 + i);
    }
    for d in [
        empty.clone(),
        scalar_doc("a"),
        scalar_doc(""),
        selfseq,
        selfmap,
        shared,
        many,
    ] {
        for o in grid.iter().step_by(3) {
            for s in [
                vec![Cmd::Dump(d.clone()), Cmd::Close],
                vec![
                    Cmd::Dump(d.clone()),
                    Cmd::Dump(d.clone()),
                    Cmd::Close,
                    Cmd::Dump(d.clone()),
                ],
                vec![Cmd::Open, Cmd::Close, Cmd::Dump(d.clone())],
                vec![Cmd::Open, Cmd::Open],
                vec![Cmd::Close],
            ] {
                cases.push((o.clone(), s));
            }
        }
    }
    let n = cases.len();
    let rep = compare_cases(cases);
    println!(
        "dump: {} random docs, {} cases, compared {}, skipped {}, mismatches {}",
        ndocs, n, rep.compared, rep.skipped, rep.mismatches
    );
    for e in &rep.examples {
        println!("{}", e);
    }
    assert_eq!(rep.mismatches, 0);
}

/// Documents built from the test suite through the loader, dumped again.
#[test]
fn suite_documents_dumped() {
    let grid = option_grid();
    let mut cases = Vec::new();
    let mut ndocs = 0;
    for (_, input) in suite_inputs() {
        let mut p = Parser::new();
        p.set_input_string(&input);
        let mut docs = Vec::new();
        while let Ok(Some(d)) = p.load() {
            docs.push(d);
            if docs.len() > 8 {
                break;
            }
        }
        let specs: Vec<DocSpec> = docs.iter().map(spec_of).collect();
        ndocs += specs.len();
        if specs.is_empty() {
            continue;
        }
        let mut cmds: Vec<Cmd> = specs.into_iter().map(Cmd::Dump).collect();
        cmds.push(Cmd::Close);
        for o in grid.iter().step_by(5) {
            cases.push((o.clone(), cmds.clone()));
        }
    }
    let n = cases.len();
    let rep = compare_cases(cases);
    println!(
        "suite documents: {} docs, {} cases, compared {}, skipped {}, mismatches {}",
        ndocs, n, rep.compared, rep.skipped, rep.mismatches
    );
    for e in &rep.examples {
        println!("{}", e);
    }
    assert_eq!(rep.mismatches, 0);
}

fn spec_of(d: &Document) -> DocSpec {
    DocSpec {
        vd: d.version_directive.map(|v| (v.major, v.minor)),
        tds: d
            .tag_directives
            .iter()
            .map(|t| {
                (
                    t.handle.clone(),
                    String::from_utf8_lossy(&t.prefix).to_string(),
                )
            })
            .collect(),
        start_implicit: d.start_implicit,
        end_implicit: d.end_implicit,
        nodes: d
            .nodes
            .iter()
            .map(|n| {
                let tag = Some(String::from_utf8_lossy(&n.tag).to_string());
                match &n.data {
                    NodeData::Scalar { value, style } => NodeSpec {
                        kind: 'S',
                        tag,
                        value: value.clone(),
                        style: *style as i32,
                        items: vec![],
                        pairs: vec![],
                    },
                    NodeData::Sequence { items, style } => NodeSpec {
                        kind: 'Q',
                        tag,
                        value: String::new(),
                        style: *style as i32,
                        items: items.clone(),
                        pairs: vec![],
                    },
                    NodeData::Mapping { pairs, style } => NodeSpec {
                        kind: 'M',
                        tag,
                        value: String::new(),
                        style: *style as i32,
                        items: vec![],
                        pairs: pairs.iter().map(|p| (p.key, p.value)).collect(),
                    },
                }
            })
            .collect(),
    }
}
