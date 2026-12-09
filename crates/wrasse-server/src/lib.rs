// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure Wrasse server logic: report intake, attachments, colonies, testers, the
//! status machine and prune-on-reduce, written over metadata, blob, auth and clock ports so
//! that every host (the Cloudflare Worker first) shares one implementation (ADR 0002).
#![deny(missing_docs)]

pub mod error;
pub mod memory;
pub mod model;
pub mod ports;
pub mod status;
