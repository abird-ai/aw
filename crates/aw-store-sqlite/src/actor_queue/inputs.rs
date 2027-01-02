//! Private native drafts and delivery observation over the existing plan,
//! Send receipt and Actor Queue. No mailbox loop, delivery task or new ledger.
use super::*;
use crate::{
    agent_owner::{self, AgentKey},
    AgentInputAdd, AgentInputEdit, AgentInputMutationOperation as Mutation,
    AgentInputMutationReceipt as Receipt, AgentInputMutationState, AgentPermission,
    AgentStateOrigin, HostAgentInputSendStart, HostOperationReceipt, SessionHandle,
};
use aw_agent_core::{CancellationToken, Input, Intent, SessionAccess, SessionInputs};
use std::{
    future::{Future, IntoFuture},
    pin::Pin,
    sync::Arc,
    time::Duration,
};

/// Cloneable independently of the Agent's exclusive drive.
#[derive(Clone)]
pub struct Inputs(Arc<Owner>);
struct Owner {
    handle: SessionHandle,
    branch: String,
    epoch: u64,
    access: Option<SessionAccess>,
    binding: Arc<()>,
}

/// A reference is local to one authenticated client family. Reopen by the
/// original operation key, not by transplanting IDs across Sessions.
#[derive(Clone, Debug)]
pub struct Submission {
    binding: Arc<()>,
    id: String,
    revision: u64,
}
impl Submission {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

#[derive(Clone, Debug)]
pub struct Draft {
    binding: Arc<()>,
    id: String,
    plan: u64,
    intent: Intent,
}
impl Draft {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn plan_revision(&self) -> u64 {
        self.plan
    }
    pub fn intent(&self) -> &Intent {
        &self.intent
    }
}

/// A transient, caller-fed transcript over an exact private draft. No
/// recognizer, recording or write on drop. Spans use zero-based ordinals;
/// the recognizer supplies whitespace and punctuation, not commands.
pub struct Dictation<'a> {
    client: &'a Inputs,
    draft: &'a Draft,
    input: Input,
    range: std::ops::Range<usize>,
    pub transcript: aw_agent_core::Transcript,
}

impl Dictation<'_> {
    /// Commit only a complete final, as one keyed Edit on the original plan.
    pub async fn save(mut self, key: &str) -> Result<Draft> {
        self.input
            .replace_text(0, self.range, &self.transcript.finish()?)?;
        self.client.edit(self.draft, self.input, key).await
    }
}

/// Placement is relative to a draft in the same observed plan.
#[derive(Clone, Copy)]
pub enum Placement<'a> {
    Before(&'a Draft),
    After(&'a Draft),
}

/// A Run number is disclosed only with journal evidence for this exact Input.
/// Settlement is not evidence of a successful, attached or even known answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    Held,
    Claimed,
    Accepted(Option<InputExecution>),
    Settled(InputExecution),
    Withdrawn,
    Superseded,
    Inspection(Option<InputExecution>),
}
impl Status {
    pub fn is_pending(self) -> bool {
        matches!(self, Self::Pending | Self::Claimed | Self::Accepted(_))
    }
}

impl SessionInputs for SessionHandle {
    type Client = Inputs;
    fn bind(self, access: SessionAccess) -> Result<Inputs> {
        if access.scope().session_id != self.session_id()
            || access.scope().branch_id != self.branch()?.id
            || access.principal() != self.actor()
            || access.site() != "local"
            || Some(access.incarnation()) != self.owner_incarnation()
        {
            return Err(Error::Denied("Inputs differ from the attached Session"));
        }
        let epoch = access
            .writer_epoch()
            .ok_or(Error::Denied("Inputs require a durable writer"))?;
        Inputs::open(self, epoch, Some(access))
    }
}
impl SessionHandle {
    /// Standalone authoring and observation; no resident Agent required.
    pub fn inputs(&self, writer_epoch: u64) -> Result<Inputs> {
        Inputs::open(self.clone(), writer_epoch, None)
    }

    /// Inspect a private self-Add and Send together with their delivery.
    /// A move preserves the submission, not the right to execute a new revision.
    pub fn followup_delivery(&self, add: &str, send: &str, writer_epoch: u64) -> Result<Status> {
        let owner = Owner::new(self.clone(), writer_epoch, None)?;
        let status = owner.status_keyed(Some(add), send)?;
        owner.check()?;
        Ok(status)
    }
}

