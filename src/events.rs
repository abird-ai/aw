//! Store-backed host composition for model-facing DL-200 Event tools.
//!
//! The adapter owns the model tool/capability. This module only resolves the
//! already-bound current Agent and calls the authoritative Store owners.

use crate::{agent_jobs, Error, Result};
use aw_agent_core::ToolContext;
use aw_tools::event_subject::{EventPattern, EventSubject};
use aw_tools_adapter::events::EventRouter;
use serde_json::Value;

impl EventRouter for agent_jobs::Router {
    fn publish(
        &self,
        ctx: &ToolContext,
        event: &str,
        data: Option<&Value>,
        key: Option<&aw_control::OperationKey>,
    ) -> Result<Value> {
        let (canonical, _, _) = self.current_event_agent(ctx)?;
        let key = key.cloned().unwrap_or_else(|| {
            aw_control::tool_arguments::invocation_key(
                aw_control::Method::EventsPublish,
                ctx.turn_id,
                &ctx.call_id,
            )
        });
        let (outcome, fresh) = self.event_store().model_events_publish_with_status(
            &ctx.actor,
            &canonical,
            key.as_str(),
            ctx.turn_id,
            event,
            data,
        )?;
        if fresh {
            self.notify_event_subscribers();
        }
        let mut result = serde_json::to_value(outcome)
            .map_err(|_| Error::Protocol("cannot encode model Event publication result"))?;
        result["operation_key"] = serde_json::json!(key);
        Ok(result)
    }

    fn subscribe(
        &self,
        ctx: &ToolContext,
        subject: &str,
        enabled: bool,
        once: bool,
        key: Option<&aw_control::OperationKey>,
    ) -> Result<Value> {
        let (canonical, _session, _branch) = self.current_event_agent(ctx)?;
        let subject = contextualize_pattern(&canonical, subject)?;
        let request = aw_control::events::SubscribeEventsRequest {
            subject: EventPattern::parse_absolute(&subject)
                .map_err(|_| Error::Protocol("invalid normalized Event selector"))?,
            recipient_ref: aw_control::AgentRef::new(&canonical)
                .map_err(|_| Error::Protocol("invalid bound Event recipient"))?,
            enabled,
            once,
        };
        let key = key.cloned().unwrap_or_else(|| {
            aw_control::tool_arguments::invocation_key(
                aw_control::Method::EventsSubscribe,
                ctx.turn_id,
                &ctx.call_id,
            )
        });
        let update = self.event_store().host_events_subscribe_routed(
            &ctx.actor,
            canonical.as_str().into(),
            key.as_str(),
            &request,
            || {
                // The Store pins this writer before entering the original Actor
                // gate and checks it again on commit. Direct hosts have no gate.
                ctx.check_cancellation()?;
                if let Some(gate) = &ctx.live_step_gate {
                    gate.allow_tool(
                        aw_tools_adapter::events::EVENTS_SUBSCRIBE,
                        &ctx.source,
                        &ctx.effect,
                    )?;
                }
                if enabled {
                    self.select_event_wake(&ctx.actor, &canonical)
                } else {
                    Ok(None)
                }
            },
        )?;
        let result = serde_json::json!({
            "operation_key":key, "recipient_ref":request.recipient_ref, "subject":request.subject,
            "enabled":enabled, "once":once, "changed":update.changed, "generation":update.generation.map(|n| n.get()),
        });

        Ok(result)
    }
}

