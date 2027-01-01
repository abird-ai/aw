//! Shared Process facts for Graph-owned ShellNodes.
//!
//! Hosts retain launch policy while the shared Process runtime owns the OS
//! lifetime and reports only these bounded facts to the common Job runtime,
//! which owns status classification. Output truncation is observability only;
//! incomplete reader/drain state is an independent `Status::incomplete` fact
//! and never erases an otherwise known physical/semantic process outcome.
use super::status::{Primary, Status};
pub use crate::execution_stop::Cleanup;
use crate::execution_stop::{StopReason, StopRecord};
use std::fmt::{self, Write as _};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Occupancy {
    Empty,
    Live,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessExit {
    Code(i32),
    /// Signal that ended the waited process. This is physical exit evidence,
    /// not a claim about who sent it or why.
    Signal(i32),
    /// Exit/stop/reattachment could not be proven.
    Unknown,
}

impl fmt::Display for ProcessExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Code(code) => code.fmt(f),
            Self::Signal(signal) => write!(f, "signal:{signal}"),
            Self::Unknown => f.write_str("unknown"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drain {
    Eof,
    CutShort,
    ReadError,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SinkState {
    NotAttached,
    Finished,
    Failed,
    #[default]
    Unknown,
}

/// Observed bytes need not have reached a sink; a full sink need not prevent EOF.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamCapture {
    pub observed_bytes: u64,
    pub drain: Drain,
    pub sink: SinkState,
    pub truncated: bool,
}

impl StreamCapture {
    pub const fn exact_total(self) -> Option<u64> {
        match self.drain {
            Drain::Eof => Some(self.observed_bytes),
            _ => None,
        }
    }
    pub const fn complete(self) -> bool {
        matches!(self.drain, Drain::Eof)
            && matches!(self.sink, SinkState::NotAttached | SinkState::Finished)
    }
    pub const fn failed(self) -> bool {
        matches!(self.drain, Drain::ReadError) || matches!(self.sink, SinkState::Failed)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessOutputMeta {
    pub stdout: StreamCapture,
    pub stderr: StreamCapture,
}

impl ProcessOutputMeta {
    pub const fn complete(&self) -> bool {
        self.stdout.complete() && self.stderr.complete()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessTerminal {
    pub exit: ProcessExit,
    /// Semantic request with reconciled command evidence.
    pub stop: Option<StopRecord>,
    pub cleanup: Option<Cleanup>,
    /// Live contained work observed before final cleanup.
    pub occupancy: Occupancy,
    pub output: ProcessOutputMeta,
}

impl ProcessTerminal {
    pub const fn stop_reason(self) -> Option<StopReason> {
        match self.stop {
            Some(record) => record.terminal_reason(),
            None => None,
        }
    }

    pub fn status(self) -> Status {
        let primary = if self.stop_reason().is_some() {
            Primary::Fail
        } else {
            match self.exit {
                ProcessExit::Code(0) => Primary::Ok,
                ProcessExit::Code(_) | ProcessExit::Signal(_) => Primary::Fail,
                ProcessExit::Unknown => Primary::Unknown,
            }
        };
        Status {
            primary,
            // Retained stdout/stderr truncation is observability only.
            more: false,
            incomplete: !self.output.complete()
                || matches!(self.cleanup, Some(Cleanup::Failed | Cleanup::Unknown))
                || self.stop.is_some_and(|record| {
                    record.evidence == crate::execution_stop::StopEvidence::Unknown
                }),
        }
    }

    /// A shell promises to finish its work, not just exit its leader.
    pub fn shell_status(self) -> Status {
        let mut status = self.status();
        if status.primary == Primary::Ok
            && (self.occupancy == Occupancy::Live
                || self.cleanup == Some(Cleanup::Failed)
                || self.output.stdout.failed()
                || self.output.stderr.failed())
        {
            status.primary = Primary::Fail;
        }
        status
    }

    pub(crate) fn append_exit_and_stop(&self, content: &mut String) {
        write!(content, "exit={}", self.exit).expect("String write");
        if let Some(reason) = self.stop_reason() {
            write!(content, " stop={}", reason.as_str()).expect("String write");
        } else if let Some(reason) = self.stop.and_then(|record| record.reason) {
            write!(content, " requested={}", reason.as_str()).expect("String write");
        }
        match self.occupancy {
            Occupancy::Empty => {}
            Occupancy::Live => content.push_str(" occupancy=live"),
            Occupancy::Unknown => content.push_str(" occupancy=unknown"),
        }
        match self.cleanup {
            Some(Cleanup::Failed) => content.push_str(" cleanup=failed"),
            Some(Cleanup::Unknown) => content.push_str(" cleanup=unknown"),
            _ => {}
        }
        for (name, stream) in [
            ("stdout", self.output.stdout),
            ("stderr", self.output.stderr),
        ] {
            if stream.failed() {
                write!(content, " {name}_capture_error").expect("String write");
            }
        }
    }

    /// The aggregate status has an 8 KiB ceiling for 64 nodes. Keep the
    /// command and per-stream verdicts here; full evidence lives on each node.
    #[cfg(all(feature = "batch", feature = "durable"))]
    pub(super) fn append_graph_detail(self, text: &mut String) {
        write!(text, "exit={}", self.exit).expect("string");
        if let Some(reason) = self.stop_reason() {
            write!(text, " stop={}", reason.as_str()).expect("string");
        }
        if self.occupancy == Occupancy::Live {
            text.push_str(" tree=live");
        }
        if self.occupancy == Occupancy::Unknown {
            text.push_str(" tree=?");
        }
        for (key, stream) in [("out", self.output.stdout), ("err", self.output.stderr)] {
            let state = match (stream.truncated, stream.complete()) {
                (false, true) => continue,
                (true, true) => "truncated",
                (false, false) => "incomplete",
                (true, false) => "truncated,incomplete",
            };
            write!(text, " {key}={state}").expect("string");
        }
    }

    /// Compact Graph status detail. Stream lists contain exactly the
    /// affected streams; an omitted field means neither is affected.
    /// Full byte counts and booleans remain in the typed terminal and
    /// dedicated ShellNode result.
    pub fn status_detail(self) -> String {
        let mut detail = String::with_capacity(48);
        self.append_exit_and_stop(&mut detail);
        for (field, stdout, stderr) in [
            (
                "truncated",
                self.output.stdout.truncated,
                self.output.stderr.truncated,
            ),
            (
                "incomplete",
                !self.output.stdout.complete(),
                !self.output.stderr.complete(),
            ),
        ] {
            let streams = match (stdout, stderr) {
                (true, true) => "stdout,stderr",
                (true, false) => "stdout",
                (false, true) => "stderr",
                (false, false) => continue,
            };
            write!(detail, " {field}={streams}").expect("String write");
        }
        detail
    }

    /// Compact ShellNode `result` metadata. stdout/stderr bytes themselves
    /// remain only in their dedicated retained streams.
    pub fn compact_result(self) -> String {
        let mut result = String::with_capacity(128);
        result.push_str(self.shell_status().primary.as_str());
        result.push(' ');
        self.append_exit_and_stop(&mut result);
        write!(
            result,
            " stdout={} stderr={} stdout_truncated={} stderr_truncated={} stdout_complete={} stderr_complete={}",
            self.output.stdout.observed_bytes,
            self.output.stderr.observed_bytes,
            self.output.stdout.truncated,
            self.output.stderr.truncated,
            self.output.stdout.complete(),
            self.output.stderr.complete()
        ).expect("String write");
        result
    }
}

/// Positive evidence from the original launch/closed-scope owner. No
/// evidence is distinct from a terminal status or occupancy observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessReleaseEvidence {
    NotStarted,
    ClosedScopeEmpty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessObservation {
    Running {
        pid: u32,
    },
    Terminal(ProcessTerminal),
    /// The host has an execution identity but cannot prove whether it is still
    /// running or terminal. The node must not be relaunched.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopProof {
    Confirmed(ProcessTerminal),
    /// A termination/reattachment attempt happened but did not prove stop.
    Unknown(ProcessOutputMeta),
}

impl StopProof {
    pub fn terminal(self) -> ProcessTerminal {
        match self {
            Self::Confirmed(terminal) => terminal,
            Self::Unknown(output) => ProcessTerminal {
                exit: ProcessExit::Unknown,
                stop: None,
                occupancy: Occupancy::Unknown,
                cleanup: None,
                output,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(complete: bool, truncated: bool) -> ProcessOutputMeta {
        {
            use crate::filesystem::runner::{Drain, SinkState, StreamCapture};
            ProcessOutputMeta {
                stdout: StreamCapture {
                    observed_bytes: 100,
                    drain: if complete { Drain::Eof } else { Drain::Unknown },
                    sink: SinkState::Finished,
                    truncated,
                },
                stderr: StreamCapture {
                    observed_bytes: 7,
                    drain: if complete { Drain::Eof } else { Drain::Unknown },
                    sink: SinkState::Finished,
                    truncated: false,
                },
            }
        }
    }

    #[test]
    fn truncation_is_observability_not_graph_incomplete() {
        let terminal = ProcessTerminal {
            exit: ProcessExit::Code(0),
            stop: None,
            occupancy: Occupancy::Empty,
            cleanup: None,
            output: output(true, true),
        };
        assert_eq!(
            terminal.status(),
            Status {
                primary: Primary::Ok,
                more: false,
                incomplete: false,
            }
        );
        let compact = terminal.compact_result();
        assert!(compact.contains("stdout_truncated=true"));
        assert!(!compact.contains("incomplete"));
        assert_eq!(terminal.status_detail(), "exit=0 truncated=stdout");
        let terminal = ProcessTerminal {
            output: ProcessOutputMeta {
                stdout: StreamCapture {
                    drain: Drain::CutShort,
                    truncated: false,
                    ..terminal.output.stdout
                },
                stderr: StreamCapture {
                    truncated: true,
                    ..terminal.output.stderr
                },
            },
            ..terminal
        };
        assert_eq!(
            terminal.status_detail(),
            "exit=0 truncated=stderr incomplete=stdout"
        );
    }

    #[test]
    fn known_nonzero_and_signal_are_fail() {
        for exit in [ProcessExit::Code(9), ProcessExit::Signal(9)] {
            assert_eq!(
                ProcessTerminal {
                    exit,
                    stop: None,
                    occupancy: Occupancy::Empty,
                    cleanup: None,
                    output: output(true, false),
                }
                .status()
                .primary,
                Primary::Fail
            );
        }
        let signal = ProcessTerminal {
            exit: ProcessExit::Signal(11),
            stop: None,
            occupancy: Occupancy::Empty,
            cleanup: None,
            output: output(true, false),
        };
        assert!(signal.status_detail().contains("exit=signal:11"));
        assert!(signal.compact_result().contains("exit=signal:11"));
    }

    #[test]
    fn unknown_exit_is_unknown_and_unquiesced_output_is_independently_incomplete() {
        assert_eq!(
            StopProof::Unknown(output(true, false))
                .terminal()
                .status()
                .primary,
            Primary::Unknown
        );
        for (exit, expected) in [
            (ProcessExit::Code(0), Primary::Ok),
            (ProcessExit::Code(9), Primary::Fail),
            (ProcessExit::Signal(9), Primary::Fail),
            (ProcessExit::Unknown, Primary::Unknown),
        ] {
            let status = ProcessTerminal {
                exit,
                stop: None,
                occupancy: Occupancy::Unknown,
                cleanup: None,
                output: output(false, false),
            }
            .status();
            assert_eq!(status.primary, expected);
            assert!(status.incomplete);
            assert!(!status.more);
        }
    }

    #[test]
    fn proven_stop_is_failure_even_when_physical_exit_is_unknown() {
        let terminal = ProcessTerminal {
            exit: ProcessExit::Unknown,
            stop: Some(StopRecord::stopped(StopReason::Timeout)),
            occupancy: Occupancy::Empty,
            cleanup: None,
            output: output(true, false),
        };
        assert_eq!(terminal.status().primary, Primary::Fail);
        assert!(terminal.status_detail().contains("stop=timeout"));
        assert!(terminal.compact_result().contains("stop=timeout"));

        let uncertain_output = ProcessTerminal {
            output: output(false, false),
            ..terminal
        };
        let status = uncertain_output.status();
        assert_eq!(status.primary, Primary::Fail);
        assert!(status.incomplete);
    }
}
