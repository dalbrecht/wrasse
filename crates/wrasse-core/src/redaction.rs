// SPDX-License-Identifier: MIT OR Apache-2.0
//! Redaction: built-in rules plus an app's own regex rules, applied to every free-text field of
//! a report, to `context.state` and to log lines before anything leaves memory.
//!
//! Built-in rules, in the order they run: emails, bearer tokens, API-key shapes, `key=value`
//! secrets (a quoted value through its closing quote), card-like numbers (13 to 19 digits that
//! pass the Luhn check) and coordinate pairs (rounded to 2 decimals when either is more
//! precise). App rules run after them. A replacement is literal text: `$` in it is not a
//! capture-group reference. In `context.state`, every string under a credential-named key
//! (`password`, `api_key`, `authToken`, …) is replaced outright.
//!
//! The server runs the same rules again on ingest (spec, Security and privacy).

use regex::{Captures, NoExpand, Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use thiserror::Error;

use crate::report::FeedbackReport;

/// Most app rules one config may carry.
pub const MAX_APP_RULES: usize = 50;
/// Longest app rule pattern, in characters.
pub const MAX_PATTERN_CHARS: usize = 1_000;
/// Compiled size limit for one app rule, in bytes, so a hostile pattern cannot exhaust memory.
const COMPILED_SIZE_LIMIT: usize = 1 << 20;

/// Words that mark a `context.state` key as a credential (after lowercasing and removing `_`
/// and `-`), so its string values are replaced outright.
const SECRET_KEY_WORDS: [&str; 10] = [
    "password",
    "passwd",
    "secret",
    "token",
    "apikey",
    "accesskey",
    "privatekey",
    "authorization",
    "cookie",
    "sessionid",
];

/// Keys in `context.state` whose numeric values are coordinates and get rounded.
const COORDINATE_KEYS: [&str; 6] = ["lat", "latitude", "lon", "lng", "long", "longitude"];

/// An app's own redaction rule, as written in config (`[[redaction]]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionRule {
    /// A name for the rule, used in error messages.
    pub name: String,
    /// A regular expression (Rust `regex` syntax: no look-around or backreferences).
    pub pattern: String,
    /// Literal text that replaces each match.
    pub replace: String,
}

/// Why an app rule was rejected. Every message names the rule and the fix.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RedactionError {
    /// More app rules than [`MAX_APP_RULES`].
    #[error(
        "config has {actual} redaction rules, over the limit of {MAX_APP_RULES}; merge or drop rules"
    )]
    TooManyRules {
        /// How many rules the config has.
        actual: usize,
    },
    /// A rule has no name.
    #[error("redaction rule {index} has no name; give every [[redaction]] rule a name")]
    MissingName {
        /// Zero-based position of the rule in the config.
        index: usize,
    },
    /// A pattern is empty, too long, does not compile, or matches the empty string.
    #[error("redaction rule {name:?} has an unusable pattern: {reason}; fix its pattern")]
    InvalidPattern {
        /// The rule's name.
        name: String,
        /// What is wrong with the pattern.
        reason: String,
    },
}

impl RedactionError {
    /// A stable, language-neutral code for the error, used by the golden vectors.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooManyRules { .. } => "too_many_rules",
            Self::MissingName { .. } => "missing_name",
            Self::InvalidPattern { .. } => "invalid_pattern",
        }
    }
}

