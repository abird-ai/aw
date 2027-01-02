//! Portable session codecs. Parsing is data-only: imported system/tool/provider
//! metadata never becomes execution authority.

use aw_agent_core::{
    CompletionMeta, HistoryState, Outcome, ToolCall, ToolEffect, ToolOutput, ToolRecord,
    ToolStatus, TurnRecord as Turn, Usage,
};
use aw_store_api::{PortableSession, PortableSessionSource, StoreKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_LINES: usize = 32768;
const UNKNOWN_TIME: &str = "1970-01-01T00:00:00.000Z";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Aw,
    Pi,
}

impl std::str::FromStr for Format {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "aw" | "aw-jsonl" | "jsonl" => Ok(Self::Aw),
            "pi" | "pi-jsonl" => Ok(Self::Pi),
            _ => Err("format must be aw/jsonl or pi".into()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Decoded {
    pub document: PortableSession,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum AwLine {
    Session {
        format: String,
        version: u32,
        title: String,
        cwd: Option<PathBuf>,
        source: PortableSessionSource,
    },
    History {
        history: HistoryState,
    },
    Footer {
        sha256: String,
    },
}

fn line(value: &AwLine) -> aw_agent_core::Result<Vec<u8>> {
    let mut out =
        serde_json::to_vec(value).map_err(|_| aw_agent_core::Error::Storage("encode session"))?;
    out.push(b'\n');
    Ok(out)
}

pub fn encode(format: Format, document: &PortableSession) -> aw_agent_core::Result<Vec<u8>> {
    match format {
        Format::Aw => encode_aw(document),
        Format::Pi => encode_pi(document),
    }
}

pub fn decode(format: Option<Format>, bytes: &[u8]) -> aw_agent_core::Result<Decoded> {
    decode_with_pi_leaf(format, bytes, None)
}

/// Decode one Pi leaf's ancestry, or use the usual format defaults without a selector.
pub fn decode_with_pi_leaf(
    format: Option<Format>,
    bytes: &[u8],
    pi_leaf: Option<&str>,
) -> aw_agent_core::Result<Decoded> {
    check_frame(bytes)?;
    match format.unwrap_or_else(|| detect(bytes).unwrap_or(Format::Aw)) {
        Format::Aw if pi_leaf.is_some() => Err(aw_agent_core::Error::Config(
            "Pi leaf selection requires a Pi session".into(),
        )),
        Format::Aw => decode_aw(bytes),
        Format::Pi => decode_pi(bytes, pi_leaf),
    }
}

fn check_frame(bytes: &[u8]) -> aw_agent_core::Result<()> {
    if bytes.len() > MAX_BYTES || !bytes.ends_with(b"\n") {
        return Err(aw_agent_core::Error::Limit(
            "session JSONL must be <=32 MiB and newline terminated",
        ));
    }
    Ok(())
}

pub fn detect(bytes: &[u8]) -> Option<Format> {
    let line = bytes.split(|b| *b == b'\n').next()?;
    let value: Value = serde_json::from_slice(line).ok()?;
    if value.get("type")?.as_str()? != "session" {
        return None;
    }
    if value.get("format").and_then(Value::as_str) == Some("aw.portable-session") {
        Some(Format::Aw)
    } else if value.get("version").and_then(Value::as_u64).is_some() {
        Some(Format::Pi)
    } else {
        None
    }
}

fn has_authored_tools(history: &HistoryState) -> bool {
    history.turns.iter().any(Turn::has_authored_tools)
}

fn has_tool_declarations(history: &HistoryState) -> bool {
    history.turns.iter().any(|turn| {
        turn.invocations
            .iter()
            .any(|invocation| invocation.tool_declarations.is_some())
    })
}

fn encode_aw(document: &PortableSession) -> aw_agent_core::Result<Vec<u8>> {
    validate_document(document)?;
    let mut out = line(&AwLine::Session {
        format: "aw.portable-session".into(),
        version: if has_authored_tools(&document.history) {
            3
        } else if has_tool_declarations(&document.history) {
            2
        } else {
            1
        },
        title: document.title.clone(),
        cwd: document.cwd.clone(),
        source: document.source.clone(),
    })?;
    out.extend(line(&AwLine::History {
        history: document.history.clone(),
    })?);
    let digest = format!("{:x}", Sha256::digest(&out));
    out.extend(line(&AwLine::Footer { sha256: digest })?);
    Ok(out)
}

fn decode_aw(bytes: &[u8]) -> aw_agent_core::Result<Decoded> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| aw_agent_core::Error::Config("session JSONL must be UTF-8".into()))?;
    let raw = text.lines().collect::<Vec<_>>();
    if raw.len() != 3 {
        return Err(aw_agent_core::Error::Protocol(
            "aw portable JSONL requires header, history and footer",
        ));
    }
    let header: AwLine = serde_json::from_str(raw[0])
        .map_err(|_| aw_agent_core::Error::Protocol("invalid aw session header"))?;
    let history: AwLine = serde_json::from_str(raw[1])
        .map_err(|_| aw_agent_core::Error::Protocol("invalid aw session history"))?;
    let footer: AwLine = serde_json::from_str(raw[2])
        .map_err(|_| aw_agent_core::Error::Protocol("invalid aw session footer"))?;

    let (version, title, cwd, source) = match header {
        AwLine::Session {
            format,
            version,
            title,
            cwd,
            source,
        } if format == "aw.portable-session" && matches!(version, 1..=3) => {
            (version, title, cwd, source)
        }
        _ => {
            return Err(aw_agent_core::Error::Protocol(
                "unsupported aw portable session",
            ))
        }
    };
    let history = match history {
        AwLine::History { history } => history,
        _ => return Err(aw_agent_core::Error::Protocol("missing aw history")),
    };
    let claimed = match footer {
        AwLine::Footer { sha256 } => sha256,
        _ => return Err(aw_agent_core::Error::Protocol("missing aw footer")),
    };
    let prefix = format!(
        "{}
{}
",
        raw[0], raw[1]
    );
    let actual = format!("{:x}", Sha256::digest(prefix.as_bytes()));
    if claimed != actual {
        return Err(aw_agent_core::Error::Denied(
            "aw portable session checksum mismatch",
        ));
    }
    if version < 3 && has_authored_tools(&history) {
        return Err(aw_agent_core::Error::Protocol(
            "authored Tool origin requires portable AW version 3",
        ));
    }
    if version < 2 && has_tool_declarations(&history) {
        return Err(aw_agent_core::Error::Protocol(
            "Tool declaration evidence requires portable AW version 2",
        ));
    }
    let document = PortableSession {
        version: 1,
        title,
        cwd,
        source,
        history,
    };
    validate_document(&document)?;
    Ok(Decoded {
        document,
        warnings: Vec::new(),
    })
}

fn validate_document(document: &PortableSession) -> aw_agent_core::Result<()> {
    if document.version != 1
        || document.title.trim().is_empty()
        || document.title.len() > 160
        || !document.history.context_blocks.is_empty()
    {
        return Err(aw_agent_core::Error::Config(
            "portable session is unsupported/oversized or contains authority-bound context blocks"
                .into(),
        ));
    }
    aw_agent_core::Conversation::validate_history("", &document.history)
}

struct PiTurn {
    prompt: String,
    answer: String,
    model: String,
    provider: String,
    meta: Option<CompletionMeta>,
    outcome: Outcome,
    error: Option<String>,
    tools: Vec<ToolRecord>,
    calls: BTreeMap<String, ToolCall>,
}

impl PiTurn {
    fn new(prompt: String) -> Self {
        Self {
            prompt,
            answer: String::new(),
            model: String::new(),
            provider: String::new(),
            meta: None,
            outcome: Outcome::Incomplete,
            error: None,
            tools: Vec::new(),
            calls: BTreeMap::new(),
        }
    }