impl Owner {
    fn new(handle: SessionHandle, epoch: u64, access: Option<SessionAccess>) -> Result<Self> {
        handle.auxiliary_owner()?;
        if epoch == 0 || handle.owner_incarnation().is_none() {
            return Err(Error::Denied("Inputs require an active durable writer"));
        }
        Ok(Self {
            branch: handle.branch()?.id,
            handle,
            epoch,
            access,
            binding: Arc::new(()),
        })
    }
    fn agent(&self) -> AgentKey<'_> {
        AgentKey::new(self.handle.session_id(), &self.branch)
    }
    fn actor(&self) -> &PrincipalId {
        self.handle.actor()
    }
    fn store(&self) -> SessionStore {
        self.handle.store()
    }
    fn check(&self) -> Result<()> {
        if let Some(access) = &self.access {
            access.check()?;
        }
        if self.handle.branch()?.id != self.branch {
            return Err(Error::Conflict("Inputs branch changed"));
        }
        Ok(())
    }

    fn authorize(&self, tx: &rusqlite::Connection) -> Result<()> {
        let agent = self.agent();
        self.handle
            .require_input_manager_in(tx, agent, self.epoch)?;
        agent_owner::authorize_permission(tx, self.actor(), agent, AgentPermission::View)?;
        crate::history_owner::source::require_private_audience(
            tx,
            agent.session,
            &crate::session_owner_user(tx, agent.session)?,
        )
    }

    fn read<T>(
        &self,
        read: impl FnOnce(&rusqlite::Connection, &crate::coordination::ProcessIdentity) -> Result<T>,
    ) -> Result<T> {
        let store = self.store();
        let mut c = store.connection()?;
        crate::coordination::require_journal_owner(
            c.process.as_ref(),
            self.handle.owner_incarnation(),
        )?;
        let process = c
            .process
            .as_ref()
            .ok_or(Error::Denied("Inputs require a persistent owner"))?;
        let tx = db(c.conn.transaction())?;
        self.authorize(&tx)?;
        let value = read(&tx, process)?;
        db(tx.commit())?;
        Ok(value)
    }
    fn canonical(&self) -> Result<String> {
        self.read(|tx, _| agent_owner::canonical_ref(tx, self.agent()))
    }
    fn origin<'a>(&self, name: &'a str) -> AgentStateOrigin<'a> {
        AgentStateOrigin::new(name, Some(self.epoch))
    }
    fn require(&self, reference: &Arc<()>) -> Result<()> {
        if !Arc::ptr_eq(reference, &self.binding) {
            return Err(Error::Denied("Input belongs to another binding"));
        }
        Ok(())
    }
    fn draft(&self, id: String, plan: u64, intent: Intent) -> Draft {
        Draft {
            binding: self.binding.clone(),
            id,
            plan,
            intent,
        }
    }
    fn submission(&self, id: String, revision: u64) -> Submission {
        Submission {
            binding: self.binding.clone(),
            id,
            revision,
        }
    }
    fn original(&self, name: &str, key: &str, operation: Mutation) -> Result<Option<Receipt>> {
        match self.store().host_operation_get(self.actor(), name, key)? {
            None => Ok(None),
            Some(HostOperationReceipt::Inputs(receipt))
                if receipt.agent_ref == name
                    && receipt.operation == operation
                    && receipt.state == AgentInputMutationState::Applied
                    && receipt.input_ids.len() == 1 =>
            {
                Ok(Some(receipt))
            }
            _ => Err(Error::Conflict(
                "Input key has another operation or unresolved custody",
            )),
        }
    }
    fn stage(
        &self,
        name: &str,
        item: &AgentInputAdd,
        key: &str,
        plan: Option<u64>,
    ) -> Result<Draft> {
        let store = self.store();
        let actor = self.actor();
        let revision = match plan {
            Some(rev) => rev,
            None => match self.original(name, key, Mutation::Add)? {
                Some(receipt) => receipt
                    .resulting_revision
                    .and_then(|r| r.checked_sub(1))
                    .ok_or(Error::Storage("original draft revision unavailable"))?,
                None => store.host_inputs_list(actor, name, name)?.revision,
            },
        };
        let receipt = store.host_inputs_add(
            actor,
            self.origin(name),
            name,
            key,
            std::slice::from_ref(item),
            revision,
        )?;
        self.draft_receipt(receipt, item.intent.clone())
    }
    fn draft_receipt(&self, receipt: Receipt, intent: Intent) -> Result<Draft> {
        let mut ids = receipt.input_ids;
        if ids.len() != 1 || receipt.state != AgentInputMutationState::Applied {
            return Err(Error::Conflict("expected one saved draft"));
        }
        let plan = receipt
            .resulting_revision
            .ok_or(Error::Storage("missing draft plan revision"))?;
        Ok(self.draft(ids.remove(0), plan, intent))
    }

    fn prepare(&self, name: &str, draft: &Draft, key: &str) -> Result<HostAgentInputSendStart> {
        self.require(&draft.binding)?;
        self.store().host_inputs_prepare_send(
            self.actor(),
            self.origin(name),
            name,
            key,
            Some(std::slice::from_ref(&draft.id)),
            draft.plan,
        )
    }

    fn publish(&self, name: &str, draft: &Draft, key: &str) -> Result<Submission> {
        if !matches!(draft.intent, Intent::Followup { after: None }) {
            return Err(Error::Unavailable(
                "targeted Send requires its original live owner",
            ));
        }
        let store = self.store();
        let actor = self.actor();
        let start = self.prepare(name, draft, key)?;
        if let HostAgentInputSendStart::Prepared(send) = start {
            if !send.is_native_followup() {
                return Err(Error::Denied(
                    "Send requires one original self-authored Followup",
                ));
            }
            self.check()?;
            let send = store.agent_inputs_bind_send_runtime(
                actor,
                *send,
                actor.clone(),
                "local",
                self.epoch,
            )?;
            store.host_inputs_commit_send(actor, &send, None)?;
        }
        self.receipt(key)
    }

    fn keyed_in(
        &self,
        tx: &rusqlite::Connection,
        add: Option<&str>,
        send: &str,
    ) -> Result<Submission> {
        let id = crate::host_operation::HostInputOperation::self_followup_id_in(
            tx,
            self.actor(),
            self.agent(),
            add,
            send,
        )?;
        Ok(self.submission(id, 1))
    }

    fn receipt(&self, key: &str) -> Result<Submission> {
        self.read(|tx, _| {
            let item = self.keyed_in(tx, None, key)?;
            // A superseded publication still identifies the original revision.
            self.matching_in(tx, &item)?;
            Ok(item)
        })
    }

    fn matching_in(
        &self,
        tx: &rusqlite::Connection,
        item: &Submission,
    ) -> Result<Option<ActorQueueFact>> {
        self.require(&item.binding)?;
        let agent = self.agent();
        let (custody, _) = self_followup_custody_in(tx, agent, &item.id, None)?;
        let fact = &custody.current;
        // Moves retain the ciphertext reference; even an equal-text edit
        // mints a new one. Never grant execution access from an old key.
        let selected = if item.revision == 1 {
            custody.original
        } else {
            let mut query = db(tx.prepare_cached(
                "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
                     AND json_extract(data_json,'$.request.request_id')=?3
                     AND json_extract(data_json,'$.revision')=?4 LIMIT 2",
            ))?;
            let mut rows = db(query.query(params![agent.session, ACTION, item.id, item.revision]))?;
            let row = db(rows.next())?.ok_or(Error::Conflict("unknown pending revision"))?;
            let selected = decode_exact_fact(row, 0, agent.session, &item.id)?;
            if db(rows.next())?.is_some()
                || selected.revision != item.revision
                || selected.state != QueueState::Pending
            {
                return Err(Error::Storage("invalid pending revision"));
            }
            selected
        };
        if selected.request != fact.request
            || selected.payload_ref != fact.payload_ref
            || selected.payload_sha256 != fact.payload_sha256
        {
            return Ok(None);
        }
        Ok(Some(custody.current))
    }
    fn status_keyed(&self, add: Option<&str>, send: &str) -> Result<Status> {
        self.read(|tx, process| {
            let item = self.keyed_in(tx, add, send)?;
            self.status_in(tx, process, &item)
        })
    }
    fn status_in(
        &self,
        tx: &rusqlite::Connection,
        process: &crate::coordination::ProcessIdentity,
        item: &Submission,
    ) -> Result<Status> {
        let agent = self.agent();
        let Some(fact) = self.matching_in(tx, item)? else {
            return Ok(Status::Superseded);
        };
        let execution = match fact.witnessed_turn_in(tx)? {
            Some(turn) => observe_input_in(tx, self.actor(), agent, turn)?,
            None => None,
        };
        let retired = fact.claim.as_ref().is_some_and(|c| {
            c.owner_process_id.as_ref() != Some(&process.process_id)
                || c.owner_store_generation != Some(process.store_generation)
        });
        Ok(match fact.state {
            QueueState::Deleted => Status::Withdrawn,
            QueueState::Settled => execution
                .map(Status::Settled)
                .unwrap_or(Status::Inspection(None)),
            QueueState::Inspected => Status::Inspection(execution),
            _ if retired
                || fact.request.writer_epoch != self.epoch
                || crate::context::delivery_needs_inspection_in(
                    tx,
                    &session_in(tx, agent.session)?,
                )? =>
            {
                Status::Inspection(execution)
            }
            QueueState::Pending if agent_owner::lifecycle(tx, agent)?.1 == "held" => Status::Held,
            QueueState::Pending => Status::Pending,
            QueueState::Claimed => Status::Claimed,
            QueueState::Accepted => Status::Accepted(execution),
        })
    }
}

