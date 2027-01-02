//! Store-owner cut: R2 selection committed, R1 invocation not settled, no native install.
#![cfg(unix)]

#[path = "support/temp.rs"]
mod temp;

use aw_agent_core::{
    AccountOwner, BillingOwner, CredentialCustody, Error, HarnessExecutionPin, InvocationIdentity,
    InvocationStart, PrincipalId, TurnJournal, TurnStart,
};
use aw_control::{
    ActivateHarnessRequest, AgentRef, ComponentBinding, ComponentRef, ComponentRole,
    HarnessActivationBoundary, HarnessActivationReceipt, HarnessDefinition, HarnessLimits,
};
use aw_store_api::SessionBackend as _;
use aw_store_sqlite::{
    HarnessActivationCommit, HarnessActivationStart, HarnessBinding, HostOperationReceipt,
    SessionBinding, SessionStore, TurnStatus,
};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::Path,
    process::{self, Command},
    thread,
    time::{Duration, Instant},
};

const CHILD_ROOT: &str = "AW_TEST_INTERRUPTED_HARNESS_OWNER";
const CUT_EXIT: i32 = 73;
const KEY: &str = "select-r2";

fn definition(instruction: &str) -> HarnessDefinition {
    let [context, strategy, route, toolset] = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "fixture.native".into(),
        id: "default".into(),
        revision: "v1".into(),
        contract_version: 1,
    });
    HarnessDefinition {
        definition_schema: 1,
        tools: None,
        name: "activation interruption".into(),
        instructions: vec![instruction.into()],
        components: [&context, &strategy, &route, &toolset]
            .map(|component| ComponentBinding {
                component: component.clone(),
                dependencies: vec![],
            })
            .into(),
        context,
        strategy,
        route,
        toolset,
        limits: HarnessLimits {
            max_model_rounds: 1,
            max_tool_calls: 0,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 1024,
        },
        settings: Default::default(),
        hooks: None,
    }
}

fn start(actor: &PrincipalId, turn_id: u64) -> TurnStart {
    TurnStart {
        turn_id,
        prompt: "original input".into(),
        identity: InvocationIdentity {
            actor: actor.clone(),
            account_id: "fixture-account".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture-local".into()),
            credential_version: None,
            inference_executor: "fixture-local".into(),
            model: "model".into(),
            grant_revision: 1,
        },
    }
}

fn pin(binding: HarnessBinding) -> HarnessExecutionPin {
    HarnessExecutionPin {
        revision: binding.revision,
        digest: binding.digest,
        binding_revision: binding.binding_revision,
    }
}

// Only expected values cross the process boundary, never handles or Store state.
#[derive(Serialize, Deserialize)]
struct Cut {
    incarnation: String,
    run: String,
    r1: HarnessExecutionPin,
    request: ActivateHarnessRequest,
    receipt: HarnessActivationReceipt,
}

fn assert_one_unsettled_call(store: &SessionStore, actor: &PrincipalId, session: &str) {
    let usage = store.usage(actor, session).unwrap();
    assert_eq!(
        (usage.model_calls, usage.calls_without_complete_usage),
        (1, 1)
    );
    assert_eq!((usage.input_tokens, usage.output_tokens), (None, None));
}

