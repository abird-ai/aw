//! Explicitly selected, versioned process extensions. Options run OS-user
//! trusted code. ABI 3 hosts can instead select a prepared Linux sandbox.
//! Discovery never grants hooks or tools.
//! The normal Agent owns all provider, effect-journal and authorization steps.
#![forbid(unsafe_code)]

use aw_agent_core::{
    agent::Agent,
    extension::{Hook, HookContext, HookEvent, HookFuture},
    tool::{
        ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSource, ToolSpec,
        MAX_TOOL_ARGUMENT_BYTES, MAX_TOOL_RESULT_BYTES,
    },
    CancellationToken, Error, Result, Tool,
};
use aw_agent_kernel::{
    capability::SourceKind,
    hook_contract::{HookFlow, Stage},
};
use aw_control::{bounded_json_size, process_extension::encode_frame};
use aw_process::{ContainmentRequirement, Process, ProtocolStdout, MAX_STDIN_WRITE};
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, OnceLock,
    },
    task::{Wake, Waker},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    sync::Mutex,
};

mod action;
mod agent_members;
mod callback;
mod definitions;
mod discovery;
#[cfg(feature = "store-events")]
mod event_page;
mod handler;
#[cfg(feature = "native-ui")]
mod interaction;
mod launch;
mod model_read;
mod process_stop;
#[cfg(feature = "store-state")]
mod state;
mod tool_call;
mod tool_inspect;
pub use action::{ActionInvocation, ProcessAction};
pub use agent_members::{ProcessAgentHook, ProcessAgentView, ProcessTool, ProcessViewRequest};
#[cfg(feature = "native-ui")]
pub use agent_members::{ProcessStatus, ProcessStatusRequest};
pub use callback::{ProcessInvocation, ReleasedSetting, ScopedProcessInvocation};
pub use definitions::{ProcessDefinitions, SelectedInertDefinitions};
pub use discovery::{inspect_definitions, DEFINITION_ABI};
#[cfg(feature = "store-events")]
pub use event_page::ReleasedEventPage;
pub use handler::{
    install_process_actions, install_process_callback_set, install_process_callbacks,
    install_process_handler, install_process_members, install_process_offer,
    InstalledProcessCallbackSet, InstalledProcessCallbacks, InstalledProcessMembers,
    ProcessHandler, ProcessInstallation, ProcessReplacement, ProcessWorkOwner,
    SelectedProcessHandler, SelectedProcessMembers,
};
pub use launch::ProcessLaunch;
#[cfg(all(target_os = "linux", feature = "linux-sandbox"))]
pub use launch::SandboxedExtension;

const ABI: u32 = 2;
const MAX_SERVERS: usize = 8;
const MAX_FRAME: usize = aw_control::process_extension::MAX_FRAME_BYTES;
const MAX_MANIFEST: usize = aw_control::process_extension::MAX_MANIFEST_BYTES;
const MAX_TOOLS: usize = 32;
const MAX_TOOL_NAME: usize = 40;
const MAX_PROMPT_NAME: usize = 48;
const MAX_PROMPT_ARGS: usize = 16;
const MAX_HOOKS: usize = 3;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

fn label(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

#[derive(Clone, Debug, clap::Subcommand)]
pub enum Action {
    /// Render an explicitly named advertised text template as untrusted data.
    Render {
        server: String,
        prompt: String,
        #[arg(value_name = "NAME=VALUE")]
        args: Vec<String>,
    },
}

#[derive(Clone, Debug, clap::Args, Default)]
#[group(skip)]
pub struct Options {
    /// Required wire ABI (default: 2). Stock CLI ABI 3 is discovery only; no probing or fallback.
    #[arg(long = "extension-abi", value_name = "VERSION")]
    pub abi: Option<u32>,
    /// Opt into one absolute external program: ID=/ABS/PROGRAM (no shell/PATH lookup).
    #[arg(long = "extension-process", value_name = "ID=/ABS/PROGRAM")]
    pub processes: Vec<String>,
    /// Require this selected process to describe exactly ID and REVISION (metadata, not attestation).
    #[arg(long = "extension-pin", value_name = "ID=REVISION")]
    pub pins: Vec<String>,
    /// Repeatable literal child argument: ID=ARG, no interpolation or shell.
    #[arg(long = "extension-arg", value_name = "ID=ARG")]
    pub child_args: Vec<String>,
    /// Grant exactly one advertised external tool: ID:TOOL.
    #[arg(long = "extension-allow", value_name = "ID:TOOL")]
    pub extension_tool_allow: Vec<String>,
    /// Opt into an advertised typed hook: ID:prompt|tool.call|tool.result.
    #[arg(long = "extension-hook", value_name = "ID:HOOK")]
    pub hooks: Vec<String>,
}
#[derive(Clone, Debug)]
pub struct Spec {
    id: String,
    program: PathBuf,
    args: Vec<String>,
    required_revision: Option<String>,
}
impl Spec {
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args).env_clear();
        cmd
    }
}
type Selection = BTreeSet<(String, String)>;

fn assignment(raw: &str) -> Result<(&str, &str)> {
    let (id, value) = raw
        .split_once('=')
        .ok_or(Error::Denied("extension option requires ID=VALUE"))?;
    if !label(id, 24) || value.is_empty() {
        return Err(Error::Denied("invalid extension ID/value"));
    }
    Ok((id, value))
}
fn selected(raw: &str, valid_name: impl FnOnce(&str) -> bool) -> Result<(String, String)> {
    let (id, value) = raw
        .split_once(':')
        .ok_or(Error::Denied("extension approval requires ID:NAME"))?;
    if !label(id, 24) || !valid_name(value) {
        return Err(Error::Denied("invalid extension approval ID/name"));
    }
    Ok((id.into(), value.into()))
}
fn scoped_tool_name(id: &str, name: &str) -> Result<String> {
    let local = format!("ext__{id}__{name}");
    if local.len() > aw_agent_kernel::capability::MAX_NAME_BYTES {
        return Err(Error::Denied("invalid scoped extension tool name"));
    }
    Ok(local)
}
fn approved_hook(value: &str) -> bool {
    matches!(value, "prompt" | "tool.call" | "tool.result")
}
impl Options {
    pub fn is_empty(&self) -> bool {
        self.abi.is_none()
            && self.processes.is_empty()
            && self.pins.is_empty()
            && self.child_args.is_empty()
            && self.extension_tool_allow.is_empty()
            && self.hooks.is_empty()
    }

    /// All host selections are checked before any child is spawned, provider
    /// call attempted, or durable Session opened.
    pub fn parsed(&self) -> Result<(Vec<Spec>, Selection, Selection)> {
        self.parsed_for(ABI)
    }

