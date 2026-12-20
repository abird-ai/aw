//! Ambient roots are fixed at configuration; each worker retains its own
//! optional Store layout pin through the actual blocking operation.

use crate::agent_jobs::{AgentJobRouterSlot, NativeWorkerAdmission, RoutedHandoff};
use aw_agent_core::{
    tool::{CapturedToolGrant, ToolBindingAuthority, WeakToolBindingAuthority},
    Error, Result, ToolContext,
};
use aw_platform::scoped_fs::Root;
use aw_tools::filesystem::schema::Tool;
use std::{
    ops::Deref,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
pub(crate) struct AmbientRoot {
    root: Arc<Root>,
    route: Option<Arc<Route>>,
    direct: Option<(WeakToolBindingAuthority, Tool)>,
}

struct Route {
    path: Option<PathBuf>,
    jobs: Arc<AgentJobRouterSlot>,
}

impl AmbientRoot {
    pub(crate) fn new(
        root: Arc<Root>,
        path: Option<PathBuf>,
        jobs: Arc<AgentJobRouterSlot>,
    ) -> Self {
        Self {
            root,
            route: Some(Arc::new(Route { path, jobs })),
            direct: None,
        }
    }

    /// The registry owns the Tool. Keep only a weak issuer until invocation.
    pub(crate) fn for_tool(mut self, authority: &ToolBindingAuthority, tool: Tool) -> Self {
        self.direct = Some((authority.downgrade(), tool));
        self
    }

    pub(crate) fn hold_layout(&self, ctx: &ToolContext) -> Result<Option<Box<dyn Send>>> {
        match &self.route {
            Some(route) => route
                .jobs
                .hold_native_tool_layout(ctx, route.path.as_deref()),
            None => Ok(None),
        }
    }

    pub(crate) fn worker(&self, ctx: &ToolContext) -> Result<DirectWorker> {
        let grant = if let Some((issuer, tool)) = &self.direct {
            let authority = issuer.upgrade()?;
            let grant = CapturedToolGrant::capture(&authority, &ctx.actor, tool.name())?;
            let binding = grant.binding();
            if binding.source != ctx.source
                || binding.effect != ctx.effect
                || binding.execution_site != ctx.execution_site
                || binding.claim_route.is_some()
            {
                return Err(Error::Denied("native worker differs from its Tool binding"));
            }
            Some((authority, grant))
        } else {
            None
        };
        let worker = self.worker_with(|route| {
            route
                .jobs
                .with_native_tool_root(route.path.as_deref(), |epoch, router, path| {
                    Ok(RoutedHandoff {
                        slot: route.jobs.clone(),
                        epoch,
                        router: router.clone(),
                        admission: router.prepare_native_tool_worker(ctx, path)?,
                    })
                })
        })?;
        Ok(DirectWorker { worker, grant })
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn configured_path(&self) -> Option<&Path> {
        self.route.as_ref().and_then(|route| route.path.as_deref())
    }

    pub(crate) fn finite_worker(
        &self,
        hold: impl FnOnce(Option<&Path>) -> Result<Option<RoutedHandoff<NativeWorkerAdmission>>>,
    ) -> Result<AmbientWorker> {
        self.worker_with(|route| hold(route.path.as_deref()))
    }

    fn worker_with(
        &self,
        hold: impl FnOnce(&Route) -> Result<Option<RoutedHandoff<NativeWorkerAdmission>>>,
    ) -> Result<AmbientWorker> {
        let layout = match &self.route {
            Some(route) => hold(route)?,
            None => None,
        };
        Ok(AmbientWorker {
            root: self.root.clone(),
            layout,
        })
    }
}

impl AsRef<Root> for AmbientRoot {
    fn as_ref(&self) -> &Root {
        &self.root
    }
}

impl From<Arc<Root>> for AmbientRoot {
    fn from(root: Arc<Root>) -> Self {
        Self {
            root,
            route: None,
            direct: None,
        }
    }
}

/// Move the whole value into the blocking closure, not the awaiter. Do not
/// export an owned Root that could outlive the pin.
pub(crate) struct AmbientWorker {
    root: Arc<Root>,
    layout: Option<RoutedHandoff<NativeWorkerAdmission>>,
}

impl AmbientWorker {
    /// Hold the original registration through admission only, not I/O.
    pub(crate) fn recheck(&mut self) -> Result<()> {
        if let Some(held) = &mut self.layout {
            let _registration = held.slot.try_registration_guard(held.epoch, &held.router)?;
            if let Some(check) = held.admission.recheck.take() {
                check()?;
            }
        }
        Ok(())
    }
}

pub(crate) struct DirectWorker {
    worker: AmbientWorker,
    grant: Option<(ToolBindingAuthority, CapturedToolGrant)>,
}

impl DirectWorker {
    /// Cancellation or revocation can arrive while waiting for the blocking pool.
    pub(crate) fn run_blocking<T: Send + 'static>(
        self,
        ctx: ToolContext,
        operation: impl FnOnce(AmbientWorker, &dyn Fn() -> bool) -> Result<T> + Send + 'static,
    ) -> impl std::future::Future<Output = std::result::Result<Result<T>, tokio::task::JoinError>>
    {
        let cancelled = ctx.into_cancellation_check();
        aw_tools::asynchronous::run_blocking(move || {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let mut worker = self.worker;
            if let Some((authority, grant)) = self.grant {
                grant.with_revalidated_binding(&authority, grant.actor(), || worker.recheck())?;
            } else {
                worker.recheck()?;
            }
            operation(worker, &cancelled)
        })
    }
}

impl AsRef<Root> for AmbientWorker {
    fn as_ref(&self) -> &Root {
        &self.root
    }
}

impl Deref for AmbientWorker {
    type Target = Root;

    fn deref(&self) -> &Root {
        self.as_ref()
    }
}