fn addition(input: Input) -> Result<AgentInputAdd> {
    let (intent, text) = input.into_text()?;
    Ok(AgentInputAdd {
        intent,
        text,
        before: None,
        after: None,
    })
}

impl Inputs {
    fn open(handle: SessionHandle, epoch: u64, access: Option<SessionAccess>) -> Result<Self> {
        let owner = Owner::new(handle, epoch, access)?;
        owner.check()?;
        owner.read(|_, _| Ok(()))?;
        Ok(Self(Arc::new(owner)))
    }
    async fn io<T: Send + 'static>(
        &self,
        op: impl FnOnce(&Owner) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let owner = self.0.clone();
        aw_store_api::blocking(move || {
            owner.check()?;
            let value = op(&owner)?;
            // A queued read can outlive the attached Session. A lost reply to
            // a committed mutation is recovered from its original receipt.
            owner.check()?;
            Ok(value)
        })
        .await
    }
    pub async fn stage(&self, input: Input, key: &str) -> Result<Draft> {
        self.add(addition(input)?, None, key).await
    }
    pub async fn stage_at(&self, input: Input, at: Placement<'_>, key: &str) -> Result<Draft> {
        let mut add = addition(input)?;
        let plan = self.place(at, &mut add.before, &mut add.after)?;
        self.add(add, Some(plan), key).await
    }
    async fn add(&self, add: AgentInputAdd, plan: Option<u64>, key: &str) -> Result<Draft> {
        let key = checked_key(key)?;
        self.io(move |o| o.stage(&o.canonical()?, &add, &key, plan))
            .await
    }
    fn place(
        &self,
        at: Placement<'_>,
        before: &mut Option<String>,
        after: &mut Option<String>,
    ) -> Result<u64> {
        let (anchor, slot) = match at {
            Placement::Before(anchor) => (anchor, before),
            Placement::After(anchor) => (anchor, after),
        };
        self.0.require(&anchor.binding)?;
        *slot = Some(anchor.id.clone());
        Ok(anchor.plan)
    }
    pub async fn drafts(&self) -> Result<Vec<Draft>> {
        self.io(|o| {
            let name = o.canonical()?;
            let view = o.store().host_inputs_list(o.actor(), &name, &name)?;
            Ok(view
                .items
                .into_iter()
                .map(|i| o.draft(i.id, view.revision, i.intent))
                .collect())
        })
        .await
    }
    pub async fn edit(&self, draft: &Draft, input: Input, key: &str) -> Result<Draft> {
        let (intent, text) = input.into_text()?;
        self.change_draft(draft, Some(text), Some(intent), None, key)
            .await
    }
    /// Change only the requested delivery. Both old and new permissions and
    /// the exact target Turn are checked by the staged plan owner.
    pub async fn set_intent(&self, draft: &Draft, intent: Intent, key: &str) -> Result<Draft> {
        self.change_draft(draft, None, Some(intent), None, key)
            .await
    }
    pub async fn move_draft(&self, draft: &Draft, at: Placement<'_>, key: &str) -> Result<Draft> {
        self.change_draft(draft, None, None, Some(at), key).await
    }
    /// Replace text, change intent and/or reorder in a single keyed Edit.
    pub async fn change_draft(
        &self,
        draft: &Draft,
        text: Option<String>,
        intent: Option<Intent>,
        at: Option<Placement<'_>>,
        key: &str,
    ) -> Result<Draft> {
        self.0.require(&draft.binding)?;
        let mut edit = AgentInputEdit {
            text,
            intent,
            before: None,
            after: None,
        };
        if let Some(at) = at {
            if self.place(at, &mut edit.before, &mut edit.after)? != draft.plan {
                return Err(Error::Conflict("draft anchor belongs to another revision"));
            }
        }
        let key = checked_key(key)?;
        let draft = draft.clone();
        self.io(move |o| {
            let name = o.canonical()?;
            let intent = edit.intent.clone().unwrap_or(draft.intent);
            let receipt = o.store().host_inputs_edit(
                o.actor(),
                o.origin(&name),
                &name,
                &key,
                &draft.id,
                edit,
                draft.plan,
            )?;
            o.draft_receipt(receipt, intent)
        })
        .await
    }
    pub async fn remove_draft(&self, draft: &Draft, key: &str) -> Result<()> {
        self.0.require(&draft.binding)?;
        let draft = draft.clone();
        let key = checked_key(key)?;
        self.io(move |o| {
            let name = o.canonical()?;
            o.store().host_inputs_delete(
                o.actor(),
                o.origin(&name),
                &name,
                &key,
                &[draft.id],
                draft.plan,
            )?;
            Ok(())
        })
        .await
    }
    /// Pin the destination before recognition starts. The native draft
    /// owner admits one text part; offsets are UTF-8 byte boundaries.
    pub async fn dictate<'a>(
        &'a self,
        draft: &'a Draft,
        range: std::ops::Range<usize>,
    ) -> Result<Dictation<'a>> {
        let input = self.read(draft).await?;
        if !matches!(input.parts(), [aw_agent_core::InputPart::Text(text)] if text.get(range.clone()).is_some())
        {
            return Err(Error::Conflict("invalid draft selection"));
        }
        Ok(Dictation {
            client: self,
            draft,
            input,
            range,
            transcript: Default::default(),
        })
    }
    pub async fn read(&self, draft: &Draft) -> Result<Input> {
        self.0.require(&draft.binding)?;
        let draft = draft.clone();
        self.io(move |o| {
            o.read(|tx, _| {
                o.store()
                    .draft_input_in(tx, o.actor(), o.agent(), &draft.id, draft.plan)
            })
        })
        .await
    }
    /// Host adapter: select only this client's exact draft for publication
    /// by its existing live owner. Preparation never resolves a worker.
    pub fn prepare_send(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        origin: AgentStateOrigin<'_>,
        draft: &Draft,
        key: &str,
    ) -> Result<HostAgentInputSendStart> {
        let owner = &self.0;
        owner.check()?;
        if !store.shares_owner(&owner.store())
            || actor != owner.actor()
            || origin.writer_epoch != Some(owner.epoch)
            || origin.reference != owner.canonical()?
        {
            return Err(Error::Denied("draft requires its original private writer"));
        }
        let start = owner.prepare(origin.reference, draft, key)?;
        owner.check()?;
        Ok(start)
    }
    pub async fn enqueue_draft(&self, draft: &Draft, key: &str) -> Result<Submission> {
        let draft = draft.clone();
        let key = checked_key(key)?;
        self.io(move |o| o.publish(&o.canonical()?, &draft, &key))
            .await
    }
    /// Two recoverable cuts: keyed Add, then publication of that exact
    /// pristine revision. A failed Send never auto-enqueues other drafts.
    pub async fn enqueue(&self, input: Input, key: &str) -> Result<Submission> {
        let item = addition(input)?;
        if !matches!(item.intent, Intent::Followup { after: None }) {
            return Err(Error::Unavailable(
                "targeted Send requires its original live owner",
            ));
        }
        let key = checked_key(key)?;
        self.io(move |o| {
            let name = o.canonical()?;
            let add = format!(
                "{:x}",
                Sha256::digest(format!("aw-native-input-add-v1\0{key}"))
            );
            let prior = o.original(&name, &key, Mutation::Send)?;
            if prior.is_some() && o.original(&name, &add, Mutation::Add)?.is_none() {
                return Err(Error::Conflict("Input key already bound"));
            }
            let mut draft = o.stage(&name, &item, &add, None)?;
            if let Some(sent) = prior {
                if sent.input_ids[0] != draft.id {
                    return Err(Error::Conflict("original Send differs from Add"));
                }
                return o.receipt(&key);
            }
            draft.plan = o.store().host_inputs_pristine_revision(
                o.actor(),
                &name,
                &name,
                &draft.id,
                &item.intent,
                &item.text,
            )?;
            o.publish(&name, &draft, &key)
        })
        .await
    }
    pub async fn receipt(&self, key: &str) -> Result<Submission> {
        let key = checked_key(key)?;
        self.io(move |o| o.receipt(&key)).await
    }
    pub async fn status(&self, item: &Submission) -> Result<Status> {
        let item = item.clone();
        self.io(move |o| o.read(|tx, process| o.status_in(tx, process, &item)))
            .await
    }
    /// Resolve the original Send and its current disposition in one snapshot.
    /// Missing evidence is not proof that delivery never started.
    pub async fn status_keyed(&self, key: &str) -> Result<Status> {
        let key = checked_key(key)?;
        self.io(move |o| o.status_keyed(None, &key)).await
    }
    pub async fn control_delivery(
        &self,
        add: &str,
        send: &str,
        intent: &Intent,
    ) -> Result<crate::ControlDelivery> {
        let (add, send, intent) = (checked_key(add)?, checked_key(send)?, intent.clone());
        self.io(move |o| {
            o.read(|tx, _| {
                crate::actor_authority_steer::control_delivery_in(
                    tx,
                    o.actor(),
                    o.agent(),
                    &add,
                    &send,
                    &intent,
                )
            })
        })
        .await
    }
    /// Stop observing at settlement, uncertain custody or lost authority.
    /// Cancellation does not stop the Turn or withdraw its control.
    pub async fn wait_control(
        &self,
        add: &str,
        send: &str,
        intent: &Intent,
        stop: &CancellationToken,
    ) -> Result<crate::ControlDelivery> {
        self.0
            .store()
            .wait_for_delivery(
                Some(stop),
                || self.control_delivery(add, send, intent),
                crate::ControlDelivery::is_pending,
            )
            .await
    }
    pub fn wait<'a>(&'a self, item: &'a Submission) -> Wait<'a> {
        Wait {
            inputs: self,
            target: Target::Submission(item),
            stop: None,
        }
    }
    /// Recheck the original key on every wake, without driving delivery.
    pub fn wait_keyed<'a>(&'a self, key: &'a str) -> Wait<'a> {
        Wait {
            inputs: self,
            target: Target::Key(key),
            stop: None,
        }
    }
}

