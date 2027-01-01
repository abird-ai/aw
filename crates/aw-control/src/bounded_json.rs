#[cfg(feature = "wire")]
use crate::ValidationError;
use serde::Serialize;
use std::io::{self, Write};

/// Count compact JSON bytes without retaining an encoded copy. Stop on the
/// first write past the inclusive bound. A serialization failure also refuses.
#[cfg(feature = "wire")]
pub fn encoded_size(value: &impl Serialize, limit: usize) -> Result<usize, ValidationError> {
    size_within(value, limit)
        .ok()
        .flatten()
        .ok_or(ValidationError("JSON encoding exceeds its byte bound"))
}

#[cfg(feature = "wire")]
pub(crate) use to_vec as encoded_bytes;

/// Encode once; refuse the first write beyond the inclusive byte limit.
pub fn to_vec(value: &(impl Serialize + ?Sized), limit: usize) -> serde_json::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    encode_to(&mut bytes, value, limit)?.ok_or_else(too_large)?;
    Ok(bytes)
}

/// Exact compact JSON byte count without retaining the encoding.
pub fn size(value: &(impl Serialize + ?Sized)) -> serde_json::Result<usize> {
    size_within(value, usize::MAX)?.ok_or_else(too_large)
}

/// None only when our writer exhausted the limit. Serialization errors propagate.
pub fn size_within(
    value: &(impl Serialize + ?Sized),
    limit: usize,
) -> serde_json::Result<Option<usize>> {
    encode_to(io::sink(), value, limit)
}

fn too_large() -> serde_json::Error {
    serde_json::Error::io(io::ErrorKind::FileTooLarge.into())
}

fn encode_to<W: Write>(
    output: W,
    value: &(impl Serialize + ?Sized),
    limit: usize,
) -> serde_json::Result<Option<usize>> {
    struct Bounded<W> {
        output: W,
        len: usize,
        limit: usize,
        exceeded: bool,
    }
    impl<W: Write> Write for Bounded<W> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > self.limit - self.len {
                self.exceeded = true;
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
        exceeded: false,
    };
    let result = serde_json::to_writer(&mut writer, value);
    if writer.exceeded {
        Ok(None)
    } else {
        result.map(|()| Some(writer.len))
    }
}
