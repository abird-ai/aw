//! Independent review of opt-in, private local policy Asks. An open display
//! is not execution authority. Only the original executor may consume a vote.
use super::*;
use crate::SessionHandle;
pub use aw_agent_core::ApprovalDecision;
use aw_agent_core::{CancellationToken, SessionAccess, SessionApprovals, ToolCall, TurnJournal};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::Notify;

/// Commit this exact projection in the original policy request. There is no
/// adapter from unrelated web, remote or opaque provider approval digests.
#[derive(Serialize)]
pub struct Action {
    call: ToolCall,
    consequence: String,
}
impl Action {
    pub fn new(call: ToolCall, consequence: impl Into<String>) -> Result<Self> {
        call.validate_envelope()?;
        let consequence = consequence.into();
        if consequence.trim().is_empty()
            || consequence.len() > 4096
            || consequence.chars().any(char::is_control)
        {
            return Err(Error::Limit("invalid review consequence"));
        }
        Ok(Self { call, consequence })
    }
    pub fn request_sha256(&self) -> Result<String> {
        let mut hash = Sha256::new();
        hash.update(b"aw-local-action-v1\0");
        serde_json::to_writer(&mut hash, self)
            .map_err(|_| Error::Protocol("invalid review action"))?;
        Ok(format!("{:x}", hash.finalize()))
    }
}
struct Owner {
    handle: SessionHandle,
    branch: String,
    writer: u64,
    open: Mutex<Vec<Weak<Slot>>>,
}
/// Trusted, original host. Never pass this issuer to a reviewer.
#[derive(Clone)]
pub struct Reviews(Arc<Owner>);

/// A cheap clone. Dropping it doesn't deny, approve, or consume an action.
#[derive(Clone)]
pub struct Approvals {
    owner: Arc<Owner>,
    access: Option<SessionAccess>,
}

