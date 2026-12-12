//! Per-invocation model names, never a provider catalog, route or selection grant.
use super::{discovery, Error, ProcessInvocation, Result};
use aw_agent_core::{PrincipalId, ProviderSelection};
use aw_control::process_extension::{self as wire, Fault, ModelsReadReply, Reply, Token};

/// A host-selected callback with additional caller-authorized read ports.
/// Plain `ProcessInvocation`s release no model metadata.
pub struct ScopedProcessInvocation<'a> {
    pub(super) base: ProcessInvocation<'a>,
    pub(super) models: Option<ModelRead<'a>>,
}
impl<'a> From<ProcessInvocation<'a>> for ScopedProcessInvocation<'a> {
    fn from(base: ProcessInvocation<'a>) -> Self {
        Self { base, models: None }
    }
}

impl<'a> ProcessInvocation<'a> {
    /// Release only these model names to this callback. All selections must be
    /// for the caller's exact registration. No inference or model change occurs.
    pub fn with_models(
        self,
        actor: &PrincipalId,
        current: &'a ProviderSelection,
        alternatives: &[ProviderSelection],
    ) -> Result<ScopedProcessInvocation<'a>> {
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
        Ok(ScopedProcessInvocation {
            base: self,
            models: Some(ModelRead { current, names }),
        })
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
