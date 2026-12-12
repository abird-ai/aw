//! AW-P6-8A owning-host adapter for presentation-only extension settings.
//!
//! Definitions come from explicitly installed TRUSTED Rust extensions, not
//! model/project text. User values are inert config data, written through the
//! existing atomic locked CAS. Project values are rescanned through the
//! existing no-follow, hash-pinned ProjectCatalog on EACH resolution; untrusted
//! or changed source data never becomes a setting. CLI values are temporary.
//! Secret setting values are not supported on this data channel: they MUST
//! use separately reviewed encrypted current-owner SecretStore custody.
use crate::{config, project_resources::Catalog, Error, Result};
use aw_ui_extension::settings::{
    OrdinarySetting, ResolvedSetting, SettingDefinition, SettingError, SettingKey, SettingKind,
    SettingSource, SettingValue, SettingsRegistry,
};
use std::{collections::BTreeMap, path::Path};

fn issue(error: SettingError) -> Error {
    match error {
        SettingError::NotRegistered | SettingError::SecretDenied => Error::Denied(
            "unregistered or private extension setting requires separate owner authority",
        ),
        SettingError::Limit => Error::Limit("extension setting registry exceeds bounds"),
        SettingError::Duplicate | SettingError::InvalidDefinition | SettingError::InvalidValue => {
            Error::Denied("extension setting failed registered type, value or bound validation")
        }
    }
}

fn saved_value(
    cfg: &config::FileConfig,
    extension: &str,
    name: &str,
) -> Result<Option<SettingValue>> {
    cfg.extension_settings
        .get(extension)
        .and_then(|settings| settings.get(name))
        .map(|value| {
            serde_json::from_value::<SettingValue>(value.clone()).map_err(|_| {
                Error::Denied("saved extension setting contains an unrecognized or secret value")
            })
        })
        .transpose()
}

/// A project setting may be sourced ONLY from `.agents/settings/E.K.json`
/// after a *fresh* descriptor-relative scan and equality with the operator's
/// explicit approved digest snapshot. A caller cannot insert an arbitrary
/// pre-verified project value, skip approval or reuse a prior stale scan.
fn project_value(
    cfg: &config::FileConfig,
    extension: &str,
    name: &str,
    project: &Path,
    cwd: &Path,
) -> Result<Option<SettingValue>> {
    let fresh = Catalog::scan(project, cwd)?;
    fresh.verify(cfg)?;
    let file = format!("{extension}.{name}");
    fresh
        .extension_settings
        .get(&file)
        .map(|source| {
            if source.path != format!(".agents/settings/{file}.json") {
                return Err(Error::Denied(
                    "project extension setting does not match pinned path",
                ));
            }
            let value: serde_json::Value = serde_json::from_str(&source.content)
                .map_err(|_| Error::Denied("project extension setting must be typed JSON"))?;
            config::validate_extension_settings(&BTreeMap::from([(
                extension.to_owned(),
                BTreeMap::from([(name.to_owned(), value.clone())]),
            )]))?;
            serde_json::from_value(value).map_err(|_| Error::Denied("invalid project setting type"))
        })
        .transpose()
}

/// Resolves CLI > freshly hash-verified project > durable user > default.
/// There is no implicit project selection: a caller must identify one approved
/// root/cwd, and any trust or source revision mismatch is a hard DENY, never a
/// fallback that could hide malicious changed project data.
pub fn resolve(
    registry: &SettingsRegistry,
    path: Option<&Path>,
    extension: &str,
    name: &str,
    cli: Option<&SettingValue>,
    project: Option<(&Path, &Path)>,
) -> Result<ResolvedSetting> {
    let definition = registry.definition(extension, name).map_err(issue)?;
    let (project, user) = configured_layers(path, definition, project)?;
    registry
        .resolve(extension, name, cli, project.as_ref(), user.as_ref())
        .map_err(issue)
}

