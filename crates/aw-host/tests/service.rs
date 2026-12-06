#![cfg(feature = "service")]

use aw_agent_core::{CancellationToken, Error, PrincipalId};
use aw_host::{
    service::{AgentAdmission, AgentPermissions},
    CallContext, Service,
};
use aw_store::{SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use std::{path::PathBuf, time::Duration};
use tokio::time::Instant;

fn create_agent(store: &SessionStore, owner: &PrincipalId, title: &str) -> (String, String) {
    let (session, branch) = store
        .create(
            owner,
            title,
            SessionBinding {
                working_directory: PathBuf::from("/tmp"),
                tool_root: PathBuf::from("/tmp"),
                system_prompt: "system".into(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let binding = store.agent_binding(owner, &session.id, &branch.id).unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        binding.domain_handle, binding.identity_handle, binding.project_handle,
    );
    let agent = format!("{project}/a:{}", binding.agent_handle);
    (agent, project)
}

#[tokio::test]
async fn scoped_calls_share_admission_and_watch_only_detaches_the_reader() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("internal:fixture:service-request").unwrap();
    let (agent, project) = create_agent(&store, &owner, "observed");
    let service = Service::from_store(store);
    let origin = CallContext::from_trusted_host(&owner, &agent, &project).unwrap();
    let stop = CancellationToken::new();
    let permits = tokio::sync::Semaphore::new(3);
    let charge = || {
        permits
            .try_acquire()
            .map(|p| p.forget())
            .map_err(|_| Error::Limit("request budget exhausted"))
    };
    let request = origin.for_request(&stop, Instant::now() + Duration::from_secs(30), &charge);
    let agents = service.agents();
    let revision = agents.get(&origin, ".").unwrap().rev;
    let expired = request.narrow_deadline(Instant::now());
    assert!(matches!(
        agents.edit(expired, ".", revision, "too late"),
        Err(Error::Timeout)
    ));
    assert_eq!(agents.get(&origin, ".").unwrap().rev, revision);
    assert_eq!(permits.available_permits(), 3);
    let page = aw_control::ListSandboxesRequest {
        project: None,
        cursor: None,
        limit: 1,
    };
    let sandboxes = service.sandboxes().list(request, &page).unwrap();
    assert_eq!(sandboxes.project.as_str(), project);
    assert_eq!(sandboxes.items.len(), 1);
    assert_eq!(permits.available_permits(), 2);
    let jobs = service.jobs();
    let baseline = aw_control::GetJobRequest::from(aw_control::AgentRef::new(&agent).unwrap());
    let aw_control::JobSnapshot::Snapshot { version, .. } =
        jobs.snapshot(request, &baseline).await.unwrap()
    else {
        panic!("expected baseline")
    };

    // Child cannot widen its absolute deadline. The 30s Store wait is
    // interruptible; its internal reads don't spend another call.
    let compared = aw_control::GetJobRequest {
        after: Some(version),
        wait_ms: 30_000,
        ..baseline.clone()
    };
    let child = request.narrow_deadline(Instant::now() + Duration::from_millis(250));
    let later = child.narrow_deadline(Instant::now() + Duration::from_secs(60));
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(2), jobs.snapshot(later, &compared))
            .await
            .unwrap(),
        Err(Error::Timeout)
    ));
    assert!(matches!(
        service.agents().get(request, "."),
        Err(Error::Limit(_))
    ));
    // An independent observation can be stopped while asleep. It cannot
    // replenish the earlier request's budget or consume its cursor.
    let request = origin.for_request(&stop, Instant::now() + Duration::from_secs(30), &|| Ok(()));
    let (result, ()) = tokio::join!(biased;
        jobs.snapshot(request, &compared),
        async { stop.cancel() },
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(matches!(
        service.sandboxes().list(request, &page),
        Err(Error::Cancelled)
    ));
    assert_eq!(permits.available_permits(), 0);
    assert!(matches!(
        jobs.snapshot(request, &baseline).await,
        Err(Error::Cancelled)
    ));
    assert!(matches!(
        jobs.snapshot(
            &origin,
            &aw_control::GetJobRequest {
                wait_ms: 0,
                ..compared
            }
        )
        .await
        .unwrap(),
        aw_control::JobSnapshot::Unchanged { .. }
    ));
}

