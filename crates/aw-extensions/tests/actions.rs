#![cfg(unix)]
use aw_agent_core::{
    extension_registry::{authoring::Action, ExtensionRegistry},
    CancellationToken, Error,
};
use aw_control::process_extension::{Body, Fault, PublicSetting, Token};
use aw_extensions::{
    install_process_actions, ActionInvocation, Options, ProcessAction, ReleasedSetting,
};
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::time::Instant;

#[path = "actions/registered.rs"]
mod registered;
#[cfg(feature = "store-state")]
#[path = "actions/state.rs"]
mod state;

#[cfg(feature = "native-ui")]
#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn action_interaction_matches_the_host_prompt_and_consumes_one_reply(
) -> aw_agent_core::Result<()> {
    use aw_agent_core::{extension_registry::authoring::ui::Interaction, PrincipalId};
    let actor = PrincipalId::new("alice")?;
    let options = Options {
        abi: Some(3),
        processes: vec![format!("palette={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["palette=demo.1".into()],
        child_args: vec![concat!(
            "palette=",
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/process-extension-ts/palette.mts"
        )
        .into()],
        ..Default::default()
    };
    let registry = ExtensionRegistry::new();
    let handles = install_process_actions(&registry, 0, &options).await?;
    let action = |id| {
        registry
            .snapshot()
            .unwrap()
            .action(handles.iter().find(|key| key.name().id == id).unwrap())
            .unwrap()
    };
    let notice = action("notice");
    let preview = action("preview");
    let layout = action("layout");
    let cancel = CancellationToken::new();
    let call = || ActionInvocation {
        nested_calls: 2,
        ..ctx(&cancel, None)
    };
    let prompt = "Choose a layout";
    let choices = ["compact", "wide"];

    assert_eq!(
        layout.invoke(call(), input(prompt)).await?,
        Err(Fault::PermissionDenied)
    );
    for (label, labels) in [("Other", &choices), (prompt, &["wide", "compact"])] {
        let denied = Interaction::Select {
            prompt: label,
            choices: labels,
            answer: Box::pin(async { panic!("unapproved request must not reach the surface") }),
        };
        assert_eq!(
            layout
                .invoke_with_ui(&actor, call(), input(prompt), denied)
                .await?,
            Err(Fault::PermissionDenied)
        );
    }
    let select = Interaction::Select {
        prompt,
        choices: &choices,
        answer: Box::pin(async { Ok(Some(1)) }),
    };
    assert_eq!(
        layout
            .invoke_with_ui(&actor, call(), input(prompt), select)
            .await?
            .unwrap()
            .get(),
        "wide"
    );
    let confirm = Interaction::Confirm {
        prompt: "Preview?",
        answer: Box::pin(async { Ok(false) }),
    };
    assert_eq!(
        preview
            .invoke_with_ui(&actor, call(), input("Preview?"), confirm)
            .await?
            .unwrap()
            .get(),
        "hide"
    );
    let mut displays = 0;
    let release = Interaction::Notify {
        text: "Ready",
        receipt: Box::pin(async {
            displays += 1;
            Ok("shown:1".into())
        }),
    };
    assert_eq!(
        notice
            .invoke_with_ui(&actor, call(), input("Ready"), release)
            .await?
            .unwrap()
            .get(),
        "shown:1"
    );
    assert_eq!(displays, 1);
    assert_eq!(
        notice.invoke(call(), input("Ready")).await?,
        Err(Fault::PermissionDenied)
    );
    // The TypeScript peer dies while the surface is still parked. Its
    // single release cannot resume, and an unrelated installation stays live.
    let parked = ExtensionRegistry::new();
    let opts = Options {
        abi: Some(3),
        processes: vec![format!("probe={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["probe=v1".into()],
        child_args: vec![
            concat!(
                "probe=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/process-extension-ts/sdk.test.mjs"
            )
            .into(),
            "probe=parked-ui".into(),
        ],
        ..Default::default()
    };
    let request = install_process_actions(&parked, 0, &opts).await?;
    let child = parked.snapshot()?.action(&request[0])?;
    let released = Interaction::Notify {
        text: "Ready",
        receipt: Box::pin(async {
            displays += 1;
            std::future::pending().await
        }),
    };
    assert!(matches!(
        child
            .invoke_with_ui(&actor, call(), input("Ready"), released)
            .await,
        Err(Error::Transport(_))
    ));
    assert_eq!(displays, 2);
    assert!(!child.is_available());
    assert!(notice.is_available());
    assert!(child.invoke(call(), input("Ready")).await.is_err());

    let invalid = Interaction::Select {
        prompt,
        choices: &choices,
        answer: Box::pin(async { Ok(Some(2)) }),
    };
    assert!(matches!(
        layout
            .invoke_with_ui(&actor, call(), input(prompt), invalid)
            .await,
        Err(Error::Transport(_))
    ));
    assert!(
        !notice.is_available(),
        "an uncertain surface outcome retires the connection"
    );
    Ok(())
}

#[cfg(feature = "native-ui")]
#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typed_declarations_and_executable_members_share_one_publication(
) -> aw_agent_core::Result<()> {
    use aw_agent_core::extension_registry::authoring::ui::settings::{
        SettingDefinition, SettingKind,
    };
    use aw_agent_core::extension_registry::authoring::ui::{Context, Slot};
    use aw_control::process_extension::{Declaration, DefinitionRef, Role};
    use aw_extensions::{
        install_process_offer, ProcessInstallation, ProcessStatusRequest, SelectedInertDefinitions,
        SelectedProcessMembers,
    };
    #[derive(Debug, serde::Serialize, serde::Deserialize)]
    struct Greeted {}
    let opts = Options {
        abi: Some(3),
        processes: vec![format!("greeter={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["greeter=demo.2".into()],
        child_args: vec![
            concat!(
                "greeter=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/process-extension-ts/greet.mts"
            )
            .into(),
            "greeter=--definitions".into(),
        ],
        ..Default::default()
    };
    let pin = |role, id| DefinitionRef {
        owner: Token::new("greeter").unwrap(),
        role,
        id: Token::new(id).unwrap(),
        revision: Token::new("r1").unwrap(),
        contract_version: 1.try_into().unwrap(),
    };
    let actions = [pin(Role::Action, "hello")];
    let members = || SelectedProcessMembers {
        actions: &actions,
        ..Default::default()
    };
    let decl = |role, id, schema| Declaration {
        definition: pin(role, id),
        input_schema: input(schema),
        result_schema: input(true),
        requested_ports: Vec::new(),
        state: None,
    };
    let mut defs = [
        decl(Role::Resource, "welcome", json!(true)),
        decl(Role::Event, "greeted", json!({"type":"object"})),
        decl(Role::Setting, "greeting", json!({"type":"string"})),
        decl(Role::State, "count", json!({"type":"integer","minimum":0})),
        decl(Role::Ui, "hello", json!({"type":"object"})),
    ];
    defs[3].state = Some(aw_control::process_extension::StateContract {
        namespace: Token::new("greeter").unwrap(),
        schema_version: 2.try_into().unwrap(),
        semantics: Token::new("total").unwrap(),
    });
    defs[4].result_schema = input(json!({"type":"string"}));
    defs.reverse(); // Member identity, not describe order, selects validators.
    let mut registry = ExtensionRegistry::new();
    let mut changed = defs[1..].to_vec();
    changed[0].state.as_mut().unwrap().schema_version = 3.try_into().unwrap();
    let wrong_inert = SelectedInertDefinitions::new(&changed, |_| {
        panic!("selected contracts must match before staging")
    });
    assert!(matches!(
        ProcessInstallation::install_with_status(
            &registry,
            0,
            &opts,
            SelectedProcessMembers {
                inert: Some(wrong_inert),
                ..members()
            },
            &defs[0],
            Slot::LeftStatus,
        )
        .await,
        Err(Error::Denied(
            "Process declaration differs from host contract"
        ))
    ));
    assert!(
        install_process_offer(&registry, 0, &opts, members(), &defs, |stage| {
            stage.event_type::<Greeted>("greeted")
        })
        .await
        .is_err()
    );
    // A native owner's namespace cannot be silently remapped into Store State.
    assert!(matches!(
        install_process_offer(&registry, 0, &opts, members(), &defs, |stage| {
            stage.durable_state::<u64>("count")
        })
        .await,
        Err(Error::Denied(
            "incompatible durable Agent State declaration"
        ))
    ));
    assert_eq!(registry.revision()?, 0);
    let install = async |registry: &ExtensionRegistry| -> aw_agent_core::Result<_> {
        let owner = Arc::new(std::sync::atomic::AtomicU64::new(7));
        let mut keys = None;
        let inert = SelectedInertDefinitions::new(&defs[1..], |stage| {
            keys = Some((
                stage.resource("welcome", Arc::new("Welcome".to_owned()))?,
                stage.event_type::<Greeted>("greeted")?,
                stage.setting::<String>(SettingDefinition {
                    extension: "greeter".into(),
                    name: "greeting".into(),
                    kind: SettingKind::Text { max_bytes: 32 },
                    default: None,
                    description: "Greeting".into(),
                })?,
                stage.state("count", owner.clone())?,
            ));
            Ok(())
        });
        let original = ProcessInstallation::install_with_status(
            registry,
            0,
            &opts,
            SelectedProcessMembers {
                inert: Some(inert),
                ..members()
            },
            &defs[0],
            Slot::LeftStatus,
        )
        .await?;
        Ok((original, owner, keys.unwrap()))
    };
    let (original, owner, (resource, event, setting, state)) = install(&registry).await?;
    // Identical manifests and generations do not authorize another registry.
    let mut other = ExtensionRegistry::new();
    let (peer, held, (content, schema, ordinary, counter)) = install(&other).await?;
    assert!(original.withdraw(&mut other, 1).is_err());
    // A late State pin must roll back staged UI, Action and inert removals.
    assert!(matches!(
        peer.withdraw(&mut other, 1),
        Err(Error::Conflict(_))
    ));
    let status = peer.status().unwrap().key();
    let before = other.snapshot()?;
    assert_eq!(before.revision(), 1);
    before.require_ui(status)?;
    before.event_type(&schema)?;
    before.action(&peer.members().callbacks.actions[0])?;
    drop(before);
    drop(held);
    assert_eq!(peer.withdraw(&mut other, 1)?, 2);
    let after = other.snapshot()?;
    assert!(after.resource(&content).is_err());
    assert!(after.event_type(&schema).is_err());
    assert!(after.settings().retain_definition(ordinary.key()).is_err());
    assert!(after.state(&counter).is_err());
    assert!(after.require_ui(status).is_err());
    assert!(after.action(&peer.members().callbacks.actions[0]).is_err());
    drop(after);
    let set = original.members();
    let ui = original.status().unwrap();
    let snapshot = registry.snapshot()?;
    assert_eq!(snapshot.revision(), 1);
    assert_eq!(snapshot.event_type(&event)?.event, "#greeter_greeted");
    assert_eq!(snapshot.resource(&resource)?.as_str(), "Welcome");
    assert_eq!(setting.key().definition().name, "greeting");
    assert!(Arc::ptr_eq(&snapshot.state(&state)?, &owner));
    assert_eq!(state.contract().schema_version, 2);
    assert_eq!(state.contract().scope, aw_agent_core::StateScope::Agent);
    let binding = snapshot.bind_ui_action(ui.key(), &set.callbacks.actions[0])?;
    let help = snapshot.bound_action_help(&binding)?;
    assert_eq!(help.descriptor().title, "hello");
    assert!(help.descriptor().completions("").next().is_none());
    assert!(snapshot
        .project_ui(ui.key(), Slot::LeftStatus, &Context::default())
        .is_err());
    drop(snapshot);
    let cancel = CancellationToken::new();
    let status = |value: &str| ProcessStatusRequest {
        status: value.into(),
        deadline: Instant::now() + Duration::from_secs(3),
        cancellation: cancel.clone(),
    };
    assert!(registry
        .project_status(ui, Slot::RightStatus, status("hidden"))
        .await
        .is_err());
    assert!(registry
        .project_status(ui, Slot::LeftStatus, status("bad\u{202e}"))
        .await
        .is_err());
    let line = registry
        .project_status(ui, Slot::LeftStatus, status("ready"))
        .await?;
    assert_eq!(line.spans[0].text, "Hello: ready");
    // Zero credit retires this peer when its Action attempts a settings
    // request. No callback is retried by the restart operation.
    let retire = || ActionInvocation {
        nested_calls: 0,
        ..ctx(&cancel, None)
    };
    let action = registry.snapshot()?.bound_action(&binding)?;
    assert_eq!(
        action.run(retire(), input("Ada")).await?,
        Err(Fault::UnknownOutcome)
    );
    assert!(original.retired()?);
    assert!(matches!(
        original.restart(&mut registry, 1, &opts, None).await,
        Err(Error::Conflict(_))
    ));
    drop(action);
    assert_eq!(registry.revision()?, 1);
    let neighbor = registry.register("neighbor", Some(1), |stage| {
        stage.event_type::<u8>("ping", 1)
    })?;
    let fresh = original.restart(&mut registry, 2, &opts, None).await?;
    let current = registry.snapshot()?;
    assert_eq!(current.revision(), 3);
    current.event_type(&neighbor)?;
    current.event_type(&event)?;
    current.settings().retain_definition(setting.key()).unwrap();
    assert_eq!(current.resource(&resource)?.as_str(), "Welcome");
    assert!(Arc::ptr_eq(&current.state(&state)?, &owner));
    assert!(current.bound_action(&binding).is_err());
    assert!(current.bound_action_help(&binding).is_err());
    assert!(current.action(&set.callbacks.actions[0]).is_err());
    assert!(current.require_ui(ui.key()).is_err());
    let next_ui = fresh.status().unwrap();
    let next = current.bind_ui_action(next_ui.key(), &fresh.members().callbacks.actions[0])?;
    let action = current.bound_action(&next)?;
    drop(current);
    assert_eq!(
        action.run(ctx(&cancel, None), input("Ada")).await?,
        Err(Fault::PermissionDenied)
    );
    assert_eq!(
        action.run(retire(), input("Ada")).await?,
        Err(Fault::UnknownOutcome)
    );
    drop(action);
    // Identical name, version and schema cannot substitute a new host registration.
    let (revision, replacement) = registry.update("greeter", 3, |edit| {
        edit.remove_event_type(&event)?;
        edit.registration()
            .event_type::<Greeted>("greeted", event.component_version().unwrap().clone())
    })?;
    assert_ne!(event, replacement);
    assert!(matches!(
        fresh.withdraw(&mut registry, revision),
        Err(Error::Denied("EventType handle is stale"))
    ));
    // A stale host key must fail before looking at the candidate launcher.
    let unlaunchable = Options {
        processes: vec![concat!("greeter=", env!("CARGO_MANIFEST_DIR")).into()],
        ..opts
    };
    assert!(matches!(
        fresh
            .restart(&mut registry, revision, &unlaunchable, None)
            .await,
        Err(Error::Denied("EventType handle is stale"))
    ));
    assert_eq!(registry.revision()?, revision);
    registry.snapshot()?.event_type(&replacement)?;
    registry.snapshot()?.bound_action(&next)?;
    assert_eq!(
        registry.remove_ui(next_ui.key(), Some(revision))?,
        revision + 1
    );
    assert!(registry
        .project_status(next_ui, Slot::LeftStatus, status("hidden"))
        .await
        .is_err());
    assert!(registry.snapshot()?.bound_action(&next).is_err());
    assert_eq!(owner.load(std::sync::atomic::Ordering::SeqCst), 7);
    Ok(())
}

struct NoInference;
impl aw_agent_core::Provider for NoInference {
    fn invoke<'a>(
        &'a self,
        _: aw_agent_core::ModelCall<'a>,
        _: &'a mut aw_agent_core::ModelOutput<'_>,
    ) -> aw_agent_core::ModelFuture<'a> {
        panic!("metadata disclosure cannot run inference")
    }
}

fn options(other: &str) -> Options {
    fixture_options(
        other,
        &[
            "settings_get",
            "models_select",
            "models_read",
            "tools_inspect",
            "tools_set_visible",
            "ui",
        ],
    )
}

fn fixture_options(other: &str, ports: &[&str]) -> Options {
    let decl = |role, id, ports: &[&str]| json!({"definition":{"owner":"demo","role":role,"id":id,"revision":"r1","contract_version":1},"input_schema":{"type":"string"},"result_schema":{"type":"string"},"requested_ports":ports});
    let manifest = json!({"name":"demo","revision":"v1","definitions":[decl("action", "read", ports), decl(other,"plain",&[])]});
    Options {
        abi: Some(3),
        processes: vec!["demo=/bin/sh".into()],
        pins: vec!["demo=v1".into()],
        child_args: vec![
            concat!("demo=", env!("CARGO_MANIFEST_DIR"), "/tests/action_peer.sh").into(),
            format!("demo={manifest}"),
        ],
        ..Default::default()
    }
}
async fn actions() -> Vec<Arc<ProcessAction>> {
    let registry = ExtensionRegistry::new();
    let handles = install_process_actions(&registry, 0, &options("action"))
        .await
        .unwrap();
    assert_eq!((registry.revision().unwrap(), handles.len()), (1, 2));
    let snap = registry.snapshot().unwrap();
    handles.iter().map(|h| snap.action(h).unwrap()).collect()
}
fn ctx<'a>(
    cancel: &'a CancellationToken,
    setting: Option<&'a ReleasedSetting>,
) -> ActionInvocation<'a> {
    ActionInvocation {
        cancellation: cancel,
        setting,
        nested_calls: 1,
        deadline: Instant::now() + Duration::from_secs(3),
    }
}
fn input(value: impl Into<Value>) -> Body {
    Body::new(value.into()).unwrap()
}
fn tone() -> ReleasedSetting {
    ReleasedSetting {
        key: Token::new("tone").unwrap(),
        value: Some(PublicSetting::Text("brief".into())),
    }
}

#[cfg(feature = "native-ui")]
#[tokio::test]
async fn synchronous_callbacks_share_root_limits_but_not_releases() {
    use aw_agent_core::{
        extension_registry::authoring::ui::{Interaction, SurfaceReply},
        PrincipalId,
    };

    fn next(peers: &[Arc<ProcessAction>], depth: usize) -> SurfaceReply<'_, String> {
        Box::pin(async move {
            let cancel = CancellationToken::new();
            let release = tone();
            let call = || ActionInvocation {
                nested_calls: if depth == 0 { 10 } else { 256 },
                deadline: Instant::now() + Duration::from_secs(if depth == 0 { 5 } else { 60 }),
                ..ctx(&cancel, (depth == 0).then_some(&release))
            };
            if depth == 9 {
                assert!(matches!(
                    peers[depth].invoke(call(), input("nest")).await,
                    Err(Error::Limit("nested callback depth exhausted"))
                ));
            } else {
                let actor = PrincipalId::new("alice").unwrap();
                let release = Interaction::Notify {
                    text: "Ready",
                    receipt: next(peers, depth + 1),
                };
                let result = peers[depth]
                    .invoke_with_ui(&actor, call(), input("nest"), release)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(result.get(), &format!("{}:{}", depth, 10 - depth));
                if depth == 1 {
                    // Nine notices consumed. The last credit buys one read, but
                    // cannot inherit a release or be reused by a sibling.
                    let peer = &peers[9];
                    assert_eq!(
                        peer.invoke(call(), input("read")).await.unwrap(),
                        Err(Fault::PermissionDenied)
                    );
                    assert!(matches!(
                        peer.invoke(call(), input("read")).await,
                        Err(Error::Limit("nested callback calls exhausted"))
                    ));
                    assert!(peer.is_available());
                }
            }
            Ok("displayed".into())
        })
    }

    let mut peers = Vec::new();
    for _ in 0..10 {
        peers.push(actions().await.remove(0));
    }
    next(&peers, 0).await.unwrap();
    let cancel = CancellationToken::new();
    let setting = tone();
    assert_eq!(
        peers[9]
            .invoke(ctx(&cancel, Some(&setting)), input("read"))
            .await
            .unwrap()
            .unwrap()
            .get(),
        "brief"
    );
}

