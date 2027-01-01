use super::*;

/// One host-authorized launch. Only Process can consume the prepared command.
pub struct Launch {
    pub(super) resources: Option<aw_resources::ResourceDomain>,
    pub(super) command: Command,
    #[cfg(all(target_os = "linux", feature = "bubblewrap"))]
    pub(super) witness: Option<Witness>,
}

impl Launch {
    /// Preserve any pre-existing envelope when a Job inherits its owner.
    pub fn in_domain(mut self, domain: &aw_resources::ResourceDomain) -> Result<Self> {
        if self.resources.as_ref().is_some_and(|d| d != domain) {
            return Err(Error::DeniedBeforeSpawn);
        }
        self.resources = Some(domain.clone());
        Ok(self)
    }

    pub fn direct(command: Command) -> Self {
        Self {
            command,
            resources: None,
            #[cfg(all(target_os = "linux", feature = "bubblewrap"))]
            witness: None,
        }
    }
}

#[cfg(all(target_os = "linux", feature = "bubblewrap"))]
pub(super) use linux::Witness;

#[cfg(all(target_os = "linux", feature = "bubblewrap"))]
mod linux {
    use super::*;
    use std::{ffi::OsStr, os::unix::net::UnixDatagram};

    impl Launch {
        /// Trusted prefix must pin Bubblewrap and configure private PID and proc
        /// namespaces. Guest environment applies only to the actual command.
        pub fn bubblewrap<K: AsRef<OsStr>, V: AsRef<OsStr>>(
            mut launcher: Command,
            argv: impl IntoIterator<Item = impl AsRef<OsStr>>,
            environment: impl IntoIterator<Item = (K, V)>,
        ) -> Result<Self> {
            let mut args = argv.into_iter();
            let executable = args.next().ok_or(Error::DeniedBeforeSpawn)?;
            if !std::path::Path::new(executable.as_ref()).is_absolute() {
                return Err(Error::DeniedBeforeSpawn);
            }
            let socket = aw_platform::install_command_observer(launcher.as_std_mut())?;
            for (key, value) in environment {
                launcher.arg("--setenv").arg(key).arg(value);
            }
            launcher.arg("--").arg(executable).args(args);
            Ok(Self {
                command: launcher,
                resources: None,
                witness: Some(Witness {
                    socket,
                    report: Report::Pending,
                    before_stop: None,
                }),
            })
        }

        pub fn observer_binding() -> [u8; 32] {
            aw_platform::observer_binding()
        }
    }

    #[derive(Clone, Copy)]
    enum Report {
        Pending,
        Waited(ProcessExit),
        Complete(ProcessExit, Occupancy),
        Invalid,
    }

    pub(crate) struct Witness {
        socket: UnixDatagram,
        report: Report,
        before_stop: Option<Report>,
    }

    impl Witness {
        fn read(&mut self) -> Report {
            // One extra byte rejects oversized/truncated datagrams. At most
            // two valid packets, in order; a duplicate invalidates the report.
            loop {
                let mut buf = [0; 3];
                let packet = match self.socket.recv(&mut buf) {
                    Ok(n) => &buf[..n],
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => return self.report,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => return self.invalidate(),
                };
                self.report = match (self.report, packet) {
                    (Report::Pending, [b'E', code]) => {
                        Report::Waited(ProcessExit::Code(i32::from(*code)))
                    }
                    (Report::Pending, [b'S', signal @ 1..=64]) => {
                        Report::Waited(ProcessExit::Signal(i32::from(*signal)))
                    }
                    (Report::Waited(exit), b"L") => Report::Complete(exit, Occupancy::Live),
                    (Report::Waited(exit), b"N") => Report::Complete(exit, Occupancy::Empty),
                    (Report::Waited(exit), b"?") => Report::Complete(exit, Occupancy::Unknown),
                    _ => return self.invalidate(),
                };
            }
        }

        fn invalidate(&mut self) -> Report {
            self.report = Report::Invalid;
            self.report
        }

        pub(crate) fn before_stop(&mut self) {
            self.before_stop = Some(self.read());
        }

        pub(crate) fn settle(
            mut self,
            launcher: ProcessExit,
            mut stop: Option<StopRecord>,
        ) -> (ProcessExit, Option<StopRecord>, Occupancy) {
            let report = self.read();
            let (exit, mut occupancy) = match report {
                Report::Complete(exit, occupancy) => (exit, occupancy),
                Report::Waited(exit) => (exit, Occupancy::Unknown),
                _ => {
                    // Stopping the launcher alone is not a witnessed command stop.
                    if let Some(record) = &mut stop {
                        record.evidence = StopEvidence::Unknown;
                    }
                    return (ProcessExit::Unknown, stop, Occupancy::Unknown);
                }
            };
            let consistent = match exit {
                ProcessExit::Code(code) => launcher == ProcessExit::Code(code),
                ProcessExit::Signal(signal) => launcher == ProcessExit::Code(128 + signal),
                ProcessExit::Unknown => false,
            };
            if !consistent && self.before_stop.is_none() {
                // A launcher lost after the private wait report cannot undo
                // that observation. A conflicting normal exit is ambiguous.
                return match launcher {
                    ProcessExit::Code(_) => (ProcessExit::Unknown, stop, Occupancy::Unknown),
                    _ => (exit, stop, Occupancy::Unknown),
                };
            }
            if let Some(before) = self.before_stop {
                // Namespace teardown can race the scan. A witnessed inner exit
                // is independent of any later signal to Bubblewrap.
                if !matches!(before, Report::Complete(..)) && !consistent {
                    occupancy = Occupancy::Unknown;
                }
                if let Some(record) = &mut stop {
                    record.evidence = if matches!(before, Report::Pending) && !consistent {
                        StopEvidence::Unknown
                    } else {
                        StopEvidence::NoTarget
                    };
                }
            }
            (exit, stop, occupancy)
        }
    }
}
