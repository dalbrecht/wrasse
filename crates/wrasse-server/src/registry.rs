// SPDX-License-Identifier: MIT OR Apache-2.0
//! The admin routes for colonies and testers (spec: Server): `GET` and `POST /v1/colonies`,
//! `POST /v1/testers` and `DELETE /v1/testers/{id}`.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::Server;
use crate::auth::hash_token;
use crate::error::ServerError;
use crate::model::{ColonyRecord, TesterRecord};
use crate::ports::{BlobStore, Clock, IdSource, MetaStore};

/// Longest colony title, in characters.
pub const COLONY_TITLE_CHARS: usize = 200;
/// Longest tester name, in characters.
pub const TESTER_NAME_CHARS: usize = 100;

fn invalid(field: &str, reason: String) -> ServerError {
    ServerError::InvalidField {
        field: field.to_owned(),
        reason,
    }
}

fn parse_body<T: for<'de> Deserialize<'de>>(body: &[u8], shape: &str) -> Result<T, ServerError> {
    serde_json::from_slice(body).map_err(|error| {
        invalid(
            "body",
            format!("is not {shape} ({error}); send exactly those fields"),
        )
    })
}

fn check_text(field: &str, value: &str, limit: usize) -> Result<(), ServerError> {
    let length = value.trim().chars().count();
    if length == 0 || length > limit {
        return Err(invalid(
            field,
            format!("must be 1 to {limit} characters, not {length}"),
        ));
    }
    Ok(())
}

fn check_app(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    app_id: &str,
) -> Result<(), ServerError> {
    if server.config.app(app_id).is_none() {
        return Err(invalid(
            "app_id",
            format!("is {app_id:?}, which this server does not accept; add it to [[apps]] first"),
        ));
    }
    Ok(())
}

/// A colony as JSON.
#[must_use]
pub fn colony_json(colony: &ColonyRecord) -> Value {
    json!({
        "id": colony.id,
        "app_id": colony.app_id,
        "title": colony.title,
        "issue_url": colony.issue_url,
        "created_at": colony.created_at.to_string(),
        "updated_at": colony.updated_at.to_string(),
    })
}

