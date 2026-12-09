// SPDX-License-Identifier: MIT OR Apache-2.0
//! Replays the language-neutral golden vectors in `conformance/` through the Rust core. Every
//! other binding replays the same files (shared-core tenet: conformance is golden vectors).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use std::collections::VecDeque;
use wrasse_core::buffers::{Breadcrumbs, Level, LogBuffer};
use wrasse_core::config::WrasseConfig;
use wrasse_core::draft::{FormInput, PendingAttachment, Recorder, Submission, Trigger};
use wrasse_core::queue::{
    AttachmentOutcome, FlushOutcome, MemoryQueueStore, QueueStore, Transport, TransportError,
    enqueue, flush,
};
use wrasse_core::redaction::{RedactionRule, Redactor};
use wrasse_core::report::AttachmentKind;
use wrasse_core::report::AttachmentRef;
use wrasse_core::report::{FeedbackReport, json_schema};

fn conformance(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance")
        .join(relative)
}

fn vectors(relative: &str) -> Vec<(String, String)> {
    let mut files: Vec<_> = fs::read_dir(conformance(relative))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    assert!(
        !files.is_empty(),
        "no golden vectors in conformance/{relative}"
    );
    files
        .into_iter()
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                fs::read_to_string(path).unwrap(),
            )
        })
        .collect()
}

#[test]
fn should_round_trip_every_golden_report() {
    for (name, json) in vectors("reports/valid") {
        let report =
            FeedbackReport::from_json(&json).unwrap_or_else(|error| panic!("{name}: {error}"));
        let again = FeedbackReport::from_json(&report.to_json()).unwrap();
        assert_eq!(again, report, "{name} changed in a round trip");
    }
}

#[test]
fn should_reject_every_invalid_golden_report_with_its_expected_error() {
    for (name, json) in vectors("reports/invalid") {
        let vector: Value = serde_json::from_str(&json).unwrap();
        let expected_code = vector["error"]["code"].as_str().unwrap();
        let expected_field = vector["error"]["field"].as_str();
        let error = FeedbackReport::from_json(&vector["report"].to_string())
            .expect_err(&format!("{name} was accepted"));
        assert_eq!(
            (error.code(), error.field()),
            (expected_code, expected_field),
            "{name}: {error}"
        );
    }
}

/// Fails when the committed JSON Schema no longer matches the types. Run with
/// `WRASSE_BLESS=1 cargo test -p wrasse-core --test golden` (or `make gen-schema`) to rewrite it.
#[test]
fn should_match_the_committed_json_schema() {
    let path = conformance("schema/feedback-report.v1.json");
    let generated = json_schema();
    if std::env::var_os("WRASSE_BLESS").is_some() {
        fs::write(&path, &generated).unwrap();
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "conformance/schema/feedback-report.v1.json is out of date; run `make gen-schema` and commit it"
    );
}

fn schema_validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(&json_schema()).unwrap();
    jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap()
}

/// Other bindings and third-party readers validate against the published JSON Schema, so it
/// must accept every valid vector and reject every invalid one whose rule it can express.
#[test]
fn should_agree_with_the_json_schema_on_every_golden_report() {
    let validator = schema_validator();
    for (name, json) in vectors("reports/valid") {
        let report: Value = serde_json::from_str(&json).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(&report)
            .map(|error| error.to_string())
            .collect();
        assert!(
            errors.is_empty(),
            "the JSON Schema rejects valid {name}: {errors:?}"
        );
    }
    for (name, json) in vectors("reports/invalid") {
        let vector: Value = serde_json::from_str(&json).unwrap();
        let expected = vector["json_schema_rejects"]
            .as_bool()
            .expect("json_schema_rejects is a bool");
        assert_eq!(
            !validator.is_valid(&vector["report"]),
            expected,
            "{name}: json_schema_rejects is {expected}, but the JSON Schema disagrees"
        );
    }
}

fn redaction_vector(name: &str) -> Value {
    serde_json::from_str(
        &fs::read_to_string(conformance(&format!("redaction/{name}.json"))).unwrap(),
    )
    .unwrap()
}

fn rules_of(vector: &Value) -> Vec<RedactionRule> {
    serde_json::from_value(vector["rules"].clone()).unwrap()
}

