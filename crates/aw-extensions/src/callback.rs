//! Shared ABI 3 handshake, bounded callback dispatch and invocation-scoped settings.
mod limits;
use super::{discovery, model_read::Models, Client, Error, Io, ProcessLaunch, Result};
use aw_agent_core::{CancellationToken, ExtensionRegistry, PrincipalId};
use aw_control::process_extension::{
    self as wire, Answer, Body, Budget, Call, CheckedRequest, Declaration, Fault, HostCall, Invoke,
    PortCall, PublicSetting, Reply, Request, SettingsGetReply, Token,
};
use limits::Frame;
use std::{
    collections::BTreeSet,
    sync::{atomic::Ordering, Arc},
};
use tokio::time::{timeout_at, Instant};

/// One ordinary value the calling host has explicitly authorized for disclosure.
/// `None` as the value is a released *unset* setting, not a wildcard.
pub struct ReleasedSetting {
    pub key: Token,
    pub value: Option<PublicSetting>,
}

pub struct ProcessInvocation<'a> {
    pub deadline: Instant,
    pub cancellation: &'a CancellationToken,
    pub nested_calls: u16,
    pub setting: Option<&'a ReleasedSetting>,
}

/// Host-selected releases for this invocation only. Plain invocations carry none.
pub struct ScopedProcessInvocation<'a> {
    pub(super) base: ProcessInvocation<'a>,
    pub(super) caller: Option<PrincipalId>,
    pub(super) models: Option<Models<'a>>,
    pub(super) tools: Option<super::tool_inspect::ToolRead<'a>>,
    pub(super) stop: Option<super::process_stop::Stop<'a>>,
    #[cfg(feature = "store-state")]
    pub(super) state: Option<super::state::StatePort<'a>>,
    #[cfg(feature = "native-ui")]
    pub(super) ui: Option<aw_agent_core::extension_registry::authoring::ui::Interaction<'a>>,
    #[cfg(feature = "store-events")]
    pub(super) event_page: Option<Box<super::ReleasedEventPage>>,
    #[cfg(feature = "store-events")]
    pub(super) publication: Option<Box<super::event_page::Publication>>,
}
impl<'a> From<ProcessInvocation<'a>> for ScopedProcessInvocation<'a> {
    fn from(base: ProcessInvocation<'a>) -> Self {
        Self {
            base,
            caller: None,
            models: None,
            tools: None,
            stop: None,
            #[cfg(feature = "store-state")]
            state: None,
            #[cfg(feature = "native-ui")]
            ui: None,
            #[cfg(feature = "store-events")]
            event_page: None,
            #[cfg(feature = "store-events")]
            publication: None,
        }
    }
}

impl ScopedProcessInvocation<'_> {
    pub(super) fn bind_caller(&mut self, actor: &PrincipalId) -> Result<()> {
        match &self.caller {
            Some(original) if original != actor => Err(Error::Denied(
                "callback releases belong to different callers",
            )),
            Some(_) => Ok(()),
            None => {
                self.caller = Some(actor.clone());
                Ok(())
            }
        }
    }
}

pub(super) fn nonce(prefix: &str) -> Result<Token> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| Error::Unavailable("cannot mint callback invocation scope"))?;
    Token::new(format!("{prefix}:{:032x}", u128::from_be_bytes(bytes)))
        .map_err(|_| Error::Protocol("invalid callback nonce"))
}

pub(super) fn fault_frame(id: Token, error: Fault) -> Result<Vec<u8>> {
    discovery::frame(&Reply::<()> {
        v: wire::ABI,
        id,
        ok: false,
        result: None,
        error: Some(error),
    })
}

pub(super) struct Callback {
    pub(super) client: Arc<Client>,
    declaration: Arc<Declaration>,
    input: jsonschema::Validator,
    result: jsonschema::Validator,
}

/// Selected namespace and any host-only registration work for this
/// publication. A fresh handshake never supplies native definitions.
pub(super) struct Package<'a> {
    pub(super) id: String,
    pub(super) revision: Token,
    pub(super) sandboxed: bool,
    pub(super) domain: Option<aw_agent_core::ResourceDomain>,
    pub(super) inert: Option<super::SelectedInertDefinitions<'a>>,
}