/// `GET /v1/colonies`: every colony, of one app when `app` is given, oldest first.
///
/// # Errors
/// [`ServerError::Store`] when the store fails.
pub async fn list_colonies(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    app: Option<&str>,
) -> Result<Vec<ColonyRecord>, ServerError> {
    Ok(server.meta.list_colonies(app).await?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewColony {
    app_id: String,
    title: String,
}

/// `POST /v1/colonies`: a colony for one app, from `{ "app_id", "title" }`.
///
/// # Errors
/// [`ServerError::InvalidField`] for a malformed body, an app the server does not accept or a
/// blank or long title; [`ServerError::Store`] when the store fails.
pub async fn create_colony(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    ids: &impl IdSource,
    body: &[u8],
) -> Result<ColonyRecord, ServerError> {
    let request: NewColony = parse_body(body, "a colony with app_id and title")?;
    check_app(server, &request.app_id)?;
    check_text("title", &request.title, COLONY_TITLE_CHARS)?;
    let now = server.clock.now();
    let colony = ColonyRecord {
        id: ids.new_id("col_"),
        app_id: request.app_id,
        title: request.title.trim().to_owned(),
        issue_url: None,
        created_at: now,
        updated_at: now,
    };
    server.meta.insert_colony(&colony).await?;
    Ok(colony)
}

/// A newly enrolled tester and its token. The token is in this answer only; the server keeps
/// its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnrolledTester {
    /// The stored row.
    pub tester: TesterRecord,
    /// The token to put in the tester's build.
    pub token: String,
}

impl EnrolledTester {
    /// The JSON body, with the token. Hosts must not log it.
    #[must_use]
    pub fn to_body(&self) -> Value {
        let mut body = tester_json(&self.tester);
        if let Some(object) = body.as_object_mut() {
            object.insert("token".to_owned(), Value::String(self.token.clone()));
        }
        body
    }
}

/// A tester as JSON, without its token hash.
#[must_use]
pub fn tester_json(tester: &TesterRecord) -> Value {
    json!({
        "id": tester.id,
        "app_id": tester.app_id,
        "name": tester.name,
        "created_at": tester.created_at.to_string(),
        "revoked_at": tester.revoked_at.map(|at| at.to_string()),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewTester {
    app_id: String,
    name: String,
}

/// `POST /v1/testers`: enrols a tester for one app, from `{ "app_id", "name" }`, and returns
/// its token once.
///
/// # Errors
/// [`ServerError::InvalidField`] for a malformed body, an app the server does not accept or a
/// blank or long name; [`ServerError::Store`] when the store fails.
pub async fn enrol_tester(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    ids: &impl IdSource,
    body: &[u8],
) -> Result<EnrolledTester, ServerError> {
    let request: NewTester = parse_body(body, "a tester with app_id and name")?;
    check_app(server, &request.app_id)?;
    check_text("name", &request.name, TESTER_NAME_CHARS)?;
    let token = ids.new_token();
    let tester = TesterRecord {
        id: ids.new_id("tst_"),
        app_id: request.app_id,
        name: request.name.trim().to_owned(),
        token_hash: hash_token(&token),
        created_at: server.clock.now(),
        revoked_at: None,
    };
    server.meta.insert_tester(&tester).await?;
    Ok(EnrolledTester { tester, token })
}

/// `DELETE /v1/testers/{id}`: revokes a tester's token. The row stays, so the reports it sent
/// still name it; revoking again keeps the first revocation time.
///
/// # Errors
/// [`ServerError::NotFound`] when there is no such tester; [`ServerError::Store`] when the
/// store fails.
pub async fn revoke_tester(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    tester_id: &str,
) -> Result<TesterRecord, ServerError> {
    let Some(mut tester) = server.meta.tester(tester_id).await? else {
        return Err(ServerError::NotFound {
            what: "tester",
            id: tester_id.to_owned(),
        });
    };
    if tester.revoked_at.is_none() {
        tester.revoked_at = Some(server.clock.now());
        server.meta.replace_tester(&tester).await?;
    }
    Ok(tester)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::authenticate_tester;
    use crate::fixture::{Fixture, NOW, at};
    use crate::memory::{SequentialIds, block_on};

    fn colony(
        fixture: &Fixture,
        ids: &SequentialIds,
        body: &str,
    ) -> Result<ColonyRecord, ServerError> {
        block_on(create_colony(&fixture.server(), ids, body.as_bytes()))
    }

    fn enrol(
        fixture: &Fixture,
        ids: &SequentialIds,
        body: &str,
    ) -> Result<EnrolledTester, ServerError> {
        block_on(enrol_tester(&fixture.server(), ids, body.as_bytes()))
    }

    #[test]
    fn should_create_and_list_colonies() {
        let fixture = Fixture::new();
        let ids = SequentialIds::new();
        let made = colony(
            &fixture,
            &ids,
            r#"{"app_id":"awayteam","title":"  Card overlap  "}"#,
        )
        .unwrap();
        assert_eq!(made.id, "col_1");
        assert_eq!(made.title, "Card overlap");
        assert_eq!(colony_json(&made)["created_at"], NOW);
        assert_eq!(colony_json(&made)["issue_url"], Value::Null);
        let listed = block_on(list_colonies(&fixture.server(), Some("awayteam"))).unwrap();
        assert_eq!(listed, [made]);
        assert_eq!(
            block_on(list_colonies(&fixture.server(), Some("other"))).unwrap(),
            []
        );
    }

    #[test]
    fn should_refuse_a_bad_colony() {
        let fixture = Fixture::new();
        let ids = SequentialIds::new();
        let long = format!(r#"{{"app_id":"awayteam","title":"{}"}}"#, "x".repeat(201));
        let cases = [
            (r#"{"app_id":"awayteam"}"#.to_owned(), "body"),
            (
                r#"{"app_id":"awayteam","title":"t","x":1}"#.to_owned(),
                "body",
            ),
            (r#"{"app_id":"other","title":"t"}"#.to_owned(), "app_id"),
            (r#"{"app_id":"awayteam","title":"   "}"#.to_owned(), "title"),
            (long, "title"),
        ];
        for (body, field) in cases {
            let error = colony(&fixture, &ids, &body).unwrap_err();
            assert_eq!(
                (error.status(), error.field()),
                (400, Some(field)),
                "{body}"
            );
        }
    }

    #[test]
    fn should_enrol_a_tester_whose_token_then_authenticates() {
        let fixture = Fixture::new();
        let ids = SequentialIds::new();
        let enrolled = enrol(&fixture, &ids, r#"{"app_id":"awayteam","name":"Sam"}"#).unwrap();
        assert_eq!(enrolled.token, "token-1");
        assert_eq!(enrolled.tester.id, "tst_2");
        assert_eq!(enrolled.tester.token_hash, hash_token("token-1"));
        let body = enrolled.to_body();
        assert_eq!(body["token"], "token-1");
        assert!(body.get("token_hash").is_none());
        let found = block_on(authenticate_tester(&fixture.meta, Some("Bearer token-1"))).unwrap();
        assert_eq!(found.id, "tst_2");
    }

    #[test]
    fn should_refuse_a_bad_tester() {
        let fixture = Fixture::new();
        let ids = SequentialIds::new();
        let cases = [
            ("{}", "body"),
            (r#"{"app_id":"other","name":"Sam"}"#, "app_id"),
            (r#"{"app_id":"awayteam","name":""}"#, "name"),
        ];
        for (body, field) in cases {
            let error = enrol(&fixture, &ids, body).unwrap_err();
            assert_eq!(error.field(), Some(field), "{body}");
        }
    }

    #[test]
    fn should_revoke_a_tester_once_and_refuse_its_token_after() {
        let fixture = Fixture::new();
        let ids = SequentialIds::new();
        let enrolled = enrol(&fixture, &ids, r#"{"app_id":"awayteam","name":"Sam"}"#).unwrap();
        fixture.clock.set(at("2026-12-09T12:00:00Z"));
        let revoked = block_on(revoke_tester(&fixture.server(), &enrolled.tester.id)).unwrap();
        assert_eq!(revoked.revoked_at, Some(at("2026-12-09T12:00:00Z")));
        assert_eq!(tester_json(&revoked)["revoked_at"], "2026-12-09T12:00:00Z");
        fixture.clock.set(at("2026-12-09T13:00:00Z"));
        let again = block_on(revoke_tester(&fixture.server(), &enrolled.tester.id)).unwrap();
        assert_eq!(again.revoked_at, Some(at("2026-12-09T12:00:00Z")));
        let error =
            block_on(authenticate_tester(&fixture.meta, Some("Bearer token-1"))).unwrap_err();
        assert_eq!(error.status(), 401);
    }

    #[test]
    fn should_say_not_found_for_an_unknown_tester() {
        let fixture = Fixture::new();
        let error = block_on(revoke_tester(&fixture.server(), "tst_missing")).unwrap_err();
        assert_eq!(error.status(), 404);
    }

    #[test]
    fn should_report_store_failures() {
        let fixture = Fixture::new();
        let ids = SequentialIds::new();
        fixture.meta.set_failing(true);
        assert_eq!(
            colony(&fixture, &ids, r#"{"app_id":"awayteam","title":"t"}"#)
                .unwrap_err()
                .status(),
            503
        );
        assert_eq!(
            enrol(&fixture, &ids, r#"{"app_id":"awayteam","name":"n"}"#)
                .unwrap_err()
                .status(),
            503
        );
        assert_eq!(
            block_on(list_colonies(&fixture.server(), None))
                .unwrap_err()
                .status(),
            503
        );
        assert_eq!(
            block_on(revoke_tester(&fixture.server(), "tst_1"))
                .unwrap_err()
                .status(),
            503
        );
    }
}
