//! Inert host placement, before constructing the Agent. No registry, scheduling,
//! launch or authority here. Keep handles beside the original frozen registrations;
//! a name, a worker specification or a reconstructed descriptor is not a handle.

#[cfg(feature = "worker")]
pub mod agents;
#[cfg(feature = "worker")]
mod broker;
#[cfg(feature = "worker")]
pub mod components;
#[cfg(feature = "process-handlers")]
pub mod plugins;
#[cfg(feature = "worker")]
pub mod session_process;
#[cfg(feature = "worker")]
pub mod team;

use aw_agent_core::{
    extension_registry::validate_local_id, AgentExecutionBinding, ComponentVersion, Error,
    HarnessExecutionPin, Result, SourceKind, ToolSource,
};
pub use aw_agent_core::{DeviceLimits, ResourceDomain, ResourceUsage, Resources};
use aw_policy::offer::select;
use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

// Retain the allocation for as long as any key can compare against it. No global
// counters, reusable numeric IDs or addresses in the public interface.
#[derive(Clone, Debug, Default)]
struct Id(Arc<()>);

impl PartialEq for Id {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Id {}

impl Hash for Id {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(Arc::as_ptr(&self.0), state);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerKind {
    Threaded,
    Process,
    SandboxedProcess,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SandboxProfile {
    /// Linux restricted compute: no filesystem or network access.
    Compute,
    /// One exact platform installation, not a lookup by driver or profile name.
    Installed(InstalledProfile),
}

/// The trusted installer retains this handle with its verified platform profile.
/// Reinstalling even the same version creates a different pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledProfile {
    id: Id,
    version: Arc<ComponentVersion>,
}

impl InstalledProfile {
    pub fn new(version: ComponentVersion) -> Self {
        Self {
            id: Id::default(),
            version: Arc::new(version),
        }
    }

    pub fn version(&self) -> &ComponentVersion {
        &self.version
    }
}

// Inherit by identity; an explicit child limit can never replace its parent.
fn budget(parent: Option<&ResourceDomain>, limits: Option<&Resources>) -> Option<ResourceDomain> {
    match (parent, limits) {
        (Some(parent), Some(limits)) => Some(parent.child(limits.clone())),
        (None, Some(limits)) => Some(ResourceDomain::new(limits.clone())),
        (_, None) => parent.cloned(),
    }
}

/// An exact team specification. Equal specifications never imply sharing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worker {
    kind: WorkerKind,
    threads: usize,
    profile: Option<SandboxProfile>,
    limits: Option<Arc<Resources>>,
}

impl Worker {
    pub fn process() -> Self {
        Self {
            kind: WorkerKind::Process,
            threads: 1,
            profile: None,
            limits: None,
        }
    }

    pub fn threaded(n: usize) -> Result<Self> {
        Self {
            kind: WorkerKind::Threaded,
            ..Self::process()
        }
        .threads(n)
    }

    pub fn sandboxed(profile: SandboxProfile) -> Self {
        Self {
            kind: WorkerKind::SandboxedProcess,
            threads: 1,
            profile: Some(profile),
            limits: None,
        }
    }

    /// Bounded team size, independent of Tool wave and adapter concurrency limits.
    pub fn threads(mut self, n: usize) -> Result<Self> {
        if !(1..=128).contains(&n) {
            return Err(Error::Limit("worker team must have 1..=128 threads"));
        }
        self.threads = n;
        Ok(self)
    }

    /// Per-process budget, collective across all its lanes and descendants.
    pub fn resources(mut self, limits: Resources) -> Result<Self> {
        if self.kind == WorkerKind::Threaded {
            return Err(Error::Denied("threads cannot enforce process limits"));
        }
        limits.validate()?;
        self.limits = Some(Arc::new(limits));
        Ok(self)
    }

    pub fn limits(&self) -> Option<&Resources> {
        self.limits.as_deref()
    }

    #[cfg(any(feature = "worker", feature = "process-handlers"))]
    fn domain(&self, parent: Option<&ResourceDomain>) -> Option<ResourceDomain> {
        budget(parent, self.limits())
    }

    pub fn kind(&self) -> WorkerKind {
        self.kind
    }

    pub fn thread_count(&self) -> usize {
        self.threads
    }

    pub fn profile(&self) -> Option<&SandboxProfile> {
        self.profile.as_ref()
    }
}

/// Host attestation of compatible tenant, site, disclosure, code, limits and
/// mutual trust. Mint a new cohort when any of those facts changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cohort {
    supervisor: Id,
    id: Id,
    minimum: Option<SandboxProfile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Group {
    cohort: Cohort,
    key: GroupKey,
    worker: Worker,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentGroup(Group);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentGroup(Group);

impl AgentGroup {
    pub fn key(&self) -> &GroupKey {
        &self.0.key
    }

    pub fn worker(&self) -> &Worker {
        &self.0.worker
    }
}

impl ComponentGroup {
    pub fn key(&self) -> &GroupKey {
        &self.0.key
    }

    pub fn worker(&self) -> &Worker {
        &self.0.worker
    }
}

/// Process-local residence identity, never an admission ticket. Keep incarnation
/// and placement together: equal team sizes, PIDs or profiles are insufficient.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupKey {
    handle: Id,
    subject: Option<Id>,
}

impl GroupKey {
    fn fresh() -> Self {
        Self {
            handle: Id::default(),
            subject: None,
        }
    }

