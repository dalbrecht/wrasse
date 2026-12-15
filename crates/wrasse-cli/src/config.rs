// SPDX-License-Identifier: MIT OR Apache-2.0
//! `wrasse-cli.toml` (spec: Configuration): where the admin API is, which environment
//! variable holds its token, and the issue sinks triage files into.
//!
//! Secrets are named by environment variable (`token_env`) and never written in the file, so
//! a key such as `token` or `password` is refused with the fix.
//!
//! ```toml
//! [admin]
//! endpoint  = "https://wrasse.example.com"
//! token_env = "WRASSE_ADMIN_TOKEN"
//!
//! [[sinks]]
//! name      = "monti"
//! type      = "montipora"
//! token_env = "MONTI_TOKEN"
//! apps      = ["awayteam"]
//! endpoint  = "https://monti.internal:5375"
//! ```

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;

/// The file `wrasse` reads when no `--config` is given, relative to the working directory.
pub const DEFAULT_CONFIG_FILE: &str = "wrasse-cli.toml";

/// Keys that would put a secret in the file. Matched case-insensitively against every sink
/// setting.
const SECRET_KEYS: [&str; 6] = [
    "token",
    "password",
    "secret",
    "api_key",
    "apikey",
    "authorization",
];

/// The loaded and checked `wrasse-cli.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct CliConfig {
    /// The admin API.
    pub admin: AdminConfig,
    /// The issue sinks, in file order.
    pub sinks: Vec<SinkConfig>,
    /// `[retention] unreduced_days`: how long the server keeps an unreduced report, so `pull`
    /// can warn before it goes. Set it when the server's `wrasse.toml` changes the default.
    pub unreduced_days: u16,
}

/// The server's default `[retention] unreduced_days` (spec: Configuration).
pub const DEFAULT_UNREDUCED_DAYS: u16 = 30;

/// `[admin]`: the server's admin API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminConfig {
    /// The server's base URL, without a trailing slash: `https://`, or `http://` only on a
    /// loopback host.
    pub endpoint: String,
    /// The environment variable that holds the admin token.
    pub token_env: String,
}

/// Which tracker a sink writes to (spec: `IssueSink` built-ins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SinkKind {
    /// Montipora tickets over its REST API.
    Montipora,
    /// GitHub Issues.
    Github,
    /// A signed JSON webhook.
    Webhook,
}

/// One `[[sinks]]` entry. The settings a sink needs besides its credential (an endpoint, a
/// repository, a project) stay in `settings` for that sink to read.
#[derive(Debug, Clone, PartialEq)]
pub struct SinkConfig {
    /// The name `wrasse file` refers to it by; unique in the file.
    pub name: String,
    /// The tracker.
    pub kind: SinkKind,
    /// The environment variable that holds its credential, when it needs one.
    pub token_env: Option<String>,
    /// The apps it files for; empty means every app.
    pub apps: Vec<String>,
    /// Every other key of the entry.
    pub settings: toml::Table,
}

