//! Stateless continuations for work listings and Store timeline references.
//! The snapshot cutoff controls membership, not current authority.

#[path = "agent_edges.rs"]
mod agent_edges;
#[path = "agent_page.rs"]
mod agent_page;
#[path = "agent_tree.rs"]
mod agent_tree;
#[path = "agent_tree_cursor.rs"]
mod agent_tree_cursor;
#[path = "turn_page.rs"]
mod turn_page;
#[path = "turn_timeline.rs"]
mod turn_timeline;
pub use turn_timeline::{
    PreparedTurnTimeline, TurnPageDecision, TurnTimelineItem, TurnTimelinePage,
};

use super::{
    authoritative_binding, entity_key, latest, mixed_projection_page, provenance_from_ref,
    root_ref, validate_generation, validate_ref, FiniteExposure, FiniteExposureState,
    JobExposureListItem, Payload, RootRange, ENTITY, PUBLISHED, RESERVED,
};
use crate::{
    db,
    store_scope::{StorePos, StoreScope},
    AgentBindingInfo, Error, PrincipalId, Result, SessionStore,
};
use aw_agent_core::{AgentExecutionBinding, CancellationToken};
use aw_tools::jobs_list::{JobListItem, JobListPage, JobListRequest};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU32, Ordering};

const POSITIONS_LEN: usize = 2 * size_of::<u64>();
const TOKEN_LEN: usize = NONCE_LEN + POSITIONS_LEN + ring::aead::MAX_TAG_LEN;