#[cfg(feature = "native-ui")]
#[tokio::test]
async fn expired_callback_cannot_resume_a_parked_host_interaction() {
    use aw_agent_core::{extension_registry::authoring::ui::Interaction, PrincipalId};
    let peers = actions().await;
    let cancel = CancellationToken::new();
    let actor = PrincipalId::new("alice").unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    let call = ActionInvocation {
        deadline,
        ..ctx(&cancel, None)
    };
    let mut entered = false;
    let mut displayed = false;
    let release = Interaction::Notify {
        text: "Ready",
        receipt: Box::pin(async {
            entered = true;
            // The surface and the callback timer become ready together.
            tokio::time::sleep_until(deadline).await;
            displayed = true;
            Ok("displayed".into())
        }),
    };
    let result = peers[0]
        .invoke_with_ui(&actor, call, input("nest"), release)
        .await;
    assert!(matches!(result, Err(Error::Timeout)));
    assert!(entered, "the peer requested the authorized interaction");
    assert!(!displayed, "expired callback resumed the host effect");
    assert!(!peers[1].is_available());
}

#[cfg(feature = "native-ui")]
#[tokio::test]
async fn extra_credit_does_not_authorize_another_notice() {
    use aw_agent_core::{extension_registry::authoring::ui::Interaction, PrincipalId};
    let actions = actions().await;
    let cancel = CancellationToken::new();
    let call = ActionInvocation {
        nested_calls: 2,
        ..ctx(&cancel, None)
    };
    let release = Interaction::Notify {
        text: "Ready",
        receipt: Box::pin(async { Ok("displayed".into()) }),
    };
    let actor = PrincipalId::new("alice").unwrap();
    let never = || Interaction::Notify {
        text: "Ready",
        receipt: Box::pin(async { panic!("not selected for display") }),
    };
    let expired = ActionInvocation {
        deadline: Instant::now(),
        ..ctx(&cancel, None)
    };
    assert!(matches!(
        actions[0]
            .invoke_with_ui(&actor, expired, input("notify-twice"), never())
            .await,
        Err(Error::Timeout)
    ));
    assert!(matches!(
        actions[1]
            .invoke_with_ui(&actor, ctx(&cancel, None), input("notify-twice"), never())
            .await,
        Err(Error::Denied(_))
    ));
    let result = actions[0]
        .invoke_with_ui(&actor, call, input("notify-twice"), release)
        .await;
    assert_eq!(result.unwrap().unwrap().get(), "once");
}

