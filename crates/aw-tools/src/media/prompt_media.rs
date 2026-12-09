//! Original media bytes supplied by the caller for a model prompt.
use super::{MediaDescriptor, MediaKind, MediaPacket, PromptImage};
use anyhow::{ensure, Result};
use std::{fmt, sync::Arc};

/// Immutable, size-bounded prompt input. Images are decoded once at admission.
/// Audio/video containers with a shared signature use their track metadata.
/// Encoded audio and video stay in their original formats for the provider.
#[derive(Clone)]
pub struct PromptMedia(pub(super) Arc<MediaPacket>);

impl fmt::Debug for PromptMedia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PromptMedia")
            .field(self.descriptor())
            .finish()
    }
}

impl PromptMedia {
    pub const MAX_BYTES: usize = 32 * 1024 * 1024;

    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        let packet = MediaPacket::from_complete_bytes_with_limit(bytes, Self::MAX_BYTES)
            .map_err(|_| anyhow::anyhow!("prompt media exceeds 32 MiB"))?;
        let data = packet.bytes();
        if packet.descriptor().kind == MediaKind::Image {
            ensure!(
                data.len() <= PromptImage::MAX_BYTES,
                "prompt image exceeds 8 MiB"
            );
        }
        if packet.descriptor().mime == "image/png" {
            return PromptImage::from_packet(packet).map(Self::from);
        }
        #[cfg(feature = "prompt-media")]
        {
            super::prompt_formats::check(&packet)?;
            Ok(Self(Arc::new(packet)))
        }
        #[cfg(not(feature = "prompt-media"))]
        anyhow::bail!("this build accepts only PNG prompt input")
    }

    pub fn bytes(&self) -> &[u8] {
        self.0.bytes()
    }

    pub fn mime_type(&self) -> &'static str {
        self.descriptor().mime
    }

    pub fn descriptor(&self) -> &MediaDescriptor {
        self.0.descriptor()
    }
}

pub(super) const MAX_SIDE: u32 = 16_384;
const MAX_PIXELS: u64 = 32_000_000;

pub(super) fn check_dimensions(width: u32, height: u32) -> Result<()> {
    ensure!(
        width > 0
            && height > 0
            && width <= MAX_SIDE
            && height <= MAX_SIDE
            && u64::from(width) * u64::from(height) <= MAX_PIXELS,
        "prompt image exceeds dimension limits"
    );
    Ok(())
}
