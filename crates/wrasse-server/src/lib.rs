// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure Wrasse server logic: report intake, attachments, colonies, testers, the
//! status machine and prune-on-reduce, written over metadata, blob, auth and clock ports so
//! that every host (the Cloudflare Worker first) shares one implementation (ADR 0002).
#![deny(missing_docs)]

pub mod admin;
pub mod auth;
pub mod config;
pub mod contract;
pub mod error;
pub mod expiry;
#[cfg(test)]
mod fixture;
pub mod intake;
pub mod memory;
pub mod model;
pub mod ports;
pub mod registry;
pub mod sql;
pub mod status;

use config::ServerConfig;

/// What every handler runs against: the host's ports and the loaded configuration. Hosts build
/// one per request from the bindings they hold.
#[derive(Debug)]
pub struct Server<'a, M, B, C> {
    /// Reports, attachments, colonies and testers.
    pub meta: &'a M,
    /// Attachment bytes.
    pub blobs: &'a B,
    /// The clock.
    pub clock: &'a C,
    /// Limits and apps.
    pub config: &'a ServerConfig,
}
