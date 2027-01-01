//! Trusted, finite, stateless Read callbacks. The Agent retains its Tool registry,
//! policy, journal and context. Only the pinned call, arguments and result budget
//! go to a worker. A process is not by itself a sandbox.

use super::{
    team::{self, Handler, Team},
    Placement, SandboxProfile, Scope, Worker, WorkerKind,
};
use aw_agent_core::{
    json,
    limits::bounded_json,
    resident,
    tool::{
        WeakToolBindingAuthority, MAX_TOOL_ARGUMENT_BYTES, MAX_TOOL_RESULT_BYTES,
        MIN_TOOL_RESULT_BYTES,
    },
    AgentBuilder, ComponentVersion, Error, Result, Tool, ToolContext, ToolDeclarationEvidence,
    ToolEffect, ToolFuture, ToolOutput, ToolSpec,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc};

struct Compute {
    spec: ToolSpec,
    version: ComponentVersion,
    declaration: ToolDeclarationEvidence,
    validate: fn(&Value) -> Result<()>,
    run: fn(&Value, usize) -> Result<ToolOutput>,
}

/// Install the same linked functions in the host and in the re-exec entry.
/// The host attests the code (including the validator) and executable; a
/// matching version is a compatibility check, not artifact authentication.
#[derive(Default)]
pub struct WorkerImage {
    tools: Vec<Arc<Compute>>,
}

impl WorkerImage {
    pub fn new() -> Self {
        Self::default()
    }

    /// `validate` is a synchronous, effect-free host declaration check. It must
    /// check the complete argument contract, also on revised proposals.
    pub fn tool(
        &mut self,
        spec: ToolSpec,
        version: ComponentVersion,
        validate: fn(&Value) -> Result<()>,
        run: fn(&Value, usize) -> Result<ToolOutput>,
    ) -> Result<()> {
        if spec.effect != ToolEffect::Read {
            return Err(Error::Denied("compute Tools must be ordinary Reads"));
        }
        if spec.name.is_empty() || !spec.parameters.is_object() {
            return Err(Error::Config("invalid compute Tool declaration".into()));
        }
        if self.find(&spec.name).is_some() {
            return Err(Error::Conflict("duplicate compute Tool in worker image"));
        }
        let declaration = ToolDeclarationEvidence::from_specs(std::slice::from_ref(&spec))?;
        self.tools.push(Arc::new(Compute {
            spec,
            version,
            declaration,
            validate,
            run,
        }));
        Ok(())
    }

    fn find(&self, name: &str) -> Option<&Arc<Compute>> {
        self.tools.iter().find(|tool| tool.spec.name == name)
    }

    fn installed(&self, name: &str) -> Result<&Arc<Compute>> {
        self.find(name)
            .ok_or(Error::Unavailable("compute Tool not installed"))
    }

    /// Freeze this image. Process placements require a trusted absolute path;
    /// direct and threaded placements do not use the executable.
    pub fn deploy(self, executable: impl Into<PathBuf>) -> Deployment {
        Deployment {
            image: Arc::new(self),
            executable: executable.into(),
        }
    }

    /// Dedicated child entry before application startup. Reserve stdin/stdout
    /// for the team and exit on return, including on failure.
    pub fn serve(self, sandboxed: bool) -> Result<()> {
        team::serve(sandboxed, Arc::new(self))
    }
}

/// A single immutable host image and its chosen re-exec target.
#[derive(Clone)]
pub struct Deployment {
    image: Arc<WorkerImage>,
    executable: PathBuf,
}

/// One started shared generation. Distribute clones, not just its placement.
#[derive(Clone)]
pub struct Ready {
    domain: Option<super::ResourceDomain>,
    image: Arc<WorkerImage>,
    placement: Placement,
    team: Team,
}

impl Ready {
    /// Collective accounting for this exact team generation.
    pub fn resource_domain(&self) -> Option<&super::ResourceDomain> {
        self.team.resource_domain()
    }
}

impl Deployment {
    /// Start once per explicit shared group. There is no implicit pool or restart.
    pub async fn start_shared(&self, placement: &Placement) -> Result<Ready> {
        if placement.scope() != Scope::Shared {
            return Err(Error::Denied("expected shared component placement"));
        }
        self.start(placement, None).await
    }

    async fn start(
        &self,
        placement: &Placement,
        domain: Option<&super::ResourceDomain>,
    ) -> Result<Ready> {
        let worker = placement
            .worker()
            .ok_or(Error::Denied("missing compute worker"))?;
        let team = self.launch(worker, domain).await?;
        Ok(Ready {
            domain: domain.cloned(),
            image: self.image.clone(),
            placement: placement.clone(),
            team,
        })
    }

