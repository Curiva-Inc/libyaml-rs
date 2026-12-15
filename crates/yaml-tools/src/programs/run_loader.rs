//! tests/run-loader.c
use crate::cstdio;
use crate::cutil::{file_input, fopen_rb};
use crate::{c_assert, cprintf};
use yaml::Parser;

const FILE: &str = "run-loader.c";

pub fn main(argv: &[Vec<u8>]) -> i32 {
    if argv.len() < 2 {
        cstdio::put(b"Usage: ");
        cstdio::put(&argv[0]);
        cstdio::put(b" file1.yaml ...\n");
        return 0;
    }
    for number in 1..argv.len() {
        let mut done = false;
        let mut count = 0;
        let mut error = false;
        cprintf!("[{}] Loading '", number);
        cstdio::put(crate::cutil::cstr(&argv[number]));
        cstdio::put(b"': ");
        cstdio::flush();
        let file = fopen_rb(&argv[number]);
        c_assert!(file.is_some(), FILE, 34, "main", "file");
        let mut parser = Parser::new();
        parser.set_input(file_input(file.unwrap()));
        while !done {
            match parser.load() {
                Err(_) => {
                    error = true;
                    break;
                }
                Ok(doc) => {
                    done = doc.is_none();
                    if !done {
                        count += 1;
                    }
                }
            }
        }
        cprintf!(
            "{} ({} documents)\n",
            if error { "FAILURE" } else { "SUCCESS" },
            count
        );
    }
    0
}
