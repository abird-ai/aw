//! Resolve against a single exposed admission. The host owns all grant checks.
use super::*;
use crate::{
    budget::{RawPageBytes, SerializedResultBytes},
    execution_ref::JobRef,
};

/// One retained finite result or stream. Raw page and serialized result
/// budgets remain independent; the original ToolContext supplies the latter.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobRead<'a> {
    pub reference: &'a str,
    /// None selects the Job's natural result; Graph roots expose Result only.
    pub view: Option<OutputStream>,
    pub position: OutputPosition,
    /// Raw bytes, bounded by the original runtime's Job profile.
    pub limit: Option<usize>,
    pub encoding: JobReadEncoding,
    pub wait_ms: u64,
}
impl<'a> FiniteJobRead<'a> {
    pub fn new(reference: &'a str) -> Self {
        Self {
            reference,
            view: None,
            position: OutputPosition::Absolute(0),
            limit: None,
            encoding: JobReadEncoding::Text,
            wait_ms: 0,
        }
    }
}

#[cfg(feature = "job-wire")]
impl<'a> TryFrom<aw_control::job_contracts::JobParams<'a>> for FiniteJobRead<'a> {
    type Error = crate::toolset::ToolsetError;
    fn try_from(params: aw_control::job_contracts::JobParams<'a>) -> Result<Self, Self::Error> {
        use crate::toolset::ToolsetError::Invalid;
        use aw_control::job_contracts::{Encoding, JobParams, JobView, Offset};
        let JobParams::Read {
            reference,
            view,
            offset,
            encoding,
            wait_ms,
            limit,
            filter: None,
            cursor: None,
        } = params
        else {
            return Err(Invalid("expected finite Job read"));
        };
        let view = match view {
            None => None,
            Some(JobView::Stdout) => Some(OutputStream::Stdout),
            Some(JobView::Stderr) => Some(OutputStream::Stderr),
            Some(JobView::Result) => Some(OutputStream::Result),
            _ => {
                return Err(Invalid(
                    "Agent history fields are invalid for finite Job output",
                ))
            }
        };
        let position = match offset.unwrap_or(Offset::Absolute(0)) {
            Offset::Absolute(n) => OutputPosition::Absolute(n),
            Offset::Signed(n) if n < 0 && wait_ms != 0 => {
                return Err(Invalid(
                    "negative-offset jobs_read is an immediate tail snapshot",
                ))
            }
            Offset::Signed(n) if n < 0 => OutputPosition::Tail(n.unsigned_abs()),
            Offset::Signed(n) => OutputPosition::Absolute(n as u64),
        };
        let encoding = match encoding {
            Encoding::Base64 => JobReadEncoding::Base64,
            Encoding::Text => JobReadEncoding::Text,
        };
        Ok(Self {
            reference,
            view,
            position,
            encoding,
            wait_ms,
            limit,
        })
    }
}

/// The host chooses how an omitted view on an explicit shell node is interpreted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellNodeDefault {
    Result,
    Stdout,
}
pub enum ReadTarget<'a> {
    Stream(RetainedStream<'a>),
    Graph(GraphResult<'a>),
}

struct Admission<'a> {
    manager: &'a JobManager,
    id: &'a str,
    plans: Arc<[NodePlan]>,
}
impl Admission<'_> {
    fn inspect<R>(&self, f: impl FnOnce(&ManagedJob) -> Result<R, Error>) -> Result<R, Error> {
        self.manager.with_exposed(self.id, |job| {
            if !Arc::ptr_eq(&self.plans, &job.plans) {
                return Err(Error::ReplayMismatch);
            }
            f(job)
        })?
    }

    #[cfg(feature = "async")]
    async fn wait(&self, ready: impl Fn() -> Result<bool, Error>) -> Result<(), Error> {
        let mut changes = self.inspect(|job| Ok(job.change.subscribe()))?;
        loop {
            changes.borrow_and_update();
            if ready()? {
                return Ok(());
            }
            changes.changed().await.map_err(|_| Error::NotFound)?;
        }
    }
}

