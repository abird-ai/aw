//! Structured direct children of a Turn, projected from the same verified owner page.
use super::{private_child_error, Child, ChildRows, JobHost, JobRuntime, JobsList, ListAnchor};
use crate::{Error, Result};
use aw_agent_core::ToolContext;
use aw_control::job_contracts::payload::{FiniteRef, ListChildrenRequest, TurnChildren};

impl JobRuntime {
    /// List the published finite Jobs under one exact Turn. The supplied context
    /// carries the caller's live listing grant. Foreign Turns also require the
    /// original journaled observer and a currently registered target host.
    pub async fn list_turn_children_page(
        &self,
        ctx: &ToolContext,
        request: &ListChildrenRequest,
    ) -> Result<TurnChildren> {
        request
            .params()
            .map_err(|_| Error::Denied("invalid direct Turn child request"))?;
        let ListAnchor::Owner(anchor) = ListAnchor::parse(request.turn.as_str())? else {
            return Err(Error::Denied("expected an exact Turn"));
        };
        let host = self.host_for(ctx)?;
        let page = JobsList {
            cursor: request.cursor.as_deref(),
            limit: Some(request.limit.into()),
        };
        let private = |error| private_child_error(true, error);
        let listing = self
            .owner_listing(ctx, &host, anchor, page)
            .map_err(private)?;
        let rows = TurnRows::new(request, listing.plan.budget)?;
        listing.list_children(rows).await.map_err(private)
    }
}

impl super::AgentListHost {
    /// Check the original manager and its publication lookahead, then disclose the
    /// identities only after the Store revalidates the page and its provenance.
    pub fn project_turn_children_page(
        &self,
        authority: &aw_agent_core::tool::ToolBindingAuthority,
        request: &ListChildrenRequest,
        page: &super::AgentChildrenPage,
        stop: &aw_agent_core::CancellationToken,
        verify: impl FnOnce(&[super::FiniteJobProvenance]) -> Result<()>,
    ) -> Result<TurnChildren> {
        let private = |e| super::private_proof(e, super::child_unavailable(true));
        self.require_original_tools(authority).map_err(private)?;
        if self.binding().canonical_ref() != request.turn.agent_ref() {
            return Err(super::child_unavailable(true));
        }
        let host = self.host().map_err(private)?;
        let turn = request.turn.as_str();
        let mut jobs = Vec::new();
        let rows = super::ChildPagePlan::agents(
            page,
            turn,
            true,
            request.cursor.as_deref(),
            usize::from(request.limit),
        )
        .and_then(|_| {
            super::ChildPagePlan::project(
                Some(turn),
                || {
                    if stop.is_cancelled() {
                        Err(Error::Cancelled)
                    } else {
                        Ok(())
                    }
                },
                page,
                &host,
                Some(self),
                TurnRows::new(request, aw_control::MAX_RESPONSE_BYTES)?,
                &mut jobs,
            )
        });
        verify(&jobs).map_err(private)?;
        self.check().map_err(private)?;
        rows.and_then(|rows| rows.finish_children(page.page.next_cursor.is_some()))
            .map_err(|error| super::private_child_error(true, error))
    }
}

struct TurnRows {
    page: TurnChildren,
    budget: usize,
    // Exact JSON body size with next_cursor set to null.
    bytes: usize,
    continuation: Option<(usize, String)>,
    stopped: bool,
}

impl TurnRows {
    fn new(request: &ListChildrenRequest, budget: usize) -> Result<Self> {
        let page = TurnChildren {
            turn: request.turn.clone(),
            after: request.cursor.clone(),
            limit: request.limit,
            children: Vec::new(),
            next_cursor: None,
        };
        let bytes = serde_json::to_vec(&page)
            .map_err(|_| Error::Protocol("cannot encode Turn children"))?
            .len();
        Ok(Self {
            page,
            budget,
            bytes,
            continuation: None,
            stopped: false,
        })
    }

    fn push(&mut self, reference: Option<&str>, after: &str) -> Result<bool> {
        if let Some(reference) = reference {
            let bytes = self.bytes
                + usize::from(!self.page.children.is_empty())
                + json_string_bytes(reference);
            if bytes > self.budget {
                self.stopped = true;
                return Ok(false);
            }
            self.page.children.push(
                FiniteRef::try_from(reference.to_owned())
                    .map_err(|_| Error::Protocol("invalid original finite ref"))?,
            );
            self.bytes = bytes;
        }
        if self.bytes - "null".len() + json_string_bytes(after) <= self.budget {
            self.continuation = Some((self.page.children.len(), after.to_owned()));
        }
        Ok(true)
    }
}

// Both canonical refs and verified owner cursors contain only graphic ASCII.
fn json_string_bytes(value: &str) -> usize {
    value.len() + 2 + value.bytes().filter(|b| matches!(b, b'"' | b'\\')).count()
}

impl ChildRows for TurnRows {
    type Page = TurnChildren;
    type Finite = ();
    const PROJECT_FINITE: super::FiniteProjection<()> = super::JobManager::check_exposed;

    fn consume_child(
        &mut self,
        _: &JobHost,
        child: Option<Child<'_, Self::Finite>>,
        after: &str,
    ) -> Result<bool> {
        let reference = match child {
            Some(Child::Agent(_)) => return Err(Error::Protocol("unexpected Agent under a Turn")),
            Some(Child::Finite(_, provenance)) => Some(provenance.canonical_job_ref.as_str()),
            None => None,
        };
        self.push(reference, after)
    }

    fn finish_children(mut self, more: bool) -> Result<TurnChildren> {
        if more || self.stopped {
            let (count, cursor) = self
                .continuation
                .ok_or(Error::Limit("no Turn child prefix fits with continuation"))?;
            self.page.children.truncate(count);
            self.page.next_cursor = Some(cursor);
        } else if self.bytes > self.budget {
            return Err(Error::Limit("Turn child page exceeds result budget"));
        }
        Ok(self.page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_page_fits_the_original_continuation_including_retired_positions() {
        let request = ListChildrenRequest {
            turn: aw_control::TurnRef::new("/d:a/i:b/p:c/a:d/t:1").unwrap(),
            cursor: None,
            limit: 3,
        };
        let first = format!("{}/j:first", request.turn);
        let next = format!("{}/j:second", request.turn);
        // Legal opaque cursor containing JSON escapes.
        let after_retired = r#"cut"\after"#;
        let expected = TurnChildren {
            turn: request.turn.clone(),
            after: None,
            limit: 3,
            children: vec![FiniteRef::try_from(first.clone()).unwrap()],
            next_cursor: Some(after_retired.into()),
        };
        let size = serde_json::to_vec(&expected).unwrap().len();
        let mut rows = TurnRows::new(&request, size).unwrap();
        assert!(rows.push(Some(&first), "live").unwrap());
        assert!(rows.push(None, after_retired).unwrap());
        assert!(!rows.push(Some(&next), "later").unwrap());
        assert_eq!(rows.finish_children(false).unwrap(), expected);

        // One byte less still allows the preceding (shorter) genuine position.
        let mut rows = TurnRows::new(&request, size - 1).unwrap();
        assert!(rows.push(Some(&first), "live").unwrap());
        assert!(rows.push(None, after_retired).unwrap());
        assert_eq!(
            rows.finish_children(true).unwrap().next_cursor.as_deref(),
            Some("live")
        );
    }
}
