//! Bounded staged Input composition over original owner revisions and receipts.
//! Metadata listing never reads bodies. Text is read explicitly in revision-bound
//! UTF-8 chunks; mutations retain original custody independently of transport IDs.

use super::{
    positive, positive_optional, values, AgentRef, DecimalU64, InputId, ValidationError,
    MAX_TEXT_BYTES,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const MAX_INPUT_ITEMS: usize = 256;
pub const MAX_INPUT_ID_BYTES: usize = 128;
pub const MIN_INPUT_READ_BYTES: u32 = 4;
pub const MAX_INPUT_READ_BYTES: u32 = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum InputIntent {
    Followup {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(
            feature = "schema",
            schemars(schema_with = "super::schema::optional_turn_schema")
        )]
        after: Option<DecimalU64>,
    },
    Steer {
        #[cfg_attr(feature = "schema", schemars(regex(pattern = super::schema::POSITIVE_DECIMAL)))]
        turn: DecimalU64,
    },
    Interrupt {
        #[cfg_attr(feature = "schema", schemars(regex(pattern = super::schema::POSITIVE_DECIMAL)))]
        turn: DecimalU64,
    },
}
impl InputIntent {
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Followup { after } => positive_optional(*after),
            Self::Steer { turn } | Self::Interrupt { turn } => positive(*turn),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputSummary {
    pub id: InputId,
    pub intent: InputIntent,
}

/// Current ordered plan metadata. Revision belongs to the Input plan, not Agent state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputPlanView {
    pub agent_ref: AgentRef,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = super::schema::POSITIVE_DECIMAL)))]
    pub revision: DecimalU64,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_INPUT_ITEMS)))]
    pub items: Vec<InputSummary>,
}
impl InputPlanView {
    pub fn validate(&self) -> Result<(), ValidationError> {
        positive(self.revision)?;
        if self.items.len() > MAX_INPUT_ITEMS {
            return Err(ValidationError("Input plan exceeds 256 items"));
        }
        let mut ids = BTreeSet::new();
        for item in &self.items {
            item.intent.validate()?;
            if !ids.insert(&item.id) {
                return Err(ValidationError("Input plan repeats an item ID"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ListInputsRequest {
    pub agent_ref: AgentRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReadInputRequest {
    pub agent_ref: AgentRef,
    pub id: InputId,
    pub expected_revision: DecimalU64,
    /// UTF-8 byte offset. The original owner rejects non-character boundaries.
    #[cfg_attr(feature = "schema", schemars(range(min = 0, max = MAX_TEXT_BYTES)))]
    pub offset: u32,
    #[cfg_attr(feature = "schema", schemars(range(min = MIN_INPUT_READ_BYTES, max = MAX_INPUT_READ_BYTES)))]
    pub limit: u32,
}
impl ReadInputRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        positive(self.expected_revision)?;
        if self.offset as usize > MAX_TEXT_BYTES
            || !(MIN_INPUT_READ_BYTES..=MAX_INPUT_READ_BYTES).contains(&self.limit)
        {
            return Err(ValidationError("invalid Input text offset or chunk limit"));
        }
        Ok(())
    }
}

/// A bounded UTF-8 chunk. Explicit null next_offset means the body is complete.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputText {
    pub agent_ref: AgentRef,
    pub id: InputId,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = super::schema::POSITIVE_DECIMAL)))]
    pub revision: DecimalU64,
    #[cfg_attr(feature = "schema", schemars(range(max = MAX_TEXT_BYTES)))]
    pub offset: u32,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_TEXT_BYTES)))]
    pub total_bytes: u32,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_INPUT_READ_BYTES)))]
    pub text: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(feature = "schema", schemars(
        with = "super::schema::RequiredNullable<u32>", range(min = 1, max = MAX_TEXT_BYTES - 1)
    ))]
    pub next_offset: Option<u32>,
}
impl InputText {
    pub fn validate(&self) -> Result<(), ValidationError> {
        positive(self.revision)?;
        if self.total_bytes == 0
            || self.total_bytes as usize > MAX_TEXT_BYTES
            || self.offset > self.total_bytes
            || self.text.len() > MAX_INPUT_READ_BYTES as usize
            || self
                .text
                .chars()
                .any(|value| value.is_control() && value != '\n' && value != '\t')
        {
            return Err(ValidationError("invalid Input text chunk"));
        }
        let end = self.offset + self.text.len() as u32;
        if end > self.total_bytes
            || (end < self.total_bytes && self.text.is_empty())
            || self.next_offset != (end < self.total_bytes).then_some(end)
        {
            return Err(ValidationError(
                "Input text chunk does not make valid progress",
            ));
        }
        Ok(())
    }

    pub(super) fn validate_for(&self, request: &ReadInputRequest) -> Result<(), ValidationError> {
        if self.agent_ref != request.agent_ref
            || self.id != request.id
            || self.revision != request.expected_revision
            || self.offset != request.offset
            || self.text.len() > request.limit as usize
        {
            return Err(ValidationError(
                "Input text differs from requested scope or bounds",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputAdd {
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_TEXT_BYTES)))]
    pub text: String,
    pub intent: InputIntent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<InputId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<InputId>,
}
impl InputAdd {
    pub fn validate(&self) -> Result<(), ValidationError> {
        values::input_text(&self.text)?;
        self.intent.validate()?;
        position(&self.before, &self.after)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputEdit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_TEXT_BYTES)))]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<InputIntent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<InputId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<InputId>,
}
impl InputEdit {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.text.is_none()
            && self.intent.is_none()
            && self.before.is_none()
            && self.after.is_none()
        {
            return Err(ValidationError("Input edit requires at least one change"));
        }
        if let Some(text) = &self.text {
            values::input_text(text)?;
        }
        if let Some(intent) = &self.intent {
            intent.validate()?;
        }
        position(&self.before, &self.after)
    }
}

