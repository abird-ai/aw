//! Public consumer: pure native inputs and content have no serde requirement.
use aw_agent_core::{
    extension_registry::authoring::{Action, ActionHandle, ResourceHandle},
    AsyncView, ComponentVersion, Error, ExtensionRegistration, ExtensionRegistry, Result, View,
    ViewFailure,
};
use std::sync::Arc;

struct Card(u8, u8);
enum Face {
    Front,
    Back,
}
struct Preview;
impl View for Preview {
    type Resource = Card;
    type Query = ();
    type Output = u8;
    fn read(&self, card: &Card, (): ()) -> std::result::Result<u8, ViewFailure> {
        Ok(card.0)
    }
}
struct BrokenPreview;
impl AsyncView for BrokenPreview {
    type Resource = Card;
    type Query = ();
    type Output = u8;
    async fn read_async(&self, _: &Card, (): ()) -> std::result::Result<u8, ViewFailure> {
        tokio::task::yield_now().await;
        panic!("private preview failure");
    }
}
struct Pick;
impl Action for Pick {
    type Input = Face;
    type Output = u8;
    type Context<'a> = &'a Card;
    async fn run<'a>(&'a self, card: &'a Card, face: Face) -> Result<u8> {
        Ok(match face {
            Face::Front => card.0,
            Face::Back => card.1,
        })
    }
}
fn author(r: &mut ExtensionRegistration<'_>) -> Result<(ResourceHandle<Card>, ActionHandle<Pick>)> {
    let version = ComponentVersion::new("build-1", 1)?;
    Ok((
        r.resource("card", version.clone(), Arc::new(Card(42, 17)))?,
        r.action_with_completions(
            "pick",
            version,
            "Pick card",
            "Use the released card",
            Arc::new(Pick),
            [("Front", Face::Front), ("Back", Face::Back)],
        )?,
    ))
}

#[tokio::test]
async fn root_cas_and_exact_native_custody_include_authored_definitions() -> Result<()> {
    let mut registry = ExtensionRegistry::new();
    let mut stale = None;
    // Win the final CAS from another leaf after obtaining the tentative keys.
    assert!(matches!(
        registry.register("cards", Some(0), |r| {
            stale = Some(author(r)?);
            registry
                .event_types()
                .register::<u8>("cards", "changed", 1)?;
            Ok(())
        }),
        Err(Error::Conflict(_))
    ));
    assert_eq!(registry.revision()?, 1);
    let ((content, action), view, broken) = registry.register("cards", Some(1), |r| {
        Ok((
            author(r)?,
            r.view("preview", 1, Preview)?,
            r.view("broken", 1, BrokenPreview)?,
        ))
    })?;
    let snap = registry.snapshot()?;
    let stale = stale.unwrap();
    assert!(snap.resource(&stale.0).is_err());
    assert!(snap.action(&stale.1).is_err());
    let foreign = ExtensionRegistry::new().register("cards", Some(0), author)?;
    assert!(snap.resource(&foreign.0).is_err());
    assert!(snap.action(&foreign.1).is_err());
    assert!(snap.action_help(&stale.1).is_err());
    assert!(snap.action_help(&foreign.1).is_err());
    let help = snap.action_help(&action)?;
    assert!(std::ptr::eq(
        help.descriptor(),
        snap.actions().next().unwrap()
    ));
    let front = help.descriptor().completions("Fr").next().unwrap().clone();
    let card = snap.resource(&content)?;
    let pick = snap.action(&action)?;
    assert_eq!(pick.run(&card, Face::Front).await?, 42);
    assert_eq!(snap.view(&view)?.read(&card, ()).unwrap(), 42);
    assert_eq!(
        registry
            .read_included_view(&[broken], "cards.broken", &card, ())
            .await,
        Err(ViewFailure::ExecutionFailed)
    );
    assert_eq!(
        registry
            .read_included_view(&[view], "cards.preview", &card, ())
            .await,
        Ok(42)
    );
    assert_eq!(card.0, 42);
    assert_eq!(snap.actions().next().unwrap().title, "Pick card");
    assert_eq!(snap.resources().next().unwrap().id, "card");
    registry.register("cards", None, |r| r.event_type::<u8>("picked", 1))?;
    let current = registry.snapshot()?;
    assert!(Arc::ptr_eq(&pick, &current.action(&action)?));
    assert!(matches!(
        current.action_help(&action)?.input(&front)?,
        Face::Front
    ));
    assert!(Arc::ptr_eq(&card, &current.resource(&content)?));
    drop(current);
    assert!(registry.remove_action(&action, None).is_err());
    drop(snap);
    assert!(registry.remove_action(&action, None).is_err());
    let weak = Arc::downgrade(&pick);
    drop(pick);
    assert!(registry.remove_action(&action, None).is_err());
    drop(weak);
    assert_eq!(registry.remove_action(&action, Some(3))?, 4);
    assert!(registry.remove_resource(&content, None).is_err());
    drop(card);
    assert_eq!(registry.remove_resource(&content, Some(4))?, 5);
    let (_, replacement) = registry.register("cards", Some(5), author)?;
    let now = registry.snapshot()?;
    assert!(now.resource(&content).is_err());
    assert!(now.action(&action).is_err());
    assert!(now.action_help(&action).is_err());
    let help = now.action_help(&replacement)?;
    let new_front = help.descriptor().completions("Fr").next().unwrap();
    assert_eq!(new_front.label(), front.label());
    assert!(help.input(&front).is_err());
    assert!(matches!(help.input(new_front)?, Face::Front));
    Ok(())
}

