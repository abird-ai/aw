//! Native file conditions use the same durable source Job as clock alarms.
use super::*;
use aw_control::sources::{FileChanges, FileWatch, SourceCondition, SourceJobRegistration};

impl Router {
    pub fn file_watch_available(&self, caller: &PrincipalId, origin: &str) -> bool {
        #[cfg(target_os = "linux")]
        {
            let Ok(live) = self.live_owner(origin) else {
                return false;
            };
            let Some(host) = &live.list_host else {
                return false;
            };
            linux::current_grant(&self.store, host, caller)
                .is_ok_and(|grant| live.file_watches.supported(&self.store, host, &grant))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (caller, origin);
            false
        }
    }

    pub(crate) fn with_file_event_binding(
        &self,
        caller: &PrincipalId,
        origin: &str,
        read: &mut dyn FnMut(&[u8; 32]) -> Result<()>,
    ) -> Result<bool> {
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (caller, origin, read);
            Ok(false)
        }
        #[cfg(target_os = "linux")]
        {
            let Some(host) = self
                .live_owner_optional(origin)?
                .and_then(|live| live.list_host)
            else {
                return Ok(false);
            };
            let mut entered = false;
            match linux::current_grant(&self.store, &host, caller).and_then(|grant| {
                grant.with_authority(|| {
                    entered = true;
                    read(grant.digest())
                })
            }) {
                Ok(()) => Ok(true),
                Err(Error::Denied(_)) if !entered => Ok(false),
                Err(err) => Err(err),
            }
        }
    }

    pub fn register_file_changes(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        parent: &str,
        watch: &FileChanges,
        wake_authority: Option<&str>,
    ) -> Result<SourceJobRegistration> {
        watch
            .validate()
            .map_err(|_| Error::Denied("invalid directory watch"))?;
        self.register_file_source(
            &self.live_owner(origin)?,
            caller,
            origin,
            key,
            parent,
            &SourceCondition::Changes(watch.clone()),
            wake_authority.map(|wake| aw_store::EventWake::Existing(wake.into())),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_file_watch(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        parent: &str,
        watch: &FileWatch,
        wake_authority: Option<&str>,
    ) -> Result<SourceJobRegistration> {
        watch
            .validate()
            .map_err(|_| Error::Denied("invalid scoped file watch"))?;
        self.register_file_source(
            &self.live_owner(origin)?,
            caller,
            origin,
            key,
            parent,
            &SourceCondition::File(watch.clone()),
            wake_authority.map(|wake| aw_store::EventWake::Existing(wake.into())),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn register_file_source(
        &self,
        live: &LiveOwner,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        parent: &str,
        condition: &SourceCondition,
        wake_authority: Option<aw_store::EventWake>,
    ) -> Result<SourceJobRegistration> {
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (live, caller, origin, key, parent, condition, wake_authority);
            Err(Error::Denied("native filesystem notifications unavailable"))
        }
        #[cfg(target_os = "linux")]
        {
            let host = live
                .list_host
                .as_ref()
                .ok_or(Error::Denied("file source host unavailable"))?;
            let grant = linux::current_grant(&self.store, host, caller)?;
            // Check kernel support and path access before accepting new work.
            // A lost receipt is recovered even when its old path has since changed.
            let pending = if self
                .store
                .host_operation_get(caller, origin, key)?
                .is_none()
            {
                let layout = linux::hold_layout(&self.store, host)?;
                let initial = match condition {
                    SourceCondition::File(watch) => {
                        grant.arm(watch)?;
                        grant.satisfied(watch)?;
                        None
                    }
                    SourceCondition::Changes(watch) => Some(grant.arm_changes(watch)?),
                    SourceCondition::Alarm { .. } => {
                        return Err(Error::Protocol("unexpected alarm in file driver"))
                    }
                };
                Some(linux::PendingWatch::new(initial, layout))
            } else {
                None
            };
            let handle = live.native_sources.driver()?;
            let (registered, created) = grant.with_authority(|| {
                self.store.host_source_job_register(
                    caller,
                    live.source_origin(origin),
                    key,
                    parent,
                    condition,
                    wake_authority,
                    Some(grant.digest()),
                )
            })?;
            // Reattachment, not replay, owns recovery of an existing monitor.
            if created {
                let row = self
                    .store
                    .source_job_get(caller, origin, &registered.job_ref)?
                    .ok_or(Error::Storage("registered file source is missing"))?;
                if row.state == aw_store::SourceJobState::Waiting {
                    live.file_watches
                        .start(&handle, &self.store, host, row, pending)?;
                }
            }
            Ok(registered)
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) use linux::FileWatchWorkers;

#[cfg(target_os = "linux")]
mod linux {
    mod stream;
    use super::*;
    use aw_platform::scoped_fs::DirectoryWatch;
    use aw_store::SandboxLayoutUse;
    use aw_tools_adapter::job_runtime::FileWatchGrant;
    use tokio::{io::unix::AsyncFd, runtime::Handle, task::JoinHandle};

    pub(super) struct PendingWatch {
        initial: Option<DirectoryWatch>,
        layout: SandboxLayoutUse,
    }

    impl PendingWatch {
        pub(super) fn new(initial: Option<DirectoryWatch>, layout: SandboxLayoutUse) -> Self {
            Self { initial, layout }
        }
    }

    #[derive(Default)]
    pub(in crate::agent_jobs) struct FileWatchWorkers {
        tasks: Mutex<HashMap<String, JoinHandle<()>>>,
        kernel: std::sync::OnceLock<()>,
    }

    impl Drop for FileWatchWorkers {
        fn drop(&mut self) {
            let jobs = self.tasks.get_mut().unwrap_or_else(|err| err.into_inner());
            for (_, task) in jobs.drain() {
                task.abort();
            }
        }
    }

    impl FileWatchWorkers {
        fn retire(&self, reference: &str) {
            let mut tasks = self.tasks.lock().unwrap_or_else(|err| err.into_inner());
            if let Some(task) = tasks.remove(reference) {
                task.abort();
            }
        }

        pub(super) fn supported(
            &self,
            store: &SessionStore,
            host: &AgentListHost,
            grant: &FileWatchGrant,
        ) -> bool {
            let Ok(_layout) = hold_layout(store, host) else {
                return false;
            };
            if self.kernel.get().is_some() {
                return true;
            }
            if grant.probe().is_err() {
                return false;
            }
            let _ = self.kernel.set(());
            true
        }

        pub(super) fn start(
            &self,
            handle: &Handle,
            store: &SessionStore,
            host: &AgentListHost,
            job: aw_store::SourceJob,
            pending: Option<PendingWatch>,
        ) -> Result<()> {
            let mut tasks = self
                .tasks
                .lock()
                .map_err(|_| Error::Storage("file source worker registry poisoned"))?;
            tasks.retain(|_, task| !task.is_finished());
            if !tasks.contains_key(&job.job_ref) {
                let reference = job.job_ref.clone();
                let store = store.clone();
                let host = host.clone();
                let pending = match pending {
                    Some(pending) => pending,
                    None => PendingWatch::new(None, hold_layout(&store, &host)?),
                };
                let task = match job.condition {
                    SourceCondition::Changes(_) => {
                        handle.spawn(stream::drive(store, host, job, pending))
                    }
                    _ => handle.spawn(drive(store, host, job, pending.layout)),
                };
                tasks.insert(reference, task);
            }
            Ok(())
        }
    }

    impl Router {
        pub(crate) fn cancel_directory_watch(
            &self,
            store: &SessionStore,
            context: aw_host::CallContext<'_>,
            key: &aw_control::OperationKey,
            job: &aw_control::SourceJobRef,
            revision: Option<u64>,
        ) -> Result<aw_control::CancelReceipt> {
            let caller = context.caller();
            let origin = context.current_agent_ref();
            let live = self.source_owner(store, context)?;
            let host = live
                .list_host
                .as_ref()
                .ok_or(Error::Denied("file source host unavailable"))?;
            let grant = current_grant(store, host, caller)?;
            let receipt = grant.with_authority(|| {
                store.cancel_directory_watch(
                    caller,
                    live.source_origin(origin),
                    job,
                    key.as_str(),
                    revision,
                    grant.digest(),
                )
            })?;
            // The durable transition already prevents publication. Drop just its native
            // worker, including an idle inotify queue, without waiting for more activity.
            live.file_watches.retire(job.as_str());
            Ok(receipt)
        }

        pub(in crate::agent_jobs) fn restore_file_watches(&self, origin: &str, live: &LiveOwner) {
            let Some(host) = &live.list_host else {
                return;
            };
            let mut after = None;
            loop {
                let page = match self.store.pending_file_source_jobs(
                    &self.actor,
                    live.source_origin(origin),
                    after.as_deref(),
                    32,
                ) {
                    Ok(page) => page,
                    Err(_) => return,
                };
                let more = page.len() == 32;
                after = page.last().map(|job| job.job_ref.clone());
                if page.is_empty() {
                    return;
                }
                let Ok(handle) = live.native_sources.driver() else {
                    return;
                };
                for job in page {
                    let _ = live
                        .file_watches
                        .start(&handle, &self.store, host, job, None);
                }
                if !more {
                    return;
                }
            }
        }
    }

    pub(super) fn hold_layout(
        store: &SessionStore,
        host: &AgentListHost,
    ) -> Result<SandboxLayoutUse> {
        host.with_file_layout(|binding, root| store.hold_native_sandbox_layout(binding, root))
    }

    pub(super) fn current_grant(
        store: &SessionStore,
        host: &AgentListHost,
        caller: &PrincipalId,
    ) -> Result<FileWatchGrant> {
        let access = store.authorize_agent_access_ref(
            caller,
            host.binding().canonical_ref(),
            aw_store::SessionParticipationAction::Control,
        )?;
        host.file_watch_grant(
            caller,
            &access.access_generation,
            store.source_state_directory()?,
        )
    }

    fn permanent(error: &Error) -> bool {
        match error {
            Error::Denied(_) | Error::Limit(_) | Error::Protocol(_) => true,
            Error::Io(error) => !matches!(
                error.kind(),
                std::io::ErrorKind::Interrupted
                    | std::io::ErrorKind::WouldBlock
                    | std::io::ErrorKind::OutOfMemory
                    | std::io::ErrorKind::TimedOut
            ),
            _ => false,
        }
    }

    enum FileProgress {
        Waiting(AsyncFd<std::fs::File>),
        Settled,
        Stop,
    }

    async fn drive(
        store: SessionStore,
        host: AgentListHost,
        job: aw_store::SourceJob,
        _layout: SandboxLayoutUse,
    ) {
        let Ok(caller) = PrincipalId::new(&job.created_by) else {
            return;
        };
        let (Some(binding), aw_store::SourceCondition::File(ref watch)) =
            (job.source_binding, &job.condition)
        else {
            return;
        };
        let origin = host.binding().canonical_ref();
        loop {
            // Periodic reconciliation also releases cancelled Jobs and recovers from
            // resource pressure, mount changes or dropped filesystem notifications.
            let attempt = (|| -> Result<FileProgress> {
                let Some(current) = store.source_job_get(&caller, origin, &job.job_ref)? else {
                    return Ok(FileProgress::Stop);
                };
                if current.state != aw_store::SourceJobState::Waiting {
                    return Ok(FileProgress::Stop);
                }
                let grant = current_grant(&store, &host, &caller)?;
                if grant.digest() != &binding {
                    return Err(Error::Denied("file source grant changed"));
                }
                // Arm first, then test. An intervening change already marks the fd readable.
                let hint = AsyncFd::new(grant.arm(watch)?)?;
                if grant.satisfied(watch)? {
                    grant.with_authority(|| {
                        store.complete_file_source_job(&caller, origin, &job.job_ref, &binding)
                    })?;
                    return Ok(FileProgress::Settled);
                }
                Ok(FileProgress::Waiting(hint))
            })();
            match attempt {
                Ok(FileProgress::Stop) => return,
                Ok(FileProgress::Settled) => {
                    let _ = host.notify_file_events().await;
                    return;
                }
                Ok(FileProgress::Waiting(hint)) => {
                    let _ = tokio::time::timeout(Duration::from_secs(60), hint.readable()).await;
                }
                Err(_) if matches!(host.with_file_owner(|| Ok(())), Err(Error::Denied(_))) => {
                    return
                }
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
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
                Err(_) => tokio::time::sleep(Duration::from_secs(5)).await,
            }
        }
    }
}
