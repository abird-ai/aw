#![cfg(feature = "service")]

use aw_agent_core::{CancellationToken, Error, ExtensionRegistry, PrincipalId, View, ViewFailure};
use aw_host::{
    service::{metadata::PrincipalRef, AgentAdmission, AgentPermissions, GroupChange, TextViews},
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
    let permits = tokio::sync::Semaphore::new(10);
    let charge = || {
        permits
            .try_acquire()
            .map(|p| p.forget())
            .map_err(|_| Error::Limit("request budget exhausted"))
    };
    let request = origin.for_request(&stop, Instant::now() + Duration::from_secs(30), &charge);
    let agents = service.agents();
    struct TitlePrefix(&'static str);
    #[derive(Debug, PartialEq)]
    struct TitleMetrics {
        suffix_bytes: usize,
    }
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    struct MeasureTitle(Arc<AtomicUsize>);
    impl aw_agent_core::AsyncView for MeasureTitle {
        type Resource = aw_host::service::AgentSnapshot;
        type Query = TitlePrefix;
        type Output = TitleMetrics;
        async fn read_async(
            &self,
            agent: &Self::Resource,
            query: TitlePrefix,
        ) -> Result<TitleMetrics, ViewFailure> {
            tokio::task::yield_now().await;
            self.0.fetch_add(1, Ordering::Relaxed);
            let suffix = agent
                .title
                .strip_prefix(query.0)
                .ok_or(ViewFailure::Denied)?;
            Ok(TitleMetrics {
                suffix_bytes: suffix.len(),
            })
        }
    }
    struct Title;
    impl View for Title {
        type Resource = aw_host::service::AgentSnapshot;
        type Query = ();
        type Output = String;
        fn read(&self, agent: &Self::Resource, (): ()) -> Result<String, ViewFailure> {
            Ok(agent.title.clone())
        }
    }
    let registry = ExtensionRegistry::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let (title, measure) = registry
        .register("cards", None, |r| {
            Ok((
                r.view("title", 1, Title)?,
                r.view("measure", 1, MeasureTitle(calls.clone()))?,
            ))
        })
        .unwrap();
    let expected = agents.get(&origin, ".").unwrap();
    for (approved, result) in [
        (&[][..], Err(ViewFailure::Unknown)),
        (
            std::slice::from_ref(&measure),
            Ok(TitleMetrics { suffix_bytes: 3 }),
        ),
    ] {
        let reply = agents
            .get_with_view(
                request,
                ".",
                &registry,
                approved,
                "cards.measure",
                TitlePrefix("obser"),
            )
            .await
            .unwrap();
        assert_eq!(reply.core, expected);
        assert_eq!(reply.view, result);
    }
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(permits.available_permits(), 8);
    let mut labels = TextViews::new(&registry, &["cards.title", "cards.unknown"]).unwrap();
    labels.approve(&title).unwrap();
    let view = agents.get_with_views(request, ".", labels).unwrap();
    assert_eq!(view.core, agents.get(&origin, ".").unwrap());
    assert_eq!(view.extensions["cards.title"].as_deref(), Ok("observed"));
    assert_eq!(view.extensions["cards.unknown"], Err(ViewFailure::Unknown));
    assert_eq!(permits.available_permits(), 7);
    let revision = view.core.rev;
    let expired = request.narrow_deadline(Instant::now());
    assert!(matches!(
        agents.edit(expired, ".", revision, "too late"),
        Err(Error::Timeout)
    ));
    assert_eq!(agents.get(&origin, ".").unwrap().rev, revision);
    let domain = project
        .split_once("/i:")
        .unwrap()
        .0
        .strip_prefix("/d:")
        .unwrap();
    let create = GroupChange::Create {
        domain,
        name: "Scoped",
        members: &[],
    };
    assert!(matches!(
        service.change_group_keyed(expired, "scoped", create),
        Err(Error::Timeout)
    ));
    let created = service
        .change_group_keyed(request, "scoped", create)
        .unwrap()
        .unwrap();
    assert_eq!(created.rev, 1);
    assert_eq!(permits.available_permits(), 6);
    let access = agents.access_list_with_audience(request, ".").unwrap();
    assert_eq!(access.access.rev, revision);
    assert_eq!(access.audience.active_viewers, Some(1));
    let detail = agents.get_with_summaries(request, ".").unwrap();
    assert_eq!(detail.agent.rev, revision);
    assert_eq!(detail.inputs.staged, 0);
    assert_eq!(detail.work.unwrap().queued.get(), 0);
    let metadata = service.metadata(request);
    assert_eq!(permits.available_permits(), 4);
    assert_eq!(
        metadata.project_get(&project).unwrap().canonical_ref,
        project
    );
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
    let job_views = || TextViews::new(&registry, &["cards.title"]).unwrap();
    let reply = jobs
        .snapshot_with_views(request, &baseline, job_views())
        .await
        .unwrap();
    assert_eq!(reply.extensions["cards.title"], Err(ViewFailure::Unknown));
    assert_eq!(permits.available_permits(), 1);
    let aw_control::JobSnapshot::Snapshot { version, .. } = reply.core else {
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
        tokio::time::timeout(
            Duration::from_secs(2),
            jobs.snapshot_with_views(later, &compared, job_views())
        )
        .await
        .unwrap(),
        Err(Error::Timeout)
    ));
    assert!(matches!(
        service.agents().get(request, "."),
        Err(Error::Limit(_))
    ));
    assert!(matches!(
        metadata.domain_list(None, 1),
        Err(Error::Limit(_))
    ));
    // An independent observation can be stopped while asleep. It cannot
    // replenish the earlier request's budget or consume its cursor.
    let request = origin.for_request(&stop, Instant::now() + Duration::from_secs(30), &|| Ok(()));
    let (result, ()) = tokio::join!(biased;
        jobs.status_snapshot_with_views(request, &compared, job_views()),
        async { stop.cancel() },
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(matches!(
        agents.access_list_with_audience(request, "."),
        Err(Error::Cancelled)
    ));
    assert!(matches!(
        agents.get_with_summaries(request, "."),
        Err(Error::Cancelled)
    ));
    assert!(matches!(
        service.sandboxes().list(request, &page),
        Err(Error::Cancelled)
    ));
    assert!(matches!(
        metadata.project_get(&project),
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

#[cfg(all(unix, feature = "process-views"))]
#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn process_views_require_the_bound_read_and_a_separate_snapshot_release(
) -> aw_agent_core::Result<()> {
    use aw_control::process_extension::{DefinitionRef, Role, Token};
    use aw_extensions::{install_process_members, Options, SelectedProcessMembers};

    let mut registry = ExtensionRegistry::new();
    let options = Options {
        abi: Some(3),
        processes: vec![format!("scribe={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["scribe=demo.2".into()],
        child_args: vec![
            concat!(
                "scribe=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/process-extension-ts/agent.mts"
            )
            .into(),
            "scribe=--with-view".into(),
        ],
        ..Default::default()
    };
    let pin = |role, id: &str| DefinitionRef {
        owner: Token::new("scribe").unwrap(),
        role,
        id: Token::new(id).unwrap(),
        revision: Token::new("r1").unwrap(),
        contract_version: 1.try_into().unwrap(),
    };
    let installed = install_process_members(
        &registry,
        0,
        &options,
        SelectedProcessMembers {
            agent_views: &[pin(Role::View, "count")],
            tools: Some((7.try_into().unwrap(), &[pin(Role::Tool, "count")])),
            hooks: &[
                pin(Role::PromptHook, "prompt"),
                pin(Role::ToolCallHook, "proposal"),
                pin(Role::ToolResultHook, "result"),
            ],
            actions: &[pin(Role::Action, "count")],
            ..Default::default()
        },
    )
    .await?;
    let approved = installed.agent_views.as_slice();
    let names = &["scribe.other", "scribe.count"];
    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:view-owner")?;
    let reader = PrincipalId::new("internal:fixture:view-reader")?;
    let (origin, project) = create_agent(&store, &owner, "private origin");
    let (target, _) = create_agent(&store, &owner, "Review");
    let group =
        store.create_principal_group(&owner, None, "Readers", std::slice::from_ref(&reader))?;
    let service = Service::from_store(store);
    let agents = service.agents();
    let manager = CallContext::from_trusted_host(&owner, &origin, &project)?;
    let context = CallContext::from_trusted_host(&reader, &origin, &project)?;
    let access = |agent: &str, grant| {
        agents.access_set(
            &manager,
            agent,
            &group.reference,
            grant,
            agents.get(&manager, agent)?.rev,
        )
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    let stop = CancellationToken::new();
    let permit = tokio::sync::Semaphore::new(1);
    let charge = || {
        permit
            .try_acquire()
            .map(|p| p.forget())
            .map_err(|_| Error::Limit("second admission"))
    };
    let request = context.for_request(&stop, deadline, &charge);
    let denied = |_: &aw_control::AgentView| -> &'static [_] {
        panic!("no approval for an undisclosed Agent")
    };
    access(&origin, Some(AgentPermissions::VIEW_ONLY))?;
    assert!(matches!(
        agents
            .get_with_process_views(&context, &target, &registry, names, deadline, denied)
            .await,
        Err(Error::Denied(_))
    ));
    access(&target, Some(AgentPermissions::VIEW_ONLY))?;
    let held = agents.admission(&manager, &target, AgentAdmission::Held, None)?;
    assert!(matches!(
        agents
            .get_with_process_views(
                request,
                &target,
                &registry,
                &["scribe.count"; 2],
                deadline,
                denied
            )
            .await,
        Err(Error::Protocol("duplicate included View"))
    ));
    let withheld = agents
        .get_with_process_views(&context, &target, &registry, names, deadline, |_| &[])
        .await?;
    assert_eq!(
        withheld.extensions["scribe.count"],
        Err(ViewFailure::Unknown)
    );
    let reply = agents
        .get_with_process_views(request, &target, &registry, names, deadline, |core| {
            assert_eq!(core.agent_ref.as_str(), target);
            assert_eq!(core.revision.get(), held.rev);
            assert!(!core.permissions.manage);
            // Approval can reenter both owners. A concurrent rename must not
            // change the authorized snapshot passed to the peer.
            registry
                .event_types()
                .register::<u8>("other", "changed", 1)
                .unwrap();
            agents.edit(&manager, &target, held.rev, "Later").unwrap();
            approved
        })
        .await?;
    assert_eq!(permit.available_permits(), 0);
    assert_eq!(reply.core, withheld.core);
    assert_eq!(reply.extensions["scribe.other"], Err(ViewFailure::Unknown));
    assert_eq!(
        reply.extensions["scribe.count"].as_deref(),
        Ok("Review (open/held)")
    );
    for (revoked, selected) in [(&origin, &[][..]), (&target, approved)] {
        assert!(matches!(
            agents
                .get_with_process_views(&context, &target, &registry, names, deadline, |_| {
                    access(revoked, None).unwrap();
                    selected
                })
                .await,
            Err(Error::Denied(_))
        ));
        access(revoked, Some(AgentPermissions::VIEW_ONLY))?;
    }

    let timed = agents
        .get_with_process_views(&context, &target, &registry, names, Instant::now(), |_| {
            approved
        })
        .await?;
    assert_eq!(timed.core.title, "Later");
    assert_eq!(
        timed.extensions["scribe.count"],
        Err(ViewFailure::Unavailable)
    );
    let request = context.for_request(&stop, deadline, &|| Ok(()));
    assert!(matches!(
        agents
            .get_with_process_views(
                request.narrow_deadline(Instant::now()),
                &target,
                &registry,
                names,
                deadline,
                denied
            )
            .await,
        Err(Error::Timeout)
    ));
    assert!(matches!(
        agents
            .get_with_process_views(request, &target, &registry, names, deadline, |_| {
                stop.cancel();
                approved
            })
            .await,
        Err(Error::Cancelled)
    ));
    registry.remove_view(&approved[0], None)?;
    let stale = agents
        .get_with_process_views(&context, &target, &registry, names, deadline, |_| approved)
        .await?;
    assert_eq!(stale.core, timed.core);
    assert_eq!(
        stale.extensions["scribe.count"],
        Err(ViewFailure::Unavailable)
    );
    access(&origin, None)?;
    assert!(matches!(
        agents
            .get_with_process_views(&context, &target, &registry, names, deadline, denied)
            .await,
        Err(Error::Denied(_))
    ));
    Ok(())
}

#[test]
fn metadata_views_require_exact_handles_and_isolate_failures() -> aw_agent_core::Result<()> {
    use aw_agent_core::view::MAX_VIEW_RESULT_BYTES;
    use aw_host::service::metadata::ProjectSummary;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    struct Label(SessionStore, PrincipalId, Arc<AtomicUsize>);
    impl View for Label {
        type Resource = ProjectSummary;
        type Query = ();
        type Output = String;
        fn read(&self, item: &ProjectSummary, (): ()) -> Result<String, ViewFailure> {
            self.2.fetch_add(1, Ordering::Relaxed);
            // Reenter the same Store: the authorized core read must have released it.
            let current = self
                .0
                .project_get(&self.1, &item.canonical_ref)
                .map_err(|_| ViewFailure::Unavailable)?;
            Ok(current.name)
        }
    }
    enum Fault {
        Panic,
        Large,
        Cancel(CancellationToken),
        Archive(SessionStore, PrincipalId, String),
    }
    impl View for Fault {
        type Resource = ProjectSummary;
        type Query = ();
        type Output = String;
        fn read(&self, _: &ProjectSummary, (): ()) -> Result<String, ViewFailure> {
            match self {
                Self::Panic => panic!("private View failure"),
                Self::Large => Ok("x".repeat(MAX_VIEW_RESULT_BYTES + 1)),
                Self::Cancel(stop) => {
                    stop.cancel();
                    Err(ViewFailure::Denied)
                }
                Self::Archive(store, owner, workspace) => {
                    store.archive_workspace(owner, None, workspace).unwrap();
                    Ok("archived during View".into())
                }
            }
        }
    }

    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:view-owner")?;
    let (agent, project) = create_agent(&store, &owner, "Origin");
    let (_, foreign) = create_agent(
        &store,
        &PrincipalId::new("internal:fixture:view-other")?,
        "Other",
    );
    let archive_target = store.create_workspace(&owner, None, "Archive target")?.id;
    let project_prefix = project.rsplit_once("/p:").unwrap().0;
    let other_project = format!("{project_prefix}/p:{archive_target}");
    let service = Service::from_store(store.clone());
    let origin = CallContext::from_trusted_host(&owner, &agent, &project)?;
    let stop = CancellationToken::new();
    let charges = AtomicUsize::new(0);
    let charge = || {
        charges.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let reads = service.metadata(origin.for_request(
        &stop,
        Instant::now() + Duration::from_secs(30),
        &charge,
    ));
    let calls = Arc::new(AtomicUsize::new(0));
    let label = || Label(store.clone(), owner.clone(), calls.clone());
    let mut registry = ExtensionRegistry::new();
    let old = registry.register("meta", None, |r| r.view("old", 1, label()))?;
    registry.remove_view(&old, None)?;
    let (good, broken, large, cancel, archive) = registry.register("meta", None, |r| {
        r.view("old", 1, label())?;
        r.view("hidden", 1, label())?;
        Ok((
            r.view("label", 1, label())?,
            r.view("broken", 1, Fault::Panic)?,
            r.view("large", 1, Fault::Large)?,
            r.view("cancel", 1, Fault::Cancel(stop.clone()))?,
            r.view(
                "archive",
                1,
                Fault::Archive(store.clone(), owner.clone(), archive_target),
            )?,
        ))
    })?;
    let mut views = TextViews::new(
        &registry,
        &[
            "meta.broken",
            "meta.hidden",
            "meta.large",
            "meta.old",
            "meta.label",
        ],
    )?;
    views.approve(&broken)?;
    views.approve(&large)?;
    views.approve(&old)?;
    views.approve(&good)?;
    let result = reads.project_with_views(&project, views)?;
    assert_eq!(result.core, store.project_get(&owner, &project)?);
    assert_eq!(
        result.extensions["meta.label"].as_deref(),
        Ok(result.core.name.as_str())
    );
    assert_eq!(result.extensions["meta.hidden"], Err(ViewFailure::Unknown));
    assert_eq!(result.extensions["meta.old"], Err(ViewFailure::Unavailable));
    assert_eq!(
        result.extensions["meta.broken"],
        Err(ViewFailure::ExecutionFailed)
    );
    assert_eq!(
        result.extensions["meta.large"],
        Err(ViewFailure::ExecutionFailed)
    );
    assert_eq!(charges.load(Ordering::Relaxed), 1);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    let mut denied = TextViews::new(&registry, &["meta.label"])?;
    denied.approve(&good)?;
    assert!(matches!(
        reads.project_with_views(&foreign, denied),
        Err(Error::Denied(_))
    ));
    let mut archived = TextViews::new(&registry, &["meta.archive", "meta.label"])?;
    archived.approve(&archive)?;
    archived.approve(&good)?;
    assert!(matches!(
        reads.project_with_views(&other_project, archived),
        Err(Error::Denied("Project is unavailable or not permitted"))
    ));
    assert_eq!(charges.load(Ordering::Relaxed), 3);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        service.metadata(&origin).project_get(&project)?,
        result.core
    );

    let mut interrupted = TextViews::new(&registry, &["meta.cancel", "meta.label"])?;
    interrupted.approve(&cancel)?;
    interrupted.approve(&good)?;
    assert!(matches!(
        reads.project_with_views(&project, interrupted),
        Err(Error::Cancelled)
    ));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    Ok(())
}

#[tokio::test]
async fn environment_views_require_the_origin_and_their_own_resource_authority(
) -> aw_agent_core::Result<()> {
    use aw_host::service::{CheckpointMetadata, SandboxMetadata};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    struct Boundary(Arc<AtomicUsize>, Option<Box<dyn Fn() + Send + Sync>>);
    impl View for Boundary {
        type Resource = CheckpointMetadata;
        type Query = ();
        type Output = String;
        fn read(&self, item: &CheckpointMetadata, (): ()) -> Result<String, ViewFailure> {
            self.0.fetch_add(1, Ordering::Relaxed);
            if let Some(action) = &self.1 {
                action();
            }
            Ok(item.history_head.clone())
        }
    }
    enum BoundaryQuery {
        HeadBytes,
        RetireDuringRead,
    }
    #[derive(Debug, PartialEq)]
    struct HeadBytes(usize);
    struct MeasureBoundary(SessionStore, PrincipalId);
    impl aw_agent_core::AsyncView for MeasureBoundary {
        type Resource = CheckpointMetadata;
        type Query = BoundaryQuery;
        type Output = HeadBytes;
        async fn read_async(
            &self,
            item: &CheckpointMetadata,
            query: BoundaryQuery,
        ) -> Result<HeadBytes, ViewFailure> {
            tokio::task::yield_now().await;
            if matches!(query, BoundaryQuery::RetireDuringRead) {
                self.0.checkpoint_delete(&self.1, &item.id).unwrap();
            }
            Ok(HeadBytes(item.history_head.len()))
        }
    }
    struct Bindings(Arc<AtomicUsize>);
    impl View for Bindings {
        type Resource = SandboxMetadata;
        type Query = ();
        type Output = String;
        fn read(&self, item: &SandboxMetadata, (): ()) -> Result<String, ViewFailure> {
            self.0.fetch_add(1, Ordering::Relaxed);
            let sources = item.sources.as_ref().ok_or(ViewFailure::Unavailable)?;
            Ok(format!("{} bindings", sources.len()))
        }
    }

    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:environment-owner")?;
    let viewer = PrincipalId::new("internal:fixture:environment-viewer")?;
    let (origin, project) = create_agent(&store, &owner, "origin");
    let (target, same) = create_agent(&store, &owner, "target");
    assert_eq!(project, same);
    let group =
        store.create_principal_group(&owner, None, "Readers", std::slice::from_ref(&viewer))?;
    let service = Service::from_store(store.clone());
    let ctx = CallContext::from_trusted_host(&owner, &origin, &project)?;
    let reader = CallContext::from_trusted_host(&viewer, &origin, &project)?;
    let via_target = CallContext::from_trusted_host(&viewer, &target, &project)?;
    let agents = service.agents();
    let grant = |agent: &str| {
        agents.access_set(
            &ctx,
            agent,
            &group.reference,
            Some(AgentPermissions::VIEW_ONLY),
            agents.get(&ctx, agent)?.rev,
        )
    };
    let granted = grant(&origin)?;
    grant(&target)?;

    let calls = Arc::new(AtomicUsize::new(0));
    let registry = ExtensionRegistry::new();
    let (boundary, bindings, measure) = registry.register("env", None, |r| {
        Ok((
            r.view("boundary", 1, Boundary(calls.clone(), None))?,
            r.view("bindings", 1, Bindings(calls.clone()))?,
            r.view("measure", 1, MeasureBoundary(store.clone(), owner.clone()))?,
        ))
    })?;
    let history_views = || {
        let mut views = TextViews::new(&registry, &["env.boundary", "aw.source_metadata"]).unwrap();
        views.approve(&boundary).unwrap();
        views
    };
    let sandbox_views = || {
        let mut views = TextViews::new(&registry, &["env.bindings"]).unwrap();
        views.approve(&bindings).unwrap();
        views
    };

    let sandboxes = service.sandboxes();
    let request = aw_control::ListSandboxesRequest {
        project: None,
        cursor: None,
        limit: 1,
    };
    let page = sandboxes.list(&ctx, &request)?;
    let sandbox = &page.items[0].sandbox_ref;
    let view = sandboxes.get_with_views(&ctx, sandbox, sandbox_views())?;
    assert_eq!(view.core.canonical_ref, sandbox.as_str());
    assert_eq!(view.extensions["env.bindings"].as_deref(), Ok("0 bindings"));
    let typed = sandboxes
        .get_with_view(
            &ctx,
            sandbox,
            &registry,
            std::slice::from_ref(&bindings),
            "env.bindings",
            (),
        )
        .await?;
    assert_eq!(typed.core, view.core);
    assert_eq!(typed.view.as_deref(), Ok("0 bindings"));
    // Sharing both Agents does not share Project metadata.
    assert!(matches!(
        sandboxes.list(&reader, &request),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        sandboxes.get_with_views(&reader, sandbox, sandbox_views()),
        Err(Error::Denied(_))
    ));

    let own = store.checkpoint_create_history_only(&owner, &origin, None, "origin")?;
    for key in ["first", "second"] {
        store.checkpoint_create_history_only(&owner, &target, Some(key), key)?;
    }
    let checkpoints = service.checkpoints();
    assert_eq!(checkpoints.list(&reader, ".", None, 1)?, [own.metadata()]);
    assert!(checkpoints
        .list(&reader, &target, Some(&own.id), 1)
        .is_err());
    assert!(checkpoints.list(&reader, &target, None, 65).is_err());
    let first = checkpoints.list(&reader, &target, None, 1)?.pop().unwrap();
    store.checkpoint_delete(&owner, &first.id)?;
    assert!(matches!(
        store.require_checkpoint_metadata_view(reader.metadata_caller(), &first),
        Err(Error::Conflict(
            "checkpoint lifecycle changed before disclosure"
        ))
    ));
    assert_eq!(
        checkpoints.get(&reader, &first.id)?.lifecycle,
        aw_store::CheckpointLifecycle::Retired
    );
    let next = checkpoints
        .list(&reader, &target, Some(&first.id), 1)?
        .pop()
        .unwrap();
    assert_ne!(first.id, next.id);
    let budget = tokio::sync::Semaphore::new(2);
    let charge = || {
        budget
            .try_acquire()
            .map(|permit| permit.forget())
            .map_err(|_| Error::Limit("spent"))
    };
    let stop = CancellationToken::new();
    let scoped = reader.for_request(&stop, Instant::now() + Duration::from_secs(30), &charge);
    let result = checkpoints.get_with_views(scoped, &next.id, history_views())?;
    assert_eq!(result.core, next);
    assert_eq!(
        result.extensions["env.boundary"].as_deref(),
        Ok(next.history_head.as_str())
    );
    assert_eq!(
        result.extensions["aw.source_metadata"],
        Err(ViewFailure::Unknown)
    );
    assert_eq!(budget.available_permits(), 1);
    let typed = checkpoints
        .get_with_view(
            scoped,
            &next.id,
            &registry,
            std::slice::from_ref(&measure),
            "env.measure",
            BoundaryQuery::HeadBytes,
        )
        .await?;
    assert_eq!(typed.core, next);
    assert_eq!(typed.view, Ok(HeadBytes(next.history_head.len())));
    assert_eq!(budget.available_permits(), 0);
    stop.cancel();
    assert!(matches!(
        checkpoints.get(scoped, &next.id),
        Err(Error::Cancelled)
    ));

    // An independently readable Project cannot be addressed from the shared origin.
    let (other, _) = create_agent(&store, &viewer, "other");
    let outside = store.checkpoint_create_history_only(&viewer, &other, None, "other")?;
    assert!(checkpoints.list(&reader, &other, None, 1).is_err());
    assert!(checkpoints
        .get_with_views(&reader, &outside.id, history_views())
        .is_err());
    let other_sandbox =
        aw_control::SandboxRef::new(store.agent_get(&viewer, &other)?.sandbox_ref.unwrap())
            .unwrap();
    assert!(store.sandbox_get(&viewer, other_sandbox.as_str()).is_ok());
    assert!(sandboxes
        .get_with_views(&reader, &other_sandbox, sandbox_views())
        .is_err());

    let revoke = {
        let (store, owner, origin, group) = (
            store.clone(),
            owner.clone(),
            origin.clone(),
            group.reference.clone(),
        );
        let action = Box::new(move || {
            store
                .agent_access_set_ref(&owner, &origin, &group, None, granted.rev)
                .unwrap();
        });
        registry.register("auth", None, |r| {
            r.view("revoke", 1, Boundary(calls.clone(), Some(action)))
        })?
    };
    let mut revoke_views = TextViews::new(&registry, &["auth.revoke", "env.boundary"])?;
    revoke_views.approve(&revoke)?;
    revoke_views.approve(&boundary)?;
    assert!(matches!(
        checkpoints.get_with_views(&reader, &next.id, revoke_views),
        Err(Error::Denied(_))
    ));
    assert_eq!(checkpoints.get(&via_target, &next.id)?, next);
    for (context, source, id) in [
        (&reader, &target, &next.id),
        (&via_target, &origin, &own.id),
    ] {
        assert!(matches!(
            checkpoints.list(context, source, None, 1),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            checkpoints.get_with_views(context, id, history_views()),
            Err(Error::Denied(_))
        ));
    }
    assert_eq!(calls.load(Ordering::Relaxed), 4);
    assert!(matches!(
        checkpoints
            .get_with_view(
                &via_target,
                &next.id,
                &registry,
                std::slice::from_ref(&measure),
                "env.measure",
                BoundaryQuery::RetireDuringRead
            )
            .await,
        Err(Error::Conflict(
            "checkpoint lifecycle changed before disclosure"
        ))
    ));
    assert_eq!(
        checkpoints.get(&via_target, &next.id)?.lifecycle,
        aw_store::CheckpointLifecycle::Retired
    );
    Ok(())
}

#[test]
fn logical_mutations_recheck_origin_without_borrowing_target_authority() -> aw_agent_core::Result<()>
{
    use aw_host::service::{CheckpointDeleteOutcome, SourceCoverage};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:logical-owner")?;
    let member = PrincipalId::new("internal:fixture:logical-member")?;
    let (origin, project) = create_agent(&store, &owner, "origin");
    let (source, _) = create_agent(&store, &owner, "source");
    let (_, startup) = store.select_local_agent(&owner, &origin, None)?;
    let group =
        store.create_principal_group(&owner, None, "Readers", std::slice::from_ref(&member))?;
    let service = Service::from_store(store.clone());
    let agents = service.agents();
    let checkpoints = service.checkpoints();
    let admin = CallContext::from_trusted_host(&owner, &origin, &project)?;
    let set = |agent: &str, permissions| {
        agents.access_set(
            &admin,
            agent,
            &group.reference,
            permissions,
            agents.get(&admin, agent)?.rev,
        )
    };
    set(&origin, Some(AgentPermissions::VIEW_ONLY))?;
    let unbound = CallContext::from_trusted_host(&member, &origin, &project)?;
    let context = unbound.with_agent_state_writer_epoch(startup.writer_epoch());
    // Other Project is independently manageable, not addressable here.
    let (other, _) = create_agent(&store, &member, "outside");
    let outside = store.checkpoint_create_history_only(&member, &other, None, "other")?;
    assert!(matches!(
        checkpoints.create_history_keyed(&context, "outside", &other, SourceCoverage::None, None),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        checkpoints.delete_keyed(&context, "outside", &outside.id),
        Err(Error::Denied(_))
    ));

    let create = |ctx: &CallContext<'_>, id| {
        checkpoints.create_history_keyed(ctx, id, &source, SourceCoverage::None, None)
    };
    assert!(matches!(create(&context, "history"), Err(Error::Denied(_))));
    set(&source, Some(AgentPermissions::VIEW_ONLY))?;
    for ctx in [unbound, unbound.with_agent_state_writer_epoch(0)] {
        assert!(matches!(create(&ctx, "history"), Err(Error::Denied(_))));
    }
    assert!(checkpoints
        .create_history_keyed(&context, "history", &source, SourceCoverage::Selected, None)
        .is_err());

    let stop = CancellationToken::new();
    let calls = AtomicUsize::new(0);
    let charge = || {
        calls.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let call = context.for_request(&stop, Instant::now() + Duration::from_secs(30), &charge);
    let made =
        checkpoints.create_history_keyed(call, "history", &source, SourceCoverage::None, None)?;
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(made.source_agent_ref, source);
    assert!(matches!(
        checkpoints.delete_keyed(&context, "delete", &made.id),
        Err(Error::Denied(_))
    ));
    let sandbox =
        aw_control::SandboxRef::new(agents.get(&admin, &source)?.sandbox_ref.unwrap()).unwrap();
    let close = |ctx: &CallContext<'_>| {
        service
            .sandboxes()
            .close_keyed(ctx, "close", &sandbox, None)
    };
    assert!(matches!(close(&context), Err(Error::Denied(_))));
    let writer = admin.with_agent_state_writer_epoch(startup.writer_epoch());
    assert!(matches!(
        close(&writer),
        Err(Error::Conflict(
            "Sandbox close requires every bound Agent to be closed"
        ))
    ));

    set(&source, Some(AgentPermissions::ALL))?;
    stop.cancel();
    assert!(matches!(
        checkpoints.delete_keyed(call, "delete", &made.id),
        Err(Error::Cancelled)
    ));
    assert_eq!(checkpoints.get(&context, &made.id)?, made);
    assert_eq!(
        checkpoints.delete_keyed(&context, "delete", &made.id)?,
        CheckpointDeleteOutcome::Retired
    );

    // The target remains manageable. The original context no longer permits
    // a fresh request or disclosure of either committed outcome.
    set(&origin, None)?;
    assert!(matches!(create(&context, "fresh"), Err(Error::Denied(_))));
    assert!(matches!(
        create(&context, "history"),
        Err(Error::Denied(
            "prior invocation is non-retryable; result unavailable"
        ))
    ));
    assert_eq!(
        checkpoints.delete_keyed(&context, "delete", &made.id)?,
        CheckpointDeleteOutcome::PriorInvocation
    );
    assert!(matches!(
        checkpoints.delete_keyed(&context, "ack", &made.id),
        Err(Error::Denied(_))
    ));
    let rebound = CallContext::from_trusted_host(&member, &source, &project)?
        .with_agent_state_writer_epoch(startup.writer_epoch());
    assert_eq!(create(&rebound, "history")?.id, made.id);
    assert_eq!(
        checkpoints.delete_keyed(&rebound, "delete", &made.id)?,
        CheckpointDeleteOutcome::Retired
    );
    Ok(())
}

#[tokio::test]
async fn bound_typed_event_wait_rechecks_origin_and_resumes_only_its_schema(
) -> aw_agent_core::Result<()> {
    use aw_host::service::events::{EventReadAfter as After, EventReadOutcome as Read};
    use serde_json::{json, Value};

    async fn parked<F: std::future::Future + Send>(wait: std::pin::Pin<&mut F>) {
        tokio::select! { biased;
            _ = wait => panic!("typed read did not park"),
            () = std::future::ready(()) => (),
        }
    }

    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:event-owner")?;
    let viewer = PrincipalId::new("internal:fixture:event-viewer")?;
    let (inbox, project) = create_agent(&store, &owner, "inbox");
    let (meter, source_project) = create_agent(&store, &owner, "meter");
    let source = aw_control::AgentRef::new(&meter).unwrap();
    let group =
        store.create_principal_group(&owner, None, "Readers", std::slice::from_ref(&viewer))?;
    let access = |agent: &str, allow: bool| {
        store.agent_access_set_ref(
            &owner,
            agent,
            &group.reference,
            allow.then_some(AgentPermissions::VIEW_ONLY),
            store.agent_get(&owner, agent)?.rev,
        )
    };
    access(&inbox, true)?;
    access(&meter, true)?;
    let ctx = CallContext::from_trusted_host(&viewer, &inbox, &project)?;
    let other = CallContext::from_trusted_host(&viewer, &meter, &source_project)?;
    let service = Service::from_store(store.clone());
    let events = service.events();
    let definitions = ExtensionRegistry::new();
    let types = definitions.event_types();
    let key = types.register::<Value>("meter", "count", 1)?;
    let mut reader = types.reader()?;
    let writer = types.reader()?;
    let read = |ctx: &CallContext<'_>, after| {
        events.read_typed_page(ctx, &writer, &key, &source, after, 1)
    };
    let Read::Page(start) = read(&ctx, After::Now)? else {
        panic!("missing baseline")
    };
    assert!(start.events.is_empty());
    let after = After::Checkpoint(start.next);
    assert_eq!(read(&other, after.clone())?, Read::CheckpointStale);
    assert_eq!(
        store.events_read_typed_page(&writer, &key, &viewer, &source, after.clone(), 1)?,
        Read::CheckpointStale
    );
    let subject = aw_control::events::EventSubject::from_resource_ref(&meter, key.event()).unwrap();
    assert_eq!(
        store
            .host_events_read(&viewer, &inbox, subject.as_str(), after.clone(), 1, 0)
            .await?,
        Read::CheckpointStale
    );

    let stop = CancellationToken::new();
    let permits = tokio::sync::Semaphore::new(1);
    let charge = || {
        permits
            .try_acquire()
            .map(|permit| permit.forget())
            .map_err(|_| Error::Limit("spent"))
    };
    let request = ctx.for_request(&stop, Instant::now() + Duration::from_secs(30), &charge);
    let found = {
        let mut wait = std::pin::pin!(events.read_typed(
            request,
            &mut reader,
            &key,
            &source,
            after.clone(),
            1,
            30_000
        ));
        parked(wait.as_mut()).await;
        types.register::<Value>("other", "event", 1)?;
        store.events_publish(&owner, &meter, key.event(), Some(&json!({"n":99})))?;
        parked(wait.as_mut()).await;
        store.events_publish_typed(&writer, &key, &owner, &meter, &json!({"n":7}))?;
        let Read::Page(found) = wait.await? else {
            panic!("missing publication")
        };
        found
    };
    assert_eq!(permits.available_permits(), 0);
    assert_eq!(found.events[0].data, json!({"n":7}));
    let Read::Page(replay) = read(&ctx, after.clone())? else {
        panic!("missing replay")
    };
    assert_eq!(replay.events, found.events);

    // A denied source is skipped privately, not a new baseline or a lost origin.
    access(&meter, false)?;
    assert!(matches!(read(&ctx, After::Now), Err(Error::Denied(_))));
    let Read::Page(hidden) = read(&ctx, after.clone())? else {
        panic!("expected private skip")
    };
    assert!(hidden.events.is_empty());
    access(&meter, true)?;
    let next = After::Checkpoint(hidden.next);
    let Read::Page(empty) = read(&ctx, next.clone())? else {
        panic!("expected resume")
    };
    assert!(empty.events.is_empty());

    let request = ctx.for_request(&stop, Instant::now() + Duration::from_secs(30), &|| Ok(()));
    {
        let mut wait = std::pin::pin!(events.read_typed(
            request,
            &mut reader,
            &key,
            &source,
            next.clone(),
            1,
            30_000
        ));
        parked(wait.as_mut()).await;
        stop.cancel();
        assert!(matches!(wait.await, Err(Error::Cancelled)));
    }
    {
        let mut wait =
            std::pin::pin!(events.read_typed(&ctx, &mut reader, &key, &source, next, 1, 30_000));
        parked(wait.as_mut()).await;
        access(&inbox, false)?;
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(2), wait)
                .await
                .unwrap(),
            Err(Error::Denied(_))
        ));
    }
    assert!(matches!(read(&ctx, After::Earliest), Err(Error::Denied(_))));
    assert!(matches!(read(&ctx, after), Err(Error::Denied(_))));
    assert!(matches!(read(&other, After::Now)?, Read::Page(_)));
    Ok(())
}