/// Compare the configured package before launching any candidate code.
pub(super) enum PackagePin<'a> {
    Install,
    Restart(&'a Token),
    Reload(&'a Token),
}

pub(super) async fn prepare_callbacks<'a>(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    launch: ProcessLaunch<'_>,
    selected_owner: Option<&Token>,
    pin: PackagePin<'_>,
    definitions: impl IntoIterator<Item = &'a Declaration>,
    check_offer: impl FnOnce(&[Declaration]) -> Result<()>,
) -> Result<(Package<'static>, Vec<Callback>)> {
    let mut specs = launch.specs()?;
    if specs.len() != 1 {
        return Err(Error::Denied("select one pinned callback process"));
    }
    let spec = specs.pop().unwrap();
    if selected_owner.is_some_and(|owner| owner.as_str() != spec.id) {
        return Err(Error::Denied(
            "callback definition belongs to a different selected extension",
        ));
    }
    aw_agent_core::extension_registry::validate_extension_id(&spec.id)?;
    let Some(revision) = spec.required_revision.as_deref() else {
        return Err(Error::Denied("select one pinned callback process"));
    };
    match pin {
        PackagePin::Restart(old) if old.as_str() != revision => {
            return Err(Error::Denied(
                "restart requires the original package revision",
            ));
        }
        PackagePin::Reload(old) if old.as_str() == revision => {
            return Err(Error::Denied(
                "reload requires a different package revision",
            ));
        }
        _ => {}
    }
    if registry.revision()? != expected_revision {
        return Err(Error::Conflict("stale callback installation revision"));
    }
    let mut schemas = Vec::new();
    let (io, manifest) = discovery::describe(spec, definitions, check_offer, |input, result| {
        schemas.push((input, result))
    })
    .await?;
    let client = Arc::new(Client::new(io, 2));
    let callbacks = manifest
        .definitions
        .into_iter()
        .zip(schemas)
        .map(|(declaration, (input, result))| Callback {
            client: client.clone(),
            declaration: Arc::new(declaration),
            input,
            result,
        })
        .collect();
    Ok((
        Package {
            id: manifest.name.as_str().to_owned(),
            revision: manifest.revision,
            sandboxed: launch.sandboxed(),
            domain: launch.resource_domain().cloned(),
            inert: None,
        },
        callbacks,
    ))
}

impl Callback {
    pub(super) fn definition(&self) -> &wire::DefinitionRef {
        &self.declaration.definition
    }
    pub(super) fn declaration(&self) -> &Declaration {
        &self.declaration
    }
    pub(super) fn retain_declaration(&self) -> Arc<Declaration> {
        self.declaration.clone()
    }
    pub(super) fn accepts(&self, input: &serde_json::Value) -> bool {
        self.input.is_valid(input)
    }
    pub(super) fn available(&self) -> bool {
        self.client.available()
    }
    pub(super) fn require_available(&self) -> Result<()> {
        if self.client.available() {
            Ok(())
        } else {
            Err(Error::Unavailable("selected callback process unavailable"))
        }
    }
    pub(super) fn retired(&self) -> Result<bool> {
        self.client.retired()
    }
    pub(super) async fn wait_retired(&self) -> Result<()> {
        self.client.wait_retired().await
    }
    pub(super) async fn invoke(
        &self,
        call: ScopedProcessInvocation<'_>,
        input: Body,
    ) -> Result<std::result::Result<Body, Fault>> {
        self.invoke_inner(call, input, None, Ok).await
    }

    pub(super) async fn invoke_typed<T: serde::de::DeserializeOwned>(
        &self,
        call: ScopedProcessInvocation<'_>,
        input: Body,
        result_schema: &Body,
    ) -> Result<std::result::Result<T, Fault>> {
        if self.declaration.result_schema != *result_schema {
            return Err(Error::Denied(
                "callback result schema differs from selection",
            ));
        }
        self.invoke_inner(call, input, None, |body| {
            serde_json::from_value(body.into_value())
                .map_err(|_| Error::Protocol("callback result fails host decoding"))
        })
        .await
    }

