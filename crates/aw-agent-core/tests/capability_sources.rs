use aw_agent_core::*;
use aw_agent_kernel::capability::SourceKind;
use serde_json::{json, Value};
use std::{
    future::pending,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};

struct Proposed {
    name: &'static str,
}
impl Provider for Proposed {
    fn supports_tools(&self) -> bool {
        true
    }
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async { Err(Error::Protocol("unexpected text-only generation")) })
    }
    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        _: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            if messages.last().is_some_and(|m| m.role == Role::Tool) {
                sink("completed")?;
                Ok(ModelReply {
                    meta: CompletionMeta {
                        finish_reason: "stop".into(),
                        usage: Usage {
                            input_tokens: Some(2),
                            output_tokens: Some(1),
                        },
                    },
                    ..Default::default()
                })
            } else {
                Ok(ModelReply {
                    meta: CompletionMeta {
                        finish_reason: "tool_calls".into(),
                        ..Default::default()
                    },
                    tool_calls: vec![ToolCall {
                        id: "c1".into(),
                        name: self.name.into(),
                        arguments: json!({}),
                    }],
                    ..Default::default()
                })
            }
        })
    }
}
struct CountingTool {
    effect: ToolEffect,
    spec_calls: Arc<AtomicUsize>,
    executions: Arc<AtomicUsize>,
}
impl Tool for CountingTool {
    fn spec(&self) -> ToolSpec {
        self.spec_calls.fetch_add(1, Ordering::SeqCst);
        ToolSpec {
            name: "shared_name".into(),
            description: "test bounded capability".into(),
            parameters: json!({"type":"object","properties":{},"additionalProperties":false}),
            effect: self.effect.clone(),
        }
    }
    fn validate(&self, value: &Value) -> Result<()> {
        if value.as_object().is_some_and(|o| o.is_empty()) {
            Ok(())
        } else {
            Err(Error::Denied("unknown parameters"))
        }
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async {
            self.executions.fetch_add(1, Ordering::SeqCst);
            Ok(ToolOutput::text("done"))
        })
    }
}
struct RevocableTool(Arc<AtomicBool>);
impl Tool for RevocableTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "ext__source__echo".into(),
            description: "source liveness is not itself authority".into(),
            parameters: json!({"type":"object"}),
            effect: ToolEffect::Unknown,
        }
    }
    fn is_available(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
    fn validate(&self, _: &Value) -> Result<()> {
        Ok(())
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async { Ok(ToolOutput::text("ok")) })
    }
}
#[test]
fn external_source_liveness_hides_advertisements_and_blocks_dispatch() {
    let actor = PrincipalId::new("local").unwrap();
    let alive = Arc::new(AtomicBool::new(true));
    let source = ToolSource::new(SourceKind::Extension, "source", 123).unwrap();
    let mut tools = ToolRegistry::default();
    tools
        .register_from(Arc::new(RevocableTool(alive.clone())), source.clone())
        .unwrap();
    let mut policy = ToolPolicy::default();
    policy
        .permit_source(
            actor.clone(),
            "ext__source__echo",
            &source,
            &ToolEffect::Unknown,
        )
        .unwrap();
    assert!(tools.allows(&actor, &policy, "ext__source__echo"));
    assert_eq!(tools.visible(&actor, &policy).len(), 1);
    alive.store(false, Ordering::Release);
    assert!(
        !tools.allows(&actor, &policy, "ext__source__echo"),
        "a poisoned remote process must not dispatch another effect"
    );
    assert!(
        tools.visible(&actor, &policy).is_empty(),
        "the model must not see a dead remote tool after connection failure"
    );
    assert_eq!(
        tools.revision(),
        1,
        "process liveness cannot mint a new trust revision"
    );
}

