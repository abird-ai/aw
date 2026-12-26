//! Trusted-host registration, not a transport/authentication implementation.
use aw_agent_core::*;
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, Weak},
};
struct Delegated;
impl Provider for Delegated {
    fn delegated_binding(&self) -> Option<DelegatedBinding> {
        Some(DelegatedBinding {
            account_id: "personal".into(),
            executor_id: "laptop".into(),
        })
    }
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async { Err(Error::Denied("unscoped fixture never runs")) })
    }
}
#[derive(Default)]
struct Local {
    change_on_binding: Mutex<Option<(Weak<ProviderAccounts>, bool)>>,
    replacement: Mutex<Option<ProviderSelection>>,
}
impl Provider for Local {
    fn delegated_binding(&self) -> Option<DelegatedBinding> {
        let change = self.change_on_binding.lock().unwrap().take();
        if let Some((pool, replace)) = change {
            let pool = pool.upgrade().unwrap();
            if replace {
                pool.register(descriptor(), Arc::new(Local::default()))
                    .unwrap();
                *self.replacement.lock().unwrap() =
                    Some(pool.select(&person(), "personal", "m1").unwrap());
            } else {
                pool.revoke("personal").unwrap();
            }
        }
        None
    }
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async { Ok(CompletionMeta::default()) })
    }
}
fn person() -> PrincipalId {
    PrincipalId::new("internal:test:alice").unwrap()
}
fn descriptor() -> AccountDescriptor {
    AccountDescriptor::personal("personal", person(), "laptop", ["m1".into(), "m2".into()])
}
fn build() -> Result<Agent> {
    Agent::builder(Arc::new(Delegated), AgentOptions::new("personal", "m1"))
        .delegated_account(descriptor(), person(), "owner")
        .build()
}
#[test]
fn explicit_personal_default_does_not_require_server_credentials() {
    let a = build().unwrap();
    let i = a.default_identity().unwrap();
    assert_eq!(i.actor, person());
    assert_eq!(i.payer, BillingOwner::User(person()));
    assert_eq!(i.inference_executor, "laptop");
}
#[test]
fn ordinary_registration_still_refuses_nonlocal_default() {
    assert!(
        Agent::builder(Arc::new(Delegated), AgentOptions::new("personal", "m1"))
            .account(descriptor(), person(), "owner")
            .build()
            .is_err()
    );
}
#[test]
fn local_provider_cannot_masquerade_as_device() {
    assert!(Agent::builder(
        Arc::new(Local::default()),
        AgentOptions::new("personal", "m1")
    )
    .delegated_account(descriptor(), person(), "owner")
    .build()
    .is_err());
}
#[test]
fn wrong_principal_cannot_use_personal_default() {
    assert!(
        Agent::builder(Arc::new(Delegated), AgentOptions::new("personal", "m1"))
            .delegated_account(
                descriptor(),
                PrincipalId::new("internal:test:bob").unwrap(),
                "owner"
            )
            .build()
            .is_err()
    );
}
#[test]
fn wrong_account_binding_is_denied() {
    let mut d = descriptor();
    d.id = "different".into();
    assert!(
        Agent::builder(Arc::new(Delegated), AgentOptions::new("different", "m1"))
            .delegated_account(d, person(), "owner")
            .build()
            .is_err()
    );
}
#[test]
fn delegated_set_model_only_selects_pregranted_model() {
    let mut a = build().unwrap();
    a.set_model("m2").unwrap();
    assert_eq!(a.default_identity().unwrap().model, "m2");
    assert!(a.set_model("ungranted").is_err());
    assert_eq!(a.options().model, "m2");
}
#[test]
fn delegated_set_model_keeps_existing_lease_valid() {
    let mut a = build().unwrap();
    let lease = a
        .provider_accounts()
        .select(&person(), "personal", "m1")
        .unwrap();
    a.set_model("m2").unwrap();
    assert!(lease.revalidate().is_ok());
}
#[test]
fn adding_a_model_cannot_republish_a_grant_revoked_or_replaced_during_binding() -> Result<()> {
    for replace in [false, true] {
        let provider = Arc::new(Local::default());
        let mut agent = Agent::builder(provider.clone(), AgentOptions::new("personal", "m1"))
            .account(descriptor(), person(), "laptop")
            .build()?;
        let original = agent.default_selection()?;
        let pool = Arc::new(agent.provider_accounts());
        *provider.change_on_binding.lock().unwrap() = Some((Arc::downgrade(&pool), replace));

        assert!(matches!(agent.set_model("new"), Err(Error::Denied(_))));
        assert!(provider.change_on_binding.lock().unwrap().is_none());
        assert_eq!(agent.options().model, "m1");
        assert!(original.revalidate().is_err());
        if replace {
            let replacement = provider.replacement.lock().unwrap().take().unwrap();
            assert!(replacement.same_selection(&agent.default_selection()?));
            assert!(matches!(
                pool.select(&person(), "personal", "new"),
                Err(Error::Denied(_))
            ));
        } else {
            assert!(pool.visible_accounts(&person())?.is_empty());
        }
    }
    Ok(())
}
#[test]
fn revoked_delegation_is_not_recreated_by_model_change() {
    let mut a = build().unwrap();
    a.provider_accounts().revoke("personal").unwrap();
    assert!(a.set_model("m1").is_err());
    assert!(a.default_identity().is_err());
}
#[test]
fn declared_local_model_allowlist_is_not_expanded() {
    let mut a = build().unwrap();
    assert!(a.set_model("new").is_err());
    let descriptors = a.provider_accounts().visible_accounts(&person()).unwrap();
    assert_eq!(
        descriptors[0].allowed_models,
        BTreeSet::from(["m1".into(), "m2".into()])
    );
}
