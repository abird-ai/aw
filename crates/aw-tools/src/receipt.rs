//! Compact model receipts from typed trusted facts. No execution, output
//! disclosure, owner delivery or clock occurs in this module.
use crate::{execution_ref::JobRef, toolset::ToolsetError};
use std::fmt::Write as _;

#[cfg(all(feature = "batch", feature = "durable"))]
use crate::filesystem::{
    job::{Lifecycle, NodeState, StopReason as JobStopReason},
    job_manager::{JobObservation, Snapshot},
    runner::ProcessTerminal,
};

/// An ACK is either an explicit decision to finish retention, or proof of an
/// observed prefix. Rendering this receipt does not perform either effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AckMode {
    Finish,
    Through(u64),
}

/// An optional model handoff hint; only the host knows whether a returned
/// reference is the same durable Job that should be resumed, never re-run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextAction {
    ObserveJob,
    ReadOrFinish,
    ReadOrCancel,
}

impl NextAction {
    #[cfg(all(feature = "batch", feature = "durable"))]
    fn hint(self) -> &'static str {
        match self {
            Self::ObserveJob => " next=jobs_get|jobs_read no-rerun",
            Self::ReadOrFinish => " next=jobs_read|jobs_ack",
            Self::ReadOrCancel => " next=jobs_read|jobs_cancel",
        }
    }
}

#[cfg(all(feature = "batch", feature = "durable"))]
pub fn render_observation(
    job: &JobObservation,
    next: Option<NextAction>,
    budget: usize,
) -> Result<String, ToolsetError> {
    let mut text = render_observation_facts(job, budget)?;
    append_observation_hints(&mut text, job, next, budget);
    Ok(text)
}

/// Hosts may need to add mandatory provenance or attribution before hints.
#[cfg(all(feature = "batch", feature = "durable"))]
pub fn render_observation_facts(
    job: &JobObservation,
    budget: usize,
) -> Result<String, ToolsetError> {
    let reference = &job.reference;
    let snapshot = &job.snapshot;
    let receipt = if reference.node().is_some() {
        let node = job
            .node
            .as_ref()
            .ok_or(ToolsetError::Invalid("missing Job node"))?;
        Receipt::NodeStatus {
            reference,
            tool: node.tool.name(),
            revision: node.revision,
            state: node.state,
            journal_unknown: node.journal_unknown,
            terminal: node.terminal,
        }
    } else {
        Receipt::JobStatus {
            reference,
            snapshot,
            terminal: job.node.as_ref().and_then(|n| n.terminal),
            next: None,
        }
    };
    let mut text = render_plain(receipt, budget)?;
    append_obligation(&mut text, job.outstanding, budget)?;
    Ok(text)
}

/// Append only complete optional fields. A transport can discard this suffix
/// if the fully decorated envelope still exceeds its serialized limit.
#[cfg(all(feature = "batch", feature = "durable"))]
pub fn append_observation_hints(
    text: &mut String,
    job: &JobObservation,
    next: Option<NextAction>,
    budget: usize,
) {
    let reference = &job.reference;
    let snapshot = &job.snapshot;
    // A terminal revision with an unknown effect cannot be Finished.
    let applicable = |action: &NextAction| match action {
        NextAction::ObserveJob => true,
        NextAction::ReadOrCancel => {
            reference.node().is_none() && snapshot.lifecycle == Lifecycle::Running
        }
        NextAction::ReadOrFinish => {
            let outcome = match &job.node {
                Some(node) => node.state.result().map(|status| status.primary),
                None => snapshot.summary.map(|(primary, _, _)| primary),
            };
            outcome.is_some_and(|p| p != crate::filesystem::status::Primary::Unknown)
        }
    };
    if let Some(next) = next.filter(|action| !snapshot.journal_unknown && applicable(action)) {
        let hint = next.hint();
        if text.len() + hint.len() <= budget {
            text.push_str(hint);
        }
    }
    if let Some(desc) = &job.description {
        let quoted = serde_json::to_string(desc.as_str()).expect("string");
        if text.len() + 6 + quoted.len() <= budget {
            write!(text, " desc={quoted}").expect("string");
        }
    }
}

#[cfg(all(feature = "batch", feature = "durable"))]
fn append_obligation(
    text: &mut String,
    pending: crate::filesystem::job_manager::OutputObligation,
    budget: usize,
) -> Result<(), ToolsetError> {
    if pending.pending_streams != 0 {
        write!(
            text,
            " unacked_bytes={} pending_streams={}",
            pending.unacked_bytes, pending.pending_streams
        )
        .expect("string");
    }
    if text.len() > budget {
        Err(ToolsetError::ResultLimit)
    } else {
        Ok(())
    }
}

