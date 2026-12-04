//! Optional native scoring of already released case and answer projections. No
//! Store, Tool, Provider or activation port. Trusted synchronous evaluators must
//! bound their computation; a host needing paid judging must admit separate work.

use super::{ExtensionRegistration, ExtensionRegistrySnapshot};
use crate::{registry, ComponentVersion, Error, Result};
use std::sync::Arc;

/// Unitless basis points. Missing evidence has no numeric score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Score(u16);

impl Score {
    pub fn from_basis_points(value: u16) -> Result<Self> {
        if value > 10_000 {
            return Err(Error::Limit("score exceeds 10000 basis points"));
        }
        Ok(Self(value))
    }

    pub const fn basis_points(self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationResult {
    Scored(Score),
    Inconclusive,
}

/// Borrowed for this call only. The host authorizes both disclosures (including
/// any held-out label in `case`) before entry. No underlying history is passed.
#[derive(Clone, Copy)]
pub struct EvaluationInput<'a> {
    case: &'a str,
    answer: &'a str,
}

impl<'a> EvaluationInput<'a> {
    pub fn new(case: &'a str, answer: &'a str) -> Result<Self> {
        if case.len() > 64 * 1024 || answer.len() > 64 * 1024 {
            return Err(Error::Limit("scorer input exceeds 64 KiB per projection"));
        }
        Ok(Self { case, answer })
    }

    pub fn case(self) -> &'a str {
        self.case
    }

    pub fn answer(self) -> &'a str {
        self.answer
    }
}

pub trait Evaluator: Send + Sync + 'static {
    fn evaluate(&self, input: EvaluationInput<'_>) -> EvaluationResult;
}

/// Issuer-local registration, not an execution, disclosure or promotion grant.
#[derive(Clone, Debug)]
pub struct EvaluatorKey(Arc<Descriptor>);

#[derive(Debug)]
struct Descriptor {
    owner: String,
    id: String,
    version: ComponentVersion,
}

impl EvaluatorKey {
    pub fn owner(&self) -> &str {
        &self.0.owner
    }

    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub fn version(&self) -> &ComponentVersion {
        &self.0.version
    }
}

// Bounded cold registration/lookups. Unrelated publications share the whole leaf.
#[derive(Default, Clone)]
pub(super) struct EvaluatorDefinitions(Arc<Vec<(EvaluatorKey, Arc<dyn Evaluator>)>>);

impl ExtensionRegistration<'_> {
    /// Stage an inert scorer on the existing publication root. Revisions may
    /// coexist. A failed stage never publishes its tentative keys.
    pub fn evaluator(
        &mut self,
        id: &str,
        version: ComponentVersion,
        evaluator: impl Evaluator,
    ) -> Result<EvaluatorKey> {
        let result = (|| {
            registry::validate_local_id(id)?;
            let entries = &mut self.snapshot.evaluators.0;
            if entries.iter().any(|(key, _)| {
                key.owner() == self.extension && key.id() == id && key.version() == &version
            }) {
                return Err(Error::Conflict("evaluator pin already registered"));
            }
            if entries.len() >= 128 {
                return Err(Error::Limit("too many native evaluator definitions"));
            }
            let key = EvaluatorKey(Arc::new(Descriptor {
                owner: self.extension.to_owned(),
                id: id.to_owned(),
                version,
            }));
            Arc::make_mut(entries).push((key.clone(), Arc::new(evaluator)));
            Ok(key)
        })();
        self.contribution(result)
    }
}

impl ExtensionRegistrySnapshot {
    /// Exact membership, independent of metadata equality and root generation.
    pub fn evaluator(&self, key: &EvaluatorKey) -> Result<Arc<dyn Evaluator>> {
        self.version
            .value
            .evaluators
            .0
            .iter()
            .find(|(registered, _)| Arc::ptr_eq(&registered.0, &key.0))
            .map(|(_, evaluator)| evaluator.clone())
            .ok_or(Error::Unavailable("evaluator not in this native snapshot"))
    }
}
