//! One installed TypeScript review package, a local model fixture and the original Store owners.
use aw_agent_core::{
    AccountDescriptor, Agent, AgentOptions, CancellationToken, CompletionFuture, DeltaSink, Error,
    ExtensionRegistry, Message, ModelFuture, ModelReply, Outcome, PrincipalId, Provider, Role,
    SourceKind, StateKey, ToolCall, ToolSource, ToolSpec, ToolStatus,
};
use aw_control::process_extension::{
    Body, Declaration, DefinitionRef, Fault, Role as Member, Token,
};
use aw_extensions::{
    Options, ProcessInstallation, ProcessInvocation, SelectedInertDefinitions,
    SelectedProcessHandler, SelectedProcessMembers,
};
use aw_host::{process_handler::ProcessHandlerBinding, CallContext, Service};
use aw_store::{
    EventHandlerAuthority, EventHandlerPoll, EventHandlerStart, EventHandlerState, SessionBinding,
    SessionStore, StateSnapshot,
};
use aw_store_api::SessionBackend as _;
use aw_tools::event_subject::{EventPattern, EventSubject};
use serde_json::json;
use std::{future::pending, io::Read, num::NonZeroU64, sync::Arc, time::Duration};
use tokio::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TOOL: &str = "ext__scribe__count";
const FIXTURE: &str = "fn main() {  \r\n    run();\n}\n";

// Only inference is simulated. The veto, Tool, journal and follow-up are live.
struct Reviewer;
impl Provider for Reviewer {
    fn supports_tools(&self) -> bool {
        true
    }
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        unreachable!("expected a Tool-enabled Turn")
    }
    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            assert_eq!(tools.len(), 1);
            assert_eq!(tools[0].name, TOOL);
            let mut reply = ModelReply::default();
            let last = messages.last().unwrap();
            if last.role == Role::Tool {
                sink(&format!("Lines with trailing whitespace: {}", last.content))?;
                reply.meta.finish_reason = "stop".into();
            } else {
                let source = last
                    .content
                    .strip_prefix("Review:\n")
                    .ok_or(Error::Protocol("expected a review prompt"))?;
                reply.tool_calls.push(ToolCall {
                    id: "review".into(),
                    name: TOOL.into(),
                    arguments: json!({"text":source}),
                });
                reply.meta.finish_reason = "tool_calls".into();
            }
            Ok(reply)
        })
    }
}

fn launch(node: &str, withhold: bool) -> Options {
    let mut opts = Options {
        abi: Some(3),
        processes: vec![format!("scribe={node}")],
        pins: vec!["scribe=review.1".into()],
        child_args: vec![
            concat!(
                "scribe=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/process-extension-ts/agent.mts"
            )
            .into(),
            "scribe=--review".into(),
        ],
        ..Default::default()
    };
    if withhold {
        opts.child_args.push("scribe=--withhold-reply".into());
    }
    opts
}

async fn install(
    registry: &ExtensionRegistry,
    opts: &Options,
    selector: &EventPattern,
) -> Result<(ProcessInstallation, StateKey<u32>)> {
    let pin = |role, id: &str| DefinitionRef {
        owner: Token::new("scribe").unwrap(),
        role,
        id: Token::new(id).unwrap(),
        revision: Token::new(if role == Member::Tool {
            "whitespace.1"
        } else {
            "r1"
        })
        .unwrap(),
        contract_version: 1.try_into().unwrap(),
    };
    let lines = Body::new(json!({"type":"integer","minimum":0,"maximum":u32::MAX}))?;
    let declaration = Declaration {
        definition: pin(Member::State, "findings"),
        input_schema: lines.clone(),
        result_schema: lines,
        requested_ports: vec![],
        state: Some(aw_control::process_extension::StateContract {
            namespace: Token::new("durable-agent")?,
            schema_version: 1.try_into()?,
            semantics: Token::new("trailing-space-lines.v1")?,
        }),
    };
    let mut key = None;
    let installed = ProcessInstallation::install(
        registry,
        0,
        opts,
        SelectedProcessMembers {
            tools: Some((NonZeroU64::MIN, &[pin(Member::Tool, "count")])),
            hooks: &[
                pin(Member::PromptHook, "prompt"),
                pin(Member::ToolCallHook, "proposal"),
                pin(Member::ToolResultHook, "result"),
            ],
            agent_views: &[pin(Member::View, "count")],
            actions: &[pin(Member::Action, "count"), pin(Member::Action, "record")],
            handlers: &[SelectedProcessHandler {
                definition: &pin(Member::EventHandler, "reviewed"),
                selector,
                delivery_schema: 1.try_into()?,
            }],
            inert: Some(SelectedInertDefinitions::new(&[declaration], |stage| {
                key = Some(stage.durable_state("findings")?);
                Ok(())
            })),
        },
    )
    .await?;
    Ok((installed, key.unwrap()))
}

