//! Per-take, replaceable visual guidance. No surface handles, drawing code
//! or input events cross the Tool boundary.
use super::*;
use crate::{
    tool::{CapturedToolGrant, ToolBindingAuthority},
    Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::watch;

const UNAVAILABLE: Error = Error::Denied("guide requires its current indexed window");

/// Register and explicitly grant this host Write. Each take must separately
/// select an indexed window and open a viewer before the Tool can be offered.
pub struct Guide(String);
impl Guide {
    pub(crate) fn is(tool: &dyn Tool) -> bool {
        tool.type_id() == std::any::TypeId::of::<Self>()
    }
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    take: NonZeroU64,
    window: TrackId,
    frame: u32,
    x: u32,
    y: u32,
}

impl Tool for Guide {
    fn agent_private(&self) -> bool {
        true
    }
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.0.clone(),
            description: "Highlight one pixel on the specified take and window. Zero-based presentation frame and cropped pixel coordinates. No click or control.".into(),
            effect: ToolEffect::Write,
            parameters: json!({"type":"object", "additionalProperties":false,
                "required":["take","window","frame","x","y"], "properties":{
                    "take":{"type":"integer","minimum":1},"window":{"type":"integer","minimum":1},
                    "frame":{"type":"integer","minimum":0},"x":{"type":"integer","minimum":0},
                    "y":{"type":"integer","minimum":0}
                }}),
        }
    }
    fn validate(&self, args: &Value) -> Result<()> {
        Target::deserialize(args).map(drop).map_err(|_| UNAVAILABLE)
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        // A synthesized ToolContext cannot supply a live admission.
        Box::pin(async { Err(UNAVAILABLE) })
    }
}

/// One replaceable highlight, not a command. Coordinates refer only to
/// this exact indexed frame, never a desktop or a later window image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub take: NonZeroU64,
    pub window: TrackId,
    pub frame: u32,
    pub at: Duration,
    pub x: u32,
    pub y: u32,
}

pub(super) struct RoutePin {
    grant: CapturedToolGrant,
    authority: ToolBindingAuthority,
    window: Track,
    marks: watch::Sender<Option<Mark>>,
}

impl RoutePin {
    pub(super) fn check(&self, binding: &Binding) -> Result<()> {
        let grant = self.grant.binding();
        binding
            .controller
            .allow_tool(&grant.name, &grant.source, &grant.effect)?;
        self.grant.with_revalidated_binding(
            &self.authority,
            &binding.selected.identity().actor,
            || Ok(()),
        )
    }
}

/// One non-interactive viewer. Clear on closure, failure or surface change.
/// Drop to dismiss. The host verifies the original mapping before drawing.
pub struct Overlay {
    marks: watch::Receiver<Option<Mark>>,
    binding: Weak<Binding>,
    lease: Weak<Lease>,
    end: CancellationToken,
}
impl Overlay {
    /// Coalesce replaced marks. End of Turn never replays a late update.
    pub async fn next(&mut self) -> Result<Option<Mark>> {
        tokio::select! { biased;
            _ = self.end.cancelled() => return Ok(None),
            changed = self.marks.changed() => if changed.is_err() { return Ok(None) },
        }
        self.current()
    }
    /// Read the latest eligible mark before presentation, not the last
    /// proposal or a previous viewer's position.
    pub fn current(&mut self) -> Result<Option<Mark>> {
        let Some(binding) = self.binding.upgrade() else {
            return Ok(None);
        };
        if self.end.is_cancelled() || self.marks.has_changed().is_err() {
            return Ok(None);
        }
        binding.check()?;
        let Some(lease) = self.lease.upgrade() else {
            return Ok(None);
        };
        lease.guide.as_ref().ok_or(UNAVAILABLE)?.check(&binding)?;
        drop(lease);
        if self.end.is_cancelled() || self.marks.has_changed().is_err() {
            return Ok(None);
        }
        Ok(*self.marks.borrow_and_update())
    }
}