    async fn launch(
        &self,
        worker: &Worker,
        domain: Option<&super::ResourceDomain>,
    ) -> Result<Team> {
        Team::start_in(worker, &self.executable, self.image.clone(), domain).await
    }

    /// Open one binding scope for this builder. Reuse it for all its compute Tools.
    pub fn agent(&self, builder: AgentBuilder) -> AgentTools<'_> {
        AgentTools {
            deployment: self,
            builder,
            groups: Vec::new(),
        }
    }
}

/// Per-Agent teams cannot be exported or attached to another builder.
pub struct AgentTools<'a> {
    deployment: &'a Deployment,
    builder: AgentBuilder,
    groups: Vec<Ready>,
}

impl AgentTools<'_> {
    fn group(&self, placement: &Placement) -> Option<&Team> {
        self.groups
            .iter()
            .find(|ready| ready.placement.same_group(placement))
            .map(|ready| &ready.team)
    }

    /// Attach a generation before binding any Tools placed in that shared group.
    pub fn shared(mut self, ready: Ready) -> Result<Self> {
        if ready.placement.scope() != Scope::Shared
            || !Arc::ptr_eq(&ready.image, &self.deployment.image)
        {
            return Err(Error::Denied("incompatible shared compute worker"));
        }
        if self.group(&ready.placement).is_some() {
            return Err(Error::Conflict("shared compute group already attached"));
        }
        self.groups.push(ready);
        Ok(self)
    }

    /// Bind the exact preflighted route using the pinned image entry.
    pub async fn bind_route(self, name: &str, route: &super::Resolved<'_>) -> Result<Self> {
        let compute = self.deployment.image.installed(name)?;
        if route.binding().version() != &compute.version
            || *route.binding().source() != aw_agent_core::ToolSource::trusted_host()
            || route.binding().installation().is_some()
        {
            return Err(Error::Denied(
                "compute binding does not match the frozen image",
            ));
        }
        let bound = self
            .bind_in(name, route.placement(), route.resource_domain())
            .await?;
        route.install(bound.builder.tool_binding_authority().downgrade())?;
        Ok(bound)
    }

    /// Host selection from the frozen image, never a model-supplied selector.
    /// Register the exact native pin without changing the builder's grants.
    pub async fn bind(self, name: &str, placement: &Placement) -> Result<Self> {
        self.bind_in(name, placement, None).await
    }

    async fn bind_in(
        mut self,
        name: &str,
        placement: &Placement,
        domain: Option<&super::ResourceDomain>,
    ) -> Result<Self> {
        if self
            .groups
            .iter()
            .any(|ready| ready.placement.same_group(placement) && ready.domain.as_ref() != domain)
        {
            return Err(Error::Denied("component resource domain mismatch"));
        }
        let compute = self.deployment.image.installed(name)?.clone();
        let remote = match placement.scope() {
            Scope::WithAgent => None,
            Scope::PerInstallation => {
                return Err(Error::Denied(
                    "native compute Tool has no package installation",
                ));
            }
            Scope::PerCall => {
                let worker = placement
                    .worker()
                    .ok_or(Error::Denied("missing compute worker"))?;
                // No eager probe or worker for a per-call binding.
                if worker.kind() != WorkerKind::Threaded
                    && !self.deployment.executable.is_absolute()
                {
                    return Err(Error::Denied("component worker requires an absolute path"));
                }
                if worker.kind() == WorkerKind::SandboxedProcess
                    && (!cfg!(target_os = "linux")
                        || worker.profile() != Some(&SandboxProfile::Compute))
                {
                    return Err(Error::Denied("unsupported component sandbox"));
                }
                Some(Remote::PerCall(self.deployment.clone(), worker.clone()))
            }
            Scope::PerAgent | Scope::Shared => {
                let team = if let Some(team) = self.group(placement) {
                    team.clone()
                } else if placement.scope() == Scope::PerAgent {
                    let ready = self.deployment.start(placement, domain).await?;
                    let team = ready.team.clone();
                    self.groups.push(ready);
                    team
                } else {
                    return Err(Error::Denied("shared compute generation not attached"));
                };
                Some(if placement.scope() == Scope::PerAgent {
                    Remote::PerAgent(team)
                } else {
                    Remote::Shared(team)
                })
            }
        };
        let version = compute.version.clone();
        let tool = BoundTool {
            domain: domain.cloned(),
            compute,
            remote,
            authority: self.builder.tool_binding_authority().downgrade(),
        };
        self.builder = self.builder.versioned_tool(Arc::new(tool), version);
        Ok(self)
    }

    pub fn finish(self) -> AgentBuilder {
        self.builder
    }
}