    fn for_subject(handle: &Id, subject: &Id) -> Self {
        Self {
            handle: handle.clone(),
            subject: Some(subject.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    WithAgent,
    PerAgent,
    PerInstallation,
    Shared,
    PerCall,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Route {
    WithAgent,
    PerAgent(Id, Worker),
    PerInstallation(Id, Worker),
    Shared(ComponentGroup),
    PerCall(Worker),
}

/// Clone to reuse a handle. Construct again for an independent sidecar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement(Route);

impl Placement {
    pub fn with_agent() -> Self {
        Self(Route::WithAgent)
    }

    pub fn per_agent(worker: Worker) -> Self {
        Self(Route::PerAgent(Id::default(), worker))
    }

    pub fn per_installation(worker: Worker) -> Self {
        Self(Route::PerInstallation(Id::default(), worker))
    }

    pub fn shared(group: &ComponentGroup) -> Self {
        Self(Route::Shared(group.clone()))
    }

    pub fn per_call(worker: Worker) -> Self {
        Self(Route::PerCall(worker))
    }

    pub fn scope(&self) -> Scope {
        match self.0 {
            Route::WithAgent => Scope::WithAgent,
            Route::PerAgent(..) => Scope::PerAgent,
            Route::PerInstallation(..) => Scope::PerInstallation,
            Route::Shared(_) => Scope::Shared,
            Route::PerCall(_) => Scope::PerCall,
        }
    }

    /// None means direct in the actual Agent, not necessarily the listener.
    pub fn worker(&self) -> Option<&Worker> {
        match &self.0 {
            Route::WithAgent => None,
            Route::PerAgent(_, w) | Route::PerInstallation(_, w) | Route::PerCall(w) => Some(w),
            Route::Shared(group) => Some(group.worker()),
        }
    }

    /// Within the same Agent or installation. Across owners use [`Resolved::group`].
    pub fn same_group(&self, other: &Self) -> bool {
        self.scope() != Scope::PerCall && self == other
    }
}

/// One adapter-supported combination, not independent masks whose product
/// could authorize an unsupported route. WithAgent inside a worker also needs
/// the exact worker image/team; an ordinary local callback supports Local only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support {
    Local,
    Worker(Scope, Worker),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Member {
    Agent,
    Standalone,
}

#[derive(Debug)]
enum Origin {
    Tool,
    Package,
    Extension(Binding, Member),
}

#[derive(Debug)]
struct Pin {
    id: Id,
    cohort: Cohort,
    origin: Origin,
    source: ToolSource,
    version: ComponentVersion,
    supported: Box<[Support]>,
}

/// Mint once alongside the exact frozen implementation. The host attests the
/// association; this token neither stores nor looks up code or permission.
#[derive(Clone, Debug)]
pub struct Binding(Arc<Pin>);

impl PartialEq for Binding {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Binding {}

impl Hash for Binding {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.id.hash(state);
    }
}

impl Cohort {
    /// An extension Tool must come through its installation, not this default.
    pub fn tool(
        &self,
        source: ToolSource,
        version: ComponentVersion,
        supported: impl Into<Box<[Support]>>,
    ) -> Result<Binding> {
        if source.kind == SourceKind::Extension {
            return Err(Error::Denied("extension Tool requires its installation"));
        }
        self.pin(Origin::Tool, source, version, supported.into())
    }

    /// Package selector. Supply its callable members, not the package itself,
    /// to preparation. Each member is constrained by both capability sets.
    pub fn installation(
        &self,
        source: ToolSource,
        version: ComponentVersion,
        supported: impl Into<Box<[Support]>>,
    ) -> Result<Binding> {
        if source.kind != SourceKind::Extension {
            return Err(Error::Denied("expected an extension installation"));
        }
        self.pin(Origin::Package, source, version, supported.into())
    }

    fn pin(
        &self,
        origin: Origin,
        source: ToolSource,
        version: ComponentVersion,
        supported: Box<[Support]>,
    ) -> Result<Binding> {
        Ok(Binding(Arc::new(Pin {
            id: Id::default(),
            cohort: self.clone(),
            origin,
            source: ToolSource::new(source.kind, source.id, source.epoch)?,
            version,
            supported,
        })))
    }

    /// Bind the authenticated owner, not a connection, PID or model-visible ID.
    pub fn session(&self, binding: AgentExecutionBinding) -> Session {
        Session {
            cohort: self.clone(),
            binding,
        }
    }
}

impl Binding {
    pub fn member(
        &self,
        member: Member,
        version: ComponentVersion,
        supported: impl Into<Box<[Support]>>,
    ) -> Result<Self> {
        if !matches!(self.0.origin, Origin::Package) {
            return Err(Error::Denied("member requires a package pin"));
        }
        self.0.cohort.pin(
            Origin::Extension(self.clone(), member),
            self.0.source.clone(),
            version,
            supported.into(),
        )
    }

    pub fn installation(&self) -> Option<&Binding> {
        match &self.0.origin {
            Origin::Extension(package, _) => Some(package),
            _ => None,
        }
    }

    pub fn source(&self) -> &ToolSource {
        &self.0.source
    }

    pub fn version(&self) -> &ComponentVersion {
        &self.0.version
    }

    fn supports(&self, scope: Scope, worker: Option<&Worker>) -> bool {
        self.0.supported.iter().any(|support| match support {
            Support::Local => scope == Scope::WithAgent && worker.is_none(),
            Support::Worker(s, w) => *s == scope && Some(w) == worker,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Child {
    WithParent,
    Own(Worker),
    Shared(AgentGroup),
}

#[derive(Clone, Debug)]
pub struct Children {
    default: Child,
    choices: Vec<(String, Child)>,
}

impl Children {
    pub fn new(default: Child) -> Self {
        Self {
            default,
            choices: Vec::new(),
        }
    }

    pub fn offer(mut self, label: &str, child: Child) -> Result<Self> {
        validate_local_id(label)?;
        if self.choices.iter().any(|(name, _)| name == label) {
            return Err(Error::Conflict("duplicate child placement label"));
        }
        if self.choices.len() >= 32 {
            return Err(Error::Limit("too many child placement choices"));
        }
        self.choices.push((label.to_owned(), child));
        Ok(self)
    }

    /// Configured choices, including a distinct default key. Use
    /// [`Prepared::child_offers`] for candidates in a particular residence.
    pub fn offers(&self) -> impl Iterator<Item = (Option<&str>, &Child)> {
        std::iter::once((None, &self.default))
            .chain(self.choices.iter().map(|(s, c)| (Some(s.as_str()), c)))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ChildOffer<'a> {
    parent: &'a AgentKey,
    label: Option<&'a str>,
    child: &'a Child,
    worker: Option<&'a Worker>,
}

impl<'a> ChildOffer<'a> {
    pub fn parent(&self) -> &'a AgentKey {
        self.parent
    }

    pub fn worker(&self) -> Option<&'a Worker> {
        self.worker
    }

    pub fn label(&self) -> Option<&'a str> {
        self.label
    }

    pub fn child(&self) -> &'a Child {
        self.child
    }

    /// The trusted host supplies only live pairs after intersecting creation,
    /// placement, Actor and harness policy. None means specifically unbound.
    pub fn grant(
        self,
        harness: Option<&'a HarnessExecutionPin>,
        generation: u64,
    ) -> Result<ChildGrant<'a>> {
        if let Some(pin) = harness {
            pin.validate()?;
        }
        if generation == 0 {
            return Err(Error::Denied("missing child policy generation"));
        }
        Ok(ChildGrant {
            offer: self,
            harness,
            generation,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ChildGrant<'a> {
    offer: ChildOffer<'a>,
    harness: Option<&'a HarnessExecutionPin>,
    generation: u64,
}

impl<'a> ChildGrant<'a> {
    fn key(&self) -> (Option<&HarnessExecutionPin>, Option<&str>, u64) {
        (self.harness, self.offer.label, self.generation)
    }

    pub fn offer(&self) -> ChildOffer<'a> {
        self.offer
    }

    pub fn harness(&self) -> Option<&'a HarnessExecutionPin> {
        self.harness
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

#[derive(Clone, Debug)]
pub struct Execution {
    parent: Option<ResourceDomain>,
    limits: Option<Arc<Resources>>,
    session: Option<Worker>,
    tools: Placement,
    extensions: Placement,
    overrides: Vec<(Binding, Placement)>,
    children: Children,
}

impl Execution {
    pub fn local() -> Self {
        Self {
            session: None,
            parent: None,
            limits: None,
            tools: Placement::with_agent(),
            extensions: Placement::with_agent(),
            overrides: Vec::new(),
            children: Children::new(Child::WithParent),
        }
    }

    pub fn per_session(worker: Worker) -> Self {
        Self {
            children: Children::new(Child::Own(worker.clone())),
            session: Some(worker),
            ..Self::local()
        }
    }

    /// Charge multiple Sessions to one explicit outer workload envelope.
    pub fn in_domain(mut self, parent: ResourceDomain) -> Self {
        self.parent = Some(parent);
        self
    }

    /// Aggregate budget shared by this Session, private teams, Jobs and children.
    pub fn resources(mut self, limits: Resources) -> Self {
        self.limits = Some(Arc::new(limits));
        self
    }

    pub fn session_worker(&self) -> Option<&Worker> {
        self.session.as_ref()
    }

    pub fn tools(mut self, placement: Placement) -> Self {
        self.tools = placement;
        self
    }

    pub fn extensions(mut self, placement: Placement) -> Self {
        self.extensions = placement;
        self
    }

    pub fn place(mut self, binding: &Binding, placement: Placement) -> Result<Self> {
        if self.exact(binding).is_some() {
            return Err(Error::Conflict("duplicate placement selector"));
        }
        self.overrides.push((binding.clone(), placement));
        Ok(self)
    }

    pub fn children(mut self, children: Children) -> Self {
        self.children = children;
        self
    }

    pub fn child_options(&self) -> &Children {
        &self.children
    }

    fn exact(&self, binding: &Binding) -> Option<&Placement> {
        self.overrides
            .iter()
            .find(|(pin, _)| pin == binding)
            .map(|(_, placement)| placement)
    }

    fn route(&self, binding: &Binding) -> &Placement {
        self.exact(binding)
            .unwrap_or_else(|| match binding.installation() {
                Some(package) => self.exact(package).unwrap_or(&self.extensions),
                None => &self.tools,
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    cohort: Cohort,
    binding: AgentExecutionBinding,
}

impl Session {
    pub fn binding(&self) -> &AgentExecutionBinding {
        &self.binding
    }

    pub fn cohort(&self) -> &Cohort {
        &self.cohort
    }
}

/// One Agent incarnation, including when several Agents share a residence.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AgentKey(Id);

impl AgentKey {
    fn fresh() -> Self {
        Self(Id::default())
    }
}

#[derive(Debug)]
pub struct Resolved<'a> {
    domain: Option<ResourceDomain>,
    #[cfg(feature = "worker")]
    installed: std::sync::OnceLock<aw_agent_core::tool::WeakToolBindingAuthority>,
    binding: &'a Binding,
    placement: &'a Placement,
    worker: Option<&'a Worker>,
    group: Option<GroupKey>,
}

impl<'a> Resolved<'a> {
    pub fn resource_domain(&self) -> Option<&ResourceDomain> {
        self.domain.as_ref()
    }

    #[cfg(feature = "worker")]
    fn install(&self, owner: aw_agent_core::tool::WeakToolBindingAuthority) -> Result<()> {
        self.installed
            .set(owner)
            .map_err(|_| Error::Conflict("component route already installed"))
    }

    pub fn binding(&self) -> &'a Binding {
        self.binding
    }

    pub fn placement(&self) -> &'a Placement {
        self.placement
    }

    /// Effective target, including the actual residence for WithAgent.
    pub fn worker(&self) -> Option<&'a Worker> {
        self.worker
    }

    /// None only for PerCall. Never pool on an absent key.
    pub fn group(&self) -> Option<&GroupKey> {
        self.group.as_ref()
    }

    pub fn same_group(&self, other: &Self) -> bool {
        self.group.is_some() && self.group == other.group
    }

    /// Acquire once per invocation; retain through validation and settlement.
    pub fn call_group(&self) -> GroupKey {
        self.group.clone().unwrap_or_else(GroupKey::fresh)
    }
}

/// Prepared once per incarnation, not per Turn. Borrowed routes in the caller's
/// original order; the original owners still revalidate at launch and entry.
#[derive(Debug)]
pub struct Prepared<'a> {
    domain: Option<ResourceDomain>,
    supervisor: &'a Supervisor,
    plan: &'a Execution,
    session: &'a Session,
    agent: AgentKey,
    child_grant: Option<ChildGrant<'a>>,
    worker: Option<&'a Worker>,
    group: GroupKey,
    routes: Vec<Resolved<'a>>,
}

impl<'a> Prepared<'a> {
    pub fn resource_domain(&self) -> Option<&ResourceDomain> {
        self.domain.as_ref()
    }

    #[cfg(feature = "worker")]
    fn require_components(&self, agent: &aw_agent_core::Agent) -> Result<()> {
        let owner = agent.tool_binding_authority();
        if self.routes().iter().any(|route| {
            route.placement().scope() != Scope::WithAgent
                && !route
                    .installed
                    .get()
                    .is_some_and(|installed| installed.belongs_to(&owner))
        }) {
            return Err(Error::Denied(
                "independent route was not installed on this Agent",
            ));
        }
        Ok(())
    }

    pub fn session(&self) -> &'a Session {
        self.session
    }

    pub fn agent(&self) -> &AgentKey {
        &self.agent
    }

    pub fn worker(&self) -> Option<&'a Worker> {
        self.worker
    }

    pub fn group(&self) -> &GroupKey {
        &self.group
    }

    pub fn routes(&self) -> &[Resolved<'a>] {
        &self.routes
    }

    pub fn resolve(&self, binding: &Binding) -> Result<&Resolved<'a>> {
        self.routes
            .iter()
            .find(|route| route.binding == binding)
            .ok_or(Error::Denied("unknown component binding"))
    }

    pub fn child_grant(&self) -> Option<ChildGrant<'a>> {
        self.child_grant
    }

    /// Enforce platform support, cohort and containment *before* host filtering.
    /// Filtering out the default never promotes a named offer.
    pub fn child_offers<'b>(&'b self) -> impl Iterator<Item = ChildOffer<'b>> + use<'a, 'b> {
        let cohort = self.session.cohort();
        self.plan
            .children
            .offers()
            .filter_map(move |(label, child)| {
                let worker = match child {
                    Child::WithParent => self.worker,
                    Child::Own(worker) => Some(worker),
                    Child::Shared(group) => Some(group.0.worker_in(cohort).ok()?),
                };
                self.supervisor
                    .require(cohort, worker, self.worker, false)
                    .ok()?;
                Some(ChildOffer {
                    parent: &self.agent,
                    label,
                    child,
                    worker,
                })
            })
    }