fn checked_key(key: &str) -> Result<String> {
    aw_control::OperationKey::new(key).map_err(|_| Error::Denied("invalid Input operation key"))?;
    Ok(key.to_owned())
}

enum Target<'a> {
    Submission(&'a Submission),
    Key(&'a str),
}

#[must_use = "await to observe the original submission; no execution is started"]
pub struct Wait<'a> {
    inputs: &'a Inputs,
    target: Target<'a>,
    stop: Option<&'a CancellationToken>,
}
impl<'a> Wait<'a> {
    pub fn cancel_on(mut self, stop: &'a CancellationToken) -> Self {
        self.stop = Some(stop);
        self
    }
}
impl<'a> IntoFuture for Wait<'a> {
    type Output = Result<Status>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            self.inputs
                .0
                .store()
                .wait_for_delivery(
                    self.stop,
                    || async {
                        match self.target {
                            Target::Submission(item) => self.inputs.status(item).await,
                            Target::Key(key) => self.inputs.status_keyed(key).await,
                        }
                    },
                    |s| s.is_pending(),
                )
                .await
        })
    }
}

impl SessionStore {
    pub(crate) async fn wait_for_delivery<T, F: Future<Output = Result<T>>>(
        &self,
        stop: Option<&CancellationToken>,
        sample: impl Fn() -> F,
        pending: impl Fn(&T) -> bool,
    ) -> Result<T> {
        // Subscribe before sampling. Cross-process commits and withdrawal
        // require a bounded refresh even without a pulse.
        let observe = async {
            let mut wake = self.event_wake_receiver();
            loop {
                let value = sample().await?;
                if !pending(&value) {
                    return Ok(value);
                }
                tokio::select! {
                    changed=wake.changed()=>changed.map_err(|_|Error::Unavailable("Input observer closed"))?,
                    _=tokio::time::sleep(Duration::from_secs(2))=>{},
                }
            }
        };
        match stop {
            None => observe.await,
            Some(stop) => tokio::select! {biased;
                _=stop.cancelled()=>Err(Error::Cancelled),
                status=observe=>status,
            },
        }
    }
}

