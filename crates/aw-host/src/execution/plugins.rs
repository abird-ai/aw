//! Placement for a whole ABI 3 offer. The executable (including a TypeScript
//! runtime and its entry point) is the worker, not a guest of a second worker.

use super::{Placement, SandboxProfile, Scope, Support, Worker};
use aw_agent_core::{Error, ExtensionRegistry, Result};
use aw_extensions::{ProcessInstallation, ProcessLaunch, SelectedProcessMembers, DEFINITION_ABI};

/// One inert, host-selected launch and its complete member selection. The host
/// protects the runtime, arguments and package inputs; a manifest revision is
/// not executable attestation. No discovery, grants or invocation releases.
pub struct ProcessPlugin<'a> {
    launch: ProcessLaunch<'a>,
    members: SelectedProcessMembers<'a>,
    worker: Worker,
}

impl<'a> ProcessPlugin<'a> {
    /// Pass `&Options` with `None` for OS-user-trusted code. For a prepared
    /// Linux sandbox supply the exact installed profile pinned alongside that
    /// launch, independently of the requested placement. Its read-only package
    /// and runtime mounts do not satisfy filesystem-free `Compute`.
    pub fn new(
        launch: impl Into<ProcessLaunch<'a>>,
        members: SelectedProcessMembers<'a>,
        minimum: Option<&SandboxProfile>,
    ) -> Result<Self> {
        let launch = launch.into();
        let worker = match (launch, minimum) {
            (ProcessLaunch::TrustedHost(options), None) => {
                if options.abi != Some(DEFINITION_ABI)
                    || options.processes.len() != 1
                    || options.pins.len() != 1
                    || !options.extension_tool_allow.is_empty()
                    || !options.hooks.is_empty()
                {
                    return Err(Error::Denied(
                        "expected one pinned ABI 3 launch without grants",
                    ));
                }
                Worker::process()
            }
            #[cfg(all(target_os = "linux", feature = "linux-sandbox"))]
            (ProcessLaunch::Sandboxed(_), Some(profile @ SandboxProfile::Installed(_))) => {
                Worker::sandboxed(profile.clone())
            }
            _ => {
                return Err(Error::Denied(
                    "Process launch and sandbox profile do not match",
                ))
            }
        };
        if members.tools.is_none_or(|(_, pins)| pins.is_empty())
            && members.hooks.is_empty()
            && members.agent_views.is_empty()
            && members.actions.is_empty()
            && members.handlers.is_empty()
        {
            return Err(Error::Denied(
                "select at least one executable Process member",
            ));
        }
        Ok(Self {
            launch,
            members,
            worker,
        })
    }

    pub fn resources(mut self, limits: super::Resources) -> Result<Self> {
        self.worker = self.worker.resources(limits)?;
        Ok(self)
    }

    /// Supply the same support to the installation and each callable binding.
    /// One connection is single-flight, with no cross-package cohosting.
    pub fn support(&self) -> [Support; 1] {
        [Support::Worker(Scope::PerInstallation, self.worker.clone())]
    }

    /// Check scope and the exact worker (kind, team size and profile identity)
    /// without starting the peer. Never substitute a different placement.
    pub fn validate_placement(&self, placement: &Placement) -> Result<()> {
        if placement.scope() != Scope::PerInstallation || placement.worker() != Some(&self.worker) {
            return Err(Error::Denied("unsupported ABI 3 Process placement"));
        }
        Ok(())
    }

