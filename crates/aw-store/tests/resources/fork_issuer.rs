use aw_agent_core::{
    AccountDescriptor, CompletionFuture, DeltaSink, Error, InvocationIdentity, Message, Provider,
    ProviderAccounts, ProviderSelection, Result,
};
use aw_store::sponsored_fork::{
    Attempt, BudgetIssuer, BudgetName, ChargeEvidence, Offer, OnwardTerms,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum Exercise {
    Journal,
    Reply,
    LostReply,
    BeforeDispatch,
    Withdraw,
    Onward(Hop),
}
#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum Hop {
    Run,
    ExportDenied,
    AcceptanceDenied,
    BroaderTerms,
    ParentRevoked,
    GrantRevoked,
    ParentCancelled,
    ParentCompleted,
    Withdraw,
}
pub(super) const PARENT_TERMS: &[u8] = b"period=June;max_credits=20;until=Friday;onward=one";
pub(super) const TERMINAL_TERMS: &[u8] = b"period=June;max_credits=1;until=Thursday;onward=none";

pub(super) fn provider(
    identity: &InvocationIdentity,
    issuer: Arc<TestBudget>,
    exercise: Exercise,
) -> (ProviderAccounts, ProviderSelection) {
    struct NoNetwork(Arc<TestBudget>, Exercise);
    impl Provider for NoNetwork {
        fn stream<'a>(
            &'a self,
            _: &'a [Message],
            _: &'a str,
            sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async move {
                assert!(
                    self.0.state() == Some(Slot::Held),
                    "model call before reservation"
                );
                assert!(!self.0.called.swap(true, Ordering::AcqRel), "model replay");
                match self.1 {
                    Exercise::Journal | Exercise::Withdraw => panic!("unexpected provider call"),
                    Exercise::LostReply => return Err(Error::Protocol("response lost")),
                    Exercise::BeforeDispatch => {
                        return Err(Error::BeforeDispatch("adapter refused"))
                    }
                    Exercise::Reply | Exercise::Onward(Hop::Run | Hop::ParentCompleted) => {
                        sink("funded review")?
                    }
                    Exercise::Onward(_) => panic!("refused onward provider call"),
                }
                Ok(aw_agent_core::CompletionMeta {
                    finish_reason: "stop".into(),
                    usage: aw_agent_core::Usage {
                        input_tokens: Some(3),
                        output_tokens: Some(2),
                    },
                })
            })
        }
    }
    let accounts = ProviderAccounts::new(&identity.inference_executor).unwrap();
    accounts
        .register(
            AccountDescriptor {
                id: identity.account_id.clone(),
                owner: identity.account_owner.clone(),
                payer: identity.payer.clone(),
                credential_custody: identity.credential_custody.clone(),
                credential_version: identity.credential_version,
                inference_executor: identity.inference_executor.clone(),
                allowed_models: [identity.model.clone()].into(),
                grants: [identity.actor.clone()].into(),
                shared_with_all_authenticated: false,
            },
            Arc::new(NoNetwork(issuer, exercise)),
        )
        .unwrap();
    let selected = accounts.select_exact(&identity.actor, identity).unwrap();
    (accounts, selected)
}

// Fixed test tariff: one unit per response. No product billing backend.
pub(super) struct TestBudget {
    name: (String, String, String),
    terms: (u64, [u8; 32]),
    pub(super) remaining_at_start: usize,
    pub(super) after_reserve: Option<Box<dyn Fn() + Send + Sync>>,
    pub(super) expired: AtomicBool,
    book: Mutex<Book>,
    pub(super) called: AtomicBool,
}
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Slot {
    Held,
    Charged,
    Released,
}
#[derive(Default)]
struct Book {
    onward: Option<[u8; 32]>,
    attempts: std::collections::HashMap<(String, String, u32), Reservation>,
}
struct Reservation {
    invocation_id: String,
    digest: [u8; 32],
    slot: Slot,
}

impl TestBudget {
    pub(super) fn state(&self) -> Option<Slot> {
        let book = self.book.lock().unwrap();
        let attempts = &book.attempts;
        assert!(
            attempts.len() <= 1,
            "these cases expect at most one original reservation"
        );
        attempts.values().next().map(|a| a.slot)
    }

