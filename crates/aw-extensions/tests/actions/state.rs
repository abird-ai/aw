use super::*;
use aw_agent_core::PrincipalId;
use aw_store::{AgentExtensionState, SessionBinding, SessionStore, StateSnapshot};
use aw_store_api::SessionBackend as _;

struct StateFixture {
    store: SessionStore,
    registry: ExtensionRegistry,
    actor: PrincipalId,
    agent_ref: String,
}

impl StateFixture {
    fn bind_count(
        &self,
        extension: &str,
        revision: &str,
        schema: u32,
        contract: &str,
    ) -> aw_agent_core::Result<Arc<AgentExtensionState<u64>>> {
        let key = self.registry.register(extension, None, |e| {
            e.durable_state::<u64>("count", revision, schema, contract)
        })?;
        self.store
            .bind_agent_extension_state(&self.actor, &self.agent_ref, &self.registry.states(), &key)
            .map(Arc::new)
    }
}

fn state_fixture() -> aw_agent_core::Result<StateFixture> {
    let store = SessionStore::in_memory()?;
    let actor = PrincipalId::new("internal:fixture:state-owner")?;
    let (session, branch) = store.create(
        &actor,
        "State",
        SessionBinding {
            working_directory: "/tmp".into(),
            tool_root: "/tmp".into(),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        },
    )?;
    let agent_ref = store
        .agent_binding(&actor, &session.id, &branch.id)?
        .canonical_ref();
    Ok(StateFixture {
        store,
        registry: ExtensionRegistry::new(),
        actor,
        agent_ref,
    })
}

#[tokio::test]
async fn process_state_uses_only_the_released_agent_key_and_original_cas(
) -> aw_agent_core::Result<()> {
    use aw_extensions::ProcessInstallation;

    let mut fixture = state_fixture()?;
    let state = fixture.bind_count("demo", "native:1", 1, "counter:1")?;
    let registry = &mut fixture.registry;
    let opts = fixture_options("action", &["state_read", "state_append"]);
    let package =
        ProcessInstallation::install_actions(registry, registry.revision()?, &opts).await?;
    let handles = &package.members().callbacks.actions;
    let action = registry
        .snapshot()?
        .action(handles.iter().find(|h| h.name().id == "read").unwrap())?;
    let cancel = CancellationToken::new();
    let call = || ctx(&cancel, None);

    assert_eq!(
        action
            .invoke(call(), input("state-get"))
            .await?
            .unwrap()
            .get(),
        "denied"
    );
    for (mode, append, expected) in [
        ("state-other", true, "denied"),
        ("state-get", false, "absent"),
        ("state-append", false, "denied"),
        ("state-invalid", true, "invalid"),
        ("state-append", true, "appended"),
        ("state-get", false, "present"),
        ("state-append", true, "conflict"),
    ] {
        assert_eq!(
            action
                .invoke_with_state(call(), input(mode), &state, append)
                .await?
                .unwrap()
                .get(),
            expected
        );
    }
    assert_eq!(state.get()?, Some(StateSnapshot { seq: 1, value: 8 }));

    // The peer got the committed sequence but lost its outer Action response.
    // The Store, not the Action output, is authoritative.
    assert!(action
        .invoke_with_state(call(), input("state-lost"), &state, true)
        .await
        .is_err());
    assert!(!action.is_available());
    assert_eq!(state.get()?, Some(StateSnapshot { seq: 2, value: 9 }));
    drop(action);

    // Same package label, different ports: recovery must match the first describe.
    let rev = registry.revision()?;
    assert!(matches!(
        package
            .restart(registry, rev, &options("action"), None)
            .await,
        Err(Error::Denied(
            "Process declaration differs from host contract"
        ))
    ));
    let fresh = package.restart(registry, rev, &opts, None).await?;
    let current = registry.snapshot()?;
    assert!(handles.iter().all(|key| current.action(key).is_err()));
    assert_eq!(current.actions().count(), 2);
    drop(current);
    assert_eq!(fresh.withdraw(registry, rev + 1)?, rev + 2);
    assert_eq!(registry.snapshot()?.actions().count(), 0);
    // The independently registered State outlives both Actions. No append replay.
    assert_eq!(state.get()?, Some(StateSnapshot { seq: 2, value: 9 }));
    Ok(())
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typescript_action_uses_original_state_cas() -> aw_agent_core::Result<()> {
    let fixture = state_fixture()?;
    let state = fixture.bind_count("counter", "native:1", 1, "counter:1")?;
    let incompatible = fixture.bind_count("counter", "native:2", 2, "counter:2")?;
    let registry = &fixture.registry;
    let options = Options {
        abi: Some(3),
        processes: vec![format!("counter={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["counter=demo.1".into()],
        child_args: vec![concat!(
            "counter=",
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/process-extension-ts/counter.mts"
        )
        .into()],
        ..Default::default()
    };
    let handles = install_process_actions(registry, registry.revision()?, &options).await?;
    let action = registry.snapshot()?.action(&handles[0])?;
    let cancel = CancellationToken::new();
    let call = || ctx(&cancel, None);
    let get = || input(json!({}));
    let append = || input(json!({"seq":"0","count":8}));

    assert_eq!(
        action.invoke(call(), get()).await?,
        Err(Fault::PermissionDenied)
    );
    assert_eq!(
        action
            .invoke_with_state(call(), get(), &state, false)
            .await?
            .unwrap()
            .get(),
        "absent"
    );
    assert_eq!(
        action
            .invoke_with_state(call(), append(), &state, false)
            .await?,
        Err(Fault::PermissionDenied)
    );
    assert_eq!(
        action
            .invoke_with_state(call(), append(), &state, true)
            .await?
            .unwrap()
            .get(),
        "1"
    );
    assert_eq!(
        action
            .invoke_with_state(call(), append(), &state, true)
            .await?,
        Err(Fault::Conflict)
    );
    assert_eq!(
        action
            .invoke_with_state(call(), get(), &incompatible, false)
            .await?,
        Err(Fault::Conflict)
    );
    assert_eq!(
        action
            .invoke_with_state(call(), get(), &state, false)
            .await?
            .unwrap()
            .get(),
        "1:8"
    );
    assert_eq!(state.get()?, Some(StateSnapshot { seq: 1, value: 8 }));
    Ok(())
}
