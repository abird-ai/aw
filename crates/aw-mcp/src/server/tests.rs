use super::*;
use serde_json::json;

#[test]
fn export_profiles_preserve_authoring_and_keep_inspection_read_only() {
    assert_eq!(ExportProfile::default(), ExportProfile::Work);
    for profile in [
        ExportProfile::Work,
        ExportProfile::Harness,
        ExportProfile::Inspect,
        ExportProfile::Tasks,
    ] {
        assert!(!profile.exports(Method::Alarm));
        assert!(!profile.exports(Method::FsWatch));
    }
    for profile in [
        ExportProfile::Work,
        ExportProfile::Harness,
        ExportProfile::Inspect,
    ] {
        assert!(profile.exports(Method::JobsList));
        assert!(profile.exports(Method::JobsRead));
    }
    for profile in [
        ExportProfile::Work,
        ExportProfile::Harness,
        ExportProfile::Authoring,
    ] {
        assert!(profile.exports(Method::JobsAck));
    }
    assert!(!ExportProfile::Inspect.exports(Method::JobsAck));
    assert!(!ExportProfile::Tasks.exports(Method::JobsAck));
    assert!(!ExportProfile::Tasks.exports(Method::JobsList));
    assert!(ExportProfile::Work.exports(Method::JobsSend));
    assert!(ExportProfile::Harness.exports(Method::JobsSend));
    assert!(!ExportProfile::Inspect.exports(Method::JobsSend));
    assert!(!ExportProfile::Tasks.exports(Method::JobsSend));
    assert!(!ExportProfile::Tasks.exports(Method::JobsRead));
    assert!(ExportProfile::Work.exports(Method::JobsGet));
    assert!(!ExportProfile::Work.exports(Method::HarnessesPrepare));
    assert!(!ExportProfile::Work.exports(Method::AgentsAccessSet));
    assert!(ExportProfile::Harness.exports(Method::HarnessesPrepare));
    assert!(ExportProfile::Harness.exports(Method::JobsGet));
    assert!(!ExportProfile::Harness.exports(Method::AgentsAccessSet));
    for method in Method::ALL {
        assert!(ExportProfile::Authoring.exports(method), "{method}");
        if ExportProfile::Inspect.exports(method) {
            assert!(!method.is_mutating(), "inspection must not export {method}");
        }
    }
}

#[test]
fn attached_harness_inventory_limits_explicit_scope_to_the_bound_origin() {
    let origin = aw_control::AgentRef::new("/d:d/i:i/p:p/a:reviewer").unwrap();
    let other = aw_control::AgentRef::new("/d:d/i:i/p:p/a:worker").unwrap();
    let validator = |scope| {
        let tool = tool_definition(
            Method::HarnessesList,
            &Capabilities::baseline(),
            FiniteExports::default(),
            AttachedExports {
                harness_list_scope: scope,
                ..Default::default()
            },
        )
        .unwrap();
        crate::offered(&tool, "aw").unwrap().2
    };
    let bound = validator(Some(&origin));
    let standalone = validator(None);
    for args in [
        json!({"limit": 1}),
        json!({"limit": 128, "scope_agent_ref": null}),
        json!({"limit": 1, "scope_agent_ref": origin, "after": "a".repeat(64)}),
    ] {
        assert!(bound.is_valid(&args));
        assert!(standalone.is_valid(&args));
    }
    let foreign = json!({"limit": 1, "scope_agent_ref": other});
    assert!(!bound.is_valid(&foreign));
    assert!(standalone.is_valid(&foreign));
    for args in [
        json!({"limit": 129}),
        json!({"limit": 0}),
        json!({"limit": 1, "after": "bad"}),
    ] {
        assert!(!bound.is_valid(&args));
    }
}