async fn review(agent: &mut Agent, source: &str) -> Result<u32> {
    assert!(matches!(
        agent.prompt("block", pending(), |_| Ok(())).await,
        Err(Error::Denied("Process Agent Hook veto"))
    ));
    assert!(agent.turns().is_empty());
    let turn = agent
        .prompt(format!("Review:\n{source}"), pending(), |_| Ok(()))
        .await?;
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(turn.tool_records.len(), 1);
    let record = &turn.tool_records[0];
    assert_eq!(record.status, ToolStatus::Succeeded);
    let lines: u32 = record.output.as_ref().unwrap().content.parse()?;
    println!("{}", turn.answer);
    Ok(lines)
}

async fn show_view(
    store: &SessionStore,
    actor: &PrincipalId,
    target: &str,
    registry: &ExtensionRegistry,
    installed: &ProcessInstallation,
) -> Result<()> {
    let service = Service::from_store(store.clone());
    let project = target.rsplit_once("/a:").unwrap().0;
    let origin = CallContext::from_trusted_host(actor, target, project)?;
    let reply = service
        .agents()
        .get_with_process_views(
            &origin,
            ".",
            registry,
            &["scribe.count"],
            Instant::now() + Duration::from_secs(5),
            |snapshot| {
                assert_eq!(snapshot.agent_ref.as_str(), target);
                &installed.members().agent_views
            },
        )
        .await?;
    let label = reply.extensions["scribe.count"].as_deref().unwrap();
    assert!(label.starts_with("Whitespace review ("));
    println!("{label}");
    Ok(())
}

fn call(cancel: &CancellationToken, nested_calls: u16) -> ProcessInvocation<'_> {
    ProcessInvocation {
        cancellation: cancel,
        deadline: Instant::now() + Duration::from_secs(5),
        setting: None,
        nested_calls,
    }
}

