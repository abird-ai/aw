//! Request views and non-transferable authority for one provider invocation.
use super::{
    target::ModelFacts, AdmittedInvocation, InvocationContext, ToolInputLimit, TurnOptions,
};
use crate::{Error, Message, Result, ToolSpec};
use std::sync::LazyLock;

static PLAIN: LazyLock<TurnOptions> = LazyLock::new(TurnOptions::default);

/// Preflight sees ordering, formats and lengths, never user text or payload bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputDescriptor {
    Text,
    Media { mime: &'static str, bytes: usize },
}

pub struct ModelIntent<'a> {
    model: &'a str,
    source: &'a TurnOptions,
    #[cfg(feature = "prompt-image")]
    controls: Option<TurnOptions>,
}

impl<'a> ModelIntent<'a> {
    pub fn new(model: &'a str, options: &'a TurnOptions) -> Self {
        Self {
            model,
            source: options,
            #[cfg(feature = "prompt-image")]
            controls: options.has_input_parts().then(|| TurnOptions {
                // A timed take can include private coordinates and samples.
                generation: if options.is_live() {
                    None
                } else {
                    options.generation.clone()
                },
                #[cfg(feature = "structured-output")]
                output_schema: options.output_schema.clone(),
                output: options.output,
                ..Default::default()
            }),
        }
    }
    pub fn model(&self) -> &'a str {
        self.model
    }
    pub fn has_input_parts(&self) -> bool {
        self.source.has_input_parts()
    }

    /// Check the original input budgets without exposing the payload to the adapter.
    pub fn validate_input_parts(&self) -> Result<()> {
        self.source.validate_input_parts()
    }

    #[cfg(feature = "prompt-image")]
    pub fn check_model_input(&self, facts: &ModelFacts) -> Result<()> {
        self.source.check_model_input(facts)
    }

    /// Ordinary input is one text part. An explicit sequence keeps all boundaries.
    pub fn inputs(&self) -> impl Iterator<Item = InputDescriptor> + 'a {
        let plain = (!self.has_input_parts())
            .then_some(InputDescriptor::Text)
            .into_iter();
        #[cfg(feature = "prompt-image")]
        {
            use super::PromptPart;
            plain.chain(
                self.source
                    .image
                    .iter()
                    .map(|image| InputDescriptor::Media {
                        mime: "image/png",
                        bytes: image.bytes().len(),
                    })
                    .chain(self.source.parts.iter().map(|part| match part {
                        PromptPart::Text(_) => InputDescriptor::Text,
                        PromptPart::Media(media) => InputDescriptor::Media {
                            mime: media.mime_type(),
                            bytes: media.bytes().len(),
                        },
                    })),
            )
        }
        #[cfg(not(feature = "prompt-image"))]
        plain
    }

    /// Only settings cross this boundary. No original prompt part is reachable.
    pub fn options(&self) -> &TurnOptions {
        #[cfg(feature = "prompt-image")]
        if let Some(controls) = &self.controls {
            return controls;
        }
        self.source
    }

    /// A provider implementing just ordinary text can opt into declarations.
    pub fn text(&self, supports_tools: bool) -> Result<RequestSupport> {
        if !self.source.is_empty() {
            return Err(Error::Unavailable(
                "selected provider does not support the requested Turn options",
            ));
        }
        Ok(RequestSupport::text(supports_tools))
    }
}

/// Effective constraints, not permission to disclose a message or use a tool.
#[derive(Debug)]
pub struct RequestSupport {
    pub(crate) tools: bool,
    pub(crate) facts: Option<ModelFacts>,
    pub(crate) limit: ToolInputLimit,
    pub(crate) rich_output: bool,
}

impl RequestSupport {
    pub fn text(supports_tools: bool) -> Self {
        Self {
            tools: supports_tools,
            facts: None,
            limit: ToolInputLimit::Unrestricted,
            rich_output: false,
        }
    }

    pub fn supports_tools(&self) -> bool {
        self.tools && self.limit == ToolInputLimit::Unrestricted
    }
    pub fn tool_limit(&self) -> ToolInputLimit {
        self.limit
    }
    pub fn facts(&self) -> Option<&ModelFacts> {
        self.facts.as_ref()
    }

    pub fn with_facts(mut self, facts: ModelFacts, limit: ToolInputLimit) -> Self {
        // Unlike a missing declaration protocol, a model refusal also rules out history.
        self.limit = if facts.supports_tools == Some(false) {
            ToolInputLimit::NoTools
        } else {
            limit
        };
        self.facts = Some(facts);
        self
    }

