// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which handler a request goes to (spec: Server). Pure, so it is tested natively.

/// Who may call a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// Anyone (`/health`).
    Anyone,
    /// A device, with its tester token.
    Tester,
    /// A triage tool, with the admin credential.
    Admin,
}

/// A route the Worker serves, with the ids from its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route<'a> {
    /// `GET /health`.
    Health,
    /// `POST /v1/reports`.
    CreateReport,
    /// `PUT /v1/reports/{id}/attachments/{att_id}`.
    PutAttachment {
        /// The report.
        report_id: &'a str,
        /// The attachment within it.
        attachment_id: &'a str,
    },
    /// `GET /v1/reports`.
    ListReports,
    /// `GET /v1/reports/{id}`.
    GetReport {
        /// The report.
        report_id: &'a str,
    },
    /// `PATCH /v1/reports/{id}`.
    PatchReport {
        /// The report.
        report_id: &'a str,
    },
    /// `GET /v1/reports/{id}/attachments/{att_id}`.
    GetAttachment {
        /// The report.
        report_id: &'a str,
        /// The attachment within it.
        attachment_id: &'a str,
    },
    /// `GET /v1/colonies`.
    ListColonies,
    /// `POST /v1/colonies`.
    CreateColony,
    /// `POST /v1/testers`.
    EnrolTester,
    /// `DELETE /v1/testers/{id}`.
    RevokeTester {
        /// The tester.
        tester_id: &'a str,
    },
}

impl Route<'_> {
    /// Who may call it.
    #[must_use]
    pub fn caller(&self) -> Caller {
        match self {
            Self::Health => Caller::Anyone,
            Self::CreateReport | Self::PutAttachment { .. } => Caller::Tester,
            _ => Caller::Admin,
        }
    }

    /// The method and path template, for logs. The ids in a path come from the client and may
    /// be anything (an email, a pasted token), so a log names the route, never the path.
    #[must_use]
    pub fn operation(&self) -> &'static str {
        match self {
            Self::Health => "GET /health",
            Self::CreateReport => "POST /v1/reports",
            Self::PutAttachment { .. } => "PUT /v1/reports/{id}/attachments/{att_id}",
            Self::ListReports => "GET /v1/reports",
            Self::GetReport { .. } => "GET /v1/reports/{id}",
            Self::PatchReport { .. } => "PATCH /v1/reports/{id}",
            Self::GetAttachment { .. } => "GET /v1/reports/{id}/attachments/{att_id}",
            Self::ListColonies => "GET /v1/colonies",
            Self::CreateColony => "POST /v1/colonies",
            Self::EnrolTester => "POST /v1/testers",
            Self::RevokeTester { .. } => "DELETE /v1/testers/{id}",
        }
    }
}

/// Why no route matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Miss {
    /// No route has this path.
    NotFound,
    /// The path exists, but not with this method; `allow` lists the methods it takes.
    MethodNotAllowed {
        /// For the `Allow` header.
        allow: &'static str,
    },
}

impl Miss {
    /// The HTTP status.
    #[must_use]
    pub fn status(&self) -> u16 {
        match self {
            Self::NotFound => 404,
            Self::MethodNotAllowed { .. } => 405,
        }
    }

    /// The spec's JSON error body.
    #[must_use]
    pub fn to_body(&self) -> serde_json::Value {
        let (code, message) = match self {
            Self::NotFound => (
                "not_found",
                "no route has this path; check the URL against the API in the spec".to_owned(),
            ),
            Self::MethodNotAllowed { allow } => (
                "method_not_allowed",
                format!("this path takes {allow}; send one of those methods"),
            ),
        };
        serde_json::json!({ "error": { "code": code, "message": message } })
    }
}

