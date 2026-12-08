//! Bounded composition metadata. References describe exact owner bindings; they
//! grant no authority and do not install, resolve or execute implementations.

use super::{values, DecimalU64, ValidationError};
use aw_agent_kernel::envelope::Budget;
use serde::{de, Deserialize, Deserializer, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

/// Latest authoring schema; schema 1 remains readable without an ordered Hook selection.
pub const HARNESS_DEFINITION_SCHEMA: u32 = 2;
pub const MAX_HARNESS_HOOKS: usize = 32;
pub const MAX_HARNESS_TOOLS: usize = 32;
pub const MAX_HARNESS_COMPONENTS: usize = 64;
pub const MAX_COMPONENT_DEPENDENCIES: usize = 32;
pub const MAX_COMPONENT_ID_BYTES: usize = 128;
pub const MAX_COMPONENT_REVISION_BYTES: usize = 256;
pub const MAX_HARNESS_INSTRUCTIONS: usize = 16;
pub const MAX_HARNESS_INSTRUCTION_BYTES: usize = 64 * 1024;
pub const MAX_HARNESS_SETTINGS: usize = 64;
pub const MAX_HARNESS_SETTING_BYTES: usize = 4 * 1024;
pub const MAX_HARNESS_DEFINITION_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ComponentRole {
    Context,
    Strategy,
    Route,
    Toolset,
    Tool,
    Hook,
    Action,
    Resource,
    View,
    Event,
    EventHandler,
    State,
    Setting,
    Evaluator,
    Provider,
    SourceDriver,
    SandboxDriver,
    VaultProvider,
}

/// Exact metadata identity. Revision tokens come from the owning implementation;
/// a transient publication generation is not an implementation revision.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ComponentRef {
    pub role: ComponentRole,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_COMPONENT_ID_BYTES)))]
    pub owner: String,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_COMPONENT_ID_BYTES)))]
    pub id: String,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_COMPONENT_REVISION_BYTES)))]
    pub revision: String,
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub contract_version: u32,
}
impl ComponentRef {
    pub fn validate(&self) -> Result<(), ValidationError> {
        values::identifier(&self.owner, MAX_COMPONENT_ID_BYTES)?;
        values::identifier(&self.id, MAX_COMPONENT_ID_BYTES)?;
        values::identifier(&self.revision, MAX_COMPONENT_REVISION_BYTES)?;
        if self.contract_version == 0 {
            return Err(ValidationError(
                "component contract version must be positive",
            ));
        }
        Ok(())
    }

    /// Same logical component, independent of implementation revision and contract version.
    pub fn same_component(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }

    fn identity(&self) -> (ComponentRole, &str, &str) {
        (self.role, &self.owner, &self.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ComponentBinding {
    pub component: ComponentRef,
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_COMPONENT_DEPENDENCIES)))]
    pub dependencies: Vec<ComponentRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessLimits {
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 32)))]
    pub max_model_rounds: u32,
    #[cfg_attr(feature = "schema", schemars(range(max = 128)))]
    pub max_tool_calls: u32,
    #[cfg_attr(feature = "schema", schemars(range(max = 64)))]
    pub max_children: u16,
    #[cfg_attr(feature = "schema", schemars(range(max = 8)))]
    pub max_depth: u8,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 1048576)))]
    pub max_output_bytes: u32,
}
impl HarnessLimits {
    pub fn validate(self) -> Result<(), ValidationError> {
        Budget::try_from(self).map(|_| ())
    }
}
impl TryFrom<HarnessLimits> for Budget {
    type Error = ValidationError;

