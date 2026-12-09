// SPDX-License-Identifier: MIT OR Apache-2.0
//! wasm-bindgen facade over `wrasse-core` for the `@wrasse/web` package.
//!
//! [`facade`] holds the logic in plain Rust and is tested natively; `wasm.rs`, compiled only
//! for `wasm32`, maps it to JavaScript and never panics: every error crosses the boundary as a
//! typed `WrasseError`. `make wasm` builds the module into `packages/web/wasm`.
#![deny(missing_docs)]

pub mod facade;

#[cfg(target_arch = "wasm32")]
mod wasm;
