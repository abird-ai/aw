//! Disclose model names or change one host-owned run selection. Never invoke a provider.
use super::{discovery, Error, ProcessInvocation, Result, ScopedProcessInvocation};
use aw_agent_core::{PrincipalId, ProviderSelection};
use aw_control::process_extension::{
    self as wire, Body, Fault, ModelsReadReply, ModelsSelectReply, PortCall, Reply, Token,
};

impl<'a> ProcessInvocation<'a> {
    /// Release only these model names to this callback. All selections must be
    /// for the caller's exact registration. No inference or model change occurs.
    pub fn with_models(
        self,
        actor: &PrincipalId,
        current: &'a ProviderSelection,
        alternatives: &[ProviderSelection],
    ) -> Result<ScopedProcessInvocation<'a>> {
        ScopedProcessInvocation::from(self).with_models(actor, current, alternatives)
    }
}

impl<'a> ScopedProcessInvocation<'a> {
    pub fn with_models(
        mut self,
        actor: &PrincipalId,
        current: &'a ProviderSelection,
        alternatives: &[ProviderSelection],
    ) -> Result<Self> {
        if self.models.is_some() {
            return Err(Error::Conflict("callback already has a model release"));
        }
        self.bind_caller(actor)?;
        if &current.identity().actor != actor {
            return Err(Error::Denied("model release belongs to another caller"));
        }
        if alternatives.len() >= wire::MAX_CHOICES {
            return Err(Error::Limit("too many released model choices"));
        }
        current.revalidate()?;
        let mut names = Vec::with_capacity(alternatives.len() + 1);
        names.push(label(current)?);
        for other in alternatives {
            other.validate_model_change_from(current)?;
            let name = label(other)?;
            if names.contains(&name) {
                return Err(Error::Denied("duplicate released model"));
            }
            names.push(name);
        }
        self.models = Some(Models::Read { current, names });
        Ok(self)
    }
}

pub(super) enum Models<'a> {
    Read {
        current: &'a ProviderSelection,
        // Current first, followed by the host's explicitly selected alternatives.
        names: Vec<Token>,
    },
    Select {
        current: &'a mut ProviderSelection,
        target: Option<&'a ProviderSelection>,
    },
}

fn label(s: &ProviderSelection) -> Result<Token> {
    Token::new(s.identity().model.as_str())
        .map_err(|_| Error::Denied("released model is not an ABI 3 label"))
}

impl<'a> Models<'a> {
    pub(super) fn selection(
        actor: &PrincipalId,
        current: &'a mut ProviderSelection,
        target: &'a ProviderSelection,
    ) -> Result<(Self, Body)> {
        if actor != &current.identity().actor {
            return Err(Error::Denied("model release belongs to another caller"));
        }
        target.validate_model_change_from(current)?;
        let name = label(target)?;
        let input = Body::new(name.as_str().into())
            .map_err(|_| Error::Limit("model name exceeds Action input bound"))?;
        Ok((
            Self::Select {
                current,
                target: Some(target),
            },
            input,
        ))
    }

    pub(super) fn reply(&mut self, id: Token, call: &PortCall) -> Result<Vec<u8>> {
        let result = match (self, call) {
            (Self::Read { current, names }, PortCall::ModelsRead { invocation }) => {
                // Prepare the reply without holding the account publication lock.
                let frame = discovery::frame(&Reply {
                    v: wire::ABI,
                    id: id.clone(),
                    ok: true,
                    result: Some(ModelsReadReply {
                        invocation: invocation.clone(),
                        models: names.clone(),
                        selected: Some(names[0].clone()),
                    }),
                    error: None,
                });
                current.try_while_authorized(|| frame)
            }
            (Self::Select { current, target }, PortCall::ModelsSelect { invocation, model }) => {
                let Some(target) = target
                    .take()
                    .filter(|t| t.identity().model == model.as_str())
                else {
                    return super::callback::fault_frame(id, Fault::PermissionDenied);
                };
                // Prepare the bounded reply before committing. No account
                // lock across serialization, Process I/O or provider calls.
                let frame = discovery::frame(&Reply {
                    v: wire::ABI,
                    id: id.clone(),
                    ok: true,
                    result: Some(ModelsSelectReply {
                        invocation: invocation.clone(),
                        model: model.clone(),
                    }),
                    error: None,
                })?;
                current.try_change_model(target).map(|()| frame)
            }
            _ => return super::callback::fault_frame(id, Fault::PermissionDenied),
        };
        match result {
            Err(Error::Denied(_)) => super::callback::fault_frame(id, Fault::PermissionDenied),
            Err(Error::Conflict(_) | Error::Storage(_)) => {
                super::callback::fault_frame(id, Fault::Unavailable)
            }
            frame => frame,
        }
    }
}
