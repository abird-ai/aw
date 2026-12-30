//! Owner-driven funding events for one paused opening. No transport, secret
//! resolution, polling, claim or inference. Only the Store can schedule a retry.
use crate::{
    config::{destination_fingerprint, Profile},
    provider::{FundingObservation, FundingReply},
    AccountOwner, BillingOwner, CredentialCustody, Error, ProviderSelection, Result,
};
use aw_store::{ChatBudgetOwner, DurableOperation, RecoveryHint, SessionHandle};
use std::{
    num::NonZeroU64,
    time::{SystemTime, UNIX_EPOCH},
};

/// Trusted execution-owner evidence, never client or model input. Capture the
/// original binding at invocation; independently attest each authorized GET.
#[derive(Clone, Copy)]
pub struct FundingSource<'a> {
    pub selection: &'a ProviderSelection,
    pub profile: &'a Profile,
    /// Non-secret, never-reused owner identity for the actual external account
    /// and continuous read authorization. Not an AW account name, key reference
    /// or destination. If continuity cannot be proven, disarm instead.
    pub account_epoch: NonZeroU64,
}

impl FundingSource<'_> {
    fn check_account(&self, handle: &SessionHandle) -> Result<()> {
        let id = self.selection.identity();
        if !self.profile.model_allowed(&id.model) {
            return Err(Error::Denied("provider model no longer permitted"));
        }
        // A transient registry lease cannot attest a persisted server grant.
        if let AccountOwner::Server(owner) = &id.account_owner {
            self.selection.revalidate()?;
            let account = handle.store().provider_account_for_use(
                &id.actor,
                &id.account_id,
                &id.model,
                &self.profile.base_url,
                &id.inference_executor,
            )?;
            if account.provider_kind != self.profile.kind.account_kind()
                || account.account_owner != *owner
                || id.payer != BillingOwner::Shared(account.payer)
                || id.credential_custody != CredentialCustody::Server(account.executor_id)
                || account.secret_version.is_none()
                || id.credential_version != account.secret_version
            {
                return Err(Error::Denied("provider account binding changed"));
            }
        }
        Ok(())
    }
}

/// Opt in for one exact credit hint. At most one decoded reading is retained.
/// Serialize delivery with Stop and external grant changes; drop or disarm on
/// either. After scheduling, use the ordinary Store Stop for the pending retry.
pub struct FundingMonitor<'a> {
    owner: Option<&'a ChatBudgetOwner>,
    hint: &'a RecoveryHint,
    selection: &'a ProviderSelection,
    account_epoch: NonZeroU64,
    destination: String,
    last: Option<FundingObservation>,
}

impl<'a> FundingMonitor<'a> {
    /// Check local Store metadata. Does not confer permission to read an account.
    pub fn arm(
        owner: &'a ChatBudgetOwner,
        handle: &SessionHandle,
        hint: &'a RecoveryHint,
        original: FundingSource<'a>,
    ) -> Result<Self> {
        if original.profile.funding_endpoint().is_none() {
            return Err(Error::Denied("unsupported provider funding destination"));
        }
        let destination = destination_fingerprint(original.profile)?;
        owner.check_provider_credit_hold(handle, hint, original.selection, &destination)?;
        original.check_account(handle)?;
        Ok(Self {
            owner: Some(owner),
            hint,
            selection: original.selection,
            account_epoch: original.account_epoch,
            destination,
            last: None,
        })
    }

    pub fn disarm(&mut self) {
        self.owner = None;
        self.last = None;
    }

