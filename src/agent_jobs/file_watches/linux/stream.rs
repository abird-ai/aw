//! A durable directory stream owns its kernel queue. Discontinuities become
//! facts only after replacement coverage is armed, so consumers can reconcile.
use super::*;
use aw_control::sources::FileChange;
use std::os::fd::AsFd;

pub(super) async fn drive(
    store: SessionStore,
    host: AgentListHost,
    job: aw_store::SourceJob,
    pending: PendingWatch,
) {
    let layout = Arc::new(pending.layout);
    let mut initial = pending.initial.map(|native| WatchedDirectory {
        native,
        layout: layout.clone(),
    });
    let Ok(caller) = PrincipalId::new(&job.created_by) else {
        return;
    };
    let (Some(binding), SourceCondition::Changes(ref watch)) = (job.source_binding, &job.condition)
    else {
        return;
    };
    let origin = host.binding().canonical_ref();
    loop {
        let result = run(
            &store,
            &host,
            &caller,
            &job.job_ref,
            (&binding, watch),
            &layout,
            initial.take(),
        )
        .await;
        match result {
            Ok(()) => return,
            // A detached worker must leave recovery to the next owner.
            Err(_) if matches!(host.with_file_owner(|| Ok(())), Err(Error::Denied(_))) => return,
            Err(err) if permanent(&err) => {
                if host
                    .with_file_owner(|| {
                        store.fail_file_source_job(&caller, origin, &job.job_ref, &binding)
                    })
                    .is_ok()
                {
                    let _ = host.notify_file_events().await;
                    return;
                }
            }
            Err(_) => {}
        }
        // If persisting a consumed kernel record failed, a new queue and a gap
        // marker bound the uncertainty. The next attempt first checks terminal state.
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

// Kernel queue first, layout pin last. Both move through the blocking lane
// and its return slot, which may outlive the observing task.
struct WatchedDirectory {
    native: DirectoryWatch,
    layout: Arc<SandboxLayoutUse>,
}

async fn open(
    grant: Arc<FileWatchGrant>,
    watch: Arc<FileChanges>,
    layout: Arc<SandboxLayoutUse>,
) -> Result<WatchedDirectory> {
    tokio::task::spawn_blocking(move || {
        let native = grant.arm_changes(&watch)?;
        Ok(WatchedDirectory { native, layout })
    })
    .await
    .map_err(|_| Error::Storage("file watcher did not finish arming"))?
}

async fn run(
    store: &SessionStore,
    host: &AgentListHost,
    caller: &PrincipalId,
    reference: &str,
    (binding, watch): (&[u8; 32], &FileChanges),
    layout: &Arc<SandboxLayoutUse>,
    initial: Option<WatchedDirectory>,
) -> Result<()> {
    let origin = host.binding().canonical_ref();
    let waiting = || -> Result<bool> {
        Ok(store
            .source_job_get(caller, origin, reference)?
            .is_some_and(|job| job.state == aw_store::SourceJobState::Waiting))
    };
    if !waiting()? {
        return Ok(());
    }
    let grant = Arc::new(current_grant(store, host, caller)?);
    if grant.digest() != binding {
        return Err(Error::Denied("file source grant changed"));
    }
    let publish = |changes: &[FileChange]| {
        grant.with_authority(|| {
            store.append_file_changes_with_delivery(caller, origin, reference, binding, changes)
        })
    };
    let watch = Arc::new(watch.clone());
    let mut native = if let Some(native) = initial {
        native
    } else {
        let restored = open(grant.clone(), watch.clone(), layout.clone()).await?;
        publish(&[FileChange::RescanRequired {}])?;
        let _ = host.notify_file_events().await;
        restored
    };
    let mut io = AsyncFd::new(native.native.as_fd().try_clone_to_owned()?)?;
    // Recover a blocked or interrupted scan without waiting for another file mutation.
    // Between bounded windows give the kernel queue a chance to publish fresh facts.
    let period = Duration::from_secs(30);
    let mut maintenance = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    maintenance.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut reconcile = true;
    loop {
        let more = reconcile
            && grant
                .with_authority(|| {
                    store.reconcile_directory_watch_delivery(caller, origin, reference, binding)
                })
                .unwrap_or(false);
        let mut ready = tokio::select! {
            biased;
            _ = maintenance.tick() => {
                if !waiting()? {
                    return Ok(());
                }
                if current_grant(store, host, caller)?.digest() != binding {
                    return Err(Error::Denied("file source grant changed"));
                }
                reconcile = true;
                continue;
            }
            ready = io.readable() => ready?,
            _ = tokio::task::yield_now(), if more => {
                reconcile = true;
                continue;
            }
        };
        reconcile = more;
        let reader = grant.clone();
        let filter = watch.clone();
        let (returned, batch) = tokio::task::spawn_blocking(move || {
            let batch = reader.read_changes(&filter, &mut native.native);
            (native, batch)
        })
        .await
        .map_err(|_| Error::Storage("file watcher failed reading its queue"))?;
        native = returned;
        let (changes, rearm) = match batch {
            Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                ready.clear_ready();
                continue;
            }
            other => other?,
        };
        drop(ready);
        if !waiting()? {
            return Ok(());
        }
        if rearm {
            native = open(grant.clone(), watch.clone(), native.layout.clone()).await?;
            io = AsyncFd::new(native.native.as_fd().try_clone_to_owned()?)?;
        }
        if !changes.is_empty() {
            reconcile |= publish(&changes)?;
            let _ = host.notify_file_events().await;
        }
        tokio::task::yield_now().await;
    }
}