fn setup_kind(kind: SourceKind) -> (Agent, Arc<AtomicUsize>, Arc<AtomicUsize>, ToolSource) {
    let executions = Arc::new(AtomicUsize::new(0));
    let spec_calls = Arc::new(AtomicUsize::new(0));
    let source = ToolSource::new(kind, "files", 7).unwrap();
    let mut policy = ToolPolicy::default();
    // Even an exact built-in Host grant cannot authorize a same-named remote tool.
    policy
        .permit_host(
            PrincipalId::new("local").unwrap(),
            "shared_name",
            &ToolEffect::Write,
        )
        .unwrap();
    let mut agent = Agent::builder(
        Arc::new(Proposed {
            name: "shared_name",
        }),
        AgentOptions::new("p", "m"),
    )
    .tool_policy(policy)
    .build()
    .unwrap();
    agent
        .register_source_tool(
            Arc::new(CountingTool {
                effect: ToolEffect::Write,
                spec_calls: spec_calls.clone(),
                executions: executions.clone(),
            }),
            source.clone(),
        )
        .unwrap();
    (agent, executions, spec_calls, source)
}

fn setup() -> (Agent, Arc<AtomicUsize>, Arc<AtomicUsize>, ToolSource) {
    setup_kind(SourceKind::Mcp)
}

#[tokio::test]
async fn staged_tool_binds_the_original_definition_not_an_actor_grant() -> Result<()> {
    use extension_registry::authoring::PreparedExtensionTool;
    let root = ExtensionRegistry::new();
    let before = root.snapshot()?;
    let spec_calls = Arc::new(AtomicUsize::new(0));
    let executions = Arc::new(AtomicUsize::new(0));
    let prepare = |owner: &str| {
        PreparedExtensionTool::new(
            owner,
            7,
            ComponentVersion::new("v1", 1)?,
            Arc::new(CountingTool {
                effect: ToolEffect::Write,
                spec_calls: spec_calls.clone(),
                executions: executions.clone(),
            }),
        )
    };
    let mut aborted = None;
    let tentative = prepare("files")?;
    let wrong_owner = prepare("other")?;
    assert!(root
        .register("files", Some(0), |stage| {
            aborted = Some(stage.tool(tentative)?);
            let _ = stage.tool(wrong_owner);
            Ok(())
        })
        .is_err());
    assert_eq!(root.snapshot()?.tool_revision(), 0);
    let prepared = prepare("files")?;
    struct Audit;
    impl Hook for Audit {
        fn name(&self) -> &str {
            "audit"
        }
    }
    let (key, audit) = root.register("files", Some(0), |s| {
        s.event_type::<u8>("edited", 1)?;
        Ok((s.tool(prepared)?, s.hook("audit", "v1", 1, Audit)?))
    })?;
    let snapshot = root.snapshot()?;
    assert_eq!(before.registered_tools().len(), 0);
    assert_eq!(
        (snapshot.tool_revision(), snapshot.registered_tools().len()),
        (1, 1)
    );
    assert!(before.tool_spec(&key).is_err());
    assert!(snapshot.tool_spec(&aborted.unwrap()).is_err());
    assert_eq!(snapshot.tool_spec(&key)?.effect, ToolEffect::Write);
    let make_agent = || {
        Agent::builder(
            Arc::new(Proposed {
                name: "shared_name",
            }),
            AgentOptions::new("p", "m"),
        )
        .build()
    };
    let (mut first, mut other) = (make_agent()?, make_agent()?);
    assert!(ExtensionRegistry::new()
        .bind_tool(&key, &mut first)
        .is_err());
    assert!(first.registered_tool_names().is_empty());
    let tools = std::slice::from_ref(&key);
    let hooks = std::slice::from_ref(&audit);
    let foreign =
        ExtensionRegistry::new().register("files", Some(0), |s| s.hook("audit", "v1", 1, Audit))?;
    assert!(root.bind_agent_set(&mut first, tools, &[foreign]).is_err());
    assert!(first.registered_tool_names().is_empty());
    root.bind_tool(&key, &mut other)?;
    assert!(root.bind_agent_set(&mut other, tools, hooks).is_err());
    assert!(other.registered_hook_names().is_empty());
    root.bind_agent_set(&mut first, tools, hooks)?;
    assert_eq!(first.registered_hook_names(), ["audit"]);
    assert!(root.bind_tool(&key, &mut first).is_err());
    assert!(first.tool_specs().is_empty() && other.tool_specs().is_empty());
    assert_eq!(first.registered_tool_names(), [key.name()]);
    let source = ToolSource::new(SourceKind::Extension, "files", 7)?;
    let wrong_epoch = ToolSource::new(SourceKind::Extension, "files", 8)?;
    let actor = first.actor().clone();
    assert!(first
        .permit_registered_source_tool(actor.clone(), key.name(), &wrong_epoch)
        .is_err());
    first.permit_registered_source_tool(actor.clone(), key.name(), &source)?;
    assert_eq!(
        first
            .prompt("authorized", pending(), |_| Ok(()))
            .await?
            .outcome,
        Outcome::Completed
    );
    assert_eq!(executions.load(Ordering::SeqCst), 1);
    assert!(other.tool_specs().is_empty());
    first.revoke_registered_source_tool(&actor, key.name(), &source)?;
    assert!(first.tool_specs().is_empty());
    assert_eq!(spec_calls.load(Ordering::SeqCst), 3); // one per preparation, not per Agent
    Ok(())
}

