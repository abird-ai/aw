//! Receipt-carrying private harness candidates on an attached connection.
use super::StdioClient;
use crate::{Error, Result};
use aw_control::{
    HarnessPrepareReceipt, HarnessRevision, HarnessRevisionRef, HarnessSpec, OperationKey,
    OperationRef, OperationView,
};
use tokio::io::{AsyncRead, AsyncWrite};

/// Immutable publication metadata. Native readiness is determined by the installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub operation_ref: OperationRef,
    pub receipt: HarnessPrepareReceipt,
}

impl Candidate {
    /// The exact revision accepted by Agent creation and activation.
    pub fn revision(&self) -> &HarnessRevisionRef {
        &self.receipt.revision
    }

    /// Read the original definition from the same trusted host, principal and origin.
    pub async fn get<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
        &self,
        client: &mut StdioClient<R, W>,
    ) -> Result<HarnessRevision> {
        self.operation_ref
            .validate_origin(&client.description().origin_agent_ref)
            .map_err(|_| Error::Protocol("candidate differs from bound origin"))?;
        if self.receipt.scope_agent_ref != self.operation_ref.origin_agent_ref
            || self.receipt.validate().is_err()
        {
            return Err(Error::Protocol("invalid candidate publication receipt"));
        }
        let revision = client.harnesses_get(self.revision()).await?;
        // The raw read already validates the requested revision and the definition digest.
        if revision.scope_agent_ref != self.receipt.scope_agent_ref
            || revision.digest != self.receipt.digest
        {
            return Err(Error::Protocol(
                "revision differs from candidate publication",
            ));
        }
        Ok(revision)
    }
}

/// Harness publication and its original operation custody.
pub struct Harnesses<'a, R, W> {
    client: &'a mut StdioClient<R, W>,
}

impl<R, W> StdioClient<R, W> {
    pub fn harnesses(&mut self) -> Harnesses<'_, R, W> {
        Harnesses { client: self }
    }
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> Harnesses<'_, R, W> {
    /// Publish a full or derived definition through one keyed `harnesses.prepare`.
    pub async fn prepare(
        &mut self,
        key: &OperationKey,
        spec: impl Into<HarnessSpec>,
    ) -> Result<Candidate> {
        let operation_ref = self.client.operation_ref(key);
        let receipt = self.client.harnesses_prepare(key.clone(), spec).await?;
        Ok(Candidate {
            operation_ref,
            receipt,
        })
    }

    /// Look up the keyed preparation once. Absence describes current visibility.
    pub async fn recover_prepare(&mut self, op: &OperationRef) -> Result<Option<Candidate>> {
        let Some(operation) = self.client.operation_receipt(op).await? else {
            return Ok(None);
        };
        match operation.value {
            Some(OperationView::HarnessesPrepare(receipt)) => Ok(Some(Candidate {
                operation_ref: operation.operation_ref,
                receipt,
            })),
            _ => Err(Error::Protocol("operation is not a harness preparation")),
        }
    }
}
