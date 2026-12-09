// SPDX-License-Identifier: MIT OR Apache-2.0
//! The file-backed queue store, driven through the core's queue policy as a shell would.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;

use wrasse_core::draft::{PendingAttachment, Submission};
use wrasse_core::queue::{
    AttachmentOutcome, QueueStore, Transport, TransportError, UploadState, enqueue, flush,
};
use wrasse_core::report::{AttachmentRef, FeedbackReport};
use wrasse_runtime::FileQueueStore;

const REPORT_ID: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1X";

fn submission() -> Submission {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/reports/valid/spec-example.json");
    let mut report = FeedbackReport::from_json(&fs::read_to_string(path).unwrap()).unwrap();
    let contents: [&[u8]; 2] = [b"png", b"logs"];
    let attachments = report
        .attachments
        .iter_mut()
        .zip(contents)
        .map(|(reference, bytes)| {
            reference.bytes = bytes.len() as u64;
            PendingAttachment {
                reference: reference.clone(),
                bytes: bytes.to_vec(),
            }
        })
        .collect();
    Submission {
        report,
        attachments,
    }
}

/// Answers every request with the scripted result and records the attachment bytes it saw.
#[derive(Default)]
struct RecordingTransport {
    create_result: Option<TransportError>,
    uploads: Vec<(String, Vec<u8>)>,
}

impl Transport for RecordingTransport {
    fn create_report(&mut self, _report_json: &str) -> Result<(), TransportError> {
        self.create_result.clone().map_or(Ok(()), Err)
    }

    fn upload_attachment(
        &mut self,
        _report_id: &str,
        attachment: &AttachmentRef,
        bytes: &[u8],
    ) -> Result<AttachmentOutcome, TransportError> {
        self.uploads.push((attachment.id.clone(), bytes.to_vec()));
        Ok(AttachmentOutcome::Stored)
    }
}

#[test]
fn should_keep_entries_bytes_and_cooldown_across_a_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = FileQueueStore::open(directory.path()).unwrap();
    assert_eq!(store.root(), directory.path());
    assert_eq!(enqueue(&mut store, submission()).unwrap(), vec![]);
    let mut refusing = RecordingTransport {
        create_result: Some(TransportError::RateLimited {
            retry_after_seconds: Some(120),
        }),
        ..RecordingTransport::default()
    };
    let outcome = flush(&mut store, &mut refusing, "2026-12-09T10:00:00Z").unwrap();
    assert_eq!(outcome.remaining, 1);

    let reopened = FileQueueStore::open(directory.path()).unwrap();
    let entries = reopened.entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id(), REPORT_ID);
    assert_eq!(entries[0].attempts, 1);
    assert_eq!(entries[0].state, UploadState::Pending);
    assert_eq!(reopened.attachment(REPORT_ID, "att_2").unwrap(), b"logs");
    assert_eq!(
        reopened.halted_until().unwrap().as_deref(),
        Some("2026-12-09T10:02:00Z")
    );
}

#[test]
fn should_upload_from_disk_and_leave_nothing_behind() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = FileQueueStore::open(directory.path()).unwrap();
    enqueue(&mut store, submission()).unwrap();
    let mut transport = RecordingTransport::default();
    let outcome = flush(&mut store, &mut transport, "2026-12-09T10:00:00Z").unwrap();
    assert_eq!(outcome.sent, vec![REPORT_ID.to_owned()]);
    assert_eq!(
        transport.uploads,
        vec![
            ("att_1".to_owned(), b"png".to_vec()),
            ("att_2".to_owned(), b"logs".to_vec())
        ]
    );
    assert_eq!(store.entries().unwrap(), vec![]);
    assert_eq!(
        fs::read_dir(directory.path().join("blobs"))
            .unwrap()
            .count(),
        0
    );
    assert_eq!(store.halted_until().unwrap(), None);
}

