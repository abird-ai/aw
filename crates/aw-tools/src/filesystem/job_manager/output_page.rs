use super::OutputPage;
use crate::budget::SerializedResultBytes;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobReadEncoding {
    Text,
    Base64,
}

pub struct OutputChunk<'a> {
    pub data: &'a str,
    pub next_offset: u64,
    pub retained_complete: bool,
}

impl OutputPage {
    pub fn capture(&self) -> Option<super::StreamCapture> {
        match self.source {
            super::OutputSource::Pipe(capture) => Some(capture),
            _ => None,
        }
    }
    pub fn exact_total(&self) -> Option<u64> {
        match self.source {
            super::OutputSource::Materialized if self.writer_finished => Some(self.observed_bytes),
            _ => self.capture()?.exact_total(),
        }
    }
    pub fn retained_complete(&self, represented: usize) -> bool {
        self.writer_finished
            && represented <= self.bytes.len()
            && self.offset.checked_add(represented as u64) == Some(self.retained_bytes)
    }

    /// Try the entire page first: a final page may omit continuation metadata.
    /// Probes must be pure. Credit only the returned raw byte count.
    pub fn fit<T, E>(
        &self,
        encoding: JobReadEncoding,
        mut project: impl FnMut(OutputChunk<'_>) -> Result<Option<T>, E>,
    ) -> Result<Option<(T, usize)>, E> {
        let bytes = &self.bytes;
        if self.offset.checked_add(bytes.len() as u64).is_none() {
            return Ok(None);
        }
        let mut try_prefix = |len: usize| {
            let data = match encoding {
                JobReadEncoding::Base64 => std::borrow::Cow::Owned(STANDARD.encode(&bytes[..len])),
                JobReadEncoding::Text => String::from_utf8_lossy(&bytes[..len]),
            };
            project(OutputChunk {
                data: &data,
                next_offset: self.offset + len as u64,
                retained_complete: self.retained_complete(len),
            })
        };
        if let Some(full) = try_prefix(bytes.len())? {
            return Ok(Some((full, bytes.len())));
        }
        let mut best = None;
        let (mut low, mut high) = (1, bytes.len());
        while low < high {
            let mid = low + (high - low) / 2;
            let mut n = mid;
            if encoding == JobReadEncoding::Text {
                // Advance past one whole scalar (or one lossy replacement).
                // A valid UTF-8 prefix can end at most three bytes later.
                if let Err(error) = std::str::from_utf8(&bytes[..mid]) {
                    let mut start = error.valid_up_to();
                    for chunk in bytes[start..].utf8_chunks() {
                        if start + chunk.valid().len() >= mid {
                            while !chunk.valid().is_char_boundary(n - start) {
                                n += 1;
                            }
                            break;
                        }
                        start += chunk.valid().len() + chunk.invalid().len();
                        if start >= mid {
                            n = start;
                            break;
                        }
                    }
                }
            }
            if n < high {
                if let Some(result) = try_prefix(n)? {
                    best = Some((result, n));
                    low = n + 1;
                    continue;
                }
            }
            high = mid;
        }
        Ok(best)
    }

    /// Render retained bytes and return the raw prefix represented in the result.
    /// Pure projection: recording delivery or advancing an ACK belongs to the host.
    pub fn render(
        &self,
        encoding: JobReadEncoding,
        budget: SerializedResultBytes,
    ) -> Result<(String, usize), &'static str> {
        const MORE: &str = "more offset=";
        let budget = budget.get();
        let bytes = &self.bytes;
        self.offset
            .checked_add(bytes.len() as u64)
            .ok_or("Job output continuation offset overflow")?;
        let truncated = if self
            .capture()
            .is_some_and(|capture| capture.exact_total().is_none())
        {
            Some(format!(
                "{}drain_incomplete retained={} observed={}",
                if self.truncated { "truncated " } else { "" },
                self.retained_bytes,
                self.observed_bytes
            ))
        } else {
            self.truncated.then(|| {
                format!(
                    "truncated retained={} {}={}",
                    self.retained_bytes,
                    if self.exact_total().is_some() {
                        "total"
                    } else {
                        "observed"
                    },
                    self.exact_total().unwrap_or(self.observed_bytes)
                )
            })
        };
        let fits = |raw: usize, body: usize, newline: bool| {
            let next = self.offset + raw as u64;
            let more = next < self.retained_bytes;
            let mut suffix = truncated.as_ref().map_or(0, String::len);
            if more {
                let digits = next.checked_ilog10().unwrap_or(0) as usize + 1;
                suffix += MORE.len() + digits + usize::from(truncated.is_some());
            }
            suffix += usize::from(suffix != 0 && raw != 0 && !newline);
            body.saturating_add(suffix) <= budget
        };

        // EOF drops the continuation marker, so the whole page can fit even
        // when a shorter prefix doesn't. Try it before fitting partial pages.
        let (raw, mut body) = match encoding {
            JobReadEncoding::Base64 => {
                // At most the footer width remains to trim. Size probes don't encode.
                let mut n = bytes.len().min((budget / 4) * 3);
                while n != 0 && !fits(n, n.div_ceil(3) * 4, false) {
                    n -= 1;
                }
                (n, STANDARD.encode(&bytes[..n]))
            }
            JobReadEncoding::Text => {
                let full = (bytes.len() <= budget).then(|| String::from_utf8_lossy(bytes));
                if let Some(full) = full.filter(|s| fits(bytes.len(), s.len(), s.ends_with('\n'))) {
                    (bytes.len(), full.into_owned())
                } else {
                    let mut raw = 0;
                    let mut len = 0;
                    // Don't split a valid scalar or credit half a lossy replacement.
                    'prefix: for chunk in bytes.utf8_chunks() {
                        let invalid = chunk.invalid();
                        let replacement = (!invalid.is_empty())
                            .then_some((invalid.len(), char::REPLACEMENT_CHARACTER));
                        for (width, ch) in chunk
                            .valid()
                            .chars()
                            .map(|ch| (ch.len_utf8(), ch))
                            .chain(replacement)
                        {
                            len += ch.len_utf8();
                            if !fits(raw + width, len, ch == '\n') {
                                break 'prefix;
                            }
                            raw += width;
                        }
                    }
                    (raw, String::from_utf8_lossy(&bytes[..raw]).into_owned())
                }
            }
        };
        if raw == 0 {
            if !bytes.is_empty() {
                return Err("one Job output byte cannot fit configured result ceiling");
            }
            if !fits(0, 0, false) {
                return Err("Job output metadata exceeds configured result ceiling");
            }
        }

