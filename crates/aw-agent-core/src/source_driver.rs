//! Typed SourceDriver definition registry and durable recovery vocabulary.
//!
//! This leaf owns implementation identity/compatibility only. Source authority,
//! bindings, checkpoints, Prepared operation custody and publication transactions
//! remain with their durable Store/host owners.

use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    publication,
    registry::{self, DriverDefinitions, DriverHandle, StagedRegistry},
    DriverRegistration, DriverVersion, Error, Result,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const DEFAULT_MAX_SOURCES_PER_SANDBOX: usize = 128;
pub const HARD_MAX_SOURCES_PER_SANDBOX: usize = 1024;
const MAX_SOURCE_NAME_BYTES: usize = 64;
const MAX_SOURCE_BINDING_IDENTITY_BYTES: usize = 2048;
const MAX_PREPARE_ID_BYTES: usize = 128;
const MAX_SOURCE_FIELDS: usize = 32;
const MAX_SOURCE_FIELD_NAME_BYTES: usize = 48;
const MAX_SOURCE_FIELD_VALUE_BYTES: usize = 2048;
/// Bounded encoded driver-specific anchor fields (including JSON escaping).
pub const MAX_SOURCE_ANCHOR_FIELDS_BYTES: usize = 256 * 1024;
const MAX_EVIDENCE_KIND_BYTES: usize = 48;
const MAX_EVIDENCE_VALUE_BYTES: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "id")]
pub enum DriverNamespace {
    Builtin,
    Extension(String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverKey {
    pub namespace: DriverNamespace,
    pub local_id: String,
}

impl DriverKey {
    pub fn builtin(local_id: impl Into<String>) -> Result<Self> {
        let key = Self {
            namespace: DriverNamespace::Builtin,
            local_id: local_id.into(),
        };
        key.validate()?;
        Ok(key)
    }

    pub fn extension(extension: impl Into<String>, local_id: impl Into<String>) -> Result<Self> {
        let key = Self {
            namespace: DriverNamespace::Extension(extension.into()),
            local_id: local_id.into(),
        };
        key.validate()?;
        Ok(key)
    }

    pub fn validate(&self) -> Result<()> {
        registry::validate_local_id(&self.local_id)?;
        if let DriverNamespace::Extension(extension) = &self.namespace {
            registry::validate_extension_id(extension)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriverArtifact {
    Binding,
    Anchor,
    Recovery,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverSchemaPin {
    pub driver: DriverKey,
    pub artifact: DriverArtifact,
    pub schema_version: u32,
}

impl DriverSchemaPin {
    pub fn new(driver: DriverKey, artifact: DriverArtifact, schema_version: u32) -> Result<Self> {
        let pin = Self {
            driver,
            artifact,
            schema_version,
        };
        pin.validate()?;
        Ok(pin)
    }

    pub fn validate(&self) -> Result<()> {
        self.borrowed().validate()
    }

    fn borrowed(&self) -> DriverSchemaPinRef<'_> {
        DriverSchemaPinRef {
            driver: &self.driver,
            artifact: self.artifact,
            version: self.schema_version,
        }
    }
}

/// Borrowed schema metadata, not a validated or live driver registration.
#[derive(Clone, Copy, Debug)]
pub struct DriverSchemaPinRef<'a> {
    pub driver: &'a DriverKey,
    pub artifact: DriverArtifact,
    pub version: u32,
}

impl DriverSchemaPinRef<'_> {
    pub fn validate(self) -> Result<()> {
        self.driver.validate()?;
        if self.version == 0 {
            return Err(Error::Config(
                "driver artifact schema version must be positive".into(),
            ));
        }
        Ok(())
    }

    pub fn owned(self) -> Result<DriverSchemaPin> {
        self.validate()?;
        Ok(DriverSchemaPin {
            driver: self.driver.clone(),
            artifact: self.artifact,
            schema_version: self.version,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchemaSupport {
    pub compatible_from: u32,
    pub current: u32,
}

impl SchemaSupport {
    pub fn new(compatible_from: u32, current: u32) -> Result<Self> {
        let support = Self {
            compatible_from,
            current,
        };
        support.validate()?;
        Ok(support)
    }

    pub fn validate(self) -> Result<()> {
        if self.compatible_from == 0 || self.current == 0 || self.compatible_from > self.current {
            return Err(Error::Config(
                "driver schema support requires 1 <= compatible_from <= current".into(),
            ));
        }
        Ok(())
    }

    pub const fn supports(self, schema_version: u32) -> bool {
        schema_version >= self.compatible_from && schema_version <= self.current
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceDriverSchemas {
    pub binding: SchemaSupport,
    pub anchor: SchemaSupport,
    pub recovery: SchemaSupport,
}

impl SourceDriverSchemas {
    pub fn validate(self) -> Result<()> {
        self.binding.validate()?;
        self.anchor.validate()?;
        self.recovery.validate()
    }

    pub fn support(self, artifact: DriverArtifact) -> SchemaSupport {
        match artifact {
            DriverArtifact::Binding => self.binding,
            DriverArtifact::Anchor => self.anchor,
            DriverArtifact::Recovery => self.recovery,
        }
    }

    pub fn supports(self, pin: &DriverSchemaPin) -> bool {
        self.supports_ref(pin.borrowed())
    }

    pub fn supports_ref(self, pin: DriverSchemaPinRef<'_>) -> bool {
        self.support(pin.artifact).supports(pin.version)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceName(String);

impl SourceName {
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        validate_source_name(&value)?;
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn validate(&self) -> Result<()> {
        validate_source_name(&self.0)
    }
}

fn validate_source_name(value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    if bytes.is_empty()
        || bytes.len() > MAX_SOURCE_NAME_BYTES
        || !bytes[0].is_ascii_lowercase()
        || !bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(*byte, b'_' | b'-')
        })
    {
        return Err(Error::Config(
            "source name requires [a-z][a-z0-9_-]{0,63}".into(),
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceAccess {
    ReadOnly,
    ReadWrite,
}

impl SourceAccess {
    /// Intersection of independently granted maxima. Absence of a grant
    /// is represented by None, never by ReadOnly.
    #[inline]
    pub const fn intersect(self, other: Self) -> Self {
        match (self, other) {
            (Self::ReadWrite, Self::ReadWrite) => Self::ReadWrite,
            _ => Self::ReadOnly,
        }
    }

    #[inline]
    pub const fn permits(self, requested: Self) -> bool {
        matches!(self, Self::ReadWrite) || matches!(requested, Self::ReadOnly)
    }
}

/// Explicit named ceiling, independent of the materialized binding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedSourceAccess {
    pub name: SourceName,
    pub access: SourceAccess,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckpointPolicy {
    #[default]
    Required,
    Ephemeral,
}

/// Requested binding, shared by capture, materialization and setter replay.
/// Not a version, materialization locator, schema pin or grant.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SourceBindingSelection<'a> {
    pub name: &'a SourceName,
    pub driver: &'a DriverKey,
    pub source_ref: &'a str,
    pub access: SourceAccess,
    pub checkpoint_policy: CheckpointPolicy,
}

/// A named, already-materialized source. References are non-secret driver-issued
/// identities/locators, never credential URLs or authority to use the source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceBinding {
    pub name: SourceName,
    pub driver: DriverKey,
    pub binding_schema: u32,
    pub source_ref: String,
    pub materialization: String,
    pub access: SourceAccess,
    #[serde(default)]
    pub checkpoint_policy: CheckpointPolicy,
}

impl SourceBinding {
    pub fn selection(&self) -> SourceBindingSelection<'_> {
        SourceBindingSelection {
            name: &self.name,
            driver: &self.driver,
            source_ref: &self.source_ref,
            access: self.access,
            checkpoint_policy: self.checkpoint_policy,
        }
    }

    pub fn pin(&self) -> Result<DriverSchemaPin> {
        self.schema_pin().owned()
    }

    fn schema_pin(&self) -> DriverSchemaPinRef<'_> {
        DriverSchemaPinRef {
            driver: &self.driver,
            artifact: DriverArtifact::Binding,
            version: self.binding_schema,
        }
    }

    pub fn validate(&self) -> Result<()> {
        self.name.validate()?;
        self.schema_pin().validate()?;
        for value in [&self.source_ref, &self.materialization] {
            validate_identity(
                value,
                MAX_SOURCE_BINDING_IDENTITY_BYTES,
                "source binding identity",
            )?;
            if value.contains("://") {
                return Err(Error::Config(
                    "source binding requires an opaque reference, not a URL".into(),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceSetLimit {
    max_sources: usize,
}

impl Default for SourceSetLimit {
    fn default() -> Self {
        Self {
            max_sources: DEFAULT_MAX_SOURCES_PER_SANDBOX,
        }
    }
}

impl SourceSetLimit {
    pub fn new(max_sources: usize) -> Result<Self> {
        if max_sources == 0 || max_sources > DEFAULT_MAX_SOURCES_PER_SANDBOX {
            return Err(Error::Limit(
                "host source limit must be 1..=128 and may only lower the default",
            ));
        }
        Ok(Self { max_sources })
    }

    pub const fn max_sources(self) -> usize {
        self.max_sources
    }

    pub fn admit(self, count: usize) -> Result<()> {
        validate_source_set_hard_limit(count)?;
        if count > self.max_sources {
            return Err(Error::Limit("source set exceeds the host source bound"));
        }
        Ok(())
    }
}

pub fn validate_source_set_hard_limit(count: usize) -> Result<()> {
    if count > HARD_MAX_SOURCES_PER_SANDBOX {
        return Err(Error::Limit(
            "source set exceeds the absolute 1024-source safety ceiling",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceOperationKind {
    Capture,
    Restore,
    Derive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceIdentityFieldKind {
    Id,
    Digest,
    Version,
    Reference,
    OpaqueHandle,
}

pub use SourceIdentityFieldKind as RecoveryFieldKind;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceIdentityField {
    pub name: String,
    pub kind: SourceIdentityFieldKind,
    pub value: String,
}

pub use SourceIdentityField as RecoveryField;

impl SourceIdentityField {
    pub fn new(
        name: impl Into<String>,
        kind: SourceIdentityFieldKind,
        value: impl Into<String>,
    ) -> Result<Self> {
        let field = Self {
            name: name.into(),
            kind,
            value: value.into(),
        };
        field.validate()?;
        Ok(field)
    }

    pub fn validate(&self) -> Result<()> {
        let name = self.name.as_bytes();
        if name.is_empty()
            || name.len() > MAX_SOURCE_FIELD_NAME_BYTES
            || !name[0].is_ascii_lowercase()
            || !name.iter().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(*byte, b'_' | b'-')
            })
        {
            return Err(Error::Config("invalid source identity field name".into()));
        }
        if self.value.is_empty()
            || self.value.len() > MAX_SOURCE_FIELD_VALUE_BYTES
            || self.value.chars().any(char::is_control)
        {
            return Err(Error::Config(
                "source field must be bounded non-control identity evidence".into(),
            ));
        }
        Ok(())
    }
}

fn validate_identity_fields(fields: &[SourceIdentityField]) -> Result<()> {
    if fields.len() > MAX_SOURCE_FIELDS {
        return Err(Error::Limit("too many source identity fields"));
    }
    let mut names = std::collections::BTreeSet::new();
    for field in fields {
        field.validate()?;
        if !names.insert(field.name.as_str()) {
            return Err(Error::Config(
                "source identity field names must be unique".into(),
            ));
        }
    }
    Ok(())
}

/// Immutable, driver-issued source version and retention identity. Layout
/// metadata records captured maxima, never authority. Fields are non-secret
/// version/provenance IDs, not credentials or a mutable materialization.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceAnchor {
    pub name: SourceName,
    pub driver: DriverKey,
    pub anchor_schema: u32,
    pub source_ref: String,
    pub access: SourceAccess,
    pub checkpoint_policy: CheckpointPolicy,
    pub identity: String,
    pub retention: String,
    pub fields: Vec<SourceIdentityField>,
}

impl SourceAnchor {
    pub fn selection(&self) -> SourceBindingSelection<'_> {
        SourceBindingSelection {
            name: &self.name,
            driver: &self.driver,
            source_ref: &self.source_ref,
            access: self.access,
            checkpoint_policy: self.checkpoint_policy,
        }
    }

    pub fn pin(&self) -> Result<DriverSchemaPin> {
        self.schema_pin().owned()
    }

    fn schema_pin(&self) -> DriverSchemaPinRef<'_> {
        DriverSchemaPinRef {
            driver: &self.driver,
            artifact: DriverArtifact::Anchor,
            version: self.anchor_schema,
        }
    }

    pub fn validate(&self) -> Result<()> {
        self.name.validate()?;
        self.schema_pin().validate()?;
        for value in [&self.source_ref, &self.identity, &self.retention] {
            validate_identity(
                value,
                MAX_SOURCE_FIELD_VALUE_BYTES,
                "source anchor identity",
            )?;
            if value.contains("://") {
                return Err(Error::Config(
                    "source anchor requires opaque identities, not URLs".into(),
                ));
            }
        }
        validate_identity_fields(&self.fields)?;
        if self.fields.iter().any(|field| field.value.contains("://")) {
            return Err(Error::Config(
                "source anchor requires opaque fields, not URLs".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceCoverage {
    AutoAllRequired,
    Selected,
    None,
}

impl SourceCoverage {
    /// Validate a complete named SourceSet without taking ownership of its anchors.
    pub fn validate_anchors<'a>(
        self,
        anchors: impl ExactSizeIterator<Item = &'a SourceAnchor>,
    ) -> Result<()> {
        let count = anchors.len();
        validate_source_set_hard_limit(count)?;
        match self {
            Self::None if count != 0 => {
                return Err(Error::Config("history-only SourceSet must be empty".into()));
            }
            Self::Selected if count == 0 => {
                return Err(Error::Config(
                    "selected SourceSet requires named sources".into(),
                ));
            }
            _ => {}
        }
        let mut names = std::collections::BTreeSet::new();
        for anchor in anchors {
            anchor.validate()?;
            if !names.insert(anchor.name.as_str()) {
                return Err(Error::Conflict("duplicate SourceAnchor name"));
            }
            if self == Self::AutoAllRequired
                && anchor.checkpoint_policy != CheckpointPolicy::Required
            {
                return Err(Error::Config(
                    "automatic SourceSet may contain only required sources".into(),
                ));
            }
        }
        Ok(())
    }
}

/// One checkpoint's immutable named SourceSet. A lowered host limit affects
/// new admission, not decoding a previously retained set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSet {
    pub coverage: SourceCoverage,
    pub anchors: Vec<SourceAnchor>,
}

impl SourceSet {
    pub fn validate(&self) -> Result<()> {
        self.coverage.validate_anchors(self.anchors.iter())
    }

    pub fn admit(&self, limit: SourceSetLimit) -> Result<()> {
        limit.admit(self.anchors.len())?;
        self.validate()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ExternalEvidence {
    Immutable {
        evidence_kind: String,
        identity: String,
    },
    HeldFence {
        provider: String,
        handle: String,
    },
}

impl ExternalEvidence {
    pub fn immutable(
        evidence_kind: impl Into<String>,
        identity: impl Into<String>,
    ) -> Result<Self> {
        let evidence = Self::Immutable {
            evidence_kind: evidence_kind.into(),
            identity: identity.into(),
        };
        evidence.validate()?;
        Ok(evidence)
    }

    /// Durable identity for a provider-held fence only. The handle is not a
    /// capability and does not prove publication safety by itself; the live
    /// provider must still hold the corresponding fence through AW commit.
    pub fn held_fence(provider: impl Into<String>, handle: impl Into<String>) -> Result<Self> {
        let evidence = Self::HeldFence {
            provider: provider.into(),
            handle: handle.into(),
        };
        evidence.validate()?;
        Ok(evidence)
    }

    pub fn validate(&self) -> Result<()> {
        let (kind, value) = match self {
            Self::Immutable {
                evidence_kind,
                identity,
            } => (evidence_kind.as_str(), identity.as_str()),
            Self::HeldFence { provider, handle } => (provider.as_str(), handle.as_str()),
        };
        validate_evidence_component(kind, MAX_EVIDENCE_KIND_BYTES)?;
        validate_evidence_component(value, MAX_EVIDENCE_VALUE_BYTES)
    }
}

/// A provider/driver-owned live guard. Its owner must guarantee the exact
/// represented evidence and external authority through the entire publication
/// transaction, until this guard is dropped. A validity check, opaque handle,
/// TTL or deserialized receipt is not an implementation of that guarantee.
/// Implement only at the trusted provider/driver boundary.
pub trait SourcePublicationFence {
    fn evidence(&self) -> &ExternalEvidence;
}

// Immutable-only implementations need no fictitious fence.
impl SourcePublicationFence for std::convert::Infallible {
    fn evidence(&self) -> &ExternalEvidence {
        match *self {}
    }
}

/// Revalidated evidence from the trusted driver. Immutable is appropriate
/// only when both the fact and the necessary external authority cannot be
/// invalidated during commit. Held owns a real provider guard (including
/// when immutable content has revocable authority). Never serialized.
pub enum SourcePublicationProof<F> {
    Immutable(ExternalEvidence),
    Held(F),
}

impl<F: SourcePublicationFence> SourcePublicationProof<F> {
    /// Bind live proof to the exact inspected identity. The driver must also
    /// have checked the original descriptor/result and capture fingerprint.
    pub fn require_evidence(&self, expected: &ExternalEvidence) -> Result<()> {
        let actual = match self {
            Self::Immutable(evidence) => {
                if !matches!(evidence, ExternalEvidence::Immutable { .. }) {
                    return Err(Error::Denied(
                        "revocable source evidence requires a live fence",
                    ));
                }
                evidence
            }
            Self::Held(fence) => fence.evidence(),
        };
        actual.validate()?;
        if actual != expected {
            return Err(Error::Conflict(
                "source publication evidence identity changed",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryDescriptor {
    pub driver: DriverKey,
    pub recovery_schema: u32,
    pub prepare_id: String,
    pub prepared_identity: String,
    pub fields: Vec<RecoveryField>,
}

impl RecoveryDescriptor {
    pub fn new(
        driver: DriverKey,
        recovery_schema: u32,
        prepare_id: impl Into<String>,
        prepared_identity: impl Into<String>,
        fields: Vec<RecoveryField>,
    ) -> Result<Self> {
        let descriptor = Self {
            driver,
            recovery_schema,
            prepare_id: prepare_id.into(),
            prepared_identity: prepared_identity.into(),
            fields,
        };
        descriptor.validate()?;
        Ok(descriptor)
    }

    pub fn pin(&self) -> Result<DriverSchemaPin> {
        self.schema_pin().owned()
    }

    fn schema_pin(&self) -> DriverSchemaPinRef<'_> {
        DriverSchemaPinRef {
            driver: &self.driver,
            artifact: DriverArtifact::Recovery,
            version: self.recovery_schema,
        }
    }

    pub fn validate(&self) -> Result<()> {
        self.driver.validate()?;
        if self.recovery_schema == 0 {
            return Err(Error::Config(
                "recovery descriptor schema must be positive".into(),
            ));
        }
        validate_identity(&self.prepare_id, MAX_PREPARE_ID_BYTES, "prepare identity")?;
        validate_identity(
            &self.prepared_identity,
            MAX_SOURCE_FIELD_VALUE_BYTES,
            "prepared source identity",
        )?;
        validate_identity_fields(&self.fields)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedSourceOperation {
    pub operation: SourceOperationKind,
    pub descriptor: RecoveryDescriptor,
}

impl PreparedSourceOperation {
    pub fn new(operation: SourceOperationKind, descriptor: RecoveryDescriptor) -> Result<Self> {
        let prepared = Self {
            operation,
            descriptor,
        };
        prepared.validate()?;
        Ok(prepared)
    }

    pub fn validate(&self) -> Result<()> {
        self.descriptor.validate()
    }
}

/// One named driver's exact prepared operation, owned by the enclosing
/// construction receipt, not a separately replayable resource.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedPreparedSource {
    pub name: SourceName,
    pub prepared: PreparedSourceOperation,
}

/// Original input to a retained construction recipe.
#[derive(Clone, Copy)]
pub enum SourceRecoveryInput<'a> {
    Binding(&'a SourceBinding),
    Anchor(&'a SourceAnchor),
}

impl<'a> SourceRecoveryInput<'a> {
    pub fn pin(self) -> Result<DriverSchemaPin> {
        self.schema_pin().owned()
    }

    fn schema_pin(self) -> DriverSchemaPinRef<'a> {
        match self {
            Self::Binding(binding) => binding.schema_pin(),
            Self::Anchor(anchor) => anchor.schema_pin(),
        }
    }
}

/// Exact durable records, borrowed from their original owners during
/// startup, admission or registry maintenance. Never a physical or disclosure grant.
#[derive(Clone, Copy)]
pub enum RetainedSourceArtifact<'a> {
    Binding(&'a SourceBinding),
    Anchor {
        checkpoint: &'a str,
        anchor: &'a SourceAnchor,
    },
    Materialization {
        binding: &'a SourceBinding,
        source: &'a NamedPreparedSource,
    },
    Recovery {
        source: &'a NamedPreparedSource,
        input: Option<SourceRecoveryInput<'a>>,
    },
}

impl<'a> RetainedSourceArtifact<'a> {
    /// The artifact and its original input, if retained together.
    pub fn schema_pins(self) -> (DriverSchemaPinRef<'a>, Option<DriverSchemaPinRef<'a>>) {
        use RetainedSourceArtifact::*;
        match self {
            Binding(binding) => (binding.schema_pin(), None),
            Anchor { anchor, .. } => (anchor.schema_pin(), None),
            Materialization { source, binding } => (
                source.prepared.descriptor.schema_pin(),
                Some(binding.schema_pin()),
            ),
            Recovery { source, input } => (
                source.prepared.descriptor.schema_pin(),
                input.map(SourceRecoveryInput::schema_pin),
            ),
        }
    }
}

/// Trusted native implementation's effect-free compatibility contract.
/// No blanket implementation or schema-only default. Validate
/// the exact candidate configuration and each original retained artifact,
/// including its recovery/cleanup identity. No probing persisted locators,
/// mutation, authorization or assumption of current physical availability.
pub trait SourceDriverCompatibility: Send + Sync + 'static {
    /// May run under the Store transaction. Do not reenter the Store or
    /// registry. An error leaves the artifact unavailable for effects.
    fn validate_retained(&self, artifact: RetainedSourceArtifact<'_>) -> Result<()>;
}

/// Explicit opt-in for a particular predecessor type, including Self.
/// Validate the installed configuration and proposed schemas without I/O.
/// The Store independently checks all retained artifacts before publication.
pub trait SourceDriverUpgrade<Previous: SourceDriverCompatibility>:
    SourceDriverCompatibility
{
    fn validate_replacement(
        &self,
        previous: &Previous,
        driver: &DriverKey,
        schemas: SourceDriverSchemas,
    ) -> Result<()>;
}

/// One operation-owned identity and bounded set of per-source descriptors.
/// All entries describe the same capture or restore. No saved evidence is a
/// live fence, and none of these fields is credential custody.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedSourceSet {
    pub prepare_id: String,
    pub operation: SourceOperationKind,
    pub sources: Vec<NamedPreparedSource>,
}

impl PreparedSourceSet {
    pub fn validate(&self) -> Result<()> {
        validate_identity(&self.prepare_id, MAX_PREPARE_ID_BYTES, "prepare identity")?;
        validate_source_set_hard_limit(self.sources.len())?;
        if self.sources.is_empty() || self.prepare_id.contains("://") {
            return Err(Error::Config(
                "invalid prepared source set identity or size".into(),
            ));
        }
        let mut names = std::collections::BTreeSet::new();
        let mut effects = std::collections::BTreeSet::new();
        for source in &self.sources {
            source.name.validate()?;
            source.prepared.validate()?;
            let descriptor = &source.prepared.descriptor;
            if source.prepared.operation != self.operation
                || descriptor.prepare_id != self.prepare_id
            {
                return Err(Error::Conflict(
                    "source preparation belongs to another operation",
                ));
            }
            if !names.insert(source.name.as_str())
                || !effects.insert((&descriptor.driver, descriptor.prepared_identity.as_str()))
            {
                return Err(Error::Conflict(
                    "duplicate prepared source name or effect identity",
                ));
            }
            if descriptor.prepared_identity.contains("://")
                || descriptor
                    .fields
                    .iter()
                    .any(|field| field.value.contains("://"))
            {
                return Err(Error::Config(
                    "prepared sources require non-secret opaque identities, not URLs".into(),
                ));
            }
        }
        Ok(())
    }

    pub fn admit(&self, limit: SourceSetLimit) -> Result<()> {
        limit.admit(self.sources.len())?;
        self.validate()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryInspection<T> {
    NotStarted,
    Completed {
        result: T,
        evidence: ExternalEvidence,
    },
    Unknown,
}

impl<T> RecoveryInspection<T> {
    pub fn completed(result: T, evidence: ExternalEvidence) -> Result<Self> {
        evidence.validate()?;
        Ok(Self::Completed { result, evidence })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceDriverDescriptor {
    pub driver: DriverKey,
    pub schemas: SourceDriverSchemas,
    pub registration_revision: u64,
}

impl SourceDriverDescriptor {
    fn require_schema(&self, pin: DriverSchemaPinRef<'_>) -> Result<()> {
        if &self.driver != pin.driver || !self.schemas.supports_ref(pin) {
            return Err(Error::Denied(
                "SourceDriver does not support the durable artifact schema",
            ));
        }
        Ok(())
    }
}

/// Live native definition identity, scoped to the exact owning registry.
/// Durable DriverKey/schema compatibility remains independent of this handle.
#[derive(Debug)]
pub struct SourceDriverHandle<T>(DriverHandle<SourceDriverDescriptor, T>);

impl<T> Clone for SourceDriverHandle<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> PartialEq for SourceDriverHandle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T> Eq for SourceDriverHandle<T> {}

impl<T> SourceDriverHandle<T> {
    pub fn component_version(&self) -> Option<&DriverVersion> {
        self.0.component_version()
    }

    pub fn driver(&self) -> &DriverKey {
        &self.0.descriptor.driver
    }

    pub const fn schemas(&self) -> SourceDriverSchemas {
        self.0.descriptor.schemas
    }

    pub const fn registration_revision(&self) -> u64 {
        self.0.descriptor.registration_revision
    }

    pub fn descriptor(&self) -> SourceDriverDescriptor {
        self.0.descriptor.clone()
    }
}

type Validate = fn(&registry::NativeDefinition, RetainedSourceArtifact<'_>) -> Result<()>;
pub(crate) type SourceDriverSnapshot = DriverDefinitions<SourceDriverDescriptor, Validate>;

fn describe<T: SourceDriverCompatibility>(
    schemas: SourceDriverSchemas,
) -> impl FnOnce(&DriverKey, u64) -> (SourceDriverDescriptor, Validate) {
    move |driver, registration_revision| {
        (
            SourceDriverDescriptor {
                driver: driver.clone(),
                schemas,
                registration_revision,
            },
            |native, artifact| {
                native
                    .get::<T>()?
                    .validate_retained(artifact)
                    .map_err(|_| Error::Denied("SourceDriver refused retained artifact"))
            },
        )
    }
}

pub(crate) fn register_in<T: SourceDriverCompatibility>(
    snapshot: &mut SourceDriverSnapshot,
    driver: DriverRegistration<DriverKey>,
    schemas: SourceDriverSchemas,
    implementation: T,
) -> Result<SourceDriverHandle<T>> {
    schemas.validate()?;
    snapshot
        .register(driver, implementation, describe::<T>(schemas))
        .map(SourceDriverHandle)
}

pub(crate) fn get_in<T: Send + Sync + 'static>(
    snapshot: &SourceDriverSnapshot,
    handle: &SourceDriverHandle<T>,
) -> Result<Arc<T>> {
    snapshot.exact(handle.driver(), &handle.0)?.get()
}

#[derive(Clone)]
pub struct SourceDriverRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct SourceDriverRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
    // Readers can mint implementation users. Weak ownership excludes
    // maintenance via Arc::get_mut without extending publisher lifetime.
    owner: std::sync::Weak<StagedRegistry<DefinitionSnapshot>>,
}

impl Default for SourceDriverRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceDriverRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().source_drivers()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.source_drivers.revision)
    }

    pub fn reader(&self) -> Result<SourceDriverRegistryReader> {
        Ok(SourceDriverRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            owner: Arc::downgrade(&self.owner),
        })
    }

    pub fn register<T: SourceDriverCompatibility>(
        &self,
        driver: impl Into<DriverRegistration<DriverKey>>,
        schemas: SourceDriverSchemas,
        implementation: T,
    ) -> Result<SourceDriverHandle<T>> {
        self.register_if(driver, schemas, implementation, None)
    }

    pub fn register_if<T: SourceDriverCompatibility>(
        &self,
        driver: impl Into<DriverRegistration<DriverKey>>,
        schemas: SourceDriverSchemas,
        implementation: T,
        expected_revision: Option<u64>,
    ) -> Result<SourceDriverHandle<T>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                current.source_drivers.require_revision(expected_revision)?;
                let mut next = current.clone();
                let handle = register_in(
                    &mut next.source_drivers,
                    driver.into(),
                    schemas,
                    implementation,
                )?;
                Ok((next, handle))
            },
            |next| next.source_drivers.validate(),
        )?;
        self.owner.publish(stage).map(|(_, handle)| handle)
    }

    fn exclusive_owner(&mut self) -> Result<&mut StagedRegistry<DefinitionSnapshot>> {
        Arc::get_mut(&mut self.owner).ok_or(Error::Conflict(
            "SourceDriver registry has live owners or readers",
        ))
    }

    /// Quiescent definition maintenance. A registry installed in a Store
    /// must be mutated by that Store's dependency-checking owner, not an
    /// external clone. Detached host configuration cannot confer custody.
    pub fn remove<T: Send + Sync + 'static>(
        &mut self,
        handle: &SourceDriverHandle<T>,
        expected_revision: Option<u64>,
    ) -> Result<u64> {
        let owner = self.exclusive_owner()?;
        let stage = owner.stage(
            None,
            |current, _| {
                current.source_drivers.require_revision(expected_revision)?;
                let mut next = current.clone();
                let revision = next
                    .source_drivers
                    .remove_idle(handle.driver(), &handle.0)?;
                Ok((next, revision))
            },
            |next| next.source_drivers.validate(),
        )?;
        owner.withdraw(stage).map(|(_, revision)| revision)
    }

    /// Atomic quiescent replacement, never remove/register piecemeal.
    /// Durable dependency semantics are the attached Store's responsibility.
    pub fn replace<'a, T: Send + Sync + 'static, U: SourceDriverCompatibility>(
        &mut self,
        handle: impl Into<DriverRegistration<&'a SourceDriverHandle<T>>>,
        schemas: SourceDriverSchemas,
        implementation: U,
        expected_revision: Option<u64>,
    ) -> Result<SourceDriverHandle<U>> {
        self.replace_validated(
            handle,
            schemas,
            implementation,
            expected_revision,
            |_, _| Ok(()),
        )
    }

    /// Validate the exact candidate under the same exclusive staged CAS as
    /// replacement. The attached Store supplies its original custody scan;
    /// no reader or implementation user can enter between scan and publish.
    pub fn replace_validated<'a, T: Send + Sync + 'static, U: SourceDriverCompatibility>(
        &mut self,
        handle: impl Into<DriverRegistration<&'a SourceDriverHandle<T>>>,
        schemas: SourceDriverSchemas,
        implementation: U,
        expected_revision: Option<u64>,
        validate: impl FnOnce(&T, &U) -> Result<()>,
    ) -> Result<SourceDriverHandle<U>> {
        let DriverRegistration {
            key: handle,
            component_version,
        } = handle.into();
        schemas.validate()?;
        let owner = self.exclusive_owner()?;
        let stage = owner.stage(
            None,
            |current, _| {
                current.source_drivers.require_revision(expected_revision)?;
                let mut next = current.clone();
                let handle = next.source_drivers.replace_validated(
                    handle.driver(),
                    &handle.0,
                    component_version,
                    implementation,
                    describe::<U>(schemas),
                    validate,
                )?;
                Ok((next, SourceDriverHandle(handle)))
            },
            |next| next.source_drivers.validate(),
        )?;
        owner.withdraw(stage).map(|(_, handle)| handle)
    }

    pub fn list(&self) -> Result<Vec<SourceDriverDescriptor>> {
        Ok(self.owner.current()?.value.source_drivers.list())
    }
}

impl SourceDriverRegistryReader {
    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.source_drivers.revision)
    }

    /// Resolve a currently installed native definition by its stable key and
    /// concrete type. The returned handle pins this registration, not authority.
    pub fn handle<T: Send + Sync + 'static>(
        &self,
        driver: &DriverKey,
    ) -> Result<SourceDriverHandle<T>> {
        self.reader
            .snapshot()?
            .value
            .source_drivers
            .handle(driver)
            .map(SourceDriverHandle)
    }

    pub fn get<T: Send + Sync + 'static>(&self, handle: &SourceDriverHandle<T>) -> Result<Arc<T>> {
        get_in(&self.reader.snapshot()?.value.source_drivers, handle)
    }

    /// Check the exact original bytes with the implementation paired with
    /// these schemas. A live reader excludes removal and replacement.
    pub fn validate_retained(&self, artifact: RetainedSourceArtifact<'_>) -> Result<()> {
        self.with_validation(|validation| validation.validate_retained(artifact))
    }

    /// Validate a batch against one immutable definition version. No registry
    /// lock is held during validation. This observation grants no source use.
    pub fn with_validation<R>(
        &self,
        check: impl FnOnce(&SourceDriverValidation<'_>) -> Result<R>,
    ) -> Result<R> {
        let snapshot = self.reader.snapshot()?;
        check(&SourceDriverValidation {
            definitions: &snapshot.value.source_drivers,
            owner: &self.owner,
        })
    }

    /// Schema discovery only. Use validate_retained for durable admission.
    pub fn resolve(&self, pin: &DriverSchemaPin) -> Result<SourceDriverDescriptor> {
        pin.validate()?;
        let snapshot = self.reader.snapshot()?;
        let descriptor = snapshot
            .value
            .source_drivers
            .descriptor(&pin.driver)
            .ok_or(Error::Denied("required SourceDriver is unavailable"))?;
        descriptor.require_schema(pin.borrowed())?;
        Ok(descriptor.clone())
    }

    pub fn list(&self) -> Result<Vec<SourceDriverDescriptor>> {
        Ok(self.reader.snapshot()?.value.source_drivers.list())
    }
}

/// Borrowed compatibility view of one SourceDriver definition version.
pub struct SourceDriverValidation<'a> {
    definitions: &'a SourceDriverSnapshot,
    owner: &'a std::sync::Weak<StagedRegistry<DefinitionSnapshot>>,
}

impl SourceDriverValidation<'_> {
    pub fn revision(&self) -> u64 {
        self.definitions.revision
    }

    /// Commit prepared compatibility metadata against the original current
    /// SourceDriver revision. Unrelated leaves do not invalidate this view.
    /// Refuse a busy writer; never invoke a driver or reenter the registry here.
    pub fn try_while_current<R>(&self, commit: impl FnOnce() -> Result<R>) -> Result<R> {
        let owner = self
            .owner
            .upgrade()
            .ok_or(Error::Unavailable("SourceDriver registry unavailable"))?;
        // Leave refused custody (such as a prepared transaction) to drop
        // outside the registry writer lock.
        let mut commit = Some(commit);
        owner.try_with_latest(|current| {
            if current.source_drivers.revision != self.revision() {
                return Err(Error::Conflict(
                    "SourceDriver definitions changed during validation",
                ));
            }
            commit.take().expect("single compatibility commit")()
        })
    }

    pub fn validate_retained(&self, artifact: RetainedSourceArtifact<'_>) -> Result<()> {
        let (pin, input) = artifact.schema_pins();
        pin.validate()?;
        if let Some(input) = input {
            input.validate()?;
        }
        let (descriptor, native, validate) = self
            .definitions
            .definition(pin.driver)
            .ok_or(Error::Denied("required SourceDriver is unavailable"))?;
        descriptor.require_schema(pin)?;
        if let Some(input) = input {
            descriptor.require_schema(input)?;
        }
        validate(native, artifact)
    }
}

fn validate_identity(value: &str, max: usize, label: &'static str) -> Result<()> {
    if value.is_empty() || value.len() > max || value.chars().any(char::is_control) {
        return Err(Error::Config(format!("{label} is invalid")));
    }
    Ok(())
}

fn validate_evidence_component(value: &str, max: usize) -> Result<()> {
    if value.is_empty() || value.len() > max || value.chars().any(char::is_control) {
        return Err(Error::Config(
            "external evidence identity must be bounded and non-control".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct Git<const VERSION: u8>(&'static str);

    impl<const VERSION: u8> SourceDriverCompatibility for Git<VERSION> {
        fn validate_retained(&self, _: RetainedSourceArtifact<'_>) -> Result<()> {
            Err(Error::Denied("fixture has no durable sources"))
        }
    }

    fn v1_schemas() -> SourceDriverSchemas {
        SourceDriverSchemas {
            binding: SchemaSupport::new(1, 1).unwrap(),
            anchor: SchemaSupport::new(1, 1).unwrap(),
            recovery: SchemaSupport::new(1, 1).unwrap(),
        }
    }

    #[test]
    fn source_driver_maintenance_preserves_live_users_and_exact_handles() {
        let driver = DriverKey::builtin("git").unwrap();
        let root = ExtensionRegistry::new();
        let mut registry = root.source_drivers();
        let version = DriverVersion::new("git-v1", 1).unwrap();
        let first = registry
            .register(
                (driver.clone(), version.clone()),
                v1_schemas(),
                Git::<1>("first"),
            )
            .unwrap();
        let held = root.snapshot().unwrap();
        root.event_types()
            .register::<u64>("fixture", "ready", 1)
            .unwrap();
        let other = registry
            .register(
                DriverKey::builtin("other").unwrap(),
                v1_schemas(),
                Git::<1>("other"),
            )
            .unwrap();
        let rev = registry.revision().unwrap();
        assert_eq!(rev, 2);
        assert_eq!(root.revision().unwrap(), 3);
        drop(root);
        assert!(held.source_driver(&other).is_err());
        assert_eq!(
            held.source_driver(&first).unwrap().as_ref(),
            &Git::<1>("first")
        );
        assert!(registry
            .replace_validated(
                &first,
                v1_schemas(),
                Git::<2>("new"),
                Some(rev),
                |_, _| panic!("a held snapshot must exclude the maintenance callback"),
            )
            .is_err());
        drop(held);
        let clone = registry.clone();
        assert!(registry.remove(&first, Some(rev)).is_err());
        drop(clone);
        let reader = registry.reader().unwrap();
        let recovered = reader.handle::<Git<1>>(&driver).unwrap();
        assert!(registry
            .replace(&first, v1_schemas(), Git::<2>("new"), Some(rev))
            .is_err());
        let live = reader.get(&first).unwrap();
        let weak = Arc::downgrade(&live);
        drop(reader);
        assert!(registry.remove(&first, Some(rev)).is_err());
        drop(live);
        assert!(
            registry.remove(&first, Some(rev)).is_err(),
            "Weak may resurrect an implementation user"
        );
        drop(weak);
        assert!(registry.remove(&first, Some(rev - 1)).is_err());
        let foreign = SourceDriverRegistry::new();
        let foreign_handle = foreign
            .register(driver.clone(), v1_schemas(), Git::<1>("foreign"))
            .unwrap();
        assert!(registry.remove(&foreign_handle, Some(rev)).is_err());
        assert_eq!(registry.revision().unwrap(), rev);
        let next = registry
            .replace(&first, v1_schemas(), Git::<2>("new"), Some(rev))
            .unwrap();
        assert_eq!(registry.revision().unwrap(), rev + 1);
        assert_eq!(
            (recovered.component_version(), next.component_version()),
            (Some(&version), None)
        );
        let reader = registry.reader().unwrap();
        assert!(reader.get(&first).is_err());
        assert_eq!(reader.get(&next).unwrap().as_ref(), &Git::<2>("new"));
        assert_eq!(reader.get(&other).unwrap().as_ref(), &Git::<1>("other"));
        drop(reader);
        assert!(registry.remove(&first, None).is_err());
        assert_eq!(registry.remove(&next, Some(rev + 1)).unwrap(), rev + 2);
        assert!(registry
            .reader()
            .unwrap()
            .handle::<Git<2>>(&driver)
            .is_err());
        let installed = registry
            .register(driver, v1_schemas(), Git::<2>("reinstalled"))
            .unwrap();
        assert!(registry.reader().unwrap().get(&next).is_err());
        assert_eq!(
            registry.reader().unwrap().get(&installed).unwrap().as_ref(),
            &Git::<2>("reinstalled")
        );
        let reader = registry.reader().unwrap();
        drop(registry);
        assert!(
            reader.get(&installed).is_err(),
            "reader must not keep publisher alive"
        );
    }

    #[test]
    fn source_driver_leaf_separates_durable_schema_identity_from_live_registration() {
        let driver = DriverKey::builtin("git").unwrap();
        let root = ExtensionRegistry::new();
        let registry = root.source_drivers();
        let first = registry
            .register(driver.clone(), v1_schemas(), Git::<1>("first"))
            .unwrap();
        let reader = registry.reader().unwrap();
        let installed = reader.handle::<Git<1>>(&driver).unwrap();
        assert_eq!(installed, first);
        let foreign = SourceDriverRegistry::new();
        let foreign_handle = foreign
            .register(driver.clone(), v1_schemas(), Git::<1>("foreign"))
            .unwrap();
        // Identical durable descriptor, different live owner/implementation.
        assert_eq!(foreign_handle.descriptor(), first.descriptor());
        assert_ne!(foreign_handle, first);
        assert!(reader.get(&foreign_handle).is_err());
        assert!(foreign.reader().unwrap().get(&first).is_err());
        assert!(Arc::ptr_eq(
            &reader.get(&installed).unwrap(),
            &reader.get(&first).unwrap(),
        ));
        assert!(reader.handle::<Git<2>>(&driver).is_err());
        assert_eq!(reader.get(&first).unwrap().as_ref(), &Git::<1>("first"));

        let recovery = RecoveryDescriptor::new(
            driver.clone(),
            1,
            "prep_01",
            "repo:abc123",
            vec![
                RecoveryField::new("oid", RecoveryFieldKind::Digest, "abc123").unwrap(),
                RecoveryField::new(
                    "retention_ref",
                    RecoveryFieldKind::Reference,
                    "refs/aw/checkpoints/cp_1/code",
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let pin = recovery.pin().unwrap();
        assert_eq!(reader.resolve(&pin).unwrap().registration_revision, 1);
        assert_eq!(
            foreign.reader().unwrap().resolve(&pin).unwrap(),
            first.descriptor()
        );

        let schemas = SourceDriverSchemas {
            binding: SchemaSupport::new(1, 2).unwrap(),
            anchor: SchemaSupport::new(1, 2).unwrap(),
            recovery: SchemaSupport::new(1, 2).unwrap(),
        };
        let mut abandoned = None;
        assert!(root
            .register("fixture", Some(1), |stage| {
                stage.event_type::<u64>("added", 1)?;
                abandoned = Some(stage.source_driver("object", schemas, Git::<2>("aborted"))?);
                let _ = stage.source_driver("invalid id", schemas, Git::<2>("invalid"));
                Ok(())
            })
            .is_err());
        assert_eq!(root.event_types().revision().unwrap(), 0);
        assert_eq!(reader.revision().unwrap(), 1);
        let other = root
            .register("fixture", Some(1), |stage| {
                stage.source_driver("object", schemas, Git::<2>("other"))
            })
            .unwrap();
        let abandoned = abandoned.unwrap();
        assert_eq!(
            other.driver(),
            &DriverKey::extension("fixture", "object").unwrap()
        );
        assert_eq!(abandoned.descriptor(), other.descriptor());
        assert_ne!(abandoned, other);
        assert!(reader.get(&abandoned).is_err());
        assert!(root.snapshot().unwrap().source_driver(&abandoned).is_err());
        assert_eq!(reader.get(&other).unwrap().as_ref(), &Git::<2>("other"));
        assert_eq!(
            reader.resolve(&pin).unwrap().registration_revision,
            first.registration_revision(),
            "unrelated leaf publication cannot stale durable DriverKey/schema resolution"
        );
        assert_eq!(reader.get(&first).unwrap().as_ref(), &Git::<1>("first"));

        let unsupported = DriverSchemaPin::new(driver, DriverArtifact::Recovery, 2).unwrap();
        assert!(reader.resolve(&unsupported).is_err());

        let late = DriverKey::builtin("late").unwrap();
        let source = NamedPreparedSource {
            name: SourceName::new("late").unwrap(),
            prepared: PreparedSourceOperation::new(
                SourceOperationKind::Restore,
                RecoveryDescriptor {
                    driver: late.clone(),
                    ..recovery
                },
            )
            .unwrap(),
        };
        let artifact = RetainedSourceArtifact::Recovery {
            source: &source,
            input: None,
        };
        let foreign_input = SourceBinding {
            name: source.name.clone(),
            driver: first.driver().clone(),
            binding_schema: 1,
            source_ref: "fixture-source".into(),
            materialization: "fixture-layout".into(),
            access: SourceAccess::ReadOnly,
            checkpoint_policy: CheckpointPolicy::Required,
        };
        reader
            .with_validation(|base| {
                root.event_types().register::<u64>("fixture", "ready", 1)?;
                base.try_while_current(|| Ok(()))?;
                registry.register(late, v1_schemas(), Git::<1>("late"))?;
                assert_eq!(reader.revision()?, base.revision() + 1);
                assert!(matches!(
                    base.try_while_current(|| -> Result<()> {
                        panic!("stale compatibility commit")
                    }),
                    Err(Error::Conflict(
                        "SourceDriver definitions changed during validation"
                    ))
                ));
                assert!(matches!(
                    base.validate_retained(artifact),
                    Err(Error::Denied("required SourceDriver is unavailable"))
                ));
                assert!(matches!(
                    reader.validate_retained(artifact),
                    Err(Error::Denied("SourceDriver refused retained artifact"))
                ));
                assert!(matches!(
                    reader.validate_retained(RetainedSourceArtifact::Recovery {
                        source: &source,
                        input: Some(SourceRecoveryInput::Binding(&foreign_input)),
                    }),
                    Err(Error::Denied(
                        "SourceDriver does not support the durable artifact schema"
                    ))
                ));
                Ok(())
            })
            .unwrap();

        assert!(SourceSetLimit::default()
            .admit(DEFAULT_MAX_SOURCES_PER_SANDBOX)
            .is_ok());
        assert!(SourceSetLimit::default()
            .admit(DEFAULT_MAX_SOURCES_PER_SANDBOX + 1)
            .is_err());
        assert!(SourceSetLimit::new(DEFAULT_MAX_SOURCES_PER_SANDBOX + 1).is_err());
        assert!(validate_source_set_hard_limit(HARD_MAX_SOURCES_PER_SANDBOX).is_ok());
        assert!(validate_source_set_hard_limit(HARD_MAX_SOURCES_PER_SANDBOX + 1).is_err());

        let evidence = ExternalEvidence::held_fence("git", "fence_opaque_1").unwrap();
        assert!(matches!(evidence, ExternalEvidence::HeldFence { .. }));
        assert!(matches!(
            RecoveryInspection::completed("anchor", evidence).unwrap(),
            RecoveryInspection::Completed { .. }
        ));
    }
}
