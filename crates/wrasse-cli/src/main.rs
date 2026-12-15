// SPDX-License-Identifier: MIT OR Apache-2.0
//! `wrasse`: the triage command line. See [`wrasse_cli::cli`].

use std::io::Write;
use std::process::ExitCode;

use wrasse_cli::cli::{Context, run};
use wrasse_cli::http::UreqClient;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let env = |name: &str| std::env::var(name).ok();
    let context = Context {
        env: &env,
        now: jiff::Timestamp::now(),
    };
    let outcome = run(&arguments, context, UreqClient::default());
    // A closed pipe (`wrasse ... | head`) is not an error worth reporting.
    if !outcome.stdout.is_empty() {
        let _ = writeln!(std::io::stdout(), "{}", outcome.stdout);
    }
    if !outcome.stderr.is_empty() {
        let _ = writeln!(std::io::stderr(), "{}", outcome.stderr);
    }
    ExitCode::from(outcome.code)
}
