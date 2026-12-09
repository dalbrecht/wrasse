// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cloudflare Workers host for `wrasse-server`: request routing, D1 and R2
//! adapters, tester and admin auth, the expiry Cron Trigger and the MCP endpoint.
//!
//! The adapters are thin: `wrasse_server::sql` holds the SQL (ADR 0011) and the handlers hold
//! the logic. Only the wasm build links the Workers runtime, so `values`, the part with logic of
//! its own, is tested natively, and the adapters are held to the store contract under
//! `wrangler dev` (`make ci-js`).
#![deny(missing_docs)]

pub mod values;

#[cfg(target_arch = "wasm32")]
#[cfg_attr(
    not(feature = "contract"),
    expect(
        dead_code,
        reason = "only the contract route uses the adapters until the API routes land"
    )
)]
mod d1;
#[cfg(target_arch = "wasm32")]
mod entry;
#[cfg(target_arch = "wasm32")]
#[cfg_attr(
    not(feature = "contract"),
    expect(
        dead_code,
        reason = "only the contract route uses the adapters until the API routes land"
    )
)]
mod r2;
