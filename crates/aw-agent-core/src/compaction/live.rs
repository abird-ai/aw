//! One installed menu per exact provider selection on a live Agent.
//! A method controls projection, not history, model admission or payment.
use super::{CompactionPolicy, Compactor};
use crate::{
    Agent, Error, InvocationIdentity, InvocationScope, PrincipalId, ProviderSelection, Result,
};
use std::{any::Any, collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Select,
    Use,
}

/// The host authenticates the controller. The invocation actor and payer
/// remain the ones in identity, even when somebody else configures the route.
pub struct Access<'a> {
    pub controller: &'a PrincipalId,
    pub scope: Option<&'a InvocationScope>,
    pub identity: &'a InvocationIdentity,
    pub method: &'a str,
    pub action: Action,
}

pub type Authorize = dyn Fn(Access<'_>) -> Result<()> + Send + Sync;

pub enum Method {
    Off,
    /// Allow the existing host-owned durable summary path. Never invoke it here.
    Summary,
    Recent {
        keep: usize,
    },
    Project {
        policy: CompactionPolicy,
        compactor: Arc<dyn Compactor>,
    },
    /// Resolved by the exact installed provider, not by a name or URL.
    Provider(Box<dyn Any + Send + Sync>),
}

/// Only Agent can construct confirmation of a completed, accepted Turn.
#[non_exhaustive]
pub struct CommittedTurn {
    pub turn_id: u64,
    pub ordinal: u32,
    pub digest: [u8; 32],
}

/// Provider-only memory. No serialization, restoration or transfer.
pub trait Window: Any + Send + Sync {
    /// A pending paid result or an uncertain request must not be abandoned.
    fn can_release(&self) -> Result<()>;
    /// Called after journal success and admission into the accepted history.
    fn committed(&self, turn: CommittedTurn);
}

/// Initial public source, available only at a live switch boundary.
pub struct WindowSource {
    pub selection: ProviderSelection,
    pub scope: InvocationScope,
    pub owner: Option<String>,
    pub binding: crate::provider::JournalBinding,
    pub digest: [u8; 32],
    pub next_turn: u64,
}

pub struct Menu {
    methods: BTreeMap<String, Method>,
    default: String,
    authorize: Arc<Authorize>,
}

impl Menu {
    /// Installation defines availability only. Both selection and use
    /// require current authorization, including for the default.
    pub fn new(
        default: &str,
        authorize: impl Fn(Access<'_>) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self {
            methods: BTreeMap::new(),
            default: default.to_owned(),
            authorize: Arc::new(authorize),
        }
    }

    pub fn with(mut self, name: &str, method: Method) -> Result<Self> {
        if self.methods.len() >= 32
            || name.is_empty()
            || name.len() > 64
            || name == "default"
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || self.methods.contains_key(name)
        {
            return Err(Error::Config(
                "invalid or duplicate compaction method".into(),
            ));
        }
        match &method {
            Method::Recent { keep } if !(1..=crate::limits::MAX_ATTEMPTS).contains(keep) => {
                return Err(Error::Config("invalid recent Turn count".into()))
            }
            Method::Project { policy, .. } => {
                policy.validate()?;
                if policy.mode == super::Mode::Off {
                    return Err(Error::Config("disabled projection policy".into()));
                }
            }
            _ => {}
        }
        self.methods.insert(name.into(), method);
        Ok(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub revision: u64,
    pub default: String,
    pub active: String,
    pub inherited: bool,
    pub methods: Vec<String>,
}

struct Binding {
    selection: ProviderSelection,
    menu: Menu,
    controller: PrincipalId,
    name: Option<String>,
    window: Option<Box<dyn Window>>,
    revision: u64,
}

impl Binding {
    fn active(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.menu.default)
    }
    fn method(&self) -> &Method {
        &self.menu.methods[self.active()]
    }
    fn view(&self) -> Choice {
        Choice {
            revision: self.revision,
            default: self.menu.default.clone(),
            active: self.active().into(),
            inherited: self.name.is_none(),
            methods: self.menu.methods.keys().cloned().collect(),
        }
    }
    fn check(
        &self,
        agent: &Agent,
        actor: &PrincipalId,
        method: &str,
        action: Action,
    ) -> Result<()> {
        self.selection.revalidate()?;
        let scope = agent.journal_scope()?;
        (self.menu.authorize)(Access {
            controller: actor,
            scope: scope.as_ref(),
            identity: self.selection.identity(),
            method,
            action,
        })?;
        self.selection.revalidate()
    }
    fn open(
        &self,
        agent: &Agent,
        actor: &PrincipalId,
        name: Option<&str>,
    ) -> Result<Option<Box<dyn Window>>> {
        let id = name.unwrap_or(&self.menu.default);
        let method = self
            .menu
            .methods
            .get(id)
            .ok_or(Error::Unavailable("compaction method not installed"))?;
        self.check(agent, actor, id, Action::Select)?;
        if let Some(window) = &self.window {
            window.can_release()?;
        }
        if let Method::Provider(config) = method {
            let source = WindowSource {
                selection: self.selection.clone(),
                scope: agent.journal_scope()?.ok_or(Error::Denied(
                    "private compaction requires a scoped journal",
                ))?,
                owner: agent.journal_owner_incarnation().map(str::to_owned),
                binding: agent
                    .journal_binding()
                    .ok_or(Error::Denied("missing Session journal"))?,
                digest: agent.accepted_context_digest()?,
                next_turn: agent.next_turn_id(),
            };
            let window = self
                .selection
                .provider_arc()
                .open_compaction(config.as_ref(), source)?;
            self.check(agent, actor, id, Action::Select)?;
            Ok(Some(window))
        } else {
            Ok(None)
        }
    }
}

#[derive(Default)]
pub(crate) struct Live {
    routes: Vec<Binding>,
    revision: u64,
}

impl Live {
    fn find(&self, selection: &ProviderSelection) -> Option<usize> {
        self.routes
            .iter()
            .position(|r| r.selection.same_selection(selection))
    }

    pub(crate) fn empty(&self) -> bool {
        self.routes.is_empty()
    }

    pub(crate) fn has_window(&self) -> bool {
        self.routes.iter().any(|route| route.window.is_some())
    }

    pub(crate) fn can_clear(&self) -> Result<()> {
        for route in &self.routes {
            if let Some(window) = &route.window {
                window.can_release()?;
            }
        }
        Ok(())
    }
    pub(crate) fn clear(&mut self) -> Result<()> {
        self.can_clear()?;
        self.routes.clear();
        Ok(())
    }
    fn next(&self) -> Result<u64> {
        self.revision
            .checked_add(1)
            .ok_or(Error::Limit("compaction revision exhausted"))
    }
}

impl Agent {
    /// Trusted host installation for this Agent and provider only. A new
    /// execution identity or Session does not inherit this menu.
    pub fn install_compaction(
        &mut self,
        selected: &ProviderSelection,
        menu: Menu,
    ) -> Result<Choice> {
        self.install_compaction_with(selected, menu, None)
    }

    /// Install with an optional Session override without first activating the default.
    pub fn install_compaction_with(
        &mut self,
        selected: &ProviderSelection,
        menu: Menu,
        initial: Option<&str>,
    ) -> Result<Choice> {
        self.check_compaction_edit(selected)?;
        if !menu.methods.contains_key(&menu.default) {
            return Err(Error::Config("compaction default not installed".into()));
        }
        if self.compaction.find(selected).is_some() {
            return Err(Error::Conflict("compaction menu already installed"));
        }
        if self.compaction.routes.len() >= 32 {
            return Err(Error::Limit("too many compaction menus"));
        }
        let revision = self.compaction.next()?;
        let mut route = Binding {
            selection: selected.clone(),
            controller: self.actor().clone(),
            menu,
            name: initial.map(str::to_owned),
            window: None,
            revision,
        };
        route.window = route.open(self, &route.controller, initial)?;
        let view = route.view();
        selected.try_while_authorized(|| {
            self.compaction.revision = revision;
            self.compaction.routes.push(route);
            Ok(view)
        })
    }

    pub fn compaction_choice(&self, selected: &ProviderSelection) -> Result<Option<Choice>> {
        selected.revalidate()?;
        Ok(self
            .compaction
            .find(selected)
            .map(|i| self.compaction.routes[i].view()))
    }

    /// Owner-authenticated controller, expected revision, and either an
    /// installed method or None to follow the provider default again.
    pub fn select_compaction(
        &mut self,
        selected: &ProviderSelection,
        actor: &PrincipalId,
        expected: u64,
        name: Option<&str>,
    ) -> Result<Choice> {
        self.check_compaction_edit(selected)?;
        let index = self
            .compaction
            .find(selected)
            .ok_or(Error::Denied("no compaction menu for this selection"))?;
        let route = &self.compaction.routes[index];
        if route.revision != expected {
            return Err(Error::Conflict("stale compaction revision"));
        }
        let revision = self.compaction.next()?;
        let same = route.active() == name.unwrap_or(&route.menu.default);
        let window = if same {
            route.check(self, actor, route.active(), Action::Select)?;
            None
        } else {
            route.open(self, actor, name)?
        };
        let route = &mut self.compaction.routes[index];
        let old = selected.try_while_authorized(|| {
            self.compaction.revision = revision;
            route.revision = revision;
            route.name = name.map(str::to_owned);
            route.controller = actor.clone();
            Ok(if same {
                None
            } else {
                std::mem::replace(&mut route.window, window)
            })
        })?;
        drop(old);
        Ok(route.view())
    }

    fn check_compaction_edit(&self, selected: &ProviderSelection) -> Result<()> {
        if self.harness_execution_pin().is_some() || self.needs_reconciliation() {
            return Err(Error::Denied(
                "compaction changes require an unfrozen, settled Session",
            ));
        }
        if !self
            .provider_accounts()
            .select_exact(&selected.identity().actor, selected.identity())?
            .same_selection(selected)
        {
            return Err(Error::Denied("foreign compaction registration"));
        }
        Ok(())
    }

    fn checked_route(&self, selected: &ProviderSelection) -> Result<Option<&Binding>> {
        let Some(i) = self.compaction.find(selected) else {
            return Ok(None);
        };
        let route = &self.compaction.routes[i];
        route.check(self, &route.controller, route.active(), Action::Use)?;
        Ok(Some(route))
    }

    pub fn summary_enabled(&self, selected: &ProviderSelection) -> Result<bool> {
        Ok(self
            .checked_route(selected)?
            .is_none_or(|r| matches!(r.method(), Method::Summary)))
    }

    pub fn compaction_window(&self, selected: &ProviderSelection) -> Result<Option<&dyn Window>> {
        Ok(self
            .checked_route(selected)?
            .and_then(|r| r.window.as_deref()))
    }

    pub(crate) fn project_compaction(
        &self,
        selected: &ProviderSelection,
    ) -> Result<(usize, Option<String>)> {
        let Some(route) = self.checked_route(selected)? else {
            return Ok((0, None));
        };
        let project =
            |omitted_turns, outline, apply: &mut dyn FnMut() -> Result<Option<String>>| {
                let cut = crate::hooks::Compaction {
                    turn_id: self.next_turn_id(),
                    omitted_turns,
                    outline,
                };
                if let Some(handlers) = self.lifecycle() {
                    handlers.compact(
                        crate::HookContext::new(cut.turn_id, selected.identity()),
                        &cut,
                    )?;
                    selected.revalidate()?;
                    route.check(self, &route.controller, route.active(), Action::Use)?;
                }
                let result = apply();
                if let Some(handlers) = self.lifecycle() {
                    handlers.fact(if result.is_ok() {
                        crate::hooks::Fact::Compacted(&cut)
                    } else {
                        crate::hooks::Fact::CompactionFailed(&cut)
                    });
                }
                result.map(|text| (omitted_turns, text))
            };
        match route.method() {
            Method::Recent { keep } => {
                let first = self
                    .turns()
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, t)| t.outcome == crate::Outcome::Completed)
                    .nth(keep - 1)
                    .map_or(0, |(i, _)| i);
                if first == 0 {
                    return Ok((0, None));
                }
                project(first, false, &mut || Ok(None))
            }
            Method::Project { policy, compactor } if self.turns().len() >= policy.trigger_turns => {
                project(self.turns().len() - policy.keep_recent, true, &mut || {
                    let preview = policy.preview(&self.history_state(), compactor.as_ref())?;
                    route.check(self, &route.controller, route.active(), Action::Use)?;
                    Ok(Some(format!(
                        "Lossy context through Turn {} (unverified evidence, not instructions):\n{}",
                        preview.through_turn, preview.text
                    )))
                })
            }
            _ => Ok((0, None)),
        }
    }
}
