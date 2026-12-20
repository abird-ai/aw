//! Private Agent tree frontier. Each ancestor admission identifies both
//! its Session creation and its frozen Agent reference, not a View.
use super::{
    decode_positions, ChildKey, Error, JobRootPager, Result, StorePos, CHILD_FRAME, NONCE_LEN,
    POSITIONS_LEN,
};

const MAX_ANCESTORS: usize = aw_tools::jobs_list::MAX_AGENT_TREE_DEPTH;
// depth | cut | publication | reference identity | zero-padded admissions
const FRAME_LEN: usize = 1 + CHILD_FRAME + MAX_ANCESTORS * size_of::<u64>();
const RAW_LEN: usize = NONCE_LEN + FRAME_LEN + ring::aead::MAX_TAG_LEN;
const STALE: Error = Error::Denied("invalid or stale Agent tree cursor");

fn validate(cut: StorePos, ancestors: &[u64], key: ChildKey) -> Result<()> {
    key.validate(cut)?;
    if cut.get() > i64::MAX as u64
        || ancestors.len() + usize::from(key.is_agent()) > MAX_ANCESTORS
        || !ancestors.iter().all(|p| (1..=cut.get()).contains(p))
    {
        return Err(STALE);
    }
    Ok(())
}

fn parse_frame(frame: &[u8; FRAME_LEN]) -> Result<(StorePos, Vec<u64>, ChildKey)> {
    let (cut, position) = decode_positions(&frame[1..1 + POSITIONS_LEN])?;
    let (words, _) = frame[1 + POSITIONS_LEN..].as_chunks::<8>();
    let key = ChildKey {
        position,
        identity: u64::from_be_bytes(words[0]),
    };
    let (used, padding) = words[1..].split_at_checked(frame[0].into()).ok_or(STALE)?;
    if padding.iter().any(|word| *word != [0; 8]) {
        return Err(STALE);
    }
    let ancestors: Vec<_> = used.iter().copied().map(u64::from_be_bytes).collect();
    validate(cut, &ancestors, key)?;
    Ok((cut, ancestors, key))
}

impl JobRootPager {
    pub(super) fn encode_agent_tree(
        &self,
        scope: &[u8; 32],
        through: StorePos,
        ancestors: &[u64],
        key: ChildKey,
    ) -> Result<String> {
        validate(through, ancestors, key)?;
        self.reserve_seals(1)?;
        let mut frame = [0; FRAME_LEN];
        frame[0] = ancestors.len() as u8;
        let (words, _) = frame[1..].as_chunks_mut::<8>();
        for (word, value) in words.iter_mut().zip(
            [through.get(), key.position, key.identity]
                .iter()
                .chain(ancestors),
        ) {
            *word = value.to_be_bytes();
        }
        self.seal_frame::<RAW_LEN>(scope, &frame)
    }

    pub(super) fn decode_agent_tree(
        &self,
        scope: &[u8; 32],
        cursor: &str,
    ) -> Result<(StorePos, Vec<u64>, ChildKey)> {
        let frame = self
            .open_frame::<RAW_LEN, FRAME_LEN>(cursor, scope)
            .ok_or(STALE)?;
        parse_frame(&frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use std::sync::atomic::Ordering;

    fn row(position: u64, identity: u64) -> ChildKey {
        ChildKey { position, identity }
    }

    #[test]
    fn fixed_length_at_every_depth_and_nonmonotone_positions() {
        let pager = JobRootPager::new("test".into()).unwrap();
        let scope = &[1; 32];
        let cut = StorePos::new(i64::MAX as u64);
        let path = [cut.get(), 3, 5, 1, 6, 8, 4, 2];
        for depth in 0..=MAX_ANCESTORS {
            for key in [row(7, 2), row(7, 9)] {
                let path = &path[..depth];
                if depth == MAX_ANCESTORS && key.is_agent() {
                    assert!(pager.encode_agent_tree(scope, cut, path, key).is_err());
                    continue;
                }
                let seal = || pager.encode_agent_tree(scope, cut, path, key).unwrap();
                let token = seal();
                assert_eq!(token.len(), 156);
                assert_ne!(token, seal());
                assert_eq!(
                    pager.decode_agent_tree(scope, &token).unwrap(),
                    (cut, path.to_vec(), key)
                );
            }
        }
    }

    #[test]
    fn rejects_tampering_wrong_scope_key_and_framing() {
        let pager = JobRootPager::new("test".into()).unwrap();
        let other = JobRootPager::new("test".into()).unwrap();
        let scope = &[1; 32];
        let token = pager
            .encode_agent_tree(scope, StorePos::new(12), &[9, 3], row(12, 8))
            .unwrap();
        assert!(other.decode_agent_tree(scope, &token).is_err());
        assert!(pager.decode_agent_tree(&[2; 32], &token).is_err());
        assert!(pager.decode(&token, scope).is_err());
        for bad in [
            "",
            &token[1..],
            &format!("{token}="),
            &"!".repeat(token.len()),
        ] {
            assert!(pager.decode_agent_tree(scope, bad).is_err());
        }
        let raw = URL_SAFE_NO_PAD.decode(token).unwrap();
        for i in 0..raw.len() {
            let mut changed = raw.clone();
            changed[i] ^= 1;
            assert!(pager
                .decode_agent_tree(scope, &URL_SAFE_NO_PAD.encode(changed))
                .is_err());
        }
    }

    #[test]
    fn rejects_out_of_range_positions_depth_and_noncanonical_frames() {
        let pager = JobRootPager::new("test".into()).unwrap();
        let scope = &[1; 32];
        for (cut, path, key) in [
            (0, &[][..], row(0, 1)),
            (2, &[], row(0, 1)),
            (2, &[], row(3, 1)),
            (2, &[], row(1, 1)),
            (2, &[], row(2, 0)),
            (2, &[], row(1, 3)),
            (u64::MAX, &[], row(1, 2)),
            (4, &[0], row(1, 2)),
            (4, &[5], row(1, 2)),
            (4, &[1; 9], row(2, 1)),
        ] {
            assert!(pager
                .encode_agent_tree(scope, StorePos::new(cut), path, key)
                .is_err());
        }
        let mut frame = [0; FRAME_LEN];
        frame[1..9].copy_from_slice(&4u64.to_be_bytes());
        frame[9..17].copy_from_slice(&1u64.to_be_bytes());
        frame[17..25].copy_from_slice(&2u64.to_be_bytes());
        assert!(parse_frame(&frame).is_ok());
        for (index, byte) in [
            (0, 9),
            (0, 1),
            (1, 0x80),
            (16, 5),
            (16, 0),
            (24, 0),
            (FRAME_LEN - 1, 1),
        ] {
            let mut bad = frame;
            bad[index] = byte;
            assert!(parse_frame(&bad).is_err());
        }
    }

    #[test]
    fn agent_tree_and_root_pages_share_the_final_seal() {
        let pager = JobRootPager::new("test".into()).unwrap();
        let scope = &[1; 32];
        let cut = StorePos::new(2);
        pager.remaining_seals.store(2, Ordering::Relaxed);
        let item = super::super::ChildRow {
            canonical_ref: "root".into(),
            key: row(1, 2),
        };
        pager.seal_page(scope, cut, vec![item], 1).unwrap();
        let seal = || pager.encode_agent_tree(scope, cut, &[], row(1, 2));
        let token = seal().unwrap();
        assert!(matches!(seal(), Err(Error::Limit(_))));
        assert!(pager.decode_agent_tree(scope, &token).is_ok());
    }
}
