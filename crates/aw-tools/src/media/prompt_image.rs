//! A complete static PNG supplied explicitly by the caller for a model prompt.
use super::{prompt_media::check_dimensions, MediaDescriptor, MediaPacket, PromptMedia};
use anyhow::{ensure, Context, Result};
use std::{fmt, io::Cursor, sync::Arc};

#[derive(Clone)]
pub struct PromptImage {
    packet: Arc<MediaPacket>,
    width: u32,
    height: u32,
}

impl fmt::Debug for PromptImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PromptImage")
            .field("descriptor", self.descriptor())
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

impl PromptImage {
    pub const MAX_BYTES: usize = 8 * 1024 * 1024;

    /// Decode rows once at admission without allocating a full-size bitmap.
    pub fn png(bytes: Vec<u8>) -> Result<Self> {
        let packet = MediaPacket::from_complete_bytes_with_limit(bytes, Self::MAX_BYTES)
            .map_err(|_| anyhow::anyhow!("prompt image exceeds 8 MiB"))?;
        Self::from_packet(packet)
    }

    pub(super) fn from_packet(packet: MediaPacket) -> Result<Self> {
        ensure!(
            packet.descriptor().mime == "image/png",
            "expected a PNG image"
        );
        let mut cursor = Cursor::new(packet.bytes());
        let mut decoder = png::Decoder::new_with_limits(
            &mut cursor,
            png::Limits {
                bytes: 16 * 1024 * 1024,
            },
        );
        decoder.ignore_checksums(false);
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        let mut reader = decoder.read_info().context("invalid PNG header")?;
        let (width, height) = reader.info().size();
        check_dimensions(width, height)?;
        ensure!(
            reader.info().animation_control.is_none(),
            "expected a static PNG"
        );
        while reader
            .next_row()
            .context("invalid PNG image data")?
            .is_some()
        {}
        reader.finish().context("incomplete PNG")?;
        drop(reader);
        ensure!(
            cursor.position() == packet.bytes().len() as u64,
            "unexpected bytes after PNG"
        );
        Ok(Self {
            packet: Arc::new(packet),
            width,
            height,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        self.packet.bytes()
    }

    pub fn descriptor(&self) -> &MediaDescriptor {
        self.packet.descriptor()
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

impl From<PromptImage> for PromptMedia {
    fn from(image: PromptImage) -> Self {
        Self(image.packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grayscale(width: u32, height: u32, animated: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, width, height);
            encoder.set_color(png::ColorType::Grayscale);
            if animated {
                encoder.set_animated(1, 0).unwrap();
            }
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&vec![0; width as usize * height as usize])
                .unwrap();
            writer.finish().unwrap();
        }
        bytes
    }

    #[test]
    fn bounds_static_content_and_retains_the_original_packet() {
        let bytes = grayscale(2, 3, false);
        let image = PromptImage::png(bytes.clone()).unwrap();
        assert_eq!(image.dimensions(), (2, 3));
        assert_eq!(image.bytes(), bytes);
        assert_eq!(image.descriptor().bytes, bytes.len());

        assert!(PromptImage::png(grayscale(16_385, 1, false)).is_err());
        assert!(PromptImage::png(grayscale(2, 3, true)).is_err());
        assert!(PromptImage::png(vec![0; PromptImage::MAX_BYTES + 1]).is_err());

        let mut corrupt = bytes;
        let idat = corrupt
            .windows(4)
            .position(|chunk| chunk == b"IDAT")
            .unwrap();
        corrupt[idat + 4] ^= 1;
        assert!(PromptImage::png(corrupt).is_err());
    }
}
