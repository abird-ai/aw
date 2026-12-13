#![cfg(feature = "harness")]

use aw_agent_core::tool::ToolBindingAuthority;
use aw_agent_core::{
    provider::{CompletionFuture, DeltaSink, Provider},
    publication::{self, Publisher, Version},
    AccountDescriptor, ComponentVersion, ContextFuture, ContextInput, ContextProgram,
    ContextProjection, EventKey, ExtensionRegistry, Hook, LoopStrategy, Message, PrincipalId,
    ProviderAccounts, ProviderSelection, StateContract, StateScope, ToolParallelism, ToolSelection,
    View, ViewFailure, ViewHandle, ViewOutcome, ViewRegistry,
};
use aw_control::{
    ComponentBinding, ComponentRef, ComponentRole, DecimalU64, HarnessDefinition, HarnessField,
    HarnessLimits, HarnessSetting,
};
use aw_host::harness::{FrozenComponents, HarnessReadiness, SnapshotResolver};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

fn component(role: ComponentRole, id: &str, revision: &str) -> ComponentRef {
    ComponentRef {
        role,
        owner: "example.native".into(),
        id: id.into(),
        revision: revision.into(),
        contract_version: 1,
    }
}

fn definition() -> HarnessDefinition {
    let context = component(ComponentRole::Context, "context", "context-v1");
    let strategy = component(ComponentRole::Strategy, "strategy", "strategy-v1");
    let route = component(ComponentRole::Route, "route", "route-v1");
    let toolset = component(ComponentRole::Toolset, "toolset", "toolset-v1");
    let view = component(ComponentRole::View, "project-summary", "projection-v1");
    HarnessDefinition {
        definition_schema: 1,
        tools: None,
        hooks: None,
        name: "project-helper".into(),
        instructions: vec![
            "Preserve accepted decisions.".into(),
            "Explain the next action.".into(),
        ],
        components: vec![
            ComponentBinding {
                component: context.clone(),
                dependencies: vec![view.clone()],
            },
            ComponentBinding {
                component: strategy.clone(),
                dependencies: vec![context.clone()],
            },
            ComponentBinding {
                component: route.clone(),
                dependencies: vec![],
            },
            ComponentBinding {
                component: toolset.clone(),
                dependencies: vec![],
            },
            ComponentBinding {
                component: view,
                dependencies: vec![],
            },
        ],
        context,
        strategy,
        route,
        toolset,
        limits: HarnessLimits {
            max_model_rounds: 8,
            max_tool_calls: 16,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 4096,
        },
        settings: BTreeMap::from([
            ("concise".into(), HarnessSetting::Bool(true)),
            (
                "max_sections".into(),
                HarnessSetting::Unsigned(DecimalU64::new(3)),
            ),
        ]),
    }
}

// Independent native component state has no serialization or cloning contract.
struct ProjectSummary {
    calls: Arc<AtomicUsize>,
}
impl View for ProjectSummary {
    type Resource = String;
    type Query = bool;
    type Output = String;

    fn read(&self, resource: &String, concise: bool) -> Result<String, ViewFailure> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(if concise {
            resource.clone()
        } else {
            format!("Project context: {resource}")
        })
    }
}

struct NativeStrategy {
    prefix: &'static str,
}
struct NativeComponents {
    context: Arc<ProjectSummary>,
    strategy: NativeStrategy,
    // Retain the actual owner handle as well as the resolved implementation.
    _view: ViewHandle<ProjectSummary>,
}

struct NativeIndexer {
    calls: Arc<AtomicUsize>,
}
impl NativeIndexer {
    fn index(&self, decision: &str) -> String {
        self.calls.fetch_add(1, Ordering::Relaxed);
        format!("Accepted: {decision}")
    }
}

struct NativeHook(&'static str);
impl Hook for NativeHook {
    fn name(&self) -> &str {
        "fixture-instructions"
    }
}

struct NativeContext(Arc<AtomicUsize>);
impl ContextProgram for NativeContext {
    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::Relaxed);
            ContextProjection::new(
                input
                    .blocks()
                    .iter()
                    .map(|block| block.node_id.clone())
                    .collect(),
            )
        })
    }
}

struct NativeMemory {
    decisions: Publisher<Vec<String>>,
    reads: Arc<AtomicUsize>,
}
impl NativeMemory {
    fn new(reads: Arc<AtomicUsize>) -> Self {
        let (decisions, _) = publication::channel(vec!["retain the accepted decision".into()]);
        Self { decisions, reads }
    }

    fn snapshot(&self) -> Arc<Version<Vec<String>>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.decisions.current().unwrap()
    }

    fn accept(&self, base: &Version<Vec<String>>, decision: &str) -> aw_agent_core::Result<u64> {
        self.decisions
            .update_from(base, |current| {
                let mut next = current.clone();
                next.push(decision.to_owned());
                Ok((next, ()))
            })
            .map(|(generation, ())| generation)
    }
}

struct NativeProvider(Arc<AtomicUsize>);
impl Provider for NativeProvider {
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::Relaxed);
            Err(aw_agent_core::Error::Protocol(
                "preparation must not invoke a provider",
            ))
        })
    }
}

struct SnapshotComponents {
    context: Arc<NativeContext>,
    strategy: Arc<LoopStrategy>,
    toolset: Arc<ToolSelection>,
    route: ProviderSelection,
    event: EventKey<String>,
    indexer: Arc<NativeIndexer>,
    view: Arc<ProjectSummary>,
    hook: Arc<NativeHook>,
    state: Arc<NativeMemory>,
}

