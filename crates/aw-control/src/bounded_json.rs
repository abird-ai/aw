use crate::ValidationError;
use serde::Serialize;
use std::io::{self, Write};

/// Count compact JSON bytes without retaining an encoded copy. Stop on the
/// first write past the inclusive bound. A serialization failure also refuses.
pub fn encoded_size(value: &impl Serialize, limit: usize) -> Result<usize, ValidationError> {
    struct Counter {
        len: usize,
        limit: usize,
    }
    impl Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > self.limit - self.len {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.len += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut count = Counter { len: 0, limit };
    serde_json::to_writer(&mut count, value)
        .map_err(|_| ValidationError("JSON encoding exceeds its byte bound"))?;
    Ok(count.len)
}
