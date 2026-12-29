//! Optional ceilings on chat attempts, tokens or cost in millionths of a US dollar.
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

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChatLimit {
    Attempts(u32),
    Tokens(#[serde(with = "bounded_amount")] u64),
    UsdMicros(#[serde(with = "bounded_amount")] u64),
}

impl ChatLimit {
    pub fn amount(self) -> u64 {
        match self {
            Self::Attempts(n) => u64::from(n),
            Self::Tokens(n) | Self::UsdMicros(n) => n,
        }
    }

    pub fn same_unit(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

mod bounded_amount {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        u64::try_from(i64::deserialize(d)?).map_err(serde::de::Error::custom)
    }

    pub fn serialize<S: Serializer>(n: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(i64::try_from(*n).map_err(serde::ser::Error::custom)?)
    }
}

/// An omitted ID means a separate allowance for each member of the scope.
/// Every matching ceiling binds. More specific defaults replace only other
/// defaults for the same scope, period and unit, never a shared cap.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ChatBudget {
    pub scope: ChatScope,
    pub id: Option<String>,
    /// Restrict a per-user, Session, Agent, task, step or Turn rule to one Workspace.
    pub workspace: Option<String>,
    #[serde(flatten)]
    pub limit: ChatLimit,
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
                        && other.limit.same_unit(self.limit)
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
            if rule.limit.amount() > i64::MAX as u64 {
                return Err(Error::Config("chat budget exceeds i64::MAX".into()));
            }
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
                    && rule.id.as_deref().is_some_and(|p| {
                        let path = std::path::Path::new(p);
                        !path.is_absolute()
                            || path
                                .components()
                                .any(|c| c == std::path::Component::ParentDir)
                    }))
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
    fn budgets_require_one_flat_integer_limit() {
        for (key, limit) in [
            ("attempts", ChatLimit::Attempts(12)),
            ("tokens", ChatLimit::Tokens(i64::MAX as u64)),
            ("usd_micros", ChatLimit::UsdMicros(0)),
        ] {
            let rule: ChatBudget = serde_json::from_value(serde_json::json!({
                "scope": "session", (key): limit.amount()
            }))
            .unwrap();
            assert_eq!(rule.limit, limit);
            assert_eq!(serde_json::to_value(rule).unwrap()[key], limit.amount());
        }
        for fields in [
            "",
            r#", "attempts": 1, "tokens": 2"#,
            r#", "tokens": 1, "tokens": 2"#,
            r#", "tokens": 1, "unknown": 2"#,
            r#", "attempts": 4294967296"#,
            r#", "tokens": -1"#,
            r#", "usd_micros": 1.0"#,
            r#", "usd_micros": 9223372036854775808"#,
        ] {
            let json = format!(r#"{{"scope":"session"{fields}}}"#);
            assert!(serde_json::from_str::<ChatBudget>(&json).is_err(), "{json}");
        }
    }

    #[test]
    fn only_more_specific_defaults_of_the_same_unit_override() {
        let mut base = ChatBudget {
            scope: ChatScope::Session,
            id: None,
            workspace: None,
            limit: ChatLimit::Tokens(100),
            default: true,
            period: Period::Daily,
        };
        let mut exact = ChatBudget {
            id: Some("s".into()),
            limit: ChatLimit::UsdMicros(100),
            ..base.clone()
        };
        let applies = |rule: &ChatBudget, other: &ChatBudget| {
            rule.applies(std::slice::from_ref(other), "w", |id| id == "s")
        };
        assert!(applies(&base, &exact));
        exact.limit = ChatLimit::Tokens(200);
        assert!(!applies(&base, &exact));
        base.default = false;
        assert!(applies(&base, &exact));
    }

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
