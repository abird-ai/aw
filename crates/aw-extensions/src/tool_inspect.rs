//! Explicit registration metadata only: no Tool schema, availability probe, call or grant.
use super::{
    callback::fault_frame, discovery, Error, ProcessInvocation, Result, ScopedProcessInvocation,
};
use aw_agent_core::{Agent, PrincipalId, ToolSelection};
use aw_agent_kernel::capability::SourceKind;
use aw_control::process_extension::{
    self as wire, DefinitionRef, Fault, Reply, Role, Token, ToolListReply, ToolView,
};

impl<'a> ProcessInvocation<'a> {
    /// Release exactly these registered, version-pinned Extension Tools from the caller's Agent.
    /// The host authorizes disclosure; registration does not imply callable or model-visible.
    pub fn with_registered_tools(
        self,
        caller: &PrincipalId,
        agent: &Agent,
        names: &[&str],
    ) -> Result<ScopedProcessInvocation<'a>> {
        ScopedProcessInvocation::from(self).with_registered_tools(caller, agent, names)
    }
}

impl ScopedProcessInvocation<'_> {
    pub fn with_registered_tools(
        mut self,
        caller: &PrincipalId,
        agent: &Agent,
        names: &[&str],
    ) -> Result<Self> {
        if self.registered_tools.is_some() {
            return Err(Error::Conflict(
                "callback already has a Tool inspection release",
            ));
        }
        self.bind_caller(caller)?;
        if caller != agent.actor() {
            return Err(Error::Denied("Tool inspection belongs to another caller"));
        }
        let selection = agent.tool_binding_authority().select_tools(names)?;
        let label =
            |s: &str| Token::new(s).map_err(|_| Error::Denied("Tool pin is not an ABI 3 label"));
        let mut tools = Vec::with_capacity(names.len());
        for name in names {
            let (source, version) = selection
                .pinned_tool(name)
                .filter(|(s, _)| s.kind == SourceKind::Extension)
                .ok_or(Error::Denied(
                    "Tool inspection requires a version-pinned Extension Tool",
                ))?;
            tools.push(DefinitionRef {
                owner: label(&source.id)?,
                role: Role::Tool,
                id: label(
                    selection
                        .definition_id(name)
                        .expect("selected registration"),
                )?,
                revision: label(version.implementation_revision())?,
                contract_version: version
                    .contract_version()
                    .try_into()
                    .expect("nonzero component contract"),
            });
        }
        let mut distinct = std::collections::BTreeSet::new();
        if !tools
            .iter()
            .all(|pin| distinct.insert((&pin.owner, &pin.id)))
        {
            return Err(Error::Denied("ambiguous Tool inspection pin"));
        }
        self.registered_tools = Some(RegisteredRead { selection, tools });
        Ok(self)
    }
}

pub(super) struct RegisteredRead {
    selection: ToolSelection,
    tools: Vec<DefinitionRef>,
}

impl RegisteredRead {
    pub(super) fn reply(&self, id: Token, invocation: &Token) -> Result<Vec<u8>> {
        // Never substitute same-named registrations or consult ToolPolicy for this projection.
        if let Err(e) = self.selection.revalidate() {
            return match e {
                Error::Denied(_) => fault_frame(id, Fault::PermissionDenied),
                _ => fault_frame(id, Fault::Unavailable),
            };
        }
        discovery::frame(&Reply {
            v: wire::ABI,
            id,
            ok: true,
            result: Some(ToolListReply {
                invocation: invocation.clone(),
                view: ToolView::Registered,
                tools: self.tools.clone(),
            }),
            error: None,
        })
    }
}