async fn record(
    registry: &ExtensionRegistry,
    installed: &ProcessInstallation,
    state: &Arc<aw_store::AgentExtensionState<u32>>,
    lines: u32,
    lose_reply: bool,
    cancel: &CancellationToken,
) -> Result<()> {
    let members = installed.members();
    let action = |id| {
        registry.snapshot()?.action(
            members
                .callbacks
                .actions
                .iter()
                .find(|k| k.name().id == id)
                .unwrap(),
        )
    };
    let status = action("count")?;
    let record = action("record")?;
    let status_input = Body::new(json!(""))?;
    assert_eq!(
        status
            .invoke(call(cancel, 0), status_input.clone())
            .await?
            .unwrap()
            .get(),
        "1/1"
    );
    let update = Body::new(json!({"expected":"0", "lines":lines}))?;
    assert_eq!(
        record
            .invoke_with_state(call(cancel, 2), update.clone(), state, false)
            .await?,
        Err(Fault::PermissionDenied)
    );
    assert_eq!(state.get()?, None);
    let mut ctx = call(cancel, 2);
    if lose_reply {
        ctx.deadline = Instant::now() + Duration::from_secs(1);
    }
    let write = record.invoke_with_state(ctx, update, state, true);
    tokio::pin!(write);
    // Enter the real request once, then prove a sibling cannot queue behind it.
    tokio::select! {
        biased;
        _ = &mut write => panic!("expected pending State callback"),
        () = std::future::ready(()) => ()
    }
    assert!(matches!(
        status.invoke(call(cancel, 0), status_input).await,
        Err(Error::Conflict("callback process is busy"))
    ));
    if lose_reply {
        assert!(matches!(write.await, Err(Error::Timeout)));
    } else {
        assert_eq!(write.await?.expect("record refused").get(), "1");
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let node = std::env::var("AW_NODE")?;
    let (mut stdin, mut lose_reply) = (false, false);
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--stdin" => stdin = true,
            "--lose-reply" => lose_reply = true,
            _ => return Err("usage: process_review [--stdin] [--lose-reply]".into()),
        }
    }
    let source = if stdin {
        let mut text = String::new();
        std::io::stdin().take(8193).read_to_string(&mut text)?;
        if text.len() > 8192 {
            return Err("review input exceeds 8 KiB".into());
        }
        text
    } else {
        FIXTURE.to_owned()
    };
    let actor = PrincipalId::new("internal:fixture:reviewer")?;
    let store = SessionStore::in_memory()?;
    let options = AgentOptions::new("fixture", "review");
    let dir = std::env::current_dir()?;
    let (session, branch) = store.create(
        &actor,
        "Whitespace review",
        SessionBinding {
            working_directory: dir.clone(),
            tool_root: dir,
            system_prompt: options.system_prompt.clone(),
            profile_hint: "fixture".into(),
            model_hint: "review".into(),
            destination_fingerprint: "0".repeat(64),
        },
    )?;
    let target = store
        .agent_binding(&actor, &session.id, &branch.id)?
        .canonical_ref();
    let selector = EventPattern::from(
        EventSubject::from_resource_ref(&target, "#reviewed")
            .map_err(|_| Error::Protocol("invalid review subject"))?,
    );
    let mut registry = ExtensionRegistry::new();
    let (installed, key) = install(&registry, &launch(&node, lose_reply), &selector).await?;
    let members = installed.members();
    assert_eq!(registry.revision()?, 1);

    // Registration is not a disclosure decision, Tool grant or subscription.
    let state =
        Arc::new(store.bind_agent_extension_state(&actor, &target, &registry.states(), &key)?);
    let authority = EventHandlerAuthority::new(actor.clone(), "svc:fixture:review", 1)?;
    let attach = |registry: &ExtensionRegistry, package: &ProcessInstallation| {
        ProcessHandlerBinding::attach(
            &store,
            registry,
            &package.members().callbacks.handlers[0],
            &authority,
            EventHandlerStart::Now,
        )
    };
    let (_, mut binding) = attach(&registry, &installed)?;
    let mut agent = Agent::builder(Arc::new(Reviewer), options)
        .account(
            AccountDescriptor::personal("fixture", actor.clone(), "local", ["review".into()]),
            actor.clone(),
            "local",
        )
        .build()?;
    let (view, journal) = store.activate(&actor, &session.id, &branch.id)?;
    agent.load_history(view.history, Some(Arc::new(journal)))?;
    agent.bind_execution_owner(store.agent_execution_binding(&actor, &target)?)?;
    registry.bind_agent_set(&mut agent, &members.tools, &members.hooks)?;
    assert!(agent.tool_specs().is_empty());
    agent.permit_registered_source_tool(
        actor.clone(),
        TOOL,
        &ToolSource::new(SourceKind::Extension, "scribe", 1)?,
    )?;
    let lines = review(&mut agent, &source).await?;
    if !stdin {
        assert_eq!(lines, 1);
    }
    show_view(&store, &actor, &target, &registry, &installed).await?;

    // Release only the count. The Handler never receives the receipt or ACK authority.
    store.events_publish(&actor, &target, "#reviewed", Some(&json!({"lines":lines})))?;
    let EventHandlerPoll::Delivery(pending) = binding.poll(&authority)? else {
        panic!("expected review delivery")
    };
    let cancel = CancellationToken::new();
    let input = Body::new(pending.event.data.as_ref().unwrap()["lines"].clone())?;
    let reviewed = binding
        .handler()
        .invoke(call(&cancel, 0), input)
        .await?
        .unwrap();
    assert_eq!(reviewed.get(), &format!("Trailing whitespace: {lines}"));
    record(&registry, &installed, &state, lines, lose_reply, &cancel).await?;
    if lose_reply {
        assert_eq!(
            binding.suspend_if_retired(&authority)?.unwrap().state,
            EventHandlerState::Suspended
        );
        // Unknown at timeout: inspect the original key before deciding what to accept.
        assert_eq!(
            state.get()?,
            Some(StateSnapshot {
                seq: 1,
                value: lines
            })
        );
        let next = launch(&node, false);
        assert!(matches!(
            installed
                .restart(&mut registry, 1, &next, NonZeroU64::new(2))
                .await,
            Err(Error::Conflict("Tool registration still has live bindings"))
        ));
        drop(agent);
        let fresh = installed
            .restart(&mut registry, 1, &next, NonZeroU64::new(2))
            .await?;
        assert_eq!(registry.revision()?, 2);
        assert!(registry
            .snapshot()?
            .action(&members.callbacks.actions[0])
            .is_err());
        (_, binding) = attach(&registry, &fresh)?;
        println!("Lost reply: inspected commit, drained old Agent and reattached; no replay.");
    }
    let EventHandlerPoll::Delivery(current) = binding.poll(&authority)? else {
        panic!("unacknowledged review was not retained")
    };
    assert_eq!(current, pending);
    assert_eq!(
        state.get()?,
        Some(StateSnapshot {
            seq: 1,
            value: lines
        })
    );
    assert!(binding.ack(&authority, &pending.receipt)?.advanced);
    assert_eq!(binding.poll(&authority)?, EventHandlerPoll::Empty);
    let saved = store.read_agent_branch_view(&actor, &session.id, &branch.id)?;
    assert_eq!(saved.history.turns.len(), 1);
    assert_eq!(saved.history.turns[0].tool_records.len(), 1);
    println!("Accepted one review; findings seq 1, delivery acknowledged.");
    Ok(())
}