    fn parsed_for(&self, abi: u32) -> Result<(Vec<Spec>, Selection, Selection)> {
        if self.abi.unwrap_or(ABI) != abi {
            return Err(Error::Unavailable(
                "selected Process Extension ABI is unavailable for this operation",
            ));
        }
        if self.processes.len() > MAX_SERVERS
            || self.pins.len() > MAX_SERVERS
            || self.extension_tool_allow.len() > 32
            || self.hooks.len() > MAX_SERVERS * MAX_HOOKS
        {
            return Err(Error::Limit("too many extension declarations/approvals"));
        }
        let mut specs = BTreeMap::new();
        for raw in &self.processes {
            let (id, value) = assignment(raw)?;
            let program = PathBuf::from(value);
            if !program.is_absolute() || !program.is_file() {
                return Err(Error::Denied(
                    "external extension requires an absolute existing executable",
                ));
            }
            if specs
                .insert(
                    id.to_owned(),
                    Spec {
                        id: id.into(),
                        program,
                        args: Vec::new(),
                        required_revision: None,
                    },
                )
                .is_some()
            {
                return Err(Error::Denied("duplicate extension ID"));
            }
        }
        for raw in &self.pins {
            let (id, revision) = assignment(raw)?;
            let spec = specs
                .get_mut(id)
                .ok_or(Error::Denied("unknown extension for manifest pin"))?;
            let valid_revision = if abi == DEFINITION_ABI {
                aw_control::process_extension::Token::new(revision).is_ok()
            } else {
                label(revision, 64)
            };
            if !valid_revision || spec.required_revision.is_some() {
                return Err(Error::Denied("invalid/duplicate extension manifest pin"));
            }
            spec.required_revision = Some(revision.into());
        }
        for raw in &self.child_args {
            let (id, arg) = assignment(raw)?;
            let spec = specs
                .get_mut(id)
                .ok_or(Error::Denied("unknown extension for argument"))?;
            if spec.args.len() >= 16 || arg.len() > 1024 || arg.chars().any(char::is_control) {
                return Err(Error::Limit("invalid/too many extension arguments"));
            }
            spec.args.push(arg.into());
        }
        let mut tools = BTreeSet::new();
        let mut scoped_names = BTreeSet::new();
        for raw in &self.extension_tool_allow {
            let value = selected(raw, |name| label(name, MAX_TOOL_NAME))?;
            if !specs.contains_key(&value.0)
                || !scoped_names.insert(scoped_tool_name(&value.0, &value.1)?)
            {
                return Err(Error::Denied("invalid/duplicate extension tool approval"));
            }
            tools.insert(value);
        }
        let mut hooks = BTreeSet::new();
        for raw in &self.hooks {
            let value = selected(raw, approved_hook)?;
            if !specs.contains_key(&value.0) || !hooks.insert(value) {
                return Err(Error::Denied("invalid/duplicate extension hook approval"));
            }
        }
        if specs.is_empty() && !self.is_empty() {
            return Err(Error::Denied(
                "extension approvals require an explicit process",
            ));
        }
        Ok((specs.into_values().collect(), tools, hooks))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ToolDescriptor {
    name: String,
    description: String,
    input_schema: Value,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PromptDescriptor {
    name: String,
    description: String,
    #[serde(default)]
    arguments: Vec<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Data-only manifest version, NOT trusted proof of executable integrity.
    pub protocol: u32,
    pub name: String,
    pub revision: String,
    #[serde(default)]
    pub tools: Vec<ToolDescriptor>,
    #[serde(default)]
    pub hooks: Vec<String>,
    #[serde(default)]
    pub prompts: Vec<PromptDescriptor>,
}
struct CheckedManifest {
    manifest: Manifest,
    // Compiled in descriptor order. A selected tool uses its original schema.
    validators: Vec<jsonschema::Validator>,
}

impl Manifest {
    fn validate(self) -> Result<CheckedManifest> {
        if self.protocol != ABI
            || !label(&self.name, 64)
            || !label(&self.revision, 64)
            || self.tools.len() > MAX_TOOLS
            || self.hooks.len() > MAX_HOOKS
            || self.prompts.len() > 32
        {
            return Err(Error::Denied("unsupported/unbounded extension manifest"));
        }
        let mut tools = BTreeSet::new();
        for tool in &self.tools {
            if !label(&tool.name, MAX_TOOL_NAME)
                || !tools.insert(&tool.name)
                || tool.description.len() > 8192
                || tool.description.chars().any(char::is_control)
            {
                return Err(Error::Denied("invalid/duplicate extension tool descriptor"));
            }
        }
        let mut hooks = BTreeSet::new();
        for hook in &self.hooks {
            if !approved_hook(hook) || !hooks.insert(hook) {
                return Err(Error::Denied("invalid/duplicate extension hook descriptor"));
            }
        }
        let mut prompts = BTreeSet::new();
        for prompt in &self.prompts {
            if !label(&prompt.name, MAX_PROMPT_NAME)
                || !prompts.insert(&prompt.name)
                || prompt.description.len() > 4096
                || prompt.arguments.len() > MAX_PROMPT_ARGS
            {
                return Err(Error::Denied("invalid extension prompt descriptor"));
            }
            let mut names = BTreeSet::new();
            for name in &prompt.arguments {
                if !label(name, 64) || !names.insert(name) {
                    return Err(Error::Denied("invalid extension prompt argument"));
                }
            }
        }
        let validators = self.tools.iter().map(schema).collect::<Result<_>>()?;
        Ok(CheckedManifest {
            manifest: self,
            validators,
        })
    }
}
#[derive(Serialize)]
struct Request<'a, P> {
    v: u32,
    id: u64,
    method: &'a str,
    params: &'a P,
}

// ABI 2 releases only these fields. Encode directly from the original
// invocation, without building a second JSON tree for a bounded frame.
#[derive(Serialize)]
#[serde(untagged)]
enum Params<'a> {
    Execute {
        arguments: &'a Value,
        name: &'a str,
        turn: u64,
    },
    Prompt {
        prompt: &'a str,
        turn: u64,
    },
    ToolCall {
        arguments: &'a Value,
        effect: &'a ToolEffect,
        id: &'a str,
        tool: &'a str,
        turn: u64,
    },
    ToolResult {
        content: &'a str,
        id: &'a str,
        is_error: bool,
        tool: &'a str,
        turn: u64,
    },
    Render {
        arguments: BTreeMap<&'a str, &'a str>,
        name: &'a str,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response<'a> {
    v: u32,
    id: u64,
    ok: bool,
    #[serde(borrow)]
    result: Option<&'a RawValue>,
}

// The protocol reader has one waker slot. Share its idle readiness hint
// across Handler waiters without retaining a task or reading concurrently.
#[derive(Default)]
struct IdleWake(tokio::sync::Notify);

impl Wake for IdleWake {
    fn wake(self: Arc<Self>) {
        self.0.notify_waiters();
    }
}

struct Io {
    process: Process,
    reader: BufReader<ProtocolStdout>,
}
impl Io {
    async fn spawn(cmd: Command, deadline: tokio::time::Instant) -> Result<Self> {
        Self::spawn_in(cmd, deadline, None).await
    }

    async fn spawn_in(
        cmd: Command,
        deadline: tokio::time::Instant,
        domain: Option<&aw_agent_core::ResourceDomain>,
    ) -> Result<Self> {
        let (process, stdout) = tokio::time::timeout_at(
            deadline,
            Process::spawn_protocol_in(cmd, ContainmentRequirement::BestAvailable, domain),
        )
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(|_| Error::Transport("cannot start selected extension"))?;
        Ok(Self {
            process,
            reader: BufReader::new(stdout),
        })
    }

    // The caller owns the overall deadline and either owns or fences this connection.
    async fn exchange_into(
        &mut self,
        bytes: &[u8],
        deadline: tokio::time::Instant,
        frame: &mut Vec<u8>,
    ) -> Result<()> {
        frame.clear();
        for chunk in bytes.chunks(MAX_STDIN_WRITE) {
            self.process
                .write_until(chunk, deadline)
                .await
                .map_err(|error| match error {
                    aw_process::Error::Timeout => Error::Timeout,
                    _ => Error::Transport("extension request write incomplete"),
                })?;
        }
        (&mut self.reader)
            .take(MAX_FRAME as u64)
            .read_until(b'\n', frame)
            .await?;
        if frame.pop() != Some(b'\n') {
            return Err(Error::Transport(
                "missing or oversized extension response frame",
            ));
        }
        Ok(())
    }

    // A parked UI release has not committed. The peer owes silence until
    // our response; EOF, unsolicited output or leader loss revokes the wait.
    // Do not apply this race to already-admitted journalled operations.
    #[cfg(feature = "native-ui")]
    async fn interrupted(&mut self) -> Result<std::convert::Infallible> {
        let mut changes = aw_process::ChildChanges::subscribe()?;
        while self.accepts_request()? {
            tokio::select! {
                biased;
                changed = changes.changed() => changed?,
                bytes = self.reader.fill_buf() => return match bytes? {
                    [] => Err(Error::Transport("extension response stream closed")),
                    _ => Err(Error::Protocol("unsolicited extension output")),
                },
            }
        }
        Err(Error::Transport("extension exited during host interaction"))
    }

    // Probe once under the I/O lock, between top-level requests only. The
    // protocol reader has no concurrent waiter. Never consume idle output
    // as the reply to a request we have not yet written.
    fn require_idle(&mut self, idle: Option<&Arc<IdleWake>>) -> Result<()> {
        use std::{
            pin::Pin,
            task::{Context, Poll},
        };
        use tokio::io::AsyncBufRead;

        let wake = idle.cloned().map(Waker::from);
        let mut cx = Context::from_waker(wake.as_ref().unwrap_or(Waker::noop()));
        match Pin::new(&mut self.reader).poll_fill_buf(&mut cx) {
            Poll::Pending => Ok(()),
            Poll::Ready(Ok([])) => Err(Error::Transport("extension response stream closed")),
            Poll::Ready(Ok(_)) => Err(Error::Protocol("unsolicited extension output")),
            Poll::Ready(Err(error)) => Err(error.into()),
        }
    }

    // A closed or malformed response stream poisons the connection even
    // with a live leader. Failure to observe the leader is not proof of loss.
    fn usable(&mut self, idle: Option<&Arc<IdleWake>>) -> Result<bool> {
        Ok(self.accepts_request()? && self.require_idle(idle).is_ok())
    }

    // The ABI adapter never requests a stop and keeps the original Process
    // until retirement. This non-consuming check observes the selected leader,
    // not pipe EOF or descendant-group emptiness.
    fn accepts_request(&self) -> Result<bool> {
        self.process
            .termination_available()
            .map_err(|_| Error::Unavailable("cannot observe the selected extension process"))
    }
}
struct Client {
    io: Mutex<Option<Io>>,
    next_id: AtomicU64,
    dead: CancellationToken,
    idle: OnceLock<Arc<IdleWake>>,
}
/// Armed before the first possible frame write. Drop the original Process
/// under the I/O lock; only its Scope owns termination and pipe cleanup.
struct InFlight<'a> {
    dead: &'a CancellationToken,
    idle: Option<&'a Arc<IdleWake>>,
    io: &'a mut Option<Io>,
    finished: bool,
}
impl InFlight<'_> {
    fn connection(&mut self) -> Result<&mut Io> {
        self.io
            .as_mut()
            .ok_or(Error::Denied("extension process unavailable"))
    }
}
impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        // Keep a valid answer. The exchange replaced any idle waker, so
        // rearm it before unlocking when a supervisor is watching.
        if !self.finished
            || self.io.as_mut().is_some_and(|io| {
                !io.reader.buffer().is_empty()
                    || (self.idle.is_some() && io.require_idle(self.idle).is_err())
            })
        {
            self.dead.cancel();
            self.io.take();
        }
    }
}
impl Client {
    fn new(io: Io, next: u64) -> Self {
        Self {
            io: Mutex::new(Some(io)),
            next_id: AtomicU64::new(next),
            dead: CancellationToken::new(),
            idle: OnceLock::new(),
        }
    }