/// Authored order, not implicit delivery authority. Protected entries
/// participate in selection but are never projected as editable anchors.
pub struct Queue {
    pending: Vec<Submission>,
    next: Next,
    binding: Arc<()>,
    admission: crate::AgentAdmission,
    revision: u64,
}
pub enum Next {
    Ready(Submission),
    Empty,
    Blocked,
}
impl Queue {
    pub fn held(&self) -> bool {
        self.admission == crate::AgentAdmission::Held
    }
    pub fn pending(&self) -> &[Submission] {
        &self.pending
    }
    pub fn next(&self) -> &Next {
        &self.next
    }
}

fn next_in(
    tx: &rusqlite::Connection,
    agent: AgentKey<'_>,
    order: MailboxOrder,
) -> Result<Option<ActorQueueFact>> {
    agent_owner::require_future_admission(tx, agent)?;
    crate::model_agent_pause::require_future_admission(tx, agent.session, agent.branch)?;
    if crate::context::needs_reconciliation_in(tx, &session_in(tx, agent.session)?)? {
        return Err(Error::Conflict("Session requires inspection"));
    }
    order.next_pending(safe_to_claim(tx, agent.session, agent.branch)?, None)
}

impl Owner {
    fn editable_in(&self, tx: &rusqlite::Connection, item: &Submission) -> Result<ActorQueueFact> {
        self.require(&item.binding)?;
        let (old, _) = pending_followup_in(tx, self.agent(), &item.id, item.revision, None)?;
        if old.request.writer_epoch != self.epoch {
            return Err(Error::Conflict("pending Input writer changed"));
        }
        old.request.require_open_for_payload(tx)?;
        Ok(old)
    }

