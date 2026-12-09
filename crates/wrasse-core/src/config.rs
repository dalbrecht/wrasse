// SPDX-License-Identifier: MIT OR Apache-2.0
//! `WrasseConfig`: everything about a deployment, passed in by the host app at `init`.
//!
//! Nothing about a deployment is compiled into Wrasse (spec, Core). The shell builds this
//! record, or parses it from JSON, and the core checks every field before it starts.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::redaction::{RedactionError, RedactionRule, Redactor};
use crate::report::{AppInfo, ReportError, validate_kind};

/// The kinds a form offers when the config names none (spec).
pub const DEFAULT_KINDS: [&str; 4] = ["bug", "idea", "ux", "question"];
/// Most kinds one app may offer.
pub const MAX_KINDS: usize = 20;
/// Shortest tester token accepted, in characters.
pub const MIN_TOKEN_CHARS: usize = 16;
/// Longest tester token accepted, in characters.
pub const MAX_TOKEN_CHARS: usize = 512;
/// Longest endpoint URL accepted, in characters.
pub const MAX_ENDPOINT_CHARS: usize = 2_048;

/// The host app's Wrasse configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrasseConfig {
    /// The Wrasse server's base URL: `https://`, or `http://` only for a loopback host.
    pub endpoint: String,
    /// The build: app id, version, build number, commit and channel, copied into every report.
    pub app: AppInfo,
    /// The tester's token from the platform keystore, when the build has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tester_token: Option<String>,
    /// Where the runtime keeps the offline queue. The core never touches it.
    pub queue_dir: String,
    /// The app's own redaction rules, run after the built-ins.
    #[serde(default)]
    pub redaction: Vec<RedactionRule>,
    /// The kinds the form offers, in order; [`DEFAULT_KINDS`] when empty.
    #[serde(default)]
    pub kinds: Vec<String>,
}

/// Why a config was rejected. Every message names the field and the fix.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    /// The JSON does not have the config's shape (including an unknown field).
    #[error("the Wrasse config is not valid ({0}); compare it with WrasseConfig in the docs")]
    Malformed(String),
    /// A field breaks its rule.
    #[error("{field} {reason}; fix {field} in the Wrasse config")]
    Invalid {
        /// Dotted path of the field.
        field: String,
        /// What is wrong with it.
        reason: String,
    },
    /// An `app` field breaks the report schema's rule for it.
    #[error("{0} in the Wrasse config")]
    App(ReportError),
    /// A redaction rule is unusable.
    #[error(transparent)]
    Redaction(#[from] RedactionError),
}

impl ConfigError {
    /// A stable, language-neutral code for the error, used by the golden vectors.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Malformed(_) => "malformed",
            Self::Invalid { .. } | Self::App(_) => "invalid",
            Self::Redaction(error) => error.code(),
        }
    }

    /// The dotted path of the field at fault, when there is one.
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        match self {
            Self::Malformed(_) => None,
            Self::Invalid { field, .. } => Some(field),
            Self::App(error) => error.field(),
            Self::Redaction(_) => Some("redaction"),
        }
    }
}

/// A checked config with its redaction rules compiled, ready for drafts and the queue.
#[derive(Debug)]
pub struct ActiveConfig {
    /// The config as given, with `kinds` filled in when it was empty.
    pub config: WrasseConfig,
    /// The built-in and app redaction rules, compiled.
    pub redactor: Redactor,
}

impl ActiveConfig {
    /// Whether the form offers `kind`.
    #[must_use]
    pub fn allows_kind(&self, kind: &str) -> bool {
        self.config.kinds.iter().any(|allowed| allowed == kind)
    }
}

impl WrasseConfig {
    /// Parses a config from JSON. Unknown fields are rejected, so a typo fails loudly.
    ///
    /// # Errors
    /// [`ConfigError::Malformed`] when the JSON does not have the config's shape.
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        serde_json::from_str(json).map_err(|error| ConfigError::Malformed(error.to_string()))
    }

    /// Checks every field and compiles the redaction rules.
    ///
    /// # Errors
    /// The first rule the config breaks, naming the field and the fix.
    ///
    /// # Examples
    /// ```
    /// let json = std::fs::read_to_string(concat!(
    ///     env!("CARGO_MANIFEST_DIR"),
    ///     "/../../conformance/config/valid/minimal.json"
    /// )).unwrap();
    /// let active = wrasse_core::config::WrasseConfig::from_json(&json).unwrap().activate().unwrap();
    /// assert!(active.allows_kind("bug"));
    /// ```
    pub fn activate(mut self) -> Result<ActiveConfig, ConfigError> {
        validate_endpoint(&self.endpoint)?;
        self.app.validate().map_err(ConfigError::App)?;
        if let Some(token) = &self.tester_token {
            validate_token(token)?;
        }
        if self.queue_dir.trim().is_empty() {
            return Err(invalid("queue_dir", "must not be empty"));
        }
        if self.kinds.is_empty() {
            self.kinds = DEFAULT_KINDS
                .iter()
                .map(|kind| (*kind).to_owned())
                .collect();
        }
        validate_kinds(&self.kinds)?;
        let redactor = Redactor::new(&self.redaction)?;
        Ok(ActiveConfig {
            config: self,
            redactor,
        })
    }
}

