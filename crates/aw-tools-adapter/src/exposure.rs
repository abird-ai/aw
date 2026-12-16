//! Project-scoped root ordering. Reservations own order and capacity;
//! publication makes an owner visible. Neither stores lifecycle or output.

use crate::{Error, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::Mac as _;
use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ExposureOwner {
    Finite(String),
    #[allow(dead_code)]
    Agent(String),
}

// Random handles keep both the cutoff and scan position private on the wire.
type Handle = [u8; 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExposureCursor {
    through: Handle,
    after: Handle,
}

/// One original host and authority fingerprint per page, including every row token.
pub(crate) struct ExposureCursors(hmac::Hmac<sha2::Sha256>);

impl ExposureCursors {
    pub(crate) fn new(key: &[u8; 32], grant: &[u8; 32]) -> Self {
        Self::scoped(b"aw-job-root-window-v1\0", key, grant)
    }

    fn scoped(domain: &[u8], key: &[u8; 32], grant: &[u8; 32]) -> Self {
        let mut mac = hmac::Hmac::new_from_slice(key).expect("HMAC accepts a 32-byte key");
        mac.update(domain);
        mac.update(grant);
        Self(mac)
    }

    fn mac(&self, payload: &[u8]) -> hmac::Hmac<sha2::Sha256> {
        let mut mac = self.0.clone();
        mac.update(payload);
        mac
    }

    pub(crate) fn encode(&self, cursor: ExposureCursor) -> String {
        let mut token = [0; 64];
        token[..16].copy_from_slice(&cursor.through);
        token[16..32].copy_from_slice(&cursor.after);
        self.seal(token)
    }

    pub(crate) fn decode(&self, encoded: &str) -> Result<ExposureCursor> {
        let token = self.open::<64>(encoded)?;
        Ok(ExposureCursor {
            through: token[..16].try_into().unwrap(),
            after: token[16..32].try_into().unwrap(),
        })
    }

    pub(crate) fn finite(
        mut self,
        traversal: crate::jobs_list::FiniteTraversal,
        anchor: &str,
        publication: Handle,
        durable: Option<[u8; 32]>,
    ) -> Self {
        self.0.update(match traversal {
            crate::jobs_list::FiniteTraversal::Children => b"finite-children-v1\0",
            crate::jobs_list::FiniteTraversal::Tree => b"finite-tree-v1\0",
        });
        self.0.update(&publication);
        self.0.update(&(anchor.len() as u64).to_le_bytes());
        self.0.update(anchor.as_bytes());
        if let Some(proof) = durable {
            self.0.update(&proof);
        }
        self
    }

    // Only the already rendered public coordinate is visible; no Store position.
    pub(crate) fn encode_index(&self, coordinate: u32) -> String {
        let mut token = [0; 36];
        token[..4].copy_from_slice(&coordinate.to_be_bytes());
        self.seal(token)
    }

    pub(crate) fn decode_index(&self, encoded: &str) -> Result<u32> {
        let token = self.open::<36>(encoded)?;
        Ok(u32::from_be_bytes(token[..4].try_into().unwrap()))
    }

    fn seal<const N: usize>(&self, mut token: [u8; N]) -> String {
        let (payload, tag) = token.split_at_mut(N - 32);
        tag.copy_from_slice(&self.mac(payload).finalize().into_bytes());
        URL_SAFE_NO_PAD.encode(token)
    }

    fn open<const N: usize>(&self, encoded: &str) -> Result<[u8; N]> {
        let mut token = [0; N];
        if Some(encoded.len()) != base64::encoded_len(N, false)
            || URL_SAFE_NO_PAD.decode_slice(encoded, &mut token) != Ok(N)
        {
            return Err(Error::Denied("invalid jobs_list cursor"));
        }
        let (payload, tag) = token.split_at(N - 32);
        self.mac(payload)
            .verify_slice(tag)
            .map_err(|_| Error::Denied("jobs_list cursor is stale or unauthorized"))?;
        Ok(token)
    }
}

/// Authenticates the rendered row index without copying the ref or filter into the token.
/// The caller supplies current disclosure authority; a cursor does not grant it.
pub struct HistoryCursors(ExposureCursors);

impl HistoryCursors {
    pub fn new(key: &[u8; 32], disclosure: &[u8; 32], reference: &str, selection: &str) -> Self {
        let mut scope = ExposureCursors::scoped(b"aw-agent-history-cursor-v2\0", key, disclosure);
        for part in [reference, selection] {
            scope.0.update(&(part.len() as u64).to_be_bytes());
            scope.0.update(part.as_bytes());
        }
        Self(scope)
    }

    pub fn encode(&self, index: usize) -> Result<String> {
        let index = u32::try_from(index).map_err(|_| Error::Limit("Agent history cursor index"))?;
        Ok(self.0.encode_index(index))
    }

    pub fn decode(&self, encoded: &str) -> Result<usize> {
        self.0
            .decode_index(encoded)
            .map(|index| index as usize)
            .map_err(|_| Error::Denied("invalid or stale Agent history cursor"))
    }
}

/// Host-authenticated frontier around the Store's opaque, per-row AEAD cursor.
/// Opening the wrapper does not validate the Store cut or authorize disclosure.
pub(crate) struct TreeCursors<const MAX_INNER: usize>(hmac::Hmac<sha2::Sha256>);

// A Turn row seal carries the cut, publication and reference identity (70
// characters). Agent trees also carry a fixed-width private path.
pub(crate) type TurnTreeCursors = TreeCursors<72>;
pub(crate) type AgentTreeCursors = TreeCursors<160>;

pub(crate) struct TurnTreeFrontier {
    pub(crate) inner: String,
    /// None: after the subtree. Some: inclusive Store resume at this Graph,
    /// after the root (0) or the last emitted public Node coordinate.
    pub(crate) node: Option<u32>,
    root_tag: Option<[u8; 32]>,
}

impl TurnTreeCursors {
    pub(crate) fn new(key: &[u8; 32], canonical_turn: &str, grant: &[u8; 32]) -> Self {
        Self::scoped(b"aw-job-turn-tree-v1\0", key, canonical_turn, grant)
    }
}

impl AgentTreeCursors {
    pub(crate) fn new(key: &[u8; 32], canonical_agent: &str, grant: &[u8; 32]) -> Self {
        Self::scoped(b"aw-job-agent-tree-v1\0", key, canonical_agent, grant)
    }
}

impl<const MAX_INNER: usize> TreeCursors<MAX_INNER> {
    const VERSION: u8 = 1;
    const MAX_INNER: usize = MAX_INNER;
    const MAX_ENCODED: usize =
        base64::encoded_len(2 + Self::MAX_INNER + 4 + 32 + 32, false).unwrap();
    const INVALID: Error = Error::Denied("invalid or stale Job tree cursor");

    fn scoped(domain: &[u8], key: &[u8; 32], anchor: &str, grant: &[u8; 32]) -> Self {
        let mut mac = hmac::Hmac::new_from_slice(key).expect("32-byte key");
        mac.update(domain);
        mac.update(grant);
        mac.update(&(anchor.len() as u64).to_be_bytes());
        mac.update(anchor.as_bytes());
        Self(mac)
    }

    fn valid_inner(inner: &str) -> bool {
        (1..=MAX_INNER).contains(&inner.len()) && inner.bytes().all(|b| b.is_ascii_graphic())
    }

    fn frame_mac(&self, payload: &[u8]) -> hmac::Hmac<sha2::Sha256> {
        self.0
            .clone()
            .chain_update(b"frame\0")
            .chain_update(payload)
    }

    // Bind the ref to this fresh Store seal; no stable ref digest on the wire.
    fn root_mac(&self, inner: &str, root: &str) -> hmac::Hmac<sha2::Sha256> {
        self.0
            .clone()
            .chain_update(b"root\0")
            .chain_update((inner.len() as u64).to_be_bytes())
            .chain_update(inner.as_bytes())
            .chain_update(root.as_bytes())
    }

    // version | inner length | inner | optional (coordinate, root tag) | frame tag
    pub(crate) fn encode(&self, inner: &str, node: Option<u32>, root: &str) -> Result<String> {
        if !Self::valid_inner(inner) {
            return Err(Error::Protocol("invalid Store row cursor"));
        }
        let mut raw =
            Vec::with_capacity(2 + inner.len() + if node.is_some() { 36 } else { 0 } + 32);
        raw.extend_from_slice(&[Self::VERSION, inner.len() as u8]);
        raw.extend_from_slice(inner.as_bytes());
        if let Some(n) = node {
            raw.extend_from_slice(&n.to_be_bytes());
            raw.extend_from_slice(&self.root_mac(inner, root).finalize().into_bytes());
        }
        let tag = self.frame_mac(&raw).finalize().into_bytes();
        raw.extend_from_slice(&tag);
        Ok(URL_SAFE_NO_PAD.encode(raw))
    }

    pub(crate) fn decode(&self, encoded: &str) -> Result<TurnTreeFrontier> {
        if encoded.len() > Self::MAX_ENCODED {
            return Err(Self::INVALID);
        }
        let raw = URL_SAFE_NO_PAD.decode(encoded).map_err(|_| Self::INVALID)?;
        let (payload, tag) = raw.split_last_chunk::<32>().ok_or(Self::INVALID)?;
        self.frame_mac(payload)
            .verify_slice(tag)
            .map_err(|_| Self::INVALID)?;
        let (&[version, len], body) = payload.split_first_chunk::<2>().ok_or(Self::INVALID)?;
        if version != Self::VERSION {
            return Err(Self::INVALID);
        }
        let (inner, suffix) = body
            .split_at_checked(usize::from(len))
            .ok_or(Self::INVALID)?;
        let inner = std::str::from_utf8(inner).map_err(|_| Self::INVALID)?;
        if !Self::valid_inner(inner) {
            return Err(Self::INVALID);
        }
        let (node, root_tag) = if suffix.is_empty() {
            (None, None)
        } else {
            let (n, tag) = suffix.split_first_chunk::<4>().ok_or(Self::INVALID)?;
            (
                Some(u32::from_be_bytes(*n)),
                Some(tag.try_into().map_err(|_| Self::INVALID)?),
            )
        };
        Ok(TurnTreeFrontier {
            inner: inner.to_owned(),
            node,
            root_tag,
        })
    }

    /// Check the first Store-authenticated row only on inclusive resume.
    pub(crate) fn check_root(&self, frontier: &TurnTreeFrontier, root: &str) -> Result<()> {
        match (frontier.node, &frontier.root_tag) {
            (None, None) => Ok(()),
            (Some(_), Some(tag)) => self
                .root_mac(&frontier.inner, root)
                .verify_slice(tag)
                .map_err(|_| Self::INVALID),
            _ => Err(Self::INVALID),
        }
    }
}

pub(crate) struct ExposureItem {
    pub owner: ExposureOwner,
    pub cursor: ExposureCursor,
}

/// An index spans host generations. Bind the exact canonical ref to the host's
/// private key; pin its routing epoch before the first Store reservation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct FiniteOrigin {
    producer: [u8; 32],
    route: Option<u64>,
}

impl FiniteOrigin {
    pub(crate) fn new(key: &[u8; 32], reference: &str, route: Option<u64>) -> Self {
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key).expect("32-byte key");
        mac.update(b"aw-finite-publication-owner-v1\0");
        mac.update(reference.as_bytes());
        Self {
            producer: mac.finalize().into_bytes().into(),
            route,
        }
    }
}

