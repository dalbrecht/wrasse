// SPDX-License-Identifier: MIT OR Apache-2.0
//! The exported boundary. A panic here would abort the host app, so `unwrap`, `expect`,
//! `panic!` and indexing are compile errors in this module (`clippy.toml`).
#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]