#[cfg(all(feature = "batch", feature = "durable"))]
pub fn render_output_ack(
    reference: &JobRef,
    mode: AckMode,
    ack: crate::filesystem::job_manager::OutputAck,
    budget: usize,
) -> Result<String, ToolsetError> {
    let mut text = render_plain(
        Receipt::Ack {
            reference,
            mode,
            changed: ack.changed,
            released: ack.released,
        },
        budget,
    )?;
    append_obligation(&mut text, ack.outstanding, budget)?;
    Ok(text)
}

/// Only trusted, typed, already-authorized facts may become a model receipt.
/// Raw file pages, tool arguments and arbitrary prose are deliberately absent.
#[derive(Clone, Copy, Debug)]
pub enum Receipt<'a> {
    #[cfg(all(feature = "batch", feature = "durable"))]
    JobStatus {
        reference: &'a JobRef,
        snapshot: &'a Snapshot,
        terminal: Option<ProcessTerminal>,
        next: Option<NextAction>,
    },
    #[cfg(all(feature = "batch", feature = "durable"))]
    NodeStatus {
        reference: &'a JobRef,
        tool: &'a str,
        revision: u64,
        state: NodeState,
        journal_unknown: bool,
        terminal: Option<ProcessTerminal>,
    },
    /// Minimal durable continuation when a richer status cannot fit.
    Handoff {
        reference: &'a JobRef,
        revision: u64,
    },
    /// Idempotent cancellation-control result.
    Cancel {
        reference: &'a JobRef,
        revision: u64,
        changed: bool,
    },
    Ack {
        reference: &'a JobRef,
        mode: AckMode,
        changed: bool,
        released: bool,
    },
}

#[cfg(all(feature = "batch", feature = "durable"))]
fn append_terminal(content: &mut String, terminal: ProcessTerminal) {
    content.push(' ');
    terminal.append_exit_and_stop(content);
    write!(
        content,
        " out={} err={}",
        terminal.output.stdout.observed_bytes, terminal.output.stderr.observed_bytes
    )
    .expect("writing into a String never fails");
    if terminal.output.stdout.truncated {
        content.push_str(" out_truncated");
    }
    if terminal.output.stderr.truncated {
        content.push_str(" err_truncated");
    }
    if !terminal.output.complete() {
        content.push_str(" output_incomplete");
        for (name, stream) in [
            ("stdout", terminal.output.stdout),
            ("stderr", terminal.output.stderr),
        ] {
            if stream.exact_total().is_none() {
                write!(content, " {name}_drain_incomplete").expect("string");
            }
        }
    }
}