#[test]
fn fixed_host_toolset_can_only_resolve_an_unclaimed_dependency_free_slot() {
    let owner = ToolBindingAuthority::default();
    let prepare = |graph: HarnessDefinition| {
        FrozenComponents::new(graph.components.clone(), ())
            .unwrap()
            .prepare(graph)
            .unwrap()
            .prepared
            .unwrap()
    };
    let prepared = prepare(definition());
    let selected = Arc::new(owner.select_tools(&[]).unwrap());
    assert!(prepared
        .clone()
        .with_toolset(selected.clone())
        .unwrap()
        .with_host_toolset(&owner)
        .is_err());
    assert!(prepared
        .with_host_toolset(&owner)
        .unwrap()
        .with_toolset(selected.clone())
        .is_err());
    let mut graph = definition();
    graph
        .components
        .iter_mut()
        .find(|binding| binding.component == graph.toolset)
        .unwrap()
        .dependencies
        .push(graph.context.clone());
    let prepared = prepare(graph);
    assert!(prepared.clone().with_toolset(selected).is_err());
    assert!(prepared.with_host_toolset(&owner).is_err());
}

#[test]
fn checked_vault_custody_survives_the_snapshot_but_not_the_installation() {
    use aw_agent_core::{DriverKey, DriverVersion, VaultProjection};
    let root = ExtensionRegistry::new();
    let mut vaults = root.vault_providers();
    let key = DriverKey::builtin("signer").unwrap();
    let version = DriverVersion::new("signer-v2", 1).unwrap();
    let register = |root: &ExtensionRegistry| {
        root.vault_providers().register(
            (key.clone(), version.clone()),
            vec![VaultProjection::Broker],
            (),
        )
    };
    let handle = register(&root).unwrap();
    let foreign = register(&ExtensionRegistry::new()).unwrap();
    let unversioned = vaults
        .register(
            DriverKey::extension("builtin", "signer").unwrap(),
            vec![VaultProjection::Broker],
            (),
        )
        .unwrap();
    let snapshot = root.snapshot().unwrap();
    let pin = ComponentRef {
        owner: "aw:builtin".into(),
        ..component(ComponentRole::VaultProvider, "signer", "signer-v2")
    };
    let bind = |pin: &ComponentRef| {
        vec![ComponentBinding {
            component: pin.clone(),
            dependencies: vec![],
        }]
    };
    let extension = ComponentRef {
        owner: "builtin".into(),
        ..pin.clone()
    };
    for (wrong, h) in [
        (
            ComponentRef {
                revision: "signer-v1".into(),
                ..pin.clone()
            },
            &handle,
        ),
        (
            ComponentRef {
                contract_version: 2,
                ..pin.clone()
            },
            &handle,
        ),
        (extension.clone(), &handle),
        (extension, &unversioned),
        (pin.clone(), &foreign),
    ] {
        assert!(
            FrozenComponents::from_resolved(bind(&wrong), &snapshot, |r| r
                .vault_provider(&wrong, h))
            .is_err()
        );
    }
    assert!(FrozenComponents::from_resolved(bind(&pin), &snapshot, |r| {
        let _ = r.vault_provider(&pin, &foreign);
        r.vault_provider(&pin, &handle)
    })
    .is_err());
    let frozen = FrozenComponents::from_resolved(bind(&pin), &snapshot, |r| {
        r.vault_provider(&pin, &handle)?;
        Ok(())
    })
    .unwrap();
    drop(snapshot);
    drop(root);
    vaults.remove(&unversioned, None).unwrap(); // the fixed bundle pins only the resolved entry
    assert!(vaults.remove(&handle, None).is_err());
    drop(frozen);
    vaults.remove(&handle, None).unwrap();
}

