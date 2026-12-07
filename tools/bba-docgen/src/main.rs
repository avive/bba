//! `bba-docgen catalog`: print the route catalog as JSON.

use std::process::ExitCode;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("catalog") => match serde_json::to_string_pretty(bba_docgen::catalog::ROUTES) {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("bba-docgen: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: bba-docgen catalog");
            ExitCode::from(2)
        }
    }
}
