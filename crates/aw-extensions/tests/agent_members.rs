#![cfg(unix)]
use aw_agent_core::{
    Agent, AgentOptions, AsyncView, CancellationToken, CompletionFuture, CompletionMeta, DeltaSink,
    Error, ExtensionRegistry, Message, ModelFuture, ModelReply, Provider, Result, Role, ToolCall,
    ToolEffect, ToolSource, ToolSpec, ToolStatus, ViewFailure,
};
use aw_agent_kernel::capability::SourceKind;
use aw_control::process_extension::{Body, DefinitionRef, Role as Member, Token};
use aw_extensions::{
    install_process_members, Options, ProcessInvocation, ProcessViewRequest, SelectedProcessMembers,
};
use serde_json::json;
use std::{future::pending, sync::Arc, time::Duration};
use tokio::time::Instant;

const NAME: &str = "ext__scribe__count";
struct Propose;
impl Provider for Propose {
    fn supports_tools(&self) -> bool {
        true
    }
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        panic!("unexpected text-only call")
    }
    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            let mut reply = ModelReply::default();
            if messages.last().unwrap().content == "quiet" {
                assert!(tools.is_empty());
                sink("quiet")?;
                reply.meta.finish_reason = "stop".into();
                return Ok(reply);
            }
            assert_eq!(tools.len(), 1);
            assert_eq!(tools[0].name, NAME);
            if messages.last().unwrap().role == Role::Tool {
                sink("done")?;
                reply.meta.finish_reason = "stop".into();
            } else {
                reply.meta = CompletionMeta {
                    finish_reason: "tool_calls".into(),
                    ..Default::default()
                };
                let prompt = &messages.last().unwrap().content;
                reply.tool_calls.push(ToolCall {
                    id: prompt.clone(),
                    name: NAME.into(),
                    arguments: if prompt == "malformed" {
                        json!({"text":7})
                    } else {
                        json!({"text":"Aλ"})
                    },
                });
            }
            Ok(reply)
        })
    }
}

