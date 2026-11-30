//! Shared receipt projection over the original control replay owner.

use crate::{
    job_runtime::{ControlReplayReceipt, JobRuntime},
    Error, Result,
};
use aw_agent_core::ToolOutput;
use sha2::{Digest as _, Sha256};

pub(crate) fn fingerprint(operation: &str, semantic: &impl serde::Serialize) -> Result<[u8; 32]> {
    let encoded = serde_json::to_vec(semantic)
        .map_err(|_| Error::Protocol("cannot encode control replay fingerprint"))?;
    let mut hash = Sha256::new();
    hash.update(b"aw-jobs-control-request-v1\0");
    hash.update((operation.len() as u64).to_le_bytes());
    hash.update(operation.as_bytes());
    hash.update((encoded.len() as u64).to_le_bytes());
    hash.update(encoded);
    Ok(hash.finalize().into())
}

pub(crate) fn known_control_failure(error: &Error) -> Option<ToolOutput> {
    match error {
        Error::Denied(message) | Error::BeforeDispatch(message) => {
            Some(ToolOutput::error(format!("denied {message}")))
        }
        Error::Conflict(message) => Some(ToolOutput::error(format!("conflict {message}"))),
        Error::Limit(message) => Some(ToolOutput::error(format!("limit {message}"))),
        _ => None,
    }
}

pub(crate) fn finish_control_output_full(
    runtime: &JobRuntime,
    key: [u8; 32],
    canonical_ref: Option<&str>,
    recipient_ref: Option<&str>,
    recipient_authority_ref: Option<&str>,
    output: ToolOutput,
) -> ToolOutput {
    let receipt = ControlReplayReceipt {
        canonical_ref: canonical_ref.map(str::to_owned),
        recipient_ref: recipient_ref.map(str::to_owned),
        recipient_authority_ref: recipient_authority_ref.map(str::to_owned),
        output: output.clone(),
    };
    if runtime.finish_control_replay(key, receipt).is_err() {
        runtime.mark_control_replay_unknown(key);
        ToolOutput::error("unknown control receipt; inspect before retry")
    } else {
        output
    }
}

pub(crate) fn finish_control_output(
    runtime: &JobRuntime,
    key: [u8; 32],
    canonical_ref: Option<&str>,
    output: ToolOutput,
) -> ToolOutput {
    finish_control_output_full(runtime, key, canonical_ref, None, None, output)
}

pub(crate) fn finish_control_error(
    runtime: &JobRuntime,
    key: [u8; 32],
    canonical_ref: Option<&str>,
    error: Error,
) -> Result<ToolOutput> {
    if let Some(output) = known_control_failure(&error) {
        Ok(finish_control_output(runtime, key, canonical_ref, output))
    } else {
        runtime.mark_control_replay_unknown(key);
        Err(error)
    }
}
