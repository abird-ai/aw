//! Additional prompt formats beyond the lightweight PNG path.
use super::{
    prompt_media::{check_dimensions, MAX_SIDE},
    MediaKind, MediaPacket, PromptMedia,
};
use anyhow::{bail, ensure, Context, Result};
use std::io::{BufRead, Cursor};

pub(super) fn check(packet: &MediaPacket) -> Result<()> {
    let data = packet.bytes();
    match packet.descriptor().mime {
        "image/jpeg" => check_jpeg(data),
        "image/gif" => check_gif(data),
        "image/webp" => check_webp(data),
        "audio/wav" => check_wav(data),
        "audio/mpeg" => check_mp3(data),
        "video/mp4" | "video/webm" | "audio/mp4" | "audio/webm" | "audio/flac" | "audio/ogg" => {
            Ok(())
        }
        _ => bail!("unrecognized prompt media format"),
    }
}

// ID3 is metadata shared by several file formats. Confirm a Layer III frame
// follows any leading tags before declaring a recording to be MP3.
fn check_mp3(mut data: &[u8]) -> Result<()> {
    while data.starts_with(b"ID3") {
        let (header, body) = data
            .split_first_chunk::<10>()
            .context("incomplete ID3 header")?;
        ensure!((2..=4).contains(&header[3]), "invalid ID3 version");
        let mut size = 0usize;
        for &part in &header[6..10] {
            ensure!(part < 128, "invalid ID3 size");
            size = (size << 7) | usize::from(part);
        }
        if header[3] == 4 && header[5] & 0x10 != 0 {
            size += 10;
        }
        data = body.get(size..).context("incomplete ID3 tag")?;
    }
    ensure!(
        data.len() > 4 && super::starts_mp3_frame(data),
        "expected MP3 frame data"
    );
    Ok(())
}

// A shared container can carry either audio or video. Read its track headers
// before selecting a MIME type. Neither reader decodes the recordings.
pub(super) fn container_type(mut data: &[u8]) -> Option<(MediaKind, &'static str)> {
    if data.len() > PromptMedia::MAX_BYTES {
        return None;
    }
    let (video, audio, video_mime, audio_mime) = if data.starts_with(b"\x1a\x45\xdf\xa3") {
        use matroska_demuxer::{MatroskaFile, TrackType};
        let file = MatroskaFile::open(Cursor::new(data)).ok()?;
        if file.ebml_header().doc_type() != "webm" {
            return None;
        }
        let has = |kind| file.tracks().iter().any(|t| t.track_type() == kind);
        (
            has(TrackType::Video),
            has(TrackType::Audio),
            "video/webm",
            "audio/webm",
        )
    } else if data.get(4..8) == Some(b"ftyp")
        && matches!(
            data.get(8..12),
            Some(
                b"isom"
                    | b"mp41"
                    | b"mp42"
                    | b"avc1"
                    | b"M4V "
                    | b"M4A "
                    | b"dash"
                    | [b'i', b's', b'o', b'2'..=b'9']
            )
        )
    {
        use mp4parse::TrackType;
        let movie = mp4parse::read_mp4(&mut data).ok()?;
        let has = |kind| movie.tracks.iter().any(|t| t.track_type == kind);
        (
            has(TrackType::Video),
            has(TrackType::Audio),
            "video/mp4",
            "audio/mp4",
        )
    } else {
        return None;
    };
    if video {
        Some((MediaKind::Resource, video_mime))
    } else if audio {
        Some((MediaKind::Audio, audio_mime))
    } else {
        None
    }
}

