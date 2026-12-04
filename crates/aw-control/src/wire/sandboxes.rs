//! The optional read-only `sandboxes.list` control contract.
//! The Store owns Project authorization and handle order. No Agent ACL, layout,
//! SourceBinding or execution authority is conveyed by this page.

use super::{positive, DecimalU64, ProjectRef, SandboxRef, ValidationError};
use serde::{Deserialize, Deserializer, Serialize};

/// The v2 page ceiling; the original v1/Store list keeps its own limit.
pub const MAX_SANDBOX_LIST: u16 = 200;
// SourceDriver's hard read bound, not a host's (possibly lower) admission limit.
const MAX_SOURCE_COUNT: u16 = 1024;

fn default_limit() -> u16 {
    64
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Omitted Project selects the bound Project. The cursor is an exclusive Sandbox
/// ref in that Project, not a snapshot token or permission to read another page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ListSandboxesRequest {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "ProjectRef"))]
    pub project: Option<ProjectRef>,
    #[serde(default = "default_limit")]
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_SANDBOX_LIST)))]
    pub limit: u16,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "SandboxRef"))]
    pub cursor: Option<SandboxRef>,
}

impl ListSandboxesRequest {
    pub(super) fn validate(&self) -> Result<(), ValidationError> {
        if !(1..=MAX_SANDBOX_LIST).contains(&self.limit) {
            return Err(ValidationError("invalid Sandbox page limit"));
        }
        if self
            .project
            .as_ref()
            .zip(self.cursor.as_ref())
            .is_some_and(|(p, c)| p.as_str() != c.project_ref())
        {
            return Err(ValidationError(
                "Sandbox cursor differs from requested Project",
            ));
        }
        Ok(())
    }

    /// Structural scope check only. The caller's current Project comes from the
    /// host binding, never the request. A read still needs current Store authority.
    pub fn validate_for(&self, current_project: &ProjectRef) -> Result<(), ValidationError> {
        self.validate()?;
        if self.project.as_ref().is_some_and(|p| p != current_project)
            || self
                .cursor
                .as_ref()
                .is_some_and(|r| r.project_ref() != current_project.as_str())
        {
            return Err(ValidationError(
                "Sandbox list is outside the current Project",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SandboxLifecycle {
    Open,
    Closed,
}

/// The existing list projection, with v2 decimal revision encoding. Even an
/// open Sandbox is not a claim that its sources or execution layout are usable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SandboxSummary {
    #[serde(rename = "ref")]
    pub sandbox_ref: SandboxRef,
    pub project: ProjectRef,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = super::schema::POSITIVE_DECIMAL)))]
    pub rev: DecimalU64,
    pub lifecycle: SandboxLifecycle,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "super::schema::RequiredNullable<SandboxRef>")
    )]
    pub parent: Option<SandboxRef>,
    #[cfg_attr(feature = "schema", schemars(range(max = MAX_SOURCE_COUNT)))]
    pub source_count: u16,
}

impl SandboxSummary {
    pub(crate) fn validate_in(&self, project: &ProjectRef) -> Result<(), ValidationError> {
        positive(self.rev)?;
        if &self.project != project
            || self.sandbox_ref.project_ref() != project.as_str()
            || self
                .parent
                .as_ref()
                .is_some_and(|r| r.project_ref() != project.as_str() || r == &self.sandbox_ref)
            || self.source_count > MAX_SOURCE_COUNT
        {
            return Err(ValidationError("invalid Sandbox summary"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SandboxPage {
    pub project: ProjectRef,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_SANDBOX_LIST)))]
    pub items: Vec<SandboxSummary>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "super::schema::RequiredNullable<SandboxRef>")
    )]
    pub next_cursor: Option<SandboxRef>,
}

impl SandboxPage {
    /// Correlate a bounded response to both the requested range and the original
    /// host scope. A full page returns its final ref, even at end of list.
    pub fn validate_for(
        &self,
        request: &ListSandboxesRequest,
        current_project: &ProjectRef,
    ) -> Result<(), ValidationError> {
        if &self.project != current_project {
            return Err(ValidationError("Sandbox page differs from bound Project"));
        }
        self.validate()?;
        self.validate_range(request)
    }

    pub(super) fn validate(&self) -> Result<(), ValidationError> {
        if self.items.len() > usize::from(MAX_SANDBOX_LIST) {
            return Err(ValidationError("invalid Sandbox page scope or size"));
        }
        let mut previous = None;
        for row in &self.items {
            row.validate_in(&self.project)?;
            if previous.is_some_and(|r| r >= &row.sandbox_ref) {
                return Err(ValidationError("invalid Sandbox list row or order"));
            }
            previous = Some(&row.sandbox_ref);
        }
        if self.next_cursor.is_some() && self.next_cursor.as_ref() != previous {
            return Err(ValidationError("invalid Sandbox page continuation"));
        }
        Ok(())
    }