enum Remote {
    PerAgent(Team),
    Shared(Team),
    PerCall(Deployment, Worker),
}

struct BoundTool {
    domain: Option<super::ResourceDomain>,
    compute: Arc<Compute>,
    remote: Option<Remote>,
    authority: WeakToolBindingAuthority,
}

impl Tool for BoundTool {
    fn check_resource_domain(&self, domain: Option<&super::ResourceDomain>) -> Result<()> {
        if matches!(self.remote, Some(Remote::PerAgent(_) | Remote::PerCall(..)))
            && self.domain.as_ref() != domain
        {
            return Err(Error::Denied("private Tool resource domain mismatch"));
        }
        Ok(())
    }

    fn agent_private(&self) -> bool {
        matches!(self.remote, Some(Remote::PerAgent(_)))
            || (self.domain.is_some() && matches!(self.remote, Some(Remote::PerCall(..))))
    }

    fn read_component(&self) -> Option<&dyn resident::ReadComponent> {
        self.remote
            .as_ref()
            .map(|_| self as &dyn resident::ReadComponent)
    }

    fn worker_binding(&self) -> Option<resident::WorkerBinding> {
        if self.remote.is_some() {
            return None;
        }
        Some(resident::WorkerBinding {
            implementation: COMPUTE.into(),
            config: serde_json::to_value(self.compute.target()).ok()?,
        })
    }

    fn spec(&self) -> ToolSpec {
        self.compute.spec.clone()
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        (self.compute.validate)(arguments)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        match &self.remote {
            None => self.compute.execute(ctx, arguments),
            Some(remote) => Box::pin(self.handoff(remote, ctx, arguments, None)),
        }
    }
}

// One lease for validation (including revisions) and dispatch. A rejected
// batch drops even a fresh process without ever invoking its callback.
struct Prepared {
    tool: BoundTool,
    check: resident::Disclosure,
    team: Team,
}

impl resident::ReadComponent for BoundTool {
    fn prepare(
        &self,
        check: resident::Disclosure,
    ) -> aw_agent_core::JournalFuture<'_, Arc<dyn resident::PreparedRead>> {
        Box::pin(async move {
            check.revalidate()?;
            let team = match self.remote.as_ref().ok_or(INVALID)? {
                Remote::PerAgent(team) | Remote::Shared(team) => team.clone(),
                Remote::PerCall(deployment, worker) => {
                    deployment.launch(worker, self.domain.as_ref()).await?
                }
            };
            Ok(Arc::new(Prepared {
                tool: BoundTool {
                    domain: self.domain.clone(),
                    compute: self.compute.clone(),
                    authority: self.authority.clone(),
                    remote: None,
                },
                check,
                team,
            }) as Arc<dyn resident::PreparedRead>)
        })
    }
}

impl resident::PreparedRead for Prepared {
    fn validate<'a>(&'a self, arguments: &'a Value) -> aw_agent_core::JournalFuture<'a, bool> {
        Box::pin(async move {
            let request = self.tool.compute.request(arguments, None)?;
            let check = self.check.clone();
            let reply = self
                .team
                .submit(&request, Some(Box::new(move || check.revalidate())))
                .await?;
            self.check.revalidate()?;
            match reply.as_slice() {
                [0] => Ok(false),
                [1] => Ok(true),
                _ => Err(INVALID),
            }
        })
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.tool
                .handoff(
                    &Remote::Shared(self.team.clone()),
                    ctx,
                    arguments,
                    Some(&self.check),
                )
                .await
        })
    }
}

impl BoundTool {
    fn budget(ctx: &ToolContext) -> Result<usize> {
        ctx.check_cancellation()?;
        if ctx.effect != ToolEffect::Read {
            return Err(Error::Denied("compute Tool effect changed"));
        }
        ctx.result_budget(MAX_TOOL_RESULT_BYTES)
    }

