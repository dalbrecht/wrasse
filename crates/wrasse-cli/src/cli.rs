// SPDX-License-Identifier: MIT OR Apache-2.0
//! The command line: parses arguments, runs one command and returns what to print. The
//! binary passes the real environment and HTTP client; tests pass their own.

use std::path::PathBuf;

use crate::admin::{AdminClient, HttpClient};
use crate::config::{CliConfig, DEFAULT_CONFIG_FILE};

/// What one invocation prints and how it exits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Text for standard output.
    pub stdout: String,
    /// Text for standard error.
    pub stderr: String,
    /// `0` on success, `1` when the command failed, `2` for a usage error.
    pub code: u8,
}

impl Outcome {
    fn success(stdout: String) -> Self {
        Self {
            stdout,
            stderr: String::new(),
            code: 0,
        }
    }

    fn failure(stderr: String) -> Self {
        Self {
            stdout: String::new(),
            stderr,
            code: 1,
        }
    }

    fn usage(problem: &str) -> Self {
        Self {
            stdout: String::new(),
            stderr: format!("wrasse: {problem}\n\n{USAGE}"),
            code: 2,
        }
    }
}

/// The help text.
pub const USAGE: &str = "\
Usage: wrasse [--config <path>] <command>

Commands:
  check        Read wrasse-cli.toml and confirm the admin token works against the server
  --version    Print the version

Options:
  --config <path>  The config file (default: ./wrasse-cli.toml)

The triage commands (pull, colonies, group, file, dismiss, note, tester) arrive in the next
Phase 5 tasks of docs/plans/2026-12-08-wrasse-implementation-plan.md.";

/// Runs one invocation. `env` reads an environment variable; `http` sends admin requests.
pub fn run<H: HttpClient>(
    arguments: &[String],
    env: &dyn Fn(&str) -> Option<String>,
    http: H,
) -> Outcome {
    let mut config_path = PathBuf::from(DEFAULT_CONFIG_FILE);
    let mut command: Option<&str> = None;
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        match argument.as_str() {
            "--version" | "-V" => {
                return Outcome::success(format!("wrasse {}", env!("CARGO_PKG_VERSION")));
            }
            "--help" | "-h" | "help" => return Outcome::success(USAGE.to_owned()),
            "--config" => match remaining.next() {
                Some(path) => config_path = PathBuf::from(path),
                None => return Outcome::usage("--config needs a path"),
            },
            other if other.starts_with('-') => {
                return Outcome::usage(&format!("unknown option {other}"));
            }
            other if command.is_none() => command = Some(other),
            other => return Outcome::usage(&format!("unexpected argument {other}")),
        }
    }
    match command {
        Some("check") => check(&config_path, env, http),
        Some(other) => Outcome::usage(&format!("unknown command {other}")),
        None => Outcome::usage("no command given"),
    }
}