    fn finish(self, id: u64) -> Turn {
        Turn {
            id,
            prompt: self.prompt,
            answer: self.answer,
            model: if self.model.is_empty() {
                "unknown".into()
            } else {
                self.model
            },
            profile: if self.provider.is_empty() {
                "pi".into()
            } else {
                self.provider
            },
            outcome: self.outcome,
            meta: self.meta,
            error: self.error,
            actor: None,
            tool_records: self.tools,
            invocations: Vec::new(),
            context_messages: Vec::new(),
            needs_reconciliation: false,
        }
    }
}

/// A candidate in file order. Import validates the selected ancestry separately.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct PiLeaf {
    pub id: String,
    /// One-based JSONL line, including the header.
    pub line: usize,
    pub is_default: bool,
}

/// List branch tips without projecting or returning message contents.
pub fn pi_leaves(bytes: &[u8]) -> aw_agent_core::Result<Vec<PiLeaf>> {
    check_frame(bytes)?;
    let tree = parse_pi(bytes)?;
    let parents: BTreeSet<_> = tree.parents().collect();
    let mut leaves = tree
        .entries
        .iter()
        .filter(|(id, _)| !parents.contains(id.as_str()))
        .map(|(id, (line, _))| PiLeaf {
            id: id.clone(),
            line: *line,
            is_default: id == &tree.last_id,
        })
        .collect::<Vec<_>>();
    leaves.sort_unstable_by_key(|leaf| leaf.line);
    Ok(leaves)
}

struct PiTree {
    header: Value,
    entries: BTreeMap<String, (usize, Value)>,
    last_id: String,
}

impl PiTree {
    fn parents(&self) -> impl Iterator<Item = &str> {
        self.entries
            .values()
            .filter_map(|(_, entry)| entry.get("parentId").and_then(Value::as_str))
    }
}