struct Entry {
    owner: ExposureOwner,
    position: u64,
    published_at: usize,          // zero while reserved
    origin: Option<FiniteOrigin>, // immutable through retirement
    older: Option<Handle>,
    // Only out-of-order publication revises a previously published row's link.
    // At most one appended link across the entire index per publication.
    splices: Vec<(usize, Handle)>,
}

#[derive(Default)]
struct State {
    last_position: u64,
    owners: HashMap<ExposureOwner, Handle>,
    entries: HashMap<Handle, Entry>,
    order: BTreeMap<u64, Handle>,
    latest: Option<Handle>,
}

impl State {
    fn finite(&self, id: &str, origin: FiniteOrigin) -> Result<Handle> {
        self.owners
            .get(&ExposureOwner::Finite(id.to_owned()))
            .copied()
            .filter(|h| self.entries[h].origin == Some(origin))
            .ok_or(Error::Denied("finite Job publication origin unavailable"))
    }

    fn reserve(
        &mut self,
        owner: ExposureOwner,
        capacity: usize,
        origin: Option<FiniteOrigin>,
    ) -> Result<Handle> {
        if let Some(&handle) = self.owners.get(&owner) {
            if origin.is_some() {
                return Err(Error::Conflict("duplicate finite Job reservation"));
            }
            return Ok(handle);
        }
        if self.entries.len() >= capacity {
            return Err(Error::Limit(
                "Job exposure recoverability capacity exhausted",
            ));
        }
        // Allocate identity before the effect. Publishing a reservation needs no entropy.
        let mut handle = [0; 16];
        getrandom::fill(&mut handle)
            .map_err(|_| Error::Config("OS randomness unavailable".into()))?;
        if self.entries.contains_key(&handle) {
            return Err(Error::Conflict("Job exposure handle collision"));
        }
        self.last_position = self
            .last_position
            .checked_add(1)
            .ok_or(Error::Limit("Job exposure sequence exhausted"))?;
        self.owners.insert(owner.clone(), handle);
        self.entries.insert(
            handle,
            Entry {
                owner,
                position: self.last_position,
                published_at: 0,
                origin,
                older: None,
                splices: Vec::new(),
            },
        );
        Ok(handle)
    }
}

