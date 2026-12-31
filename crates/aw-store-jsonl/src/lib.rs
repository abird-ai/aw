//! Single-owner append-only JSONL session backend.
//!
//! This backend is intentionally smaller than SQLite. It persists conversation
//! admission/effect intent before external actions and preserves unknown outcomes,
//! but does not claim multi-process coordination, ACLs, shared provider accounts,
//! distributed resources or authority-bearing private-state custody.

use aw_agent_core::journal::InvocationTerminal;
use aw_agent_core::{
    AdmittedInputSource, CompactionPlan, ContextCheck, Error, HistoryState, InvocationContext,
    InvocationIdentity, InvocationPurpose, InvocationScope, InvocationStart, JournalAppend,
    JournalEntry, JournalFuture, Outcome, PrincipalId, Result, SummaryInput, SummaryJournal,
    SummaryResult, ToolRecord, Turn, TurnAdmission, TurnJournal, TurnSettlement, TurnStart,
};
use aw_store_api::{
    AgentBindingInfo, BranchInfo, PortableSession, PortableSessionSource, SessionBackend,
    SessionBinding, SessionCursor, SessionInfo, SessionView, StoreBackend, StoreCapabilities,
    StoreCapability as C, StoreDescriptor, StoreKind,
};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

const FORMAT: &str = "aw.session-jsonl";
const VERSION: u32 = 1;
const TOOL_DECLARATION_VERSION: u32 = 2;
const AUTHORED_TOOL_VERSION: u32 = 3;
const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
const MAX_RECORD_BYTES: usize = 2 * 1024 * 1024;
const MAX_SESSIONS: usize = 4096;
const MAIN_BRANCH: &str = "main";

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Record {
    Header {
        format: String,
        version: u32,
        session: SessionInfo,
        branch: BranchInfo,
        #[serde(default)]
        parent_session: Option<String>,
    },
    FormatUpgraded {
        version: u32,
    },
    Snapshot {
        history: HistoryState,
    },
    TurnStarted {
        start: TurnStart,
    },
    Entry {
        turn_id: u64,
        entry: JournalEntry,
    },
    TurnFinished {
        turn: Turn,
    },
    Acknowledged {
        note: String,
        at: i64,
    },
    TitleChanged {
        title: String,
        at: i64,
    },
    /// Durable exact source + model/account/cost intent before any
    /// external summarizer request; unknown paid outcome is never replayed.
    CompactionStarted {
        plan: CompactionPlan,
        identity: InvocationIdentity,
    },
    /// A separate paid invocation settlement, not a chat Turn.
    CompactionFinished {
        request_id: String,
        result: SummaryResult,
    },
    /// One append-only CAS advance of the active projection. Original
    /// TurnFinished records remain unchanged in the same JSONL log.
    ProjectionCompacted {
        request_id: String,
        expected_next_turn: u64,
    },
}

#[derive(Clone, Debug)]
struct Header {
    version: u32,
    session: SessionInfo,
    branch: BranchInfo,
    parent_session: Option<String>,
}

#[derive(Clone, Debug)]
struct Pending {
    start: TurnStart,
    entries: Vec<JournalEntry>,
}

#[derive(Clone, Debug)]
struct Loaded {
    header: Header,
    history: HistoryState,
    pending: Option<Pending>,
    compacting: Option<(CompactionPlan, InvocationIdentity)>,
    settled_compaction: Option<(CompactionPlan, SummaryResult)>,
    used_compaction_ids: std::collections::BTreeSet<String>,
}

struct Inner {
    root: PathBuf,
    incarnation: String,
    owner_lock: File,
    owner_pid: u32,
    gate: Mutex<()>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // A concurrent spawn can retain the open-file description until exec.
        // Only the original process may release it at the last Arc.
        if self.owner_pid == std::process::id() {
            let _ = FileExt::unlock(&self.owner_lock);
        }
    }
}

#[derive(Clone)]
pub struct JsonlStore {
    inner: Arc<Inner>,
}

#[derive(Clone)]
pub struct JsonlCursor {
    store: JsonlStore,
    owner: PrincipalId,
    session: String,
}
#[derive(Clone)]
struct JsonlCompactionJournal {
    cursor: JsonlCursor,
    plan: CompactionPlan,
}
impl JsonlCompactionJournal {
    fn require_input(&self, input: &SummaryInput) -> Result<()> {
        if input != &self.plan.input {
            return Err(Error::Denied(
                "summary input differs from prepared immutable plan",
            ));
        }
        Ok(())
    }
}
fn authorize_compaction(
    loaded: &Loaded,
    owner: &PrincipalId,
    plan: &CompactionPlan,
    identity: &InvocationIdentity,
) -> Result<()> {
    if loaded.header.session.owner != *owner
        || identity.actor != *owner
        || identity.account_id != loaded.header.session.binding.profile_hint
        || identity.inference_executor != "local"
        || plan.session_id != loaded.header.session.id
    {
        return Err(Error::Denied(
            "compaction actor/account/executor differs from current session",
        ));
    }
    if let Some((started, bound_identity)) = &loaded.compacting {
        if started != plan || bound_identity != identity {
            return Err(Error::Conflict(
                "another bounded summary attempt is in progress",
            ));
        }
    } else if loaded.pending.is_some()
        || loaded.settled_compaction.is_some()
        || loaded.history.needs_reconciliation
    {
        return Err(Error::Conflict(
            "inspect unresolved Session effects/summary first",
        ));
    }
    plan.check_source(&loaded.history)?;
    Ok(())
}
impl SummaryJournal for JsonlCompactionJournal {
    fn authorize<'a>(
        &'a self,
        input: &'a SummaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            self.require_input(input)?;
            let _gate = self.cursor.store.gate()?;
            let loaded = self.cursor.store.load(&self.cursor.session)?;
            authorize_compaction(&loaded, &self.cursor.owner, &self.plan, identity)
        })
    }
    fn begin<'a>(
        &'a self,
        input: &'a SummaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext> {
        Box::pin(async move {
            self.require_input(input)?;
            let input_sha256 = input.digest()?;
            let _gate = self.cursor.store.gate()?;
            let loaded = self.cursor.store.load(&self.cursor.session)?;
            authorize_compaction(&loaded, &self.cursor.owner, &self.plan, identity)?;
            if loaded.compacting.is_some()
                || loaded.used_compaction_ids.contains(&self.plan.request_id)
            {
                return Err(Error::Conflict(
                    "summary request already attempted; inspect, never replay",
                ));
            }
            self.cursor.store.append(
                &self.cursor.session,
                &Record::CompactionStarted {
                    plan: self.plan.clone(),
                    identity: identity.clone(),
                },
            )?;
            Ok(InvocationContext {
                purpose: InvocationPurpose::Summary {
                    operation_id: self.plan.request_id.clone(),
                    input_sha256,
                    sources: input.sources.clone(),
                },
                scope: Some(InvocationScope {
                    session_id: self.cursor.session.clone(),
                    branch_id: MAIN_BRANCH.into(),
                }),
                turn_id: self.plan.expected_next_turn,
                ordinal: 1,
                identity: identity.clone(),
            })
        })
    }
    fn finish<'a>(&'a self, result: &'a SummaryResult) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let _gate = self.cursor.store.gate()?;
            let loaded = self.cursor.store.load(&self.cursor.session)?;
            let (plan, identity) = loaded.compacting.as_ref().ok_or(Error::Conflict(
                "summary result not paired with durable paid intent",
            ))?;
            if plan != &self.plan || identity.actor != self.cursor.owner {
                return Err(Error::Denied(
                    "summary result does not match its actual selected owner",
                ));
            }
            if result.outcome == Outcome::Completed {
                self.plan.projected(&loaded.history, result)?;
            }
            self.cursor.store.append(
                &self.cursor.session,
                &Record::CompactionFinished {
                    request_id: self.plan.request_id.clone(),
                    result: result.clone(),
                },
            )
        })
    }
}

fn now() -> Result<i64> {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Storage("system clock before Unix epoch"))?
        .as_micros();
    i64::try_from(micros).map_err(|_| Error::Limit("timestamp overflow"))
}

fn id(prefix: &str) -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Storage("OS randomness unavailable"))?;
    Ok(format!(
        "{prefix}_{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}

fn validate_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(Error::Config("invalid JSONL session identifier".into()));
    }
    Ok(())
}

fn validate_title(title: &str) -> Result<()> {
    if title.trim().is_empty()
        || title.len() > 160
        || title.chars().any(|c| c.is_control() && !matches!(c, '\t'))
    {
        return Err(Error::Config(
            "session title needs 1..160 printable bytes".into(),
        ));
    }
    Ok(())
}

fn validate_binding(binding: &SessionBinding) -> Result<()> {
    if !binding.working_directory.is_absolute() || !binding.tool_root.is_absolute() {
        return Err(Error::Config(
            "stored execution paths must be absolute".into(),
        ));
    }
    if binding.system_prompt.len() > aw_agent_core::limits::MAX_PROMPT_BYTES {
        return Err(Error::Limit("system prompt too large"));
    }
    for value in [&binding.profile_hint, &binding.model_hint] {
        if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
            return Err(Error::Config("invalid profile/model hint".into()));
        }
    }
    if binding.destination_fingerprint.len() != 64
        || !binding
            .destination_fingerprint
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::Config("invalid destination fingerprint".into()));
    }
    Ok(())
}

fn validate_document(document: &PortableSession) -> Result<()> {
    if document.version != 1 {
        return Err(Error::Config("unsupported portable session version".into()));
    }
    validate_title(&document.title)?;
    if !document.history.context_blocks.is_empty() {
        return Err(Error::Denied(
            "JSONL backend cannot import authority-bound context artifacts; use aw-tree/SQLite",
        ));
    }
    if document.history.turns.len() > aw_agent_core::limits::MAX_ATTEMPTS {
        return Err(Error::Limit("portable session has too many turns"));
    }
    Ok(())
}