    /// Submit one fresh, independently authorized reply with the current journal
    /// ceilings. Rechecks local hold and account metadata. `None` means no
    /// transition. Errors and scheduling disarm this monitor. The returned
    /// operation is owner-private, not a dispatch permit.
    pub fn observe(
        &mut self,
        handle: &SessionHandle,
        hint_id: &str,
        source: FundingSource<'_>,
        reply: FundingReply<'_>,
    ) -> Result<Option<DurableOperation>> {
        let owner = self
            .owner
            .take()
            .ok_or(Error::Conflict("funding monitor disarmed"))?;
        let last = self.last.take();
        if hint_id != self.hint.id
            || source.account_epoch != self.account_epoch
            || !source.selection.same_selection(self.selection)
        {
            return Err(Error::Denied("funding event binding changed"));
        }
        let reading = source
            .profile
            .funding_observation(reply)
            .ok_or(Error::Denied("unverified provider funding reply"))?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|time| i64::try_from(time.as_micros()).ok())
            .ok_or(Error::Conflict("funding observation clock unavailable"))?;
        if reading.destination_fingerprint() != self.destination
            || reading.observed_at_us() < self.hint.created_at
            || !reading.is_fresh_at(now)
            || last
                .as_ref()
                .is_some_and(|prior| prior.observed_at_us() >= reading.observed_at_us())
        {
            return Err(Error::Denied("mismatched or stale funding observation"));
        }
        source.check_account(handle)?;
        if let Some(before) = last.filter(|prior| prior.replenished_by(&reading, now)) {
            return owner
                .provider_replenished(
                    handle,
                    self.hint,
                    self.selection,
                    before.observed_at_us(),
                    reading.observed_at_us(),
                )
                .map(Some);
        }
        owner.check_provider_credit_hold(handle, self.hint, self.selection, &self.destination)?;
        self.last = Some(reading);
        self.owner = Some(owner);
        Ok(None)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{
        budget::{ChatBudget, ChatLimit, ChatScope, Period},
        config::Preset,
        error::ProviderLimit,
        retry::Restart,
        Agent, AgentOptions, ProviderAccounts,
    };
    use aw_agent_core::{CompletionFuture, DeltaSink, Message, Provider};
    use aw_store::{
        ChatSpend, RetryCeilings, RetryMode, RetryPolicy, SessionBinding, SessionStore,
    };
    use std::{future::pending, sync::Arc, time::Duration};

    const FLOOR: i64 = 4_102_444_800_000_000;
    const EMPTY: &[u8] = br#"{"data":{"total_credits":10,"total_usage":10}}"#;
    const PAID: &[u8] = br#"{"data":{"total_credits":15,"total_usage":10}}"#;