    pub(super) fn new(offer: &Offer<'_>) -> Self {
        Self {
            name: (
                offer.source.authority_store_id.into(),
                offer.source.domain_id.into(),
                offer.budget_id.into(),
            ),
            terms: (offer.terms_revision, offer.terms_sha256),
            remaining_at_start: 1,
            after_reserve: None,
            expired: AtomicBool::new(false),
            book: Mutex::default(),
            called: AtomicBool::new(false),
        }
    }
    pub(super) fn set_terminal(&self, scope: Option<[u8; 32]>) {
        self.book.lock().unwrap().onward = scope;
    }
    fn check_grant(&self, terms: &OnwardTerms<'_>, book: &Book) -> Result<()> {
        use sha2::{Digest, Sha256};
        // Fixed tariff: one unit per response. Only this same-period, smaller, earlier terminal grant exists.
        if self.expired.load(Ordering::Acquire)
            || book.onward != Some(terms.commitment()?)
            || terms.parent.terms_sha256 != <[u8; 32]>::from(Sha256::digest(PARENT_TERMS))
            || terms.grant.terms_sha256 != <[u8; 32]>::from(Sha256::digest(TERMINAL_TERMS))
        {
            return Err(Error::Denied("issuer has no matching terminal grant"));
        }
        Ok(())
    }
    fn hold(
        &self,
        offer: &Offer<'_>,
        a: &Attempt<'_>,
        terminal: Option<&OnwardTerms<'_>>,
    ) -> Result<()> {
        let mut book = self.book.lock().unwrap();
        if let Some(terms) = terminal {
            self.check_grant(terms, &book)?;
        }
        let attempts = &mut book.attempts;
        if self.expired.load(Ordering::Acquire)
            || self.terms != (offer.terms_revision, offer.terms_sha256)
        {
            return Err(Error::Denied("issuer terms unavailable"));
        }
        let key = (a.destination_store.into(), a.run.into(), a.ordinal);
        if attempts.contains_key(&key) {
            return Err(Error::Conflict("attempt already reserved"));
        }
        let used = attempts.values().filter(|held| held.slot != Slot::Released);
        if terminal.is_some() && used.clone().any(|held| held.digest == *a.offer_sha256) {
            return Err(Error::Limit("terminal grant exhausted"));
        }
        if used.count() >= self.remaining_at_start {
            return Err(Error::Limit("issuer shared budget exhausted"));
        }
        attempts.insert(
            key,
            Reservation {
                invocation_id: a.invocation_id.into(),
                digest: *a.offer_sha256,
                slot: Slot::Held,
            },
        );
        drop(book);
        if let Some(f) = &self.after_reserve {
            f();
        }
        Ok(())
    }
}
impl BudgetIssuer for TestBudget {
    fn name(&self) -> BudgetName<'_> {
        BudgetName {
            authority_store_id: &self.name.0,
            domain_id: &self.name.1,
            budget_id: &self.name.2,
        }
    }
    fn reserve(&self, offer: &Offer<'_>, a: &Attempt<'_>) -> Result<()> {
        self.hold(offer, a, None)
    }
    fn authorize_onward(&self, terms: &OnwardTerms<'_>) -> Result<()> {
        self.check_grant(terms, &self.book.lock().unwrap())
    }
    fn reserve_onward(&self, terms: &OnwardTerms<'_>, a: &Attempt<'_>) -> Result<()> {
        assert_eq!(terms.commitment()?, *a.offer_sha256);
        self.hold(&terms.parent, a, Some(terms))
    }
    fn settle(&self, a: &Attempt<'_>, evidence: ChargeEvidence<'_>) -> Result<()> {
        let mut book = self.book.lock().unwrap();
        let held = book
            .attempts
            .get_mut(&(a.destination_store.into(), a.run.into(), a.ordinal))
            .expect("original hold");
        assert_eq!(
            (held.invocation_id.as_str(), &held.digest),
            (a.invocation_id, a.offer_sha256)
        );
        let settled = match evidence {
            ChargeEvidence::NotDispatched => Slot::Released,
            ChargeEvidence::Response { usage, verified } => {
                assert!(!verified);
                assert_eq!(
                    (usage.input_tokens, usage.output_tokens),
                    (Some(3), Some(2))
                );
                Slot::Charged
            }
        };
        assert!(held.slot == Slot::Held || held.slot == settled);
        held.slot = settled;
        Ok(())
    }
}