    pub(super) fn validate_range(
        &self,
        request: &ListSandboxesRequest,
    ) -> Result<(), ValidationError> {
        request.validate_for(&self.project)?;
        let limit = usize::from(request.limit);
        if self.items.len() > limit
            || (self.items.len() == limit) != self.next_cursor.is_some()
            || request
                .cursor
                .as_ref()
                .zip(self.items.first())
                .is_some_and(|(after, row)| after >= &row.sandbox_ref)
        {
            return Err(ValidationError("invalid Sandbox page continuation"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json, to_value};

    #[test]
    fn list_correlates_redacted_rows_to_the_bound_project_and_exclusive_range() {
        let project = ProjectRef::new("/d:d/i:i/p:p").unwrap();
        let other = ProjectRef::new("/d:d/i:i/p:other").unwrap();
        let sandbox = |p: &ProjectRef, id: &str| SandboxRef::new(format!("{p}/s:{id}")).unwrap();
        let implicit: ListSandboxesRequest = from_value(json!({})).unwrap();
        assert_eq!(implicit.limit, 64);
        let mut request = ListSandboxesRequest {
            limit: 1,
            ..implicit
        };
        let r = sandbox(&project, "10");
        let row = json!({"ref":r,"project":project,"rev":u64::MAX.to_string(),
            "lifecycle":"closed","parent":sandbox(&project, "0"),"source_count":2});
        let wire = json!({"project":project,"items":[row],"next_cursor":r});
        let mut page: SandboxPage = from_value(wire.clone()).unwrap();
        assert_eq!(to_value(&page).unwrap(), wire);
        page.validate_for(&request, &project).unwrap();
        assert!(page.validate_for(&request, &other).is_err());
        request.project = Some(other.clone());
        assert!(request.validate_for(&project).is_err());
        request.project = Some(project.clone());
        request.cursor = Some(sandbox(&other, "0"));
        assert!(request.validate_for(&project).is_err());
        request.cursor = Some(sandbox(&project, "1"));
        page.validate_for(&request, &project).unwrap();
        request.cursor = page.next_cursor.clone();
        assert!(page.validate_for(&request, &project).is_err()); // same row again
        request.cursor = None;
        page.items[0].parent = Some(sandbox(&other, "0"));
        assert!(page.validate_for(&request, &project).is_err());
        page.items[0].parent = None;
        page.next_cursor = None;
        assert!(page.validate_for(&request, &project).is_err()); // full page needs final ref
        request.limit = 2;
        page.validate_for(&request, &project).unwrap();
        page.items.clear();
        request.cursor = Some(r);
        page.validate_for(&request, &project).unwrap(); // empty continuation page is valid

        for invalid in [
            json!({"caller":"owner"}),
            json!({"include":["sources"]}),
            json!({"project":null}),
            json!({"cursor":"."}),
        ] {
            assert!(from_value::<ListSandboxesRequest>(invalid).is_err());
        }
        for limit in [0, MAX_SANDBOX_LIST + 1] {
            request.limit = limit;
            assert!(request.validate_for(&project).is_err());
        }
        for (field, value) in [
            ("rev", json!(1)),
            ("tool_root", json!("/private")),
            ("sources", json!([])),
        ] {
            let mut invalid = wire.clone();
            invalid["items"][0][field] = value;
            assert!(from_value::<SandboxPage>(invalid).is_err());
        }
        assert!(from_value::<SandboxPage>(json!({"project":project,"items":[]})).is_err());
    }

    #[cfg(feature = "schema")]
    #[test]
    fn list_schemas_preserve_bounds_and_required_nullable_fields() {
        let request = schemars::schema_for!(ListSandboxesRequest).to_value();
        assert_eq!(request["additionalProperties"], false);
        assert_eq!(request["properties"]["limit"]["maximum"], MAX_SANDBOX_LIST);
        assert_eq!(request["properties"]["limit"]["default"], 64);
        assert!(request.get("required").is_none());
        let page = schemars::schema_for!(SandboxPage).to_value();
        assert_eq!(page["properties"]["items"]["maxItems"], MAX_SANDBOX_LIST);
        assert!(page["required"]
            .as_array()
            .unwrap()
            .contains(&json!("next_cursor")));
        let row = &page["$defs"]["SandboxSummary"];
        assert_eq!(row["additionalProperties"], false);
        assert_eq!(
            row["properties"]["source_count"]["maximum"],
            MAX_SOURCE_COUNT
        );
        assert!(row["required"]
            .as_array()
            .unwrap()
            .contains(&json!("parent")));
    }
}
