//! Select a whole offer from a host-defined set. Selection is not admission.

/// Why selection did not identify exactly one eligible offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectError {
    /// No eligible offer, or the requested key was not offered.
    Unavailable,
    /// No key was supplied and multiple offers were eligible.
    ChoiceRequired,
    /// The requested key identified more than one eligible offer.
    AmbiguousKey,
}

impl core::fmt::Display for SelectError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "no matching offer",
            Self::ChoiceRequired => "choose one of the eligible offers",
            Self::AmbiguousKey => "offer key is not unique",
        })
    }
}

impl core::error::Error for SelectError {}

/// Return the requested offer, or the sole eligible offer if no key was supplied.
/// Never falls back to another key. Both key and value are caller-defined; pass
/// references to borrow offers without cloning. Keep the returned key for the
/// owner's admission check. One pass, no allocations.
///
/// Supply a bounded set already filtered against current constraints. A key
/// names the complete offer (including its revision when needed), not just one
/// field such as a payer or model. The effect owner must recheck at dispatch.
///
/// ```
/// use aw_policy::offer::{select, SelectError};
///
/// // A harness defines its own terms and eligible set. No provider calls here.
/// struct Terms { model: &'static str, budget: &'static str }
/// let offers = [
///     (1, Terms { model: "review-v2", budget: "personal" }),
///     (2, Terms { model: "review-v2", budget: "team" }),
/// ];
/// let eligible = || offers.iter().filter(|(_, t)| t.model == "review-v2").map(|(id, t)| (*id, t));
/// assert!(matches!(select(eligible(), None), Err(SelectError::ChoiceRequired)));
/// let (id, terms) = select(eligible(), Some(2)).unwrap();
/// assert_eq!((id, terms.budget), (2, "team"));
/// // An agent-authored chooser may propose a key; it cannot introduce an offer.
/// assert!(matches!(select(eligible(), Some(3)), Err(SelectError::Unavailable)));
/// ```
pub fn select<K: Eq, T>(
    eligible: impl IntoIterator<Item = (K, T)>,
    requested: Option<K>,
) -> Result<(K, T), SelectError> {
    let mut matches = eligible
        .into_iter()
        .filter(|(key, _)| requested.as_ref().is_none_or(|wanted| wanted == key));
    let offer = matches.next().ok_or(SelectError::Unavailable)?;
    match matches.next() {
        None => Ok(offer),
        Some(_) if requested.is_some() => Err(SelectError::AmbiguousKey),
        Some(_) => Err(SelectError::ChoiceRequired),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_never_substitutes_or_merges_terms() {
        let only = [("sponsor", ("local", 10))];
        assert_eq!(select(only, None), Ok(only[0]));
        assert_eq!(select(only, Some("self")), Err(SelectError::Unavailable));
        assert_eq!(select::<u8, ()>([], None), Err(SelectError::Unavailable));
        let colliding = only.into_iter().chain([("sponsor", ("remote", 20))]);
        assert_eq!(
            select(colliding, Some("sponsor")),
            Err(SelectError::AmbiguousKey)
        );
    }
}