    /// Install once at the resolved package placement. `aw_extensions` checks
    /// launch options and member pins before publication in the original root.
    /// Keep the returned installation for explicit, fenced restart or withdrawal;
    /// this neither binds an Agent nor activates Handlers.
    pub async fn install(
        self,
        registry: &ExtensionRegistry,
        expected_revision: u64,
        placement: &Placement,
    ) -> Result<ProcessInstallation> {
        self.validate_placement(placement)?;
        let domain = self.worker.domain(None);
        let launch = match domain.as_ref() {
            Some(domain) => ProcessLaunch::Scoped(&self.launch, domain),
            None => self.launch,
        };
        ProcessInstallation::install(registry, expected_revision, launch, self.members).await
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::execution::{Execution, Member, Supervisor};
    use aw_agent_core::{ComponentVersion, SourceKind, ToolSource};
    use aw_extensions::Options;
    use serde_json::json;

    #[tokio::test]
    async fn one_serial_peer_publishes_only_the_selected_contract() -> Result<()> {
        installation(false).await
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "requires a disposable delegated aw-owner unit"]
    async fn delegated_installation() -> Result<()> {
        installation(true).await
    }

    async fn installation(limited: bool) -> Result<()> {
        let mut pin = json!({
            "owner":"demo", "role":"action", "id":"read", "revision":"r1", "contract_version":1
        });
        let manifest = json!({"name":"demo", "revision":"v1", "definitions":[{
            "definition":pin, "input_schema":{}, "result_schema":{}, "requested_ports":[]
        }]});
        let options = Options {
            abi: Some(DEFINITION_ABI),
            processes: vec!["demo=/bin/sh".into()],
            pins: vec!["demo=v1".into()],
            child_args: vec![
                concat!(
                    "demo=",
                    env!("CARGO_MANIFEST_DIR"),
                    "/../aw-extensions/tests/action_peer.sh"
                )
                .into(),
                format!("demo={manifest}"),
            ],
            ..Default::default()
        };
        let pins = [serde_json::from_value(pin.clone()).unwrap()];
        let selected = || SelectedProcessMembers {
            actions: &pins,
            ..Default::default()
        };
        assert!(ProcessPlugin::new(&options, selected(), Some(&SandboxProfile::Compute)).is_err());
        let plugin = ProcessPlugin::new(&options, selected(), None)?;
        let plugin = if limited {
            plugin.resources("tasks-max=4".parse()?)?
        } else {
            plugin
        };
        let worker = plugin.worker.clone();
        let supervisor = Supervisor::new()
            .support(Worker::process())
            .support(worker.clone());
        let cohort = supervisor.cohort();
        let group = supervisor.component_group(&cohort, Worker::process())?;
        let mut registry = ExtensionRegistry::new();
        for unsupported in [
            Placement::with_agent(),
            Placement::shared(&group),
            Placement::per_agent(Worker::process()),
            Placement::per_call(Worker::process()),
            Placement::per_installation(Worker::threaded(1)?),
            Placement::per_installation(Worker::process().threads(2)?),
            Placement::per_installation(Worker::sandboxed(SandboxProfile::Compute)),
        ] {
            let candidate = ProcessPlugin::new(&options, selected(), None)?;
            assert!(matches!(
                candidate.install(&registry, 0, &unsupported).await,
                Err(Error::Denied(_))
            ));
        }

        let package = cohort.installation(
            ToolSource::new(SourceKind::Extension, "demo", 1)?,
            ComponentVersion::new("v1", DEFINITION_ABI)?,
            plugin.support(),
        )?;
        let members = [package.member(
            Member::Standalone,
            ComponentVersion::new("r1", 1)?,
            plugin.support(),
        )?];
        let plan = Execution::local().place(&package, Placement::per_installation(worker))?;
        let routes = supervisor.prepare_standalone(&plan, &members, &cohort)?;
        let placement = routes[0].placement();

        // Same package, role, ID and revision, different member contract.
        pin["contract_version"] = json!(2);
        let changed = [serde_json::from_value(pin).unwrap()];
        let wrong = SelectedProcessMembers {
            actions: &changed,
            ..selected()
        };
        assert!(matches!(
            ProcessPlugin::new(&options, wrong, None)?
                .install(&registry, 0, placement)
                .await,
            Err(Error::Denied(_))
        ));
        assert_eq!(registry.revision()?, 0);
        let installed = plugin.install(&registry, 0, placement).await?;
        if limited {
            let budget = installed.resource_domain().unwrap();
            assert_eq!(budget.usage()?.tasks, Some(1));
            let other = aw_agent_core::ResourceDomain::new(budget.limits().clone());
            let launch = ProcessLaunch::TrustedHost(&options);
            assert!(matches!(
                installed
                    .restart(
                        &mut registry,
                        1,
                        ProcessLaunch::Scoped(&launch, &other),
                        None
                    )
                    .await,
                Err(Error::Denied(_))
            ));
        }
        let key = &installed.members().callbacks.actions[0];
        registry.snapshot()?.action(key)?;
        assert!(matches!(
            installed.restart(&mut registry, 1, &options, None).await,
            Err(Error::Conflict(_))
        ));
        Ok(())
    }
}
