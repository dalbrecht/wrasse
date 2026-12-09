// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ids and tester tokens from random bytes. The Worker draws the bytes from
//! `crypto.getRandomValues`; the formatting is pure, so it is tested natively.

use std::fmt::Write as _;

/// Random bytes in an id: 128 bits, as many as a UUID.
pub const ID_BYTES: usize = 16;
/// Random bytes in a tester token: 256 bits, as the `IdSource` port asks.
pub const TOKEN_BYTES: usize = 32;

/// Lowercase hex of `bytes`.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// An id: `prefix` then the hex of `random`.
#[must_use]
pub fn id(prefix: &str, random: &[u8; ID_BYTES]) -> String {
    format!("{prefix}{}", hex(random))
}

/// A tester token: `wrasse_` then the hex of `random`. The prefix lets secret scanners and
/// people recognise a leaked token.
#[must_use]
pub fn token(random: &[u8; TOKEN_BYTES]) -> String {
    format!("wrasse_{}", hex(random))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_format_ids_and_tokens_as_prefixed_lowercase_hex() {
        let mut bytes = [0_u8; ID_BYTES];
        bytes[0] = 0xab;
        bytes[15] = 0x01;
        assert_eq!(id("col_", &bytes), "col_ab000000000000000000000000000001");
        let token = token(&[0xff; TOKEN_BYTES]);
        assert_eq!(token.len(), "wrasse_".len() + 64);
        assert!(token.starts_with("wrasse_ffff"));
    }
}
