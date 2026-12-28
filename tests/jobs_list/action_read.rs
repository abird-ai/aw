//! A Process Action can request an approved Read only inside its real parent Turn.
use super::*;
use aw_control::process_extension::{Body, Fault};
use aw_extensions::{
    install_process_actions, Options, ProcessAction, ProcessInstallation, ProcessInvocation,
    ProcessReplacement::Restart,
};

pub(super) async fn install(
    registry: &ExtensionRegistry,
    name: &str,
    rev: &str,
    file: &str,
    extra: Option<&str>,
) -> Result<Arc<ProcessAction>> {
    let options = launch(name, rev, file, extra);
    let actions = install_process_actions(registry, registry.revision()?, &options).await?;
    registry.snapshot()?.action(&actions[0])
}

fn launch(name: &str, rev: &str, file: &str, extra: Option<&str>) -> Options {
    let mut child_args = vec![format!(
        "{name}={}/examples/process-extension-ts/{file}",
        env!("CARGO_MANIFEST_DIR")
    )];
    child_args.extend(extra.map(|arg| format!("{name}={arg}")));
    Options {
        abi: Some(3),
        processes: vec![format!("{name}={}", std::env::var("AW_NODE").unwrap())],
        pins: vec![format!("{name}={rev}")],
        child_args,
        ..Default::default()
    }
}

struct Summary {
    name: &'static str,
    effect: ToolEffect,
    target: String,
    action: Arc<ProcessAction>,
    scope: OnceLock<Arc<AuthoredReadScope>>,
}