#[tokio::test]
async fn installation_is_atomic_and_settings_are_released_for_one_selected_action_call() {
    let registry = ExtensionRegistry::new();
    let mut mixed = options("view");
    assert!(install_process_actions(&registry, 0, &mixed).await.is_err());
    mixed.pins.clear();
    assert!(install_process_actions(&registry, 0, &mixed).await.is_err());
    assert_eq!(registry.revision().unwrap(), 0);
    let actions = actions().await;
    let cancel = CancellationToken::new();
    let tone = tone();
    assert!(matches!(
        actions[0].run(ctx(&cancel, None), input(2)).await,
        Err(Error::Denied("callback input fails selected schema"))
    ));
    assert_eq!(
        actions[0]
            .run(ctx(&cancel, Some(&tone)), input("read"))
            .await
            .unwrap()
            .unwrap()
            .get(),
        "brief"
    );
    for (action, release, key) in [
        (0, None, "read"),
        (0, Some(&tone), "other"),
        (1, Some(&tone), "read"),
    ] {
        assert!(matches!(
            actions[action].run(ctx(&cancel, release), input(key)).await,
            Ok(Err(Fault::PermissionDenied))
        ));
    }
    assert!(actions[0].is_available());
    assert!(matches!(
        actions[0]
            .run(ctx(&cancel, Some(&tone)), input("stale"))
            .await,
        Err(Error::Protocol(_))
    ));
    assert!(!actions[1].is_available());
}