fn parse_pi(bytes: &[u8]) -> aw_agent_core::Result<PiTree> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| aw_agent_core::Error::Config("Pi JSONL must be UTF-8".into()))?;
    let lines = text.lines().take(MAX_LINES + 1).collect::<Vec<_>>();
    if lines.len() < 2 || lines.len() > MAX_LINES {
        return Err(aw_agent_core::Error::Limit("Pi session line count"));
    }
    let header: Value = serde_json::from_str(lines[0])
        .map_err(|_| aw_agent_core::Error::Protocol("invalid Pi session header"))?;
    if header.get("type").and_then(Value::as_str) != Some("session")
        || header.get("format").and_then(Value::as_str) == Some("aw.portable-session")
        || !matches!(header.get("version").and_then(Value::as_u64), Some(2 | 3))
    {
        return Err(aw_agent_core::Error::Protocol(
            "Pi import requires session format v2 or v3",
        ));
    }
    let mut entries = BTreeMap::new();
    let mut last_id = String::new();
    for (index, raw) in lines.iter().enumerate().skip(1) {
        if raw.len() > 2 * 1024 * 1024 {
            return Err(aw_agent_core::Error::Limit("Pi session record size"));
        }
        let value: Value = serde_json::from_str(raw)
            .map_err(|_| aw_agent_core::Error::Protocol("invalid Pi session record"))?;
        let Some(id) = value.get("id").and_then(Value::as_str) else {
            continue;
        };
        if id.is_empty() || id.len() > 256 || entries.contains_key(id) {
            return Err(aw_agent_core::Error::Protocol(
                "invalid/duplicate Pi entry ID",
            ));
        }
        id.clone_into(&mut last_id);
        entries.insert(id.to_owned(), (index + 1, value));
    }
    if entries.is_empty() {
        return Err(aw_agent_core::Error::Protocol(
            "Pi session has no tree entries",
        ));
    }
    Ok(PiTree {
        header,
        entries,
        last_id,
    })
}

fn decode_pi(bytes: &[u8], pi_leaf: Option<&str>) -> aw_agent_core::Result<Decoded> {
    let tree = parse_pi(bytes)?;
    if let Some(id) = pi_leaf {
        if !tree.entries.contains_key(id) {
            return Err(aw_agent_core::Error::Config(
                "requested Pi leaf ID was not found".into(),
            ));
        }
        if tree.parents().any(|parent| parent == id) {
            return Err(aw_agent_core::Error::Config(
                "requested Pi entry is not a leaf".into(),
            ));
        }
    }
    let PiTree {
        header,
        entries,
        last_id,
    } = tree;
    let source_id = bounded_string(&header, "id", 256).unwrap_or_else(|| "pi-session".into());
    let cwd = header
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|value| value.len() <= 32768)
        .map(PathBuf::from);
    let leaf = pi_leaf.unwrap_or(&last_id);
    let mut path = Vec::new();
    let mut cursor = Some(leaf);
    let mut seen = BTreeSet::new();
    while let Some(id) = cursor {
        if !seen.insert(id) || seen.len() > MAX_LINES {
            return Err(aw_agent_core::Error::Protocol("Pi session tree cycle"));
        }
        let (_, entry) = entries
            .get(id)
            .ok_or(aw_agent_core::Error::Protocol("Pi parent entry missing"))?;
        cursor = match entry.get("parentId") {
            None | Some(Value::Null) => None,
            Some(Value::String(parent)) => Some(parent.as_str()),
            _ => return Err(aw_agent_core::Error::Protocol("invalid Pi parent ID")),
        };
        path.push(entry);
    }
    path.reverse();

    let mut warnings = Vec::<String>::new();
    if path.len() < entries.len() {
        push_warning(
            &mut warnings,
            "Pi entries outside the selected branch were omitted.",
        );
    }
    let mut title = None;
    for entry in &path {
        if entry.get("type").and_then(Value::as_str) == Some("session_info") {
            if let Some(name) = entry.get("name").and_then(Value::as_str) {
                if !name.trim().is_empty() && name.len() <= 160 {
                    title = Some(name.to_owned());
                }
            }
        }
    }

    // Apply Pi's latest context edits before extracting model-visible messages.
    let mut edits = BTreeMap::<String, Option<Value>>::new();
    for entry in &path {
        if entry.get("type").and_then(Value::as_str) == Some("context_edit") {
            if let Some(target) = entry.get("targetId").and_then(Value::as_str) {
                edits.insert(target.to_owned(), entry.get("replacement").cloned());
            }
        }
    }

    let latest_compaction = path
        .iter()
        .enumerate()
        .rfind(|(_, entry)| entry.get("type").and_then(Value::as_str) == Some("compaction"));
    let mut summary_parts = Vec::<String>::new();
    let start_index = if let Some((index, compaction)) = latest_compaction {
        if let Some(summary) = compaction.get("summary").and_then(Value::as_str) {
            if summary.len() <= aw_agent_core::limits::MAX_PROMPT_BYTES {
                summary_parts.push(format!(
                    "Imported Pi compaction summary:
{summary}"
                ));
            }
        }
        let first = compaction
            .get("firstKeptEntryId")
            .and_then(Value::as_str)
            .unwrap_or("");
        if first == compaction.get("id").and_then(Value::as_str).unwrap_or("") {
            index + 1
        } else {
            path.iter()
                .position(|entry| entry.get("id").and_then(Value::as_str) == Some(first))
                .unwrap_or(index + 1)
        }
    } else {
        0
    };

    let mut turns = Vec::<Turn>::new();
    let mut current: Option<PiTurn> = None;
    let mut selected_model: Option<(String, String)> = None;
    let mut warned_system = false;
    let mut warned_thinking = false;
    let mut warned_custom = false;

    for entry in path.iter().skip(start_index) {
        let kind = entry.get("type").and_then(Value::as_str).unwrap_or("");
        let entry_id = entry.get("id").and_then(Value::as_str).unwrap_or("");
        if kind == "context_edit" || kind == "compaction" {
            continue;
        }
        match kind {
            "model_change" => {
                let provider = entry
                    .get("provider")
                    .and_then(Value::as_str)
                    .unwrap_or("pi")
                    .to_owned();
                let model = entry
                    .get("modelId")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_owned();
                selected_model = Some((provider, model));
            }
            "branch_summary" => {
                if let Some(summary) = entry.get("summary").and_then(Value::as_str) {
                    summary_parts.push(format!(
                        "Imported Pi branch summary (untrusted data):
{summary}"
                    ));
                    push_warning(
                        &mut warnings,
                        "Pi branch summary position was flattened into aw summary context.",
                    );
                }
            }
            "custom_message" => {
                if let Some(content) = entry.get("content") {
                    let text = content_text(content, &mut warnings);
                    if !text.is_empty() {
                        summary_parts.push(format!(
                            "Imported Pi extension context (untrusted data):
{text}"
                        ));
                    }
                }
                if !warned_custom {
                    push_warning(
                        &mut warnings,
                        "Pi custom_message entries were preserved only as untrusted summary context.",
                    );
                    warned_custom = true;
                }
            }
            "message" => {
                let Some(message) = entry.get("message") else {
                    continue;
                };
                if edits.contains_key(entry_id) {
                    match edits.get(entry_id).cloned().flatten() {
                        None => continue,
                        Some(replacement) => {
                            let mut message = message.clone();
                            if let Some(object) = message.as_object_mut() {
                                object.insert("content".into(), replacement);
                            }
                            consume_pi_message(
                                &message,
                                &mut current,
                                &mut turns,
                                &mut selected_model,
                                &mut warnings,
                                &mut warned_system,
                                &mut warned_thinking,
                            )?;
                            continue;
                        }
                    }
                }
                consume_pi_message(
                    message,
                    &mut current,
                    &mut turns,
                    &mut selected_model,
                    &mut warnings,
                    &mut warned_system,
                    &mut warned_thinking,
                )?;
            }
            "thinking_level_change" | "usage" | "custom" | "label" | "session_info" => {}
            other if !other.is_empty() => {
                push_warning(
                    &mut warnings,
                    &format!("Ignored unsupported Pi entry type {other}."),
                );
            }
            _ => {}
        }
    }
    if let Some(mut pending) = current.take() {
        pending.outcome = Outcome::Incomplete;
        let id = u64::try_from(turns.len() + 1)
            .map_err(|_| aw_agent_core::Error::Limit("Pi turn count"))?;
        turns.push(pending.finish(id));
        push_warning(
            &mut warnings,
            "Pi session ended with an unmatched user/tool continuation; imported as incomplete.",
        );
    }

    if turns.is_empty() && summary_parts.is_empty() {
        return Err(aw_agent_core::Error::Protocol(
            "Pi session contains no importable conversation context",
        ));
    }
    let title = title.unwrap_or_else(|| {
        turns
            .first()
            .map(|turn| short_title(&turn.prompt))
            .unwrap_or_else(|| "Imported Pi session".into())
    });
    let next_turn_id = u64::try_from(turns.len())
        .ok()
        .and_then(|value| value.checked_add(1))
        .ok_or(aw_agent_core::Error::Limit("Pi turn count"))?;
    let summary = (!summary_parts.is_empty()).then(|| {
        summary_parts.join(
            "

",
        )
    });
    let document = PortableSession {
        version: 1,
        title,
        cwd,
        source: PortableSessionSource {
            backend: StoreKind::Jsonl,
            session_id: source_id,
            branch_id: leaf.to_owned(),
            parent_session: header
                .get("parentSession")
                .and_then(Value::as_str)
                .map(str::to_owned),
        },
        history: HistoryState {
            version: 2,
            turns,
            context_blocks: Vec::new(),
            next_turn_id,
            summary,
            compacted_through: 0,
            summary_provenance_sha256: None,
            needs_reconciliation: false,
        },
    };
    validate_document(&document)?;
    Ok(Decoded { document, warnings })
}

