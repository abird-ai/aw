//! Typed Jobs Get request and the original finite status owner.

use crate::{
    finite_job_ack::append_finite_provenance,
    finite_job_read::conditional_snapshot,
    job_host::JobHost,
    job_runtime::{JobPayloadRead, JobRuntime},
    Error, Result,
};
use aw_agent_core::{AuthoredReadRequest, ToolContext, ToolOutput};
use aw_tools::filesystem::job_manager::{
    Error as JobError, FiniteDetails, FiniteJobKind, FiniteObservation, FiniteRules, JobManager,
    MAX_COMPACT_JOB_STATUS_BYTES,
};
use std::sync::Arc;

/// Native jobs_get. Agent and Turn share the Agent revision. Durable
/// source Jobs support immediate status only through this typed request.
#[derive(Clone, Copy, Debug)]
pub struct JobsGet<'a> {
    pub reference: &'a str,
    /// Observed owner revision. Without it a positive finite wait
    /// selects root/node settlement instead.
    pub revision: Option<u64>,
    pub wait_ms: u64,
    /// Combined raw stdout/stderr bytes. None uses the host default; zero
    /// requests metadata only. Status tails never confer delivery credit.
    pub tail: Option<usize>,
}

/// Existing finite-only entry point uses the same request.
pub use JobsGet as FiniteJobGet;

impl<'a> JobsGet<'a> {
    pub fn new(reference: &'a str) -> Self {
        Self {
            reference,
            revision: None,
            wait_ms: 0,
            tail: None,
        }
    }
}

impl AuthoredReadRequest for JobsGet<'_> {
    const TOOL_NAME: &'static str = "jobs_get";

    fn into_arguments(self) -> Result<serde_json::Value> {
        let mut args =
            serde_json::json!({"ref": crate::jobs_tools::job_reference(self.reference)?});
        if let Some(revision) = self.revision {
            args["rev"] = revision.into();
        }
        if self.wait_ms != 0 {
            args["wait_ms"] = self.wait_ms.into();
        }
        if let Some(tail) = self.tail {
            args["tail"] = tail.into();
        }
        Ok(args)
    }
}

/// Native-only observation, not part of the portable Job snapshot.
pub type InspectedJob = JobInspection<FiniteDetails>;

#[doc(hidden)]
pub type WorkspaceJob = JobInspection<FiniteRules>;

#[doc(hidden)]
pub struct JobInspection<D> {
    pub root: aw_control::FiniteJobView,
    pub details: Option<D>,
}

impl crate::job_runtime::AgentListHost {
    /// Read metadata from the original published root. Subscribe before reading
    /// so a transition cannot be lost between the comparison and the wait.
    pub fn finite_job_status(
        &self,
        authority: &aw_agent_core::tool::ToolBindingAuthority,
        reference: &aw_control::FiniteRef,
        subscribe: bool,
        verify: impl FnOnce(&crate::job_host::FiniteJobProvenance) -> Result<()>,
    ) -> Result<(
        aw_control::FiniteJobView,
        Option<tokio::sync::watch::Receiver<u64>>,
    )> {
        let (job, changes) = self.observe_status(authority, reference, verify, |manager, id| {
            manager.observe_finite_with_details(id, subscribe, None)
        })?;
        Ok((job.root, changes))
    }

    /// The trusted host must verify the original owner and Store publication.
    pub fn inspect_finite_job(
        &self,
        authority: &aw_agent_core::tool::ToolBindingAuthority,
        reference: &aw_control::FiniteRef,
        owner: (&str, &str),
        verify: impl FnOnce(&crate::job_host::FiniteJobProvenance) -> Result<()>,
    ) -> Result<InspectedJob> {
        self.observe_status(authority, reference, verify, |manager, id| {
            manager.observe_finite_with_details(id, false, Some(owner))
        })
        .map(|(job, _)| job)
    }

