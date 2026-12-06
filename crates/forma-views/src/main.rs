//! forma-views: opt-in agent feedback views for Forma.
//!
//! Usage:
//!   forma-views diff <before.forma> <after.forma> --out diff.png [--sheet [--pass PASS]] [--json]
//!     [--scene] [--view PRESET|"frame ..."] [--dir X,Y,Z|PRESET] [--target X,Y,Z]
//!     [--frame-width W] [--up X,Y,Z] [--size N|WxH] [--tol T]
//!     [--unit UNIT] [--dialect pipe|compact] [--no-strict] [--no-fs] [--allow-import-dir DIR]
//!
//! The same command is `forma diff` in a forma-cli built with `--features views`.

use forma_views::cli::{print_diff_help, run_diff};
use std::process;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => {
            println!("forma-views {VERSION} — opt-in agent feedback views for Forma\n");
            print_diff_help("forma-views");
        }
        Some("version" | "--version" | "-V") => println!("forma-views {VERSION}"),
        Some("diff") => run_diff("forma-views", &args),
        Some(other) => {
            eprintln!("ERR: unknown subcommand '{other}'. Run `forma-views --help`.");
            process::exit(2);
        }
    }
}
