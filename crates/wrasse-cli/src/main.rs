// SPDX-License-Identifier: MIT OR Apache-2.0
//! `wrasse`: the triage command line. The commands (`pull`, `colonies`, `group`, `file`,
//! `dismiss`, `note`, `tester`) arrive in Phase 5 of the implementation plan.

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (output, code) = respond_to_arguments(&arguments);
    if code == 0 {
        println!("{output}");
    } else {
        eprintln!("{output}");
    }
    ExitCode::from(code)
}

/// Returns the text to print and the exit code for one invocation.
fn respond_to_arguments(arguments: &[String]) -> (String, u8) {
    match arguments.first().map(String::as_str) {
        Some("--version" | "-V") => (format!("wrasse {}", env!("CARGO_PKG_VERSION")), 0),
        _ => (
            "wrasse: no triage commands exist yet. Run `wrasse --version` to check the install; \
             the commands arrive with Phase 5 of docs/plans/2026-12-08-wrasse-implementation-plan.md."
                .to_owned(),
            2,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_print_version_when_asked() {
        let (output, code) = respond_to_arguments(&["--version".to_owned()]);
        assert_eq!(code, 0);
        assert_eq!(output, format!("wrasse {}", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn should_explain_next_step_when_no_command_is_known() {
        let (output, code) = respond_to_arguments(&[]);
        assert_eq!(code, 2);
        assert!(output.contains("wrasse --version"));
    }
}
