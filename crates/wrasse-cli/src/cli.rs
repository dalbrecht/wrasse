// SPDX-License-Identifier: MIT OR Apache-2.0
//! The command line: parses arguments, runs one command and returns what to print. The
//! binary passes the real environment and HTTP client; tests pass their own.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::admin::{AdminClient, HttpClient};
use crate::config::{CliConfig, DEFAULT_CONFIG_FILE};
use crate::pull::{DEFAULT_INBOX, EXPIRY_WARNING_DAYS, PullOptions, pull};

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
  pull         Copy every open report into the inbox and write DIGEST.md
  --version    Print the version

Options:
  --config <path>  The config file (default: ./wrasse-cli.toml)
  --inbox <dir>    Where pull writes (default: ./.wrasse/inbox)
  --app <id>       Pull one app's reports only

The other triage commands (colonies, group, file, dismiss, note, tester) arrive with Task 5.3
of docs/plans/2026-12-08-wrasse-implementation-plan.md.";

/// What the binary passes in from the outside world.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    /// Reads an environment variable.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// The current time.
    pub now: Timestamp,
}

impl std::fmt::Debug for Context<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Context")
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

/// The options shared by the commands.
#[derive(Debug, Default)]
struct Options {
    config: Option<PathBuf>,
    inbox: Option<PathBuf>,
    app: Option<String>,
}

/// Runs one invocation. `context` supplies the environment and the time; `http` sends
/// admin requests.
pub fn run<H: HttpClient>(arguments: &[String], context: Context<'_>, http: H) -> Outcome {
    let mut options = Options::default();
    let mut command: Option<&str> = None;
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        let flag = argument.as_str();
        let slot = match flag {
            "--version" | "-V" => {
                return Outcome::success(format!("wrasse {}", env!("CARGO_PKG_VERSION")));
            }
            "--help" | "-h" | "help" => return Outcome::success(USAGE.to_owned()),
            "--config" | "--inbox" | "--app" => flag,
            other if other.starts_with('-') => {
                return Outcome::usage(&format!("unknown option {other}"));
            }
            other if command.is_none() => {
                command = Some(other);
                continue;
            }
            other => return Outcome::usage(&format!("unexpected argument {other}")),
        };
        let Some(value) = remaining.next() else {
            return Outcome::usage(&format!("{slot} needs a value"));
        };
        match slot {
            "--config" => options.config = Some(PathBuf::from(value)),
            "--inbox" => options.inbox = Some(PathBuf::from(value)),
            _ => options.app = Some(value.clone()),
        }
    }
    let is_pull = command == Some("pull");
    if !is_pull && (options.inbox.is_some() || options.app.is_some()) {
        return Outcome::usage("--inbox and --app apply to pull only");
    }
    let config_path = options
        .config
        .clone()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_FILE));
    match command {
        Some("check") => check(&config_path, context.env, http),
        Some("pull") => pull_command(&config_path, &options, context, http),
        Some(other) => Outcome::usage(&format!("unknown command {other}")),
        None => Outcome::usage("no command given"),
    }
}

/// The checked config and an admin client for it, or the message that says what to fix.
fn connect<H: HttpClient>(
    config_path: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    http: H,
) -> Result<(CliConfig, AdminClient<H>), Outcome> {
    let config = CliConfig::load(config_path)
        .map_err(|error| Outcome::failure(format!("wrasse: {error}")))?;
    let token = config
        .admin_token(env)
        .map_err(|error| Outcome::failure(format!("wrasse: {error}")))?;
    let admin = AdminClient::new(http, &config.admin.endpoint, &token);
    Ok((config, admin))
}

fn pull_command<H: HttpClient>(
    config_path: &Path,
    options: &Options,
    context: Context<'_>,
    http: H,
) -> Outcome {
    let (config, admin) = match connect(config_path, context.env, http) {
        Ok(connected) => connected,
        Err(outcome) => return outcome,
    };
    let pull_options = PullOptions {
        inbox: options
            .inbox
            .clone()
            .unwrap_or_else(|| PathBuf::from(DEFAULT_INBOX)),
        app: options.app.clone(),
        unreduced_days: config.unreduced_days,
        now: context.now,
        endpoint: config.admin.endpoint.clone(),
    };
    match pull(&admin, &pull_options) {
        Ok(summary) => {
            let mut stdout = format!(
                "Pulled {} into {} ({} downloaded, {} already there).",
                plural(summary.reports, "open report", "open reports"),
                pull_options.inbox.display(),
                plural(summary.downloaded, "file", "files"),
                summary.kept,
            );
            if !summary.removed.is_empty() {
                let _ = write!(
                    stdout,
                    "\nRemoved {} no longer open: {}.",
                    plural(summary.removed.len(), "report", "reports"),
                    summary.removed.join(", ")
                );
            }
            let _ = write!(stdout, "\nRead {} next.", summary.digest.display());
            let stderr = if summary.expiring.is_empty() {
                String::new()
            } else {
                let list: Vec<String> = summary
                    .expiring
                    .iter()
                    .map(|expiring| {
                        format!(
                            "{} ({}) at {}",
                            expiring.id, expiring.app_id, expiring.expires_at
                        )
                    })
                    .collect();
                format!(
                    "wrasse: warning: {} within {EXPIRY_WARNING_DAYS} days unless filed, noted or dismissed: {}",
                    plural(summary.expiring.len(), "report expires", "reports expire"),
                    list.join("; ")
                )
            };
            Outcome {
                stdout,
                stderr,
                code: 0,
            }
        }
        Err(error) => Outcome::failure(format!("wrasse: {error}")),
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

fn check<H: HttpClient>(
    config_path: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    http: H,
) -> Outcome {
    let (config, admin) = match connect(config_path, env, http) {
        Ok(connected) => connected,
        Err(outcome) => return outcome,
    };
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

    fn no_variables(_name: &str) -> Option<String> {
        None
    }

    fn context(env: &dyn Fn(&str) -> Option<String>) -> Context<'_> {
        Context {
            env,
            now: "2026-12-10T10:00:00Z".parse().unwrap(),
        }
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
        let outcome = run(&arguments(&["--version"]), context(&token), ok("{}"));
        assert_eq!(
            outcome.stdout,
            format!("wrasse {}", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(outcome.code, 0);
        for flag in ["--help", "-h", "help"] {
            let outcome = run(&arguments(&[flag]), context(&token), ok("{}"));
            assert_eq!(outcome.stdout, USAGE);
        }
    }

    #[test]
    fn should_report_usage_errors_with_exit_code_two() {
        for (list, problem) in [
            (vec![], "no command given"),
            (vec!["triage"], "unknown command triage"),
            (vec!["--config"], "--config needs a value"),
            (vec!["pull", "--app"], "--app needs a value"),
            (
                vec!["check", "--app", "awayteam"],
                "--inbox and --app apply to pull only",
            ),
            (vec!["--verbose"], "unknown option --verbose"),
            (vec!["check", "extra"], "unexpected argument extra"),
        ] {
            let outcome = run(&arguments(&list), context(&token), ok("{}"));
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
            context(&token),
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
            context(&token),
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
            context(&token),
            ok("{}"),
        );
        assert_eq!(outcome.code, 1);
        assert!(outcome.stderr.contains("--config"), "{}", outcome.stderr);

        let (_directory, path) = config_file("");
        let outcome = run(
            &arguments(&["--config", &path, "check"]),
            context(&no_variables),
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
            context(&token),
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