impl Take<'_, '_> {
    /// Bind one registered Tool to this take after `push_window`. Only the
    /// returned viewer can receive the marks. No implicit screen selection.
    pub fn guide(&mut self, name: &str, window: TrackId) -> Result<Overlay> {
        self.start_edit()?;
        let binding = &self.call.binding;
        binding.check()?;
        if self.lease.guide.is_some()
            || !self.windows.iter().any(|(id, _)| *id == window)
            || !self.call.agent.is_guide(name)
        {
            return Err(UNAVAILABLE);
        }
        let grant = self
            .call
            .agent
            .capture_tool_grant(&binding.selected.identity().actor, name)?;
        if !grant.binding().source.is_trusted_host() || grant.binding().effect != ToolEffect::Write
        {
            return Err(UNAVAILABLE);
        }
        let (tx, marks) = watch::channel(None);
        let route = Box::new(RoutePin {
            grant,
            authority: self.call.agent.tool_binding_authority(),
            window: self.track(window)?,
            marks: tx,
        });
        route.check(binding)?;
        Arc::get_mut(&mut self.lease).ok_or(UNAVAILABLE)?.guide = Some(route);
        let viewer = Overlay {
            marks,
            binding: Arc::downgrade(binding),
            lease: Arc::downgrade(&self.lease),
            end: binding.end.clone(),
        };
        self.failed = false;
        Ok(viewer)
    }
}

impl crate::ModelRequest<'_> {
    /// The one indexed window bound to this declared guide, if still open.
    pub fn guide_window(&self, name: &str) -> Option<TrackId> {
        if !self.tools().iter().any(|spec| spec.name == name) {
            return None;
        }
        let lease = self.timeline()?.lease.upgrade()?;
        let route = lease.guide.as_ref()?;
        (route.grant.binding().name == name && !route.marks.is_closed()).then_some(route.window.id)
    }
}

impl Timeline {
    pub(crate) fn offers_guide(&self, name: &str, authority: &ToolBindingAuthority) -> bool {
        self.lease.upgrade().is_some_and(|lease| {
            lease.guide.as_ref().is_some_and(|route| {
                route.grant.binding().name == name
                    && !route.marks.is_closed()
                    && route.authority.downgrade().belongs_to(authority)
            })
        })
    }
    pub(crate) fn prepare_mark(&self, name: &str, value: &Value) -> Result<Mark> {
        let target = Target::deserialize(value).map_err(|_| UNAVAILABLE)?;
        let lease = self.lease.upgrade().ok_or(UNAVAILABLE)?;
        let route = lease.guide.as_ref().ok_or(UNAVAILABLE)?;
        let Source::Window { width, height } = route.window.source else {
            return Err(UNAVAILABLE);
        };
        if route.grant.binding().name != name
            || route.marks.is_closed()
            || target.take != self.key
            || target.window != route.window.id
            || target.x >= width.get()
            || target.y >= height.get()
        {
            return Err(UNAVAILABLE);
        }
        let at = *self
            .frames(target.window)
            .and_then(|v| v.get(target.frame as usize))
            .ok_or(UNAVAILABLE)?;
        Ok(Mark {
            take: self.key,
            window: target.window,
            frame: target.frame,
            at,
            x: target.x,
            y: target.y,
        })
    }
    pub(crate) fn publish_mark(
        &self,
        selected: &ProviderSelection,
        ctx: ToolContext,
        mark: Mark,
    ) -> Result<ToolOutput> {
        self.check(selected)?;
        let lease = self.lease.upgrade().ok_or(UNAVAILABLE)?;
        let route = lease.guide.as_ref().ok_or(UNAVAILABLE)?;
        let grant = route.grant.binding();
        if ctx.live_step_gate.is_none()
            || ctx.identity != *selected.identity()
            || ctx.source != grant.source
            || ctx.effect != grant.effect
        {
            return Err(UNAVAILABLE);
        }
        route
            .grant
            .with_revalidated_binding(&route.authority, &ctx.actor, || {
                ctx.with_peer_tool_commit(grant, || {
                    route.marks.send(Some(mark)).map_err(|_| UNAVAILABLE)
                })
            })?;
        Ok(ToolOutput::text("Highlight queued; display unconfirmed"))
    }
}
