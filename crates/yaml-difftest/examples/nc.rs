use yaml_difftest::corpus::*;
use yaml_difftest::eventgen::*;
fn main() {
    for i in base_corpus().iter().filter(|i| i.data.len() <= 200_000) {
        if let Some(ev) = events_from_input(&i.data) {
            for e in &ev { if !constructible_event(e) { println!("EV {} {:?}", i.name, e.data); break; } }
        }
        if let Some(ds) = documents_from_input(&i.data) {
            for d in &ds { if !constructible_document(d) { println!("DOC {}", i.name); break; } }
        }
    }
}
