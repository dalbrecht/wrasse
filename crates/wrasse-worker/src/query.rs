// SPDX-License-Identifier: MIT OR Apache-2.0
//! Query parameters, decoded by the runtime, mapped onto the handlers' parameter structs.

use wrasse_server::admin::ListParams;

/// The value of the first parameter named `name`.
#[must_use]
pub fn first<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// `GET /v1/reports` parameters. Unknown parameters are ignored, as HTTP clients add their own.
#[must_use]
pub fn list_params(pairs: &[(String, String)]) -> ListParams<'_> {
    ListParams {
        status: first(pairs, "status"),
        app: first(pairs, "app"),
        kind: first(pairs, "kind"),
        since: first(pairs, "since"),
        build: first(pairs, "build"),
        cursor: first(pairs, "cursor"),
        limit: first(pairs, "limit"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn should_map_each_list_parameter_and_take_the_first_of_a_repeat() {
        let given = pairs(&[
            ("status", "new"),
            ("status", "triaged"),
            ("app", "example"),
            ("kind", "bug"),
            ("since", "2026-12-09T00:00:00Z"),
            ("build", "7"),
            ("cursor", "c"),
            ("limit", "5"),
            ("utm_source", "x"),
        ]);
        let params = list_params(&given);
        assert_eq!(
            params,
            ListParams {
                status: Some("new"),
                app: Some("example"),
                kind: Some("bug"),
                since: Some("2026-12-09T00:00:00Z"),
                build: Some("7"),
                cursor: Some("c"),
                limit: Some("5"),
            }
        );
        assert_eq!(list_params(&[]), ListParams::default());
    }
}