fn check<H: HttpClient>(
    config_path: &std::path::Path,
    env: &dyn Fn(&str) -> Option<String>,
    http: H,
) -> Outcome {
    let config = match CliConfig::load(config_path) {
        Ok(config) => config,
        Err(error) => return Outcome::failure(format!("wrasse: {error}")),
    };
    let token = match config.admin_token(env) {
        Ok(token) => token,
        Err(error) => return Outcome::failure(format!("wrasse: {error}")),
    };
    let admin = AdminClient::new(http, &config.admin.endpoint, &token);
    match admin.colonies(None) {
        Ok(colonies) => {
            let sinks: Vec<&str> = config.sinks.iter().map(|sink| sink.name.as_str()).collect();
            let sinks = if sinks.is_empty() {
                "no sinks configured".to_owned()
            } else {
                format!("sinks: {}", sinks.join(", "))
            };
            let colonies = match colonies.len() {
                1 => "1 colony".to_owned(),
                count => format!("{count} colonies"),
            };
            Outcome::success(format!(
                "Connected to {} with the token in {}: {colonies}; {sinks}.",
                config.admin.endpoint, config.admin.token_env
            ))
        }
        Err(error) => Outcome::failure(format!("wrasse: {error}")),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::admin::{HttpRequest, HttpResponse, TransportError};

    /// Answers every request with one fixed response.
    struct Fixed(Result<HttpResponse, TransportError>);

    impl HttpClient for Fixed {
        fn send(&self, _request: &HttpRequest) -> Result<HttpResponse, TransportError> {
            self.0.clone()
        }
    }

    fn ok(body: &str) -> Fixed {
        Fixed(Ok(HttpResponse {
            status: 200,
            content_type: Some("application/json".to_owned()),
            location: None,
            body: body.as_bytes().to_vec(),
        }))
    }

    fn arguments(list: &[&str]) -> Vec<String> {
        list.iter().map(|&argument| argument.to_owned()).collect()
    }

    fn token(name: &str) -> Option<String> {
        (name == "WRASSE_ADMIN_TOKEN").then(|| "admin-secret".to_owned())
    }

    fn config_file(sinks: &str) -> (tempfile::TempDir, String) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("wrasse-cli.toml");
        std::fs::write(
            &path,
            format!(
                "[admin]\nendpoint = \"https://wrasse.example.com\"\ntoken_env = \"WRASSE_ADMIN_TOKEN\"\n{sinks}"
            ),
        )
        .unwrap();
        (directory, path.to_string_lossy().into_owned())
    }

    #[test]
    fn should_print_version_and_help() {
        let outcome = run(&arguments(&["--version"]), &token, ok("{}"));
        assert_eq!(
            outcome.stdout,
            format!("wrasse {}", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(outcome.code, 0);
        for flag in ["--help", "-h", "help"] {
            let outcome = run(&arguments(&[flag]), &token, ok("{}"));
            assert_eq!(outcome.stdout, USAGE);
        }
    }

    #[test]
    fn should_report_usage_errors_with_exit_code_two() {
        for (list, problem) in [
            (vec![], "no command given"),
            (vec!["pull"], "unknown command pull"),
            (vec!["--config"], "--config needs a path"),
            (vec!["--verbose"], "unknown option --verbose"),
            (vec!["check", "extra"], "unexpected argument extra"),
        ] {
            let outcome = run(&arguments(&list), &token, ok("{}"));
            assert_eq!(outcome.code, 2, "{list:?}");
            assert!(
                outcome.stderr.starts_with(&format!("wrasse: {problem}")),
                "{list:?}"
            );
            assert!(outcome.stderr.contains("Usage: wrasse"), "{list:?}");
        }
    }

    #[test]
    fn should_confirm_the_connection_and_list_sinks() {
        let (_directory, path) = config_file("");
        let outcome = run(
            &arguments(&["--config", &path, "check"]),
            &token,
            ok(r#"{"colonies":[]}"#),
        );
        assert_eq!(
            outcome.stdout,
            "Connected to https://wrasse.example.com with the token in WRASSE_ADMIN_TOKEN: 0 colonies; no sinks configured."
        );
        let (_directory, path) = config_file(
            "[[sinks]]\nname = \"monti\"\ntype = \"montipora\"\n[[sinks]]\nname = \"gh\"\ntype = \"github\"\n",
        );
        let outcome = run(
            &arguments(&["check", "--config", &path]),
            &token,
            ok(r#"{"colonies":[]}"#),
        );
        assert!(
            outcome.stdout.ends_with("sinks: monti, gh."),
            "{}",
            outcome.stdout
        );
    }

    #[test]
    fn should_fail_with_the_fix_when_config_token_or_server_is_wrong() {
        let outcome = run(
            &arguments(&["--config", "/nonexistent/wrasse-cli.toml", "check"]),
            &token,
            ok("{}"),
        );
        assert_eq!(outcome.code, 1);
        assert!(outcome.stderr.contains("--config"), "{}", outcome.stderr);

        let (_directory, path) = config_file("");
        let outcome = run(
            &arguments(&["--config", &path, "check"]),
            &|_| None,
            ok("{}"),
        );
        assert_eq!(outcome.code, 1);
        assert!(
            outcome.stderr.contains("WRASSE_ADMIN_TOKEN"),
            "{}",
            outcome.stderr
        );

        let outcome = run(
            &arguments(&["--config", &path, "check"]),
            &token,
            Fixed(Err(TransportError("connection refused".to_owned()))),
        );
        assert_eq!(outcome.code, 1);
        assert!(
            outcome.stderr.contains("connection refused"),
            "{}",
            outcome.stderr
        );
    }
}
