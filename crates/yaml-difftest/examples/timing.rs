//! Prints the slowest corpus inputs (oracle scan vs port scan), for finding pathological cases.
use std::time::Instant;
use yaml_difftest::compare::*;
use yaml_difftest::corpus::*;

fn main() {
    let mut rows = Vec::new();
    for i in base_corpus().iter().filter(|i| i.data.len() > 1000) {
        let t = Instant::now();
        let mut o = yaml_oracle::OracleParser::new();
        setup_parser(&mut o, &i.data, None, Chunking::Whole);
        for _ in 0..i.data.len() * 4 + 1000 {
            match o.scan() {
                Ok(t) if t.data != yaml::TokenData::None => {}
                _ => break,
            }
        }
        let to = t.elapsed();
        let t = Instant::now();
        let mut p = yaml::Parser::new();
        setup_parser(&mut p, &i.data, None, Chunking::Whole);
        for _ in 0..i.data.len() * 4 + 1000 {
            match p.scan() {
                Ok(t) if t.data != yaml::TokenData::None => {}
                _ => break,
            }
        }
        let tp = t.elapsed();
        eprintln!(
            "{:>8.3}s oracle {:>8.3}s port  {} ({} bytes)",
            to.as_secs_f64(),
            tp.as_secs_f64(),
            i.name,
            i.data.len()
        );
        rows.push((to + tp, i.name.clone()));
    }
}