    pub(super) async fn invoke_inner<T>(
        &self,
        mut call: ScopedProcessInvocation<'_>,
        input: Body,
        read: Option<Box<super::tool_call::ReadCall<'_, '_>>>,
        decode: impl FnOnce(Body) -> Result<T>,
    ) -> Result<std::result::Result<T, Fault>> {
        let ctx = &mut call.base;
        if ctx.cancellation.is_cancelled() {
            return Err(Error::Cancelled);
        }
        // Fail busy instead of parking a synchronous re-entry behind itself.
        let mut slot = self
            .client
            .io
            .try_lock()
            .map_err(|_| Error::Conflict("callback process is busy"))?;
        if ctx.nested_calls > wire::MAX_NESTED_CALLS {
            return Err(Error::Limit("invalid callback invocation budget"));
        }
        let agent_limit = aw_agent_core::cancellation::current_deadline();
        if let Some(deadline) = agent_limit {
            ctx.deadline = ctx.deadline.min(deadline);
        }
        let frame = Frame::enter(ctx)?;
        let standalone = frame.depth == 0 && agent_limit.is_none();
        if !standalone && call.stop.is_some() {
            return Err(Error::Denied("Process stop requires a standalone Action"));
        }
        #[cfg(feature = "store-state")]
        if !standalone && call.state.is_some() {
            return Err(Error::Denied("Process State requires a standalone Action"));
        }
        #[cfg(feature = "store-events")]
        if !standalone && call.publication.is_some() {
            return Err(Error::Denied(
                "Event publication requires a standalone Action",
            ));
        }
        let remaining = ctx
            .deadline
            .saturating_duration_since(Instant::now())
            .as_millis();
        if remaining == 0 {
            return Err(Error::Timeout);
        }
        if remaining > 600_000 {
            return Err(Error::Limit("invalid callback invocation budget"));
        }
        if !self.accepts(input.get()) {
            return Err(Error::Denied("callback input fails selected schema"));
        }
        if let Some(value) = ctx.setting.and_then(|s| s.value.as_ref()) {
            value
                .validate()
                .map_err(|_| Error::Denied("invalid released setting"))?;
        }
        // Extra output can cross the idle probe. Use increasing, nonconsecutive
        // IDs so a queued reply for the previous ID + 1 cannot match.
        let gap =
            getrandom::u32().map_err(|_| Error::Unavailable("cannot mint callback request ID"))?;
        let id = self
            .client
            .next_id
            .load(Ordering::Relaxed)
            .checked_add(1 + u64::from(gap))
            .ok_or(Error::Limit("extension request ID exhausted"))?;
        let request = Request {
            v: wire::ABI,
            id: Token::new(format!("h:{id}")).expect("bounded host ID"),
            call: Call::Host(HostCall::Invoke(Invoke {
                definition: self.declaration.definition.clone(),
                invocation: nonce("i")?,
                budget: Budget {
                    remaining_ms: remaining as u32,
                    nested_calls: ctx.nested_calls,
                    depth: frame.depth,
                },
                input,
            })),
        };
        let (request, bytes) = request
            .encode_checked()
            .map_err(|_| Error::Limit("invalid or oversized callback request"))?;
        let deadline = ctx.deadline;
        let cancel = ctx.cancellation;
        let exchange = async {
            // An already cancelled or expired preparation has not handed off
            // the frame. Leave both the request ID and the peer intact.
            frame.available()?;
            let mut sent = self.client.dispatch(&mut slot, id, deadline)?;
            let io = sent.connection()?;
            // Nested host callbacks poll on this same task. Keep the drive
            // state off the parent future at each depth, regardless of ports.
            let answer = frame
                .run(Box::pin(self.drive(io, call, request, bytes, read)))
                .await?;
            let answer = match answer {
                Ok(body) => decode(body).map(Ok),
                Err(fault) => Ok(Err(fault)),
            };
            frame.available()?;
            let answer = answer?;
            // Preserve a correlated unknown outcome for inspection, but do not
            // admit another callback on the uncertain connection.
            sent.finished = !matches!(answer, Err(Fault::UnknownOutcome));
            Ok(answer)
        };
        tokio::select! { biased;
            _ = cancel.cancelled() => Err(Error::Cancelled),
            answer = timeout_at(deadline, exchange) => answer.map_err(|_| Error::Timeout)?,
        }
    }
    async fn drive(
        &self,
        io: &mut Io,
        call: ScopedProcessInvocation<'_>,
        root: CheckedRequest<'_>,
        mut frame: Vec<u8>,
        mut read: Option<Box<super::tool_call::ReadCall<'_, '_>>>,
    ) -> Result<std::result::Result<Body, Fault>> {
        let ScopedProcessInvocation {
            base: ctx,
            mut models,
            mut tools,
            mut stop,
            #[cfg(feature = "store-state")]
            state,
            #[cfg(feature = "native-ui")]
            mut ui,
            #[cfg(feature = "store-events")]
            mut event_page,
            #[cfg(feature = "store-events")]
            mut publication,
            ..
        } = call;
        let Call::Host(HostCall::Invoke(invoke)) = &root.request().call else {
            unreachable!()
        };
        if invoke.definition != self.declaration.definition {
            return Err(Error::Protocol(
                "callback differs from selected declaration",
            ));
        }
        let mut seen = BTreeSet::new();
        let mut line = Vec::new();
        loop {
            Frame::check_live()?;
            io.exchange_into(&frame, ctx.deadline, &mut line).await?;
            #[derive(serde::Deserialize)]
            struct Header {
                id: Token,
            }
            let header: Header = serde_json::from_slice(&line)
                .map_err(|_| Error::Protocol("invalid callback frame"))?;
            if header.id == root.request().id {
                return match root
                    .decode_reply(&line)
                    .map_err(|_| Error::Protocol("invalid callback reply"))?
                {
                    Answer::Returned(body) if self.result.is_valid(body.get()) => Ok(Ok(body)),
                    Answer::Failed(fault) => Ok(Err(fault)),
                    _ => Err(Error::Protocol("callback result fails selected schema")),
                };
            }
            let request = Request::decode(&line)
                .map_err(|_| Error::Protocol("invalid nested callback request"))?;
            let Call::Child(call) = request.call else {
                return Err(Error::Protocol(
                    "unexpected host request from callback process",
                ));
            };
            if call.invocation() != &invoke.invocation || !seen.insert(request.id.clone()) {
                return Err(Error::Protocol(
                    "stale callback scope or duplicate nested request",
                ));
            }
            // Decode already checked the call shape. Declaration and budget
            // alone grant nothing; each branch requires its scoped release.
            Frame::charge()?;
            if !self.declaration.requested_ports.contains(&call.port()) {
                frame = fault_frame(request.id, Fault::PermissionDenied)?;
                continue;
            }
            frame = match &call {
                #[cfg(feature = "store-state")]
                PortCall::StateGet { .. } | PortCall::StateAppend { .. } => match &state {
                    Some(port) => port.reply(request.id, call, &ctx).await?,
                    None => fault_frame(request.id, Fault::PermissionDenied)?,
                },
                #[cfg(feature = "native-ui")]
                PortCall::UiNotify { .. }
                | PortCall::UiConfirm { .. }
                | PortCall::UiSelect { .. } => {
                    tokio::select! {
                        biased;
                        lost = io.interrupted() => match lost? {},
                        result = super::interaction::reply(ui.take(), request.id, call) => result?,
                    }
                }
                #[cfg(feature = "store-events")]
                PortCall::EventsPublish {
                    invocation,
                    event,
                    data,
                } => match publication.take() {
                    Some(grant) => {
                        grant
                            .reply(request.id, invocation.clone(), event, data, &ctx)
                            .await?
                    }
                    None => fault_frame(request.id, Fault::PermissionDenied)?,
                },
                #[cfg(feature = "store-events")]
                PortCall::EventsRead {
                    invocation,
                    event,
                    after,
                    limit,
                } => match event_page.take_if(|page| page.permits(event, after, *limit)) {
                    Some(page) => {
                        page.reply(request.id, invocation.clone(), *limit, &ctx)
                            .await?
                    }
                    None => fault_frame(request.id, Fault::PermissionDenied)?,
                },
                PortCall::ProcessControl {
                    invocation,
                    process,
                    action: wire::ProcessAction::Stop,
                } => match stop.take() {
                    Some(release) => release.reply(request.id, invocation, process).await?,
                    None => fault_frame(request.id, Fault::PermissionDenied)?,
                },
                PortCall::ToolsCall {
                    invocation,
                    tool,
                    arguments,
                } => match read.take() {
                    Some(release) => {
                        release
                            .reply(request.id, invocation, tool, arguments)
                            .await?
                    }
                    None => fault_frame(request.id, Fault::PermissionDenied)?,
                },
                PortCall::ToolsSetVisible {
                    invocation,
                    tools: requested,
                } => match &mut tools {
                    Some(release) => release.restrict(request.id, invocation, requested)?,
                    None => fault_frame(request.id, Fault::PermissionDenied)?,
                },
                PortCall::ToolsRegistered { .. }
                | PortCall::ToolsCallable { .. }
                | PortCall::ToolsVisible { .. } => match &tools {
                    Some(release) => release.reply(request.id, &call)?,
                    None => fault_frame(request.id, Fault::PermissionDenied)?,
                },
                PortCall::ModelsRead { .. } | PortCall::ModelsSelect { .. } => match &mut models {
                    Some(models) => models.reply(request.id, &call)?,
                    None => fault_frame(request.id, Fault::PermissionDenied)?,
                },
                PortCall::SettingsGet { key, invocation } => {
                    match ctx.setting.filter(|s| s.key == *key) {
                        Some(setting) => discovery::frame(&Reply {
                            v: wire::ABI,
                            id: request.id,
                            ok: true,
                            result: Some(SettingsGetReply {
                                invocation: invocation.clone(),
                                key: key.clone(),
                                value: setting.value.clone(),
                            }),
                            error: None,
                        })?,
                        None => fault_frame(request.id, Fault::PermissionDenied)?,
                    }
                }
                _ => fault_frame(request.id, Fault::PermissionDenied)?,
            };
        }
    }
}
