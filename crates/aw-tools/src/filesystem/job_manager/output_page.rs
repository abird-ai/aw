use super::OutputPage;
use crate::budget::SerializedResultBytes;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobReadEncoding {
    Text,
    Base64,
}

impl OutputPage {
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
        let truncated = self.truncated.then(|| {
            format!(
                "truncated retained={} total={}",
                self.retained_bytes, self.total_bytes
            )
        });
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
            total_bytes: bytes.len() as u64,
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
