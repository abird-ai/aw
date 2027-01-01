//! Attempt-private staging for finite, interleaved responses.
use super::{record, ContentType, MediaRef, ModelOutput, OutputSpec, PromptMedia};
use crate::{Error, Finish, ModelReply, Result};

pub(super) enum Slot {
    Empty,
    Open {
        mime: Option<String>,
        expected: usize,
        data: Vec<u8>,
    },
    Text(String),
    Media(PromptMedia),
}

impl Slot {
    pub(super) fn reserved_bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Open { expected, .. } => *expected,
            Self::Text(text) => text.len(),
            Self::Media(media) => media.bytes().len(),
        }
    }
}

/// One response, with zero-based logical positions and per-part byte offsets.
/// The decoder owns framing (including partial UTF-8 and base64 units).
/// Dropping this handle never publishes a prefix or resets the attempt.
pub struct IndexedOutput<'a> {
    slots: &'a mut [Slot],
    failure: &'a mut Option<Error>,
    spec: OutputSpec,
    remaining: usize,
}

impl ModelOutput<'_> {
    /// Stage a finite response instead of emitting ordered deltas. Only for
    /// in-memory requests permitting media. Count includes text parts.
    pub fn indexed(&mut self, count: usize) -> Result<IndexedOutput<'_>> {
        self.ordered()?;
        let result = if self.spec.is_text() || !self.content.is_empty() {
            Err(Error::Protocol(
                "indexed output requires a fresh media destination",
            ))
        } else if !(1..=Self::MAX_PARTS).contains(&count) {
            Err(Error::Limit("invalid output part count"))
        } else {
            Ok(())
        };
        record(&mut self.failure, result)?;
        Ok(IndexedOutput {
            slots: self
                .indexed
                .insert(std::iter::repeat_with(|| Slot::Empty).take(count).collect()),
            spec: self.spec,
            failure: &mut self.failure,
            remaining: self.remaining,
        })
    }

    pub(super) fn settle_indexed(&mut self, reply: &Result<ModelReply>) {
        if let Some(slots) = self.indexed.take().filter(|_| self.failure.is_none()) {
            if let Err(error) = self.commit(slots.into_vec(), reply) {
                self.failure.get_or_insert(error);
            }
        }
    }

    fn commit(&mut self, slots: Vec<Slot>, reply: &Result<ModelReply>) -> Result<()> {
        match reply.as_ref().map(|reply| reply.finish()) {
            Ok(Finish::Answer) => {}
            Ok(Finish::Calls(_)) => {
                return Err(Error::Protocol(
                    "indexed output contradicts provider terminal",
                ));
            }
            // Preserve cancellation, timeout, refusal and other failure evidence.
            _ => return Ok(()),
        }
        if slots
            .iter()
            .any(|s| matches!(s, Slot::Empty | Slot::Open { .. }))
        {
            return Err(Error::Protocol("unsealed output part"));
        }
        // Only now emit through the ordinary writer. No raw media in events.
        for slot in slots {
            match slot {
                Slot::Text(text) => {
                    self.text_boundary()?;
                    self.text(&text)?;
                }
                Slot::Media(media) => self.media(media)?,
                _ => unreachable!(),
            }
        }
        Ok(())
    }
}

