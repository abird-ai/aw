//! Exact finite stream pages. Both wire representations address the same raw byte ranges.
use super::{
    DecimalU64, Encoding, FiniteRef, JobView, ReadStreamRequest, Stream, ValidationError,
    MAX_STREAM_BYTES,
};
use serde::{Deserialize, Serialize};

// Both public page types keep flat fields for Rust construction and wire compatibility.
// Only the payload name and codec differ. All coordinates and limits count raw bytes.
macro_rules! stream_page {
    ($(#[$doc:meta])* $name:ident, $(#[$attr:meta])* $body:ident: $ty:ty) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        pub struct $name {
            pub target: FiniteRef,
            pub stream: Stream,
            pub offset: DecimalU64,
            #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 16384)))]
            pub limit: u16,
            $(#[$attr])*
            pub $body: $ty,
            pub next_offset: Option<DecimalU64>,
            pub retained_bytes: DecimalU64,
            pub total_bytes: DecimalU64,
            pub truncated: bool,
            pub writer_finished: bool,
        }

        impl $name {
            pub(crate) fn validate(&self) -> Result<(), ValidationError> {
                let limit = usize::from(self.limit);
                let bytes = self.$body.len();
                let invalid = ValidationError("invalid finite stream page");
                let end = self.offset.get().checked_add(bytes as u64).ok_or(invalid)?;
                let retained = self.retained_bytes.get();
                if !(1..=MAX_STREAM_BYTES).contains(&limit)
                    || bytes > limit
                    || end > retained
                    || retained > self.total_bytes.get()
                    || (!self.truncated && self.retained_bytes != self.total_bytes)
                    || self.next_offset.map(DecimalU64::get) != (end < retained).then_some(end)
                    || (self.next_offset.is_some() && bytes == 0)
                {
                    return Err(invalid);
                }
                Ok(())
            }

            fn validate_range(
                &self,
                target: &str,
                view: JobView,
                offset: u64,
                limit: usize,
            ) -> Result<(), ValidationError> {
                if self.target.as_str() != target
                    || self.stream.view() != view
                    || self.offset.get() != offset
                    || usize::from(self.limit) != limit
                {
                    return Err(ValidationError("finite stream page differs from requested range"));
                }
                Ok(())
            }

            /// Check the returned bytes and their binding to the exact requested range.
            pub fn validate_for(&self, request: &ReadStreamRequest) -> Result<(), ValidationError> {
                self.validate()?;
                self.validate_range(
                    request.target.as_str(),
                    request.view.view(),
                    request.offset.get(),
                    usize::from(request.limit),
                )
            }
        }
    };
}

stream_page!(
    /// Exact UTF-8 text from one retained stream. A writer can append more bytes
    /// after the current retained end.
    StreamPage,
    #[cfg_attr(feature = "schema", schemars(length(max = 16384)))]
    text: String
);

stream_page!(
    /// Raw bytes from one retained stream, encoded as standard padded Base64 on the wire.
    BinaryStreamPage,
    #[serde(rename = "base64", with = "base64_bytes")]
    #[cfg_attr(feature = "schema", schemars(with = "String", length(max = 21848), extend("contentEncoding" = "base64"),
        regex(pattern = r"^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/][AQgw]==|[A-Za-z0-9+/]{2}[AEIMQUYcgkosw048]=)?$")))]
    bytes: Vec<u8>
);

impl BinaryStreamPage {
    /// Project these exact bytes as UTF-8, reusing their allocation.
    pub fn into_text(self) -> Result<StreamPage, ValidationError> {
        let text = String::from_utf8(self.bytes).map_err(|_| {
            ValidationError("finite streams require UTF-8 text. Choose an offset and limit on character boundaries")
        })?;
        Ok(StreamPage {
            target: self.target,
            stream: self.stream,
            offset: self.offset,
            limit: self.limit,
            text,
            next_offset: self.next_offset,
            retained_bytes: self.retained_bytes,
            total_bytes: self.total_bytes,
            truncated: self.truncated,
            writer_finished: self.writer_finished,
        })
    }
}

/// A jobs.read result carries exactly one of the text and base64 payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum StreamReadPage {
    Text(StreamPage),
    Binary(BinaryStreamPage),
}

impl From<StreamPage> for StreamReadPage {
    fn from(page: StreamPage) -> Self {
        Self::Text(page)
    }
}

impl From<BinaryStreamPage> for StreamReadPage {
    fn from(page: BinaryStreamPage) -> Self {
        Self::Binary(page)
    }
}

impl StreamReadPage {
    pub fn encoding(&self) -> Encoding {
        match self {
            Self::Text(_) => Encoding::Text,
            Self::Binary(_) => Encoding::Base64,
        }
    }

    /// Number of represented raw bytes, independent of wire encoding.
    pub fn raw_len(&self) -> usize {
        match self {
            Self::Text(page) => page.text.len(),
            Self::Binary(page) => page.bytes.len(),
        }
    }

    pub fn into_text(self) -> Result<StreamPage, ValidationError> {
        match self {
            Self::Text(page) => Ok(page),
            Self::Binary(_) => Err(ValidationError("expected UTF-8 stream page")),
        }
    }

    pub fn into_binary(self) -> Result<BinaryStreamPage, ValidationError> {
        match self {
            Self::Binary(page) => Ok(page),
            Self::Text(_) => Err(ValidationError("expected Base64 stream page")),
        }
    }

    pub(crate) fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Text(page) => page.validate(),
            Self::Binary(page) => page.validate(),
        }
    }

    pub(super) fn validate_range(
        &self,
        target: &str,
        view: JobView,
        start: u64,
        limit: usize,
    ) -> Result<(), ValidationError> {
        match self {
            Self::Text(page) => page.validate_range(target, view, start, limit),
            Self::Binary(page) => page.validate_range(target, view, start, limit),
        }
    }

    pub fn validate_for(
        &self,
        request: &ReadStreamRequest,
        encoding: Encoding,
    ) -> Result<(), ValidationError> {
        match (self, encoding) {
            (Self::Text(page), Encoding::Text) => page.validate_for(request),
            (Self::Binary(page), Encoding::Base64) => page.validate_for(request),
            _ => Err(ValidationError("stream page encoding differs from request")),
        }
    }
}

mod base64_bytes {
    use super::MAX_STREAM_BYTES;
    use base64::{display::Base64Display, engine::general_purpose::STANDARD, Engine as _};
    use serde::{de, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        if bytes.len() > MAX_STREAM_BYTES {
            return Err(serde::ser::Error::custom(
                "Base64 page exceeds the raw byte limit",
            ));
        }
        serializer.collect_str(&Base64Display::new(bytes, &STANDARD))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<u8>, D::Error> {
        struct Bytes;
        impl de::Visitor<'_> for Bytes {
            type Value = Vec<u8>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a bounded standard padded Base64 string")
            }
            fn visit_str<E: de::Error>(self, encoded: &str) -> Result<Vec<u8>, E> {
                if encoded.len() > MAX_STREAM_BYTES.div_ceil(3) * 4 {
                    return Err(E::custom("Base64 page exceeds the raw byte limit"));
                }
                let bytes = STANDARD.decode(encoded).map_err(E::custom)?;
                if bytes.len() > MAX_STREAM_BYTES {
                    return Err(E::custom("Base64 page exceeds the raw byte limit"));
                }
                Ok(bytes)
            }
        }
        deserializer.deserialize_str(Bytes)
    }
}