async fn interrupt_owner(root: &Path, actor: &PrincipalId) -> ! {
    let store = SessionStore::open(&root.join("store")).unwrap();
    let (session, branch) = store
        .create(
            actor,
            "interruption",
            SessionBinding {
                working_directory: root.into(),
                tool_root: root.into(),
                system_prompt: String::new(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let id = store.agent_binding(actor, &session.id, &branch.id).unwrap();
    let target = format!(
        "/d:{}/i:{}/p:{}/a:{}",
        id.domain_handle, id.identity_handle, id.project_handle, id.agent_handle
    );
    let prepare = |key| {
        store
            .host_harness_prepare(actor, &target, key, definition(key))
            .unwrap()
    };
    let first = prepare("r1");
    let second = prepare("r2");
    let r1 = pin(store
        .host_harness_bind_native(
            actor,
            &target,
            &target,
            first.revision.as_str(),
            &first.digest,
        )
        .unwrap());
    assert_eq!(r1.binding_revision, 1);
    assert_eq!(r1.revision, first.revision.as_str());
    assert_eq!(r1.digest, first.digest);
    assert_ne!(first.revision, second.revision);
    assert_ne!(first.digest, second.digest);
    let (_, journal) = store.activate(actor, &session.id, &branch.id).unwrap();
    let turn = start(actor, 1);
    journal
        .begin(aw_agent_core::TurnAdmission::from(turn.clone()).with_harness(Some(r1.clone())))
        .await
        .unwrap();
    journal
        .start_invocation(1, InvocationStart::new(1, turn.identity, None).unwrap())
        .await
        .unwrap()
        .require_commit()
        .unwrap();

    let request = ActivateHarnessRequest {
        agent_ref: AgentRef::new(&target).unwrap(),
        revision: second.revision,
        expected_binding: 1.into(),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let HarnessActivationStart::Prepared(change) = store
        .host_harness_activate_prepare(actor, &target, KEY, &request)
        .unwrap()
    else {
        panic!("expected new R2 selection")
    };
    let HarnessActivationCommit::Applied(receipt) = change.commit().unwrap() else {
        panic!("R2 selection must commit")
    };
    receipt.validate_for(&request).unwrap();
    assert_eq!(receipt.binding.digest, second.digest);
    let active = store
        .agent_turn_get(actor, &target, &format!("{target}/t:1"))
        .unwrap()
        .unwrap();
    assert_eq!(active.status, TurnStatus::Running);
    assert!(active.result.is_none());
    assert_one_unsettled_call(&store, actor, &session.id);
    let cut = Cut {
        incarnation: store.local_process_info().unwrap().process_id,
        run: journal.branch().unwrap().active_run.unwrap(),
        r1,
        request,
        receipt,
    };
    fs::write(root.join("cut.json"), serde_json::to_vec(&cut).unwrap()).unwrap();
    // Do not unwind the journal, finish R1, or install R2. The next Store owner
    // must recover using the committed transactions and the released OS lock.
    process::exit(CUT_EXIT);
}

#[tokio::test]
async fn committed_selection_survives_interrupted_invocation() {
    let actor = PrincipalId::new("internal:fixture:interrupted-owner").unwrap();
    if let Some(root) = env::var_os(CHILD_ROOT) {
        interrupt_owner(Path::new(&root), &actor).await;
    }
    let temp = temp::Temp::new();
    let mut child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "committed_selection_survives_interrupted_invocation",
            "--nocapture",
        ])
        .env(CHILD_ROOT, &temp.0)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.code(), Some(CUT_EXIT), "writer missed the cut");
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            child.wait().unwrap();
            panic!("writer timed out before the cut");
        }
        thread::sleep(Duration::from_millis(20));
    }

    let cut: Cut = serde_json::from_slice(&fs::read(temp.0.join("cut.json")).unwrap()).unwrap();
    let store = SessionStore::open(&temp.0.join("store")).unwrap();
    assert_ne!(
        store.local_process_info().unwrap().process_id,
        cut.incarnation
    );
    let target = cut.request.agent_ref.as_str();
    // Read both owners before asking for replay: the key must not be needed
    // to repair a lost selection or to reconstruct the historical Turn pin.
    let turn_ref = format!("{target}/t:1");
    let assert_pins = || {
        let actual = store
            .host_harness_for_turn(&actor, target, &turn_ref)
            .unwrap()
            .unwrap();
        assert_eq!(actual.agent_ref, target);
        assert_eq!(pin(actual), cut.r1);
        let desired = store
            .host_harness_binding(&actor, target, target)
            .unwrap()
            .unwrap();
        assert_eq!(desired.agent_ref, target);
        assert_eq!(desired.revision, cut.request.revision.as_str());
        assert_eq!(desired.digest, cut.receipt.binding.digest);
        assert_eq!(desired.binding_revision, 2);
    };
    assert_pins();
    assert_eq!(
        store.host_operation_get(&actor, target, KEY).unwrap(),
        Some(HostOperationReceipt::HarnessActivate(cut.receipt.clone()))
    );
    let HarnessActivationStart::Replay(replayed) = store
        .host_harness_activate_prepare(&actor, target, KEY, &cut.request)
        .unwrap()
    else {
        panic!("same key must recover its receipt, not stage a new selection")
    };
    assert_eq!(replayed, cut.receipt);
    assert_pins();

    let execution = store.agent_execution_binding(&actor, target).unwrap();
    let session = execution.session_id();
    let (view, journal) = store
        .activate(&actor, session, execution.branch_id())
        .unwrap();
    assert_eq!(view.session.next_turn, 2);
    let next = start(&actor, 2);
    // Receipt replay confers no installation: ordinary admission still refuses
    // both the unbound fallback and the stale native preparation.
    assert!(matches!(
        journal.begin(next.clone().into()).await,
        Err(Error::Denied(
            "selected harness requires its exact native preparation"
        ))
    ));
    assert!(matches!(
        journal
            .begin(aw_agent_core::TurnAdmission::from(next).with_harness(Some(cut.r1)))
            .await,
        Err(Error::Conflict(
            "prepared harness differs from operation constraint"
        ))
    ));
    assert!(store
        .agent_turn_get(&actor, target, &format!("{target}/t:2"))
        .unwrap()
        .is_none());
    let turn = store
        .agent_turn_get(&actor, target, &turn_ref)
        .unwrap()
        .unwrap();
    assert_eq!(turn.status, TurnStatus::Interrupted);
    assert!(turn.provider_dispatch_unknown);
    assert!(turn.result.unwrap().answer.is_empty());
    let hints = store.recovery_hints(&actor, Some(session)).unwrap();
    let hint = hints
        .iter()
        .find(|hint| hint.actions["run_id"] == cut.run)
        .expect("original run recovery hint");
    let operation = store.durable_operation(&actor, &hint.operation_id).unwrap();
    assert_eq!(operation.state, "interrupted");
    assert_eq!((operation.attempts, operation.unknown_attempts), (1, 1));
    assert!(operation.next_retry_at.is_none());
    assert_one_unsettled_call(&store, &actor, session);
}