pub(super) struct Recipient {
    controller: aw_agent_core::control::AgentSessionController,
    actor: aw_agent_kernel::actor::ActorKey,
}
impl Recipient {
    pub(super) fn new(owner: &aw_agent_core::PrincipalId, child: &str, epoch: u64) -> Self {
        use aw_agent_core::{
            control::AgentSessionController,
            runtime::{HostRuntime, SessionBinding},
        };
        use aw_agent_kernel::{
            actor::RuntimeKey,
            envelope::{Access, Budget, EnvelopeSpec, Network},
        };
        let key = RuntimeKey {
            id: 77.try_into().unwrap(),
            generation: 1.try_into().unwrap(),
        };
        let epoch = Some(epoch.try_into().unwrap());
        let mut runtime = HostRuntime::new(owner.clone(), "local", key, 4, 2).unwrap();
        let actor = runtime
            .bind_agent(
                owner,
                SessionBinding::from_trusted_host(child, epoch).unwrap(),
                None,
                EnvelopeSpec {
                    actor: owner.as_str().into(),
                    site: "local".into(),
                    revision: 1,
                    access: Access::ReadWrite,
                    network: Network::Deny,
                    process: false,
                    tty: false,
                    microphone: false,
                    speaker: false,
                    grants: vec![],
                    budget: Budget {
                        max_model_rounds: 8,
                        max_tool_calls: 128,
                        max_children: 0,
                        max_depth: 0,
                        max_output_bytes: 524288,
                    },
                },
                "peer-child",
            )
            .unwrap();
        Self {
            controller: AgentSessionController::new(
                Arc::new(Mutex::new(runtime)),
                owner.clone(),
                actor,
                epoch,
            )
            .unwrap(),
            actor,
        }
    }
    pub(super) fn label(&self) -> String {
        let a = self.actor;
        format!(
            "r{}g{}a{}g{}",
            a.runtime.id, a.runtime.generation, a.id, a.generation
        )
    }
    pub(super) async fn drive(
        &self,
        owner: &aw_agent_core::PrincipalId,
        input: &aw_store::ActorInputAdmission,
        selection: &ProviderSelection,
        store: &aw_store::SessionStore,
        funding: Arc<aw_store::sponsored_fork::Funding>,
    ) -> Result<aw_agent_core::Turn> {
        use aw_agent_core::{runtime::Delivery, Agent, AgentOptions};
        use aw_agent_kernel::message::{ActorMessage, ContentType, Kind, TurnTarget};
        use aw_store::InputAdmissionState as State;
        let (view, journal) = store
            .activate(owner, &input.session_id, &input.branch_id)
            .unwrap();
        let mut agent = Agent::builder_for_explicit_selection(
            owner.clone(),
            selection.clone(),
            AgentOptions::new(
                &selection.identity().account_id,
                &selection.identity().model,
            ),
        )
        .build()
        .unwrap();
        agent
            .load_history(
                view.history,
                Some(Arc::new(
                    journal.with_sponsored_funding(funding.clone()).unwrap(),
                )),
            )
            .unwrap();
        let message = ActorMessage {
            id: input.message_id,
            from: self.actor,
            to: self.actor,
            kind: Kind::Input,
            priority: 0,
            turn: TurnTarget::Exact(1),
            source_sequence: input.message_id,
            payload: "review task".into(),
            content_type: ContentType::Text,
        };
        assert!(matches!(
            self.controller
                .send_with_authority(
                    message,
                    1,
                    input
                        .participant
                        .as_ref()
                        .unwrap()
                        .authority_segment_evidence()
                        .unwrap()
                )
                .unwrap(),
            Delivery::Queued(_)
        ));
        funding.advance(State::Prepared).unwrap();
        self.controller
            .run_once_verified_selected(
                &mut agent,
                selection,
                &|claimed, turn| {
                    assert_eq!(turn, input.turn_id);
                    assert_eq!(claimed.id, input.message_id);
                    assert_eq!(claimed.from, self.actor);
                    assert_eq!(claimed.to, self.actor);
                    assert_eq!(input.sender, self.label());
                    assert_eq!(input.target, self.label());
                    funding.advance(State::Accepted).map(|_| ())
                },
                |_| Ok(()),
            )
            .await?
            .ok_or(Error::Conflict("expected a claimed Input"))
    }
}
