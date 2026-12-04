#![cfg(feature = "service")]

use aw_agent_core::{
    extension_registry::authoring::Action, ComponentVersion, Error, ExtensionRegistry, PrincipalId,
    Result,
};
use aw_host::{
    service::{AgentPermissions, AgentSnapshot, Agents},
    CallContext, Service,
};
use aw_store::{SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use std::sync::Arc;

struct Rename;
// A native action can borrow the authenticated owner's actual port. No encoded
// request or fabricated Tool/Turn identity is needed for an Agent metadata edit.
struct Edit<'a> {
    agents: Agents<'a>,
    caller: &'a CallContext<'a>,
}
struct Title {
    expected: u64,
    text: String,
}
impl Action for Rename {
    type Context<'a> = Edit<'a>;
    type Input = Title;
    type Output = AgentSnapshot;
    async fn run<'a>(&'a self, ctx: Edit<'a>, input: Title) -> Result<AgentSnapshot> {
        ctx.agents
            .edit(ctx.caller, ".", input.expected, &input.text)
    }
}

#[tokio::test]
async fn retained_native_action_does_not_retain_revoked_agent_edit_access() -> Result<()> {
    let store = SessionStore::in_memory()?;
    let owner = PrincipalId::new("internal:fixture:native-action-owner")?;
    let collaborator = PrincipalId::new("internal:fixture:native-action-caller")?;
    let (session, branch) = store.create(
        &owner,
        "original",
        SessionBinding {
            working_directory: "/tmp".into(),
            tool_root: "/tmp".into(),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        },
    )?;
    let binding = store.agent_binding(&owner, &session.id, &branch.id)?;
    let project = format!(
        "/d:{}/i:{}/p:{}",
        binding.domain_handle, binding.identity_handle, binding.project_handle
    );
    let agent = format!("{project}/a:{}", binding.agent_handle);
    let service = Service::from_store(store.clone());
    let host = CallContext::from_trusted_host(&owner, &agent, &project)?;
    let caller = CallContext::from_trusted_host(&collaborator, &agent, &project)?;
    let group = store.create_principal_group(
        &owner,
        None,
        "Rename collaborators",
        std::slice::from_ref(&collaborator),
    )?;
    let agents = service.agents();
    let original = agents.get(&host, ".")?;
    let registry = ExtensionRegistry::new();
    let key = registry.register("fixture", Some(0), |r| {
        r.action(
            "rename",
            ComponentVersion::new("rename-v1", 1)?,
            "Rename",
            "Update the Agent title",
            Arc::new(Rename),
        )
    })?;
    let action = registry.snapshot()?.action(&key)?;
    let edit = || Edit {
        agents,
        caller: &caller,
    };
    let title = |expected| Title {
        expected,
        text: "renamed".into(),
    };
    assert!(matches!(
        action.run(edit(), title(original.rev)).await,
        Err(Error::Denied(_))
    ));
    let granted = agents.access_set(
        &host,
        ".",
        &group.reference,
        Some(AgentPermissions::ALL),
        original.rev,
    )?;
    let updated = action.run(edit(), title(granted.rev)).await?;
    assert_eq!(updated, store.agent_get(&collaborator, &agent)?);
    assert_eq!(updated.title, "renamed");
    let revoked = agents.access_set(&host, ".", &group.reference, None, updated.rev)?;
    assert!(matches!(
        action.run(edit(), title(revoked.rev)).await,
        Err(Error::Denied(_))
    ));
    assert_eq!(revoked, store.agent_get(&owner, &agent)?);
    Ok(())
}

#[cfg(feature = "native-ui")]
#[test]
fn checked_installation_requires_and_retains_the_original_native_dependencies() -> Result<()> {
    use aw_agent_core::extension_registry::authoring::ui::settings::{
        SettingDefinition, SettingKind,
    };
    use aw_control::{ComponentBinding, ComponentRef, ComponentRole};
    use aw_host::FrozenComponents;

    let mut registry = ExtensionRegistry::new();
    let version = ComponentVersion::new("build-v1", 1)?;
    let (action, content, setting) = registry.register("fixture", Some(0), |r| {
        Ok((
            r.action("rename", version.clone(), "Rename", "", Arc::new(Rename))?,
            r.resource("help", version.clone(), Arc::new("Help"))?,
            r.setting::<bool>(
                version,
                SettingDefinition {
                    extension: "fixture".into(),
                    name: "enabled".into(),
                    kind: SettingKind::Boolean,
                    default: None,
                    description: String::new(),
                },
            )?,
        ))
    })?;
    let reference = |role, id: &str| ComponentRef {
        role,
        owner: "fixture".into(),
        id: id.into(),
        revision: "build-v1".into(),
        contract_version: 1,
    };
    let a = reference(ComponentRole::Action, "rename");
    let r = reference(ComponentRole::Resource, "help");
    let s = reference(ComponentRole::Setting, "enabled");
    let bindings = [&a, &r, &s]
        .map(|component| ComponentBinding {
            component: component.clone(),
            dependencies: vec![],
        })
        .to_vec();
    let snapshot = registry.snapshot()?;
    assert!(
        FrozenComponents::from_resolved(bindings.clone(), &snapshot, |resolver| {
            resolver.action(&a, &action)?;
            resolver.resource(&r, &content)?;
            Ok(()) // A setting name alone does not satisfy the checked inventory.
        })
        .is_err()
    );
    let mut wrong = a.clone();
    wrong.revision = "build-v2".into();
    assert!(FrozenComponents::from_resolved(
        vec![ComponentBinding {
            component: wrong.clone(),
            dependencies: vec![]
        }],
        &snapshot,
        |resolver| {
            let _ = resolver.action(&wrong, &action);
            Ok(())
        }
    )
    .is_err());
    let frozen = FrozenComponents::from_resolved(bindings, &snapshot, |resolver| {
        resolver.action(&a, &action)?;
        assert_eq!(*resolver.resource(&r, &content)?, "Help");
        let def = resolver.setting(&s, &setting)?;
        assert_eq!(def.name, "enabled");
        Ok(()) // fixed custody is not delegated to the callback result
    })?;
    drop(snapshot);
    assert!(registry.remove_action(&action, None).is_err());
    assert!(registry.remove_resource(&content, None).is_err());
    drop(frozen);
    registry.remove_action(&action, Some(1))?;
    registry.remove_resource(&content, Some(2))?;
    registry.remove_setting(setting.key(), Some(3))?;
    Ok(())
}