    #[doc(hidden)]
    pub fn inspect_workspace_job(
        &self,
        authority: &aw_agent_core::tool::ToolBindingAuthority,
        reference: &aw_control::FiniteRef,
        owner: (&str, &str),
        verify: impl FnOnce(&crate::job_host::FiniteJobProvenance) -> Result<()>,
    ) -> Result<WorkspaceJob> {
        self.observe_status(authority, reference, verify, |manager, id| {
            manager.observe_finite_with_rules(id, false, Some(owner))
        })
        .map(|(job, _)| job)
    }

    fn observe_status<D>(
        &self,
        authority: &aw_agent_core::tool::ToolBindingAuthority,
        reference: &aw_control::FiniteRef,
        verify: impl FnOnce(&crate::job_host::FiniteJobProvenance) -> Result<()>,
        observe: impl FnOnce(
            &JobManager,
            &str,
        ) -> std::result::Result<(FiniteObservation, Option<D>), JobError>,
    ) -> Result<(JobInspection<D>, Option<tokio::sync::watch::Receiver<u64>>)> {
        const UNAVAILABLE: Error = Error::Denied("finite Job is unavailable");
        self.require_original_tools(authority)?;
        if reference.is_node() {
            return Err(UNAVAILABLE);
        }
        let host = self.host()?;
        self.check_publication(reference.as_str())?;
        let (_, id) = reference.as_str().rsplit_once("/j:").ok_or(UNAVAILABLE)?;
        let (observed, details) = observe(host.manager(), id).map_err(|_| UNAVAILABLE)?;
        let provenance = host.provenance_for_task(id, &observed.task)?;
        if provenance.canonical_job_ref != reference.as_str() {
            return Err(UNAVAILABLE);
        }
        let snapshot = observed.snapshot;
        let job = aw_control::FiniteJobView {
            job_ref: reference.clone(),
            kind: observed.kind,
            state: snapshot.status(),
            settled: snapshot.is_known_terminal(),
            finished: u32::try_from(snapshot.finished)
                .map_err(|_| Error::Protocol("invalid finished Job count"))?,
            total: u32::try_from(snapshot.total)
                .map_err(|_| Error::Protocol("invalid Job node count"))?,
        };
        verify(&provenance)?;
        self.check()?;
        Ok((JobInspection { root: job, details }, observed.changes))
    }
}

impl JobRuntime {
    /// Observe under the original admitted context or explicit trusted host
    /// operation. Requires the independent exact jobs_get Read grant; optional
    /// Process tails also require jobs_read and the original producer proof.
    /// This neither admits an outer Tool nor acknowledges retained output.
    pub async fn get_finite(
        &self,
        ctx: &ToolContext,
        request: FiniteJobGet<'_>,
    ) -> Result<ToolOutput> {
        let host = self.host_for(ctx)?;
        self.get_finite_with_host(ctx, &host, request).await
    }

