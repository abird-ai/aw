use super::*;
use crate::job_host::{FiniteCancelIntent, FiniteJobProvenance, FiniteSendIntent};
use aw_agent_core::{control::AgentSessionController, PrincipalId, ToolEffect, ToolSource};
use aw_control::{
    job_contracts::payload::{AckBoundary, AckNodeRequest},
    FiniteRef, ProcessInput, ReadStreamRequest, StreamEncoding, StreamPage, StreamReadPage,
};
use aw_tools::filesystem::job_manager::{
    ConsumerOutputNode, Error as OutputError, JobManager, OutputAck, StagedOutputRange,
};

const UNAVAILABLE: Error = Error::Denied("finite Job control is unavailable");

/// The original publisher's exact jobs_cancel binding, held for one host call.
pub struct FiniteCancelGrant<'a>(FiniteControlGrant<'a>);

/// One original jobs_ack grant. Credited delivery also captures jobs_read.
pub struct FiniteAckGrant<'a>(FiniteControlGrant<'a>);

/// A finite sender also needs the independent, non-model process.input permission.
pub struct FiniteSendGrant<'a> {
    control: FiniteControlGrant<'a>,
    input: ToolCapabilitySnapshot,
}

struct FiniteControlGrant<'a> {
    route: &'a AgentListHost,
    runtime: Arc<JobRuntime>,
    actor: &'a PrincipalId,
    binding: ToolBindingSnapshot,
}

struct PublishedJob<'a> {
    host: Arc<JobHost>,
    id: String,
    root: &'a str,
    node: Option<usize>,
}

impl AgentListHost {
    fn finite_control_grant<'a>(
        &'a self,
        authority: &ToolBindingAuthority,
        actor: &'a PrincipalId,
        site: &str,
        tool: &str,
    ) -> Result<FiniteControlGrant<'a>> {
        self.require_original_tools(authority)?;
        self.check()?;
        let runtime = self.runtime()?;
        let binding = authority.permitted_binding(actor, tool)?;
        if binding.source != ToolSource::trusted_host()
            || binding.effect != ToolEffect::Control
            || binding.claim_route.is_some()
            || binding.execution_site != site
        {
            return Err(UNAVAILABLE);
        }
        Ok(FiniteControlGrant {
            route: self,
            runtime,
            actor,
            binding,
        })
    }

    pub fn finite_cancel_grant<'a>(
        &'a self,
        authority: &ToolBindingAuthority,
        actor: &'a PrincipalId,
        site: &str,
    ) -> Result<FiniteCancelGrant<'a>> {
        self.finite_control_grant(authority, actor, site, "jobs_cancel")
            .map(FiniteCancelGrant)
    }

    pub fn finite_ack_grant<'a>(
        &'a self,
        authority: &ToolBindingAuthority,
        actor: &'a PrincipalId,
        site: &str,
    ) -> Result<FiniteAckGrant<'a>> {
        self.finite_control_grant(authority, actor, site, "jobs_ack")
            .map(FiniteAckGrant)
    }

    pub fn finite_send_grant<'a>(
        &'a self,
        authority: &ToolBindingAuthority,
        actor: &'a PrincipalId,
        site: &str,
    ) -> Result<FiniteSendGrant<'a>> {
        let control = self.finite_control_grant(authority, actor, site, "jobs_send")?;
        let input = input_capability(authority, actor)?;
        Ok(FiniteSendGrant { control, input })
    }
}