    fn try_from(limits: HarnessLimits) -> Result<Self, Self::Error> {
        let budget = Self {
            max_model_rounds: limits.max_model_rounds,
            max_tool_calls: limits.max_tool_calls,
            max_children: limits.max_children,
            max_depth: limits.max_depth,
            max_output_bytes: usize::try_from(limits.max_output_bytes)
                .map_err(|_| ValidationError("harness output limit is not portable"))?,
        };
        if !budget.valid() {
            return Err(ValidationError(
                "harness limits exceed the original Budget bounds",
            ));
        }
        Ok(budget)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum HarnessSetting {
    Bool(bool),
    Text(#[cfg_attr(feature = "schema", schemars(length(max = MAX_HARNESS_SETTING_BYTES)))] String),
    Unsigned(DecimalU64),
}

/// Authoring value. Normalization resolves no aliases and performs no effects;
/// every component is already an exact owner-issued reference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessDefinition {
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 2)))]
    pub definition_schema: u32,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 128)))]
    pub name: String,
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(
        length(max = MAX_HARNESS_INSTRUCTIONS), inner(length(max = MAX_HARNESS_INSTRUCTION_BYTES))
    ))]
    pub instructions: Vec<String>,
    pub context: ComponentRef,
    pub strategy: ComponentRef,
    pub route: ComponentRef,
    pub toolset: ComponentRef,
    /// A ceiling on the selected Toolset's model declarations. Omission inherits
    /// that Toolset; an explicit empty set declares no tools.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_present"
    )]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "super::schema::harness_tools_schema")
    )]
    pub tools: Option<Vec<String>>,
    pub limits: HarnessLimits,
    #[serde(default, deserialize_with = "deserialize_settings")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "super::schema::harness_settings_schema")
    )]
    pub settings: BTreeMap<String, HarnessSetting>,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_HARNESS_COMPONENTS)))]
    pub components: Vec<ComponentBinding>,
    /// Schema 2 invocation order for harness-selected Hooks, after fixed host hooks.
    /// Schema 1 omits this field; an explicit empty list selects no harness Hooks.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_hooks"
    )]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "super::schema::harness_hooks_schema")
    )]
    pub hooks: Option<Vec<ComponentRef>>,
}

impl HarnessDefinition {
    /// Edit one declared implementation revision in a local draft, including its
    /// exact occurrences in roots, ordered Hooks and dependency edges. Other pins,
    /// contract versions and graph order stay unchanged. A stale or ambiguous
    /// declaration leaves the draft untouched. Preparation still validates the
    /// whole graph and the native owner still checks the implementation's dependencies.
    pub fn repin_component(
        &mut self,
        expected: &ComponentRef,
        revision: &str,
    ) -> Result<&ComponentRef, ValidationError> {
        expected.validate()?;
        values::identifier(revision, MAX_COMPONENT_REVISION_BYTES)?;
        let mut declarations = self
            .components
            .iter()
            .enumerate()
            .filter(|(_, binding)| binding.component.same_component(expected));
        let Some((index, binding)) = declarations.next() else {
            return Err(ValidationError("component is not declared in this draft"));
        };
        if &binding.component != expected || declarations.next().is_some() {
            return Err(ValidationError(
                "draft does not have the expected unique component pin",
            ));
        }
        for reference in [
            &mut self.context,
            &mut self.strategy,
            &mut self.route,
            &mut self.toolset,
        ]
        .into_iter()
        .chain(self.hooks.iter_mut().flatten())
        .chain(
            self.components
                .iter_mut()
                .flat_map(|binding| &mut binding.dependencies),
        ) {
            if reference == expected {
                revision.clone_into(&mut reference.revision);
            }
        }
        let edited = &mut self.components[index].component;
        revision.clone_into(&mut edited.revision);
        Ok(edited)
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        match (self.definition_schema, &self.hooks) {
            (1, None) | (2, Some(_)) => {}
            (1, Some(_)) => {
                return Err(ValidationError("schema 1 cannot declare ordered hooks"));
            }
            (2, None) => {
                return Err(ValidationError("schema 2 requires an explicit hooks array"));
            }
            _ => return Err(ValidationError("unsupported harness definition schema")),
        }
        validate_harness_name(&self.name)?;
        if self.instructions.len() > MAX_HARNESS_INSTRUCTIONS {
            return Err(ValidationError("too many harness instructions"));
        }
        let mut instruction_bytes = 0usize;
        for instruction in &self.instructions {
            text(instruction, MAX_HARNESS_INSTRUCTION_BYTES)?;
            instruction_bytes = instruction_bytes
                .checked_add(instruction.len())
                .filter(|bytes| *bytes <= MAX_HARNESS_INSTRUCTION_BYTES)
                .ok_or(ValidationError(
                    "harness instructions exceed their aggregate byte limit",
                ))?;
        }
        self.limits.validate()?;
        if let Some(tools) = &self.tools {
            validate_tools(tools)?;
        }
        if self.settings.len() > MAX_HARNESS_SETTINGS {
            return Err(ValidationError("too many harness settings"));
        }
        for (key, setting) in &self.settings {
            values::identifier(key, 64)?;
            if let HarnessSetting::Text(value) = setting {
                text(value, MAX_HARNESS_SETTING_BYTES)?;
            }
        }
        validate_inventory(&self.components)?;
        require_single_pins(&self.components)?;
        for (root, role) in [
            (&self.context, ComponentRole::Context),
            (&self.strategy, ComponentRole::Strategy),
            (&self.route, ComponentRole::Route),
            (&self.toolset, ComponentRole::Toolset),
        ] {
            root.validate()?;
            if root.role != role
                || !self
                    .components
                    .iter()
                    .any(|binding| &binding.component == root)
            {
                return Err(ValidationError(
                    "harness root does not match an exact declared role",
                ));
            }
        }
        if let Some(hooks) = &self.hooks {
            if hooks.len() > MAX_HARNESS_HOOKS {
                return Err(ValidationError("too many selected harness hooks"));
            }
            let mut selected = BTreeSet::new();
            for hook in hooks {
                if hook.role != ComponentRole::Hook {
                    return Err(ValidationError(
                        "ordered hook selection requires Hook references",
                    ));
                }
                hook.validate()?;
                if !selected.insert(hook)
                    || !self
                        .components
                        .iter()
                        .any(|binding| &binding.component == hook)
                {
                    return Err(ValidationError(
                        "ordered hook selection repeats a reference or uses an undeclared binding",
                    ));
                }
            }
        }
        encoded_bound(self)
    }

