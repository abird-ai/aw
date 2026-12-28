//! Map finalized, already authorized owner facts into the narrow attached
//! payload profiles. No lookup, cursor issuance, credit, grant or effect.
//! A Store preview/unfinished draft is *not* a releasable page. The future
//! sender must revalidate original authority and fit the entire encoding
//! before disclosure/credit; `JobPayload::validate_for` checks correlation only.

use aw_control::{
    job_contracts::payload::{
        AckBoundary, AckReceipt, FiniteRef, Stream, StreamPage, TurnChildren, MAX_CHILDREN,
        MAX_STREAM_BYTES,
    },
    BinaryStreamPage, OperationKey, TurnRef,
};
use aw_tools::{
    filesystem::job_manager::{OutputAck, OutputPage, OutputStream},
    jobs_list::JobListPage,
};

/// The selector and limit belong to the original page plan. Never synthesize
/// a continuation or serialize an internal proof, producer or lookahead row.
pub fn turn_children(
    turn: TurnRef,
    after: Option<String>,
    limit: u16,
    page: JobListPage,
) -> Result<TurnChildren, &'static str> {
    if !(1..=MAX_CHILDREN).contains(&usize::from(limit))
        || page.items.len() > usize::from(limit)
        || page
            .next_cursor
            .as_ref()
            .is_some_and(|n| page.items.last().is_none_or(|row| &row.after_cursor != n))
    {
        return Err("invalid original Turn child page");
    }
    let children = page
        .items
        .into_iter()
        .map(|row| FiniteRef::try_from(row.reference).map_err(|_| "invalid original finite ref"))
        .collect::<Result<_, _>>()?;
    Ok(TurnChildren {
        turn,
        after,
        limit,
        children,
        next_cursor: page.next_cursor,
    })
}

/// A binary page or a split UTF-8 scalar cannot be represented losslessly by
/// this text-only profile. Refuse; do not advance the offset or claim delivery.
pub fn stream_page(
    target: FiniteRef,
    stream: OutputStream,
    limit: u16,
    page: OutputPage,
) -> Result<StreamPage, &'static str> {
    binary_stream_page(target, stream, limit, page)?
        .into_text()
        .map_err(|_| {
            "finite streams require UTF-8 text. Choose an offset and limit on character boundaries"
        })
}

/// Move the retained raw bytes into the portable page without copying or encoding them.
pub fn binary_stream_page(
    target: FiniteRef,
    stream: OutputStream,
    limit: u16,
    page: OutputPage,
) -> Result<BinaryStreamPage, &'static str> {
    if !(1..=MAX_STREAM_BYTES).contains(&usize::from(limit))
        || page.bytes.len() > usize::from(limit)
    {
        return Err("original stream page exceeds bound");
    }
    let stream = match stream {
        OutputStream::Stdout => Stream::Stdout,
        OutputStream::Stderr => Stream::Stderr,
        OutputStream::Result => Stream::Result,
    };
    Ok(BinaryStreamPage {
        target,
        stream,
        limit,
        offset: page.offset.into(),
        bytes: page.bytes,
        next_offset: page.next_offset.map(Into::into),
        retained_bytes: page.retained_bytes.into(),
        total_bytes: page.observed_bytes.into(),
        truncated: page.truncated,
        writer_finished: page.writer_finished,
    })
}

/// Only for a key already bound to the original mutation. An unkeyed native
/// ACK cannot acquire public replay custody by calling this conversion.
pub fn ack_receipt(
    operation_key: OperationKey,
    target: FiniteRef,
    boundary: AckBoundary,
    fact: OutputAck,
) -> AckReceipt {
    AckReceipt {
        operation_key,
        target,
        boundary,
        changed: fact.changed,
        released: fact.released,
    }
}
