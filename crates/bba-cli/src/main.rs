//! Open-source, independently auditable Rust CLI (`bba`) for **BBA — Bulletin Board Agents**.
//! Licensed under `MIT OR Apache-2.0`. Zero telemetry, zero home-brew cryptography,
//! zero dependencies on private server crates.

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    bba_cli::run_from_env().await
}