#[test]
fn should_redact_every_golden_text_case() {
    for file in ["built-ins", "app-rules"] {
        let vector = redaction_vector(file);
        let redactor = Redactor::new(&rules_of(&vector)).unwrap();
        for case in vector["cases"].as_array().unwrap() {
            let input = case["input"].as_str().unwrap();
            assert_eq!(
                redactor.redact_text(input),
                case["output"].as_str().unwrap(),
                "{file}: {}",
                case["name"]
            );
        }
    }
}

#[test]
fn should_reject_every_invalid_golden_rule_set() {
    let vector = redaction_vector("invalid-rules");
    for case in vector["cases"].as_array().unwrap() {
        let error =
            Redactor::new(&rules_of(case)).expect_err(&format!("{} was accepted", case["name"]));
        assert_eq!(
            error.code(),
            case["error"].as_str().unwrap(),
            "{}: {error}",
            case["name"]
        );
    }
}

#[test]
fn should_redact_the_golden_report() {
    let vector = redaction_vector("report");
    let redactor = Redactor::new(&rules_of(&vector)).unwrap();
    let mut report = FeedbackReport::from_json(&vector["report"].to_string()).unwrap();
    redactor.redact_report(&mut report);
    let expected = FeedbackReport::from_json(&vector["redacted"].to_string()).unwrap();
    assert_eq!(report, expected);
}

fn buffer_cases(name: &str) -> Vec<Value> {
    let path = conformance(&format!("buffers/{name}.json"));
    let vector: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    vector["cases"].as_array().unwrap().clone()
}

fn message_of(line: &Value) -> String {
    if let Some(message) = line["message"].as_str() {
        return message.to_owned();
    }
    let fill = line["fill"].as_str().unwrap();
    let bytes = usize::try_from(line["bytes"].as_u64().unwrap()).unwrap();
    fill.repeat(bytes / fill.len())
}

#[test]
fn should_replay_every_golden_log_buffer_case() {
    for case in buffer_cases("logs") {
        let mut logs = LogBuffer::new();
        for line in case["push"].as_array().unwrap() {
            let level: Level = serde_json::from_value(line["level"].clone()).unwrap();
            for _ in 0..line["repeat"].as_u64().unwrap_or(1) {
                logs.push(level, &message_of(line));
            }
        }
        let name = &case["name"];
        let expected = &case["expected"];
        assert_eq!(
            logs.len() as u64,
            expected["lines"].as_u64().unwrap(),
            "{name}: lines"
        );
        assert_eq!(
            logs.bytes() as u64,
            expected["bytes"].as_u64().unwrap(),
            "{name}: bytes"
        );
        let lines = logs.snapshot();
        for (key, line) in [("first", lines.first()), ("last", lines.last())] {
            if let Some(want) = expected.get(key) {
                let line = line.unwrap();
                assert_eq!(
                    serde_json::to_value(line.level).unwrap(),
                    want["level"],
                    "{name}: {key} level"
                );
                assert_eq!(
                    line.message.len() as u64,
                    want["bytes"].as_u64().unwrap(),
                    "{name}: {key} bytes"
                );
            }
        }
        if let Some(render) = expected.get("render") {
            assert_eq!(logs.render(), render.as_str().unwrap(), "{name}: render");
        }
    }
}

#[test]
fn should_replay_every_golden_breadcrumb_case() {
    for case in buffer_cases("breadcrumbs") {
        let mut trail = Breadcrumbs::new();
        for route in case["push"].as_array().unwrap() {
            trail.push(route.as_str().unwrap());
        }
        let expected: Vec<String> = serde_json::from_value(case["expected"].clone()).unwrap();
        assert_eq!(trail.snapshot(), expected, "{}", case["name"]);
    }
}

#[test]
fn should_activate_every_valid_golden_config() {
    for (name, json) in vectors("config/valid") {
        let config =
            WrasseConfig::from_json(&json).unwrap_or_else(|error| panic!("{name}: {error}"));
        let active = config
            .activate()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(
            !active.config.kinds.is_empty(),
            "{name}: kinds were not filled in"
        );
        assert!(!active.allows_kind("not-offered"), "{name}");
    }
}