fn pin(role: Member, id: &str) -> DefinitionRef {
    DefinitionRef {
        owner: Token::new("scribe").unwrap(),
        role,
        id: Token::new(id).unwrap(),
        revision: Token::new("r1").unwrap(),
        contract_version: 1.try_into().unwrap(),
    }
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn process_budgets_follow_each_agents_hook_tool_and_turn_limits() -> Result<()> {
    let opts = Options {
        abi: Some(3),
        processes: vec![format!("scribe={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["scribe=clock".into()],
        child_args: vec![
            concat!(
                "scribe=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/process-extension-ts/sdk.test.mjs"
            )
            .into(),
            "scribe=deadline-probe".into(),
        ],
        ..Default::default()
    };
    let root = ExtensionRegistry::new();
    let set = install_process_members(
        &root,
        0,
        &opts,
        SelectedProcessMembers {
            tools: Some((7.try_into().unwrap(), &[pin(Member::Tool, "count")])),
            hooks: &[pin(Member::PromptHook, "prompt")],
            ..Default::default()
        },
    )
    .await?;
    // Same connection, distinct dispatch budgets. Neither callback may
    // restart the Turn clock or substitute a fixed adapter timeout.
    for turn_secs in [60, 5] {
        let mut opts = AgentOptions::new("fixture", "model");
        opts.request_timeout = Duration::from_secs(turn_secs);
        opts.hook_timeout = Duration::from_secs(12);
        let builder = Agent::builder(Arc::new(Propose), opts);
        let mut policy = builder.tool_policy_snapshot();
        policy.timeout = Duration::from_secs(35);
        let mut agent = builder.tool_policy(policy).build()?;
        root.bind_agent_set(&mut agent, &set.tools, &set.hooks)?;
        let source = ToolSource::new(SourceKind::Extension, "scribe", 7)?;
        agent.permit_registered_source_tool(agent.actor().clone(), NAME, &source)?;
        let turn = agent.prompt("measure", pending(), |_| Ok(())).await?;
        let record = &turn.tool_records[0];
        assert_eq!(record.status, ToolStatus::Succeeded);
        let [hook, tool]: [u64; 2] =
            serde_json::from_str(&record.output.as_ref().unwrap().content).unwrap();
        assert!((1..=turn_secs.min(12) * 1000).contains(&hook));
        assert!((1..=turn_secs.min(35) * 1000).contains(&tool));
        if turn_secs == 60 {
            assert!(tool > 20_000 && hook > 5_000);
        }
        assert!(aw_agent_core::cancellation::current_deadline().is_none());
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn restart_requires_loss_and_the_exact_offer_before_replacing_every_member() -> Result<()> {
    use aw_control::process_extension::{Fault, PublicSetting};
    use aw_extensions::{ProcessInstallation, ReleasedSetting};

    let opts = Options {
        abi: Some(3),
        processes: vec![format!("scribe={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["scribe=restart".into()],
        child_args: vec![
            concat!(
                "scribe=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/process-extension-ts/sdk.test.mjs"
            )
            .into(),
            "scribe=restart-probe".into(),
            #[cfg(feature = "native-ui")]
            "scribe=--status".into(),
        ],
        ..Default::default()
    };
    let epoch = |n: u64| std::num::NonZeroU64::new(n);
    let mut root = ExtensionRegistry::new();
    let tools = [pin(Member::Tool, "count")];
    let hooks = [pin(Member::PromptHook, "prompt")];
    let actions = [pin(Member::Action, "count")];
    let views = [pin(Member::View, "count")];
    let selection = |n| SelectedProcessMembers {
        tools: Some((epoch(n).unwrap(), &tools)),
        hooks: &hooks,
        actions: &actions,
        agent_views: &views,
        ..Default::default()
    };
    #[cfg(not(feature = "native-ui"))]
    let original = ProcessInstallation::install(&root, 0, &opts, selection(7)).await?;
    #[cfg(feature = "native-ui")]
    use aw_agent_core::extension_registry::authoring::ui::Slot;
    #[cfg(feature = "native-ui")]
    let (original, binding) = {
        let status = aw_control::process_extension::Declaration {
            definition: pin(Member::Ui, "count"),
            input_schema: Body::new(json!({"type":"object"})).unwrap(),
            result_schema: Body::new(json!({"type":"string"})).unwrap(),
            requested_ports: vec![],
            state: None,
        };
        let original = ProcessInstallation::install_with_status(
            &root,
            0,
            &opts,
            selection(7),
            &status,
            Slot::RightStatus,
        )
        .await?;
        let binding = root.snapshot()?.bind_ui_action(
            original.status().unwrap().key(),
            &original.members().callbacks.actions[0],
        )?;
        (original, binding)
    };
    let old = original.members();
    let make = || Agent::builder(Arc::new(Propose), AgentOptions::new("fixture", "model")).build();
    let mut agent = make()?;
    root.bind_agent_set(&mut agent, &old.tools, &old.hooks)?;
    assert!(matches!(
        original.restart(&mut root, 1, &opts, epoch(8)).await,
        Err(Error::Conflict(_))
    ));
    let token = CancellationToken::new();
    let invoke = |setting| ProcessInvocation {
        deadline: Instant::now() + Duration::from_secs(5),
        cancellation: &token,
        nested_calls: 1,
        setting,
    };
    let input = || Body::new(json!("")).unwrap();
    let action = root.snapshot()?.action(&old.callbacks.actions[0])?;
    assert_eq!(
        action.invoke(invoke(None), input()).await?.unwrap_err(),
        Fault::PermissionDenied
    );
    assert!(!original.retired()?);
    // Reusing the previous rejection is not a refusal of the new invocation.
    assert_eq!(
        action.invoke(invoke(None), input()).await?.unwrap_err(),
        Fault::UnknownOutcome
    );
    assert!(original.retired()?);
    drop(action);
    assert!(matches!(
        original.restart(&mut root, 1, &opts, epoch(7)).await,
        Err(Error::Denied(_))
    ));
    let mut unlaunchable = opts.clone();
    unlaunchable.processes[0] = "scribe=/dev/null/aw-fixture".into();
    assert!(matches!(
        original
            .restart(&mut root, 1, &unlaunchable, epoch(8))
            .await,
        Err(Error::Conflict("Tool registration still has live bindings"))
    ));
    drop(agent);
    // A projection can outlive the Agent and its Tool selection.
    let view = root.snapshot()?.view(&old.agent_views[0])?;
    assert!(matches!(
        original
            .restart(&mut root, 1, &unlaunchable, epoch(8))
            .await,
        Err(Error::Conflict("native definition still has live users"))
    ));
    drop(view);
    // A lost Process requires explicit inspection and recovery, not live withdrawal.
    assert!(matches!(
        original.withdraw(&mut root, 1),
        Err(Error::Unavailable(_))
    ));
    let mut changed = opts.clone();
    changed.child_args.push("scribe=--changed".into());
    assert!(matches!(
        original.restart(&mut root, 1, &changed, epoch(8)).await,
        Err(Error::Denied(
            "Process declaration differs from host contract"
        ))
    ));
    #[cfg(feature = "native-ui")]
    {
        let mut missing = opts.clone();
        missing.child_args.retain(|a| a != "scribe=--status");
        assert!(matches!(
            original.restart(&mut root, 1, &missing, epoch(8)).await,
            Err(Error::Denied("selected Process declaration missing"))
        ));
        root.snapshot()?.bound_action(&binding)?;
    }
    let neighbor = root.register("other", Some(1), |r| r.event_type::<u8>("note", 1))?;
    assert!(matches!(
        original.restart(&mut root, 1, &opts, epoch(8)).await,
        Err(Error::Conflict(_))
    ));
    let mut reordered = opts.clone();
    reordered.child_args.push("scribe=--reverse".into());
    let fresh = original.restart(&mut root, 2, &reordered, epoch(8)).await?;
    let current = root.snapshot()?;
    assert_eq!(current.revision(), 3);
    current.event_type(&neighbor)?;
    assert!(current.tool_spec(&old.tools[0]).is_err());
    assert!(current.hook(&old.hooks[0]).is_err());
    assert!(current.view(&old.agent_views[0]).is_err());
    assert!(current.action(&old.callbacks.actions[0]).is_err());
    let members = fresh.members();
    #[cfg(feature = "native-ui")]
    {
        assert!(current
            .require_ui(original.status().unwrap().key())
            .is_err());
        assert!(current.bound_action(&binding).is_err());
        let status = fresh.status().unwrap();
        let request = || aw_extensions::ProcessStatusRequest {
            status: "fresh".into(),
            deadline: Instant::now() + Duration::from_secs(5),
            cancellation: token.clone(),
        };
        assert!(root
            .project_status(status, Slot::LeftStatus, request())
            .await
            .is_err());
        let line = root
            .project_status(status, Slot::RightStatus, request())
            .await?;
        assert_eq!(line.spans[0].text, "right-status: fresh");
    }
    drop(original);
    current.view(&members.agent_views[0])?;
    let tone = ReleasedSetting {
        key: Token::new("tone").unwrap(),
        value: Some(PublicSetting::Text("brief".into())),
    };
    let action = current.action(&members.callbacks.actions[0])?;
    assert_eq!(
        action
            .invoke(invoke(Some(&tone)), input())
            .await?
            .unwrap()
            .get(),
        "brief"
    );
    let mut agent = make()?;
    root.bind_agent_set(&mut agent, &members.tools, &members.hooks)?;
    assert!(agent.tool_specs().is_empty());
    let source = |n| ToolSource::new(SourceKind::Extension, "scribe", n);
    assert!(agent
        .permit_registered_source_tool(agent.actor().clone(), NAME, &source(7)?)
        .is_err());
    agent.permit_registered_source_tool(agent.actor().clone(), NAME, &source(8)?)?;
    assert_eq!(
        agent
            .prompt("measure", pending(), |_| Ok(()))
            .await?
            .tool_records[0]
            .output
            .as_ref()
            .unwrap()
            .content,
        "fresh"
    );
    drop(current);
    assert!(matches!(
        fresh.withdraw(&mut root, 3),
        Err(Error::Conflict(_))
    ));
    drop(agent);
    assert!(matches!(
        fresh.withdraw(&mut root, 3),
        Err(Error::Conflict(_))
    ));
    drop(action);
    assert!(matches!(
        fresh.withdraw(&mut root, 2),
        Err(Error::Conflict(_))
    ));
    assert_eq!(fresh.withdraw(&mut root, 3)?, 4);
    let current = root.snapshot()?;
    current.event_type(&neighbor)?;
    assert!(current.tool_spec(&members.tools[0]).is_err());
    assert!(current.hook(&members.hooks[0]).is_err());
    assert!(current.view(&members.agent_views[0]).is_err());
    assert!(current.action(&members.callbacks.actions[0]).is_err());
    #[cfg(feature = "native-ui")]
    assert!(current.require_ui(fresh.status().unwrap().key()).is_err());
    drop(current);

    // The retired epoch must fail before even trying this executable.
    assert!(matches!(
        ProcessInstallation::install(&root, 4, &unlaunchable, selection(8)).await,
        Err(Error::Denied(
            "withdrawn Tool requires a newer source epoch"
        ))
    ));
    assert_eq!(root.revision()?, 4);
    let mut reinstall = opts;
    reinstall.child_args.retain(|a| a != "scribe=--status");
    let installed = ProcessInstallation::install(&root, 4, &reinstall, selection(9)).await?;
    let current = root.snapshot()?;
    assert_eq!(current.revision(), 5);
    current.event_type(&neighbor)?;
    current.tool_spec(&installed.members().tools[0])?;
    assert!(current.tool_spec(&members.tools[0]).is_err());
    Ok(())
}

fn scribe(revision: &str, option: &str) -> Options {
    Options {
        abi: Some(3),
        processes: vec![format!("scribe={}", std::env::var("AW_NODE").unwrap())],
        pins: vec![format!("scribe={revision}")],
        child_args: vec![
            concat!(
                "scribe=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/process-extension-ts/agent.mts"
            )
            .into(),
            format!("scribe={option}"),
        ],
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn tool_gates_require_explicit_scopes_and_narrow_only_the_current_prompt() -> Result<()> {
    use aw_control::process_extension::ToolView;

    let root = ExtensionRegistry::new();
    let set = install_process_members(
        &root,
        0,
        &scribe("demo.3", "--with-tool-gates"),
        SelectedProcessMembers {
            tools: Some((7.try_into().unwrap(), &[pin(Member::Tool, "count")])),
            hooks: &[
                pin(Member::PromptHook, "prompt"),
                pin(Member::ToolCallHook, "proposal"),
                pin(Member::ToolResultHook, "result"),
            ],
            actions: &[pin(Member::Action, "count")],
            ..Default::default()
        },
    )
    .await?;
    let make = || Agent::builder(Arc::new(Propose), AgentOptions::new("fixture", "model")).build();
    let mut bare = make()?;
    root.bind_agent_set(&mut bare, &set.tools, &set.hooks)?;
    assert!(matches!(
        bare.prompt("measure", pending(), |_| Ok(())).await,
        Err(Error::Denied("Process gate requires explicit Tool binding"))
    ));

    let mut agent = make()?;
    root.bind_tool(&set.tools[0], &mut agent)?;
    let authority = agent.tool_binding_authority();
    let inspect = || authority.select_tools(&[NAME]);
    let restrict = || authority.authorize_tool_visibility(&[NAME]).map(Some);
    let root_view = root.snapshot()?;
    let prompt = root_view.hook(&set.hooks[0])?;
    let visible = ToolView::Visible;
    // Same Actor, names, registrations and Process; different Agent owner.
    let foreign = bare
        .tool_binding_authority()
        .authorize_tool_visibility(&[NAME])?;
    assert!(prompt
        .bind_tools(&mut agent, inspect()?, visible, Some(foreign))
        .is_err());
    assert!(prompt
        .bind_tools(&mut agent, inspect()?, visible, None)
        .is_err());
    assert!(prompt
        .bind_tools(&mut agent, inspect()?, ToolView::Callable, restrict()?)
        .is_err());
    prompt.bind_tools(&mut agent, inspect()?, visible, restrict()?)?;
    for key in &set.hooks[1..] {
        let gate = root_view.hook(key)?;
        assert!(gate
            .bind_tools(&mut agent, inspect()?, visible, restrict()?)
            .is_err());
        gate.bind_tools(&mut agent, inspect()?, visible, None)?;
    }
    let actor = agent.actor().clone();
    let source = ToolSource::new(SourceKind::Extension, "scribe", 7)?;
    assert!(matches!(
        agent.prompt("measure", pending(), |_| Ok(())).await,
        Err(Error::Denied("Process Agent Hook veto"))
    ));
    agent.permit_registered_source_tool(actor.clone(), NAME, &source)?;
    let quiet = agent.prompt("quiet", pending(), |_| Ok(())).await?;
    assert_eq!(quiet.answer, "quiet");
    assert!(quiet.tool_records.is_empty());
    assert_eq!(agent.tool_specs().len(), 1);
    let turn = agent.prompt("measure", pending(), |_| Ok(())).await?;
    assert_eq!(turn.answer, "done");
    assert_eq!(turn.tool_records[0].status, ToolStatus::Succeeded);
    agent.revoke_registered_source_tool(&actor, NAME, &source)?;
    assert!(matches!(
        agent.prompt("measure", pending(), |_| Ok(())).await,
        Err(Error::Denied("Process Agent Hook veto"))
    ));
    let action = root_view.action(&set.callbacks.actions[0])?;
    let token = CancellationToken::new();
    let counts = action
        .invoke(
            ProcessInvocation {
                deadline: Instant::now() + Duration::from_secs(5),
                cancellation: &token,
                nested_calls: 0,
                setting: None,
            },
            Body::new(json!("")).unwrap(),
        )
        .await?;
    assert_eq!(counts.unwrap().get(), "1/1");
    Ok(())
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn selected_agent_members_share_a_process_not_a_grant_or_dispatch_route() -> Result<()> {
    let opts = scribe("demo.2", "--with-view");
    let mut root = ExtensionRegistry::new();
    let views = [pin(Member::View, "count")];
    let tools = [pin(Member::Tool, "count")];
    let hooks = [
        pin(Member::PromptHook, "prompt"),
        pin(Member::ToolCallHook, "proposal"),
        pin(Member::ToolResultHook, "result"),
    ];
    let actions = [pin(Member::Action, "count")];
    let selection = |hooks| SelectedProcessMembers {
        tools: Some((7.try_into().unwrap(), &tools)),
        hooks,
        agent_views: &views,
        actions: &actions,
        ..Default::default()
    };
    assert!(
        install_process_members(&root, 0, &opts, selection(&hooks[..2]))
            .await
            .is_err()
    );
    assert_eq!(root.revision()?, 0);
    let set = install_process_members(&root, 0, &opts, selection(&hooks)).await?;
    assert_eq!(root.revision()?, 1);
    let action = root.snapshot()?.action(&set.callbacks.actions[0])?;
    let token = CancellationToken::new();
    let counts = || {
        action.invoke(
            ProcessInvocation {
                deadline: Instant::now() + Duration::from_secs(5),
                cancellation: &token,
                nested_calls: 0,
                setting: None,
            },
            Body::new(json!("")).unwrap(),
        )
    };
    let mut agent =
        Agent::builder(Arc::new(Propose), AgentOptions::new("fixture", "model")).build()?;
    root.bind_agent_set(&mut agent, &set.tools, &set.hooks)?;
    assert!(agent.tool_specs().is_empty());
    let selected = agent.tool_binding_authority().select_tools(&[NAME])?;
    assert_eq!(selected.definition_id(NAME), Some("count"));
    let actor = agent.actor().clone();
    let source = |epoch| ToolSource::new(SourceKind::Extension, "scribe", epoch).unwrap();
    assert!(agent
        .permit_registered_source_tool(actor.clone(), NAME, &source(8))
        .is_err());
    agent.permit_registered_source_tool(actor.clone(), NAME, &source(7))?;
    assert!(matches!(
        agent.prompt("block", pending(), |_| Ok(())).await,
        Err(Error::Denied("Process Agent Hook veto"))
    ));
    assert!(agent.turns().is_empty());
    for input in ["malformed", "decline"] {
        let turn = agent.prompt(input, pending(), |_| Ok(())).await?;
        assert_eq!(turn.tool_records[0].status, ToolStatus::Denied);
    }
    assert_eq!(counts().await?.unwrap().get(), "0/0");
    let turn = agent.prompt("measure", pending(), |_| Ok(())).await?;
    assert_eq!(turn.answer, "done");
    assert_eq!(turn.tool_records.len(), 1);
    let record = &turn.tool_records[0];
    assert_eq!(record.effect, ToolEffect::Unknown);
    assert_eq!(record.status, ToolStatus::Succeeded);
    assert_eq!(record.output.as_ref().unwrap().content, "2");
    agent.revoke_registered_source_tool(&actor, NAME, &source(7))?;
    assert!(agent.tool_specs().is_empty());
    assert_eq!(counts().await?.unwrap().get(), "1/1");

    // The presentation facet has the same local ID but receives only the
    // selected title and lifecycle fields. No Tool grant or Turn is needed.
    let key = &set.agent_views[0];
    assert_eq!(key.descriptor().name, "scribe.count");
    let view = root.snapshot()?.view(key)?;
    let mut resource = aw_control::AgentView {
        agent_ref: aw_control::AgentRef::new("/d:private/i:user/p:work/a:0").unwrap(),
        title: "Review".into(),
        lifecycle: aw_control::AgentLifecycle::Open,
        admission: aw_control::AgentAdmission::Held,
        revision: aw_control::DecimalU64::new(3),
        active_turn: Some(aw_control::DecimalU64::new(2)),
        permissions: Default::default(),
    };
    let query = || ProcessViewRequest {
        deadline: Instant::now() + Duration::from_secs(3),
        cancellation: token.clone(),
    };
    assert_eq!(
        view.read_async(&resource, query()).await,
        Err(ViewFailure::Denied)
    );
    resource.permissions.view = true;
    let expired = ProcessViewRequest {
        deadline: Instant::now(),
        ..query()
    };
    assert_eq!(
        view.read_async(&resource, expired).await,
        Err(ViewFailure::Unavailable)
    );
    let before = resource.clone();
    assert_eq!(
        root.read_included_view(&set.agent_views, "scribe.other", &resource, query())
            .await,
        Err(ViewFailure::Unknown)
    );
    assert_eq!(
        root.read_included_view(&set.agent_views, "scribe.count", &resource, query())
            .await
            .as_deref(),
        Ok("Review (open/held)")
    );
    assert_eq!(resource, before);
    assert!(root.remove_view(key, Some(1)).is_err());
    drop(view);
    assert_eq!(root.remove_view(key, Some(1))?, 2);
    assert_eq!(
        root.read_included_view(&set.agent_views, "scribe.count", &resource, query())
            .await,
        Err(ViewFailure::Unavailable)
    );
    assert_eq!(counts().await?.unwrap().get(), "1/1");
    Ok(())
}
