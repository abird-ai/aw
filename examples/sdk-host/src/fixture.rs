use aw_agent_core::{CompletionFuture, CompletionMeta, DeltaSink, Message, Provider};

pub struct LocalFixture;

impl Provider for LocalFixture {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            sink("[SDK fixture, not an LLM] ")?;
            sink(model)?;
            sink(": ")?;
            sink(messages.last().map_or("", |m| m.content.as_str()))?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                ..Default::default()
            })
        })
    }
}
