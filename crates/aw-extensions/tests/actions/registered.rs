use super::*;
use aw_agent_core::{
    extension_registry::authoring::PreparedExtensionTool, Agent, AgentOptions, ComponentVersion,
    PrincipalId, Tool, ToolContext, ToolEffect, ToolFuture, ToolSpec,
};

struct Inert(&'static str, Option<bool>);
impl Tool for Inert {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.0.into(),
            description: "not for the peer".into(),
            parameters: json!({"type":"object"}),
            effect: ToolEffect::Read,
        }
    }
    fn is_available(&self) -> bool {
        self.1
            .expect("registration inspection must not probe Tools")
    }
    fn validate(&self, _: &Value) -> aw_agent_core::Result<()> {
        panic!("unexpected Tool validation")
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        panic!("not a Tool invocation port")
    }
}

async fn inventory(
    registry: &ExtensionRegistry,
    revision: &str,
    arg: Option<&str>,
) -> Arc<ProcessAction> {
    let mut opts = Options {
        abi: Some(3),
        processes: vec![format!("inventory={}", std::env::var("AW_NODE").unwrap())],
        pins: vec![format!("inventory={revision}")],
        child_args: vec![concat!(
            "inventory=",
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/process-extension-ts/registered-tools.mts"
        )
        .into()],
        ..Default::default()
    };
    opts.child_args
        .extend(arg.map(|s| format!("inventory={s}")));
    let handles = install_process_actions(registry, registry.revision().unwrap(), &opts)
        .await
        .unwrap();
    registry.snapshot().unwrap().action(&handles[0]).unwrap()
}

