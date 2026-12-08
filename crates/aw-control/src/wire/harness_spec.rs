use super::{
    harness, Call, ComponentRef, HarnessDefinition, HarnessLimits, HarnessRevisionRef,
    PrepareHarnessRequest, ValidationError,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One candidate publication, either from a complete composition or from an exact private revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HarnessSpec {
    Definition(Box<PrepareHarnessRequest>),
    Derived(Box<DeriveHarnessRequest>),
}

impl From<HarnessDefinition> for HarnessSpec {
    fn from(definition: HarnessDefinition) -> Self {
        Self::Definition(Box::new(PrepareHarnessRequest { definition }))
    }
}

impl From<PrepareHarnessRequest> for HarnessSpec {
    fn from(request: PrepareHarnessRequest) -> Self {
        Self::Definition(Box::new(request))
    }
}

impl From<DeriveHarnessRequest> for HarnessSpec {
    fn from(request: DeriveHarnessRequest) -> Self {
        Self::Derived(Box::new(request))
    }
}

impl From<HarnessSpec> for Call {
    fn from(request: HarnessSpec) -> Self {
        match request {
            HarnessSpec::Definition(request) => Self::HarnessesPrepare(request),
            HarnessSpec::Derived(request) => Self::HarnessesPrepareDerived(request),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeriveHarnessRequest {
    pub from: HarnessRevisionRef,
    pub changes: HarnessChanges,
}

/// Omitted fields retain their exact base values. A repin updates every reference
/// to the expected component, including root selections and dependent components.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessChanges {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 128)))]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(max = harness::MAX_HARNESS_INSTRUCTION_BYTES)))]
    pub append_instruction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<HarnessLimits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repin: Option<ComponentRepin>,
    /// Omitted keeps the base ceiling, null restores inheritance, and an array
    /// replaces the allowed model tool names.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "harness::deserialize_present"
    )]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "super::schema::harness_tools_edit_schema")
    )]
    pub tools: Option<Option<Vec<String>>>,
    /// Append the exact instruction body registered under this owner-offered Skill name.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "harness::deserialize_present"
    )]
    #[cfg_attr(
        feature = "schema",
        schemars(
            with = "String",
            length(min = 1, max = 64),
            regex(pattern = "^[A-Za-z0-9][A-Za-z0-9._-]*$")
        )
    )]
    pub append_skill: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ComponentRepin {
    pub expected: ComponentRef,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = harness::MAX_COMPONENT_REVISION_BYTES)))]
    pub revision: String,
}

impl HarnessChanges {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self == &Self::default() {
            return Err(ValidationError(
                "an exact-base harness edit requires changes",
            ));
        }
        if let Some(name) = &self.name {
            harness::validate_harness_name(name)?;
        }
        if let Some(instruction) = &self.append_instruction {
            harness::text(instruction, harness::MAX_HARNESS_INSTRUCTION_BYTES)?;
        }
        if let Some(name) = &self.append_skill {
            if !name.starts_with(|c: char| c.is_ascii_alphanumeric())
                || !aw_agent_kernel::capability::valid_name(name)
            {
                return Err(ValidationError("invalid harness Skill name"));
            }
        }
        if let Some(limits) = self.limits {
            limits.validate()?;
        }
        if let Some(Some(tools)) = &self.tools {
            harness::validate_tools(tools)?;
        }
        if let Some(repin) = &self.repin {
            repin.expected.validate()?;
            super::values::identifier(&repin.revision, harness::MAX_COMPONENT_REVISION_BYTES)?;
        }
        Ok(())
    }

    /// Canonical edit intent for same-key replay before access to the base definition.
    pub fn normalize(&mut self) -> Result<(), ValidationError> {
        self.validate()?;
        if let Some(Some(tools)) = &mut self.tools {
            tools.sort_unstable();
        }
        Ok(())
    }

    /// Edit an owned base. The sole publication path normalizes the whole result.
    pub fn apply(self, base: HarnessDefinition) -> Result<HarnessDefinition, ValidationError> {
        self.apply_with_skills(base, &BTreeMap::new())
    }

    /// Resolve a selected Skill from the owner's snapshot while constructing the candidate.
    pub fn apply_with_skills(
        self,
        mut base: HarnessDefinition,
        skills: &BTreeMap<String, String>,
    ) -> Result<HarnessDefinition, ValidationError> {
        self.validate()?;
        if let Some(name) = self.name {
            base.name = name;
        }
        if let Some(instruction) = self.append_instruction {
            base.instructions.push(instruction);
        }
        if let Some(name) = self.append_skill {
            let body = skills
                .get(&name)
                .ok_or(ValidationError("selected harness Skill is unavailable"))?;
            harness::text(body, harness::MAX_HARNESS_INSTRUCTION_BYTES)?;
            base.instructions.push(body.clone());
        }
        if let Some(limits) = self.limits {
            base.limits = limits;
        }
        if let Some(repin) = self.repin {
            base.repin_component(&repin.expected, &repin.revision)?;
        }
        if let Some(tools) = self.tools {
            base.tools = tools;
        }
        Ok(base)
    }
}
