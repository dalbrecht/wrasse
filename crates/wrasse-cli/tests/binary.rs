// SPDX-License-Identifier: MIT OR Apache-2.0
//! Runs the built `wrasse` binary as a user would.

use std::process::Command;

#[test]
fn should_exit_zero_and_print_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_wrasse"))
        .arg("--version")
        .output()
        .expect("the wrasse binary runs");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("wrasse "));
}

#[test]
fn should_exit_two_and_explain_on_stderr_without_a_command() {
    let output = Command::new(env!("CARGO_BIN_EXE_wrasse"))
        .output()
        .expect("the wrasse binary runs");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no command given"));
}
