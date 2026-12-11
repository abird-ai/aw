//! Run with `cargo run -p aw-sdk-example`. No HTTP, CLI editor or server dependency.
mod fixture;

use aw_agent_core::{Agent, AgentEvent, AgentOptions, ExtensionRegistry, Result};
use aw_example_extension::PolicyExtension;
use fixture::LocalFixture;
use std::{future::pending, sync::Arc};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let registry = ExtensionRegistry::new();
    let key = registry.install("example-policy", "v1", Some(0), &PolicyExtension)?;
    let mut agent = Agent::builder(Arc::new(LocalFixture), AgentOptions::new("fixture", "echo"))
        .shared_hook(registry.snapshot()?.hook(&key)?)
        .build()?;
    let turn = agent
        .prompt("Hello from another Rust crate.", pending(), |event| {
            if let AgentEvent::Delta { text, .. } = event {
                print!("{text}");
            }
            Ok(())
        })
        .await?;
    println!(
        "\nOutcome: {:?}; retained turns: {}",
        turn.outcome,
        agent.turns().len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn publishing_a_native_unit_does_not_activate_its_hook() -> Result<()> {
        let root = ExtensionRegistry::new();
        let before = root.snapshot()?;
        let mut agent =
            Agent::builder(Arc::new(LocalFixture), AgentOptions::new("fixture", "echo")).build()?;
        for (id, rev) in [("other-policy", "v1"), ("example-policy", "v2")] {
            assert!(matches!(
                root.install(id, rev, Some(0), &PolicyExtension),
                Err(aw_agent_core::Error::Denied(
                    "native Extension selection mismatch"
                ))
            ));
        }
        let key = root.install("example-policy", "v1", Some(0), &PolicyExtension)?;
        assert!(before.hook(&key).is_err());
        assert!(root
            .install("example-policy", "v1", Some(1), &PolicyExtension)
            .is_err());
        assert_eq!(root.revision()?, 1);

        let answer = agent
            .prompt("DEMO_BLOCK", pending(), |_| Ok(()))
            .await?
            .answer;
        assert!(answer.contains("[SDK fixture, not an LLM]"));
        agent.register_host_extension(root.snapshot()?.hook(&key)?)?;
        let result = agent.prompt("DEMO_BLOCK", pending(), |_| Ok(())).await;
        assert!(matches!(
            result,
            Err(aw_agent_core::Error::Denied(
                "example policy rejected this demonstration marker"
            ))
        ));
        assert_eq!(agent.turns().len(), 1);
        Ok(())
    }
}
