//! Private input attribution for the active conversation. Never part of a
//! provider message, public digest, journal payload or authorization decision.
use crate::{AuthoritySegment, Error, PrincipalId, Result, Role, TurnRecord as Turn};
use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, OnceLock},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    Human,
    Automation,
    Agent,
    #[default]
    Unknown,
}

impl Origin {
    /// Stable private journal and owner-view label, not a provider role.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Automation => "automation",
            Self::Agent => "agent",
            Self::Unknown => "unknown",
        }
    }
}

/// The admitting host chooses the origin, independently of optional plugin labels.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Source {
    origin: Origin,
    tags: Option<Arc<[String]>>,
    control: ControlEditor,
}

// Only the journal can match a committed native control to its original Send.
// Share its answer with the Agent across the finish worker, not across Inputs.
#[derive(Clone, Default, PartialEq, Eq)]
enum ControlEditor {
    #[default]
    None,
    Native,
    Pending(Arc<EditorCheck>),
}

#[derive(PartialEq, Eq)]
struct EditorCheck {
    fingerprint: [u8; 32],
    actor: OnceLock<PrincipalId>,
}

impl Source {
    pub fn new(origin: Origin) -> Self {
        Self {
            origin,
            ..Self::default()
        }
    }

    /// Trusted native publisher only, after commit. This is not actor evidence.
    #[doc(hidden)]
    pub fn native_control(mut self) -> Self {
        self.control = ControlEditor::Native;
        self
    }

    pub(crate) fn for_update(mut self, segment: &AuthoritySegment) -> Self {
        self.control = if matches!(self.control, ControlEditor::Native)
            && self.origin == Origin::Human
            && segment.evidence.is_none()
        {
            ControlEditor::Pending(Arc::new(EditorCheck {
                fingerprint: segment.fingerprint,
                actor: OnceLock::new(),
            }))
        } else {
            ControlEditor::None
        };
        self
    }

    /// Resolve only the incorporated boundary, never a generic human label.
    #[doc(hidden)]
    pub fn resolve_control_editor(
        &self,
        segment: &AuthoritySegment,
        lookup: impl FnOnce() -> Result<Option<PrincipalId>>,
    ) -> Result<Option<&PrincipalId>> {
        let ControlEditor::Pending(check) = &self.control else {
            return Ok(None);
        };
        if check.fingerprint != segment.fingerprint || segment.evidence.is_some() {
            return Ok(None);
        }
        let Some(actor) = lookup()? else {
            return Ok(None);
        };
        check
            .actor
            .set(actor)
            .map_err(|_| Error::Conflict("control editor already resolved"))?;
        Ok(check.actor.get())
    }

    pub fn valid_tag(tag: &str) -> bool {
        let valid = |part: &str| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        };
        tag.len() <= 96
            && tag.split_once(':').is_some_and(|(namespace, value)| {
                valid(namespace) && !namespace.eq_ignore_ascii_case("origin") && valid(value)
            })
    }
    pub fn with_tags(mut self, tags: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut names = Vec::new();
        for tag in tags {
            if names.len() == 16 {
                return Err(Error::Limit("at most 16 input tags"));
            }
            if !Self::valid_tag(&tag) {
                return Err(Error::Config(
                    "expected a namespaced input tag, e.g. plugin:ralph".into(),
                ));
            }
            names.push(tag);
        }
        names.sort_unstable();
        names.dedup();
        self.tags = (!names.is_empty()).then(|| names.into());
        Ok(self)
    }
    pub fn origin(&self) -> Origin {
        self.origin
    }
    pub fn tags(&self) -> &[String] {
        self.tags.as_deref().unwrap_or_default()
    }
}

/// Sparse and scoped to one authorized history. A load or branch replacement
/// without matching provenance must start empty, even if Turn IDs repeat.
#[derive(Clone, Default)]
pub struct InputHistory {
    facts: Arc<BTreeMap<(u64, usize), Attribution>>,
    pub(crate) journaled: bool,
}

/// Private projection from the trusted journal for an authorized history.
#[doc(hidden)]
#[derive(Default)]
pub struct RestoredInputs(pub(crate) InputHistory);

impl RestoredInputs {
    pub fn into_history(mut self) -> InputHistory {
        self.0.journaled = true;
        self.0
    }

    pub fn record(&mut self, turn: u64, index: usize, source: Source, actor: Option<PrincipalId>) {
        self.0.record(turn, index, source, actor);
    }
}