/// Build and check the factual body before any host-specific metadata is
/// appended. A whole status row must fit; never silently truncate its facts.
pub fn render_plain(receipt: Receipt<'_>, budget: usize) -> Result<String, ToolsetError> {
    let mut content = String::with_capacity(128.min(budget));
    match receipt {
        #[cfg(all(feature = "batch", feature = "durable"))]
        Receipt::JobStatus {
            reference,
            snapshot,
            terminal,
            next,
        } => {
            if reference.node().is_some() {
                return Err(ToolsetError::Invalid("Job status requires a root Job ref"));
            }
            if snapshot.label.is_empty()
                || snapshot.label.len() > 128
                || !snapshot.label.bytes().all(|c| c.is_ascii_graphic())
                || snapshot.finished > snapshot.total
                || snapshot.total == 0
            {
                return Err(ToolsetError::Invalid("invalid compact Job status"));
            }
            let state = if snapshot.journal_unknown {
                "unknown"
            } else {
                match (snapshot.lifecycle, snapshot.stop_reason) {
                    (Lifecycle::Running, _) => "running",
                    (Lifecycle::Cancelling, _) => "cancelling",
                    (Lifecycle::Revoking, _) => "revoking",
                    (Lifecycle::Terminal, Some(JobStopReason::Cancelled)) => "cancelled",
                    (Lifecycle::Terminal, Some(JobStopReason::Revoked)) => "revoked",
                    (Lifecycle::Terminal, None) => "settled",
                }
            };
            write!(
                content,
                "{reference} {} {state} rev={}",
                snapshot.label, snapshot.sequence
            )
            .expect("writing into a String never fails");
            if snapshot.total > 1 && snapshot.lifecycle != Lifecycle::Terminal {
                write!(content, " {}/{}", snapshot.finished, snapshot.total)
                    .expect("writing into a String never fails");
            }
            if terminal.is_some() && snapshot.lifecycle != Lifecycle::Terminal {
                return Err(ToolsetError::Invalid(
                    "process terminal facts require a terminal Job",
                ));
            }
            if snapshot.lifecycle == Lifecycle::Terminal {
                let outcome = snapshot
                    .summary
                    .map_or("unknown", |summary| summary.0.as_str());
                write!(content, " outcome={outcome}").expect("writing into a String never fails");
                if let Some((_, more, incomplete)) = snapshot.summary {
                    if more {
                        content.push_str(" more");
                    }
                    if incomplete {
                        content.push_str(" incomplete");
                    }
                }
            }
            if snapshot.journal_unknown {
                content.push_str(" journal=unknown");
            }
            if let Some(terminal) = terminal {
                append_terminal(&mut content, terminal);
            }
            if let Some(action) = next {
                content.push_str(action.hint());
            }
        }
        #[cfg(all(feature = "batch", feature = "durable"))]
        Receipt::NodeStatus {
            reference,
            tool,
            revision,
            state,
            journal_unknown,
            terminal,
        } => {
            if reference.node().is_none() {
                return Err(ToolsetError::Invalid("node status requires a node Job ref"));
            }
            if tool.is_empty() || tool.len() > 128 || !tool.bytes().all(|c| c.is_ascii_graphic()) {
                return Err(ToolsetError::Invalid("invalid Job node tool"));
            }
            if terminal.is_some() && !matches!(state, NodeState::Terminal { .. }) {
                return Err(ToolsetError::Invalid(
                    "process terminal facts require a settled node",
                ));
            }
            match state {
                NodeState::Pending => {
                    write!(content, "{reference} {tool} waiting rev={revision}")
                        .expect("writing into a String never fails");
                }
                NodeState::Claimed { .. } | NodeState::Running { .. } => {
                    write!(content, "{reference} {tool} running rev={revision}")
                        .expect("writing into a String never fails");
                }
                NodeState::Terminal { status, .. } => {
                    write!(
                        content,
                        "{reference} {tool} settled rev={revision} outcome={}",
                        status.primary.as_str()
                    )
                    .expect("writing into a String never fails");
                    if status.more {
                        content.push_str(" more");
                    }
                    if status.incomplete {
                        content.push_str(" incomplete");
                    }
                }
            }
            if journal_unknown {
                content.push_str(" journal=unknown");
            }
            if let Some(terminal) = terminal {
                append_terminal(&mut content, terminal);
            }
        }
        Receipt::Handoff {
            reference,
            revision,
        } => {
            if reference.node().is_some() {
                return Err(ToolsetError::Invalid("Job handoff requires a root Job ref"));
            }
            write!(
                content,
                "{reference} rev={revision} next=jobs_get|jobs_read no-rerun"
            )
            .expect("writing into a String never fails");
        }
        Receipt::Cancel {
            reference,
            revision,
            changed,
        } => {
            if reference.node().is_some() {
                return Err(ToolsetError::Invalid(
                    "Job cancellation requires a root Job ref",
                ));
            }
            write!(
                content,
                "{reference} rev={revision} cancel={}",
                if changed { "accepted" } else { "unchanged" }
            )
            .expect("writing into a String never fails");
        }
        Receipt::Ack {
            reference,
            mode,
            changed,
            released,
        } => {
            write!(
                content,
                "{reference} {} ack=",
                if changed { "ok" } else { "unchanged" }
            )
            .expect("writing into a String never fails");
            match mode {
                AckMode::Finish => content.push_str("all"),
                AckMode::Through(offset) => {
                    write!(content, "{offset}").expect("writing into a String never fails")
                }
            }
            write!(content, " released={released}").expect("writing into a String never fails");
        }
    }
    if content.len() > budget {
        return Err(ToolsetError::ResultLimit);
    }
    Ok(content)
}

