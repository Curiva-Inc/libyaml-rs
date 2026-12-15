//! The error messages the example programs print for parser and emitter failures.

use yaml::{Error, ErrorType};

/// Which flavour of the C error-reporting block a program uses.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    /// example-reformatter, example-deconstructor: `%ld` and `(int)mark+1`; composer errors are "Internal error".
    Old,
    /// example-reformatter-alt: `%zd`/`%lu` and a composer error case.
    AltComposer,
    /// example-deconstructor-alt: `%zd`/`%lu`, no composer case.
    Alt,
}

fn problem(e: &Error) -> &'static str {
    e.problem.unwrap_or("(null)")
}

fn line_col(f: Flavor, v: usize) -> String {
    match f {
        Flavor::Old => format!("{}", (v as i32).wrapping_add(1)),
        _ => format!("{}", (v as u64).wrapping_add(1)),
    }
}

fn two_part(f: Flavor, kind: &str, e: &Error) -> String {
    let pl = line_col(f, e.problem_mark.line);
    let pc = line_col(f, e.problem_mark.column);
    match e.context {
        Some(ctx) => format!(
            "{kind} error: {ctx} at line {}, column {}\n{} at line {pl}, column {pc}\n",
            line_col(f, e.context_mark.line),
            line_col(f, e.context_mark.column),
            problem(e)
        ),
        None => format!("{kind} error: {} at line {pl}, column {pc}\n", problem(e)),
    }
}

/// The text a C program prints to stderr after a failed `yaml_parser_*` call.
pub fn parser_error(f: Flavor, e: &Error) -> String {
    match e.kind {
        ErrorType::Memory => "Memory error: Not enough memory for parsing\n".to_string(),
        ErrorType::Reader => {
            let off = e.problem_offset;
            let off = match f {
                Flavor::Old => format!("{}", off as i64),
                Flavor::AltComposer => format!("{off}"),
                Flavor::Alt => format!("{}", off as isize),
            };
            if e.problem_value != -1 {
                format!(
                    "Reader error: {}: #{:X} at {off}\n",
                    problem(e),
                    e.problem_value as u32
                )
            } else {
                format!("Reader error: {} at {off}\n", problem(e))
            }
        }
        ErrorType::Scanner => two_part(f, "Scanner", e),
        ErrorType::Parser => two_part(f, "Parser", e),
        ErrorType::Composer if f == Flavor::AltComposer => two_part(f, "Composer", e),
        _ => "Internal error\n".to_string(),
    }
}

/// The text a C program prints to stderr after a failed `yaml_emitter_*` call.
pub fn emitter_error(e: &Error) -> String {
    match e.kind {
        ErrorType::Memory => "Memory error: Not enough memory for emitting\n".to_string(),
        ErrorType::Writer => format!("Writer error: {}\n", problem(e)),
        ErrorType::Emitter => format!("Emitter error: {}\n", problem(e)),
        _ => "Internal error\n".to_string(),
    }
}
