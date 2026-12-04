//! Build-time v2 schemas for external consumers. Not server discovery: only the
//! bound `system.describe` response selects callable methods. A missing engine
//! cannot be invoked through this module. No provider, Store or runtime dependency.
use crate::job_contracts::payload::*;
use crate::wire::schema::{input_schema, output_schema};
use crate::{
    context::*, environments::*, events::*, experiments::*, extensions::*, inference::*, *,
};
use serde_json::Value;

/// Domain values, excluding transport IDs, outer operation keys and error frames.
/// The original owner validates target correlation, current authority and UTF-8
/// byte limits. A schema does not validate receipts or authorize replay.
pub struct MethodSchemas {
    pub control_version: u16,
    pub params: Value,
    pub result: Value,
}

macro_rules! families {
    ($($name:literal => $req:ty, $out:ty;)+) => {
        /// Data-only domain contracts, independent of dynamic host capability lists.
        pub const DECLARATIONS: &[&str] = &[$($name,)+];
        fn declared(name:&str) -> Option<MethodSchemas> {
            let (params,result) = match name { $($name => (input_schema::<$req>(), output_schema::<$out>()),)+ _=>return None };
            Some(MethodSchemas { control_version: VERSION, params,result })
        }
    };
}
families! {
    "jobs.list" => ListChildrenRequest, TurnChildren;
    "jobs.read" => ReadNodeRequest, StreamPage;
    "jobs.send" => SendJobRequest, SendReceipt;
    "jobs.ack" => AckNodeRequest, AckReceipt;
    "sandboxes.get" => GetSandboxRequest, SandboxSummary;
    "checkpoints.get" => CheckpointRequest, CheckpointSummary;
    "checkpoints.create" => CreateCheckpointRequest, CheckpointSummary;
    "checkpoints.restore" => CheckpointRequest, RestoredCheckpoint;
    "extensions.list" => DescribeRequest, ExtensionInventory;
    "extensions.get" => GetExtensionRequest, ExtensionRecord;
    "extensions.reload" => ChangeExtensionRequest, ExtensionRecord;
    "extensions.withdraw" => ChangeExtensionRequest, ExtensionRecord;
    "events.read" => ReadEventsRequest, EventReadResult;
    "events.subscribe" => SubscribeEventsRequest, SubscriptionUpdate;
    "events.publish" => PublishEventRequest, EventPublication;
    "context.inspect" => GetAgentRequest, ContextHead;
    "context.prepare" => PrepareContextRequest, PreparedContextPlan;
    "context.apply" => ApplyContextRequest, AppliedContext;
    "experiments.compare" => ExperimentSpec, ExperimentStart;
    "experiments.list" => ListExperimentsRequest, ExperimentPage;
    "experiments.get" => ExperimentRequest, ExperimentView;
    "experiments.report" => ExperimentRequest, ExperimentReport;
    "experiments.cancel" => ExperimentRequest, CancelAcknowledgement;
    "inference.capabilities" => InspectInferenceRequest, InferenceCapabilities;
    "inference.resolve" => InspectInferenceRequest, ResolvedInferenceTarget;
}

/// Inspect one declared or implemented v2 contract, without opening any host
/// connection. Existing `jobs.get` and `jobs.cancel` are exact-Turn contracts;
/// the broader admitted Jobs Tool grammar remains distinct.
pub fn lookup(name: &str) -> Option<MethodSchemas> {
    if let Some(m) = Method::ALL.into_iter().find(|m| m.as_str() == name) {
        return Some(MethodSchemas {
            control_version: VERSION,
            params: m.params_schema(),
            result: m.result_schema(),
        });
    }
    declared(name)
}