/// Why `wrasse-cli.toml` could not be used. Each message names the file or key and the fix.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The file could not be read.
    #[error(
        "could not read {path}: {source}; create it (crates/wrasse-cli/README.md shows one) or pass --config <path>"
    )]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// The file is not valid TOML, or has a key of the wrong type or an unknown key.
    #[error("{path} is not a valid wrasse-cli.toml: {reason}")]
    Malformed {
        /// The file.
        path: PathBuf,
        /// The parser's message, with the line.
        reason: String,
    },
    /// A key has a value the CLI refuses.
    #[error("{path}: {key} {reason}")]
    Invalid {
        /// The file.
        path: PathBuf,
        /// The key, such as `admin.endpoint` or `sinks[1].name`.
        key: String,
        /// What is wrong and how to fix it.
        reason: String,
    },
    /// The token's environment variable is not set.
    #[error(
        "the environment variable {variable} (named by {key}) is not set or is empty; export the token under that name"
    )]
    MissingToken {
        /// The variable.
        variable: String,
        /// The key that names it.
        key: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    admin: RawAdmin,
    #[serde(default)]
    sinks: Vec<RawSink>,
    #[serde(default)]
    retention: RawRetention,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRetention {
    unreduced_days: Option<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAdmin {
    endpoint: String,
    token_env: String,
}

#[derive(Deserialize)]
struct RawSink {
    name: String,
    #[serde(rename = "type")]
    kind: SinkKind,
    token_env: Option<String>,
    #[serde(default)]
    apps: Vec<String>,
    #[serde(flatten)]
    settings: toml::Table,
}

impl CliConfig {
    /// Reads and checks the file at `path`.
    ///
    /// # Errors
    /// [`ConfigError::Unreadable`] when the file cannot be read, otherwise as [`Self::parse`].
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Unreadable {
            path: path.to_owned(),
            source,
        })?;
        Self::parse(path, &text)
    }

    /// Parses and checks `text`; `path` only names the file in errors.
    ///
    /// # Errors
    /// [`ConfigError::Malformed`] for invalid TOML, a missing `[admin]` key, a wrong type, an
    /// unknown `[admin]` key or an unknown sink `type`; [`ConfigError::Invalid`] for an
    /// endpoint that is not `https` (or `http` on a loopback host), a `token_env` that is not
    /// an environment variable name, a blank or repeated sink name, or a secret written in a
    /// sink entry.
    ///
    /// # Examples
    /// ```
    /// use std::path::Path;
    /// use wrasse_cli::config::CliConfig;
    ///
    /// let config = CliConfig::parse(
    ///     Path::new("wrasse-cli.toml"),
    ///     "[admin]\nendpoint = \"https://wrasse.example.com/\"\ntoken_env = \"WRASSE_ADMIN_TOKEN\"\n",
    /// )
    /// .unwrap();
    /// assert_eq!(config.admin.endpoint, "https://wrasse.example.com");
    /// ```
    pub fn parse(path: &Path, text: &str) -> Result<Self, ConfigError> {
        let raw: RawConfig = toml::from_str(text).map_err(|error| ConfigError::Malformed {
            path: path.to_owned(),
            reason: describe_parse_error(text, &error),
        })?;
        let invalid = |key: String, reason: String| ConfigError::Invalid {
            path: path.to_owned(),
            key,
            reason,
        };
        let endpoint = check_endpoint(&raw.admin.endpoint)
            .map_err(|reason| invalid("admin.endpoint".to_owned(), reason))?;
        check_variable_name(&raw.admin.token_env)
            .map_err(|reason| invalid("admin.token_env".to_owned(), reason))?;
        let mut names = BTreeSet::new();
        let mut sinks = Vec::with_capacity(raw.sinks.len());
        for (index, sink) in raw.sinks.into_iter().enumerate() {
            let key = |field: &str| format!("sinks[{index}].{field}");
            let name = sink.name.trim().to_owned();
            if name.is_empty() {
                return Err(invalid(
                    key("name"),
                    "is blank; give the sink a name to file with".to_owned(),
                ));
            }
            if !names.insert(name.clone()) {
                return Err(invalid(
                    key("name"),
                    format!("repeats {name:?}; give each sink its own name"),
                ));
            }
            if let Some(variable) = &sink.token_env {
                check_variable_name(variable)
                    .map_err(|reason| invalid(key("token_env"), reason))?;
            }
            if let Some(secret) = sink
                .settings
                .keys()
                .find(|setting| SECRET_KEYS.contains(&setting.to_ascii_lowercase().as_str()))
            {
                return Err(invalid(
                    key(secret),
                    "would write a secret into the file; remove it and name the environment \
                     variable that holds it in token_env"
                        .to_owned(),
                ));
            }
            sinks.push(SinkConfig {
                name,
                kind: sink.kind,
                token_env: sink.token_env,
                apps: sink.apps,
                settings: sink.settings,
            });
        }
        let unreduced_days = raw
            .retention
            .unreduced_days
            .unwrap_or(DEFAULT_UNREDUCED_DAYS);
        if unreduced_days == 0 {
            return Err(invalid(
                "retention.unreduced_days".to_owned(),
                "is 0; set it to the server's [retention] unreduced_days (30 by default)"
                    .to_owned(),
            ));
        }
        Ok(Self {
            admin: AdminConfig {
                endpoint,
                token_env: raw.admin.token_env,
            },
            sinks,
            unreduced_days,
        })
    }

    /// The admin token, read from the variable `[admin] token_env` names through `env`.
    ///
    /// # Errors
    /// [`ConfigError::MissingToken`] when the variable is unset or blank.
    pub fn admin_token(&self, env: impl Fn(&str) -> Option<String>) -> Result<String, ConfigError> {
        env(&self.admin.token_env)
            .map(|token| token.trim().to_owned())
            .filter(|token| !token.is_empty())
            .ok_or_else(|| ConfigError::MissingToken {
                variable: self.admin.token_env.clone(),
                key: "admin.token_env".to_owned(),
            })
    }
}

