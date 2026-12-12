//! AW-P6-8A approved, opt-in prompt contributions over the SAME original
//! Agent builder. Extension metadata NEVER grants tools or provider access;
//! all project text is an inert, pinned *data reference*. There is no runtime
//! prompt mutation of an already journaled Session/Agent.
use crate::{config, project_resources::Catalog, Error, Result};
use aw_agent_core::{extension_registry::authoring::ResourceHandle, ExtensionRegistry};
use aw_ui_extension::prompt::{Content, Document, PromptError, PromptRegistry};
use std::{collections::BTreeMap, path::Path};

fn issue(error: PromptError) -> Error {
    match error {
        PromptError::Limit => Error::Limit("approved prompt contribution exceeds bounded size"),
        PromptError::InvalidContribution | PromptError::UnverifiedProjectSource => {
            Error::Denied("invalid or unapproved host prompt contribution source")
        }
    }
}
/// Resolve every project template through the existing no-follow Catalog
/// and re-check its *current* complete approved digest set against config.
/// Arbitrary paths passed by a model, UI extension, or JSON are not read.
pub fn compose(
    registry: &PromptRegistry,
    base: &Document,
    config_path: Option<&Path>,
    project: Option<(&Path, &Path)>,
) -> Result<String> {
    let sources = if registry.requires_project() {
        let (root, cwd) = project.ok_or(Error::Denied(
            "project prompt requires explicit approved root and cwd",
        ))?;
        let cfg = config::load(config_path)?;
        let fresh = Catalog::scan(root, cwd)?;
        fresh.verify(&cfg)?;
        Some(
            fresh
                .templates
                .into_iter()
                .map(|(name, source)| {
                    let digest = config::project_resource_digest(source.content.as_bytes());
                    (name, (digest, source.content))
                })
                .collect::<BTreeMap<_, _>>(),
        )
    } else {
        None
    };
    registry.render(base, sources.as_ref()).map_err(issue)
}

/// Render one explicitly selected Resource as Project reference data for the host.
/// Resolve all contributions from the exact current registration before Project I/O;
/// neither registration nor this read admits the resulting document to an Agent.
pub fn compose_project_resource(
    definitions: &ExtensionRegistry,
    resource: &ResourceHandle<PromptRegistry>,
    base: &Document,
    config_path: Option<&Path>,
    project: (&Path, &Path),
) -> Result<String> {
    let prompts = definitions.snapshot()?.resource(resource)?;
    let entries = prompts.contributions();
    if entries.is_empty()
        || entries.iter().any(|entry| {
            entry.extension != resource.name().extension
                || !matches!(entry.content, Content::Project { .. })
        })
    {
        return Err(Error::Denied(
            "Resource must contain only its Extension's Project prompt references",
        ));
    }
    compose(&prompts, base, config_path, Some(project))
}

