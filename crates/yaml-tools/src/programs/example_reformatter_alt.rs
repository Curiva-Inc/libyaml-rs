//! tests/example-reformatter-alt.c
use crate::report::Flavor;

pub fn main(argv: &[Vec<u8>]) -> i32 {
    super::example_reformatter::run(argv, Flavor::AltComposer, true)
}
