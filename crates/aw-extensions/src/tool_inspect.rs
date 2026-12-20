//! Tool pins and separately authorized Prompt restrictions. No schemas or Tool calls.
use super::{
    callback::fault_frame, discovery, Error, ProcessInvocation, Result, ScopedProcessInvocation,
};
use aw_agent_core::{
    Agent, NativeToolInspection, NativeToolVisibility, PrincipalId, ToolSelection,
};
use aw_agent_kernel::capability::SourceKind;
use aw_control::process_extension::{
    self as wire, DefinitionRef, Fault, PortCall, Reply, Role, Token, ToolListReply, ToolView,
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

    /// Release one projection from a live native callback's exact inspection scope.
    pub fn with_tool_view(
        self,
        inspection: NativeToolInspection<'a>,
        view: ToolView,
    ) -> Result<ScopedProcessInvocation<'a>> {
        ScopedProcessInvocation::from(self).with_tool_view(inspection, view)
    }
}

impl<'a> ScopedProcessInvocation<'a> {
    pub fn with_registered_tools(
        mut self,
        caller: &PrincipalId,
        agent: &Agent,
        names: &[&str],
    ) -> Result<Self> {
        self.bind_tools(caller)?;
        if caller != agent.actor() {
            return Err(Error::Denied("Tool inspection belongs to another caller"));
        }
        let selection = agent.tool_binding_authority().select_tools(names)?;
        let tools = pins(&selection, names.iter().copied())?;
        self.tools = Some(ToolRead::Registered { selection, tools });
        Ok(self)
    }

    pub fn with_tool_view(
        mut self,
        inspection: NativeToolInspection<'a>,
        view: ToolView,
    ) -> Result<Self> {
        self.bind_tools(inspection.actor())?;
        self.tools = Some(ToolRead::native(inspection, view, None)?);
        Ok(self)
    }

    fn bind_tools(&mut self, caller: &PrincipalId) -> Result<()> {
        if self.tools.is_some() {
            return Err(Error::Conflict(
                "callback already has a Tool inspection release",
            ));
        }
        self.bind_caller(caller)
    }
}

pub(super) fn tool_pin(
    source: &aw_agent_core::ToolSource,
    id: &str,
    version: &aw_agent_core::ComponentVersion,
) -> Result<DefinitionRef> {
    let label =
        |s: &str| Token::new(s).map_err(|_| Error::Denied("Tool pin is not an ABI 3 label"));
    Ok(DefinitionRef {
        owner: label(&source.id)?,
        role: Role::Tool,
        id: label(id)?,
        revision: label(version.implementation_revision())?,
        contract_version: version
            .contract_version()
            .try_into()
            .expect("nonzero component contract"),
    })
}

pub(super) fn pins<'a>(
    selection: &ToolSelection,
    names: impl ExactSizeIterator<Item = &'a str>,
) -> Result<Vec<DefinitionRef>> {
    let mut tools = Vec::with_capacity(names.len());
    for name in names {
        let (source, version) = selection
            .pinned_tool(name)
            .filter(|(s, _)| s.kind == SourceKind::Extension)
            .ok_or(Error::Denied(
                "Tool inspection requires a version-pinned Extension Tool",
            ))?;
        let id = selection
            .definition_id(name)
            .expect("selected registration");
        tools.push(tool_pin(source, id, version)?);
    }
    let mut distinct = std::collections::BTreeSet::new();
    if !tools
        .iter()
        .all(|pin| distinct.insert((&pin.owner, &pin.id)))
    {
        return Err(Error::Denied("ambiguous Tool inspection pin"));
    }
    Ok(tools)
}

pub(super) enum ToolRead<'a> {
    Registered {
        selection: ToolSelection,
        tools: Vec<DefinitionRef>,
    },
    Native {
        inspection: NativeToolInspection<'a>,
        view: ToolView,
        tools: std::borrow::Cow<'a, [DefinitionRef]>,
        visibility: Option<NativeToolVisibility<'a>>,
    },
}