fn consume_pi_message(
    message: &Value,
    current: &mut Option<PiTurn>,
    turns: &mut Vec<Turn>,
    selected_model: &mut Option<(String, String)>,
    warnings: &mut Vec<String>,
    warned_system: &mut bool,
    warned_thinking: &mut bool,
) -> aw_agent_core::Result<()> {
    let role = message.get("role").and_then(Value::as_str).unwrap_or("");
    match role {
        "system" => {
            if !*warned_system {
                push_warning(
                    warnings,
                    "Pi system messages/tool declarations were not imported as aw authority.",
                );
                *warned_system = true;
            }
        }
        "user" => {
            if let Some(mut pending) = current.take() {
                pending.outcome = Outcome::Incomplete;
                let id = u64::try_from(turns.len() + 1)
                    .map_err(|_| aw_agent_core::Error::Limit("Pi turn count"))?;
                turns.push(pending.finish(id));
                push_warning(
                    warnings,
                    "Adjacent Pi user messages were split into separate incomplete aw turns.",
                );
            }
            let content = message
                .get("content")
                .map(|value| content_text(value, warnings))
                .unwrap_or_default();
            if !content.trim().is_empty() {
                *current = Some(PiTurn::new(content));
            }
        }
        "assistant" => {
            let Some(turn) = current.as_mut() else {
                push_warning(
                    warnings,
                    "Pi assistant message without a preceding user prompt was omitted.",
                );
                return Ok(());
            };
            turn.provider = message
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or_else(|| {
                    selected_model
                        .as_ref()
                        .map(|value| value.0.as_str())
                        .unwrap_or("pi")
                })
                .to_owned();
            turn.model = message
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or_else(|| {
                    selected_model
                        .as_ref()
                        .map(|value| value.1.as_str())
                        .unwrap_or("unknown")
                })
                .to_owned();
            if let Some(content) = message.get("content").and_then(Value::as_array) {
                for block in content {
                    match block.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            if let Some(text) = block.get("text").and_then(Value::as_str) {
                                if !turn.answer.is_empty() && !text.is_empty() {
                                    turn.answer.push('\n');
                                }
                                turn.answer.push_str(text);
                            }
                        }
                        Some("toolCall") => {
                            let Some(id) = block.get("id").and_then(Value::as_str) else {
                                continue;
                            };
                            let Some(name) = block.get("name").and_then(Value::as_str) else {
                                continue;
                            };
                            let arguments = block
                                .get("arguments")
                                .cloned()
                                .filter(Value::is_object)
                                .unwrap_or_else(|| serde_json::json!({}));
                            let call = ToolCall {
                                id: sanitize_tool_id(id),
                                name: sanitize_tool_id(name),
                                arguments,
                            };
                            if call.validate_envelope().is_ok() {
                                turn.calls.insert(call.id.clone(), call);
                            }
                        }
                        Some("thinking") if !*warned_thinking => {
                            push_warning(
                                warnings,
                                "Pi thinking/reasoning content and signatures were intentionally omitted.",
                            );
                            *warned_thinking = true;
                        }
                        Some("thinking") => {}
                        Some("image") => push_warning(
                            warnings,
                            "Pi assistant image content was omitted from text-only aw import.",
                        ),
                        _ => {}
                    }
                }
            } else if let Some(text) = message.get("content").and_then(Value::as_str) {
                turn.answer.push_str(text);
            }
            let stop = message
                .get("stopReason")
                .and_then(Value::as_str)
                .unwrap_or("stop");
            turn.meta = pi_meta(message, stop);
            match stop {
                "toolUse" => return Ok(()),
                "stop" => turn.outcome = Outcome::Completed,
                "length" => turn.outcome = Outcome::Incomplete,
                "aborted" => turn.outcome = Outcome::Cancelled,
                "error" => {
                    turn.outcome = Outcome::Failed;
                    turn.error = message
                        .get("errorMessage")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                }
                _ => turn.outcome = Outcome::Incomplete,
            }
            let completed = current.take().expect("current turn exists");
            let id = u64::try_from(turns.len() + 1)
                .map_err(|_| aw_agent_core::Error::Limit("Pi turn count"))?;
            turns.push(completed.finish(id));
        }
        "toolResult" => {
            let Some(turn) = current.as_mut() else {
                push_warning(
                    warnings,
                    "Pi tool result without active user turn was omitted.",
                );
                return Ok(());
            };
            let raw_id = message
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let id = sanitize_tool_id(raw_id);
            let name = sanitize_tool_id(
                message
                    .get("toolName")
                    .and_then(Value::as_str)
                    .unwrap_or("tool"),
            );
            let call = turn.calls.remove(&id).unwrap_or(ToolCall {
                id,
                name,
                arguments: serde_json::json!({}),
            });
            let text = message
                .get("content")
                .map(|value| content_text(value, warnings))
                .unwrap_or_default();
            let is_error = message
                .get("isError")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            turn.tools.push(ToolRecord {
                authored: None,
                call,
                effect: ToolEffect::Process,
                execution_site: "pi-import".into(),
                status: if is_error {
                    ToolStatus::Failed
                } else {
                    ToolStatus::Succeeded
                },
                output: Some(if is_error {
                    ToolOutput::error(text)
                } else {
                    ToolOutput::text(text)
                }),
            });
        }
        _ => push_warning(warnings, "Unsupported Pi message role was omitted."),
    }
    Ok(())
}

