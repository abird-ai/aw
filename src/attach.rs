//! Native same-user client. Dispatch occurs before loading local config or a
//! SessionStore: connecting never exports a key or starts a competing owner.
use aw::{terminal, Error, Result};
use aw_client::{Client, Command, Packet, PromptInput, Receipt, SavedPromptLocator, Snapshot};
use clap::Args as ClapArgs;
use rustyline::{history::MemHistory, Cmd, Editor, KeyCode, KeyEvent, Modifiers};
use serde_json::Value;
use std::{
    io::{self, IsTerminal, Read, Write},
    path::PathBuf,
};

#[derive(ClapArgs, Debug)]
#[command(group(clap::ArgGroup::new("control_attachment")
    .args(["control_origin", "control_stdio", "control_command"])
    .conflicts_with_all(["context_action", "send", "print", "snapshot", "sessions", "tree", "inspect", "branch", "account", "model", "request_id", "receipt", "submit", "observe", "status", "command"])))]
pub(crate) struct Args {
    /// Explicit context command JSON file. Provider credentials remain at their executor.
    #[arg(long)]
    context_action: Option<PathBuf>,
    #[arg(long)]
    socket: PathBuf,
    /// Print the currently available Control Agent ref.
    #[arg(long)]
    control_origin: bool,
    /// Relay Control v2 over stdin/stdout for this exact Agent on the running owner.
    #[arg(long, value_name = "ORIGIN")]
    control_stdio: Option<aw_control::AgentRef>,
    /// Execute one typed Control Job request on the exact Agent using the SDK.
    #[arg(long, value_name = "ORIGIN")]
    control_command: Option<aw_control::AgentRef>,
    /// Look up a prompt receipt by its original request ID, including a settled structured answer.
    #[arg(long, value_name = "REQUEST_ID", conflicts_with_all = ["context_action", "send", "print", "snapshot", "sessions", "tree", "inspect", "branch", "account", "model", "request_id"])]
    receipt: Option<String>,
    /// Observe an accepted receipt on this owner until the original run ends.
    #[arg(long, requires = "receipt")]
    wait: bool,
    /// Submit exact PromptInput or a v2 Agent locator from stdin; print the original receipt.
    #[arg(long, conflicts_with_all = ["context_action", "send", "print", "snapshot", "sessions", "tree", "inspect", "branch", "account", "model", "request_id", "receipt"])]
    submit: bool,
    /// Observe one exact original prompt or saved locator; stream native packets as JSON lines.
    #[arg(long, conflicts_with_all = ["context_action", "send", "print", "snapshot", "sessions", "tree", "inspect", "branch", "account", "model", "request_id", "receipt", "submit"])]
    observe: bool,
    /// Read exact prompt status from a saved submission or locator; never follow or submit.
    #[arg(long, conflicts_with_all = ["context_action", "send", "print", "snapshot", "sessions", "tree", "inspect", "branch", "account", "model", "request_id", "receipt", "submit", "observe", "command"])]
    status: bool,
    /// Execute one explicit ordinary native command from piped JSON on the pinned owner.
    #[arg(long, conflicts_with_all = ["context_action", "send", "print", "snapshot", "sessions", "tree", "inspect", "branch", "account", "model", "request_id", "receipt", "submit", "observe"])]
    command: bool,
    /// Send one prompt. stdin is read only with --output-print and no --attach-send.
    #[arg(long, conflicts_with_all=["snapshot", "sessions", "tree", "inspect"])]
    send: Option<String>,
    #[arg(short='p', long, conflicts_with_all=["snapshot", "sessions", "tree", "inspect"])]
    print: bool,
    #[arg(long, conflicts_with_all=["sessions", "tree", "inspect"])]
    snapshot: bool,
    #[arg(long, conflicts_with_all=["tree", "inspect"])]
    sessions: bool,
    #[arg(long, conflicts_with = "inspect")]
    tree: bool,
    /// Inspect a saved Agent ref (or legacy Session) without switching the owner.
    #[arg(long, value_name = "AGENT_REF_OR_SESSION")]
    inspect: Option<String>,
    /// Legacy Session inspection only.
    #[arg(long, requires = "inspect")]
    branch: Option<String>,
    /// Opaque permitted account ID; never a local config/profile or credential.
    #[arg(long, requires = "model")]
    account: Option<String>,
    #[arg(long, requires = "account")]
    model: Option<String>,
    /// Semantic request identity; only valid with an explicit one-shot send.
    #[arg(long, requires = "send")]
    request_id: Option<String>,
}
#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Submission {
    expected_instance: String,
    input: PromptInput,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LocatedPrompt {
    expected_instance: String,
    locator: SavedPromptLocator,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum PromptEnvelope {
    Original(Submission),
    Saved(LocatedPrompt),
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandSubmission {
    expected_instance: String,
    command: Command,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ControlSubmission {
    expected_instance: String,
    request: aw_control::Request,
}

// The wire request is shared with SDK/MCP; this adapter only selects the
// existing typed Job methods. No new dispatch or observation authority.
async fn control_job_command(
    client: &mut aw_client::LocalControlClient,
    request: aw_control::Request,
) -> aw_client::Result<aw_control::ResultValue> {
    use aw_control::{Call, JobListPage, ResultValue, SendJobRequest, StreamReadPage};
    let key = request.operation_key;
    let required_key = || key.ok_or(aw_client::Error::Protocol("Job operation key required"));
    Ok(match request.call {
        Call::SystemDescribe(_) => ResultValue::SystemDescribe(client.describe().await?),
        Call::JobsList(request) => {
            ResultValue::JobsList(JobListPage::Children(client.jobs_list(request).await?))
        }
        Call::JobsListTurns(request) => {
            ResultValue::JobsList(JobListPage::Turns(client.jobs_list_turns(request).await?))
        }
        Call::JobsGet(request) => ResultValue::JobsGet(client.jobs_get(request).await?),
        Call::JobsRead(request) => {
            ResultValue::JobsRead(StreamReadPage::Text(client.jobs_read(request).await?))
        }
        Call::JobsReadBinary {
            request,
            for_ack: false,
        } => ResultValue::JobsRead(StreamReadPage::Binary(
            client.jobs_read_binary(request).await?,
        )),
        Call::JobsCancel(request) => {
            ResultValue::JobsCancel(client.jobs_cancel(required_key()?, request).await?)
        }
        Call::JobsSend(request @ SendJobRequest::Process { .. }) => {
            ResultValue::JobsSend(Box::new(client.jobs_send(required_key()?, request).await?))
        }
        Call::OperationsGet(request) => {
            ResultValue::OperationsGet(client.operation(&request.operation_key).await?)
        }
        _ => {
            return Err(aw_client::Error::Protocol(
                "unsupported Job adapter command",
            ))
        }
    })
}

fn read_submission<T: serde::de::DeserializeOwned>() -> Result<T> {
    if io::stdin().is_terminal() {
        return Err(Error::Config(
            "attach submission requires piped JSON".into(),
        ));
    }
    let limit = aw_client::protocol::MAX_REQUEST_BYTES;
    let mut bytes = Vec::new();
    io::stdin()
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(Error::Limit(
            "attach submission exceeds native request limit",
        ));
    }
    serde_json::from_slice(&bytes).map_err(|_| Error::Config("invalid attach submission".into()))
}

fn convert(error: aw_client::Error) -> Error {
    match error {
        aw_client::Error::Io(e) => Error::Io(e),
        other => Error::Config(other.to_string()),
    }
}
fn json(value: &impl serde::Serialize) -> Result<()> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|_| Error::Protocol("cannot render owner reply"))?;
    let shown = if io::stdout().is_terminal() {
        terminal::safe_text(&text)
    } else {
        text
    };
    writeln!(io::stdout(), "{shown}")?;
    Ok(())
}
// Use the existing native Packet envelope. The final Result contains the
// exact PromptStatus, not the latest turn in a possibly switched view.
fn json_packet(output: &mut impl Write, packet: &Packet) -> aw_client::Result<()> {
    serde_json::to_writer(&mut *output, packet)
        .map_err(|error| aw_client::Error::Io(io::Error::other(error)))?;
    output.write_all(b"\n").map_err(client_io)?;
    output.flush().map_err(client_io)
}

