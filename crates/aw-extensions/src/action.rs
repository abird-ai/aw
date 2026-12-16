//! Explicit installation of an Action-only offer in the original native registry.
use super::{
    callback::{prepare_callbacks, Callback},
    Error, Options, ProcessInvocation, Result, ScopedProcessInvocation,
};
#[cfg(feature = "native-ui")]
use aw_agent_core::{extension_registry::authoring::ui::Interaction, PrincipalId};
use aw_agent_core::{
    extension_registry::authoring::{Action, ActionHandle},
    ComponentVersion, ExtensionRegistration, ExtensionRegistry,
};
#[cfg(feature = "native-ui")]
use aw_control::process_extension::Token;
use aw_control::process_extension::{Body, Fault, Port, Role};
use std::sync::Arc;

pub type ActionInvocation<'a> = ProcessInvocation<'a>;
pub struct ProcessAction(Callback);

/// Install the entire Action-only offer in the caller's original registry. A
/// mixed offer is inspectable but never partially installed by this operation.
pub async fn install_process_actions(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
) -> Result<Vec<ActionHandle<ProcessAction>>> {
    let (owner, callbacks) =
        prepare_callbacks(registry, expected_revision, options, None, &[]).await?;
    if callbacks.is_empty()
        || callbacks
            .iter()
            .any(|c| c.definition().role != Role::Action)
    {
        return Err(Error::Denied(
            "Action installation needs an Action-only offer",
        ));
    }
    registry.register(&owner.id, Some(expected_revision), |stage| {
        callbacks
            .into_iter()
            .map(|callback| stage_action(stage, callback))
            .collect()
    })
}

pub(super) fn stage_action(
    stage: &mut ExtensionRegistration<'_>,
    callback: Callback,
) -> Result<ActionHandle<ProcessAction>> {
    callback.require_available()?;
    let action = Arc::new(ProcessAction(callback));
    let def = action.0.definition();
    stage.action(
        def.id.as_str(),
        ComponentVersion::new(def.revision.as_str(), def.contract_version.get())?,
        def.id.as_str(),
        "",
        action.clone(),
    )
}

impl Action for ProcessAction {
    type Input = Body;
    type Output = std::result::Result<Body, Fault>;
    type Context<'a> = ActionInvocation<'a>;
    async fn run<'a>(&'a self, ctx: Self::Context<'a>, input: Body) -> Result<Self::Output> {
        self.invoke(ctx, input).await
    }
}