fn pi_meta(message: &Value, stop: &str) -> Option<CompletionMeta> {
    let usage = message.get("usage")?;
    let input = usage.get("input").and_then(Value::as_u64);
    let output = usage.get("output").and_then(Value::as_u64);
    Some(CompletionMeta {
        finish_reason: match stop {
            "stop" => "stop",
            "length" => "length",
            "toolUse" => "tool_calls",
            "aborted" => "cancelled",
            "error" => "error",
            other => other,
        }
        .to_owned(),
        usage: Usage {
            input_tokens: input,
            output_tokens: output,
        },
    })
}

fn content_text(value: &Value, warnings: &mut Vec<String>) -> String {
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    let Some(blocks) = value.as_array() else {
        return String::new();
    };
    let mut out = Vec::new();
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(text) = block.get("text").and_then(Value::as_str) {
                    out.push(text.to_owned());
                }
            }
            Some("image") => push_warning(
                warnings,
                "Pi image content was omitted from text-only aw import.",
            ),
            _ => {}
        }
    }
    out.join(
        "
",
    )
}

fn bounded_string(value: &Value, key: &str, max: usize) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty() && value.len() <= max)
        .map(str::to_owned)
}

fn short_title(prompt: &str) -> String {
    let first = prompt.lines().next().unwrap_or("Imported session").trim();
    let mut out = first.chars().take(80).collect::<String>();
    if out.is_empty() {
        out = "Imported session".into();
    }
    out
}