fn position(before: &Option<InputId>, after: &Option<InputId>) -> Result<(), ValidationError> {
    if before.is_some() && after.is_some() {
        return Err(ValidationError(
            "Input position accepts only one of before or after",
        ));
    }
    Ok(())
}

fn selected_ids(ids: &[InputId]) -> Result<(), ValidationError> {
    if ids.is_empty()
        || ids.len() > MAX_INPUT_ITEMS
        || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
    {
        return Err(ValidationError(
            "Input selection requires 1..256 distinct IDs",
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AddInputsRequest {
    pub agent_ref: AgentRef,
    pub expected_revision: DecimalU64,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_INPUT_ITEMS)))]
    pub items: Vec<InputAdd>,
}
impl AddInputsRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        positive(self.expected_revision)?;
        if self.items.is_empty() || self.items.len() > MAX_INPUT_ITEMS {
            return Err(ValidationError("Input add requires 1..256 items"));
        }
        self.items.iter().try_for_each(InputAdd::validate)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EditInputRequest {
    pub agent_ref: AgentRef,
    pub expected_revision: DecimalU64,
    pub id: InputId,
    pub edit: InputEdit,
}
impl EditInputRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        positive(self.expected_revision)?;
        self.edit.validate()?;
        if self.edit.before.as_ref() == Some(&self.id) || self.edit.after.as_ref() == Some(&self.id)
        {
            return Err(ValidationError("Input cannot move relative to itself"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeleteInputsRequest {
    pub agent_ref: AgentRef,
    pub expected_revision: DecimalU64,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_INPUT_ITEMS)))]
    pub ids: Vec<InputId>,
}
impl DeleteInputsRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        positive(self.expected_revision)?;
        selected_ids(&self.ids)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SendInputsRequest {
    pub agent_ref: AgentRef,
    pub expected_revision: DecimalU64,
    /// Omit to send the whole plan at expected_revision. Explicit selections are
    /// sets; their array order does not replace the plan's authoritative order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_INPUT_ITEMS)))]
    pub ids: Option<Vec<InputId>>,
}
impl SendInputsRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        positive(self.expected_revision)?;
        self.ids
            .as_deref()
            .map(selected_ids)
            .transpose()
            .map(|_| ())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum InputOperation {
    Add,
    Edit,
    Delete,
    Send,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum InputMutationState {
    Prepared,
    Applied,
    Rejected,
    Unknown,
}

/// Compact original mutation custody. Applied Send acknowledges publication,
/// independently of execution completion. This is not the current Input plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputMutationReceipt {
    pub agent_ref: AgentRef,
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "super::schema::receipt_id_schema")
    )]
    pub request_id: String,
    pub operation: InputOperation,
    pub state: InputMutationState,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(feature = "schema", schemars(
        with = "super::schema::RequiredNullable<DecimalU64>", regex(pattern = super::schema::POSITIVE_DECIMAL)
    ))]
    pub resulting_revision: Option<DecimalU64>,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_INPUT_ITEMS), extend("uniqueItems" = true)))]
    pub input_ids: Vec<InputId>,
}
impl InputMutationReceipt {
    pub fn validate(&self) -> Result<(), ValidationError> {
        values::identifier(&self.request_id, 128)?;
        positive_optional(self.resulting_revision)?;
        selected_ids(&self.input_ids)?;
        if (self.state == InputMutationState::Applied) != self.resulting_revision.is_some() {
            return Err(ValidationError(
                "Input mutation revision must match its applied state",
            ));
        }
        if self.operation == InputOperation::Edit && self.input_ids.len() != 1 {
            return Err(ValidationError(
                "Input edit receipt requires one original ID",
            ));
        }
        Ok(())
    }

    pub(super) fn validate_operation(
        &self,
        operation: InputOperation,
    ) -> Result<(), ValidationError> {
        self.validate()?;
        if self.operation != operation {
            return Err(ValidationError(
                "Input receipt operation differs from its method",
            ));
        }
        Ok(())
    }

    pub(super) fn validate_applied(
        &self,
        operation: InputOperation,
    ) -> Result<(), ValidationError> {
        self.validate_operation(operation)?;
        if self.state != InputMutationState::Applied {
            return Err(ValidationError(
                "successful Input mutation requires applied original custody",
            ));
        }
        Ok(())
    }

    pub(super) fn validate_for(
        &self,
        agent_ref: &AgentRef,
        expected_revision: DecimalU64,
        ids: Option<&[InputId]>,
    ) -> Result<(), ValidationError> {
        if &self.agent_ref != agent_ref
            || self
                .resulting_revision
                .is_none_or(|revision| revision.get() <= expected_revision.get())
            || ids.is_some_and(|ids| {
                ids.iter().collect::<BTreeSet<_>>()
                    != self.input_ids.iter().collect::<BTreeSet<_>>()
            })
        {
            return Err(ValidationError(
                "Input receipt differs from requested scope or selection",
            ));
        }
        Ok(())
    }
}
