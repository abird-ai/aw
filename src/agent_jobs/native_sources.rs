//! One continuously driven reactor for a live original owner's native conditions.
use super::*;
use tokio::runtime::Handle;

#[derive(Default)]
pub(super) struct NativeSources {
    reactor: Mutex<Option<Reactor>>,
    clock: Mutex<Option<ClockOwner>>,
}

struct Reactor {
    handle: Handle,
    // Dropping the sender shuts down the reactor and its pending file and clock tasks.
    _shutdown: tokio::sync::oneshot::Sender<()>,
}

impl NativeSources {
    pub(super) fn driver(&self) -> Result<Handle> {
        let mut driver = self
            .reactor
            .lock()
            .map_err(|_| Error::Storage("native source reactor poisoned"))?;
        if let Some(driver) = driver.as_ref() {
            return Ok(driver.handle.clone());
        }
        let (ready, started) = std::sync::mpsc::sync_channel(1);
        let (shutdown, closed) = tokio::sync::oneshot::channel();
        // Stdio can be blocked reading its next frame and need not own a Tokio context.
        std::thread::Builder::new()
            .name("aw-sources".into())
            .spawn(move || {
                match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => {
                        if ready.send(Ok(runtime.handle().clone())).is_ok() {
                            let _ = runtime.block_on(closed);
                        }
                    }
                    Err(err) => {
                        let _ = ready.send(Err(err));
                    }
                }
            })?;
        let handle = started
            .recv()
            .map_err(|_| Error::Storage("native source reactor startup failed"))??;
        *driver = Some(Reactor {
            handle: handle.clone(),
            _shutdown: shutdown,
        });
        Ok(handle)
    }

    pub(super) fn clock_attached(&self) -> bool {
        self.clock.lock().is_ok_and(|slot| slot.is_some())
    }

    pub(super) fn install_clock(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        origin: &str,
        writer_epoch: u64,
    ) -> Result<()> {
        let mut slot = self
            .clock
            .lock()
            .map_err(|_| Error::Storage("stdio clock registry poisoned"))?;
        if slot.is_some() {
            return Ok(());
        }
        let mut owner = ClockOwner {
            pump: Arc::new(StdioClock {
                writer_epoch,
                active: Mutex::new(true),
                changed: Default::default(),
            }),
            running: false,
        };
        // Foreground owners without pending or newly requested timers need no reactor.
        match store.source_clock_delay(actor, origin) {
            Ok(Some(_)) => owner.start(self, store, actor, origin)?,
            Ok(None) => {}
            Err(Error::Denied(_)) => return Ok(()),
            Err(error) => return Err(error),
        }
        *slot = Some(owner);
        Ok(())
    }

    pub(super) fn change_clock<T>(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        origin: &str,
        start_timer: bool,
        change: impl FnOnce() -> Result<(T, bool)>,
    ) -> Result<T> {
        let mut slot = self
            .clock
            .lock()
            .map_err(|_| Error::Storage("stdio clock registry poisoned"))?;
        let owner = slot.as_mut().ok_or(Error::Denied(
            "clock source needs an installed owner driver",
        ))?;
        // The registry guard serializes acceptance against retiring this exact host.
        // Ensure reactor availability before admission. Only a fresh timer may start
        // the pump or move a deadline; replay recovers the registration alone.
        if start_timer && !owner.running {
            self.driver()?;
        }
        let (result, registered) = change()?;
        if registered {
            owner.start(self, store, actor, origin)?;
            owner.pump.changed.notify_one();
        }
        Ok(result)
    }

    pub(super) fn retire_clock(&self) {
        if let Some(clock) = self.clock.lock().unwrap_or_else(|p| p.into_inner()).take() {
            *clock.pump.active.lock().unwrap_or_else(|p| p.into_inner()) = false;
            clock.pump.changed.notify_one();
        }
    }
}

struct ClockOwner {
    pump: Arc<StdioClock>,
    running: bool,
}

impl ClockOwner {
    fn start(
        &mut self,
        sources: &NativeSources,
        store: &SessionStore,
        actor: &PrincipalId,
        origin: &str,
    ) -> Result<()> {
        if !self.running {
            sources.driver()?.spawn(self.pump.clone().run(
                store.clone(),
                actor.clone(),
                origin.to_owned(),
            ));
            self.running = true;
        }
        Ok(())
    }
}

struct StdioClock {
    writer_epoch: u64,
    active: Mutex<bool>,
    changed: tokio::sync::Notify,
}

impl StdioClock {
    async fn run(self: Arc<Self>, store: SessionStore, actor: PrincipalId, origin: String) {
        let recovery = Duration::from_secs(30);
        loop {
            let delay = {
                let Ok(active) = self.active.lock() else {
                    return;
                };
                if !*active {
                    return;
                }
                match store.source_clock_delay(&actor, &origin) {
                    Ok(Some(delay)) if delay.is_zero() => {
                        match store.source_jobs_tick(
                            &actor,
                            aw_store::AgentStateOrigin::new(&origin, Some(self.writer_epoch)),
                            64,
                        ) {
                            Ok(count) if count > 0 => Duration::from_millis(1),
                            _ => Duration::from_secs(1),
                        }
                    }
                    Ok(Some(delay)) => delay.min(recovery),
                    _ => recovery,
                }
            };
            tokio::select! {
                _ = tokio::time::sleep(delay) => {},
                _ = self.changed.notified() => {},
            }
        }
    }
}
