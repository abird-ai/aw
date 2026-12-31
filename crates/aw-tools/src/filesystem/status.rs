//! Canonical DL-150 outcome grammar. Protocol success/error flag authoritative.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Primary {
    Ok,
    Unchanged,
    Fail,
    Mixed,
    Unknown,
    Skip,
}
impl Primary {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Unchanged => "unchanged",
            Self::Fail => "fail",
            Self::Mixed => "mixed",
            Self::Unknown => "unknown",
            Self::Skip => "skip",
        }
    }
    pub fn is_error(self) -> bool {
        matches!(self, Self::Fail | Self::Mixed | Self::Unknown)
    }
}
/// Semantic result used by direct operations and Graph dependencies. Paging
/// and coverage are independent of each other and of receipt success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Status {
    pub primary: Primary,
    pub more: bool,
    pub incomplete: bool,
}
impl Status {
    pub fn new(primary: Primary) -> Self {
        Self {
            primary,
            more: false,
            incomplete: false,
        }
    }
}

/// One classification for a Job/Graph or any multi-object operation.
/// Unresolved effects dominate known results; mixed means heterogeneous,
/// settled outcomes only. Structural skips do not change material results.
/// Consume every component so Job summaries can collect modifiers in the same pass.
pub fn aggregate(components: impl IntoIterator<Item = Primary>) -> Primary {
    let mut saw_success = false;
    let mut saw_changed = false;
    let mut saw_failure = false;
    let mut saw_unknown = false;
    let mut saw_mixed = false;
    for status in components {
        match status {
            Primary::Ok => {
                saw_success = true;
                saw_changed = true;
            }
            Primary::Unchanged => saw_success = true,
            Primary::Fail => saw_failure = true,
            Primary::Unknown => saw_unknown = true,
            Primary::Mixed => saw_mixed = true,
            Primary::Skip => {}
        }
    }
    if saw_unknown {
        Primary::Unknown
    } else if saw_mixed || (saw_success && saw_failure) {
        Primary::Mixed
    } else if saw_failure {
        Primary::Fail
    } else if saw_success {
        if saw_changed {
            Primary::Ok
        } else {
            Primary::Unchanged
        }
    } else {
        Primary::Skip
    }
}
/// Preserve the canonical data allowance even when this page needs less status.
pub(crate) const QUERY_RESERVE: usize = 128;

pub(crate) fn append_query(
    out: &mut String,
    next: Option<usize>,
    incomplete: Option<&str>,
    ceiling: usize,
) -> Result<(), &'static str> {
    if let Some(footer) = query(next, incomplete) {
        if footer.len() > ceiling.saturating_sub(out.len()) {
            return Err("query status exceeds result ceiling; narrow query");
        }
        out.push_str(&footer);
    }
    Ok(())
}

// Paging and incomplete coverage are independent modifiers.
pub fn query(next_offset: Option<usize>, incomplete: Option<&str>) -> Option<String> {
    match (next_offset, incomplete) {
        (None, None) => None,
        (Some(next), None) => Some(format!("more offset={next}\n")),
        (None, Some(reasons)) => Some(format!("incomplete {reasons}\n")),
        (Some(next), Some(reasons)) => Some(format!("more offset={next} incomplete={reasons}\n")),
    }
}
pub fn read(next: Option<(usize, usize)>, io_fault: bool) -> Option<String> {
    match (next, io_fault) {
        (None, false) => None,
        (Some((line, byte)), false) => Some(format!("more line={line} byte={byte}\n")),
        (Some((line, byte)), true) => Some(format!(
            "mixed ok=prefix fail=io more line={line} byte={byte}\n"
        )),
        (None, true) => Some("mixed ok=prefix fail=io\n".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paging_and_coverage_are_independent_modifiers() {
        assert_eq!(
            query(Some(200), Some("walk,gitignore")).unwrap(),
            "more offset=200 incomplete=walk,gitignore\n"
        );
        assert_eq!(query(None, Some("budget")).unwrap(), "incomplete budget\n");
        assert_eq!(query(Some(2), None).unwrap(), "more offset=2\n");
        assert_eq!(query(None, None), None);
    }
    #[test]
    fn heterogeneous_outcomes_never_discard_unknown_components() {
        use Primary as P;
        assert_eq!(aggregate([P::Skip]), P::Skip);
        assert_eq!(aggregate([P::Unchanged, P::Skip]), P::Unchanged);
        assert_eq!(aggregate([P::Ok, P::Unchanged]), P::Ok);
        assert_eq!(aggregate([P::Fail, P::Fail]), P::Fail);
        assert_eq!(aggregate([P::Unknown, P::Unknown]), P::Unknown);
        assert_eq!(aggregate([P::Fail, P::Unknown]), P::Unknown);
        assert_eq!(aggregate([P::Unknown, P::Ok]), P::Unknown);
        assert_eq!(aggregate([P::Mixed, P::Unknown]), P::Unknown);
        assert_eq!(aggregate([P::Unknown, P::Skip]), P::Unknown);
        assert_eq!(aggregate([P::Mixed, P::Skip]), P::Mixed);
        assert_eq!(aggregate([P::Fail, P::Ok]), P::Mixed);
        assert_eq!(aggregate([P::Mixed, P::Unchanged]), P::Mixed);
        assert_eq!(aggregate([P::Skip, P::Fail]), P::Fail);
    }
    #[test]
    fn read_cursors_and_error_primary_are_stable() {
        assert_eq!(
            read(Some((42, 1048)), false).unwrap(),
            "more line=42 byte=1048\n"
        );
        assert_eq!(
            read(Some((81, 0)), true).unwrap(),
            "mixed ok=prefix fail=io more line=81 byte=0\n"
        );
        assert!(Primary::Mixed.is_error());
        assert!(!Primary::Ok.is_error());
    }
}
