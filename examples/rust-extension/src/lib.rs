//! An ordinary Rust library publishing a typed Hook definition with the public aw SDK.
//! The literal gate is a mechanics example, NOT a production secret detector.
use aw_agent_core::{
    extension_registry::Extension, Error, ExtensionRegistration, Hook, HookContext, HookEvent,
    HookFlow, HookFuture, HookKey, Message, Result, Role,
};

pub struct PolicyExtension;
impl Extension for PolicyExtension {
    const ID: &'static str = "example-policy";
    const REVISION: &'static str = "v1";
    type Handles = HookKey<ExamplePolicy>;

    fn register(&self, stage: &mut ExtensionRegistration<'_>) -> Result<Self::Handles> {
        stage.hook("prompt", Self::REVISION, 1, ExamplePolicy)
    }
}

pub struct ExamplePolicy;
impl Hook for ExamplePolicy {
    fn name(&self) -> &str {
        "example-policy"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            match event {
                HookEvent::Prompt {
                    input,
                    mut messages,
                } => {
                    if input.contains("DEMO_BLOCK") {
                        return Err(Error::Denied(
                            "example policy rejected this demonstration marker",
                        ));
                    }
                    messages.insert(
                        0,
                        Message::text(
                            u64::MAX,
                            Role::System,
                            "Keep the response brief. Do not claim to have executed tools.",
                        ),
                    );
                    Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })))
                }
                other => Ok(HookFlow::Next(Some(other))),
            }
        })
    }
}
