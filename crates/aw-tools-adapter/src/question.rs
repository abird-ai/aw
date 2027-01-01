//! Human input for the current Turn. The original ToolRecord publishes the question and its call ID.
use aw_agent_core::{
    resident::{EffectPort, WorkerBinding, WorkerTool},
    Error, JournalFuture, Result, Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput,
    ToolRecord, ToolSource, ToolSpec, ToolStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{future::Future, pin::Pin, sync::Arc};

pub const ASK_USER: &str = "ask_user";
pub(crate) const WORKER: &str = "aw.question.v1";
const MAX_QUESTION_BYTES: usize = 2048;
const MAX_OPTIONS: usize = 8;
const MAX_OPTION_BYTES: usize = 128;
const MAX_STEP_BYTES: usize = 256;

/// Wait for the host's acceptance of an answer to this exact Turn and tool call.
/// The host checks the original scope and authority. Answer delivery is a separate
/// same-Turn input, so successful completion returns no answer text.
pub trait QuestionResponder: Send + Sync {
    fn wait<'a>(
        &'a self,
        ctx: &'a ToolContext,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
}

tokio::task_local! {
    static RESPONDER: Arc<dyn QuestionResponder>;
}

/// Enable required questions only while driving this owner's original Turn.
pub async fn with_responder<F: Future>(
    responder: Arc<dyn QuestionResponder>,
    drive: F,
) -> F::Output {
    RESPONDER.scope(responder, drive).await
}

/// Application-supplied wording and suggested answers. Clients also accept free text.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UserQuestion<'a> {
    pub question: &'a str,
    #[serde(borrow, default)]
    pub options: Vec<&'a str>,
    /// Application-authored description of the next decision that requires an answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_for: Option<&'a str>,
}

impl<'a> UserQuestion<'a> {
    fn parse(args: &'a Value) -> Result<Self> {
        let input = Self::deserialize(args)
            .map_err(|_| Error::Protocol("invalid ask_user question or options"))?;
        if input.question.trim().is_empty()
            || input.question.len() > MAX_QUESTION_BYTES
            || input.question.chars().any(|c| c.is_control() && c != '\n')
            || input.options.len() > MAX_OPTIONS
        {
            return Err(Error::Protocol("invalid ask_user question or options"));
        }
        if args.get("wait_for").is_some_and(Value::is_null)
            || input.wait_for.is_some_and(|step| {
                step.trim().is_empty()
                    || step.len() > MAX_STEP_BYTES
                    || step.chars().any(char::is_control)
            })
        {
            return Err(Error::Protocol("invalid ask_user dependent step"));
        }
        for (i, option) in input.options.iter().enumerate() {
            if option.trim().is_empty()
                || option.len() > MAX_OPTION_BYTES
                || option.chars().any(char::is_control)
                || input.options[..i]
                    .iter()
                    .any(|prior| prior.trim() == option.trim())
            {
                return Err(Error::Protocol("invalid ask_user option"));
            }
        }
        Ok(input)
    }

    /// Project a stock question from its owner's authenticated native tool record.
    pub fn from_record(record: &'a ToolRecord) -> Option<Self> {
        if record.call.name != ASK_USER
            || record.effect != ToolEffect::Control
            || record.authored.is_some()
        {
            return None;
        }
        let question = Self::parse(&record.call.arguments).ok()?;
        match (&record.status, &record.output) {
            (ToolStatus::Running | ToolStatus::Interrupted, None)
                if question.wait_for.is_some() =>
            {
                Some(question)
            }
            (ToolStatus::Succeeded, Some(output))
                if !output.is_error
                    && !output.truncated
                    && output.content == receipt(&record.call.id, question.wait_for.is_some()) =>
            {
                Some(question)
            }
            _ => None,
        }
    }
}

fn receipt(call_id: &str, answered: bool) -> String {
    let status = if answered { "answered" } else { "pending" };
    json!({"status": status, "call_id": call_id}).to_string()
}