    /// Confirm the precise requested output combination, not just its individual kinds.
    pub fn with_output(mut self) -> Self {
        self.rich_output = true;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryKind {
    Opening,
    ToolRound,
}

/// Immutable projection shared by the codec, sizing and retry comparison.
pub struct ModelRequest<'a> {
    model: &'a str,
    messages: &'a [Message],
    tools: &'a [ToolSpec],
    options: &'a TurnOptions,
}

impl<'a> ModelRequest<'a> {
    pub fn new(model: &'a str, messages: &'a [Message], tools: &'a [ToolSpec]) -> Self {
        Self {
            model,
            messages,
            tools,
            options: &PLAIN,
        }
    }
    pub(crate) fn for_attempt(
        context: &'a InvocationContext,
        messages: &'a [Message],
        tools: &'a [ToolSpec],
        options: &'a TurnOptions,
    ) -> Self {
        Self {
            model: &context.identity.model,
            messages,
            tools,
            options,
        }
    }
    pub fn model(&self) -> &'a str {
        self.model
    }
    /// Timed data is available only to the admitted finite adapter.
    #[cfg(feature = "realtime")]
    pub fn timeline(&self) -> Option<&'a crate::realtime::Timeline> {
        self.options.generation().ok().flatten()
    }

    pub fn messages(&self) -> &'a [Message] {
        self.messages
    }
    pub fn tools(&self) -> &'a [ToolSpec] {
        self.tools
    }
    pub fn options(&self) -> &'a TurnOptions {
        self.options
    }
}

enum Access<'a> {
    Direct,
    Bound(&'a InvocationContext),
    Admitted(AdmittedInvocation<'a>),
}

/// Forward this whole value through async setup. An identity alone never
/// grants access to an Agent's private continuation or disclosure window.
pub struct ModelCall<'a> {
    request: ModelRequest<'a>,
    access: Access<'a>,
}

impl<'a> ModelCall<'a> {
    pub fn direct(model: &'a str, messages: &'a [Message], tools: &'a [ToolSpec]) -> Self {
        Self {
            request: ModelRequest::new(model, messages, tools),
            access: Access::Direct,
        }
    }
    pub fn bound(
        context: &'a InvocationContext,
        messages: &'a [Message],
        tools: &'a [ToolSpec],
        options: &'a TurnOptions,
    ) -> Self {
        Self {
            request: ModelRequest::for_attempt(context, messages, tools, options),
            access: Access::Bound(context),
        }
    }
    pub(crate) fn admitted(invocation: AdmittedInvocation<'a>, request: ModelRequest<'a>) -> Self {
        Self {
            request,
            access: Access::Admitted(invocation),
        }
    }

    pub fn request(&self) -> &ModelRequest<'a> {
        &self.request
    }
    pub fn context(&self) -> Option<&'a InvocationContext> {
        match &self.access {
            Access::Direct => None,
            Access::Bound(ctx) => Some(ctx),
            Access::Admitted(invocation) => Some(invocation.context()),
        }
    }
    pub fn admission(&self) -> Option<&AdmittedInvocation<'a>> {
        match &self.access {
            Access::Admitted(a) => Some(a),
            _ => None,
        }
    }
    /// Require Agent admission, not merely a bound identity. Still revalidate at dispatch.
    pub fn require_admission(&self) -> Result<&AdmittedInvocation<'a>> {
        self.admission()
            .ok_or(Error::Denied("Agent invocation admission required"))
    }
    pub fn revalidate(&self) -> Result<()> {
        if let Some(a) = self.admission() {
            a.revalidate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Role, ToolCall};

    #[test]
    fn model_refusal_excludes_history_even_without_declarations() {
        let mut assistant = Message::text(1, Role::Assistant, "");
        assistant.tool_calls.push(ToolCall {
            id: "a".into(),
            name: "read".into(),
            arguments: serde_json::json!({}),
        });
        let mut result = Message::text(2, Role::Tool, "done");
        result.tool_call_id = Some("a".into());
        let history = [assistant, result];
        crate::validate_messages(&history).unwrap();
        let support = |tools| {
            RequestSupport::text(false).with_facts(
                ModelFacts {
                    supports_tools: tools,
                    ..Default::default()
                },
                ToolInputLimit::HistoryOnly,
            )
        };
        assert!(support(None).tool_limit().accepts(&history, &[]));
        assert!(!support(Some(false)).tool_limit().accepts(&history, &[]));
    }
}