    pub fn normalize(mut self) -> Result<NormalizedHarness, ValidationError> {
        self.validate()?;
        sort_bindings(&mut self.components);
        if let Some(tools) = &mut self.tools {
            tools.sort_unstable();
        }
        Ok(NormalizedHarness(self))
    }
}

/// Checked immutable metadata. Construct only through HarnessDefinition::normalize;
/// serde cannot bypass validation by deserializing this wrapper.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct NormalizedHarness(HarnessDefinition);

impl NormalizedHarness {
    pub fn as_definition(&self) -> &HarnessDefinition {
        &self.0
    }

    pub fn into_definition(self) -> HarnessDefinition {
        self.0
    }

    /// Versioned canonical JSON: fixed struct fields, sorted maps and component
    /// sets, literal instruction/Hook order, and no floating-point values.
    /// Schema 1 retains its original bytes by omitting the absent Hook selection.
    pub fn canonical_json(&self) -> Result<Vec<u8>, ValidationError> {
        serde_json::to_vec(&self.0)
            .map_err(|_| ValidationError("harness canonical encoding failed"))
    }

    /// SHA-256 of canonical encoding with the definition schema's fixed domain.
    /// The digest describes metadata; it is not a revision reference or grant.
    pub fn digest(&self) -> Result<String, ValidationError> {
        self.canonical_json_with_digest().map(|(_, digest)| digest)
    }

    /// Encode once when the caller needs both the canonical payload and its digest.
    pub fn canonical_json_with_digest(&self) -> Result<(Vec<u8>, String), ValidationError> {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        match self.0.definition_schema {
            1 => hash.update(b"aw.harness.definition.v1\0"),
            2 => hash.update(b"aw.harness.definition.v2\0"),
            _ => return Err(ValidationError("unsupported harness definition schema")),
        }
        let bytes = self.canonical_json()?;
        hash.update(&bytes);
        Ok((bytes, format!("{:x}", hash.finalize())))
    }

    pub fn diff(&self, after: &Self) -> HarnessDiff {
        let before = &self.0;
        let after = &after.0;
        let fields = [
            (
                HarnessField::DefinitionSchema,
                before.definition_schema != after.definition_schema,
            ),
            (HarnessField::Name, before.name != after.name),
            (
                HarnessField::Instructions,
                before.instructions != after.instructions,
            ),
            (HarnessField::Context, before.context != after.context),
            (HarnessField::Strategy, before.strategy != after.strategy),
            (HarnessField::Route, before.route != after.route),
            (HarnessField::Toolset, before.toolset != after.toolset),
            (HarnessField::Tools, before.tools != after.tools),
            (HarnessField::Hooks, before.hooks != after.hooks),
            (HarnessField::Limits, before.limits != after.limits),
        ]
        .into_iter()
        .filter_map(|(field, changed)| changed.then_some(field))
        .collect();
        let settings = before
            .settings
            .keys()
            .chain(after.settings.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|key| before.settings.get(*key) != after.settings.get(*key))
            .cloned()
            .collect();
        let before_components = before
            .components
            .iter()
            .map(|binding| (binding.component.identity(), binding))
            .collect::<BTreeMap<_, _>>();
        let after_components = after
            .components
            .iter()
            .map(|binding| (binding.component.identity(), binding))
            .collect::<BTreeMap<_, _>>();
        let components = before_components
            .keys()
            .chain(after_components.keys())
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|key| before_components.get(key) != after_components.get(key))
            .map(|(role, owner, id)| ComponentChange {
                role,
                owner: owner.to_owned(),
                id: id.to_owned(),
            })
            .collect();
        HarnessDiff {
            fields,
            settings,
            components,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum HarnessField {
    DefinitionSchema,
    Name,
    Instructions,
    Context,
    Strategy,
    Route,
    Toolset,
    Tools,
    Hooks,
    Limits,
}

/// A changed logical component. Includes changes to its exact pin or dependencies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ComponentChange {
    pub role: ComponentRole,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_COMPONENT_ID_BYTES)))]
    pub owner: String,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_COMPONENT_ID_BYTES)))]
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessDiff {
    #[cfg_attr(feature = "schema", schemars(length(max = 10), extend("uniqueItems" = true)))]
    pub fields: Vec<HarnessField>,
    #[cfg_attr(feature = "schema", schemars(
        length(max = MAX_HARNESS_SETTINGS * 2), inner(length(min = 1, max = 64), regex(pattern = "^[A-Za-z0-9._:-]+$")),
        extend("uniqueItems" = true)
    ))]
    pub settings: Vec<String>,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_HARNESS_COMPONENTS * 2), extend("uniqueItems" = true)))]
    pub components: Vec<ComponentChange>,
}
impl HarnessDiff {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.settings.is_empty() && self.components.is_empty()
    }
}