// RIFF containers use little-endian, word-aligned chunks after the form type.
fn visit_riff_chunks(
    bytes: &[u8],
    mut visit: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<()> {
    let length = u32::from_le_bytes(bytes[4..8].try_into()?);
    ensure!(
        u64::from(length) + 8 == bytes.len() as u64,
        "invalid RIFF size"
    );
    let mut chunks = &bytes[12..];
    while !chunks.is_empty() {
        let (header, body) = chunks
            .split_first_chunk::<8>()
            .context("incomplete RIFF chunk header")?;
        let len = u32::from_le_bytes(header[4..8].try_into()?) as usize;
        let (payload, rest) = body
            .split_at_checked(len)
            .context("incomplete RIFF chunk")?;
        visit(&header[..4], payload)?;
        chunks = if len % 2 == 1 && !rest.is_empty() {
            &rest[1..]
        } else {
            rest
        };
    }
    Ok(())
}

fn check_wav(bytes: &[u8]) -> Result<()> {
    let mut format = false;
    let mut samples = false;
    visit_riff_chunks(bytes, |kind, chunk| {
        match kind {
            b"fmt " => format = chunk.len() >= 16 && chunk[2..4] != [0; 2] && chunk[4..8] != [0; 4],
            b"data" => samples |= !chunk.is_empty(),
            _ => {}
        }
        Ok(())
    })?;
    ensure!(format && samples, "WAVE requires a format and sample data");
    Ok(())
}

fn check_jpeg(bytes: &[u8]) -> Result<()> {
    use zune_jpeg::{zune_core::options::DecoderOptions, JpegDecoder};
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(MAX_SIDE as usize)
        .set_max_height(MAX_SIDE as usize);
    let mut cursor = Cursor::new(bytes);
    let mut decoder = JpegDecoder::new_with_options(&mut cursor, options);
    decoder.decode_headers().context("invalid JPEG header")?;
    let (width, height) = decoder.dimensions().context("missing JPEG dimensions")?;
    check_dimensions(width as u32, height as u32)?;
    ensure!(bytes.ends_with(&[0xff, 0xd9]), "incomplete JPEG");
    decoder.decode().context("invalid JPEG image data")?;
    ensure!(
        cursor.position() == bytes.len() as u64,
        "unexpected bytes after JPEG"
    );
    Ok(())
}

fn check_gif(bytes: &[u8]) -> Result<()> {
    let mut options = gif::DecodeOptions::new();
    options.check_frame_consistency(true);
    options.check_lzw_end_code(true);
    let mut decoder = options.read_info(bytes).context("invalid GIF header")?;
    check_dimensions(decoder.width().into(), decoder.height().into())?;
    decoder.read_next_frame()?.context("empty GIF")?;
    ensure!(
        decoder.next_frame_info()?.is_none(),
        "expected a static GIF"
    );
    ensure!(
        decoder.into_inner().fill_buf()?.is_empty(),
        "unexpected bytes after GIF"
    );
    Ok(())
}

fn check_webp(bytes: &[u8]) -> Result<()> {
    // Extended WebP declares the canvas and VP8 frame sizes separately. Bound
    // the inner frame before the lossy decoder allocates its YUV buffers.
    visit_riff_chunks(bytes, |kind, payload| {
        match kind {
            b"VP8 " => {
                let header = payload
                    .first_chunk::<10>()
                    .context("incomplete VP8 header")?;
                let side = |low, high| u32::from(u16::from_le_bytes([low, high]) & 0x3fff);
                check_dimensions(side(header[6], header[7]), side(header[8], header[9]))?;
            }
            b"ANIM" | b"ANMF" => bail!("expected a static WebP"),
            _ => {}
        }
        Ok(())
    })?;
    let mut decoder =
        image_webp::WebPDecoder::new(Cursor::new(bytes)).context("invalid WebP header")?;
    let (width, height) = decoder.dimensions();
    check_dimensions(width, height)?;
    ensure!(!decoder.is_animated(), "expected a static WebP");
    let size = decoder
        .output_buffer_size()
        .context("invalid WebP pixel count")?;
    decoder
        .read_image(&mut vec![0; size])
        .context("invalid WebP image data")?;
    Ok(())
}