fn check_cancelled(cancel: &CancellationToken, causal: Option<&CancellationToken>) -> Result<()> {
    if cancel.is_cancelled() || causal.is_some_and(CancellationToken::is_cancelled) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

/// Point lookups only: the projection identifies the reservation, not when it
/// was published. Verify the original event pair before using either position.
fn original_publication(
    tx: &rusqlite::Transaction<'_>,
    initiating_actor: &str,
    binding: &AgentBindingInfo,
    generation: &str,
    canonical_ref: &str,
) -> Result<(FiniteExposure, u64)> {
    const UNAVAILABLE: Error = Error::Denied("finite Job publication unavailable for caller");
    validate_ref(binding, canonical_ref)?;
    let root = latest(tx, generation, canonical_ref)?
        .filter(|row| {
            row.state == FiniteExposureState::Published
                && row.session_id == binding.session_id
                && row.branch_id == binding.branch_id
                && row.domain_handle == binding.domain_handle
                && row.identity_handle == binding.identity_handle
                && row.project_handle == binding.project_handle
        })
        .ok_or(UNAVAILABLE)?;
    let original = provenance_from_ref(canonical_ref, initiating_actor)?;
    let (reserved, published, seq): (String, String, u64) = db(tx
        .query_row(
            "SELECT r.payload_json,p.payload_json,p.seq FROM commit_log r JOIN commit_log p
               ON p.entity_type=r.entity_type AND p.entity_id=r.entity_id AND p.seq>r.seq
             WHERE r.seq=?1 AND r.entity_type=?2 AND r.entity_id=?3 AND r.kind=?4
               AND p.kind=?5 AND r.actor=?6 AND p.actor=r.actor
               AND r.store_id=(SELECT value FROM store_meta WHERE key='store_id')
               AND p.store_id=r.store_id
               AND r.seq=(SELECT seq FROM commit_log WHERE entity_type=r.entity_type
                          AND entity_id=r.entity_id ORDER BY seq LIMIT 1)
               AND p.seq=(SELECT seq FROM commit_log WHERE entity_type=r.entity_type
                          AND entity_id=r.entity_id AND seq>r.seq ORDER BY seq LIMIT 1)",
            params![
                root.position,
                ENTITY,
                entity_key(generation, canonical_ref),
                RESERVED,
                PUBLISHED,
                initiating_actor
            ],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional())?
    .ok_or(UNAVAILABLE)?;
    for (encoded, reservation) in [(reserved, None), (published, Some(root.position))] {
        let fact: Payload = crate::decode(&encoded)?;
        if fact.reservation_position != reservation
            || fact.provenance.as_ref() != Some(&original)
            || fact.generation != root.generation
            || fact.canonical_ref != root.canonical_ref
            || fact.domain_handle != root.domain_handle
            || fact.identity_handle != root.identity_handle
            || fact.project_handle != root.project_handle
            || fact.session_id != root.session_id
            || fact.branch_id != root.branch_id
            || fact.writer_epoch != root.writer_epoch
        {
            return Err(UNAVAILABLE);
        }
    }
    Ok((root, seq))
}

/// Bind to the authoritative Agent and current View, never to an alias.
fn exact_view_binding(
    tx: &rusqlite::Transaction<'_>,
    viewer: &PrincipalId,
    owner: &AgentExecutionBinding,
) -> Result<(AgentBindingInfo, [u8; 32])> {
    let binding = crate::agent_binding_unchecked(tx, owner.session_id(), owner.branch_id())?;
    let access = crate::agent_owner::authorize_access(
        tx,
        viewer,
        crate::agent_owner::AgentKey::new(&binding.session_id, &binding.branch_id),
        crate::SessionParticipationAction::View,
    )?;
    // Binding lookup can resolve a branch name; only the exact ID counts.
    if binding.session_id != owner.session_id()
        || binding.branch_id != owner.branch_id()
        || root_ref(&binding) != owner.canonical_ref()
    {
        return Err(Error::Denied(
            "Job children execution owner binding mismatch",
        ));
    }
    Ok((binding, access.access_generation))
}

/// Ephemeral cursor key for one live finite exposure generation. Holds no rows,
/// traversal state or grants. Share across actor facades, not across restarts.
pub struct JobRootPager {
    generation: String,
    key: LessSafeKey,
    instance: [u8; 32],
    remaining_seals: AtomicU32,
}

impl JobRootPager {
    pub fn new(generation: String) -> Result<Self> {
        validate_generation(&generation)?;
        let mut secret = zeroize::Zeroizing::new([0; 32]);
        getrandom::fill(secret.as_mut())
            .map_err(|_| Error::Storage("cannot initialize Job list cursors"))?;
        let key = UnboundKey::new(&AES_256_GCM, secret.as_ref())
            .map_err(|_| Error::Storage("invalid Job list cursor key"))?;
        Ok(Self {
            generation,
            key: LessSafeKey::new(key),
            instance: Sha256::digest(secret.as_ref()).into(),
            remaining_seals: AtomicU32::new(u32::MAX),
        })
    }

    pub fn generation(&self) -> &str {
        &self.generation
    }

    /// Store component of a host cursor scope. No cursor, enumeration or grant
    /// is issued here. All Nodes share their original root's publication seq.
    pub fn finite_children_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        owner: &AgentExecutionBinding,
        canonical_ref: &str,
        initiating_actor: &str,
        authority_fingerprint: [u8; 32],
    ) -> Result<[u8; 32]> {
        self.finite_list_scope(
            store,
            viewer,
            owner,
            canonical_ref,
            initiating_actor,
            authority_fingerprint,
            None,
            &CancellationToken::new(),
            None,
        )
    }

    /// Prove one local published Job and, for a controlled caller, the original
    /// writer. Direct callers retain the finite-children v1 proof unchanged.
    #[allow(clippy::too_many_arguments)]
    pub fn finite_list_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        owner: &AgentExecutionBinding,
        canonical_ref: &str,
        initiating_actor: &str,
        grant: [u8; 32],
        caller_writer_epoch: Option<u64>,
        cancel: &CancellationToken,
        causal: Option<&CancellationToken>,
    ) -> Result<[u8; 32]> {
        check_cancelled(cancel, causal)?;
        if grant == [0; 32] {
            return Err(Error::Denied(
                "missing finite children authority fingerprint",
            ));
        }
        let mut connection = store.connection()?;
        check_cancelled(cancel, causal)?;
        let tx = db(connection.transaction())?;
        let (binding, access_generation) = exact_view_binding(&tx, viewer, owner)?;
        check_cancelled(cancel, causal)?;
        let domain: &[u8] = if caller_writer_epoch.is_some() {
            b"aw-finite-list-writer-v1\0"
        } else {
            b"aw-finite-children-v1\0"
        };
        let mut hash = self.caller_scope(domain, &StoreScope::load(&tx)?, viewer, &binding, grant);
        hash.update(access_generation);
        check_cancelled(cancel, causal)?;
        if let Some(epoch) = caller_writer_epoch {
            crate::workspace_writer::verify_writer_epoch_for_session(
                &tx,
                &binding.session_id,
                epoch,
            )?;
            hash.update(epoch.to_be_bytes());
            check_cancelled(cancel, causal)?;
        }
        self.bind_original_publication(&tx, &mut hash, &binding, canonical_ref, initiating_actor)?;
        check_cancelled(cancel, causal)?;
        db(tx.commit())?;
        check_cancelled(cancel, causal)?;
        Ok(hash.finalize().into())
    }

    fn bind_original_publication(
        &self,
        tx: &rusqlite::Transaction<'_>,
        hash: &mut Sha256,
        binding: &AgentBindingInfo,
        canonical_ref: &str,
        initiating_actor: &str,
    ) -> Result<()> {
        let (root, published_at) = original_publication(
            tx,
            initiating_actor,
            binding,
            self.generation(),
            canonical_ref,
        )?;
        hash.update((initiating_actor.len() as u64).to_be_bytes());
        hash.update(initiating_actor.as_bytes());
        hash.update((canonical_ref.len() as u64).to_be_bytes());
        hash.update(canonical_ref.as_bytes());
        hash.update(root.writer_epoch.to_be_bytes());
        hash.update(root.position.to_be_bytes());
        hash.update(published_at.to_be_bytes());
        Ok(())
    }

    pub fn page(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        request: JobListRequest,
    ) -> Result<JobListPage> {
        if !(1..=aw_tools::filesystem::job_manager::MAX_JOB_LIST_PAGE).contains(&request.limit)
            || request.authority_fingerprint == [0; 32]
        {
            return Err(Error::Denied("invalid mixed Job-list request"));
        }
        let (scope, through, rows) = {
            let mut connection = store.connection()?;
            let tx = db(connection.transaction())?;
            let actual = authoritative_binding(&tx, actor, binding)?;
            let store_scope = StoreScope::load(&tx)?;
            let scope: [u8; 32] = self
                .caller_scope(
                    b"aw-mixed-root-page-v2\0",
                    &store_scope,
                    actor,
                    &actual,
                    request.authority_fingerprint,
                )
                .finalize()
                .into();
            let (through, range) = match request.cursor.as_deref() {
                None => (
                    StorePos::tail(&tx)?,
                    RootRange {
                        before: None,
                        published_through: None,
                    },
                ),
                Some(cursor) => {
                    let (head, before) = self.decode(cursor, &scope)?;
                    (
                        head,
                        RootRange {
                            before: Some(before),
                            published_through: Some(head),
                        },
                    )
                }
            };
            // First-page rows and head share one SQLite snapshot. On resume we
            // read current ACLs and require actual publication by that same head.
            let rows = mixed_projection_page(
                &tx,
                actor,
                &actual,
                &self.generation,
                range,
                request.limit + 1,
            )?;
            db(tx.commit())?;
            (scope, through, rows)
        };
        self.seal_page(&scope, through, rows, request.limit)
    }

    // Both direct-child slices order by unique original commit positions.
    fn child_range(
        &self,
        tx: &rusqlite::Transaction<'_>,
        cursor: Option<&str>,
        scope: &[u8; 32],
    ) -> Result<(StorePos, u64)> {
        if let Some(cursor) = cursor {
            let (through, before) = self.decode(cursor, scope)?;
            Ok((through, before - 1)) // decode requires 0 < before <= through
        } else {
            let through = StorePos::tail(tx)?;
            Ok((through, through.get()))
        }
    }

    fn seal_page(
        &self,
        scope: &[u8; 32],
        through: StorePos,
        mut rows: Vec<JobExposureListItem>,
        limit: usize,
    ) -> Result<JobListPage> {
        let more = rows.len() > limit;
        rows.truncate(limit);
        self.reserve_seals(rows.len())?;
        let items = rows
            .into_iter()
            .map(|row| {
                Ok(JobListItem {
                    reference: row.canonical_ref,
                    after_cursor: self.encode(scope, through, row.position)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let next_cursor = items
            .last()
            .filter(|_| more)
            .map(|item| item.after_cursor.clone());
        Ok(JobListPage { items, next_cursor })
    }

    fn caller_scope(
        &self,
        domain: &[u8],
        store: &StoreScope,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        grant: [u8; 32],
    ) -> Sha256 {
        let mut hash = Sha256::new();
        hash.update(domain);
        for part in [
            store.id().as_str(),
            self.generation(),
            actor.as_str(),
            &binding.session_id,
            &binding.branch_id,
            &binding.domain_handle,
            &binding.identity_handle,
            &binding.project_handle,
            &binding.agent_handle,
        ] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        hash.update(store.restore_generation().to_be_bytes());
        hash.update(grant);
        hash
    }

    fn reserve_seals(&self, count: usize) -> Result<()> {
        // GCM with random 96-bit IVs: at most 2^32 seals per key. Reserve once
        // per bounded page; never expose a shared activity counter in a token.
        self.remaining_seals
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                n.checked_sub(u32::try_from(count).ok()?)
            })
            .map_err(|_| Error::Limit("Job list cursor key exhausted"))?;
        Ok(())
    }

    // Do not disclose global Store activity through a plaintext commit tail.
    // Fixed-size nonce | encrypted (through, before) | authentication tag.
    fn encode(&self, scope: &[u8; 32], through: StorePos, before: u64) -> Result<String> {
        let mut frame = [0; POSITIONS_LEN];
        frame[..8].copy_from_slice(&through.get().to_be_bytes());
        frame[8..].copy_from_slice(&before.to_be_bytes());
        self.seal_frame::<TOKEN_LEN>(scope, &frame)
    }

    // Caller reserves the shared random-IV seal budget for the entire page.
    fn seal_frame<const RAW: usize>(&self, scope: &[u8; 32], frame: &[u8]) -> Result<String> {
        let mut raw = [0; RAW];
        let (nonce, body) = raw.split_first_chunk_mut::<NONCE_LEN>().unwrap();
        getrandom::fill(nonce).map_err(|_| Error::Storage("cannot mint Job list cursor"))?;
        let (positions, tag) = body.split_at_mut(frame.len());
        positions.copy_from_slice(frame);
        let mac = self
            .key
            .seal_in_place_separate_tag(
                Nonce::assume_unique_for_key(*nonce),
                Aad::from(scope),
                positions,
            )
            .map_err(|_| Error::Storage("cannot seal Job list cursor"))?;
        tag.copy_from_slice(mac.as_ref());
        Ok(URL_SAFE_NO_PAD.encode(raw))
    }

    fn open_frame<const RAW: usize, const FRAME: usize>(
        &self,
        cursor: &str,
        scope: &[u8; 32],
    ) -> Option<[u8; FRAME]> {
        let mut raw = [0; RAW];
        if Some(cursor.len()) != base64::encoded_len(RAW, false)
            || URL_SAFE_NO_PAD.decode_slice(cursor, &mut raw) != Ok(RAW)
        {
            return None;
        }
        let (nonce, body) = raw.split_first_chunk_mut::<NONCE_LEN>()?;
        self.key
            .open_in_place(Nonce::assume_unique_for_key(*nonce), Aad::from(scope), body)
            .ok()?
            .try_into()
            .ok()
    }

    fn decode(&self, cursor: &str, scope: &[u8; 32]) -> Result<(StorePos, u64)> {
        const STALE: Error = Error::Denied("invalid or stale mixed Job-list cursor");
        let positions = self
            .open_frame::<TOKEN_LEN, POSITIONS_LEN>(cursor, scope)
            .ok_or(STALE)?;
        let (through, before) = positions.split_at(8);
        let through = u64::from_be_bytes(through.try_into().map_err(|_| STALE)?);
        let before = u64::from_be_bytes(before.try_into().map_err(|_| STALE)?);
        if before == 0 || before > through || through > i64::MAX as u64 {
            return Err(STALE);
        }
        Ok((StorePos::new(through), before))
    }
}
