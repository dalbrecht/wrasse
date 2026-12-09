// SPDX-License-Identifier: MIT OR Apache-2.0
//! The report status machine (spec: Server, Status).
//!
//! `uploading` → `new` → `triaged` → `filed`, `noted` or `dismissed`. The last three are
//! **reduced**: the report is pruned to a tombstone and never changes again. A report can be
//! noted or dismissed straight from `new`, without a triage step; `filed` needs a triaged
//! report, because filing follows grouping into a colony.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ServerError;

/// Where a report is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    /// Created; some attachments have not arrived yet.
    Uploading,
    /// Every attachment has arrived; waiting for triage.
    New,
    /// Seen and grouped, not yet reduced.
    Triaged,
    /// Written to an issue tracker (reduced).
    Filed,
    /// Written into a planning note (reduced).
    Noted,
    /// Dropped (reduced).
    Dismissed,
}

impl ReportStatus {
    /// Every status, in the order a report moves through them.
    pub const ALL: [Self; 6] = [
        Self::Uploading,
        Self::New,
        Self::Triaged,
        Self::Filed,
        Self::Noted,
        Self::Dismissed,
    ];

    /// The wire and storage name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uploading => "uploading",
            Self::New => "new",
            Self::Triaged => "triaged",
            Self::Filed => "filed",
            Self::Noted => "noted",
            Self::Dismissed => "dismissed",
        }
    }

    /// Whether the report has been reduced to a tombstone.
    #[must_use]
    pub fn is_reduced(self) -> bool {
        matches!(self, Self::Filed | Self::Noted | Self::Dismissed)
    }

    /// Whether an admin may move a report from this status to `next`. `uploading` → `new`
    /// is not an admin move: only the last attachment's upload makes it.
    #[must_use]
    pub fn admin_can_move_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::New, Self::Triaged | Self::Noted | Self::Dismissed)
                | (Self::Triaged, Self::Filed | Self::Noted | Self::Dismissed)
        )
    }

    /// Checks an admin move.
    ///
    /// # Errors
    /// [`ServerError::InvalidTransition`] when the move is not allowed.
    pub fn check_admin_move(self, next: Self) -> Result<(), ServerError> {
        if self.admin_can_move_to(next) {
            Ok(())
        } else {
            Err(ServerError::InvalidTransition {
                from: self,
                to: next,
            })
        }
    }
}

impl fmt::Display for ReportStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for ReportStatus {
    type Err = ServerError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
            .ok_or_else(|| ServerError::InvalidField {
                field: "status".to_owned(),
                reason: format!(
                    "is {value:?}, not one of uploading, new, triaged, filed, noted, dismissed"
                ),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_round_trip_every_status_through_its_name() {
        for status in ReportStatus::ALL {
            assert_eq!(status.as_str().parse::<ReportStatus>().unwrap(), status);
            assert_eq!(status.to_string(), status.as_str());
            assert_eq!(
                serde_json::to_string(&status).unwrap(),
                format!("\"{status}\"")
            );
        }
    }

    #[test]
    fn should_reject_an_unknown_status_name() {
        let error = "archived".parse::<ReportStatus>().unwrap_err();
        assert_eq!(error.code(), "invalid_field");
        assert!(error.to_string().contains("\"archived\""));
    }

    #[test]
    fn should_count_only_filed_noted_and_dismissed_as_reduced() {
        let reduced: Vec<_> = ReportStatus::ALL
            .into_iter()
            .filter(|status| status.is_reduced())
            .collect();
        assert_eq!(
            reduced,
            [
                ReportStatus::Filed,
                ReportStatus::Noted,
                ReportStatus::Dismissed
            ]
        );
    }

    #[test]
    fn should_allow_only_the_spec_moves_to_an_admin() {
        use ReportStatus::{Dismissed, Filed, New, Noted, Triaged};
        let allowed = [
            (New, Triaged),
            (New, Noted),
            (New, Dismissed),
            (Triaged, Filed),
            (Triaged, Noted),
            (Triaged, Dismissed),
        ];
        for from in ReportStatus::ALL {
            for to in ReportStatus::ALL {
                let expected = allowed.contains(&(from, to));
                assert_eq!(from.admin_can_move_to(to), expected, "{from} -> {to}");
                assert_eq!(
                    from.check_admin_move(to).is_ok(),
                    expected,
                    "{from} -> {to}"
                );
            }
        }
    }

    #[test]
    fn should_name_both_ends_of_a_refused_move() {
        let error = ReportStatus::Filed
            .check_admin_move(ReportStatus::New)
            .unwrap_err();
        assert_eq!(error.status(), 409);
        assert!(error.to_string().contains("filed"));
        assert!(error.to_string().contains("new"));
    }
}
