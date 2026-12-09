// SPDX-License-Identifier: MIT OR Apache-2.0
//! `UniFFI` facade over `wrasse-core` for the Swift and Kotlin shells.
//!
//! The facade is the only code a shell calls, so it never panics: every error crosses the
//! boundary as a typed value. `ffi.rs` denies the methods `clippy.toml` disallows.
#![deny(missing_docs)]

mod ffi;