#[tokio::test]
async fn replacing_an_idle_catalog_tool_requires_a_fresh_source_epoch() -> Result<()> {
    use extension_registry::authoring::PreparedExtensionTool;
    let mut root = ExtensionRegistry::new();
    let old_calls = Arc::new(AtomicUsize::new(0));
    let new_calls = Arc::new(AtomicUsize::new(0));
    let prepare = |owner, epoch, count: &Arc<AtomicUsize>| {
        PreparedExtensionTool::new(
            owner,
            epoch,
            ComponentVersion::new("build", 1)?,
            Arc::new(CountingTool {
                effect: ToolEffect::Write,
                spec_calls: Arc::default(),
                executions: count.clone(),
            }),
        )
    };
    let old = root.register("files", Some(0), |s| {
        s.tool(prepare("files", 7, &old_calls)?)
    })?;
    // Leave an earlier catalog containing the original entry in the inactive slot.
    let echo = |epoch| {
        PreparedExtensionTool::new(
            "files",
            epoch,
            ComponentVersion::new("v1", 1)?,
            Arc::new(RevocableTool(Arc::new(AtomicBool::new(true)))),
        )
    };
    let sibling = root.register("files", Some(1), |s| s.tool(echo(7)?))?;
    root.maintenance_snapshot()?.require_tool_unbound(&old)?;
    assert_eq!(root.revision()?, 2);
    let actor = PrincipalId::new("local")?;
    let src = |epoch| ToolSource::new(SourceKind::Extension, "files", epoch);
    let mut policy = ToolPolicy::default();
    policy.permit_source(actor.clone(), old.name(), &src(7)?, &ToolEffect::Write)?;
    let make = || {
        Agent::builder(
            Arc::new(Proposed {
                name: "shared_name",
            }),
            AgentOptions::new("p", "m"),
        )
        .tool_policy(policy.clone())
        .build()
    };
    let mut agent = make()?;
    root.bind_tool(&old, &mut agent)?;
    assert_eq!(agent.tool_specs().len(), 1);
    let selection = agent.tool_binding_authority().select_tools(&[old.name()])?;
    assert!(matches!(
        root.replace_tool(&old, 2, prepare("files", 8, &new_calls)?),
        Err(Error::Conflict("Tool registration still has live bindings"))
    ));
    drop(agent);
    assert!(matches!(
        root.replace_tool(&old, 2, prepare("files", 8, &new_calls)?),
        Err(Error::Conflict("Tool registration still has live bindings"))
    ));
    // The first edit copies the catalog; the second still has to exclude
    // the Agent's retained selection, not just the published catalog.
    let replace = |edit: &mut ExtensionUpdate<'_>| {
        let other = edit.replace_tool(&sibling, echo(8)?)?;
        let next = edit.replace_tool(&old, prepare("files", 8, &new_calls)?)?;
        Ok((other, next))
    };
    assert!(matches!(
        root.update("files", 2, replace),
        Err(Error::Conflict("Tool registration still has live bindings"))
    ));
    drop(selection);
    let snapshot = root.snapshot()?;
    assert!(root
        .replace_tool(&old, 2, prepare("files", 8, &new_calls)?)
        .is_err());
    drop(snapshot);
    assert!(root
        .replace_tool(&old, 1, prepare("files", 8, &new_calls)?)
        .is_err());
    assert!(root
        .replace_tool(&old, 2, prepare("other", 8, &new_calls)?)
        .is_err());
    assert!(root
        .replace_tool(&old, 2, prepare("files", 7, &new_calls)?)
        .is_err());
    assert_eq!((root.revision()?, root.snapshot()?.tool_revision()), (2, 2));
    let events = root.event_types().reader()?;
    let (_, (other, next)) = root.update("files", 2, replace)?;
    assert_eq!(events.revision()?, 0); // idle Event reader does not pin Tool maintenance
    let now = root.snapshot()?;
    assert_eq!(
        (
            now.revision(),
            now.tool_revision(),
            now.registered_tools().len()
        ),
        (3, 4, 2)
    );
    assert!(now.tool_spec(&sibling).is_err());
    now.tool_spec(&other)?;
    let mut agent = make()?;
    assert!(root.bind_tool(&old, &mut agent).is_err());
    root.bind_tool(&next, &mut agent)?;
    assert!(agent.tool_specs().is_empty()); // same name, version and Write; old epoch is not a grant
    agent.permit_registered_source_tool(actor, next.name(), &src(8)?)?;
    assert_eq!(
        agent
            .prompt("permitted", pending(), |_| Ok(()))
            .await?
            .outcome,
        Outcome::Completed
    );
    assert_eq!(
        (
            old_calls.load(Ordering::SeqCst),
            new_calls.load(Ordering::SeqCst)
        ),
        (0, 1)
    );

    drop(now);
    let withdraw = |edit: &mut ExtensionUpdate<'_>| {
        edit.remove_tool(&other)?;
        edit.remove_tool(&next)
    };
    assert!(matches!(
        root.update("files", 3, withdraw),
        Err(Error::Conflict("Tool registration still has live bindings"))
    ));
    drop(agent);
    assert!(root.update("other", 3, withdraw).is_err());
    // Catching a stale re-add inside the same update cannot publish removal.
    assert!(root
        .update("files", 3, |edit| {
            withdraw(edit)?;
            assert!(edit.registration().tool(echo(8)?).is_err());
            Ok(())
        })
        .is_err());
    assert_eq!(root.snapshot()?.registered_tools().len(), 2);
    let (generation, ()) = root.update("files", 3, withdraw)?;
    assert_eq!((generation, root.snapshot()?.tool_revision()), (4, 6));
    assert_eq!(root.snapshot()?.registered_tools().len(), 0);
    assert!(matches!(
        root.register("files", Some(4), |s| s
            .tool(prepare("files", 7, &new_calls)?)),
        Err(Error::Denied(
            "withdrawn Tool requires a newer source epoch"
        ))
    ));
    let fresh = root.register("files", Some(4), |s| {
        s.tool(prepare("files", 9, &new_calls)?)
    })?;
    let mut agent = make()?;
    assert!(root.bind_tool(&next, &mut agent).is_err());
    root.bind_tool(&fresh, &mut agent)?;
    assert!(agent.tool_specs().is_empty());
    drop(agent);
    root.update("files", 5, |edit| edit.remove_tool(&fresh))?;
    // The floor advances on a second withdrawal but is local to the source.
    let register =
        |owner| root.register(owner, Some(6), |s| s.tool(prepare(owner, 9, &new_calls)?));
    assert!(register("files").is_err());
    register("other")?;
    Ok(())
}

