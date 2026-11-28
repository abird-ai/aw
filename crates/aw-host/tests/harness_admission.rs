#![cfg(all(feature = "harness", feature = "service", unix))]

use aw_agent_core::{
    provider::{CompletionFuture, DeltaSink, Provider},
    Agent, AgentOptions, CompletionMeta, Message, PrincipalId,
};
use aw_control::{ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits};
use aw_host::{CallContext, FrozenComponents, Service};
use aw_store::{SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use std::{
    collections::BTreeMap,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct RecordingProvider {
    prompts: Mutex<Vec<Vec<Message>>>,
}
impl Provider for RecordingProvider {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.prompts.lock().unwrap().push(messages.to_vec());
            sink("original loop result")?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                ..CompletionMeta::default()
            })
        })
    }
}

struct NativeComponents {
    _provider: Arc<RecordingProvider>,
    retired: Arc<AtomicUsize>,
}
impl Drop for NativeComponents {
    fn drop(&mut self) {
        self.retired.fetch_add(1, Ordering::Relaxed);
    }
}

fn definition() -> HarnessDefinition {
    let refs = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "fixture.native".into(),
        id: "original".into(),
        revision: "native-v1".into(),
        contract_version: 1,
    });
    HarnessDefinition {
        definition_schema: 1,
        name: "native precise assistant".into(),
        instructions: vec![
            "Be concise.".into(),
            "Preserve exact source identity.".into(),
        ],
        context: refs[0].clone(),
        strategy: refs[1].clone(),
        route: refs[2].clone(),
        toolset: refs[3].clone(),
        limits: HarnessLimits {
            max_model_rounds: 2,
            max_tool_calls: 0,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 128,
        },
        settings: BTreeMap::new(),
        components: refs
            .into_iter()
            .map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            })
            .collect(),
    }
}

fn load_agent(
    store: &SessionStore,
    caller: &PrincipalId,
    canonical: &str,
    session: &str,
    branch: &str,
    provider: Arc<RecordingProvider>,
) -> Agent {
    let mut options = AgentOptions::new("fixture", "model");
    options.system_prompt = "legacy instructions".into();
    let mut agent = Agent::builder(provider, options).build().unwrap();
    let (view, journal) = store.activate(caller, session, branch).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(store.agent_execution_binding(caller, canonical).unwrap())
        .unwrap();
    agent
}

