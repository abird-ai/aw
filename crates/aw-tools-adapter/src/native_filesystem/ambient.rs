//! Ambient roots are fixed at configuration; each worker retains its own
//! optional Store layout pin through the actual blocking operation.

use crate::agent_jobs::AgentJobRouterSlot;
use aw_agent_core::{Result, ToolContext};
use aw_platform::scoped_fs::Root;
use std::{
    ops::Deref,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
pub(crate) struct AmbientRoot {
    root: Arc<Root>,
    route: Option<Arc<Route>>,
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
        }
    }

    pub(crate) fn worker(&self, ctx: &ToolContext) -> Result<AmbientWorker> {
        self.worker_with(|route| {
            route
                .jobs
                .hold_native_tool_layout(ctx, route.path.as_deref())
        })
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn configured_path(&self) -> Option<&Path> {
        self.route.as_ref().and_then(|route| route.path.as_deref())
    }

    pub(crate) fn finite_worker(
        &self,
        hold: impl FnOnce(Option<&Path>) -> Result<Option<Box<dyn Send>>>,
    ) -> Result<AmbientWorker> {
        self.worker_with(|route| hold(route.path.as_deref()))
    }

    fn worker_with(
        &self,
        hold: impl FnOnce(&Route) -> Result<Option<Box<dyn Send>>>,
    ) -> Result<AmbientWorker> {
        let layout = match &self.route {
            Some(route) => hold(route)?,
            None => None,
        };
        Ok(AmbientWorker {
            root: self.root.clone(),
            _layout: layout,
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
        Self { root, route: None }
    }
}

/// Move the whole value into the blocking closure, not the awaiter. Do not
/// export an owned Root that could outlive the pin.
pub(crate) struct AmbientWorker {
    root: Arc<Root>,
    _layout: Option<Box<dyn Send>>,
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
