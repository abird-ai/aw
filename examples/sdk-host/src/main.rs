//! Run with `cargo run -p aw-sdk-example`. No HTTP, CLI editor or server dependency.
mod fixture;

use aw_agent_core::{
    extension_registry::authoring::ProviderHandle, AccountDescriptor, Agent, AgentOptions,
    CancellationToken, ComponentVersion, ExtensionRegistry, PrincipalId, ProviderAccounts, Result,
};
use aw_example_extension::PolicyExtension;
use fixture::LocalFixture;
use std::sync::Arc;

fn publish_fixture(
    registry: &ExtensionRegistry,
    revision: &str,
) -> Result<ProviderHandle<LocalFixture>> {
    registry.register("sdk-demo", None, |stage| {
        stage.provider(
            "local-echo",
            ComponentVersion::new(revision, 1)?,
            Arc::new(LocalFixture),
        )
    })
}

fn fixture_account(actor: &PrincipalId) -> AccountDescriptor {
    AccountDescriptor::personal("fixture", actor.clone(), "local", ["echo".into()])
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let registry = ExtensionRegistry::new();
    let key = registry.install("example-policy", "v1", Some(0), &PolicyExtension)?;
    let provider = publish_fixture(&registry, "v1")?;
    let snapshot = registry.snapshot()?;
    let actor = PrincipalId::new("local")?;
    let accounts = ProviderAccounts::new("local")?;
    registry.bind_provider(&provider, &accounts, fixture_account(&actor))?;
    let selected = accounts.select(&actor, "fixture", "echo")?;
    let mut agent = Agent::builder_from_selection(selected, AgentOptions::new("fixture", "echo"))
        .shared_hook(snapshot.hook(&key)?)
        .build()?;
    #[cfg(not(feature = "media"))]
    let request = agent.prompt("Hello from another Rust crate.");
    #[cfg(feature = "media")]
    let request = {
        let clip = aw_agent_core::PromptMedia::from_bytes(
            include_bytes!("../../sdk-client/fixtures/pixel.webm").to_vec(),
        )
        .map_err(|_| aw_agent_core::Error::Config("invalid example clip".into()))?;
        let input = aw_agent_core::Input::follow_up("Describe the attachment.").attach(clip);
        agent.generate(input.into_generate()?)
    };
    let stop = CancellationToken::new();
    let turn = request
        .cancel_on(&stop)
        .on_preview(|delta| {
            eprint!("{delta}");
            Ok(())
        })
        .await?;
    eprintln!(
        "\nOutcome: {:?}; retained turns: {}",
        turn.record().outcome,
        agent.turns().len()
    );
    if let Some(text) = turn.answer().and_then(|answer| answer.text()) {
        println!("{text}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn published_provider_requires_a_separate_account_binding() -> Result<()> {
        let mut root = ExtensionRegistry::new();
        let before = root.snapshot()?;
        let key = publish_fixture(&root, "v1")?;
        root.install("example-policy", "v1", Some(1), &PolicyExtension)?;
        assert!(root
            .register("sdk-demo", Some(2), |stage| {
                let version = ComponentVersion::new("v1", 1)?;
                stage.resource("note", version.clone(), Arc::new("inert"))?;
                let _ = stage.provider("local-echo", version, Arc::new(LocalFixture));
                Ok(())
            })
            .is_err());
        let snapshot = root.snapshot()?;
        assert_eq!(root.revision()?, 2);
        assert_eq!(snapshot.resources().count(), 0);
        let actor = PrincipalId::new("local")?;
        let accounts = ProviderAccounts::new("local")?;
        let descriptor = fixture_account(&actor);
        let foreign = publish_fixture(&ExtensionRegistry::new(), "v1")?;
        assert_eq!(before.providers().len(), 0);
        assert!(root
            .bind_provider(&foreign, &accounts, descriptor.clone())
            .is_err());
        assert!(accounts.visible_accounts(&actor)?.is_empty());
        assert!(accounts.select(&actor, "fixture", "echo").is_err());
        assert_eq!(snapshot.provider_revision(), 1);
        assert_eq!(snapshot.providers().len(), 1);
        assert!(root
            .bind_provider(&key, &ProviderAccounts::new("other")?, descriptor.clone())
            .is_err());
        root.bind_provider(&key, &accounts, descriptor)?;
        assert!(accounts
            .select(&PrincipalId::new("other")?, "fixture", "echo")
            .is_err());
        assert!(accounts.select(&actor, "fixture", "other").is_err());
        let selection = accounts.select(&actor, "fixture", "echo")?;
        let component = selection.authorized_component()?.unwrap();
        assert_eq!(component.owner, "sdk-demo");
        assert_eq!(component.id, "local-echo");
        assert_eq!(&component.version, &key.name().version);
        let mut agent =
            Agent::builder_from_selection(selection.clone(), AgentOptions::new("fixture", "echo"))
                .build()?;
        assert!(agent
            .prompt("hi")
            .await?
            .into_record()
            .answer
            .contains("echo: hi"));
        drop(before);
        drop(snapshot);
        assert!(root.remove_provider(&key, Some(2)).is_err());
        accounts.revoke("fixture")?;
        assert!(selection.revalidate().is_err());
        assert!(agent.prompt("no fallback").await.is_err());
        assert_eq!(agent.turns().len(), 1);
        assert!(root.remove_provider(&key, Some(2)).is_err());
        drop(agent);
        drop(selection);
        assert_eq!(root.remove_provider(&key, Some(2))?, 3);
        let replacement = publish_fixture(&root, "v1")?;
        let after = root.snapshot()?;
        assert_eq!(after.provider_revision(), 3);
        assert!(root
            .bind_provider(&key, &accounts, fixture_account(&actor))
            .is_err());
        root.bind_provider(&replacement, &accounts, fixture_account(&actor))?;
        Ok(())
    }

    #[tokio::test]
    async fn retire_replaced_provider_without_revoking_the_current_account() -> Result<()> {
        let mut root = ExtensionRegistry::new();
        let actor = PrincipalId::new("local")?;
        let accounts = ProviderAccounts::new("local")?;
        let old = publish_fixture(&root, "v1")?;
        let mut account = fixture_account(&actor);
        account.allowed_models.insert("review".into());
        root.bind_provider(&old, &accounts, account.clone())?;
        let retained = accounts.select(&actor, "fixture", "echo")?;
        let mut original =
            Agent::builder_from_selection(retained.clone(), AgentOptions::new("fixture", "echo"))
                .build()?;
        original.set_model("review")?;
        assert!(original
            .default_selection()?
            .same_account_registration(&retained));
        assert!(original.set_model("unlisted").is_err());
        assert_eq!(original.options().model, "review");

        let new = publish_fixture(&root, "v2")?;
        retained.revalidate()?; // neither model choice nor publication changed the account
        root.bind_provider(&new, &accounts, account)?;
        let current = accounts.select(&actor, "fixture", "echo")?;
        let identity = current.identity().clone();
        assert_eq!(
            current.authorized_component()?.unwrap().version,
            new.name().version
        );
        assert!(retained.revalidate().is_err());
        assert!(original.set_model("echo").is_err());
        assert!(original.prompt("stale selection").await.is_err());
        assert!(original.turns().is_empty());
        drop(original);
        assert!(matches!(
            root.remove_provider(&old, Some(2)),
            Err(aw_agent_core::Error::Conflict(
                "native definition still has live users"
            ))
        ));
        drop(retained);
        assert_eq!(root.remove_provider(&old, Some(2))?, 3);
        accounts.select_exact(&actor, &identity)?;
        let mut agent =
            Agent::builder_from_selection(current, AgentOptions::new("fixture", "echo")).build()?;
        assert!(agent
            .prompt("replacement")
            .await?
            .into_record()
            .answer
            .contains("echo: replacement"));
        Ok(())
    }

    #[tokio::test]
    async fn publishing_a_native_unit_does_not_activate_its_hook() -> Result<()> {
        let root = ExtensionRegistry::new();
        let before = root.snapshot()?;
        let mut agent = Agent::builder()
            .model(Arc::new(LocalFixture), AgentOptions::new("fixture", "echo"))
            .build()?;
        for (id, rev) in [("other-policy", "v1"), ("example-policy", "v2")] {
            assert!(matches!(
                root.install(id, rev, Some(0), &PolicyExtension),
                Err(aw_agent_core::Error::Denied(
                    "native Extension selection mismatch"
                ))
            ));
        }
        let key = root.install("example-policy", "v1", Some(0), &PolicyExtension)?;
        assert!(before.hook(&key).is_err());
        assert!(root
            .install("example-policy", "v1", Some(1), &PolicyExtension)
            .is_err());
        assert_eq!(root.revision()?, 1);

        let answer = agent.prompt("DEMO_BLOCK").await?.into_record().answer;
        assert!(answer.contains("[SDK fixture, not an LLM]"));
        agent.register_host_hook(root.snapshot()?.hook(&key)?)?;
        let result = agent.prompt("DEMO_BLOCK").await;
        assert!(matches!(
            result,
            Err(aw_agent_core::Error::Denied(
                "example policy rejected this demonstration marker"
            ))
        ));
        assert_eq!(agent.turns().len(), 1);
        Ok(())
    }
}
