//! Typed authored instructions on the original Prompt Hook path.
//!
//! Programs contribute ordered system-prefix text; they receive no accepted
//! history, source payloads, View handles or authority. Source selection and
//! disclosure remain with the original Agent/journal. This is not the broader
//! ContextProgram contract. Native programs are trusted code; the existing Hook
//! dispatcher owns their deadlines, cancellation and final event validation.

use crate::{
    limits::{MAX_CONTEXT_BYTES, MAX_MESSAGES, MAX_PROMPT_BYTES},
    Error, Extension, HookContext, HookEvent, HookFlow, HookFuture, HookStage, Message, Result,
    Role, ToolSelection,
};
use std::{future::Future, pin::Pin};

pub type InstructionFuture<'a> =
    Pin<Box<dyn Future<Output = Result<InstructionProjection>> + Send + 'a>>;

/// Original prompt, immutable provenance and optional scoped Tool metadata.
/// No history/source bytes or invocation authority are exposed.
#[derive(Clone, Copy, Debug)]
pub struct InstructionInput<'a> {
    prompt: &'a str,
    context: HookContext<'a>,
}

impl<'a> InstructionInput<'a> {
    pub fn prompt(&self) -> &'a str {
        self.prompt
    }

    pub fn context(&self) -> HookContext<'a> {
        self.context
    }
}

/// Ordered, owner-authored instruction prefixes. Cannot replace accepted
/// messages or construct another role, tool call or provider-private field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstructionProjection {
    prefixes: Vec<String>,
}

impl InstructionProjection {
    /// Empty projections are valid. The joined context has its own remaining
    /// byte/message budget, checked again by the original Prompt path.
    pub fn new(prefixes: Vec<String>) -> Result<Self> {
        if prefixes.len() > MAX_MESSAGES {
            return Err(Error::Limit("too many instruction prefixes"));
        }
        if prefixes
            .iter()
            .any(|prefix| prefix.len() > MAX_PROMPT_BYTES)
        {
            return Err(Error::Limit("instruction prefix exceeds 128 KiB"));
        }
        let bytes = prefixes
            .iter()
            .try_fold(0usize, |bytes, prefix| bytes.checked_add(prefix.len()))
            .ok_or(Error::Limit("instruction size overflow"))?;
        if bytes > MAX_CONTEXT_BYTES {
            return Err(Error::Limit("instruction prefixes exceed context limit"));
        }
        Ok(Self { prefixes })
    }

    pub fn prefixes(&self) -> &[String] {
        &self.prefixes
    }
}

/// Native authored instructions, with no implicit source read or paid-work port.
/// Registration/preparation never invokes project. Execution uses the
/// original Hook dispatcher; this trait does not promise callback effect-freedom.
pub trait InstructionProgram: Send + Sync {
    /// Optional disclosure scope captured from the original Agent. Inspection is
    /// supplied only by its Prompt preparation; this grants no Tool invocation.
    fn tool_scope(&self) -> Option<&ToolSelection> {
        None
    }

    fn project<'a>(&'a self, input: InstructionInput<'a>) -> InstructionFuture<'a>;
}

/// Adapts one instruction program to the existing exact native Hook registry.
/// The original Agent validates the Hook name and owns its place in the chain.
pub struct InstructionHook<P> {
    name: String,
    program: P,
}

impl<P: InstructionProgram> InstructionHook<P> {
    pub fn new(name: impl Into<String>, program: P) -> Self {
        Self {
            name: name.into(),
            program,
        }
    }
}