#[derive(Clone)]
struct Attribution {
    source: Source,
    actor: Option<PrincipalId>,
}

impl fmt::Debug for InputHistory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputHistory").finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View<'a> {
    #[default]
    All,
    UserMessages,
    UserTurns,
    Mine(&'a str),
    Origin(Origin),
    Tag(&'a str),
}

/// A borrowed input, not another copy of its text. Index zero is the opening
/// prompt; later indices refer to same-Turn user messages in context_messages.
pub struct Input<'a> {
    pub turn: &'a Turn,
    pub turn_index: usize,
    pub index: usize,
    pub text: &'a str,
    pub actor: Option<&'a PrincipalId>,
    pub source: &'a Source,
}

impl InputHistory {
    // The caller verifies a common live owner and Session. Only carry
    // matching Turn IDs with the exact same ordered inputs. In particular,
    // dropping an update must not turn a mixed Turn into a human one.
    pub(crate) fn inherited(&self, before: &[Turn], after: &[Turn]) -> Self {
        let mut retained = BTreeMap::new();
        for turn in after {
            let Ok(i) = before.binary_search_by_key(&turn.id, |prior| prior.id) else {
                continue;
            };
            let prior = &before[i];
            if prior.same_inputs(turn) {
                let range = (turn.id, 0)..=(turn.id, usize::MAX);
                retained.extend(self.facts.range(range).map(|(k, v)| (*k, v.clone())));
            }
        }
        Self {
            facts: Arc::new(retained),
            journaled: false,
        }
    }

    pub(crate) fn record(
        &mut self,
        turn: u64,
        index: usize,
        mut source: Source,
        actor: Option<PrincipalId>,
    ) {
        let actor = match std::mem::take(&mut source.control) {
            ControlEditor::Pending(check) if index != 0 => {
                actor.or_else(|| check.actor.get().cloned())
            }
            _ => actor,
        };
        if source.origin != Origin::Unknown || source.tags.is_some() || actor.is_some() {
            Arc::make_mut(&mut self.facts).insert((turn, index), Attribution { source, actor });
        }
    }

    fn inputs<'a>(
        &'a self,
        turn_index: usize,
        turn: &'a Turn,
    ) -> impl DoubleEndedIterator<Item = Input<'a>> {
        static UNKNOWN: Source = Source {
            origin: Origin::Unknown,
            tags: None,
            control: ControlEditor::None,
        };
        let updates = turn
            .context_messages
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, m)| m.role == Role::User)
            .map(|(i, m)| (i, m.content.as_str()));
        std::iter::once((0, turn.prompt.as_str()))
            .chain(updates)
            .map(move |(index, text)| {
                let fact = self.facts.get(&(turn.id, index));
                Input {
                    turn,
                    turn_index,
                    index,
                    text,
                    actor: if index == 0 {
                        turn.actor.as_ref()
                    } else {
                        fact.and_then(|f| f.actor.as_ref())
                    },
                    source: fact.map_or(&UNKNOWN, |f| &f.source),
                }
            })
    }

    /// Apply only to this history's already authorized Turns. Unknown inputs
    /// are never positive evidence, including inside a mixed Turn.
    pub fn select<'a>(
        &'a self,
        turns: &'a [Turn],
        view: View<'a>,
    ) -> impl DoubleEndedIterator<Item = Input<'a>> {
        turns.iter().enumerate().flat_map(move |(i, turn)| {
            let pure = view != View::UserTurns
                || self
                    .inputs(i, turn)
                    .all(|item| item.source.origin == Origin::Human);
            self.inputs(i, turn).filter(move |item| match view {
                View::All => true,
                View::UserMessages => item.source.origin == Origin::Human,
                View::UserTurns => pure,
                View::Mine(id) => {
                    item.source.origin == Origin::Human
                        && item.actor.is_some_and(|actor| actor.as_str() == id)
                }
                View::Origin(origin) => item.source.origin == origin,
                View::Tag(tag) => item.source.tags().iter().any(|name| name == tag),
            })
        })
    }

    /// Chronological recall: filter before deduplicating or limiting. Allocate
    /// only the prompts that the editor can actually reach.
    pub fn recall(&self, turns: &[Turn], view: View<'_>, limit: usize) -> Vec<String> {
        let mut history = Vec::new();
        for item in self.select(turns, view).rev() {
            if history.len() == limit {
                break;
            }
            if !item.text.is_empty() && history.last().is_none_or(|last| last != item.text) {
                history.push(item.text.to_owned());
            }
        }
        history.reverse();
        history
    }
}