/// Normalize one composition: each logical component must have a single exact pin.
pub fn normalize_component_bindings(
    bindings: Vec<ComponentBinding>,
) -> Result<Vec<ComponentBinding>, ValidationError> {
    let bindings = normalize_installed_bindings(bindings)?;
    require_single_pins(&bindings)?;
    Ok(bindings)
}

/// Normalize an installation inventory. Alternative revisions may coexist, but
/// each exact pin has one declaration and all dependency edges must resolve exactly.
/// This checks metadata, not installed code or authority.
pub fn normalize_installed_bindings(
    mut bindings: Vec<ComponentBinding>,
) -> Result<Vec<ComponentBinding>, ValidationError> {
    validate_inventory(&bindings)?;
    encoded_bound(&bindings)?;
    sort_bindings(&mut bindings);
    Ok(bindings)
}

fn sort_bindings(bindings: &mut [ComponentBinding]) {
    bindings.sort_unstable_by(|left, right| left.component.cmp(&right.component));
    for binding in bindings {
        binding.dependencies.sort_unstable();
    }
}

fn require_single_pins(bindings: &[ComponentBinding]) -> Result<(), ValidationError> {
    let mut identities = BTreeSet::new();
    if bindings
        .iter()
        .any(|b| !identities.insert(b.component.identity()))
    {
        return Err(ValidationError(
            "duplicate or conflicting logical component binding",
        ));
    }
    Ok(())
}

fn validate_inventory(bindings: &[ComponentBinding]) -> Result<(), ValidationError> {
    if bindings.len() > MAX_HARNESS_COMPONENTS {
        return Err(ValidationError("too many harness components"));
    }
    let mut exact = BTreeMap::new();
    for (index, binding) in bindings.iter().enumerate() {
        binding.component.validate()?;
        if exact.insert(&binding.component, index).is_some() {
            return Err(ValidationError("duplicate exact component binding"));
        }
        if binding.dependencies.len() > MAX_COMPONENT_DEPENDENCIES {
            return Err(ValidationError("too many component dependencies"));
        }
        let mut dependencies = BTreeSet::new();
        for dependency in &binding.dependencies {
            dependency.validate()?;
            if !dependencies.insert(dependency) {
                return Err(ValidationError("duplicate component dependency"));
            }
        }
    }
    let mut states = vec![0; bindings.len()];
    for index in 0..bindings.len() {
        visit(index, bindings, &exact, &mut states)?;
    }
    Ok(())
}

fn visit(
    index: usize,
    bindings: &[ComponentBinding],
    exact: &BTreeMap<&ComponentRef, usize>,
    states: &mut [u8],
) -> Result<(), ValidationError> {
    match states[index] {
        1 => return Err(ValidationError("component dependencies contain a cycle")),
        2 => return Ok(()),
        _ => {}
    }
    states[index] = 1;
    for dependency in &bindings[index].dependencies {
        let dependency = exact.get(dependency).copied().ok_or(ValidationError(
            "component dependency is not exactly declared",
        ))?;
        visit(dependency, bindings, exact, states)?;
    }
    states[index] = 2;
    Ok(())
}

pub(super) fn validate_tools(tools: &[String]) -> Result<(), ValidationError> {
    if tools.len() > MAX_HARNESS_TOOLS {
        return Err(ValidationError("too many model tools"));
    }
    for (index, name) in tools.iter().enumerate() {
        if !aw_agent_kernel::capability::valid_name(name) || tools[..index].contains(name) {
            return Err(ValidationError("invalid or duplicate model tool name"));
        }
    }
    Ok(())
}