impl JsonlStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        if aw_platform::secure_private_files_supported() {
            aw_platform::ensure_private_dir(root)
                .map_err(|_| Error::Denied("JSONL session directory is not private"))?;
        } else if !root.exists() {
            fs::create_dir_all(root)?;
        }
        let root = root.canonicalize()?;
        let lock_path = root.join(".owner.lock");
        let lock = if aw_platform::secure_private_files_supported() {
            match aw_platform::open_private_existing(&lock_path, true) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    aw_platform::open_private_new(&lock_path)?
                }
                Err(error) => return Err(error.into()),
            }
        } else {
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&lock_path)?
        };
        let incarnation = id("jsonl_owner")?;
        FileExt::try_lock_exclusive(&lock)
            .map_err(|_| Error::Conflict("another aw process owns this JSONL session directory"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                root,
                incarnation,
                owner_lock: lock,
                owner_pid: std::process::id(),
                gate: Mutex::new(()),
            }),
        })
    }

    pub fn root(&self) -> &Path {
        &self.inner.root
    }

    fn gate(&self) -> Result<MutexGuard<'_, ()>> {
        if self.inner.owner_pid != std::process::id() {
            return Err(Error::Conflict("JSONL store belongs to another process"));
        }
        self.inner
            .gate
            .lock()
            .map_err(|_| Error::Storage("JSONL session lock poisoned"))
    }

    fn file(&self, session: &str) -> Result<PathBuf> {
        validate_id(session)?;
        Ok(self.inner.root.join(format!("{session}.jsonl")))
    }

    fn create_file(&self, session: &str) -> Result<File> {
        let path = self.file(session)?;
        let file = if aw_platform::secure_private_files_supported() {
            aw_platform::open_private_new(&path)?
        } else {
            OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)?
        };
        Ok(file)
    }

    fn append(&self, session: &str, record: &Record) -> Result<()> {
        let bytes =
            serde_json::to_vec(record).map_err(|_| Error::Storage("cannot encode JSONL record"))?;
        if bytes.len() > MAX_RECORD_BYTES {
            return Err(Error::Limit("JSONL record exceeds 2 MiB"));
        }
        let path = self.file(session)?;
        let metadata = fs::metadata(&path)?;
        if metadata.len() > MAX_FILE_BYTES as u64 {
            return Err(Error::Limit("JSONL session exceeds 32 MiB"));
        }
        let mut file = OpenOptions::new().append(true).open(&path)?;
        file.write_all(&bytes)?;
        file.write_all(
            b"
",
        )?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    }

    fn write_new(
        &self,
        mut session: SessionInfo,
        mut branch: BranchInfo,
        parent_session: Option<String>,
        snapshot: Option<HistoryState>,
    ) -> Result<(SessionInfo, BranchInfo)> {
        let mut file = self.create_file(&session.id)?;
        let header = Record::Header {
            format: FORMAT.into(),
            version: if snapshot.as_ref().is_some_and(history_has_authored_tools) {
                AUTHORED_TOOL_VERSION
            } else if snapshot.as_ref().is_some_and(history_has_tool_declarations) {
                TOOL_DECLARATION_VERSION
            } else {
                VERSION
            },
            session: session.clone(),
            branch: branch.clone(),
            parent_session,
        };
        write_record(&mut file, &header)?;
        if let Some(history) = snapshot {
            write_record(&mut file, &Record::Snapshot { history })?;
        }
        file.flush()?;
        file.sync_all()?;
        let loaded = self.load(&session.id)?;
        session = loaded.header.session;
        branch = loaded.header.branch;
        Ok((session, branch))
    }

    fn load(&self, session: &str) -> Result<Loaded> {
        let path = self.file(session)?;
        let file = OpenOptions::new().read(true).open(&path)?;
        let length = file.metadata()?.len();
        if length == 0 || length > MAX_FILE_BYTES as u64 {
            return Err(Error::Limit("JSONL session file is empty or oversized"));
        }
        let mut bytes = Vec::with_capacity(length as usize);
        file.take(MAX_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_FILE_BYTES
            || !bytes.ends_with(
                b"
",
            )
        {
            return Err(Error::Limit(
                "JSONL session must be bounded and newline terminated",
            ));
        }
        let text =
            std::str::from_utf8(&bytes).map_err(|_| Error::Config("JSONL must be UTF-8".into()))?;

        let mut lines = text.lines();
        let first = lines
            .next()
            .ok_or(Error::Storage("JSONL session missing header"))?;
        let record: Record = serde_json::from_str(first)
            .map_err(|_| Error::Storage("invalid JSONL session header"))?;
        let (mut session_info, mut branch, parent_session, mut version) = match record {
            Record::Header {
                format,
                version,
                session,
                branch,
                parent_session,
            } if format == FORMAT
                && matches!(
                    version,
                    VERSION | TOOL_DECLARATION_VERSION | AUTHORED_TOOL_VERSION
                ) =>
            {
                (session, branch, parent_session, version)
            }
            _ => return Err(Error::Storage("unsupported JSONL session header")),
        };
        if session_info.id != session
            || branch.session_id != session
            || branch.id != MAIN_BRANCH
            || branch.name != MAIN_BRANCH
        {
            return Err(Error::Storage("JSONL header identity mismatch"));
        }
        validate_binding(&session_info.binding)?;

        let mut history = HistoryState::default();
        let mut pending: Option<Pending> = None;
        let mut compacting: Option<(CompactionPlan, InvocationIdentity)> = None;
        let mut settled_compaction: Option<(CompactionPlan, SummaryResult)> = None;
        let mut used_compaction_ids = std::collections::BTreeSet::new();
        let mut saw_snapshot = false;
        let mut saw_live = false;
        let mut record_count = 1usize;
        for line in lines {
            record_count = record_count
                .checked_add(1)
                .ok_or(Error::Limit("JSONL record count overflow"))?;
            if record_count > 32768 || line.len() > MAX_RECORD_BYTES {
                return Err(Error::Limit("JSONL record count/size exceeds bound"));
            }
            let record: Record = serde_json::from_str(line)
                .map_err(|_| Error::Storage("invalid JSONL session record"))?;
            if record_has_tool_declarations(&record) && version < TOOL_DECLARATION_VERSION {
                return Err(Error::Storage(
                    "Tool declaration evidence requires JSONL format 2",
                ));
            }
            if record_has_authored_tools(&record) && version < AUTHORED_TOOL_VERSION {
                return Err(Error::Storage(
                    "authored Tool evidence requires JSONL format 3",
                ));
            }
            match record {
                Record::FormatUpgraded { version: next } => {
                    if !(next > version
                        && matches!(next, TOOL_DECLARATION_VERSION | AUTHORED_TOOL_VERSION))
                    {
                        return Err(Error::Storage("unsupported JSONL format transition"));
                    }
                    version = next;
                }
                Record::Header { .. } => {
                    return Err(Error::Storage("duplicate JSONL session header"))
                }
                Record::Snapshot { history: snapshot } => {
                    if saw_snapshot || saw_live || pending.is_some() {
                        return Err(Error::Storage(
                            "JSONL snapshot must occur once after header",
                        ));
                    }
                    aw_agent_core::Conversation::validate_history(
                        &session_info.binding.system_prompt,
                        &snapshot,
                    )?;
                    history = snapshot;
                    saw_snapshot = true;
                }
                Record::TurnStarted { start } => {
                    saw_live = true;
                    if compacting.is_some() || settled_compaction.is_some() {
                        return Err(Error::Storage(
                            "pending summary receipt/application blocks another turn",
                        ));
                    }
                    if pending.is_some()
                        || start.turn_id != history.next_turn_id
                        || start.prompt.trim().is_empty()
                        || start.prompt.len() > aw_agent_core::limits::MAX_PROMPT_BYTES
                    {
                        return Err(Error::Storage("invalid JSONL turn admission"));
                    }
                    pending = Some(Pending {
                        start,
                        entries: Vec::new(),
                    });
                }
                Record::Entry { turn_id, entry } => {
                    saw_live = true;
                    let active = pending
                        .as_mut()
                        .ok_or(Error::Storage("journal entry without active turn"))?;
                    if active.start.turn_id != turn_id || active.entries.len() >= 512 {
                        return Err(Error::Storage("journal entry turn mismatch/overflow"));
                    }
                    validate_entry_tool_declarations(&active.entries, &entry)?;
                    if version >= AUTHORED_TOOL_VERSION {
                        aw_agent_core::journal::validate_tool_entry(&active.entries, &entry)?;
                        if matches!(&entry, JournalEntry::ToolStarted { source: Some(source), .. } if source.claim_route.is_some())
                        {
                            return Err(Error::Denied(
                                "JSONL cannot retain a claim-gated source route",
                            ));
                        }
                    }
                    active.entries.push(entry);
                }
                Record::TurnFinished { turn } => {
                    saw_live = true;
                    let active = pending
                        .take()
                        .ok_or(Error::Storage("finished turn without admission"))?;
                    validate_finished(&active.start, &turn)?;
                    validate_tool_declarations(&active.entries, &turn)?;
                    aw_agent_core::journal::validate_authored_projection(active.entries, &turn)?;
                    if turn.id != history.next_turn_id {
                        return Err(Error::Storage("finished turn ID mismatch"));
                    }
                    history.turns.push(turn);
                    history.next_turn_id = history
                        .next_turn_id
                        .checked_add(1)
                        .ok_or(Error::Limit("turn ID overflow"))?;
                }
                Record::Acknowledged { note, .. } => {
                    saw_live = true;
                    if note.trim().is_empty() || note.len() > 4096 {
                        return Err(Error::Storage("invalid JSONL acknowledgement"));
                    }
                    if let Some(active) = pending.take() {
                        // Preserve authored causal facts on explicit recovery.
                        // The original journal remains immutable; no Tool or
                        // provider is invoked by acknowledgement.
                        if active
                            .entries
                            .iter()
                            .any(aw_agent_core::journal::entry_has_authored_tool)
                        {
                            let receipts = aw_agent_core::journal::project_run_receipts(
                                active.entries.into_iter().map(Ok),
                            )?;
                            let recovered = Turn {
                                id: active.start.turn_id,
                                prompt: active.start.prompt,
                                answer: receipts.assistant_text,
                                model: active.start.identity.model,
                                profile: active.start.identity.account_id,
                                outcome: Outcome::Failed,
                                meta: None,
                                error: Some(
                                    "original pending Turn inspected; no action replayed".into(),
                                ),
                                actor: Some(active.start.identity.actor),
                                tool_records: receipts.tool_records,
                                invocations: receipts.invocations,
                                context_messages: Vec::new(),
                                needs_reconciliation: true,
                            };
                            recovered.validate_authored_tools()?;
                            history.turns.push(recovered);
                        }
                        history.next_turn_id = history
                            .next_turn_id
                            .max(active.start.turn_id.saturating_add(1));
                    }
                    history.needs_reconciliation = false;
                    // An inspected, uncertain paid summary attempt is not
                    // regenerated or applied automatically on restart.
                    compacting = None;
                    settled_compaction = None;
                }
                Record::TitleChanged { title, .. } => {
                    validate_title(&title)?;
                    session_info.title = title;
                }
                Record::CompactionStarted { plan, identity } => {
                    saw_live = true;
                    if pending.is_some()
                        || compacting.is_some()
                        || settled_compaction.is_some()
                        || history.needs_reconciliation
                        || !used_compaction_ids.insert(plan.request_id.clone())
                        || plan.session_id != session
                        || identity.actor != session_info.owner
                        || identity.account_id != session_info.binding.profile_hint
                        || plan.check_source(&history).is_err()
                        || used_compaction_ids.len() > 256
                    {
                        return Err(Error::Storage(
                            "invalid or conflicting durable compaction start",
                        ));
                    }
                    compacting = Some((plan, identity));
                }
                Record::CompactionFinished { request_id, result } => {
                    saw_live = true;
                    let (plan, _) = compacting
                        .take()
                        .ok_or(Error::Storage("summary result has no durable paid intent"))?;
                    if request_id != plan.request_id
                        || (result.outcome == Outcome::Completed
                            && (result.text.trim().is_empty()
                                || result.text.len() > plan.input.max_output_bytes))
                    {
                        return Err(Error::Storage("invalid settled summary result"));
                    }
                    if result.outcome == Outcome::Completed {
                        settled_compaction = Some((plan, result));
                    }
                }
                Record::ProjectionCompacted {
                    request_id,
                    expected_next_turn,
                } => {
                    saw_live = true;
                    let (plan, result) = settled_compaction.take().ok_or(Error::Storage(
                        "projection advance without successful summary",
                    ))?;
                    if request_id != plan.request_id
                        || expected_next_turn != plan.expected_next_turn
                    {
                        return Err(Error::Storage("projection CAS source revision mismatch"));
                    }
                    history = plan.projected(&history, &result)?;
                    history.needs_reconciliation = false;
                    aw_agent_core::Conversation::validate_history(
                        &session_info.binding.system_prompt,
                        &history,
                    )?;
                }
            }
        }

        if pending.is_some() || compacting.is_some() || settled_compaction.is_some() {
            history.needs_reconciliation = true;
        }
        // Full projection validity is checked once after the whole durable
        // event log is replayed. Previously it was checked after EVERY
        // TurnFinished while scanning all preceding events: long sessions
        // caused quadratic revalidation inside quadratic repeated file reads.
        aw_agent_core::Conversation::validate_history(
            &session_info.binding.system_prompt,
            &history,
        )?;
        session_info.next_turn = history.next_turn_id;
        session_info.updated_at = file_micros(&path)?;
        branch.head = history.turns.last().map_or_else(
            || session_info.root_node.clone(),
            |turn| format!("turn:{}", turn.id),
        );
        // Revision is monotonic even when old immutable Turns leave the
        // active projection following a successful append-only checkpoint.
        branch.revision = history.next_turn_id.saturating_sub(1);
        branch.active_run = pending
            .as_ref()
            .map(|active| format!("jsonl:turn:{}", active.start.turn_id));

        Ok(Loaded {
            header: Header {
                version,
                session: session_info,
                branch,
                parent_session,
            },
            history,
            pending,
            compacting,
            settled_compaction,
            used_compaction_ids,
        })
    }

    // Caller holds the gate. Only skip a log already validated in this same read.
    fn visit_owned(
        &self,
        owner: &PrincipalId,
        already_read: Option<&str>,
        mut remaining: usize,
        mut visit: impl FnMut(SessionInfo, bool) -> Result<()>,
    ) -> Result<()> {
        for entry in fs::read_dir(&self.inner.root)? {
            let path = entry?.path();
            if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|value| value.to_str()) else {
                continue;
            };
            if Some(id) == already_read || validate_id(id).is_err() {
                continue;
            }
            let loaded = self.load(id)?;
            if &loaded.header.session.owner != owner {
                continue;
            }
            remaining = remaining
                .checked_sub(1)
                .ok_or(Error::Limit("too many JSONL sessions"))?;
            visit(loaded.header.session, loaded.history.needs_reconciliation)?;
        }
        Ok(())
    }

    /// Preflight a new file or fork for an activating host. No reservation:
    /// recheck siblings with `activation_binding` before attaching the Agent.
    pub fn check_new_session(&self, owner: &PrincipalId, tool_root: &Path) -> Result<()> {
        let _gate = self.gate()?;
        self.visit_owned(owner, None, MAX_SESSIONS - 1, |session, unresolved| {
            check_sibling(tool_root, &session, unresolved)
        })
    }

    /// Resolve the exact Agent and check other logs at its saved tool root.
    /// The selected journal retains its own recovery and admission checks.
    pub fn activation_binding(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<AgentBindingInfo> {
        self.resolve_binding(owner, session, branch, true)
    }

    fn resolve_binding(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        activating: bool,
    ) -> Result<AgentBindingInfo> {
        if branch != MAIN_BRANCH {
            return Err(Error::Denied(
                "JSONL Agent binding requires the existing main branch",
            ));
        }
        let _gate = self.gate()?;
        let selected = self.load(session)?.header.session;
        if &selected.owner != owner {
            return Err(Error::Denied(
                "JSONL session belongs to another local principal",
            ));
        }
        // Exact discovery remains available for inspection beyond the list bound.
        let limit = if activating {
            MAX_SESSIONS - 1
        } else {
            usize::MAX
        };
        let mut primary = true;
        self.visit_owned(owner, Some(session), limit, |other, unresolved| {
            if activating {
                check_sibling(&selected.binding.tool_root, &other, unresolved)?;
            }
            primary &= (selected.created_at, session) < (other.created_at, other.id.as_str());
            Ok(())
        })?;
        Ok(agent_root(selected.created_at, selected.id, primary))
    }

    fn cursor(&self, owner: PrincipalId, session: String) -> Arc<dyn SessionCursor> {
        Arc::new(JsonlCursor {
            store: self.clone(),
            owner,
            session,
        })
    }
}

