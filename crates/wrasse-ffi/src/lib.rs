// SPDX-License-Identifier: MIT OR Apache-2.0
//! `UniFFI` facade over `wrasse-core` for the Swift and Kotlin shells.
//!
//! The facade is the only code a shell calls, so it never panics: every error crosses the
//! boundary as a typed value. `ffi.rs` denies the methods `clippy.toml` disallows.
//!
//! One [`Wrasse`] object is one app's recorder plus its offline queue: the shell creates it at
//! launch from its config JSON, forwards screens and log lines, and drives reports through
//! [`Wrasse::begin_report`], [`Wrasse::attach`] and [`Wrasse::submit`]. Uploads happen in
//! [`Wrasse::flush_queue`], which blocks on the network and belongs on a background thread.
#![deny(missing_docs)]
// The `UniFFI` scaffolding the macros expand to is `unsafe` by nature (it is the C ABI); the
// facade's own code has none, and `ffi.rs` forbids it.
#![allow(unsafe_code)]

mod ffi;

pub use ffi::{
    AttachmentType, DroppedReport, FlushResult, LogLevel, PreparedAttachment, PreparedReport,
    ReportForm, Severity, SubmitResult, Wrasse, WrasseError,
};

uniffi::setup_scaffolding!();