/// Distinguish an omitted field from every explicit value accepted by T.
pub(super) fn deserialize_present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

pub(super) fn validate_harness_name(value: &str) -> Result<(), ValidationError> {
    text(value, 128)?;
    if value.trim().is_empty() {
        return Err(ValidationError("harness name must not be empty"));
    }
    Ok(())
}

pub(super) fn text(value: &str, max: usize) -> Result<(), ValidationError> {
    if value.len() > max
        || value
            .chars()
            .any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
    {
        return Err(ValidationError(
            "harness text contains unsupported bytes or exceeds its bound",
        ));
    }
    Ok(())
}

fn encoded_bound(value: &impl Serialize) -> Result<(), ValidationError> {
    crate::bounded_json::encoded_size(value, MAX_HARNESS_DEFINITION_BYTES).map(|_| ())
}

fn deserialize_settings<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<String, HarnessSetting>, D::Error>
where
    D: Deserializer<'de>,
{
    struct Settings;
    impl<'de> de::Visitor<'de> for Settings {
        type Value = BTreeMap<String, HarnessSetting>;
        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a bounded object of distinct harness settings")
        }
        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: de::MapAccess<'de>,
        {
            let mut settings = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<String, HarnessSetting>()? {
                if settings.len() == MAX_HARNESS_SETTINGS {
                    return Err(de::Error::custom("too many harness settings"));
                }
                if settings.insert(key, value).is_some() {
                    return Err(de::Error::custom("duplicate harness setting key"));
                }
            }
            Ok(settings)
        }
    }
    deserializer.deserialize_map(Settings)
}

