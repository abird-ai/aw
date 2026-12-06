//! Borrowed Agent view on an ordered connection; binding the ref performs no I/O.
use super::{Result, StdioClient};
use aw_control::{
    ActivateHarnessRequest, AgentRef, AgentView, DecimalU64, HarnessActivationReceipt,
    HarnessBinding, HarnessRevisionRef, InputSubmission, OperationKey, SendTextRequest,
};
use tokio::io::{AsyncRead, AsyncWrite};

pub struct BoundAgent<'a, R, W> {
    pub(super) client: &'a mut StdioClient<R, W>,
    pub(super) reference: &'a AgentRef,
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> StdioClient<R, W> {
    pub fn agent<'a>(&'a mut self, reference: &'a AgentRef) -> BoundAgent<'a, R, W> {
        BoundAgent {
            client: self,
            reference,
        }
    }
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> BoundAgent<'_, R, W> {
    pub async fn get(&mut self) -> Result<AgentView> {
        self.client.get(self.reference).await
    }

    /// Commit one direct Input. A queued receipt may precede Turn allocation.
    pub async fn send(
        &mut self,
        text: impl Into<String>,
        key: OperationKey,
    ) -> Result<InputSubmission> {
        self.client
            .send(
                key,
                SendTextRequest {
                    agent_ref: self.reference.clone(),
                    text: text.into(),
                    expected_revision: None,
                },
            )
            .await
    }

    pub async fn harness(&mut self) -> Result<Option<HarnessBinding>> {
        let request = aw_control::GetJobRequest {
            target: self.reference.clone().into(),
            after: None,
            wait_ms: 0,
        };
        match self.client.jobs_get(request).await? {
            aw_control::JobSnapshot::Snapshot {
                value:
                    aw_control::JobSnapshotValue::Agent {
                        selected_harness, ..
                    },
                ..
            } => match selected_harness {
                aw_control::HarnessSelection::Unbound => Ok(None),
                aw_control::HarnessSelection::Bound(binding) => Ok(Some(binding)),
                aw_control::HarnessSelection::Unavailable => Err(crate::Error::Control(
                    aw_control::ControlError::new(
                        aw_control::ErrorCode::NotFoundOrInaccessible,
                        "Harness selection is unavailable",
                        aw_control::EffectState::NotStarted,
                    )
                    .expect("static public diagnostic"),
                )),
            },
            _ => Err(crate::Error::Protocol("expected an Agent snapshot")),
        }
    }

    /// Publish one binding change at the original driver's eligible boundary.
    pub async fn use_harness(
        &mut self,
        revision: HarnessRevisionRef,
        expected_binding: DecimalU64,
        key: OperationKey,
    ) -> Result<HarnessActivationReceipt> {
        self.client
            .harnesses_activate(
                key,
                ActivateHarnessRequest::next_turn(
                    self.reference.clone(),
                    revision,
                    expected_binding,
                ),
            )
            .await
    }
}