fn client_io(error: io::Error) -> aw_client::Error {
    aw_client::Error::Io(error)
}
fn append_output(emitted: &mut String, complete: &str) -> aw_client::Result<()> {
    if complete == emitted {
        return Ok(());
    }
    if let Some(delta) = complete.strip_prefix(emitted.as_str()) {
        write!(io::stdout(), "{}", terminal::safe_text(delta)).map_err(client_io)?;
    } else {
        eprintln!(
            "\n[owner snapshot replaced an incomplete local stream; displaying current text]"
        );
        write!(io::stdout(), "{}", terminal::safe_text(complete)).map_err(client_io)?;
    }
    io::stdout().flush().map_err(client_io)?;
    *emitted = complete.to_owned();
    Ok(())
}
fn agent_target(target: &str, branch: Option<&str>) -> Result<Option<aw_control::AgentRef>> {
    if !target.starts_with('/') {
        return Ok(None);
    }
    if branch.is_some() {
        return Err(Error::Config("an Agent ref cannot take a branch selector".into()));
    }
    aw_control::AgentRef::new(target)
        .map(Some)
        .map_err(|_| Error::Config("invalid canonical Agent ref".into()))
}

fn inspect_command(target: &str, branch: Option<&str>) -> Result<Command> {
    if let Some(agent_ref) = agent_target(target, branch)? {
        return Ok(Command::InspectAgentHistory { agent_ref });
    }
    Ok(Command::Inspect {
        session_id: target.into(),
        branch: branch.unwrap_or("main").into(),
    })
}