        let next = self.offset + raw as u64;
        if next < self.retained_bytes {
            if !body.is_empty() && !body.ends_with('\n') {
                body.push('\n');
            }
            write!(body, "{MORE}{next}").expect("writing to String");
        }
        if let Some(truncated) = truncated {
            if !body.is_empty() && !body.ends_with('\n') {
                body.push('\n');
            }
            body.push_str(&truncated);
        }
        Ok((body, raw))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(bytes: &[u8]) -> OutputPage {
        OutputPage {
            offset: 0,
            bytes: bytes.to_vec(),
            next_offset: None,
            writer_finished: true,
            truncated: false,
            source: super::super::OutputSource::Materialized,
            observed_bytes: bytes.len() as u64,
            retained_bytes: bytes.len() as u64,
        }
    }

    #[test]
    fn base64_at_eof_fits_without_a_continuation() {
        assert_eq!(
            page(b"x")
                .render(
                    JobReadEncoding::Base64,
                    SerializedResultBytes::new(4).unwrap()
                )
                .unwrap(),
            ("eA==".into(), 1)
        );
    }

    #[test]
    fn text_fits_at_eof_or_resumes_on_a_scalar_boundary() {
        let prefix = "a".repeat(491);
        let text = format!("{prefix}🦀{}é", "x".repeat(15));
        let page = page(text.as_bytes());
        let render = |budget| {
            page.render(
                JobReadEncoding::Text,
                SerializedResultBytes::new(budget).unwrap(),
            )
            .unwrap()
        };
        assert_eq!(render(512), (text, 512));
        assert_eq!(render(510), (format!("{prefix}\nmore offset=491"), 491));
    }
}