    struct OutOfCredit;
    impl Provider for OutOfCredit {
        fn stream<'a>(
            &'a self,
            _: &'a [Message],
            _: &'a str,
            _: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async {
                Err(Error::http_with_limit(
                    402,
                    ProviderLimit::Credit,
                    Some(UNIX_EPOCH + Duration::from_micros(FLOOR as u64)),
                ))
            })
        }
    }

    struct Hold {
        handle: SessionHandle,
        owner: ChatBudgetOwner,
        hint: RecoveryHint,
        selection: ProviderSelection,
        accounts: ProviderAccounts,
        profile: Profile,
    }

    impl Hold {
        async fn new(path: &std::path::Path) -> Result<Self> {
            let store = SessionStore::open(path)?;
            let rules = [ChatBudget {
                scope: ChatScope::Session,
                limit: ChatLimit::UsdMicros(100),
                period: Period::Total,
                default: false,
                id: None,
                workspace: None,
            }];
            assert!(store.install_chat_budgets(&rules).is_err());
            let owner = store.install_bounded_chat_budgets(
                &rules,
                ChatSpend {
                    usd_micros: Some(60),
                    tokens: None,
                },
            )?;
            let mut profile = Preset::named("openrouter").unwrap().profile();
            profile.model = Some("m".into());
            let mut agent = agent()?;
            let selection = agent.default_selection()?;
            let actor = agent.actor().clone();
            let (session, branch) = store.create(
                &actor,
                "credit",
                SessionBinding {
                    working_directory: path.into(),
                    tool_root: path.into(),
                    system_prompt: String::new(),
                    profile_hint: "fixture".into(),
                    model_hint: "m".into(),
                    destination_fingerprint: destination_fingerprint(&profile)?,
                },
            )?;
            let (view, handle) = store.activate(&actor, &session.id, &branch.id)?;
            handle.configure_next_retry(RetryPolicy {
                mode: RetryMode::Autonomous,
                restart: Restart::RetryLast,
                retry_unknown: true,
                ..Default::default()
            })?;
            agent.load_history(view.history, Some(Arc::new(handle.clone())))?;
            agent.prompt("opening", pending(), |_| Ok(())).await?;
            let hint = store.recovery_hints(&actor, Some(&session.id))?.remove(0);
            Ok(Self {
                handle,
                owner,
                hint,
                selection,
                accounts: agent.provider_accounts(),
                profile,
            })
        }

        fn source(&self) -> FundingSource<'_> {
            FundingSource {
                selection: &self.selection,
                profile: &self.profile,
                account_epoch: NonZeroU64::MIN,
            }
        }

        fn reply(&self, body: &'static [u8], offset: i64) -> FundingReply<'static> {
            FundingReply {
                method: "GET",
                url: "https://openrouter.ai/api/v1/credits",
                status: 200,
                body,
                observed_at_us: self.hint.created_at + offset,
            }
        }

        fn depleted(&self) -> Result<FundingMonitor<'_>> {
            let mut monitor =
                FundingMonitor::arm(&self.owner, &self.handle, &self.hint, self.source())?;
            for (body, offset) in [(PAID, 0), (EMPTY, 1)] {
                assert!(monitor
                    .observe(
                        &self.handle,
                        &self.hint.id,
                        self.source(),
                        self.reply(body, offset),
                    )?
                    .is_none());
            }
            Ok(monitor)
        }
    }

    fn agent() -> Result<Agent> {
        Agent::builder(Arc::new(OutOfCredit), AgentOptions::new("fixture", "m")).build()
    }

    #[tokio::test]
    async fn replenishment_keeps_unknown_spend_and_provider_floor() -> Result<()> {
        let dir = crate::test_support::temp_dir("funding");
        let hold = Hold::new(&dir).await?;
        let handle = &hold.handle;
        let mut monitor = hold.depleted()?;
        let mut late = hold.depleted()?;
        let paid = hold.reply(PAID, 2);
        let observe = |watch: &mut FundingMonitor<'_>| {
            watch.observe(handle, &hold.hint.id, hold.source(), paid)
        };
        let scheduled = observe(&mut monitor)?.unwrap();
        assert_eq!(scheduled.next_retry_at, Some(FLOOR));
        assert_eq!((scheduled.attempts, scheduled.unknown_attempts), (1, 1));
        assert!(observe(&mut monitor).is_err());
        assert_eq!(hold.owner.status(handle)?.balances[0].held, 60);
        assert!(handle.claim_pending_retry(1, "early", FLOOR - 1)?.is_none());
        assert!(matches!(
            handle.claim_pending_retry(1, "due", FLOOR),
            Err(Error::Limit(_))
        ));
        handle.stop_pending_retry(1)?;
        assert!(observe(&mut late).is_err());
        assert!(handle.pending_head_retry()?.is_none());
        drop(hold);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[tokio::test]
    async fn changed_binding_or_authority_cannot_complete_a_pair() -> Result<()> {
        let dir = crate::test_support::temp_dir("funding-fences");
        let hold = Hold::new(&dir).await?;
        let handle = &hold.handle;
        let source = hold.source();
        let id = &hold.hint.id;
        let paid = hold.reply(PAID, 2);
        let mut moved = hold.profile.clone();
        moved.api_key_env = None;
        let changed = FundingSource {
            profile: &moved,
            ..source
        };
        assert!(FundingMonitor::arm(&hold.owner, handle, &hold.hint, changed).is_err());
        let replacement = agent()?.default_selection()?;
        assert_eq!(replacement.identity(), hold.selection.identity());
        for other in [
            changed,
            FundingSource {
                selection: &replacement,
                ..source
            },
            FundingSource {
                account_epoch: NonZeroU64::new(2).unwrap(),
                ..source
            },
        ] {
            let mut watch = hold.depleted()?;
            assert!(watch.observe(handle, id, other, paid).is_err());
            assert!(watch.observe(handle, id, source, paid).is_err());
        }
        assert!(hold
            .depleted()?
            .observe(handle, "other", source, paid)
            .is_err());
        let mut stale = FundingMonitor::arm(&hold.owner, handle, &hold.hint, source)?;
        assert!(stale
            .observe(handle, id, source, hold.reply(EMPTY, -1))
            .is_err());
        let mut stopped = hold.depleted()?;
        stopped.disarm();
        assert!(stopped.observe(handle, id, source, paid).is_err());
        let disabled = handle.clone().with_retry_ceilings(RetryCeilings {
            autonomous: Some(false),
            ..Default::default()
        })?;
        assert!(hold
            .depleted()?
            .observe(&disabled, id, source, paid)
            .is_err());
        let mut revoked = hold.depleted()?;
        hold.accounts
            .revoke(&hold.selection.identity().account_id)?;
        assert!(revoked.observe(handle, id, source, paid).is_err());
        assert!(handle.pending_head_retry()?.is_none());
        drop(disabled);
        drop(hold);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