fn invalid(field: &str, reason: &str) -> ConfigError {
    ConfigError::Invalid {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}

fn validate_endpoint(endpoint: &str) -> Result<(), ConfigError> {
    const REASON: &str = "must be an https:// URL with a host, and no user, query or fragment \
                          (http:// only for localhost)";
    if endpoint.chars().count() > MAX_ENDPOINT_CHARS {
        return Err(invalid("endpoint", "must be at most 2048 characters"));
    }
    let (is_https, rest) = match endpoint.split_once("://") {
        Some(("https", rest)) => (true, rest),
        Some(("http", rest)) => (false, rest),
        _ => return Err(invalid("endpoint", REASON)),
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let has_bad_character = endpoint
        .chars()
        .any(|character| character.is_whitespace() || character.is_control());
    if authority.is_empty()
        || authority.contains('@')
        || rest.contains(['?', '#'])
        || has_bad_character
    {
        return Err(invalid("endpoint", REASON));
    }
    let Some(host) = host_of(authority) else {
        return Err(invalid("endpoint", REASON));
    };
    if !is_https && !matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
        return Err(invalid(
            "endpoint",
            "must use https:// unless the host is localhost",
        ));
    }
    Ok(())
}

/// The host part of `host[:port]`, keeping an IPv6 literal's brackets, or `None` when the
/// authority is not a well-formed host (a DNS name or IP address) with an optional port.
fn host_of(authority: &str) -> Option<&str> {
    let (host, port) = if let Some(literal) = authority.strip_prefix('[') {
        let (address, after) = literal.split_once(']')?;
        address.parse::<std::net::Ipv6Addr>().ok()?;
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (&authority[..address.len() + 2], port)
    } else {
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        let is_name = !host.is_empty()
            && host
                .split('.')
                .all(|label| !label.is_empty() && label.bytes().all(is_name_byte));
        if !is_name {
            return None;
        }
        (host, port)
    };
    if let Some(port) = port {
        let is_digits =
            !port.is_empty() && port.len() <= 5 && port.bytes().all(|byte| byte.is_ascii_digit());
        if !is_digits || !(1..=65_535).contains(&port.parse::<u32>().ok()?) {
            return None;
        }
    }
    Some(host)
}

/// Letters, digits, hyphens and underscores: the bytes of one label in a host name.
fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

fn validate_token(token: &str) -> Result<(), ConfigError> {
    let length = token.chars().count();
    let is_printable = token.bytes().all(|byte| byte.is_ascii_graphic());
    if !(MIN_TOKEN_CHARS..=MAX_TOKEN_CHARS).contains(&length) || !is_printable {
        return Err(invalid(
            "tester_token",
            "must be 16 to 512 printable ASCII characters with no spaces; copy it again from the tester invite",
        ));
    }
    Ok(())
}

fn validate_kinds(kinds: &[String]) -> Result<(), ConfigError> {
    if kinds.len() > MAX_KINDS {
        return Err(invalid("kinds", "must list at most 20 kinds"));
    }
    for (index, kind) in kinds.iter().enumerate() {
        validate_kind(kind).map_err(|error| ConfigError::Invalid {
            field: "kinds[]".to_owned(),
            reason: match error {
                ReportError::TooLong { .. } => "must each be at most 32 characters".to_owned(),
                _ => {
                    "must each be lowercase letters, digits and hyphens, such as \"bug\"".to_owned()
                }
            },
        })?;
        if kinds.iter().take(index).any(|earlier| earlier == kind) {
            return Err(invalid("kinds[]", "must not repeat a kind"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_keep_ipv6_brackets_when_finding_the_host() {
        assert_eq!(host_of("[::1]:8787"), Some("[::1]"));
        assert_eq!(host_of("[::1]"), Some("[::1]"));
        assert_eq!(host_of("[::1"), None);
        assert_eq!(host_of("example.com:443"), Some("example.com"));
        assert_eq!(host_of("example.com"), Some("example.com"));
    }

    #[test]
    fn should_name_the_field_for_every_error() {
        let malformed = ConfigError::Malformed("eof".to_owned());
        assert_eq!((malformed.code(), malformed.field()), ("malformed", None));
        assert!(
            malformed
                .to_string()
                .contains("compare it with WrasseConfig")
        );
        let app = ConfigError::App(ReportError::Invalid {
            field: "app.commit".to_owned(),
            reason: "bad".to_owned(),
        });
        assert_eq!((app.code(), app.field()), ("invalid", Some("app.commit")));
        assert_eq!(
            app.to_string(),
            "app.commit bad; fix app.commit in the Wrasse config"
        );
    }
}