#[test]
fn invalid_completion_aborts_the_entire_publication_even_if_caught() -> Result<()> {
    let registry = ExtensionRegistry::new();
    for labels in [
        vec!["Front".into(), "Front".into()],
        vec!["Back\u{202e}".into()],
        vec!["é".repeat(65)],
        (0..33).map(|n| n.to_string()).collect(),
    ] {
        assert!(registry
            .register("cards", Some(0), |r| {
                r.event_type::<u8>("picked", 1)?;
                let _ = r.action_with_completions(
                    "pick",
                    ComponentVersion::new("v1", 1)?,
                    "Pick",
                    "",
                    Arc::new(Pick),
                    labels.iter().map(|label| (label.as_str(), Face::Front)),
                );
                Ok(())
            })
            .is_err());
        assert_eq!(registry.revision()?, 0);
    }
    Ok(())
}

#[tokio::test]
async fn scoped_update_rolls_back_late_failure_and_never_reuses_a_tentative_handle() -> Result<()> {
    let mut registry = ExtensionRegistry::new();
    let ((content, action), view) = registry.register("cards", Some(0), |r| {
        Ok((author(r)?, r.view("preview", 1, Preview)?))
    })?;
    let neighbor = registry.register("cards.extra", Some(1), |r| r.view("preview", 1, Preview))?;
    let mut tentative = None;
    assert!(registry
        .update("cards", 1, |_| -> Result<()> {
            panic!("stale update entered")
        })
        .is_err());
    assert!(registry
        .update("cards", 2, |edit| {
            edit.remove_action(&action)?;
            edit.remove_resource(&content)?;
            tentative = Some(author(edit.registration())?);
            // A dotted namespace isn't a child grant. Catching the error must
            // still discard both staged replacements.
            let _ = edit.remove_view(&neighbor);
            Ok(())
        })
        .is_err());
    let card = registry.snapshot()?.resource(&content)?;
    assert!(registry
        .update("cards", 2, |edit| {
            edit.remove_action(&action)?;
            edit.remove_resource(&content)
        })
        .is_err());
    assert_eq!(
        registry
            .snapshot()?
            .action(&action)?
            .run(&card, Face::Front)
            .await?,
        42
    );
    drop(card);
    let (revision, (new_card, new_pick)) = registry.update("cards", 2, |edit| {
        edit.remove_action(&action)?;
        edit.remove_resource(&content)?;
        author(edit.registration())
    })?;
    assert_eq!(revision, 3);
    let current = registry.snapshot()?;
    let tentative = tentative.unwrap();
    assert!(current.resource(&tentative.0).is_err());
    assert!(current.action(&tentative.1).is_err());
    assert!(current.resource(&content).is_err());
    assert!(current.action(&action).is_err());
    let card = current.resource(&new_card)?;
    assert_eq!(
        current.action(&new_pick)?.run(&card, Face::Front).await?,
        42
    );
    assert_eq!(current.view(&view)?.read(&card, ()).unwrap(), 42);
    assert_eq!(current.view(&neighbor)?.read(&card, ()).unwrap(), 42);
    Ok(())
}

#[cfg(feature = "native-ui")]
mod surface {
    use super::*;
    use aw_ui_extension::{
        settings::{
            SettingDefinition, SettingError, SettingKey, SettingKind, SettingSource, SettingValue,
        },
        Context, Contribution, Line, Manifest, Slot, Tone, UiExtension, UiKey,
    };

    fn setting(owner: &str, name: &str) -> SettingDefinition {
        SettingDefinition {
            extension: owner.into(),
            name: name.into(),
            kind: SettingKind::Boolean,
            default: Some(SettingValue::Boolean(false)),
            description: "Show card".into(),
        }
    }
    struct CardView;
    impl UiExtension for CardView {
        fn manifest(&self) -> Manifest {
            panic!("registry must not run native methods during publication")
        }
        fn project(&self, slot: Slot, ctx: &Context) -> Vec<Contribution> {
            let row = Contribution {
                extension: "cards".into(),
                slot,
                order: 0,
                lines: vec![Line::plain(ctx.state.as_str(), Tone::Normal)],
            };
            if ctx.state == "too many" {
                vec![row; aw_ui_extension::MAX_LINES_PER_CONTRIBUTION + 1]
            } else {
                vec![row]
            }
        }
    }
    fn surface(r: &mut ExtensionRegistration<'_>) -> Result<(UiKey, SettingKey<bool>)> {
        let key = r.setting::<bool>(
            ComponentVersion::new("settings-1", 1)?,
            setting("cards", "enabled"),
        )?;
        let ui = r.ui(
            Manifest {
                id: "cards".into(),
                protocol_version: 1,
                slots: vec![Slot::AfterTurn],
                settings: vec![setting("cards", "compact")],
            },
            CardView,
        )?;
        Ok((ui, key.key().clone()))
    }

