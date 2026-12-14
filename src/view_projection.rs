//! Host-only, bounded resource-read enrichment. The core read happens first;
//! an optional facet can never replace its authority or hide its snapshot.
use crate::source_metadata::ApprovalFile;
use aw::{Error, PrincipalId, Result};
use aw_agent_core::{
    view::{MAX_VIEW_NAMES, MAX_VIEW_NAME_BYTES, MAX_VIEW_RESULT_BYTES},
    ExtensionRegistry, View, ViewFailure, ViewHandle, ViewOutcome,
};
use aw_store::{SessionStore, SourceMetadataApproval, SourceMetadataRef, SourceMetadataView};
use aw_tools::budget::json_len;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(crate) const SOURCE_METADATA: &str = "aw.source_metadata";

// 'sources' is the pre-existing Sandbox core selection, not a View.
pub(crate) fn include(params: &Value, allow_sources: bool) -> Result<Vec<String>> {
    let Some(value) = params.get("include") else {
        return Ok(Vec::new());
    };
    let names = value
        .as_array()
        .ok_or(Error::Protocol("include must be an array"))?;
    if names.len() > MAX_VIEW_NAMES {
        return Err(Error::Limit("too many included Views"));
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for value in names {
        let name = value
            .as_str()
            .filter(|name| {
                !name.is_empty()
                    && name.len() <= MAX_VIEW_NAME_BYTES
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            })
            .ok_or(Error::Protocol("invalid included View name"))?;
        if !seen.insert(name) {
            return Err(Error::Protocol("duplicate included View"));
        }
        if !(allow_sources && name == "sources") {
            out.push(name.to_owned());
        }
    }
    Ok(out)
}

struct ApprovedSources(std::result::Result<Vec<SourceMetadataRef>, ViewFailure>);
struct SourceIdentityView;
impl View for SourceIdentityView {
    type Resource = ApprovedSources;
    type Query = ();
    type Output = Vec<SourceMetadataRef>;

    fn read(
        &self,
        resource: &ApprovedSources,
        _: (),
    ) -> std::result::Result<Vec<SourceMetadataRef>, ViewFailure> {
        resource.0.clone()
    }
}

/// Only this installed definition can receive the approved source projection.
/// An include name is not permission to run a sibling on the same root.
struct SourceFacet {
    definitions: ExtensionRegistry,
    key: ViewHandle<SourceIdentityView>,
}

impl SourceFacet {
    fn install(definitions: &ExtensionRegistry) -> Result<Self> {
        let key = definitions.register("aw", Some(definitions.revision()?), |stage| {
            stage.wire_view("source_metadata", 1, SourceIdentityView)
        })?;
        Ok(Self {
            definitions: definitions.clone(),
            key,
        })
    }

    fn read(&self, name: &str, resource: &ApprovedSources) -> ViewOutcome {
        if name != self.key.descriptor().name {
            return ViewFailure::Unknown.into();
        }
        let Ok(snapshot) = self.definitions.snapshot() else {
            return ViewFailure::Unavailable.into();
        };
        if snapshot.view(&self.key).is_err() {
            return ViewFailure::Unavailable.into();
        }
        snapshot.read_wire_view(name, resource, Value::Null, MAX_VIEW_RESULT_BYTES)
    }
}

pub(crate) struct SourceView {
    pub file: ApprovalFile,
    facet: SourceFacet,
}

impl SourceView {
    pub(crate) fn install(definitions: &ExtensionRegistry, file: ApprovalFile) -> Result<Self> {
        Ok(Self {
            file,
            facet: SourceFacet::install(definitions)?,
        })
    }
}

fn failure(error: &Error) -> ViewFailure {
    match error {
        Error::Denied(_) => ViewFailure::Denied,
        _ => ViewFailure::Unavailable,
    }
}

// Keep core's existing 4 KiB envelope reserve. Included names and constant
// errors are bounded by 16 * (97+64) bytes, safely inside that reserve.
const WIRE_LIMIT: usize = aw::headless::MAX_FRAME_BYTES - 1024;

pub(crate) fn append_agent(core: Value, names: &[String]) -> Result<Value> {
    // No Agent facets selected by this host.
    append(core, names, |_| ViewFailure::Unknown.into())
}

fn append(core: Value, names: &[String], render: impl Fn(&str) -> ViewOutcome) -> Result<Value> {
    let mut core = super::bounded_source_metadata(core)?;
    if names.is_empty() {
        return Ok(core);
    }
    let extensions = core
        .as_object_mut()
        .ok_or(Error::Storage("View core snapshot missing"))?;
    // Reserve each failure first. Replacing a value changes only its own
    // compact JSON length; never encode the entire page for each View.
    let unavailable = json!({"status":"error","code":"unavailable"});
    let reserved = json_len(&unavailable).expect("static View error");
    extensions.insert(
        "extensions".into(),
        Value::Object(
            names
                .iter()
                .map(|name| (name.clone(), unavailable.clone()))
                .collect(),
        ),
    );
    let mut used = json_len(&core).map_err(|_| Error::Protocol("View core encoding failed"))?;
    for name in names {
        let value = serde_json::to_value(render(name))
            .unwrap_or_else(|_| json!({"status":"error","code":"execution_failed"}));
        if let Ok(size) = json_len(&value) {
            let next = used - reserved + size;
            if next <= WIRE_LIMIT {
                core["extensions"][name] = value;
                used = next;
            }
        }
    }
    Ok(core)
}

/// Current host decision; read/encode under its original approval lease.
pub(crate) struct SourceViewContext<'a> {
    pub store: &'a SessionStore,
    pub actor: &'a PrincipalId,
    pub project: &'a str,
    pub view: Option<&'a SourceView>,
}

