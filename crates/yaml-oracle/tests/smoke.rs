use yaml::*;
use yaml_oracle::*;

#[test]
fn version_ok() {
    assert_eq!(version_string(), "0.2.5");
    assert_eq!(version(), (0, 2, 5));
}

#[test]
fn parse_and_emit_roundtrip() {
    let mut p = OracleParser::new();
    p.set_input_string(b"a: [1, 2]\nb: !!str x\n");
    let mut events = Vec::new();
    loop {
        let e = p.parse().unwrap();
        if e.data == EventData::None {
            break;
        }
        events.push(e);
    }
    assert!(matches!(events[0].data, EventData::StreamStart { .. }));
    let mut em = OracleEmitter::new();
    em.set_output_string(1000);
    for e in events {
        em.emit(e).unwrap();
    }
    assert_eq!(em.output_string(), b"a: [1, 2]\nb: !!str x\n");
}

#[test]
fn error_state() {
    let mut p = OracleParser::new();
    p.set_input_string(b"a: b: c\n");
    let mut err = None;
    for _ in 0..20 {
        if let Err(e) = p.scan() {
            err = Some(e);
            break;
        }
    }
    let e = err.unwrap();
    assert_eq!(e.kind, ErrorType::Scanner);
    assert!(e.problem.is_some());
    assert_eq!(p.error(), e);
}
