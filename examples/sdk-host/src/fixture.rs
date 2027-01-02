use aw_agent_core::{
    InputDescriptor, ModelCall, ModelFuture, ModelIntent, ModelOutput, ModelReply, Provider,
    RequestSupport, Result,
};

pub struct LocalFixture;

impl Provider for LocalFixture {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        // Echo the ordered transcript and attachment sizes, never decode or infer.
        intent.validate_input_parts()?;
        if intent.options().is_empty() {
            Ok(RequestSupport::text(false))
        } else {
            intent.text(false)
        }
    }

    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            call.revalidate()?;
            let request = call.request();
            let messages = request.messages();
            let model = request.model();
            out.text("[SDK fixture, not an LLM] ")?;
            out.text(model)?;
            out.text(": ")?;
            out.text(messages.last().map_or("", |m| m.content.as_str()))?;
            for part in ModelIntent::new(model, request.options()).inputs() {
                if let InputDescriptor::Media { mime, bytes } = part {
                    out.text(&format!("\n{mime}: {bytes} bytes"))?;
                }
            }
            Ok(ModelReply::answer(Default::default()))
        })
    }
}