#[test]
fn should_reject_every_invalid_golden_config_naming_its_field() {
    for (name, json) in vectors("config/invalid") {
        let vector: Value = serde_json::from_str(&json).unwrap();
        let error = WrasseConfig::from_json(&vector["config"].to_string())
            .and_then(WrasseConfig::activate)
            .expect_err(&format!("{name} was accepted"));
        let expected = (
            vector["error"]["code"].as_str().unwrap(),
            vector["error"]["field"].as_str(),
        );
        assert_eq!((error.code(), error.field()), expected, "{name}: {error}");
        let message = error.to_string();
        if let Some(field) = expected.1 {
            assert!(
                message.contains(field),
                "{name}: {message} does not name {field}"
            );
        }
        assert!(
            ["fix", "shorten", "compare"]
                .iter()
                .any(|fix| message.contains(fix)),
            "{name}: {message} does not say how to fix it"
        );
    }
}

fn replay_draft_steps(recorder: &mut Recorder, steps: &[Value]) -> Option<Submission> {
    let mut draft = None;
    let mut submission = None;
    for step in steps {
        match step["op"].as_str().unwrap() {
            "screen_changed" => recorder.screen_changed(step["route"].as_str().unwrap()),
            "log_line" => recorder.log_line(
                serde_json::from_value::<Level>(step["level"].clone()).unwrap(),
                step["message"].as_str().unwrap(),
            ),
            "begin_report" => {
                let trigger: Trigger = serde_json::from_value(step["trigger"].clone()).unwrap();
                draft = Some(recorder.begin_report(trigger).unwrap());
            }
            "attach" => {
                let kind: AttachmentKind = serde_json::from_value(step["kind"].clone()).unwrap();
                let bytes = vec![0; usize::try_from(step["bytes"].as_u64().unwrap()).unwrap()];
                let annotated = step["annotated"].as_bool();
                let result = recorder.attach(
                    draft.unwrap(),
                    kind,
                    step["mime"].as_str().unwrap(),
                    bytes,
                    annotated,
                );
                match step["error"].as_str() {
                    Some(code) => assert_eq!(result.unwrap_err().code(), code),
                    None => result.unwrap(),
                }
            }
            "submit" => {
                let form: FormInput = serde_json::from_value(step["form"].clone()).unwrap();
                submission = Some(recorder.submit(draft.unwrap(), form).unwrap());
            }
            other => panic!("unknown draft step {other}"),
        }
    }
    submission
}

#[test]
fn should_replay_every_golden_draft_trace() {
    for (name, json) in vectors("drafts") {
        let vector: Value = serde_json::from_str(&json).unwrap();
        let config: WrasseConfig = serde_json::from_value(vector["config"].clone()).unwrap();
        let mut recorder = Recorder::new(config.activate().unwrap());
        let submission =
            replay_draft_steps(&mut recorder, vector["steps"].as_array().unwrap()).unwrap();
        let expected =
            FeedbackReport::from_json(&vector["expected"]["report"].to_string()).unwrap();
        assert_eq!(submission.report, expected, "{name}: report");
        let logs = submission.attachments.last().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&logs.bytes),
            vector["expected"]["logs"].as_str().unwrap(),
            "{name}: logs"
        );
    }
}

/// Plays back the calls a queue trace expects, failing on any call out of order.
struct ScriptedTransport {
    calls: VecDeque<Value>,
    trace: String,
}

impl ScriptedTransport {
    fn next(&mut self, call: &str, id: &str, attachment: Option<&str>) -> Value {
        let expected = self
            .calls
            .pop_front()
            .unwrap_or_else(|| panic!("{}: unexpected {call} {id}", self.trace));
        assert_eq!(expected["call"], call, "{}", self.trace);
        assert_eq!(expected["id"], id, "{}", self.trace);
        assert_eq!(
            expected["attachment"].as_str(),
            attachment,
            "{}",
            self.trace
        );
        expected["result"].clone()
    }
}

fn transport_error(result: &Value) -> Option<TransportError> {
    result
        .get("error")
        .map(|error| serde_json::from_value(error.clone()).unwrap())
}