/// The endpoint without a trailing slash, or why it is refused. The admin token goes in every
/// request, so plain `http` is allowed only where it never leaves the machine.
fn check_endpoint(endpoint: &str) -> Result<String, String> {
    // The value is never repeated back: a mistyped endpoint can carry a password in it.
    const REASON: &str = "must be an https:// URL with a host and no user, query or fragment \
                          (http:// only for localhost)";
    let trimmed = endpoint.trim().trim_end_matches('/');
    let (scheme, rest) = trimmed.split_once("://").ok_or_else(|| REASON.to_owned())?;
    let authority = rest.split('/').next().unwrap_or_default();
    let has_extras = rest.contains(['?', '#']) || authority.contains('@');
    // A bracketed IPv6 host keeps its colons; any other host ends at the port's colon.
    let host = if authority.starts_with('[') {
        authority.split_inclusive(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    let is_loopback = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    let is_allowed = match scheme {
        "https" => true,
        "http" => is_loopback,
        _ => false,
    };
    if host.is_empty() || has_extras || !is_allowed {
        return Err(REASON.to_owned());
    }
    Ok(trimmed.to_owned())
}

/// The parser's message and line, without the source snippet `toml` prints: that snippet
/// would repeat the offending line, which may hold a secret written in the wrong place.
fn describe_parse_error(text: &str, error: &toml::de::Error) -> String {
    let message = error.message().trim_end().replace('\n', " ");
    match error.span() {
        Some(span) => {
            let line = text
                .get(..span.start)
                .map_or(0, |before| before.matches('\n').count())
                + 1;
            format!("line {line}: {message}")
        }
        None => message,
    }
}

/// Accepts a portable environment variable name: an uppercase letter or underscore, then
/// uppercase letters, digits and underscores.
fn check_variable_name(name: &str) -> Result<(), String> {
    let mut characters = name.chars();
    let is_valid = characters
        .next()
        .is_some_and(|first| first.is_ascii_uppercase() || first == '_')
        && characters.all(|rest| rest.is_ascii_uppercase() || rest.is_ascii_digit() || rest == '_');
    if is_valid {
        Ok(())
    } else {
        Err(
            "is not an environment variable name such as WRASSE_ADMIN_TOKEN; name the \
             variable that holds the secret, never the secret itself"
                .to_owned(),
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const ADMIN: &str =
        "[admin]\nendpoint = \"https://wrasse.example.com\"\ntoken_env = \"WRASSE_ADMIN_TOKEN\"\n";

    fn parse(text: &str) -> Result<CliConfig, ConfigError> {
        CliConfig::parse(Path::new("wrasse-cli.toml"), text)
    }

    fn message(text: &str) -> String {
        parse(text).unwrap_err().to_string()
    }

    fn with_endpoint(endpoint: &str) -> String {
        format!("[admin]\nendpoint = \"{endpoint}\"\ntoken_env = \"WRASSE_ADMIN_TOKEN\"\n")
    }

    #[test]
    fn should_load_admin_and_sinks_with_their_settings() {
        let config = parse(&format!(
            "{ADMIN}\n[[sinks]]\nname = \"monti\"\ntype = \"montipora\"\ntoken_env = \"MONTI_TOKEN\"\napps = [\"awayteam\"]\nendpoint = \"https://monti.internal:5375\"\n\n[[sinks]]\nname = \"hook\"\ntype = \"webhook\"\n"
        ))
        .unwrap();
        assert_eq!(config.admin.endpoint, "https://wrasse.example.com");
        assert_eq!(config.admin.token_env, "WRASSE_ADMIN_TOKEN");
        assert_eq!(config.sinks.len(), 2);
        let monti = &config.sinks[0];
        assert_eq!(monti.kind, SinkKind::Montipora);
        assert_eq!(monti.token_env.as_deref(), Some("MONTI_TOKEN"));
        assert_eq!(monti.apps, vec!["awayteam".to_owned()]);
        assert_eq!(
            monti.settings.get("endpoint").and_then(toml::Value::as_str),
            Some("https://monti.internal:5375")
        );
        assert!(!monti.settings.contains_key("name"));
        assert_eq!(config.sinks[1].kind, SinkKind::Webhook);
        assert_eq!(config.sinks[1].apps.len(), 0);
    }

    #[test]
    fn should_accept_a_file_without_sinks() {
        let config = parse(ADMIN).unwrap();
        assert_eq!(config.sinks.len(), 0);
        assert_eq!(config.unreduced_days, DEFAULT_UNREDUCED_DAYS);
    }

    #[test]
    fn should_read_the_servers_retention_when_it_differs() {
        let config = parse(&format!("{ADMIN}[retention]\nunreduced_days = 14\n")).unwrap();
        assert_eq!(config.unreduced_days, 14);
        let error = message(&format!("{ADMIN}[retention]\nunreduced_days = 0\n"));
        assert!(error.contains("retention.unreduced_days is 0"), "{error}");
        let error = message(&format!("{ADMIN}[retention]\nunreduced_days = -1\n"));
        assert!(error.contains("line 5"), "{error}");
    }

    #[test]
    fn should_trim_the_trailing_slash_from_the_endpoint() {
        let config = parse(&with_endpoint("https://wrasse.example.com/team-a/")).unwrap();
        assert_eq!(config.admin.endpoint, "https://wrasse.example.com/team-a");
    }

    #[test]
    fn should_allow_http_only_on_a_loopback_host() {
        for endpoint in [
            "http://localhost:8787",
            "http://127.0.0.1",
            "http://[::1]:8787/",
        ] {
            assert!(parse(&with_endpoint(endpoint)).is_ok(), "{endpoint}");
        }
        for endpoint in [
            "http://wrasse.example.com",
            "http://192.168.1.10:8787",
            "ftp://localhost",
            "wrasse.example.com",
            "https://",
            "https://user@wrasse.example.com",
            "https://wrasse.example.com/?team=a",
            "https://wrasse.example.com/#top",
        ] {
            let error = message(&with_endpoint(endpoint));
            assert!(error.contains("admin.endpoint"), "{endpoint}: {error}");
            assert!(error.contains("https://"), "{endpoint}: {error}");
        }
    }

    #[test]
    fn should_refuse_a_token_env_that_is_not_a_variable_name() {
        for name in ["", "wrasse_token", "9TOKEN", "TOKEN-A", "eyJhbGciOi"] {
            let error = message(&format!(
                "[admin]\nendpoint = \"https://w.example.com\"\ntoken_env = \"{name}\"\n"
            ));
            assert!(error.contains("admin.token_env"), "{name}: {error}");
            assert!(
                error.contains("environment variable name"),
                "{name}: {error}"
            );
        }
        let error = message(&format!(
            "{ADMIN}[[sinks]]\nname = \"gh\"\ntype = \"github\"\ntoken_env = \"gh-token\"\n"
        ));
        assert!(error.contains("sinks[0].token_env"), "{error}");
    }

    #[test]
    fn should_never_repeat_a_rejected_value_that_may_be_a_secret() {
        let pasted = "pasted-credential-0123456789abcdef";
        for text in [
            format!("[admin]\nendpoint = \"https://w.example.com\"\ntoken_env = \"{pasted}\"\n"),
            format!(
                "[admin]\nendpoint = \"https://user:{pasted}@w.example.com\"\ntoken_env = \"T\"\n"
            ),
            format!(
                "{ADMIN}[[sinks]]\nname = \"gh\"\ntype = \"github\"\ntoken_env = \"{pasted}\"\n"
            ),
            format!("{ADMIN}[[sinks]]\nname = \"gh\"\ntype = \"github\"\ntoken = \"{pasted}\"\n"),
            format!(
                "[admin]\nendpoint = \"https://w.example.com\"\ntoken_env = \"T\"\ntoken = \"{pasted}\"\n"
            ),
        ] {
            let error = message(&text);
            assert!(!error.contains("0123456789abcdef"), "{error}");
        }
    }

    #[test]
    fn should_refuse_a_secret_written_in_the_file() {
        let error = message(
            "[admin]\nendpoint = \"https://w.example.com\"\ntoken_env = \"T\"\ntoken = \"abc\"\n",
        );
        assert!(error.contains("unknown field `token`"), "{error}");
        let error = message(&format!(
            "{ADMIN}[[sinks]]\nname = \"gh\"\ntype = \"github\"\nToken = \"abc\"\n"
        ));
        assert!(error.contains("sinks[0].Token"), "{error}");
        assert!(error.contains("token_env"), "{error}");
    }

    #[test]
    fn should_refuse_blank_and_repeated_sink_names() {
        let error = message(&format!(
            "{ADMIN}[[sinks]]\nname = \" \"\ntype = \"github\"\n"
        ));
        assert!(error.contains("sinks[0].name is blank"), "{error}");
        let error = message(&format!(
            "{ADMIN}[[sinks]]\nname = \"a\"\ntype = \"github\"\n[[sinks]]\nname = \"a\"\ntype = \"webhook\"\n"
        ));
        assert!(error.contains("sinks[1].name repeats \"a\""), "{error}");
    }

    #[test]
    fn should_explain_malformed_files_with_the_path() {
        let error = message("[admin\n");
        assert!(
            error.starts_with("wrasse-cli.toml is not a valid wrasse-cli.toml"),
            "{error}"
        );
        let error = message("[admin]\nendpoint = \"https://w.example.com\"\n");
        assert!(error.contains("token_env"), "{error}");
        let error = message(&format!(
            "{ADMIN}[[sinks]]\nname = \"j\"\ntype = \"jira\"\n"
        ));
        assert!(error.contains("jira"), "{error}");
    }

    #[test]
    fn should_name_the_file_and_the_fix_when_it_cannot_be_read() {
        let error = CliConfig::load(Path::new("/nonexistent/wrasse-cli.toml")).unwrap_err();
        let text = error.to_string();
        assert!(text.contains("/nonexistent/wrasse-cli.toml"), "{text}");
        assert!(text.contains("--config"), "{text}");
    }

    #[test]
    fn should_load_the_example_config() {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/wrasse-cli.example.toml"
        ));
        let config = CliConfig::load(path).unwrap();
        assert_eq!(config.admin.token_env, "WRASSE_ADMIN_TOKEN");
        assert_eq!(config.sinks[0].name, "monti");
    }

    #[test]
    fn should_load_a_file_from_disk() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(DEFAULT_CONFIG_FILE);
        std::fs::write(&path, ADMIN).unwrap();
        assert_eq!(
            CliConfig::load(&path).unwrap().admin.endpoint,
            "https://wrasse.example.com"
        );
    }

    #[test]
    fn should_read_the_admin_token_from_the_named_variable() {
        let config = parse(ADMIN).unwrap();
        let token = config
            .admin_token(|name| (name == "WRASSE_ADMIN_TOKEN").then(|| " abc \n".to_owned()))
            .unwrap();
        assert_eq!(token, "abc");
        for value in [None, Some("  ".to_owned())] {
            let error = config
                .admin_token(|_| value.clone())
                .unwrap_err()
                .to_string();
            assert!(error.contains("WRASSE_ADMIN_TOKEN"), "{error}");
            assert!(error.contains("export"), "{error}");
        }
    }
}