    fn pull(&self, item: &Submission, head: bool, key: Option<&str>) -> Result<Draft> {
        self.require(&item.binding)?;
        let store = self.store();
        let agent = self.agent();
        let mut c = store.connection()?;
        crate::coordination::require_journal_owner(
            c.process.as_ref(),
            self.handle.owner_incarnation(),
        )?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        self.authorize(&tx)?;
        let keyed = if let Some(key) = key {
            let (op, prior) = store.prepare_pull_in(
                &tx,
                self.actor(),
                agent,
                key,
                (&item.id, item.revision),
                head,
            )?;
            if let Some(receipt) = prior {
                return self.draft_receipt(receipt, Intent::Followup { after: None });
            }
            Some(op)
        } else {
            None
        };
        let current = custody_in(&tx, agent.session, agent.branch, &item.id)?.current;
        if keyed.is_none()
            && current.state == QueueState::Deleted
            && item.revision.checked_add(1) == Some(current.revision)
        {
            let (id, rev) = store.pulled_id_in(&tx, self.actor(), &current, item.revision)?;
            return Ok(self.draft(id, rev, Intent::Followup { after: None }));
        }
        let old = self.editable_in(&tx, item)?;
        if head {
            let (order, _) = MailboxOrder::for_receiver(&tx, agent, "local", None)?;
            if next_in(&tx, agent, order)?.as_ref() != Some(&old) {
                return Err(Error::Conflict("eligible head changed"));
            }
        }
        agent_owner::changed(&tx, agent)?;
        let (id, rev) = store
            .transfer_draft_in(
                tx,
                self.actor(),
                &old,
                DraftDisposition::Pull(keyed.as_ref()),
                |_, draft| draft,
            )?
            .ok_or(Error::Storage("missing saved draft"))?;
        Ok(self.draft(id, rev, Intent::Followup { after: None }))
    }
}