/// The route for `method` (upper case) and `path` (without the query string).
///
/// # Errors
/// [`Miss`] when no route matches.
pub fn route<'a>(method: &str, path: &'a str) -> Result<Route<'a>, Miss> {
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let (allow, found) = match segments.as_slice() {
        ["health"] => ("GET", (method == "GET").then_some(Route::Health)),
        ["v1", "reports"] => (
            "GET, POST",
            match method {
                "GET" => Some(Route::ListReports),
                "POST" => Some(Route::CreateReport),
                _ => None,
            },
        ),
        ["v1", "reports", report_id] if !report_id.is_empty() => (
            "GET, PATCH",
            match method {
                "GET" => Some(Route::GetReport { report_id }),
                "PATCH" => Some(Route::PatchReport { report_id }),
                _ => None,
            },
        ),
        ["v1", "reports", report_id, "attachments", attachment_id]
            if !report_id.is_empty() && !attachment_id.is_empty() =>
        {
            let (report_id, attachment_id) = (*report_id, *attachment_id);
            (
                "GET, PUT",
                match method {
                    "GET" => Some(Route::GetAttachment {
                        report_id,
                        attachment_id,
                    }),
                    "PUT" => Some(Route::PutAttachment {
                        report_id,
                        attachment_id,
                    }),
                    _ => None,
                },
            )
        }
        ["v1", "colonies"] => (
            "GET, POST",
            match method {
                "GET" => Some(Route::ListColonies),
                "POST" => Some(Route::CreateColony),
                _ => None,
            },
        ),
        ["v1", "testers"] => ("POST", (method == "POST").then_some(Route::EnrolTester)),
        ["v1", "testers", tester_id] if !tester_id.is_empty() => (
            "DELETE",
            (method == "DELETE").then_some(Route::RevokeTester { tester_id }),
        ),
        _ => return Err(Miss::NotFound),
    };
    found.ok_or(Miss::MethodNotAllowed { allow })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_name_each_route_by_its_template_without_the_ids_in_the_path() {
        let paths = [
            ("GET", "/health"),
            ("POST", "/v1/reports"),
            (
                "PUT",
                "/v1/reports/ada@example.com/attachments/secret-token",
            ),
            ("GET", "/v1/reports"),
            ("GET", "/v1/reports/ada@example.com"),
            ("PATCH", "/v1/reports/ada@example.com"),
            (
                "GET",
                "/v1/reports/ada@example.com/attachments/secret-token",
            ),
            ("GET", "/v1/colonies"),
            ("POST", "/v1/colonies"),
            ("POST", "/v1/testers"),
            ("DELETE", "/v1/testers/ada@example.com"),
        ];
        for (method, path) in paths {
            let operation = route(method, path).unwrap().operation();
            assert!(operation.starts_with(&format!("{method} ")), "{operation}");
            assert!(
                !operation.contains("ada@") && !operation.contains("secret"),
                "{operation}"
            );
            let template_segments = operation.split('/').count();
            assert_eq!(
                template_segments,
                path.split('/').count(),
                "{operation} for {path}"
            );
        }
    }

    #[test]
    fn should_route_every_api_path_with_its_ids() {
        let cases = [
            ("GET", "/health", Route::Health),
            ("POST", "/v1/reports", Route::CreateReport),
            ("GET", "/v1/reports", Route::ListReports),
            (
                "GET",
                "/v1/reports/r1",
                Route::GetReport { report_id: "r1" },
            ),
            (
                "PATCH",
                "/v1/reports/r1",
                Route::PatchReport { report_id: "r1" },
            ),
            (
                "PUT",
                "/v1/reports/r1/attachments/a1",
                Route::PutAttachment {
                    report_id: "r1",
                    attachment_id: "a1",
                },
            ),
            (
                "GET",
                "/v1/reports/r1/attachments/a1",
                Route::GetAttachment {
                    report_id: "r1",
                    attachment_id: "a1",
                },
            ),
            ("GET", "/v1/colonies", Route::ListColonies),
            ("POST", "/v1/colonies", Route::CreateColony),
            ("POST", "/v1/testers", Route::EnrolTester),
            (
                "DELETE",
                "/v1/testers/t1",
                Route::RevokeTester { tester_id: "t1" },
            ),
        ];
        for (method, path, expected) in cases {
            assert_eq!(route(method, path), Ok(expected), "{method} {path}");
        }
    }

    #[test]
    fn should_name_who_may_call_each_route() {
        assert_eq!(Route::Health.caller(), Caller::Anyone);
        assert_eq!(Route::CreateReport.caller(), Caller::Tester);
        let upload = Route::PutAttachment {
            report_id: "r1",
            attachment_id: "a1",
        };
        assert_eq!(upload.caller(), Caller::Tester);
        assert_eq!(Route::ListReports.caller(), Caller::Admin);
        assert_eq!(
            Route::RevokeTester { tester_id: "t1" }.caller(),
            Caller::Admin
        );
    }

    #[test]
    fn should_say_which_methods_a_known_path_takes() {
        let cases = [
            ("POST", "/health", "GET"),
            ("DELETE", "/v1/reports", "GET, POST"),
            ("PUT", "/v1/reports/r1", "GET, PATCH"),
            ("DELETE", "/v1/reports/r1/attachments/a1", "GET, PUT"),
            ("PATCH", "/v1/colonies", "GET, POST"),
            ("GET", "/v1/testers", "POST"),
            ("GET", "/v1/testers/t1", "DELETE"),
        ];
        for (method, path, allow) in cases {
            let miss = route(method, path).unwrap_err();
            assert_eq!(miss, Miss::MethodNotAllowed { allow }, "{method} {path}");
            assert_eq!(miss.status(), 405);
            let body = miss.to_body();
            assert_eq!(body["error"]["code"], "method_not_allowed");
            assert!(body["error"]["message"].as_str().unwrap().contains(allow));
        }
    }

    #[test]
    fn should_not_find_unknown_paths_or_empty_ids() {
        for path in [
            "/",
            "/v2/reports",
            "/v1/reports/",
            "/v1/reports//attachments/a1",
            "/v1/reports/r1/attachments/",
            "/v1/reports/r1/notes",
            "/v1/testers/",
            "/mcp",
        ] {
            let miss = route("GET", path).unwrap_err();
            assert_eq!(miss, Miss::NotFound, "{path}");
            assert_eq!(miss.status(), 404);
            assert_eq!(miss.to_body()["error"]["code"], "not_found");
        }
    }
}