#[cfg(all(target_os = "linux", feature = "linux-sandbox"))]
#[tokio::test]
#[ignore = "requires AW_TEST_BWRAP, AW_TEST_BASH, AW_TEST_RUNTIME_DIRS and Linux namespaces"]
async fn sandboxed_offer_keeps_the_package_and_ports_separate_across_restart(
) -> aw_agent_core::Result<()> {
    use aw_extensions::{
        inspect_definitions, ProcessInstallation, SandboxedExtension, SelectedProcessMembers,
    };
    use aw_tools::{sandbox::SandboxPolicy, sandbox_linux::RuntimeDirectory};
    use std::{env, fs, net::TcpListener, path::Path};

    let launcher = fs::canonicalize(env::var_os("AW_TEST_BWRAP").unwrap()).unwrap();
    let bash = fs::canonicalize(env::var_os("AW_TEST_BASH").unwrap()).unwrap();
    let dirs = env::split_paths(&env::var_os("AW_TEST_RUNTIME_DIRS").unwrap()).collect::<Vec<_>>();
    let runtime = dirs
        .iter()
        .map(|dir| RuntimeDirectory {
            source: dir,
            destination: dir,
        })
        .collect::<Vec<_>>();
    let package = SandboxPolicy {
        root: Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests")),
        network: false,
        writable_roots: &[],
        allow_root_write: false,
    };
    let networked = SandboxPolicy {
        network: true,
        ..package
    }
    .validate()
    .unwrap();
    assert!(
        SandboxedExtension::prepare("demo", "v1", &launcher, &networked, &runtime, &bash, &[])
            .is_err()
    );
    let trusted = options("action");
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let probe = r#"set -eu
        [[ $PWD == /workspace && ! -v AW_TEST_BWRAP && ! -e $2 && ! -w action_peer.sh ]]
        if (: >"/dev/tcp/127.0.0.1/$3") 2>/dev/null; then exit 1; fi
        set -C; : > /tmp/first-launch
        source ./action_peer.sh "$1"
    "#;
    let peer = SandboxedExtension::prepare(
        "demo",
        "v1",
        &launcher,
        &package.validate().unwrap(),
        &runtime,
        &bash,
        &[
            "--noprofile".into(),
            "--norc".into(),
            "-c".into(),
            probe.into(),
            "probe".into(),
            trusted.child_args[1].strip_prefix("demo=").unwrap().into(),
            concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml").into(),
            listener.local_addr().unwrap().port().to_string().into(),
        ],
    )?;
    let mut registry = ExtensionRegistry::new();
    let offer = inspect_definitions(&peer).await?.pop().unwrap();
    let pins = action_pins();
    assert_eq!(offer.definitions.len(), pins.len());
    let original = ProcessInstallation::install(
        &registry,
        0,
        &peer,
        SelectedProcessMembers {
            actions: &pins,
            ..Default::default()
        },
    )
    .await?;
    let cancel = CancellationToken::new();
    let read = registry
        .snapshot()?
        .action(&original.members().callbacks.actions[0])?;
    assert!(matches!(
        read.run(ctx(&cancel, None), input("read")).await?,
        Err(Fault::PermissionDenied)
    ));
    assert!(read
        .run(ctx(&cancel, None), input("exit-without-reply"))
        .await
        .is_err());
    drop(read);
    assert!(original.retired()?);
    assert!(matches!(
        original.restart(&mut registry, 1, &trusted, None).await,
        Err(Error::Denied(_))
    ));
    let fresh = original.restart(&mut registry, 1, &peer, None).await?;
    let read = registry
        .snapshot()?
        .action(&fresh.members().callbacks.actions[0])?;
    assert_eq!(
        read.run(ctx(&cancel, Some(&tone())), input("read"))
            .await?
            .unwrap()
            .get(),
        "brief"
    );
    Ok(())
}