    async fn handoff(
        &self,
        remote: &Remote,
        ctx: ToolContext,
        arguments: &Value,
        prepared: Option<&resident::Disclosure>,
    ) -> Result<ToolOutput> {
        let budget = Self::budget(&ctx)?;
        // Keep the issuing Agent's live snapshot on this side of the queue.
        let authority = self.authority.upgrade()?;
        let binding = authority.permitted_binding(&ctx.actor, &self.compute.spec.name)?;
        // Capture first, then recheck the disclosure: a revoke/regrant
        // cannot replace the grant pinned during argument validation.
        if let Some(check) = prepared {
            check.revalidate()?;
        }
        if binding.source != ctx.source
            || binding.effect != ctx.effect
            || binding.claim_route.is_some()
        {
            return Err(Error::Denied("compute Tool binding changed"));
        }
        let request = self.compute.request(arguments, Some(budget))?;
        let recheck = || {
            ctx.authorize_peer_tool(&binding)?;
            authority.revalidate(&ctx.actor, &binding)
        };
        let dispatch = async {
            let fresh;
            let team = match remote {
                Remote::PerAgent(team) | Remote::Shared(team) => team,
                Remote::PerCall(deployment, worker) => {
                    fresh = deployment.launch(worker, self.domain.as_ref()).await?;
                    &fresh
                }
            };
            let entry = {
                let (ctx, authority, binding) = (ctx.clone(), authority.clone(), binding.clone());
                Box::new(move || {
                    ctx.authorize_peer_tool(&binding)?;
                    authority.revalidate(&ctx.actor, &binding)
                })
            };
            let reply = team.submit(&request, Some(entry)).await?;
            recheck()?;
            let output: ToolOutput = serde_json::from_slice(&reply).map_err(|_| INVALID)?;
            output.validate_with_limit(budget)?;
            Ok(output)
        };
        tokio::select! {
            biased;
            _ = ctx.cancelled() => Err(Error::Cancelled),
            _ = authority.wait_until_not_live(&ctx.actor, &binding) => {
                Err(Error::Denied("compute Tool grant revoked"))
            }
            result = dispatch => result,
        }
    }
}

const INVALID: Error = Error::Protocol("invalid compute Tool frame");
const MAX_HEADER: usize = 1024;

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Target<'a> {
    name: &'a str,
    revision: &'a str,
    contract: u32,
    declaration: ToolDeclarationEvidence,
}

impl Compute {
    fn target(&self) -> Target<'_> {
        Target {
            name: &self.spec.name,
            revision: self.version.implementation_revision(),
            contract: self.version.contract_version(),
            declaration: self.declaration,
        }
    }

    fn request(&self, arguments: &Value, budget: Option<usize>) -> Result<Vec<u8>> {
        // Separate compact header so the original bounded, duplicate-safe object
        // reader sees exactly the argument bytes, with no extra nesting level.
        let mut bytes = bounded_json(&(self.target(), budget), MAX_HEADER).map_err(|_| INVALID)?;
        bytes.push(b'\n');
        serde_json::to_writer(&mut bytes, arguments).map_err(|_| INVALID)?;
        Ok(bytes)
    }
}

const COMPUTE: &str = "aw.compute.v1";

impl resident::WorkerImage for WorkerImage {
    fn tool(
        &self,
        definition: &resident::WorkerTool,
        _port: Arc<dyn resident::EffectPort>,
    ) -> Result<Arc<dyn Tool>> {
        let compute = self.installed(&definition.spec.name)?;
        if definition.implementation != COMPUTE
            || serde_json::to_value(compute.target()).map_err(|_| INVALID)? != definition.config
        {
            return Err(Error::Denied("resident compute Tool pin changed"));
        }
        Ok(compute.clone())
    }
}

impl Tool for Compute {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        (self.validate)(arguments)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move { (self.run)(arguments, BoundTool::budget(&ctx)?) })
    }
}

impl Handler for WorkerImage {
    fn call(&self, request: &[u8]) -> Result<Vec<u8>> {
        let split = request
            .iter()
            .take(MAX_HEADER + 1)
            .position(|&b| b == b'\n')
            .ok_or(INVALID)?;
        let (target, budget): (Target<'_>, Option<usize>) =
            serde_json::from_slice(&request[..split]).map_err(|_| INVALID)?;
        let compute = self.installed(target.name)?;
        if compute.target() != target {
            return Err(Error::Denied("compute Tool pin or declaration changed"));
        }
        let arguments = json::object(
            &request[split + 1..],
            MAX_TOOL_ARGUMENT_BYTES,
            json::MAX_DEPTH,
        )?;
        let Some(budget) = budget else {
            return Ok(vec![u8::from((compute.validate)(&arguments).is_ok())]);
        };
        if !(MIN_TOOL_RESULT_BYTES..=MAX_TOOL_RESULT_BYTES).contains(&budget) {
            return Err(INVALID);
        }
        (compute.validate)(&arguments)?;
        let output = (compute.run)(&arguments, budget)?;
        output.validate()?;
        serde_json::to_vec(&output.bounded(budget)?).map_err(|_| INVALID)
    }
}