#[cfg(all(feature = "batch", feature = "durable"))]
pub fn render_handoff(
    reference: &JobRef,
    snapshot: &Snapshot,
    terminal: Option<ProcessTerminal>,
    budget: usize,
) -> Result<String, ToolsetError> {
    match render_plain(
        Receipt::JobStatus {
            reference,
            snapshot,
            terminal,
            next: Some(NextAction::ObserveJob),
        },
        budget,
    ) {
        Ok(content) => Ok(content),
        Err(ToolsetError::ResultLimit) => render_plain(
            Receipt::Handoff {
                reference,
                revision: snapshot.sequence,
            },
            budget,
        ),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job_ref(value: &str) -> &'static JobRef {
        Box::leak(Box::new(JobRef::parse(value).unwrap()))
    }

    #[test]
    fn ack_is_a_bounded_factual_receipt_not_an_effect() {
        let finish = Receipt::Ack {
            reference: job_ref("j:7"),
            mode: AckMode::Finish,
            changed: true,
            released: false,
        };
        assert_eq!(
            render_plain(finish, 64).unwrap(),
            "j:7 ok ack=all released=false"
        );
        assert_eq!(render_plain(finish, 5), Err(ToolsetError::ResultLimit));
        assert_eq!(
            render_plain(
                Receipt::Ack {
                    reference: job_ref("j:7"),
                    mode: AckMode::Through(512),
                    changed: false,
                    released: true
                },
                64
            )
            .unwrap(),
            "j:7 unchanged ack=512 released=true"
        );
        assert!(JobRef::parse(
            "j:7
false"
        )
        .is_err());
    }

    #[test]
    fn cancellation_receipt_is_typed_idempotent_and_bounded() {
        let reference = job_ref("j:cancel-7");
        let changed = Receipt::Cancel {
            reference,
            revision: 9,
            changed: true,
        };
        assert_eq!(
            render_plain(changed, 128).unwrap(),
            "j:cancel-7 rev=9 cancel=accepted"
        );
        let replay = Receipt::Cancel {
            reference,
            revision: 9,
            changed: false,
        };
        assert_eq!(
            render_plain(replay, 128).unwrap(),
            "j:cancel-7 rev=9 cancel=unchanged"
        );
        assert_eq!(render_plain(changed, 8), Err(ToolsetError::ResultLimit));
    }

    #[cfg(all(feature = "durable", feature = "batch"))]
    #[test]
    fn handoff_falls_back_to_same_job_and_never_implies_rerun() {
        use crate::filesystem::{job::Lifecycle, job_manager::Snapshot, status::Primary};

        let reference = job_ref("j:handoff-7");
        let snapshot = Snapshot {
            id: "handoff-7".into(),
            label: "x".repeat(96),
            lifecycle: Lifecycle::Terminal,
            stop_reason: None,
            journal_unknown: false,
            sequence: 11,
            finished: 1,
            total: 1,
            summary: Some((Primary::Ok, false, false)),
            detail: None,
        };
        let minimal = render_plain(
            Receipt::Handoff {
                reference,
                revision: snapshot.sequence,
            },
            256,
        )
        .unwrap();
        let handoff = render_handoff(reference, &snapshot, None, minimal.len()).unwrap();
        assert_eq!(handoff, minimal);
        assert_eq!(
            handoff,
            "j:handoff-7 rev=11 next=jobs_get|jobs_read no-rerun"
        );
        assert_eq!(
            render_handoff(reference, &snapshot, None, minimal.len() - 1),
            Err(ToolsetError::ResultLimit)
        );
    }

    #[cfg(all(feature = "durable", feature = "batch"))]
    #[test]
    fn typed_process_terminal_and_handoff_are_factual_and_bounded() {
        use crate::filesystem::{
            batch::Status,
            job::{Lifecycle, NodeState},
            runner::{Occupancy, ProcessExit, ProcessOutputMeta, ProcessTerminal},
            status::Primary,
        };
        let terminal = ProcessTerminal {
            exit: ProcessExit::Code(1),
            stop: None,
            occupancy: Occupancy::Empty,
            cleanup: None,
            output: {
                use crate::filesystem::runner::{Drain, SinkState, StreamCapture};
                ProcessOutputMeta {
                    stdout: StreamCapture {
                        observed_bytes: 20_001,
                        drain: Drain::Eof,
                        sink: SinkState::Finished,
                        truncated: true,
                    },
                    stderr: StreamCapture {
                        observed_bytes: 732,
                        drain: Drain::Eof,
                        sink: SinkState::Finished,
                        truncated: false,
                    },
                }
            },
        };
        let snapshot = Snapshot {
            id: "job-7".into(),
            label: "bash".into(),
            lifecycle: Lifecycle::Terminal,
            stop_reason: None,
            journal_unknown: false,
            sequence: 4,
            finished: 1,
            total: 1,
            summary: Some((Primary::Fail, false, false)),
            detail: Some("not parsed exit=99999".into()),
        };
        let receipt = Receipt::JobStatus {
            reference: job_ref("j:7"),
            snapshot: &snapshot,
            terminal: Some(terminal),
            next: Some(NextAction::ObserveJob),
        };
        let expected =
            "j:7 bash settled rev=4 outcome=fail exit=1 out=20001 err=732 out_truncated next=jobs_get|jobs_read no-rerun";
        assert_eq!(render_plain(receipt, expected.len()).unwrap(), expected);
        assert_eq!(
            render_plain(receipt, expected.len() - 1),
            Err(ToolsetError::ResultLimit)
        );
        let ordinary = Receipt::JobStatus {
            reference: job_ref("j:7"),
            snapshot: &snapshot,
            terminal: Some(terminal),
            next: None,
        };
        assert!(!render_plain(ordinary, 200).unwrap().contains("next="));
        let stopped = ProcessTerminal {
            stop: Some(crate::execution_stop::StopRecord::stopped(
                crate::execution_stop::StopReason::Timeout,
            )),
            ..terminal
        };
        let stopped_receipt = Receipt::JobStatus {
            reference: job_ref("j:7"),
            snapshot: &snapshot,
            terminal: Some(stopped),
            next: None,
        };
        assert!(render_plain(stopped_receipt, 200)
            .unwrap()
            .contains(" stop=timeout "));
        let unknown_terminal = ProcessTerminal {
            exit: ProcessExit::Unknown,
            stop: None,
            occupancy: Occupancy::Unknown,
            cleanup: None,
            output: {
                use crate::filesystem::runner::{Drain, SinkState, StreamCapture};
                ProcessOutputMeta {
                    stdout: StreamCapture {
                        observed_bytes: 0,
                        drain: Drain::Unknown,
                        sink: SinkState::Finished,
                        truncated: false,
                    },
                    stderr: StreamCapture {
                        observed_bytes: 3,
                        drain: Drain::Unknown,
                        sink: SinkState::Finished,
                        truncated: true,
                    },
                }
            },
        };
        let node = Receipt::NodeStatus {
            reference: job_ref("j:7/n:2"),
            tool: "bash",
            revision: 4,
            state: NodeState::Terminal {
                sequence: 9,
                status: Status {
                    primary: Primary::Mixed,
                    more: true,
                    incomplete: true,
                },
            },
            journal_unknown: false,
            terminal: Some(unknown_terminal),
        };
        assert_eq!(render_plain(node, 512).unwrap(),
            "j:7/n:2 bash settled rev=4 outcome=mixed more incomplete exit=unknown occupancy=unknown out=0 err=3 err_truncated output_incomplete stdout_drain_incomplete stderr_drain_incomplete");
        let invalid = Receipt::NodeStatus {
            reference: job_ref("j:7/n:2"),
            tool: "bash",
            revision: 4,
            state: NodeState::Running { sequence: 10 },
            journal_unknown: false,
            terminal: Some(unknown_terminal),
        };
        assert!(render_plain(invalid, 512).is_err());
        let mut running = snapshot;
        running.lifecycle = Lifecycle::Running;
        assert!(render_plain(
            Receipt::JobStatus {
                reference: job_ref("j:7"),
                snapshot: &running,
                terminal: Some(terminal),
                next: None,
            },
            512
        )
        .is_err());
    }

    #[cfg(all(feature = "durable", feature = "batch"))]
    #[test]
    fn journal_unknown_receipts_cannot_imply_running_or_settled_execution() {
        use crate::filesystem::{job::Lifecycle, job::NodeState, job_manager::Snapshot};
        let snapshot = Snapshot {
            id: "unknown-1".into(),
            label: "bash".into(),
            lifecycle: Lifecycle::Running,
            stop_reason: None,
            journal_unknown: true,
            sequence: 3,
            finished: 0,
            total: 1,
            summary: None,
            detail: None,
        };
        assert_eq!(
            render_plain(
                Receipt::JobStatus {
                    reference: job_ref("j:unknown-1"),
                    snapshot: &snapshot,
                    terminal: None,
                    next: None,
                },
                512
            )
            .unwrap(),
            "j:unknown-1 bash unknown rev=3 journal=unknown"
        );
        assert_eq!(
            render_plain(
                Receipt::NodeStatus {
                    reference: job_ref("j:unknown-1/n:1"),
                    tool: "bash",
                    revision: 3,
                    state: NodeState::Running { sequence: 2 },
                    journal_unknown: true,
                    terminal: None,
                },
                512
            )
            .unwrap(),
            "j:unknown-1/n:1 bash running rev=3 journal=unknown"
        );
        assert_eq!(
            render_plain(
                Receipt::NodeStatus {
                    reference: job_ref("j:unknown-1/n:1"),
                    tool: "bash",
                    revision: 3,
                    state: NodeState::Pending,
                    journal_unknown: true,
                    terminal: None,
                },
                512
            )
            .unwrap(),
            "j:unknown-1/n:1 bash waiting rev=3 journal=unknown"
        );
    }

    #[cfg(all(feature = "durable", feature = "batch"))]
    #[test]
    fn graph_node_receipt_preserves_exact_typed_state() {
        use crate::filesystem::{batch::Status, job::NodeState, status::Primary};
        let show = |state| {
            render_plain(
                Receipt::NodeStatus {
                    reference: job_ref("j:7/n:2"),
                    tool: "bash",
                    revision: 9,
                    state,
                    journal_unknown: false,
                    terminal: None,
                },
                512,
            )
            .unwrap()
        };
        assert_eq!(show(NodeState::Pending), "j:7/n:2 bash waiting rev=9");
        assert_eq!(
            show(NodeState::Running { sequence: 3 }),
            "j:7/n:2 bash running rev=9"
        );
        let terminal = NodeState::Terminal {
            sequence: 4,
            status: Status {
                primary: Primary::Fail,
                more: true,
                incomplete: true,
            },
        };
        assert_eq!(
            show(terminal),
            "j:7/n:2 bash settled rev=9 outcome=fail more incomplete"
        );
        assert!(render_plain(
            Receipt::NodeStatus {
                reference: job_ref("j:7/n:2"),
                tool: "bash\nspoof",
                revision: 9,
                state: terminal,
                journal_unknown: false,
                terminal: None,
            },
            512
        )
        .is_err());
    }

    #[cfg(all(feature = "durable", feature = "batch"))]
    #[test]
    fn job_status_uses_original_snapshot_without_reclassifying_outcome() {
        use crate::filesystem::{
            job::{Lifecycle, StopReason as JobStopReason},
            status::Primary,
        };
        let mut snapshot = Snapshot {
            id: "job-7".into(),
            label: "bash".into(),
            lifecycle: Lifecycle::Running,
            stop_reason: None,
            journal_unknown: false,
            sequence: 3,
            finished: 0,
            total: 1,
            summary: None,
            detail: None,
        };
        let render = |snapshot: &Snapshot| {
            render_plain(
                Receipt::JobStatus {
                    reference: job_ref("j:7"),
                    snapshot,
                    terminal: None,
                    next: None,
                },
                512,
            )
            .unwrap()
        };
        assert_eq!(render(&snapshot), "j:7 bash running rev=3");
        snapshot.lifecycle = Lifecycle::Revoking;
        snapshot.stop_reason = Some(JobStopReason::Revoked);
        assert_eq!(render(&snapshot), "j:7 bash revoking rev=3");
        snapshot.lifecycle = Lifecycle::Terminal;
        snapshot.stop_reason = None;
        snapshot.sequence = 4;
        snapshot.finished = 1;
        snapshot.summary = Some((Primary::Mixed, true, true));
        assert_eq!(
            render(&snapshot),
            "j:7 bash settled rev=4 outcome=mixed more incomplete"
        );
        snapshot.summary = Some((Primary::Unknown, false, false));
        snapshot.stop_reason = Some(JobStopReason::Revoked);
        assert_eq!(render(&snapshot), "j:7 bash revoked rev=4 outcome=unknown");
        snapshot.stop_reason = Some(JobStopReason::Cancelled);
        assert_eq!(
            render(&snapshot),
            "j:7 bash cancelled rev=4 outcome=unknown"
        );
        snapshot.stop_reason = None;
        assert_eq!(render(&snapshot), "j:7 bash settled rev=4 outcome=unknown");
        snapshot.label = "bash\nspoof".into();
        assert!(render_plain(
            Receipt::JobStatus {
                reference: job_ref("j:7"),
                snapshot: &snapshot,
                terminal: None,
                next: None,
            },
            512
        )
        .is_err());
        snapshot.label = "bash".into();
        assert!(JobRef::parse("j:7\nspoof").is_err());
    }
}