#[test]
fn should_sweep_what_a_crash_between_writes_left() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = FileQueueStore::open(directory.path()).unwrap();
    enqueue(&mut store, submission()).unwrap();
    // A second report crashed after its attachment was written but before its entry was.
    let orphan = directory.path().join("blobs/01JF3K8Z9Q4V7M2N5P6R8T0W2B");
    fs::create_dir_all(&orphan).unwrap();
    fs::write(orphan.join("att_1"), b"half").unwrap();
    // Writes interrupted before their rename.
    fs::write(
        directory
            .path()
            .join("entries/01JF3K8Z9Q4V7M2N5P6R8T0W2B.json.tmp"),
        b"{",
    )
    .unwrap();
    fs::write(
        directory
            .path()
            .join(format!("blobs/{REPORT_ID}/att_1.tmp")),
        b"p",
    )
    .unwrap();
    fs::write(directory.path().join("halted_until.tmp"), b"2026").unwrap();
    // A file that is not an entry is ignored.
    fs::write(directory.path().join("entries/README"), b"not an entry").unwrap();

    let reopened = FileQueueStore::open(directory.path()).unwrap();
    assert!(!orphan.exists());
    assert!(
        !directory
            .path()
            .join("entries/01JF3K8Z9Q4V7M2N5P6R8T0W2B.json.tmp")
            .exists()
    );
    assert!(
        !directory
            .path()
            .join(format!("blobs/{REPORT_ID}/att_1.tmp"))
            .exists()
    );
    assert!(!directory.path().join("halted_until.tmp").exists());
    let entries = reopened.entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(reopened.attachment(REPORT_ID, "att_1").unwrap(), b"png");
}

#[test]
fn should_replace_an_entry_without_touching_its_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = FileQueueStore::open(directory.path()).unwrap();
    enqueue(&mut store, submission()).unwrap();
    let mut entry = store.entries().unwrap().remove(0);
    entry.last_error = Some("server unavailable".to_owned());
    store.put(&entry, &[]).unwrap();
    assert_eq!(
        store.entries().unwrap()[0].last_error.as_deref(),
        Some("server unavailable")
    );
    assert_eq!(store.attachment(REPORT_ID, "att_1").unwrap(), b"png");
}

#[test]
fn should_clear_the_cooldown_and_tolerate_removing_what_is_absent() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = FileQueueStore::open(directory.path()).unwrap();
    store.set_halted_until(None).unwrap();
    store
        .set_halted_until(Some("2026-12-09T10:02:00Z"))
        .unwrap();
    store.set_halted_until(None).unwrap();
    assert_eq!(store.halted_until().unwrap(), None);
    store.remove(REPORT_ID).unwrap();
}

#[test]
fn should_refuse_ids_that_could_leave_the_queue_directory() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = FileQueueStore::open(directory.path()).unwrap();
    for bad in ["../escape", "a/b", "", &"x".repeat(65)] {
        let error = store.attachment(REPORT_ID, bad).unwrap_err();
        assert!(
            error.0.contains("is not a usable report or attachment id"),
            "{error}"
        );
        assert!(store.remove(bad).is_err());
    }
    let mut entry_with_bad_attachment = submission();
    entry_with_bad_attachment.attachments[0].reference.id = "../../x".to_owned();
    let error = enqueue(&mut store, entry_with_bad_attachment).unwrap_err();
    assert!(error.to_string().contains("not a usable"), "{error}");
}

#[test]
fn should_name_the_file_when_an_entry_is_unreadable() {
    let directory = tempfile::tempdir().unwrap();
    let store = FileQueueStore::open(directory.path()).unwrap();
    fs::write(directory.path().join("entries/broken.json"), b"{not json").unwrap();
    let error = store.entries().unwrap_err();
    assert!(
        error.0.contains("broken.json is not a queue entry"),
        "{error}"
    );
    assert!(error.0.contains("delete the file"), "{error}");
    let missing = store.attachment(REPORT_ID, "att_9").unwrap_err();
    assert!(missing.0.contains("att_9"), "{missing}");
}

#[test]
fn should_fail_to_open_where_a_file_blocks_the_directory() {
    let directory = tempfile::tempdir().unwrap();
    let blocker = directory.path().join("queue");
    fs::write(&blocker, b"a file, not a directory").unwrap();
    let error = FileQueueStore::open(&blocker).unwrap_err();
    assert!(error.0.contains("queue"), "{error}");
}
