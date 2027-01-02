//! Plain single-owner text Sessions on provisioned application projections.
//! Session rows serialize each branch. Never retain a connection over model or Tool I/O.
use super::{bounded, database, Postgres, Transaction};
use aw_agent_core::{
    AdmittedInputSource, ContextCheck, Conversation, Error, HistoryState, InvocationScope,
    InvocationStart, JournalAppend, JournalEntry, JournalFuture, Result, ToolRecord, TurnAdmission,
    TurnJournal, TurnRecord, TurnSettlement, TurnStart,
};
use aw_store_api::{
    admission::Writer, transition, workflow::Fork, BranchInfo, OpenedBranch, PageSize,
    SessionAccess, SessionBinding, SessionInfo, SessionPage, SessionPosition, SessionView,
    StoreKind,
};
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio_postgres::Row;

const MAIN: &str = "main";
const MAX_FACT: usize = 2 * 1024 * 1024;
const MAX_LOAD: usize = 32 * 1024 * 1024;
const MAX_TURNS: i64 = 4096;

fn id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Storage("cannot mint Session identity"))?;
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}

fn now() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_micros()).ok())
        .ok_or(Error::Storage("invalid Session clock"))
}

fn encode(val: &impl serde::Serialize) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(val).map_err(|_| Error::Storage("invalid Session fact"))?;
    if bytes.len() > MAX_FACT {
        return Err(Error::Limit("Session fact too large"));
    }
    Ok(bytes)
}

fn decode<T: serde::de::DeserializeOwned>(row: &Row, column: &str) -> Result<T> {
    let bytes: &[u8] = row.try_get(column).map_err(database)?;
    if bytes.len() > MAX_FACT {
        return Err(Error::Limit("Session fact too large"));
    }
    serde_json::from_slice(bytes).map_err(|_| Error::Storage("invalid Session fact"))
}

fn one(count: u64) -> Result<()> {
    if count == 1 {
        Ok(())
    } else {
        Err(Error::Conflict("Session writer changed"))
    }
}

#[derive(Clone)]
pub struct Sessions {
    store: Postgres,
    writer: Writer,
}

/// Evidence on a blocked head, not an attached Turn or permission to resume.
/// Absence of a detached settlement is not proof of non-dispatch.
pub struct RetainedTurn {
    pub opening: TurnStart,
    pub receipts: aw_agent_core::journal::OriginalRunReceipts,
    pub detached: Option<TurnRecord>,
}

enum Facts {
    History,
    Entries(i64),
    Retained(i64),
}

impl Postgres {
    /// Explicit enrollment. The writer is checked in every transaction.
    pub fn sessions(&self, writer: &Writer) -> Result<Sessions> {
        if &self.0.namespace != writer.namespace() {
            return Err(Error::Denied("writer belongs to another Store"));
        }
        Ok(Sessions {
            store: self.clone(),
            writer: writer.clone(),
        })
    }
}

impl super::Invocations<'_, '_> {
    /// Lock the current writer for the outer transaction. Workflow access
    /// and delivery remain separate owner checks.
    pub async fn check_writer(&mut self, writer: &Writer) -> Result<()> {
        bounded(self.store.sessions(writer)?.check(self.tx)).await
    }

    /// Create a Session and link its provisional coordinates to application
    /// records inside this transaction. No journal escapes before commit.
    pub async fn create(
        &mut self,
        writer: &Writer,
        title: &str,
        binding: SessionBinding,
    ) -> Result<InvocationScope> {
        let sessions = self.store.sessions(writer)?;
        let view = bounded(sessions.create_in(self.tx, title, binding)).await?;
        Ok(InvocationScope {
            session_id: view.session.id,
            branch_id: view.branch.id,
        })
    }

    /// Provisional workflow link only. Roll back on error or abandonment;
    /// open the destination separately after the outer commit is confirmed.
    pub async fn fork(&mut self, writer: &Writer, request: &Fork) -> Result<InvocationScope> {
        let sessions = self.store.sessions(writer)?;
        let view = bounded(sessions.fork_in(self.tx, request)).await?;
        Ok(InvocationScope {
            session_id: view.session.id,
            branch_id: view.branch.id,
        })
    }
}