fn deserialize_hooks<'de, D>(deserializer: D) -> Result<Option<Vec<ComponentRef>>, D::Error>
where
    D: Deserializer<'de>,
{
    // Missing fields use serde's default; a supplied null is not legacy absence.
    let hooks = Vec::<ComponentRef>::deserialize(deserializer)?;
    if hooks.len() > MAX_HARNESS_HOOKS {
        return Err(de::Error::custom("too many selected harness hooks"));
    }
    Ok(Some(hooks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{
        decode_request, Call, OperationKey, PrepareHarnessRequest, Request, RequestId,
    };

    fn definition() -> HarnessDefinition {
        let refs = [
            ComponentRole::Context,
            ComponentRole::Strategy,
            ComponentRole::Route,
            ComponentRole::Toolset,
        ]
        .map(|role| ComponentRef {
            role,
            owner: "test.owner".into(),
            id: "default".into(),
            revision: "exact-implementation-1".into(),
            contract_version: 1,
        });
        let components = refs
            .iter()
            .cloned()
            .map(|component| ComponentBinding {
                component,
                dependencies: Vec::new(),
            })
            .collect();
        HarnessDefinition {
            definition_schema: 1,
            tools: None,
            name: "Native authoring".into(),
            instructions: vec![
                "  Preserve this instruction.\n".into(),
                "Then verify.".into(),
            ],
            context: refs[0].clone(),
            strategy: refs[1].clone(),
            route: refs[2].clone(),
            toolset: refs[3].clone(),
            limits: HarnessLimits {
                max_model_rounds: 8,
                max_tool_calls: 32,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 4096,
            },
            settings: BTreeMap::new(),
            components,
            hooks: None,
        }
    }

    #[test]
    fn model_tool_names_are_a_canonical_optional_ceiling() {
        use crate::wire::HarnessChanges;
        use serde_json::json;
        let base = definition().normalize().unwrap();
        let edit = |value| {
            serde_json::from_value::<HarnessChanges>(value)
                .unwrap()
                .apply(base.as_definition().clone())
                .unwrap()
                .normalize()
                .unwrap()
        };
        let subset = edit(json!({"tools":["write","read"]}));
        assert_eq!(
            subset.as_definition().tools.as_deref().unwrap(),
            ["read", "write"]
        );
        assert_eq!(
            subset.digest().unwrap(),
            edit(json!({"tools":["read","write"]})).digest().unwrap()
        );
        assert_eq!(base.diff(&subset).fields, [HarnessField::Tools]);
        let empty = edit(json!({"tools":[]}));
        assert_ne!(base.digest().unwrap(), empty.digest().unwrap());
        let keep: HarnessChanges = serde_json::from_value(json!({"name":"renamed"})).unwrap();
        assert_eq!(
            serde_json::to_string(&keep).unwrap(),
            r#"{"name":"renamed"}"#
        );
        assert_eq!(
            keep.apply(empty.as_definition().clone()).unwrap().tools,
            Some(vec![])
        );
        let reset: HarnessChanges = serde_json::from_value(json!({"tools":null})).unwrap();
        assert_eq!(serde_json::to_value(&reset).unwrap(), json!({"tools":null}));
        assert_eq!(
            reset.apply(subset.into_definition()).unwrap(),
            base.as_definition().clone()
        );
        for tools in [
            vec!["x", "x"],
            vec!["a:b"],
            vec![""],
            vec!["a"; MAX_HARNESS_TOOLS + 1],
        ] {
            let changes: HarnessChanges = serde_json::from_value(json!({"tools":tools})).unwrap();
            assert!(changes.validate().is_err());
        }
        let mut wire = serde_json::to_value(base.as_definition()).unwrap();
        assert!(wire.get("tools").is_none());
        wire["tools"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<HarnessDefinition>(wire).is_err());
        #[cfg(feature = "schema")]
        {
            let schema = HarnessDefinition::schema();
            let tools = &schema["properties"]["tools"];
            assert_eq!(tools["type"], "array");
            assert_eq!(tools["maxItems"], MAX_HARNESS_TOOLS);
            assert_eq!(tools["uniqueItems"], true);
            let changes = crate::wire::schema::input_schema::<HarnessChanges>();
            assert_eq!(
                changes["properties"]["tools"]["type"],
                json!(["array", "null"])
            );
        }
    }

    #[test]
    fn append_skill_requires_a_portable_name_and_an_owner_supplied_instruction() {
        use crate::wire::HarnessChanges;
        use serde_json::json;

        let edit = |name: &str| HarnessChanges {
            append_skill: Some(name.to_owned()),
            ..Default::default()
        };
        for name in [
            "",
            ".private",
            "-option",
            "_hidden",
            "a/b",
            "é",
            "a:b",
            &"a".repeat(65),
        ] {
            assert!(edit(name).validate().is_err(), "{name:?}");
        }
        assert!(edit(&"0".repeat(64)).validate().is_ok());
        assert!(serde_json::from_value::<HarnessChanges>(json!({"append_skill":null})).is_err());
        let name = "9.Sample-v1_local";
        let body = "Observe π.\n";
        let mut base = definition();
        base.instructions = vec!["base".into()];
        let changes = HarnessChanges {
            append_instruction: Some("extra".into()),
            ..edit(name)
        };
        assert!(changes.clone().apply(base.clone()).is_err());
        let catalog = BTreeMap::from([(name.into(), body.into())]);
        let draft = changes
            .clone()
            .apply_with_skills(base.clone(), &catalog)
            .unwrap();
        assert_eq!(draft.instructions, ["base", "extra", body]);
        let oversized =
            BTreeMap::from([(name.into(), "x".repeat(MAX_HARNESS_INSTRUCTION_BYTES + 1))]);
        assert!(changes
            .clone()
            .apply_with_skills(base.clone(), &oversized)
            .is_err());
        let full = BTreeMap::from([(name.into(), "x".repeat(MAX_HARNESS_INSTRUCTION_BYTES))]);
        assert!(changes
            .apply_with_skills(base, &full)
            .unwrap()
            .normalize()
            .is_err());
        #[cfg(feature = "schema")]
        {
            let schema = crate::wire::schema::input_schema::<HarnessChanges>();
            let field = &schema["properties"]["append_skill"];
            assert_eq!(field["type"], "string");
            assert_eq!(field["maxLength"], 64);
            assert_eq!(field["pattern"], "^[A-Za-z0-9][A-Za-z0-9._-]*$");
        }
    }

    #[test]
    fn fork_edit_repins_dependencies_and_selected_hooks_without_partial_edits() {
        let mut draft = definition();
        let hooks = ["filter", "audit"].map(|id| ComponentRef {
            role: ComponentRole::Hook,
            id: id.into(),
            ..draft.context.clone()
        });
        draft.definition_schema = 2;
        draft.hooks = Some(hooks.to_vec());
        draft.components[0].dependencies.extend(hooks.clone());
        draft
            .components
            .extend(hooks.iter().cloned().map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            }));
        let before = draft.clone();
        assert!(draft
            .repin_component(&hooks[0], "invalid revision")
            .is_err());
        assert_eq!(draft, before);
        let next = draft
            .repin_component(&hooks[0], "native-2")
            .unwrap()
            .clone();
        let order = [next, hooks[1].clone()];
        assert_eq!(draft.hooks.as_deref(), Some(order.as_slice()));
        assert_eq!(draft.components[0].dependencies, order);
        draft.validate().unwrap();
        let unchanged = draft.clone();
        assert!(draft.repin_component(&hooks[0], "native-3").is_err());
        assert_eq!(draft, unchanged);
        draft.components.push(before.components[4].clone());
        let ambiguous = draft.clone();
        assert!(draft.repin_component(&order[0], "native-3").is_err());
        assert_eq!(draft, ambiguous);
    }

    #[test]
    fn canonical_composition_preserves_order_and_rejects_ambiguous_or_unbounded_metadata() {
        let mut definition = definition();
        definition.components[0].dependencies =
            vec![definition.route.clone(), definition.toolset.clone()];
        definition.components[1].dependencies = vec![definition.context.clone()];
        let normalized = definition.clone().normalize().unwrap();
        let (canonical, digest) = normalized.canonical_json_with_digest().unwrap();
        assert_eq!(
            digest,
            "be5a6cde60c2727621c7ad7cbc58493938c902e90ef92952ed7ddad1037f7352"
        );
        assert!(serde_json::from_slice::<serde_json::Value>(&canonical)
            .unwrap()
            .get("hooks")
            .is_none());
        let mut reordered = definition.clone();
        reordered.components.reverse();
        for binding in &mut reordered.components {
            binding.dependencies.reverse();
        }
        let reordered = reordered.normalize().unwrap();
        assert_eq!(canonical, reordered.canonical_json().unwrap());
        assert!(normalized.diff(&reordered).is_empty());
        assert_eq!(
            serde_json::from_slice::<HarnessDefinition>(&canonical)
                .unwrap()
                .normalize()
                .unwrap(),
            normalized,
        );
        assert_eq!(
            normalized.as_definition().instructions[0],
            "  Preserve this instruction.\n",
        );

        let mut changed = definition.clone();
        changed.instructions.swap(0, 1);
        changed.strategy.revision = "exact-implementation-2".into();
        changed.components[1].component = changed.strategy.clone();
        changed.components[0].dependencies.pop();
        changed
            .settings
            .insert("review".into(), HarnessSetting::Bool(true));
        let diff = normalized.diff(&changed.normalize().unwrap());
        assert_eq!(
            diff.fields,
            vec![HarnessField::Instructions, HarnessField::Strategy]
        );
        assert_eq!(diff.settings, vec!["review"]);
        assert_eq!(
            diff.components
                .iter()
                .map(|change| change.role)
                .collect::<Vec<_>>(),
            vec![ComponentRole::Context, ComponentRole::Strategy],
        );

        let mut invalid = definition.clone();
        invalid.components[2]
            .dependencies
            .push(invalid.context.clone());
        assert!(invalid.normalize().is_err()); // context -> route -> context
        let mut invalid = definition.clone();
        invalid.components.pop();
        assert!(invalid.normalize().is_err());
        let mut invalid = definition.clone();
        let mut conflicting = invalid.components[0].clone();
        conflicting.component.revision = "another-exact-pin".into();
        invalid.components.push(conflicting.clone());
        assert!(normalize_component_bindings(invalid.components.clone()).is_err());
        let mut inventory = normalize_installed_bindings(invalid.components.clone()).unwrap();
        assert!(invalid.normalize().is_err());
        conflicting.dependencies.clear();
        inventory.push(conflicting); // same exact pin cannot claim a second manifest
        assert!(normalize_installed_bindings(inventory).is_err());
        let mut invalid = definition.clone();
        invalid.components[0]
            .dependencies
            .push(invalid.route.clone());
        assert!(invalid.normalize().is_err());
        let mut invalid = definition.clone();
        invalid.context = invalid.route.clone();
        assert!(invalid.normalize().is_err());
        let mut invalid = definition.clone();
        invalid.definition_schema = HARNESS_DEFINITION_SCHEMA + 1;
        assert!(invalid.normalize().is_err());
        let mut invalid = definition.clone();
        invalid.limits.max_model_rounds = 33;
        assert!(invalid.normalize().is_err());

        let mut oversized = definition.clone();
        oversized.instructions = vec!["i".repeat(4096); 16];
        for index in 0..20 {
            oversized.settings.insert(
                format!("setting-{index}"),
                HarnessSetting::Text("s".repeat(MAX_HARNESS_SETTING_BYTES)),
            );
        }
        assert!(oversized.normalize().is_err());
        let mut escaped = definition.clone();
        escaped.instructions = vec!["\\".repeat(MAX_HARNESS_INSTRUCTION_BYTES)];
        assert!(escaped.normalize().is_err());
        let duplicate_settings = serde_json::to_string(&definition).unwrap().replace(
            "\"settings\":{}",
            "\"settings\":{\"same\":{\"kind\":\"bool\",\"value\":true},\"same\":{\"kind\":\"bool\",\"value\":false}}",
        );
        assert!(serde_json::from_str::<HarnessDefinition>(&duplicate_settings).is_err());

        // Schema 2 commits the selected invocation sequence, independently of
        // canonical component-set ordering. Explicit empty differs from legacy.
        let hooks = ["first", "second"].map(|id| ComponentRef {
            role: ComponentRole::Hook,
            owner: "test.owner".into(),
            id: id.into(),
            revision: "native-1".into(),
            contract_version: 1,
        });
        let mut explicit = definition.clone();
        explicit.definition_schema = HARNESS_DEFINITION_SCHEMA;
        explicit.hooks = Some(hooks.to_vec());
        explicit
            .components
            .extend(hooks.iter().cloned().map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            }));
        let ordered = explicit.clone().normalize().unwrap();
        let mut reversed = explicit.clone();
        reversed.hooks.as_mut().unwrap().reverse();
        let reversed = reversed.normalize().unwrap();
        assert_ne!(ordered.digest().unwrap(), reversed.digest().unwrap());
        let order_diff = ordered.diff(&reversed);
        assert_eq!(order_diff.fields, vec![HarnessField::Hooks]);
        assert!(order_diff.components.is_empty());
        order_diff.validate().unwrap();
        let mut reordered = explicit.clone();
        reordered.components.reverse();
        assert_eq!(
            ordered.digest().unwrap(),
            reordered.normalize().unwrap().digest().unwrap()
        );
        let request = Request::new(
            RequestId::new("ordered-hooks").unwrap(),
            Call::HarnessesPrepare(Box::new(PrepareHarnessRequest {
                definition: ordered.as_definition().clone(),
            })),
            Some(OperationKey::new("prepare:ordered-hooks").unwrap()),
        )
        .unwrap();
        assert_eq!(
            decode_request(&serde_json::to_vec(&request).unwrap()).unwrap(),
            request
        );
        let mut empty = definition.clone();
        empty.definition_schema = 2;
        empty.hooks = Some(vec![]);
        let empty = empty.normalize().unwrap();
        assert_ne!(normalized.digest().unwrap(), empty.digest().unwrap());
        let schema_diff = normalized.diff(&empty);
        assert_eq!(
            schema_diff.fields,
            vec![HarnessField::DefinitionSchema, HarnessField::Hooks]
        );
        schema_diff.validate().unwrap();
        assert!(schema_diff.components.is_empty());
        assert_eq!(
            empty.diff(&normalized).fields,
            vec![HarnessField::DefinitionSchema, HarnessField::Hooks]
        );
        assert_eq!(
            serde_json::to_value(empty.as_definition()).unwrap()["hooks"],
            serde_json::json!([])
        );
        let mut undeclared = hooks[0].clone();
        undeclared.revision = "native-2".into();
        for selection in [
            None,
            Some(vec![hooks[0].clone(), hooks[0].clone()]),
            Some(vec![definition.strategy.clone()]),
            Some(vec![undeclared]),
            Some(vec![hooks[0].clone(); MAX_HARNESS_HOOKS + 1]),
        ] {
            let mut invalid = explicit.clone();
            invalid.hooks = selection;
            assert!(invalid.normalize().is_err());
        }
        let mut legacy_with_selection = definition.clone();
        legacy_with_selection.hooks = Some(vec![]);
        assert!(legacy_with_selection.normalize().is_err());
        for value in [definition.clone(), explicit] {
            let mut value = serde_json::to_value(value).unwrap();
            value["hooks"] = serde_json::Value::Null;
            assert!(serde_json::from_value::<HarnessDefinition>(value).is_err());
        }

        let kernel = Budget::try_from(definition.limits).unwrap();
        assert!(kernel.valid());
        assert!(normalize_component_bindings(Vec::new()).unwrap().is_empty());

        #[cfg(feature = "schema")]
        {
            let schema = HarnessDefinition::schema();
            assert_eq!(schema["additionalProperties"], false);
            assert_eq!(schema["properties"]["definition_schema"]["maximum"], 2);
            assert_eq!(schema["properties"]["hooks"]["type"], "array");
            assert_eq!(schema["properties"]["hooks"]["maxItems"], MAX_HARNESS_HOOKS);
            assert!(!schema["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|field| field == "hooks"));
            assert_eq!(
                schema["properties"]["components"]["maxItems"],
                MAX_HARNESS_COMPONENTS
            );
            assert_eq!(
                schema["properties"]["instructions"]["maxItems"],
                MAX_HARNESS_INSTRUCTIONS
            );
            assert_eq!(
                schema["properties"]["settings"]["maxProperties"],
                MAX_HARNESS_SETTINGS
            );
        }
    }
}