    #[tokio::test]
    async fn settings_ui_and_action_binding_share_one_publication_not_a_grant() -> Result<()> {
        let mut registry = ExtensionRegistry::new();
        let mut abandoned = None;
        assert!(registry
            .register("cards", Some(0), |r| {
                abandoned = Some((surface(r)?, author(r)?));
                let _ = r.setting::<bool>(
                    ComponentVersion::new("settings-1", 1)?,
                    setting("intruder", "enabled"),
                );
                Ok(())
            })
            .is_err());
        assert_eq!(registry.revision()?, 0);
        let ((ui, enabled), (card, pick)) =
            registry.register("cards", Some(0), |r| Ok((surface(r)?, author(r)?)))?;
        let snapshot = registry.snapshot()?;
        let ((bad_ui, bad_setting), (_, bad_action)) = abandoned.unwrap();
        assert!(snapshot
            .project_ui(&bad_ui, Slot::AfterTurn, &Context::default())
            .is_err());
        assert!(snapshot.bind_ui_action(&ui, &bad_action).is_err());
        assert_eq!(
            snapshot
                .settings()
                .resolve_key(&bad_setting, None, None, None),
            Err(SettingError::NotRegistered)
        );
        assert_eq!(
            snapshot
                .settings()
                .resolve_key(&enabled, None, None, None)
                .unwrap(),
            (Some(false), SettingSource::Default)
        );
        assert_eq!(
            snapshot.settings().resolve_key(
                &enabled,
                Some(&SettingValue::Boolean(true)),
                None,
                Some(&SettingValue::Integer(1))
            ),
            Err(SettingError::InvalidValue)
        );
        assert!(snapshot
            .settings()
            .key::<String>("cards", "enabled")
            .is_err());
        let compact = snapshot.settings().key::<bool>("cards", "compact").unwrap();
        let binding = snapshot.bind_ui_action(&ui, &pick)?;
        let help = snapshot.bound_action_help(&binding)?;
        let labels: Vec<_> = help
            .descriptor()
            .completions("")
            .map(|item| item.label())
            .collect();
        assert_eq!(labels, ["Front", "Back"]);
        let back = help.descriptor().completions("B").next().unwrap().clone();
        assert!(matches!(help.input(&back)?, Face::Back));
        let released = Context {
            state: "42".into(),
            ..Default::default()
        };
        assert_eq!(
            snapshot.project_ui(&ui, Slot::AfterTurn, &released)?[0].spans[0].text,
            "42"
        );
        assert!(snapshot
            .project_ui(&ui, Slot::AboveComposer, &released)?
            .is_empty());
        for state in [
            "too many".into(),
            "x".repeat(aw_ui_extension::MAX_TEXT_BYTES + 1),
        ] {
            assert!(snapshot
                .project_ui(
                    &ui,
                    Slot::AfterTurn,
                    &Context {
                        state,
                        ..Default::default()
                    }
                )
                .is_err());
        }
        let card = snapshot.resource(&card)?;
        assert_eq!(
            snapshot
                .bound_action(&binding)?
                .run(&card, Face::Back)
                .await?,
            17
        );
        assert!(registry.remove_ui(&ui, None).is_err());
        drop(snapshot);
        assert!(registry.remove_setting(&compact, Some(1)).is_err()); // manifest-owned
        assert_eq!(registry.remove_ui(&ui, Some(1))?, 2);
        let now = registry.snapshot()?;
        assert!(now.bound_action(&binding).is_err());
        assert!(now.bound_action_help(&binding).is_err());
        assert!(matches!(now.action_help(&pick)?.input(&back)?, Face::Back));
        now.action(&pick)?;
        assert!(now
            .settings()
            .resolve_key(&compact, None, None, None)
            .is_err());
        assert_eq!(
            now.settings()
                .resolve_key(&enabled, None, None, None)
                .unwrap()
                .1,
            SettingSource::Default
        );
        drop(now);
        assert_eq!(registry.remove_setting(&enabled, Some(2))?, 3);
        let mut secret = setting("cards", "api_key");
        secret.kind = SettingKind::Secret { max_bytes: 64 };
        secret.default = None;
        assert!(registry
            .register("cards", Some(3), |r| r.setting::<String>(
                ComponentVersion::new("settings-1", 1)?,
                secret
            ))
            .is_err());
        assert_eq!(registry.revision()?, 3);
        Ok(())
    }
}
