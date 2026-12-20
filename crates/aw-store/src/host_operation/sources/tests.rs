use super::*;
use crate::{EventReadAfter, EventReadOutcome};
use aw_agent_core::{
    AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, TurnJournal, TurnStart,
};
use aw_store_api::SessionBinding;
use std::path::PathBuf;

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct SourceFixture {
    dir: Temp,
    store: SessionStore,
    actor: PrincipalId,
    session: String,
    branch: String,
    origin: String,
    turn: String,
}
impl SourceFixture {
    fn new() -> Self {
        let dir = Temp(std::env::temp_dir().join(crate::id("aw-finite-source").unwrap()));
        aw_platform::ensure_private_dir(&dir.0).unwrap();
        let store = SessionStore::open(&dir.0).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let workspace = store.create_workspace(&actor, None, "sources").unwrap();
        let (s, b) = store
            .create_in_workspace(
                &actor,
                "source owner",
                SessionBinding {
                    working_directory: dir.0.clone(),
                    tool_root: dir.0.clone(),
                    system_prompt: String::new(),
                    model_hint: "model".into(),
                    profile_hint: "fixture".into(),
                    destination_fingerprint: "0".repeat(64),
                },
                None,
                Some(&workspace.id),
                None,
            )
            .unwrap();
        let agent = agent_owner::AgentKey::new(&s.id, &b.id);
        let origin = agent_owner::canonical_ref(&store.connection().unwrap(), agent).unwrap();
        let turn = format!("{origin}/t:1");
        Self {
            dir,
            store,
            actor,
            session: s.id,
            branch: b.id,
            origin,
            turn,
        }
    }

    async fn begin_turn(&self) -> crate::SessionHandle {
        let (_, journal) = self
            .store
            .activate(&self.actor, &self.session, &self.branch)
            .unwrap();
        journal
            .begin(TurnStart {
                turn_id: 1,
                prompt: "register a source Job".into(),
                identity: InvocationIdentity {
                    actor: self.actor.clone(),
                    account_id: "local".into(),
                    account_owner: AccountOwner::User(self.actor.clone()),
                    payer: BillingOwner::User(self.actor.clone()),
                    credential_custody: CredentialCustody::UserDevice("local".into()),
                    credential_version: None,
                    inference_executor: "local".into(),
                    model: "model".into(),
                    grant_revision: 1,
                },
            })
            .await
            .unwrap();
        journal
    }
}

