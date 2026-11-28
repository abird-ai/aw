#![cfg(feature = "harness")]

use aw_agent_core::{View, ViewFailure, ViewHandle, ViewRegistry};
use aw_control::{
    ComponentBinding, ComponentRef, ComponentRole, DecimalU64, HarnessDefinition, HarnessField,
    HarnessLimits, HarnessSetting,
};
use aw_host::harness::{FrozenComponents, HarnessReadiness};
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
}