impl SourceViewContext<'_> {
    pub(crate) fn render<T: PartialEq>(
        &self,
        snapshot: &T,
        core: Value,
        names: &[String],
        fetch: impl FnOnce(&SourceMetadataApproval) -> Result<SourceMetadataView<T>>,
    ) -> Result<Value> {
        let approval = self
            .view
            .map(|view| view.file.read(self.store, self.actor, self.project))
            .transpose();
        let disclosed = match &approval {
            Ok(Some(approval)) => match fetch(approval.policy()) {
                Ok(view) if &view.snapshot == snapshot => {
                    if view.disclosed.is_empty() {
                        Err(ViewFailure::Denied)
                    } else {
                        Ok(view.disclosed)
                    }
                }
                Ok(_) => Err(ViewFailure::Unavailable), // snapshot raced
                Err(error) => Err(failure(&error)),
            },
            Ok(None) => Err(ViewFailure::Denied),
            Err(error) => Err(failure(error)),
        };
        // Existing opt-in inline identity output remains compatible. An
        // explicit View uses only the namespaced result, not two copies.
        let mut core = core;
        if !names.iter().any(|name| name == SOURCE_METADATA) {
            if let Ok(disclosed) = &disclosed {
                let mut enriched = core.clone();
                if super::enrich_source_metadata(&mut enriched, disclosed).is_ok() {
                    if let Ok(bounded) = super::bounded_source_metadata(enriched) {
                        core = bounded;
                    }
                }
            }
        }
        let resource = ApprovedSources(disclosed);
        append(core, names, |name| match self.view {
            Some(view) => view.facet.read(name, &resource),
            None if name == SOURCE_METADATA => ViewFailure::Denied.into(),
            None => ViewFailure::Unknown.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unwinding_wire_view_preserves_core_and_definition_cut() {
        struct PublishThenFail(std::sync::Mutex<Option<ExtensionRegistry>>);
        impl View for PublishThenFail {
            type Resource = ApprovedSources;
            type Query = ();
            type Output = ();
            fn read(&self, _: &ApprovedSources, _: ()) -> std::result::Result<(), ViewFailure> {
                let root = self.0.lock().unwrap().take().unwrap();
                root.register("fixture", Some(1), |s| {
                    s.wire_view("late", 1, SourceIdentityView)
                })
                .unwrap();
                panic!("private View diagnostic");
            }
        }
        let root = ExtensionRegistry::new();
        root.register("fixture", Some(0), |s| {
            s.wire_view(
                "fails",
                1,
                PublishThenFail(std::sync::Mutex::new(Some(root.clone()))),
            )?;
            s.wire_view("stable", 1, SourceIdentityView)
        })
        .unwrap();
        let names = ["fixture.fails", "fixture.late", "fixture.stable"].map(String::from);
        let resource = ApprovedSources(Err(ViewFailure::Denied));
        let core = json!({"ref":"fixture", "rev":1});
        let snapshot = root.snapshot().unwrap();
        let mut out = append(core.clone(), &names, |name| {
            snapshot.read_wire_view(name, &resource, Value::Null, MAX_VIEW_RESULT_BYTES)
        })
        .unwrap();
        assert_eq!(
            out.as_object_mut().unwrap().remove("extensions").unwrap(),
            json!({
                "fixture.fails":{"status":"error","code":"execution_failed"},
                "fixture.late":{"status":"error","code":"unknown"},
                "fixture.stable":{"status":"error","code":"denied"}
            })
        );
        assert_eq!(out, core);
        let fresh = root.snapshot().unwrap();
        assert_eq!(fresh.revision(), 2);
        assert_eq!(
            fresh.read_wire_view(
                "fixture.late",
                &resource,
                Value::Null,
                MAX_VIEW_RESULT_BYTES
            ),
            ViewFailure::Denied.into()
        );
    }

    #[test]
    fn include_errors_and_output_budget_preserve_authoritative_core() {
        let names = include(
            &json!({"include":["sources","missing.view",SOURCE_METADATA]}),
            true,
        )
        .unwrap();
        assert_eq!(names, ["missing.view", SOURCE_METADATA]);
        assert!(include(&json!({"include":["same","same"]}), false).is_err());
        assert!(include(&json!({"include":[42]}), false).is_err());
        let core = json!({"ref":"fixture","rev":1,"sources":[]});
        let root = ExtensionRegistry::new();
        let selected = SourceFacet::install(&root).unwrap();
        // Same type and resource, valid wire registration, no selection.
        root.register("missing", Some(1), |s| {
            s.wire_view("view", 1, SourceIdentityView)
        })
        .unwrap();
        let resource = ApprovedSources(Err(ViewFailure::Denied));
        assert_eq!(
            root.snapshot().unwrap().read_wire_view(
                "missing.view",
                &resource,
                Value::Null,
                MAX_VIEW_RESULT_BYTES
            ),
            ViewFailure::Denied.into()
        );
        let output = append(core.clone(), &names, |name| selected.read(name, &resource)).unwrap();
        assert_eq!(
            output["extensions"]["missing.view"],
            json!({"status":"error","code":"unknown"})
        );
        assert_eq!(
            output["extensions"][SOURCE_METADATA],
            json!({"status":"error","code":"denied"})
        );
        let mut actual = output;
        actual.as_object_mut().unwrap().remove("extensions");
        assert_eq!(actual, core);

        // Even a core near the original page limit has room for all bounded
        // error entries; enrichment must not invalidate a readable snapshot.
        let core = json!({"body":"x".repeat(aw::headless::MAX_FRAME_BYTES - 4200)});
        let names: Vec<_> = (0..MAX_VIEW_NAMES)
            .map(|i| format!("missing.{}{}", "x".repeat(84), i))
            .collect();
        let result = append_agent(core.clone(), &names).unwrap();
        assert!(serde_json::to_vec(&result).unwrap().len() <= WIRE_LIMIT);
        assert_eq!(result["body"], core["body"]);
        assert_eq!(
            result["extensions"].as_object().unwrap().len(),
            MAX_VIEW_NAMES
        );

        // Each escaped value fits alone, not together. Preserve request
        // order and charge the encoded bytes, not the raw string length.
        let result = append(core, &names[..2], |_| ViewOutcome::Ok {
            value: Value::String("\n".repeat(1024)),
        })
        .unwrap();
        assert_eq!(result["extensions"][&names[0]]["status"], "ok");
        assert_eq!(result["extensions"][&names[1]]["code"], "unavailable");
        assert!(serde_json::to_vec(&result).unwrap().len() <= WIRE_LIMIT);
    }
}