fn action_pins() -> [aw_control::process_extension::DefinitionRef; 2] {
    use aw_control::process_extension::{DefinitionRef, Role};
    let pin = |id| DefinitionRef {
        owner: Token::new("demo").unwrap(),
        role: Role::Action,
        id: Token::new(id).unwrap(),
        revision: Token::new("r1").unwrap(),
        contract_version: 1.try_into().unwrap(),
    };
    [pin("plain"), pin("read")] // reverse of the peer's offer
}

#[tokio::test]
async fn exact_action_only_selection_compares_every_member_before_publication() {
    use aw_control::process_extension::DefinitionRef;
    use aw_extensions::install_process_callback_set;
    let registry = ExtensionRegistry::new();
    let opts = options("action");
    let pins = action_pins();
    let install = |pins| install_process_callback_set(&registry, 0, &opts, pins, &[]);
    assert!(matches!(install(&[]).await, Err(Error::Denied(_))));
    let mut invalid = opts.clone();
    let mut manifest: Value =
        serde_json::from_str(invalid.child_args[1].strip_prefix("demo=").unwrap()).unwrap();
    // The peer's unselected Action has a wire-valid but uncompilable schema.
    manifest["definitions"][0]["input_schema"] = json!({"properties":[]});
    invalid.child_args[1] = format!("demo={manifest}");
    assert!(matches!(
        install_process_callback_set(&registry, 0, &invalid, &pins[..1], &[]).await,
        Err(Error::Denied("offer differs from selected callbacks"))
    ));
    assert!(matches!(
        install_process_callback_set(&registry, 0, &invalid, &pins, &[]).await,
        Err(Error::Denied("extension JSON Schema invalid/unresolvable"))
    ));
    // Same package revision and member names, different member contract.
    let changed = [
        DefinitionRef {
            contract_version: 2.try_into().unwrap(),
            ..pins[0].clone()
        },
        pins[1].clone(),
    ];
    assert!(matches!(
        install(&changed).await,
        Err(Error::Denied("offer differs from selected callbacks"))
    ));
    assert_eq!(registry.revision().unwrap(), 0);
    assert_eq!(registry.snapshot().unwrap().actions().count(), 0);

    let installed = install(&pins).await.unwrap();
    assert!(installed.handlers.is_empty());
    assert_eq!(registry.revision().unwrap(), 1);
    let names: Vec<_> = installed
        .actions
        .iter()
        .map(|a| a.name().id.as_str())
        .collect();
    assert_eq!(names, ["read", "plain"]);
    let action = registry
        .snapshot()
        .unwrap()
        .action(&installed.actions[0])
        .unwrap();
    let cancel = CancellationToken::new();
    assert!(matches!(
        action.run(ctx(&cancel, None), input("read")).await,
        Ok(Err(Fault::PermissionDenied))
    ));
    assert_eq!(
        action
            .run(ctx(&cancel, Some(&tone())), input("read"))
            .await
            .unwrap()
            .unwrap()
            .get(),
        "brief"
    );
}