    /// Under the I/O lock, immediately before handoff. An unsent preparation
    /// error does not consume an ID or retire the connection.
    fn dispatch<'a>(
        &'a self,
        io: &'a mut Option<Io>,
        id: u64,
        deadline: tokio::time::Instant,
    ) -> Result<InFlight<'a>> {
        if tokio::time::Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        let next = id
            .checked_add(1)
            .ok_or(Error::Limit("extension request ID exhausted"))?;
        if self.dead.is_cancelled() {
            return Err(Error::Denied("extension process unavailable"));
        }
        // The leader can exit while the request is being prepared. Open
        // pipes alone do not show that this is still the original executor.
        if !io
            .as_ref()
            .ok_or(Error::Denied("extension process unavailable"))?
            .accepts_request()?
        {
            self.dead.cancel();
            io.take();
            return Err(Error::Denied("selected extension process exited"));
        }
        let mut sent = InFlight {
            dead: &self.dead,
            idle: self.idle.get(),
            io,
            finished: false,
        };
        sent.connection()?.require_idle(None)?;
        self.next_id.store(next, Ordering::Release);
        Ok(sent)
    }

    // Unlike a negative availability projection, loss must be established:
    // busy is not retired and an observation error conveys no exit evidence.
    fn retired(&self) -> Result<bool> {
        if self.dead.is_cancelled() {
            return Ok(true);
        }
        let Ok(mut slot) = self.io.try_lock() else {
            return Ok(self.dead.is_cancelled());
        };
        self.observe_retirement(&mut slot)
    }

    fn observe_retirement(&self, slot: &mut Option<Io>) -> Result<bool> {
        if let Some(io) = slot {
            if io.usable(self.idle.get())? {
                return Ok(false);
            }
            self.dead.cancel();
            slot.take();
        }
        Ok(true)
    }

    async fn wait_retired(&self) -> Result<()> {
        if self.dead.is_cancelled() {
            return Ok(());
        }
        let mut changes = aw_process::ChildChanges::subscribe()?;
        let idle = self.idle.get_or_init(Arc::default);
        loop {
            // Subscribe before the probe. A wake only prompts a recheck.
            let output = idle.0.notified();
            // Let a busy invocation finish decoding its final reply first.
            // Never park with the protocol lock, even on unrelated child exits.
            {
                let mut slot = self.io.lock().await;
                if self.observe_retirement(&mut slot)? {
                    return Ok(());
                }
            }
            tokio::select! {
                () = self.dead.cancelled() => return Ok(()),
                () = output => (),
                result = changes.changed() => result?,
            }
        }
    }

    fn available(&self) -> bool {
        // A definitive observation retires the same peer and wakes its
        // supervisor. Busy isn't loss; an observation error only hides it.
        matches!(self.retired(), Ok(false))
    }

    async fn call<T>(
        &self,
        method: &str,
        params: &impl Serialize,
        budget: Duration,
        decode: impl FnOnce(&RawValue) -> Result<T>,
    ) -> Result<T> {
        self.call_until(method, params, tokio::time::Instant::now() + budget, decode)
            .await
    }

    async fn call_until<T>(
        &self,
        method: &str,
        params: &impl Serialize,
        deadline: tokio::time::Instant,
        decode: impl FnOnce(&RawValue) -> Result<T>,
    ) -> Result<T> {
        if self.dead.is_cancelled() {
            return Err(Error::Denied(
                "extension process is unavailable; restart/regrant required",
            ));
        }
        tokio::time::timeout_at(deadline, async {
            let mut io = self.io.lock().await;
            // The I/O lock serializes allocation. Preview the ID for encoding;
            // an oversized or expired unsent frame does not consume it.
            let id = self.next_id.load(Ordering::Relaxed);
            let bytes = encode_frame(&Request {
                v: ABI,
                id,
                method,
                params,
            })
            .map_err(|error| match error.io_error_kind() {
                Some(std::io::ErrorKind::FileTooLarge) => {
                    Error::Limit("extension request exceeds frame budget")
                }
                _ => Error::Protocol("cannot serialize extension request"),
            })?;
            let mut sent = self.dispatch(&mut io, id, deadline)?;
            let mut frame = Vec::new();
            sent.connection()?
                .exchange_into(&bytes, deadline, &mut frame)
                .await?;
            let response: Response<'_> = serde_json::from_slice(&frame)
                .map_err(|_| Error::Protocol("malformed extension response"))?;
            if response.v != ABI || response.id != id || !response.ok || response.result.is_none() {
                return Err(Error::Denied(
                    "extension response denied/mismatched request",
                ));
            }
            // A well-formed envelope can still contain a malformed callback
            // result. Fence it before any queued caller can touch the Process.
            let result = decode(response.result.expect("validated result presence"))?;
            sent.finished = true;
            Ok(result)
        })
        .await
        .map_err(|_| Error::Timeout)?
    }
}
async fn connect(spec: &Spec) -> Result<(Arc<Client>, CheckedManifest)> {
    let deadline = tokio::time::Instant::now() + HANDSHAKE_TIMEOUT;
    let conn = Arc::new(Client::new(Io::spawn(spec.command(), deadline).await?, 1));
    let manifest = conn
        .call_until("describe", &json!({}), deadline, |v| {
            decode_manifest(v, spec)
        })
        .await?;
    Ok((conn, manifest))
}

