//! Local byte/count ceilings; model-specific limits still apply at the provider.
use std::io::{self, Write};

pub const MAX_PROMPT_BYTES: usize = 128 * 1024;
pub const MAX_CONTEXT_BYTES: usize = 1024 * 1024;
pub const MAX_ATTEMPTS: usize = 256;
pub const MAX_OUTPUT_BYTES: usize = 512 * 1024;
pub const MAX_MESSAGES: usize = 1024;
pub const MAX_AGENT_HOOKS: usize = 32;

/// Encode compact JSON without buffering bytes beyond the caller's wire limit.
/// `FileTooLarge` distinguishes a size refusal from a serializer error.
pub fn bounded_json(
    value: &(impl serde::Serialize + ?Sized),
    limit: usize,
) -> serde_json::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    write_bounded_json(&mut bytes, value, limit)?;
    Ok(bytes)
}

/// Exact compact JSON byte count without retaining the encoding.
pub fn json_size(value: &(impl serde::Serialize + ?Sized)) -> serde_json::Result<usize> {
    write_bounded_json(io::sink(), value, usize::MAX)
}

/// Compact JSON byte count without retaining the encoding. None if over budget.
pub fn json_size_within(
    value: &(impl serde::Serialize + ?Sized),
    limit: usize,
) -> serde_json::Result<Option<usize>> {
    match write_bounded_json(io::sink(), value, limit) {
        Ok(size) => Ok(Some(size)),
        Err(e) if e.io_error_kind() == Some(io::ErrorKind::FileTooLarge) => Ok(None),
        Err(e) => Err(e),
    }
}

fn write_bounded_json(
    output: impl Write,
    value: &(impl serde::Serialize + ?Sized),
    limit: usize,
) -> serde_json::Result<usize> {
    struct Bounded<W> {
        output: W,
        remaining: usize,
    }
    impl<W: Write> Write for Bounded<W> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > self.remaining {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            let written = self.output.write(bytes)?;
            self.remaining -= written;
            Ok(written)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.output.flush()
        }
    }
    let mut writer = Bounded {
        output,
        remaining: limit,
    };
    serde_json::to_writer(&mut writer, value)?;
    Ok(limit - writer.remaining)
}
