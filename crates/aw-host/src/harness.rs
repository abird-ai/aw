//! Effect-free harness normalization and exact resolution against a frozen installation.
//!
//! The trusted host attests that its descriptors describe the concrete handles
//! it supplies. Resolution neither proves that attestation nor grants authority.
//! Invocation still uses each handle's original owner and current authorization.
//! No registration, Store mutation, process startup or model call occurs here.

use aw_agent_core::{Error, Result};
pub use aw_control::{
    normalize_component_bindings, ComponentBinding, ComponentRef, HarnessDefinition,
    NormalizedHarness,
};
use sha2::{Digest, Sha256};
use std::sync::Arc;

const DEFINITION_DIGEST_DOMAIN: &[u8] = b"aw.harness.definition.v1\0";

struct Frozen<T> {
    bindings: Vec<ComponentBinding>,
    components: T,
}

/// An immutable descriptor set and its trusted concrete native handle bundle.
///
/// `T` can be a tuple or an application-owned struct of existing typed handles.
/// It needs no serialization, type erasure or cloning implementation. The host
/// must verify descriptors against those original owners before construction;
/// matching portable metadata alone cannot authenticate an implementation.
pub struct FrozenComponents<T> {
    inner: Arc<Frozen<T>>,
}

impl<T> Clone for FrozenComponents<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T> FrozenComponents<T> {
    /// Validate and freeze one complete installed dependency graph.
    ///
    /// Registration identity, schema and dependency declarations are exact.
    /// The set may include components unused by a particular harness.
    pub fn new(bindings: Vec<ComponentBinding>, components: T) -> Result<Self> {
        let bindings = normalize_component_bindings(bindings).map_err(invalid_definition)?;
        Ok(Self {
            inner: Arc::new(Frozen {
                bindings,
                components,
            }),
        })
    }

    pub fn bindings(&self) -> &[ComponentBinding] {
        &self.inner.bindings
    }

    /// Normalize and resolve without effects or fallback to another revision.
    ///
    /// A valid definition with missing exact dependencies returns an unavailable
    /// summary. A matching reference with a different dependency declaration is
    /// invalid; a caller cannot reduce the installed implementation's closure.
    pub fn prepare(&self, definition: HarnessDefinition) -> Result<HarnessResolution<T>> {
        let definition = definition.normalize().map_err(invalid_definition)?;
        let encoded = definition.canonical_json().map_err(invalid_definition)?;
        let mut digest = Sha256::new();
        digest.update(DEFINITION_DIGEST_DOMAIN);
        digest.update(encoded);
        let metadata = Arc::new(ResolvedDefinition {
            definition,
            digest: format!("{:x}", digest.finalize()),
        });

        let mut missing = Vec::new();
        for required in &metadata.definition.as_definition().components {
            match self
                .inner
                .bindings
                .binary_search_by(|installed| installed.component.cmp(&required.component))
            {
                Ok(index) => {
                    if self.inner.bindings[index].dependencies != required.dependencies {
                        return Err(Error::Config(
                            "component dependency manifest differs from frozen installation".into(),
                        ));
                    }
                }
                Err(_) => missing.push(required.component.clone()),
            }
        }

        let prepared = missing.is_empty().then(|| PreparedHarness {
            definition: metadata.clone(),
            installed: self.inner.clone(),
        });
        Ok(HarnessResolution {
            summary: HarnessResolutionSummary {
                definition: metadata,
                missing,
            },
            prepared,
        })
    }
}

fn invalid_definition(error: aw_control::ValidationError) -> Error {
    Error::Config(error.to_string())
}

#[derive(Debug)]
struct ResolvedDefinition {
    definition: NormalizedHarness,
    digest: String,
}

/// Metadata availability in this frozen installation, not execution permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarnessReadiness {
    Ready,
    Unavailable,
}

/// The normalized candidate is retained even when native dependencies are absent.
///
/// This is a local resolution result, not a durable preparation receipt or
/// server-issued harness revision. Its digest is metadata, never authority.
#[derive(Clone, Debug)]
pub struct HarnessResolutionSummary {
    definition: Arc<ResolvedDefinition>,
    missing: Vec<ComponentRef>,
}

impl HarnessResolutionSummary {
    pub fn definition(&self) -> &HarnessDefinition {
        self.definition.definition.as_definition()
    }

    /// SHA-256 of the domain-separated canonical normalized definition.
    pub fn digest(&self) -> &str {
        &self.definition.digest
    }

    /// Exact references absent from the frozen installation, in canonical order.
    pub fn missing(&self) -> &[ComponentRef] {
        &self.missing
    }

    pub fn readiness(&self) -> HarnessReadiness {
        if self.missing.is_empty() {
            HarnessReadiness::Ready
        } else {
            HarnessReadiness::Unavailable
        }
    }
}

/// One normalized result and, when every exact dependency resolves, its custody.
pub struct HarnessResolution<T> {
    pub summary: HarnessResolutionSummary,
    pub prepared: Option<PreparedHarness<T>>,
}

/// Retains the exact original native bundle without serializing its handles.
///
/// Preparation does not bypass a handle's current authorization or lifecycle.
/// Removing/replacing underlying registrations remains subject to their owner;
/// this wrapper introduces no new retirement or activation authority.
pub struct PreparedHarness<T> {
    definition: Arc<ResolvedDefinition>,
    installed: Arc<Frozen<T>>,
}

impl<T> Clone for PreparedHarness<T> {
    fn clone(&self) -> Self {
        Self {
            definition: self.definition.clone(),
            installed: self.installed.clone(),
        }
    }
}

impl<T> PreparedHarness<T> {
    pub fn definition(&self) -> &HarnessDefinition {
        self.definition.definition.as_definition()
    }

    pub fn digest(&self) -> &str {
        &self.definition.digest
    }

    /// The trusted host's original concrete handles, with their normal contracts.
    pub fn components(&self) -> &T {
        &self.installed.components
    }
}
