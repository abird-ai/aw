//! Optional ceilings on original chat invocation starts, not estimates of money spent.
use crate::{Error, Result};
use chrono::{DateTime, Datelike, Months, Utc};
use serde::{Deserialize, Serialize};

/// The execution owner resolves these identities, never a viewer or a prompt.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChatScope {
    Store,
    Organization,
    Workspace,
    Project,
    User,
    UserWorkspace,
    Session,
    Agent,
    /// One admitted pipeline run, including scheduled occurrences.
    Task,
    /// One Agent step in a pipeline run.
    Step,
    Turn,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Period {
    #[default]
    Total,
    Daily,
    Monthly,
    Interval {
        seconds: u32,
        /// UTC offset from the Unix epoch, modulo the interval.
        #[serde(default)]
        anchor_seconds: u32,
    },
}

impl Period {
    /// Inclusive start and exclusive end in Unix microseconds. UTC calendar
    /// periods; derive directly, including after many missed renewals.
    pub fn window(self, at: i64) -> Result<(i64, Option<i64>)> {
        if at < 0 {
            return Err(Error::Limit("invalid chat budget clock"));
        }
        let (seconds, anchor) = match self {
            Self::Total => return Ok((0, None)),
            Self::Monthly => {
                let first = DateTime::<Utc>::from_timestamp_micros(at)
                    .and_then(|t| t.date_naive().with_day(1))
                    .and_then(|date| date.and_hms_opt(0, 0, 0))
                    .ok_or(Error::Limit("chat budget date out of range"))?
                    .and_utc();
                let next = first
                    .checked_add_months(Months::new(1))
                    .ok_or(Error::Limit("chat budget renewal out of range"))?;
                return Ok((first.timestamp_micros(), Some(next.timestamp_micros())));
            }
            Self::Daily => (86400, 0),
            Self::Interval {
                seconds,
                anchor_seconds,
            } if anchor_seconds < seconds => (seconds, anchor_seconds),
            Self::Interval { .. } => {
                return Err(Error::Config(
                    "invalid chat budget interval or anchor".into(),
                ))
            }
        };
        let interval = i64::from(seconds) * 1_000_000;
        let start = at - (at - i64::from(anchor) * 1_000_000).rem_euclid(interval);
        Ok((start, start.checked_add(interval)))
    }
}

/// An omitted ID means a separate allowance for each member of the scope.
/// Every matching ceiling binds. More specific defaults replace only other
/// defaults for the same scope and period, never a shared cap.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ChatBudget {
    pub scope: ChatScope,
    pub id: Option<String>,
    /// Restrict a per-user, Session, Agent, task, step or Turn rule to one Workspace.
    pub workspace: Option<String>,
    pub attempts: u32,
    /// Replaceable preference rather than a binding ceiling.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
    #[serde(default)]
    pub period: Period,
}

impl ChatBudget {
    /// Compare only trusted selectors for the same budget member. Equal
    /// specificity intersects rather than making configuration order matter.
    pub fn applies(
        &self,
        rules: &[Self],
        workspace: &str,
        matches_id: impl Fn(&str) -> bool,
    ) -> bool {
        let matches = |rule: &Self| {
            rule.id.as_deref().is_none_or(&matches_id)
                && rule.workspace.as_deref().is_none_or(|s| s == workspace)
        };
        let specificity = |rule: &Self| (rule.id.is_some(), rule.workspace.is_some());
        matches(self)
            && !(self.default
                && rules.iter().any(|other| {
                    other.default
                        && other.scope == self.scope
                        && other.period == self.period
                        && specificity(other) > specificity(self)
                        && matches(other)
                }))
    }

    pub fn validate_all(rules: &[Self]) -> Result<()> {
        if rules.len() > 64 {
            return Err(Error::Limit("at most 64 chat budgets"));
        }
        for rule in rules {
            rule.period.window(0)?;
            if (rule.default && rule.scope == ChatScope::Store)
                || (rule.id.is_some() && matches!(rule.scope, ChatScope::Store | ChatScope::Turn))
                || (rule.workspace.is_some()
                    && !matches!(
                        rule.scope,
                        ChatScope::UserWorkspace
                            | ChatScope::Session
                            | ChatScope::Agent
                            | ChatScope::Task
                            | ChatScope::Step
                            | ChatScope::Turn
                    ))
                || rule.id.iter().chain(&rule.workspace).any(|id| {
                    id.is_empty()
                        || id.len() > 4096
                        || id.trim() != id
                        || id.chars().any(char::is_control)
                })
                || (rule.scope == ChatScope::Project
                    && rule
                        .id
                        .as_deref()
                        .is_some_and(|p| !std::path::Path::new(p).is_absolute()))
            {
                return Err(Error::Config("invalid chat budget scope or ID".into()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renewals_use_the_current_window_not_the_number_of_wakes() {
        let day = 86_400_000_000;
        assert_eq!(Period::Daily.window(day - 1).unwrap(), (0, Some(day)));
        assert_eq!(
            Period::Daily.window(3 * day).unwrap(),
            (3 * day, Some(4 * day))
        );
        assert_eq!(Period::Total.window(day).unwrap(), (0, None));
        let interval = Period::Interval {
            seconds: 3600,
            anchor_seconds: 900,
        };
        assert_eq!(
            interval.window(0).unwrap(),
            (-2_700_000_000, Some(900_000_000))
        );
        let february = 1_706_745_600_000_000;
        let march = february + 29 * day;
        assert_eq!(
            Period::Monthly.window(march - 1).unwrap(),
            (february, Some(march))
        );
        assert_eq!(
            Period::Monthly.window(march).unwrap(),
            (march, Some(march + 31 * day))
        );
    }
}
