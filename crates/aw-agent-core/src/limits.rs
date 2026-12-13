//! Local byte/count ceilings; model-specific limits still apply at the provider.
pub const MAX_PROMPT_BYTES: usize = 128 * 1024;
pub const MAX_CONTEXT_BYTES: usize = 1024 * 1024;
pub const MAX_ATTEMPTS: usize = 256;
pub const MAX_OUTPUT_BYTES: usize = 512 * 1024;
pub const MAX_MESSAGES: usize = 1024;
pub const MAX_AGENT_HOOKS: usize = 32;

/// Encode compact JSON without buffering bytes beyond the caller's wire limit.
/// `FileTooLarge` distinguishes a size refusal from a serializer error.
pub fn bounded_json(value: &impl serde::Serialize, limit: usize) -> serde_json::Result<Vec<u8>> {
    struct Buffer {
        bytes: Vec<u8>,
        limit: usize,
    }
    impl std::io::Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.limit - self.bytes.len() {
                return Err(std::io::ErrorKind::FileTooLarge.into());
            }
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut buf = Buffer {
        bytes: Vec::new(),
        limit,
    };
    serde_json::to_writer(&mut buf, value)?;
    Ok(buf.bytes)
}