impl<'a> ToolRead<'a> {
    pub(super) fn native(
        inspection: NativeToolInspection<'a>,
        view: ToolView,
        visibility: Option<NativeToolVisibility<'a>>,
    ) -> Result<Self> {
        let scope = inspection.selection();
        Self::from_pins(
            inspection,
            view,
            visibility,
            pins(scope, scope.names())?.into(),
        )
    }

    pub(super) fn from_pins(
        inspection: NativeToolInspection<'a>,
        view: ToolView,
        visibility: Option<NativeToolVisibility<'a>>,
        tools: std::borrow::Cow<'a, [DefinitionRef]>,
    ) -> Result<Self> {
        if visibility.is_some_and(|permit| {
            view != ToolView::Visible || !permit.matches_inspection(inspection)
        }) {
            return Err(Error::Denied(
                "Tool visibility requires matching Prompt scopes",
            ));
        }
        Ok(Self::Native {
            inspection,
            view,
            tools,
            visibility,
        })
    }

    /// Consume the offer before matching pins. Never interpret a local ID
    /// as a model name, or silently drop an unavailable requested member.
    pub(super) fn restrict(
        &mut self,
        id: Token,
        invocation: &Token,
        requested: &[DefinitionRef],
    ) -> Result<Vec<u8>> {
        let Self::Native {
            inspection,
            tools,
            visibility,
            ..
        } = self
        else {
            return fault_frame(id, Fault::PermissionDenied);
        };
        let Some(port) = visibility.take() else {
            return fault_frame(id, Fault::PermissionDenied);
        };
        let selection = inspection.selection();
        let mut keep = Vec::with_capacity(requested.len());
        for (name, pin) in selection.names().zip(tools.iter()) {
            if requested.contains(pin) {
                keep.push(name);
            }
        }
        if keep.len() != requested.len()
            || selection.revalidate().is_err()
            || port.restrict_visible(&keep).is_err()
        {
            return fault_frame(id, Fault::PermissionDenied);
        }
        reply(id, invocation, ToolView::Visible, requested.to_vec())
    }

    pub(super) fn reply(&self, id: Token, call: &PortCall) -> Result<Vec<u8>> {
        let view = match call {
            PortCall::ToolsRegistered { .. } => ToolView::Registered,
            PortCall::ToolsCallable { .. } => ToolView::Callable,
            PortCall::ToolsVisible { .. } => ToolView::Visible,
            _ => return fault_frame(id, Fault::PermissionDenied),
        };
        let selection = match self {
            Self::Registered { selection, .. } if view == ToolView::Registered => selection,
            Self::Native {
                inspection,
                view: allowed,
                ..
            } if *allowed == view => inspection.selection(),
            _ => return fault_frame(id, Fault::PermissionDenied),
        };
        let projected = (|| {
            selection.revalidate()?;
            let tools = match self {
                Self::Registered { tools, .. } => tools.clone(),
                Self::Native {
                    inspection, tools, ..
                } => selection
                    .names()
                    .zip(tools.iter())
                    .filter(|(name, _)| match view {
                        ToolView::Registered => true,
                        ToolView::Callable => inspection.is_callable(name),
                        ToolView::Visible => inspection.is_visible(name),
                    })
                    .map(|(_, pin)| pin.clone())
                    .collect(),
            };
            let frame = reply(id.clone(), call.invocation(), view, tools);
            // Probes and framing run without holding the live registry's read lock.
            selection.revalidate()?;
            Ok(frame)
        })();
        match projected {
            Ok(frame) => frame,
            Err(Error::Denied(_)) => fault_frame(id, Fault::PermissionDenied),
            Err(_) => fault_frame(id, Fault::Unavailable),
        }
    }
}

fn reply(
    id: Token,
    invocation: &Token,
    view: ToolView,
    tools: Vec<DefinitionRef>,
) -> Result<Vec<u8>> {
    discovery::frame(&Reply {
        v: wire::ABI,
        id,
        ok: true,
        result: Some(ToolListReply {
            invocation: invocation.clone(),
            view,
            tools,
        }),
        error: None,
    })
}