fn write_record(file: &mut File, record: &Record) -> Result<()> {
    let bytes =
        serde_json::to_vec(record).map_err(|_| Error::Storage("cannot encode JSONL record"))?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(Error::Limit("JSONL record exceeds 2 MiB"));
    }
    file.write_all(&bytes)?;
    file.write_all(
        b"
",
    )?;
    Ok(())
}

fn file_micros(path: &Path) -> Result<i64> {
    let modified = fs::metadata(path)?
        .modified()
        .map_err(|_| Error::Storage("JSONL modification time unavailable"))?;
    let micros = modified
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Storage("JSONL modification time before Unix epoch"))?
        .as_micros();
    i64::try_from(micros).map_err(|_| Error::Limit("timestamp overflow"))
}

fn entry_tool_declarations(
    entry: &JournalEntry,
) -> Option<&aw_agent_core::ToolDeclarationEvidence> {
    match entry {
        JournalEntry::ModelInvocationAdmitted { admission } => admission.tool_declarations.as_ref(),
        JournalEntry::InvocationStarted {
            tool_declarations, ..
        } => tool_declarations.as_ref(),
        JournalEntry::InvocationFinished { record } => record.tool_declarations.as_ref(),
        _ => None,
    }
}

fn validate_entry_tool_declarations(entries: &[JournalEntry], entry: &JournalEntry) -> Result<()> {
    if let Some(evidence) = entry_tool_declarations(entry) {
        evidence.validate()?;
    }
    match entry {
        JournalEntry::InvocationStarted {
            ordinal,
            identity,
            tool_declarations,
        } => {
            let admission = entries.iter().find_map(|entry| match entry {
                JournalEntry::ModelInvocationAdmitted { admission }
                    if admission.ordinal == *ordinal =>
                {
                    Some(admission)
                }
                _ => None,
            });
            if admission.is_some_and(|admission| {
                (admission.tool_declarations.is_some() || tool_declarations.is_some())
                    && (admission.identity != *identity
                        || admission.tool_declarations != *tool_declarations)
            }) {
                return Err(Error::Storage(
                    "JSONL Tool declarations differ from admission",
                ));
            }
        }
        JournalEntry::InvocationFinished { record } => {
            let started = entries.iter().find_map(|entry| match entry {
                JournalEntry::InvocationStarted {
                    ordinal,
                    identity,
                    tool_declarations,
                } if *ordinal == record.ordinal => Some((identity, tool_declarations)),
                _ => None,
            });
            if (record.tool_declarations.is_some()
                || started.is_some_and(|(_, tools)| tools.is_some()))
                && !started.is_some_and(|(identity, tools)| {
                    identity == &record.identity && tools == &record.tool_declarations
                })
            {
                return Err(Error::Storage(
                    "JSONL Tool declarations differ from original intent",
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

fn history_has_authored_tools(history: &HistoryState) -> bool {
    history.turns.iter().any(Turn::has_authored_tools)
}

fn record_has_authored_tools(record: &Record) -> bool {
    match record {
        Record::Entry { entry, .. } => aw_agent_core::journal::entry_has_authored_tool(entry),
        Record::TurnFinished { turn } => turn.has_authored_tools(),
        Record::Snapshot { history } => history_has_authored_tools(history),
        _ => false,
    }
}

fn history_has_tool_declarations(history: &HistoryState) -> bool {
    history.turns.iter().any(|turn| {
        turn.invocations
            .iter()
            .any(|record| record.tool_declarations.is_some())
    })
}

fn record_has_tool_declarations(record: &Record) -> bool {
    match record {
        Record::Entry { entry, .. } => entry_tool_declarations(entry).is_some(),
        Record::TurnFinished { turn } => turn
            .invocations
            .iter()
            .any(|record| record.tool_declarations.is_some()),
        Record::Snapshot { history } => history_has_tool_declarations(history),
        _ => false,
    }
}

fn validate_tool_declarations(entries: &[JournalEntry], turn: &Turn) -> Result<()> {
    if !entries
        .iter()
        .any(|entry| entry_tool_declarations(entry).is_some())
        && !turn
            .invocations
            .iter()
            .any(|record| record.tool_declarations.is_some())
    {
        return Ok(());
    }
    let started = entries
        .iter()
        .filter_map(|entry| match entry {
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            } => Some((*ordinal, identity, tool_declarations)),
            _ => None,
        })
        .collect::<Vec<_>>();
    if started.len() != turn.invocations.len()
        || !started
            .iter()
            .zip(&turn.invocations)
            .all(|((ordinal, identity, tools), record)| {
                *ordinal == record.ordinal
                    && *identity == &record.identity
                    && *tools == &record.tool_declarations
            })
    {
        return Err(Error::Storage(
            "final JSONL Tool declaration evidence differs from original intent",
        ));
    }
    Ok(())
}

fn validate_finished(start: &TurnStart, turn: &Turn) -> Result<()> {
    if turn.id != start.turn_id
        || turn.prompt != start.prompt
        || turn.actor.as_ref() != Some(&start.identity.actor)
        || turn.model != start.identity.model
        || turn.profile != start.identity.account_id
    {
        return Err(Error::Storage("final turn differs from admitted intent"));
    }
    if turn.answer.len() > aw_agent_core::limits::MAX_OUTPUT_BYTES {
        return Err(Error::Limit("turn answer exceeds output bound"));
    }
    Ok(())
}

impl StoreBackend for JsonlStore {
    fn descriptor(&self) -> StoreDescriptor {
        StoreDescriptor {
            kind: StoreKind::Jsonl,
            name: "jsonl".into(),
            durable: true,
            capabilities: StoreCapabilities::new([
                C::Sessions,
                C::Branches,
                C::Forks,
                C::Journal,
                C::ArchiveImport,
                C::ArchiveExport,
                C::EffectRecovery,
            ]),
        }
    }
}

fn check_sibling(tool_root: &Path, other: &SessionInfo, unresolved: bool) -> Result<()> {
    if unresolved && other.binding.tool_root == tool_root {
        return Err(Error::Denied(
            "another JSONL Session at this tool root has uncertain external effects; inspect and acknowledge that Session first",
        ));
    }
    Ok(())
}

fn agent_root(created_at: i64, session_id: String, primary: bool) -> AgentBindingInfo {
    AgentBindingInfo {
        agent_handle: if primary {
            "0".into()
        } else {
            session_id.clone()
        },
        session_id,
        branch_id: MAIN_BRANCH.into(),
        domain_handle: "0".into(),
        identity_handle: "0".into(),
        project_handle: "0".into(),
        session_created_at: created_at,
        branch_created_at: created_at,
    }
}

impl SessionBackend for JsonlStore {
    fn create(
        &self,
        owner: &PrincipalId,
        title: &str,
        binding: SessionBinding,
    ) -> Result<(SessionInfo, BranchInfo, Arc<dyn SessionCursor>)> {
        validate_title(title)?;
        validate_binding(&binding)?;
        let _gate = self.gate()?;
        let at = now()?;
        let session_id = id("js")?;
        let session = SessionInfo {
            id: session_id.clone(),
            owner: owner.clone(),
            title: title.into(),
            imported: false,
            workspace_id: "local".into(),
            binding,
            root_node: "root".into(),
            next_turn: 1,
            created_at: at,
            updated_at: at,
        };
        let branch = BranchInfo {
            id: MAIN_BRANCH.into(),
            session_id: session_id.clone(),
            name: MAIN_BRANCH.into(),
            head: "root".into(),
            revision: 0,
            active_run: None,
        };
        let (session, branch) = self.write_new(session, branch, None, None)?;
        let cursor = self.cursor(owner.clone(), session.id.clone());
        Ok((session, branch, cursor))
    }

    fn open(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<Arc<dyn SessionCursor>> {
        if branch != MAIN_BRANCH {
            return Err(Error::Denied(
                "JSONL sessions use one file-backed main branch; fork creates a new session file",
            ));
        }
        let _gate = self.gate()?;
        let loaded = self.load(session)?;
        if &loaded.header.session.owner != owner {
            return Err(Error::Denied(
                "JSONL session belongs to another local principal",
            ));
        }
        Ok(self.cursor(owner.clone(), session.into()))
    }

    fn list(&self, owner: &PrincipalId) -> Result<Vec<SessionInfo>> {
        let _gate = self.gate()?;
        let mut sessions = Vec::new();
        self.visit_owned(owner, None, MAX_SESSIONS, |session, _| {
            sessions.push(session);
            Ok(())
        })?;
        sessions.sort_unstable_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(sessions)
    }

    fn set_title(&self, owner: &PrincipalId, session: &str, title: &str) -> Result<SessionInfo> {
        validate_title(title)?;
        let _gate = self.gate()?;
        let loaded = self.load(session)?;
        if &loaded.header.session.owner != owner {
            return Err(Error::Denied(
                "JSONL session belongs to another local principal",
            ));
        }
        self.append(
            session,
            &Record::TitleChanged {
                title: title.into(),
                at: now()?,
            },
        )?;
        Ok(self.load(session)?.header.session)
    }

    fn branches(&self, owner: &PrincipalId, session: &str) -> Result<Vec<BranchInfo>> {
        let _gate = self.gate()?;
        let loaded = self.load(session)?;
        if &loaded.header.session.owner != owner {
            return Err(Error::Denied(
                "JSONL session belongs to another local principal",
            ));
        }
        Ok(vec![loaded.header.branch])
    }

    fn agent_binding(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<AgentBindingInfo> {
        self.resolve_binding(owner, session, branch, false)
    }

    fn agent_bindings(&self, owner: &PrincipalId) -> Result<Vec<AgentBindingInfo>> {
        let _gate = self.gate()?;
        let mut roots = Vec::new();
        self.visit_owned(owner, None, MAX_SESSIONS, |session, _| {
            roots.push((session.created_at, session.id));
            Ok(())
        })?;
        if roots.is_empty() {
            return Err(Error::Denied("no JSONL Agent Sessions available"));
        }
        roots.sort_unstable();
        Ok(roots
            .into_iter()
            .enumerate()
            .map(|(index, (created_at, id))| agent_root(created_at, id, index == 0))
            .collect())
    }

    fn fork(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        name: &str,
    ) -> Result<Arc<dyn SessionCursor>> {
        validate_title(name)?;
        if branch != MAIN_BRANCH {
            return Err(Error::Denied(
                "JSONL backend has one branch per session file",
            ));
        }
        let _gate = self.gate()?;
        let loaded = self.load(session)?;
        if &loaded.header.session.owner != owner {
            return Err(Error::Denied(
                "JSONL session belongs to another local principal",
            ));
        }
        if loaded.pending.is_some() || loaded.history.needs_reconciliation {
            return Err(Error::Conflict(
                "inspect/reconcile the current JSONL session before forking",
            ));
        }

        let at = now()?;
        let new_id = id("js")?;
        let mut info = loaded.header.session.clone();
        info.id = new_id.clone();
        info.title = name.into();
        info.imported = false;
        info.root_node = "root".into();
        info.created_at = at;
        info.updated_at = at;
        info.next_turn = loaded.history.next_turn_id;
        let branch = BranchInfo {
            id: MAIN_BRANCH.into(),
            session_id: new_id.clone(),
            name: MAIN_BRANCH.into(),
            head: loaded.header.branch.head,
            revision: loaded.header.branch.revision,
            active_run: None,
        };
        self.write_new(info, branch, Some(session.into()), Some(loaded.history))?;
        Ok(self.cursor(owner.clone(), new_id))
    }

    fn export_document(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<PortableSession> {
        if branch != MAIN_BRANCH {
            return Err(Error::Denied(
                "JSONL backend has one branch per session file",
            ));
        }
        let _gate = self.gate()?;
        let loaded = self.load(session)?;
        if &loaded.header.session.owner != owner {
            return Err(Error::Denied(
                "JSONL session belongs to another local principal",
            ));
        }
        if loaded.pending.is_some() || loaded.history.needs_reconciliation {
            return Err(Error::Conflict(
                "inspect/reconcile the JSONL session before exporting",
            ));
        }
        Ok(PortableSession {
            version: 1,
            title: loaded.header.session.title,
            cwd: Some(loaded.header.session.binding.working_directory.clone()),
            source: PortableSessionSource {
                backend: StoreKind::Jsonl,
                session_id: session.into(),
                branch_id: MAIN_BRANCH.into(),
                parent_session: loaded.header.parent_session,
            },
            history: loaded.history,
        })
    }

    fn import_document(
        &self,
        owner: &PrincipalId,
        document: PortableSession,
        binding: SessionBinding,
    ) -> Result<(SessionInfo, BranchInfo, Arc<dyn SessionCursor>)> {
        validate_document(&document)?;
        validate_binding(&binding)?;
        aw_agent_core::Conversation::validate_history(&binding.system_prompt, &document.history)?;
        let _gate = self.gate()?;
        let at = now()?;
        let session_id = id("js")?;
        let session = SessionInfo {
            id: session_id.clone(),
            owner: owner.clone(),
            title: document.title,
            imported: true,
            workspace_id: "local".into(),
            binding,
            root_node: "root".into(),
            next_turn: document.history.next_turn_id,
            created_at: at,
            updated_at: at,
        };
        let branch = BranchInfo {
            id: MAIN_BRANCH.into(),
            session_id: session_id.clone(),
            name: MAIN_BRANCH.into(),
            head: document
                .history
                .turns
                .last()
                .map_or_else(|| "root".into(), |turn| format!("turn:{}", turn.id)),
            revision: document.history.turns.len() as u64,
            active_run: None,
        };
        let (session, branch) = self.write_new(
            session,
            branch,
            Some(document.source.session_id),
            Some(document.history),
        )?;
        let cursor = self.cursor(owner.clone(), session.id.clone());
        Ok((session, branch, cursor))
    }
}

impl SessionCursor for JsonlCursor {
    fn session_id(&self) -> &str {
        &self.session
    }

    fn branch(&self) -> Result<BranchInfo> {
        let _gate = self.store.gate()?;
        let loaded = self.store.load(&self.session)?;
        if loaded.header.session.owner != self.owner {
            return Err(Error::Denied("JSONL session owner changed"));
        }
        Ok(loaded.header.branch)
    }

    fn view(&self) -> Result<SessionView> {
        let _gate = self.store.gate()?;
        let loaded = self.store.load(&self.session)?;
        if loaded.header.session.owner != self.owner {
            return Err(Error::Denied("JSONL session owner changed"));
        }
        Ok(SessionView {
            session: loaded.header.session,
            branch: loaded.header.branch,
            history: loaded.history,
        })
    }

    fn journal(&self) -> Arc<dyn TurnJournal> {
        Arc::new(self.clone())
    }
    fn compaction_journal(&self, plan: CompactionPlan) -> Result<Arc<dyn SummaryJournal>> {
        let _gate = self.store.gate()?;
        let loaded = self.store.load(&self.session)?;
        if loaded.pending.is_some()
            || loaded.compacting.is_some()
            || loaded.settled_compaction.is_some()
            || loaded.history.needs_reconciliation
            || loaded.used_compaction_ids.contains(&plan.request_id)
            || loaded.header.session.owner != self.owner
        {
            return Err(Error::Conflict(
                "JSONL compact source is pending, settled or already attempted",
            ));
        }
        if plan.session_id != self.session {
            return Err(Error::Denied("compaction plan for different Session"));
        }
        plan.check_materialization(&loaded.history)?;
        Ok(Arc::new(JsonlCompactionJournal {
            cursor: self.clone(),
            plan,
        }))
    }
    fn compaction_ready(&self) -> Result<Option<String>> {
        let _gate = self.store.gate()?;
        let loaded = self.store.load(&self.session)?;
        if loaded.header.session.owner != self.owner {
            return Err(Error::Denied("JSONL compaction belongs to another actor"));
        }
        Ok(loaded.settled_compaction.map(|(plan, _)| plan.request_id))
    }
    fn apply_compaction(&self, request_id: &str) -> Result<HistoryState> {
        let _gate = self.store.gate()?;
        let loaded = self.store.load(&self.session)?;
        if loaded.header.session.owner != self.owner
            || loaded.pending.is_some()
            || loaded.compacting.is_some()
        {
            return Err(Error::Denied(
                "cannot compact a different owner or unfinished turn",
            ));
        }
        let (plan, result) = loaded.settled_compaction.ok_or(Error::Conflict(
            "no successfully finished summary to apply without model replay",
        ))?;
        if request_id != plan.request_id {
            return Err(Error::Conflict(
                "summary request ID differs from settled exact plan",
            ));
        }
        let mut next = plan.projected(&loaded.history, &result)?;
        next.needs_reconciliation = false;
        aw_agent_core::Conversation::validate_history(
            &loaded.header.session.binding.system_prompt,
            &next,
        )?;
        self.store.append(
            &self.session,
            &Record::ProjectionCompacted {
                request_id: request_id.to_owned(),
                expected_next_turn: plan.expected_next_turn,
            },
        )?;
        Ok(next)
    }
}

// The same serial-attempt gate applies with or without a segmented admission.
// This is a live writer check, not a new constraint on historical readers.
fn next_invocation_ordinal(entries: &[JournalEntry]) -> Option<u32> {
    let mut next = 1u32;
    let mut open = None;
    for entry in entries {
        match entry {
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            } => {
                if *ordinal != next || open.is_some() {
                    return None;
                }
                open = Some((identity, tool_declarations));
            }
            JournalEntry::InvocationFinished { record } => {
                if record.ordinal != next
                    || open.take()? != (&record.identity, &record.tool_declarations)
                    || InvocationTerminal::from_record(record).ok()? == InvocationTerminal::Unknown
                {
                    return None;
                }
                next = next.checked_add(1)?;
            }
            _ => {}
        }
    }
    open.is_none().then_some(next)
}

impl JsonlCursor {
    fn append_entry(&self, turn_id: u64, entry: JournalEntry) -> Result<()> {
        let _gate = self.store.gate()?;
        let loaded = self.store.load(&self.session)?;
        let pending = loaded
            .pending
            .ok_or(Error::Conflict("JSONL journal has no active turn"))?;
        if pending.start.turn_id != turn_id {
            return Err(Error::Conflict("JSONL journal turn changed"));
        }
        validate_entry_tool_declarations(&pending.entries, &entry)?;
        // The shared validator owns Tool admission/settlement and prevents
        // other journal work while an authored child is open.
        aw_agent_core::journal::validate_tool_entry(&pending.entries, &entry).map_err(|error| {
            if matches!(&entry, JournalEntry::ToolFinished { .. }) {
                Error::Storage("JSONL tool result lacks exact unique durable effect intent")
            } else {
                error
            }
        })?;
        match &entry {
            JournalEntry::AuthoritySegmentStarted { segment } => {
                segment.validate()?;
                let unfinished_provider = next_invocation_ordinal(&pending.entries).is_none();
                let mut open_tools = std::collections::BTreeSet::<String>::new();
                for event in &pending.entries {
                    match event {
                        JournalEntry::ToolStarted { record, .. } => {
                            open_tools.insert(record.call.id.clone());
                        }
                        JournalEntry::ToolFinished { record } => {
                            open_tools.remove(&record.call.id);
                        }
                        _ => {}
                    }
                }
                if unfinished_provider || !open_tools.is_empty() {
                    return Err(Error::Conflict(
                        "AuthoritySegment may advance only at a settled provider/tool boundary",
                    ));
                }
                let prior = pending.entries.iter().filter_map(|entry| match entry {
                    JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                    _ => None,
                });
                let mut last = 0u32;
                for existing in prior {
                    if existing.boundary_id == segment.boundary_id
                        || existing.fingerprint == segment.fingerprint
                    {
                        return Err(Error::Denied(
                            "AuthoritySegment boundary was already journaled",
                        ));
                    }
                    last = last.max(existing.ordinal);
                }
                if segment.ordinal != last.saturating_add(1) {
                    return Err(Error::Denied(
                        "AuthoritySegment ordinal must advance exactly once",
                    ));
                }
            }
            JournalEntry::ModelInvocationAdmitted { admission } => {
                admission.validate()?;
                if admission.identity.actor != self.owner {
                    return Err(Error::Denied(
                        "ModelInvocationAdmission actor differs from Session owner",
                    ));
                }
                let latest = pending
                    .entries
                    .iter()
                    .rev()
                    .find_map(|entry| match entry {
                        JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                        _ => None,
                    })
                    .ok_or(Error::Denied(
                        "ModelInvocationAdmission requires an AuthoritySegment",
                    ))?;
                if admission.authority_segment != latest.ordinal
                    || admission.authority_fingerprint != latest.fingerprint
                {
                    return Err(Error::Denied(
                        "ModelInvocationAdmission is not bound to current AuthoritySegment",
                    ));
                }
                if pending.entries.iter().any(|entry| {
                    matches!(
                        entry,
                        JournalEntry::ModelInvocationAdmitted { admission: prior }
                            if prior.ordinal == admission.ordinal
                                || prior.invocation_id == admission.invocation_id
                    )
                }) {
                    return Err(Error::Denied(
                        "ModelInvocationAdmission identity already used",
                    ));
                }
                if next_invocation_ordinal(&pending.entries) != Some(admission.ordinal) {
                    return Err(Error::Denied(
                        "ModelInvocationAdmission overlaps or skips a provider attempt",
                    ));
                }
            }
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            } => {
                if identity.actor != self.owner
                    || loaded.header.session.owner != self.owner
                    || next_invocation_ordinal(&pending.entries) != Some(*ordinal)
                {
                    return Err(Error::Denied("invalid JSONL invocation identity/ordinal"));
                }
                if pending
                    .entries
                    .iter()
                    .any(|entry| matches!(entry, JournalEntry::AuthoritySegmentStarted { .. }))
                {
                    let admission = pending
                        .entries
                        .iter()
                        .rev()
                        .find_map(|entry| match entry {
                            JournalEntry::ModelInvocationAdmitted { admission }
                                if admission.ordinal == *ordinal =>
                            {
                                Some(admission)
                            }
                            _ => None,
                        })
                        .ok_or(Error::Denied(
                            "segmented JSONL invocation lacks ModelInvocationAdmission",
                        ))?;
                    let segment = pending
                        .entries
                        .iter()
                        .rev()
                        .find_map(|entry| match entry {
                            JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                            _ => None,
                        })
                        .ok_or(Error::Denied(
                            "segmented JSONL invocation lacks current AuthoritySegment",
                        ))?;
                    if &admission.identity != identity
                        || &admission.tool_declarations != tool_declarations
                        || admission.authority_segment != segment.ordinal
                        || admission.authority_fingerprint != segment.fingerprint
                    {
                        return Err(Error::Denied(
                            "JSONL invocation differs from its segment-bound admission",
                        ));
                    }
                }
            }
            JournalEntry::InvocationFinished { record } => {
                InvocationTerminal::from_record(record)?;
                let latest = pending.entries.iter().rev().find(|prior| {
                    matches!(
                        prior,
                        JournalEntry::InvocationStarted { .. }
                            | JournalEntry::InvocationFinished { .. }
                    )
                });
                if !matches!(latest,
                    Some(JournalEntry::InvocationStarted { ordinal, identity, tool_declarations })
                        if *ordinal == record.ordinal && identity == &record.identity
                            && tool_declarations == &record.tool_declarations
                ) {
                    return Err(Error::Storage(
                        "JSONL invocation result has no durable start intent",
                    ));
                }
            }
            JournalEntry::Assistant { message } => {
                if message.role != aw_agent_core::Role::Assistant
                    || message.provider_context.is_some()
                {
                    return Err(Error::Denied("invalid durable JSONL Assistant record"));
                }
            }
            JournalEntry::ToolDenied { .. } | JournalEntry::ToolRevised { .. } => {}
            JournalEntry::ToolStarted { source, .. } => {
                if source
                    .as_ref()
                    .is_some_and(|source| source.claim_route.is_some())
                {
                    return Err(Error::Denied(
                        "claim route evidence belongs to the original source journal",
                    ));
                }
            }
            JournalEntry::ToolFinished { .. } => {}
        }
        let required_version = if aw_agent_core::journal::entry_has_authored_tool(&entry) {
            AUTHORED_TOOL_VERSION
        } else if entry_tool_declarations(&entry).is_some() {
            TOOL_DECLARATION_VERSION
        } else {
            VERSION
        };
        if loaded.header.version < required_version {
            self.store.append(
                &self.session,
                &Record::FormatUpgraded {
                    version: required_version,
                },
            )?;
        }
        self.store
            .append(&self.session, &Record::Entry { turn_id, entry })
    }
}

impl TurnJournal for JsonlCursor {
    fn validate_context<'a>(&'a self, check: ContextCheck<'a>) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            if check
                .plain_identity()?
                .is_some_and(|id| id.actor != self.owner)
            {
                return Err(Error::Denied("JSONL journal caller differs from owner"));
            }
            let _gate = self.store.gate()?;
            let loaded = self.store.load(&self.session)?;
            if loaded.header.session.owner != self.owner {
                return Err(Error::Denied("JSONL session owner changed"));
            }
            if let ContextCheck::Admitted { turn_id, .. } = check {
                if loaded.pending.as_ref().map(|p| p.start.turn_id) != Some(turn_id) {
                    return Err(Error::Conflict("JSONL journal turn changed"));
                }
            }
            Ok(())
        })
    }

    fn owner_incarnation(&self) -> Option<&str> {
        Some(&self.store.inner.incarnation)
    }

    fn invocation_scope(&self) -> Result<Option<InvocationScope>> {
        Ok(Some(InvocationScope {
            session_id: self.session.clone(),
            branch_id: MAIN_BRANCH.into(),
        }))
    }

    fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
        Box::pin(async move {
            let (start, source) = input.into_plain()?;
            let _gate = self.store.gate()?;
            if start.identity.actor != self.owner {
                return Err(Error::Denied("JSONL turn actor differs from session owner"));
            }
            let loaded = self.store.load(&self.session)?;
            if loaded.header.session.owner != self.owner {
                return Err(Error::Denied("JSONL session owner changed"));
            }
            if loaded.pending.is_some() || loaded.history.needs_reconciliation {
                return Err(Error::Conflict(
                    "JSONL session needs inspection before another model/tool action",
                ));
            }
            if start.turn_id != loaded.history.next_turn_id {
                return Err(Error::Conflict(
                    "JSONL session advanced; reload before submitting",
                ));
            }
            self.store
                .append(&self.session, &Record::TurnStarted { start })?;
            Ok(source.into())
        })
    }

    fn append<'a>(&'a self, turn_id: u64, entry: JournalEntry) -> JournalFuture<'a, ()> {
        if matches!(entry, JournalEntry::InvocationStarted { .. }) {
            return Box::pin(async { Err(Error::Denied("invocation requires typed start")) });
        }
        Box::pin(async move { self.append_entry(turn_id, entry) })
    }

    fn start_invocation(
        &self,
        turn_id: u64,
        start: InvocationStart,
    ) -> JournalFuture<'_, JournalAppend> {
        Box::pin(async move {
            if start.retry_projection().is_some() {
                return Err(Error::Denied("JSONL does not support retry comparison"));
            }
            self.append_entry(turn_id, start.into_entry())?;
            Ok(JournalAppend::Committed)
        })
    }

    fn append_authored_tool_start<'a>(
        &'a self,
        turn_id: u64,
        intent: aw_agent_core::journal::AuthoredToolIntent<'a>,
    ) -> JournalFuture<'a, ToolRecord> {
        Box::pin(async move {
            let record = intent.to_record()?;
            self.append(
                turn_id,
                JournalEntry::ToolStarted {
                    record: record.clone(),
                    source: Some(intent.source.clone()),
                },
            )
            .await?;
            Ok(record)
        })
    }

    fn finish<'a>(&'a self, end: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
        // JSONL has no retry or private attribution store. The full factual Turn
        // remains authoritative, including failed and interrupted attempts.
        let (turn, _, _) = end.into_parts();
        Box::pin(async move {
            let _gate = self.store.gate()?;
            let loaded = self.store.load(&self.session)?;
            let pending = loaded
                .pending
                .ok_or(Error::Conflict("JSONL journal has no active turn"))?;
            validate_finished(&pending.start, &turn)?;
            validate_tool_declarations(&pending.entries, &turn)?;
            aw_agent_core::journal::validate_authored_projection(pending.entries, &turn)?;
            self.store
                .append(&self.session, &Record::TurnFinished { turn })
        })
    }

    fn acknowledge<'a>(&'a self, note: String) -> JournalFuture<'a, ()> {
        let this = self.clone();
        Box::pin(async move {
            if note.trim().is_empty() || note.len() > 4096 {
                return Err(Error::Config("inspection note needs 1..4096 bytes".into()));
            }
            let _gate = this.store.gate()?;
            let loaded = this.store.load(&this.session)?;
            if loaded.pending.is_none() && !loaded.history.needs_reconciliation {
                return Err(Error::Conflict(
                    "JSONL session has nothing awaiting inspection",
                ));
            }
            this.store
                .append(&this.session, &Record::Acknowledged { note, at: now()? })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, Outcome, ToolEffect,
        ToolStatus,
    };

    fn owner() -> PrincipalId {
        PrincipalId::new("local:test").unwrap()
    }

    fn binding(root: &Path) -> SessionBinding {
        SessionBinding {
            working_directory: root.to_owned(),
            tool_root: root.to_owned(),
            system_prompt: String::new(),
            profile_hint: "test".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    fn identity(actor: PrincipalId) -> InvocationIdentity {
        InvocationIdentity {
            actor: actor.clone(),
            account_id: "test".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "model".into(),
            grant_revision: 1,
        }
    }

    fn temp() -> PathBuf {
        let path = std::env::temp_dir().join(id("aw-jsonl-test").unwrap());
        fs::create_dir_all(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        path
    }

    #[cfg(unix)]
    #[test]
    fn directory_lock_follows_the_last_cursor_not_a_duplicate_fd() {
        let root = temp();
        let store = JsonlStore::open(&root).unwrap();
        let (_, _, cursor) = store.create(&owner(), "first", binding(&root)).unwrap();
        // Same open-file description as a child between fork and exec.
        let inherited = store.inner.owner_lock.try_clone().unwrap();
        drop(store);
        assert!(matches!(JsonlStore::open(&root), Err(Error::Conflict(_))));
        drop(cursor);
        let next = JsonlStore::open(&root).unwrap();
        drop(inherited);
        assert!(matches!(JsonlStore::open(&root), Err(Error::Conflict(_))));
        drop(next);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn create_finish_reload_and_fork_to_new_file() {
        let root = temp();
        let store = JsonlStore::open(&root).unwrap();
        let actor = owner();
        let (session, _, cursor) = store.create(&actor, "first", binding(&root)).unwrap();
        let journal = cursor.journal();
        let start = TurnStart {
            turn_id: 1,
            prompt: "hello".into(),
            identity: identity(actor.clone()),
        };
        futures_lite::future::block_on(journal.begin(start.into())).unwrap();
        let turn = Turn {
            id: 1,
            prompt: "hello".into(),
            answer: "world".into(),
            model: "model".into(),
            profile: "test".into(),
            outcome: Outcome::Completed,
            meta: None,
            error: None,
            actor: Some(actor.clone()),
            tool_records: Vec::new(),
            invocations: Vec::new(),
            context_messages: Vec::new(),
            needs_reconciliation: false,
        };
        futures_lite::future::block_on(journal.finish(turn.into())).unwrap();
        assert_eq!(cursor.view().unwrap().history.turns.len(), 1);

        let fork = store
            .fork(&actor, &session.id, MAIN_BRANCH, "fork")
            .unwrap();
        assert_ne!(fork.session_id(), session.id);
        assert_eq!(fork.view().unwrap().history.turns.len(), 1);
        assert!(root.join(format!("{}.jsonl", fork.session_id())).is_file());
        let roots = store.agent_bindings(&actor).unwrap();
        assert_eq!(roots.len(), 2);
        assert_eq!(roots[0].agent_handle, "0");
        assert_eq!(roots[1].agent_handle, roots[1].session_id);
        for root in roots {
            assert_eq!(
                store
                    .agent_binding(&actor, &root.session_id, MAIN_BRANCH)
                    .unwrap(),
                root
            );
        }
        drop(store);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn tool_declarations_upgrade_without_rewriting_and_survive_exact_settlement() {
        futures_lite::future::block_on(async {
            let root = temp();
            let store = JsonlStore::open(&root).unwrap();
            let actor = owner();
            let (session, _, cursor) = store
                .create(&actor, "declarations", binding(&root))
                .unwrap();
            let journal = cursor.journal();
            let who = identity(actor.clone());
            journal
                .begin(
                    TurnStart {
                        turn_id: 1,
                        prompt: "exact declarations".into(),
                        identity: who.clone(),
                    }
                    .into(),
                )
                .await
                .unwrap();
            let path = root.join(format!("{}.jsonl", session.id));
            let legacy_prefix = fs::read(&path).unwrap();
            let evidence = aw_agent_core::ToolDeclarationEvidence::from_specs(&[]).unwrap();
            let start = InvocationStart::new(1, who.clone(), Some(evidence)).unwrap();
            assert!(journal.append(1, start.clone().into_entry()).await.is_err());
            assert!(journal
                .start_invocation(1, start.clone().with_retry_projection(Some([0; 32])))
                .await
                .is_err());
            assert_eq!(fs::read(&path).unwrap(), legacy_prefix);
            journal
                .start_invocation(1, start.clone())
                .await
                .unwrap()
                .require_commit()
                .unwrap();
            assert!(journal.start_invocation(1, start).await.is_err());
            let upgraded = fs::read_to_string(&path).unwrap();
            assert!(upgraded.as_bytes().starts_with(&legacy_prefix));
            assert_eq!(
                upgraded
                    .lines()
                    .filter(|line| line.contains("format_upgraded"))
                    .count(),
                1
            );
            assert_eq!(
                store.load(&session.id).unwrap().header.version,
                TOOL_DECLARATION_VERSION
            );
            // Pending records must validate before a final Turn exists.
            for (field, invalid) in [("version", 2), ("count", 33)] {
                let malformed = upgraded
                    .lines()
                    .map(|line| {
                        let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
                        if let Some(declarations) = value
                            .get_mut("entry")
                            .and_then(|entry| entry.get_mut("tool_declarations"))
                        {
                            declarations[field] = invalid.into();
                        }
                        serde_json::to_string(&value).unwrap()
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n";
                fs::write(&path, malformed).unwrap();
                assert!(store.load(&session.id).is_err());
                fs::write(&path, &upgraded).unwrap();
            }
            let record = aw_agent_core::InvocationRecord {
                ordinal: 1,
                identity: who.clone(),
                tool_declarations: Some(evidence),
                meta: Some(aw_agent_core::CompletionMeta {
                    finish_reason: "stop".into(),
                    ..Default::default()
                }),
                outcome: "response_received".into(),
                usage_verified: false,
            };
            let mut changed = record.clone();
            changed.tool_declarations = None;
            assert!(journal
                .append(1, JournalEntry::InvocationFinished { record: changed })
                .await
                .is_err());
            journal
                .append(
                    1,
                    JournalEntry::InvocationFinished {
                        record: record.clone(),
                    },
                )
                .await
                .unwrap();
            let settled = fs::read_to_string(&path).unwrap();
            let mut different = evidence;
            different.sha256[0] ^= 1;
            for invalid in [
                serde_json::Value::Null,
                serde_json::to_value(different).unwrap(),
            ] {
                let changed = settled
                    .lines()
                    .map(|line| {
                        let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
                        if let Some(declarations) =
                            value.pointer_mut("/entry/record/tool_declarations")
                        {
                            *declarations = invalid.clone();
                        }
                        serde_json::to_string(&value).unwrap()
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n";
                fs::write(&path, changed).unwrap();
                assert!(store.load(&session.id).is_err());
                fs::write(&path, &settled).unwrap();
            }
            let turn = Turn {
                id: 1,
                prompt: "exact declarations".into(),
                answer: String::new(),
                model: who.model.clone(),
                profile: who.account_id.clone(),
                outcome: Outcome::Completed,
                meta: record.meta.clone(),
                error: None,
                actor: Some(who.actor),
                tool_records: vec![],
                invocations: vec![record],
                context_messages: vec![],
                needs_reconciliation: false,
            };
            let mut changed = turn.clone();
            changed.invocations[0].tool_declarations = None;
            assert!(journal.finish(changed.into()).await.is_err());
            journal.finish(turn.into()).await.unwrap();
            assert_eq!(
                cursor.view().unwrap().history.turns[0].invocations[0].tool_declarations,
                Some(evidence)
            );
            let fork = store
                .fork(&actor, &session.id, MAIN_BRANCH, "fork")
                .unwrap();
            let fork_bytes =
                fs::read_to_string(root.join(format!("{}.jsonl", fork.session_id()))).unwrap();
            let header: serde_json::Value =
                serde_json::from_str(fork_bytes.lines().next().unwrap()).unwrap();
            assert_eq!(header["version"], 2);
            assert_eq!(
                fork.view().unwrap().history.turns[0].invocations[0].tool_declarations,
                Some(evidence)
            );
            // Removing the required append-only transition cannot relabel new evidence as v1.
            let exact = fs::read_to_string(&path).unwrap();
            let downgraded = exact
                .lines()
                .filter(|line| !line.contains("format_upgraded"))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            fs::write(&path, downgraded).unwrap();
            assert!(cursor.view().is_err());
            fs::write(&path, exact).unwrap();
            assert_eq!(
                cursor.view().unwrap().history.turns[0].invocations[0].tool_declarations,
                Some(evidence)
            );
            drop(journal);
            drop(cursor);
            drop(fork);
            drop(store);
            fs::remove_dir_all(root).unwrap();
        });
    }

    #[test]
    fn rejected_stream_cannot_be_resettled_or_authorize_another_attempt() {
        futures_lite::future::block_on(async {
            let root = temp();
            let store = JsonlStore::open(&root).unwrap();
            let (_, _, cursor) = store.create(&owner(), "stream", binding(&root)).unwrap();
            let journal = cursor.journal();
            let start = TurnStart {
                turn_id: 1,
                prompt: "test".into(),
                identity: identity(owner()),
            };
            journal.begin(start.into()).await.unwrap();
            let attempt = |n| InvocationStart::new(n, identity(owner()), None).unwrap();
            journal
                .start_invocation(1, attempt(1))
                .await
                .unwrap()
                .require_commit()
                .unwrap();
            let mut record = aw_agent_core::InvocationRecord {
                ordinal: 1,
                identity: identity(owner()),
                tool_declarations: None,
                meta: Some(Default::default()),
                outcome: "stream_rejected".into(),
                usage_verified: false,
            };
            journal
                .append(
                    1,
                    JournalEntry::InvocationFinished {
                        record: record.clone(),
                    },
                )
                .await
                .unwrap();
            record.outcome = "response_received".into();
            assert!(journal
                .append(1, JournalEntry::InvocationFinished { record })
                .await
                .is_err());
            assert!(journal.start_invocation(1, attempt(2)).await.is_err());
            drop(journal);
            drop(cursor);
            drop(store);
            fs::remove_dir_all(root).unwrap();
        });
    }

    #[test]
    fn title_change_is_append_only_owner_metadata() {
        let root = temp();
        let store = JsonlStore::open(&root).unwrap();
        let actor = owner();
        let (session, _, _) = store.create(&actor, "first", binding(&root)).unwrap();
        let updated = store.set_title(&actor, &session.id, "Agent title").unwrap();
        assert_eq!(updated.title, "Agent title");
        assert_eq!(
            store
                .open(&actor, &session.id, MAIN_BRANCH)
                .unwrap()
                .view()
                .unwrap()
                .session
                .title,
            "Agent title"
        );
        assert!(store
            .set_title(
                &PrincipalId::new("local:other").unwrap(),
                &session.id,
                "not allowed",
            )
            .is_err());
        drop(store);

        let reopened = JsonlStore::open(&root).unwrap();
        assert_eq!(
            reopened
                .open(&actor, &session.id, MAIN_BRANCH)
                .unwrap()
                .view()
                .unwrap()
                .session
                .title,
            "Agent title"
        );
        drop(reopened);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn interrupted_turn_requires_acknowledgement_not_replay() {
        let root = temp();
        let store = JsonlStore::open(&root).unwrap();
        let actor = owner();
        let (_, _, cursor) = store.create(&actor, "first", binding(&root)).unwrap();
        let (sibling, _, _) = store.create(&actor, "sibling", binding(&root)).unwrap();
        let journal = cursor.journal();
        let start = TurnStart {
            turn_id: 1,
            prompt: "hello".into(),
            identity: identity(actor.clone()),
        };
        futures_lite::future::block_on(journal.begin(start.clone().into())).unwrap();
        let tool = ToolRecord {
            authored: None,
            call: aw_agent_core::ToolCall {
                id: "call".into(),
                name: "write".into(),
                arguments: serde_json::json!({"path":"x","content":"y"}),
            },
            effect: ToolEffect::Write,
            execution_site: "local".into(),
            status: ToolStatus::Running,
            output: None,
        };
        // Real Agent source order: durable Assistant proposal before any
        // Process/Write intent, including an interrupted-owner fixture.
        let mut assistant = aw_agent_core::Message::text(2, aw_agent_core::Role::Assistant, "");
        assistant.tool_calls = vec![tool.call.clone()];
        futures_lite::future::block_on(
            journal.append(1, JournalEntry::Assistant { message: assistant }),
        )
        .unwrap();
        futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolStarted {
                record: tool,
                source: Some(aw_agent_core::ToolSourceEvidence::trusted_host()),
            },
        ))
        .unwrap();
        assert!(cursor.view().unwrap().history.needs_reconciliation);
        assert!(futures_lite::future::block_on(journal.begin(start.into())).is_err());
        let activate = |id: &str| store.activation_binding(&actor, id, MAIN_BRANCH);
        let observed = store
            .agent_binding(&actor, &sibling.id, MAIN_BRANCH)
            .unwrap();
        assert!(matches!(activate(&sibling.id), Err(Error::Denied(_))));
        activate(cursor.session_id()).unwrap();
        store
            .check_new_session(&actor, &root.join("other"))
            .unwrap();
        futures_lite::future::block_on(journal.acknowledge("inspected".into())).unwrap();
        assert_eq!(activate(&sibling.id).unwrap(), observed);
        assert!(!cursor.view().unwrap().history.needs_reconciliation);
        drop(store);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn denied_call_is_durable_without_started_effect_and_cannot_be_replayed() {
        let root = temp();
        let store = JsonlStore::open(&root).unwrap();
        let actor = owner();
        let (_, _, cursor) = store.create(&actor, "denial", binding(&root)).unwrap();
        let journal = cursor.journal();
        let proposal = aw_agent_core::ToolCall {
            id: "x_denied".into(),
            name: "write".into(),
            arguments: serde_json::json!({"path":"foo"}),
        };
        futures_lite::future::block_on(
            journal.begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "no effect".into(),
                    identity: identity(actor.clone()),
                }
                .into(),
            ),
        )
        .unwrap();
        let mut assistant = aw_agent_core::Message::text(7, aw_agent_core::Role::Assistant, "");
        assistant.tool_calls = vec![proposal.clone()];
        futures_lite::future::block_on(
            journal.append(1, JournalEntry::Assistant { message: assistant }),
        )
        .unwrap();
        let denied = ToolRecord {
            authored: None,
            call: proposal.clone(),
            effect: ToolEffect::Write,
            execution_site: "local".into(),
            status: ToolStatus::Denied,
            output: Some(aw_agent_core::ToolOutput::error("denied without execution")),
        };
        futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolDenied {
                record: denied.clone(),
            },
        ))
        .unwrap();
        // Any unfinished append-only Turn is conservatively pending. The
        // denial itself has no effect and needs no hazard after true finish.
        assert!(cursor.view().unwrap().history.needs_reconciliation);
        assert!(futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolDenied {
                record: denied.clone()
            }
        ))
        .is_err());
        let mut invalid = denied.clone();
        invalid.status = ToolStatus::Running;
        invalid.output = None;
        assert!(futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolStarted {
                record: invalid,
                source: None,
            },
        ))
        .is_err());
        futures_lite::future::block_on(
            journal.finish(
                Turn {
                    id: 1,
                    prompt: "no effect".into(),
                    answer: "error noted".into(),
                    model: "model".into(),
                    profile: "test".into(),
                    outcome: Outcome::Completed,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: vec![denied],
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                }
                .into(),
            ),
        )
        .unwrap();
        assert!(!cursor.view().unwrap().history.needs_reconciliation);
        let session_id = cursor.session_id().to_owned();
        drop(journal);
        drop(cursor);
        drop(store);
        let reopened = JsonlStore::open(&root).unwrap();
        assert!(
            !reopened
                .open(&actor, &session_id, MAIN_BRANCH)
                .unwrap()
                .view()
                .unwrap()
                .history
                .needs_reconciliation
        );
        drop(reopened);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn tool_revision_needs_original_assistant_and_exact_execution_intent() {
        let root = temp();
        let store = JsonlStore::open(&root).unwrap();
        let actor = owner();
        let (_, _, cursor) = store.create(&actor, "revision", binding(&root)).unwrap();
        let journal = cursor.journal();
        futures_lite::future::block_on(
            journal.begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "safe revision".into(),
                    identity: identity(actor.clone()),
                }
                .into(),
            ),
        )
        .unwrap();
        let original = aw_agent_core::ToolCall {
            id: "rev_x".into(),
            name: "read".into(),
            arguments: serde_json::json!({"unsafe":true}),
        };
        let revised = aw_agent_core::ToolCall {
            arguments: serde_json::json!({}),
            ..original.clone()
        };
        let revision = JournalEntry::ToolRevised {
            original: original.clone(),
            revised: revised.clone(),
            source_id: "trusted-host".into(),
            source_kind: "host".into(),
            source_epoch: 1,
            effect: ToolEffect::Read,
        };
        assert!(futures_lite::future::block_on(journal.append(1, revision.clone())).is_err());
        let mut assistant = aw_agent_core::Message::text(8, aw_agent_core::Role::Assistant, "");
        assistant.tool_calls = vec![original.clone()];
        futures_lite::future::block_on(
            journal.append(1, JournalEntry::Assistant { message: assistant }),
        )
        .unwrap();
        futures_lite::future::block_on(journal.append(1, revision.clone())).unwrap();
        assert!(futures_lite::future::block_on(journal.append(1, revision)).is_err());
        let mut intent = ToolRecord {
            authored: None,
            call: original,
            effect: ToolEffect::Read,
            execution_site: "local".into(),
            status: ToolStatus::Running,
            output: None,
        };
        assert!(futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolStarted {
                record: intent.clone(),
                source: None,
            }
        ))
        .is_err());
        intent.call = revised;
        // An external source/epoch cannot become the approved original Host
        // execution merely by selecting the right tool name/arguments.
        for source in [
            aw_agent_core::ToolSourceEvidence {
                claim_route: Some(aw_agent_core::tool::ToolClaimRoute::NativeSourceV1),
                ..aw_agent_core::ToolSourceEvidence::trusted_host()
            },
            aw_agent_core::ToolSourceEvidence {
                kind: "unknown".into(),
                id: "trusted-host".into(),
                epoch: 1,
                claim_route: None,
            },
            aw_agent_core::ToolSourceEvidence {
                kind: "extension".into(),
                id: "foreign".into(),
                epoch: 9,
                claim_route: None,
            },
            aw_agent_core::ToolSourceEvidence {
                kind: "host".into(),
                id: "trusted-host".into(),
                epoch: 2,
                claim_route: None,
            },
        ] {
            assert!(futures_lite::future::block_on(journal.append(
                1,
                JournalEntry::ToolStarted {
                    record: intent.clone(),
                    source: Some(source)
                },
            ))
            .is_err());
        }
        futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolStarted {
                record: intent.clone(),
                source: Some(aw_agent_core::ToolSourceEvidence::trusted_host()),
            },
        ))
        .unwrap();
        let child = ToolRecord {
            authored: None,
            call: aw_agent_core::ToolCall {
                id: "authored_child".into(),
                ..intent.call.clone()
            },
            ..intent.clone()
        };
        let source = aw_agent_core::ToolSourceEvidence::trusted_host();
        assert!(futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolStarted {
                record: child,
                source: Some(source)
            }
        ))
        .is_err());

        let mut bad_receipt = intent.clone();
        bad_receipt.status = ToolStatus::Succeeded;
        bad_receipt.call.arguments = serde_json::json!({"other":true});
        bad_receipt.output = Some(aw_agent_core::ToolOutput::text("wrong"));
        assert!(futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolFinished {
                record: bad_receipt
            }
        ))
        .is_err());
        intent.status = ToolStatus::Succeeded;
        intent.output = Some(aw_agent_core::ToolOutput::text("factual"));
        futures_lite::future::block_on(journal.append(
            1,
            JournalEntry::ToolFinished {
                record: intent.clone(),
            },
        ))
        .unwrap();
        assert!(futures_lite::future::block_on(
            journal.append(1, JournalEntry::ToolFinished { record: intent })
        )
        .is_err());
        drop(store);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn authored_origin_survives_finish_recovery_and_versioned_fork() {
        use aw_agent_core::{
            journal::AuthoredToolIntent, ToolCall, ToolOutput, ToolSourceEvidence,
        };
        use futures_lite::future::block_on;
        for recover in [false, true] {
            let root = temp();
            let store = JsonlStore::open(&root).unwrap();
            let actor = owner();
            let (session, _, cursor) = store.create(&actor, "authored", binding(&root)).unwrap();
            let journal = cursor.journal();
            let who = identity(actor.clone());
            block_on(
                journal.begin(
                    TurnStart {
                        turn_id: 1,
                        prompt: "parent".into(),
                        identity: who.clone(),
                    }
                    .into(),
                ),
            )
            .unwrap();
            let mut parent = ToolRecord {
                authored: None,
                call: ToolCall {
                    id: "parent".into(),
                    name: "read".into(),
                    arguments: serde_json::json!({}),
                },
                effect: ToolEffect::Read,
                execution_site: "local".into(),
                status: ToolStatus::Running,
                output: None,
            };
            let mut assistant = aw_agent_core::Message::text(2, aw_agent_core::Role::Assistant, "");
            assistant.tool_calls.push(parent.call.clone());
            block_on(journal.append(1, JournalEntry::Assistant { message: assistant })).unwrap();
            let source = ToolSourceEvidence::trusted_host();
            block_on(journal.append(
                1,
                JournalEntry::ToolStarted {
                    record: parent.clone(),
                    source: Some(source.clone()),
                },
            ))
            .unwrap();
            let child = ToolRecord {
                call: ToolCall {
                    id: "child".into(),
                    ..parent.call.clone()
                },
                ..parent.clone()
            };
            let mut child = block_on(journal.append_authored_tool_start(
                1,
                AuthoredToolIntent {
                    parent_call_id: &parent.call.id,
                    record: &child,
                    source: &source,
                },
            ))
            .unwrap();
            let path = root.join(format!("{}.jsonl", session.id));
            let bytes = fs::read_to_string(&path).unwrap();
            assert!(bytes.contains("authored_call_v1"));
            let without_upgrade = bytes
                .lines()
                .filter(|line| !line.contains("format_upgraded"))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            fs::write(&path, without_upgrade).unwrap();
            assert!(cursor.view().is_err());
            fs::write(&path, bytes).unwrap();
            parent.status = ToolStatus::Succeeded;
            parent.output = Some(ToolOutput::text("parent result"));
            assert!(block_on(journal.append(
                1,
                JournalEntry::ToolFinished {
                    record: parent.clone()
                }
            ))
            .is_err());
            child.status = ToolStatus::Succeeded;
            child.output = Some(ToolOutput::text("child result"));
            let stripped = ToolRecord {
                authored: None,
                ..child.clone()
            };
            assert!(
                block_on(journal.append(1, JournalEntry::ToolFinished { record: stripped }))
                    .is_err()
            );
            block_on(journal.append(
                1,
                JournalEntry::ToolFinished {
                    record: child.clone(),
                },
            ))
            .unwrap();
            let sibling = ToolRecord {
                call: ToolCall {
                    id: "sibling".into(),
                    ..parent.call.clone()
                },
                authored: None,
                status: ToolStatus::Running,
                output: None,
                ..parent.clone()
            };
            let mut sibling = block_on(journal.append_authored_tool_start(
                1,
                AuthoredToolIntent {
                    parent_call_id: &parent.call.id,
                    record: &sibling,
                    source: &source,
                },
            ))
            .unwrap();
            assert!(block_on(journal.append(
                1,
                JournalEntry::ToolFinished {
                    record: parent.clone()
                },
            ))
            .is_err());
            if !recover {
                sibling.status = ToolStatus::Succeeded;
                sibling.output = Some(ToolOutput::text("second result"));
                block_on(journal.append(
                    1,
                    JournalEntry::ToolFinished {
                        record: sibling.clone(),
                    },
                ))
                .unwrap();
                block_on(journal.append(
                    1,
                    JournalEntry::ToolFinished {
                        record: parent.clone(),
                    },
                ))
                .unwrap();
                let turn = Turn {
                    id: 1,
                    prompt: "parent".into(),
                    answer: "done".into(),
                    model: who.model.clone(),
                    profile: who.account_id.clone(),
                    outcome: Outcome::Completed,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: vec![parent, child.clone(), sibling.clone()],
                    invocations: vec![],
                    context_messages: vec![],
                    needs_reconciliation: false,
                };
                let mut stripped = turn.clone();
                stripped.tool_records[1].authored = None;
                assert!(block_on(journal.finish(stripped.into())).is_err());
                block_on(journal.finish(turn.into())).unwrap();
            }
            drop(journal);
            drop(cursor);
            drop(store);
            let store = JsonlStore::open(&root).unwrap();
            let cursor = store.open(&actor, &session.id, MAIN_BRANCH).unwrap();
            if recover {
                assert!(cursor.view().unwrap().history.needs_reconciliation);
                block_on(
                    cursor
                        .journal()
                        .acknowledge("inspected original Turn".into()),
                )
                .unwrap();
            }
            let view = cursor.view().unwrap();
            if recover {
                sibling.status = ToolStatus::Interrupted;
            }
            assert_eq!(view.history.turns[0].tool_records.len(), 3);
            assert_eq!(view.history.turns[0].tool_records[1], child);
            assert_eq!(view.history.turns[0].tool_records[2], sibling);
            assert_eq!(
                view.history.turns[0].outcome,
                if recover {
                    Outcome::Failed
                } else {
                    Outcome::Completed
                }
            );
            let fork = store
                .fork(&actor, &session.id, MAIN_BRANCH, "copy")
                .unwrap();
            let header: serde_json::Value = serde_json::from_str(
                fs::read_to_string(root.join(format!("{}.jsonl", fork.session_id())))
                    .unwrap()
                    .lines()
                    .next()
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(header["version"], 3);
            assert_eq!(
                fork.view().unwrap().history.turns[0].tool_records,
                view.history.turns[0].tool_records
            );
            drop(fork);
            drop(cursor);
            drop(store);
            fs::remove_dir_all(root).unwrap();
        }
    }
}