#[test]
fn subscription_replay_skips_selection_and_marker_replay_skips_notification(
) -> aw_agent_core::Result<()> {
    use aw_control::{
        events::{EventPattern, EventSubject, PublishEventRequest, SubscribeEventsRequest},
        OperationKey,
    };
    use aw_host::service::events::EventRuntime;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Runtime {
        selected: AtomicUsize,
        notified: AtomicUsize,
    }
    impl EventRuntime for Runtime {
        fn select_subscription_wake(
            &self,
            _: &SessionStore,
            _: &PrincipalId,
            _: &str,
        ) -> aw_agent_core::Result<Option<aw_store::EventWakeSelection>> {
            assert_eq!(
                self.selected.fetch_add(1, Ordering::SeqCst),
                0,
                "selected twice"
            );
            Ok(None)
        }
        fn published(&self) {
            self.notified.fetch_add(1, Ordering::SeqCst);
        }
    }
    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:event-owner")?;
    let (agent, project) = create_agent(&store, &owner, "events");
    let service = Service::from_store(store.clone());
    let runtime = Runtime::default();
    let events = service.events_with_runtime(Some(&runtime));
    let ctx = CallContext::from_trusted_host(&owner, &agent, &project)?;
    let stale = ctx.with_agent_state_writer_epoch(u64::MAX);
    let subject = EventSubject::from_resource_ref(&agent, "#ready").unwrap();
    let mut rule = SubscribeEventsRequest {
        recipient_ref: agent.parse().unwrap(),
        subject: EventPattern::parse_absolute(subject.as_str()).unwrap(),
        enabled: true,
        once: true,
    };
    let marker = PublishEventRequest { subject };
    let key = |name| OperationKey::new(name).unwrap();
    let arm = key("arm");
    let signal = key("signal");
    assert!(matches!(
        events.subscribe(&stale, &arm, &rule),
        Err(Error::Conflict(_))
    ));
    let enabled = events.subscribe(&ctx, &arm, &rule)?;
    let sent = events.publish(&ctx, &signal, &marker)?;
    rule.enabled = false;
    events.subscribe(&ctx, &key("off"), &rule)?;
    rule.enabled = true;
    for context in [&stale, &ctx] {
        assert_eq!(events.subscribe(context, &arm, &rule)?, enabled);
        assert_eq!(events.publish(context, &signal, &marker)?, sent);
        assert!(matches!(
            events.subscribe(context, &signal, &rule),
            Err(Error::Conflict(_))
        ));
    }
    assert_eq!(runtime.selected.load(Ordering::SeqCst), 1);
    assert_eq!(runtime.notified.load(Ordering::SeqCst), 1);

    let events = service.events();
    assert!(events
        .list_subscriptions(&ctx, &rule.recipient_ref, None, 8)?
        .is_empty());
    for name in ["#second", "#first"] {
        let subject = EventSubject::from_resource_ref(&agent, name).unwrap();
        rule.subject = EventPattern::parse_absolute(subject.as_str()).unwrap();
        events.subscribe(&ctx, &key(name.trim_start_matches('#')), &rule)?;
    }

    let viewer = PrincipalId::new("internal:fixture:subscription-viewer")?;
    let (origin, origin_project) = create_agent(&store, &owner, "reader origin");
    let group = store.create_principal_group(
        &owner,
        None,
        "Subscription readers",
        std::slice::from_ref(&viewer),
    )?;
    let access = |reference: &str, permissions| {
        store.agent_access_set_ref(
            &owner,
            reference,
            &group.reference,
            permissions,
            store.agent_get(&owner, reference)?.rev,
        )
    };
    access(&origin, Some(AgentPermissions::VIEW_ONLY))?;
    access(&agent, Some(AgentPermissions::VIEW_ONLY))?;
    let reader = CallContext::from_trusted_host(&viewer, &origin, &origin_project)?;
    let list = |after| events.list_subscriptions(&reader, &rule.recipient_ref, after, 1);
    assert!(matches!(list(None), Err(Error::Denied(_))));

    access(
        &agent,
        Some(AgentPermissions {
            control: true,
            ..AgentPermissions::VIEW_ONLY
        }),
    )?;
    let first = list(None)?;
    assert_eq!(first.len(), 1);
    assert!(first[0].subject.ends_with("#first"));
    let after = Some(first[0].subject.as_str());
    let second = list(after)?;
    assert_eq!(second.len(), 1);
    assert!(second[0].subject.ends_with("#second"));
    assert!(matches!(
        list(Some(marker.subject.as_str())),
        Err(Error::Denied(_))
    ));

    access(&origin, None)?;
    assert!(matches!(list(after), Err(Error::Denied(_))));
    Ok(())
}