impl FiniteControlGrant<'_> {
    fn published<'r>(
        &self,
        reference: &'r FiniteRef,
        verify: impl FnOnce(&FiniteJobProvenance) -> Result<()>,
    ) -> Result<PublishedJob<'r>> {
        let target = reference.as_str();
        let root = reference.root_ref();
        let host = self.route.host()?;
        let (id, node) = host.resolve_job_ref(target).map_err(|_| UNAVAILABLE)?;
        let provenance = host.finite_job_provenance(&id).map_err(|_| UNAVAILABLE)?;
        if provenance.canonical_job_ref != root
            || provenance.initiating_actor != self.actor.as_str()
        {
            return Err(UNAVAILABLE);
        }
        verify(&provenance)?;
        Ok(PublishedJob {
            host,
            id,
            root,
            node,
        })
    }

    fn with_publisher<T>(
        &self,
        job: &PublishedJob<'_>,
        commit: impl FnOnce(&State) -> Result<T>,
    ) -> Result<T> {
        let router = self.route.router.upgrade().ok_or(UNAVAILABLE)?;
        let _registration = self.route.registration.try_current()?;
        let state = self.runtime.try_state()?;
        self.route.check_namespace(&state)?;
        let _router = self
            .runtime
            .agent_jobs
            .try_registration_guard(self.route.epoch, &router)?;
        if !job
            .host
            .is_list_publication(self.route.binding(), self.route.epoch, job.root)?
        {
            return Err(UNAVAILABLE);
        }
        commit(&state)
    }
}

impl FiniteCancelGrant<'_> {
    /// For comparison with an earlier offer, not authority to cancel.
    pub fn binding(&self) -> &ToolBindingSnapshot {
        &self.0.binding
    }

    /// Authenticate the publication before entering the original Actor and ToolPolicy
    /// fences. The Store holds current writer and Control through the native intent.
    pub fn cancel<T>(
        self,
        reference: &FiniteRef,
        controller: &AgentSessionController,
        verify: impl FnOnce(&FiniteJobProvenance) -> Result<()>,
        record: impl FnOnce(FiniteCancelIntent<'_>) -> Result<T>,
    ) -> Result<T> {
        if reference.is_node() {
            return Err(UNAVAILABLE);
        }
        let control = self.0;
        let job = control.published(reference, verify)?;
        control
            .runtime
            .authority
            .with_revalidated_binding(control.actor, &control.binding, || {
                controller.with_bound_tool_commit(
                    control.actor,
                    control.route.binding(),
                    &control.binding,
                    || {
                        control.with_publisher(&job, |state| {
                            job.host
                                .with_cancel_intent(&job.id, state.runners.get(&job.id), record)
                        })
                    },
                )
            })
    }
}

impl FiniteSendGrant<'_> {
    /// Discovery needs a granted interactive producer, even before a Job exists.
    /// Source-backed shells support only foreground execution without stdin.
    pub fn has_interactive_producer(&self, controller: &AgentSessionController) -> bool {
        let runtime = &self.control.runtime;
        runtime.shells.node_tools().into_iter().any(|tool| {
            runtime
                .shells
                .get(tool)
                .is_some_and(|shell| !shell.source_backed() && shell.revalidate().is_ok())
                && runtime
                    .authority
                    .permitted_binding(self.control.actor, tool.name())
                    .is_ok_and(|producer| {
                        producer.source == ToolSource::trusted_host()
                            && producer.effect == ToolEffect::Process
                            && producer.claim_route.is_none()
                            && self
                                .with_authority(controller, &producer, || Ok(()))
                                .is_ok()
                    })
        })
    }

    /// Reserve the real stdin endpoint before entering any authority fences. Only
    /// the synchronous FIFO handoff runs inside them; its writer reply is owned.
    pub async fn send<T>(
        self,
        reference: &FiniteRef,
        input: &ProcessInput,
        controller: &AgentSessionController,
        stop: &CancellationToken,
        verify: impl FnOnce(&FiniteJobProvenance) -> Result<()>,
        record: impl FnOnce(FiniteSendIntent<'_>) -> Result<T>,
    ) -> Result<T> {
        let control = &self.control;
        let job = control.published(reference, verify)?;
        let kind = job
            .host
            .manager()
            .finite_kind(&job.id)
            .map_err(|_| UNAVAILABLE)?;
        let coordinate = match (kind, job.node) {
            (FiniteJobKind::Process, None) => 1,
            (FiniteJobKind::Graph, Some(node)) => node,
            _ => {
                return Err(Error::Denied(
                    "Process input requires a Process root or an interactive Graph node",
                ))
            }
        };
        let bytes = match input {
            ProcessInput::Text { text } if text.len() <= aw_control::MAX_TEXT_BYTES => {
                Some(text.as_bytes().to_vec())
            }
            ProcessInput::Text { .. } => return Err(Error::Limit("jobs_send input exceeds 64KiB")),
            ProcessInput::Eof {} => None,
        };
        let prepared = tokio::select! {
            biased;
            _ = stop.cancelled() => return Err(Error::Cancelled),
            ready = job.host.prepare_send_control_with(control.actor, &job.id, coordinate, bytes,
                |producer| self.with_authority(controller, producer, || Ok(())),
            ) => ready?,
        };
        prepared.check(control.actor)?;
        let producer = prepared.binding.clone();
        self.with_authority(controller, &producer, || {
            control.with_publisher(&job, |_| {
                let (outcome, _control) = prepared.with_intent(record)?;
                Ok(outcome)
            })
        })
    }

    fn with_authority<T>(
        &self,
        controller: &AgentSessionController,
        producer: &ToolBindingSnapshot,
        apply: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let control = &self.control;
        let bindings = [&control.binding, producer];
        control.runtime.authority.with_revalidated_authority(
            control.actor,
            &bindings,
            &[&self.input],
            || {
                controller.with_bound_tool_commits(
                    control.actor,
                    control.route.binding(),
                    &bindings,
                    apply,
                )
            },
        )
    }
}