pub struct GraphResult<'a>(Admission<'a>);
impl GraphResult<'_> {
    /// None if the full result exceeds the limit. Synthesized output earns no raw credit.
    pub fn render(&self, max_bytes: usize) -> Result<Option<String>, Error> {
        self.0
            .manager
            .render_graph_result_for(self.0.id, max_bytes, Some(&self.0.plans))
    }

    #[cfg(feature = "async")]
    pub async fn wait(&self) -> Result<(), Error> {
        self.0
            .wait(|| {
                self.0.inspect(|job| {
                    Ok(job.job.journal_ambiguous() || job.job.lifecycle() == Lifecycle::Terminal)
                })
            })
            .await
    }
}

pub struct RetainedStream<'a> {
    admission: Admission<'a>,
    coordinate: usize,
    stream: OutputStream,
}

impl JobManager {
    pub fn resolve_read<'a>(
        &'a self,
        reference: &'a JobRef,
        view: Option<OutputStream>,
        shell: ShellNodeDefault,
    ) -> Result<ReadTarget<'a>, Error> {
        let node = reference
            .node()
            .map(|n| usize::try_from(n.get()).map_err(|_| Error::InvalidPlans))
            .transpose()?;
        self.resolve_read_parts(reference.job().as_str(), node, view, shell)
    }

    /// For hosts that have already resolved a routed reference to local parts.
    pub fn resolve_read_parts<'a>(
        &'a self,
        id: &'a str,
        node: Option<usize>,
        view: Option<OutputStream>,
        shell: ShellNodeDefault,
    ) -> Result<ReadTarget<'a>, Error> {
        self.with_exposed(id, |job| {
            let kind = job.projection_kind.ok_or(Error::InvalidPlans)?;
            let admission = Admission {
                manager: self,
                id,
                plans: job.plans.clone(),
            };
            if kind == FiniteJobKind::Graph && node.is_none() {
                if view.is_some_and(|v| v != OutputStream::Result) {
                    return Err(Error::InvalidOutput);
                }
                return Ok(ReadTarget::Graph(GraphResult(admission)));
            }
            let coordinate = node.unwrap_or(1);
            let plan = job
                .plans
                .get(coordinate.checked_sub(1).ok_or(Error::InvalidPlans)?)
                .ok_or(Error::InvalidPlans)?;
            let pipe = plan.tool().is_shell();
            let stream = match view {
                Some(OutputStream::Stdout | OutputStream::Stderr) if !pipe => {
                    return Err(Error::InvalidOutput)
                }
                Some(v) => v,
                None if pipe && (node.is_none() || shell == ShellNodeDefault::Stdout) => {
                    OutputStream::Stdout
                }
                None => OutputStream::Result,
            };
            Ok(ReadTarget::Stream(RetainedStream {
                admission,
                coordinate,
                stream,
            }))
        })?
    }
}

impl<'a> RetainedStream<'a> {
    pub fn coordinate(&self) -> usize {
        self.coordinate
    }
    pub fn stream(&self) -> OutputStream {
        self.stream
    }

    /// An invalidation is not a byte. A terminal node may never have attached a spool.
    pub fn ready(&self, offset: u64) -> Result<bool, Error> {
        self.admission.inspect(|job| {
            if let Some(output) = job.outputs.get(&(self.coordinate, self.stream)) {
                let output = output.lock().map_err(|_| Error::Poisoned)?;
                let summary = output.spool.summary();
                if output.released
                    || output.writer_finished
                    || output.spool.output_failed()
                    || summary.truncated
                    || summary.retained_bytes > offset
                {
                    return Ok(true);
                }
            }
            if matches!(
                job.job.state(self.coordinate),
                Some(NodeState::Terminal { .. })
            ) {
                return Ok(true);
            }
            if job.job.journal_ambiguous() {
                return Err(Error::ReplayUnknown);
            }
            Ok(job.job.lifecycle() == Lifecycle::Terminal)
        })
    }

    /// Cancel by dropping. Race the host grant, cancellation and deadline externally.
    #[cfg(feature = "async")]
    pub async fn wait_for(&self, offset: u64) -> Result<(), Error> {
        self.admission.wait(|| self.ready(offset)).await
    }