#[test]
fn keyed_typed_publication_replays_the_original_id_without_another_wake(
) -> aw_agent_core::Result<()> {
    use aw_agent_core::ComponentVersion;
    use aw_control::{
        events::{EventSubject, PublishEventRequest},
        AgentRef, Disposition, OperationKey,
    };
    use aw_host::service::events::{
        EventReadAfter as After, EventReadOutcome as Read, EventRuntime,
    };
    use std::{
        collections::BTreeMap,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct Wake(AtomicUsize, CancellationToken);
    impl EventRuntime for Wake {
        fn select_subscription_wake(
            &self,
            _: &SessionStore,
            _: &PrincipalId,
            _: &str,
        ) -> aw_agent_core::Result<Option<aw_store::EventWakeSelection>> {
            panic!("publication cannot create a subscription")
        }
        fn published(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
            self.1.cancel(); // A late stop cannot turn a commit into a timeout.
        }
    }

    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:meter-owner")?;
    let publisher = PrincipalId::new("internal:fixture:meter-publisher")?;
    let (agent, project) = create_agent(&store, &owner, "meter");
    let source = AgentRef::new(&agent).unwrap();
    let group = store.create_principal_group(
        &owner,
        None,
        "Publishers",
        std::slice::from_ref(&publisher),
    )?;
    let control = |enabled| {
        store.agent_access_set_ref(
            &owner,
            &agent,
            &group.reference,
            Some(AgentPermissions {
                control: enabled,
                ..AgentPermissions::VIEW_ONLY
            }),
            store.agent_get(&owner, &agent)?.rev,
        )
    };
    control(false)?;
    let service = Service::from_store(store.clone());
    let wake = Wake(AtomicUsize::new(0), CancellationToken::new());
    let events = service.events_with_runtime(Some(&wake));
    let ctx = CallContext::from_trusted_host(&publisher, &agent, &project)?;
    let types = ExtensionRegistry::new().event_types();
    type Count = BTreeMap<String, u64>;
    let register =
        |revision| types.register::<Count>("meter", "count", ComponentVersion::new(revision, 1)?);
    let key = register("counter.1")?;
    let op = OperationKey::new("sample-7").unwrap();
    let data = Count::from([("n".into(), 7)]);
    let inspect = || service.operations().published_event_id(&ctx, &op);
    assert!(matches!(
        events.publish_typed(&ctx, &op, &types, &key, &data),
        Err(Error::Denied(_))
    ));
    control(true)?;
    let unpinned = types.register::<Count>("meter", "bare", 1)?;
    assert!(matches!(
        events.publish_typed(&ctx, &op, &types, &unpinned, &data),
        Err(Error::Denied(_))
    ));
    assert!(inspect()?.is_none());
    let reader = types.reader()?;
    let Read::Page(start) = events.read_typed_page(&ctx, &reader, &key, &source, After::Now, 2)?
    else {
        panic!("missing baseline")
    };
    let stale = ctx.with_agent_state_writer_epoch(u64::MAX);
    assert!(matches!(
        events.publish_typed(&stale, &op, &types, &key, &data),
        Err(Error::Conflict(_))
    ));
    let permits = tokio::sync::Semaphore::new(1);
    let charge = || {
        permits
            .try_acquire()
            .map(|p| p.forget())
            .map_err(|_| Error::Limit("spent"))
    };
    let request = ctx.for_request(&wake.1, Instant::now() + Duration::from_secs(30), &charge);
    let first = events.publish_typed(request, &op, &types, &key, &data)?;
    assert_eq!(permits.available_permits(), 0);
    assert_eq!(first.disposition, Disposition::Applied);
    assert_eq!(
        events.publish_typed(&stale, &op, &types, &key, &data)?,
        first
    );
    assert_eq!(first.operation_ref.origin_agent_ref, source);
    assert_eq!(first.operation_ref.operation_key, op);
    assert!(first.value.is_some());
    assert_eq!(inspect()?, first.value);
    assert!(matches!(
        service.operations().published_event_id(request, &op),
        Err(Error::Cancelled)
    ));
    assert_eq!(
        service.operations().published_event_id(
            &CallContext::from_trusted_host(&owner, &agent, &project)?,
            &op
        )?,
        None
    );
    assert!(matches!(
        events.publish_typed(&ctx, &op, &types, &key, &Count::new()),
        Err(Error::Conflict(_))
    ));
    let marker = PublishEventRequest {
        subject: EventSubject::from_resource_ref(&agent, key.event()).unwrap(),
    };
    assert!(matches!(
        events.publish(&ctx, &op, &marker),
        Err(Error::Conflict(_))
    ));

    types.remove(&key, None)?;
    assert_eq!(inspect()?, first.value);
    let changed = register("counter.2")?;
    assert!(matches!(
        events.publish_typed(&ctx, &op, &types, &changed, &data),
        Err(Error::Conflict(_))
    ));
    types.remove(&changed, None)?;
    let current = register("counter.1")?;
    control(false)?;
    assert!(matches!(inspect(), Err(Error::Denied(_))));
    assert!(matches!(
        events.publish_typed(&ctx, &op, &types, &current, &data),
        Err(Error::Denied(_))
    ));
    control(true)?;
    store.agent_request_close(&owner, &agent, None)?;
    assert_eq!(
        events.publish_typed(&ctx, &op, &types, &current, &data)?,
        first
    );
    let fresh = OperationKey::new("next").unwrap();
    assert!(matches!(
        events.publish_typed(&ctx, &fresh, &types, &current, &data),
        Err(Error::Denied(_))
    ));
    let Read::Page(page) = events.read_typed_page(
        &ctx,
        &reader,
        &current,
        &source,
        After::Checkpoint(start.next),
        2,
    )?
    else {
        panic!("missing publication")
    };
    assert_eq!(page.events.len(), 1);
    assert_eq!(page.events[0].data, data);
    assert_eq!(Some(&page.events[0].id), first.value.as_ref());
    assert_eq!(wake.0.load(Ordering::SeqCst), 1);
    Ok(())
}

#[test]
fn bound_vault_metadata_requires_both_guards_and_unlocks_before_release(
) -> aw_agent_core::Result<()> {
    // Metadata lease cleanup may reenter the original Store.
    struct Lease<'a>(
        &'a SessionStore,
        &'a PrincipalId,
        &'a str,
        &'a CancellationToken,
    );
    impl Drop for Lease<'_> {
        fn drop(&mut self) {
            self.0.agent_get(self.1, self.2).unwrap();
            self.3.cancel();
        }
    }
    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:metadata-owner")?;
    let other = PrincipalId::new("internal:fixture:metadata-other")?;
    let (agent, project) = create_agent(&store, &owner, "vault metadata");
    let context = CallContext::from_trusted_host(&owner, &agent, &project)?;
    let denied = CallContext::from_trusted_host(&other, &agent, &project)?;
    let service = Service::from_store(store.clone());
    let agents = service.agents();
    assert!(matches!(
        agents.vault_list(&context, |_, _| Err::<(), _>(Error::Denied(
            "metadata withheld"
        ))),
        Err(Error::Denied("metadata withheld"))
    ));
    assert!(matches!(
        agents.vault_list(&denied, |_, _| Ok(())),
        Err(Error::Denied(_))
    ));
    let stop = CancellationToken::new();
    let permits = tokio::sync::Semaphore::new(1);
    let charge = || {
        permits
            .try_acquire()
            .map(|p| p.forget())
            .map_err(|_| Error::Limit("spent"))
    };
    let call = context.for_request(&stop, Instant::now() + Duration::from_secs(30), &charge);
    let result = agents.vault_list(call, |caller, target| {
        assert_eq!(caller, &owner);
        assert_eq!(target, agent);
        store.agent_get(caller, target)?;
        Ok(Lease(&store, &owner, &agent, &stop))
    });
    assert!(stop.is_cancelled());
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(permits.available_permits(), 0);
    assert!(matches!(
        agents.vault_list(call, |_, _| -> aw_agent_core::Result<()> {
            panic!("cancelled before guard acquisition")
        }),
        Err(Error::Cancelled)
    ));
    assert!(agents.vault_list(&context, |_, _| Ok(()))?.is_empty());
    Ok(())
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
    let report = agents.access_list_with_audience(&context, ".").unwrap();
    assert_eq!(report.access, access);
    assert_eq!(report.audience.active_viewers, Some(2));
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
    let private = agents
        .access_list_with_audience(&collaborator_context, ".")
        .unwrap();
    assert_eq!(private.access.entries, access.entries);
    assert_eq!(private.audience.active_viewers, None);
    let owner_reads = service.metadata(&context);
    let group_ref = PrincipalRef::new(group.reference.clone()).unwrap();
    assert_eq!(
        owner_reads.group_list(None, None, 1).unwrap()[0].reference,
        group.reference
    );
    assert_eq!(owner_reads.group_get(&group_ref).unwrap(), group);

    // This caller has an independent Domain, not metadata rights in the Agent's Domain.
    let other = store
        .create_domain(&collaborator, "Independent", None)
        .unwrap();
    let reads = service.metadata(&collaborator_context);
    assert!(matches!(
        reads.principal_list(None, None, 1),
        Err(Error::Denied(_))
    ));
    assert!(matches!(reads.group_get(&group_ref), Err(Error::Denied(_))));
    assert!(matches!(
        reads.project_get(&project_ref),
        Err(Error::Denied(_))
    ));
    let domain = reads.domain_list(None, 1).unwrap().pop().unwrap();
    assert_eq!(domain.canonical_ref, format!("/d:{}", other.id));
    let members = reads
        .principal_list(Some(&domain.canonical_ref), None, 1)
        .unwrap();
    let user = PrincipalRef::new(members[0].reference.clone()).unwrap();
    assert_eq!(reads.principal_get(&user).unwrap(), members[0]);
    assert!(reads
        .principal_list(Some(user.domain_ref()), Some(&group_ref), 1)
        .is_err());
    let projects = reads.project_list(Some(&user), None, 1).unwrap();
    let target = &projects[0].canonical_ref;
    assert_eq!(reads.project_get(target).unwrap(), projects[0]);

    // Even full Agent permissions do not confer Session-owner activity.
    use aw_host::service::AgentInspection;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    struct Inspect<F>(F);
    impl<F> View for Inspect<F>
    where
        F: Fn(&AgentInspection) -> Result<String, ViewFailure> + Send + Sync + 'static,
    {
        type Resource = AgentInspection;
        type Query = ();
        type Output = String;
        fn read(&self, detail: &AgentInspection, (): ()) -> Result<String, ViewFailure> {
            (self.0)(detail)
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let work_calls = calls.clone();
    let registry = ExtensionRegistry::new();
    let work = registry
        .register("cards", None, |r| {
            r.view(
                "work",
                1,
                Inspect(move |detail: &AgentInspection| {
                    work_calls.fetch_add(1, Ordering::Relaxed);
                    let work = detail.work.as_ref().ok_or(ViewFailure::Denied)?;
                    Ok(format!("{} queued", work.queued.get()))
                }),
            )
        })
        .unwrap();
    let views = || {
        let mut selection = TextViews::new(&registry, &["cards.work"]).unwrap();
        selection.approve(&work).unwrap();
        selection
    };
    let shared = agents
        .inspect_with_views(&collaborator_context, ".", views())
        .unwrap();
    assert_eq!(shared.extensions["cards.work"], Err(ViewFailure::Denied));
    assert!(shared.core.work.is_none());
    let (own, _) = create_agent(&store, &collaborator, "independent target");
    let own_detail = store.agent_get_with_summaries(&collaborator, &own).unwrap();
    let visible = agents
        .inspect_with_views(&collaborator_context, &own, views())
        .unwrap();
    assert_eq!(visible.extensions["cards.work"].as_deref(), Ok("0 queued"));
    assert_eq!(visible.core, own_detail);

    let own_access = agents
        .access_list_with_audience(&collaborator_context, &own)
        .unwrap();
    assert_eq!(own_access.canonical_ref, own);
    let new_group = GroupChange::Create {
        domain: &other.id,
        name: "Independent team",
        members: std::slice::from_ref(&user),
    };
    let change = |ctx: &CallContext<'_>, id: &str| service.change_group_keyed(ctx, id, new_group);
    let stale = collaborator_context.with_agent_state_writer_epoch(u64::MAX);
    assert!(matches!(change(&stale, "team"), Err(Error::Conflict(_))));
    let receipt = change(&collaborator_context, "team").unwrap().unwrap();
    assert_eq!(reads.group_get(&receipt.reference).unwrap().rev, 1);
    assert_eq!(change(&stale, "team").unwrap(), Some(receipt.clone()));
    let independent =
        CallContext::from_trusted_host(&collaborator, &own, &own_detail.agent.project_ref).unwrap();
    assert!(matches!(
        change(&independent, "team"),
        Err(Error::Conflict(_))
    ));
    let shared_edit = agents
        .edit(
            &collaborator_context,
            ".",
            granted.rev,
            "edited by collaborator",
        )
        .unwrap();
    // Revoke the origin in the first approved View. The exact target remains
    // readable on its own, but the next View and result must be withheld.
    let revoke = {
        let store = store.clone();
        let owner = owner.clone();
        let origin = agent_ref.clone();
        let group = group.reference.clone();
        registry
            .register("revoke", None, |r| {
                r.view(
                    "origin",
                    1,
                    Inspect(move |_: &AgentInspection| {
                        store
                            .host_agent_access_set(
                                &owner,
                                origin.as_str(),
                                &origin,
                                &group,
                                None,
                                shared_edit.rev,
                            )
                            .unwrap();
                        Ok("revoked".into())
                    }),
                )
            })
            .unwrap()
    };
    let mut selection = TextViews::new(&registry, &["revoke.origin", "cards.work"]).unwrap();
    selection.approve(&revoke).unwrap();
    selection.approve(&work).unwrap();
    assert!(matches!(
        agents.inspect_with_views(&collaborator_context, &own, selection),
        Err(Error::Denied(_))
    ));
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    let revoked = store.agent_get(&owner, &agent_ref).unwrap();
    assert_eq!(revoked.rev, shared_edit.rev + 1);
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

    assert!(change(&collaborator_context, "team").unwrap().is_none());
    assert!(matches!(
        change(&collaborator_context, "new"),
        Err(Error::Denied(_))
    ));
    assert_eq!(
        store
            .group_get(&collaborator, &receipt.reference)
            .unwrap()
            .rev,
        1
    );

    // Target membership survives, but retained reads still require origin View.
    assert_eq!(
        store
            .agent_access_with_audience(&collaborator, &own)
            .unwrap(),
        own_access
    );
    assert!(matches!(
        agents.access_list_with_audience(&collaborator_context, &own),
        Err(Error::Denied(_))
    ));
    assert_eq!(
        store.agent_get_with_summaries(&collaborator, &own).unwrap(),
        own_detail
    );
    assert!(matches!(
        agents.inspect_with_views(&collaborator_context, &own, views()),
        Err(Error::Denied(_))
    ));
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert_eq!(
        store.domain_get(&collaborator, user.domain_ref()).unwrap(),
        domain
    );
    assert_eq!(
        store.project_get(&collaborator, target).unwrap(),
        projects[0]
    );
    assert!(matches!(
        reads.domain_get(user.domain_ref()),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        reads.project_list(Some(&user), Some(target), 1),
        Err(Error::Denied(_))
    ));
    assert!(matches!(reads.principal_get(&user), Err(Error::Denied(_))));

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
        agents.inspect_with_views(&context, &foreign_agent_ref, views()),
        Err(Error::Denied(_))
    ));
    assert_eq!(calls.load(Ordering::Relaxed), 2);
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
