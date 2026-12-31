use aw_agent_core::{ModelCall, ModelFuture, ModelOutput, ModelReply, Provider};

pub struct LocalFixture;

impl Provider for LocalFixture {
    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        let messages = call.request().messages();
        let model = call.request().model();
        Box::pin(async move {
            out.text("[SDK fixture, not an LLM] ")?;
            out.text(model)?;
            out.text(": ")?;
            out.text(messages.last().map_or("", |m| m.content.as_str()))?;
            Ok(ModelReply::answer(Default::default()))
        })
    }
}
