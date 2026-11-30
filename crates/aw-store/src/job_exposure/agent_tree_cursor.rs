//! Private Agent tree row frontier; only the IV, ciphertext and tag leave the Store.

use super::{
    Aad, Error, JobRootPager, Nonce, Ordering, Result, StorePos, NONCE_LEN, URL_SAFE_NO_PAD,
};
use base64::Engine as _;

const DOMAIN: &[u8] = b"aw-agent-tree-row-v1\0";
const MAX_ANCESTORS: usize = aw_tools::jobs_list::MAX_AGENT_TREE_DEPTH;
// depth | Agent bit | cut | row | eight zero-padded ancestor positions
const FRAME_LEN: usize = 2 + (2 + MAX_ANCESTORS) * size_of::<u64>();
const RAW_LEN: usize = NONCE_LEN + FRAME_LEN + ring::aead::MAX_TAG_LEN;
const STALE: Error = Error::Denied("invalid or stale Agent tree cursor");

fn aad(scope: &[u8; 32]) -> Aad<[u8; DOMAIN.len() + 32]> {
    let mut data = [0; DOMAIN.len() + 32];
    data[..DOMAIN.len()].copy_from_slice(DOMAIN);
    data[DOMAIN.len()..].copy_from_slice(scope);
    Aad::from(data)
}

fn validate(cut: u64, ancestors: &[u64], row: u64) -> Result<()> {
    // Ordering is per level, not across levels.
    let valid = 1..=cut;
    if cut > i64::MAX as u64
        || ancestors.len() > MAX_ANCESTORS
        || !valid.contains(&row)
        || !ancestors.iter().all(|p| valid.contains(p))
    {
        return Err(STALE);
    }
    Ok(())
}

fn parse_frame(frame: &[u8; FRAME_LEN]) -> Result<(StorePos, Vec<u64>, u64, bool)> {
    let agent = match frame[1] {
        0 => false,
        1 => true,
        _ => return Err(STALE),
    };
    let (words, _) = frame[2..].as_chunks::<8>();
    let cut = u64::from_be_bytes(words[0]);
    let row = u64::from_be_bytes(words[1]);
    let (used, padding) = words[2..].split_at_checked(frame[0].into()).ok_or(STALE)?;
    if padding.iter().any(|word| *word != [0; 8]) {
        return Err(STALE);
    }
    let ancestors: Vec<_> = used.iter().copied().map(u64::from_be_bytes).collect();
    validate(cut, &ancestors, row)?;
    Ok((StorePos::new(cut), ancestors, row, agent))
}

impl JobRootPager {
    pub(super) fn encode_agent_tree(
        &self,
        scope: &[u8; 32],
        through: StorePos,
        ancestors: &[u64],
        position: u64,
        agent: bool,
    ) -> Result<String> {
        validate(through.get(), ancestors, position)?;
        // Same key as the other pager formats: one shared random-IV seal budget.
        self.remaining_seals
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .map_err(|_| Error::Limit("Job list cursor key exhausted"))?;
        let mut raw = [0; RAW_LEN];
        let (nonce, body) = raw.split_first_chunk_mut::<NONCE_LEN>().unwrap();
        getrandom::fill(nonce).map_err(|_| Error::Storage("cannot mint Agent tree cursor"))?;
        let (frame, tag) = body.split_at_mut(FRAME_LEN);
        frame[..2].copy_from_slice(&[ancestors.len() as u8, u8::from(agent)]);
        for (word, value) in frame[2..]
            .chunks_exact_mut(8)
            .zip([through.get(), position].iter().chain(ancestors))
        {
            word.copy_from_slice(&value.to_be_bytes());
        }
        let mac = self
            .key
            .seal_in_place_separate_tag(Nonce::assume_unique_for_key(*nonce), aad(scope), frame)
            .map_err(|_| Error::Storage("cannot seal Agent tree cursor"))?;
        tag.copy_from_slice(mac.as_ref());
        Ok(URL_SAFE_NO_PAD.encode(raw))
    }

    pub(super) fn decode_agent_tree(
        &self,
        scope: &[u8; 32],
        cursor: &str,
    ) -> Result<(StorePos, Vec<u64>, u64, bool)> {
        let mut raw = [0; RAW_LEN];
        if Some(cursor.len()) != base64::encoded_len(RAW_LEN, false)
            || URL_SAFE_NO_PAD.decode_slice(cursor, &mut raw) != Ok(RAW_LEN)
        {
            return Err(STALE);
        }
        let (nonce, body) = raw.split_first_chunk_mut::<NONCE_LEN>().unwrap();
        let frame: &[u8] = self
            .key
            .open_in_place(Nonce::assume_unique_for_key(*nonce), aad(scope), body)
            .map_err(|_| STALE)?;
        parse_frame(frame.try_into().map_err(|_| STALE)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_length_at_every_depth_and_nonmonotone_positions() {
        let pager = JobRootPager::new("test".into()).unwrap();
        let scope = &[1; 32];
        let cut = StorePos::new(i64::MAX as u64);
        let path = [cut.get(), 3, 5, 1, 6, 8, 4, 2];
        for depth in 0..=MAX_ANCESTORS {
            for agent in [false, true] {
                let path = &path[..depth];
                let seal = || pager.encode_agent_tree(scope, cut, path, 7, agent).unwrap();
                let token = seal();
                assert_eq!(token.len(), 147);
                assert_ne!(token, seal());
                assert_eq!(
                    pager.decode_agent_tree(scope, &token).unwrap(),
                    (cut, path.to_vec(), 7, agent)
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
            .encode_agent_tree(scope, StorePos::new(12), &[9, 3], 12, false)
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
        for (cut, path, row) in [
            (0, &[][..], 0),
            (1, &[], 0),
            (1, &[], 2),
            (u64::MAX, &[], 1),
            (4, &[0], 1),
            (4, &[5], 1),
            (4, &[1; 9], 1),
        ] {
            assert!(pager
                .encode_agent_tree(scope, StorePos::new(cut), path, row, false)
                .is_err());
        }
        let mut frame = [0; FRAME_LEN];
        frame[2..10].copy_from_slice(&4u64.to_be_bytes());
        frame[10..18].copy_from_slice(&1u64.to_be_bytes());
        assert!(parse_frame(&frame).is_ok());
        for (index, byte) in [
            (0, 9),
            (0, 1),
            (1, 2),
            (2, 0x80),
            (17, 5),
            (17, 0),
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
        let cut = StorePos::new(1);
        pager.remaining_seals.store(2, Ordering::Relaxed);
        let row = super::super::JobExposureListItem {
            canonical_ref: "root".into(),
            position: 1,
        };
        pager.seal_page(scope, cut, vec![row], 1).unwrap();
        let seal = || pager.encode_agent_tree(scope, cut, &[], 1, true);
        let token = seal().unwrap();
        assert!(matches!(seal(), Err(Error::Limit(_))));
        assert!(pager.decode_agent_tree(scope, &token).is_ok());
    }
}
