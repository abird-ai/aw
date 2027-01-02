use aw_agent_core::{
    Agent, AgentOptions, Input, ModelCall, ModelFuture, ModelOutput, Provider, Result, ToolEffect,
};
use aw_mcp::{Mcp, Options};
use std::sync::Arc;

struct NoInference;
impl Provider for NoInference {
    fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        panic!("retrieval cannot invoke a model")
    }
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node executable"]
async fn named_peer_separates_tools_prompts_and_exact_resource_reads() -> Result<()> {
    const URI: &str = "docs://review/result";
    let docs = Mcp::from_options(Options {
        stdio: vec![format!("docs={}", std::env::var("AW_NODE").unwrap())],
        args: vec![format!(
            "docs={}/tests/fixtures/review-peer.mjs",
            env!("CARGO_MANIFEST_DIR")
        )],
        ..Default::default()
    })?
    .allow_tools(["lookup"])
    .allow_prompts(["review"])
    .allow_resources([URI])
    .allow_templates(["document"])
    .connect()
    .await?;
    let mut agent = Agent::builder()
        .model(Arc::new(NoInference), AgentOptions::new("fixture", "local"))
        .build()?;
    let tools = docs.tools();
    assert_eq!(tools.install(&mut agent)?, 1);
    assert!(tools.install(&mut agent).is_err());
    let specs = agent.tool_specs();
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].name, "mcp__docs__lookup");
    assert_eq!(specs[0].effect, ToolEffect::Unknown);
    assert_eq!(docs.prompts().list().await?.len(), 1);
    assert_eq!(docs.resources().list().await?.len(), 1);
    assert_eq!(docs.resources().templates().await?.len(), 1);
    let document = |name: &str| docs.resources().template("document")?.arg("name", name);
    assert!(document("other")?.resolve().await.is_err());
    assert_eq!(
        document("result")?.resolve().await?[0].text.as_deref(),
        Some("unresolved")
    );
    assert!(docs.prompts().get("unselected").is_err());
    assert!(docs.prompts().get("review")?.resolve().await.is_err());
    assert!(docs.resources().read("docs://review/other").await.is_err());
    assert_eq!(
        docs.resources().read(URI).await?[0].text.as_deref(),
        Some("unresolved")
    );
    let reviewed = docs
        .prompts()
        .get("review")?
        .arg("path", "src/lib.rs")?
        .resolve_pinned()
        .await?;
    let prompt = reviewed.rows()?;
    assert_eq!(reviewed.source(), docs.source());
    assert_eq!(prompt.len(), 2);
    assert_eq!(prompt[0].role.as_deref(), Some("user"));
    assert_eq!(prompt[1].role.as_deref(), Some("assistant"));
    assert_eq!(prompt[1].server, "docs");
    // Only the reviewed user field enters a working copy. No synthetic
    // assistant message, remote instructions, new grant or model request.
    let input = reviewed.project(|source, rows| {
        assert_eq!(source, docs.source());
        assert_eq!(rows[0].role.as_deref(), Some("user"));
        let path = rows[0].text.as_deref().unwrap();
        assert_eq!(path, "src/lib.rs");
        Ok(Input::follow_up(format!("Review {path}")))
    })?;
    assert_eq!(input.into_text()?.1, "Review src/lib.rs");
    let stale = docs
        .prompts()
        .get("review")?
        .arg("path", "must-not-leave")?;
    assert_eq!(
        docs.resources().read(URI).await?[0].text.as_deref(),
        Some("src/lib.rs")
    );
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while !agent.tool_specs().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("Tool notification must invalidate the original offer");
    assert!(stale.resolve().await.is_err());
    assert!(reviewed.project::<()>(|_, _| panic!("expired")).is_err());
    assert!(docs.prompts().get("review").is_err());
    assert_eq!(
        docs.resources().read(URI).await?[0].text.as_deref(),
        Some("src/lib.rs")
    );
    let mut second = Agent::builder()
        .model(Arc::new(NoInference), AgentOptions::new("fixture", "local"))
        .build()?;
    assert!(tools.install(&mut second).is_err());
    assert!(second.registered_tool_names().is_empty());
    let pending = document("result")?;
    let guide = docs.resources().read_pinned(URI).await?;
    assert!(guide
        .project(|_, rows| {
            assert_eq!(rows[0].uri.as_deref(), Some(URI));
            docs.revoke();
            Ok(())
        })
        .is_err());
    assert!(guide.rows().is_err());
    assert!(pending.resolve().await.is_err());
    assert!(docs.resources().read(URI).await.is_err());
    assert!(agent.turns().is_empty());
    Ok(())
}