#[test]
fn catalog_arguments_preserve_control_identity_and_explicit_revocation() {
    // Exercise the exported catalog through AW's existing MCP client schema
    // admission, including nested definitions and the protocol's object shape.
    let mut live = Capabilities::baseline();
    live.methods.push(Method::JobsList.as_str().into());
    live.methods.push(Method::JobsAck.as_str().into());
    let catalog = Method::ALL.map(|method| {
        let tool = tool_definition(
            method,
            &live,
            FiniteExports {
                list: true,
                cancel: true,
                binary_read: true,
                ..Default::default()
            },
            AttachedExports::default(),
        )
        .unwrap();
        let (_, _, validator) = crate::offered(&tool, "aw").unwrap();
        (method, validator)
    });
    let validator = |method| {
        &catalog
            .iter()
            .find(|(candidate, _)| *candidate == method)
            .unwrap()
            .1
    };
    let decode =
        |method, value: &Value| decode_arguments(method, value.as_object().unwrap().clone());

    assert_eq!(tool_name(Method::JobsRead), "aw_jobs_read");
    let root = "/d:d/i:i/p:p/a:a/t:7/j:build";
    for target in [root.to_owned(), format!("{root}/n:2")] {
        let args = json!({"ref":target,"view":"stderr","offset":"9007199254740993","limit":16384});
        assert!(validator(Method::JobsRead).is_valid(&args));
        assert!(
            matches!(decode(Method::JobsRead, &args).unwrap().call, Call::JobsRead(read)
            if read.target.as_str() == target && read.offset.get() == 9_007_199_254_740_993)
        );
    }
    for target in [
        "j:build",
        "/d:d/i:i/p:p/a:a/t:7",
        "/d:d/i:i/p:p/a:a/t:7/j:src_0123456789abcdef0123456789abcdef/n:1",
        "/d:d/i:i/p:p/a:a/t:7/j:build/n:0",
    ] {
        let args = json!({"ref":target,"view":"stdout","offset":"0","limit":64});
        assert!(!validator(Method::JobsRead).is_valid(&args));
        assert!(decode(Method::JobsRead, &args).is_err());
    }

    let mut credit =
        json!({"ref":format!("{root}/n:1"),"view":"stdout","offset":"0","limit":8,"for_ack":true});
    assert!(validator(Method::JobsRead).is_valid(&credit));
    let delivered = decode(Method::JobsRead, &credit).unwrap();
    assert!(delivered.call.is_mutating());
    assert_eq!(serde_json::to_value(&delivered).unwrap()["params"], credit);

    let inspect = tool_definition(
        Method::JobsRead,
        &Capabilities::baseline(),
        FiniteExports::default(),
        AttachedExports::default(),
    )
    .unwrap();
    let (_, _, inspect) = crate::offered(&inspect, "aw").unwrap();
    assert!(!inspect.is_valid(&credit));

    let mut binary = credit.clone();
    binary["encoding"] = json!("base64");
    assert!(validator(Method::JobsRead).is_valid(&binary));
    assert!(!inspect.is_valid(&binary));
    binary.as_object_mut().unwrap().remove("for_ack");
    assert!(!inspect.is_valid(&binary));
    let binary_inspect = tool_definition(
        Method::JobsRead,
        &Capabilities::baseline(),
        FiniteExports {
            binary_read: true,
            ..Default::default()
        },
        AttachedExports::default(),
    )
    .unwrap();
    let (_, _, binary_inspect) = crate::offered(&binary_inspect, "aw").unwrap();
    assert!(binary_inspect.is_valid(&binary));
    binary["for_ack"] = json!(true);
    assert!(!binary_inspect.is_valid(&binary));
    let ack = json!({"ref":credit["ref"], "boundary":{"mode":"through","stream":"stdout","through":"8"},"operation_key":"processed"});
    assert!(validator(Method::JobsAck).is_valid(&ack));
    assert!(decode(Method::JobsAck, &ack).is_ok());
    credit["ref"] = root.into();
    assert!(!validator(Method::JobsRead).is_valid(&credit));
    assert!(decode(Method::JobsRead, &credit).is_err());

    let send = json!({"mode":"process","ref":root,"input":{"kind":"text","text":"abc"},"operation_key":"write"});
    assert!(validator(Method::JobsSend).is_valid(&send));
    assert!(decode(Method::JobsSend, &send).is_ok());
    let queue =
        json!({"mode":"queue","ref":"/d:d/i:i/p:p/a:a","text":"abc","operation_key":"write"});
    let declared = aw_control::catalog::lookup("jobs.send").unwrap();
    let declared = jsonschema::draft202012::new(&declared.params).unwrap();
    assert!(declared.is_valid(&json!({"mode":"queue","ref":"/d:d/i:i/p:p/a:a","text":"abc"})));
    assert!(!validator(Method::JobsSend).is_valid(&queue));
    assert!(decode(Method::JobsSend, &queue).is_err());

    assert_eq!(tool_name(Method::Alarm), "aw_alarm");
    assert!(Method::ALL.iter().all(|m| tool_name(*m) != "aw_clock_at"));
    let mut alarm = json!({
        "turn": "/d:local/i:alice/p:repo/a:root/t:1",
        "at": "9007199254740993",
        "operation_key": "wakeup"
    });
    assert!(validator(Method::Alarm).is_valid(&alarm));
    let registration = decode(Method::Alarm, &alarm).unwrap();
    assert_eq!(registration.operation_key.unwrap().as_str(), "wakeup");
    assert!(
        matches!(registration.call, Call::Alarm(p) if p.at.get() == 9_007_199_254_740_993 && !p.wake)
    );
    alarm.as_object_mut().unwrap().remove("operation_key");
    assert!(!validator(Method::Alarm).is_valid(&alarm));
    assert!(decode(Method::Alarm, &alarm).is_err());

    let mut changes = json!({
        "turn":"/d:local/i:alice/p:repo/a:root/t:1", "operation_key":"index-src",
        "path":"src", "on":["create","rename"], "recursive":true
    });
    assert!(validator(Method::FsWatch).is_valid(&changes));
    assert!(decode(Method::FsWatch, &changes).is_ok());
    let origin = aw_control::AgentRef::new("/d:local/i:alice/p:repo/a:root.v2").unwrap();
    let alarm_tool = tool_definition(
        Method::Alarm,
        &live,
        FiniteExports::default(),
        AttachedExports {
            alarm_origin: Some(&origin),
            ..Default::default()
        },
    )
    .unwrap();
    let (_, _, selected_alarm) = crate::offered(&alarm_tool, "aw").unwrap();
    alarm["operation_key"] = json!("deadline");
    assert!(!selected_alarm.is_valid(&alarm));
    alarm["turn"] = json!(format!("{origin}/t:1"));
    assert!(selected_alarm.is_valid(&alarm));
    alarm["wake"] = json!(true);
    assert!(!selected_alarm.is_valid(&alarm));

    let constructor = tool_definition(
        Method::FsWatch,
        &live,
        FiniteExports::default(),
        AttachedExports {
            watch_origin: Some(&origin),
            ..Default::default()
        },
    )
    .unwrap();
    let (_, _, constructor) = crate::offered(&constructor, "aw").unwrap();
    assert!(!constructor.is_valid(&changes));
    changes["turn"] = json!(format!("{origin}/t:1"));
    assert!(constructor.is_valid(&changes));
    for (field, value) in [
        ("turn", json!("/d:local/i:alice/p:repo/a:rootXv2/t:1")),
        ("wake", json!(true)),
        ("until", json!("present")),
    ] {
        let mut disallowed = changes.clone();
        disallowed[field] = value;
        assert!(!constructor.is_valid(&disallowed));
    }
    let mut missing_key = changes.clone();
    missing_key.as_object_mut().unwrap().remove("operation_key");
    assert!(!constructor.is_valid(&missing_key));
    changes["until"] = json!("present");
    assert!(!validator(Method::FsWatch).is_valid(&changes));
    assert!(decode(Method::FsWatch, &changes).is_err());

    for after in [json!("now"), json!("earliest"), json!("ec1_checkpoint")] {
        let args = json!({"subject": "d:d.i:i.p:p.a:a.e:#ready", "after":after});
        assert!(validator(Method::EventsRead).is_valid(&args));
        assert!(decode(Method::EventsRead, &args).is_ok());
    }
    let subject = aw_control::events::EventSubject::from_resource_ref(
        &format!("/d:d/i:i/p:p/a:a/t:1/j:src_{}", "a".repeat(32)),
        "changed",
    )
    .unwrap();
    let watch = tool_definition(
        Method::EventsRead,
        &live,
        FiniteExports::default(),
        AttachedExports {
            watch_subject: Some(&subject),
            ..Default::default()
        },
    )
    .unwrap();
    let (_, _, watch) = crate::offered(&watch, "aw").unwrap();
    for after in ["now", "earliest", "ec1_checkpoint"] {
        assert!(watch.is_valid(&json!({"subject":subject, "after":after})));
    }
    for other in [
        "d:d.i:i.p:p.a:a.>".to_owned(),
        subject.as_str().replace("j:src_a", "j:src_b"),
    ] {
        let args = json!({"subject":other, "after":"now"});
        assert!(validator(Method::EventsRead).is_valid(&args));
        assert!(!watch.is_valid(&args));
    }

    let recipient = aw_control::AgentRef::new("/d:d/i:i/p:p/a:a").unwrap();
    let subscription = tool_definition(
        Method::EventsSubscribe,
        &live,
        FiniteExports::default(),
        AttachedExports {
            watch_subject: Some(&subject),
            watch_recipient: Some(&recipient),
            ..Default::default()
        },
    )
    .unwrap();
    let (_, _, subscription) = crate::offered(&subscription, "aw").unwrap();
    let mut args = json!({
        "subject": subject, "recipient_ref": recipient, "enabled": true,
        "once": true, "operation_key": "watch-delivery",
    });
    assert!(subscription.is_valid(&args));
    args["enabled"] = json!(false);
    assert!(subscription.is_valid(&args));
    for (field, value) in [
        (
            "subject",
            json!(subject.as_str().replace("j:src_a", "j:src_b")),
        ),
        ("subject", json!("d:d.i:i.p:p.a:a.>")),
        ("recipient_ref", json!("/d:d/i:i/p:p/a:other")),
    ] {
        let mut outside = args.clone();
        outside[field] = value;
        assert!(validator(Method::EventsSubscribe).is_valid(&outside));
        assert!(!subscription.is_valid(&outside));
    }
    args.as_object_mut().unwrap().remove("operation_key");
    assert!(!subscription.is_valid(&args));

    let retired = json!({"subject":"d:d.i:i.p:p.a:a.e:#ready", "after":{"kind":"cursor","cursor":"evc_old"}, "limit":1,"wait_ms":0});
    assert!(!validator(Method::EventsRead).is_valid(&retired));
    assert!(decode(Method::EventsRead, &retired).is_err());

    let mut revoke = json!({
        "agent_ref": "/d:local/i:alice/p:repo/a:root",
        "expected_revision": "18446744073709551615",
        "principal_ref": "/d:local/i:bob",
        "permissions": null
    });
    assert!(validator(Method::AgentsAccessSet).is_valid(&revoke));
    let request = decode(Method::AgentsAccessSet, &revoke).unwrap();
    assert!(request.operation_key.is_none());
    assert!(matches!(
        request.call,
        Call::AgentsAccessSet(aw_control::SetAgentAccessRequest {
            permissions: None,
            ..
        })
    ));
    revoke.as_object_mut().unwrap().remove("permissions");
    assert!(!validator(Method::AgentsAccessSet).is_valid(&revoke));
    assert!(decode(Method::AgentsAccessSet, &revoke).is_err());
    revoke["permissions"] = Value::Null;
    revoke["expected_revision"] = json!(1);
    assert!(!validator(Method::AgentsAccessSet).is_valid(&revoke));
    assert!(decode(Method::AgentsAccessSet, &revoke).is_err());
    revoke["expected_revision"] = json!("1");
    revoke["operation_key"] = json!("not-a-CAS-receipt");
    assert!(!validator(Method::AgentsAccessSet).is_valid(&revoke));
    assert!(decode(Method::AgentsAccessSet, &revoke).is_err());

    let mut close = json!({
        "agent_ref": "/d:local/i:alice/p:repo/a:root",
        "expected_revision": "1",
    });
    assert!(validator(Method::AgentsClose).is_valid(&close));
    let request = decode(Method::AgentsClose, &close).unwrap();
    assert!(request.operation_key.is_none());
    assert!(matches!(request.call, Call::AgentsClose(_)));
    close["operation_key"] = json!("close-is-CAS");
    assert!(!validator(Method::AgentsClose).is_valid(&close));
    assert!(decode(Method::AgentsClose, &close).is_err());
    close.as_object_mut().unwrap().remove("operation_key");
    close.as_object_mut().unwrap().remove("expected_revision");
    assert!(!validator(Method::AgentsClose).is_valid(&close));
    assert!(decode(Method::AgentsClose, &close).is_err());

    let agent_ref = "/d:local/i:alice/p:repo/a:root";
    let input_id = format!("q:{}", "a".repeat(64));
    for (method, mut arguments) in [
        (Method::InputsList, json!({"agent_ref": agent_ref})),
        (Method::HarnessesList, json!({"limit": 1})),
        (Method::SandboxesList, json!({"limit": 1})),
        (
            Method::InputsRead,
            json!({
                "agent_ref": agent_ref, "id": input_id,
                "expected_revision": "1", "offset": 0, "limit": 4,
            }),
        ),
    ] {
        assert!(validator(method).is_valid(&arguments));
        assert!(decode(method, &arguments).unwrap().operation_key.is_none());
        arguments["operation_key"] = json!("inspection-is-read-only");
        assert!(!validator(method).is_valid(&arguments));
        assert!(decode(method, &arguments).is_err());
    }

    for (method, mut arguments) in [
        (
            Method::InputsAdd,
            json!({
                "agent_ref": agent_ref, "expected_revision": "1",
                "items": [{"text": "Draft input", "intent": {"kind": "followup"}}],
            }),
        ),
        (
            Method::InputsEdit,
            json!({
                "agent_ref": agent_ref, "expected_revision": "1",
                "id": input_id, "edit": {"text": "Revised draft"},
            }),
        ),
        (
            Method::InputsDelete,
            json!({
                "agent_ref": agent_ref, "expected_revision": "1",
                "ids": [input_id],
            }),
        ),
        (
            Method::InputsSend,
            json!({"agent_ref": agent_ref, "expected_revision": "1"}),
        ),
    ] {
        assert!(!validator(method).is_valid(&arguments));
        assert!(decode(method, &arguments).is_err());
        arguments["operation_key"] = json!("compose-inputs");
        assert!(validator(method).is_valid(&arguments));
        let request = decode(method, &arguments).unwrap();
        assert_eq!(request.call.method(), method);
        assert_eq!(request.operation_key.unwrap().as_str(), "compose-inputs");
        arguments
            .as_object_mut()
            .unwrap()
            .remove("expected_revision");
        assert!(!validator(method).is_valid(&arguments));
        assert!(decode(method, &arguments).is_err());
    }

    let mut activation = json!({
        "agent_ref": agent_ref, "revision": "hrev_exact",
        "expected_binding": "9007199254740993", "boundary": "next_turn",
    });
    assert!(!validator(Method::HarnessesActivate).is_valid(&activation));
    assert!(decode(Method::HarnessesActivate, &activation).is_err());
    activation["operation_key"] = json!("activate:one");
    assert!(validator(Method::HarnessesActivate).is_valid(&activation));
    let child = aw_control::AgentRef::new("/d:local/i:alice/p:repo/a:child").unwrap();
    let selected = tool_definition(
        Method::HarnessesActivate,
        &live,
        FiniteExports::default(),
        AttachedExports {
            activate_agent: Some(&child),
            ..Default::default()
        },
    )
    .unwrap();
    let (_, _, selected) = crate::offered(&selected, "aw").unwrap();
    assert!(!selected.is_valid(&activation));
    activation["agent_ref"] = json!(child);
    assert!(selected.is_valid(&activation));
    let request = decode(Method::HarnessesActivate, &activation).unwrap();
    assert_eq!(request.operation_key.unwrap().as_str(), "activate:one");
    assert!(
        matches!(request.call, Call::HarnessesActivate(params) if params.expected_binding.get() == 9_007_199_254_740_993)
    );
    activation["boundary"] = json!("immediate");
    assert!(!validator(Method::HarnessesActivate).is_valid(&activation));
    assert!(decode(Method::HarnessesActivate, &activation).is_err());
    activation["boundary"] = json!("next_turn");
    activation["expected_binding"] = json!("18446744073709551615");
    assert!(decode(Method::HarnessesActivate, &activation).is_err());
    activation["expected_binding"] = json!("0");
    assert!(decode(Method::HarnessesActivate, &activation).is_err());
    activation["expected_binding"] = json!("1");
    activation["caller"] = json!("owner");
    assert!(!validator(Method::HarnessesActivate).is_valid(&activation));
    assert!(decode(Method::HarnessesActivate, &activation).is_err());

    let lookup = json!({"operation_key": "create-helper"});
    assert!(validator(Method::OperationsGet).is_valid(&lookup));
    let request = decode(Method::OperationsGet, &lookup).unwrap();
    assert!(request.operation_key.is_none());
    let Call::OperationsGet(params) = request.call else {
        panic!("lookup key was mistaken for an envelope key");
    };
    assert_eq!(params.operation_key.as_str(), "create-helper");

    let read = json!({"ref": "/d:local/i:alice/p:repo/a:root", "after": null});
    assert!(validator(Method::JobsGet).is_valid(&read));
    assert!(matches!(
        decode(Method::JobsGet, &read).unwrap().call,
        Call::JobsGet(_)
    ));
    let stored_tool = tool_definition(
        Method::JobsGet,
        &Capabilities::baseline(),
        FiniteExports::default(),
        AttachedExports::default(),
    )
    .unwrap();
    let (_, _, stored) = crate::offered(&stored_tool, "aw").unwrap();
    let turn = "/d:local/i:alice/p:repo/a:root/t:7";
    let finite = json!({"ref":format!("{turn}/j:build")});
    let source = json!({"ref":format!("{turn}/j:src_{}", "a".repeat(32))});
    assert!(validator(Method::JobsGet).is_valid(&finite));
    assert!(!stored.is_valid(&finite));
    assert!(stored.is_valid(&source));

    let selected_turn = aw_control::TurnRef::new(turn).unwrap();
    let bound_agent = aw_control::AgentRef::new(selected_turn.agent_ref()).unwrap();
    let selected_child = aw_control::AgentRef::new("/d:local/i:alice/p:repo/a:reviewer").unwrap();
    let child_job = tool_definition(
        Method::JobsGet,
        &live,
        FiniteExports {
            attached: true,
            ..Default::default()
        },
        AttachedExports {
            agent: Some(&selected_child),
            ..Default::default()
        },
    )
    .unwrap();
    let (_, _, child_schema) = crate::offered(&child_job, "aw").unwrap();
    assert!(child_schema.is_valid(&json!({"ref": selected_child})));
    assert!(!child_schema.is_valid(&json!({"ref": bound_agent})));
    assert!(!child_schema.is_valid(&json!({"ref": format!("{selected_child}/t:1")})));
    for (list, history) in [(true, false), (false, true), (true, true)] {
        let tool = tool_definition(
            Method::JobsList,
            &live,
            FiniteExports {
                attached: true,
                list,
                ..Default::default()
            },
            AttachedExports {
                history_agent: history.then_some(&bound_agent),
                ..Default::default()
            },
        )
        .unwrap();
        let (_, _, schema) = crate::offered(&tool, "aw").unwrap();
        let output = json!(tool.output_schema.unwrap());
        assert_eq!(output["type"], "object");
        let result = jsonschema::draft202012::new(&output).unwrap();
        assert_eq!(
            result.is_valid(&json!({"turn": turn, "after": null, "limit": 1, "children": [], "next_cursor": null})),
            list
        );
        assert_eq!(
            result.is_valid(&json!({"agent": bound_agent, "after": null, "limit": 1, "turns": [turn], "next_cursor": null})),
            history
        );
        assert_eq!(schema.is_valid(&json!({"ref":turn,"limit":1})), list);
        assert_eq!(
            schema.is_valid(&json!({"ref":bound_agent,"scope":"turns","limit":1})),
            history
        );
        assert!(!schema.is_valid(&json!({"ref":bound_agent,"limit":1})));
        assert!(!schema.is_valid(&json!({"ref":turn,"scope":"turns","limit":1})));
        assert!(!schema
            .is_valid(&json!({"ref":"/d:local/i:alice/p:repo/a:other","scope":"turns","limit":1})));
    }
    let selected = aw_control::SourceJobRef::new(source["ref"].as_str().unwrap()).unwrap();
    let alarm_ref =
        aw_control::SourceJobRef::new(format!("{turn}/j:src_{}", "c".repeat(32))).unwrap();
    for method in [Method::JobsGet, Method::JobsCancel] {
        for (finite_roots, cancel_alarm, observe_turn, cancel_turn, observe_agent) in [
            (false, false, true, true, true),
            (false, false, false, true, false),
            (false, true, true, false, false),
            (true, false, true, false, false),
            (true, true, true, true, true),
        ] {
            let tool = tool_definition(
                method,
                &live,
                FiniteExports {
                    attached: true,
                    get: finite_roots,
                    cancel: finite_roots,
                    ..Default::default()
                },
                AttachedExports {
                    agent: observe_agent.then_some(&bound_agent),
                    turn: observe_turn.then_some(&selected_turn),
                    cancel_turn: cancel_turn.then_some(&selected_turn),
                    watch_job: Some(&selected),
                    alarm_job: Some(&alarm_ref),
                    cancel_alarm,
                    ..Default::default()
                },
            )
            .unwrap();
            let (_, _, schema) = crate::offered(&tool, "aw").unwrap();
            for (reference, allowed) in [
                (
                    bound_agent.as_str().to_owned(),
                    method == Method::JobsGet && observe_agent,
                ),
                ("/d:local/i:alice/p:repo/a:other".to_owned(), false),
                (selected.as_str().to_owned(), true),
                (
                    alarm_ref.as_str().to_owned(),
                    method == Method::JobsGet || cancel_alarm,
                ),
                (format!("{turn}/j:src_{}", "b".repeat(32)), false),
                (format!("{turn}/j:build"), finite_roots),
                (
                    turn.to_owned(),
                    if method == Method::JobsGet {
                        observe_turn
                    } else {
                        cancel_turn
                    },
                ),
                ("/d:local/i:alice/p:repo/a:root/t:8".to_owned(), false),
            ] {
                let mut args = json!({"ref": reference});
                if method == Method::JobsCancel {
                    args["operation_key"] = json!("stop");
                }
                assert_eq!(schema.is_valid(&args), allowed, "{method:?} {args}");
            }
        }
    }

    let restricted_cancel = tool_definition(
        Method::JobsCancel,
        &live,
        FiniteExports::default(),
        AttachedExports::default(),
    )
    .unwrap();
    let (_, _, restricted_cancel) = crate::offered(&restricted_cancel, "aw").unwrap();
    let attached_cancel = tool_definition(
        Method::JobsCancel,
        &live,
        FiniteExports {
            attached: true,
            cancel: true,
            ..Default::default()
        },
        AttachedExports::default(),
    )
    .unwrap();
    let (_, _, attached_cancel) = crate::offered(&attached_cancel, "aw").unwrap();
    for (reference, finite_allowed, restricted_allowed, attached_allowed) in [
        (turn.to_owned(), true, true, false),
        (
            format!("{turn}/j:src_{}", "a".repeat(32)),
            true,
            true,
            false,
        ),
        (format!("{turn}/j:build"), true, false, true),
        (format!("{turn}/j:build/n:1"), false, false, false),
    ] {
        let args = json!({"ref": reference, "operation_key":"cancel"});
        assert_eq!(
            validator(Method::JobsCancel).is_valid(&args),
            finite_allowed
        );
        assert_eq!(restricted_cancel.is_valid(&args), restricted_allowed);
        assert_eq!(attached_cancel.is_valid(&args), attached_allowed);
        assert_eq!(decode(Method::JobsCancel, &args).is_ok(), finite_allowed);
    }
    for bad in [
        json!({"ref":format!("{turn}/j:build/n:1")}),
        json!({"ref":"j:build"}),
    ] {
        assert!(!validator(Method::JobsGet).is_valid(&bad));
        assert!(decode(Method::JobsGet, &bad).is_err());
    }

    let mut watch = json!({
        "ref": "/d:local/i:alice/p:repo/a:root/t:7",
        "after": "opaque-cursor",
        "wait_ms": aw_control::MAX_JOB_WAIT_MS,
    });
    assert!(validator(Method::JobsGet).is_valid(&watch));
    assert!(decode(Method::JobsGet, &watch)
        .unwrap()
        .operation_key
        .is_none());
    watch["wait_ms"] = json!(aw_control::MAX_JOB_WAIT_MS + 1);
    assert!(!validator(Method::JobsGet).is_valid(&watch));
    assert!(decode(Method::JobsGet, &watch).is_err());
    watch["wait_ms"] = json!(1);
    watch["after"] = Value::Null;
    assert!(!validator(Method::JobsGet).is_valid(&watch));
    assert!(decode(Method::JobsGet, &watch).is_err());

    let mut create = serde_json::to_value(aw_control::CreateAgentRequest {
        from: Some(aw_control::AgentHistorySource::Turn(
            aw_control::TurnRef::new("/d:local/i:alice/p:repo/a:root/t:7").unwrap(),
        )),
        title: Some("Helper".into()),
        task: Some("Inspect the project.".into()),
        access: aw_control::AgentCreateAccess::Custom(vec![aw_control::AgentCreateAccessGrant {
            principal_ref: aw_control::PrincipalRef::new("/d:local/i:bob").unwrap(),
            permissions: aw_control::AgentPermissions {
                view: true,
                ..Default::default()
            },
        }]),
        sandbox: aw_control::AgentSandboxSelection::Existing(
            aw_control::SandboxRef::new("/d:local/i:alice/p:repo/s:work").unwrap(),
        ),
        ..Default::default()
    })
    .unwrap();
    assert!(!validator(Method::AgentsCreate).is_valid(&create));
    assert!(decode(Method::AgentsCreate, &create).is_err());
    create["operation_key"] = json!("create-helper");
    assert!(validator(Method::AgentsCreate).is_valid(&create));
    let request = decode(Method::AgentsCreate, &create).unwrap();
    assert_eq!(request.operation_key.unwrap().as_str(), "create-helper");
    assert!(matches!(request.call, Call::AgentsCreate(_)));
    create["caller"] = json!("owner");
    assert!(!validator(Method::AgentsCreate).is_valid(&create));
    let error = decode(Method::AgentsCreate, &create).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.effect_state, EffectState::NotStarted);
}
