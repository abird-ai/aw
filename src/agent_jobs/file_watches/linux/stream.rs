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
    let (Some(binding), SourceCondition::Changes(watch)) = (job.source_binding, job.condition)
    else {
        return;
    };
    let source = Arc::new(DirectorySource {
        store,
        host,
        caller,
        reference: job.job_ref,
        binding,
        watch,
    });
    loop {
        match run(&source, &layout, initial.take()).await {
            Ok(()) => return,
            // A detached worker must leave recovery to the next owner.
            Err(_)
                if matches!(
                    source.host.with_file_owner(|| Ok(())),
                    Err(Error::Denied(_))
                ) =>
            {
                return
            }
            Err(err) if permanent(&err) => {
                let DirectorySource {
                    store,
                    host,
                    caller,
                    reference,
                    binding,
                    ..
                } = source.as_ref();
                if retire_failed(store, host, caller, reference, binding).await {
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

struct DirectorySource {
    store: SessionStore,
    host: AgentListHost,
    caller: PrincipalId,
    reference: String,
    binding: [u8; 32],
    watch: FileChanges,
}

impl DirectorySource {
    fn waiting(&self) -> Result<bool> {
        self.store.file_source_waiting(
            &self.caller,
            self.host.binding().canonical_ref(),
            &self.reference,
            &self.binding,
        )
    }

    // Check the original registration after the blocking pool wait, not
    // before it. The Store lock is gone before touching the kernel queue.
    async fn while_waiting<T: Send + 'static>(
        self: &Arc<Self>,
        operation: impl FnOnce(&FileChanges) -> Result<T> + Send + 'static,
    ) -> Result<Option<T>> {
        let source = self.clone();
        tokio::task::spawn_blocking(move || {
            if !source.waiting()? {
                return Ok(None);
            }
            operation(&source.watch).map(Some)
        })
        .await
        .map_err(|_| Error::Storage("directory watch worker did not finish"))?
    }
}

async fn run(
    source: &Arc<DirectorySource>,
    layout: &Arc<SandboxLayoutUse>,
    initial: Option<WatchedDirectory>,
) -> Result<()> {
    let DirectorySource {
        store,
        host,
        caller,
        reference,
        binding,
        ..
    } = source.as_ref();
    let origin = host.binding().canonical_ref();
    if !source.waiting()? {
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
    let open = |layout| {
        let reader = grant.clone();
        source.while_waiting(move |watch| {
            let native = reader.arm_changes(watch)?;
            Ok(WatchedDirectory { native, layout })
        })
    };
    let mut native = if let Some(native) = initial {
        native
    } else {
        let Some(restored) = open(layout.clone()).await? else {
            return Ok(());
        };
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
                if !source.waiting()? {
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
        let Some((returned, batch)) = source
            .while_waiting(move |watch| {
                let batch = reader.read_changes(watch, &mut native.native);
                Ok((native, batch))
            })
            .await?
        else {
            return Ok(());
        };
        native = returned;
        let (changes, rearm) = match batch {
            Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                ready.clear_ready();
                continue;
            }
            other => other?,
        };
        drop(ready);
        if rearm {
            let Some(reopened) = open(native.layout.clone()).await? else {
                return Ok(());
            };
            native = reopened;
            io = AsyncFd::new(native.native.as_fd().try_clone_to_owned()?)?;
        }
        if !changes.is_empty() {
            reconcile |= publish(&changes)?;
            let _ = host.notify_file_events().await;
        }
        tokio::task::yield_now().await;
    }
}