fn decode_manifest(value: &RawValue, spec: &Spec) -> Result<CheckedManifest> {
    if value.get().len() > MAX_MANIFEST {
        return Err(Error::Limit("extension manifest exceeds 128 KiB"));
    }
    let manifest: Manifest = serde_json::from_str(value.get())
        .map_err(|_| Error::Denied("extension manifest has unknown/invalid fields"))?;
    if let Some(revision) = &spec.required_revision {
        if manifest.name != spec.id || &manifest.revision != revision {
            return Err(Error::Denied(
                "extension manifest does not match selected ID/revision",
            ));
        }
    }
    manifest.validate()
}

fn schema(tool: &ToolDescriptor) -> Result<jsonschema::Validator> {
    if tool.input_schema["type"] != "object"
        || bounded_json_size(&tool.input_schema, 65536).is_err()
    {
        return Err(Error::Denied(
            "extension tool requires bounded object schema",
        ));
    }
    let mut work = vec![(&tool.input_schema, 0usize)];
    let mut visited = 0usize;
    while let Some((value, depth)) = work.pop() {
        visited += 1;
        if visited > 4096 || depth > 32 {
            return Err(Error::Limit(
                "extension JSON Schema structural budget exceeded",
            ));
        }
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    // Only ordinary local static references are supported in
                    // this process ABI. Dynamic, recursive and remote references
                    // create a second resolution authority and are refused.
                    if matches!(key.as_str(), "$dynamicRef" | "$recursiveRef" | "$id") {
                        return Err(Error::Denied(
                            "extension dynamic/external JSON Schema references forbidden",
                        ));
                    }
                    if key == "$ref"
                        && !child.as_str().is_some_and(|r| {
                            r.starts_with("#/$defs/") || r.starts_with("#/definitions/")
                        })
                    {
                        return Err(Error::Denied(
                            "extension external JSON Schema references forbidden",
                        ));
                    }
                    if key == "$schema" && child != "https://json-schema.org/draft/2020-12/schema" {
                        return Err(Error::Denied("unsupported extension JSON Schema draft"));
                    }
                    work.push((child, depth + 1));
                }
            }
            Value::Array(items) => work.extend(items.iter().map(|v| (v, depth + 1))),
            _ => (),
        }
    }
    compile_schema(&tool.input_schema)
}

fn compile_schema(schema: &Value) -> Result<jsonschema::Validator> {
    jsonschema::draft202012::options()
        .offline()
        .build(schema)
        .map_err(|_| Error::Denied("extension JSON Schema invalid/unresolvable"))
}
fn epoch() -> Result<u64> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes)
        .map_err(|_| Error::Denied("entropy unavailable for extension source epoch"))?;
    Ok(u64::from_le_bytes(bytes).max(1))
}

struct RemoteTool {
    spec: ToolSpec,
    name: String,
    validator: jsonschema::Validator,
    client: Arc<Client>,
}
impl Tool for RemoteTool {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }
    fn is_available(&self) -> bool {
        self.client.available()
    }
    fn validate(&self, args: &Value) -> Result<()> {
        if !self.client.available() {
            return Err(Error::Denied("extension tool unavailable"));
        }
        if !args.is_object()
            || bounded_json_size(args, MAX_TOOL_ARGUMENT_BYTES).is_err()
            || !self.validator.is_valid(args)
        {
            return Err(Error::Denied(
                "extension tool arguments not authorized by schema",
            ));
        }
        Ok(())
    }
    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            ctx.check_cancellation()?;
            self.validate(args)?;
            let request = Params::Execute {
                name: &self.name,
                arguments: args,
                turn: ctx.turn_id,
            };
            tokio::select! {
                biased;
                _ = ctx.cancelled() => Err(Error::Cancelled),
                result = self.client.call("tool.execute", &request, REQUEST_TIMEOUT, decode_tool) => result,
            }
        })
    }
}

fn decode_tool(response: &RawValue) -> Result<ToolOutput> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Output {
        content: String,
        is_error: bool,
    }
    let output: Output = serde_json::from_str(response.get())
        .map_err(|_| Error::Protocol("invalid extension tool result"))?;
    if output.content.len() > MAX_TOOL_RESULT_BYTES {
        return Err(Error::Limit("extension output exceeds 128 KiB"));
    }
    Ok(ToolOutput {
        content: output.content,
        is_error: output.is_error,
        truncated: false,
    })
}