impl ProcessAction {
    /// Invoke with the host's scoped releases; plain `Action::run` remains supported.
    pub async fn invoke<'a>(
        &self,
        ctx: impl Into<ScopedProcessInvocation<'a>>,
        input: Body,
    ) -> Result<std::result::Result<Body, Fault>> {
        self.0.invoke(ctx.into(), input).await
    }

    /// Require the host's exact result schema before releasing input. Decode
    /// the validated return before this Process can accept another call. A
    /// codec mismatch retires the connection; inspect any effects, never retry.
    pub async fn invoke_typed<'a, T: serde::de::DeserializeOwned>(
        &self,
        ctx: impl Into<ScopedProcessInvocation<'a>>,
        input: Body,
        result_schema: &Body,
    ) -> Result<std::result::Result<T, Fault>> {
        if self.0.declaration().result_schema != *result_schema {
            return Err(Error::Denied("Action result schema differs from selection"));
        }
        self.0
            .invoke_inner(ctx.into(), input, None, |body| {
                serde_json::from_value(body.into_value())
                    .map_err(|_| Error::Protocol("Action result fails host decoding"))
            })
            .await
    }

    /// Lend one lazy stop request to this standalone Action. The trusted
    /// host must verify a Process root, retain its exact native authority,
    /// and use the original keyed Jobs owner. An Applied receipt records
    /// intent, not exit. Inspect that operation even on a missing return.
    pub async fn invoke_with_process_stop<'a>(
        &self,
        actor: &aw_agent_core::PrincipalId,
        ctx: ProcessInvocation<'a>,
        target: &'a aw_control::FiniteRef,
        request: impl std::future::Future<Output = Result<aw_control::CancelReceipt>> + Send + 'a,
    ) -> Result<std::result::Result<Body, Fault>> {
        if ctx.setting.is_some()
            || ctx.nested_calls == 0
            || self.0.declaration().requested_ports != [Port::ProcessControl]
        {
            return Err(Error::Denied(
                "Process stop requires an isolated Action port",
            ));
        }
        let (stop, input) = super::process_stop::Stop::new(target, request)?;
        let mut call = ScopedProcessInvocation::from(ctx);
        call.bind_caller(actor)?;
        call.stop = Some(stop);
        self.invoke(call, input).await
    }

    /// Offer one exact native Read from an already executing Tool. The host
    /// authorizes disclosure of the pin, arguments, receipt ID and full output.
    /// Only the original Turn journal establishes whether the child ran.
    pub async fn invoke_with_tool_read<R: aw_agent_core::AuthoredReadRequest>(
        &self,
        port: &mut aw_agent_core::NativeReadPort<'_>,
        request: R,
    ) -> Result<std::result::Result<Body, Fault>> {
        if port.context().effect != aw_agent_core::ToolEffect::Unknown {
            return Err(Error::Denied(
                "Process Action requires an Unknown-effect parent Tool",
            ));
        }
        if self.0.declaration().requested_ports != [Port::ToolsCall] {
            return Err(Error::Denied("Tool Read requires an isolated Action port"));
        }
        let cancel = port.context().cancellation.clone();
        let mut call = ScopedProcessInvocation::from(ProcessInvocation {
            deadline: port.deadline(),
            cancellation: &cancel,
            nested_calls: 1,
            setting: None,
        });
        call.bind_caller(&port.context().actor)?;
        let (read, input) = super::tool_call::ReadCall::prepare(port, request).await?;
        self.0
            .invoke_inner(call, input, Some(Box::new(read)), Ok)
            .await
    }

    /// Release one target model name as Action input and authorize one
    /// matching request against the host's run-local selection. After a
    /// lost reply inspect `current`; never infer the choice from Action text.
    pub async fn invoke_with_model_selection<'a>(
        &self,
        actor: &aw_agent_core::PrincipalId,
        ctx: ProcessInvocation<'a>,
        current: &'a mut aw_agent_core::ProviderSelection,
        target: &'a aw_agent_core::ProviderSelection,
    ) -> Result<std::result::Result<Body, Fault>> {
        if ctx.setting.is_some()
            || ctx.nested_calls == 0
            || !self
                .0
                .declaration()
                .requested_ports
                .contains(&Port::ModelsSelect)
        {
            return Err(Error::Denied(
                "model selection requires an Action port and call credit without settings",
            ));
        }
        let (selection, input) = super::model_read::Models::selection(actor, current, target)?;
        let mut call = ScopedProcessInvocation::from(ctx);
        call.bind_caller(actor)?;
        call.models = Some(selection);
        self.invoke(call, input).await
    }

    /// Allow one narrowing of this Prompt's visible Tool set. Both native
    /// permissions must cover the same registrations in the same preparation.
    /// The host authorizes disclosure of visible pins and hiding any of them.
    pub async fn invoke_with_tool_visibility<'a>(
        &self,
        ctx: ProcessInvocation<'a>,
        input: Body,
        inspection: aw_agent_core::NativeToolInspection<'a>,
        visibility: aw_agent_core::NativeToolVisibility<'a>,
    ) -> Result<std::result::Result<Body, Fault>> {
        let ports = &self.0.declaration().requested_ports;
        if ctx.setting.is_some() || ctx.nested_calls == 0 || !ports.contains(&Port::ToolsSetVisible)
        {
            return Err(Error::Denied(
                "Tool visibility requires an Action port and call credit without settings",
            ));
        }
        let mut call = ScopedProcessInvocation::from(ctx);
        call.bind_caller(inspection.actor())?;
        call.tools = Some(super::tool_inspect::ToolRead::native(
            inspection,
            aw_control::process_extension::ToolView::Visible,
            Some(visibility),
        )?);
        self.invoke(call, input).await
    }

    /// Release only the host-approved public payload, as both Action input and
    /// the single permitted Event body. Inspect the Store, not the Action's return,
    /// to establish publication. Never use for a Turn or a delivery reaction.
    #[cfg(feature = "store-events")]
    pub async fn invoke_with_event_publication(
        &self,
        ctx: ProcessInvocation<'_>,
        prepared: aw_store::PreparedEventPublication,
    ) -> Result<std::result::Result<Body, Fault>> {
        if ctx.setting.is_some()
            || ctx.nested_calls == 0
            || self.0.declaration().requested_ports != [Port::EventsPublish]
        {
            return Err(Error::Denied(
                "Event publication requires an isolated Action port",
            ));
        }
        let input = Body::new(prepared.data().clone())
            .map_err(|_| Error::Limit("host Event exceeds Action input bound"))?;
        let publication = super::event_page::Publication::new(prepared)?;
        let mut call = ScopedProcessInvocation::from(ctx);
        call.publication = Some(Box::new(publication));
        self.invoke(call, input).await
    }

    #[cfg(feature = "native-ui")]
    /// Poll one lazy host reply only for the matching nested request. The host
    /// must authorize both presentation and release of the answer to this Action.
    pub async fn invoke_with_ui<'a>(
        &self,
        actor: &PrincipalId,
        ctx: impl Into<ScopedProcessInvocation<'a>>,
        input: Body,
        interaction: Interaction<'a>,
    ) -> Result<std::result::Result<Body, Fault>> {
        let mut ctx = ctx.into();
        ctx.bind_caller(actor)?;
        if !self.0.declaration().requested_ports.contains(&Port::Ui) || ctx.base.nested_calls == 0 {
            return Err(Error::Denied(
                "Action UI requires a requested port and call credit",
            ));
        }
        interaction
            .validate()
            .map_err(|_| Error::Denied("invalid UI interaction"))?;
        if let Interaction::Select { choices, .. } = &interaction {
            if choices.iter().any(|choice| Token::new(*choice).is_err()) {
                return Err(Error::Denied("UI choice is not an ABI 3 label"));
            }
        }
        ctx.ui = Some(interaction);
        self.invoke(ctx, input).await
    }

    /// Observation only, not authority or proof of descendant exit.
    pub fn is_available(&self) -> bool {
        self.0.available()
    }
}