impl Entry {
    // A run of later publications costs a binary search, not a row scan.
    fn older_at(&self, cut: usize) -> Option<Handle> {
        let n = self.splices.partition_point(|(rev, _)| *rev <= cut);
        self.splices[..n].last().map(|(_, id)| *id).or(self.older)
    }
}

pub(crate) struct ExposureIndex {
    max_entries: usize,
    state: Mutex<State>,
}

impl ExposureIndex {
    pub(crate) fn new(max_entries: usize) -> Result<Self> {
        if max_entries == 0 {
            return Err(Error::Config(
                "Job exposure index requires positive capacity".into(),
            ));
        }
        Ok(Self {
            max_entries,
            state: Mutex::new(State::default()),
        })
    }

    fn state(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| Error::Protocol("Job exposure index poisoned"))
    }

    pub(crate) fn reserve_finite(&self, id: &str, origin: FiniteOrigin) -> Result<()> {
        self.state()?.reserve(
            ExposureOwner::Finite(id.to_owned()),
            self.max_entries,
            Some(origin),
        )?;
        Ok(())
    }

    pub(crate) fn check_reservation(&self, id: &str, origin: FiniteOrigin) -> Result<()> {
        self.state()?.finite(id, origin).map(drop)
    }

    /// A Store-listed local row needs the original host/ref, not a particular
    /// slot incarnation. Routed reads additionally pin the publication epoch.
    pub(crate) fn is_list_publication(&self, id: &str, origin: FiniteOrigin) -> Result<bool> {
        let state = self.state()?;
        let entry = state
            .owners
            .get(&ExposureOwner::Finite(id.to_owned()))
            .map(|h| &state.entries[h])
            .filter(|e| {
                e.origin.is_some_and(|o| {
                    o.route.is_some()
                        && o.producer == origin.producer
                        && origin.route.is_none_or(|epoch| o.route == Some(epoch))
                })
            })
            .ok_or(Error::Denied("finite Job publication origin unavailable"))?;
        Ok(entry.published_at != 0)
    }

    pub(crate) fn finite_publication(&self, id: &str, routed: bool) -> Result<Handle> {
        let state = self.state()?;
        state
            .owners
            .get(&ExposureOwner::Finite(id.to_owned()))
            .copied()
            .filter(|handle| {
                let entry = &state.entries[handle];
                entry.published_at != 0
                    && (routed || entry.origin.is_some_and(|o| o.route.is_none()))
            })
            .ok_or(Error::Denied("finite child anchor unavailable"))
    }

    pub(crate) fn publish_finite(&self, id: &str, origin: FiniteOrigin) -> Result<u64> {
        let mut state = self.state()?;
        let handle = state.finite(id, origin)?;
        Ok(Self::publish(&mut state, handle))
    }

    /// Phase-3 hook; Agent creation remains with its authoritative owner.
    #[allow(dead_code)]
    pub(crate) fn publish_agent(&self, canonical_ref: &str) -> Result<u64> {
        let mut state = self.state()?;
        let handle = state.reserve(
            ExposureOwner::Agent(canonical_ref.to_owned()),
            self.max_entries,
            None,
        )?;
        Ok(Self::publish(&mut state, handle))
    }

    fn publish(state: &mut State, id: Handle) -> u64 {
        let entry = &state.entries[&id];
        let position = entry.position;
        if entry.published_at != 0 {
            return position;
        }
        let older = state.order.range(..position).next_back().map(|(_, h)| *h);
        let published_at = state.order.len() + 1;
        if let Some(newer) = state.order.range(position..).next().map(|(_, h)| *h) {
            state
                .entries
                .get_mut(&newer)
                .unwrap()
                .splices
                .push((published_at, id));
        }
        state.order.insert(position, id);
        let entry = state.entries.get_mut(&id).unwrap();
        entry.published_at = published_at;
        entry.older = older;
        state.latest = Some(id);
        position
    }

    /// The producer discarded its hidden Job. Retire local capacity; only the
    /// original routing epoch (if any) may receive the durable cleanup.
    pub(crate) fn release_unpublished_finite(
        &self,
        id: &str,
        origin: FiniteOrigin,
    ) -> Result<Option<u64>> {
        let owner = ExposureOwner::Finite(id.to_owned());
        let mut state = self.state()?;
        let handle = *state
            .owners
            .get(&owner)
            .ok_or(Error::Denied("finite Job reservation unavailable"))?;
        let entry = &state.entries[&handle];
        let reserved = entry
            .origin
            .ok_or(Error::Protocol("missing finite reservation origin"))?;
        if reserved.producer != origin.producer {
            return Err(Error::Denied(
                "finite Job reservation belongs to another host",
            ));
        }
        if entry.published_at != 0 {
            return Err(Error::Conflict(
                "published Job exposure cannot be released as hidden",
            ));
        }
        state.entries.remove(&handle);
        state.owners.remove(&owner);
        Ok(reserved.route)
    }

    pub(crate) fn list(
        &self,
        cursor: Option<&ExposureCursor>,
        limit: usize,
    ) -> Result<(Vec<ExposureItem>, Option<ExposureCursor>)> {
        if limit == 0 || limit > self.max_entries {
            return Err(Error::Denied("invalid Job exposure list limit"));
        }
        let state = self.state()?;
        let (through, cut, mut next) = match cursor {
            Some(c) => {
                const STALE: Error = Error::Denied("invalid or stale Job exposure cursor");
                let cut = state.entries.get(&c.through).ok_or(STALE)?.published_at;
                let after = state.entries.get(&c.after).ok_or(STALE)?;
                if after.published_at == 0 || after.published_at > cut {
                    return Err(STALE);
                }
                (c.through, cut, after.older_at(cut))
            }
            None => match state.latest {
                None => return Ok((Vec::new(), None)),
                Some(through) => (
                    through,
                    state.order.len(),
                    state.order.last_key_value().map(|(_, h)| *h),
                ),
            },
        };
        let mut items = Vec::new();
        while let Some(after) = next {
            let entry = &state.entries[&after];
            let cursor = ExposureCursor { through, after };
            items.push(ExposureItem {
                owner: entry.owner.clone(),
                cursor,
            });
            next = entry.older_at(cut);
            if items.len() == limit {
                return Ok((items, next.map(|_| cursor)));
            }
        }
        Ok((items, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: FiniteOrigin = FiniteOrigin {
        producer: [1; 32],
        route: None,
    };
    const ROUTED: FiniteOrigin = FiniteOrigin {
        producer: [1; 32],
        route: Some(1),
    };

    #[test]
    fn turn_tree_frontiers_bind_only_an_inclusive_resume_to_its_graph() {
        let scope = TurnTreeCursors::new(&[1; 32], "t:1", &[2; 32]);
        let inner = "S".repeat(59);
        let root = "t:1/j:original";
        for node in [None, Some(0), Some(10), Some(u32::MAX)] {
            let encoded = scope.encode(&inner, node, root).unwrap();
            assert!(encoded.len() <= 512);
            let f = scope.decode(&encoded).unwrap();
            assert_eq!((&f.inner, f.node), (&inner, node));
            assert!(scope.check_root(&f, root).is_ok());
            assert_eq!(
                scope.check_root(&f, "t:1/j:replacement").is_ok(),
                node.is_none()
            );
            let fresh = scope
                .decode(&scope.encode("fresh:!", node, root).unwrap())
                .unwrap();
            assert_eq!(f.root_tag == fresh.root_tag, node.is_none());
        }
        // Retiring/skipping a root must not attach any ref-specific witness.
        assert_eq!(
            scope.encode(&inner, None, root).unwrap(),
            scope.encode(&inner, None, "").unwrap()
        );
    }

    #[test]
    fn turn_tree_rejects_tampering_and_scope_substitution_before_returning_inner() {
        let (key, grant) = (&[1; 32], &[2; 32]);
        let scope = TurnTreeCursors::new(key, "t:1", grant);
        let inner = "A".repeat(59);
        let encoded = scope.encode(&inner, Some(1), "j:root").unwrap();
        for other in [
            TurnTreeCursors::new(&[9; 32], "t:1", grant),
            TurnTreeCursors::new(key, "t:2", grant),
            TurnTreeCursors::new(key, "t:1", &[9; 32]),
        ] {
            assert!(other.decode(&encoded).is_err());
        }
        let raw = URL_SAFE_NO_PAD.decode(&encoded).unwrap();
        for i in 0..raw.len() {
            let mut changed = raw.clone();
            changed[i] ^= 1;
            assert!(scope.decode(&URL_SAFE_NO_PAD.encode(changed)).is_err());
        }
        assert!(scope.decode(&inner).is_err());
        let finite = ExposureCursors::new(key, grant).finite(
            crate::jobs_list::FiniteTraversal::Tree,
            "j:root",
            [0; 16],
            None,
        );
        assert!(scope.decode(&finite.encode_index(1)).is_err());
        assert!(finite.decode_index(&encoded).is_err());
    }

    #[test]
    fn turn_tree_requires_bounded_canonical_framing_even_with_a_valid_tag() {
        let scope = TurnTreeCursors::new(&[1; 32], "t:1", &[2; 32]);
        let max = "!".repeat(TurnTreeCursors::MAX_INNER);
        assert_eq!(TurnTreeCursors::MAX_ENCODED, 190);
        let token = scope.encode(&max, Some(0), "graph").unwrap();
        assert_eq!(token.len(), TurnTreeCursors::MAX_ENCODED);
        assert!(scope.decode(&token).is_ok());
        for invalid in ["", "\n", "not graphic", "é", &format!("{max}!")] {
            assert!(scope.encode(invalid, None, "").is_err());
        }
        let short = scope.encode("i", None, "").unwrap();
        for invalid in ["", "?", &"A".repeat(513), &format!("{short}=")] {
            assert!(scope.decode(invalid).is_err());
        }
        for mut raw in [
            vec![],
            vec![1],
            vec![2, 1, b'i'],
            vec![1, 0],
            vec![1, 2, b'i'],
            vec![1, 1, 0x7f],
            vec![1, 1, b'i', 0],
            vec![1, 1, b'i', 0, 0, 0, 0],
        ] {
            let tag = scope.frame_mac(&raw).finalize().into_bytes();
            raw.extend_from_slice(&tag);
            assert!(scope.decode(&URL_SAFE_NO_PAD.encode(raw)).is_err());
        }
    }

    #[test]
    fn turn_tree_v1_wire_bytes_are_unchanged() {
        let scope = TurnTreeCursors::new(&[1; 32], "t:1", &[2; 32]);
        let token = scope.encode("abc", Some(0x01020304), "j:graph").unwrap();
        assert_eq!(
            token,
            concat!(
                "AQNhYmMBAgMEe-AY0ct2RZiOKSf1UT2Tt5ICn70RBfo53KECkKPU",
                "BH0yLrXCN7UpUtK9h34H2lh1jZWe6kDgzmbg4bs83W2f3A"
            )
        );
    }

    #[test]
    fn agent_tree_accepts_larger_seals_and_binds_the_inclusive_witness() {
        let scope = AgentTreeCursors::new(&[1; 32], "a:1", &[2; 32]);
        let inner = "s".repeat(160);
        for node in [None, Some(0), Some(u32::MAX)] {
            let token = scope.encode(&inner, node, "graph:registration1").unwrap();
            assert!(token.len() <= 512);
            if node.is_some() {
                assert_eq!(token.len(), AgentTreeCursors::MAX_ENCODED);
            }
            let frontier = scope.decode(&token).unwrap();
            assert_eq!((&frontier.inner, frontier.node), (&inner, node));
            scope.check_root(&frontier, "graph:registration1").unwrap();
            assert_eq!(
                scope.check_root(&frontier, "graph:registration2").is_ok(),
                node.is_none()
            );
        }
        assert!(scope.encode(&format!("{inner}s"), None, "").is_err());
        assert!(scope
            .decode(&"A".repeat(AgentTreeCursors::MAX_ENCODED + 1))
            .is_err());
    }

    #[test]
    fn agent_tree_wrappers_reject_other_domains_and_changed_proofs() {
        let (key, grant) = (&[1; 32], &[2; 32]);
        // Same inputs and short frame so only the HMAC domain distinguishes them.
        let turn = TurnTreeCursors::new(key, "anchor", grant);
        let agent = AgentTreeCursors::new(key, "anchor", grant);
        let token = agent.encode("seal", Some(1), "witness").unwrap();
        assert!(turn.decode(&token).is_err());
        assert!(agent
            .decode(&turn.encode("seal", Some(1), "witness").unwrap())
            .is_err());
        for other in [
            AgentTreeCursors::new(key, "other", grant),
            AgentTreeCursors::new(key, "anchor", &[3; 32]),
            AgentTreeCursors::new(&[3; 32], "anchor", grant),
        ] {
            assert!(other.decode(&token).is_err());
        }
    }

    #[test]
    fn reserve_before_publish_and_mixed_owners_share_one_order() {
        let index = ExposureIndex::new(8).unwrap();
        index.reserve_finite("j1", LOCAL).unwrap();
        assert!(index.list(None, 8).unwrap().0.is_empty());
        assert_eq!(index.publish_finite("j1", LOCAL).unwrap(), 1);
        assert_eq!(index.publish_agent("/d:d/i:i/p:p/a:1").unwrap(), 2);
        index.reserve_finite("j2", LOCAL).unwrap();
        assert_eq!(index.publish_finite("j2", LOCAL).unwrap(), 3);

        let (first, cursor) = index.list(None, 2).unwrap();
        assert_eq!(
            first.iter().map(|item| &item.owner).collect::<Vec<_>>(),
            [
                &ExposureOwner::Finite("j2".into()),
                &ExposureOwner::Agent("/d:d/i:i/p:p/a:1".into())
            ]
        );
        let (second, _) = index.list(cursor.as_ref(), 2).unwrap();
        assert_eq!(
            second.iter().map(|item| &item.owner).collect::<Vec<_>>(),
            [&ExposureOwner::Finite("j1".into())]
        );
    }

    #[test]
    fn hidden_inline_completion_releases_reservation_but_never_published_entry() {
        let index = ExposureIndex::new(1).unwrap();
        index.reserve_finite("hidden", LOCAL).unwrap();
        index.release_unpublished_finite("hidden", LOCAL).unwrap();
        index.reserve_finite("visible", LOCAL).unwrap();
        index.publish_finite("visible", LOCAL).unwrap();
        assert!(index.release_unpublished_finite("visible", LOCAL).is_err());
        assert!(index.reserve_finite("other", LOCAL).is_err());
    }

    #[test]
    fn routed_reservation_cannot_publish_as_local_after_detach() {
        let index = ExposureIndex::new(1).unwrap();
        index.reserve_finite("j", ROUTED).unwrap();
        assert!(!index.is_list_publication("j", ROUTED).unwrap());
        assert!(index.publish_finite("j", LOCAL).is_err());
        assert!(index.list(None, 1).unwrap().0.is_empty());
        assert!(index.reserve_finite("other", LOCAL).is_err());
        index.publish_finite("j", ROUTED).unwrap();
        assert!(index.finite_publication("j", false).is_err());
        assert!(index.finite_publication("j", true).is_ok());
        assert!(index.is_list_publication("j", ROUTED).unwrap());
        // Inspection of a Store-listed row is not publication authority.
        assert!(index.is_list_publication("j", LOCAL).unwrap());
        assert!(index.publish_finite("j", LOCAL).is_err());
        for collision in [
            FiniteOrigin {
                route: Some(2),
                ..ROUTED
            },
            FiniteOrigin {
                producer: [2; 32],
                ..ROUTED
            },
        ] {
            assert!(index.reserve_finite("j", collision).is_err());
            assert!(index.publish_finite("j", collision).is_err());
            assert!(index.is_list_publication("j", collision).is_err());
        }
    }

    #[test]
    fn each_publication_cut_keeps_its_original_predecessors() {
        let index = ExposureIndex::new(64).unwrap();
        for n in 0..64 {
            index.reserve_finite(&n.to_string(), LOCAL).unwrap();
        }
        index.publish_finite("0", LOCAL).unwrap();
        index.publish_finite("63", LOCAL).unwrap();
        let mut cuts = Vec::new();
        for n in 1..63 {
            // Each new row splices the same newest row. Save overlapping cuts.
            cuts.push(index.list(None, 1).unwrap().1.unwrap());
            index.publish_finite(&n.to_string(), LOCAL).unwrap();
        }
        for (n, cut) in cuts.into_iter().enumerate() {
            let (page, more) = index.list(Some(&cut), 64).unwrap();
            assert!(more.is_none());
            assert_eq!(
                page.into_iter().map(|row| row.owner).collect::<Vec<_>>(),
                (0..=n)
                    .rev()
                    .map(|i| ExposureOwner::Finite(i.to_string()))
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn publication_is_idempotent_and_does_not_reorder_activity() {
        let index = ExposureIndex::new(4).unwrap();
        index.reserve_finite("j1", LOCAL).unwrap();
        let first = index.publish_finite("j1", LOCAL).unwrap();
        let again = index.publish_finite("j1", LOCAL).unwrap();
        assert_eq!(first, again);
        index.publish_agent("/d:d/i:i/p:p/a:1").unwrap();
        let (items, _) = index.list(None, 4).unwrap();
        assert_eq!(items[1].owner, ExposureOwner::Finite("j1".into()));
    }
}