struct Slot {
    fact: PolicyAdmissionFact,
    action: Action,
    key: String,
    owner: Weak<Owner>,
    stop: CancellationToken,
    retired: std::sync::atomic::AtomicBool,
    check: Box<dyn Fn() -> Result<()> + Send + Sync>,
    wake: Notify,
}
impl Slot {
    fn closed(&self) -> bool {
        self.stop.is_cancelled() || self.retired.load(std::sync::atomic::Ordering::Acquire)
    }
}
/// One unmodifiable displayed action, bound to its original owner.
#[derive(Clone)]
pub struct Request(Arc<Slot>);
impl Request {
    pub fn call(&self) -> &ToolCall {
        &self.0.action.call
    }
    pub fn consequence(&self) -> &str {
        &self.0.action.consequence
    }
    pub fn subject(&self) -> &PrincipalId {
        &self.0.fact.request.subject.actor
    }
    pub fn target(&self) -> &str {
        &self.0.fact.request.canonical_target
    }
    pub fn turn(&self) -> u64 {
        self.0.fact.request.turn_id
    }
    pub fn expires_at(&self) -> i64 {
        self.0
            .fact
            .request
            .approval_expires_at
            .expect("checked expiry")
    }
    pub fn revision(&self) -> u64 {
        self.0.fact.revision
    }
    pub fn id(&self) -> &str {
        &self.0.fact.id
    }
    /// Natural, deterministic key for the one vote, not a fresh dispatch ID.
    pub fn decision_key(&self) -> &str {
        &self.0.key
    }
}
pub struct Page(Vec<Request>);
impl Page {
    pub fn items(&self) -> &[Request] {
        &self.0
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receipt {
    Pending,
    Approved,
    Denied,
    Expired,
    Consumed,
}
impl Receipt {
    fn of(fact: &PolicyAdmissionFact) -> Result<Self> {
        use PolicyAdmissionState::*;
        match fact.state {
            AskPending if fact.request.approval_expires_at.is_some_and(|t| now() >= t) => {
                Ok(Self::Expired)
            }
            AskPending => Ok(Self::Pending),
            AskApproved => Ok(Self::Approved),
            AskDenied => Ok(Self::Denied),
            AskExpired => Ok(Self::Expired),
            Consumed if fact.approval_decided_by.is_some() => Ok(Self::Consumed),
            _ => Err(Error::Conflict(
                "review unavailable; inspect original admission",
            )),
        }
    }
}
impl SessionHandle {
    pub fn reviews(&self, writer_epoch: u64) -> Result<Reviews> {
        self.auxiliary_owner()?;
        if writer_epoch == 0 || self.owner_incarnation().is_none() {
            return Err(Error::Denied("review requires a durable writer"));
        }
        Ok(Reviews(Arc::new(Owner {
            handle: self.clone(),
            branch: self.branch()?.id,
            writer: writer_epoch,
            open: Mutex::new(Vec::new()),
        })))
    }
}
impl SessionApprovals for Reviews {
    type Client = Approvals;
    fn bind(self, access: SessionAccess) -> Result<Approvals> {
        let handle = &self.0.handle;
        if access.scope().session_id != handle.session_id()
            || access.scope().branch_id != self.0.branch
            || access.principal() != handle.actor()
            || access.writer_epoch() != Some(self.0.writer)
            || access.site() != "local"
            || Some(access.incarnation()) != handle.owner_incarnation()
        {
            return Err(Error::Denied("review owner differs from attached Session"));
        }
        access.check()?;
        Ok(Approvals {
            owner: self.0,
            access: Some(access),
        })
    }
}
impl Owner {
    fn check(&self, tx: &rusqlite::Connection, slot: &Slot) -> Result<PolicyAdmissionFact> {
        let actor = self.handle.actor();
        let session = self.handle.session_id();
        let original = &slot.fact;
        let req = &original.request;
        if req.session_id != session
            || req.branch_id != self.branch
            || self.handle.branch()?.id != self.branch
            || req.writer_epoch != self.writer
            || req.subject.actor != *actor
            || !req.subject.owner
            || !req.authorized_approvers.iter().any(|a| a == actor.as_str())
        {
            return Err(Error::Denied("original private reviewer required"));
        }
        let user =
            crate::user_for_principal(tx, actor)?.ok_or(Error::Denied("reviewer unavailable"))?;
        crate::history_owner::source::require_private_audience(tx, session, &user)?;
        let current = fact_in(tx, session, &original.id)?;
        if current.compacted
            || current.request != *req
            || current.decision_sha256 != original.decision_sha256
            || current
                .approval_decided_by
                .as_ref()
                .is_some_and(|by| by != actor.as_str())
        {
            return Err(Error::Conflict("original approval changed"));
        }
        if current.state == PolicyAdmissionState::AskPending {
            if &current != original || slot.closed() {
                return Err(Error::Conflict("review closed or replaced"));
            }
            require_active_turn(tx, actor, req)?;
        }
        Ok(current)
    }
    fn slots(&self) -> Result<Vec<Arc<Slot>>> {
        let mut slots = self
            .open
            .lock()
            .map_err(|_| Error::Storage("review channel closed"))?;
        let mut live = Vec::new();
        slots.retain(|s| match s.upgrade() {
            Some(s) if !s.closed() => {
                live.push(s);
                true
            }
            _ => false,
        });
        Ok(live)
    }
}
impl Reviews {
    pub fn approvals(&self) -> Approvals {
        Approvals {
            owner: self.0.clone(),
            access: None,
        }
    }
    /// Only after the original Ask commits. The check must be a short,
    /// synchronous verification of the original grant and effect binding.
    pub async fn present(
        &self,
        fact: PolicyAdmissionFact,
        action: Action,
        stop: &CancellationToken,
        check: impl Fn() -> Result<()> + Send + Sync + 'static,
    ) -> Result<Waiting> {
        if fact.state != PolicyAdmissionState::AskPending
            || fact.request.call_id != action.call.id
            || fact.request.request_sha256 != action.request_sha256()?
            || fact.request.approval_expires_at.is_none()
            || fact.decision_route.as_deref() != Some("local")
        {
            return Err(Error::Denied("expected exact local Ask projection"));
        }
        let mut hash = Sha256::new();
        hash.update(b"aw-review-decision-v1\0");
        serde_json::to_writer(&mut hash, &fact)
            .map_err(|_| Error::Protocol("invalid approval identity"))?;
        let slot = Arc::new(Slot {
            fact,
            action,
            key: format!("{:x}", hash.finalize()),
            owner: Arc::downgrade(&self.0),
            stop: stop.clone(),
            retired: std::sync::atomic::AtomicBool::new(false),
            check: Box::new(check),
            wake: Notify::new(),
        });
        let request = Request(slot.clone());
        let client = self.approvals();
        if client.receipt(&request).await? != Receipt::Pending {
            return Err(Error::Conflict("original approval is not pending"));
        }
        let mut slots = self
            .0
            .open
            .lock()
            .map_err(|_| Error::Storage("review channel closed"))?;
        slots.retain(|s| s.upgrade().is_some_and(|s| !s.closed()));
        if slots.len() >= MAX_ADMISSIONS_PER_TURN
            || slots
                .iter()
                .filter_map(Weak::upgrade)
                .any(|s| s.fact.id == slot.fact.id)
        {
            return Err(Error::Conflict("review unavailable or already open"));
        }
        slots.push(Arc::downgrade(&slot));
        Ok(Waiting { client, request })
    }
}
impl Approvals {
    fn check(&self) -> Result<()> {
        if let Some(a) = &self.access {
            a.check()?
        }
        Ok(())
    }
    pub async fn pending(&self) -> Result<Page> {
        let client = self.clone();
        aw_store_api::blocking(move || {
            client.check()?;
            let slots = client.owner.slots()?;
            for slot in &slots {
                (slot.check)()?;
            }
            let mut c = client.owner.handle.execution_connection()?;
            let tx = db(c.transaction())?;
            let mut page = Vec::new();
            for slot in slots {
                if Receipt::of(&client.owner.check(&tx, &slot)?)? == Receipt::Pending {
                    page.push(Request(slot))
                }
            }
            db(tx.commit())?;
            drop(c);
            client.check()?;
            Ok(Page(page))
        })
        .await
    }
    pub async fn receipt(&self, request: &Request) -> Result<Receipt> {
        self.vote(request, None).await
    }
    pub async fn decide(
        &self,
        request: &Request,
        decision: ApprovalDecision,
        key: &str,
    ) -> Result<Receipt> {
        if key != request.decision_key() {
            return Err(Error::Denied("wrong original decision key"));
        }
        self.vote(request, Some(decision)).await
    }
    async fn vote(&self, request: &Request, decision: Option<ApprovalDecision>) -> Result<Receipt> {
        if !request.0.owner.ptr_eq(&Arc::downgrade(&self.owner)) {
            return Err(Error::Denied("wrong review binding"));
        }
        let client = self.clone();
        let slot = request.0.clone();
        aw_store_api::blocking(move || {
            client.check()?;
            (slot.check)()?;
            let handle = &client.owner.handle;
            let mut c = handle.execution_connection()?;
            let tx = db(c.transaction_with_behavior(if decision.is_some() {
                TransactionBehavior::Immediate
            } else {
                TransactionBehavior::Deferred
            }))?;
            let current = client.owner.check(&tx, &slot)?;
            let fact = if let Some(decision) = decision {
                let approve = decision == ApprovalDecision::ApproveOnce;
                let fact = SessionStore::decide_in(
                    tx,
                    handle.actor(),
                    handle.session_id(),
                    &current.id,
                    approve,
                    true,
                )?;
                slot.wake.notify_one();
                fact
            } else {
                db(tx.commit())?;
                current
            };
            drop(c);
            client.check()?;
            Receipt::of(&fact)
        })
        .await
    }
}

/// This live lease belongs to the original executor, not to the UI.
pub struct Waiting {
    client: Approvals,
    request: Request,
}
impl Drop for Waiting {
    fn drop(&mut self) {
        self.request
            .0
            .retired
            .store(true, std::sync::atomic::Ordering::Release)
    }
}
impl Waiting {
    /// A vote isn't authority to dispatch. Still consume the original
    /// admission once under the revalidated Tool and authority binding.
    pub async fn wait(self) -> Result<Receipt> {
        let slot = &self.request.0;
        loop {
            let notified = slot.wake.notified();
            if slot.stop.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let receipt = self.client.receipt(&self.request).await?;
            if slot.stop.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if receipt != Receipt::Pending {
                return Ok(receipt);
            }
            let remaining = self
                .request
                .expires_at()
                .saturating_sub(now())
                .clamp(0, 2_000_000);
            tokio::select! {
                biased;
                ()=slot.stop.cancelled()=>return Err(Error::Cancelled),
                ()=notified=>{},
                ()=tokio::time::sleep(std::time::Duration::from_micros(remaining as u64))=>{}
            }
        }
    }
}