    /// Always request a whole key, even on omission. A sole remaining label
    /// cannot substitute for a missing default or a revoked explicit choice.
    pub fn resolve_child<'b>(
        &'b self,
        harness: Option<&HarnessExecutionPin>,
        label: Option<&str>,
        generation: u64,
        grants: &[ChildGrant<'b>],
    ) -> Result<SelectedChild<'b>> {
        let eligible = grants
            .iter()
            .filter(|grant| grant.offer.parent == &self.agent)
            .map(|grant| (grant.key(), *grant));
        let (_, grant) = select(eligible, Some((harness, label, generation)))
            .map_err(|_| Error::Denied("child placement unavailable or ambiguous"))?;
        Ok(SelectedChild {
            parent: self,
            grant,
        })
    }
}

/// Borrow the complete selected pair, including the exact policy generation.
/// Not a launch grant. Recheck against live authority before any disclosure.
#[derive(Debug)]
pub struct SelectedChild<'a> {
    parent: &'a Prepared<'a>,
    grant: ChildGrant<'a>,
}

impl<'a> SelectedChild<'a> {
    pub fn grant(&self) -> ChildGrant<'a> {
        self.grant
    }

    pub fn worker(&self) -> Option<&'a Worker> {
        self.grant.offer.worker
    }

    pub fn prepare(self, bindings: &'a [Binding], session: &'a Session) -> Result<Prepared<'a>> {
        if session.cohort != self.parent.session.cohort
            || session.binding.conflicts_with(&self.parent.session.binding)
        {
            return Err(Error::Denied("invalid child Session binding"));
        }
        let group = match self.grant.offer.child {
            Child::WithParent => self.parent.group.clone(),
            Child::Own(_) => GroupKey::fresh(),
            Child::Shared(group) => group.key().clone(),
        };
        self.parent.supervisor.bind(
            self.parent.plan,
            bindings,
            session,
            self.worker(),
            group,
            Some((self.grant, self.parent.domain.clone())),
        )
    }
}

