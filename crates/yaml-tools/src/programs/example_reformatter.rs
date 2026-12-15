//! tests/example-reformatter.c
use super::example_common::{options, Stdout};
use crate::cstdio;
use crate::cutil::file_input;
use crate::report::{self, Flavor};
use yaml::*;

pub(super) fn run(argv: &[Vec<u8>], flavor: Flavor, alt: bool) -> i32 {
    let opts = match options(
        argv,
        " [--canonical] [--unicode] <input >output\nor\n",
        " -h | --help\nReformat a YAML stream\n\nOptions:\n-h, --help\t\tdisplay this help and exit\n-c, --canonical\t\toutput in the canonical YAML format\n-u, --unicode\t\toutput unescaped non-ASCII characters\n",
    ) {
        Ok(o) => o,
        Err(code) => return code,
    };

    let mut parser = Parser::new();
    let mut emitter = Emitter::new();
    parser.set_input(file_input(std::io::stdin()));
    emitter.set_output(Stdout);
    emitter.set_canonical(opts.canonical);
    emitter.set_unicode(opts.unicode);

    let mut done = false;
    while !done {
        if alt {
            let document = match parser.load() {
                Ok(d) => d,
                Err(_) => return parser_error(&parser, flavor),
            };
            if document.is_none() {
                done = true;
            }
            if emitter.dump(document.unwrap_or_default()).is_err() {
                return emitter_error(&emitter);
            }
        } else {
            let event = match parser.parse() {
                Ok(e) => e,
                Err(_) => return parser_error(&parser, flavor),
            };
            if matches!(event.data, EventData::StreamEnd) {
                done = true;
            }
            if emitter.emit(event).is_err() {
                return emitter_error(&emitter);
            }
        }
    }
    0
}

fn parser_error(parser: &Parser, flavor: Flavor) -> i32 {
    cstdio::eput(report::parser_error(flavor, parser.error()).as_bytes());
    1
}

fn emitter_error(emitter: &Emitter) -> i32 {
    cstdio::eput(report::emitter_error(emitter.error()).as_bytes());
    1
}

pub fn main(argv: &[Vec<u8>]) -> i32 {
    run(argv, Flavor::Old, false)
}
