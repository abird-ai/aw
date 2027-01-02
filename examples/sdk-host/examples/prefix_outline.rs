//! Preview the local Agent's old prompts without running a summarizer or changing its history.
#[path = "../src/fixture.rs"]
mod fixture;

use aw_agent_core::{
    compaction::{CompactionPrefix, Compactor},
    Agent, AgentOptions, CompactionPolicy, ComponentVersion, Error, ExtensionRegistry, Result,
};
use std::sync::Arc;

struct Outline;
impl Compactor for Outline {
    fn project(&self, prefix: CompactionPrefix<'_>) -> Result<String> {
        let mut turns = prefix.turns();
        let count = turns.len();
        let last = turns
            .next_back()
            .ok_or(Error::Protocol("empty outline prefix"))?;
        Ok(format!(
            "{count} earlier attempts; last prompt (Turn {}): {}",
            last.id, last.prompt
        ))
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let root = ExtensionRegistry::new();
    let outline = root.register("sdk-demo", None, |stage| {
        stage.compactor(
            "outline",
            ComponentVersion::new("v1", 1)?,
            Arc::new(Outline),
        )
    })?;
    let mut agent = Agent::builder()
        .model(
            Arc::new(fixture::LocalFixture),
            AgentOptions::new("fixture", "echo"),
        )
        .build()?;
    for prompt in ["Choose a color", "Remember blue", "Keep this turn verbatim"] {
        agent.prompt(prompt).await?.into_record();
    }
    let policy = CompactionPolicy {
        keep_recent: 1,
        ..Default::default()
    };
    let preview = root
        .snapshot()?
        .preview_compaction(&outline, &policy, &agent.history_state())?;
    println!(
        "{}\nPrefix SHA-256: {}\nOriginal Agent turns: {}",
        preview.text,
        preview.source_sha256,
        agent.turns().len()
    );
    Ok(())
}