#[tokio::test]
async fn live_reload_changes_only_approved_pins_and_keeps_recovery_separate(
) -> aw_agent_core::Result<()> {
    use aw_control::{event_subject::EventPattern, process_extension::Role};
    use aw_extensions::{ProcessInstallation, SelectedProcessHandler, SelectedProcessMembers};

    let mut registry = ExtensionRegistry::new();
    let opts = options("event_handler");
    let [mut handler, mut read] = action_pins();
    handler.role = Role::EventHandler;
    let selector = EventPattern::parse_absolute("d:acme.i:alice.p:core.a:*.e:*").unwrap();
    let original = ProcessInstallation::install(
        &registry,
        0,
        &opts,
        SelectedProcessMembers {
            actions: std::slice::from_ref(&read),
            handlers: &[SelectedProcessHandler {
                definition: &handler,
                selector: &selector,
                delivery_schema: 1.try_into().unwrap(),
            }],
            ..Default::default()
        },
    )
    .await?;
    let old = &original.members().callbacks;
    let mut next = opts.clone();
    let mut manifest: Value =
        serde_json::from_str(opts.child_args[1].strip_prefix("demo=").unwrap()).unwrap();
    manifest["revision"] = json!("v2");
    manifest["definitions"][0]["definition"]["revision"] = json!("r2");
    next.pins[0] = "demo=v2".into();
    next.child_args[1] = format!("demo={manifest}");
    read.revision = Token::new("r2").unwrap();
    let changes = std::slice::from_ref(&read);
    assert!(matches!(
        original
            .reload(&mut registry, 1, &opts, None, changes)
            .await,
        Err(Error::Denied(
            "reload requires a different package revision"
        ))
    ));
    assert!(matches!(
        original.reload(&mut registry, 1, &next, None, &[]).await,
        Err(Error::Denied(_))
    ));
    let mut widened = next.clone();
    manifest["definitions"][0]["requested_ports"] = json!(["state_append"]);
    widened.child_args[1] = format!("demo={manifest}");
    assert!(matches!(
        original
            .reload(&mut registry, 1, &widened, None, changes)
            .await,
        Err(Error::Denied(
            "Process declaration differs from host contract"
        ))
    ));

    // Resolve through a leaf reader, then retain only a weak executor pin.
    let reader = registry.event_handlers().reader()?;
    assert!(matches!(
        original
            .reload(&mut registry, 1, &next, None, changes)
            .await,
        Err(Error::Conflict(_))
    ));
    let weak = Arc::downgrade(&reader.get(&old.handlers[0])?);
    drop(reader);
    // A known executor pin must win before even inspecting the launcher.
    let mut unlaunchable = next.clone();
    unlaunchable.processes[0] = "demo=/dev/null/aw-fixture".into();
    assert!(matches!(
        original
            .reload(&mut registry, 1, &unlaunchable, None, changes)
            .await,
        Err(Error::Conflict("native definition still has live users"))
    ));
    assert!(weak.upgrade().is_some());
    drop(weak);
    assert_eq!(registry.revision()?, 1);
    assert!(registry.snapshot()?.action(&old.actions[0])?.is_available());

    let fresh = original
        .reload(&mut registry, 1, &next, None, changes)
        .await?;
    assert_eq!(fresh.package_revision(), "v2");
    assert_eq!(registry.revision()?, 2);
    assert!(registry.snapshot()?.action(&old.actions[0]).is_err());
    let current = &fresh.members().callbacks.actions[0];
    let cancel = CancellationToken::new();
    let action = registry.snapshot()?.action(current)?;
    assert!(action
        .run(ctx(&cancel, None), input("exit-without-reply"))
        .await
        .is_err());
    drop(action);
    assert!(fresh.retired()?);
    assert!(matches!(
        fresh
            .reload(&mut registry, 2, &opts, None, &action_pins()[1..])
            .await,
        Err(Error::Unavailable(_))
    ));
    assert!(matches!(
        fresh.restart(&mut registry, 2, &opts, None).await,
        Err(Error::Denied(
            "restart requires the original package revision"
        ))
    ));
    let recovered = fresh.restart(&mut registry, 2, &next, None).await?;
    assert_eq!(recovered.package_revision(), "v2");
    assert_eq!(registry.revision()?, 3);
    Ok(())
}

#[tokio::test]
async fn unsolicited_output_cannot_answer_the_next_member_or_erase_the_original_reply() {
    for mode in ["trailing-output", "late-output"] {
        let peers = actions().await;
        let cancel = CancellationToken::new();
        let first = peers[0]
            .run(ctx(&cancel, None), input(mode))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.get(), "original");
        let next = peers[1].run(ctx(&cancel, None), input("read")).await;
        assert!(
            matches!(next, Err(Error::Denied(_) | Error::Protocol(_))),
            "{mode}: {next:?}"
        );
        assert!(peers.iter().all(|peer| !peer.is_available()));
    }
}

#[tokio::test]
async fn duplicate_nested_calls_excess_credit_and_invalid_result_retire_only_the_original_process()
{
    let uncertain = actions().await;
    assert!(matches!(
        uncertain[0]
            .run(ctx(&CancellationToken::new(), None), input("unknown"))
            .await,
        Ok(Err(Fault::UnknownOutcome))
    ));
    assert!(!uncertain[1].is_available());
    // Schema-valid text, incompatible with the host's selected Rust type.
    // Fail while the original dispatch still fences the sibling.
    let mismatch = actions().await;
    let cancel = CancellationToken::new();
    let released = tone();
    assert!(matches!(
        mismatch[0]
            .invoke_typed::<u64>(
                ctx(&cancel, Some(&released)),
                input("read"),
                &input(json!({"type":"string"}))
            )
            .await,
        Err(Error::Protocol("callback result fails host decoding"))
    ));
    assert!(!mismatch[1].is_available());

    struct CancelAndRefuse;
    thread_local! {
        static DECODER_CANCEL: std::cell::Cell<Option<CancellationToken>> =
            const { std::cell::Cell::new(None) };
    }
    impl<'de> serde::Deserialize<'de> for CancelAndRefuse {
        fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
            let _: String = serde::Deserialize::deserialize(de)?;
            DECODER_CANCEL.take().unwrap().cancel();
            Err(serde::de::Error::custom("fixture decoder refusal"))
        }
    }
    let cancelled = actions().await;
    let cancel = CancellationToken::new();
    DECODER_CANCEL.set(Some(cancel.clone()));
    assert!(matches!(
        cancelled[0]
            .invoke_typed::<CancelAndRefuse>(
                ctx(&cancel, Some(&released)),
                input("read"),
                &input(json!({"type":"string"})),
            )
            .await,
        Err(Error::Cancelled)
    ));
    assert!(cancel.is_cancelled());
    assert!(!cancelled[1].is_available());

    for mode in ["duplicate", "over-budget", "bad-result"] {
        let actions = actions().await;
        let cancel = CancellationToken::new();
        let tone = tone();
        // An undeclared port still consumes the one nested request credit.
        let action = &actions[usize::from(mode == "over-budget")];
        let outcome = action.run(ctx(&cancel, Some(&tone)), input(mode)).await;
        assert!(match mode {
            "duplicate" => matches!(
                outcome,
                Err(Error::Protocol(
                    "stale callback scope or duplicate nested request"
                ))
            ),
            "over-budget" => matches!(outcome, Err(Error::Limit(_))),
            _ => matches!(
                outcome,
                Err(Error::Protocol("callback result fails selected schema"))
            ),
        });
        assert!(!actions[1].is_available());
    }
}