/// Resolve an exact ordinary registration through the same config and Project trust checks.
/// The result is host data; resolving it does not release it to any callback.
pub fn resolve_key<T: OrdinarySetting>(
    registry: &SettingsRegistry,
    path: Option<&Path>,
    key: &SettingKey<T>,
    cli: Option<&SettingValue>,
    project: Option<(&Path, &Path)>,
) -> Result<(Option<T>, SettingSource)> {
    let definition = registry.retain_definition(key).map_err(issue)?;
    let (project, user) = configured_layers(path, &definition, project)?;
    registry
        .resolve_key(key, cli, project.as_ref(), user.as_ref())
        .map_err(issue)
}

/// Prepare one ABI 3 scalar from a currently registered native setting. Does not
/// select a recipient or invoke a callback. No registry snapshot spans file I/O.
#[cfg(feature = "native-ui")]
pub fn prepare_process_setting<T: OrdinarySetting>(
    registry: &aw_agent_core::ExtensionRegistry,
    path: Option<&Path>,
    setting: &aw_agent_core::extension_registry::authoring::PinnedSetting<T>,
    cli: Option<&SettingValue>,
    project: Option<(&Path, &Path)>,
) -> Result<(aw_extensions::ReleasedSetting, SettingSource)> {
    use aw_control::process_extension::{PublicSetting, Token};
    let key = setting.key();
    let definition = registry
        .snapshot()?
        .settings()
        .retain_definition(key)
        .map_err(issue)?;
    let (project, user) = configured_layers(path, &definition, project)?;
    let resolved = registry
        .snapshot()?
        .settings()
        .resolve_key_value(key, cli, project.as_ref(), user.as_ref())
        .map_err(issue)?;
    let value = resolved.value.map(|v| match v {
        SettingValue::Boolean(b) => PublicSetting::Boolean(b),
        SettingValue::Integer(n) => PublicSetting::Integer(n),
        SettingValue::Text(s) => PublicSetting::Text(s),
    });
    if let Some(v) = &value {
        v.validate()
            .map_err(|_| Error::Denied("setting value is not representable on ABI 3"))?;
    }
    Ok((
        aw_extensions::ReleasedSetting {
            key: Token::new(resolved.name)
                .map_err(|_| Error::Denied("setting key is not an ABI 3 label"))?,
            value,
        },
        resolved.source,
    ))
}

fn configured_layers(
    path: Option<&Path>,
    definition: &SettingDefinition,
    project: Option<(&Path, &Path)>,
) -> Result<(Option<SettingValue>, Option<SettingValue>)> {
    if matches!(definition.kind, SettingKind::Secret { .. }) {
        return Err(Error::Denied(
            "secret settings require a separately authorized encrypted vault",
        ));
    }
    let cfg = config::load(path)?;
    let user = saved_value(&cfg, &definition.extension, &definition.name)?;
    let project = project
        .map(|(root, cwd)| project_value(&cfg, &definition.extension, &definition.name, root, cwd))
        .transpose()?
        .flatten();
    Ok((project, user))
}

/// Compare-and-swap this exact user setting under config::mutate's existing
/// file-system lock; never write whole extension groups or replace unrelated
/// profile/skills/UI config. `expected=None` requires this key be unset.
/// A successful SET is DATA only; no action/tool/provider grant is issued.
pub fn set(
    registry: &SettingsRegistry,
    path: Option<&Path>,
    extension: &str,
    name: &str,
    expected: Option<&SettingValue>,
    value: SettingValue,
) -> Result<ResolvedSetting> {
    registry
        .validate_user_value(extension, name, &value)
        .map_err(issue)?;
    let (committed, ()) = config::mutate(path, |cfg| {
        let prior = saved_value(cfg, extension, name)?;
        if prior.as_ref() != expected {
            return Err(Error::Conflict(
                "extension setting changed since expected revision; reload",
            ));
        }
        cfg.extension_settings
            .entry(extension.to_owned())
            .or_default()
            .insert(
                name.into(),
                serde_json::to_value(&value)
                    .map_err(|_| Error::Storage("cannot encode typed extension setting"))?,
            );
        config::validate_extension_settings(&cfg.extension_settings)?;
        Ok(())
    })?;
    let user = saved_value(&committed, extension, name)?;
    registry
        .resolve(extension, name, None, None, user.as_ref())
        .map_err(issue)
}

