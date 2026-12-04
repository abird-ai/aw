//! Run with `cargo run -p aw-sdk-example`. No HTTP, CLI editor or server dependency.
mod fixture;

use aw_agent_core::{Agent, AgentEvent, AgentOptions, Result};
use aw_example_extension::ExamplePolicy;
use fixture::LocalFixture;
use std::{future::pending, sync::Arc};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut agent = Agent::builder(Arc::new(LocalFixture), AgentOptions::new("fixture", "echo"))
        .extension(ExamplePolicy)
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