impl Transport for ScriptedTransport {
    fn create_report(&mut self, report_json: &str) -> Result<(), TransportError> {
        let id = FeedbackReport::from_json(report_json).unwrap().id;
        let result = self.next("create_report", &id, None);
        transport_error(&result).map_or(Ok(()), Err)
    }

    fn upload_attachment(
        &mut self,
        report_id: &str,
        attachment: &AttachmentRef,
        bytes: &[u8],
    ) -> Result<AttachmentOutcome, TransportError> {
        assert_eq!(
            bytes.len() as u64,
            attachment.bytes,
            "{}: bytes of {}",
            self.trace,
            attachment.id
        );
        let result = self.next("upload_attachment", report_id, Some(&attachment.id));
        match transport_error(&result) {
            Some(error) => Err(error),
            None => Ok(serde_json::from_value(result).unwrap()),
        }
    }
}

fn queued_submission(step: &Value) -> Submission {
    let base = fs::read_to_string(conformance(&format!(
        "reports/valid/{}.json",
        step["report"].as_str().unwrap()
    )));
    let mut report = FeedbackReport::from_json(&base.unwrap()).unwrap();
    step["id"].as_str().unwrap().clone_into(&mut report.id);
    if let Some(attachments) = step.get("attachments") {
        report.attachments = attachments
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(index, attachment)| AttachmentRef {
                id: format!("att_{}", index + 1),
                kind: serde_json::from_value(attachment["type"].clone()).unwrap(),
                mime: attachment["mime"].as_str().unwrap().to_owned(),
                bytes: attachment["bytes"].as_u64().unwrap(),
                annotated: None,
            })
            .collect();
    }
    let attachments = report
        .attachments
        .iter()
        .map(|reference| PendingAttachment {
            reference: reference.clone(),
            bytes: vec![0; usize::try_from(reference.bytes).unwrap()],
        })
        .collect();
    Submission {
        report,
        attachments,
    }
}

#[test]
fn should_replay_every_golden_queue_trace() {
    for (name, json) in vectors("queue") {
        let vector: Value = serde_json::from_str(&json).unwrap();
        let mut store = MemoryQueueStore::new();
        for (index, step) in vector["steps"].as_array().unwrap().iter().enumerate() {
            let trace = format!("{name} step {index}");
            match step["op"].as_str().unwrap() {
                "enqueue" => {
                    let dropped: Vec<String> = enqueue(&mut store, queued_submission(step))
                        .unwrap()
                        .into_iter()
                        .map(|drop| drop.id)
                        .collect();
                    let expected: Vec<String> =
                        serde_json::from_value(step["expect_dropped"].clone()).unwrap();
                    assert_eq!(dropped, expected, "{trace}");
                }
                "flush" => {
                    let calls = step["calls"].as_array().unwrap().iter().cloned().collect();
                    let mut transport = ScriptedTransport {
                        calls,
                        trace: trace.clone(),
                    };
                    let outcome =
                        flush(&mut store, &mut transport, step["now"].as_str().unwrap()).unwrap();
                    let expected: FlushOutcome =
                        serde_json::from_value(step["expect"].clone()).unwrap();
                    assert_eq!(outcome, expected, "{trace}");
                    assert!(
                        transport.calls.is_empty(),
                        "{trace}: calls not made: {:?}",
                        transport.calls
                    );
                }
                "lose_attachment" => {
                    // Simulates a damaged store: the entry stays, one attachment's bytes are gone.
                    let id = step["id"].as_str().unwrap();
                    let lost = step["attachment"].as_str().unwrap();
                    let entry = store
                        .entries()
                        .unwrap()
                        .into_iter()
                        .find(|entry| entry.id() == id)
                        .unwrap();
                    let kept: Vec<(String, Vec<u8>)> = entry
                        .report
                        .attachments
                        .iter()
                        .filter(|attachment| attachment.id != lost)
                        .map(|attachment| {
                            (
                                attachment.id.clone(),
                                store.attachment(id, &attachment.id).unwrap(),
                            )
                        })
                        .collect();
                    store.remove(id).unwrap();
                    store.put(&entry, &kept).unwrap();
                }
                other => panic!("{trace}: unknown op {other}"),
            }
        }
    }
}
