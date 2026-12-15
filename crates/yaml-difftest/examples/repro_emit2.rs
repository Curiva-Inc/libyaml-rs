use yaml::*;
use yaml_difftest::traits::*;
use yaml_oracle::OracleEmitter;
fn ev(d: EventData) -> Event { Event { data: d, start_mark: Mark::default(), end_mark: Mark::default() } }
fn run<E: YamlEmitter>(name: &str) {
    let events = vec![
        ev(EventData::StreamStart { encoding: Encoding::Utf8 }),
        ev(EventData::DocumentStart { version_directive: None, tag_directives: vec![], implicit: true }),
        ev(EventData::Scalar { anchor: None, tag: None, value: "a".into(), plain_implicit: true, quoted_implicit: false, style: ScalarStyle::Plain }),
        ev(EventData::DocumentEnd { implicit: true }),
        ev(EventData::StreamEnd),
    ];
    let mut e = E::create();
    e.set_output_string(1);
    e.set_encoding(Encoding::Utf16Le);
    for x in events {
        let r = e.emit(x);
        println!("{name}: {:?} out={:?}", r.map_err(|e| e.problem), e.output_string());
    }
    println!("{name}: flush {:?}", e.flush().map_err(|e| e.problem));
}
fn main() { run::<OracleEmitter>("C"); run::<yaml::Emitter>("rust"); }
