// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tester tokens (spec: Storage, Security): a device sends its token as a bearer token; the
//! server stores and looks up only the token's SHA-256.

use std::fmt::Write as _;

use sha2::{Digest, Sha256};

use crate::error::ServerError;
use crate::model::TesterRecord;
use crate::ports::MetaStore;

/// The lowercase hex SHA-256 of a token, as `testers.token_hash` stores it.
#[must_use]
pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        // Writing to a String cannot fail.
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// The token in an `Authorization: Bearer <token>` header value, if there is one.
#[must_use]
pub fn bearer_token(authorization: Option<&str>) -> Option<&str> {
    let value = authorization?.trim();
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

/// The tester a request's `Authorization` header names.
///
/// # Errors
/// [`ServerError::Unauthorized`] when there is no bearer token, no tester has it, or its
/// tester was revoked; [`ServerError::Store`] when the lookup fails.
pub async fn authenticate_tester(
    meta: &impl MetaStore,
    authorization: Option<&str>,
) -> Result<TesterRecord, ServerError> {
    let unauthorized = ServerError::Unauthorized {
        credential: "tester token",
    };
    let Some(token) = bearer_token(authorization) else {
        return Err(unauthorized);
    };
    match meta.tester_by_token_hash(&hash_token(token)).await? {
        Some(tester) if tester.revoked_at.is_none() => Ok(tester),
        _ => Err(unauthorized),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{MemoryMetaStore, block_on};

    #[test]
    fn should_hash_a_token_to_lowercase_hex_sha_256() {
        assert_eq!(
            hash_token("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn should_read_only_a_non_empty_bearer_token() {
        assert_eq!(bearer_token(Some("Bearer tok")), Some("tok"));
        assert_eq!(bearer_token(Some("  bearer   tok ")), Some("tok"));
        assert_eq!(bearer_token(Some("Basic tok")), None);
        assert_eq!(bearer_token(Some("Bearer  ")), None);
        assert_eq!(bearer_token(Some("Bearer")), None);
        assert_eq!(bearer_token(None), None);
    }

    fn store_with(revoked_at: Option<&str>) -> MemoryMetaStore {
        let store = MemoryMetaStore::new();
        block_on(store.insert_tester(&TesterRecord {
            id: "tst_1".into(),
            app_id: "awayteam".into(),
            name: "Robin".into(),
            token_hash: hash_token("good"),
            created_at: "2026-12-09T09:00:00Z".parse().unwrap(),
            revoked_at: revoked_at.map(|text| text.parse().unwrap()),
        }))
        .unwrap();
        store
    }

    #[test]
    fn should_authenticate_an_enrolled_tester() {
        let store = store_with(None);
        let tester = block_on(authenticate_tester(&store, Some("Bearer good"))).unwrap();
        assert_eq!(tester.id, "tst_1");
    }

    #[test]
    fn should_refuse_a_missing_unknown_or_revoked_token() {
        let active = store_with(None);
        let revoked = store_with(Some("2026-12-09T10:00:00Z"));
        let cases = [
            (&active, None),
            (&active, Some("Bearer bad")),
            (&revoked, Some("Bearer good")),
        ];
        for (store, header) in cases {
            let error = block_on(authenticate_tester(store, header)).unwrap_err();
            assert_eq!(error.status(), 401, "{header:?}");
        }
    }

    #[test]
    fn should_report_a_failed_lookup_as_a_store_error() {
        let store = store_with(None);
        store.set_failing(true);
        let error = block_on(authenticate_tester(&store, Some("Bearer good"))).unwrap_err();
        assert_eq!(error.status(), 503);
    }
}
