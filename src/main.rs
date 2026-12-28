//! `ruvi-github`: the GitHub sign-in of the Ruvi editor, as a plugin.
//!
//! Ruvi starts it when one of its commands is used (`:github sign-in`).

mod account;
mod config;
mod curl;
mod github;
mod plugin;
mod secret;
mod sign_in;
mod store;
#[cfg(test)]
mod testing;
mod view;

use std::process::ExitCode;

const USAGE: &str = "\
ruvi-github: signs in to GitHub for the Ruvi editor.

Usage:
  ruvi-github              plugin mode (Ruvi starts this)
  ruvi-github --version | --help
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        None => match plugin::run() {
            Ok(()) => 0,
            Err(err) => {
                eprintln!("ruvi-github: {err}");
                1
            }
        },
        Some("--version" | "-V") => {
            println!("ruvi-github {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Some("--help" | "-h") => {
            print!("{USAGE}");
            0
        }
        Some(_) => {
            eprint!("ruvi-github: unknown argument\n\n{USAGE}");
            1
        }
    };
    // Exit at once: a thread that waits for GitHub must not keep the process.
    std::process::exit(code);
}
