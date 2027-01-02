//! A private child remains with its original Session owner. A parent
//! submits work and releases its root; it never nests a second driver.
use super::*;
use aw_agent_core::{AcceptedInput, BackgroundInput, Input, Intent, ProviderSelection, Specialist};
use aw_control::{AgentRef, OperationKey, SendTextRequest};
use aw_store::{AgentSendStart, AgentStateOrigin};
use std::sync::Arc;

/// One observed revision, writer and live recipient. Reselect explicitly
/// for another submission. Creation and observation need no live handle.
pub struct Collaborator<R: InputRuntime + ?Sized> {
    store: SessionStore,
    runtime: Arc<R>,
    owner: R::Owner,
    selected: AgentSnapshot,
    child: AgentRef,
    creation: OperationKey,
    caller: PrincipalId,
    origin: String,
    writer: u64,
}

impl Agents<'_> {
    /// Select only a private child of the authenticated writer, not any
    /// Agent the caller can list. Construction runs on the host's Store lane.
    pub fn collaborator<R: InputRuntime + ?Sized>(
        &self,
        context: &CallContext<'_>,
        creation: &OperationKey,
        runtime: Arc<R>,
    ) -> Result<Collaborator<R>>
    where
        R::Owner: AgentExecutionOwner,
    {
        let writer = context
            .state_writer_epoch
            .filter(|&epoch| epoch != 0)
            .ok_or(Error::Denied("collaborator requires the origin writer"))?;
        let child =
            self.store
                .created_child(context.caller, context.current_agent_ref, creation)?;
        let selected =
            self.store
                .host_agent_get(context.caller, context.current_agent_ref, child.as_str())?;
        if !selected.caller_permissions.submit
            || !selected.caller_permissions.manage
            || selected.admission != AgentAdmission::Open
            || selected.lifecycle != AgentLifecycle::Open
        {
            return Err(Error::Denied("collaborator unavailable"));
        }
        let owner = runtime.owner(child.as_str())?;
        let live = owner.binding();
        if live.execution_site != "local" || live.writer_epoch != writer {
            return Err(Error::Denied(
                "collaborator owner differs from original Project writer",
            ));
        }
        Ok(Collaborator {
            store: self.store.clone(),
            runtime,
            owner,
            selected,
            child,
            creation: creation.clone(),
            caller: context.caller.clone(),
            origin: context.current_agent_ref.into(),
            writer,
        })
    }

    /// Recover even after a lost response or owner replacement. No replay,
    /// worker lookup, wake or implicit disclosure to the parent model.
    pub fn child_delivery<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        creation: &OperationKey,
        send: &OperationKey,
    ) -> Result<Option<ChildDelivery>> {
        context.into().read(|ctx| {
            self.store
                .child_delivery(ctx.caller, ctx.current_agent_ref, creation, send)
        })
    }

    /// One budgeted observation on the original keys. No worker reservation
    /// or implicit retry. A scoped deadline/Stop detaches only the observer.
    pub async fn wait_child_delivery<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        creation: &OperationKey,
        send: &OperationKey,
    ) -> Result<ChildDelivery> {
        let call = context.into();
        call.watch(self.store.wait_child_delivery(
            call.origin.caller,
            call.origin.current_agent_ref,
            creation,
            send,
        ))
        .await
    }
}

impl<R> Collaborator<R>
where
    R: InputRuntime + Send + Sync + ?Sized + 'static,
    R::Owner: AgentExecutionOwner + Send + 'static,
{
    pub fn agent(&self) -> &AgentRef {
        &self.child
    }
    pub fn revision(&self) -> u64 {
        self.selected.rev
    }

    fn prepare(&self, text: &str, key: &OperationKey) -> Result<PreparedAgentSend> {
        let request = SendTextRequest {
            agent_ref: self.child.clone(),
            text: text.into(),
            expected_revision: Some(self.selected.rev.into()),
        };
        let start = self.store.child_send_prepare(
            &self.caller,
            AgentStateOrigin::new(&self.origin, Some(self.writer)),
            &self.creation,
            key,
            &request,
        )?;
        match start {
            AgentSendStart::Prepared(send) => {
                send.pin_recipient(self.owner.binding(), &self.selected)
            }
            AgentSendStart::Replay(_) => Err(Error::Conflict("inspect original child submission")),
        }
    }

    /// Submit once. On error or response loss, inspect child_delivery under
    /// the original creation and send keys before deciding what to do next.
    pub async fn submit(self, input: Input, key: OperationKey) -> Result<ActorQueueView> {
        let (intent, text) = input.into_text()?;
        if !matches!(intent, Intent::Followup { after: None }) {
            return Err(Error::Denied(
                "collaborator requires an untargeted Followup",
            ));
        }
        aw_store_api::blocking(move || {
            let prepared = self.prepare(&text, &key)?;
            Agents::send_to_owner(
                self.child.as_str(),
                self.runtime.as_ref(),
                prepared,
                self.owner,
            )
        })
        .await
    }

    /// Offer exactly one pre-keyed submission. Only acknowledge Queue
    /// acceptance to the model. Do not wait for a contended execution root.
    pub fn as_tool(
        self,
        name: &str,
        description: &str,
        parent: &ProviderSelection,
        key: OperationKey,
    ) -> Result<Specialist> {
        if parent.identity().actor != self.caller {
            return Err(Error::Denied("collaborator requires the selected caller"));
        }
        let operation = key.as_str().to_owned();
        Specialist::background(
            name,
            description,
            parent,
            &operation,
            move |input| async move { aw_store_api::blocking(move || self.accept(input, &key)).await },
        )
    }

    fn accept(self, input: BackgroundInput, key: &OperationKey) -> Result<AcceptedInput> {
        input.check()?;
        let prepared = self.prepare(input.text(), key)?;
        let accepted = input.commit(|| {
            let admission = self.owner.admit_send(prepared)?;
            if !admission.newly_accepted {
                return Err(Error::Conflict("inspect original child submission"));
            }
            Ok(())
        })?;
        let _ = self.runtime.wake(self.child.as_str());
        Ok(accepted)
    }
}
