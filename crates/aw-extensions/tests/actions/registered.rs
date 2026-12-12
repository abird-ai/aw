use super::*;
use aw_agent_core::{
    extension_registry::authoring::PreparedExtensionTool, Agent, AgentOptions, ComponentVersion,
    PrincipalId, Tool, ToolContext, ToolEffect, ToolFuture, ToolSpec,
};

struct Inert(&'static str);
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
        panic!("registration inspection must not probe Tools")
    }
    fn validate(&self, _: &Value) -> aw_agent_core::Result<()> {
        panic!("unexpected Tool validation")
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        panic!("not a Tool invocation port")
    }
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn registered_inspection_releases_only_exact_pins_from_the_original_agent() {
    let registry = ExtensionRegistry::new();
    let opts = Options {
        abi: Some(3),
        processes: vec![format!("inventory={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["inventory=demo.1".into()],
        child_args: vec![concat!(
            "inventory=",
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/process-extension-ts/registered-tools.mts"
        )
        .into()],
        ..Default::default()
    };
    let handles = install_process_actions(&registry, 0, &opts).await.unwrap();
    let action = registry.snapshot().unwrap().action(&handles[0]).unwrap();
    let make = || {
        Agent::builder(Arc::new(NoInference), AgentOptions::new("fixture", "model"))
            .build()
            .unwrap()
    };
    let mut agent = make();
    let actor = agent.actor().clone();
    let prepare = |name| {
        PreparedExtensionTool::new(
            "metrics",
            4,
            ComponentVersion::new("r2", 1).unwrap(),
            Arc::new(Inert(name)),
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
            Arc::new(Inert("unversioned")),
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
