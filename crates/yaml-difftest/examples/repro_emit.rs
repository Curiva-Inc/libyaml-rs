use yaml::*;
use yaml_difftest::compare::*;
fn ev(d: EventData) -> Event { Event { data: d, start_mark: Mark::default(), end_mark: Mark::default() } }
fn main() {
    let events = vec![
        ev(EventData::StreamStart { encoding: Encoding::Utf8 }),
        ev(EventData::DocumentStart { version_directive: None, tag_directives: vec![], implicit: true }),
        ev(EventData::Scalar { anchor: None, tag: None, value: "a".into(), plain_implicit: true, quoted_implicit: false, style: ScalarStyle::Plain }),
        ev(EventData::DocumentEnd { implicit: true }),
        ev(EventData::StreamEnd),
    ];
    for enc in [Encoding::Utf8, Encoding::Utf16Le] {
        for out in [OutputKind::String(0), OutputKind::String(1), OutputKind::String(100), OutputKind::Writer(Some(0))] {
            let o = EmitOptions { encoding: enc, output: out, ..Default::default() };
            println!("{enc:?} {out:?}: {:?}", compare_emit(&events, &o).map_err(|e| e.lines().next().unwrap_or("").chars().take(150).collect::<String>()));
        }
    }
}