impl IndexedOutput<'_> {
    fn update(&mut self, index: usize, action: impl FnOnce(&mut Slot) -> Result<()>) -> Result<()> {
        if self.failure.is_some() {
            return Err(Error::Protocol("stream already rejected"));
        }
        let result = self
            .slots
            .get_mut(index)
            .ok_or(Error::Protocol("bad output part index"))
            .and_then(action);
        record(self.failure, result)
    }

    /// Declare the exact UTF-8 byte length before sending text.
    pub fn start_text(&mut self, index: usize, bytes: usize) -> Result<()> {
        self.start(index, None, bytes)
    }

    /// Declare the canonical MIME and decoded byte length, not base64 size.
    pub fn start_media(&mut self, index: usize, mime: &str, bytes: usize) -> Result<()> {
        self.start(index, Some(mime), bytes)
    }

    fn start(&mut self, index: usize, mime: Option<&str>, bytes: usize) -> Result<()> {
        let available = self.remaining;
        let spec = self.spec;
        self.update(index, |slot| {
            if !matches!(slot, Slot::Empty) {
                return Err(Error::Protocol("duplicate output part"));
            }
            let kind = mime.map_or(ContentType::Text, MediaRef::mime_kind);
            if !spec.allows(kind) || mime.is_some_and(|m| m.len() > 128) {
                return Err(Error::Protocol("unexpected output format"));
            }
            if bytes == 0 || bytes > available {
                return Err(Error::Limit("invalid output part length"));
            }
            *slot = Slot::Open {
                mime: mime.map(str::to_owned),
                expected: bytes,
                data: Vec::with_capacity(bytes),
            };
            Ok(())
        })?;
        self.remaining -= bytes;
        Ok(())
    }

    pub fn text(&mut self, index: usize, offset: usize, delta: &str) -> Result<()> {
        self.append(index, offset, delta.as_bytes(), false)
    }

    pub fn bytes(&mut self, index: usize, offset: usize, delta: &[u8]) -> Result<()> {
        self.append(index, offset, delta, true)
    }

    fn append(&mut self, index: usize, offset: usize, delta: &[u8], binary: bool) -> Result<()> {
        self.update(index, |slot| {
            let Slot::Open {
                mime,
                expected,
                data,
            } = slot
            else {
                return Err(Error::Protocol("output part not open"));
            };
            if mime.is_some() != binary
                || offset != data.len()
                || delta.is_empty()
                || delta.len() > *expected - offset
            {
                return Err(Error::Protocol("invalid output fragment"));
            }
            data.extend_from_slice(delta);
            Ok(())
        })
    }

    /// Validate one complete payload and close it to further writes.
    pub fn seal(&mut self, index: usize) -> Result<()> {
        self.update(index, |slot| {
            let Slot::Open {
                mime,
                expected,
                data,
            } = std::mem::replace(slot, Slot::Empty)
            else {
                return Err(Error::Protocol("output part not open"));
            };
            if data.len() != expected {
                return Err(Error::Protocol("incomplete output part"));
            }
            *slot = if let Some(mime) = mime {
                let media = PromptMedia::from_bytes(data)
                    .map_err(|_| Error::Protocol("invalid output media"))?;
                if media.mime_type() != mime {
                    return Err(Error::Protocol("output media format mismatch"));
                }
                Slot::Media(media)
            } else {
                Slot::Text(
                    String::from_utf8(data).map_err(|_| Error::Protocol("invalid output text"))?,
                )
            };
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_fragments_poison_the_whole_attempt() {
        fn rejects(bad: impl FnOnce(&mut IndexedOutput<'_>) -> Result<()>) {
            let mut sink = |_: &str| panic!("no provisional output");
            let mut out = ModelOutput::for_agent(
                &mut sink,
                OutputSpec::allow([ContentType::Text, ContentType::Image]),
                5,
            );
            let mut parts = out.indexed(2).unwrap();
            parts.start_text(1, 3).unwrap();
            parts.text(1, 0, "é").unwrap();
            assert!(bad(&mut parts).is_err());
            assert!(parts.text(1, 2, "!").is_err());
            assert!(out.check().is_err());
            assert!(out.into_result().is_err());
        }
        rejects(|p| p.start_text(2, 1));
        rejects(|p| p.start_text(1, 1));
        rejects(|p| p.start_media(0, "image/png", 3));
        rejects(|p| p.start_media(0, "audio/wav", 2));
        rejects(|p| p.bytes(1, 2, b"!"));
        rejects(|p| p.text(1, 1, "!"));
        rejects(|p| p.text(1, usize::MAX, "!"));
        rejects(|p| p.text(1, 2, "!!"));
        rejects(|p| p.seal(1));
        rejects(|p| {
            p.text(1, 2, "!")?;
            p.seal(1)?;
            p.seal(1)
        });
        rejects(|p| {
            p.text(1, 2, "!")?;
            p.seal(1)?;
            p.text(1, 3, "!")
        });
        rejects(|p| {
            p.start_media(0, "image/png", 2)?;
            p.bytes(0, 0, b"no")?;
            p.seal(0)
        });
    }
}
