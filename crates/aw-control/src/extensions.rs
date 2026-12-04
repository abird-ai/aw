//! Contract-only inspection and maintenance of **configured** Process Extensions. Not the
//! subprocess ABI. Reads project existing configuration/publication; ABI-2 `inspect` starts
//! a process and is not a suitable list implementation. No paths, arguments or grants.
//!
//! `extensions.list` takes `DescribeRequest` (empty). Get uses `GetExtensionRequest`.
//! Reload and withdraw share `ChangeExtensionRequest` and require a semantic operation key.
//! Do not enable them without original publication CAS, keyed recovery, process custody and
//! a fence against registry replacement. A manifest revision is not that fence.

use crate::{DecimalU64, ValidationError};
use serde::{Deserialize, Serialize};

fn label(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

/// Host-configured process ID, never an executable path or upload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(!try_from, transparent))]
pub struct ExtensionRef(
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 24), regex(pattern = "^[A-Za-z0-9_-]+$"))
    )]
    String,
);
impl TryFrom<String> for ExtensionRef {
    type Error = ValidationError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        label(&s, 24)
            .then_some(Self(s))
            .ok_or(ValidationError("invalid configured extension ID"))
    }
}
impl ExtensionRef {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GetExtensionRequest {
    pub extension_ref: ExtensionRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChangeExtensionRequest {
    pub extension_ref: ExtensionRef,
    /// Expected original registry publication revision; not a process ID or ABI version.
    pub expected_revision: DecimalU64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ExtensionPublication {
    NotPublished {},
    Published {
        /// Effective Process ABI, independent of Control v2.
        #[cfg_attr(feature = "schema", schemars(range(min = 2, max = 3)))]
        abi: u8,
        /// Data from the admitted manifest, not proof of executable integrity or readiness.
        manifest_revision: crate::process_extension::Token,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExtensionRecord {
    pub extension_ref: ExtensionRef,
    pub revision: DecimalU64,
    pub publication: ExtensionPublication,
}
impl ExtensionRecord {
    fn validate(&self) -> Result<(), ValidationError> {
        if let ExtensionPublication::Published {
            abi,
            manifest_revision,
        } = &self.publication
        {
            let valid = match *abi {
                2 => label(manifest_revision.as_str(), 64),
                crate::process_extension::ABI => true,
                _ => false,
            };
            if self.revision.get() == 0 || !valid {
                return Err(ValidationError("invalid extension publication metadata"));
            }
        }
        Ok(())
    }
    pub fn validate_get(&self, req: &GetExtensionRequest) -> Result<(), ValidationError> {
        if self.extension_ref != req.extension_ref {
            return Err(ValidationError("wrong configured extension"));
        }
        self.validate()
    }
    fn validate_change(
        &self,
        req: &ChangeExtensionRequest,
        published: bool,
    ) -> Result<(), ValidationError> {
        if self.extension_ref != req.extension_ref
            || self.revision <= req.expected_revision
            || matches!(self.publication, ExtensionPublication::Published { .. }) != published
        {
            return Err(ValidationError(
                "extension publication does not match change",
            ));
        }
        self.validate()
    }
    /// Only factual publication. No implementation pointer or assertion that invocation is allowed.
    pub fn validate_reload(&self, req: &ChangeExtensionRequest) -> Result<(), ValidationError> {
        self.validate_change(req, true)
    }
    /// Withdrawal from new selection need not mean all old process users have retired.
    pub fn validate_withdraw(&self, req: &ChangeExtensionRequest) -> Result<(), ValidationError> {
        self.validate_change(req, false)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExtensionInventory {
    /// One bounded snapshot, filtered to authorized configured entries. No process discovery.
    #[cfg_attr(feature = "schema", schemars(length(max = 8)))]
    pub items: Vec<ExtensionRecord>,
}
impl ExtensionInventory {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.items.len() > 8 {
            return Err(ValidationError("too many configured extensions"));
        }
        for (i, row) in self.items.iter().enumerate() {
            if self.items[..i]
                .iter()
                .any(|r| r.extension_ref == row.extension_ref || r.revision != row.revision)
            {
                return Err(ValidationError(
                    "duplicate or mixed-revision extension inventory",
                ));
            }
            row.validate()?;
        }
        Ok(())
    }
}
