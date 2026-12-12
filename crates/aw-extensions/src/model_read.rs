//! Per-invocation model names, never a provider catalog, route or selection grant.
use super::{discovery, Error, ProcessInvocation, Result, ScopedProcessInvocation};
use aw_agent_core::{PrincipalId, ProviderSelection};
use aw_control::process_extension::{self as wire, Fault, ModelsReadReply, Reply, Token};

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
        let token = |s: &ProviderSelection| {
            Token::new(s.identity().model.as_str())
                .map_err(|_| Error::Denied("released model is not an ABI 3 label"))
        };
        let mut names = Vec::with_capacity(alternatives.len() + 1);
        names.push(token(current)?);
        for other in alternatives {
            other.validate_model_change_from(current)?;
            let name = token(other)?;
            if names.contains(&name) {
                return Err(Error::Denied("duplicate released model"));
            }
            names.push(name);
        }
        self.models = Some(ModelRead { current, names });
        Ok(self)
    }
}

pub(super) struct ModelRead<'a> {
    current: &'a ProviderSelection,
    // Current first, followed by the host's explicitly selected alternatives.
    names: Vec<Token>,
}
impl ModelRead<'_> {
    pub(super) fn reply(&self, id: Token, invocation: &Token) -> Result<Vec<u8>> {
        // Release a bounded frame under the original grant fence. Never hold
        // the account owner across Process I/O or call a provider here.
        let allowed = self.current.try_while_authorized(|| {
            discovery::frame(&Reply {
                v: wire::ABI,
                id: id.clone(),
                ok: true,
                result: Some(ModelsReadReply {
                    invocation: invocation.clone(),
                    models: self.names.clone(),
                    selected: Some(self.names[0].clone()),
                }),
                error: None,
            })
        });
        match allowed {
            Err(Error::Denied(_)) => super::callback::fault_frame(id, Fault::PermissionDenied),
            Err(Error::Conflict(_) | Error::Storage(_)) => {
                super::callback::fault_frame(id, Fault::Unavailable)
            }
            frame => frame,
        }
    }
}