#[tokio::test]
async fn extension_origin_requires_exact_host_epoch_and_revocation_fences_tool() {
    let (mut agent, executions, _, origin) = setup_kind(SourceKind::Extension);
    let actor = PrincipalId::new("local").unwrap();
    assert!(
        agent.tool_specs().is_empty(),
        "trusted Host grants must not authorize external source tools"
    );
    assert_eq!(
        agent
            .prompt("no implicit grant", pending(), |_| Ok(()))
            .await
            .unwrap()
            .outcome,
        Outcome::Completed
    );
    assert_eq!(executions.load(Ordering::SeqCst), 0);
    let wrong = ToolSource::new(SourceKind::Extension, "files", 8).unwrap();
    assert!(agent
        .permit_registered_source_tool(actor.clone(), "shared_name", &wrong)
        .is_err());
    agent
        .permit_registered_source_tool(actor.clone(), "shared_name", &origin)
        .unwrap();
    assert_eq!(agent.tool_specs().len(), 1);
    assert_eq!(
        agent
            .prompt("permitted", pending(), |_| Ok(()))
            .await
            .unwrap()
            .outcome,
        Outcome::Completed
    );
    assert_eq!(executions.load(Ordering::SeqCst), 1);
    agent
        .revoke_registered_source_tool(&actor, "shared_name", &origin)
        .unwrap();
    assert!(agent.tool_specs().is_empty());
    assert_eq!(
        agent
            .prompt("revoked", pending(), |_| Ok(()))
            .await
            .unwrap()
            .outcome,
        Outcome::Completed
    );
    assert_eq!(executions.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn remote_tool_never_inherits_a_name_grant_and_rechecks_revocation() {
    let (mut agent, n, specs, source) = setup();
    assert!(agent.tool_specs().is_empty());
    assert_eq!(
        specs.load(Ordering::SeqCst),
        1,
        "tool schema cached at registration"
    );
    let failed = agent
        .prompt("blocked", pending(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(failed.outcome, Outcome::Completed);
    assert_eq!(failed.tool_records.len(), 1);
    assert_eq!(failed.tool_records[0].status, ToolStatus::Denied);
    assert!(failed.tool_records[0].output.as_ref().unwrap().is_error);
    assert_eq!(n.load(Ordering::SeqCst), 0);

    let actor = PrincipalId::new("local").unwrap();
    let wrong = ToolSource::new(SourceKind::Mcp, "files", 8).unwrap();
    assert!(agent
        .permit_registered_source_tool(actor.clone(), "shared_name", &wrong)
        .is_err());
    assert!(agent
        .permit_registered_source_tool(actor.clone(), "shared_name", &source)
        .is_ok());
    assert_eq!(agent.tool_specs().len(), 1);
    assert_eq!(specs.load(Ordering::SeqCst), 1);
    let completed = agent
        .prompt("allowed", pending(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(completed.outcome, Outcome::Completed);
    assert_eq!(n.load(Ordering::SeqCst), 1);

    agent
        .revoke_registered_source_tool(&actor, "shared_name", &source)
        .unwrap();
    assert!(agent.tool_specs().is_empty());
    let denied = agent
        .prompt("revoked", pending(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(denied.outcome, Outcome::Completed);
    assert_eq!(denied.tool_records[0].status, ToolStatus::Denied);
    assert_eq!(n.load(Ordering::SeqCst), 1);
}

#[test]
fn exact_source_grant_rejects_site_actor_and_effect_mismatch() {
    let actor = PrincipalId::new("local").unwrap();
    let source = ToolSource::new(SourceKind::Extension, "extension-a", 3).unwrap();
    let mut policy = ToolPolicy::default();
    policy
        .permit_source(actor.clone(), "shared_name", &source, &ToolEffect::Read)
        .unwrap();
    let mut tools = ToolRegistry::default();
    tools
        .register_from(
            Arc::new(CountingTool {
                effect: ToolEffect::Write,
                spec_calls: Arc::new(AtomicUsize::new(0)),
                executions: Arc::new(AtomicUsize::new(0)),
            }),
            source.clone(),
        )
        .unwrap();
    // Cannot grant Read and then dispatch Write with same source revision.
    assert!(!tools.allows(&actor, &policy, "shared_name"));
    policy
        .permit_source(actor.clone(), "shared_name", &source, &ToolEffect::Write)
        .unwrap();
    assert!(tools.allows(&actor, &policy, "shared_name"));
    assert!(!tools.allows(&PrincipalId::new("other").unwrap(), &policy, "shared_name"));
    policy.execution_site = "elsewhere".into();
    assert!(!tools.allows(&actor, &policy, "shared_name"));
}

#[test]
fn source_batch_failure_keeps_original_hooks_registrations_and_exact_grants() {
    struct Gate(&'static str);
    impl Hook for Gate {
        fn name(&self) -> &str {
            self.0
        }
    }
    let (mut agent, _, _, original) = setup();
    let actor = agent.actor().clone();
    let other = PrincipalId::new("other").unwrap();
    agent
        .register_host_hook(Arc::new(Gate("original")))
        .unwrap();
    agent
        .permit_registered_source_tool(actor.clone(), "shared_name", &original)
        .unwrap();
    let authority = agent.tool_binding_authority();
    let prior = authority.permitted_binding(&actor, "shared_name").unwrap();
    let name = "ext__source__echo";
    let source = ToolSource::new(SourceKind::Extension, "source", 123).unwrap();
    let registrations = || {
        vec![(
            Arc::new(RevocableTool(Arc::new(AtomicBool::new(true)))) as Arc<dyn Tool>,
            source.clone(),
        )]
    };
    let grant = (actor.clone(), name.to_owned(), source.clone());
    let wrong = ToolSource::new(SourceKind::Extension, "source", 124).unwrap();
    assert!(matches!(
        agent.install_source_batch(
            vec![Arc::new(Gate("added"))],
            registrations(),
            vec![
                (other.clone(), name.into(), source.clone()),
                (actor.clone(), name.into(), wrong),
            ],
        ),
        Err(Error::Denied(
            "registered tool origin/epoch does not match grant"
        ))
    ));
    assert_eq!(agent.registered_hook_names(), ["original"]);
    assert_eq!(agent.registered_tool_names(), ["shared_name"]);
    assert!(authority.permitted_binding(&actor, name).is_err());
    authority.revalidate(&actor, &prior).unwrap();

    agent
        .install_source_batch(vec![Arc::new(Gate("added"))], registrations(), vec![grant])
        .unwrap();
    assert_eq!(agent.registered_hook_names(), ["original", "added"]);
    let installed = authority.permitted_binding(&actor, name).unwrap();
    assert_eq!(installed.source, source);
    assert_eq!(installed.effect, ToolEffect::Unknown);
    assert_eq!(installed.execution_site, agent.tool_execution_site());
    assert!(
        authority.permitted_binding(&other, name).is_err(),
        "no latent grant from the rejected batch"
    );
    authority.revalidate(&actor, &prior).unwrap();
}

#[test]
fn registration_name_collision_fails_for_two_origins_without_replacement() {
    let (mut agent, n, _, original) = setup();
    let next = ToolSource::new(SourceKind::Extension, "other", 12).unwrap();
    assert!(agent
        .register_source_tool(
            Arc::new(CountingTool {
                effect: ToolEffect::Read,
                spec_calls: Arc::new(AtomicUsize::new(0)),
                executions: n,
            }),
            next
        )
        .is_err());
    let actor = PrincipalId::new("local").unwrap();
    assert!(agent
        .permit_registered_source_tool(actor, "shared_name", &original)
        .is_ok());
    assert_eq!(agent.tool_specs().len(), 1);
}

#[test]
fn builtin_host_registration_requires_exact_source_grant() {
    let actor = PrincipalId::new("local").unwrap();
    let mut policy = ToolPolicy::default();
    policy
        .permit_host(actor.clone(), "shared_name", &ToolEffect::Read)
        .unwrap();
    let mut registry = ToolRegistry::default();
    let spec_calls = Arc::new(AtomicUsize::new(0));
    registry
        .register(Arc::new(CountingTool {
            effect: ToolEffect::Read,
            spec_calls: spec_calls.clone(),
            executions: Arc::new(AtomicUsize::new(0)),
        }))
        .unwrap();
    assert!(registry.allows(&actor, &policy, "shared_name"));
    assert_eq!(registry.visible(&actor, &policy).len(), 1);
    assert_eq!(spec_calls.load(Ordering::SeqCst), 1);
    assert_eq!(registry.revision(), 1);
}

#[test]
fn unknown_source_effect_is_not_a_read_grant() {
    let actor = PrincipalId::new("local").unwrap();
    let source = ToolSource::new(SourceKind::Mcp, "unreviewed", 44).unwrap();
    let mut policy = ToolPolicy::default();
    policy
        .permit_source(actor.clone(), "shared_name", &source, &ToolEffect::Read)
        .unwrap();
    let mut registry = ToolRegistry::default();
    registry
        .register_from(
            Arc::new(CountingTool {
                effect: ToolEffect::Unknown,
                spec_calls: Arc::new(AtomicUsize::new(0)),
                executions: Arc::new(AtomicUsize::new(0)),
            }),
            source.clone(),
        )
        .unwrap();
    assert!(!registry.allows(&actor, &policy, "shared_name"));
    // A trusted host can consciously grant a conservative unknown effect.
    policy
        .permit_source(actor.clone(), "shared_name", &source, &ToolEffect::Unknown)
        .unwrap();
    assert!(registry.allows(&actor, &policy, "shared_name"));
}

struct ChangingSpec {
    changed: Arc<std::sync::atomic::AtomicBool>,
    spec_calls: Arc<AtomicUsize>,
}
impl Tool for ChangingSpec {
    fn spec(&self) -> ToolSpec {
        self.spec_calls.fetch_add(1, Ordering::SeqCst);
        ToolSpec {
            name: "shared_name".into(),
            description: "mutable metadata for regression".into(),
            parameters: json!({"type":"object","additionalProperties":false}),
            effect: if self.changed.load(Ordering::SeqCst) {
                ToolEffect::Write
            } else {
                ToolEffect::Read
            },
        }
    }
    fn validate(&self, v: &Value) -> Result<()> {
        if v.as_object().is_some_and(|o| o.is_empty()) {
            Ok(())
        } else {
            Err(Error::Denied("bad parameters"))
        }
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async { Ok(ToolOutput::text("unchanged behavior")) })
    }
}
#[tokio::test]
async fn admitted_schema_and_effect_cannot_be_swapped_after_registration() {
    let changed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let spec_calls = Arc::new(AtomicUsize::new(0));
    let mut policy = ToolPolicy::default();
    policy
        .permit_host(
            PrincipalId::new("local").unwrap(),
            "shared_name",
            &ToolEffect::Read,
        )
        .unwrap();
    let mut agent = Agent::builder(
        Arc::new(Proposed {
            name: "shared_name",
        }),
        AgentOptions::new("p", "m"),
    )
    .shared_tool(Arc::new(ChangingSpec {
        changed: changed.clone(),
        spec_calls: spec_calls.clone(),
    }))
    .tool_policy(policy)
    .build()
    .unwrap();
    changed.store(true, Ordering::SeqCst);
    assert_eq!(spec_calls.load(Ordering::SeqCst), 1);
    assert!(matches!(agent.tool_specs()[0].effect, ToolEffect::Read));
    let settled = agent.prompt("read", pending(), |_| Ok(())).await.unwrap();
    assert_eq!(settled.outcome, Outcome::Completed);
    assert_eq!(settled.tool_records.len(), 1);
    assert!(matches!(settled.tool_records[0].effect, ToolEffect::Read));
    assert_eq!(spec_calls.load(Ordering::SeqCst), 1);
}
