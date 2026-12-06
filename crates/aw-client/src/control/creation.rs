//! Receipt-carrying construction through the attached Agent owner.
use super::{BoundAgent, StdioClient};
use crate::{Error, Result};
use aw_control::{
    AgentSpec, AgentView, CreateAgentReceipt, Method, OperationKey, OperationRef, OperationView,
};
use tokio::io::{AsyncRead, AsyncWrite};

/// Agent construction bound to the connection's original caller and origin.
pub struct Agents<'a, R, W> {
    client: &'a mut StdioClient<R, W>,
}

impl<R, W> StdioClient<R, W> {
    pub fn agents(&mut self) -> Agents<'_, R, W> {
        Agents { client: self }
    }
}

/// Original construction custody. Applied establishes publication. Live execution
/// availability is checked by the host on subsequent Agent operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentCreation {
    pub operation_ref: OperationRef,
    pub receipt: CreateAgentReceipt,
    /// The view returned by the create call. A receipt lookup has no Agent view.
    pub view: Option<AgentView>,
}

impl AgentCreation {
    /// Bind the published Agent on an attachment to the original origin without I/O.
    /// Prepared, rejected and unknown receipts do not identify a published Agent.
    pub fn bind<'a, R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
        &'a self,
        client: &'a mut StdioClient<R, W>,
    ) -> Result<Option<BoundAgent<'a, R, W>>> {
        self.operation_ref
            .validate_origin(&client.description().origin_agent_ref)
            .map_err(|_| Error::Protocol("operation ref differs from bound origin"))?;
        self.receipt
            .validate()
            .map_err(|_| Error::Protocol("invalid original Agent creation receipt"))?;
        let target = self.receipt.agent_ref.as_ref();
        if self
            .view
            .as_ref()
            .is_some_and(|agent| Some(&agent.agent_ref) != target)
        {
            return Err(Error::Protocol(
                "creation receipt differs from the returned Agent",
            ));
        }
        Ok(target.map(|reference| client.agent(reference)))
    }
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> Agents<'_, R, W> {
    /// Create once and read the original publication receipt. Keep the operation ref
    /// before sending when recovery must survive a lost response.
    ///
    /// ```no_run
    /// use aw_client::{contracts::{AgentView, OperationKey, OperationRef}, AgentSpec,
    ///                 HarnessSpec, StdioClient};
    /// use tokio::io::{AsyncRead, AsyncWrite};
    ///
    /// async fn create_reviewer<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    ///     client: &mut StdioClient<R, W>, harness: HarnessSpec,
    ///     prepare_key: &OperationKey, create_key: &OperationKey,
    ///     persist: impl FnOnce(&OperationRef, &OperationRef) -> aw_client::Result<()>,
    /// ) -> aw_client::Result<Option<AgentView>> {
    ///     let prepare = client.operation_ref(prepare_key);
    ///     let create = client.operation_ref(create_key);
    ///     persist(&prepare, &create)?;
    ///     let candidate = client.harnesses().prepare(&prepare.operation_key, harness).await?;
    ///     let spec = AgentSpec::new("reviewer").harness(candidate.revision().clone());
    ///     let creation = client.agents().create(&create.operation_key, spec).await?;
    ///     match creation.bind(client)? {
    ///         Some(mut agent) => Ok(Some(agent.get().await?)),
    ///         None => Ok(None),
    ///     }
    /// }
    /// ```
    pub async fn create(&mut self, key: &OperationKey, spec: AgentSpec) -> Result<AgentCreation> {
        if !self
            .client
            .description()
            .capabilities
            .supports(Method::OperationsGet)
        {
            return Err(Error::Protocol("owner lacks Agent creation receipt lookup"));
        }
        let operation_ref = self.client.operation_ref(key);
        let agent = self.client.create(key.clone(), spec).await?;
        let source = match self.recover_create(&operation_ref).await {
            Ok(Some(mut creation))
                if creation.receipt.agent_ref.as_ref() == Some(&agent.agent_ref) =>
            {
                creation.view = Some(agent);
                return Ok(creation);
            }
            Ok(Some(_)) => Error::Protocol("creation receipt differs from the returned Agent"),
            Ok(None) => Error::Protocol("original Agent creation receipt is unavailable"),
            Err(error) => error,
        };
        Err(Error::CreateObservation {
            operation_ref: Box::new(operation_ref),
            agent: Box::new(agent),
            source: Box::new(source),
        })
    }

    /// Look up one original creation on the same trusted host, caller and origin.
    /// Absence means no currently visible receipt. Recovery does not retry creation or activation.
    pub async fn recover_create(
        &mut self,
        operation_ref: &OperationRef,
    ) -> Result<Option<AgentCreation>> {
        let Some(operation) = self.client.operation_receipt(operation_ref).await? else {
            return Ok(None);
        };
        let Some(OperationView::AgentsCreate(receipt)) = operation.value else {
            return Err(Error::Protocol("operation is not an Agent creation"));
        };
        Ok(Some(AgentCreation {
            operation_ref: operation.operation_ref,
            receipt,
            view: None,
        }))
    }
}