/// What a built-in rule does with a match.
#[derive(Debug)]
enum Action {
    /// Replace the whole match with literal text.
    Replace(&'static str),
    /// Keep capture group 1 (a key or scheme) and replace the rest.
    KeepPrefix(&'static str),
    /// Keep capture group 1 (the key and separator) and replace the value in group 2, keeping
    /// its quotes.
    Secret,
    /// Replace the match only when its digits pass the Luhn check.
    Card,
    /// Round a latitude, longitude pair to 2 decimals when either number is more precise.
    Coordinates,
}

#[derive(Debug)]
struct BuiltIn {
    regex: Regex,
    action: Action,
}

/// The built-in rules, in order. Patterns are constants, so a failure to compile is a bug that
/// the unit tests catch; it is skipped rather than panicking at run time.
fn built_in_rules() -> Vec<BuiltIn> {
    let rules: [(&str, Action); 6] = [
        (r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+", Action::Replace("[email]")),
        (
            r"(?i)\b(bearer\s+)[A-Za-z0-9\-._~+/]+=*",
            Action::KeepPrefix("[token]"),
        ),
        (
            concat!(
                r"\b(?:",
                r"(?:sk|pk|rk)_(?:live|test)_[A-Za-z0-9]{10,}",
                r"|sk-[A-Za-z0-9_-]{20,}",
                r"|AKIA[0-9A-Z]{16}",
                r"|gh[pousr]_[A-Za-z0-9]{36,}",
                r"|github_pat_[A-Za-z0-9_]{22,}",
                r"|xox[abposr]-[A-Za-z0-9-]{10,}",
                r"|AIza[0-9A-Za-z_-]{35}",
                r"|eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}",
                r")"
            ),
            Action::Replace("[api-key]"),
        ),
        (
            // A quoted value is consumed through its closing quote (escapes included), so a
            // secret with spaces or commas never leaks its tail.
            concat!(
                // A prefixed name (`client_secret`, `refresh-token`, `db_password`) is a secret too.
                r#"(?i)\b([a-z0-9_-]*?(?:api[_-]?key|token|secret|password|passwd)["']?\s*[:=]\s*)"#,
                r#"("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|["']?[^\s"',;&]+)"#
            ),
            Action::Secret,
        ),
        // The whole separated digit run, so a card after a leading number is still found;
        // `redact_card` picks the card-length spans inside it.
        (r"\b\d(?:[ -]?\d){12,}\b", Action::Card),
        (
            r"(-?\d{1,3}\.\d+)(\s*,\s*)(-?\d{1,3}\.\d+)",
            Action::Coordinates,
        ),
    ];
    rules
        .into_iter()
        .filter_map(|(pattern, action)| {
            Regex::new(pattern)
                .ok()
                .map(|regex| BuiltIn { regex, action })
        })
        .collect()
}

#[derive(Debug)]
struct AppRule {
    regex: Regex,
    replace: String,
}

/// Compiled redaction rules: the built-ins followed by an app's own.
#[derive(Debug)]
pub struct Redactor {
    built_ins: Vec<BuiltIn>,
    app_rules: Vec<AppRule>,
}

impl Default for Redactor {
    /// The built-in rules alone, for a deployment that configures no rules of its own.
    fn default() -> Self {
        Self {
            built_ins: built_in_rules(),
            app_rules: Vec::new(),
        }
    }
}

impl Redactor {
    /// Compiles the built-in rules and the app's rules.
    ///
    /// # Errors
    /// A [`RedactionError`] naming the first rule that is unnamed, too long, does not compile
    /// or matches the empty string, or [`RedactionError::TooManyRules`].
    ///
    /// # Examples
    /// ```
    /// use wrasse_core::redaction::{RedactionRule, Redactor};
    /// let rule = RedactionRule {
    ///     name: "order".to_owned(),
    ///     pattern: r"ORD-\d+".to_owned(),
    ///     replace: "[order]".to_owned(),
    /// };
    /// let redactor = Redactor::new(&[rule]).unwrap();
    /// assert_eq!(redactor.redact_text("ORD-42 for ann@example.com"), "[order] for [email]");
    /// ```
    pub fn new(app_rules: &[RedactionRule]) -> Result<Self, RedactionError> {
        if app_rules.len() > MAX_APP_RULES {
            return Err(RedactionError::TooManyRules {
                actual: app_rules.len(),
            });
        }
        let compiled = app_rules
            .iter()
            .enumerate()
            .map(|(index, rule)| compile_app_rule(index, rule))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            built_ins: built_in_rules(),
            app_rules: compiled,
        })
    }

    /// Returns `text` with every rule applied.
    #[must_use]
    pub fn redact_text(&self, text: &str) -> String {
        let mut redacted = text.to_owned();
        for rule in &self.built_ins {
            redacted = apply_built_in(rule, &redacted);
        }
        for rule in &self.app_rules {
            redacted = rule
                .regex
                .replace_all(&redacted, NoExpand(&rule.replace))
                .into_owned();
        }
        redacted
    }

    /// Redacts every free-text field of a report in place: the note, tags, route, breadcrumbs,
    /// every string and coordinate in `context.state`, and string feature-flag values.
    /// Identifiers, versions and enums are left alone, since they are not free text.
    pub fn redact_report(&self, report: &mut FeedbackReport) {
        report.note = self.redact_text(&report.note);
        for tag in &mut report.tags {
            *tag = self.redact_text(tag);
        }
        report.context.route = self.redact_text(&report.context.route);
        for breadcrumb in &mut report.context.breadcrumbs {
            *breadcrumb = self.redact_text(breadcrumb);
        }
        self.redact_object(&mut report.context.state);
        for value in report.context.feature_flags.values_mut() {
            if let Value::String(text) = value {
                *text = self.redact_text(text);
            }
        }
    }

    /// Redacts a JSON object in place: string values are redacted (recursively through arrays
    /// and objects), and numbers under a coordinate key such as `lat` are rounded.
    pub fn redact_object(&self, object: &mut Map<String, Value>) {
        for (key, value) in object.iter_mut() {
            if is_coordinate_key(key) {
                round_coordinate(value);
            }
            if is_secret_key(key) {
                // The key says what the value is, so no pattern has to recognise it.
                replace_secret_strings(value);
            }
            self.redact_value(value);
        }
    }

    fn redact_value(&self, value: &mut Value) {
        match value {
            Value::String(text) => *text = self.redact_text(text),
            Value::Array(items) => items.iter_mut().for_each(|item| self.redact_value(item)),
            Value::Object(object) => self.redact_object(object),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
}

fn compile_app_rule(index: usize, rule: &RedactionRule) -> Result<AppRule, RedactionError> {
    if rule.name.trim().is_empty() {
        return Err(RedactionError::MissingName { index });
    }
    let invalid = |reason: String| RedactionError::InvalidPattern {
        name: rule.name.clone(),
        reason,
    };
    if rule.pattern.is_empty() {
        return Err(invalid("it is empty".to_owned()));
    }
    let length = rule.pattern.chars().count();
    if length > MAX_PATTERN_CHARS {
        return Err(invalid(format!(
            "it is {length} characters, over the limit of {MAX_PATTERN_CHARS}"
        )));
    }
    let regex = RegexBuilder::new(&rule.pattern)
        .size_limit(COMPILED_SIZE_LIMIT)
        .build()
        .map_err(|error| {
            invalid(format!(
                "it does not compile ({})",
                last_line(&error.to_string())
            ))
        })?;
    if regex.is_match("") {
        return Err(invalid(
            "it matches the empty string, so it would redact everywhere".to_owned(),
        ));
    }
    Ok(AppRule {
        regex,
        replace: rule.replace.clone(),
    })
}

fn last_line(text: &str) -> &str {
    text.lines().last().unwrap_or(text).trim()
}

fn apply_built_in(rule: &BuiltIn, text: &str) -> String {
    match rule.action {
        Action::Replace(with) => rule.regex.replace_all(text, NoExpand(with)).into_owned(),
        Action::KeepPrefix(with) => rule
            .regex
            .replace_all(text, |captures: &Captures<'_>| {
                format!("{}{with}", group(captures, 1))
            })
            .into_owned(),
        Action::Secret => rule
            .regex
            .replace_all(text, |captures: &Captures<'_>| {
                let value = group(captures, 2);
                let quote = match value.chars().next() {
                    Some(quote @ ('"' | '\'')) if value.len() > 1 && value.ends_with(quote) => {
                        quote.to_string()
                    }
                    _ => String::new(),
                };
                format!("{}{quote}[secret]{quote}", group(captures, 1))
            })
            .into_owned(),
        Action::Card => rule
            .regex
            .replace_all(text, |captures: &Captures<'_>| {
                redact_card(group(captures, 0))
            })
            .into_owned(),
        Action::Coordinates => rule
            .regex
            .replace_all(text, |captures: &Captures<'_>| {
                let (latitude, separator, longitude) =
                    (group(captures, 1), group(captures, 2), group(captures, 3));
                let is_precise = decimals(latitude) > 2 || decimals(longitude) > 2;
                match (latitude.parse::<f64>(), longitude.parse::<f64>()) {
                    (Ok(lat), Ok(lon)) if is_precise && lat.abs() <= 90.0 && lon.abs() <= 180.0 => {
                        format!(
                            "{}{separator}{}",
                            coarse(latitude, lat),
                            coarse(longitude, lon)
                        )
                    }
                    _ => group(captures, 0).to_owned(),
                }
            })
            .into_owned(),
    }
}