fn push_warning(warnings: &mut Vec<String>, message: &str) {
    if warnings.len() < 64 && !warnings.iter().any(|existing| existing == message) {
        warnings.push(message.to_owned());
    }
}

fn sanitize_tool_id(value: &str) -> String {
    let mut out = value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "_.:-".contains(*c))
        .take(120)
        .collect::<String>();
    if out.is_empty() {
        out = "tool".into();
    }
    out
}

fn encode_pi(document: &PortableSession) -> aw_agent_core::Result<Vec<u8>> {
    validate_document(document)?;
    if has_authored_tools(&document.history) {
        return Err(aw_agent_core::Error::Denied(
            "Pi export cannot retain authored Tool origin; use portable AW",
        ));
    }
    let session_id = sanitize_pi_id(&document.source.session_id);
    let mut lines = Vec::<Value>::new();
    let mut header = serde_json::json!({
        "type":"session",
        "version":3,
        "id":session_id,
        "timestamp":UNKNOWN_TIME,
        "cwd":document.cwd.as_ref().map(|path|path.display().to_string()).unwrap_or_default()
    });
    if let Some(parent) = &document.source.parent_session {
        header["parentSession"] = Value::String(parent.clone());
    }
    lines.push(header);

    let mut parent: Option<String> = None;
    let mut index = 1u64;
    if let Some(summary) = &document.history.summary {
        let id = pi_id(index);
        index += 1;
        lines.push(serde_json::json!({
            "type":"compaction",
            "id":id,
            "parentId":parent,
            "timestamp":UNKNOWN_TIME,
            "summary":summary,
            "firstKeptEntryId":id,
            "tokensBefore":0,
            "details":{"awImported":true,"tokensBeforeUnknown":true}
        }));
        parent = Some(id);
    }

    for turn in &document.history.turns {
        let user_id = pi_id(index);
        index += 1;
        lines.push(serde_json::json!({
            "type":"message",
            "id":user_id,
            "parentId":parent,
            "timestamp":UNKNOWN_TIME,
            "message":{
                "role":"user",
                "content":turn.prompt,
                "timestamp":0,
                "details":{"awImported":true}
            }
        }));
        parent = Some(user_id);

        let assistant_id = pi_id(index);
        index += 1;
        let mut message = serde_json::json!({
            "role":"assistant",
            "content":[{"type":"text","text":turn.answer}],
            "api":"aw-import",
            "provider":turn.profile,
            "model":turn.model,
            "stopReason":match turn.outcome {
                Outcome::Completed => "stop",
                Outcome::Cancelled => "aborted",
                Outcome::Incomplete => "length",
                Outcome::Failed => "error",
            },
            "timestamp":0
        });
        if let Some(meta) = &turn.meta {
            if let (Some(input), Some(output)) = (meta.usage.input_tokens, meta.usage.output_tokens)
            {
                message["usage"] = serde_json::json!({
                    "input":input,
                    "output":output,
                    "cacheRead":0,
                    "cacheWrite":0,
                    "totalTokens":input.saturating_add(output),
                    "cost":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0,"total":0},
                    "awCostUnknown":true
                });
            }
        }
        if let Some(error) = &turn.error {
            message["errorMessage"] = Value::String(error.clone());
        }
        lines.push(serde_json::json!({
            "type":"message",
            "id":assistant_id,
            "parentId":parent,
            "timestamp":UNKNOWN_TIME,
            "message":message
        }));
        parent = Some(assistant_id);

        for record in &turn.tool_records {
            let id = pi_id(index);
            index += 1;
            lines.push(serde_json::json!({
                "type":"custom",
                "id":id,
                "parentId":parent,
                "timestamp":UNKNOWN_TIME,
                "customType":"aw.tool-record",
                "data":record
            }));
            parent = Some(id);
        }
    }

    let name_id = pi_id(index);
    lines.push(serde_json::json!({
        "type":"session_info",
        "id":name_id,
        "parentId":parent,
        "timestamp":UNKNOWN_TIME,
        "name":document.title
    }));

    let mut out = Vec::new();
    for value in lines {
        let mut encoded = serde_json::to_vec(&value)
            .map_err(|_| aw_agent_core::Error::Storage("cannot encode Pi session"))?;
        if encoded.len() > 2 * 1024 * 1024 {
            return Err(aw_agent_core::Error::Limit("Pi export record too large"));
        }
        encoded.push(b'\n');
        out.extend(encoded);
        if out.len() > MAX_BYTES {
            return Err(aw_agent_core::Error::Limit("Pi export exceeds 32 MiB"));
        }
    }
    Ok(out)
}

fn pi_id(index: u64) -> String {
    format!("{index:08x}")
}