impl Sessions {
    fn schema(&self) -> &str {
        &self.store.0.schema
    }
    fn store_id(&self) -> &str {
        self.writer.namespace().store()
    }
    fn tenant(&self) -> &str {
        self.writer.namespace().tenant()
    }
    fn actor(&self) -> &str {
        self.writer.principal().as_str()
    }

    async fn client(&self) -> Result<deadpool_postgres::Client> {
        self.store
            .0
            .pool
            .get()
            .await
            .map_err(|_| Error::Unavailable("PostgreSQL pool unavailable"))
    }

    async fn check(&self, tx: &Transaction<'_>) -> Result<()> {
        let schema = self.schema();
        let live = tx
            .query_opt(
                &format!(
                    "SELECT 1 FROM {schema}.aw_writers
            WHERE store_id=$1 AND tenant=$2 AND principal=$3 AND generation=$4 AND enabled
            AND NOT pg_catalog.pg_is_in_recovery() FOR SHARE"
                ),
                &[
                    &self.store_id(),
                    &self.tenant(),
                    &self.actor(),
                    &self.writer.generation(),
                ],
            )
            .await
            .map_err(database)?;
        if live.is_none() {
            return Err(Error::Denied("Session writer is not current"));
        }
        Ok(())
    }

    pub async fn create(&self, title: &str, binding: SessionBinding) -> Result<OpenedBranch> {
        bounded(async {
            let mut client = self.client().await?;
            let tx = client.transaction().await.map_err(database)?;
            let view = self.create_in(&tx, title, binding).await?;
            let opened = self.opened(view)?;
            tx.commit().await.map_err(database)?;
            Ok(opened)
        })
        .await
    }

    pub async fn fork(&self, request: &Fork) -> Result<OpenedBranch> {
        bounded(async {
            let mut client = self.client().await?;
            let tx = client.transaction().await.map_err(database)?;
            let view = self.fork_in(&tx, request).await?;
            let opened = self.opened(view)?;
            tx.commit().await.map_err(database)?;
            Ok(opened)
        })
        .await
    }

    async fn create_in(
        &self,
        tx: &Transaction<'_>,
        title: &str,
        binding: SessionBinding,
    ) -> Result<SessionView> {
        transition::validate_title(title)?;
        transition::validate_binding(&binding)?;
        self.check(tx).await?;
        self.insert(tx, id()?, title, binding, HistoryState::default(), None)
            .await
    }

    async fn fork_in(&self, tx: &Transaction<'_>, request: &Fork) -> Result<SessionView> {
        let source = request.source();
        let view = self.load(tx, &source.session_id, &source.branch_id).await?;
        // Writer and source remain share-locked through the owner's commit.
        // On main both the exact head and revision derive from next_turn.
        request.check(&view.branch, &view.history)?;
        let dest = request.destination(StoreKind::Postgres)?;
        self.insert(
            tx,
            dest.session_id,
            request.title(),
            view.session.binding,
            view.history,
            Some(&source.session_id),
        )
        .await
    }