/// Agent Prompt/Tool callbacks served over ABI 2, not a Process launch hook.
struct RemoteHook {
    name: String,
    allowed: BTreeSet<String>,
    client: Arc<Client>,
}
impl RemoteHook {
    async fn gate<'a>(&self, phase: &str, params: impl FnOnce() -> Params<'a>) -> Result<()> {
        if !self.allowed.contains(phase) {
            return Ok(());
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Decision {
            allow: bool,
        }
        let decision: Decision = self
            .client
            .call(phase, &params(), REQUEST_TIMEOUT, |value| {
                serde_json::from_str(value.get())
                    .map_err(|_| Error::Protocol("invalid extension hook decision"))
            })
            .await?;
        if !decision.allow {
            return Err(Error::Denied("external extension hook veto"));
        }
        Ok(())
    }
}
impl Hook for RemoteHook {
    fn name(&self) -> &str {
        &self.name
    }
    fn wants_stage(&self, stage: Stage) -> bool {
        match stage {
            Stage::Context => self.allowed.contains("prompt"),
            Stage::Tool => {
                self.allowed.contains("tool.call") || self.allowed.contains("tool.result")
            }
            _ => false,
        }
    }
    fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            match &event {
                HookEvent::Prompt { input, .. } => {
                    self.gate("prompt", || Params::Prompt {
                        turn: ctx.turn_id,
                        prompt: input,
                    })
                    .await?;
                }
                HookEvent::ToolCall { call, spec } => {
                    self.gate("tool.call", || Params::ToolCall {
                        turn: ctx.turn_id,
                        tool: &call.name,
                        id: &call.id,
                        arguments: &call.arguments,
                        effect: &spec.effect,
                    })
                    .await?;
                }
                HookEvent::ToolResult { call, receipt, .. } => {
                    // Only factual, already-journaled result fields go to this
                    // explicitly selected hook. Private thought never escapes.
                    self.gate("tool.result", || Params::ToolResult {
                        turn: ctx.turn_id,
                        tool: &call.name,
                        id: &call.id,
                        is_error: receipt.is_error,
                        content: &receipt.content,
                    })
                    .await?;
                }
                HookEvent::Step { .. } | HookEvent::Turn | HookEvent::Input { .. } => {}
            };
            Ok(HookFlow::Next(Some(event)))
        })
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Inspected {
    pub id: String,
    pub name: String,
    pub revision: String,
    pub tools: Vec<String>,
    pub hooks: Vec<String>,
    pub prompts: Vec<String>,
}
pub async fn inspect(options: &Options) -> Result<Vec<Inspected>> {
    let (specs, tools, hooks) = options.parsed()?;
    if !tools.is_empty() || !hooks.is_empty() {
        return Err(Error::Denied(
            "extension discovery cannot grant tools or hooks",
        ));
    }
    let mut rows = Vec::new();
    for spec in specs {
        let (_, CheckedManifest { manifest, .. }) = connect(&spec).await?;
        rows.push(Inspected {
            id: spec.id,
            name: manifest.name,
            revision: manifest.revision,
            tools: manifest.tools.into_iter().map(|t| t.name).collect(),
            hooks: manifest.hooks,
            prompts: manifest.prompts.into_iter().map(|p| p.name).collect(),
        });
    }
    Ok(rows)
}

/// Explicitly render one advertised process template as *untrusted data*.
/// It never becomes a system message, capability, account or action itself.
pub async fn render(options: &Options, id: &str, prompt: &str, args: &[String]) -> Result<String> {
    let (specs, tools, hooks) = options.parsed()?;
    if !tools.is_empty() || !hooks.is_empty() {
        return Err(Error::Denied(
            "extension prompt inspection cannot grant hooks/tools",
        ));
    }
    let spec = specs
        .iter()
        .find(|s| s.id == id)
        .ok_or(Error::Denied("prompt extension not selected"))?;
    if !label(prompt, MAX_PROMPT_NAME) {
        return Err(Error::Denied("invalid extension prompt name"));
    }
    if args.len() > MAX_PROMPT_ARGS {
        return Err(Error::Limit("too many prompt variables"));
    }
    let mut map = BTreeMap::new();
    for arg in args {
        let (name, value) = arg
            .split_once('=')
            .ok_or(Error::Denied("prompt variable requires NAME=VALUE"))?;
        if !label(name, 64)
            || value.len() > 2048
            || value.contains('\0')
            || map.insert(name, value).is_some()
        {
            return Err(Error::Denied("invalid/duplicate prompt variable"));
        }
    }
    let (client, CheckedManifest { manifest, .. }) = connect(spec).await?;
    let desc = manifest
        .prompts
        .iter()
        .find(|p| p.name == prompt)
        .ok_or(Error::Denied("prompt not advertised"))?;
    if map.len() != desc.arguments.len()
        || desc
            .arguments
            .iter()
            .any(|name| !map.contains_key(name.as_str()))
    {
        return Err(Error::Denied(
            "extension prompt variables must match advertised template",
        ));
    }
    client
        .call(
            "prompt.render",
            &Params::Render {
                name: prompt,
                arguments: map,
            },
            REQUEST_TIMEOUT,
            decode_text,
        )
        .await
}

fn decode_text(result: &RawValue) -> Result<String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Text {
        text: String,
    }
    let text: Text = serde_json::from_str(result.get())
        .map_err(|_| Error::Protocol("invalid extension prompt text"))?;
    if text.text.len() > 128 * 1024 {
        return Err(Error::Limit("extension prompt too large"));
    }
    Ok(text.text)
}