    // Preserve the host captured before the model adapter awaits Agent routing.
    pub(crate) async fn get_finite_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: FiniteJobGet<'_>,
    ) -> Result<ToolOutput> {
        let FiniteJobGet {
            reference,
            revision,
            wait_ms,
            tail,
        } = request;
        crate::jobs_tools::job_reference(reference)?;
        if revision == Some(0) {
            return Err(Error::Denied("invalid Job revision"));
        }
        let profile = self.job_profile();
        if wait_ms > profile.get_wait_max_ms {
            return Err(Error::Denied(
                "jobs_get wait_ms exceeds configured Job wait ceiling",
            ));
        }
        if tail.is_some_and(|tail| tail > profile.get_tail_max) {
            return Err(Error::Denied(
                "jobs_get tail exceeds configured combined-byte ceiling",
            ));
        }
        let budget = ctx.result_budget(self.result_limit())?;
        let status = self.status_read(ctx, host)?;
        let (id, node) = host.resolve_job_ref(reference)?;
        let kind = host
            .manager()
            .finite_kind(&id)
            .map_err(|_| Error::Denied("Job kind unavailable"))?;
        // Capture both exact grants before waiting. A later regrant must not
        // reopen this observation, including its optional payload projection.
        let tail = StatusTail::prepare(self, ctx, host, &id, node, kind, tail)?;
        status.check_current()?;
        use crate::wait::Wait;
        let reason = if revision.is_some() {
            Wait::Revision
        } else {
            Wait::Settlement
        };
        reason
            .during(
                ctx,
                conditional_snapshot(host, &id, node, revision, wait_ms, ctx),
            )
            .await?;
        status.check()?;
        let reference = host.job_ref(&id, node)?;
        let observed = host
            .manager()
            .observe_job(&reference)
            .map_err(|_| Error::Denied("Job status is unavailable"))?;
        let mut content = aw_tools::receipt::render_observation_facts(&observed, budget)
            .map_err(|_| Error::Limit("Job status exceeds result budget"))?;
        append_finite_provenance(host, &id, budget, &mut content)?;
        // A description must not crowd out the tail marker on a narrow get.
        let hint_budget = if matches!(tail, StatusTail::None) {
            budget
        } else {
            budget.saturating_sub("\ntail=budget".len())
        };
        aw_tools::receipt::append_observation_hints(&mut content, &observed, None, hint_budget);
        // Keep optional bytes local until status and tail share the original
        // Actor's final authority check. Producer proof remains preflight.
        let metadata_len = content.len();
        let payload = if metadata_len > hint_budget && !tail.is_explicit() {
            None
        } else {
            tail.append(host, &id, budget, &mut content)?
        };
        match status.check_delivery(payload) {
            Err(Error::Denied(_)) if payload.is_some() && !tail.is_explicit() => {
                content.truncate(metadata_len);
                content.push_str("\ntail=denied");
                // A default tail may be omitted, but mandatory status authority
                // and its original namespace must still be current.
                status.check_delivery(None)?;
            }
            result => result?,
        }
        let output = ToolOutput::text(content);
        output.validate_with_limit(budget)?;
        Ok(output)
    }
}

pub(crate) fn render_node_status(host: &JobHost, id: &str, coordinate: usize) -> Result<String> {
    let reference = host.job_ref(id, Some(coordinate))?;
    let status = host
        .manager()
        .exposed_node_status(id, coordinate)
        .map_err(|err| match err {
            JobError::NotFound | JobError::NotExposed | JobError::InvalidPlans => {
                Error::Denied("Job node is unavailable")
            }
            _ => Error::Protocol("invalid exposed Job node status"),
        })?;
    aw_tools::receipt::render_plain(
        aw_tools::receipt::Receipt::NodeStatus {
            reference: &reference,
            tool: status.tool.name(),
            revision: status.revision,
            state: status.state,
            journal_unknown: status.journal_unknown,
            terminal: status.terminal,
        },
        MAX_COMPACT_JOB_STATUS_BYTES,
    )
    .map_err(|_| Error::Protocol("cannot render typed compact node status"))
}

/// A Graph root projects status, never a concatenation of node logs.
fn process_tail_coordinate(
    manager: &JobManager,
    id: &str,
    node: Option<usize>,
    kind: FiniteJobKind,
) -> Result<Option<usize>> {
    match node {
        Some(coordinate) => match manager.exposed_node_status(id, coordinate) {
            Ok(status) if status.tool.is_shell() => Ok(Some(coordinate)),
            Ok(_) | Err(JobError::InvalidPlans) => Ok(None),
            Err(_) => Err(Error::Denied("Job plan unavailable")),
        },
        None if kind == FiniteJobKind::Process => Ok(Some(1)),
        None => Ok(None),
    }
}

enum StatusTail<'a> {
    None,
    Denied,
    Read {
        read: JobPayloadRead<'a>,
        coordinate: usize,
        limit: usize,
        explicit: bool,
    },
}