impl Inputs {
    pub async fn list(&self) -> Result<Queue> {
        self.io(|o| {
            o.read(|tx, _| {
                let agent = o.agent();
                let (order, _) = MailboxOrder::for_receiver(tx, agent, "local", None)?;
                let mut pending = Vec::new();
                for fact in order.ordered() {
                    if fact.state != QueueState::Pending || fact.request.writer_epoch != o.epoch {
                        continue;
                    }
                    let id = &fact.request.request_id;
                    match pending_followup_in(tx, agent, id, fact.revision, None) {
                        Ok(_) => pending.push(o.submission(id.clone(), fact.revision)),
                        Err(Error::Denied(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
                let next = match next_in(tx, agent, order) {
                    Ok(Some(head)) => pending
                        .iter()
                        .find(|s| s.id == head.request.request_id)
                        .cloned()
                        .map_or(Next::Blocked, Next::Ready),
                    Ok(None) => Next::Empty,
                    Err(Error::Denied(_) | Error::Conflict(_)) => Next::Blocked,
                    Err(e) => return Err(e),
                };
                let admission =
                    crate::AgentAdmission::parse(&agent_owner::lifecycle(tx, agent)?.1)?;
                Ok(Queue {
                    pending,
                    next,
                    binding: o.binding.clone(),
                    admission,
                    revision: agent_owner::revision(tx, agent)?,
                })
            })
        })
        .await
    }
    /// Open a working copy of this exact editable self-Followup. It stays
    /// runnable: `replace` or `edit_queue` must still win the revision race.
    /// Use `pull` instead to take it out of delivery before editing.
    pub async fn read_pending(&self, item: &Submission) -> Result<Input> {
        let item = item.clone();
        self.io(move |o| {
            o.read(|tx, _| {
                let old = o.editable_in(tx, &item)?;
                let bytes = o
                    .store()
                    .existing_local_secret_store()?
                    .get(&old.payload_ref)?;
                Ok(Input::follow_up(editor_text(&bytes, &old)?))
            })
        })
        .await
    }
    /// Natural operation identity: original Queue ID plus observed revision.
    /// Repeating the transfer inspects the existing draft, never the next row.
    pub async fn pull(&self, item: &Submission) -> Result<Draft> {
        let item = item.clone();
        self.io(move |o| o.pull(&item, false, None)).await
    }
    /// Re-select the actual eligible head in the publication transaction.
    /// This profile has no durable key for an unobserved empty pop.
    pub async fn pull_head(&self, observed: &Submission) -> Result<Draft> {
        let item = observed.clone();
        self.io(move |o| o.pull(&item, true, None)).await
    }
    /// Retire only a proven pre-Run claim from the fenced previous owner.
    /// A lost response can be recovered by the same submission after reopen.
    pub async fn recover_unstarted(&self, item: &Submission) -> Result<Draft> {
        let item = item.clone();
        self.io(move |o| {
            let (rev, prior) = o.read(|tx, _| {
                let fact = o
                    .matching_in(tx, &item)?
                    .ok_or(Error::Conflict("Input superseded"))?;
                let prior = match fact.state {
                    QueueState::Claimed | QueueState::Accepted => None,
                    QueueState::Inspected if fact.claim.is_some() => {
                        let rev = fact
                            .revision
                            .checked_sub(1)
                            .ok_or(Error::Storage("invalid inspected revision"))?;
                        Some(o.store().pulled_id_in(tx, o.actor(), &fact, rev)?)
                    }
                    _ => return Err(Error::Conflict("expected an abandoned Input")),
                };
                Ok((fact.revision, prior))
            })?;
            let (id, plan) = match prior {
                Some(saved) => saved,
                None => o
                    .handle
                    .retire_unstarted_followup(
                        &item.id,
                        rev,
                        DeliveryProof::Native(o.epoch),
                        |_, draft| draft,
                    )?
                    .ok_or(Error::Storage("missing recovered draft"))?,
            };
            Ok(o.draft(id, plan, Intent::Followup { after: None }))
        })
        .await
    }
    /// Transfer the selected revision under a caller key in the Host namespace.
    pub async fn pull_keyed(&self, item: &Submission, key: &str) -> Result<Draft> {
        let key = checked_key(key)?;
        let item = item.clone();
        self.io(move |o| o.pull(&item, false, Some(&key))).await
    }
    /// Only an observed nonempty head is transferable. Empty and blocked
    /// snapshots cannot consume a key or implicitly select a future arrival.
    pub async fn pull_next(&self, observed: &Queue, key: &str) -> Result<Draft> {
        self.0.require(&observed.binding)?;
        let item = match observed.next() {
            Next::Ready(item) => item.clone(),
            Next::Empty => return Err(Error::Conflict("no observed Input to pull")),
            Next::Blocked => return Err(Error::Conflict("Input selection is blocked")),
        };
        let key = checked_key(key)?;
        self.io(move |o| o.pull(&item, true, Some(&key))).await
    }
    /// Inspection only. The returned plan revision is the original one,
    /// not permission to overwrite a subsequent edit.
    pub async fn pulled_draft(&self, key: &str) -> Result<Option<Draft>> {
        let key = checked_key(key)?;
        self.io(move |o| {
            let Some(receipt) = o.original(&o.canonical()?, &key, Mutation::Add)? else {
                return Ok(None);
            };
            o.read(|tx, _| {
                let agent = o.agent();
                let user = crate::session_owner_user(tx, agent.session)?;
                // Distinguish an ordinary Add from the Host projection of a
                // transfer. The plan revision advances once per mutation.
                let paired: bool = db(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM agent_input_mutation_replay
                     WHERE actor_user_id=?1 AND session_id=?2 AND branch_id=?3
                       AND operation='add' AND state='applied' AND request_id GLOB 'pull:*'
                       AND resulting_inputs_rev=?4 AND json_extract(result_json,'$.ids[0]')=?5)",
                    params![
                        user,
                        agent.session,
                        agent.branch,
                        receipt.resulting_revision,
                        receipt.input_ids[0]
                    ],
                    |row| row.get(0),
                ))?;
                if !paired {
                    return Err(Error::Conflict("Input key does not identify a pull"));
                }
                o.draft_receipt(receipt, Intent::Followup { after: None })
                    .map(Some)
            })
        })
        .await
    }
    /// Hold and resume apply only to the displayed admission revision.
    /// They do not resolve a budget block, checkpoint or model pause.
    pub async fn hold(&self, observed: &Queue) -> Result<()> {
        self.admission(observed, crate::AgentAdmission::Held).await
    }
    pub async fn resume(&self, observed: &Queue) -> Result<()> {
        self.admission(observed, crate::AgentAdmission::Open).await
    }
    async fn admission(&self, observed: &Queue, state: crate::AgentAdmission) -> Result<()> {
        self.0.require(&observed.binding)?;
        let expected = observed.revision;
        self.io(move |o| {
            let name = o.canonical()?;
            o.store().host_agent_admission(
                o.actor(),
                o.origin(&name),
                &name,
                state,
                Some(expected),
            )?;
            Ok(())
        })
        .await
    }
    pub async fn replace(&self, item: &Submission, input: Input) -> Result<Submission> {
        self.one(Edit::Replace(item.clone(), input)).await
    }
    pub async fn move_before(&self, item: &Submission, anchor: &Submission) -> Result<Submission> {
        self.one(Edit::Before(item.clone(), anchor.clone())).await
    }
    pub async fn move_after(&self, item: &Submission, anchor: &Submission) -> Result<Submission> {
        self.one(Edit::After(item.clone(), anchor.clone())).await
    }
    pub async fn remove(&self, item: &Submission) -> Result<()> {
        self.edit_queue(vec![Edit::Remove(item.clone())]).await?;
        Ok(())
    }
    async fn one(&self, edit: Edit) -> Result<Submission> {
        self.edit_queue(vec![edit])
            .await?
            .pop()
            .ok_or(Error::Storage("missing updated Input"))
    }

    /// Ordered atomic edit. Reference each item once as a subject, at its
    /// original revision. An anchor must still be current at its step.
    /// Returns the surviving changed items in edit order.
    pub async fn edit_queue(&self, edits: Vec<Edit>) -> Result<Vec<Submission>> {
        if edits.is_empty() || edits.len() > MAX_PENDING_PER_RECIPIENT {
            return Err(Error::Limit("invalid pending Input edit count"));
        }
        self.io(move |o| o.edit(&edits)).await
    }
}

pub enum Edit {
    Replace(Submission, Input),
    Remove(Submission),
    Before(Submission, Submission),
    After(Submission, Submission),
}
impl Edit {
    fn subject(&self) -> &Submission {
        match self {
            Self::Replace(s, _) | Self::Before(s, _) | Self::After(s, _) | Self::Remove(s) => s,
        }
    }
}

impl Owner {
    fn edit(&self, edits: &[Edit]) -> Result<Vec<Submission>> {
        let store = self.store();
        let agent = self.agent();
        let mut c = store.connection()?;
        crate::coordination::require_journal_owner(
            c.process.as_ref(),
            self.handle.owner_incarnation(),
        )?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        self.authorize(&tx)?;
        let all = events(&tx, agent.session)?;
        let mut seen = BTreeSet::new();
        let mut pending = Vec::new();
        let mut retired = Vec::new();
        let mut changed = Vec::with_capacity(edits.len());
        let mut reserve = future_facts(&all);
        for edit in edits {
            let item = edit.subject();
            if !seen.insert(&item.id) {
                return Err(Error::Conflict("duplicate pending Input change"));
            }
            let mut old = self.editable_in(&tx, item)?;
            match edit {
                Edit::Replace(_, input) => {
                    let (Intent::Followup { after: None }, [aw_agent_core::InputPart::Text(text)]) =
                        (input.intent(), input.parts())
                    else {
                        return Err(Error::Unavailable(
                            "pending replacement requires untargeted text",
                        ));
                    };
                    if !safe_editor_text(text) {
                        return Err(Error::Denied("unsafe pending Input"));
                    }
                    let blob = mint_prepared_queue_custody(agent.session, &item.id, text)?;
                    retired.push(std::mem::replace(
                        &mut old.payload_ref,
                        blob.payload_ref.clone(),
                    ));
                    old.payload_sha256 = blob.payload_sha256.clone();
                    revise_in(&tx, self.actor(), old, QueueState::Pending, None)?;
                    pending.push((blob, text.as_str()));
                }
                Edit::Remove(_) => {
                    let retired_item =
                        revise_in(&tx, self.actor(), old, QueueState::Deleted, None)?;
                    retired.push(retired_item.payload_ref);
                    reserve = reserve
                        .checked_sub(remaining_facts(QueueState::Pending))
                        .ok_or(Error::Storage("invalid pending reserve"))?;
                    continue;
                }
                Edit::Before(_, anchor) | Edit::After(_, anchor) => {
                    self.require(&anchor.binding)?;
                    place_in(
                        &tx,
                        self.actor(),
                        &old,
                        None,
                        &anchor.id,
                        anchor.revision,
                        matches!(edit, Edit::Before(..)),
                    )?;
                }
            }
            changed.push(self.submission(item.id.clone(), item.revision + 1));
        }
        reserve_audit(all.len(), edits.len(), reserve)?;
        agent_owner::changed(&tx, agent)?;
        let vault = if pending.is_empty() {
            None
        } else {
            let vault = store.existing_local_secret_store()?;
            persist_pending(&vault, &pending)?;
            Some(vault)
        };
        store.commit_and_wake(tx)?;
        // No rollback after publication. The normal sweep can retry cleanup.
        if !retired.is_empty() {
            if let Some(vault) = vault.or_else(|| store.existing_local_secret_store().ok()) {
                for old in retired {
                    let _ = vault.delete(&old);
                }
            }
        }
        Ok(changed)
    }
}