    async fn insert(
        &self,
        tx: &Transaction<'_>,
        session_id: String,
        title: &str,
        binding: SessionBinding,
        history: HistoryState,
        source: Option<&str>,
    ) -> Result<SessionView> {
        let schema = self.schema();
        let at = now()?;
        let session = SessionInfo {
            id: session_id,
            owner: self.writer.principal().clone(),
            title: title.into(),
            imported: false,
            workspace_id: String::new(),
            binding,
            root_node: "root".into(),
            next_turn: history.next_turn_id,
            created_at: at,
            updated_at: at,
        };
        // One write even for a borrowed transaction. Copy immutable history
        // byte-for-byte, never the original Run, dispatch or inspection ledger.
        let row = tx
            .query_opt(
                &format!(
                    "WITH dest AS (
                    INSERT INTO {schema}.aw_sessions
                        (store_id,tenant,principal,session_id,created_at,updated_at,info,next_turn)
                    VALUES($1,$2,$3,$4,$5,$5,$6,$7)
                    ON CONFLICT (store_id,tenant,session_id) DO NOTHING
                    RETURNING store_id,tenant,session_id
                ), copied AS (
                    INSERT INTO {schema}.aw_facts(store_id,tenant,session_id,turn_id,step,kind,fact)
                    SELECT d.store_id,d.tenant,d.session_id,f.turn_id,f.step,f.kind,f.fact
                    FROM dest d JOIN {schema}.aw_facts f USING(store_id,tenant)
                    WHERE f.session_id=$8 AND f.kind='finish'
                    RETURNING 1
                ) SELECT (SELECT count(*) FROM copied) FROM dest"
                ),
                &[
                    &self.store_id(),
                    &self.tenant(),
                    &self.actor(),
                    &session.id,
                    &at,
                    &encode(&session)?,
                    &(session.next_turn as i64),
                    &source,
                ],
            )
            .await
            .map_err(database)?
            .ok_or(Error::Conflict("Session identity already exists"))?;
        if row.try_get::<_, i64>(0).map_err(database)? != history.turns.len() as i64 {
            return Err(Error::Conflict("incomplete PostgreSQL fork"));
        }
        Ok(Self::view(session, history, false))
    }

    fn info(&self, row: &Row) -> Result<SessionInfo> {
        let mut session: SessionInfo = decode(row, "info")?;
        let next: i64 = row.try_get("next_turn").map_err(database)?;
        if session.id != row.try_get::<_, &str>("session_id").map_err(database)?
            || session.created_at != row.try_get::<_, i64>("created_at").map_err(database)?
            || &session.owner != self.writer.principal()
            || !(1..=MAX_TURNS + 1).contains(&next)
        {
            return Err(Error::Storage("invalid Session projection"));
        }
        transition::validate_binding(&session.binding)?;
        transition::validate_title(&session.title)?;
        session.next_turn = next as u64;
        session.updated_at = row.try_get("updated_at").map_err(database)?;
        Ok(session)
    }

    pub async fn list(&self, after: Option<&SessionPosition>, limit: usize) -> Result<SessionPage> {
        let size = PageSize::new(limit)?;
        bounded(async {
            let mut client = self.client().await?;
            let tx = client.transaction().await.map_err(database)?;
            self.check(&tx).await?;
            let schema = self.schema();
            let rows = tx
                .query(
                    &format!(
                        "SELECT session_id,created_at,updated_at,next_turn,info
                FROM {schema}.aw_sessions WHERE store_id=$1 AND tenant=$2 AND principal=$3
                AND ($4::bigint IS NULL OR (created_at,session_id COLLATE pg_catalog.\"C\")>($4,$5))
                ORDER BY created_at,session_id COLLATE pg_catalog.\"C\" LIMIT $6"
                    ),
                    &[
                        &self.store_id(),
                        &self.tenant(),
                        &self.actor(),
                        &after.map(|a| a.created_at),
                        &after.map(|a| a.id.as_str()),
                        &(size.get() as i64 + 1),
                    ],
                )
                .await
                .map_err(database)?;
            let page = SessionPage::from_ordered(
                rows.iter().map(|r| self.info(r)).collect::<Result<_>>()?,
                size,
            )?;
            tx.commit().await.map_err(database)?;
            Ok(page)
        })
        .await
    }

    pub async fn open(&self, session: &str, branch: &str) -> Result<OpenedBranch> {
        bounded(async {
            let mut client = self.client().await?;
            let tx = client.transaction().await.map_err(database)?;
            let view = self.load(&tx, session, branch).await?;
            let opened = self.opened(view)?;
            tx.commit().await.map_err(database)?;
            Ok(opened)
        })
        .await
    }

    async fn locked_head(
        &self,
        tx: &Transaction<'_>,
        session: &str,
        branch: &str,
    ) -> Result<(SessionInfo, bool, bool)> {
        if branch != MAIN || session.len() != 32 || !session.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::Denied("invalid Session or branch"));
        }
        self.check(tx).await?;
        let schema = self.schema();
        let row = tx
            .query_opt(
                &format!(
                    "SELECT session_id,created_at,updated_at,next_turn,info,
                active IS NOT NULL AS busy,active_generation,review
                FROM {schema}.aw_sessions
                WHERE store_id=$1 AND tenant=$2 AND principal=$3 AND session_id=$4 FOR SHARE"
                ),
                &[&self.store_id(), &self.tenant(), &self.actor(), &session],
            )
            .await
            .map_err(database)?
            .ok_or(Error::Denied("Session unavailable to this writer"))?;
        let info = self.info(&row)?;
        let busy: bool = row.try_get("busy").map_err(database)?;
        let review: bool = row.try_get("review").map_err(database)?;
        let epoch: Option<i64> = row.try_get("active_generation").map_err(database)?;
        if busy != epoch.is_some() || epoch.is_some_and(|v| v <= 0) {
            return Err(Error::Storage("invalid PostgreSQL active writer"));
        }
        Ok((info, busy, review))
    }

    /// Inspect only the exact unadvanced head, including a result deposited
    /// by a retired writer. Never adopt a claim, attach or acknowledge it.
    pub async fn inspect_active(
        &self,
        session: &str,
        branch: &str,
        turn: u64,
    ) -> Result<RetainedTurn> {
        bounded(async {
            let mut client = self.client().await?;
            let tx = client.transaction().await.map_err(database)?;
            let (info, busy, _) = self.locked_head(&tx, session, branch).await?;
            if !busy || info.next_turn != turn {
                return Err(Error::Conflict("not the original blocked Turn"));
            }
            let mut rows = self
                .read_facts(&tx, session, Facts::Retained(turn as i64))
                .await?
                .into_iter();
            let first = rows
                .next()
                .ok_or(Error::Storage("missing PostgreSQL opening"))?;
            let opening: TurnStart = decode(&first, "fact")?;
            if first.try_get::<_, &str>("kind").map_err(database)? != "begin"
                || first.try_get::<_, i32>("step").map_err(database)? != 0
                || opening.turn_id != turn
                || opening.identity.actor != info.owner
            {
                return Err(Error::Storage("invalid PostgreSQL opening"));
            }
            let mut entries = Vec::with_capacity(rows.len());
            let mut detached = None;
            for row in rows {
                if detached.is_some()
                    || row.try_get::<_, i32>("step").map_err(database)? != entries.len() as i32 + 1
                {
                    return Err(Error::Storage("incomplete PostgreSQL journal"));
                }
                match row.try_get::<_, &str>("kind").map_err(database)? {
                    "entry" => {
                        let entry = decode(&row, "fact")?;
                        transition::validate_entry(&info.owner, &entries, &entry)?;
                        entries.push(entry);
                    }
                    "detached" => detached = Some(decode(&row, "fact")?),
                    _ => return Err(Error::Storage("invalid blocked Turn fact")),
                }
            }
            let receipts = match &detached {
                Some(result) => transition::settlement_receipts(&opening, entries, result)?,
                None => aw_agent_core::journal::project_run_receipts(entries.into_iter().map(Ok))?,
            };
            tx.commit().await.map_err(database)?;
            Ok(RetainedTurn {
                opening,
                receipts,
                detached,
            })
        })
        .await
    }

    async fn load(&self, tx: &Transaction<'_>, session: &str, branch: &str) -> Result<SessionView> {
        let (info, busy, review) = self.locked_head(tx, session, branch).await?;
        let mut history = HistoryState {
            needs_reconciliation: busy || review,
            ..Default::default()
        };
        let rows = self.read_facts(tx, session, Facts::History).await?;
        for row in rows {
            let turn: TurnRecord = decode(&row, "fact")?;
            if row.try_get::<_, i64>("turn_id").map_err(database)? != turn.id as i64
                || turn.id != history.next_turn_id
                || turn.actor.as_ref() != Some(self.writer.principal())
            {
                return Err(Error::Storage("invalid PostgreSQL Turn sequence"));
            }
            history.turns.push(turn);
            history.next_turn_id += 1;
        }
        if history.next_turn_id != info.next_turn {
            return Err(Error::Storage("incomplete PostgreSQL history"));
        }
        Conversation::validate_history(&info.binding.system_prompt, &history)?;
        Ok(Self::view(info, history, busy))
    }

    fn view(session: SessionInfo, history: HistoryState, busy: bool) -> SessionView {
        let revision = session.next_turn - 1;
        let branch = BranchInfo {
            id: MAIN.into(),
            name: MAIN.into(),
            session_id: session.id.clone(),
            revision,
            active_run: busy.then(|| format!("turn:{}", session.next_turn)),
            head: if revision == 0 {
                "root".into()
            } else {
                format!("turn:{revision}")
            },
        };
        SessionView {
            session,
            branch,
            history,
        }
    }

    fn opened(&self, view: SessionView) -> Result<OpenedBranch> {
        let cursor = Cursor {
            sessions: self.clone(),
            session: view.session.id.clone(),
            nonce: id()?,
            expected: std::sync::atomic::AtomicU64::new(view.session.next_turn),
        };
        OpenedBranch::new(view, Arc::new(cursor))
    }

    /// The Session row is locked for this read. Never fetch an unbounded bytea
    /// vector into the client, even for a corrupt or over-cap projection.
    async fn read_facts(
        &self,
        tx: &Transaction<'_>,
        session: &str,
        projection: Facts,
    ) -> Result<Vec<Row>> {
        let schema = self.schema();
        let (predicate, turn, limit, budget) = match projection {
            Facts::History => ("kind='finish'", None, MAX_TURNS, MAX_LOAD),
            Facts::Entries(turn) => ("kind='entry'", Some(turn), 512, MAX_LOAD),
            // Exclude a prior inspection note at step -1. The opening and
            // detached settlement each have their own single-fact bound.
            Facts::Retained(turn) => ("step>=0", Some(turn), 514, MAX_LOAD + 2 * MAX_FACT),
        };
        let filter = format!(
            "FROM {schema}.aw_facts WHERE store_id=$1 AND tenant=$2 AND session_id=$3
            AND {predicate} AND ($4::bigint IS NULL OR turn_id=$4)"
        );
        let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] =
            &[&self.store_id(), &self.tenant(), &session, &turn];
        let totals = tx
            .query_one(
                &format!("SELECT count(*),coalesce(sum(pg_catalog.octet_length(fact)),0) {filter}"),
                args,
            )
            .await
            .map_err(database)?;
        if totals.try_get::<_, i64>(0).map_err(database)? > limit
            || totals.try_get::<_, i64>(1).map_err(database)? > budget as i64
        {
            return Err(Error::Limit("Session history needs a bounded projection"));
        }
        tx.query(
            &format!("SELECT fact,turn_id,step,kind {filter} ORDER BY turn_id,step"),
            args,
        )
        .await
        .map_err(database)
    }
}