fn contextualize_pattern(current_agent_ref: &str, value: &str) -> Result<String> {
    let project_ref = current_agent_ref
        .rsplit_once("/a:")
        .map(|(project, _)| project)
        .ok_or(Error::Denied("current Event Agent has no Project root"))?;
    let identity_ref = project_ref
        .rsplit_once("/p:")
        .map(|(identity, _)| identity)
        .ok_or(Error::Denied("current Event Agent has no Principal root"))?;
    let domain_ref = identity_ref
        .rsplit_once("/i:")
        .map(|(domain, _)| domain)
        .ok_or(Error::Denied("current Event Agent has no Domain root"))?;

    let raw = if EventPattern::parse_absolute(value).is_ok() {
        value.to_owned()
    } else {
        let base = if value == ">" || value.starts_with("e:") || value.starts_with("t:") {
            subject_prefix(current_agent_ref)?
        } else if value.starts_with("a:") {
            subject_prefix(project_ref)?
        } else if value.starts_with("p:") {
            subject_prefix(identity_ref)?
        } else if value.starts_with("i:") {
            subject_prefix(domain_ref)?
        } else {
            return Err(Error::Denied(
                "Event subject must be absolute or relative to Agent/Project hierarchy",
            ));
        };
        format!("{base}.{value}")
    };

    let pattern = EventPattern::parse_absolute(&raw)
        .map_err(|_| Error::Denied("invalid Event subscription pattern"))?;
    if pattern.exact_agent_ref().is_none()
        && pattern.wildcard_agent_project_ref().is_none()
        && pattern.wildcard_project_agent_universe().is_none()
        && pattern.exact_metadata_change_ref().is_none()
    {
        return Err(Error::Denied(
            "model Event subscription selector has no supported single-store placement shape",
        ));
    }
    Ok(pattern.as_str().to_owned())
}

