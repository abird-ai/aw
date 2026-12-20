use crate::ValidationError;
use serde::Serialize;
use std::io::{self, Write};

/// Count compact JSON bytes without retaining an encoded copy. Stop on the
/// first write past the inclusive bound. A serialization failure also refuses.
pub fn encoded_size(value: &impl Serialize, limit: usize) -> Result<usize, ValidationError> {
    encode_to(io::sink(), value, limit)
        .map_err(|_| ValidationError("JSON encoding exceeds its byte bound"))
}

pub(crate) fn encoded_bytes(value: &impl Serialize, limit: usize) -> serde_json::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    encode_to(&mut bytes, value, limit)?;
    Ok(bytes)
}

fn encode_to<W: Write>(
    output: W,
    value: &impl Serialize,
    limit: usize,
) -> serde_json::Result<usize> {
    struct Bounded<W> {
        output: W,
        len: usize,
        limit: usize,
    }
    impl<W: Write> Write for Bounded<W> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > self.limit - self.len {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            let written = self.output.write(bytes)?;
            self.len += written;
            Ok(written)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.output.flush()
        }
    }
    let mut writer = Bounded {
        output,
        len: 0,
        limit,
    };
    serde_json::to_writer(&mut writer, value)?;
    Ok(writer.len)
}
