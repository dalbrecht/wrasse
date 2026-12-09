// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cloudflare Workers host for `wrasse-server`: request routing, D1 and R2
//! adapters, tester and admin auth, the expiry Cron Trigger and the MCP endpoint.
//!
//! The adapters are thin: `wrasse_server::sql` holds the SQL (ADR 0011) and the handlers hold
//! the logic. Only the wasm build links the Workers runtime, so the parts with logic of their
//! own (routing, configuration, ids, query parameters, value conversions) are tested natively,
//! and the adapters and entry points are tested over HTTP under `wrangler dev` (`make ci-js`).
#![deny(missing_docs)]

pub mod body;
pub mod config;
pub mod ids;
pub mod query;
pub mod route;
pub mod values;

#[cfg(target_arch = "wasm32")]
mod d1;
#[cfg(target_arch = "wasm32")]
mod entry;
#[cfg(target_arch = "wasm32")]
mod host;
#[cfg(target_arch = "wasm32")]
mod r2;