fn subject_prefix(resource_ref: &str) -> Result<String> {
    let subject = EventSubject::from_resource_ref(resource_ref, "#context")
        .map_err(|_| Error::Denied("invalid current Event resource scope"))?;
    subject
        .as_str()
        .strip_suffix(".e:#context")
        .map(str::to_owned)
        .ok_or(Error::Protocol(
            "canonical Event subject lost its final Event token",
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        AccountOwner, BillingOwner, CancellationToken, CredentialCustody, InvocationIdentity,
        ToolEffect, ToolSource, TurnJournal, TurnStart,
    };
    use aw_store::{EventReadAfter, EventReadOutcome, SessionBinding, SessionStore};
    use aw_store_api::SessionBackend as _;
    use std::path::PathBuf;

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    fn identity(actor: &aw_agent_core::PrincipalId) -> InvocationIdentity {
        InvocationIdentity {
            actor: actor.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "fixture".into(),
            model: "model".into(),
            grant_revision: 1,
        }
    }

    #[test]
    fn model_subject_context_expands_through_supported_store_scopes() {
        let current = "/d:acme/i:alice/p:core/a:one";
        assert_eq!(
            contextualize_pattern(current, "e:#ready").unwrap(),
            "d:acme.i:alice.p:core.a:one.e:#ready"
        );
        assert_eq!(
            contextualize_pattern(current, "a:two.e:#ready").unwrap(),
            "d:acme.i:alice.p:core.a:two.e:#ready"
        );
        assert_eq!(
            contextualize_pattern(current, "a:*.e:#ready").unwrap(),
            "d:acme.i:alice.p:core.a:*.e:#ready"
        );
        assert_eq!(
            contextualize_pattern(current, "p:*.a:*.>").unwrap(),
            "d:acme.i:alice.p:*.a:*.>"
        );
        assert_eq!(
            contextualize_pattern(current, "i:*.p:*.a:*.>").unwrap(),
            "d:acme.i:*.p:*.a:*.>"
        );
        assert_eq!(
            contextualize_pattern(current, "d:*.i:*.p:*.a:*.e:#ready").unwrap(),
            "d:*.i:*.p:*.a:*.e:#ready"
        );
        assert_eq!(
            contextualize_pattern(current, "i:reviewers.e:changed").unwrap(),
            "d:acme.i:reviewers.e:changed"
        );
        let sandbox = "d:acme.i:alice.p:core.s:sandbox.e:changed";
        assert_eq!(contextualize_pattern(current, sandbox).unwrap(), sandbox);
        assert!(contextualize_pattern(current, "i:*.e:changed").is_err());
        assert!(contextualize_pattern(current, "d:*.i:*.p:core.a:*.e:#ready").is_err());
    }

    #[tokio::test]
    async fn model_event_tools_route_through_bound_store_agent() {
        let store = SessionStore::in_memory().unwrap();
        let actor = aw_agent_core::PrincipalId::new("local").unwrap();
        let (session, branch) = store.create(&actor, "events", binding()).unwrap();
        let agent = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let canonical = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            agent.domain_handle, agent.identity_handle, agent.project_handle, agent.agent_handle
        );
        let identity = identity(&actor);
        let (_, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
        journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "event tool turn".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await
            .unwrap();

        let router = agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap();
        let mut ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "events-tool-fixture".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Control,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity,
            scope: Some(aw_agent_core::InvocationScope {
                session_id: session.id.clone(),
                branch_id: branch.id.clone(),
            }),
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    canonical.clone(),
                    session.id.clone(),
                    branch.id.clone(),
                )
                .unwrap(),
            ),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };

        let subscribed =
            EventRouter::subscribe(&router, &ctx, "e:#ready", true, true, None).unwrap();
        assert_eq!(subscribed["enabled"], true);
        let subject = EventSubject::from_resource_ref(&canonical, "#ready").unwrap();
        assert_eq!(subscribed["subject"], subject.as_str());
        let group = store
            .create_principal_group(&actor, Some(&agent.domain_handle), "reviewers", &[])
            .unwrap();
        let change = EventSubject::from_resource_ref(&group.reference, "changed").unwrap();
        let metadata = EventRouter::subscribe(
            &router,
            &ctx,
            change.as_str(),
            true,
            true,
            Some(&aw_control::OperationKey::new("arm-group").unwrap()),
        )
        .unwrap();
        assert_eq!(metadata["subject"], change.as_str());
        assert_eq!(metadata["recipient_ref"], canonical);
        assert!(EventRouter::subscribe(
            &router,
            &ctx,
            "d:other.i:local.p:other.a:*.e:#ready",
            true,
            false,
            None,
        )
        .is_err());

        let cursor = match store
            .events_read_page(&actor, subject.as_str(), EventReadAfter::Now, 16)
            .unwrap()
        {
            EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected Event cursor outcome: {other:?}"),
        };

        let key = aw_control::OperationKey::new("publish-ready").unwrap();
        let published = EventRouter::publish(
            &router,
            &ctx,
            "#ready",
            Some(&serde_json::json!({"n":1})),
            Some(&key),
        )
        .unwrap();
        assert_eq!(published["status"], "published");
        assert_eq!(published["operation_key"], "publish-ready");
        assert_eq!(published["result"]["turn"], 1);
        assert_eq!(published["result"]["subject"], subject.as_str());
        assert_eq!(
            EventRouter::publish(
                &router,
                &ctx,
                "#ready",
                Some(&serde_json::json!({"n":1})),
                Some(&key)
            )
            .unwrap(),
            published
        );
        assert!(matches!(
            EventRouter::publish(
                &router,
                &ctx,
                "#ready",
                Some(&serde_json::json!({"n":2})),
                Some(&key)
            ),
            Err(Error::Conflict(_))
        ));
        let publication = store
            .host_operation_get(
                &actor,
                &canonical,
                published["operation_key"].as_str().unwrap(),
            )
            .unwrap()
            .unwrap();
        assert!(
            matches!(publication, aw_store::HostOperationReceipt::EventsPublish(original) if original.subject == subject)
        );

        let page = match store
            .events_read_page(
                &actor,
                subject.as_str(),
                EventReadAfter::Checkpoint(cursor),
                16,
            )
            .unwrap()
        {
            EventReadOutcome::Page(page) => page,
            other => panic!("unexpected Event read outcome: {other:?}"),
        };
        assert_eq!(page.events.len(), 1);
        assert_eq!(published["result"]["id"], page.events[0].id);
        assert_eq!(page.events[0].subject, subject.as_str());
        assert_eq!(page.events[0].turn, Some(1));
        assert_eq!(page.events[0].data, Some(serde_json::json!({"n":1})));
        assert!(page.events[0].schema.is_none());

        ctx.call_id = "disable-event".into();
        let disabled =
            EventRouter::subscribe(&router, &ctx, "e:#ready", false, false, None).unwrap();
        assert_eq!(disabled["enabled"], false);
        assert!(disabled["changed"].as_bool().unwrap());
    }
}
