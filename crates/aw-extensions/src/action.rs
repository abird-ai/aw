//! Explicit ABI 3 Action installation. One live Process per installed offer;
//! settings are released values for one callback, not access to host configuration.
use super::{discovery, Client, Error, Io, Options, Result};
use aw_agent_core::{
    extension_registry::{
        authoring::{Action, ActionHandle},
        ExtensionRegistry,
    },
    CancellationToken, ComponentVersion,
};
use aw_control::process_extension::{
    self as wire, Answer, Body, Budget, Call, Declaration, Fault, HostCall, Invoke, Port, PortCall,
    PublicSetting, Reply, Request, Role, SettingsGetReply, Token,
};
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

pub struct ActionInvocation<'a> {
    pub deadline: Instant,
    pub cancellation: &'a CancellationToken,
    pub nested_calls: u16,
    pub setting: Option<&'a ReleasedSetting>,
}

pub struct ProcessAction {
    client: Arc<Client>,
    declaration: Declaration,
    input: jsonschema::Validator,
    result: jsonschema::Validator,
}

/// Install the entire Action-only offer in the caller's original registry. A
/// mixed offer is inspectable but never partially installed by this operation.
pub async fn install_process_actions(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
) -> Result<Vec<ActionHandle<ProcessAction>>> {
    let specs = discovery::definition_specs(options)?;
    let [spec] = specs.as_slice() else {
        return Err(Error::Denied("select one pinned Action process"));
    };
    if spec.required_revision.is_none() {
        return Err(Error::Denied("select one pinned Action process"));
    }
    if registry.revision()? != expected_revision {
        return Err(Error::Conflict("stale Action installation revision"));
    }
    let mut schemas = Vec::new();
    let (io, manifest) =
        discovery::describe(spec, |input, result| schemas.push((input, result))).await?;
    if manifest.definitions.is_empty()
        || manifest
            .definitions
            .iter()
            .any(|d| d.definition.role != Role::Action)
    {
        return Err(Error::Denied(
            "Action installation needs an Action-only offer",
        ));
    }
    let client = Arc::new(Client::new(io, 2));
    registry.register(&spec.id, Some(expected_revision), |stage| {
        if !client.available() {
            return Err(Error::Unavailable("selected Action process unavailable"));
        }
        manifest
            .definitions
            .into_iter()
            .zip(schemas)
            .map(|(declaration, (input, result))| {
                let action = Arc::new(ProcessAction {
                    client: client.clone(),
                    declaration,
                    input,
                    result,
                });
                let def = &action.declaration.definition;
                stage.action(
                    def.id.as_str(),
                    ComponentVersion::new(def.revision.as_str(), def.contract_version.get())?,
                    def.id.as_str(),
                    "",
                    action.clone(),
                )
            })
            .collect()
    })
}

