//! Bridge Job writer custody into the supervised pipe. No transport or Agent.
use crate::{OutputSink, SinkError};
use aw_tools::filesystem::job_manager::OutputWriter;

/// The callback (and any host lease it captures) lives through the final
/// notification. It runs outside the spool lock and must not block or panic.
pub fn job_sink(writer: OutputWriter, changed: impl FnMut() + Send + 'static) -> impl OutputSink {
    JobSink {
        writer,
        changed,
        finished: false,
    }
}

struct JobSink<F: FnMut()> {
    writer: OutputWriter,
    changed: F,
    finished: bool,
}
impl<F: FnMut()> JobSink<F> {
    fn close(&mut self) -> Result<(), SinkError> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        let result = self.writer.finish();
        (self.changed)();
        result.map_err(|_| SinkError)
    }
}
impl<F: FnMut() + Send + 'static> OutputSink for JobSink<F> {
    fn discard_if_full(&mut self, seen: u64) -> Result<bool, SinkError> {
        let discarded = self.writer.discard_if_full(seen).map_err(|_| SinkError)?;
        if discarded {
            (self.changed)()
        }
        Ok(discarded)
    }
    fn append(&mut self, bytes: &[u8]) -> Result<usize, SinkError> {
        let n = self.writer.append(bytes).map_err(|_| SinkError)?;
        (self.changed)();
        Ok(n)
    }
    fn observe_after_failure(&mut self, seen: u64) -> Result<(), SinkError> {
        self.writer
            .observe_after_failure(seen)
            .map_err(|_| SinkError)?;
        (self.changed)();
        Ok(())
    }
    fn mark_failed(&mut self) {
        let _ = self.writer.mark_failed();
        (self.changed)();
    }
    fn finish(&mut self) -> Result<(), SinkError> {
        self.close()
    }
}
impl<F: FnMut()> Drop for JobSink<F> {
    fn drop(&mut self) {
        // Launch may have been refused before pipe ownership began.
        let _ = self.close();
    }
}
