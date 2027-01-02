use aw_agent_core::{
    Agent, AgentOptions, ModelCall, ModelFuture, ModelOutput, ModelReply, SessionJournal, Usage,
};
use aw_store::api::{OpenedBranch, SessionBinding};
use std::{path::Path, sync::Arc};

struct Echo;
impl aw_agent_core::Provider for Echo {
    fn invoke<'a>(&'a self, _: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            out.text("kept")?;
            Ok(ModelReply::answer(Usage {
                input_tokens: Some(1),
                output_tokens: Some(1),
            }))
        })
    }
}

pub fn binding(root: &Path) -> SessionBinding {
    SessionBinding {
        working_directory: root.into(),
        tool_root: root.into(),
        system_prompt: String::new(),
        profile_hint: "fixture".into(),
        model_hint: "m".into(),
        destination_fingerprint: "0".repeat(64),
    }
}
pub async fn drive(branch: OpenedBranch) {
    let SessionJournal::Recorded(history, journal) = branch.journal() else {
        panic!("recording owner required")
    };
    let mut agent = Agent::builder()
        .model(Arc::new(Echo), AgentOptions::new("fixture", "m"))
        .build()
        .unwrap();
    agent.load_history(history, Some(journal)).unwrap();
    let turn = agent.prompt("first").await.unwrap();
    assert_eq!(turn.record().answer, "kept");
    drop(agent);
}
