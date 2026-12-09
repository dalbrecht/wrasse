// SPDX-License-Identifier: MIT OR Apache-2.0
//! wasm-bindgen facade over `wrasse-core` for the `@wrasse/web` package.
//!
//! The facade is the only code a shell calls, so it never panics: every error crosses the
//! boundary as a typed value. `wasm.rs` denies the methods `clippy.toml` disallows.
#![deny(missing_docs)]

mod wasm;