impl SessionAccess for Sessions {
    async fn create(&self, title: &str, binding: SessionBinding) -> Result<OpenedBranch> {
        self.create(title, binding).await
    }
    async fn open(&self, session: &str, branch: &str) -> Result<OpenedBranch> {
        self.open(session, branch).await
    }
    async fn list(&self, after: Option<&SessionPosition>, limit: usize) -> Result<SessionPage> {
        self.list(after, limit).await
    }
    async fn fork(&self, request: &Fork) -> Result<OpenedBranch> {
        self.fork(request).await
    }
}

struct Cursor {
    sessions: Sessions,
    session: String,
    // The per-open identity fences other handles; disclosure is not authority.
    nonce: String,
    expected: std::sync::atomic::AtomicU64,
}

enum Mutation {
    Begin(TurnStart),
    Record(JournalEntry),
    Finish(TurnRecord),
    Inspect(String),
}

impl Cursor {
    async fn mutate(&self, turn_id: u64, change: Mutation) -> Result<()> {
        let s = &self.sessions;
        let schema = s.schema();
        let mut client = s.client().await?;
        let tx = client.transaction().await.map_err(database)?;
        // A retired writer can only deposit factual settlement against the
        // original private claim. It cannot attach a new head or send again.
        let terminal = matches!(
            change,
            Mutation::Record(
                JournalEntry::InvocationFinished { .. } | JournalEntry::ToolFinished { .. }
            ) | Mutation::Finish(_)
        );
        let current = match s.check(&tx).await {
            Ok(()) => true,
            Err(Error::Denied(_)) if terminal => false,
            Err(e) => return Err(e),
        };
        let row = tx
            .query_one(
                &format!(
                    "SELECT next_turn,active,active_generation,review FROM {schema}.aw_sessions
            WHERE store_id=$1 AND tenant=$2 AND principal=$3 AND session_id=$4 FOR UPDATE"
                ),
                &[&s.store_id(), &s.tenant(), &s.actor(), &self.session],
            )
            .await
            .map_err(database)?;
        let turn: i64 = row.try_get("next_turn").map_err(database)?;
        let active: Option<&str> = row.try_get("active").map_err(database)?;
        let epoch: Option<i64> = row.try_get("active_generation").map_err(database)?;
        let review: bool = row.try_get("review").map_err(database)?;
        if turn <= 0
            || turn as u64 != self.expected.load(std::sync::atomic::Ordering::Acquire)
            || (turn as u64 != turn_id && !matches!(change, Mutation::Inspect(_)))
        {
            return Err(Error::Conflict(
                "Session advanced; reload before submitting",
            ));
        }
        let mut attach = None;
        let (kind, step, bytes) = match change {
            Mutation::Begin(start) => {
                if start.identity.actor != *s.writer.principal()
                    || active.is_some()
                    || review
                    || turn > MAX_TURNS
                {
                    return Err(Error::Conflict("Session unavailable for Turn admission"));
                }
                one(tx
                    .execute(
                        &format!(
                            "UPDATE {schema}.aw_sessions SET active=$4,active_generation=$5
                    WHERE store_id=$1 AND tenant=$2 AND session_id=$3 AND active IS NULL"
                        ),
                        &[
                            &s.store_id(),
                            &s.tenant(),
                            &self.session,
                            &self.nonce,
                            &s.writer.generation(),
                        ],
                    )
                    .await
                    .map_err(database)?)?;
                ("begin", 0i32, encode(&start)?)
            }
            Mutation::Inspect(note) => {
                if active.is_some() || !review || note.trim().is_empty() || note.len() > 4096 {
                    return Err(Error::Conflict(
                        "inspection requires a settled Session and a bounded note",
                    ));
                }
                one(tx.execute(&format!("UPDATE {schema}.aw_sessions SET review=false
                    WHERE store_id=$1 AND tenant=$2 AND session_id=$3 AND review AND active IS NULL"),
                    &[&s.store_id(),&s.tenant(),&self.session]).await.map_err(database)?)?;
                ("inspection", -1, encode(&note)?)
            }
            mutation => {
                if active != Some(&self.nonce) || epoch != Some(s.writer.generation()) {
                    return Err(Error::Conflict("not the original PostgreSQL Turn owner"));
                }
                let rows = s
                    .read_facts(&tx, &self.session, Facts::Entries(turn))
                    .await?;
                let mut prior = Vec::with_capacity(rows.len());
                for row in &rows {
                    if row.try_get::<_, i32>("step").map_err(database)? != prior.len() as i32 + 1 {
                        return Err(Error::Storage("incomplete PostgreSQL journal"));
                    }
                    prior.push(decode::<JournalEntry>(row, "fact")?);
                }
                let step = prior.len() as i32 + 1;
                match mutation {
                    Mutation::Record(entry) => {
                        transition::validate_entry(s.writer.principal(), &prior, &entry)?;
                        ("entry", step, encode(&entry)?)
                    }
                    Mutation::Finish(result) => {
                        let original=tx.query_one(&format!("SELECT fact FROM {schema}.aw_facts
                            WHERE store_id=$1 AND tenant=$2 AND session_id=$3 AND turn_id=$4 AND kind='begin'"),
                            &[&s.store_id(),&s.tenant(),&self.session,&turn]).await.map_err(database)?;
                        attach = Some(transition::validate_settlement(
                            &decode(&original, "fact")?,
                            prior,
                            &result,
                        )?);
                        (
                            if current { "finish" } else { "detached" },
                            step,
                            encode(&result)?,
                        )
                    }
                    _ => unreachable!(),
                }
            }
        };
        one(tx.execute(&format!("INSERT INTO {schema}.aw_facts(store_id,tenant,session_id,turn_id,step,kind,fact)
            VALUES($1,$2,$3,$4,$5,$6,$7)"),&[&s.store_id(),&s.tenant(),&self.session,&turn,&step,&kind,&bytes]).await.map_err(database)?)?;
        if let Some(review) = attach.filter(|_| current) {
            one(tx
                .execute(
                    &format!(
                        "UPDATE {schema}.aw_sessions SET next_turn=next_turn+1,
                updated_at=$4,active=NULL,active_generation=NULL,review=$5
                WHERE store_id=$1 AND tenant=$2 AND session_id=$3 AND active=$6 AND next_turn=$7"
                    ),
                    &[
                        &s.store_id(),
                        &s.tenant(),
                        &self.session,
                        &now()?,
                        &review,
                        &self.nonce,
                        &turn,
                    ],
                )
                .await
                .map_err(database)?)?;
        }
        tx.commit().await.map_err(database)?;
        if current && attach.is_some() {
            self.expected
                .store(turn as u64 + 1, std::sync::atomic::Ordering::Release);
        }
        if !current && attach.is_some() {
            return Err(Error::Conflict(
                "Turn retained without attachment; inspect original writer",
            ));
        }
        Ok(())
    }
}

impl TurnJournal for Cursor {
    fn owner_incarnation(&self) -> Option<&str> {
        Some(&self.nonce)
    }
    fn invocation_scope(&self) -> Result<Option<InvocationScope>> {
        Ok(Some(InvocationScope {
            session_id: self.session.clone(),
            branch_id: MAIN.into(),
        }))
    }
    fn validate_context<'a>(&'a self, check: ContextCheck<'a>) -> JournalFuture<'a, ()> {
        Box::pin(bounded(async move {
            let s = &self.sessions;
            if check
                .plain_identity()?
                .is_some_and(|id| &id.actor != s.writer.principal())
            {
                return Err(Error::Denied("Session owner changed"));
            }
            let mut client = s.client().await?;
            let tx = client.transaction().await.map_err(database)?;
            s.check(&tx).await?;
            let schema = s.schema();
            let row = tx
                .query_one(
                    &format!(
                        "SELECT next_turn,active,review FROM {schema}.aw_sessions
                WHERE store_id=$1 AND tenant=$2 AND principal=$3 AND session_id=$4 FOR SHARE"
                    ),
                    &[&s.store_id(), &s.tenant(), &s.actor(), &self.session],
                )
                .await
                .map_err(database)?;
            let active: Option<&str> = row.try_get("active").map_err(database)?;
            if row.try_get::<_, i64>("next_turn").map_err(database)? as u64
                != self.expected.load(std::sync::atomic::Ordering::Acquire)
                || active.is_some_and(|nonce| nonce != self.nonce)
                || row.try_get::<_, bool>("review").map_err(database)?
            {
                return Err(Error::Conflict("Session needs inspection"));
            }
            if let ContextCheck::Admitted { turn_id, .. } = check {
                if active != Some(&self.nonce)
                    || row.try_get::<_, i64>("next_turn").map_err(database)? as u64 != turn_id
                {
                    return Err(Error::Conflict("Session claim changed"));
                }
            }
            tx.commit().await.map_err(database)
        }))
    }
    fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
        Box::pin(bounded(async move {
            let (start, source) = input.into_plain()?;
            self.mutate(start.turn_id, Mutation::Begin(start)).await?;
            Ok(source.into())
        }))
    }
    fn append(&self, turn: u64, entry: JournalEntry) -> JournalFuture<'_, ()> {
        if matches!(entry, JournalEntry::InvocationStarted { .. }) {
            return Box::pin(async { Err(Error::Denied("invocation requires typed start")) });
        }
        Box::pin(bounded(self.mutate(turn, Mutation::Record(entry))))
    }
    fn start_invocation(
        &self,
        turn: u64,
        start: InvocationStart,
    ) -> JournalFuture<'_, JournalAppend> {
        Box::pin(bounded(async move {
            if start.retry_projection().is_some()
                || start.exchange().is_some()
                || start.managed_admission().is_some()
            {
                return Err(Error::Denied("unsupported invocation admission"));
            }
            self.mutate(turn, Mutation::Record(start.into_entry()))
                .await?;
            Ok(JournalAppend::Committed)
        }))
    }
    fn append_authored_tool_start<'a>(
        &'a self,
        turn: u64,
        intent: aw_agent_core::journal::AuthoredToolIntent<'a>,
    ) -> JournalFuture<'a, ToolRecord> {
        Box::pin(async move {
            let record = intent.to_record()?;
            self.append(
                turn,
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
        let (turn, _, _) = end.into_parts();
        Box::pin(bounded(self.mutate(turn.id, Mutation::Finish(turn))))
    }
    fn acknowledge(&self, note: String) -> JournalFuture<'_, ()> {
        Box::pin(bounded(self.mutate(0, Mutation::Inspect(note))))
    }
}
