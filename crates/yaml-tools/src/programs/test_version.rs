//! tests/test-version.c
use crate::{c_assert, cprintf};

const FILE: &str = "test-version.c";

// sizeof(yaml_token_t), sizeof(yaml_event_t), sizeof(yaml_parser_t) of the C library on LP64 (measured with the C
// compiler on aarch64 Linux; identical on x86_64 Linux). A port has no C struct layout of its own, so these are the
// C ABI sizes the original prints.
const SIZEOF_TOKEN: i64 = 80;
const SIZEOF_EVENT: i64 = 104;
const SIZEOF_PARSER: i64 = 480;

pub fn main(_argv: &[Vec<u8>]) -> i32 {
    let (major, minor, patch) = yaml::get_version();
    let buf = format!("{major}.{minor}.{patch}");
    c_assert!(
        buf == yaml::get_version_string(),
        FILE,
        21,
        "main",
        "strcmp(buf, yaml_get_version_string()) == 0"
    );
    cprintf!("sizeof(token) = {}\n", SIZEOF_TOKEN);
    cprintf!("sizeof(event) = {}\n", SIZEOF_EVENT);
    cprintf!("sizeof(parser) = {}\n", SIZEOF_PARSER);
    0
}
