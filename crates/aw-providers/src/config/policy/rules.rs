//! Managed settings are optional. Authorize writers independently of value precedence.
use super::{ModelPolicy, ModelSettings, PolicySource, Profile};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelField {
    DefaultModel,
    Catalog,
    Capabilities,
    MaxTokens,
    Temperature,
    Reasoning,
    Options,
    Compaction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverrideScope {
    Workspace,
    Project,
    User,
    Session,
    Request,
}

impl OverrideScope {
    pub(super) const ALL: [Self; 5] = [
        Self::Workspace,
        Self::Project,
        Self::User,
        Self::Session,
        Self::Request,
    ];
}

impl PolicySource {
    fn writer(self) -> Option<OverrideScope> {
        match self {
            Self::Provider | Self::Organization => None,
            Self::Workspace => Some(OverrideScope::Workspace),
            Self::Project => Some(OverrideScope::Project),
            Self::User | Self::UserWorkspace | Self::UserProject => Some(OverrideScope::User),
            Self::Session => Some(OverrideScope::Session),
            Self::Request => Some(OverrideScope::Request),
        }
    }

    pub(super) fn personal(self) -> bool {
        self.writer() == Some(OverrideScope::User)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelConstraints {
    pub max_tokens: Option<u32>,
    pub temperature: Option<[f64; 2]>,
}

impl ModelConstraints {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn validate(self, defaults: &ModelSettings) -> Result<()> {
        if self.max_tokens == Some(0)
            || self
                .temperature
                .is_some_and(|[lo, hi]| !(0.0..=2.0).contains(&lo) || !(lo..=2.0).contains(&hi))
            || !self.accepts_tokens(defaults.max_tokens)
            || !self.accepts_temperature(defaults.temperature)
        {
            return Err(Error::Config(
                "invalid model constraints or default outside its bounds".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn accepts_tokens(self, value: Option<u32>) -> bool {
        !matches!((value, self.max_tokens), (Some(n), Some(max)) if n > max)
    }

    pub(super) fn accepts_temperature(self, value: Option<f64>) -> bool {
        !matches!((value, self.temperature), (Some(n), Some([lo, hi])) if !(lo..=hi).contains(&n))
    }

    fn constrain(&mut self, next: Self) {
        if let Some(n) = next.max_tokens {
            self.max_tokens = Some(self.max_tokens.map_or(n, |prior| prior.min(n)));
        }
        if let Some([lo, hi]) = next.temperature {
            let [a, b] = self.temperature.unwrap_or([0.0, 2.0]);
            self.temperature = Some([a.max(lo), b.min(hi)]);
        }
    }
}

impl ModelPolicy {
    pub(in crate::config) fn validate_personal(&self) -> Result<()> {
        if std::iter::once(&self.defaults)
            .chain(self.models.values())
            .any(|s| !s.overrides.is_empty() || !s.constraints.empty())
        {
            return Err(Error::Denied(
                "only shared model policy can define constraints or delegate overrides",
            ));
        }
        Ok(())
    }
}

/// Last contributor per setting group. A skipped preference remains in the user's file.
#[derive(Default, Debug, Serialize)]
pub struct ModelExplanation {
    pub constraints: ModelConstraints,
    pub overrides: BTreeMap<ModelField, BTreeSet<OverrideScope>>,
    pub sources: BTreeMap<ModelField, PolicySource>,
    pub inactive: Vec<(ModelField, PolicySource)>,
}

impl ModelExplanation {
    pub fn allows(&self, writer: OverrideScope, field: ModelField) -> bool {
        self.overrides
            .get(&field)
            .is_none_or(|allowed| allowed.contains(&writer))
    }

    pub(super) fn collect(profile: &Profile, model: Option<&str>) -> Self {
        let mut rules = Self::default();
        for (owner, policy) in profile.policies() {
            if owner.personal() || owner == PolicySource::Session {
                continue;
            }
            for patch in
                std::iter::once(&policy.defaults).chain(model.and_then(|id| policy.models.get(id)))
            {
                rules.constraints.constrain(patch.constraints);
                for (&field, allowed) in &patch.overrides {
                    // A workspace can limit its children, not its own or an ancestor's authority.
                    let writers = rules
                        .overrides
                        .entry(field)
                        .or_insert_with(|| BTreeSet::from(OverrideScope::ALL));
                    writers.retain(|writer| {
                        owner.writer().is_some_and(|scope| *writer <= scope)
                            || allowed.contains(writer)
                    });
                }
            }
        }
        rules
    }

    pub(super) fn permits(&self, source: PolicySource, field: ModelField) -> bool {
        source
            .writer()
            .is_none_or(|writer| self.allows(writer, field))
    }
}

impl Profile {
    /// The same resolution as generation, with extra source tracking only on demand.
    pub fn explain_model(&self, model: &str) -> Result<ModelExplanation> {
        self.resolve_model(model)?;
        Ok(self
            .resolve_controls(Some(model), Default::default(), None, true)
            .report)
    }

    pub fn explain_request(
        &self,
        model: &str,
        request: &super::RequestOptions,
    ) -> Result<ModelExplanation> {
        self.resolve_request(model, request)?;
        Ok(self
            .request_controls(Some(model), Some(request), true)?
            .report)
    }

    pub fn allows_session_override(&self, model: &str, field: ModelField) -> bool {
        ModelExplanation::collect(self, Some(model)).allows(OverrideScope::Session, field)
    }
}