fn make() -> Agent {
    Agent::builder(Arc::new(NoInference), AgentOptions::new("fixture", "model"))
        .build()
        .unwrap()
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn registered_inspection_releases_only_exact_pins_from_the_original_agent() {
    let registry = ExtensionRegistry::new();
    let action = inventory(&registry, "demo.1", None).await;
    let mut agent = make();
    let actor = agent.actor().clone();
    let prepare = |name| {
        PreparedExtensionTool::new(
            "metrics",
            4,
            ComponentVersion::new("r2", 1).unwrap(),
            Arc::new(Inert(name, None)),
        )
    };
    let (count, private) = registry
        .register("metrics", Some(registry.revision().unwrap()), |stage| {
            Ok((
                stage.tool(prepare("count")?)?,
                stage.tool(prepare("private")?)?,
            ))
        })
        .unwrap();
    registry.bind_tool(&count, &mut agent).unwrap();
    registry.bind_tool(&private, &mut agent).unwrap();
    agent
        .register_source_tool(
            Arc::new(Inert("unversioned", None)),
            aw_agent_core::ToolSource::new(
                aw_agent_kernel::capability::SourceKind::Extension,
                "metrics",
                4,
            )
            .unwrap(),
        )
        .unwrap();
    let cancel = CancellationToken::new();
    let call = || ctx(&cancel, None);
    let release = |names: &[&str]| call().with_registered_tools(&actor, &agent, names);
    assert!(call()
        .with_registered_tools(&PrincipalId::new("other").unwrap(), &agent, &["count"])
        .is_err());
    assert!(release(&["count", "count"]).is_err());
    assert!(release(&["unknown"]).is_err());
    assert!(matches!(
        release(&["count", "unversioned"]),
        Err(Error::Denied(
            "Tool inspection requires a version-pinned Extension Tool"
        ))
    ));
    assert_eq!(
        action.run(call(), input("")).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    let get = |c| action.invoke(c, input(""));
    assert_eq!(
        get(release(&[]).unwrap()).await.unwrap().unwrap().get(),
        "[]"
    );
    let selected = get(release(&["count"]).unwrap()).await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(selected.get().as_str().unwrap()).unwrap(),
        json!([{"owner":"metrics","role":"tool","id":"count","revision":"r2","contract_version":1}])
    );
    let probes = actions().await;
    for (index, request) in [
        (1, "registered"),
        (0, "callable"),
        (0, "visible"),
        (0, "set-visible"),
    ] {
        assert_eq!(
            probes[index]
                .invoke(release(&["count"]).unwrap(), input(request))
                .await
                .unwrap(),
            Err(Fault::PermissionDenied)
        );
    }
    let old = release(&["count"]).unwrap();
    let source = aw_agent_core::ToolSource::new(
        aw_agent_kernel::capability::SourceKind::Extension,
        "metrics",
        4,
    )
    .unwrap();
    agent
        .permit_registered_source_tool(actor.clone(), "count", &source)
        .unwrap();
    let while_granted = call()
        .with_registered_tools(&actor, &agent, &["count"])
        .unwrap();
    agent
        .revoke_registered_source_tool(&actor, "count", &source)
        .unwrap();
    assert_eq!(get(while_granted).await.unwrap().unwrap(), selected);

    drop(agent);
    let mut successor = make();
    assert_eq!(successor.actor(), &actor);
    registry.bind_tool(&count, &mut successor).unwrap();
    assert_eq!(get(old).await.unwrap(), Err(Fault::PermissionDenied));
    let fresh = call()
        .with_registered_tools(&actor, &successor, &["count"])
        .unwrap();
    assert_eq!(get(fresh).await.unwrap().unwrap(), selected);
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn process_inspection_borrows_one_native_view_not_a_visibility_grant(
) -> aw_agent_core::Result<()> {
    use aw_agent_core::{
        Hook, HookContext, HookEvent, HookFuture, HookStage, ToolSelection, ToolSource,
        ToolVisibilityScope,
    };
    use aw_agent_kernel::capability::SourceKind;
    use aw_control::process_extension::ToolView;

    struct Inspect {
        action: Arc<ProcessAction>,
        focus: Arc<ProcessAction>,
        probe: Arc<ProcessAction>,
        scope: ToolSelection,
        visibility: ToolVisibilityScope,
    }
    impl Hook for Inspect {
        fn name(&self) -> &str {
            "inspect"
        }
        fn wants_stage(&self, stage: HookStage) -> bool {
            stage == HookStage::Context
        }
        fn tool_scope(&self) -> Option<&ToolSelection> {
            Some(&self.scope)
        }
        fn tool_visibility_scope(&self) -> Option<&ToolVisibilityScope> {
            Some(&self.visibility)
        }
        fn on_hook<'a>(&'a self, context: HookContext<'a>, _: HookEvent) -> HookFuture<'a> {
            Box::pin(async move {
                let tools = context.tools.unwrap();
                let cancel = CancellationToken::new();
                let release = |view| ctx(&cancel, None).with_tool_view(tools, view);
                let visible = release(ToolView::Visible)?;
                assert!(release(ToolView::Callable)?
                    .with_tool_view(tools, ToolView::Visible)
                    .is_err());
                assert_eq!(
                    self.action
                        .invoke(release(ToolView::Callable)?, input("registered"))
                        .await?,
                    Err(Fault::PermissionDenied)
                );
                let expected = json!([{"owner":"metrics","role":"tool","id":"count","revision":"r2","contract_version":1}]);
                let before = self
                    .action
                    .invoke(release(ToolView::Visible)?, input("visible"))
                    .await?
                    .unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(before.get().as_str().unwrap()).unwrap(),
                    expected
                );

                let visibility = context.tool_visibility.unwrap();
                let call = || ActionInvocation {
                    nested_calls: 2,
                    ..ctx(&cancel, None)
                };
                // A live read alone cannot authorize even a well-formed restriction.
                assert_eq!(
                    self.focus
                        .invoke(
                            call().with_tool_view(tools, ToolView::Visible)?,
                            input("other")
                        )
                        .await?,
                    Err(Fault::PermissionDenied)
                );
                assert!(matches!(
                    self.action
                        .invoke_with_tool_visibility(call(), input("visible"), tools, visibility)
                        .await,
                    Err(Error::Denied(_))
                ));
                // Wrong revision consumes the offer. A second empty list would
                // otherwise hide every scoped Tool with the spare credit.
                assert_eq!(
                    self.probe
                        .invoke_with_tool_visibility(
                            call(),
                            input("substitute-pin"),
                            tools,
                            visibility
                        )
                        .await?
                        .unwrap()
                        .get(),
                    "denied"
                );
                let focus = |owner: &'static str| {
                    self.focus
                        .invoke_with_tool_visibility(call(), input(owner), tools, visibility)
                };
                assert_eq!(focus("metrics").await?.unwrap(), before);
                assert!(tools.is_visible("ext__metrics__count"));
                assert_eq!(focus("other").await?.unwrap().get(), "[]");
                assert!(visibility
                    .restrict_visible(&["ext__metrics__count"])
                    .is_err());
                // Prepared before the Action restriction, read by the peer afterwards.
                assert_eq!(
                    self.action
                        .invoke(visible, input("visible"))
                        .await?
                        .unwrap()
                        .get(),
                    "[]"
                );
                assert_eq!(
                    self.action
                        .invoke(release(ToolView::Callable)?, input("callable"))
                        .await?
                        .unwrap(),
                    before
                );
                Err(Error::Denied("inspection complete"))
            })
        }
    }
    let registry = ExtensionRegistry::new();
    let action = inventory(&registry, "demo.3", Some("--live")).await;
    let focus = inventory(&ExtensionRegistry::new(), "demo.4", Some("--focus")).await;
    let probe = actions().await.remove(0);
    let mut agent = make();
    let names = ["ext__metrics__count", "ungranted", "offline"];
    let source = ToolSource::new(SourceKind::Extension, "metrics", 4)?;
    let keys = registry.register("metrics", Some(registry.revision()?), |stage| {
        names
            .iter()
            .map(|&name| {
                let prepared = PreparedExtensionTool::new(
                    "metrics",
                    4,
                    ComponentVersion::new("r2", 1)?,
                    Arc::new(Inert(name, Some(name != "offline"))),
                )?;
                stage.tool(if name == names[0] {
                    prepared.with_local_id("count")?
                } else {
                    prepared
                })
            })
            .collect::<aw_agent_core::Result<Vec<_>>>()
    })?;
    for key in &keys {
        registry.bind_tool(key, &mut agent)?;
        if key.name() != "ungranted" {
            agent.permit_registered_source_tool(agent.actor().clone(), key.name(), &source)?;
        }
    }
    let authority = agent.tool_binding_authority();
    agent.register_host_hook(Arc::new(Inspect {
        action,
        focus,
        probe,
        scope: authority.select_tools(&names)?,
        visibility: authority.authorize_tool_visibility(&names)?,
    }))?;
    assert!(matches!(
        agent
            .prompt("inspect", std::future::pending(), |_| Ok(()))
            .await,
        Err(Error::Denied("inspection complete"))
    ));
    assert!(agent.turns().is_empty());
    Ok(())
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn tool_and_model_disclosure_share_a_budget_but_not_authority() {
    use aw_agent_core::{AccountDescriptor, ProviderAccounts};
    let registry = ExtensionRegistry::new();
    let list = inventory(&registry, "demo.2", Some("--with-models")).await;
    let mut agent = make();
    let pin = PreparedExtensionTool::new(
        "metrics",
        4,
        ComponentVersion::new("r2", 1).unwrap(),
        Arc::new(Inert("count", None)),
    )
    .unwrap();
    let key = registry
        .register("metrics", Some(registry.revision().unwrap()), |stage| {
            stage.tool(pin)
        })
        .unwrap();
    registry.bind_tool(&key, &mut agent).unwrap();
    let actor = agent.actor();
    let model = agent.default_selection().unwrap();
    let cancel = CancellationToken::new();
    let call = |nested_calls| ActionInvocation {
        nested_calls,
        ..ctx(&cancel, None)
    };
    let tools = || {
        call(2)
            .with_registered_tools(actor, &agent, &["count"])
            .unwrap()
    };
    let models = || call(2).with_models(actor, &model, &[]).unwrap();
    let bob = PrincipalId::new("bob").unwrap();
    let accounts = ProviderAccounts::new("fixture").unwrap();
    accounts
        .register(
            AccountDescriptor::personal("bob-account", bob.clone(), "fixture", ["review".into()]),
            Arc::new(NoInference),
        )
        .unwrap();
    let foreign = accounts.select(&bob, "bob-account", "review").unwrap();
    assert!(matches!(
        tools().with_models(&bob, &foreign, &[]),
        Err(Error::Denied(
            "callback releases belong to different callers"
        ))
    ));
    assert!(matches!(
        models().with_models(actor, &model, &[]),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        tools().with_registered_tools(actor, &agent, &[]),
        Err(Error::Conflict(_))
    ));
    for one in [tools(), models()] {
        assert_eq!(
            list.invoke(one, input("")).await.unwrap(),
            Err(Fault::PermissionDenied)
        );
    }
    for both in [
        models()
            .with_registered_tools(actor, &agent, &["count"])
            .unwrap(),
        tools().with_models(actor, &model, &[]).unwrap(),
    ] {
        let body = list.invoke(both, input("")).await.unwrap().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(body.get().as_str().unwrap()).unwrap(),
            json!({"tools":[{"owner":"metrics","role":"tool","id":"count","revision":"r2","contract_version":1}], "models":{"models":["model"],"selected":"model"}})
        );
    }
    // This peer deliberately sends the second request even after the first consumes its last credit.
    let probes = actions().await;
    let one_credit = call(1)
        .with_models(actor, &model, &[])
        .unwrap()
        .with_registered_tools(actor, &agent, &["count"])
        .unwrap();
    assert!(matches!(
        probes[0].invoke(one_credit, input("mixed-budget")).await,
        Err(Error::Limit("nested callback calls exhausted"))
    ));
    assert!(!probes[1].is_available());
    assert!(list.is_available());
}
