// SPDX-License-Identifier: MIT OR Apache-2.0
//! Native implementations of the core's ports: a crash-safe, file-backed queue store
//! and an HTTP transport. Used by the FFI facade on Apple, Android and Windows.
//!
//! The core decides what to send and when; this crate only reads and writes files and makes
//! requests. The web package implements the same ports in TypeScript (`IndexedDB`, `fetch`).
#![deny(missing_docs)]

pub mod http;
pub mod store;

pub use http::HttpTransport;
pub use store::FileQueueStore;