/// Exact CAS removal reveals a default but never copies it into user config.
/// Resetting a current secret key from this presentation-only API is forbidden.
pub fn reset(
    registry: &SettingsRegistry,
    path: Option<&Path>,
    extension: &str,
    name: &str,
    expected: Option<&SettingValue>,
) -> Result<ResolvedSetting> {
    let definition = registry.definition(extension, name).map_err(issue)?;
    if matches!(definition.kind, SettingKind::Secret { .. }) {
        return Err(Error::Denied(
            "secret reset requires separate vault owner authorization",
        ));
    }
    let (_committed, ()) = config::mutate(path, |cfg| {
        let prior = saved_value(cfg, extension, name)?;
        if prior.as_ref() != expected {
            return Err(Error::Conflict(
                "extension setting changed before reset; reload",
            ));
        }
        if let Some(group) = cfg.extension_settings.get_mut(extension) {
            group.remove(name);
            if group.is_empty() {
                cfg.extension_settings.remove(extension);
            }
        }
        config::validate_extension_settings(&cfg.extension_settings)?;
        Ok(())
    })?;
    registry
        .resolve(extension, name, None, None, None)
        .map_err(issue)
}

/// Enumerate redacted *public* values of only currently registered settings.
/// No mystery/unregistered keys in config are exposed as an active manifest.
pub fn list(registry: &SettingsRegistry, path: Option<&Path>) -> Result<Vec<ResolvedSetting>> {
    let cfg = config::load(path)?;
    registry
        .definitions()
        .map(|definition| {
            if matches!(definition.kind, SettingKind::Secret { .. }) {
                return Ok(ResolvedSetting {
                    extension: definition.extension.clone(),
                    name: definition.name.clone(),
                    value: None,
                    source: aw_ui_extension::settings::SettingSource::Unset,
                });
            }
            let user = saved_value(&cfg, &definition.extension, &definition.name)?;
            registry
                .resolve(
                    &definition.extension,
                    &definition.name,
                    None,
                    None,
                    user.as_ref(),
                )
                .map_err(issue)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            Self(crate::test_support::temp_dir("extension-settings"))
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn registry() -> SettingsRegistry {
        SettingsRegistry::new([
            SettingDefinition {
                extension: "extension.foo".into(),
                name: "visibility".into(),
                kind: SettingKind::Boolean,
                default: Some(SettingValue::Boolean(false)),
                description: String::new(),
            },
            SettingDefinition {
                extension: "extension.foo".into(),
                name: "count".into(),
                kind: SettingKind::Integer { min: 0, max: 9 },
                default: Some(SettingValue::Integer(1)),
                description: String::new(),
            },
            SettingDefinition {
                extension: "extension.foo".into(),
                name: "secret".into(),
                kind: SettingKind::Secret { max_bytes: 200 },
                default: None,
                description: String::new(),
            },
        ])
        .unwrap()
    }
    #[test]
    fn aw_p6_8a_real_atomic_persistence_cas_reset_and_unrelated_merge() {
        let tmp = Temp::new();
        let path = tmp.0.join("config.toml");
        let reg = registry();
        let initial = set(
            &reg,
            Some(&path),
            "extension.foo",
            "visibility",
            None,
            SettingValue::Boolean(true),
        )
        .unwrap();
        assert_eq!(initial.source, SettingSource::User);
        assert!(path.exists());
        assert_eq!(
            resolve(&reg, Some(&path), "extension.foo", "visibility", None, None)
                .unwrap()
                .value,
            Some(SettingValue::Boolean(true))
        );
        assert!(
            set(
                &reg,
                Some(&path),
                "extension.foo",
                "visibility",
                None,
                SettingValue::Boolean(false)
            )
            .is_err(),
            "stale absent CAS may not overwrite current user choice"
        );
        assert!(
            set(
                &reg,
                Some(&path),
                "extension.foo",
                "count",
                None,
                SettingValue::Integer(10)
            )
            .is_err(),
            "manifest bounds enforced before disk mutation"
        );
        let snapshot = config::load(Some(&path)).unwrap();
        set(
            &reg,
            Some(&path),
            "extension.foo",
            "count",
            None,
            SettingValue::Integer(3),
        )
        .unwrap();
        let mut independent = snapshot.clone();
        independent.ui.show_ttft = !independent.ui.show_ttft;
        let merged = config::save_changes(Some(&path), &snapshot, &independent).unwrap();
        assert_eq!(
            merged.extension_settings["extension.foo"].len(),
            2,
            "existing save_changes cannot overwrite independent extension mutations"
        );
        let count_before = Some(SettingValue::Integer(3));
        let revealed = reset(
            &reg,
            Some(&path),
            "extension.foo",
            "count",
            count_before.as_ref(),
        )
        .unwrap();
        assert_eq!(revealed.source, SettingSource::Default);
        assert_eq!(revealed.value, Some(SettingValue::Integer(1)));
        assert!(reset(&reg, Some(&path), "extension.foo", "visibility", None).is_err());
        let views = list(&reg, Some(&path)).unwrap();
        assert_eq!(views.len(), 3);
        assert!(views
            .iter()
            .find(|view| view.name == "secret")
            .unwrap()
            .value
            .is_none());
        let text = fs::read_to_string(path).unwrap();
        assert!(!text.contains("extension.foo.secret"));
        assert!(!text.contains("exfil"));
    }
    #[test]
    fn aw_p6_8a_source_repin_and_cli_priority_are_verified_each_read() {
        let tmp = Temp::new();
        let root = tmp.0.join("project");
        let settings = root.join(".agents/settings");
        fs::create_dir_all(&settings).unwrap();
        let filename = settings.join("extension.foo.visibility.json");
        fs::write(&filename, r#"{"type":"boolean","value":false}"#).unwrap();
        let path = tmp.0.join("config.toml");
        let reg = registry();
        set(
            &reg,
            Some(&path),
            "extension.foo",
            "visibility",
            None,
            SettingValue::Boolean(true),
        )
        .unwrap();
        assert!(
            resolve(
                &reg,
                Some(&path),
                "extension.foo",
                "visibility",
                None,
                Some((&root, &root))
            )
            .is_err(),
            "discovered project JSON is DATA until user approves exact fingerprint"
        );
        Catalog::scan(&root, &root)
            .unwrap()
            .trust(Some(&path))
            .unwrap();
        let project = resolve(
            &reg,
            Some(&path),
            "extension.foo",
            "visibility",
            None,
            Some((&root, &root)),
        )
        .unwrap();
        assert_eq!(project.source, SettingSource::TrustedProject);
        assert_eq!(project.value, Some(SettingValue::Boolean(false)));
        let cli = SettingValue::Boolean(true);
        assert_eq!(
            resolve(
                &reg,
                Some(&path),
                "extension.foo",
                "visibility",
                Some(&cli),
                Some((&root, &root))
            )
            .unwrap()
            .source,
            SettingSource::Cli
        );
        fs::write(&filename, r#"{"type":"boolean","value":true}"#).unwrap();
        assert!(
            resolve(
                &reg,
                Some(&path),
                "extension.foo",
                "visibility",
                Some(&cli),
                Some((&root, &root))
            )
            .is_err(),
            "CLI override cannot mask a revoked or changed pinned project file"
        );
        assert_eq!(
            resolve(&reg, Some(&path), "extension.foo", "visibility", None, None)
                .unwrap()
                .source,
            SettingSource::User
        );
        Catalog::revoke(&root, Some(&path)).unwrap();
        assert!(resolve(
            &reg,
            Some(&path),
            "extension.foo",
            "visibility",
            None,
            Some((&root, &root))
        )
        .is_err());
    }
    #[cfg(feature = "native-ui")]
    #[test]
    fn process_setting_checks_current_key_and_wire_integer_range() -> Result<()> {
        use aw_agent_core::{ComponentVersion, ExtensionRegistration, ExtensionRegistry};
        use aw_control::process_extension::PublicSetting;
        let tmp = Temp::new();
        let path = tmp.0.join("config.toml");
        config::save(Some(&path), &config::FileConfig::default())?;
        let mut registry = ExtensionRegistry::new();
        let declare = |stage: &mut ExtensionRegistration<'_>| {
            stage.setting::<i64>(
                ComponentVersion::new("r1", 1)?,
                SettingDefinition {
                    extension: "meter".into(),
                    name: "limit".into(),
                    kind: SettingKind::Integer {
                        min: 0,
                        max: i64::MAX,
                    },
                    default: None,
                    description: String::new(),
                },
            )
        };
        let old = registry.register("meter", None, declare)?;
        let (unset, source) = prepare_process_setting(&registry, Some(&path), &old, None, None)?;
        assert_eq!(source, SettingSource::Unset);
        assert!(unset.value.is_none());
        registry.remove_setting(old.key(), None)?;
        let current = registry.register("meter", None, declare)?;
        assert!(matches!(
            prepare_process_setting(&registry, Some(&tmp.0), &old, None, None),
            Err(Error::Denied(
                "unregistered or private extension setting requires separate owner authority"
            ))
        ));
        let limit = |n| {
            prepare_process_setting(
                &registry,
                Some(&path),
                &current,
                Some(&SettingValue::Integer(n)),
                None,
            )
        };
        let max = (1_i64 << 53) - 1;
        let (allowed, source) = limit(max)?;
        assert_eq!(source, SettingSource::Cli);
        assert!(matches!(allowed.value, Some(PublicSetting::Integer(n)) if n == max));
        assert!(matches!(
            limit(max + 1),
            Err(Error::Denied("setting value is not representable on ABI 3"))
        ));
        Ok(())
    }

    #[tokio::test]
    #[cfg(unix)]
    #[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
    async fn only_explicitly_released_verified_setting_reaches_process_action() {
        use aw_agent_core::{CancellationToken, ExtensionRegistry};
        use aw_control::process_extension::{Body, Fault, PublicSetting, Token};
        use aw_extensions::{install_process_actions, Options, ProcessInvocation, ReleasedSetting};
        use tokio::time::{Duration, Instant};

        let tmp = Temp::new();
        let path = tmp.0.join("config.toml");
        let root = tmp.0.join("project");
        let dir = root.join(".agents/settings");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("greeter.greeting.json");
        fs::write(&file, r#"{"type":"text","value":"Welcome"}"#).unwrap();
        let def = SettingDefinition {
            extension: "greeter".into(),
            name: "greeting".into(),
            kind: SettingKind::Text { max_bytes: 64 },
            default: Some(SettingValue::Text("Default".into())),
            description: String::new(),
        };
        let settings = SettingsRegistry::new([def.clone()]).unwrap();
        let key = settings.key::<String>("greeter", "greeting").unwrap();
        let foreign = SettingsRegistry::new([def]).unwrap();
        assert!(matches!(
            resolve_key(&foreign, Some(&root), &key, None, None),
            Err(Error::Denied(
                "unregistered or private extension setting requires separate owner authority"
            ))
        ));
        set(
            &settings,
            Some(&path),
            "greeter",
            "greeting",
            None,
            SettingValue::Text("User".into()),
        )
        .unwrap();
        assert_eq!(
            resolve_key(&settings, Some(&path), &key, None, None).unwrap(),
            (Some("User".into()), SettingSource::User)
        );
        let resolve = |cli| resolve_key(&settings, Some(&path), &key, cli, Some((&root, &root)));
        assert!(matches!(
            resolve(None),
            Err(Error::Denied(
                "project resource files are not trusted; explicitly approve exact source hashes"
            ))
        ));
        Catalog::scan(&root, &root)
            .unwrap()
            .trust(Some(&path))
            .unwrap();
        let (value, source) = resolve(None).unwrap();
        assert_eq!(source, SettingSource::TrustedProject);
        let released = ReleasedSetting {
            key: Token::new(&key.definition().name).unwrap(),
            value: value.map(PublicSetting::Text),
        };

        let registry = ExtensionRegistry::new();
        let options = Options {
            abi: Some(3),
            processes: vec![format!("greeter={}", std::env::var("AW_NODE").unwrap())],
            pins: vec!["greeter=demo.1".into()],
            child_args: vec![concat!(
                "greeter=",
                env!("CARGO_MANIFEST_DIR"),
                "/examples/process-extension-ts/greet.mts"
            )
            .into()],
            ..Default::default()
        };
        let handles = install_process_actions(&registry, 0, &options)
            .await
            .unwrap();
        let action = registry.snapshot().unwrap().action(&handles[0]).unwrap();
        let cancel = CancellationToken::new();
        let run = |setting| {
            action.invoke(
                ProcessInvocation {
                    deadline: Instant::now() + Duration::from_secs(3),
                    cancellation: &cancel,
                    nested_calls: 1,
                    setting,
                },
                Body::new(serde_json::json!("Ada")).unwrap(),
            )
        };
        assert_eq!(run(None).await.unwrap(), Err(Fault::PermissionDenied));
        assert_eq!(
            run(Some(&released)).await.unwrap().unwrap().get(),
            "Welcome, Ada!"
        );
        #[cfg(feature = "native-ui")]
        let (native, prepared) = {
            let pin = registry
                .register("greeter", None, |stage| {
                    stage.setting::<String>(
                        aw_agent_core::ComponentVersion::new("config-v1", 1)?,
                        key.definition().clone(),
                    )
                })
                .unwrap();
            let (setting, source) =
                prepare_process_setting(&registry, Some(&path), &pin, None, Some((&root, &root)))
                    .unwrap();
            assert_eq!(source, SettingSource::TrustedProject);
            (pin, setting)
        };
        #[cfg(feature = "native-ui")]
        assert_eq!(
            run(Some(&prepared)).await.unwrap().unwrap().get(),
            "Welcome, Ada!"
        );
        fs::write(file, r#"{"type":"text","value":"Changed"}"#).unwrap();
        #[cfg(feature = "native-ui")]
        assert!(matches!(
            prepare_process_setting(
                &registry,
                Some(&path),
                &native,
                Some(&SettingValue::Text("Override".into())),
                Some((&root, &root))
            ),
            Err(Error::Denied(
                "project resource files changed; explicitly re-trust this exact source snapshot"
            ))
        ));
        assert!(matches!(
            resolve(Some(&SettingValue::Text("Override".into()))),
            Err(Error::Denied(
                "project resource files changed; explicitly re-trust this exact source snapshot"
            ))
        ));
        assert_eq!(run(None).await.unwrap(), Err(Fault::PermissionDenied));
    }

    #[test]
    fn aw_p6_8a_secret_and_unregistered_data_never_become_active_grants() {
        let tmp = Temp::new();
        let path = tmp.0.join("config.toml");
        let reg = registry();
        assert!(set(
            &reg,
            Some(&path),
            "extension.foo",
            "secret",
            None,
            SettingValue::Text("bearer_should_never_persist".into())
        )
        .is_err());
        assert!(!path.exists());
        assert!(set(
            &reg,
            Some(&path),
            "unknown",
            "any",
            None,
            SettingValue::Boolean(true)
        )
        .is_err());
        assert!(!path.exists());
        assert!(reg
            .resolve(
                "extension.foo",
                "visibility",
                Some(&SettingValue::Text("not-a-bool".into())),
                None,
                None
            )
            .is_err());
    }
}
