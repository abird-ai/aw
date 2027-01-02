//! Bounded metadata and exact-revision text reads over the original staged plan.

use super::*;

/// Full bounded plan order and intent, without decrypting draft bodies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AgentInputPlanView {
    pub agent_ref: String,
    #[serde(rename = "inputs_rev")]
    pub revision: u64,
    pub items: Vec<AgentInputSummary>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AgentInputSummary {
    pub id: String,
    pub intent: AgentInputIntent,
}

/// UTF-8 text chunk from one immutable payload at an exact plan revision.
/// Offsets and limits count bytes; next_offset is absent at the end of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentInputText {
    pub agent_ref: String,
    pub id: String,
    pub revision: u64,
    pub offset: u32,
    pub total_bytes: u32,
    pub text: String,
    pub next_offset: Option<u32>,
}

fn authorized_target(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    canonical_ref: &str,
) -> Result<(String, String)> {
    let (session, branch, _) = plan_view_in(connection, caller, Some(origin_ref), canonical_ref)?;
    Ok((session, branch))
}

impl SessionStore {
    /// Observe the complete bounded draft order without loading encrypted text.
    /// Both the bound origin and selected Agent require current View.
    pub fn host_inputs_list(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
    ) -> Result<AgentInputPlanView> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let (session, branch) = authorized_target(&transaction, caller, origin_ref, canonical_ref)?;
        let revision = plan_rev(&transaction, &session, &branch)?;
        let items = load_items(&transaction, &session, &branch)?
            .into_iter()
            .map(|item| AgentInputSummary {
                id: item.id,
                intent: item.intent,
            })
            .collect();
        db(transaction.commit())?;
        Ok(AgentInputPlanView {
            agent_ref: canonical_ref.to_owned(),
            revision,
            items,
        })
    }

    /// Pin a singleton Send to the same unedited draft even when unrelated Inputs
    /// changed the plan. The caller supplies the ID and body of its original Add.
    pub fn host_inputs_pristine_revision(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
        id: &str,
        intent: &AgentInputIntent,
        text: &str,
    ) -> Result<u64> {
        validate_request_id(id)?;
        validate_text(text)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (session, branch) = authorized_target(&tx, caller, origin_ref, canonical_ref)?;
        let (kind, turn) = intent.stored();
        let unchanged: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM agent_input_plan_items
             WHERE session_id=?1 AND branch_id=?2 AND input_id=?3
               AND intent_kind=?4 AND target_turn IS ?5 AND payload_sha256=?6
               AND created_at=updated_at)",
            params![
                session,
                branch,
                id,
                kind,
                turn,
                actor_queue::hash_payload(text.as_bytes())
            ],
            |row| row.get(0),
        ))?;
        if !unchanged {
            return Err(Error::Conflict(
                "original staged Input changed or is no longer pending",
            ));
        }
        plan_rev(&tx, &session, &branch)
    }

    /// Read one bounded text chunk, pinned to the caller's observed plan revision.
    /// The original authorization, item and payload digest share one read snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn host_inputs_read(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
        id: &str,
        expected_revision: u64,
        offset: u32,
        limit: u32,
    ) -> Result<AgentInputText> {
        validate_request_id(id)?;
        if !(4..=16 * 1024).contains(&limit) {
            return Err(Error::Limit(
                "staged input text limit must be 4..16384 bytes",
            ));
        }
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let (session, branch) = authorized_target(&transaction, caller, origin_ref, canonical_ref)?;
        let revision = plan_rev(&transaction, &session, &branch)?;
        require_rev(revision, Some(expected_revision))?;
        let (payload_ref, payload_sha256): (String, String) = db(transaction
            .query_row(
                "SELECT payload_ref,payload_sha256 FROM agent_input_plan_items
                 WHERE session_id=?1 AND branch_id=?2 AND input_id=?3",
                params![session, branch, id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional())?
        .ok_or(Error::Denied("staged Agent input does not exist"))?;

        // Existing drafts require existing encrypted custody. A read must not
        // initialize a replacement master key after incomplete restoration.
        let vault = self.existing_local_secret_store()?;
        let bytes = vault.get(&payload_ref)?;
        let text = staged_text(&bytes, &payload_sha256)?;
        let start = offset as usize;
        if start > text.len() || !text.is_char_boundary(start) {
            return Err(Error::Protocol(
                "staged input text offset must be an in-range UTF-8 boundary",
            ));
        }
        let mut end = start.saturating_add(limit as usize).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let result = AgentInputText {
            agent_ref: canonical_ref.to_owned(),
            id: id.to_owned(),
            revision,
            offset,
            total_bytes: text.len() as u32,
            text: text[start..end].to_owned(),
            next_offset: (end < text.len()).then_some(end as u32),
        };
        db(transaction.commit())?;
        Ok(result)
    }
}

impl SessionStore {
    pub(crate) fn draft_input_in(
        &self,
        tx: &Connection,
        actor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        id: &str,
        revision: u64,
    ) -> Result<aw_agent_core::Input> {
        agent_owner::authorize_permission(tx, actor, agent, AgentPermission::View)?;
        require_rev(plan_rev(tx, agent.session, agent.branch)?, Some(revision))?;
        let item = load_items(tx, agent.session, agent.branch)?
            .into_iter()
            .find(|i| i.id == id)
            .ok_or(Error::Conflict("draft is no longer available"))?;
        let bytes = self.existing_local_secret_store()?.get(&item.payload_ref)?;
        let text = staged_text(&bytes, &item.payload_sha256)?;
        Ok(aw_agent_core::Input::new(
            item.intent,
            aw_agent_core::InputPart::Text(text.to_owned()),
        ))
    }
}