fn target(snapshot: &Snapshot) -> Option<(&str, &str)> {
    snapshot
        .saved
        .as_ref()
        .map(|s| (s.session_id.as_str(), s.branch_id.as_str()))
}
fn input_target(p: &PromptInput) -> Option<(&str, &str)> {
    p.session_id.as_deref().zip(p.branch_id.as_deref())
}
struct Attached {
    socket: PathBuf,
    client: Client,
    view: Snapshot,
    selected: Option<(String, String)>,
    /// Retain input and owner instance across ambiguous calls and reconnects.
    unresolved: Option<Submission>,
}
impl Attached {
    async fn connect(
        socket: PathBuf,
        selected: Option<(String, String)>,
    ) -> aw_client::Result<Self> {
        let mut client = Client::connect(&socket).await?;
        let view = client.snapshot().await?;
        Ok(Self {
            socket,
            client,
            view,
            selected,
            unresolved: None,
        })
    }
    fn describe(&self) {
        eprintln!(
            "aw attached · {} · owner {}",
            terminal::safe_text(&self.client.hello().principal),
            terminal::safe_text(&self.socket.display().to_string())
        );
        if let Some(s) = &self.view.saved {
            eprintln!(
                "session {} / {} · revision {}",
                terminal::safe_text(&s.session_id),
                terminal::safe_text(&s.branch_name),
                self.view.revision
            );
        } else {
            eprintln!("memory-only owner · revision {}", self.view.revision);
        }
        eprintln!("Inference and tool effects use this OWNER's current grants. Client provider config and secrets are not loaded.");
        if let Some(p) = &self.view.pending {
            eprintln!(
                "Run {} is active; /follow observes, /cancel explicitly requests cancellation.",
                p.run_id
            );
        } else if self.view.is_busy() {
            eprintln!("The foreground Agent is running an Input.");
        }
        for hint in &self.view.recovery_hints {
            let kind = hint
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("recovery");
            let message = hint
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("durable recovery requires attention");
            eprintln!(
                "recovery · {} · {}",
                terminal::safe_text(kind),
                terminal::safe_text(message)
            );
        }
    }
    async fn refresh(&mut self) -> aw_client::Result<()> {
        let next = self.client.snapshot().await?;
        if target(&next) != target(&self.view) {
            eprintln!("Owner selected a different session/branch. Review the target before sending any preserved draft.");
        }
        self.view = next;
        self.describe();
        Ok(())
    }
    async fn reconnect(&mut self) -> aw_client::Result<()> {
        // No transport retry or command replay. Replacing a client just detaches.
        let mut client = Client::connect(&self.socket).await?;
        let next = client.snapshot().await?;
        if client.hello().instance != self.client.hello().instance {
            eprintln!(
                "Owner instance changed. A missing receipt does not prove old work never ran."
            );
        }
        self.client = client;
        self.view = next;
        self.describe();
        Ok(())
    }
    async fn send(&mut self, text: String, id: Option<String>) -> aw_client::Result<u8> {
        self.send_with_retry(text, id, None).await
    }
    async fn send_with_retry(
        &mut self,
        text: String,
        id: Option<String>,
        retry_operation_id: Option<String>,
    ) -> aw_client::Result<u8> {
        if self.unresolved.is_some() {
            return Err(aw_client::Error::Protocol(
                "an earlier request is unresolved; /recover or explicitly /discard-request first",
            ));
        }
        let mut input = self
            .view
            .prepare(
                id.map(Ok).unwrap_or_else(aw_client::request_id)?,
                text,
                self.selected
                    .as_ref()
                    .map(|(a, m)| (a.as_str(), m.as_str())),
            )
            .map_err(aw_client::Error::Protocol)?;
        input.retry_operation_id = retry_operation_id;
        eprintln!(
            "request {} · account {} · model {}",
            input.request_id,
            terminal::safe_text(&input.account_id),
            terminal::safe_text(&input.model)
        );
        let submission = Submission {
            expected_instance: self.client.hello().instance.clone(),
            input,
        };
        self.unresolved = Some(submission.clone());
        let receipt: Receipt = self
            .client
            .call(Command::Prompt(submission.input.clone()))
            .await?;
        eprintln!(
            "accepted receipt {} ({})",
            receipt.run_id,
            terminal::safe_text(&receipt.state)
        );
        let mut emitted = String::new();
        let status = if receipt.state == "accepted" {
            self.observe(receipt.run_id, Some(&submission), &mut emitted)
                .await?
        } else {
            None
        };
        self.finish(submission, status, &mut emitted).await
    }
    async fn observe(
        &mut self,
        run_id: u64,
        submission: Option<&Submission>,
        emitted: &mut String,
    ) -> aw_client::Result<Option<Value>> {
        use aw_client::protocol::{SavedPromptFollow, SAVED_PROMPT_FOLLOW};
        let exact = submission.filter(|s| {
            s.input.session_id.is_some()
                && self
                    .client
                    .hello()
                    .capabilities
                    .iter()
                    .any(|c| c == SAVED_PROMPT_FOLLOW)
        });
        if let Some(original) = exact {
            let locator = SavedPromptLocator::V1 {
                original: original.input.clone(),
            };
            match self
                .client
                .start_saved_prompt_follow(&original.expected_instance, locator)
                .await?
            {
                SavedPromptFollow::Status(status) => return Ok(Some(status)),
                SavedPromptFollow::Following(id) if id == run_id => {}
                _ => {
                    return Err(aw_client::Error::Protocol(
                        "original prompt run changed; reconnect",
                    ))
                }
            }
        } else {
            // Explicit /follow, unsaved prompts and older owners have no saved locator.
            self.client.start_follow(run_id).await?;
        }
        let mut interrupts = 0;
        loop {
            let next = tokio::select! {
                event=self.client.next_event()=>Some(event),
                signal=tokio::signal::ctrl_c()=>{
                    if signal.is_err(){return Err(aw_client::Error::Protocol("cannot install local interrupt handler"));}
                    interrupts+=1;
                    if interrupts>1{return Err(aw_client::Error::Protocol("detached while cancellation/settlement may still be pending; use /reconnect then /recover"));}
                    let mut control=Client::connect(&self.socket).await?;
                    if control.hello().instance!=self.client.hello().instance{return Err(aw_client::Error::Protocol("owner changed; cancellation target not forwarded to a different owner"));}
                    let _:Value=control.call(Command::Cancel{run_id}).await?;
                    eprintln!("\nCancellation requested for run {run_id}; this cannot undo remote billing or tool effects.");
                    None
                }
            };
            let Some(next) = next else { continue };
            match next?.ok_or(aw_client::Error::Closed)? {
                Packet::Event { event, data, .. } if event == "snapshot" => {
                    let snapshot: Snapshot = serde_json::from_value(data)
                        .map_err(|_| aw_client::Error::Protocol("invalid owner snapshot"))?;
                    if exact.is_some_and(|s| target(&snapshot) != input_target(&s.input)) {
                        return Err(aw_client::Error::Protocol(
                            "unexpected saved prompt snapshot",
                        ));
                    }
                    if let Some(p) = snapshot.pending.as_ref().filter(|p| p.run_id == run_id) {
                        append_output(emitted, &p.answer)?;
                    }
                    self.view = snapshot;
                }
                Packet::Event { event, data, .. } if event == "delta" => {
                    if data["run_id"].as_u64() != Some(run_id) {
                        return Err(aw_client::Error::Protocol("unexpected stream run"));
                    }
                    let text = data["text"]
                        .as_str()
                        .ok_or(aw_client::Error::Protocol("invalid delta"))?;
                    if emitted.len().saturating_add(text.len()) > 4 * 1024 * 1024 {
                        return Err(aw_client::Error::Protocol(
                            "local displayed stream exceeds limit",
                        ));
                    }
                    write!(io::stdout(), "{}", terminal::safe_text(text)).map_err(client_io)?;
                    io::stdout().flush().map_err(client_io)?;
                    emitted.push_str(text);
                }
                Packet::Event { .. } => {}
                Packet::End { reason } => {
                    eprintln!("\n[{}]", terminal::safe_text(&reason));
                    if reason.starts_with("context_revoked") {
                        return Err(aw_client::Error::Protocol(
                            "context revoked; discard cached derived content",
                        ));
                    }
                    return Ok(None);
                }
                _ => return Err(aw_client::Error::Protocol("unexpected observation packet")),
            }
        }
    }
    async fn finish(
        &mut self,
        submission: Submission,
        observed: Option<Value>,
        emitted: &mut String,
    ) -> aw_client::Result<u8> {
        let Submission {
            expected_instance,
            input,
        } = submission;
        let original_view =
            self.view.instance == expected_instance && target(&self.view) == input_target(&input);
        let request_id = input.request_id.clone();
        let status = match observed {
            Some(status) => status,
            None => self.client.lookup_prompt(&expected_instance, input).await?,
        };
        if status["found"].as_bool() != Some(true) {
            eprintln!("No matching receipt at this owner. This is not proof that an earlier owner never executed it; inspect before a deliberate new request.");
            return Ok(4);
        }
        if let Some(answer) = status["turn"]["answer"].as_str() {
            append_output(emitted, answer)?;
        }
        let receipt_state = status["receipt"]["state"].as_str().unwrap_or("unknown");
        if receipt_state == "accepted" {
            eprintln!("The original receipt is still accepted. Nothing was resumed or resubmitted; inspect again or use exact observation.");
            return Ok(4);
        }
        let completion = &status["completion"];
        // Memory owners retain small outcome receipts across reset. Only use the
        // current answer when its view revision still identifies this settlement.
        if status["durable"].as_bool() == Some(false)
            && original_view
            && self.view.revision
                == status["receipt"]["revision"]
                    .as_u64()
                    .unwrap_or(u64::MAX)
                    .saturating_add(1)
        {
            if let Some(id) = completion["turn_id"].as_u64() {
                if let Some(answer) = self
                    .view
                    .turns
                    .iter()
                    .find(|t| t["id"].as_u64() == Some(id))
                    .and_then(|t| t["answer"].as_str())
                {
                    append_output(emitted, answer)?;
                }
            }
        }
        let outcome = completion["outcome"].as_str().unwrap_or("unknown");
        eprintln!("\nrequest {request_id}: receipt {receipt_state}, outcome {outcome}");
        if let Some(error) = completion["error"].as_str() {
            eprintln!("{}", terminal::safe_text(error));
        }
        self.unresolved = None;
        // No local preference, grant or execution directory is restored from history.
        self.refresh().await?;
        Ok(match outcome {
            "completed" => 0,
            "cancelled" => 130,
            "incomplete" => 3,
            "failed" => 1,
            _ => 4,
        })
    }
    async fn retry_hint(&mut self, operation: &str) -> aw_client::Result<u8> {
        let hint = self
            .view
            .recovery_hints
            .iter()
            .find(|h| {
                h.get("operation_id").and_then(Value::as_str) == Some(operation)
                    && h.get("kind").and_then(Value::as_str) == Some("retry_available")
            })
            .cloned()
            .ok_or(aw_client::Error::Protocol(
                "retry operation is not offered by the current durable snapshot; /refresh",
            ))?;
        let actions = hint.get("actions").ok_or(aw_client::Error::Protocol(
            "recovery hint is missing action metadata",
        ))?;
        let prompt = actions
            .get("prompt")
            .and_then(Value::as_str)
            .ok_or(aw_client::Error::Protocol(
                "recovery hint is missing the original prompt",
            ))?
            .to_owned();
        let origin_head = actions
            .get("origin_head")
            .and_then(Value::as_str)
            .ok_or(aw_client::Error::Protocol(
                "recovery hint is missing the original head",
            ))?
            .to_owned();
        let current = self.view.saved.as_ref().ok_or(aw_client::Error::Protocol(
            "durable retry requires a saved session",
        ))?;
        if current.head != origin_head {
            let suffix = operation
                .chars()
                .rev()
                .take(8)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>();
            self.manage(Command::Fork {
                expected_revision: self.view.revision,
                name: format!("retry-{suffix}"),
                at_node: Some(origin_head),
            })
            .await?;
        }
        self.send_with_retry(prompt, None, Some(operation.to_owned()))
            .await
    }
    async fn recover(&mut self) -> aw_client::Result<()> {
        let submission = self
            .unresolved
            .clone()
            .ok_or(aw_client::Error::Protocol("no unresolved local request"))?;
        if !self.client.is_connected() {
            self.reconnect().await?;
        }
        self.finish(submission, None, &mut String::new()).await?;
        Ok(())
    }
    async fn manage(&mut self, command: Command) -> aw_client::Result<()> {
        if self.unresolved.is_some() {
            return Err(aw_client::Error::Protocol("resolve or explicitly discard prior request recovery before changing the shared owner view"));
        }
        self.view = self.client.call(command).await?;
        self.describe();
        Ok(())
    }
}
const HELP:&str="/context-flow {JSON}: explicit prepare/generate/apply; /summary-cancel REQUEST_ID\n/help /quit /status /refresh /reconnect /history /accounts\n/use ACCOUNT MODEL | /use default (next prompt only, owner-registered targets)\n/sessions /branches /tree /usage /inspect AGENT_REF (or SESSION [BRANCH], read only)\n/open AGENT_REF (or SESSION [BRANCH]) /new /fork NAME [NODE] /checkpoint TEXT (change shared active view)\n/follow /cancel /acknowledge inspected\n/retry OPERATION retries an offered durable attempt from its exact original head.\n/recover reads the original receipt only; never follows, cancels or resubmits.\n/discard-request abandons LOCAL recovery metadata only; not effect acknowledgement.\nEnter sends; Alt+Enter newline; Ctrl-C requests cancellation during a stream; Ctrl-D detaches.\nNo local credentials/config/store are loaded by attach. No remote fullscreen client yet.";