impl Tool for Summary {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.into(),
            description: "Summarize one selected Turn".into(),
            parameters: json!({"type":"object","additionalProperties":false}),
            effect: self.effect.clone(),
        }
    }
    fn validate(&self, args: &Value) -> Result<()> {
        assert_eq!(args, &json!({}));
        Ok(())
    }
    fn authored_read_scope(&self) -> Option<Arc<AuthoredReadScope>> {
        self.scope.get().cloned()
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        panic!("expected journaled native parent")
    }
    fn execute_with_read<'a>(
        &'a self,
        _: ToolContext,
        _: &'a Value,
        port: &'a mut NativeReadPort<'_>,
    ) -> ToolFuture<'a> {
        Box::pin(async move {
            let request = aw_tools_adapter::JobsGet::new(&self.target);
            match self.action.invoke_with_tool_read(port, request).await? {
                Ok(body) => Ok(ToolOutput::text(body.get().as_str().unwrap())),
                Err(Fault::PermissionDenied) => Ok(ToolOutput::error("refused")),
                Err(other) => panic!("unexpected Action fault: {other:?}"),
            }
        })
    }
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn action_reads_one_selected_turn_through_the_original_actor_and_journal() -> Result<()> {
    let root = Temp::payload();
    let store = SessionStore::in_memory()?;
    let actor = PrincipalId::new("local")?;
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8)?);
    let script = Script::with_calls(vec![]);
    let mut caller = JournalAgent::start(&root, &store, &actor, router, script.clone()).await;
    let target = format!("{}/t:1", agent_ref(&caller.binding));
    let mut registry = ExtensionRegistry::new();
    let timeline = install(&registry, "timeline", "demo.1", "turn-status.mts", None).await?;
    let opts = launch("probe", "v1", "sdk.test.mjs", Some("read-probe"));
    let package =
        ProcessInstallation::install_actions(&registry, registry.revision()?, &opts).await?;
    let probe = registry
        .snapshot()?
        .action(&package.members().callbacks.actions[0])?;
    let input = Body::new(json!({
        "tool":{"owner":"trusted-host","role":"tool","id":"jobs_get","revision":"aw-jobs-v1","contract_version":1},
        "arguments":{"ref":target}
    })).unwrap();
    let plain = ProcessInvocation {
        deadline: tokio::time::Instant::now() + Duration::from_secs(5),
        cancellation: &CancellationToken::new(),
        nested_calls: 1,
        setting: None,
    };
    assert_eq!(
        timeline.invoke(plain, input).await?,
        Err(Fault::PermissionDenied)
    );
    for (name, effect, action) in [
        ("summary", ToolEffect::Unknown, timeline.clone()),
        ("probe", ToolEffect::Unknown, probe.clone()),
        ("readonly", ToolEffect::Read, timeline.clone()),
    ] {
        let parent = Arc::new(Summary {
            name,
            effect,
            target: target.clone(),
            action,
            scope: OnceLock::new(),
        });
        caller.agent.register_host_tool(parent.clone())?;
        let scope = caller
            .agent
            .tool_binding_authority()
            .authorize_authored_read(name, "jobs_get")?;
        assert!(parent.scope.set(scope).is_ok());
    }
    caller
        .expect_denied("summary", json!({}), "tool is not currently permitted")
        .await;
    // Even a missing child grant doesn't settle an interrupted Unknown parent.
    let denied = caller.agent.turns().last().unwrap();
    assert_eq!(denied.tool_records.len(), 1);
    assert_eq!(denied.tool_records[0].status, ToolStatus::Interrupted);
    assert!(caller.agent.needs_reconciliation());
    caller
        .agent
        .acknowledge_reconciliation(
            "Inspected fixture: no jobs_get grant, refusal before Action dispatch",
        )
        .await?;
    caller
        .agent
        .permit_registered_host_tool(actor.clone(), "jobs_get")?;
    caller
        .expect_denied("readonly", json!({}), "Unknown-effect parent Tool")
        .await;
    let owner = caller.attach_owner(&store);
    let mut guarded = owner.guard_process(package);
    for (i, name) in ["probe", "probe", "summary", "probe"]
        .into_iter()
        .enumerate()
    {
        script.then(name, json!({}));
        let accepted = owner.submit_bound_text(&caller.agent, "inspect Turn")?;
        let result = owner.run_once(&mut caller.agent, |_| Ok(())).await;
        let state = owner.fact(&accepted.admission.request_id)?.state;
        if i == 3 {
            // A settled child does not resolve the lost Process return.
            assert!(matches!(result, Err(Error::Denied(
                "Actor Input cannot settle without final durable Turn and resolved external hazards"
            ))));
            assert_eq!(state, aw_store::InputAdmissionState::Dispatching);
        } else {
            assert_eq!(result?.unwrap().id, accepted.admission.turn_id);
            assert_eq!(state, aw_store::InputAdmissionState::Settled);
        }
        let turn = caller.agent.turns().last().unwrap();
        assert_eq!(turn.id, accepted.admission.turn_id);
        let restored = store.read_agent_branch_view(
            &actor,
            &caller.binding.session_id,
            &caller.binding.branch_id,
        )?;
        assert_eq!(
            restored.history.turns.last().unwrap().tool_records,
            turn.tool_records
        );
        let parent = &turn.tool_records[0];
        if i < 2 {
            // Wrong implementation pin, then a different (otherwise readable) ref.
            assert_eq!(turn.tool_records.len(), 1);
            assert_eq!(parent.output, Some(ToolOutput::error("refused")));
            continue;
        }
        let [_, child] = turn.tool_records.as_slice() else {
            panic!("{:?}", turn.error)
        };
        assert_eq!(
            child.authored.as_ref().unwrap().parent_call_id,
            parent.call.id
        );
        assert_eq!(child.call.name, "jobs_get");
        assert_eq!(child.call.arguments, json!({"ref":target}));
        assert_eq!(child.status, ToolStatus::Succeeded);
        if name == "summary" {
            assert_eq!(turn.outcome, Outcome::Completed);
            assert_eq!(parent.output, Some(ToolOutput::text("Settled: completed")));
            assert_eq!(
                turn.context_messages
                    .iter()
                    .filter(|m| m.role == Role::Tool)
                    .count(),
                1
            );
        } else {
            assert_eq!(turn.outcome, Outcome::Failed);
            assert_eq!(parent.status, ToolStatus::Interrupted);
            assert!(!probe.is_available());
            assert!(caller.agent.needs_reconciliation());
        }
    }
    // Releasing the Agent and Action cannot settle the interrupted parent.
    drop((caller, probe));
    assert!(guarded.retired()?);
    let rev = registry.revision()?;
    assert!(matches!(
        guarded
            .replace(&mut registry, rev, &opts, None, Restart)
            .await,
        Err(Error::Conflict("Actor admission is not settled"))
    ));
    assert_eq!(registry.revision()?, rev);
    Ok(())
}