#[tokio::test]
async fn reload_describes_again_and_never_revives_or_replays_the_lost_action() {
    use std::{fs, os::unix::fs::OpenOptionsExt};
    let trace = std::env::temp_dir().join(format!(
        "aw-action-reload-{:016x}",
        getrandom::u64().unwrap()
    ));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&trace)
        .unwrap();
    let counts = || fs::read_to_string(&trace).unwrap();
    let mut opts = options("action");
    opts.child_args.push(format!("demo={}", trace.display()));
    let mut registry = ExtensionRegistry::new();
    // Valid wire labels need not be representable as native registry names.
    let mut uppercase = opts.clone();
    for arg in uppercase
        .processes
        .iter_mut()
        .chain(&mut uppercase.child_args)
        .chain(&mut uppercase.pins)
    {
        arg.replace_range(.."demo".len(), "Demo");
    }
    assert!(matches!(
        install_process_actions(&registry, 0, &uppercase).await,
        Err(Error::Config(_))
    ));
    let mut pin: aw_control::process_extension::DefinitionRef = serde_json::from_value(json!({
        "owner":"demo", "role":"action", "id":"local.part", "revision":"r1", "contract_version":1
    }))
    .unwrap();
    assert!(matches!(
        aw_extensions::install_process_callback_set(
            &registry,
            0,
            &opts,
            std::slice::from_ref(&pin),
            &[]
        )
        .await,
        Err(Error::Config(_))
    ));
    pin.role = aw_control::process_extension::Role::EventHandler;
    let selector =
        aw_control::event_subject::EventPattern::parse_absolute("d:acme.i:alice.p:core.a:*.e:*")
            .unwrap();
    assert!(matches!(
        aw_extensions::install_process_handler(
            &registry,
            0,
            &opts,
            &pin,
            &selector,
            1.try_into().unwrap()
        )
        .await,
        Err(Error::Config(_))
    ));
    use aw_control::process_extension::{Declaration, Port, Role};
    pin.role = Role::Resource;
    pin.id = Token::new("help").unwrap();
    for (input_schema, requested_ports, expected) in [
        (
            input(true),
            vec![Port::SettingsGet],
            "invalid selected Process declaration",
        ),
        (
            input(json!({"properties":[]})),
            vec![],
            "extension JSON Schema invalid/unresolvable",
        ),
    ] {
        let definition = Declaration {
            definition: pin.clone(),
            input_schema,
            result_schema: input(true),
            requested_ports,
            state: None,
        };
        let installed = aw_extensions::install_process_offer(
            &registry,
            0,
            &opts,
            Default::default(),
            &[definition],
            |_| -> aw_agent_core::Result<()> { panic!("invalid contract reached registration") },
        )
        .await;
        assert!(matches!(installed, Err(Error::Denied(message)) if message == expected));
    }
    assert_eq!(
        counts(),
        "",
        "impossible namespace, member or definition must not start the peer"
    );
    assert_eq!(registry.revision().unwrap(), 0);
    let old = install_process_actions(&registry, 0, &opts).await.unwrap();
    let running = registry.snapshot().unwrap().action(&old[0]).unwrap();
    let cancel = CancellationToken::new();
    assert!(matches!(
        running
            .run(ctx(&cancel, None), input("exit-without-reply"))
            .await,
        Err(Error::Transport(_))
    ));
    assert!(!running.is_available());
    assert!(!registry
        .snapshot()
        .unwrap()
        .action(&old[1])
        .unwrap()
        .is_available());
    assert!(matches!(
        running.run(ctx(&cancel, None), input("read")).await,
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        registry.remove_action(&old[0], Some(1)),
        Err(Error::Conflict("native definition still has live users"))
    ));
    assert_eq!(counts(), "SDI");
    drop(running);
    assert_eq!(registry.remove_action(&old[0], Some(1)).unwrap(), 2);
    assert!(matches!(
        install_process_actions(&registry, 1, &opts).await,
        Err(Error::Conflict(_))
    ));
    assert_eq!(counts(), "SDI", "stale selection must not start a process");
    // A conflict staging the *second* Action must not leak the first.
    assert!(matches!(
        install_process_actions(&registry, 2, &opts).await,
        Err(Error::Conflict("native revision already registered"))
    ));
    assert_eq!(registry.revision().unwrap(), 2);
    assert_eq!(registry.snapshot().unwrap().actions().count(), 1);
    assert_eq!(registry.remove_action(&old[1], Some(2)).unwrap(), 3);
    opts.pins[0] = "demo=v2".into();
    assert!(matches!(
        install_process_actions(&registry, 3, &opts).await,
        Err(Error::Denied(
            "extension manifest does not match selected ID/revision"
        ))
    ));
    assert_eq!(registry.revision().unwrap(), 3);
    assert_eq!(registry.snapshot().unwrap().actions().count(), 0);
    opts.pins[0] = "demo=v1".into();
    let fresh = install_process_actions(&registry, 3, &opts).await.unwrap();
    assert_eq!((registry.revision().unwrap(), fresh.len()), (4, 2));
    let snapshot = registry.snapshot().unwrap();
    for handle in &old {
        assert!(matches!(
            snapshot.action(handle),
            Err(Error::Unavailable(_))
        ));
    }
    let current = snapshot.action(&fresh[0]).unwrap();
    assert_eq!(
        counts(),
        "SDISDSDSD",
        "every candidate described; none replayed the unacknowledged invocation"
    );
    assert!(matches!(
        current.run(ctx(&cancel, None), input("read")).await,
        Ok(Err(Fault::PermissionDenied))
    ));
    assert_eq!(
        current
            .run(ctx(&cancel, Some(&tone())), input("read"))
            .await
            .unwrap()
            .unwrap()
            .get(),
        "brief"
    );
    assert_eq!(counts(), "SDISDSDSDII");
    fs::remove_file(trace).unwrap();
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typescript_action_uses_only_the_setting_released_by_the_native_host() {
    let registry = ExtensionRegistry::new();
    let opts = Options {
        abi: Some(3),
        processes: vec![format!("greeter={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["greeter=demo.1".into()],
        child_args: vec![concat!(
            "greeter=",
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/process-extension-ts/greet.mts"
        )
        .into()],
        ..Default::default()
    };
    let handles = install_process_actions(&registry, 0, &opts).await.unwrap();
    let action = registry.snapshot().unwrap().action(&handles[0]).unwrap();
    let cancel = CancellationToken::new();
    assert!(matches!(
        action.run(ctx(&cancel, None), input("Ada")).await,
        Ok(Err(Fault::PermissionDenied))
    ));
    let setting = ReleasedSetting {
        key: Token::new("greeting").unwrap(),
        value: Some(PublicSetting::Text("Welcome".into())),
    };
    assert_eq!(
        action
            .run(ctx(&cancel, Some(&setting)), input("Ada"))
            .await
            .unwrap()
            .unwrap()
            .get(),
        "Welcome, Ada!"
    );
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn models_read_releases_only_named_choices_under_the_original_live_grant() {
    use aw_agent_core::{AccountDescriptor, PrincipalId, ProviderAccounts};
    let alice = PrincipalId::new("alice").unwrap();
    let descriptor = AccountDescriptor::personal(
        "private-account",
        alice.clone(),
        "private-site",
        ["work", "review", "hidden"].map(String::from),
    );
    let accounts = ProviderAccounts::new("private-site").unwrap();
    accounts
        .register(descriptor.clone(), Arc::new(NoInference))
        .unwrap();
    let current = accounts.select(&alice, "private-account", "work").unwrap();
    let review = accounts
        .select(&alice, "private-account", "review")
        .unwrap();
    let cancel = CancellationToken::new();
    let call = || ctx(&cancel, None);
    let release = || {
        call()
            .with_models(&alice, &current, std::slice::from_ref(&review))
            .unwrap()
    };
    assert!(matches!(
        call().with_models(&PrincipalId::new("bob").unwrap(), &current, &[]),
        Err(Error::Denied(_))
    ));
    let peer = ProviderAccounts::new("private-site").unwrap();
    peer.register(descriptor.clone(), Arc::new(NoInference))
        .unwrap();
    let foreign = peer.select(&alice, "private-account", "review").unwrap();
    assert!(matches!(
        call().with_models(&alice, &current, std::slice::from_ref(&foreign)),
        Err(Error::Denied(_))
    ));
    assert!(matches!(
        call().with_models(&alice, &current, std::slice::from_ref(&current)),
        Err(Error::Denied(_))
    ));
    // The shell peer asks even without a declaration, and can also request a
    // declared write port. A model read release authorizes neither.
    let peers = actions().await;
    for (i, op) in [(1, "models-read"), (0, "models-select")] {
        assert_eq!(
            peers[i].invoke(release(), input(op)).await.unwrap(),
            Err(Fault::PermissionDenied)
        );
    }
    let registry = ExtensionRegistry::new();
    let opts = Options {
        abi: Some(3),
        processes: vec![format!("choices={}", std::env::var("AW_NODE").unwrap())],
        pins: vec!["choices=demo.1".into()],
        child_args: vec![concat!(
            "choices=",
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/process-extension-ts/model-choices.mts"
        )
        .into()],
        ..Default::default()
    };
    let handles = install_process_actions(&registry, 0, &opts).await.unwrap();
    let list = registry.snapshot().unwrap().action(&handles[0]).unwrap();
    assert_eq!(
        list.run(call(), input("")).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    let output = list.invoke(release(), input("")).await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(output.get().as_str().unwrap()).unwrap(),
        json!({"models":["work","review"],"selected":"work"})
    );
    let mut opts = opts;
    opts.pins[0] = "choices=demo.2".into();
    opts.child_args.push("choices=--select".into());
    let root = ExtensionRegistry::new();
    let keys = install_process_actions(&root, 0, &opts).await.unwrap();
    let choose = root.snapshot().unwrap().action(&keys[0]).unwrap();
    let mut run = current.clone();
    assert_eq!(
        choose.invoke(release(), input("review")).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    let bob = PrincipalId::new("bob").unwrap();
    for (actor, target) in [(&bob, &review), (&alice, &foreign)] {
        assert!(matches!(
            choose
                .invoke_with_model_selection(actor, call(), &mut run, target)
                .await,
            Err(Error::Denied(_))
        ));
    }
    // Even an allowed third model is not the chosen target. The peer
    // then retries the right name and lies about success in its result.
    let two = ActionInvocation {
        nested_calls: 2,
        ..call()
    };
    let claimed = peers[0]
        .invoke_with_model_selection(&alice, two, &mut run, &review)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claimed.get(), "review");
    assert!(run.same_selection(&current));
    let result = choose
        .invoke_with_model_selection(&alice, call(), &mut run, &review)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.get(), "review");
    assert!(run.same_selection(&review));
    assert_eq!(current.identity().model, "work");
    // The child exits after the nested commit, before the root reply.
    assert!(matches!(
        peers[0]
            .invoke_with_model_selection(&alice, call(), &mut run, &current)
            .await,
        Err(Error::Transport(_))
    ));
    assert!(run.same_selection(&current));
    assert!(!peers[0].is_available());

    let stale = release();
    accounts.revoke("private-account").unwrap();
    accounts
        .register(descriptor, Arc::new(NoInference))
        .unwrap();
    assert_eq!(
        list.invoke(stale, input("")).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    assert!(list.is_available());
    let fresh = accounts
        .select(&alice, "private-account", "review")
        .unwrap();
    for target in [&review, &fresh] {
        assert!(matches!(
            choose
                .invoke_with_model_selection(&alice, call(), &mut run, target)
                .await,
            Err(Error::Denied(_))
        ));
        assert!(run.same_selection(&current));
    }
    let output = list
        .invoke(call().with_models(&alice, &fresh, &[]).unwrap(), input(""))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(output.get().as_str().unwrap()).unwrap(),
        json!({"models":["review"],"selected":"review"})
    );
}

#[tokio::test]
async fn busy_process_refuses_reentry_and_inflight_cancellation_retires_all_its_actions() {
    let actions = actions().await;
    let cancel = CancellationToken::new();
    let before = CancellationToken::new();
    before.cancel();
    assert!(matches!(
        actions[0].run(ctx(&before, None), input("wait")).await,
        Err(Error::Cancelled)
    ));
    let mut expired = ctx(&cancel, None);
    expired.deadline = Instant::now();
    assert!(matches!(
        actions[0].run(expired, input("wait")).await,
        Err(Error::Timeout)
    ));
    assert!(actions[1].is_available());
    let running = actions[0].run(ctx(&cancel, None), input("wait"));
    tokio::pin!(running);
    tokio::select! { biased; _ = &mut running => panic!("peer should withhold the reply"), () = std::future::ready(()) => () }
    assert!(actions[1].is_available(), "a busy peer is not retired");
    assert!(matches!(
        actions[1].run(ctx(&cancel, None), input("read")).await,
        Err(Error::Conflict("callback process is busy"))
    ));
    cancel.cancel();
    assert!(matches!(running.await, Err(Error::Cancelled)));
    assert!(!actions[1].is_available());
}
