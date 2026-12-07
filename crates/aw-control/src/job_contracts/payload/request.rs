//! Portable v2 profiles, projected into the same native Jobs arguments. All
//! potentially wide counters are decimal strings on the wire. No key, caller,
//! authority, delivery credit or Process handle comes from these params.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ListChildrenRequest {
    #[serde(rename = "ref")]
    pub turn: TurnRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 512), regex(pattern = CURSOR_PATTERN))
    )]
    pub cursor: Option<String>,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 64)))]
    pub limit: u16,
}
impl ListChildrenRequest {
    pub fn params(&self) -> Result<JobParams<'_>, ValidationError> {
        validate_page_request(self.cursor.as_deref(), self.limit)?;
        Ok(JobParams::List {
            reference: Some(self.turn.as_str()),
            scope: Some(ListScope::Children),
            cursor: self.cursor.as_deref(),
            limit: Some(self.limit.into()),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", rename_all = "snake_case")]
enum TimelineScope {
    Turns,
}

impl TryFrom<String> for TimelineScope {
    type Error = ValidationError;

    fn try_from(scope: String) -> Result<Self, Self::Error> {
        match scope.as_str() {
            "turns" => Ok(Self::Turns),
            _ => Err(ValidationError("expected turns list scope")),
        }
    }
}

/// A page from the original timeline of one canonical Agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ListTurnsRequest {
    #[cfg_attr(feature = "schema", schemars(with = "String", extend("const" = "turns")))]
    scope: TimelineScope,
    #[serde(rename = "ref")]
    pub agent: AgentRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 512), regex(pattern = CURSOR_PATTERN)))]
    pub cursor: Option<String>,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 64)))]
    pub limit: u16,
}

impl ListTurnsRequest {
    pub fn new(agent: AgentRef, limit: u16) -> Self {
        Self {
            scope: TimelineScope::Turns,
            agent,
            cursor: None,
            limit,
        }
    }

    pub fn params(&self) -> Result<JobParams<'_>, ValidationError> {
        validate_page_request(self.cursor.as_deref(), self.limit)?;
        Ok(JobParams::List {
            reference: Some(self.agent.as_str()),
            scope: Some(ListScope::Turns),
            cursor: self.cursor.as_deref(),
            limit: Some(self.limit.into()),
        })
    }
}

pub(super) fn validate_page_request(
    cursor: Option<&str>,
    limit: u16,
) -> Result<(), ValidationError> {
    if !(1..=MAX_CHILDREN).contains(&usize::from(limit)) || cursor.is_some_and(|s| !valid_cursor(s))
    {
        return Err(ValidationError("invalid Jobs page range"));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReadNodeRequest {
    #[serde(rename = "ref")]
    pub node: FiniteRef,
    pub view: Stream,
    pub offset: DecimalU64,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 16384)))]
    pub limit: u16,
}
impl ReadNodeRequest {
    pub fn params(&self) -> Result<JobParams<'_>, ValidationError> {
        if !self.node.is_node() {
            return Err(ValidationError("expected an exact Node stream"));
        }
        stream_params(
            &self.node,
            self.view,
            self.offset,
            self.limit,
            Encoding::Text,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReadStreamRequest {
    /// Canonical Process root or exact finite Node. The owner checks the addressed stream.
    #[serde(rename = "ref")]
    pub target: FiniteRef,
    pub view: Stream,
    pub offset: DecimalU64,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 16384)))]
    pub limit: u16,
}
impl ReadStreamRequest {
    pub fn params(&self) -> Result<JobParams<'_>, ValidationError> {
        self.params_with_encoding(Encoding::Text)
    }

    pub fn params_with_encoding(
        &self,
        encoding: Encoding,
    ) -> Result<JobParams<'_>, ValidationError> {
        stream_params(&self.target, self.view, self.offset, self.limit, encoding)
    }
}

fn stream_params(
    target: &FiniteRef,
    view: Stream,
    offset: DecimalU64,
    limit: u16,
    encoding: Encoding,
) -> Result<JobParams<'_>, ValidationError> {
    if !(1..=MAX_STREAM_BYTES).contains(&usize::from(limit)) {
        return Err(ValidationError("invalid finite stream page limit"));
    }
    Ok(JobParams::Read {
        reference: target.as_str(),
        view: Some(view.view()),
        filter: None,
        cursor: None,
        offset: Some(Offset::Absolute(offset.get())),
        limit: Some(limit.into()),
        encoding,
        wait_ms: 0,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ProcessInput {
    Text {
        #[cfg_attr(feature = "schema", schemars(length(max = 65536)))]
        text: String,
    },
    Eof {},
}

impl ProcessInput {
    pub fn kind(&self) -> ProcessInputKind {
        match self {
            Self::Text { .. } => ProcessInputKind::Text,
            Self::Eof {} => ProcessInputKind::Eof,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SendJobRequest {
    Queue {
        #[serde(rename = "ref")]
        target: AgentRef,
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 65536)))]
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<DecimalU64>,
    },
    Process {
        #[serde(rename = "ref")]
        target: FiniteRef,
        input: ProcessInput,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<DecimalU64>,
    },
}
impl SendJobRequest {
    pub fn params(&self) -> Result<JobParams<'_>, ValidationError> {
        let (reference, rev, mode, input) = match self {
            Self::Queue { target, text, rev } => {
                if text.is_empty() || text.contains('\0') {
                    return Err(ValidationError("invalid Agent queue text"));
                }
                (target.as_str(), rev, SendMode::Queue, JobInput::Text(text))
            }
            Self::Process { target, input, rev } => (
                target.as_str(),
                rev,
                SendMode::Auto,
                match input {
                    ProcessInput::Text { text } => JobInput::Text(text),
                    ProcessInput::Eof {} => JobInput::Eof,
                },
            ),
        };
        if rev.is_some_and(|n| n.get() == 0)
            || matches!(input,JobInput::Text(s) if s.len()>crate::MAX_TEXT_BYTES)
        {
            return Err(ValidationError("invalid Job input or revision"));
        }
        Ok(JobParams::Send {
            reference,
            rev: rev.map(DecimalU64::get),
            mode,
            input,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AckNodeRequest {
    #[serde(rename = "ref")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "crate::wire::schema::finite_node_ref")
    )]
    pub node: FiniteRef,
    pub boundary: AckBoundary,
}
impl AckNodeRequest {
    pub fn params(&self) -> Result<JobParams<'_>, ValidationError> {
        if !self.node.is_node() {
            return Err(ValidationError("ACK requires exact Node"));
        }
        let (view, offset) = match self.boundary {
            AckBoundary::Through { stream, through } => (Some(stream.view()), Some(through.get())),
            AckBoundary::Finish {} => (None, None),
        };
        Ok(JobParams::Ack {
            reference: self.node.as_str(),
            view,
            offset,
        })
    }
}