/// Compose a *single* typed Agent. The same ToolRegistry/ToolPolicy/journal
/// handles process tools. Hooks are added only when the host explicitly opted
/// into a name advertised by that exact process.
pub async fn attach(agent: &mut Agent, options: &Options) -> Result<usize> {
    let (specs, tool_grants, hook_grants) = options.parsed()?;
    // A known conflict does not need a child to describe its offer.
    let registered: BTreeSet<_> = agent.registered_tool_names().into_iter().collect();
    let tool_conflict =
        || Error::Denied("extension tool name collision or registry capacity exceeded");
    if registered.len() + tool_grants.len() > MAX_TOOLS {
        return Err(tool_conflict());
    }
    for (id, tool) in &tool_grants {
        if registered.contains(&scoped_tool_name(id, tool)?) {
            return Err(tool_conflict());
        }
    }
    let mut selected_hooks = BTreeMap::<_, BTreeSet<_>>::new();
    for (id, hook) in hook_grants {
        selected_hooks
            .entry(format!("ext_{id}"))
            .or_default()
            .insert(hook);
    }
    let existing_hooks = agent.registered_hook_names();
    if existing_hooks.len() + selected_hooks.len() > aw_agent_core::limits::MAX_AGENT_HOOKS
        || existing_hooks
            .iter()
            .any(|name| selected_hooks.contains_key(name))
    {
        return Err(Error::Denied("extension hook registry collision/capacity"));
    }
    let mut registrations: Vec<(Arc<dyn Tool>, ToolSource)> = Vec::new();
    let mut grants = Vec::new();
    let mut hooks: Vec<Arc<dyn Hook>> = Vec::new();
    let mut names = BTreeSet::new();
    let mut offered = BTreeSet::new();
    for spec in specs {
        let (
            client,
            CheckedManifest {
                manifest,
                validators,
            },
        ) = connect(&spec).await?;
        let source = ToolSource::new(SourceKind::Extension, &spec.id, epoch()?)?;
        for (tool, validator) in manifest.tools.into_iter().zip(validators) {
            let local = scoped_tool_name(&spec.id, &tool.name)?;
            if registered.contains(&local) {
                return Err(tool_conflict());
            }
            if !names.insert(local.clone()) {
                return Err(Error::Denied(
                    "extension tool collision/invalid scoped identifier",
                ));
            }
            let remote = (spec.id.clone(), tool.name.clone());
            let selected = tool_grants.contains(&remote);
            offered.insert(remote);
            if selected {
                grants.push((agent.actor().clone(), local.clone(), source.clone()));
                registrations.push((
                    Arc::new(RemoteTool {
                        name: tool.name,
                        spec: ToolSpec {
                            name: local,
                            description: tool.description,
                            parameters: tool.input_schema,
                            effect: ToolEffect::Unknown,
                        },
                        validator,
                        client: client.clone(),
                    }),
                    source.clone(),
                ));
            }
        }
        let name = format!("ext_{}", spec.id);
        if let Some(allowed) = selected_hooks.remove(&name) {
            if allowed.iter().any(|hook| !manifest.hooks.contains(hook)) {
                return Err(Error::Denied("extension hook grant not advertised"));
            }
            hooks.push(Arc::new(RemoteHook {
                name,
                allowed,
                client,
            }));
        }
    }
    if tool_grants.iter().any(|grant| !offered.contains(grant)) {
        return Err(Error::Denied("extension tool grant not advertised"));
    }
    let count = registrations.len();
    agent.install_source_batch(hooks, registrations, grants)?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn probe_value(raw: &RawValue) -> Result<Value> {
        serde_json::from_str(raw.get()).map_err(|_| Error::Protocol("invalid fixture value"))
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn idle_output_retires_the_connection_before_allocating_a_request_id() {
        let deadline = tokio::time::Instant::now() + HANDSHAKE_TIMEOUT;
        let spec = Spec {
            id: "probe".into(),
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "printf 'x'; IFS= read -r line".into()],
            required_revision: None,
        };
        let mut io = Io::spawn(spec.command(), deadline).await.unwrap();
        // Synchronize on the unsolicited partial frame, not a scheduling delay.
        let bytes = tokio::time::timeout_at(deadline, io.reader.fill_buf())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(bytes, b"x");
        let client = Client::new(io, 2);
        assert!(
            !client.available(),
            "idle bytes cannot advertise a usable peer"
        );
        assert!(client.dead.is_cancelled());
        assert!(client.io.lock().await.is_none());
        assert!(matches!(
            client
                .call("probe", &json!({}), HANDSHAKE_TIMEOUT, probe_value)
                .await,
            Err(Error::Denied(
                "extension process is unavailable; restart/regrant required"
            ))
        ));
        assert_eq!(client.next_id.load(Ordering::Acquire), 2);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unsent_wait_leaves_stdio_live_but_cancelled_dispatch_poisons_it() {
        use aw_agent_core::{
            AccountOwner, BillingOwner, CancellationToken, CredentialCustody,
            ExecutionOwnershipScope, InvocationIdentity, PrincipalId,
        };
        // Echo one probe, report the next line length, then withhold the tool
        // reply. Exercise the original stdio connection without a provider.
        let script = r#"
            IFS= read -r line || exit 1
            printf '%s\n' '{"v":2,"id":1,"ok":true,"result":{"protocol":2,"name":"probe","revision":"1","tools":[{"name":"probe","description":"fixture","input_schema":{"type":"object"}}]}}'
            IFS= read -r line || exit 2
            case "$line" in *'"method":"probe"'*) ;; *) exit 3;; esac
            printf '{"v":2,"id":2,"ok":true,"result":%s}\n' "$line"
            IFS= read -r line || exit 4
            printf '{"v":2,"id":3,"ok":true,"result":%s}\n' "${#line}"
            IFS= read -r line && IFS= read -r more
        "#;
        let (client, checked) = connect(&Spec {
            required_revision: Some("1".into()),
            id: "probe".into(),
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
        })
        .await
        .unwrap();
        let descriptor = checked.manifest.tools.into_iter().next().unwrap();
        let tool = RemoteTool {
            spec: ToolSpec {
                name: "ext__probe__probe".into(),
                description: descriptor.description,
                parameters: descriptor.input_schema,
                effect: ToolEffect::Unknown,
            },
            name: descriptor.name,
            validator: checked.validators.into_iter().next().unwrap(),
            client: client.clone(),
        };
        let actor = PrincipalId::new("local:extension-test").unwrap();
        let context = |owner_token: &CancellationToken| ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "fixture".into(),
            source: ToolSource::new(SourceKind::Extension, "probe", 1).unwrap(),
            effect: ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: MAX_TOOL_RESULT_BYTES,
            identity: InvocationIdentity {
                actor: actor.clone(),
                account_id: "fixture".into(),
                account_owner: AccountOwner::User(actor.clone()),
                payer: BillingOwner::User(actor.clone()),
                credential_custody: CredentialCustody::UserDevice("fixture".into()),
                credential_version: None,
                inference_executor: "local".into(),
                model: "fixture".into(),
                grant_revision: 1,
            },
            scope: None,
            execution_owner: None,
            live_step_gate: None,
            resource_domain: None,
            execution_scope: Some(
                ExecutionOwnershipScope::from_trusted_host("/fixture/node", owner_token.clone())
                    .unwrap(),
            ),
        };
        let params = json!({});
        let occupied = client.io.lock().await;
        #[cfg(target_os = "linux")]
        let original = {
            let pid = occupied.as_ref().unwrap().process.pid();
            tokio::io::unix::AsyncFd::new(aw_platform::pid_identity::open(pid).unwrap()).unwrap()
        };
        assert!(matches!(
            client
                .call("never-written", &params, Duration::ZERO, probe_value)
                .await,
            Err(Error::Timeout)
        ));
        let owner = CancellationToken::new();
        let (queued, ()) = tokio::join!(biased;
            tool.execute(context(&owner), &params),
            async { owner.cancel(); drop(occupied); },
        );
        assert!(matches!(queued, Err(Error::Cancelled)));
        assert_eq!(client.next_id.load(Ordering::Acquire), 2);
        // Span multiple stdin writes and stdout buffers in both directions.
        let payload = json!({"echo": "x".repeat(MAX_STDIN_WRITE * 2)});
        let execute = Params::Execute {
            name: "probe",
            arguments: &payload,
            turn: 1,
        };
        let reply = client
            .call("probe", &execute, HANDSHAKE_TIMEOUT, probe_value)
            .await
            .unwrap();
        assert_eq!(
            reply,
            json!({"v": ABI, "id": 2, "method": "probe",
                "params": {"name":"probe", "arguments":payload,"turn":1}})
        );
        // Escaping doubles each quote. Respect the Tool limit before
        // encoding the larger envelope; a refusal leaves the ID untouched.
        let quotes = (MAX_TOOL_ARGUMENT_BYTES - r#"{"x":""}"#.len()) / 2;
        let mut args = json!({"x": "\"".repeat(quotes)});
        tool.validate(&args).unwrap();
        args["x"] = json!("\"".repeat(quotes + 1));
        assert!(matches!(tool.validate(&args), Err(Error::Denied(_))));
        let overhead = serde_json::to_vec(&Request {
            v: ABI,
            id: 3,
            method: "probe",
            params: &json!(""),
        })
        .unwrap()
        .len()
            + 1;
        let room = MAX_FRAME - overhead;
        let mut text = "\"".repeat(room / 2);
        if !room.is_multiple_of(2) {
            text.push('x');
        }
        let oversized = json!(format!("{text}x"));
        assert!(matches!(
            client
                .call("probe", &oversized, HANDSHAKE_TIMEOUT, probe_value)
                .await,
            Err(Error::Limit("extension request exceeds frame budget"))
        ));
        let invalid_json_keys = BTreeMap::from([((0, 0), "")]);
        assert!(matches!(
            client
                .call("probe", &invalid_json_keys, HANDSHAKE_TIMEOUT, probe_value)
                .await,
            Err(Error::Protocol("cannot serialize extension request"))
        ));
        assert!(matches!(
            client
                .call("probe", &params, Duration::ZERO, probe_value)
                .await,
            Err(Error::Timeout)
        ));
        assert_eq!(client.next_id.load(Ordering::Acquire), 3);
        assert_eq!(
            client
                .call("probe", &json!(text), HANDSHAKE_TIMEOUT, probe_value)
                .await
                .unwrap(),
            json!(MAX_FRAME - 1)
        );
        {
            let owner = CancellationToken::new();
            let ctx = context(&owner);
            let invocation = ctx.cancellation.clone();
            let call = tool.execute(ctx, &params);
            tokio::pin!(call);
            tokio::select! { biased;
                result = &mut call => panic!("unexpected reply: {result:?}"),
                () = std::future::ready(()) => {}
            }
            assert!(client.io.try_lock().is_err());
            assert_eq!(client.next_id.load(Ordering::Acquire), 5);
            owner.cancel();
            assert!(matches!(call.await, Err(Error::Cancelled)));
            assert!(!invocation.is_cancelled());
        }
        assert!(matches!(
            client
                .call("no-reply", &params, HANDSHAKE_TIMEOUT, probe_value)
                .await,
            Err(Error::Denied(_))
        ));
        assert!(
            client.io.lock().await.is_none(),
            "original Scope must be dropped"
        );
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsFd;
            let _ready = tokio::time::timeout(HANDSHAKE_TIMEOUT, original.readable())
                .await
                .expect("original child must exit")
                .unwrap();
            assert!(aw_platform::pid_identity::exited(original.get_ref().as_fd()).unwrap());
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn final_reply_survives_leader_exit_but_next_call_is_not_dispatched() {
        let script = r#"
            IFS= read -r request || exit 1
            printf '%s\n' '{"v":2,"id":1,"ok":true,"result":{"protocol":2,"name":"probe","revision":"1"}}'
            IFS= read -r request || exit 2
            printf '%s\n' '{"v":2,"id":2,"ok":true,"result":{"content":"last result","is_error":false}}'
        "#;
        let (client, _) = connect(&Spec {
            id: "probe".into(),
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            required_revision: None,
        })
        .await
        .unwrap();
        let pid = client.io.lock().await.as_ref().unwrap().process.pid();
        let leader =
            tokio::io::unix::AsyncFd::new(aw_platform::pid_identity::open(pid).unwrap()).unwrap();
        assert!(client.available());
        let last = client
            .call("tool.execute", &json!({}), HANDSHAKE_TIMEOUT, decode_tool)
            .await
            .unwrap();
        assert_eq!(last.content, "last result");
        let _ready = tokio::time::timeout(HANDSHAKE_TIMEOUT, leader.readable())
            .await
            .unwrap()
            .unwrap();
        // Refuse on dispatch even if no earlier availability probe observed
        // the exit while the caller was preparing the next request.
        let mut slot = client.io.lock().await;
        assert!(matches!(
            client.dispatch(
                &mut slot,
                3,
                tokio::time::Instant::now() + HANDSHAKE_TIMEOUT
            ),
            Err(Error::Denied("selected extension process exited"))
        ));
        assert_eq!(client.next_id.load(Ordering::Acquire), 3);
        assert!(slot.is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn veto_keeps_connection_but_malformed_result_fences_next_caller() {
        let script = r#"
            IFS= read -r line || exit 1
            printf '%s\n' '{"v":2,"id":1,"ok":true,"result":{"protocol":2,"name":"probe","revision":"1","hooks":["tool.call","tool.result"]}}'
            IFS= read -r line || exit 2
            case "$line" in *'"method":"tool.call"'*) ;; *) exit 4;; esac
            printf '%s\n' '{"v":2,"id":2,"ok":true,"result":{"allow":false}}'
            IFS= read -r line || exit 3
            printf '%s\n' '{"v":2,"id":3,"ok":true,"result":{"content":"missing is_error"}}'
            IFS= read -r more && printf '%s\n' '{"v":2,"id":4,"ok":true,"result":"unexpected"}'
        "#;
        let (client, _) = connect(&Spec {
            id: "probe".into(),
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            required_revision: None,
        })
        .await
        .unwrap();
        let hook = RemoteHook {
            name: "probe".into(),
            allowed: BTreeSet::from(["tool.call".into()]),
            client: client.clone(),
        };
        assert!(hook.wants_stage(Stage::Tool));
        hook.gate("tool.result", || {
            panic!("unselected receipt must not be projected")
        })
        .await
        .unwrap();
        assert_eq!(client.next_id.load(Ordering::Acquire), 2);
        let params = json!({});
        assert!(matches!(
            hook.gate("tool.call", || Params::ToolCall {
                arguments: &params,
                effect: &ToolEffect::Read,
                id: "probe",
                tool: "read",
                turn: 1,
            })
            .await,
            Err(Error::Denied("external extension hook veto"))
        ));
        let (bad, next) = tokio::join!(biased;
            client.call("tool.execute", &params, HANDSHAKE_TIMEOUT, |value| {
                assert!(client.io.try_lock().is_err(), "decode must own the connection");
                decode_tool(value)
            }),
            client.call("probe", &params, HANDSHAKE_TIMEOUT, probe_value),
        );
        assert!(matches!(
            bad,
            Err(Error::Protocol("invalid extension tool result"))
        ));
        assert!(matches!(next, Err(Error::Denied(_))));
        assert_eq!(
            client.next_id.load(Ordering::Acquire),
            4,
            "no next dispatch"
        );
        assert!(client.io.lock().await.is_none());
    }

    #[cfg(unix)]
    const EMPTY_OFFER: &str = r#"read -r req && printf '%s\n' '{"v":2,"id":1,"ok":true,"result":{"protocol":2,"name":"peer","revision":"v1"}}'"#;

    #[cfg(unix)]
    #[tokio::test]
    async fn pinned_describe_requires_the_selected_id_and_revision() {
        let options = |id: &str, pins: &[&str]| Options {
            processes: vec![format!("{id}=/bin/sh")],
            child_args: vec![format!("{id}=-c"), format!("{id}={EMPTY_OFFER}")],
            pins: pins.iter().map(|p| (*p).to_owned()).collect(),
            ..Default::default()
        };
        for (id, pins) in [("box", &[][..]), ("peer", &["peer=v1"][..])] {
            let rows = inspect(&options(id, pins)).await.unwrap();
            assert_eq!(
                (&*rows[0].id, &*rows[0].name, &*rows[0].revision),
                (id, "peer", "v1")
            );
        }
        for (id, pin) in [("box", "box=v1"), ("peer", "peer=v2")] {
            assert!(matches!(
                inspect(&options(id, &[pin])).await,
                Err(Error::Denied(
                    "extension manifest does not match selected ID/revision"
                ))
            ));
        }
        for pins in [&["peer=v1", "peer=v2"][..], &["other=v1"], &["peer=*"]] {
            assert!(options("peer", pins).parsed().is_err());
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn known_agent_conflicts_start_no_extension_process() {
        use aw_agent_core::{AgentOptions, ModelCall, ModelFuture, ModelOutput, Provider};
        use std::{fs, os::unix::fs::OpenOptionsExt};
        struct NoModel;
        impl Provider for NoModel {
            fn invoke<'a>(
                &'a self,
                _: ModelCall<'a>,
                _: &'a mut ModelOutput<'_>,
            ) -> ModelFuture<'a> {
                panic!("attachment must not call a provider")
            }
        }
        let starts = std::env::temp_dir().join(format!(
            "aw-extension-starts-{:016x}",
            getrandom::u64().unwrap()
        ));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&starts)
            .unwrap();
        let program = r#"printf x >> "$1" && read -r req && printf '%s\n' '{"v":2,"id":1,"ok":true,"result":{"protocol":2,"name":"peer","revision":"v1","tools":[{"name":"echo","description":"echo","input_schema":{"type":"object"}}],"hooks":["prompt","tool.call"]}}' && read -r more"#;
        let options = |ids: &[&str], tools: &[&str], hooks: &[&str]| Options {
            processes: ids.iter().map(|id| format!("{id}=/bin/sh")).collect(),
            child_args: ids
                .iter()
                .flat_map(|id| {
                    [
                        format!("{id}=-c"),
                        format!("{id}={program}"),
                        format!("{id}=sh"),
                        format!("{id}={}", starts.display()),
                    ]
                })
                .collect(),
            extension_tool_allow: tools.iter().map(|s| (*s).into()).collect(),
            hooks: hooks.iter().map(|s| (*s).into()).collect(),
            ..Default::default()
        };
        let mut agent = Agent::builder()
            .model(Arc::new(NoModel), AgentOptions::new("fixture", "model"))
            .build()
            .unwrap();
        assert_eq!(
            attach(
                &mut agent,
                &options(&["box"], &["box:echo"], &["box:prompt", "box:tool.call"])
            )
            .await
            .unwrap(),
            1
        );
        assert_eq!(agent.registered_hook_names(), ["ext_box"]);
        let ids = ["ahead", "box"];
        assert!(matches!(
            attach(&mut agent, &options(&ids, &["box:echo"], &[])).await,
            Err(Error::Denied(
                "extension tool name collision or registry capacity exceeded"
            ))
        ));
        assert!(matches!(
            attach(&mut agent, &options(&ids, &[], &["box:tool.result"])).await,
            Err(Error::Denied("extension hook registry collision/capacity"))
        ));
        let mut full = options(&ids, &[], &[]);
        full.extension_tool_allow = (0..MAX_TOOLS).map(|n| format!("ahead:t{n}")).collect();
        assert!(matches!(
            attach(&mut agent, &full).await,
            Err(Error::Denied(
                "extension tool name collision or registry capacity exceeded"
            ))
        ));
        assert_eq!(
            fs::read(&starts).unwrap(),
            b"x",
            "no rejected batch may start even its first child"
        );
        assert!(matches!(
            attach(&mut agent, &options(&["fresh"], &["fresh:absent"], &[])).await,
            Err(Error::Denied("extension tool grant not advertised"))
        ));
        assert_eq!(fs::read(&starts).unwrap(), b"xx");
        fs::remove_file(starts).unwrap();
        assert_eq!(agent.registered_tool_names(), ["ext__box__echo"]);
        assert_eq!(agent.registered_hook_names(), ["ext_box"]);
        assert!(agent.turns().is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn describe_bounds_received_manifest_before_decoding() {
        let manifest = r#"{"protocol":2,"name":"probe","revision":"1"}"#;
        // Valid JSON whitespace inside the manifest, not outside its result value.
        let program =
            r#"read -r req && printf '{"v":2,"id":1,"ok":true,"result":{%*s%s}\n' "$1" '' "$2""#;
        let spec = |bytes: usize| Spec {
            id: "probe".into(),
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                program.into(),
                "sh".into(),
                (bytes - manifest.len()).to_string(),
                manifest[1..].into(),
            ],
            required_revision: Some("1".into()),
        };
        let (_, offer) = connect(&spec(MAX_MANIFEST)).await.unwrap();
        assert_eq!(offer.manifest.name, "probe");
        assert!(matches!(
            connect(&spec(MAX_MANIFEST + 1)).await,
            Err(Error::Limit("extension manifest exceeds 128 KiB"))
        ));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn render_validates_host_input_before_describe() {
        // A syntactically valid but unknown prompt requires the actual offer.
        let options = Options {
            processes: vec!["box=/bin/sh".into()],
            child_args: vec!["box=-c".into(), format!("box={EMPTY_OFFER}")],
            ..Default::default()
        };
        assert!(matches!(
            render(&options, "box", "bad.name", &[]).await,
            Err(Error::Denied("invalid extension prompt name"))
        ));
        let duplicate = ["name=a".into(), "name=b".into()];
        assert!(matches!(
            render(&options, "box", "hello", &duplicate).await,
            Err(Error::Denied("invalid/duplicate prompt variable"))
        ));
        assert!(matches!(
            render(&options, "box", "hello", &[]).await,
            Err(Error::Denied("prompt not advertised"))
        ));
    }

    #[test]
    fn option_grants_never_infer_execution() {
        assert!(matches!(
            Options {
                abi: Some(3),
                processes: vec!["x=/missing/never-probe".into()],
                ..Default::default()
            }
            .parsed(),
            Err(Error::Unavailable(_))
        ));
        let opts = Options {
            extension_tool_allow: vec!["x:tool".into()],
            ..Options::default()
        };
        assert!(opts.parsed().is_err());
        assert!(Options {
            hooks: vec!["x:prompt".into()],
            ..Options::default()
        }
        .parsed()
        .is_err());
        assert!(!approved_hook("transform_context"));
        assert!(!approved_hook("after_dispatch"));
        let executable = std::env::current_exe().unwrap();
        let check = |ids: &[&str], names: &[&str]| {
            Options {
                processes: ids
                    .iter()
                    .map(|id| format!("{id}={}", executable.display()))
                    .collect(),
                extension_tool_allow: names.iter().map(|s| (*s).into()).collect(),
                ..Default::default()
            }
            .parsed()
        };
        for bad in ["../escape", "tool.call", &"a".repeat(MAX_TOOL_NAME + 1)] {
            assert!(check(&["x"], &[&format!("x:{bad}")]).is_err());
        }
        assert!(check(&["a", "a__b"], &["a:b__c", "a__b:c"]).is_err());
        let id = "s".repeat(24);
        let exact =
            "t".repeat(aw_agent_kernel::capability::MAX_NAME_BYTES - id.len() - "ext____".len());
        assert!(check(&[&id], &[&format!("{id}:{exact}")]).is_ok());
        assert!(check(&[&id], &[&format!("{id}:{exact}t")]).is_err());
        assert!(check(&["x"], &["x:prompt"]).is_ok());
    }
    #[test]
    fn remote_descriptors_and_effects_are_not_permissions() {
        let manifest:Manifest=serde_json::from_value(json!({
            "protocol":2,"name":"fixture","revision":"v1","tools":[{"name":"echo","description":"echo",
                "input_schema":{"type":"object","properties":{"message":{"type":"string"}}}}],
            "hooks":["prompt"],"prompts":[{"name":"greet","description":"user data","arguments":["name"]}]
        })).unwrap();
        let mut invalid_offer = manifest.clone();
        invalid_offer.tools.push(ToolDescriptor {
            name: "unselected".into(),
            description: "not granted".into(),
            input_schema: json!({"type":"object","properties":[]}),
        });
        assert!(invalid_offer.validate().is_err());
        let checked = manifest.validate().unwrap();
        assert!(checked.validators[0].is_valid(&json!({"message":"ok"})));
        assert!(serde_json::from_value::<Manifest>(
            json!({"protocol":2,"name":"x","revision":"v1","tools":[],"unsafe":true})
        )
        .is_err());
        assert!(schema(&ToolDescriptor{name:"bad".into(),description:"bad".into(),input_schema:json!({"type":"object","properties":{"x":{"$ref":"https://evil.invalid/schema"}}})}).is_err());
        for forbidden in [
            json!({"$dynamicRef":"https://evil.invalid/schema"}),
            json!({"$recursiveRef":"https://evil.invalid/schema"}),
            json!({"$id":"https://evil.invalid/schema"}),
            json!({"$ref":"relative.json"}),
            json!({"$schema":"http://json-schema.org/draft-07/schema#"}),
            json!({"$ref":17}),
        ] {
            let input_schema = json!({"type":"object","properties":{"x":forbidden}});
            assert!(schema(&ToolDescriptor {
                name: "bad".into(),
                description: "bad".into(),
                input_schema
            })
            .is_err());
        }
        assert!(schema(&ToolDescriptor{name:"good".into(),description:"good".into(),input_schema:json!({
            "type":"object","$defs":{"entry":{"type":"string"}},"properties":{"x":{"$ref":"#/$defs/entry"}}
        })}).is_ok());
    }
}
