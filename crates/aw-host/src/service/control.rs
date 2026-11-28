//! Transport-neutral v2 dispatch over the original host service and owners.
//!
//! A trusted host binds the caller and origin once. Requests can name targets,
//! but cannot supply identity, change the origin, or create a runtime. Transport
//! IDs remain response correlation; operation keys reach original Store custody.

use super::{AgentExecutionOwner, CallContext, InputRuntime, Service};
use aw_agent_core::{Error, PrincipalId, Result};
use aw_control::{
    AgentRef, AgentView, Call, CancelReceipt, ControlError, DecimalU64, EffectState, ErrorCode,
    InputSubmission, Request, Response, ResultValue, SystemDescription,
};
use std::sync::Arc;

/// A typed control endpoint bound to an existing host and immutable Agent origin.
///
/// This object owns no listener, task, registry or execution state. Its runtime
/// is the same original owner routing capability used by native host calls.
/// Construct it from authenticated host configuration, never request fields.
/// Reconnecting transports must retain this origin or explicitly reject a
/// changed binding; changing it changes the scope of operation-key identity.
pub struct Control<R: ?Sized> {
    service: Service,
    caller: PrincipalId,
    origin_agent_ref: AgentRef,
    origin_project_ref: String,
    runtime: Arc<R>,
}

impl<R: ?Sized> Clone for Control<R> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            caller: self.caller.clone(),
            origin_agent_ref: self.origin_agent_ref.clone(),
            origin_project_ref: self.origin_project_ref.clone(),
            runtime: self.runtime.clone(),
        }
    }
}