/// Explicit host-owned composition only, BEFORE the normal original
/// AgentBuilder is constructed. Does not add an extension Tool, register an
/// external source, update ToolPolicy or contact a provider.
pub fn configured_agent_builder(
    settings: &config::Settings,
    registry: &PromptRegistry,
    config_path: Option<&Path>,
    project: Option<(&Path, &Path)>,
) -> Result<crate::AgentBuilder> {
    let document = Document {
        preamble: settings.system_prompt.clone(),
        ..Document::default()
    };
    let rendered = compose(registry, &document, config_path, project)?;
    let mut effective = settings.clone();
    effective.system_prompt = rendered;
    crate::configured_agent_builder(&effective)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_ui_extension::prompt::{Anchor, Content, Placement, PromptContribution};
    use std::{fs, path::PathBuf};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "aw-8a-prompts-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn contribution(sha: String) -> PromptRegistry {
        PromptRegistry::new([PromptContribution {
            extension: "host.example".into(),
            id: "guide".into(),
            anchor: Anchor::Preamble,
            placement: Placement::After,
            priority: 1,
            content: Content::Project {
                name: "guide".into(),
                sha256: sha,
            },
        }])
        .unwrap()
    }
    #[test]
    fn aw_p6_8a_real_project_prompt_requires_fresh_hash_trust_and_revocation() -> Result<()> {
        use aw_agent_core::ComponentVersion;
        use std::sync::Arc;
        let tmp = Temp::new();
        let root = tmp.0.join("project");
        let file = root.join(".agents/prompts/guide.md");
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(&file, "first\nsecond")?;
        let path = tmp.0.join("config.toml");
        config::mutate(Some(&path), |_| Ok(()))?;
        let trust = || Catalog::scan(&root, &root)?.trust(Some(&path));
        let base = Document {
            preamble: "trusted system".into(),
            ..Document::default()
        };
        let render = |definitions: &ExtensionRegistry,
                      resource: &ResourceHandle<PromptRegistry>| {
            compose_project_resource(definitions, resource, &base, Some(&path), (&root, &root))
        };
        let mut definitions = ExtensionRegistry::new();
        let install = |definitions: &ExtensionRegistry, text: &str| {
            definitions.register("host.example", Some(definitions.revision()?), |stage| {
                stage.resource(
                    "guide",
                    ComponentVersion::new("r1", 1)?,
                    Arc::new(contribution(config::project_resource_digest(
                        text.as_bytes(),
                    ))),
                )
            })
        };
        let key = install(&definitions, "first\nsecond")?;
        let foreign = ExtensionRegistry::new();
        let twin = install(&foreign, "first\nsecond")?;
        assert!(matches!(
            render(&definitions, &twin),
            Err(Error::Unavailable(_))
        ));
        assert!(matches!(
            render(&definitions, &key),
            Err(Error::Denied(
                "project resource files are not trusted; explicitly approve exact source hashes"
            ))
        ));
        trust()?;
        let output = render(&definitions, &key)?;
        assert!(output.starts_with("trusted system"));
        assert!(!output.contains("tool grant: enabled"));
        assert!(output.ends_with("│ first\n│ second"));
        fs::write(&file, "new reference")?;
        assert!(matches!(
            render(&definitions, &key),
            Err(Error::Denied(
                "project resource files changed; explicitly re-trust this exact source snapshot"
            ))
        ));
        trust()?; // Project reapproval does not change the registered template pin.
        assert!(matches!(
            render(&definitions, &key),
            Err(Error::Denied(
                "invalid or unapproved host prompt contribution source"
            ))
        ));
        definitions.remove_resource(&key, None)?;
        let next = install(&definitions, "new reference")?;
        assert!(matches!(
            render(&definitions, &key),
            Err(Error::Unavailable(_))
        ));
        assert!(render(&definitions, &next)?.ends_with("│ new reference"));
        fs::write(&file, "changed again")?;
        Catalog::revoke(&root, Some(&path))?;
        fs::write(&file, "new reference")?; // Restoring the approved bytes does not restore trust.
        assert!(matches!(render(&definitions, &next), Err(Error::Denied(_))));
        Ok(())
    }

    #[test]
    fn project_resource_refuses_inline_or_misattributed_members_before_io() -> Result<()> {
        use aw_agent_core::ComponentVersion;
        use std::sync::Arc;
        let definitions = ExtensionRegistry::new();
        let first = contribution("0".repeat(64)).contributions()[0].clone();
        let mut inline = first.clone();
        inline.id = "inline".into();
        inline.content = Content::Host {
            text: "not Project data".into(),
        };
        let mut other = first.clone();
        other.extension = "other".into();
        let tmp = Temp::new();
        let missing = tmp.0.join("not-present");
        for (revision, entries) in [
            ("a", vec![]),
            ("b", vec![first.clone(), inline]),
            ("c", vec![first, other]),
        ] {
            let bundle = Arc::new(PromptRegistry::new(entries).unwrap());
            let key = definitions.register("host.example", None, |stage| {
                stage.resource("guide", ComponentVersion::new(revision, 1)?, bundle)
            })?;
            assert!(matches!(
                compose_project_resource(
                    &definitions,
                    &key,
                    &Document::default(),
                    Some(&missing),
                    (&missing, &missing)
                ),
                Err(Error::Denied(
                    "Resource must contain only its Extension's Project prompt references"
                ))
            ));
        }
        Ok(())
    }

    #[test]
    fn aw_p6_8a_original_builder_receives_prompt_without_new_tool_grants() {
        let reg = PromptRegistry::new([PromptContribution {
            extension: "host.example".into(),
            id: "append".into(),
            anchor: Anchor::Preamble,
            placement: Placement::After,
            priority: 0,
            content: Content::Host {
                text: "verified host suffix".into(),
            },
        }])
        .unwrap();
        let mut profile = config::builtins().get("llama").unwrap().clone();
        profile.model = Some("fixture-model".into());
        let settings = config::Settings {
            profile_name: "llama".into(),
            profile,
            system_prompt: "original system".into(),
            request_timeout: std::time::Duration::from_secs(5),
            idle_timeout: std::time::Duration::from_secs(5),
            max_output_bytes: 4096,
        };
        let builder = configured_agent_builder(&settings, &reg, None, None).unwrap();
        let agent = builder.build().unwrap();
        assert_eq!(
            agent.options().system_prompt,
            "original system\n\nverified host suffix"
        );
        assert!(
            agent.tool_specs().is_empty(),
            "prompt registry never registers or grants model Tools"
        );
    }
}