fn requires_answer(ctx: &ToolContext, arguments: &Value) -> Result<bool> {
    ctx.check_cancellation()?;
    if ctx.actor != ctx.identity.actor
        || ctx.source != ToolSource::trusted_host()
        || ctx.effect != ToolEffect::Control
    {
        return Err(Error::Denied("ask_user requires its native host grant"));
    }
    Ok(UserQuestion::parse(arguments)?.wait_for.is_some())
}

async fn respond(ctx: &ToolContext, required: bool) -> Result<()> {
    if !required {
        return Ok(());
    }
    let responder = RESPONDER
        .try_with(Arc::clone)
        .map_err(|_| Error::Unavailable("required question needs a responder for this Turn"))?;
    tokio::select! {
        biased;
        () = ctx.cancelled() => return Err(Error::Cancelled),
        result = responder.wait(ctx) => result?,
    }
    ctx.check_cancellation()
}

pub struct AskUser;

impl Tool for AskUser {
    fn worker_binding(&self) -> Option<WorkerBinding> {
        Some(WorkerBinding {
            implementation: WORKER.into(),
            config: Value::Null,
        })
    }

    fn worker_effect<'a>(
        &'a self,
        ctx: ToolContext,
        arguments: &'a Value,
        request: &'a Value,
    ) -> JournalFuture<'a, Value> {
        Box::pin(async move {
            if request != arguments {
                return Err(Error::Denied("ask_user request differs from admitted call"));
            }
            let required = requires_answer(&ctx, arguments)?;
            if let Some(gate) = &ctx.live_step_gate {
                gate.allow_tool(ASK_USER, &ctx.source, &ctx.effect)?;
                ctx.check_cancellation()?;
            }
            respond(&ctx, required).await?;
            // Only acknowledge acceptance. The answer remains a same-Turn input.
            Ok(Value::Null)
        })
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: ASK_USER.into(),
            description: "Ask the user a question in this Turn. Returns a pending call ID immediately unless wait_for names a decision that requires the reply. Replies arrive as same-Turn inputs with question_call_id and answer.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "question": {"type":"string", "minLength":1, "maxLength":MAX_QUESTION_BYTES,
                        "description":"Question for the user, up to 2048 UTF-8 bytes."},
                    "wait_for": {"type":"string", "minLength":1, "maxLength":MAX_STEP_BYTES,
                        "description":"Name the next decision that requires the user’s answer. With a responder, this call waits while independent Jobs continue. Omit for an optional question."},
                    "options": {"type":"array", "maxItems":MAX_OPTIONS, "uniqueItems":true,
                        "items":{"type":"string", "minLength":1, "maxLength":MAX_OPTION_BYTES},
                        "description":"Optional suggested answers of up to 128 UTF-8 bytes each. A free-text answer is always available."}
                },
                "additionalProperties": false,
                "required": ["question"]
            }),
            effect: ToolEffect::Control,
        }
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        UserQuestion::parse(arguments).map(|_| ())
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let required = requires_answer(&ctx, arguments)?;
            respond(&ctx, required).await?;
            Ok(ToolOutput::text(receipt(&ctx.call_id, required)))
        })
    }
}

pub(crate) fn worker(definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
    if definition.implementation != WORKER
        || !definition.config.is_null()
        || definition.spec.name != ASK_USER
        || definition.spec.effect != ToolEffect::Control
        || definition.ceiling != AskUser.result_ceiling_bytes()
    {
        return Err(Error::Denied("invalid ask_user worker binding"));
    }
    Ok(Arc::new(WorkerQuestion { port }))
}

struct WorkerQuestion {
    port: Arc<dyn EffectPort>,
}

impl Tool for WorkerQuestion {
    fn spec(&self) -> ToolSpec {
        AskUser.spec()
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        AskUser.validate(arguments)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let required = requires_answer(&ctx, arguments)?;
            if !self.port.call(&ctx.call_id, arguments)?.is_null() {
                return Err(Error::Protocol("invalid ask_user acknowledgement"));
            }
            ctx.check_cancellation()?;
            Ok(ToolOutput::text(receipt(&ctx.call_id, required)))
        })
    }
}