/// A staged bounded page, still private until the Store authorizes its exact consumer.
pub struct FiniteDeliveryIntent<'a> {
    manager: &'a JobManager,
    id: &'a str,
    projected: Result<(StreamReadPage, StagedOutputRange)>,
}

impl FiniteDeliveryIntent<'_> {
    pub fn deliver(self, scope: [u8; 32]) -> Result<StreamPage> {
        self.commit(scope, |page| {
            page.into_text()
                .map_err(|_| Error::Protocol("expected finite text page"))
        })
    }

    pub fn deliver_page(self, scope: [u8; 32]) -> Result<StreamReadPage> {
        self.commit(scope, Ok)
    }

    fn commit<P>(
        self,
        scope: [u8; 32],
        select: impl FnOnce(StreamReadPage) -> Result<P>,
    ) -> Result<P> {
        let (page, range) = self.projected?;
        let bytes = page.raw_len();
        let page = select(page)?;
        self.manager
            .deliver_output_to_consumer(self.id, range, scope, bytes)
            .map_err(|error| match error {
                OutputError::Capacity => Error::Limit("finite stream consumer limit reached"),
                OutputError::InvalidOutput => {
                    Error::Conflict("delivery must include the next contiguous consumer offset")
                }
                OutputError::Busy | OutputError::ReplayUnknown => {
                    Error::Conflict("finite output transition is unavailable")
                }
                _ => UNAVAILABLE,
            })?;
        Ok(page)
    }
}

/// One verified exact node; the Store supplies its authenticated consumer scope
/// only for the original operation's fresh synchronous commit.
pub struct FiniteAckIntent<'a> {
    manager: &'a JobManager,
    id: &'a str,
    node: ConsumerOutputNode,
    boundary: AckBoundary,
}

impl FiniteAckIntent<'_> {
    pub fn commit(self, scope: [u8; 32]) -> Result<OutputAck> {
        let effect = match self.boundary {
            AckBoundary::Through { stream, through } => self.manager.acknowledge_consumer_output(
                self.id,
                &self.node,
                crate::finite_job_read::output_stream(stream),
                scope,
                through.get(),
            ),
            AckBoundary::Finish {} => self
                .manager
                .finish_consumer_output(self.id, &self.node, scope),
        };
        match effect {
            Ok(fact) | Err(OutputError::OutputAckCommitted(fact)) => Ok(fact),
            Err(OutputError::Busy | OutputError::ReplayUnknown) => Err(Error::Conflict(
                "finite output transition or terminal state unavailable",
            )),
            Err(OutputError::Poisoned) => Err(Error::Transport(
                "finite output owner unavailable; inspect the original operation",
            )),
            Err(_) => Err(Error::Denied(
                "finite output is outside the consumer's enrolled streams or delivered prefix",
            )),
        }
    }
}

