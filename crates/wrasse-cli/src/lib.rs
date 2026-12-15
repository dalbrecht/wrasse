// SPDX-License-Identifier: MIT OR Apache-2.0
//! `wrasse`, the triage command line (spec: Triage): reads `wrasse-cli.toml`, talks to the
//! server's admin API, and files colonies through issue sinks.
//!
//! The binary is a thin wrapper over [`cli::run`], so every command runs in tests with a
//! scripted environment and HTTP client.
#![deny(missing_docs)]

pub mod admin;
pub mod cli;
pub mod config;
pub mod http;
pub mod pull;
