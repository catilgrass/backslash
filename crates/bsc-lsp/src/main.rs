#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! Executable entry point for the stdio language server.

fn main() {
    match bsc_lsp::run_stdio() {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("bsc-lsp: {error}");
            std::process::exit(1);
        }
    }
}
