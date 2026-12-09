// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure Wrasse core: the report schema, validation, redaction, the log and breadcrumb
//! buffers, drafts and the upload queue policy.
//!
//! The core performs no I/O and reads no ambient state: the clock, id minting, locale and
//! time zone are parameters supplied by the platform shell (shared-core tenet T3). Its
//! surface is plain, serializable values (T4). See `docs/specs/2026-12-08-wrasse-design.md`.
#![deny(missing_docs)]

pub mod buffers;
pub mod config;
pub mod draft;
pub mod queue;
pub mod redaction;
pub mod report;