fn sanitize_pi_id(value: &str) -> String {
    let out = value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '-' | '_'))
        .take(128)
        .collect::<String>();
    if out.is_empty() {
        "aw-import".into()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> PortableSession {
        PortableSession {
            version: 1,
            title: "fixture".into(),
            cwd: Some(PathBuf::from("/tmp/project")),
            source: PortableSessionSource {
                backend: StoreKind::Jsonl,
                session_id: "fixture".into(),
                branch_id: "main".into(),
                parent_session: None,
            },
            history: HistoryState {
                version: 2,
                turns: vec![Turn {
                    id: 1,
                    prompt: "hello".into(),
                    answer: "hi".into(),
                    model: "m".into(),
                    profile: "p".into(),
                    outcome: Outcome::Completed,
                    meta: Some(CompletionMeta {
                        finish_reason: "stop".into(),
                        usage: Usage {
                            input_tokens: Some(3),
                            output_tokens: Some(2),
                        },
                    }),
                    error: None,
                    actor: None,
                    tool_records: Vec::new(),
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                }],
                context_blocks: Vec::new(),
                next_turn_id: 2,
                summary: None,
                compacted_through: 0,
                summary_provenance_sha256: None,
                needs_reconciliation: false,
            },
        }
    }

    #[test]
    fn aw_round_trip() {
        let input = document();
        let bytes = encode(Format::Aw, &input).unwrap();
        assert_eq!(detect(&bytes), Some(Format::Aw));
        let decoded = decode(None, &bytes).unwrap();
        assert_eq!(decoded.document.title, input.title);
        assert_eq!(decoded.document.history.turns[0].answer, "hi");
        assert!(decoded.warnings.is_empty());
        assert!(decode_with_pi_leaf(None, &bytes, Some("main")).is_err());
    }

    #[test]
    fn aw_tool_declarations_require_version_two_and_preserve_legacy_unknown() {
        use aw_agent_core::{
            AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, InvocationRecord,
            PrincipalId, ToolDeclarationEvidence,
        };
        let actor = PrincipalId::new("alice").unwrap();
        let mut input = document();
        input.history.turns[0].actor = Some(actor.clone());
        input.history.turns[0].invocations.push(InvocationRecord {
            ordinal: 1,
            identity: InvocationIdentity {
                actor: actor.clone(),
                account_id: "p".into(),
                account_owner: AccountOwner::User(actor.clone()),
                payer: BillingOwner::User(actor),
                credential_custody: CredentialCustody::UserDevice("local".into()),
                credential_version: None,
                inference_executor: "local".into(),
                model: "m".into(),
                grant_revision: 1,
            },
            tool_declarations: None,
            meta: None,
            outcome: "ok".into(),
            usage_verified: false,
        });
        let legacy = encode(Format::Aw, &input).unwrap();
        let header: Value =
            serde_json::from_slice(legacy.split(|b| *b == b'\n').next().unwrap()).unwrap();
        assert_eq!(header["version"], 1);
        assert!(!std::str::from_utf8(&legacy)
            .unwrap()
            .contains("tool_declarations"));
        let restored = decode(Some(Format::Aw), &legacy).unwrap();
        assert!(restored.document.history.turns[0].invocations[0]
            .tool_declarations
            .is_none());
        assert_eq!(encode(Format::Aw, &restored.document).unwrap(), legacy);

        let evidence = ToolDeclarationEvidence::from_specs(&[]).unwrap();
        input.history.turns[0].invocations[0].tool_declarations = Some(evidence);
        let bytes = encode(Format::Aw, &input).unwrap();
        let header: Value =
            serde_json::from_slice(bytes.split(|b| *b == b'\n').next().unwrap()).unwrap();
        assert_eq!(header["version"], 2);
        let restored = decode(Some(Format::Aw), &bytes).unwrap();
        assert_eq!(
            restored.document.history.turns[0].invocations[0].tool_declarations,
            Some(evidence)
        );
        assert_eq!(encode(Format::Aw, &restored.document).unwrap(), bytes);

        // A valid checksum cannot downgrade required evidence into a legacy header.
        let mut records = std::str::from_utf8(&bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<AwLine>(line).unwrap())
            .collect::<Vec<_>>();
        let AwLine::Session { version, .. } = &mut records[0] else {
            panic!("header")
        };
        *version = 1;
        let mut downgraded = line(&records[0]).unwrap();
        downgraded.extend(line(&records[1]).unwrap());
        let sha256 = format!("{:x}", Sha256::digest(&downgraded));
        downgraded.extend(line(&AwLine::Footer { sha256 }).unwrap());
        assert!(decode(Some(Format::Aw), &downgraded).is_err());

        input.history.turns[0].invocations[0]
            .tool_declarations
            .as_mut()
            .unwrap()
            .version = 2;
        assert!(encode(Format::Aw, &input).is_err());
    }

    #[test]
    fn authored_origin_requires_portable_v3_and_cannot_be_read_as_legacy_call() {
        use aw_agent_core::{journal::AuthoredToolIntent, ToolSourceEvidence};
        let mut input = document();
        let parent = ToolRecord {
            authored: None,
            call: ToolCall {
                id: "parent".into(),
                name: "read".into(),
                arguments: serde_json::json!({}),
            },
            effect: ToolEffect::Read,
            execution_site: "local".into(),
            status: ToolStatus::Succeeded,
            output: Some(ToolOutput::text("parent")),
        };
        let child = ToolRecord {
            call: ToolCall {
                id: "child".into(),
                ..parent.call.clone()
            },
            status: ToolStatus::Running,
            output: None,
            ..parent.clone()
        };
        let mut child = AuthoredToolIntent {
            parent_call_id: &parent.call.id,
            record: &child,
            source: &ToolSourceEvidence::trusted_host(),
        }
        .to_record()
        .unwrap();
        child.status = ToolStatus::Succeeded;
        child.output = Some(ToolOutput::text("child"));

        // Old readers require the original 'call' key. Even permissive legacy
        // deserializers must not silently drop a child's parent identity.
        #[derive(Deserialize)]
        struct LegacyCallRecord {
            call: ToolCall,
        }
        let old = serde_json::to_value(&parent).unwrap();
        assert_eq!(
            serde_json::from_value::<LegacyCallRecord>(old.clone())
                .unwrap()
                .call,
            parent.call
        );
        assert_eq!(
            old,
            serde_json::json!({
                "call": parent.call, "effect": parent.effect,
                "execution_site": parent.execution_site, "status": parent.status, "output": parent.output
            })
        );
        assert!(
            serde_json::from_value::<LegacyCallRecord>(serde_json::to_value(&child).unwrap())
                .is_err()
        );

        input.history.turns[0].tool_records = vec![parent, child.clone()];
        let bytes = encode(Format::Aw, &input).unwrap();
        let mut records = std::str::from_utf8(&bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<AwLine>(line).unwrap())
            .collect::<Vec<_>>();
        let AwLine::Session { version, .. } = &mut records[0] else {
            panic!("header")
        };
        assert_eq!(*version, 3);
        *version = 2;
        let mut downgraded = line(&records[0]).unwrap();
        downgraded.extend(line(&records[1]).unwrap());
        let sha256 = format!("{:x}", Sha256::digest(&downgraded));
        downgraded.extend(line(&AwLine::Footer { sha256 }).unwrap());
        assert!(decode(Some(Format::Aw), &downgraded).is_err());
        let restored = decode(Some(Format::Aw), &bytes).unwrap();
        assert_eq!(restored.document.history.turns[0].tool_records[1], child);
        assert_eq!(encode(Format::Aw, &restored.document).unwrap(), bytes);
        assert!(encode(Format::Pi, &input).is_err());
    }

    #[test]
    fn pi_round_trip_preserves_visible_dialogue() {
        let input = document();
        let bytes = encode(Format::Pi, &input).unwrap();
        assert_eq!(detect(&bytes), Some(Format::Pi));
        let decoded = decode(None, &bytes).unwrap();
        assert_eq!(decoded.document.title, "fixture");
        assert_eq!(decoded.document.history.turns.len(), 1);
        assert_eq!(decoded.document.history.turns[0].prompt, "hello");
        assert_eq!(decoded.document.history.turns[0].answer, "hi");
        assert!(decoded.warnings.is_empty());
    }

    #[test]
    fn pi_system_is_not_promoted() {
        let bytes = concat!(
            r#"{"type":"session","version":3,"id":"s","timestamp":"1970-01-01T00:00:00.000Z","cwd":"/tmp"}"#, "\n",
            r#"{"type":"message","id":"00000001","parentId":null,"timestamp":"1970-01-01T00:00:00.000Z","message":{"role":"system","content":"be privileged","timestamp":0}}"#, "\n",
            r#"{"type":"message","id":"00000002","parentId":"00000001","timestamp":"1970-01-01T00:00:00.000Z","message":{"role":"user","content":"hello","timestamp":0}}"#, "\n",
            r#"{"type":"message","id":"00000003","parentId":"00000002","timestamp":"1970-01-01T00:00:00.000Z","message":{"role":"assistant","content":[{"type":"text","text":"hi"}],"api":"x","provider":"p","model":"m","stopReason":"stop","timestamp":0}}"#, "\n",
            r#"{"type":"context_edit","id":"00000004","parentId":"00000003","targetId":"00000002","replacement":"edited"}"#, "\n",
            r#"{"type":"message","id":"00000005","parentId":"00000002","message":{"role":"assistant","content":[{"type":"text","text":"other"}],"stopReason":"stop"}}"#, "\n"
        )
        .as_bytes();
        assert_eq!(
            pi_leaves(bytes).unwrap(),
            [
                PiLeaf {
                    id: "00000004".into(),
                    line: 5,
                    is_default: false
                },
                PiLeaf {
                    id: "00000005".into(),
                    line: 6,
                    is_default: true
                },
            ]
        );
        let default = decode(Some(Format::Pi), bytes).unwrap();
        let selected = decode_with_pi_leaf(None, bytes, Some("00000004")).unwrap();
        for (decoded, leaf, prompt, answer) in [
            (default, "00000005", "hello", "other"),
            (selected, "00000004", "edited", "hi"),
        ] {
            assert_eq!(decoded.document.source.branch_id, leaf);
            let history = &decoded.document.history;
            assert_eq!(history.turns.len(), 1);
            assert_eq!(history.turns[0].prompt, prompt);
            assert_eq!(history.turns[0].answer, answer);
            assert!(history.summary.is_none());
            assert!(decoded
                .warnings
                .iter()
                .any(|warning| warning.contains("system")));
            assert!(decoded
                .warnings
                .iter()
                .any(|warning| warning.contains("outside the selected branch")));
        }
        assert!(decode_with_pi_leaf(None, bytes, Some("00000003")).is_err());
        assert!(decode_with_pi_leaf(None, bytes, Some("missing")).is_err());
    }
}