impl Action for ProcessAction {
    type Input = Body;
    type Output = std::result::Result<Body, Fault>;
    type Context<'a> = ActionInvocation<'a>;
    async fn run<'a>(&'a self, ctx: Self::Context<'a>, input: Body) -> Result<Self::Output> {
        if ctx.cancellation.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let remaining = ctx
            .deadline
            .saturating_duration_since(Instant::now())
            .as_millis();
        if remaining == 0 {
            return Err(Error::Timeout);
        }
        if remaining > 600_000 || ctx.nested_calls > wire::MAX_NESTED_CALLS {
            return Err(Error::Limit("invalid Action invocation budget"));
        }
        // Fail busy instead of parking a synchronous re-entry behind itself.
        let mut slot = self
            .client
            .io
            .try_lock()
            .map_err(|_| Error::Conflict("Action process is busy"))?;
        self.client.check_live(&mut slot)?;
        if !self.input.is_valid(input.get()) {
            return Err(Error::Denied("Action input fails selected schema"));
        }
        if let Some(value) = ctx.setting.and_then(|s| s.value.as_ref()) {
            value
                .validate()
                .map_err(|_| Error::Denied("invalid released setting"))?;
        }
        let mut nonce = [0; 16];
        getrandom::fill(&mut nonce)
            .map_err(|_| Error::Unavailable("cannot mint Action invocation scope"))?;
        let id = self.client.next_id.load(Ordering::Relaxed);
        let request = Request {
            v: wire::ABI,
            id: Token::new(format!("h:{id}")).expect("bounded host ID"),
            call: Call::Host(HostCall::Invoke(Invoke {
                definition: self.declaration.definition.clone(),
                invocation: Token::new(format!("i:{:032x}", u128::from_be_bytes(nonce)))
                    .expect("bounded invocation nonce"),
                budget: Budget {
                    remaining_ms: remaining as u32,
                    nested_calls: ctx.nested_calls,
                    depth: 0,
                },
                input,
            })),
        };
        request
            .validate()
            .map_err(|_| Error::Limit("invalid or oversized Action request"))?;
        let bytes = discovery::frame(&request)?;
        if ctx.cancellation.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut sent = self.client.dispatch(&mut slot, id, ctx.deadline)?;
        let io = sent
            .io
            .as_mut()
            .ok_or(Error::Unavailable("Action process unavailable"))?;
        let answer = tokio::select! { biased;
            _ = ctx.cancellation.cancelled() => return Err(Error::Cancelled),
            answer = timeout_at(ctx.deadline, self.drive(io, &ctx, &request, bytes)) => answer.map_err(|_| Error::Timeout)??,
        };
        if ctx.cancellation.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if Instant::now() >= ctx.deadline {
            return Err(Error::Timeout);
        }
        // Preserve a correlated unknown outcome for inspection, but do not
        // admit another callback on the uncertain connection.
        sent.finished = !matches!(answer, Err(Fault::UnknownOutcome));
        Ok(answer)
    }
}

impl ProcessAction {
    /// Observation only: not authority to invoke or proof that every descendant exited.
    pub fn is_available(&self) -> bool {
        self.client.available()
    }

    async fn drive(
        &self,
        io: &mut Io,
        ctx: &ActionInvocation<'_>,
        root: &Request,
        mut frame: Vec<u8>,
    ) -> Result<std::result::Result<Body, Fault>> {
        let Call::Host(HostCall::Invoke(invoke)) = &root.call else {
            unreachable!()
        };
        let mut seen = BTreeSet::new();
        loop {
            if Instant::now() >= ctx.deadline {
                return Err(Error::Timeout);
            }
            if ctx.cancellation.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let line = io.exchange(&frame, ctx.deadline).await?;
            #[derive(serde::Deserialize)]
            struct Header {
                id: Token,
            }
            let header: Header = serde_json::from_slice(&line)
                .map_err(|_| Error::Protocol("invalid Action frame"))?;
            if header.id == root.id {
                return match Reply::decode_for(root, &line)
                    .map_err(|_| Error::Protocol("invalid Action reply"))?
                {
                    Answer::Returned(body) if self.result.is_valid(body.get()) => Ok(Ok(body)),
                    Answer::Failed(fault) => Ok(Err(fault)),
                    _ => Err(Error::Protocol("Action result fails selected schema")),
                };
            }
            let request = Request::decode(&line)
                .map_err(|_| Error::Protocol("invalid nested Action request"))?;
            let Call::Child(call) = request.call else {
                return Err(Error::Protocol(
                    "unexpected host request from Action process",
                ));
            };
            if call.invocation() != &invoke.invocation || !seen.insert(request.id.clone()) {
                return Err(Error::Protocol(
                    "stale Action scope or duplicate nested request",
                ));
            }
            if seen.len() > usize::from(ctx.nested_calls) {
                return Err(Error::Limit("nested Action calls exhausted"));
            }
            let result = match (&call, ctx.setting) {
                (PortCall::SettingsGet { key, .. }, Some(setting))
                    if key == &setting.key
                        && invoke
                            .check_port(&call, &self.declaration, &[Port::SettingsGet])
                            .is_ok() =>
                {
                    Some(SettingsGetReply {
                        invocation: invoke.invocation.clone(),
                        key: key.clone(),
                        value: setting.value.clone(),
                    })
                }
                _ => None,
            };
            let error = result.is_none().then_some(Fault::PermissionDenied);
            frame = discovery::frame(&Reply {
                v: wire::ABI,
                id: request.id,
                ok: result.is_some(),
                result,
                error,
            })?;
        }
    }
}
