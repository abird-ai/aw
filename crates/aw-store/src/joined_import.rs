use sha2::{Digest, Sha256};

/// Recover the exact bytes accepted at member/task completion. Receipts store the
/// digest and truncation flag, but older native callers could choose any strict
/// UTF-8 prefix. Review disclosure is bounded by the source's own import limit.
pub(super) fn recover<'a>(
    full: &'a str,
    truncated: bool,
    stored_digest: Option<&str>,
    limit: usize,
) -> Option<&'a str> {
    let digest = stored_digest?;
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let mut expected = [0; 32];
    for (index, byte) in expected.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digest[index * 2..index * 2 + 2], 16).ok()?;
    }

    if !truncated {
        return (full.len() <= limit && Sha256::digest(full.as_bytes())[..] == expected)
            .then_some(full);
    }
    let mut end = limit.min(full.len().checked_sub(1)?);
    while !full.is_char_boundary(end) {
        end -= 1;
    }
    let longest = &full[..end];
    if Sha256::digest(longest.as_bytes())[..] == expected {
        return Some(longest);
    }

    // Check shorter prefixes only on a mismatch. Each character enters the
    // rolling hash once; finalizing a copy only pads its last partial block.
    let mut hash = Sha256::new();
    for (start, ch) in longest.char_indices() {
        if hash.clone().finalize()[..] == expected {
            return Some(&full[..start]);
        }
        hash.update(&longest.as_bytes()[start..start + ch.len_utf8()]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::recover;
    use aw_pipeline::{text_sha256, MAX_PLANNER_TASK_IMPORT_BYTES, MAX_TEAM_MEMBER_IMPORT_BYTES};

    #[test]
    fn recovers_exact_bounded_imports_for_planner_and_team() {
        for limit in [MAX_PLANNER_TASK_IMPORT_BYTES, MAX_TEAM_MEMBER_IMPORT_BYTES] {
            let prefix = "a".repeat(limit - 1);
            let full = format!("{prefix}🌱end");
            for selected in ["", "a", &prefix] {
                assert_eq!(
                    recover(&full, true, Some(&text_sha256(selected)), limit),
                    Some(selected)
                );
            }
            let full = "é🌱end";
            for selected in ["", "é", "é🌱", "é🌱en"] {
                assert_eq!(
                    recover(full, true, Some(&text_sha256(selected)), limit),
                    Some(selected)
                );
            }
            for selected in ["", full] {
                assert_eq!(
                    recover(selected, false, Some(&text_sha256(selected)), limit),
                    Some(selected)
                );
            }
        }
    }

    #[test]
    fn rejects_changed_digests_flags_and_out_of_bound_prefixes() {
        let full = "é🌱end";
        let digest = text_sha256(full);
        assert_eq!(recover(full, true, Some(&digest), full.len()), None);
        assert_eq!(recover(full, false, Some(&text_sha256("é")), 99), None);
        assert_eq!(recover("", true, Some(&text_sha256("")), 99), None);
        assert_eq!(recover(full, true, Some(&text_sha256("end")), 99), None);
        assert_eq!(
            recover(full, false, Some(&digest.to_ascii_uppercase()), 99),
            None
        );
        assert_eq!(recover(full, false, None, 99), None);
        for limit in [MAX_PLANNER_TASK_IMPORT_BYTES, MAX_TEAM_MEMBER_IMPORT_BYTES] {
            let wide = "a".repeat(limit + 2);
            assert_eq!(
                recover(&wide, false, Some(&text_sha256(&wide)), limit),
                None
            );
            assert_eq!(
                recover(&wide, true, Some(&text_sha256(&wide[..limit + 1])), limit),
                None
            );
        }
    }
}
