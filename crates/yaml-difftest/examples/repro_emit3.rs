use yaml::*;
use yaml_difftest::traits::*;
use yaml_difftest::corpus::*;
use yaml_difftest::eventgen::*;
fn run<E: YamlEmitter>(ev: &[Event], enc: Encoding) {
    let mut e = E::create();
    e.set_output_string(8 << 20);
    e.set_encoding(enc);
    e.set_unicode(true);
    e.set_indent(9);
    e.set_break(Break::Ln);
    for x in ev { let r = e.emit(x.clone()); if r.is_err() { eprintln!("err {r:?}"); break; } }
    eprintln!("ok, {} bytes", e.output_string().len());
}
fn main() {
    let name = std::env::args().nth(1).unwrap();
    let which = std::env::args().nth(2).unwrap_or_default();
    let enc = match std::env::args().nth(3).as_deref() { Some("be") => Encoding::Utf16Be, Some("le") => Encoding::Utf16Le, _ => Encoding::Utf8 };
    let corpus = edge_inputs();
    let inp = corpus.iter().find(|i| i.name == name).expect("no such input");
    let ev = events_from_input(&inp.data).expect("invalid");
    eprintln!("{} events", ev.len());
    if which == "c" { run::<yaml_oracle::OracleEmitter>(&ev, enc) } else { run::<yaml::Emitter>(&ev, enc) }
}