impl FiniteAckGrant<'_> {
    fn with_output_authority<T>(
        &self,
        job: &PublishedJob<'_>,
        controller: &AgentSessionController,
        producers: &[ToolBindingSnapshot],
        reader: Option<&ToolBindingSnapshot>,
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let control = &self.0;
        let bindings: Vec<_> = std::iter::once(&control.binding)
            .chain(reader)
            .chain(producers)
            .collect();
        control
            .runtime
            .authority
            .with_revalidated_bindings(control.actor, &bindings, || {
                controller.with_bound_tool_commits(
                    control.actor,
                    control.route.binding(),
                    &bindings,
                    || control.with_publisher(job, |_| commit()),
                )
            })
    }

    pub fn deliver(
        self,
        request: &ReadStreamRequest,
        controller: &AgentSessionController,
        verify: impl Fn(&FiniteJobProvenance) -> Result<()>,
        release: impl FnOnce(FiniteDeliveryIntent<'_>) -> Result<StreamPage>,
    ) -> Result<StreamPage> {
        self.deliver_page(request, StreamEncoding::Text, controller, verify, release)
    }

    /// Stage the requested representation before the caller acquires its original Store fence.
    pub fn deliver_page<P>(
        self,
        request: &ReadStreamRequest,
        encoding: StreamEncoding,
        controller: &AgentSessionController,
        verify: impl Fn(&FiniteJobProvenance) -> Result<()>,
        release: impl FnOnce(FiniteDeliveryIntent<'_>) -> Result<P>,
    ) -> Result<P> {
        if !request.target.is_node() {
            return Err(Error::Protocol(
                "credited delivery requires an exact finite node",
            ));
        }
        request
            .params_with_encoding(encoding)
            .map_err(|_| Error::Limit("invalid finite stream page size"))?;
        let control = &self.0;
        let reader = control
            .route
            .finite_stream_grant(&control.runtime.authority, control.actor)?;
        let job = control.published(&request.target, &verify)?;
        let producers = job.host.capture_payload_bindings(control.actor, &job.id)?;
        // Stage the exact response after preflight. No range, page error, enrollment
        // or credit is released until all original authorities are checked again.
        self.with_output_authority(&job, controller, &producers, Some(&reader), || Ok(()))?;
        let projected = control
            .route
            .project_stream(&job.host, &job.id, job.node, request, encoding);
        let provenance = job
            .host
            .finite_job_provenance(&job.id)
            .map_err(|_| UNAVAILABLE)?;
        if !job.host.payload_authorized(control.actor, &job.id) {
            return Err(UNAVAILABLE);
        }
        verify(&provenance)?;
        self.with_output_authority(&job, controller, &producers, Some(&reader), || {
            release(FiniteDeliveryIntent {
                manager: job.host.manager(),
                id: &job.id,
                projected,
            })
        })
    }

    pub fn ack<T>(
        self,
        request: &AckNodeRequest,
        controller: &AgentSessionController,
        verify: impl FnOnce(&FiniteJobProvenance) -> Result<()>,
        record: impl FnOnce(FiniteAckIntent<'_>) -> Result<T>,
    ) -> Result<T> {
        let control = &self.0;
        let job = control.published(&request.node, verify)?;
        let coordinate = job
            .node
            .ok_or(Error::Protocol("finite ACK requires an exact node"))?;
        let node = job
            .host
            .manager()
            .consumer_output_node(&job.id, coordinate)
            .map_err(|_| UNAVAILABLE)?;
        let producers = job.host.capture_payload_bindings(control.actor, &job.id)?;
        self.with_output_authority(&job, controller, &producers, None, || {
            record(FiniteAckIntent {
                manager: job.host.manager(),
                id: &job.id,
                node,
                boundary: request.boundary,
            })
        })
    }
}