#[tokio::test]
async fn frozen_native_candidate_drives_original_turn_and_recovers_exact_provenance() {
    let temp = Temp(std::env::temp_dir().join(format!(
        "aw-native-harness-{}-{}", std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
    )));
    std::fs::create_dir(&temp.0).unwrap();
    std::fs::set_permissions(&temp.0, std::fs::Permissions::from_mode(0o700)).unwrap();
    let store = SessionStore::open(&temp.0).unwrap();
    let caller = PrincipalId::new("local").unwrap();
    let (session, branch) = store
        .create(
            &caller,
            "native harness",
            SessionBinding {
                working_directory: temp.0.clone(),
                tool_root: temp.0.clone(),
                system_prompt: "legacy instructions".into(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let address = store
        .agent_binding(&caller, &session.id, &branch.id)
        .unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        address.domain_handle, address.identity_handle, address.project_handle
    );
    let canonical = format!("{project}/a:{}", address.agent_handle);
    let context = CallContext::from_trusted_host(&caller, &canonical, &project).unwrap();
    let service = Service::from_store(store.clone());
    let provider = Arc::new(RecordingProvider::default());
    let retired = Arc::new(AtomicUsize::new(0));
    let definition = definition();
    let installed = FrozenComponents::new(
        definition.components.clone(),
        NativeComponents {
            _provider: provider.clone(),
            retired: retired.clone(),
        },
    )
    .unwrap();
    let prepared = installed
        .prepare(definition.clone())
        .unwrap()
        .prepared
        .unwrap();
    let receipt = service
        .harnesses()
        .prepare(&context, "native-candidate", definition.clone())
        .unwrap();
    let mut agent = load_agent(
        &store,
        &caller,
        &canonical,
        &session.id,
        &branch.id,
        provider.clone(),
    );
    assert!(agent.frozen_provider_selection().unwrap().is_none());
    let original_identity = agent.default_identity().unwrap();
    assert!(service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .is_none());

    let mut unjournaled = Agent::builder(provider.clone(), AgentOptions::new("fixture", "model"))
        .build()
        .unwrap();
    unjournaled
        .bind_execution_owner(store.agent_execution_binding(&caller, &canonical).unwrap())
        .unwrap();
    assert!(service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            receipt.revision.as_str(),
            &prepared,
            &mut unjournaled,
        )
        .is_err());
    assert!(service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .is_none());

    let binding = service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            receipt.revision.as_str(),
            &prepared,
            &mut agent,
        )
        .unwrap();
    assert_eq!(binding.binding_revision, 1);
    assert_eq!(binding.revision, receipt.revision.as_str());
    assert_eq!(binding.digest, receipt.digest);
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(agent.options().max_output_bytes, 128);
    let selected = agent.frozen_provider_selection().unwrap().unwrap();
    assert_eq!(selected.identity(), &original_identity);

    // A rejected replacement leaves the actual Agent and original binding intact.
    let mut replacement = definition.clone();
    replacement.instructions = vec!["Different instructions.".into()];
    let replacement_prepared = installed
        .prepare(replacement.clone())
        .unwrap()
        .prepared
        .unwrap();
    let replacement_receipt = service
        .harnesses()
        .prepare(&context, "native-replacement", replacement)
        .unwrap();
    assert!(service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            replacement_receipt.revision.as_str(),
            &replacement_prepared,
            &mut agent,
        )
        .is_err());
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding.clone())
    );
    drop(replacement_prepared);
    drop(prepared);
    drop(installed);
    assert_eq!(retired.load(Ordering::Relaxed), 0);

    let turn = agent
        .prompt_as(
            &selected,
            "first exact turn",
            std::future::pending(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(turn.answer, "original loop result");
    assert_eq!(turn.id, 1);
    let prompts = provider.prompts.lock().unwrap();
    assert!(prompts[0][0].content.contains("Be concise."));
    assert!(prompts[0][0]
        .content
        .contains("Preserve exact source identity."));
    assert!(!prompts[0][0].content.contains("legacy instructions"));
    drop(prompts);
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:1"))
            .unwrap(),
        Some(binding.clone())
    );
    drop(agent);
    assert_eq!(retired.load(Ordering::Relaxed), 1);
    drop(service);
    drop(store);

    // Reopen restores only metadata. A legacy Agent cannot execute under its label.
    let store = SessionStore::open(&temp.0).unwrap();
    let service = Service::from_store(store.clone());
    let mut missing = load_agent(
        &store,
        &caller,
        &canonical,
        &session.id,
        &branch.id,
        provider.clone(),
    );
    assert!(missing
        .prompt("must not run", std::future::pending(), |_| Ok(()))
        .await
        .is_err());
    assert_eq!(provider.prompts.lock().unwrap().len(), 1);
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding.clone())
    );
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:1"))
            .unwrap(),
        Some(binding.clone())
    );

    let installed = FrozenComponents::new(
        definition.components.clone(),
        NativeComponents {
            _provider: provider.clone(),
            retired: retired.clone(),
        },
    )
    .unwrap();
    let prepared = installed.prepare(definition).unwrap().prepared.unwrap();
    let restored = service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            receipt.revision.as_str(),
            &prepared,
            &mut missing,
        )
        .unwrap();
    assert_eq!(restored, binding);
    let second = missing
        .prompt("second exact turn", std::future::pending(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(second.id, 2);
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:2"))
            .unwrap(),
        Some(binding)
    );
    assert_eq!(provider.prompts.lock().unwrap().len(), 2);

    let restored_selection = missing.frozen_provider_selection().unwrap().unwrap();
    assert_eq!(restored_selection.identity(), &original_identity);
    missing
        .provider_accounts()
        .revoke(&original_identity.account_id)
        .unwrap();
    assert!(missing.frozen_provider_selection().is_err());
    assert!(restored_selection.revalidate().is_err());
}