impl<R> Control<R>
where
    R: InputRuntime + Send + Sync + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    /// Bind existing capabilities and verify the current origin is visible.
    ///
    /// Construction does not resolve a live owner or wake any work. Later calls
    /// reauthorize against current Store state; this binding is not a grant.
    pub fn new(
        service: Service,
        caller: PrincipalId,
        origin_agent_ref: String,
        origin_project_ref: String,
        runtime: Arc<R>,
    ) -> Result<Self> {
        let origin_agent_ref = AgentRef::new(origin_agent_ref)
            .map_err(|_| Error::Denied("control origin requires a canonical Agent root"))?;
        let context = CallContext::from_trusted_host(
            &caller,
            origin_agent_ref.as_str(),
            &origin_project_ref,
        )?;
        service.agents().get(&context, ".")?;
        Ok(Self {
            service,
            caller,
            origin_agent_ref,
            origin_project_ref,
            runtime,
        })
    }

    /// The trusted origin used for relative scope and operation-key identity.
    pub fn origin_agent_ref(&self) -> &str {
        self.origin_agent_ref.as_str()
    }

    /// Dispatch one already-decoded request through the original native APIs.
    ///
    /// Wire decoders must use the closed `aw_control` request schema and its
    /// frame bounds. Validation here also protects direct Rust callers because
    /// request payload fields are public. This method is synchronous; transports
    /// may schedule it on their existing blocking lane without making client
    /// disconnect or timeout an implicit cancellation of accepted work.
    ///
    /// After a mutating native call begins, an error conservatively reports an
    /// unknown effect state. A lost reply or unknown result must not be retried
    /// under a new operation key. Applied cancellation means original Runtime
    /// delivery was requested; it does not mean the Turn has already settled.
    pub fn dispatch(&self, request: Request) -> Response {
        if request.validate().is_err() {
            return Response::error(request.id, invalid_request());
        }

        let result = self.execute(&request);
        let effect_state = match &result {
            Ok(_) if request.method().is_mutating() => EffectState::Accepted,
            Ok(_) => EffectState::NotStarted,
            Err(error) => error.effect_state,
        };
        let response = match result {
            Ok(value) => Response::success(request.id.clone(), value),
            Err(error) => Response::error(request.id.clone(), error),
        };
        if response.validate_for(&request).is_err() {
            // Never expose an invalid or oversized projection as a successful
            // result, or turn a post-acceptance projection failure into a denial.
            return Response::error(
                request.id,
                control_error(
                    ErrorCode::Internal,
                    "The original owner result cannot be represented by this control contract.",
                    effect_state,
                ),
            );
        }
        response
    }

    fn context(&self) -> CallContext<'_> {
        // The strings were validated together at construction and are immutable.
        CallContext {
            caller: &self.caller,
            current_agent_ref: self.origin_agent_ref.as_str(),
            current_project_ref: &self.origin_project_ref,
        }
    }

    fn execute(&self, request: &Request) -> std::result::Result<ResultValue, ControlError> {
        let context = self.context();
        let agents = self.service.agents();
        match &request.call {
            Call::SystemDescribe(_) => {
                agents
                    .get(&context, ".")
                    .map_err(|error| host_error(error, EffectState::NotStarted))?;
                Ok(ResultValue::SystemDescribe(SystemDescription::baseline(
                    self.origin_agent_ref.clone(),
                )))
            }
            Call::AgentsGet(params) => {
                // Reading another target must not preserve a revoked origin.
                // Reuse its snapshot for the common current-Agent lookup.
                let origin = agents
                    .get(&context, ".")
                    .map_err(|error| host_error(error, EffectState::NotStarted))?;
                let snapshot = if params.agent_ref == self.origin_agent_ref {
                    origin
                } else {
                    agents
                        .get(&context, params.agent_ref.as_str())
                        .map_err(|error| host_error(error, EffectState::NotStarted))?
                };
                agent_view(snapshot)
                    .map(ResultValue::AgentsGet)
                    .map_err(|error| host_error(error, EffectState::NotStarted))
            }
            Call::JobsGet(params) => {
                let observation = self
                    .service
                    .jobs()
                    .get(&context, params.execution_ref.as_str())
                    .and_then(|view| job_lookup(&params.execution_ref, view))
                    .map_err(|error| host_error(error, EffectState::NotStarted))?;
                Ok(ResultValue::JobsGet(observation))
            }
            Call::OperationsGet(params) => {
                // A read error makes no claim about the original mutation's effects.
                let operation = self
                    .service
                    .operations()
                    .get(&context, params.operation_key.as_str())
                    .and_then(|receipt| receipt.map(operation_view).transpose())
                    .map_err(|error| host_error(error, EffectState::NotStarted))?;
                Ok(ResultValue::OperationsGet(aw_control::OperationLookup {
                    operation_key: params.operation_key.clone(),
                    operation,
                }))
            }
            Call::AgentsSend(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                // The native facade checks current origin/target authority and
                // exact replay before resolving the original live owner.
                agents
                    .send(
                        &context,
                        key.as_str(),
                        params.agent_ref.as_str(),
                        &params.text,
                        params.expected_revision.map(DecimalU64::get),
                        self.runtime.as_ref(),
                    )
                    .map(input_submission)
                    .map(ResultValue::AgentsSend)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
            Call::JobsCancel(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                self.service
                    .jobs()
                    .cancel(
                        &context,
                        key.as_str(),
                        params.execution_ref.as_str(),
                        params.expected_revision.map(DecimalU64::get),
                        self.runtime.as_ref(),
                    )
                    .map(cancel_receipt)
                    .map(ResultValue::JobsCancel)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
        }
    }
}

fn agent_view(snapshot: aw_store::AgentSnapshot) -> Result<AgentView> {
    let permissions = snapshot.caller_permissions;
    Ok(AgentView {
        agent_ref: AgentRef::new(snapshot.canonical_ref)
            .map_err(|_| Error::Storage("original Agent has an invalid canonical ref"))?,
        title: snapshot.title,
        revision: snapshot.rev.into(),
        lifecycle: match snapshot.lifecycle {
            aw_store::AgentLifecycle::Open => aw_control::AgentLifecycle::Open,
            aw_store::AgentLifecycle::Closing => aw_control::AgentLifecycle::Closing,
            aw_store::AgentLifecycle::Closed => aw_control::AgentLifecycle::Closed,
        },
        admission: match snapshot.admission {
            aw_store::AgentAdmission::Open => aw_control::AgentAdmission::Open,
            aw_store::AgentAdmission::Held => aw_control::AgentAdmission::Held,
        },
        active_turn: snapshot.active_turn.map(Into::into),
        permissions: aw_control::AgentPermissions {
            view: permissions.view,
            contribute: permissions.contribute,
            submit: permissions.submit,
            control: permissions.control,
            derive: permissions.derive,
            share: permissions.share,
            manage: permissions.manage,
        },
    })
}

fn job_lookup(
    execution_ref: &aw_control::TurnRef,
    view: Option<aw_store::AgentTurnView>,
) -> Result<aw_control::JobLookup> {
    let observation = view
        .map(|view| {
            if view.execution_ref != execution_ref.as_str() {
                return Err(Error::Storage(
                    "original Turn observation has a different ref",
                ));
            }
            Ok(aw_control::TurnObservation {
                status: match view.status {
                    aw_store::TurnStatus::Running => aw_control::TurnStatus::Running,
                    aw_store::TurnStatus::Completed => aw_control::TurnStatus::Completed,
                    aw_store::TurnStatus::Failed => aw_control::TurnStatus::Failed,
                    aw_store::TurnStatus::Cancelled => aw_control::TurnStatus::Cancelled,
                    aw_store::TurnStatus::Incomplete => aw_control::TurnStatus::Incomplete,
                    aw_store::TurnStatus::Interrupted => aw_control::TurnStatus::Interrupted,
                },
                attachment: match view.attachment {
                    aw_store::TurnAttachment::Pending => aw_control::TurnAttachment::Pending,
                    aw_store::TurnAttachment::Attached => aw_control::TurnAttachment::Attached,
                    aw_store::TurnAttachment::Conflict => aw_control::TurnAttachment::Conflict,
                    aw_store::TurnAttachment::Unattached => aw_control::TurnAttachment::Unattached,
                },
                provider_dispatch_unknown: view.provider_dispatch_unknown,
                result: view.result.map(|result| aw_control::TurnResult {
                    answer: result.answer,
                    answer_truncated: result.answer_truncated,
                    needs_reconciliation: result.needs_reconciliation,
                }),
            })
        })
        .transpose()?;
    Ok(aw_control::JobLookup {
        execution_ref: execution_ref.clone(),
        observation,
    })
}

fn operation_view(receipt: aw_store::HostOperationReceipt) -> Result<aw_control::OperationView> {
    match receipt.outcome {
        aw_store::HostOperationOutcome::Send(queue) => Ok(aw_control::OperationView::AgentsSend(
            aw_control::SendOperation {
                agent_ref: AgentRef::new(receipt.agent_ref)
                    .map_err(|_| Error::Storage("original operation has an invalid Agent ref"))?,
                receipt: input_submission(queue),
            },
        )),
        aw_store::HostOperationOutcome::Cancel(control) => {
            let execution_ref =
                aw_control::TurnRef::new(format!("{}/t:{}", receipt.agent_ref, control.turn_id))
                    .map_err(|_| Error::Storage("original operation has an invalid Turn ref"))?;
            Ok(aw_control::OperationView::JobsCancel(
                aw_control::CancelOperation {
                    execution_ref,
                    receipt: cancel_receipt(control),
                },
            ))
        }
    }
}

fn input_submission(receipt: aw_store::ActorQueueView) -> InputSubmission {
    InputSubmission {
        request_id: receipt.request_id,
        state: match receipt.state {
            aw_store::QueueState::Pending => aw_control::QueueState::Pending,
            aw_store::QueueState::Claimed => aw_control::QueueState::Claimed,
            aw_store::QueueState::Accepted => aw_control::QueueState::Accepted,
            aw_store::QueueState::Settled => aw_control::QueueState::Settled,
            aw_store::QueueState::Deleted => aw_control::QueueState::Deleted,
            aw_store::QueueState::Inspected => aw_control::QueueState::Inspected,
        },
        revision: receipt.revision.into(),
        turn_id: receipt.turn_id.map(Into::into),
    }
}

fn cancel_receipt(receipt: aw_store::AgentCancelReceipt) -> CancelReceipt {
    CancelReceipt {
        request_id: receipt.request_id,
        turn_id: receipt.turn_id.into(),
        state: match receipt.state {
            aw_store::ActorControlState::Prepared => aw_control::ControlState::Prepared,
            aw_store::ActorControlState::Applied => aw_control::ControlState::Applied,
            aw_store::ActorControlState::Rejected => aw_control::ControlState::Rejected,
            aw_store::ActorControlState::Unknown => aw_control::ControlState::Unknown,
            aw_store::ActorControlState::Inspected => aw_control::ControlState::Inspected,
        },
    }
}

fn control_error(
    code: ErrorCode,
    message: &'static str,
    effect_state: EffectState,
) -> ControlError {
    // Only bounded, static host messages cross the transport. Native error text
    // may contain private storage or provider details and is never reflected.
    ControlError {
        code,
        message: message.to_owned(),
        effect_state,
    }
}

fn invalid_request() -> ControlError {
    control_error(
        ErrorCode::InvalidArgument,
        "Invalid or unsupported control request fields.",
        EffectState::NotStarted,
    )
}

fn host_error(error: Error, effect_state: EffectState) -> ControlError {
    let (code, message) = match error {
        Error::Denied(_) => (
            ErrorCode::PermissionDenied,
            "The operation is not permitted in the current Agent scope.",
        ),
        Error::Conflict(_) => (
            ErrorCode::Conflict,
            "The target, revision or original operation custody conflicts; inspect before retrying.",
        ),
        Error::Limit(_) => (
            ErrorCode::LimitExceeded,
            "The operation exceeds a supported owner or data bound.",
        ),
        Error::Config(_) | Error::Protocol(_) => (
            ErrorCode::InvalidArgument,
            "The native Agent operation is invalid.",
        ),
        _ if effect_state == EffectState::Unknown => (
            ErrorCode::UnknownOutcome,
            "The operation outcome is unavailable; inspect original custody before retrying.",
        ),
        _ => (
            ErrorCode::Unavailable,
            "The authoritative owner state is unavailable.",
        ),
    };
    control_error(code, message, effect_state)
}