impl<P: InstructionProgram> Extension for InstructionHook<P> {
    fn name(&self) -> &str {
        &self.name
    }

    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == HookStage::Prompt
    }

    fn tool_scope(&self) -> Option<&ToolSelection> {
        self.program.tool_scope()
    }

    fn on_hook<'a>(&'a self, mut context: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        context.tool_visibility = None;
        Box::pin(async move {
            let HookEvent::Prompt { input, messages } = event else {
                return Ok(HookFlow::Next(Some(event)));
            };
            let projection = self
                .program
                .project(InstructionInput {
                    prompt: &input,
                    context,
                })
                .await?;
            let count = messages
                .len()
                .checked_add(projection.prefixes.len())
                .ok_or(Error::Limit("instruction context count overflow"))?;
            if count > MAX_MESSAGES {
                return Err(Error::Limit("instruction context exceeds message limit"));
            }
            let bytes = projection
                .prefixes
                .iter()
                .map(String::len)
                .chain(messages.iter().map(Message::context_bytes))
                .try_fold(0usize, usize::checked_add)
                .ok_or(Error::Limit("instruction context size overflow"))?;
            if bytes > MAX_CONTEXT_BYTES {
                return Err(Error::Limit("instruction context exceeds byte limit"));
            }
            let messages = if projection.prefixes.is_empty() {
                messages
            } else {
                let mut projected = Vec::with_capacity(count);
                projected.extend(
                    projection
                        .prefixes
                        .into_iter()
                        .map(|prefix| Message::text(0, Role::System, prefix)),
                );
                projected.extend(messages);
                projected
            };
            crate::validate_messages(&messages)?;
            Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, PrincipalId};
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };

    fn identity() -> InvocationIdentity {
        let actor = PrincipalId::new("author").unwrap();
        InvocationIdentity {
            actor: actor.clone(),
            account_id: "personal".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor),
            credential_custody: CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "model".into(),
            grant_revision: 1,
        }
    }

    fn context(identity: &InvocationIdentity) -> HookContext<'_> {
        HookContext {
            tools: None,
            tool_visibility: None,
            turn_id: 17,
            continuation: None,
            profile: "personal",
            model: &identity.model,
            identity,
        }
    }

    struct Prefixes {
        prefixes: Vec<String>,
        seen: Arc<Mutex<Vec<(String, u64)>>>,
    }

    impl InstructionProgram for Prefixes {
        fn project<'a>(&'a self, input: InstructionInput<'a>) -> InstructionFuture<'a> {
            Box::pin(async move {
                self.seen
                    .lock()
                    .unwrap()
                    .push((input.prompt().to_owned(), input.context().turn_id));
                assert_eq!(input.context().identity.account_id, "personal");
                assert!(input.context().tools.is_none());
                assert!(input.context().tool_visibility.is_none());
                InstructionProjection::new(self.prefixes.clone())
            })
        }
    }

    fn prompt() -> HookEvent {
        let mut accepted = Message::text(12, Role::Assistant, "accepted reply");
        accepted.name = Some("original-speaker".into());
        HookEvent::Prompt {
            input: "original prompt".into(),
            messages: vec![
                Message::text(10, Role::System, "original instructions"),
                Message::text(11, Role::User, "accepted user"),
                accepted,
                Message::text(13, Role::User, "original prompt"),
            ],
        }
    }

    #[tokio::test]
    async fn ordered_prefixes_preserve_original_prompt_and_accepted_tail() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let hook: Arc<dyn Extension> = Arc::new(InstructionHook::new(
            "authored",
            Prefixes {
                prefixes: vec!["first instruction".into(), "second instruction".into()],
                seen: seen.clone(),
            },
        ));
        assert!(hook.tool_scope().is_none());
        assert!(hook.tool_visibility_scope().is_none());
        assert!(hook.wants_stage(HookStage::Prompt));
        assert!(!hook.wants_stage(HookStage::Step));
        let original = prompt();
        let next = crate::hooks::dispatch_extension(
            &[hook],
            context(&identity()),
            original.clone(),
            Duration::from_secs(1),
            None,
        )
        .await
        .unwrap();
        HookEvent::validate_next(&original, &next).unwrap();
        let messages = next.prompt().unwrap();
        assert_eq!(messages.len(), 6);
        assert_eq!(messages[0].content, "first instruction");
        assert_eq!(messages[1].content, "second instruction");
        assert_eq!(messages[0].role, Role::System);
        assert_eq!(messages[1].role, Role::System);
        assert!(messages[..2]
            .iter()
            .all(|message| message.provider_context.is_none()
                && message.tool_call_id.is_none()
                && message.tool_calls.is_empty()));
        assert_eq!(&*seen.lock().unwrap(), &[("original prompt".into(), 17)]);
    }

    #[tokio::test]
    async fn scoped_instructions_keep_original_owner_and_tool_free_dispatch() {
        struct ScopedPrefixes {
            scope: ToolSelection,
            prefixes: Prefixes,
        }
        impl InstructionProgram for ScopedPrefixes {
            fn tool_scope(&self) -> Option<&ToolSelection> {
                Some(&self.scope)
            }
            fn project<'a>(&'a self, input: InstructionInput<'a>) -> InstructionFuture<'a> {
                self.prefixes.project(input)
            }
        }
        let registry = crate::ToolRegistry::default();
        let policy = crate::ToolPolicy::default();
        let authority = crate::tool::ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        let scope = authority.select_tools(&[]).unwrap();
        let identity = identity();
        let visibility = crate::tool::NativeToolVisibilityState::default();
        let visibility_scope = authority.authorize_tool_visibility(&[]).unwrap();
        let host = crate::tool::NativeToolInspectionHost {
            registry: &registry,
            authority: &authority,
            actor: &identity.actor,
            policy: &policy,
            declarations: crate::tool::NativeToolDeclarations::Prompt {
                selected: None,
                visibility: Some(&visibility),
            },
            gate: None,
        };
        let mut ctx = context(&identity);
        ctx.tools = Some(host.scoped(&scope).unwrap());
        ctx.tool_visibility = Some(host.scoped_visibility(&visibility_scope).unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let hook = |scope| -> Arc<dyn Extension> {
            Arc::new(InstructionHook::new(
                "scoped",
                ScopedPrefixes {
                    scope,
                    prefixes: Prefixes {
                        prefixes: vec!["owner-authored".into()],
                        seen: seen.clone(),
                    },
                },
            ))
        };
        let chain = vec![hook(scope.clone())];
        crate::extension::validate_tool_scopes(&chain, &authority, &registry).unwrap();
        let original = prompt();
        let next = crate::hooks::dispatch_extension(
            &chain,
            ctx,
            original.clone(),
            Duration::from_secs(1),
            None,
        )
        .await
        .unwrap();
        HookEvent::validate_next(&original, &next).unwrap();
        assert_eq!(next.prompt().unwrap()[0].content, "owner-authored");
        assert_eq!(seen.lock().unwrap().len(), 1);
        let HookFlow::Next(Some(direct)) = chain[0]
            .on_hook(HookContext { tools: None, ..ctx }, original.clone())
            .await
            .unwrap()
        else {
            panic!("direct instruction projection must continue");
        };
        HookEvent::validate_next(&original, &direct).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 2);

        let foreign = crate::tool::ToolBindingAuthority::default();
        foreign.publish(&registry, &policy).unwrap();
        let chain = vec![hook(foreign.select_tools(&[]).unwrap())];
        assert!(crate::extension::validate_tool_scopes(&chain, &authority, &registry).is_err());
        assert!(crate::hooks::dispatch_extension_with_tools(
            &chain,
            ctx,
            original,
            Duration::from_secs(1),
            None,
            host,
        )
        .await
        .is_err());
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn empty_projection_preserves_context_and_other_stages_skip_program() {
        assert!(InstructionProjection::default().prefixes().is_empty());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let hook = InstructionHook::new(
            "empty",
            Prefixes {
                prefixes: Vec::new(),
                seen: seen.clone(),
            },
        );
        let original = prompt();
        let HookFlow::Next(Some(next)) = hook
            .on_hook(context(&identity()), original.clone())
            .await
            .unwrap()
        else {
            panic!("empty projection must continue");
        };
        HookEvent::validate_next(&original, &next).unwrap();
        assert_eq!(next.prompt().unwrap().len(), 4);
        let event = HookEvent::Step {
            kind: crate::DecisionKind::Side,
            phase: crate::DecisionPhase::Before,
            evidence: "original evidence".into(),
        };
        let HookFlow::Next(Some(next)) = hook
            .on_hook(context(&identity()), event.clone())
            .await
            .unwrap()
        else {
            panic!("non-Prompt events must continue");
        };
        HookEvent::validate_next(&event, &next).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn projection_reuses_instruction_and_context_bounds() {
        assert!(matches!(
            InstructionProjection::new(vec![String::new(); MAX_MESSAGES + 1]),
            Err(Error::Limit(_))
        ));
        assert!(matches!(
            InstructionProjection::new(vec!["x".repeat(MAX_PROMPT_BYTES + 1)]),
            Err(Error::Limit(_))
        ));
        assert!(matches!(
            InstructionProjection::new(vec![
                "x".repeat(MAX_PROMPT_BYTES);
                MAX_CONTEXT_BYTES / MAX_PROMPT_BYTES + 1
            ]),
            Err(Error::Limit(_))
        ));
        assert!(InstructionProjection::new(vec![
            "x".repeat(MAX_PROMPT_BYTES);
            MAX_CONTEXT_BYTES / MAX_PROMPT_BYTES
        ])
        .is_ok());
    }

    #[tokio::test]
    async fn valid_projection_cannot_exceed_remaining_context_budget() {
        for prefixes in [
            vec![String::new(); MAX_MESSAGES],
            vec!["x".repeat(MAX_PROMPT_BYTES); MAX_CONTEXT_BYTES / MAX_PROMPT_BYTES],
        ] {
            InstructionProjection::new(prefixes.clone()).unwrap();
            let hook: Arc<dyn Extension> = Arc::new(InstructionHook::new(
                "bounded",
                Prefixes {
                    prefixes,
                    seen: Arc::new(Mutex::new(Vec::new())),
                },
            ));
            assert!(matches!(
                crate::hooks::dispatch_extension(
                    &[hook],
                    context(&identity()),
                    prompt(),
                    Duration::from_secs(1),
                    None,
                )
                .await,
                Err(Error::Limit(_))
            ));
        }
    }

    #[tokio::test]
    async fn instruction_future_uses_original_hook_deadline() {
        struct Pending;
        impl InstructionProgram for Pending {
            fn project<'a>(&'a self, _: InstructionInput<'a>) -> InstructionFuture<'a> {
                Box::pin(std::future::pending())
            }
        }
        let hook: Arc<dyn Extension> = Arc::new(InstructionHook::new("pending", Pending));
        assert!(matches!(
            crate::hooks::dispatch_extension(
                &[hook],
                context(&identity()),
                prompt(),
                Duration::from_millis(1),
                None,
            )
            .await,
            Err(Error::Timeout)
        ));
    }
}
