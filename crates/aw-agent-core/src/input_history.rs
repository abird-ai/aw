//! Private input attribution for the active conversation. Never part of a
//! provider message, public digest, journal payload or authorization decision.
use crate::{Error, PrincipalId, Result, Role, Turn};
use std::{collections::BTreeMap, fmt, sync::Arc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    Human,
    Automation,
    Agent,
    #[default]
    Unknown,
}

/// The admitting host chooses the origin, independently of optional plugin labels.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Source {
    origin: Origin,
    tags: Option<Arc<[String]>>,
}

impl Source {
    pub fn new(origin: Origin) -> Self {
        Self { origin, tags: None }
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
pub struct InputHistory(Arc<BTreeMap<(u64, usize), Attribution>>);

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
            let same_inputs = || {
                self.inputs(i, prior)
                    .map(|input| (input.index, input.text))
                    .eq(self.inputs(i, turn).map(|input| (input.index, input.text)))
            };
            if prior.actor == turn.actor && same_inputs() {
                let range = (turn.id, 0)..=(turn.id, usize::MAX);
                retained.extend(self.0.range(range).map(|(k, v)| (*k, v.clone())));
            }
        }
        Self(Arc::new(retained))
    }

    pub(crate) fn record(
        &mut self,
        turn: u64,
        index: usize,
        source: Source,
        actor: Option<PrincipalId>,
    ) {
        if source.origin != Origin::Unknown || source.tags.is_some() || actor.is_some() {
            Arc::make_mut(&mut self.0).insert((turn, index), Attribution { source, actor });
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
                let fact = self.0.get(&(turn.id, index));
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