impl<'a> StatusTail<'a> {
    fn prepare(
        runtime: &'a JobRuntime,
        ctx: &'a ToolContext,
        host: &Arc<JobHost>,
        id: &'a str,
        node: Option<usize>,
        kind: FiniteJobKind,
        requested: Option<usize>,
    ) -> Result<Self> {
        let limit = requested.unwrap_or(runtime.job_profile().get_tail_default);
        if limit == 0 {
            return Ok(Self::None);
        }
        let Some(coordinate) = process_tail_coordinate(host.manager(), id, node, kind)? else {
            return if requested.is_some() {
                Err(Error::Denied(
                    "tail is supported only by Process Job streams",
                ))
            } else {
                Ok(Self::None)
            };
        };
        match runtime
            .read_grant(ctx, host)
            .and_then(|grant| grant.into_finite(id))
        {
            Ok(read) => Ok(Self::Read {
                read,
                coordinate,
                limit,
                explicit: requested.is_some(),
            }),
            Err(Error::Denied(_)) if requested.is_none() => Ok(Self::Denied),
            Err(Error::Denied(_)) => {
                Err(Error::Denied("Job output tail is not currently authorized"))
            }
            Err(error) => Err(error),
        }
    }

    fn is_explicit(&self) -> bool {
        matches!(self, Self::Read { explicit: true, .. })
    }

    fn append(
        &self,
        host: &JobHost,
        id: &str,
        budget: usize,
        content: &mut String,
    ) -> Result<Option<&JobPayloadRead<'a>>> {
        let Self::Read {
            read,
            coordinate,
            limit,
            explicit,
        } = self
        else {
            if matches!(self, Self::Denied) {
                content.push_str("\ntail=denied");
            }
            return Ok(None);
        };
        if !tail_authorized(read, *explicit)? {
            content.push_str("\ntail=denied");
            return Ok(None);
        }
        // Lossy UTF-8 can expand threefold. Reserve status and markers first.
        let capacity = budget.saturating_sub(content.len().saturating_add(160)) / 3;
        let take = (*limit).min(capacity);
        if take == 0 {
            content.push_str("\ntail=budget");
            return Ok(Some(read));
        }
        let owner = host
            .manager()
            .job_output_owner(id)
            .map_err(|_| Error::Denied("Job output owner unavailable"))?;
        let output = host
            .manager()
            .process_tail_for_owner(id, *coordinate, owner, take);
        // Keep bytes local until the original Actor/producer grant recheck.
        let mut projected = String::new();
        match output {
            Ok((stdout, stderr)) => {
                for (stream, page) in [("stdout", stdout), ("stderr", stderr)] {
                    if let Some(page) = page {
                        let end = page.offset + page.bytes.len() as u64;
                        projected.push_str(&format!(
                            "\n{stream} [{}..{}]{}:\n",
                            page.offset,
                            end,
                            if page.exact_total().is_some() {
                                " eof"
                            } else if page.writer_finished {
                                " drain_incomplete"
                            } else {
                                ""
                            }
                        ));
                        projected.push_str(&String::from_utf8_lossy(&page.bytes));
                    }
                }
            }
            Err(aw_tools::filesystem::job_manager::Error::OutputReleased) => {
                projected.push_str("\ntail=released");
            }
            Err(aw_tools::filesystem::job_manager::Error::OutputMissing) => {
                projected.push_str("\ntail=unavailable");
            }
            Err(_) => return Err(Error::Denied("Job output tail unavailable")),
        }
        if take < *limit {
            projected.push_str("\ntail=capped");
        }
        if !tail_authorized(read, *explicit)? {
            content.push_str("\ntail=denied");
            return Ok(None);
        }
        if content.len().saturating_add(projected.len()) > budget {
            return Err(Error::Limit("Job status and tail exceed result budget"));
        }
        content.push_str(&projected);
        Ok(Some(read))
    }
}

fn tail_authorized(read: &JobPayloadRead<'_>, explicit: bool) -> Result<bool> {
    match read.check() {
        Ok(()) => Ok(true),
        Err(Error::Denied(_)) if !explicit => Ok(false),
        Err(Error::Denied(_)) => Err(Error::Denied("Job output tail revoked before delivery")),
        Err(error) => Err(error),
    }
}