/// Digits after the decimal point.
fn decimals(number: &str) -> usize {
    number
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len())
}

/// A coordinate at 2 decimals; one already that coarse keeps its original text.
fn coarse(text: &str, value: f64) -> String {
    if decimals(text) > 2 {
        format!("{value:.2}")
    } else {
        text.to_owned()
    }
}

fn group<'text>(captures: &Captures<'text>, index: usize) -> &'text str {
    captures.get(index).map_or("", |matched| matched.as_str())
}

/// Redacts the card inside a run of digit groups. The longest run that passes the Luhn check
/// wins; when the whole run fails, runs that start and end on group boundaries are tried, so
/// a card followed by an expiry or CVV (`4111 1111 1111 1111 12/28`) is still caught. A run
/// with no separators is only checked whole, to keep long ids from matching by chance.
fn redact_card(candidate: &str) -> String {
    // Byte ranges of the digit groups between spaces and dashes.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (index, character) in candidate.char_indices() {
        match (character.is_ascii_digit(), start) {
            (true, None) => start = Some(index),
            (false, Some(begin)) => {
                groups.push((begin, index));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(begin) = start {
        groups.push((begin, candidate.len()));
    }
    let mut spans = Vec::new();
    collect_card_spans(candidate, &groups, &mut spans);
    spans.sort_unstable();
    let mut redacted = String::with_capacity(candidate.len());
    let mut cursor = 0;
    for (from, to) in spans {
        redacted.push_str(&candidate[cursor..from]);
        redacted.push_str("[card]");
        cursor = to;
    }
    redacted.push_str(&candidate[cursor..]);
    redacted
}

/// Finds the longest Luhn-passing span of 13 to 19 digits that starts and ends on group
/// boundaries, then searches the groups on either side of it, so a run holding several cards
/// redacts each one. Spans stop growing past 19 digits, which keeps a long run linear.
fn collect_card_spans(candidate: &str, groups: &[(usize, usize)], spans: &mut Vec<(usize, usize)>) {
    let mut best: Option<(usize, usize)> = None;
    for first in 0..groups.len() {
        let mut digits = 0;
        for last in first..groups.len() {
            digits += groups[last].1 - groups[last].0;
            if digits > 19 {
                break;
            }
            let (from, to) = (groups[first].0, groups[last].1);
            let is_longer = best.is_none_or(|(best_first, best_last)| {
                to - from > groups[best_last].1 - groups[best_first].0
            });
            if digits >= 13 && is_longer && passes_luhn(&candidate[from..to]) {
                best = Some((first, last));
            }
        }
    }
    if let Some((first, last)) = best {
        spans.push((groups[first].0, groups[last].1));
        collect_card_spans(candidate, &groups[..first], spans);
        collect_card_spans(candidate, &groups[last + 1..], spans);
    }
}

/// The Luhn checksum over the digits of `candidate`, ignoring spaces and dashes.
fn passes_luhn(candidate: &str) -> bool {
    let digits: Vec<u32> = candidate
        .chars()
        .filter_map(|character| character.to_digit(10))
        .collect();
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(position, &digit)| {
            if position % 2 == 1 {
                let doubled = digit * 2;
                if doubled > 9 { doubled - 9 } else { doubled }
            } else {
                digit
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// Whether a state key names a credential: `password`, `api_key`, `authToken`, `x-api-key`,
/// `client_secret` and the like, compared without case, `_` or `-`.
fn is_secret_key(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(|character| !matches!(character, '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect();
    SECRET_KEY_WORDS
        .iter()
        .any(|word| normalized.contains(word))
}

/// Replaces every string under a secret key, through arrays and objects; numbers, booleans
/// and nulls stay, since they carry no credential and keep the state's shape.
fn replace_secret_strings(value: &mut Value) {
    match value {
        Value::String(text) => "[secret]".clone_into(text),
        Value::Array(items) => items.iter_mut().for_each(replace_secret_strings),
        Value::Object(object) => object.values_mut().for_each(replace_secret_strings),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn is_coordinate_key(key: &str) -> bool {
    COORDINATE_KEYS
        .iter()
        .any(|candidate| key.eq_ignore_ascii_case(candidate))
}

fn round_coordinate(value: &mut Value) {
    let rounded = value
        .as_f64()
        .filter(|_| value.is_f64())
        .and_then(|number| Number::from_f64((number * 100.0).round() / 100.0));
    if let Some(number) = rounded {
        *value = Value::Number(number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_apply_only_the_built_in_rules_by_default() {
        let redactor = Redactor::default();
        assert_eq!(
            redactor.redact_text("ORD-42 for ann@example.com"),
            "ORD-42 for [email]"
        );
    }

    fn rule(name: &str, pattern: &str, replace: &str) -> RedactionRule {
        RedactionRule {
            name: name.to_owned(),
            pattern: pattern.to_owned(),
            replace: replace.to_owned(),
        }
    }

    #[test]
    fn should_compile_every_built_in_rule() {
        assert_eq!(built_in_rules().len(), 6);
    }

    #[test]
    fn should_treat_dollar_signs_in_a_replacement_as_literal_text() {
        let redactor = Redactor::new(&[rule("price", r"(\d+) EUR", "$1 [price]")]).unwrap();
        assert_eq!(redactor.redact_text("cost 12 EUR"), "cost $1 [price]");
    }

    #[test]
    fn should_reject_a_pattern_over_the_length_limit() {
        let error =
            Redactor::new(&[rule("long", &"a".repeat(MAX_PATTERN_CHARS + 1), "x")]).unwrap_err();
        assert_eq!(error.code(), "invalid_pattern");
        assert!(
            error
                .to_string()
                .contains("over the limit of 1000; fix its pattern")
        );
    }

    #[test]
    fn should_reject_more_rules_than_the_limit() {
        let rules = vec![rule("r", "x", "y"); MAX_APP_RULES + 1];
        let error = Redactor::new(&rules).unwrap_err();
        assert_eq!(error.code(), "too_many_rules");
        assert!(error.to_string().contains("51 redaction rules"));
    }

    #[test]
    fn should_round_only_float_coordinates() {
        let mut value = Value::from(3);
        round_coordinate(&mut value);
        assert_eq!(value, Value::from(3));
        let mut value = Value::from(37.774_929);
        round_coordinate(&mut value);
        assert_eq!(value, Value::from(37.77));
    }

    #[test]
    fn should_leave_out_of_range_coordinate_pairs_alone() {
        let redactor = Redactor::new(&[]).unwrap();
        assert_eq!(
            redactor.redact_text("v 123.4567, 200.1234"),
            "v 123.4567, 200.1234"
        );
    }

    #[test]
    fn should_return_an_empty_group_when_a_capture_is_missing() {
        let regex = Regex::new("(a)|b").unwrap();
        let captures = regex.captures("b").unwrap();
        assert_eq!(group(&captures, 1), "");
    }

    #[test]
    fn should_report_the_last_line_of_a_regex_compile_error() {
        assert_eq!(
            last_line("regex parse error:\n    (\n    ^\nerror: unclosed group"),
            "error: unclosed group"
        );
        assert_eq!(last_line(""), "");
    }
}