#[tokio::test]
async fn finite_sources_recover_after_restart_and_admit_one_prearmed_input() {
    let fixture = SourceFixture::new();
    let due = SourceCondition::Alarm { at: 0 };
    assert!(fixture
        .store
        .source_job_register(
            &fixture.actor,
            &fixture.origin,
            "timer",
            &fixture.turn,
            &due,
            None,
            None
        )
        .is_err());
    let journal = fixture.begin_turn().await;
    let SourceFixture {
        dir,
        store,
        actor,
        session,
        branch,
        origin,
        turn,
    } = fixture;
    let access = agent_owner::authorize_permission(
        &store.connection().unwrap(),
        &actor,
        agent_owner::AgentKey::new(&session, &branch),
        AgentPermission::Control,
    )
    .unwrap();
    let authority = "jwa_finite_source_test";
    let epoch = crate::workspace_writer::workspace_writer_for_session(
        &store.connection().unwrap(),
        &session,
    )
    .unwrap()
    .writer_epoch;
    let driver = crate::AgentStateOrigin::new(&origin, Some(epoch));
    let admission = crate::AgentJobWakeAdmission {
        recipient_ref: origin.clone(),
        actor: actor.as_str().into(),
        authority_ref: authority.into(),
        session_id: session,
        membership_epoch: access.grant_revision,
        audience_epoch: access.acl_revision,
        owner: access.owner,
        access_generation: access.access_generation,
        tool_name: "constructor_wake".into(),
        source_kind: "host".into(),
        source_id: "trusted".into(),
        source_epoch: 1,
        execution_site: "local".into(),
        visible: false,
        registry_revision: None,
        authority_revision: 1,
        effect: "control".into(),
    };
    let selected = || {
        Some(EventWake::Selected(Box::new(EventWakeSelection {
            admission: admission.clone(),
            writer_epoch: epoch,
        })))
    };
    let (reg, fresh) = store
        .host_source_job_register(&actor, driver, "timer", &turn, &due, selected(), None)
        .unwrap();
    assert!(fresh);
    assert_eq!(
        reg,
        store
            .source_job_register(&actor, &origin, "timer", &turn, &due, Some(authority), None)
            .unwrap()
    );
    assert!(store
        .source_job_register(
            &actor,
            &origin,
            "timer",
            &turn,
            &SourceCondition::Alarm { at: 1 },
            Some(authority),
            None
        )
        .is_err());
    assert_eq!(
        store.host_operation_get(&actor, &origin, "timer").unwrap(),
        Some(HostOperationReceipt::SourceRegister(reg.clone()))
    );
    let subject =
        aw_control::events::EventSubject::from_resource_ref(&reg.job_ref, "settled").unwrap();
    let EventReadOutcome::Page(baseline) = store
        .events_read_page(&actor, subject.as_str(), EventReadAfter::Now, 8)
        .unwrap()
    else {
        panic!("expected baseline")
    };
    drop(journal);
    drop(store);
    let store = SessionStore::open(&dir.0).unwrap();
    let encoded: String = store
        .connection()
        .unwrap()
        .query_row(
            "SELECT condition_json FROM durable_source_jobs WHERE job_ref=?1",
            [&reg.job_ref],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(encoded, r#"{"kind":"clock_at","unix_ms":"0"}"#);
    assert_eq!(
        store
            .source_job_register(&actor, &origin, "timer", &turn, &due, Some(authority), None)
            .unwrap(),
        reg
    );
    assert_eq!(store.source_jobs_tick(&actor, &origin, 8).unwrap(), 1);
    assert_eq!(store.source_jobs_tick(&actor, &origin, 8).unwrap(), 0);
    let done = store
        .source_job_get(&actor, &origin, &reg.job_ref)
        .unwrap()
        .unwrap();
    assert_eq!((done.state, done.version), (SourceJobState::Completed, 2));
    let EventReadOutcome::Page(settled) = store
        .events_read_page(
            &actor,
            subject.as_str(),
            EventReadAfter::Checkpoint(baseline.next),
            8,
        )
        .unwrap()
    else {
        panic!("expected page")
    };
    assert_eq!(settled.events.len(), 1);
    let delivery = store
        .deliver_current_event_for_test(&origin, subject.as_str(), 8)
        .unwrap();
    assert_eq!(delivery.accepted, 1);
    assert_eq!(
        store
            .deliver_current_event_for_test(&origin, subject.as_str(), 8)
            .unwrap()
            .accepted,
        0
    );
    let future = store
        .source_job_register(
            &actor,
            &origin,
            "later",
            &turn,
            &SourceCondition::Alarm {
                at: 4_000_000_000_000,
            },
            None,
            None,
        )
        .unwrap();
    let (request_id, cancelled) = store
        .source_job_cancel(&actor, &origin, &future.job_ref, "cancel", Some(1))
        .unwrap();
    assert_eq!(
        (cancelled.state, cancelled.version),
        (SourceJobState::Cancelled, 2)
    );
    assert_eq!(
        store.host_operation_get(&actor, &origin, "cancel").unwrap(),
        Some(HostOperationReceipt::SourceCancel {
            request_id,
            job: cancelled
        })
    );
    assert!(store
        .source_job_cancel(&actor, &origin, &reg.job_ref, "cancel", None)
        .is_err());

    let (waiting, _) = store
        .host_source_job_register(&actor, driver, "waiting", &turn, &due, selected(), None)
        .unwrap();
    let rules = store.event_wake_rules(&actor, &origin, None, 8).unwrap();
    let fulfilled = rules
        .iter()
        .find(|r| r.subject == subject.as_str())
        .unwrap();
    let pending = rules
        .iter()
        .find(|r| r.subject != subject.as_str())
        .unwrap();
    let close = |store: &SessionStore, select: fn(&crate::AgentSnapshot) -> Result<()>| {
        store.host_agent_request_close_keyed(&actor, driver, ".", None, "stop-sources", select)
    };
    assert!(matches!(
        close(&store, |_| Ok(())).unwrap(),
        crate::AgentCloseAdmission::Accepted(_)
    ));
    drop(store);
    let store = SessionStore::open(&dir.0).unwrap();
    assert!(matches!(
        close(&store, |_| panic!("lost reply selected another controller")).unwrap(),
        crate::AgentCloseAdmission::Replay(_)
    ));
    assert_eq!(
        store
            .host_source_job_register(&actor, driver, "waiting", &turn, &due, selected(), None)
            .unwrap(),
        (waiting.clone(), false)
    );
    assert_eq!(
        store
            .source_job_get(&actor, &origin, &waiting.job_ref)
            .unwrap()
            .unwrap()
            .state,
        SourceJobState::Cancelled
    );
    assert_eq!(
        store
            .source_job_get(&actor, &origin, &reg.job_ref)
            .unwrap()
            .unwrap(),
        done
    );
    assert_eq!(store.source_jobs_tick(&actor, driver, 8).unwrap(), 0);
    assert!(store.agent_job_wake_admission(authority).unwrap().is_none());
    assert!(store
        .store_agent_job_wake_admission(admission.clone())
        .is_err());
    assert!(store
        .event_wake_rules(&actor, &origin, None, 8)
        .unwrap()
        .is_empty());
    assert!(!store
        .source_wake_pending(&actor, &origin, &pending.subject, pending.generation)
        .unwrap());
    let reconcile = |rule| {
        store.reconcile_event_wake(
            &actor,
            rule,
            8,
            epoch,
            || Ok(()),
            |_| panic!("closed recipient woke"),
        )
    };
    assert!(reconcile(pending).is_err());
    reconcile(fulfilled).unwrap();
    let retained: String = store
        .connection()
        .unwrap()
        .query_row(
            "SELECT delivery_id FROM agent_event_inputs WHERE recipient_ref=?1",
            [&origin],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(delivery.ready_inputs, [retained]);
}

#[tokio::test]
async fn closing_retires_waits_without_inheriting_the_file_grant() -> Result<()> {
    use aw_control::sources::{FileChange, FileChangeKind, FileChanges, FileCondition, FileWatch};
    let f = SourceFixture::new();
    let _journal = f.begin_turn().await;
    let store = &f.store;
    let actor = &f.actor;
    let origin = f.origin.as_str();
    let binding = [9; 32];
    let epoch = {
        let c = store.connection()?;
        crate::workspace_writer::workspace_writer_for_session(&c, &f.session)?.writer_epoch
    };
    let original = crate::AgentStateOrigin::new(origin, Some(epoch));
    let owner = store.agent_execution_binding(actor, origin)?;
    let preflight =
        |writer| store.hold_file_source_layout(actor, &owner, writer, Some(&f.turn), &f.dir.0);
    drop(preflight(epoch)?);
    assert!(matches!(preflight(epoch + 1), Err(Error::Conflict(_))));
    let register = |key, condition| {
        store.source_job_register(
            actor,
            origin,
            key,
            &f.turn,
            &condition,
            None,
            Some(&binding),
        )
    };
    let once = register(
        "file",
        SourceCondition::File(FileWatch {
            path: "private".into(),
            until: FileCondition::Present,
        }),
    )?;
    let watch = register(
        "watch",
        SourceCondition::Changes(FileChanges::new("private", [FileChangeKind::Create])),
    )?;
    let crate::ObservationOutcome::Snapshot {
        value: crate::ObservationValue::Source(job),
        ..
    } = store.observation_read(
        crate::SnapshotContent::Status,
        actor,
        origin,
        &watch.job_ref,
        None,
    )?
    else {
        panic!("expected source Job status");
    };
    assert_eq!(
        job.observation.as_ref().unwrap().state,
        SourceJobState::Waiting
    );
    let captured = aw_control::JobSnapshotValue::Source { job };
    let same_user = {
        let c = store.connection()?;
        crate::stable_user_principal(&crate::user_for_principal(&c, actor)?.unwrap())?
    };
    assert!(store.agent_turn_get(&same_user, origin, &f.turn)?.is_some());
    assert!(matches!(
        store.require_host_job_view(&same_user, origin, &captured),
        Err(Error::Denied(
            "file source Job requires its original caller"
        ))
    ));
    let batch = [FileChange::Create {
        path: "secret".into(),
    }];
    store.append_file_changes(actor, origin, &watch.job_ref, &binding, &batch)?;
    assert_eq!(
        store
            .pending_file_source_jobs(actor, original, None, 8)?
            .len(),
        2
    );
    // A layout pin cannot extend read authority. Receipt recovery and close remain independent.
    assert!(store.file_source_waiting(actor, origin, &watch.job_ref, &binding)?);
    store.archive_workspace(actor, None, &store.session(actor, &f.session)?.workspace_id)?;
    assert!(matches!(
        store.file_source_waiting(actor, origin, &watch.job_ref, &binding),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        store.complete_file_source_job(actor, origin, &once.job_ref, &binding),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        store.append_file_changes(actor, origin, &watch.job_ref, &binding, &batch),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        register("withdrawn", once.condition.clone()),
        Err(Error::Denied(_))
    ));
    assert_eq!(register("file", once.condition.clone())?, once);
    store
        .connection()?
        .execute(
            "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1",
            [],
        )
        .unwrap();
    assert!(store
        .host_agent_request_close(actor, original, origin, None)
        .is_err());
    assert!(store.source_jobs_tick(actor, original, 1).is_err());
    assert!(store
        .host_source_job_register(
            actor,
            original,
            "stale",
            &f.turn,
            &SourceCondition::Alarm { at: 0 },
            None,
            None
        )
        .is_err());
    assert!(store.host_operation_get(actor, origin, "stale")?.is_none());
    assert!(store
        .pending_file_source_jobs(actor, origin, None, 8)?
        .is_empty());
    assert!(store
        .fail_file_source_job(actor, origin, &watch.job_ref, &binding)
        .is_err());
    assert!(store
        .complete_file_source_job(actor, origin, &once.job_ref, &binding)
        .is_err());

    // A failed terminal publication rolls the entire close back, not just one wait.
    store
        .connection()?
        .execute_batch(
            "CREATE TEMP TRIGGER lose_settled BEFORE INSERT ON event_projection_index
        WHEN NEW.event_name='settled' BEGIN SELECT RAISE(ABORT,'lost settlement'); END;",
        )
        .unwrap();
    assert!(store.agent_request_close(actor, origin, None).is_err());
    assert_eq!(
        store.agent_get(actor, origin)?.lifecycle,
        crate::AgentLifecycle::Open
    );
    for job in [&once, &watch] {
        assert_eq!(
            store
                .source_job_get(actor, origin, &job.job_ref)?
                .unwrap()
                .state,
            SourceJobState::Waiting
        );
    }
    store
        .connection()?
        .execute_batch("DROP TRIGGER lose_settled")
        .unwrap();
    let closing = store.agent_request_close(actor, origin, None)?;
    assert_eq!(closing.lifecycle, crate::AgentLifecycle::Closing);
    store.require_host_job_view(actor, origin, &captured)?;
    assert_eq!(
        store.agent_request_close(actor, origin, None)?.rev,
        closing.rev
    );
    assert!(store.agent_finish_close(actor, origin).is_err()); // Original Run is still active.
    assert!(store
        .append_file_changes(actor, origin, &watch.job_ref, &binding, &batch)
        .is_err());
    for (job, rev) in [(&once, 1), (&watch, 2)] {
        let current = store.source_job_get(actor, origin, &job.job_ref)?.unwrap();
        assert_eq!(
            (current.state, current.version),
            (SourceJobState::Cancelled, 2)
        );
        for name in ["result", "settled"] {
            let subject =
                aw_control::events::EventSubject::from_resource_ref(&job.job_ref, name).unwrap();
            let read = |after| store.events_read_page(actor, subject.as_str(), after, 8);
            let EventReadOutcome::Page(start) = read(EventReadAfter::Earliest)? else {
                panic!("missing source baseline")
            };
            let EventReadOutcome::Page(page) = read(EventReadAfter::Checkpoint(start.next))? else {
                panic!("missing source settlement")
            };
            let [event] = page.events.as_slice() else {
                panic!("expected one terminal marker")
            };
            assert_eq!(
                (event.event_rev, event.turn, &event.data),
                (rev, Some(1), &None)
            );
        }
    }
    let job = aw_control::SourceJobRef::new(&watch.job_ref).unwrap();
    assert!(store
        .authorize_file_change_stream(actor, origin, &job, &binding)
        .is_err());
    assert_eq!(
        store.host_operation_get(actor, origin, "watch")?,
        Some(HostOperationReceipt::SourceRegister(watch))
    );
    Ok(())
}

#[tokio::test]
async fn attached_alarm_control_follows_its_original_grant_and_writer() -> Result<()> {
    let f = SourceFixture::new();
    let _journal = f.begin_turn().await;
    let caller = PrincipalId::new("internal:fixture:clock-controller")?;
    f.store.grant(&f.actor, &f.session, &caller, Some(false))?;
    let group = f.store.create_principal_group(
        &f.actor,
        None,
        "clock controllers",
        std::slice::from_ref(&caller),
    )?;
    let grant = |permissions| {
        f.store.agent_access_set_ref(
            &f.actor,
            &f.origin,
            &group.reference,
            Some(permissions),
            f.store.agent_get(&f.actor, &f.origin)?.rev,
        )
    };
    let controller = crate::AgentPermissions {
        control: true,
        ..crate::AgentPermissions::VIEW_ONLY
    };
    grant(controller)?;
    let register = |key| {
        f.store.source_job_register(
            &caller,
            &f.origin,
            key,
            &f.turn,
            &SourceCondition::Alarm { at: 0 },
            None,
            None,
        )
    };
    let observe = |actor: &PrincipalId, registration: &SourceJobRegistration| {
        let job = aw_control::SourceJobRef::new(&registration.job_ref).unwrap();
        f.store
            .authorize_alarm_observation(actor, &f.origin, Some(&job))
    };
    let cancel = |actor: &PrincipalId, reg: &SourceJobRegistration, key: &str, rev: Option<u64>| {
        f.store.cancel_alarm(
            actor,
            &f.origin,
            &aw_control::SourceJobRef::new(&reg.job_ref).unwrap(),
            key,
            rev,
        )
    };
    let original = register("first")?;
    observe(&caller, &original)?;
    assert!(matches!(
        observe(&f.actor, &original),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        cancel(&f.actor, &original, "foreign", None),
        Err(Error::Denied(_))
    ));
    let receipt = cancel(&caller, &original, "stop", Some(1))?;
    assert_eq!(receipt.state, aw_control::ControlState::Applied);
    grant(crate::AgentPermissions::VIEW_ONLY)?;
    assert!(matches!(
        f.store
            .authorize_alarm_observation(&caller, &f.origin, None),
        Err(Error::Denied(_))
    ));
    assert!(matches!(observe(&caller, &original), Err(Error::Denied(_))));
    // The original receipt survives loss of Control while the issuer retains View.
    assert_eq!(
        f.store.host_operation_get(&caller, &f.origin, "first")?,
        Some(HostOperationReceipt::SourceRegister(original.clone()))
    );
    assert_eq!(cancel(&caller, &original, "stop", Some(1))?, receipt);
    assert!(matches!(
        cancel(&caller, &original, "stop", None),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        cancel(&caller, &original, "revoked", None),
        Err(Error::Denied(_))
    ));
    assert!(f
        .store
        .host_operation_get(&caller, &f.origin, "revoked")?
        .is_none());
    grant(controller)?;
    f.store
        .authorize_alarm_observation(&caller, &f.origin, None)?;
    assert!(matches!(observe(&caller, &original), Err(Error::Denied(_))));
    assert!(matches!(
        cancel(&caller, &original, "regranted", None),
        Err(Error::Denied(_))
    ));
    let current = register("second")?;
    observe(&caller, &current)?;
    let settled =
        aw_control::events::EventSubject::from_resource_ref(&current.job_ref, "settled").unwrap();
    let EventReadOutcome::Page(baseline) =
        f.store
            .events_read_page(&caller, settled.as_str(), EventReadAfter::Now, 8)?
    else {
        panic!("missing baseline")
    };
    // The deadline is due. Release both writers together and accept either serial order.
    let start = std::sync::Barrier::new(2);
    let (receipt, ticked) = std::thread::scope(|scope| -> Result<_> {
        let tick = scope.spawn(|| {
            start.wait();
            f.store.source_jobs_tick(&f.actor, &f.origin, 8)
        });
        start.wait();
        let receipt = cancel(&caller, &current, "race", None)?;
        Ok((receipt, tick.join().unwrap()?))
    })?;
    let job = f
        .store
        .source_job_get(&caller, &f.origin, &current.job_ref)?
        .unwrap();
    assert_eq!(job.version, 2);
    assert!(matches!(
        (receipt.state, job.state, ticked),
        (
            aw_control::ControlState::Applied,
            SourceJobState::Cancelled,
            0
        ) | (
            aw_control::ControlState::Rejected,
            SourceJobState::Completed,
            1
        )
    ));
    let Some(HostOperationReceipt::SourceCancel { request_id, job }) =
        f.store.host_operation_get(&caller, &f.origin, "race")?
    else {
        panic!("missing race receipt")
    };
    assert_eq!(job.into_cancel_receipt(request_id)?, receipt);
    let EventReadOutcome::Page(page) = f.store.events_read_page(
        &caller,
        settled.as_str(),
        EventReadAfter::Checkpoint(baseline.next),
        8,
    )?
    else {
        panic!("missing settlement")
    };
    assert_eq!(page.events.len(), 1);
    observe(&caller, &current)?;
    f.store
        .connection()?
        .execute(
            "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1
         WHERE workspace_id=(SELECT workspace_id FROM sessions WHERE id=?1)",
            [&f.session],
        )
        .unwrap();
    assert!(matches!(observe(&caller, &current), Err(Error::Denied(_))));
    assert!(matches!(
        cancel(&caller, &current, "old-writer", None),
        Err(Error::Denied(_))
    ));
    assert_eq!(cancel(&caller, &current, "race", None)?, receipt);
    assert!(f
        .store
        .host_operation_get(&caller, &f.origin, "old-writer")?
        .is_none());
    Ok(())
}

#[tokio::test]
async fn file_changes_replay_after_restart_and_protect_detail_during_delivery() {
    let fixture = SourceFixture::new();
    let journal = fixture.begin_turn().await;
    let SourceFixture {
        dir,
        store,
        actor,
        session,
        origin,
        turn,
        ..
    } = fixture;
    // The file producer can commit an occurrence before its caller has saved the receipt.
    use aw_control::sources::{FileChange, FileChangeKind, FileChanges};
    let binding = [7; 32];
    let files = SourceCondition::Changes(FileChanges::new("src", [FileChangeKind::Create]));
    let start = std::sync::Barrier::new(2);
    let register = || {
        start.wait();
        store
            .source_job_register_with_status(
                &actor,
                &origin,
                "files",
                &turn,
                &files,
                None,
                Some(&binding),
            )
            .unwrap()
    };
    let ((file, first_created), (other, second_created)) = std::thread::scope(|scope| {
        let first = scope.spawn(register);
        let second = register();
        (first.join().unwrap(), second)
    });
    assert_eq!(file, other);
    assert_ne!(first_created, second_created);
    let stream = file.stream.as_ref().unwrap();
    let changes = [
        FileChange::Create {
            path: "private.rs".into(),
        },
        FileChange::RescanRequired {},
    ];
    // A later filtered item rolls back earlier markers and detail in the same batch.
    let rejected = [
        changes[0].clone(),
        FileChange::Modify {
            path: "hidden".into(),
        },
    ];
    assert!(store
        .append_file_changes(&actor, &origin, &file.job_ref, &binding, &rejected)
        .is_err());
    store
        .events_subscribe(&actor, stream.subject.as_str(), &origin, true)
        .unwrap();
    store
        .append_file_changes(&actor, &origin, &file.job_ref, &binding, &changes)
        .unwrap();
    drop(journal);
    drop(store);
    let store = SessionStore::open(&dir.0).unwrap();
    assert_eq!(
        store
            .source_job_register_with_status(
                &actor,
                &origin,
                "files",
                &turn,
                &files,
                None,
                Some(&binding)
            )
            .unwrap(),
        (file.clone(), false)
    );
    assert_eq!(
        store.host_operation_get(&actor, &origin, "files").unwrap(),
        Some(HostOperationReceipt::SourceRegister(file.clone()))
    );
    let read = || {
        store.host_events_read(
            &actor,
            &origin,
            stream.subject.as_str(),
            EventReadAfter::Checkpoint(stream.after.as_str().into()),
            8,
            0,
        )
    };
    let EventReadOutcome::Page(page) = read().await.unwrap() else {
        panic!("missing file changes")
    };
    let EventReadOutcome::Page(replay) = read().await.unwrap() else {
        panic!("file change replay failed")
    };
    assert_eq!(page.events, replay.events);
    assert_eq!(page.events.len(), changes.len());
    assert!(page.events.iter().all(|e| e.data.is_none()));
    let mut facts: Vec<_> = page
        .events
        .into_iter()
        .map(|e| aw_control::events::EventFact {
            id: e.id,
            subject: stream.subject.clone(),
            event_rev: e.event_rev.into(),
            data: None,
        })
        .collect();
    store
        .project_file_change_details(&actor, &origin, &[1; 32], &mut facts)
        .unwrap();
    assert!(facts.iter().all(|e| e.data.is_none()));
    store
        .project_file_change_details(&actor, &origin, &binding, &mut facts)
        .unwrap();
    assert_eq!(
        facts
            .iter()
            .map(|e| e.data.clone().unwrap())
            .collect::<Vec<_>>(),
        changes
            .clone()
            .map(aw_control::events::EventData::FileChange)
    );
    let delivered = store
        .deliver_current_event_for_test(&origin, stream.subject.as_str(), 8)
        .unwrap();
    assert_eq!(delivered.accepted, changes.len());
    let leaked: u64 = store
        .connection()
        .unwrap()
        .query_row(
            "SELECT count(*) FROM agent_event_inputs WHERE source_ref=?1 AND data_json IS NOT NULL",
            [&file.job_ref],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(leaked, 0);
    store
        .fail_file_source_job(&actor, &origin, &file.job_ref, &binding)
        .unwrap();
    let failed = store
        .source_job_get(&actor, &origin, &file.job_ref)
        .unwrap()
        .unwrap();
    assert_eq!(failed.state, SourceJobState::Failed);
    // The original watch's retained stream is still readable after its driver settles.
    let job = aw_control::SourceJobRef::new(&file.job_ref).unwrap();
    assert!(matches!(
        store.authorize_alarm_observation(&actor, &origin, Some(&job)),
        Err(Error::Denied(_))
    ));
    store
        .cancel_directory_watch(&actor, &origin, &job, "watch-cancel", None, &binding)
        .unwrap();
    assert!(matches!(
        store.cancel_alarm(&actor, &origin, &job, "watch-cancel", None),
        Err(Error::Denied(_))
    ));
    store
        .authorize_file_change_stream(&actor, &origin, &job, &binding)
        .unwrap();
    assert!(store
        .authorize_file_change_stream(&actor, &origin, &job, &[1; 32])
        .is_err());
    assert!(store
        .append_file_changes(&actor, &origin, &file.job_ref, &binding, &changes)
        .is_err());
    store
        .connection()
        .unwrap()
        .execute(
            "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1
         WHERE workspace_id=(SELECT workspace_id FROM sessions WHERE id=?1)",
            [session],
        )
        .unwrap();
    assert!(store
        .authorize_file_change_stream(&actor, &origin, &job, &binding)
        .is_err());
    assert!(matches!(
        store.cancel_directory_watch(&actor, &origin, &job, "old-writer", None, &binding),
        Err(Error::Denied(_))
    ));
    assert!(store
        .host_operation_get(&actor, &origin, "old-writer")
        .unwrap()
        .is_none());
    store
        .project_file_change_details(&actor, &origin, &binding, &mut facts)
        .unwrap();
    assert!(facts.iter().all(|e| e.data.is_none()));
}

#[tokio::test]
async fn directory_watch_delivery_preserves_original_authority_and_recovers_blocked_inputs() {
    use aw_control::{
        events::{EventPattern, SubscribeEventsRequest},
        sources::{FileChange, FileChangeKind, FileChanges},
        AgentRef,
    };
    let fixture = SourceFixture::new();
    let journal = fixture.begin_turn().await;
    let SourceFixture {
        actor,
        origin,
        turn,
        dir,
        store,
        session,
        ..
    } = fixture;
    let binding = [6; 32];
    let watch = store
        .source_job_register(
            &actor,
            &origin,
            "watch",
            &turn,
            &SourceCondition::Changes(FileChanges::new("src", [FileChangeKind::Create])),
            None,
            Some(&binding),
        )
        .unwrap();
    let subject = watch.stream.as_ref().unwrap().subject.as_str();
    let mut req = SubscribeEventsRequest {
        recipient_ref: AgentRef::new(&origin).unwrap(),
        subject: EventPattern::parse_absolute(subject).unwrap(),
        enabled: true,
        once: true,
    };
    // The same arguments cannot transfer an existing receipt or active rule between schedulers.
    let ordinary = store
        .host_events_subscribe(&actor, &origin, "ordinary", &req)
        .unwrap();
    assert!(matches!(
        store.subscribe_directory_watch(&actor, &origin, "ordinary", &req, &binding),
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        store
            .host_operation_get(&actor, &origin, "ordinary")
            .unwrap(),
        Some(HostOperationReceipt::EventsSubscribe(ordinary))
    );
    assert!(matches!(
        store.subscribe_directory_watch(&actor, &origin, "collision", &req, &binding),
        Err(Error::Conflict(_))
    ));
    assert!(store
        .host_operation_get(&actor, &origin, "collision")
        .unwrap()
        .is_none());
    store
        .events_subscribe(&actor, subject, &origin, false)
        .unwrap();
    let once = store
        .subscribe_directory_watch(&actor, &origin, "once", &req, &binding)
        .unwrap();
    assert!(matches!(
        store.events_subscribe(&actor, subject, &origin, true),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        store.deliver_current_event_for_test(&origin, subject, 32),
        Err(Error::Denied(_))
    ));
    let batch = [
        FileChange::Create { path: "one".into() },
        FileChange::Create { path: "two".into() },
    ];
    let inputs = |store: &SessionStore| -> usize {
        store.connection().unwrap().query_row(
            "SELECT count(*) FROM agent_event_inputs WHERE source_ref=?1 AND recipient_ref=?2 AND data_json IS NULL",
            params![watch.job_ref, origin], |r| r.get(0),
        ).unwrap()
    };
    store
        .append_file_changes(&actor, &origin, &watch.job_ref, &binding, &batch)
        .unwrap();
    assert_eq!(inputs(&store), 1); // Fulfilled atomically with this batch.
    assert!(store
        .event_wake_rules(&actor, &origin, None, 8)
        .unwrap()
        .is_empty());
    req.once = false;
    let rearmed = store
        .subscribe_directory_watch(&actor, &origin, "standing", &req, &binding)
        .unwrap();
    assert!(rearmed.generation > once.generation);
    // A quiet watch advances past unrelated Events so retention can release them.
    let progress = || {
        store.connection().unwrap().query_row(
        "SELECT scan_position FROM event_subscriptions_current WHERE recipient_ref=?1 AND subject=?2",
        params![origin, subject], |r| r.get::<_, u64>(0),
    ).unwrap()
    };
    let before = progress();
    store
        .host_events_publish(
            &actor,
            &origin,
            "unrelated",
            &aw_control::events::PublishEventRequest {
                subject: aw_control::events::EventSubject::from_resource_ref(&origin, "#unrelated")
                    .unwrap(),
            },
        )
        .unwrap();
    assert!(!store
        .reconcile_directory_watch_delivery(&actor, &origin, &watch.job_ref, &binding)
        .unwrap());
    assert!(progress() > before);
    assert_eq!(inputs(&store), 1);

    // Losing delivery after publication preserves complete replay and original scan progress.
    let publish_blocked = |store: &SessionStore| {
        store
            .connection()
            .unwrap()
            .execute_batch(
                "CREATE TEMP TRIGGER interrupt_watch_input BEFORE INSERT ON agent_event_inputs
             WHEN EXISTS(SELECT 1 FROM agent_event_inputs WHERE recipient_ref=NEW.recipient_ref
                 AND subscription_subject=NEW.subscription_subject
                 AND subscription_generation=NEW.subscription_generation)
             BEGIN SELECT RAISE(ABORT,'interrupted second input'); END;",
            )
            .unwrap();
        store
            .append_file_changes(&actor, &origin, &watch.job_ref, &binding, &batch)
            .unwrap();
        store
            .connection()
            .unwrap()
            .execute_batch("DROP TRIGGER interrupt_watch_input")
            .unwrap();
    };
    publish_blocked(&store);
    assert_eq!(inputs(&store), 1);
    drop(journal);
    drop(store);
    let store = SessionStore::open(&dir.0).unwrap();
    assert!(matches!(
        store.reconcile_directory_watch_delivery(&actor, &origin, &watch.job_ref, &[2; 32]),
        Err(Error::Denied(_))
    ));
    store
        .reconcile_directory_watch_delivery(&actor, &origin, &watch.job_ref, &binding)
        .unwrap();
    assert_eq!(inputs(&store), 3);
    store
        .reconcile_directory_watch_delivery(&actor, &origin, &watch.job_ref, &binding)
        .unwrap();
    assert_eq!(inputs(&store), 3);

    // The retained batch is not authority to create new Inputs after withdrawal.
    publish_blocked(&store);
    let workspace = store.session(&actor, &session).unwrap().workspace_id;
    store.archive_workspace(&actor, None, &workspace).unwrap();
    assert!(matches!(
        store.reconcile_directory_watch_delivery(&actor, &origin, &watch.job_ref, &binding),
        Err(Error::Denied(_))
    ));
    assert_eq!(inputs(&store), 3);
    assert_eq!(
        store
            .subscribe_directory_watch(&actor, &origin, "standing", &req, &binding)
            .unwrap(),
        rearmed
    );
    req.enabled = false;
    store
        .subscribe_directory_watch(&actor, &origin, "disable", &req, &binding)
        .unwrap();
    req.enabled = true;
    assert!(matches!(
        store.subscribe_directory_watch(&actor, &origin, "enable", &req, &binding),
        Err(Error::Denied(_))
    ));

    store
        .connection()
        .unwrap()
        .execute(
            "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1
         WHERE workspace_id=(SELECT workspace_id FROM sessions WHERE id=?1)",
            [session],
        )
        .unwrap();
    assert!(matches!(
        store.reconcile_directory_watch_delivery(&actor, &origin, &watch.job_ref, &binding),
        Err(Error::Denied(_))
    ));
    req.enabled = false;
    assert!(matches!(
        store.subscribe_directory_watch(&actor, &origin, "new-writer", &req, &binding),
        Err(Error::Denied(_))
    ));
    assert!(store
        .host_operation_get(&actor, &origin, "new-writer")
        .unwrap()
        .is_none());
    assert_eq!(
        store
            .host_operation_get(&actor, &origin, "standing")
            .unwrap(),
        Some(HostOperationReceipt::EventsSubscribe(rearmed))
    );
}

#[test]
fn continuous_source_schema_preserves_existing_registrations_and_cancellations() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
         CREATE TABLE sessions(id TEXT PRIMARY KEY);
         CREATE TABLE branches(id TEXT PRIMARY KEY);
         CREATE TABLE commit_log(event_id TEXT PRIMARY KEY);
         INSERT INTO sessions VALUES('s');
         INSERT INTO branches VALUES('b');",
    )
    .unwrap();
    db.execute_batch(include_str!(
        "../../../migrations/074_durable_source_jobs.sql"
    ))
    .unwrap();
    db.execute_batch(
        r#"INSERT INTO durable_source_jobs VALUES(
              'job','turn','origin','s','b',1,'caller','key','{"kind":"clock_at","unix_ms":"0"}',
              0,NULL,zeroblob(32),1,NULL,'cancelled',2);
           INSERT INTO durable_source_cancellations VALUES('cancel','job');"#,
    )
    .unwrap();
    let tx = db.transaction().unwrap();
    tx.execute_batch(include_str!(
        "../../../migrations/076_continuous_file_sources.sql"
    ))
    .unwrap();
    tx.commit().unwrap();
    let row: (String, String, Option<String>) = db
        .query_row(
            "SELECT j.create_request,j.state,j.start_checkpoint FROM durable_source_jobs j
         JOIN durable_source_cancellations c USING(job_ref) WHERE c.request_id='cancel'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(row, ("key".into(), "cancelled".into(), None));
    let clean: bool = db
        .query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(clean);
}

#[cfg(target_os = "linux")]
#[test]
fn source_state_directory_exclusion_survives_rename_and_replacement() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = Temp(std::env::temp_dir().join(crate::id("aw-source-state").unwrap()));
    aw_platform::ensure_private_dir(&dir.0).unwrap();
    let path = dir.0.join("state");
    aw_platform::ensure_private_dir(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o300)).unwrap();
    let initial = aw_platform::pin_private_directory(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    let store = SessionStore::open(&path).unwrap();
    let original = initial.metadata().unwrap();
    std::fs::rename(&path, dir.0.join("relocated")).unwrap();
    aw_platform::ensure_private_dir(&path).unwrap();
    let pinned = store
        .source_state_directory()
        .unwrap()
        .unwrap()
        .metadata()
        .unwrap();
    assert_eq!(
        (pinned.dev(), pinned.ino()),
        (original.dev(), original.ino())
    );
    assert_ne!(pinned.ino(), std::fs::metadata(path).unwrap().ino());
    assert!(SessionStore::in_memory()
        .unwrap()
        .source_state_directory()
        .unwrap()
        .is_none());
}