impl Group {
    fn worker_in(&self, cohort: &Cohort) -> Result<&Worker> {
        if &self.cohort != cohort {
            return Err(Error::Denied("worker group belongs to another cohort"));
        }
        Ok(&self.worker)
    }
}

/// Namespace and explicit platform capabilities. Starts local-only. Declaring
/// support is a trusted host assertion, not platform discovery or sandbox proof.
#[derive(Debug, Default)]
pub struct Supervisor {
    id: Id,
    supported: Vec<Worker>,
}

impl Supervisor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Opt into this exact kind, profile pin and team size, not a range.
    pub fn support(mut self, worker: Worker) -> Self {
        self.supported.push(worker);
        self
    }

    pub fn cohort(&self) -> Cohort {
        Cohort {
            supervisor: self.id.clone(),
            id: Id::default(),
            minimum: None,
        }
    }

    pub fn restricted_cohort(&self, profile: SandboxProfile) -> Cohort {
        Cohort {
            minimum: Some(profile),
            ..self.cohort()
        }
    }

    pub fn agent_group(&self, cohort: &Cohort, worker: Worker) -> Result<AgentGroup> {
        self.group(cohort, worker).map(AgentGroup)
    }

    pub fn component_group(&self, cohort: &Cohort, worker: Worker) -> Result<ComponentGroup> {
        self.group(cohort, worker).map(ComponentGroup)
    }

    fn group(&self, cohort: &Cohort, worker: Worker) -> Result<Group> {
        self.require(cohort, Some(&worker), None, false)?;
        Ok(Group {
            cohort: cohort.clone(),
            key: GroupKey::fresh(),
            worker,
        })
    }

    fn require(
        &self,
        cohort: &Cohort,
        worker: Option<&Worker>,
        parent: Option<&Worker>,
        private_team: bool,
    ) -> Result<()> {
        if cohort.supervisor != self.id {
            return Err(Error::Denied("foreign execution cohort"));
        }
        let mut profile = worker.and_then(Worker::profile);
        if let Some(w) = worker {
            if !self.supported.contains(w)
                || (!cfg!(target_os = "linux") && w.profile() == Some(&SandboxProfile::Compute))
            {
                return Err(Error::Unavailable("unsupported worker specification"));
            }
            if w.kind() == WorkerKind::Threaded
                && parent.is_some_and(|p| p.kind() != WorkerKind::Threaded)
            {
                // Only a private callback team can stay inside that process.
                if !private_team {
                    return Err(Error::Denied("thread team cannot span processes"));
                }
                profile = parent.and_then(Worker::profile);
            }
        }
        for minimum in [cohort.minimum.as_ref(), parent.and_then(Worker::profile)] {
            if minimum.is_some() && profile != minimum {
                return Err(Error::Denied("sandbox profile would change or disappear"));
            }
        }
        Ok(())
    }

    /// Supply the complete frozen set of callable pins for this incarnation.
    /// Retain the result across Turns. Another preparation is a new incarnation;
    /// admission, quiescence and fencing the previous one belong to the owner.
    pub fn prepare<'a>(
        &'a self,
        plan: &'a Execution,
        bindings: &'a [Binding],
        session: &'a Session,
    ) -> Result<Prepared<'a>> {
        let worker = plan.session_worker();
        self.require(&session.cohort, worker, None, false)?;
        self.bind(plan, bindings, session, worker, GroupKey::fresh(), None)
    }

    fn bind<'a>(
        &'a self,
        plan: &'a Execution,
        bindings: &'a [Binding],
        session: &'a Session,
        worker: Option<&'a Worker>,
        group: GroupKey,
        child: Option<(ChildGrant<'a>, Option<ResourceDomain>)>,
    ) -> Result<Prepared<'a>> {
        let (child_grant, domain) = if let Some((grant, domain)) = child {
            if domain.is_some() && matches!(grant.offer().child(), Child::Shared(_)) {
                return Err(Error::Denied(
                    "aggregate Session cannot transfer a child to an external group",
                ));
            }
            (Some(grant), domain)
        } else {
            (None, budget(plan.parent.as_ref(), plan.limits.as_deref()))
        };
        if let Some(root) = &domain {
            root.limits().validate()?;
            if worker.is_none_or(|w| w.kind() == WorkerKind::Threaded) {
                return Err(Error::Denied("Session resources require a process"));
            }
        }
        let mut prepared = Prepared {
            domain,
            supervisor: self,
            plan,
            session,
            agent: AgentKey::fresh(),
            child_grant,
            worker,
            group,
            routes: Vec::new(),
        };
        prepared.routes = self.routes(plan, bindings, &session.cohort, Some(&prepared))?;
        Ok(prepared)
    }

    /// Actions, Views and Handlers without an Agent must not invent one.
    pub fn prepare_standalone<'a>(
        &self,
        plan: &'a Execution,
        bindings: &'a [Binding],
        cohort: &Cohort,
    ) -> Result<Vec<Resolved<'a>>> {
        if plan.limits.is_some() || plan.parent.is_some() {
            return Err(Error::Denied("standalone components require worker limits"));
        }
        self.routes(plan, bindings, cohort, None)
    }

    fn routes<'a>(
        &self,
        plan: &'a Execution,
        bindings: &'a [Binding],
        cohort: &Cohort,
        agent: Option<&Prepared<'a>>,
    ) -> Result<Vec<Resolved<'a>>> {
        if cohort.supervisor != self.id {
            return Err(Error::Denied("foreign execution cohort"));
        }
        for (pin, _) in &plan.overrides {
            if !bindings
                .iter()
                .any(|b| b == pin || b.installation() == Some(pin))
            {
                return Err(Error::Denied("unmatched placement selector"));
            }
        }
        let parent = agent.and_then(|a| a.worker);
        // A standalone route gets no Agent lifetime or thread team, but must
        // still honor a sandbox explicitly required by the host plan.
        let ceiling = match agent {
            Some(_) => parent,
            None => plan.session_worker().filter(|w| w.profile().is_some()),
        };
        let mut routes: Vec<Resolved<'a>> = Vec::with_capacity(bindings.len());
        for binding in bindings {
            if &binding.0.cohort != cohort || matches!(binding.0.origin, Origin::Package) {
                return Err(Error::Denied("expected an exact callable in this cohort"));
            }
            let standalone = matches!(binding.0.origin, Origin::Extension(_, Member::Standalone));
            let placement = plan.route(binding);
            let scope = placement.scope();
            if (agent.is_none() && !standalone)
                || (standalone && matches!(scope, Scope::WithAgent | Scope::PerAgent))
            {
                return Err(Error::Denied("incompatible Agent lifetime"));
            }
            let package = binding.installation();
            for prior in &routes {
                if binding == prior.binding {
                    return Err(Error::Conflict("duplicate component binding"));
                }
                if package.is_some()
                    && package == prior.binding.installation()
                    && placement != prior.placement
                {
                    return Err(Error::Denied("cannot split one installation"));
                }
            }
            let worker = placement.worker().or(parent);
            if !binding.supports(scope, worker)
                || package.is_some_and(|p| !p.supports(scope, worker))
            {
                return Err(Error::Denied(
                    "component does not support selected placement",
                ));
            }
            self.require(
                cohort,
                worker,
                ceiling,
                agent.is_some() && matches!(scope, Scope::PerAgent | Scope::PerCall),
            )?;
            let owner = || agent.ok_or(Error::Denied("missing Agent residence"));
            let group = match &placement.0 {
                Route::WithAgent => Some(owner()?.group.clone()),
                Route::PerAgent(id, _) => Some(GroupKey::for_subject(id, &owner()?.agent.0)),
                Route::PerInstallation(id, _) => {
                    let package = package.ok_or(Error::Denied("missing installation"))?;
                    Some(GroupKey::for_subject(id, &package.0.id))
                }
                Route::Shared(group) => {
                    group.0.worker_in(cohort)?;
                    Some(group.key().clone())
                }
                Route::PerCall(_) => None,
            };
            let domain = match scope {
                Scope::PerAgent | Scope::PerCall | Scope::WithAgent => {
                    agent.and_then(|a| a.domain.clone())
                }
                Scope::Shared | Scope::PerInstallation => None,
            };
            if domain.is_some() && worker.is_some_and(|w| w.kind() == WorkerKind::Threaded) {
                return Err(Error::Denied(
                    "threaded component cannot join a Session domain",
                ));
            }
            routes.push(Resolved {
                domain,
                #[cfg(feature = "worker")]
                installed: Default::default(),
                binding,
                placement,
                worker,
                group,
            });
        }
        Ok(routes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(cohort: &Cohort, id: &str) -> Result<Session> {
        let owner =
            AgentExecutionBinding::from_trusted_host(format!("/d:test/i:host/a:{id}"), id, "main")?;
        Ok(cohort.session(owner))
    }

    #[test]
    fn sidecars_use_the_handle_and_incarnation_not_the_spec() -> Result<()> {
        let worker = Worker::process();
        let supervisor = Supervisor::new().support(worker.clone());
        let cohort = supervisor.cohort();
        let owner = session(&cohort, "s")?;
        let tool = || {
            cohort.tool(
                ToolSource::trusted_host(),
                ComponentVersion::new("parser", 1)?,
                [
                    Support::Worker(Scope::PerAgent, worker.clone()),
                    Support::Worker(Scope::PerCall, worker.clone()),
                ],
            )
        };
        let pins = [tool()?, tool()?, tool()?, tool()?];
        let sidecar = Placement::per_agent(worker.clone());
        let plan = Execution::local()
            .tools(sidecar.clone())
            .place(&pins[1], sidecar)?
            .place(&pins[2], Placement::per_agent(worker.clone()))?
            .place(&pins[3], Placement::per_call(worker.clone()))?;
        let first = supervisor.prepare(&plan, &pins, &owner)?;
        let next = supervisor.prepare(&plan, &pins, &owner)?;
        let a = first.resolve(&pins[0])?;
        assert!(a.same_group(first.resolve(&pins[1])?));
        assert!(!a.same_group(first.resolve(&pins[2])?));
        assert!(!a.same_group(next.resolve(&pins[0])?));
        let fresh = first.resolve(&pins[3])?;
        assert_ne!(fresh.call_group(), fresh.call_group());
        assert!(first.resolve(&tool()?).is_err());
        assert!(supervisor.prepare(&plan, &pins[..3], &owner).is_err());
        assert!(plan.place(&pins[2], Placement::with_agent()).is_err());
        Ok(())
    }

    #[test]
    fn package_precedence_affinity_and_standalone_lifetimes() -> Result<()> {
        let worker = Worker::process();
        let supervisor = Supervisor::new().support(worker.clone());
        let cohort = supervisor.cohort();
        let caps = [
            Support::Worker(Scope::PerInstallation, worker.clone()),
            Support::Worker(Scope::PerCall, worker.clone()),
        ];
        let version = ComponentVersion::new("plugin", 1)?;
        let package = cohort.installation(
            ToolSource::new(SourceKind::Extension, "plugin", 1)?,
            version.clone(),
            caps.clone(),
        )?;
        let pins = [
            package.member(Member::Agent, version.clone(), caps.clone())?,
            package.member(Member::Standalone, version, caps)?,
        ];
        let plan = Execution::local()
            .tools(Placement::per_call(worker.clone()))
            .place(&package, Placement::per_installation(worker.clone()))?;
        let owner = session(&cohort, "s")?;
        let a = supervisor.prepare(&plan, &pins, &owner)?;
        let b = supervisor.prepare_standalone(&plan, &pins[1..], &cohort)?;
        assert!(a.resolve(&pins[0])?.same_group(&b[0]));
        let calls = Execution::local().extensions(Placement::per_call(worker.clone()));
        let call = supervisor.prepare_standalone(&calls, &pins[1..], &cohort)?;
        assert!(call[0].group().is_none() && call[0].resource_domain().is_none());
        let split = plan.place(&pins[1], Placement::per_installation(worker))?;
        assert!(supervisor.prepare(&split, &pins, &owner).is_err());
        assert!(supervisor
            .prepare_standalone(&split, &pins, &cohort)
            .is_err());
        Ok(())
    }

    #[test]
    fn groups_require_exact_capabilities_cohort_and_enclosing_process() -> Result<()> {
        assert!(Worker::threaded(0).is_err());
        let team = Worker::threaded(4)?;
        let supervisor = Supervisor::new()
            .support(team.clone())
            .support(Worker::process());
        let cohort = supervisor.cohort();
        let owner = session(&cohort, "s")?;
        let group = supervisor.component_group(&cohort, team.clone())?;
        let foreign = supervisor.component_group(&supervisor.cohort(), team.clone())?;
        let pins = [cohort.tool(
            ToolSource::trusted_host(),
            ComponentVersion::new("local", 1)?,
            [Support::Worker(Scope::Shared, team)],
        )?];
        let shared = Placement::shared(&group);
        let local = Execution::local().tools(shared.clone());
        let remote = Execution::per_session(Worker::process()).tools(shared);
        let prepared = supervisor.prepare(&local, &pins, &owner)?;
        assert_eq!(prepared.routes()[0].group(), Some(group.key()));
        assert!(supervisor.prepare(&remote, &pins, &owner).is_err());
        let wrong = Execution::local().tools(Placement::shared(&foreign));
        assert!(supervisor.prepare(&wrong, &pins, &owner).is_err());
        assert!(supervisor
            .prepare(&Execution::local(), &pins, &owner)
            .is_err());
        assert!(supervisor
            .agent_group(&cohort, Worker::process().threads(4)?)
            .is_err());
        Ok(())
    }

    #[test]
    fn aggregate_belongs_to_the_tree_not_the_spec() -> Result<()> {
        let limits: Resources = "tasks-max=5".parse()?;
        let supervisor = Supervisor::new().support(Worker::process());
        let cohort = supervisor.cohort();
        let owner = session(&cohort, "owner")?;
        assert!(Worker::threaded(2)?.resources(limits.clone()).is_err());
        assert!(supervisor
            .prepare(&Execution::local().resources(limits.clone()), &[], &owner)
            .is_err());
        let workloads = ResourceDomain::new("tasks-max=12".parse()?);
        let plan = Execution::per_session(Worker::process())
            .in_domain(workloads.clone())
            .resources(limits);
        let parent = supervisor.prepare(&plan, &[], &owner)?;
        let other = supervisor.prepare(&plan, &[], &owner)?;
        assert_ne!(parent.resource_domain(), other.resource_domain());
        assert_eq!(parent.resource_domain().unwrap().parent(), Some(&workloads));
        let grants = [parent.child_offers().next().unwrap().grant(None, 1)?];
        let child_owner = session(&cohort, "child")?;
        let child = parent
            .resolve_child(None, None, 1, &grants)?
            .prepare(&[], &child_owner)?;
        assert_eq!(parent.resource_domain(), child.resource_domain());
        Ok(())
    }

    #[test]
    fn child_selection_is_a_live_whole_key_and_inherits_the_actual_residence() -> Result<()> {
        let pin = HarnessExecutionPin {
            revision: "review".into(),
            digest: "a".repeat(64),
            binding_revision: 1,
        };
        let profile = InstalledProfile::new(ComponentVersion::new("locked", 1)?);
        let locked = Worker::sandboxed(SandboxProfile::Installed(profile));
        let supervisor = Supervisor::new()
            .support(Worker::process())
            .support(locked.clone());
        let cohort = supervisor.cohort();
        let options = Children::new(Child::WithParent)
            .offer("locked", Child::Own(locked.clone()))?
            .offer("plain", Child::Own(Worker::process()))?;
        let plan = Execution::local().children(options);
        let owner = session(&cohort, "a")?;
        let parent = supervisor.prepare(&plan, &[], &owner)?;
        let mut offers = parent.child_offers();
        let default = offers.next().unwrap().grant(Some(&pin), 7)?;
        let isolated = offers.next().unwrap().grant(Some(&pin), 7)?;
        let grants = [default, isolated];
        let select = |label, grants: &[ChildGrant<'_>]| {
            parent.resolve_child(Some(&pin), label, 7, grants).is_ok()
        };
        assert!(select(None, &grants));
        assert!(!select(None, &[isolated]));
        assert!(!select(Some("plain"), &grants));
        assert!(!select(None, &[default, default]));
        assert!(parent.resolve_child(Some(&pin), None, 8, &grants).is_err());
        let mut changed = pin.clone();
        changed.binding_revision += 1;
        assert!(parent
            .resolve_child(Some(&changed), None, 7, &grants)
            .is_err());

        let child_owner = session(&cohort, "b")?;
        let child = parent
            .resolve_child(Some(&pin), Some("locked"), 7, &grants)?
            .prepare(&[], &child_owner)?;
        assert!(child.resolve_child(Some(&pin), None, 7, &grants).is_err());
        assert!(!child.child_offers().any(|o| o.label() == Some("plain")));
        let inherit = child.child_offers().next().unwrap().grant(None, 8)?;
        let next_owner = session(&cohort, "c")?;
        let next = child
            .resolve_child(None, None, 8, &[inherit])?
            .prepare(&[], &next_owner)?;
        assert_eq!(next.worker(), Some(&locked));
        assert_eq!(next.group(), child.group());
        assert_ne!(next.agent(), child.agent());
        Ok(())
    }
}