#[test]
fn public_service_shares_store_revisions_and_current_authority() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("internal:fixture:service-owner").unwrap();
    let collaborator = PrincipalId::new("internal:fixture:service-collaborator").unwrap();
    let outsider = PrincipalId::new("internal:fixture:service-outsider").unwrap();
    let (agent_ref, project_ref) = create_agent(&store, &owner, "original");
    let (foreign_agent_ref, foreign_project_ref) = create_agent(&store, &outsider, "foreign");
    assert_ne!(project_ref, foreign_project_ref);

    let service = Service::from_store(store.clone());
    let context = CallContext::from_trusted_host(&owner, &agent_ref, &project_ref).unwrap();
    let agents = service.agents();
    let original = agents.get(&context, ".").unwrap();
    assert_eq!(original, store.agent_get(&owner, &agent_ref).unwrap());
    assert_eq!(
        agents.list(&context, None, None, 64).unwrap(),
        vec![original.clone()],
    );

    let edited = agents
        .edit(&context, ".", original.rev, "edited through the SDK")
        .unwrap();
    assert_eq!(edited, store.agent_get(&owner, &agent_ref).unwrap());
    assert!(edited.rev > original.rev);
    assert!(matches!(
        agents.edit(&context, ".", original.rev, "stale edit"),
        Err(Error::Conflict(_))
    ));
    let held = agents
        .admission(&context, ".", AgentAdmission::Held, Some(edited.rev))
        .unwrap();
    assert_eq!(held.admission, AgentAdmission::Held);

    // Grant through the public facade, retain the collaborator's bound
    // context, then revoke through the same original Store-backed service.
    let group = store
        .create_principal_group(
            &owner,
            None,
            "Service collaborators",
            std::slice::from_ref(&collaborator),
        )
        .unwrap();
    let granted = agents
        .access_set(
            &context,
            ".",
            &group.reference,
            Some(AgentPermissions::ALL),
            held.rev,
        )
        .unwrap();
    let access = agents.access_list(&context, &agent_ref).unwrap();
    assert_eq!(access.rev, granted.rev);
    assert!(access.entries.iter().any(|entry| {
        entry.principal_ref == group.reference && entry.permissions == AgentPermissions::ALL
    }));
    let collaborator_context =
        CallContext::from_trusted_host(&collaborator, &agent_ref, &project_ref).unwrap();
    assert_eq!(
        agents
            .get(&collaborator_context, ".")
            .unwrap()
            .canonical_ref,
        agent_ref,
    );
    let shared_edit = agents
        .edit(
            &collaborator_context,
            ".",
            granted.rev,
            "edited by collaborator",
        )
        .unwrap();
    let revoked = agents
        .access_set(&context, ".", &group.reference, None, shared_edit.rev)
        .unwrap();
    assert_eq!(revoked, store.agent_get(&owner, &agent_ref).unwrap());
    assert!(matches!(
        agents.get(&collaborator_context, "."),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        agents.edit(&collaborator_context, ".", revoked.rev, "revoked edit"),
        Err(Error::Denied(_))
    ));
    // The revoked Agent is also the caller's origin. Origin View is
    // required even for a page that would not contain any visible targets.
    assert!(matches!(
        agents.list(&collaborator_context, None, None, 64),
        Err(Error::Denied(_))
    ));

    // Context defaults cannot be rebound to an unrelated Project. Explicit
    // targets still use their own current authorization, and page cursors
    // cannot move a list into another Project.
    assert!(matches!(
        CallContext::from_trusted_host(&owner, &agent_ref, &foreign_project_ref),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        agents.get(&context, &foreign_agent_ref),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        agents.list(&context, None, Some(&foreign_agent_ref), 64),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        agents.list(&context, None, Some("."), 64),
        Err(Error::Protocol(_))
    ));
    let agent_handle = agent_ref.rsplit_once("/a:").unwrap().1;
    assert!(matches!(
        agents.get(&context, &format!("a:{agent_handle}")),
        Err(Error::Protocol(_))
    ));
    assert!(matches!(
        agents.get(&context, &format!("{agent_ref}/t:{agent_handle}")),
        Err(Error::Protocol(_))
    ));
}