#[test]
fn public_frozen_composition_preserves_exact_native_custody_without_execution() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut registry = ViewRegistry::new();
    let view = registry
        .register(
            "example.native",
            "project-summary",
            1,
            ProjectSummary {
                calls: calls.clone(),
            },
            None,
        )
        .unwrap();
    let registration_revision = registry.revision().unwrap();

    let foreign_registry = ViewRegistry::new();
    let foreign = foreign_registry
        .register(
            "example.native",
            "project-summary",
            1,
            ProjectSummary {
                calls: calls.clone(),
            },
            None,
        )
        .unwrap();
    assert_eq!(view.descriptor(), foreign.descriptor());
    assert!(foreign_registry.reader().unwrap().get(&view).is_err());

    {
        let projection = registry.reader().unwrap().get(&view).unwrap();
        let original = definition();
        let installed = FrozenComponents::new(
            original.components.clone(),
            NativeComponents {
                context: projection,
                strategy: NativeStrategy { prefix: "Review" },
                _view: view.clone(),
            },
        )
        .unwrap();

        let first = installed.prepare(original.clone()).unwrap();
        assert_eq!(first.summary.readiness(), HarnessReadiness::Ready);
        assert!(first.summary.missing().is_empty());
        // Schema-1 canonical encoding is a compatibility boundary.
        assert_eq!(
            first.summary.digest(),
            "45ebb54cc1a3fefd0582884f1f2f9cbd251823f346e6b4f83775da6da1e4f146"
        );
        let prepared = first.prepared.unwrap();
        assert_eq!(prepared.digest(), first.summary.digest());
        assert_eq!(prepared.definition(), first.summary.definition());

        // A semantic set's order does not affect identity or native custody.
        let mut reordered = original.clone();
        reordered.components.reverse();
        for binding in &mut reordered.components {
            binding.dependencies.reverse();
        }
        let same = installed.prepare(reordered).unwrap();
        let same_prepared = same.prepared.unwrap();
        assert_eq!(same_prepared.digest(), prepared.digest());
        assert!(std::ptr::eq(
            same_prepared.components(),
            prepared.components()
        ));

        // Local editing produces a distinct immutable candidate. Preparation
        // has still neither called the component nor changed its original owner.
        let mut variant = original.clone();
        variant.instructions.reverse();
        variant
            .settings
            .insert("concise".into(), HarnessSetting::Bool(false));
        let normalized_before = original.clone().normalize().unwrap();
        let normalized_after = variant.clone().normalize().unwrap();
        let diff = normalized_before.diff(&normalized_after);
        assert_eq!(diff.fields, vec![HarnessField::Instructions]);
        assert_eq!(diff.settings, vec!["concise".to_owned()]);
        assert!(diff.components.is_empty());
        let custom = installed.prepare(variant).unwrap();
        assert_ne!(custom.summary.digest(), prepared.digest());
        let custom_prepared = custom.prepared.unwrap();
        assert!(std::ptr::eq(
            custom_prepared.components(),
            prepared.components()
        ));
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        assert_eq!(registry.revision().unwrap(), registration_revision);

        // The author must declare the exact installed dependency manifest.
        let mut hidden_dependency = original.clone();
        hidden_dependency
            .components
            .iter_mut()
            .find(|binding| binding.component == hidden_dependency.context)
            .unwrap()
            .dependencies
            .clear();
        assert!(installed.prepare(hidden_dependency).is_err());

        // Another exact revision is unavailable; a same-name installation
        // never becomes an implicit fallback.
        let mut missing = original.clone();
        let old_toolset = missing.toolset.clone();
        missing.toolset.revision = "toolset-v2".into();
        for binding in &mut missing.components {
            if binding.component == old_toolset {
                binding.component = missing.toolset.clone();
            }
        }
        let unavailable = installed.prepare(missing.clone()).unwrap();
        assert_eq!(
            unavailable.summary.readiness(),
            HarnessReadiness::Unavailable
        );
        assert_eq!(unavailable.summary.missing(), &[missing.toolset]);
        assert!(unavailable.prepared.is_none());
        assert_eq!(unavailable.summary.definition().name, original.name);
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        // Explicit native use keeps concrete types; no wire conversion or Any.
        let native = prepared.components();
        let resource = String::from("aw");
        assert_eq!(
            format!(
                "{}: {}",
                native.strategy.prefix,
                native.context.read(&resource, true).unwrap()
            ),
            "Review: aw",
        );
        assert_eq!(
            custom_prepared
                .components()
                .context
                .read(&resource, false)
                .unwrap(),
            "Project context: aw",
        );
        assert_eq!(calls.load(Ordering::Relaxed), 2);

        // Retained preparation cannot bypass the original registry's retirement.
        assert!(registry.remove(&view, Some(registration_revision)).is_err());
        drop(installed);
        let retained = prepared.clone();
        drop(prepared);
        assert_eq!(
            retained.components().context.read(&resource, true).unwrap(),
            "aw"
        );
        assert!(registry.remove(&view, Some(registration_revision)).is_err());
    }
    registry.remove(&view, Some(registration_revision)).unwrap();

    // One snapshot supplies typed registrations with owner-issued pins, not epochs.
    let root = ExtensionRegistry::new();
    let view_calls = Arc::new(AtomicUsize::new(0));
    let handler_calls = Arc::new(AtomicUsize::new(0));
    let state_reads = Arc::new(AtomicUsize::new(0));
    let context_calls = Arc::new(AtomicUsize::new(0));
    let original_state = Arc::new(NativeMemory::new(state_reads.clone()));
    let state_contract = StateContract {
        owner: "example.memory-owner".into(),
        namespace: "project-decisions".into(),
        key: "accepted".into(),
        scope: StateScope::Agent,
        schema_version: 7,
        semantic_contract: "accepted-decisions-v1".into(),
    };
    let (context_key, strategy_key, event, handler, snapshot_view, hook, format_hook, state) = root
        .register("example.native", Some(0), |registration| {
            let context = registration.context(
                "context",
                "context-v1",
                1,
                NativeContext(context_calls.clone()),
            )?;
            let strategy = registration.loop_strategy(
                "strategy",
                "strategy-v1",
                1,
                LoopStrategy::new(ToolParallelism {
                    max_parallel_reads: 1,
                    allow_parallel_shell: false,
                    max_parallel_shell: 1,
                })?,
            )?;
            let event = registration
                .event_type::<String>("accepted", ComponentVersion::new("event-v1", 1)?)?;
            let subject = aw_tools::event_subject::EventSubject::from_resource_ref(
                "/d:fixture/i:host/p:example/a:assistant",
                event.event(),
            )
            .unwrap();
            let handler = registration.event_handler(
                "indexer",
                subject.as_str(),
                ComponentVersion::new("indexer-v1", 1)?,
                NativeIndexer {
                    calls: handler_calls.clone(),
                },
            )?;
            let view = registration.wire_view(
                "project-summary",
                ComponentVersion::new("projection-v1", 1)?,
                ProjectSummary {
                    calls: view_calls.clone(),
                },
            )?;
            let hook = registration.hook(
                "instructions",
                "instructions-v1",
                1,
                NativeHook("first implementation"),
            )?;
            let format_hook = registration.hook(
                "format",
                "format-v1",
                1,
                NativeHook("format implementation"),
            )?;
            let state = registration.state(
                "decision-memory",
                "memory-v1",
                1,
                state_contract.clone(),
                original_state.clone(),
            )?;
            Ok((
                context,
                strategy,
                event,
                handler,
                view,
                hook,
                format_hook,
                state,
            ))
        })
        .unwrap();
    let snapshot = root.snapshot().unwrap();
    let tool_authority = ToolBindingAuthority::default();
    let selected_tools = Arc::new(tool_authority.select_tools(&[]).unwrap());
    let provider_calls = Arc::new(AtomicUsize::new(0));
    let provider = Arc::new(NativeProvider(provider_calls.clone()));
    let actor = PrincipalId::new("local").unwrap();
    let accounts = ProviderAccounts::new("local").unwrap();
    let account = AccountDescriptor::personal(
        "fixture",
        actor.clone(),
        "local",
        ["model".into(), "model-next".into()],
    );
    let adapter = aw_agent_core::ProviderComponent {
        owner: "example.native".into(),
        id: "local-adapter".into(),
        version: ComponentVersion::new("adapter-v1", 1).unwrap(),
    };
    accounts
        .register_versioned(account.clone(), provider.clone(), adapter.clone())
        .unwrap();
    let route = accounts.select(&actor, "fixture", "model").unwrap();
    let next_route = accounts.select(&actor, "fixture", "model-next").unwrap();
    assert!(accounts.select(&actor, "fixture", "unauthorized").is_err());
    let context_ref = component(ComponentRole::Context, "context", "context-v1");
    let strategy_ref = component(ComponentRole::Strategy, "strategy", "strategy-v1");
    let toolset_ref = component(ComponentRole::Toolset, "toolset", "toolset-v1");
    let route_ref = component(ComponentRole::Route, "route", "route-v1");
    let provider_ref = component(ComponentRole::Provider, "local-adapter", "adapter-v1");
    let event_ref = component(ComponentRole::Event, "accepted", "event-v1");
    let handler_ref = component(ComponentRole::EventHandler, "indexer", "indexer-v1");
    let view_ref = component(ComponentRole::View, "project-summary", "projection-v1");
    let hook_ref = component(ComponentRole::Hook, "instructions", "instructions-v1");
    let format_ref = component(ComponentRole::Hook, "format", "format-v1");
    let state_ref = component(ComponentRole::State, "decision-memory", "memory-v1");
    assert_eq!(state.descriptor().contract_version, 1);
    assert_eq!(state.contract().schema_version, 7);
    let mut graph = definition();
    graph.definition_schema = 2;
    graph.hooks = Some(vec![format_ref.clone(), hook_ref.clone()]);
    graph.components.extend([
        ComponentBinding {
            component: provider_ref.clone(),
            dependencies: vec![],
        },
        ComponentBinding {
            component: event_ref.clone(),
            dependencies: vec![],
        },
        ComponentBinding {
            component: handler_ref.clone(),
            dependencies: vec![event_ref.clone()],
        },
        ComponentBinding {
            component: hook_ref.clone(),
            dependencies: vec![],
        },
        ComponentBinding {
            component: format_ref.clone(),
            dependencies: vec![],
        },
        ComponentBinding {
            component: state_ref.clone(),
            dependencies: vec![],
        },
    ]);
    graph
        .components
        .iter_mut()
        .find(|binding| binding.component == graph.context)
        .unwrap()
        .dependencies
        .push(state_ref.clone());
    graph
        .components
        .iter_mut()
        .find(|binding| binding.component == route_ref)
        .unwrap()
        .dependencies
        .push(provider_ref.clone());
    let resolve = |resolver: &mut SnapshotResolver<'_>| {
        let components = SnapshotComponents {
            context: resolver.context(&context_ref, &context_key)?,
            strategy: resolver.loop_strategy(&strategy_ref, &strategy_key)?,
            toolset: resolver.toolset(&toolset_ref, &selected_tools)?,
            route: resolver.route(&route_ref, &route)?,
            event: resolver.event_type(&event_ref, &event)?,
            indexer: resolver.event_handler(&handler_ref, &handler)?,
            view: resolver.view(&view_ref, &snapshot_view)?,
            hook: resolver.hook(&hook_ref, &hook)?,
            state: resolver.state(&state_ref, &state, &state_contract)?,
        };
        assert!(Arc::ptr_eq(
            &components.hook,
            &resolver.hook(&hook_ref, &hook)?
        ));
        assert!(Arc::ptr_eq(&components.state, &original_state));
        assert!(Arc::ptr_eq(
            &components.strategy,
            &snapshot.loop_strategy(&strategy_key)?
        ));
        assert_eq!(components.strategy.parallelism().max_parallel_reads, 1);
        assert!(Arc::ptr_eq(&components.toolset, &selected_tools));
        assert!(components.toolset.specs().is_empty());
        assert_eq!(components.route.identity(), route.identity());
        assert!(components.route.same_account_registration(&route));
        assert!(resolver
            .route(&route_ref, &route)?
            .same_account_registration(&route));
        assert!(Arc::ptr_eq(
            &components.toolset,
            &resolver.toolset(&toolset_ref, &selected_tools)?
        ));
        assert!(Arc::ptr_eq(
            &components.context,
            &snapshot.context(&context_key)?
        ));
        assert!(Arc::ptr_eq(
            &components.state,
            &resolver.state(&state_ref, &state, &state_contract)?
        ));
        // Resolution order is deliberately different from the declared order.
        drop(resolver.hook(&format_ref, &format_hook)?);
        Ok(components)
    };
    let installed =
        FrozenComponents::from_snapshot(graph.components.clone(), snapshot.clone(), resolve)
            .unwrap();

    // A Context is checked independently of its View dependencies.
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: context_ref.clone(),
            dependencies: vec![]
        }],
        snapshot.clone(),
        |_| Ok(()),
    )
    .is_err());
    let mut wrong_context = context_ref.clone();
    wrong_context.revision = "context-v2".into();
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: wrong_context.clone(),
            dependencies: vec![]
        }],
        snapshot.clone(),
        |resolver| resolver.context(&wrong_context, &context_key),
    )
    .is_err());
    let foreign_context = ExtensionRegistry::new()
        .register("example.native", Some(0), |registration| {
            registration.context(
                "context",
                "context-v1",
                1,
                NativeContext(context_calls.clone()),
            )
        })
        .unwrap();
    assert_eq!(foreign_context.descriptor(), context_key.descriptor());
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            assert!(resolver.context(&context_ref, &foreign_context).is_err());
            resolve(resolver)
        }
    )
    .is_err());
    assert!(root.contexts().remove(&context_key, Some(1)).is_err());

    // Strategy metadata resolves the exact original-loop implementation, without
    // invoking scheduling or borrowing a similarly named foreign registration.
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: strategy_ref.clone(),
            dependencies: vec![],
        }],
        snapshot.clone(),
        |_| Ok(()),
    )
    .is_err());
    let mut wrong_strategy = strategy_ref.clone();
    wrong_strategy.revision = "strategy-v2".into();
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: wrong_strategy.clone(),
            dependencies: vec![],
        }],
        snapshot.clone(),
        |resolver| resolver.loop_strategy(&wrong_strategy, &strategy_key),
    )
    .is_err());
    let foreign_strategy = ExtensionRegistry::new()
        .register("example.native", Some(0), |registration| {
            registration.loop_strategy(
                "strategy",
                "strategy-v1",
                1,
                LoopStrategy::new(ToolParallelism::default())?,
            )
        })
        .unwrap();
    assert_eq!(foreign_strategy.descriptor(), strategy_key.descriptor());
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            assert!(resolver
                .loop_strategy(&strategy_ref, &foreign_strategy)
                .is_err());
            resolve(resolver)
        },
    )
    .is_err());
    assert!(root.strategies().remove(&strategy_key, Some(1)).is_err());

    // Toolset mapping uses the original ToolRegistry capture, without inventing
    // an ExtensionRegistry key. Missing or conflicting mappings remain errors.
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: toolset_ref.clone(),
            dependencies: vec![],
        }],
        snapshot.clone(),
        |_| Ok(()),
    )
    .is_err());
    let another_capture = Arc::new(tool_authority.select_tools(&[]).unwrap());
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            resolver.toolset(&toolset_ref, &selected_tools)?;
            assert!(resolver.toolset(&toolset_ref, &another_capture).is_err());
            resolve(resolver)
        },
    )
    .is_err());
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            assert!(resolver.toolset(&strategy_ref, &selected_tools).is_err());
            resolve(resolver)
        },
    )
    .is_err());
    let expired_capture = {
        let owner = ToolBindingAuthority::default();
        Arc::new(owner.select_tools(&[]).unwrap())
    };
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: toolset_ref.clone(),
            dependencies: vec![],
        }],
        snapshot.clone(),
        |resolver| resolver.toolset(&toolset_ref, &expired_capture),
    )
    .is_err());

    // A real selection for this model cannot satisfy a relabeled adapter pin.
    let mut relabeled = graph.clone();
    relabeled
        .repin_component(&provider_ref, "adapter-v2")
        .unwrap();
    assert!(FrozenComponents::from_resolved(relabeled.components, &snapshot, resolve).is_err());

    // Route declarations use current original-pool selections, not matching
    // identity strings from another account pool or an ungranted model name.
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: route_ref.clone(),
            dependencies: vec![]
        }],
        snapshot.clone(),
        |_| Ok(()),
    )
    .is_err());
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            resolver.route(&route_ref, &route)?;
            assert!(resolver.route(&route_ref, &next_route).is_err());
            resolve(resolver)
        },
    )
    .is_err());
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            assert!(resolver.route(&toolset_ref, &route).is_err());
            resolve(resolver)
        },
    )
    .is_err());
    let foreign_accounts = ProviderAccounts::new("local").unwrap();
    foreign_accounts
        .register_versioned(account.clone(), provider.clone(), adapter)
        .unwrap();
    let foreign_route = foreign_accounts.select(&actor, "fixture", "model").unwrap();
    assert_eq!(foreign_route.identity(), route.identity());
    assert!(!foreign_route.same_account_registration(&route));
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            resolver.route(&route_ref, &route)?;
            assert!(resolver.route(&route_ref, &foreign_route).is_err());
            resolve(resolver)
        },
    )
    .is_err());
    foreign_accounts.revoke("fixture").unwrap();
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: route_ref.clone(),
            dependencies: vec![]
        }],
        snapshot.clone(),
        |resolver| resolver.route(&route_ref, &foreign_route),
    )
    .is_err());
    assert_eq!(accounts.visible_accounts(&actor).unwrap(), vec![account]);
    assert_eq!(provider_calls.load(Ordering::Relaxed), 0);

    // The value schema is independent of the native component contract. Equal
    // schemas do not make another semantic meaning or sharing scope acceptable.
    let mut semantic_mismatch = state_contract.clone();
    semantic_mismatch.semantic_contract = "accepted-decisions-v2".into();
    let mut scope_mismatch = state_contract.clone();
    scope_mismatch.scope = StateScope::Revision;
    let mut owner_mismatch = state_contract.clone();
    owner_mismatch.owner = "another.memory-owner".into();
    let mut schema_mismatch = state_contract.clone();
    schema_mismatch.schema_version = 8;
    for expected in [
        semantic_mismatch,
        scope_mismatch,
        owner_mismatch,
        schema_mismatch,
    ] {
        assert!(
            FrozenComponents::from_snapshot(
                graph.components.clone(),
                snapshot.clone(),
                |resolver| {
                    assert!(resolver.state(&state_ref, &state, &expected).is_err());
                    resolve(resolver)
                },
            )
            .is_err(),
            "a caught contract mismatch must poison complete resolution"
        );
    }
    let mut wrong_state_version = state_ref.clone();
    wrong_state_version.contract_version = state_contract.schema_version;
    let mut wrong_state_revision = state_ref.clone();
    wrong_state_revision.revision = "memory-v2".into();
    let mut wrong_state_role = state_ref.clone();
    wrong_state_role.role = ComponentRole::View;
    for mismatch in [wrong_state_version, wrong_state_revision, wrong_state_role] {
        assert!(FrozenComponents::from_snapshot(
            vec![ComponentBinding {
                component: mismatch.clone(),
                dependencies: vec![],
            }],
            snapshot.clone(),
            |resolver| resolver.state(&mismatch, &state, &state_contract),
        )
        .is_err());
    }
    let foreign_state = ExtensionRegistry::new()
        .register("example.native", Some(0), |registration| {
            registration.state(
                "decision-memory",
                "memory-v1",
                1,
                state_contract.clone(),
                original_state.clone(),
            )
        })
        .unwrap();
    assert_eq!(state.descriptor(), foreign_state.descriptor());
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            assert!(resolver
                .state(&state_ref, &foreign_state, &state_contract)
                .is_err());
            resolve(resolver)
        },
    )
    .is_err());

    // Portable metadata cannot attest executable managed hooks, even when the
    // complete dependency graph matches. Missing references stay canonical.
    let metadata_only = FrozenComponents::new(graph.components.clone(), ()).unwrap();
    let unavailable = metadata_only.prepare(graph.clone()).unwrap();
    assert_eq!(
        unavailable.summary.readiness(),
        HarnessReadiness::Unavailable
    );
    assert_eq!(
        unavailable.summary.missing(),
        &[format_ref.clone(), hook_ref.clone()]
    );
    assert!(unavailable.prepared.is_none());
    let mut empty_segment = definition();
    empty_segment.definition_schema = 2;
    empty_segment.hooks = Some(vec![]);
    assert!(FrozenComponents::new(empty_segment.components.clone(), ())
        .unwrap()
        .prepare(empty_segment)
        .unwrap()
        .prepared
        .is_some());

    // An explicit Hook sequence is semantic order, unlike component/dependency
    // sets. Reordering it preserves the bundle while changing candidate identity.
    {
        let first = installed.prepare(graph.clone()).unwrap().prepared.unwrap();
        assert_eq!(
            first.definition().hooks.as_deref(),
            Some([format_ref.clone(), hook_ref.clone()].as_slice())
        );
        let mut reversed = graph.clone();
        reversed.hooks.as_mut().unwrap().reverse();
        let reversed = installed.prepare(reversed).unwrap().prepared.unwrap();
        assert_eq!(
            reversed.definition().hooks.as_deref(),
            Some([hook_ref.clone(), format_ref.clone()].as_slice())
        );
        assert_ne!(first.digest(), reversed.digest());
        assert!(std::ptr::eq(first.components(), reversed.components()));
    }

    // State is checked even when every other registry-backed role resolved.
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            resolver.context(&context_ref, &context_key)?;
            resolver.loop_strategy(&strategy_ref, &strategy_key)?;
            resolver.toolset(&toolset_ref, &selected_tools)?;
            resolver.route(&route_ref, &route)?;
            resolver.event_type(&event_ref, &event)?;
            resolver.event_handler(&handler_ref, &handler)?;
            resolver.view(&view_ref, &snapshot_view)?;
            resolver.hook(&hook_ref, &hook)?;
            resolver.hook(&format_ref, &format_hook)?;
            Ok(())
        },
    )
    .is_err());

    // Catching a rejected exact lookup cannot make the construction succeed,
    // even if the callback subsequently resolves every declared component.
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            let _ = resolver.view(&view_ref, &foreign);
            resolve(resolver)
        },
    )
    .is_err());
    // A well-formed graph cannot relabel the registered implementation.
    for mut changed in [event_ref.clone(), handler_ref.clone(), view_ref.clone()] {
        changed.revision = "v2".into();
        assert!(FrozenComponents::from_snapshot(
            vec![ComponentBinding {
                component: changed.clone(),
                dependencies: vec![],
            }],
            snapshot.clone(),
            |resolver| match changed.role {
                ComponentRole::Event => resolver.event_type(&changed, &event).map(drop),
                ComponentRole::EventHandler => resolver.event_handler(&changed, &handler).map(drop),
                ComponentRole::View => resolver.view(&changed, &snapshot_view).map(drop),
                _ => unreachable!(),
            },
        )
        .is_err());
    }

    // Matching a qualified View string is insufficient: owner/local ID and
    // schema must match separately, including dotted extension namespaces.
    let mut wrong_schema = view_ref.clone();
    wrong_schema.contract_version = 2;
    let mut wrong_owner = view_ref.clone();
    wrong_owner.owner = "different".into();
    let mut wrong_role = view_ref.clone();
    wrong_role.role = ComponentRole::Event;
    let mut wrong_split = view_ref.clone();
    wrong_split.owner = "example".into();
    wrong_split.id = "native.project-summary".into();
    for mismatch in [wrong_schema, wrong_owner, wrong_role, wrong_split] {
        assert!(FrozenComponents::from_snapshot(
            vec![ComponentBinding {
                component: mismatch.clone(),
                dependencies: vec![],
            }],
            snapshot.clone(),
            |resolver| resolver.view(&mismatch, &snapshot_view),
        )
        .is_err());
    }

    // Hooks bind stable implementation revisions at registration. Matching
    // names and schemas cannot relabel R1 as another recorded implementation.
    let next_hook_ref = component(ComponentRole::Hook, "instructions", "instructions-v2");
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: next_hook_ref.clone(),
            dependencies: vec![],
        }],
        snapshot.clone(),
        |resolver| resolver.hook(&next_hook_ref, &hook),
    )
    .is_err());
    let foreign_hook = ExtensionRegistry::new()
        .register("example.native", Some(0), |registration| {
            registration.hook(
                "instructions",
                "instructions-v1",
                1,
                NativeHook("foreign implementation"),
            )
        })
        .unwrap();
    assert_eq!(foreign_hook.descriptor(), hook.descriptor());
    assert!(FrozenComponents::from_snapshot(
        graph.components.clone(),
        snapshot.clone(),
        |resolver| {
            let _ = resolver.hook(&hook_ref, &foreign_hook);
            resolve(resolver)
        },
    )
    .is_err());

    let next_state_ref = component(ComponentRole::State, "decision-memory", "memory-v2");
    let next_state_contract = StateContract {
        semantic_contract: "accepted-decisions-v2".into(),
        ..state_contract.clone()
    };
    let next_state_owner = Arc::new(NativeMemory::new(state_reads.clone()));
    let (next_hook, next_state) = root
        .register("example.native", Some(1), |registration| {
            let hook = registration.hook(
                "instructions",
                "instructions-v2",
                1,
                NativeHook("second implementation"),
            )?;
            let state = registration.state(
                "decision-memory",
                "memory-v2",
                1,
                next_state_contract.clone(),
                next_state_owner.clone(),
            )?;
            Ok((hook, state))
        })
        .unwrap();
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: next_state_ref.clone(),
            dependencies: vec![],
        }],
        snapshot.clone(),
        |resolver| resolver.state(&next_state_ref, &next_state, &next_state_contract),
    )
    .is_err());
    let native_state_revision = FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: next_state_ref.clone(),
            dependencies: vec![],
        }],
        root.snapshot().unwrap(),
        |resolver| {
            let owner = resolver.state(&next_state_ref, &next_state, &next_state_contract)?;
            assert!(Arc::ptr_eq(&owner, &next_state_owner));
            assert!(!Arc::ptr_eq(&owner, &original_state));
            Ok(owner)
        },
    )
    .unwrap();
    drop(native_state_revision);
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: next_hook_ref.clone(),
            dependencies: vec![],
        }],
        snapshot.clone(),
        |resolver| resolver.hook(&next_hook_ref, &next_hook),
    )
    .is_err());
    {
        let first = installed.prepare(graph.clone()).unwrap().prepared.unwrap();
        let mut next_graph = graph.clone();
        next_graph
            .components
            .iter_mut()
            .find(|binding| binding.component == hook_ref)
            .unwrap()
            .component = next_hook_ref.clone();
        for reference in next_graph.hooks.as_mut().unwrap() {
            if reference == &hook_ref {
                *reference = next_hook_ref.clone();
            }
        }
        let next_installed = FrozenComponents::from_snapshot(
            next_graph.components.clone(),
            root.snapshot().unwrap(),
            |resolver| {
                drop(resolver.hook(&format_ref, &format_hook)?);
                Ok(SnapshotComponents {
                    context: resolver.context(&context_ref, &context_key)?,
                    strategy: resolver.loop_strategy(&strategy_ref, &strategy_key)?,
                    toolset: resolver.toolset(&toolset_ref, &selected_tools)?,
                    route: resolver.route(&route_ref, &route)?,
                    event: resolver.event_type(&event_ref, &event)?,
                    indexer: resolver.event_handler(&handler_ref, &handler)?,
                    view: resolver.view(&view_ref, &snapshot_view)?,
                    hook: resolver.hook(&next_hook_ref, &next_hook)?,
                    state: resolver.state(&state_ref, &state, &state_contract)?,
                })
            },
        )
        .unwrap();
        let next = next_installed
            .prepare(next_graph.clone())
            .unwrap()
            .prepared
            .unwrap();
        assert_eq!(first.components().hook.0, "first implementation");
        assert_eq!(next.components().hook.0, "second implementation");
        assert!(!Arc::ptr_eq(
            &first.components().hook,
            &next.components().hook
        ));
        assert!(Arc::ptr_eq(
            &first.components().state,
            &next.components().state
        ));
        assert!(Arc::ptr_eq(&next.components().state, &original_state));
        let unavailable = installed.prepare(next_graph).unwrap();
        assert_eq!(unavailable.summary.missing(), &[next_hook_ref]);
        assert!(unavailable.prepared.is_none());
        assert_eq!(
            next_installed
                .prepare(graph.clone())
                .unwrap()
                .summary
                .missing(),
            std::slice::from_ref(&hook_ref)
        );
    }

    let mut views = root.views();
    let future = views
        .register(
            "example.native",
            "future",
            1,
            ProjectSummary {
                calls: view_calls.clone(),
            },
            Some(1),
        )
        .unwrap();
    let future_ref = component(ComponentRole::View, "future", "future-v1");
    assert!(FrozenComponents::from_snapshot(
        vec![ComponentBinding {
            component: future_ref.clone(),
            dependencies: vec![],
        }],
        snapshot.clone(),
        |resolver| resolver.view(&future_ref, &future),
    )
    .is_err());
    // The current leaf can resolve a schema-only View, but not as a pinned component.
    let current = root.snapshot().unwrap();
    assert!(current.view(&future).is_ok());
    assert!(FrozenComponents::from_resolved(
        vec![ComponentBinding {
            component: future_ref.clone(),
            dependencies: vec![]
        }],
        &current,
        |resolver| resolver.view(&future_ref, &future),
    )
    .is_err());
    drop(current);
    assert_eq!(snapshot.revision(), 1);
    assert_eq!(root.revision().unwrap(), 3);

    // Drivers are fixed dependencies, not new selectable roots. A resolved
    // bundle keeps the implementations even when the callback returns only ().
    {
        use aw_agent_core::{
            DriverKey, DriverVersion, SchemaSupport, SourceDriverSchemas, VaultProjection,
        };
        let version = DriverVersion::new("native-v2", 3).unwrap();
        let schema = SchemaSupport::new(1, 7).unwrap();
        struct FixtureSource;

        impl aw_agent_core::SourceDriverCompatibility for FixtureSource {
            fn validate_retained(
                &self,
                artifact: aw_agent_core::RetainedSourceArtifact<'_>,
            ) -> aw_agent_core::Result<()> {
                match artifact {
                    aw_agent_core::RetainedSourceArtifact::Binding(binding) => binding.validate(),
                    _ => Err(aw_agent_core::Error::Denied(
                        "fixture supports bindings only",
                    )),
                }
            }
        }

        let source = root
            .source_drivers()
            .register(
                (DriverKey::builtin("native").unwrap(), version.clone()),
                SourceDriverSchemas {
                    binding: schema,
                    anchor: schema,
                    recovery: schema,
                },
                FixtureSource,
            )
            .unwrap();
        let (sandbox, vault) = root
            .register("builtin", None, |r| {
                Ok((
                    r.sandbox_driver(("native", version.clone()), "sandbox")?,
                    r.vault_provider(
                        ("native", version.clone()),
                        vec![VaultProjection::Broker],
                        "vault",
                    )?,
                ))
            })
            .unwrap();
        let pins = [
            (ComponentRole::SourceDriver, "aw:builtin"),
            (ComponentRole::SandboxDriver, "builtin"),
            (ComponentRole::VaultProvider, "builtin"),
        ]
        .map(|(role, owner)| ComponentRef {
            owner: owner.into(),
            contract_version: 3,
            ..component(role, "native", "native-v2")
        });
        let [source_ref, sandbox_ref, vault_ref] = &pins;
        let mut with_drivers = graph.clone();
        with_drivers
            .components
            .iter_mut()
            .find(|b| b.component == with_drivers.toolset)
            .unwrap()
            .dependencies
            .extend(pins.iter().cloned());
        with_drivers
            .components
            .extend(pins.iter().cloned().map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            }));
        let snapshot = root.snapshot().unwrap();
        let bindings = &with_drivers.components;
        assert!(FrozenComponents::from_resolved(bindings.clone(), &snapshot, resolve).is_err());
        let frozen = FrozenComponents::from_resolved(bindings.clone(), &snapshot, |r| {
            resolve(r)?;
            assert!(Arc::ptr_eq(
                &r.source_driver(source_ref, &source)?,
                &root.source_drivers().reader()?.get(&source)?
            ));
            assert_eq!(*r.sandbox_driver(sandbox_ref, &sandbox)?, "sandbox");
            assert_eq!(*r.vault_provider(vault_ref, &vault)?, "vault");
            Ok(())
        })
        .unwrap();
        assert!(frozen
            .prepare(with_drivers.clone())
            .unwrap()
            .prepared
            .is_some());
        // Repinning a fixed dependency is also a change to its parent's manifest.
        with_drivers
            .repin_component(source_ref, "native-v3")
            .unwrap();
        assert!(frozen.prepare(with_drivers).is_err());
    }

    let prepared = installed.prepare(graph.clone()).unwrap().prepared.unwrap();
    let mut hidden_state = graph.clone();
    hidden_state
        .components
        .iter_mut()
        .find(|binding| binding.component == hidden_state.context)
        .unwrap()
        .dependencies
        .retain(|dependency| dependency != &state_ref);
    assert!(installed.prepare(hidden_state).is_err());
    let mut hidden_dependency = graph;
    hidden_dependency
        .components
        .iter_mut()
        .find(|binding| binding.component == handler_ref)
        .unwrap()
        .dependencies
        .clear();
    assert!(installed.prepare(hidden_dependency).is_err());
    assert_eq!(view_calls.load(Ordering::Relaxed), 0);
    assert_eq!(provider_calls.load(Ordering::Relaxed), 0);
    assert_eq!(handler_calls.load(Ordering::Relaxed), 0);
    assert_eq!(state_reads.load(Ordering::Relaxed), 0);
    assert_eq!(context_calls.load(Ordering::Relaxed), 0);

    // Native use is explicit, after preparation, through the original typed
    // interfaces. Equal values and sequences are not interchangeable owners.
    let native = prepared.components();
    let base = native.state.snapshot();
    assert_eq!(base.value, ["retain the accepted decision"]);
    assert_eq!(base.generation, 0);
    assert!(matches!(
        next_state_owner.accept(&base, "wrong owner"),
        Err(aw_agent_core::Error::Conflict(_))
    ));
    assert_eq!(native.state.accept(&base, "keep history").unwrap(), 1);
    assert!(matches!(
        native.state.accept(&base, "stale decision"),
        Err(aw_agent_core::Error::Conflict(_))
    ));
    assert_eq!(
        native.state.snapshot().value,
        ["retain the accepted decision", "keep history"]
    );
    assert_eq!(next_state_owner.snapshot().generation, 0);
    let decision = root
        .event_types()
        .reader()
        .unwrap()
        .decode(
            &native.event,
            Some(&native.event.schema()),
            Some(&"retain the decision".into()),
        )
        .unwrap();
    let projection = native.indexer.index(&decision);
    assert_eq!(
        native.view.read(&projection, true).unwrap(),
        "Accepted: retain the decision"
    );
    assert_eq!(
        views.reader().unwrap().read_wire(
            "example.native.project-summary",
            &projection,
            true.into(),
            128,
        ),
        ViewOutcome::Ok {
            value: projection.clone().into(),
        }
    );
    assert_eq!(handler_calls.load(Ordering::Relaxed), 1);
    assert_eq!(view_calls.load(Ordering::Relaxed), 2);

    // Frozen and prepared bundles retain the same snapshot's lifetime fence.
    // Releasing the publishing root cannot retire an implementation in use.
    drop(root);
    drop(snapshot);
    assert!(views.remove(&snapshot_view, Some(2)).is_err());
    drop(installed);
    assert!(views.remove(&snapshot_view, Some(2)).is_err());
    let live = prepared.components().view.clone();
    let weak = Arc::downgrade(&live);
    assert_eq!(live.read(&projection, true).unwrap(), projection);
    drop(prepared);
    assert!(views.remove(&snapshot_view, Some(2)).is_err());
    drop(live);
    assert!(views.remove(&snapshot_view, Some(2)).is_err());
    drop(weak);
    assert_eq!(views.remove(&snapshot_view, Some(2)).unwrap(), 3);
}