    pub fn stage(
        &self,
        owner: OutputOwner,
        position: OutputPosition,
        limit: RawPageBytes,
    ) -> Result<StagedPage<'a>, Error> {
        let (page, range) = self.stage_range(owner, position, limit)?;
        Ok(StagedPage {
            manager: self.admission.manager,
            id: self.admission.id,
            page,
            range,
        })
    }

    /// Lower-level binary projection and independent consumer enrollment. No credit.
    pub fn stage_range(
        &self,
        owner: OutputOwner,
        position: OutputPosition,
        limit: RawPageBytes,
    ) -> Result<(OutputPage, StagedOutputRange), Error> {
        let output = self.admission.inspect(|job| {
            job.outputs
                .get(&(self.coordinate, self.stream))
                .cloned()
                .ok_or(Error::OutputMissing)
        })?;
        JobManager::stage_range(
            output,
            self.coordinate,
            self.stream,
            owner,
            position,
            limit.get(),
        )
    }
}

/// Metadata independent of the selected prefix. Only the chunk supplies continuation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputFacts {
    pub offset: u64,
    pub observed_bytes: u64,
    pub retained_bytes: u64,
    pub writer_finished: bool,
    pub truncated: bool,
    pub source: OutputSource,
}
impl OutputFacts {
    pub fn capture(&self) -> Option<StreamCapture> {
        match self.source {
            OutputSource::Pipe(capture) => Some(capture),
            _ => None,
        }
    }
    pub fn exact_total(&self) -> Option<u64> {
        match self.source {
            OutputSource::Materialized if self.writer_finished => Some(self.observed_bytes),
            _ => self.capture()?.exact_total(),
        }
    }
}
impl OutputPage {
    pub fn facts(&self) -> OutputFacts {
        OutputFacts {
            offset: self.offset,
            observed_bytes: self.observed_bytes,
            retained_bytes: self.retained_bytes,
            writer_finished: self.writer_finished,
            truncated: self.truncated,
            source: self.source,
        }
    }
}

#[must_use = "dropping the staged page grants no delivery credit"]
pub struct StagedPage<'a> {
    manager: &'a JobManager,
    id: &'a str,
    page: OutputPage,
    range: StagedOutputRange,
}
impl<'a> StagedPage<'a> {
    fn pending<T>(self, (value, represented): (T, usize)) -> PendingDelivery<'a, T> {
        PendingDelivery {
            manager: self.manager,
            id: self.id,
            range: self.range,
            represented,
            value,
        }
    }
    /// Pure probes must represent the supplied chunk exactly. Return None only for size,
    /// monotone over partial prefixes. The complete page is always probed first.
    pub fn fit<T, E>(
        self,
        encoding: JobReadEncoding,
        mut project: impl FnMut(&OutputFacts, OutputChunk<'_>) -> Result<Option<T>, E>,
    ) -> Result<Option<PendingDelivery<'a, T>>, E> {
        let facts = self.page.facts();
        let fit = self.page.fit(encoding, |chunk| project(&facts, chunk))?;
        Ok(fit.map(|v| self.pending(v)))
    }
    /// The standard compact Tool representation, retaining its optimized one-pass fit.
    pub fn render(
        self,
        encoding: JobReadEncoding,
        budget: SerializedResultBytes,
    ) -> Result<PendingDelivery<'a, String>, &'static str> {
        let rendered = self.page.render(encoding, budget)?;
        Ok(self.pending(rendered))
    }
}

#[must_use = "commit under the final publication grant or drop without credit"]
pub struct PendingDelivery<'a, T> {
    manager: &'a JobManager,
    id: &'a str,
    range: StagedOutputRange,
    represented: usize,
    value: T,
}
impl<T> PendingDelivery<'_, T> {
    /// Credit only the original contiguous range. Does not ACK or release output.
    pub fn commit(self) -> Result<T, Error> {
        self.manager
            .credit_staged_output(self.id, self.range, self.represented)?;
        Ok(self.value)
    }
}