/// Relay the greeting, then each request followed by its response. An interrupted frame
/// closes the attachment. The bridge has no mutation retry or independent dispatch.
fn relay_control(socket: std::os::unix::net::UnixStream) -> Result<()> {
    use std::io::{BufRead, BufReader};
    fn frame(
        source: &mut impl BufRead,
        destination: &mut impl Write,
        bytes: &mut Vec<u8>,
        limit: usize,
    ) -> Result<bool> {
        bytes.clear();
        if source.take(limit as u64 + 1).read_until(b'\n', bytes)? == 0 {
            return Ok(false);
        }
        if bytes.len() > limit || bytes.last() != Some(&b'\n') {
            return Err(Error::Protocol("incomplete or oversized Control frame"));
        }
        destination.write_all(bytes)?;
        destination.flush()?;
        Ok(true)
    }

    socket.set_nonblocking(false)?;
    let mut owner = BufReader::new(socket);
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    let mut bytes = Vec::new();
    loop {
        if !frame(
            &mut owner,
            &mut output,
            &mut bytes,
            aw_control::MAX_RESPONSE_BYTES,
        )? {
            return Err(Error::Protocol("Control owner closed before its reply"));
        }
        if !frame(
            &mut input,
            owner.get_mut(),
            &mut bytes,
            aw_control::MAX_REQUEST_BYTES,
        )? {
            return Ok(());
        }
    }
}

