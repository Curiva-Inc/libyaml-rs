//! Report errors: what kind, what went wrong, and where, with the offending line shown.
//!
//! ```text
//! cargo run -p curiva-libyaml --example error_report [file.yaml]
//! ```
//!
//! Without a file a few broken inputs are tried in turn. With a file, the file is checked and the exit status is
//! 1 if it does not load. Bad input never panics; every failure is an `Err(yaml::Error)`.

use yaml::{Error, ErrorType, Parser};

const BROKEN: &[(&str, &[u8])] = &[
    (
        "a quote that is never closed",
        b"title: \"no end\nnext: 1\n",
    ),
    (
        "a flow sequence that is never closed",
        b"list: [a, b\nnext: 1\n",
    ),
    ("a mapping inside a plain value", b"a: b: c\n"),
    (
        "an alias without an anchor",
        b"first: 1\nsecond: *nowhere\n",
    ),
    ("bytes that are not UTF-8", b"name: caf\xe9 au lait\n"),
    ("nothing wrong", b"fine: true\n"),
];

fn main() {
    if let Some(path) = std::env::args().nth(1) {
        let input = std::fs::read(&path).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            std::process::exit(2);
        });
        match check(&input) {
            Ok(documents) => println!("{path}: ok, {documents} document(s)"),
            Err(error) => {
                println!("{path}: {}", describe(&error, &input));
                std::process::exit(1);
            }
        }
        return;
    }
    for (what, input) in BROKEN {
        match check(input) {
            Ok(documents) => println!("{what}: ok, {documents} document(s)\n"),
            Err(error) => println!("{what}: {}\n", describe(&error, input)),
        }
    }
}

/// Loads every document. Loading runs all the layers: reader, scanner, parser and the alias check of the loader.
fn check(input: &[u8]) -> Result<usize, Error> {
    let mut parser = Parser::new();
    parser.set_input_string(input);
    let mut documents = 0;
    while parser.load()?.is_some() {
        documents += 1;
    }
    Ok(documents)
}

fn describe(error: &Error, input: &[u8]) -> String {
    let problem = error.problem.unwrap_or("unknown problem");
    if error.kind == ErrorType::Reader {
        // Decoding failed before there were lines and columns: the position is a byte offset, and
        // `problem_value` is the offending byte or code point (-1 when there is none).
        let mut out = format!("Reader error at byte {}: {problem}", error.problem_offset);
        if error.problem_value >= 0 {
            out += &format!(" (value {:#x})", error.problem_value);
        }
        return out;
    }
    // Scanner, parser and composer errors have marks. Lines and columns count from 0 and columns count
    // characters, so add 1 for people. `context` says what was being read and `context_mark` where that began.
    let mark = error.problem_mark;
    let mut out = format!(
        "{:?} error at line {}, column {}: {problem}",
        error.kind,
        mark.line + 1,
        mark.column + 1
    );
    if let Some(context) = error.context {
        out += &format!(
            "\n  {context} (from line {}, column {})",
            error.context_mark.line + 1,
            error.context_mark.column + 1
        );
    }
    // Show the line with a caret under the column. An error at the end of the input has no line of its own;
    // then the place where the unfinished construct began is the useful one.
    let text = String::from_utf8_lossy(input);
    let shown = [mark, error.context_mark]
        .into_iter()
        .find_map(|m| Some((text.lines().nth(m.line)?, m)));
    if let Some((line, at)) = shown {
        out += &format!("\n  | {line}\n  | {}^", " ".repeat(at.column));
    }
    out
}