pub(crate) fn run_args(args: Args) -> Result<u8> {
    let rt = crate::runtime()?;
    if args.control_origin {
        let origin = rt
            .block_on(async { Client::connect(&args.socket).await?.control_origin().await })
            .map_err(convert)?;
        writeln!(io::stdout().lock(), "{origin}")?;
        return Ok(0);
    }
    if let Some(origin) = &args.control_stdio {
        let socket = rt
            .block_on(async {
                Client::connect(&args.socket)
                    .await?
                    .into_control_stream(origin)
                    .await
            })
            .map_err(convert)?;
        relay_control(socket.into_std()?)?;
        return Ok(0);
    }
    if let Some(origin) = &args.control_command {
        let submission: ControlSubmission = read_submission()?;
        let result = rt
            .block_on(async {
                let client = Client::connect(&args.socket).await?;
                if client.hello().instance != submission.expected_instance {
                    return Err(aw_client::Error::Protocol(
                        "original owner instance changed; command not started",
                    ));
                }
                let mut client = client.into_control(origin).await?;
                control_job_command(&mut client, submission.request).await
            })
            .map_err(convert)?;
        json(&result)?;
        return Ok(0);
    }
    if args.command {
        let request: CommandSubmission = read_submission()?;
        let result: Value = rt
            .block_on(async {
                let mut client = Client::connect(&args.socket).await?;
                if client.hello().instance != request.expected_instance {
                    return Err(aw_client::Error::Protocol(
                        "original owner instance changed; command not started",
                    ));
                }
                client.call(request.command).await
            })
            .map_err(convert)?;
        json(&result)?;
        return Ok(0);
    }
    if args.submit {
        let (instance, command) = match read_submission()? {
            PromptEnvelope::Original(request) => (request.expected_instance, Command::Prompt(request.input)),
            PromptEnvelope::Saved(request) => (request.expected_instance, Command::SubmitSavedPrompt { locator: request.locator }),
        };
        let result: Receipt = rt
            .block_on(async {
                let mut client = Client::connect(&args.socket).await?;
                if client.hello().instance != instance {
                    return Err(aw_client::Error::Protocol(
                        "original owner instance changed; submission not started",
                    ));
                }
                client.call(command).await
            })
            .map_err(convert)?;
        json(&result)?;
        return Ok(0);
    }
    if args.status {
        let request: PromptEnvelope = read_submission()?;
        let status = rt
            .block_on(async {
                let mut client = Client::connect(&args.socket).await?;
                match request {
                    PromptEnvelope::Original(saved) => {
                        client.lookup_prompt(&saved.expected_instance, saved.input).await
                    }
                    PromptEnvelope::Saved(saved) => {
                        client.lookup_saved_prompt(&saved.expected_instance, saved.locator).await
                    }
                }
            })
            .map_err(convert)?;
        json(&status)?;
        return Ok(0);
    }
    if args.observe {
        if io::stdout().is_terminal() {
            return Err(Error::Config(
                "attach observation requires piped JSON output".into(),
            ));
        }
        let observation: PromptEnvelope = read_submission()?;
        let mut output = io::stdout().lock();
        rt.block_on(async {
            let mut client = Client::connect(&args.socket).await?;
            let observe = |packet| json_packet(&mut output, &packet);
            let result = match observation {
                PromptEnvelope::Original(original) => {
                    client.observe_prompt(&original.expected_instance, original.input, observe).await?
                }
                PromptEnvelope::Saved(saved) => {
                    client.observe_saved_prompt(&saved.expected_instance, saved.locator, observe).await?
                }
            };
            json_packet(&mut output, &Packet::Result { value: result })
        })
        .map_err(convert)?;
        return Ok(0);
    }
    if let Some(request_id) = args.receipt {
        let result: Value = rt
            .block_on(async {
                let mut client = Client::connect(&args.socket).await?;
                let command = Command::PromptReceipt { request_id };
                let observed: Value = client.call(command.clone()).await?;
                if args.wait && observed["receipt"]["state"] == "accepted" {
                    let run = observed["receipt"]["run_id"]
                        .as_u64()
                        .filter(|id| *id != 0)
                        .ok_or(aw_client::Error::Protocol(
                            "invalid original receipt run ID",
                        ))?;
                    client.follow(run, |_| Ok(())).await?;
                    client.call(command).await
                } else {
                    Ok(observed)
                }
            })
            .map_err(convert)?;
        json(&result)?;
        return Ok(0);
    }
    if let Some(target) = args.inspect {
        let command = inspect_command(&target, args.branch.as_deref())?;
        let result: Value = rt
            .block_on(async { Client::connect(&args.socket).await?.call(command).await })
            .map_err(convert)?;
        json(&result)?;
        return Ok(0);
    }
    let selected = args.account.zip(args.model);
    let mut host = rt
        .block_on(Attached::connect(args.socket, selected))
        .map_err(convert)?;
    host.describe();
    if let Some(path) = args.context_action {
        let value: Value = serde_json::from_slice(&crate::read_bounded(&path, 256 * 1024)?)
            .map_err(|_| Error::Config("invalid context command JSON".into()))?;
        json(
            &rt.block_on(host.client.call::<Value>(Command::Context {
                expected_revision: host.view.revision,
                command: value,
            }))
            .map_err(convert)?,
        )?;
        return Ok(0);
    }
    if args.snapshot {
        json(&host.view)?;
        return Ok(0);
    }
    if args.sessions {
        json(
            &rt.block_on(host.client.call::<Value>(Command::Sessions))
                .map_err(convert)?,
        )?;
        return Ok(0);
    }
    if args.tree {
        json(
            &rt.block_on(host.client.call::<Value>(Command::Tree))
                .map_err(convert)?,
        )?;
        return Ok(0);
    }
    let mut send = args.send;
    if args.print && send.is_none() {
        if io::stdin().is_terminal() {
            return Err(Error::Config(
                "attach --output-print requires --attach-send or piped stdin".into(),
            ));
        }
        let mut bytes = Vec::new();
        io::stdin()
            .take((aw_client::protocol::MAX_PROMPT_BYTES + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > aw_client::protocol::MAX_PROMPT_BYTES {
            return Err(Error::Limit("prompt exceeds 128 KiB"));
        }
        send = Some(
            String::from_utf8(bytes).map_err(|_| Error::Config("stdin must be UTF-8".into()))?,
        );
    }
    if let Some(text) = send {
        return rt
            .block_on(host.send(text, args.request_id))
            .map_err(convert);
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Error::Config(
            "attach requires a terminal, --attach-snapshot, or --output-print with input".into(),
        ));
    }
    let config = rustyline::Config::builder()
        .max_history_size(128)
        .map_err(|_| Error::Config("editor configuration failed".into()))?
        .auto_add_history(false)
        .build();
    let mut editor = Editor::<(), MemHistory>::with_config(config)
        .map_err(|_| Error::Config("cannot initialize attachment editor".into()))?;
    editor.bind_sequence(KeyEvent(KeyCode::Enter, Modifiers::ALT), Cmd::Newline);
    eprintln!("{HELP}");
    loop {
        let line = match editor.readline("attached> ") {
            Ok(line) => line,
            Err(rustyline::error::ReadlineError::Interrupted) => continue,
            Err(rustyline::error::ReadlineError::Eof) => break,
            Err(_) => return Err(Error::Config("attachment terminal input failed".into())),
        };
        if line.trim().is_empty() {
            continue;
        }
        if !line.contains('\n') && line.starts_with('/') && !line.starts_with("//") {
            let (verb, rest) = line.split_once(' ').unwrap_or((&line, ""));
            let words = rest.split_whitespace().collect::<Vec<_>>();
            let result: Result<()> = match verb {
                "/quit" | "/exit" => break,
                "/help" => {
                    eprintln!("{HELP}");
                    Ok(())
                }
                "/context-flow" => match serde_json::from_str::<Value>(rest) {
                    Ok(command) => rt
                        .block_on(host.client.call::<Value>(Command::Context {
                            expected_revision: host.view.revision,
                            command,
                        }))
                        .map_err(convert)
                        .and_then(|v| json(&v)),
                    Err(_) => Err(Error::Config("/context-flow {typed JSON}".into())),
                },
                "/summary-cancel" => rt
                    .block_on(host.client.call::<Value>(Command::ContextCancel {
                        request_id: rest.trim().into(),
                    }))
                    .map_err(convert)
                    .and_then(|v| json(&v)),
                "/status" => json(&host.view),
                "/history" => json(&host.view.turns),
                "/refresh" => rt.block_on(host.refresh()).map_err(convert),
                "/reconnect" => rt.block_on(host.reconnect()).map_err(convert),
                "/accounts" => rt
                    .block_on(host.client.call::<Value>(Command::Accounts))
                    .map_err(convert)
                    .and_then(|v| json(&v)),
                "/sessions" | "/branches" | "/tree" | "/usage" => {
                    let command = match verb {
                        "/sessions" => Command::Sessions,
                        "/branches" => Command::Branches,
                        "/tree" => Command::Tree,
                        _ => Command::Usage,
                    };
                    rt.block_on(host.client.call::<Value>(command))
                        .map_err(convert)
                        .and_then(|v| json(&v))
                }
                "/inspect" if (1..=2).contains(&words.len()) => {
                    inspect_command(words[0], words.get(1).copied())
                        .and_then(|command| rt.block_on(host.client.call::<Value>(command)).map_err(convert))
                        .and_then(|v| json(&v))
                }
                "/open" if (1..=2).contains(&words.len()) => {
                    let (target, branch) = (words[0], words.get(1).copied());
                    let expected_revision = host.view.revision;
                    agent_target(target, branch).and_then(|reference| {
                        let command = match reference {
                            Some(agent_ref) => Command::OpenAgent { expected_revision, agent_ref },
                            None => Command::Open {
                                expected_revision,
                                session_id: target.into(),
                                branch: branch.unwrap_or("main").into(),
                            },
                        };
                        rt.block_on(host.manage(command)).map_err(convert)
                    })
                }
                "/new" => rt
                    .block_on(host.manage(Command::Reset {
                        expected_revision: host.view.revision,
                    }))
                    .map_err(convert),
                "/fork" if (1..=2).contains(&words.len()) => rt
                    .block_on(host.manage(Command::Fork {
                        expected_revision: host.view.revision,
                        name: words[0].into(),
                        at_node: words.get(1).map(|s| s.to_string()),
                    }))
                    .map_err(convert),
                "/checkpoint" if !rest.trim().is_empty() => rt
                    .block_on(host.manage(Command::Checkpoint {
                        expected_revision: host.view.revision,
                        summary: rest.into(),
                    }))
                    .map_err(convert),
                "/acknowledge" if rest.trim() == "inspected" => rt
                    .block_on(host.manage(Command::Acknowledge {
                        expected_revision: host.view.revision,
                        confirmed_inspected: true,
                    }))
                    .map_err(convert),
                "/use" if rest.trim() == "default" => {
                    host.selected = None;
                    Ok(())
                }
                "/use" if words.len() == 2 => {
                    if host
                        .view
                        .accounts
                        .iter()
                        .any(|a| a.id == words[0] && a.allowed_models.iter().any(|m| m == words[1]))
                    {
                        host.selected = Some((words[0].into(), words[1].into()));
                        Ok(())
                    } else {
                        Err(Error::Denied(
                            "account/model not in the last permitted snapshot; refresh and inspect",
                        ))
                    }
                }
                "/retry" if words.len() == 1 => rt
                    .block_on(host.retry_hint(words[0]))
                    .map(|_| ())
                    .map_err(convert),
                "/recover" => rt.block_on(host.recover()).map_err(convert),
                "/discard-request" => {
                    host.unresolved = None;
                    eprintln!("Local request recovery discarded; no owner effects, hazards or receipts changed.");
                    Ok(())
                }
                "/cancel" => {
                    if let Some(p) = &host.view.pending {
                        rt.block_on(
                            host.client
                                .call::<Value>(Command::Cancel { run_id: p.run_id }),
                        )
                        .map_err(convert)
                        .and_then(|v| json(&v))
                    } else {
                        Err(Error::Config(
                            "no pending run in the viewed snapshot; /refresh".into(),
                        ))
                    }
                }
                "/follow" => {
                    if let Some(p) = &host.view.pending {
                        let id = p.run_id;
                        rt.block_on(host.observe(id, None, &mut String::new()))
                            .map(drop)
                            .map_err(convert)
                    } else {
                        Err(Error::Config(
                            "no pending run in the viewed snapshot; /refresh".into(),
                        ))
                    }
                }
                _ => Err(Error::Config("unknown/incomplete command; /help".into())),
            };
            if let Err(e) = result {
                eprintln!("aw attach: {}", terminal::safe_text(&e.to_string()));
            }
            continue;
        }
        let prompt = if line.starts_with("//") {
            line[1..].to_owned()
        } else {
            line.clone()
        };
        let _ = editor.add_history_entry(line.as_str());
        if let Err(e) = rt.block_on(host.send(prompt, None)) {
            eprintln!("\naw attach: {}", terminal::safe_text(&e.to_string()));
            if host.unresolved.is_some() {
                eprintln!("Exact input remains in memory. /recover is lookup-only; /reconnect never resubmits. /discard-request only abandons the local recovery record.");
            }
        }
    }
    if host.unresolved.is_some() {
        eprintln!("Unresolved local request metadata is being discarded on client exit. Owner work may still be running; inspect its receipts/history before a new request.");
    }
    eprintln!("Detached. The owner, its agent and existing terminals were not stopped.");
    Ok(0)
}
