//! Admitted native Jobs over the original Store's mixed Agent/finite exposure.
#![cfg(feature = "durable")]

use aw::{actor_owner::Service, agent_jobs};
use aw_agent_core::*;
use aw_store::{SessionBinding, SessionStore};
use aw_store_api::{AgentBindingInfo, SessionBackend as _};
use aw_tools::filesystem::job_manager::OutputStream;
use aw_tools_adapter::agent_jobs::{HistoryView, JobsHistoryRead};
use aw_tools_adapter::{
    configure_with_runtime, job_host::JobHost, job_runtime::JobRuntime, jobs_list::JobsList,
    LocalToolOptions, ToolMode,
};
use serde_json::{json, Value};
use std::{
    future::pending,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Duration,
};

struct Temp(PathBuf);
impl Temp {
    fn payload() -> Self {
        let root = Self::empty();
        std::fs::write(root.0.join("payload.txt"), "private payload").unwrap();
        root
    }

    fn empty() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("aw-native-jobs-list-{}-{n}", std::process::id()));
            match std::fs::create_dir(&dir) {
                Ok(()) => {
                    // Arm cleanup only for a directory this fixture actually created.
                    return Self(dir);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("create Jobs fixture: {e}"),
            }
        }
    }
    fn binding(&self) -> SessionBinding {
        SessionBinding {
            working_directory: self.0.clone(),
            tool_root: self.0.clone(),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
fn bash_executable() -> Option<PathBuf> {
    std::env::var_os("AW_BASH")
        .map(PathBuf::from)
        .or_else(|| option_env!("AW_DEFAULT_BASH").map(PathBuf::from))
        .or_else(|| {
            std::env::split_paths(&std::env::var_os("PATH")?)
                .map(|dir| dir.join("bash"))
                .find(|path| path.is_file())
        })
}

struct Script {
    step: AtomicUsize,
    constructors: Vec<(&'static str, Value)>,
    finite: Mutex<Vec<String>>,
    next_call: Mutex<Option<(&'static str, Value)>>,
}
impl Script {
    fn new(constructors: usize, second_read: &'static str) -> Arc<Self> {
        let graph = json!({"background":true,"ops":[
            ["read",{"path":"payload.txt","numbered":false}],
            ["read",{"path":second_read,"numbered":false}]
        ]});
        Self::with_calls(vec![("batch", graph); constructors])
    }
    fn with_calls(constructors: Vec<(&'static str, Value)>) -> Arc<Self> {
        Arc::new(Self {
            step: AtomicUsize::new(0),
            constructors,
            finite: Mutex::default(),
            next_call: Mutex::default(),
        })
    }
    fn then(&self, name: &'static str, arguments: Value) {
        assert!(self
            .next_call
            .lock()
            .unwrap()
            .replace((name, arguments))
            .is_none());
    }
}
impl Provider for Script {
    fn supports_tools(&self) -> bool {
        true
    }
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async { Err(Error::Protocol("tool provider required")) })
    }
    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        _: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            let step = self.step.fetch_add(1, Ordering::SeqCst);
            if (1..=self.constructors.len()).contains(&step) {
                let receipt = messages
                    .iter()
                    .rev()
                    .find(|message| message.role == Role::Tool)
                    .unwrap();
                assert!(receipt.content.contains("no-rerun"), "{}", receipt.content);
                self.finite.lock().unwrap().push(
                    receipt
                        .content
                        .split_whitespace()
                        .next()
                        .unwrap()
                        .to_owned(),
                );
            }
            // One model round per constructor fixes the publication order.
            let call = self
                .constructors
                .get(step)
                .cloned()
                .or_else(|| self.next_call.lock().unwrap().take());
            let Some((name, arguments)) = call else {
                sink("done")?;
                return Ok(ModelReply {
                    meta: CompletionMeta {
                        finish_reason: "stop".into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            };
            Ok(ModelReply {
                meta: CompletionMeta {
                    finish_reason: "tool_calls".into(),
                    ..Default::default()
                },
                tool_calls: vec![ToolCall {
                    id: format!("mixed-list-{step}"),
                    name: name.into(),
                    arguments,
                }],
                ..Default::default()
            })
        })
    }
}

fn one(cursor: Option<&str>) -> JobsList<'_> {
    JobsList {
        cursor,
        limit: Some(1),
    }
}

async fn settled(host: &JobHost, finite: &str) -> Result<String> {
    let (id, node) = host.resolve_job_ref(finite)?;
    assert_eq!(node, None);
    let mut changes = host.manager().subscribe_changes(&id).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while !host.manager().get(&id).unwrap().is_known_terminal() {
            changes.changed().await.unwrap();
        }
    })
    .await
    .expect("original finite read must settle");
    Ok(id)
}

fn assert_no_output_credit(host: &JobHost, id: &str) {
    for node in 1..=host.manager().get(id).unwrap().total {
        assert_stream_untouched(host, id, node, OutputStream::Result);
    }
}

fn assert_stream_untouched(host: &JobHost, id: &str, node: usize, stream: OutputStream) {
    let owner = host.manager().job_output_owner(id).unwrap();
    let untouched = host
        .manager()
        .output_owner_state(id, node, stream, owner)
        .unwrap();
    assert_eq!(untouched.through, 0);
    assert!(!untouched.acknowledged && !untouched.released);
    let (summary, _) = host.manager().output_summary(id, node, stream).unwrap();
    assert!(summary.retained_bytes > 0);
    assert_eq!(summary.delivered_high_water, 0);
}

struct NativeList {
    runtime: Arc<JobRuntime>,
    router: Arc<agent_jobs::Router>,
    slot: Arc<aw_tools_adapter::agent_jobs::AgentJobRouterSlot>,
    expected: Arc<OnceLock<(u64, [String; 5])>>,
    started: Arc<Mutex<Vec<String>>>,
    entered: Arc<AtomicUsize>,
}
impl Tool for NativeList {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "native_jobs_list".into(),
            description: "List original mixed Job owners through a typed native call".into(),
            parameters: json!({"type":"object","properties":{},"additionalProperties":false}),
            effect: ToolEffect::Read,
        }
    }
    fn result_ceiling_bytes(&self) -> usize {
        1024
    }
    fn validate(&self, value: &Value) -> Result<()> {
        if value.as_object().is_some_and(|object| object.is_empty()) {
            Ok(())
        } else {
            Err(Error::Denied("expected empty listing arguments"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.entered.fetch_add(1, Ordering::SeqCst);
            assert!(self.started.lock().unwrap().contains(&ctx.call_id));
            assert_eq!(ctx.effect, ToolEffect::Read);
            assert_eq!(ctx.result_budget_bytes, 1024);
            let (constructor_id, expected) = self.expected.get().unwrap();
            let [idle, newer, older, child, running] = expected;
            assert_eq!(
                ctx.execution_owner.as_ref().unwrap().canonical_ref(),
                running.as_str()
            );
            let host = self.runtime.host_for(&ctx)?;
            let mut jobs = Vec::new();
            for finite in [newer, older] {
                jobs.push(settled(&host, finite).await?);
            }

            let mut foreign = ctx.clone();
            foreign
                .scope
                .as_mut()
                .unwrap()
                .branch_id
                .push_str("-foreign");
            assert!(matches!(
                self.runtime.list_jobs(&foreign, one(None)).await,
                Err(Error::Denied(_))
            ));
            let mut cancelled = ctx.clone();
            cancelled.cancellation = CancellationToken::new();
            cancelled.cancellation.cancel();
            assert!(matches!(
                self.runtime.list_jobs(&cancelled, one(None)).await,
                Err(Error::Cancelled)
            ));

            let mut causal = ctx.clone();
            causal.execution_scope = Some(ExecutionOwnershipScope::from_trusted_host(
                running.as_str(),
                cancelled.cancellation.clone(),
            )?);
            for stopped in [&cancelled, &causal] {
                assert!(matches!(
                    self.runtime
                        .list_agent_children(stopped, ".", one(None))
                        .await,
                    Err(Error::Cancelled)
                ));
            }

            let mut cursor = None::<String>;
            let mut observed = Vec::new();
            let mut rows = Vec::new();
            let last = loop {
                assert!(
                    observed.len() < expected.len(),
                    "mixed cursor must progress"
                );
                let page = self.runtime.list_jobs(&ctx, one(cursor.as_deref())).await?;
                page.validate_with_limit(1024)?;
                assert!(!page.is_error && !page.truncated);
                assert!(!page.content.contains("private payload"));
                let mut next = None;
                for row in page.content.lines() {
                    if let Some(value) = row.strip_prefix("more cursor=") {
                        next = Some(value.to_owned());
                    } else {
                        observed.push(row.split_whitespace().next().unwrap().to_owned());
                        rows.push(row.to_owned());
                    }
                }
                match next {
                    Some(next) => {
                        assert_ne!(cursor.as_ref(), Some(&next));
                        cursor = Some(next);
                    }
                    None => break page,
                }
            };
            assert_eq!(
                observed,
                expected[..],
                "Store owns one interleaved exposure order"
            );
            assert!(rows[0].contains("agent idle"), "{}", rows[0]);
            for row in &rows[1..=2] {
                assert!(row.contains("provenance="), "{row}");
            }
            assert!(rows[4].contains("agent running"), "{}", rows[4]);
            assert!(
                rows[4].contains(&format!(" current_turn=t:{} ", ctx.turn_id)),
                "{}",
                rows[4]
            );
            let root_cursor = cursor.as_deref().unwrap();
            let turn_children = |anchor: &str, cursor: Option<&str>| {
                self.runtime.list_turn_children(&ctx, anchor, one(cursor))
            };
            let constructor = format!("t:{constructor_id}");
            let turn_page = turn_children(&constructor, None)?;
            turn_page.validate_with_limit(1024)?;
            assert!(!turn_page.is_error && !turn_page.truncated);
            let (row, turn_cursor) = turn_page.content.split_once("\nmore cursor=").unwrap();
            assert_eq!(row, rows[1]); // newest Job, no payload or unrelated root
            let mut request = aw_control::job_contracts::payload::ListChildrenRequest {
                turn: aw_control::TurnRef::new(format!("{running}/{constructor}")).unwrap(),
                cursor: None,
                limit: 1,
            };
            let typed_first = self.runtime.list_turn_children_page(&ctx, &request).await?;
            assert_eq!(
                typed_first.children[0].as_str(),
                format!("{}/{}", request.turn, newer)
            );
            // Independently sealed cursors can have different bytes. Each projection
            // must resume the other at the same original owner's position.
            let typed_cursor = typed_first.next_cursor.as_deref().unwrap();
            assert_eq!(
                turn_children(&constructor, Some(typed_cursor))?,
                turn_children(&constructor, Some(turn_cursor))?
            );
            request.cursor = Some(turn_cursor.to_owned());
            let typed_last = self.runtime.list_turn_children_page(&ctx, &request).await?;
            assert_eq!(
                typed_last.children[0].as_str(),
                format!("{}/{}", request.turn, older)
            );
            assert!(typed_last.next_cursor.is_none());
            request.cursor = Some(root_cursor.to_owned());
            assert!(self
                .runtime
                .list_turn_children_page(&ctx, &request)
                .await
                .is_err());
            assert_eq!(
                turn_children(&format!("t:{}", ctx.turn_id), None)?,
                ToolOutput::text("")
            );
            for denied in [
                format!("{idle}/{constructor}"),
                format!("t:{}", ctx.turn_id + 1),
            ] {
                assert!(
                    matches!(turn_children(&denied, None), Err(Error::Denied(_))),
                    "{denied}"
                );
            }
            let first = self.runtime.list_finite_children(&ctx, older, one(None))?;
            let (row, graph_cursor) = first.content.split_once("\nmore cursor=").unwrap();
            assert!(row.starts_with(&format!("{older}/n:1 read settled")));
            assert!(!row.contains("private payload"));
            for wrong in [root_cursor, graph_cursor] {
                assert!(turn_children(&constructor, Some(wrong)).is_err());
            }
            let turn_resume = one(Some(turn_cursor));
            assert!(self.runtime.list_jobs(&ctx, turn_resume).await.is_err());
            assert!(self
                .runtime
                .list_finite_children(&ctx, older, turn_resume)
                .is_err());
            let agent_children = async |anchor: &str, cursor: Option<&str>| {
                let page = self
                    .runtime
                    .list_agent_children(&ctx, anchor, one(cursor))
                    .await?;
                page.validate_with_limit(1024)?;
                assert!(!page.is_error && !page.truncated);
                assert!(!page.content.contains("private payload"));
                Ok(page)
            };
            let agent_page = agent_children(".", None).await?;
            let (row, agent_cursor) = agent_page.content.split_once("\nmore cursor=").unwrap();
            assert_eq!(row, rows[1]);
            let older_page = agent_children(running, Some(agent_cursor)).await?;
            let (row, next) = older_page.content.split_once("\nmore cursor=").unwrap();
            assert_eq!(row, rows[2]);
            // Only the delegated Agent remains; lifecycle metadata, not a Turn/queue receipt.
            let last_child = agent_children(".", Some(next)).await?;
            assert!(
                last_child
                    .content
                    .strip_prefix(&format!("{child} agent open rev="))
                    .is_some_and(|rev| rev.parse::<std::num::NonZeroU64>().is_ok()),
                "{}",
                last_child.content
            );
            for cursor in [None, Some(agent_cursor)] {
                assert!(matches!(
                    agent_children(idle, cursor).await,
                    Err(Error::Denied(_))
                ));
            }
            for wrong in [root_cursor, turn_cursor, graph_cursor] {
                assert!(agent_children(".", Some(wrong)).await.is_err());
            }
            assert!(turn_children(&constructor, Some(agent_cursor)).is_err());
            assert!(self
                .runtime
                .list_jobs(&ctx, one(Some(agent_cursor)))
                .await
                .is_err());

            // Same Graph and first Node, but children and tree are distinct traversals.
            let tree = |cursor| self.runtime.list_finite_tree(&ctx, older, one(cursor));
            let tree_first = tree(None).await?;
            let (tree_row, tree_cursor) = continued(&tree_first);
            assert_eq!(tree_row, continued(&first).0);
            let tree_last = tree(Some(tree_cursor)).await?;
            for wrong in [root_cursor, turn_cursor, agent_cursor, graph_cursor] {
                assert!(tree(Some(wrong)).await.is_err());
            }
            let tree_resume = one(Some(tree_cursor));
            assert!(self.runtime.list_jobs(&ctx, tree_resume).await.is_err());
            assert!(turn_children(&constructor, Some(tree_cursor)).is_err());
            assert!(agent_children(".", Some(tree_cursor)).await.is_err());
            assert!(self
                .runtime
                .list_finite_children(&ctx, older, tree_resume)
                .is_err());

            self.slot.clear()?;
            for cursor in [None, Some(agent_cursor)] {
                assert!(matches!(
                    agent_children(".", cursor).await,
                    Err(Error::Denied(_))
                ));
            }
            for cursor in [None, Some(turn_cursor)] {
                assert!(
                    turn_children(&constructor, cursor).is_err(),
                    "Turn page without Store router"
                );
            }
            // Detaching the durable authority cannot turn this into a local-only anchor.
            assert!(self
                .runtime
                .list_finite_children(&ctx, older, JobsList::default())
                .is_err());
            self.slot.replace(self.router.clone())?;
            // Same Store and original local manager: flat rows and old v2 cursors remain usable.
            let mut small = ctx.clone();
            small.result_budget_bytes = 512;
            let limited = self.runtime.list_jobs(&small, JobsList::default()).await?;
            let (body, after) = continued(&limited);
            let count = body.lines().count();
            assert!((1..rows.len()).contains(&count));
            assert_eq!(body, rows[..count].join("\n"));
            let next = self.runtime.list_jobs(&ctx, one(Some(after))).await?;
            assert_eq!(next.content.lines().next(), Some(rows[count].as_str()));
            assert_eq!(
                self.runtime.list_jobs(&ctx, one(Some(root_cursor))).await?,
                last
            );
            // Reinstalling the same router cannot adopt the original tree publication.
            for cursor in [None, Some(tree_cursor)] {
                assert!(tree(cursor).await.is_err());
            }
            // Same Store cursor and Turn, now spelled canonically. No further page.
            assert_eq!(
                turn_children(&format!("{running}/{constructor}"), Some(turn_cursor))?,
                ToolOutput::text(&rows[2])
            );
            let last_child =
                self.runtime
                    .list_finite_children(&ctx, older, one(Some(graph_cursor)))?;
            assert!(last_child
                .content
                .starts_with(&format!("{older}/n:2 read settled")));
            assert_eq!(tree_last, last_child);
            assert_eq!(last_child.content.lines().count(), 1);
            assert!(!last_child.content.contains("private payload"));
            for id in jobs {
                assert_no_output_credit(&host, &id);
            }
            Ok(last)
        })
    }
}

struct FixtureWake;
impl agent_jobs::LiveAgentWake for FixtureWake {
    fn wake(&self) -> Result<()> {
        Ok(())
    }
}

fn agent_ref(binding: &AgentBindingInfo) -> String {
    format!(
        "/d:{}/i:{}/p:{}/a:{}",
        binding.domain_handle,
        binding.identity_handle,
        binding.project_handle,
        binding.agent_handle
    )
}

fn delegate(
    store: &SessionStore,
    parent: &AgentBindingInfo,
    turn: u64,
    identity: &InvocationIdentity,
    worktrees: Option<(&Temp, &Temp)>,
) -> Result<AgentBindingInfo> {
    let actor = &identity.actor;
    let (root, allocation) = store.reserve_delegation_child(
        actor,
        &parent.session_id,
        &parent.branch_id,
        turn,
        aw_store::DelegationLimits {
            max_children_created: 1,
            max_active_children: 1,
            max_model_attempts: 8,
            max_depth: 1,
            deadline_seconds: 60,
        },
        None,
        1,
    )?;
    let execution = if let Some((parent_root, child_root)) = worktrees {
        let id = aw_store::new_subagent_execution_binding_id()?;
        store.plan_subagent_execution_binding(
            actor,
            &id,
            &parent.session_id,
            &parent.branch_id,
            turn,
            &root.id,
            &allocation.id,
            "read-only",
            &parent_root.0,
            &child_root.0,
            &"a".repeat(40),
        )?;
        Some(store.mark_subagent_execution_ready(actor, &id)?.id)
    } else {
        None
    };
    let (relation, child, branch) = store.create_subagent_session(
        actor,
        &parent.session_id,
        &parent.branch_id,
        turn,
        "delegated child",
        &"0".repeat(64),
        identity,
        &root.id,
        &allocation.id,
        1,
        if execution.is_some() {
            "read-only"
        } else {
            "off"
        },
        execution.as_deref(),
        aw_store::SubagentMode::Background,
    )?;
    if execution.is_some() {
        store.mark_subagent_running(actor, &relation.id)?;
    }
    store.agent_binding(actor, &child.id, &branch.id)
}

#[tokio::test]
async fn admitted_native_list_uses_original_mixed_store_order_and_current_agent_status() {
    let root = Temp::payload();
    let actor = PrincipalId::new("local").unwrap();
    let store = SessionStore::in_memory().unwrap();
    let binding = root.binding();
    let (session, branch) = store
        .create(&actor, "first Agent", binding.clone())
        .unwrap();
    let first = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let first_ref = agent_ref(&first);
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let options = LocalToolOptions::new(&root.0, ToolMode::ReadOnly);
    options.agent_jobs.replace(router.clone()).unwrap();
    let script = Script::new(2, "payload.txt");
    let expected = Arc::new(OnceLock::new());
    let started = Arc::new(Mutex::new(Vec::new()));
    let entered = Arc::new(AtomicUsize::new(0));
    let configured = configure_with_runtime(
        Agent::builder(script.clone(), AgentOptions::new("fixture", "model")),
        actor.clone(),
        &options,
    )
    .unwrap();
    let runtime = configured.job_runtime.unwrap();
    let mut agent = configured
        .builder
        .tool(NativeList {
            runtime,
            router: router.clone(),
            slot: options.agent_jobs.clone(),
            expected: expected.clone(),
            started: started.clone(),
            entered: entered.clone(),
        })
        .build()
        .unwrap();
    agent
        .permit_registered_host_tool(actor.clone(), "native_jobs_list")
        .unwrap();
    let (view, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(store.agent_execution_binding(&actor, &first_ref).unwrap())
        .unwrap();
    let mut child = None;
    let identity = agent.default_identity().unwrap();
    let admitted = agent
        .prompt("expose two finite Jobs", pending::<()>(), |event| {
            if let AgentEvent::Started { turn_id, .. } = event {
                child = Some(agent_ref(&delegate(
                    &store, &first, *turn_id, &identity, None,
                )?));
            }
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(admitted.outcome, Outcome::Completed);
    let [older, newer]: [String; 2] = script.finite.lock().unwrap().clone().try_into().unwrap();
    assert_ne!(
        older, newer,
        "separate constructors must expose distinct Jobs"
    );

    // The same Turn id exists under the second Agent, so its canonical anchor is
    // unavailable because of the Agent boundary, not because the Turn is missing.
    let (second_session, second_branch) = store
        .create_agent_from_history_ref(
            &actor,
            &first_ref,
            "second Agent",
            binding,
            aw_store::AgentHistoryForkAccess::Private,
        )
        .unwrap();
    let second = store
        .agent_binding(&actor, &second_session.id, &second_branch.id)
        .unwrap();
    expected
        .set((
            admitted.id,
            [
                agent_ref(&second),
                newer,
                older,
                child.unwrap(),
                first_ref.clone(),
            ],
        ))
        .unwrap();
    for name in ["jobs_get", "jobs_read", "jobs_ack", "jobs_cancel"] {
        agent
            .revoke_registered_source_tool(&actor, name, &ToolSource::trusted_host())
            .unwrap();
    }
    script.then("native_jobs_list", json!({}));
    let completed = agent
        .prompt("list original mixed owners", pending::<()>(), |event| {
            if let AgentEvent::ToolStarted { record, .. } = event {
                started.lock().unwrap().push(record.call.id.clone());
            }
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(completed.outcome, Outcome::Completed);
    assert_eq!(entered.load(Ordering::SeqCst), 1);
    assert!(!agent.needs_reconciliation());
    let restored = store
        .read_branch_view(&actor, &session.id, &branch.id)
        .unwrap();
    let record = restored
        .history
        .turns
        .last()
        .unwrap()
        .tool_records
        .iter()
        .find(|record| record.call.name == "native_jobs_list")
        .unwrap();
    assert_eq!(record.effect, ToolEffect::Read);
    assert_eq!(record.status, ToolStatus::Succeeded);
    record
        .output
        .as_ref()
        .unwrap()
        .validate_with_limit(1024)
        .unwrap();
    // Use the listed finite root in a separate journaled Event subscription.
    options.events.replace(router.clone()).unwrap();
    let [_, subscribe] = aw_tools_adapter::events::model_tools(options.events.clone());
    agent.register_host_tool(subscribe).unwrap();
    let owner =
        aw::actor_owner::Service::attach_for_agent(store.clone(), &session.id, &branch.id, &agent)
            .unwrap();
    router
        .register_live_owner_with_wake(
            &first_ref,
            owner,
            Some(Arc::new(FixtureWake)),
            agent.tool_binding_authority(),
        )
        .unwrap();
    let listed = script.finite.lock().unwrap()[0].clone();
    let canonical = format!("{first_ref}/t:{}/{listed}", admitted.id);
    let subject =
        aw_control::events::EventSubject::from_resource_ref(&canonical, "result").unwrap();
    script.then("events_subscribe", json!({"subject":subject,"once":true}));
    let turn = agent
        .prompt("subscribe to future results only", pending::<()>(), |_| {
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed);
    let restored = store
        .read_branch_view(&actor, &session.id, &branch.id)
        .unwrap();
    let record = &restored.history.turns.last().unwrap().tool_records[0];
    assert_eq!(record.call.name, "events_subscribe");
    assert_eq!(record.effect, ToolEffect::Control);
    assert_eq!(record.status, ToolStatus::Succeeded);
    let update: Value = serde_json::from_str(&record.output.as_ref().unwrap().content).unwrap();
    assert_eq!(update["subject"], subject.as_str());
    assert_eq!(update["once"], true);
    assert_eq!(update["changed"], true);
    assert_eq!(update["generation"], 1);
}

struct ControlledCaller {
    owner: Service,
    list: aw_agent_core::tool::ToolBindingSnapshot,
    fingerprint: OnceLock<[u8; 32]>,
}

/// Admit each observation in the caller's Turn. Capture only the caller's own host
/// so the test can inspect original output counters without issuing a Read.
#[derive(Clone, Copy)]
struct TimelineWindow {
    limit: usize,
    bytes: usize,
}

struct NativeChildren {
    window: Arc<Mutex<TimelineWindow>>,
    runtime: Arc<JobRuntime>,
    own_host: Arc<OnceLock<Arc<JobHost>>>,
    controlled: Arc<OnceLock<ControlledCaller>>,
}
impl Tool for NativeChildren {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "native_children".into(),
            description: "List one page of children, work tree or Turn timeline".into(),
            parameters: json!({"type":"object","properties":{"ref":{"type":"string"},"scope":{"enum":["tree","turns"]},"cursor":{"type":"string"}},"required":["ref"],"additionalProperties":false}),
            effect: ToolEffect::Read,
        }
    }
    fn validate(&self, args: &Value) -> Result<()> {
        if args["ref"].is_string()
            && args.get("cursor").is_none_or(Value::is_string)
            && args
                .get("scope")
                .is_none_or(|scope| scope == "tree" || scope == "turns")
            && args.as_object().is_some_and(|o| {
                o.keys()
                    .all(|k| matches!(k.as_str(), "ref" | "cursor" | "scope"))
            })
        {
            Ok(())
        } else {
            Err(Error::Denied("expected anchor and optional cursor"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let host = self.runtime.host_for(&ctx)?;
            assert!(Arc::ptr_eq(
                self.own_host.get_or_init(|| host.clone()),
                &host
            ));
            if let Some(caller) = self.controlled.get() {
                // Check the real Dispatching Input, Session/branch, Actor and execution site.
                caller.owner.verify_model_observation(&ctx)?;
                let proof = ctx
                    .capture_peer_tool_observation(&caller.list)?
                    .expect("controlled dispatch must carry original Actor evidence");
                assert_eq!(
                    proof.writer_epoch(),
                    Some(caller.owner.bound_peer_scope().4)
                );
                let key = proof.fingerprint();
                assert_eq!(*caller.fingerprint.get_or_init(|| key), key);
            }
            let anchor = args["ref"].as_str().unwrap();
            let page = one(args["cursor"].as_str());
            let finite = anchor.starts_with("j:") || anchor.contains("/j:");
            let turn = anchor.starts_with("t:") || anchor.contains("/t:");
            let result = if args["scope"] == "turns" {
                let window = *self.window.lock().unwrap();
                let mut ctx = ctx;
                ctx.result_budget_bytes = ctx.result_budget_bytes.min(window.bytes);
                self.runtime
                    .list_agent_turns(
                        &ctx,
                        anchor,
                        JobsList {
                            limit: Some(window.limit),
                            ..page
                        },
                    )
                    .await
            } else if args["scope"] == "tree" {
                if finite {
                    self.runtime.list_finite_tree(&ctx, anchor, page).await
                } else if turn {
                    self.runtime.list_turn_tree(&ctx, anchor, page).await
                } else {
                    self.runtime.list_agent_tree(&ctx, anchor, page).await
                }
            } else if finite {
                self.runtime
                    .list_finite_children_routed(&ctx, anchor, page)
                    .await
            } else if turn {
                self.runtime
                    .list_turn_children_routed(&ctx, anchor, page)
                    .await
            } else {
                self.runtime.list_agent_children(&ctx, anchor, page).await
            };
            match result {
                Ok(output) => {
                    assert!(!output.is_error);
                    Ok(output)
                }
                Err(Error::Denied(reason)) => Ok(ToolOutput::error(reason)),
                Err(other) => Err(other),
            }
        })
    }
}

fn continued(page: &ToolOutput) -> (&str, &str) {
    assert!(!page.is_error, "{}", page.content);
    page.content
        .split_once("\nmore cursor=")
        .expect("page and continuation")
}

struct JournalAgent {
    window: Arc<Mutex<TimelineWindow>>,
    agent: Agent,
    script: Arc<Script>,
    binding: AgentBindingInfo,
    runtime: Arc<JobRuntime>,
    host: Arc<JobHost>,
    slot: Arc<aw_tools_adapter::agent_jobs::AgentJobRouterSlot>,
    jobs: Vec<String>, // original manager ids, in constructor order
    controlled: Arc<OnceLock<ControlledCaller>>,
}
impl JournalAgent {
    async fn start(
        root: &Temp,
        store: &SessionStore,
        actor: &PrincipalId,
        router: Arc<agent_jobs::Router>,
        script: Arc<Script>,
    ) -> Self {
        let mut options = LocalToolOptions::new(&root.0, ToolMode::ReadOnly);
        options.selected_tools = vec!["read".into(), "batch".into()];
        Self::start_with_options(root, store, actor, router, script, options).await
    }

    async fn start_with_options(
        root: &Temp,
        store: &SessionStore,
        actor: &PrincipalId,
        router: Arc<agent_jobs::Router>,
        script: Arc<Script>,
        options: LocalToolOptions,
    ) -> Self {
        let (session, branch) = store.create(actor, "list fixture", root.binding()).unwrap();
        let binding = store.agent_binding(actor, &session.id, &branch.id).unwrap();
        Self::start_bound(store, actor, router, script, options, binding).await
    }

    async fn start_bound(
        store: &SessionStore,
        actor: &PrincipalId,
        router: Arc<agent_jobs::Router>,
        script: Arc<Script>,
        options: LocalToolOptions,
        binding: AgentBindingInfo,
    ) -> Self {
        options.agent_jobs.replace(router).unwrap();
        let mut fixture = Self::publish_bound(store, actor, script, options, binding).await;
        // Exercise listing after all producer and payload grants are gone.
        let revoke = fixture
            .agent
            .registered_tool_names()
            .into_iter()
            .filter(|n| !matches!(n.as_str(), "native_children" | "jobs_list"));
        fixture
            .agent
            .revoke_registered_source_tools(actor, revoke, &ToolSource::trusted_host())
            .unwrap();
        fixture
    }

    async fn publish_bound(
        store: &SessionStore,
        actor: &PrincipalId,
        script: Arc<Script>,
        options: LocalToolOptions,
        binding: AgentBindingInfo,
    ) -> Self {
        let configured = configure_with_runtime(
            Agent::builder(script.clone(), AgentOptions::new("fixture", "model")).account(
                AccountDescriptor::personal("fixture", actor.clone(), "local", ["model".into()]),
                actor.clone(),
                "local",
            ),
            actor.clone(),
            &options,
        )
        .unwrap();
        let runtime = configured.job_runtime.unwrap();
        let own_host = Arc::new(OnceLock::new());
        let controlled = Arc::new(OnceLock::new());
        let window = Arc::new(Mutex::new(TimelineWindow {
            limit: 1,
            bytes: usize::MAX,
        }));
        let mut agent = configured
            .builder
            .tool(NativeChildren {
                window: window.clone(),
                runtime: runtime.clone(),
                own_host: own_host.clone(),
                controlled: controlled.clone(),
            })
            .build()
            .unwrap();
        agent
            .permit_registered_host_tool(actor.clone(), "native_children")
            .unwrap();
        let (view, journal) = store
            .activate(actor, &binding.session_id, &binding.branch_id)
            .unwrap();
        let first_local = view.session.next_turn;
        agent
            .load_history(view.history, Some(Arc::new(journal)))
            .unwrap();
        agent
            .bind_execution_owner(
                store
                    .agent_execution_binding(actor, &agent_ref(&binding))
                    .unwrap(),
            )
            .unwrap();

        script.then("native_children", json!({"ref":"."}));
        let turn = agent
            .prompt("publish finite work", pending::<()>(), |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(turn.id, first_local);
        let host = own_host.get().unwrap().clone();
        let mut jobs = Vec::new();
        let refs = script.finite.lock().unwrap().clone();
        assert_eq!(refs.len(), script.constructors.len());
        for r in refs {
            jobs.push(settled(&host, &r).await.unwrap());
        }
        Self {
            window,
            agent,
            script,
            binding,
            runtime,
            host,
            slot: options.agent_jobs,
            jobs,
            controlled,
        }
    }

    async fn children(&mut self, anchor: &str, cursor: Option<&str>) -> ToolOutput {
        let mut args = json!({"ref":anchor});
        if let Some(c) = cursor {
            args["cursor"] = json!(c);
        }
        self.observe("native_children", args).await
    }

    async fn tree(&mut self, anchor: &str, cursor: Option<&str>) -> ToolOutput {
        let mut args = json!({"ref":anchor,"scope":"tree"});
        if let Some(c) = cursor {
            args["cursor"] = json!(c);
        }
        self.observe("native_children", args).await
    }

    async fn expect_denied(&mut self, tool: &'static str, args: Value, reason: &str) {
        self.script.then(tool, args);
        let turn = self
            .agent
            .prompt(
                "check unavailable Jobs observation",
                pending::<()>(),
                |_| Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(turn.outcome, Outcome::Failed);
        assert!(
            turn.error.as_deref().is_some_and(|e| e.contains(reason)),
            "{:?}",
            turn.error
        );
    }

    async fn observe(&mut self, name: &'static str, args: Value) -> ToolOutput {
        self.script.then(name, args);
        let turn = self
            .agent
            .prompt("observe one page", pending::<()>(), |_| Ok(()))
            .await
            .unwrap();
        Self::output(name, &turn)
    }

    async fn job_snapshot(&mut self, reference: &str) -> Value {
        let output = self.observe("jobs_get", json!({"ref": reference})).await;
        assert!(!output.is_error && !output.truncated, "{}", output.content);
        let response: Value = serde_json::from_str(&output.content).unwrap();
        assert_eq!(response["status"], "snapshot");
        assert!(response["version"].as_str().is_some_and(|v| !v.is_empty()));
        response["value"].clone()
    }

    fn attach_owner(&self, store: &SessionStore) -> Service {
        Service::attach_for_agent(
            store.clone(),
            &self.binding.session_id,
            &self.binding.branch_id,
            &self.agent,
        )
        .unwrap()
    }

    async fn controlled_page(&mut self, name: &'static str, args: Value) -> ToolOutput {
        let owner = &self.controlled.get().unwrap().owner;
        self.script.then(name, args);
        let accepted = owner
            .submit_bound_text(&self.agent, "observe one controlled page")
            .unwrap();
        let turn = owner
            .run_once(&mut self.agent, |_| Ok(()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(turn.id, accepted.admission.turn_id);
        assert_eq!(
            owner.fact(&accepted.admission.request_id).unwrap().state,
            aw_store::InputAdmissionState::Settled
        );
        Self::output(name, &turn)
    }

    fn output(name: &str, turn: &Turn) -> ToolOutput {
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        let [record] = turn.tool_records.as_slice() else {
            panic!("expected one observation")
        };
        assert_eq!(record.call.name, name);
        assert_eq!(record.effect, ToolEffect::Read);
        let output = record.output.clone().unwrap();
        assert_eq!(
            record.status,
            if output.is_error {
                ToolStatus::Failed
            } else {
                ToolStatus::Succeeded
            }
        );
        assert!(!output.truncated && !output.content.contains("private payload"));
        output
    }

    fn flat_job(&self, job: usize) -> String {
        self.host
            .job_ref(&self.jobs[job], None)
            .unwrap()
            .to_string()
    }

    fn listed_job(&self, row: &str, job: usize) -> String {
        assert_eq!(row.lines().count(), 1, "{row}");
        let (status, provenance) = row.split_once(" provenance=").expect("finite Job status");
        let displayed = status.split_whitespace().next().unwrap();
        assert_eq!(displayed, self.flat_job(job));
        let provenance: Value = serde_json::from_str(provenance).unwrap();
        let canonical = agent_ref(&self.binding);
        assert_eq!(provenance["agent"], canonical);
        assert_eq!(provenance["actor"], self.agent.actor().as_str());
        assert_eq!(provenance["turn"], 1);
        assert_eq!(
            provenance["job"],
            format!("{canonical}/t:1/j:{}", self.jobs[job])
        );
        provenance["job"].as_str().unwrap().to_owned()
    }

    fn assert_node(&self, row: &str, graph: &str, job: usize, n: usize) {
        let id = &self.jobs[job];
        let original = self.host.manager().exposed_node_status(id, n).unwrap();
        let aw_tools::filesystem::job::NodeState::Terminal { status, .. } = original.state else {
            panic!("original Node did not settle")
        };
        assert_eq!(
            row,
            format!(
                "{graph}/n:{n} {} settled rev={} outcome={}",
                original.tool.name(),
                original.revision,
                status.primary.as_str()
            )
        );
    }
}

#[tokio::test]
async fn journaled_local_tree_pages_in_canonical_ref_order_across_native_and_wire() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let graph = json!({"background":true,"ops":vec![json!(["read",{"path":"payload.txt"}]);10]});
    let script = Script::with_calls(vec![("batch", graph)]);
    let mut local = JournalAgent::start(&root, &store, &actor, router, script).await;
    let graph = local.flat_job(0);
    let first = local.tree(&graph, None).await;
    let (row, after_one) = continued(&first);
    local.assert_node(row, &graph, 0, 1);
    let middle = local
        .observe(
            "jobs_list",
            json!({"ref":graph,"scope":"tree","limit":8,"cursor":after_one}),
        )
        .await;
    let (rows, after_eight) = continued(&middle);
    let mut rows = rows.lines();
    for n in [10, 2, 3, 4, 5, 6, 7, 8] {
        local.assert_node(rows.next().unwrap(), &graph, 0, n);
    }
    assert!(rows.next().is_none());
    let last = local.tree(&graph, Some(after_eight)).await;
    local.assert_node(&last.content, &graph, 0, 9);
    let page = local.tree(".", None).await;
    let (job, agent_cursor) = continued(&page);
    local.listed_job(job, 0);
    let nodes = local
        .observe(
            "jobs_list",
            json!({"scope":"tree","limit":10,"cursor":agent_cursor}),
        )
        .await;
    let mut rows = nodes.content.lines();
    for n in [1, 10, 2, 3, 4, 5, 6, 7, 8, 9] {
        local.assert_node(rows.next().unwrap(), &graph, 0, n);
    }
    assert!(rows.next().is_none());
    assert!(local.tree(".", Some(after_one)).await.is_error);
    assert!(local.tree(&graph, Some(agent_cursor)).await.is_error);
    assert_no_output_credit(&local.host, &local.jobs[0]);
}

#[tokio::test]
async fn journaled_agent_tree_descends_registered_child_then_returns_to_parent_graph() {
    let parent_root = Temp::payload();
    let child_root = Temp::payload();
    std::fs::write(child_root.0.join("binary.dat"), [0xff]).unwrap();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut parent = JournalAgent::start(
        &parent_root,
        &store,
        &actor,
        router.clone(),
        Script::new(1, "payload.txt"),
    )
    .await;
    let parent_ref = agent_ref(&parent.binding);
    let parent_graph = parent.flat_job(0);
    let identity = parent.agent.default_identity().unwrap();
    let mut delegated = None;
    let turn = parent
        .agent
        .prompt("delegate a read-only child", pending::<()>(), |event| {
            if let AgentEvent::Started { turn_id, .. } = event {
                delegated = Some(delegate(
                    &store,
                    &parent.binding,
                    *turn_id,
                    &identity,
                    Some((&parent_root, &child_root)),
                )?);
            }
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed);
    let binding = delegated.unwrap();
    let child_ref = agent_ref(&binding);

    // Child admitted after the parent's Graph. Take the cut before its own Job publishes.
    let before = parent.tree(".", None).await;
    let (row, before_publication) = continued(&before);
    assert!(
        row.starts_with(&format!("{child_ref} agent open rev=")),
        "{row}"
    );
    let session = store.session(&actor, &binding.session_id).unwrap();
    assert_eq!(session.binding.tool_root, child_root.0);
    let mut options = LocalToolOptions::new(&session.binding.tool_root, ToolMode::ReadOnly);
    options.selected_tools = vec!["read".into(), "batch".into()];
    let mut child = JournalAgent::start_bound(
        &store,
        &actor,
        router.clone(),
        Script::new(1, "binary.dat"),
        options,
        binding,
    )
    .await;
    assert_eq!(identity, child.agent.default_identity().unwrap());
    assert!(!Arc::ptr_eq(&parent.host, &child.host));
    let owner = child.attach_owner(&store);
    router
        .register_live_owner_with_jobs(
            &child_ref,
            owner.clone(),
            None,
            child.agent.tool_binding_authority(),
            Some(&child.runtime),
        )
        .unwrap();
    child
        .agent
        .revoke_registered_source_tool(&actor, "jobs_list", &ToolSource::trusted_host())
        .unwrap();

    let old = parent.tree(&parent_ref, Some(before_publication)).await;
    parent.listed_job(continued(&old).0, 0);
    let fresh = parent
        .observe("jobs_list", json!({"scope":"tree","limit":2}))
        .await;
    let (rows, inside_child) = continued(&fresh);
    let (child_row, child_job) = rows.split_once('\n').unwrap();
    assert!(
        child_row.starts_with(&format!("{child_ref} agent open rev=")),
        "{child_row}"
    );
    let child_graph = child.listed_job(child_job, 0);

    // Resume inside the child's Graph, then return to the parent's older Graph.
    // Exact rows exclude Turns, the selected Agent itself, and duplicate parents.
    let step = parent.tree(&parent_ref, Some(inside_child)).await;
    let (first_node, after_node) = continued(&step);
    child.assert_node(first_node, &child_graph, 0, 1);
    let rest = parent
        .observe(
            "jobs_list",
            json!({"ref":parent_ref,"scope":"tree","cursor":after_node,"limit":8}),
        )
        .await;
    let mut rows = rest.content.lines();
    let second = rows.next().unwrap();
    child.assert_node(second, &child_graph, 0, 2);
    assert!(second.ends_with("outcome=fail"));
    parent.listed_job(rows.next().unwrap(), 0);
    for n in 1..=2 {
        parent.assert_node(rows.next().unwrap(), &parent_graph, 0, n);
    }
    assert!(rows.next().is_none());

    // Matching rows or owner do not make other traversals interchangeable.
    let children = parent.children(".", None).await;
    let turn = parent.tree("t:1", None).await;
    let graph = parent.tree(&parent_graph, None).await;
    for other in [&children, &turn, &graph] {
        assert!(parent.tree(".", Some(continued(other).1)).await.is_error);
    }
    assert!(parent.children(".", Some(inside_child)).await.is_error);
    for wrong in [&child_ref, &child_graph, "t:1"] {
        assert!(parent.tree(wrong, Some(inside_child)).await.is_error);
    }

    // The live parent cannot substitute its successful Node 2 for the retired child route.
    assert!(router.clear_live_owner_if(&child_ref, &owner).unwrap());
    assert!(parent.tree(".", Some(after_node)).await.is_error);
    assert_eq!(
        store
            .read_branch_view(&actor, &child.binding.session_id, &child.binding.branch_id)
            .unwrap()
            .history
            .turns
            .len(),
        1
    );
    for agent in [&parent, &child] {
        assert_no_output_credit(&agent.host, &agent.jobs[0]);
    }

    // Parent shorthand resolves the stored delegation even without a live child route.
    child
        .agent
        .permit_registered_host_tool(actor.clone(), "jobs_get")
        .unwrap();
    let status = child.job_snapshot("^").await;
    assert_eq!(status["kind"], "agent");
    assert_eq!(status["agent"]["agent_ref"], parent_ref);

    // A history fork has its own Agent ref even in the delegated child's Session.
    let fork = store
        .fork(&actor, &session.id, "history-only", &session.root_node)
        .unwrap();
    let fork_ref = agent_ref(&store.agent_binding(&actor, &session.id, &fork.id).unwrap());
    let resolve_parent = |viewer: &PrincipalId, current: &str| {
        let current = aw_tools::execution_ref::ExecutionRef::parse(current)
            .unwrap()
            .resolve(None, None)
            .unwrap();
        agent_jobs::resolve_agent_reference(&store, viewer, current.agent_ref(), "^")
            .map(|r| r.canonical())
    };
    assert!(matches!(
        resolve_parent(&actor, &fork_ref),
        Err(Error::Denied(_))
    ));
    let viewer = PrincipalId::new("view-child-only").unwrap();
    let share = |binding: &AgentBindingInfo| {
        let rev = store.agent_get(&actor, &agent_ref(binding)).unwrap().rev;
        store
            .set_agent_collaboration_access(
                &actor,
                &binding.session_id,
                &binding.branch_id,
                &viewer,
                aw_store::SessionParticipationPermissions::VIEW_ONLY,
                rev,
            )
            .unwrap();
    };
    share(&child.binding);
    assert!(store
        .agent_get(&viewer, &child_ref)
        .unwrap()
        .parent_agent_ref
        .is_none());
    assert!(matches!(
        resolve_parent(&viewer, &child_ref),
        Err(Error::Denied(_))
    ));
    share(&parent.binding);
    assert_eq!(resolve_parent(&viewer, &child_ref).unwrap(), parent_ref);
}

#[tokio::test]
async fn journaled_local_turn_tree_resumes_inside_graph_then_visits_next_job() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut local = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(2, "payload.txt"),
    )
    .await;
    let turn = format!("{}/t:1", agent_ref(&local.binding));
    let newer = local.flat_job(1);
    let older = local.flat_job(0);

    let first = local.tree("t:1", None).await;
    let (row, root_cursor) = continued(&first);
    local.listed_job(row, 1);
    let node = local
        .observe(
            "jobs_list",
            json!({"ref":turn,"scope":"tree","limit":1,"cursor":root_cursor}),
        )
        .await;
    let (row, inside) = continued(&node);
    local.assert_node(row, &newer, 1, 1);
    let node = local.tree("t:1", Some(inside)).await;
    let (row, end_of_graph) = continued(&node);
    local.assert_node(row, &newer, 1, 2);
    let rest = local
        .observe(
            "jobs_list",
            json!({"ref":turn,"scope":"tree","limit":3,"cursor":end_of_graph}),
        )
        .await;
    let mut rows = rest.content.lines();
    local.listed_job(rows.next().unwrap(), 0);
    for n in 1..=2 {
        local.assert_node(rows.next().unwrap(), &older, 0, n);
    }
    assert!(rows.next().is_none());

    let children = local.children(&turn, None).await;
    let finite_tree = local.tree(&newer, None).await;
    let node_children = local.children(&newer, None).await;
    for wrong in [&children, &finite_tree, &node_children] {
        assert!(local.tree(&turn, Some(continued(wrong).1)).await.is_error);
    }
    assert!(local.children(&turn, Some(root_cursor)).await.is_error);
    assert!(local.tree(&newer, Some(inside)).await.is_error);
    assert!(local.children(&newer, Some(inside)).await.is_error);
    assert_eq!(local.tree("t:2", None).await, ToolOutput::text(""));
    assert!(local.tree("t:2", Some(inside)).await.is_error);

    // Same principal, filesystem root and Turn number, but a separate exposure
    // Store. A live manager and real local Graph there are not a routing grant.
    let other = SessionStore::in_memory().unwrap();
    let other_router = Arc::new(agent_jobs::Router::new(other.clone(), actor.clone(), 8).unwrap());
    let mut peer = JournalAgent::start(
        &root,
        &other,
        &actor,
        other_router,
        Script::new(1, "payload.txt"),
    )
    .await;
    let peer_ref = agent_ref(&peer.binding);
    let peer_turn = format!("{peer_ref}/t:1");
    let page = peer.tree(&peer_turn, None).await;
    let (peer_row, peer_cursor) = continued(&page);
    peer.listed_job(peer_row, 0);
    assert!(matches!(
        router.register_live_owner_with_jobs(
            &peer_ref,
            peer.attach_owner(&other),
            None,
            peer.agent.tool_binding_authority(),
            Some(&peer.runtime),
        ),
        Err(Error::Denied("live Agent Service belongs to another Store"))
    ));
    assert!(local.tree(&peer_turn, None).await.is_error);
    assert!(local.tree("t:1", Some(peer_cursor)).await.is_error);
    assert!(peer.tree("t:1", Some(root_cursor)).await.is_error);
    let page = peer.tree(&peer_turn, Some(peer_cursor)).await;
    peer.assert_node(continued(&page).0, &peer.flat_job(0), 0, 1);
    assert_no_output_credit(&peer.host, &peer.jobs[0]);
    for id in &local.jobs {
        assert_no_output_credit(&local.host, id);
    }

    // Expiry by the original manager prunes only the rest of this Graph.
    let agent_children = local.children(".", None).await;
    local
        .host
        .manager()
        .expire_terminal(&local.jobs[1])
        .unwrap();
    assert_eq!(
        local
            .observe(
                "jobs_list",
                json!({"ref":turn,"scope":"tree","limit":4,"cursor":inside}),
            )
            .await,
        rest
    );

    // Reopening the same Session/branch with an empty manager cannot
    // turn the older, still retained publication into a retired row.
    let scope = InvocationScope {
        session_id: local.binding.session_id.clone(),
        branch_id: local.binding.branch_id.clone(),
    };
    local.runtime.replace_scope(Some(&scope), None).unwrap();
    local.runtime.replace_scope(None, Some(&scope)).unwrap();
    for (anchor, page, reason) in [
        (turn.as_str(), &children, "Turn child anchor unavailable"),
        (".", &agent_children, "Agent child anchor unavailable"),
    ] {
        local
            .expect_denied(
                "jobs_list",
                json!({"ref":anchor,"scope":"children","cursor":continued(page).1}),
                reason,
            )
            .await;
    }
    assert_no_output_credit(&local.host, &local.jobs[0]);
}

#[cfg(unix)]
#[tokio::test]
async fn journaled_process_tree_is_empty_without_reading_streams() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut options = LocalToolOptions::new(&root.0, ToolMode::Trusted);
    options.bash = std::env::var_os("AW_BASH")
        .map(PathBuf::from)
        .or_else(|| option_env!("AW_DEFAULT_BASH").map(PathBuf::from))
        .or_else(|| {
            [
                "/bin/bash",
                "/usr/bin/bash",
                "/run/current-system/sw/bin/bash",
            ]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
        });
    options.selected_tools = vec!["bash".into()];
    let script = Script::with_calls(vec![(
        "bash",
        json!({"command":"printf stdout; printf stderr >&2","background":true}),
    )]);
    let mut local =
        JournalAgent::start_with_options(&root, &store, &actor, router, script, options).await;
    let process = local.flat_job(0);
    assert_eq!(local.tree(&process, None).await, ToolOutput::text(""));
    assert_eq!(
        local
            .observe("jobs_list", json!({"ref":process,"scope":"tree","limit":1}))
            .await,
        ToolOutput::text("")
    );
    // The enclosing Turn includes the Process row, never a synthetic Node.
    let tree = local.tree("t:1", None).await;
    local.listed_job(&tree.content, 0);
    for stream in [
        OutputStream::Result,
        OutputStream::Stdout,
        OutputStream::Stderr,
    ] {
        assert_stream_untouched(&local.host, &local.jobs[0], 1, stream);
    }
}

#[tokio::test]
async fn jobs_get_observes_a_settled_turn_during_the_next_prompt() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut caller =
        JournalAgent::start(&root, &store, &actor, router, Script::new(0, "payload.txt")).await;
    caller
        .agent
        .permit_registered_host_tool(actor, "jobs_get")
        .unwrap();
    let agent = agent_ref(&caller.binding);
    // The first Turn completed. The second requests the absent parent of a root Agent.
    caller
        .expect_denied("jobs_get", json!({"ref":"^"}), "unavailable parent/context")
        .await;
    for (turn, expected) in [(1, "completed"), (2, "failed")] {
        let reference = format!("{agent}/t:{turn}");
        let status = caller.job_snapshot(&reference).await;
        assert_eq!(status["kind"], "turn");
        assert_eq!(status["job"]["execution_ref"], reference);
        assert_eq!(status["activity"]["state"], "settled");
        assert_eq!(status["activity"]["outcome"], expected);
        assert!(status["job"]["observation"].get("result").is_none());
    }

    // A later prompt advances the owning Agent, not the settled Turn.
    let snapshot = caller.job_snapshot(".").await;
    let rev: u64 = snapshot["agent"]["revision"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let status = caller
        .observe("jobs_get", json!({"ref":"t:1","rev":rev,"wait_ms":1000}))
        .await;
    let current = status
        .content
        .strip_prefix(&format!("{agent}/t:1 turn settled rev="))
        .and_then(|row| row.split_once(" outcome=ok"))
        .unwrap()
        .0
        .parse::<u64>()
        .unwrap();
    assert!(current > rev);
}

#[tokio::test]
async fn authored_native_history_read_preserves_redacted_causal_identity() {
    struct HistorySummary(OnceLock<Arc<AuthoredReadScope>>);
    impl Tool for HistorySummary {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "history_summary".into(),
                description: "Count tool receipts for a settled Agent Turn".into(),
                parameters: json!({"type":"object","properties":{"ref":{"type":"string"}},
                    "required":["ref"],"additionalProperties":false}),
                effect: ToolEffect::Read,
            }
        }
        fn validate(&self, arguments: &Value) -> Result<()> {
            if arguments.as_object().is_some_and(|obj| obj.len() == 1)
                && arguments["ref"].as_str().is_some_and(|r| !r.is_empty())
            {
                Ok(())
            } else {
                Err(Error::Denied("expected a settled Turn reference"))
            }
        }
        fn authored_read_scope(&self) -> Option<Arc<AuthoredReadScope>> {
            self.0.get().cloned()
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async { Err(Error::Denied("scoped history Read required")) })
        }
        fn execute_with_read<'a>(
            &'a self,
            _: ToolContext,
            arguments: &'a Value,
            port: &'a mut NativeReadPort<'_>,
        ) -> ToolFuture<'a> {
            Box::pin(async move {
                let reference = arguments["ref"]
                    .as_str()
                    .ok_or(Error::Denied("expected a settled Turn reference"))?;
                let receipt = port
                    .call_typed(JobsHistoryRead::new(reference, HistoryView::ToolCalls))
                    .await?;
                let output = receipt
                    .output
                    .as_ref()
                    .ok_or(Error::Protocol("history receipt missing output"))?;
                if output.is_error || output.truncated || output.content.contains("more cursor=") {
                    return Err(Error::Denied("complete Tool history unavailable"));
                }
                let count = output.content.lines().count();
                assert_eq!(
                    port.targets().collect::<Vec<_>>(),
                    ["jobs_read", "jobs_get"]
                );
                let request = aw_tools_adapter::JobsGet::new(reference);
                let status = port.call_typed(request).await?;
                let snapshot = status
                    .output
                    .as_ref()
                    .filter(|output| !output.is_error && !output.truncated)
                    .and_then(|output| serde_json::from_str::<Value>(&output.content).ok());
                if !snapshot.is_some_and(|response| {
                    response["status"] == "snapshot"
                        && response["value"]["kind"] == "turn"
                        && response["value"]["job"]["execution_ref"] == reference
                        && response["value"]["activity"]["state"] == "settled"
                }) {
                    return Err(Error::Denied("expected settled Turn"));
                }
                assert!(matches!(
                    port.call_typed(request).await,
                    Err(Error::Denied(
                        "authored Read scope exhausted or interrupted"
                    ))
                ));
                Ok(ToolOutput::text(format!("{count} tool receipts")))
            })
        }
    }

    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut target = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(0, "payload.txt"),
    )
    .await;
    target
        .agent
        .permit_registered_host_tool(actor.clone(), "read")
        .unwrap();
    target
        .script
        .then("read", json!({"path":"payload.txt","numbered":false}));
    let seed = target
        .agent
        .prompt("seed history", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(seed.outcome, Outcome::Completed, "{:?}", seed.error);
    assert!(seed.tool_records[0]
        .output
        .as_ref()
        .unwrap()
        .content
        .contains("private payload"));
    let target_turn = format!("{}/t:{}", agent_ref(&target.binding), seed.id);

    // Public host composition and the original jobs_read registration. No
    // fixture leaf, substitute JobRuntime or default authored consumer.
    let script = Script::with_calls(Vec::new());
    let mut options = LocalToolOptions::new(&root.0, ToolMode::ReadOnly);
    options.selected_tools = vec![
        "read".into(),
        "batch".into(),
        "jobs_read".into(),
        "jobs_get".into(),
    ];
    options.agent_jobs.replace(router).unwrap();
    let configured = aw_host::LocalHost::new(actor.clone(), &options)
        .configure_with_runtime(
            Agent::builder(script.clone(), AgentOptions::new("fixture", "model")).account(
                AccountDescriptor::personal("fixture", actor.clone(), "local", ["model".into()]),
                actor.clone(),
                "local",
            ),
        )
        .unwrap();
    let mut agent = configured.builder.build().unwrap();
    let summary = Arc::new(HistorySummary(OnceLock::new()));
    // Composition requires the finite constructor; execution does not.
    let unneeded = agent
        .registered_tool_names()
        .into_iter()
        .filter(|name| !matches!(name.as_str(), "jobs_read" | "jobs_get"));
    agent
        .revoke_registered_source_tools(&actor, unneeded, &ToolSource::trusted_host())
        .unwrap();
    agent.register_host_tool(summary.clone()).unwrap();
    let authority = agent.tool_binding_authority();
    for (targets, limit) in [
        (&["jobs_read", "jobs_read"][..], 2),
        (&["jobs_read", "history_summary"][..], 2),
        (&["jobs_read", "batch"][..], 2),
        (&["jobs_read"][..], 0),
    ] {
        assert!(authority
            .authorize_authored_reads("history_summary", targets, limit)
            .is_err());
    }
    assert!(summary
        .0
        .set(
            authority
                .authorize_authored_reads("history_summary", &["jobs_read", "jobs_get"], 2)
                .unwrap()
        )
        .is_ok());
    let (session, branch) = store
        .create(&actor, "summary Agent", root.binding())
        .unwrap();
    let binding = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let (view, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(
            store
                .agent_execution_binding(&actor, &agent_ref(&binding))
                .unwrap(),
        )
        .unwrap();
    let owner = Service::attach_for_agent(store.clone(), &session.id, &branch.id, &agent).unwrap();
    script.then("history_summary", json!({"ref":target_turn}));
    let accepted = owner
        .submit_bound_text(&agent, "summarize history")
        .unwrap();
    let turn = owner
        .run_once(&mut agent, |_| Ok(()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.id, accepted.admission.turn_id);
    assert_eq!(
        owner.fact(&accepted.admission.request_id).unwrap().state,
        aw_store::InputAdmissionState::Settled
    );
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    let [parent, child, status] = turn.tool_records.as_slice() else {
        panic!("expected parent and two authored children");
    };
    assert_eq!(parent.call.name, "history_summary");
    assert_eq!(
        parent.output.as_ref().unwrap(),
        &ToolOutput::text("1 tool receipts")
    );
    assert_eq!(child.call.name, "jobs_read");
    assert_eq!(
        child.call.arguments,
        json!({"ref": target_turn, "view": "tool_calls"})
    );
    assert_eq!(child.status, ToolStatus::Succeeded);
    assert_eq!(status.call.name, "jobs_get");
    assert_eq!(status.call.arguments, json!({"ref": target_turn}));
    assert_eq!(status.status, ToolStatus::Succeeded);
    assert_ne!(child.call.id, status.call.id);
    assert_eq!(child.authored, status.authored);
    let seed_row: Value = serde_json::from_str(&child.output.as_ref().unwrap().content).unwrap();
    assert_eq!(seed_row["id"], seed.tool_records[0].call.id);
    assert_eq!(seed_row["tool"], "read");
    assert_eq!(seed_row["arguments_redacted"], true);
    assert!(seed_row.get("authored_parent_call_id").is_none());
    assert!(!child
        .output
        .as_ref()
        .unwrap()
        .content
        .contains("private payload"));
    assert!(!child
        .output
        .as_ref()
        .unwrap()
        .content
        .contains("payload.txt"));
    assert_eq!(
        child.authored.as_ref().unwrap().parent_call_id,
        parent.call.id
    );
    assert_eq!(
        child.authored.as_ref().unwrap().source,
        ToolSourceEvidence::from_source(&ToolSource::trusted_host())
    );
    assert_eq!(
        turn.context_messages
            .iter()
            .filter(|m| m.role == Role::Tool)
            .count(),
        1
    );
    assert_eq!(
        turn.context_messages
            .iter()
            .find(|m| m.role == Role::Tool)
            .unwrap()
            .tool_call_id
            .as_deref(),
        Some(parent.call.id.as_str())
    );

    let restored = store
        .read_agent_branch_view(&actor, &session.id, &branch.id)
        .unwrap();
    assert_eq!(
        restored.history.turns.last().unwrap().tool_records,
        turn.tool_records
    );
    target
        .agent
        .permit_registered_host_tool(actor.clone(), "jobs_read")
        .unwrap();
    let summary_turn = format!("{}/t:{}", agent_ref(&binding), turn.id);
    let page = target
        .observe(
            "jobs_read",
            json!({"ref":summary_turn, "view":"tool_calls"}),
        )
        .await;
    let rows: Vec<Value> = page
        .content
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 3);
    let provenance = &rows[0]["provenance"];
    assert_eq!(
        rows[0],
        json!({"turn":turn.id,"kind":"tool_call","id":parent.call.id,
        "tool":parent.call.name,"status":"succeeded","provenance":provenance,"arguments_redacted":true})
    );
    assert_eq!(
        rows[1],
        json!({"turn":turn.id,"kind":"tool_call","id":child.call.id,
        "tool":child.call.name,"status":"succeeded","provenance":provenance,"arguments_redacted":true,
        "authored_parent_call_id":parent.call.id})
    );
    assert_eq!(
        rows[2],
        json!({"turn":turn.id,"kind":"tool_call","id":status.call.id,
        "tool":status.call.name,"status":"succeeded","provenance":provenance,"arguments_redacted":true,
        "authored_parent_call_id":parent.call.id})
    );
    let filtered = target
        .observe(
            "jobs_read",
            json!({"ref":summary_turn,
        "filter":{"tool_calls":true,"tools":["jobs_read"]}}),
        )
        .await;
    assert_eq!(
        serde_json::from_str::<Value>(&filtered.content).unwrap(),
        rows[1]
    );

    let excluded = target
        .observe(
            "jobs_read",
            json!({"ref":summary_turn, "filter":{"tool_calls":true,"tools":["jobs_read"],
                "exclude":true,"result":true,"messages":true}}),
        )
        .await;
    let remaining: Vec<Value> = excluded
        .content
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(remaining, [rows[0].clone(), rows[2].clone()]);

    // Resume the same Agent's message projection at the cursor emitted by the Tool.
    let summary_agent = agent_ref(&binding);
    let messages = |cursor| {
        JobsHistoryRead {
            reference: &summary_agent,
            view: HistoryView::Messages,
            cursor,
            limit: Some(1),
        }
        .into_arguments()
        .unwrap()
    };
    let first = target.observe("jobs_read", messages(None)).await;
    let (row, cursor) = continued(&first);
    assert_eq!(serde_json::from_str::<Value>(row).unwrap()["role"], "user");
    let last = target.observe("jobs_read", messages(Some(cursor))).await;
    assert_eq!(
        serde_json::from_str::<Value>(&last.content).unwrap()["role"],
        "assistant"
    );

    // Byte addressing and Base64 describe retained streams, not history rows.
    for args in [
        json!({"ref":summary_turn, "view":"tool_calls", "offset":1}),
        json!({"ref":summary_agent, "encoding":"base64"}),
    ] {
        target
            .expect_denied("jobs_read", args, "require finite Job output")
            .await;
    }

    // Captured second registration is not a current grant. First sibling's
    // completed factual receipt must survive the second leaf's refusal.
    agent
        .revoke_registered_source_tool(&actor, "jobs_get", &ToolSource::trusted_host())
        .unwrap();
    script.then("history_summary", json!({"ref":target_turn}));
    let denied = agent
        .prompt("revoked child grant", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(denied.outcome, Outcome::Failed);
    let [parent, first] = denied.tool_records.as_slice() else {
        panic!("expected original parent and only the first sibling");
    };
    assert!(parent.authored.is_none());
    assert_eq!(first.call.name, "jobs_read");
    assert_eq!(first.status, ToolStatus::Succeeded);
    assert_eq!(
        first.authored.as_ref().unwrap().parent_call_id,
        parent.call.id
    );
}

#[cfg(unix)]
#[tokio::test]
async fn jobs_status_attributes_queued_inputs_to_their_branch_and_turn() {
    use aw_store::{
        ActorQueueRequest, ObservationOutcome, ObservationValue, QueueState, QueueTarget,
        SnapshotContent,
    };
    let root = Temp::payload();
    let state = Temp::empty();
    let store = SessionStore::open(&state.0.join("store")).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut caller =
        JournalAgent::start(&root, &store, &actor, router, Script::new(0, "payload.txt")).await;
    caller
        .agent
        .permit_registered_host_tool(actor.clone(), "jobs_get")
        .unwrap();

    let (s, main) = store.create(&actor, "target", root.binding()).unwrap();
    let sibling = store.fork(&actor, &s.id, "sibling", &s.root_node).unwrap();
    let canonical = |branch: &str| agent_ref(&store.agent_binding(&actor, &s.id, branch).unwrap());
    let main_ref = canonical(&main.id);
    let sibling_ref = canonical(&sibling.id);
    let turn_ref = format!("{main_ref}/t:{}", s.next_turn);
    let epoch = store
        .workspace_writer(&actor, None, &s.workspace_id)
        .unwrap()
        .writer_epoch;
    let enqueue = |branch: &str, id: &str, target| {
        store
            .actor_queue_enqueue_minted(
                &actor,
                ActorQueueRequest {
                    session_id: s.id.clone(),
                    branch_id: branch.into(),
                    request_id: id.into(),
                    recipient_site: "local".into(),
                    sender: "fixture".into(),
                    target,
                    writer_epoch: epoch,
                    message_id: 0,
                    priority: 0,
                },
                "private payload",
            )
            .unwrap()
    };

    enqueue(&sibling.id, "sibling-auto", QueueTarget::Auto);
    let roots = caller.observe("jobs_list", json!({})).await;
    for (agent, count) in [(&main_ref, 0), (&sibling_ref, 1)] {
        let row = roots
            .content
            .lines()
            .find(|r| r.split_whitespace().next() == Some(agent.as_str()))
            .unwrap();
        assert!(row.ends_with(&format!(" queued={count}")), "{row}");
    }
    let absent = async |caller: &mut JournalAgent| {
        let status = caller.job_snapshot(&turn_ref).await;
        assert_eq!(status["kind"], "turn");
        assert_eq!(status["job"]["execution_ref"], turn_ref);
        assert_eq!(status.get("activity"), Some(&Value::Null));
        assert_eq!(status["job"].get("observation"), Some(&Value::Null));
    };
    absent(&mut caller).await;
    enqueue(&main.id, "later-exact", QueueTarget::Exact(s.next_turn + 1));
    let status = caller.job_snapshot(&main_ref).await;
    assert_eq!(status["kind"], "agent");
    assert_eq!(status["agent"]["agent_ref"], main_ref);
    assert_eq!(status["activity"]["queued"], "1");
    assert_eq!(status["activity"]["current_turn"], s.next_turn.to_string());
    absent(&mut caller).await;
    let next_status = async |reference: &str| {
        let ObservationOutcome::Snapshot { cursor, .. } = store
            .observation_read(SnapshotContent::Status, &actor, &main_ref, reference, None)
            .unwrap()
        else {
            panic!("expected initial status");
        };
        let watch = store.observation_watch(
            SnapshotContent::Status,
            &actor,
            &main_ref,
            reference,
            &cursor,
            aw_store::MAX_OBSERVATION_WAIT_MS,
        );
        let ObservationOutcome::Snapshot { value, .. } =
            tokio::time::timeout(Duration::from_secs(3), watch)
                .await
                .expect("queue commit must wake the parked Jobs observer")
                .unwrap()
        else {
            panic!("expected changed queue status");
        };
        value
    };
    let (waiting, _) = tokio::join!(biased; next_status(&turn_ref), async {
        enqueue(&main.id, "matching-exact", QueueTarget::Exact(s.next_turn))
    });
    assert!(matches!(
        waiting,
        ObservationValue::Turn {
            observation: None,
            activity: Some(aw_control::TurnJobActivity::Waiting),
            ..
        }
    ));
    for agent in [&main_ref, &sibling_ref] {
        let turn = format!("{agent}/t:{}", s.next_turn);
        let status = caller.job_snapshot(&turn).await;
        assert_eq!(status["kind"], "turn");
        assert_eq!(status["job"]["execution_ref"], turn);
        assert_eq!(status["activity"]["state"], "waiting");
        assert_eq!(status["job"].get("observation"), Some(&Value::Null));
    }
    let queue = store.actor_queue_list(&actor, &s.id).unwrap();
    assert_eq!(queue.len(), 3);
    assert!(queue
        .iter()
        .all(|f| f.state == QueueState::Pending && f.revision == 1 && f.claim.is_none()));

    // An explicit owner claim changes the Session inspection flag, not the other branch's count.
    let claim = async {
        store
            .actor_queue_claim_next(
                &actor,
                &s.id,
                &sibling.id,
                "local",
                "fixture-receiver",
                epoch,
            )
            .unwrap()
            .unwrap()
    };
    let (blocked, claimed) = tokio::join!(biased; next_status(&main_ref), claim);
    assert!(
        matches!(blocked, ObservationValue::Agent { activity: Some(state), .. }
        if state.state == aw_control::AgentJobState::Blocked && state.queued.get() == 2)
    );
    assert_eq!(claimed.fact.state, QueueState::Claimed);
    drop(claimed);
    let status = caller.job_snapshot(&main_ref).await;
    assert_eq!(status["agent"]["agent_ref"], main_ref);
    assert_eq!(status["activity"]["state"], "blocked");
    assert_eq!(status["activity"]["queued"], "2");
    let detail = store.agent_get_with_summaries(&actor, &main_ref).unwrap();
    assert_eq!(json!(detail.work), status["activity"]);
    assert_eq!(detail.inputs.staged, 0);

    store
        .actor_queue_delete(&actor, &s.id, "matching-exact", epoch)
        .unwrap();
    absent(&mut caller).await;
    store
        .actor_queue_inspect(&actor, &s.id, "sibling-auto", epoch, "no dispatch")
        .unwrap();
    let status = caller.job_snapshot(&main_ref).await;
    assert_eq!(status["activity"]["state"], "idle");
    assert_eq!(status["activity"]["queued"], "1");
}

#[tokio::test]
async fn mixed_roots_require_the_foreign_manager_for_rows_and_continuations() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let viewer = PrincipalId::new("local").unwrap();
    let producer =
        aw_store::stable_user_principal(&store.current_user(&viewer).unwrap().user_id).unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), viewer.clone(), 8).unwrap());
    let mut caller = JournalAgent::start(
        &root,
        &store,
        &viewer,
        router.clone(),
        Script::new(1, "payload.txt"),
    )
    .await;
    let target_router = Arc::new(router.for_actor(producer.clone()));
    let mut target = JournalAgent::start(
        &root,
        &store,
        &producer,
        target_router.clone(),
        Script::new(1, "payload.txt"),
    )
    .await;
    assert!(!Arc::ptr_eq(&target.host, &caller.host));
    let canonical = agent_ref(&target.binding);
    let local = target.children(".", None).await;
    let graph = target.listed_job(&local.content, 0);
    let expected = format!("{canonical}/t:1/{}", local.content);
    let (s, b) = store
        .create(&viewer, "newest visible Agent", root.binding())
        .unwrap();
    let newest = agent_ref(&store.agent_binding(&viewer, &s.id, &b.id).unwrap());

    // The foreign Job is the lookahead at limit 1 and a returned row at limit 8.
    for limit in [1, 8] {
        caller
            .expect_denied(
                "jobs_list",
                json!({"limit":limit}),
                "mixed Job page unavailable",
            )
            .await;
    }
    target
        .agent
        .revoke_registered_source_tool(&producer, "jobs_list", &ToolSource::trusted_host())
        .unwrap();
    let authority = target.agent.tool_binding_authority();
    for name in ["jobs_list", "jobs_get", "jobs_read"] {
        assert!(authority.permitted_binding(&producer, name).is_err());
    }
    let owner = target.attach_owner(&store);
    target_router
        .register_live_owner_with_jobs(
            &canonical,
            owner.clone(),
            None,
            authority,
            Some(&target.runtime),
        )
        .unwrap();

    let first = caller.observe("jobs_list", json!({"limit":1})).await;
    let (top, cursor) = continued(&first);
    assert!(top.starts_with(&format!("{newest} agent idle ")), "{top}");
    let next = caller
        .observe("jobs_list", json!({"limit":1,"cursor":cursor}))
        .await;
    assert_eq!(continued(&next).0, expected);
    let wide = caller.observe("jobs_list", json!({"limit":8})).await;
    let refs: Vec<_> = wide
        .content
        .lines()
        .map(|row| row.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(
        refs,
        [
            &newest,
            &graph,
            &canonical,
            &caller.flat_job(0),
            &agent_ref(&caller.binding)
        ]
    );
    for a in [&caller, &target] {
        assert_no_output_credit(&a.host, &a.jobs[0]);
    }

    // Only expiry on the proven manager permits skipping this position.
    target
        .host
        .manager()
        .expire_terminal(&target.jobs[0])
        .unwrap();
    let retired = caller
        .observe("jobs_list", json!({"limit":8,"cursor":cursor}))
        .await;
    assert_eq!(retired.content.lines().count(), 3);
    assert!(retired.content.starts_with(&format!("{canonical} agent ")));
    assert!(!retired.content.contains(&graph));
    assert!(target_router
        .clear_live_owner_if(&canonical, &owner)
        .unwrap());
    caller
        .expect_denied(
            "jobs_list",
            json!({"cursor":cursor}),
            "mixed Job page unavailable",
        )
        .await;
}

#[tokio::test]
async fn admitted_native_list_pages_children_of_the_original_foreign_live_agent() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let producer =
        aw_store::stable_user_principal(&store.current_user(&actor).unwrap().user_id).unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut caller = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(1, "payload.txt"),
    )
    .await;
    let target_router = Arc::new(router.for_actor(producer.clone()));
    // Node 2 fails only on the target, at execution rather than Graph preflight.
    std::fs::write(root.0.join("binary.dat"), [0xff]).unwrap();
    let mut target = JournalAgent::start(
        &root,
        &store,
        &producer,
        target_router.clone(),
        Script::new(2, "binary.dat"),
    )
    .await;
    let canonical = agent_ref(&target.binding);
    let relative = format!("a:{}", target.binding.agent_handle);
    assert_ne!(canonical, agent_ref(&caller.binding));
    assert!(!Arc::ptr_eq(&target.host, &caller.host));
    let flat = target.flat_job(1);
    let local = target.children(&flat, None).await;
    let (row, target_cursor) = continued(&local);
    target.assert_node(row, &flat, 1, 1);

    let denied = caller.children(&canonical, None).await;
    assert!(denied.is_error);
    let owner = target.attach_owner(&store);
    let authority = target.agent.tool_binding_authority();
    let register = || {
        target_router
            .register_live_owner(&canonical, owner.clone(), authority.clone())
            .unwrap();
    };
    register();
    assert_eq!(caller.children(&relative, None).await, denied);
    let attach = || {
        target_router
            .attach_finite_list_host(&canonical, &owner, &target.runtime)
            .unwrap()
    };
    attach();
    let first = caller.children(&canonical, None).await;
    let (newer, cursor) = continued(&first);
    let graph = target.listed_job(newer, 1);
    // Still valid on the original target, but not in the caller's routed traversal.
    assert!(caller.children(&graph, Some(target_cursor)).await.is_error);
    target
        .agent
        .revoke_registered_source_tool(&producer, "jobs_list", &ToolSource::trusted_host())
        .unwrap();
    for name in ["jobs_list", "jobs_get", "jobs_read", "batch", "read"] {
        assert!(
            authority.permitted_binding(&producer, name).is_err(),
            "{name}"
        );
    }
    let resumed = caller.children(&relative, Some(cursor)).await;
    let other_graph = target.listed_job(&resumed.content, 0);
    let wire = json!({"ref":canonical,"scope":"children","limit":1,"cursor":cursor});
    assert_eq!(caller.observe("jobs_list", wire.clone()).await, resumed);

    let nodes = caller.children(&graph, None).await;
    let (row, nodes_cursor) = continued(&nodes);
    target.assert_node(row, &graph, 1, 1);
    let wire_nodes = json!({"ref":graph,"scope":"children","limit":1,"cursor":nodes_cursor});
    let last = caller.observe("jobs_list", wire_nodes.clone()).await;
    target.assert_node(&last.content, &graph, 1, 2);
    assert!(last.content.ends_with("outcome=fail"));

    let journal = store
        .read_branch_view(
            &actor,
            &caller.binding.session_id,
            &caller.binding.branch_id,
        )
        .unwrap();
    let mut turns = journal.history.turns.iter().rev();
    for (name, args, output) in [
        ("jobs_list", wire_nodes, &last),
        ("native_children", json!({"ref":graph}), &nodes),
        ("jobs_list", wire, &resumed),
        (
            "native_children",
            json!({"ref":relative,"cursor":cursor}),
            &resumed,
        ),
    ] {
        let record = &turns.next().unwrap().tool_records[0];
        assert_eq!(record.call.name, name);
        assert_eq!(record.call.arguments, args);
        assert_eq!(record.effect, ToolEffect::Read);
        assert_eq!(record.status, ToolStatus::Succeeded);
        assert_eq!(record.output.as_ref(), Some(output));
    }

    // Follow the target's exact published Graph, not the caller's successful reads.
    let tree = caller
        .observe("jobs_list", json!({"ref":graph,"scope":"tree","limit":1}))
        .await;
    let (row, tree_cursor) = continued(&tree);
    target.assert_node(row, &graph, 1, 1);
    let tree_last = caller.tree(&graph, Some(tree_cursor)).await;
    target.assert_node(&tree_last.content, &graph, 1, 2);
    assert!(tree_last.content.ends_with("outcome=fail"));
    assert!(caller.children(&graph, Some(tree_cursor)).await.is_error);
    assert!(caller.tree(&graph, Some(nodes_cursor)).await.is_error);
    assert!(caller.tree(&other_graph, Some(tree_cursor)).await.is_error);

    let own_graph = caller.flat_job(0);
    let own_nodes = caller.children(&own_graph, None).await;
    let (row, caller_cursor) = continued(&own_nodes);
    caller.assert_node(row, &own_graph, 0, 1);
    for wrong in [caller_cursor, cursor] {
        assert!(caller.children(&graph, Some(wrong)).await.is_error);
    }
    for wrong in [&other_graph, &own_graph] {
        assert!(caller.children(wrong, Some(nodes_cursor)).await.is_error);
    }

    let unavailable = caller
        .children(&format!("{canonical}/t:1/j:absent"), None)
        .await;
    assert!(unavailable.is_error);
    for wrong in [
        graph.replace("/t:1/", "/t:2/"),
        format!("{canonical}/t:1/{own_graph}"),
        flat,
    ] {
        assert_eq!(caller.children(&wrong, None).await, unavailable, "{wrong}");
    }

    // A fresh caller grant cannot resume an old observation.
    caller
        .agent
        .revoke_registered_source_tool(&actor, "jobs_list", &ToolSource::trusted_host())
        .unwrap();
    assert_eq!(caller.children(&canonical, None).await, denied);
    assert_eq!(caller.children(&graph, None).await, unavailable);
    assert!(caller.tree(&graph, None).await.is_error);
    caller
        .agent
        .permit_registered_host_tool(actor.clone(), "jobs_list")
        .unwrap();
    assert_eq!(caller.children(&canonical, Some(cursor)).await, denied);
    assert!(caller.tree(&graph, Some(tree_cursor)).await.is_error);
    let fresh = caller.children(&relative, None).await;
    let (newer, cursor) = continued(&fresh);
    assert_eq!(target.listed_job(newer, 1), graph);
    assert_eq!(
        caller.children(&graph, Some(nodes_cursor)).await,
        unavailable
    );
    let fresh_nodes = caller.children(&graph, None).await;
    let (row, nodes_cursor) = continued(&fresh_nodes);
    target.assert_node(row, &graph, 1, 1);

    // Both Agents own Turn 1. Only the target's publications belong to this anchor.
    let turn = format!("{canonical}/t:1");
    let turn_page = caller.children(&turn, None).await;
    let (row, turn_cursor) = continued(&turn_page);
    assert_eq!(target.listed_job(row, 1), graph);
    let wire_turn = json!({"ref":turn,"scope":"children","limit":1,"cursor":turn_cursor});
    let last = caller.observe("jobs_list", wire_turn).await;
    assert_eq!(target.listed_job(&last.content, 0), other_graph);
    assert_eq!(caller.children(&turn, Some(turn_cursor)).await, last);
    let own_turn = caller.children("t:1", None).await;
    caller.listed_job(&own_turn.content, 0);

    // Even without a producer grant, resume within the producer's failing
    // Graph, not the caller's successful one. Keep the cursor for route ABA.
    let page = caller
        .observe("jobs_list", json!({"ref":turn,"scope":"tree","limit":2}))
        .await;
    let (rows, inside) = continued(&page);
    let (job, node) = rows.split_once('\n').unwrap();
    assert_eq!(target.listed_job(job, 1), graph);
    target.assert_node(node, &graph, 1, 1);
    let cross = caller
        .observe(
            "jobs_list",
            json!({"ref":turn,"scope":"tree","limit":2,"cursor":inside}),
        )
        .await;
    let (rows, _) = continued(&cross);
    let (node, job) = rows.split_once('\n').unwrap();
    target.assert_node(node, &graph, 1, 2);
    assert!(node.ends_with("outcome=fail"));
    assert_eq!(target.listed_job(job, 0), other_graph);

    // Direct dispatch on the caller's alias uses only its own Read. Short and
    // full Agent refs share the cursor; identical Turn-tree rows do not.
    let page = caller.tree(&relative, None).await;
    let (job, agent_cursor) = continued(&page);
    assert_eq!(target.listed_job(job, 1), graph);
    let page = caller
        .observe(
            "jobs_list",
            json!({"ref":canonical,"scope":"tree","limit":2,"cursor":agent_cursor}),
        )
        .await;
    let (rows, _) = continued(&page);
    let (first, second) = rows.split_once('\n').unwrap();
    target.assert_node(first, &graph, 1, 1);
    target.assert_node(second, &graph, 1, 2);
    assert!(caller.tree(&turn, Some(agent_cursor)).await.is_error);
    assert!(caller.tree(&relative, Some(inside)).await.is_error);

    // Turn 2 exists on the target (its local observation) but published nothing.
    let empty = format!("{canonical}/t:2");
    assert_eq!(caller.children(&empty, None).await, ToolOutput::text(""));
    let missing = caller.children(&format!("{canonical}/t:3"), None).await;
    assert!(missing.is_error);
    let project = canonical.rsplit_once("/a:").unwrap().0;
    for wrong in [
        format!("{relative}/t:1"),
        format!("{canonical}/t:01"),
        format!("{project}/a:absent/t:1"),
    ] {
        assert!(caller.children(&wrong, None).await.is_error, "{wrong}");
    }
    for wrong in [cursor, nodes_cursor] {
        assert!(caller.children(&turn, Some(wrong)).await.is_error);
    }
    for wrong in [canonical.as_str(), &graph, &empty, "t:1"] {
        assert!(
            caller.children(wrong, Some(turn_cursor)).await.is_error,
            "{wrong}"
        );
    }

    // Keep the actual Agent, runtime and owner alive. Only its route was retired.
    assert!(target_router
        .clear_live_owner_if(&canonical, &owner)
        .unwrap());
    assert_eq!(caller.children(&relative, None).await, denied);
    assert_eq!(caller.children(&relative, Some(cursor)).await, denied);
    assert_eq!(caller.children(&graph, None).await, unavailable);
    for after in [None, Some(turn_cursor)] {
        assert_eq!(caller.children(&turn, after).await, missing);
    }
    assert!(caller.tree(&turn, Some(inside)).await.is_error);
    assert!(caller.tree(&relative, Some(agent_cursor)).await.is_error);
    register();
    attach();
    assert!(caller.tree(&canonical, Some(agent_cursor)).await.is_error);
    assert!(caller.tree(&turn, Some(inside)).await.is_error);
    let fresh_tree = caller.tree(&turn, None).await;
    assert_eq!(target.listed_job(continued(&fresh_tree).0, 1), graph);
    assert_eq!(caller.children(&canonical, Some(cursor)).await, denied);
    assert!(caller.children(&turn, Some(turn_cursor)).await.is_error);
    let replaced = caller.children(&canonical, None).await;
    assert_eq!(target.listed_job(continued(&replaced).0, 1), graph);
    assert_eq!(
        caller.children(&graph, Some(nodes_cursor)).await,
        unavailable
    );
    let current = caller.children(&graph, None).await;
    target.assert_node(continued(&current).0, &graph, 1, 1);

    // Routing a view never changes `.` or appends a Turn to the producer.
    let own = caller.children(".", None).await;
    caller.listed_job(&own.content, 0);
    assert_eq!(
        store
            .read_branch_view(
                &producer,
                &target.binding.session_id,
                &target.binding.branch_id
            )
            .unwrap()
            .history
            .turns
            .len(),
        2 // constructor Turn + explicit target-local observation above
    );
    for original in [&target, &caller] {
        for id in &original.jobs {
            assert_no_output_credit(&original.host, id);
        }
    }

    // A retained but unpublished Task, and a published but retired Task, are
    // both unavailable. Stage the hidden Job in the real manager without running it.
    let manager = target.host.manager();
    let id = &target.jobs[1];
    let hidden = "hidden-graph";
    manager
        .admit_task(
            manager.graph(id).unwrap(),
            manager.plans(id).unwrap(),
            aw_tools::filesystem::job_manager::TaskAdmission {
                id: hidden,
                task: &manager.task_binding(id).unwrap(),
                admission_sequence: 1,
                width: 1,
                exposed: false,
            },
        )
        .unwrap();
    let hidden_ref = target.host.execution_ref(hidden, None).unwrap().canonical();
    assert_eq!(caller.children(&hidden_ref, None).await, unavailable);
    manager.discard_unstarted(hidden).unwrap();
    manager.expire_terminal(id).unwrap();
    assert_eq!(caller.children(&graph, None).await, unavailable);

    // Registered old host still owns the older exposed Graph, but its runtime moved on.
    let scope = InvocationScope {
        session_id: target.binding.session_id.clone(),
        branch_id: target.binding.branch_id.clone(),
    };
    target.runtime.replace_scope(Some(&scope), None).unwrap();
    assert_eq!(caller.children(&other_graph, None).await, unavailable);
}

#[cfg(unix)]
#[path = "jobs_list/action_read.rs"]
mod action_read;

#[cfg(all(unix, feature = "client", feature = "mcp-server"))]
#[path = "support/attached_control.rs"]
mod attached_control;

#[cfg(all(unix, feature = "client", feature = "mcp-server"))]
#[path = "jobs_list/ack.rs"]
mod ack;

#[cfg(all(unix, feature = "client", feature = "mcp-server"))]
#[path = "jobs_list/copy_finite.rs"]
mod copy_finite;

#[cfg(unix)]
#[path = "jobs_list/process_reload.rs"]
mod process_reload;

#[cfg(all(unix, feature = "client", feature = "mcp-server"))]
#[path = "jobs_list/finite_control.rs"]
mod finite_control;

#[cfg(all(unix, feature = "client", feature = "mcp-server"))]
#[path = "jobs_list/send.rs"]
mod send;

#[cfg(all(unix, feature = "client", feature = "mcp-server"))]
#[path = "jobs_list/cancel.rs"]
mod cancel;

#[cfg(all(unix, feature = "client", feature = "mcp-server"))]
#[tokio::test]
async fn attached_client_and_mcp_resume_the_same_finite_turn_page() {
    use aw_control::{
        AgentRef, Call, DescribeRequest, EffectState, ErrorCode, FiniteJobKind, FiniteJobState,
        GetJobRequest, JobSnapshot, JobSnapshotValue, ListChildrenRequest, Method, Outcome,
        Request, RequestId, ResultValue, TurnChildren, TurnRef,
    };
    use aw_mcp::server::{ControlServer, ExportProfile};
    use rmcp::{ServerHandler, ServiceExt};

    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let caller = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 8).unwrap());
    let target = JournalAgent::start(
        &root,
        &store,
        &caller,
        router.clone(),
        Script::new(2, "payload.txt"),
    )
    .await;
    let target_ref = agent_ref(&target.binding);
    let owner = target.attach_owner(&store);
    let register = || {
        router
            .register_live_owner_with_jobs(
                &target_ref,
                owner.clone(),
                None,
                target.agent.tool_binding_authority(),
                Some(&target.runtime),
            )
            .unwrap()
    };
    register();

    // An attached caller can inspect a visible target from a separate Agent.
    let (session, branch) = store.create(&caller, "reader", root.binding()).unwrap();
    let origin = agent_ref(
        &store
            .agent_binding(&caller, &session.id, &branch.id)
            .unwrap(),
    );
    let project = origin.rsplit_once("/a:").unwrap().0.to_owned();
    let control = Arc::new(
        aw_host::Control::new(
            aw_host::Service::from_store(store),
            caller,
            origin.clone(),
            project,
            router.clone(),
        )
        .unwrap(),
    );
    let (mut sdk, stdio) =
        attached_control::attach(control.clone(), &AgentRef::new(origin).unwrap()).await;
    assert!(sdk
        .describe()
        .await
        .unwrap()
        .capabilities
        .supports(Method::JobsList));
    let turn = TurnRef::new(format!("{target_ref}/t:1")).unwrap();
    let request = |cursor| ListChildrenRequest {
        turn: turn.clone(),
        cursor,
        limit: 1,
    };
    // An endpoint can omit the listing port even when its shared router serves the target.
    let detached = (*control).clone().without_finite_jobs();
    let dispatch = |call| {
        let request = Request::new(RequestId::new("detached").unwrap(), call, None).unwrap();
        detached.dispatch(request).outcome
    };
    let Outcome::Result(ResultValue::SystemDescribe(description)) =
        dispatch(Call::SystemDescribe(DescribeRequest {}))
    else {
        panic!("expected detached Control description");
    };
    assert!(!description.capabilities.supports(Method::JobsList));
    assert!(matches!(
        dispatch(Call::JobsList(request(None))),
        Outcome::Error(error) if error.code == ErrorCode::Unsupported
            && error.effect_state == EffectState::NotStarted
    ));
    let inspect = ControlServer::with_profile(control.clone(), ExportProfile::Inspect).unwrap();
    assert!(inspect.get_tool("aw_jobs_list").is_some());

    let page = sdk.jobs_list(request(None)).await.unwrap();
    assert_eq!(page.children.len(), 1);
    assert_eq!(
        page.children[0].as_str(),
        format!("{turn}/j:{}", target.jobs[1])
    );
    let graph = page.children[0].clone();
    assert!(matches!(
        dispatch(Call::JobsGet(GetJobRequest::from(graph.clone()))),
        Outcome::Error(error) if error.code == ErrorCode::Unsupported
            && error.effect_state == EffectState::NotStarted
    ));
    let JobSnapshot::Snapshot {
        version,
        value: JobSnapshotValue::Finite { job },
    } = sdk.jobs_get(graph.clone()).await.unwrap()
    else {
        panic!("expected published Graph status");
    };
    assert_eq!(job.job_ref, graph);
    assert_eq!(job.kind, FiniteJobKind::Graph);
    assert_eq!(job.state, FiniteJobState::Ok);
    assert!(job.settled);
    assert_eq!((job.finished, job.total), (2, 2));
    let cursor = page.next_cursor.unwrap();

    let (client_io, server_io) = tokio::io::duplex(65536);
    let (reader, writer) = tokio::io::split(server_io);
    let serving = tokio::spawn(ControlServer::new(control).unwrap().serve(reader, writer));
    let mcp = rmcp::model::ClientConfig::new(
        Default::default(),
        rmcp::model::Implementation::new("aw-jobs-list", "1"),
    )
    .serve(client_io)
    .await
    .unwrap();
    let page: TurnChildren = serde_json::from_value(
        attached_control::mcp_call(
            mcp.peer(),
            "aw_jobs_list",
            json!({"ref":turn,"cursor":cursor,"limit":1}),
        )
        .await,
    )
    .unwrap();
    // Reserving a native control revision leaves the portable status unchanged.
    target
        .host
        .manager()
        .compare_and_bump_revision(&target.jobs[1], None)
        .unwrap();
    let unchanged: JobSnapshot = serde_json::from_value(
        attached_control::mcp_call(
            mcp.peer(),
            "aw_jobs_get",
            json!({"ref":graph, "after":version, "wait_ms":1}),
        )
        .await,
    )
    .unwrap();
    assert_eq!(
        unchanged,
        JobSnapshot::Unchanged {
            version: version.clone()
        }
    );
    assert_eq!(page.after.as_deref(), Some(cursor.as_str()));
    assert!(page.next_cursor.is_none());
    assert_eq!(page.children.len(), 1);
    assert_eq!(
        page.children[0].as_str(),
        format!("{turn}/j:{}", target.jobs[0])
    );
    for job in &target.jobs {
        assert_no_output_credit(&target.host, job);
    }

    // A replacement registration, even for the same manager, invalidates its old cursor.
    router.clear_live_owner(&target_ref).unwrap();
    assert!(sdk.jobs_list(request(None)).await.is_err());
    assert!(sdk.jobs_get(graph.clone()).await.is_err());
    register();
    assert!(sdk.jobs_list(request(Some(cursor))).await.is_err());
    let mut compare = GetJobRequest::from(graph.clone());
    compare.after = Some(version);
    assert_eq!(sdk.jobs_get(compare).await.unwrap(), JobSnapshot::Stale);

    // A retired publication still occupies a position in this page.
    target
        .host
        .manager()
        .expire_terminal(&target.jobs[1])
        .unwrap();
    assert!(sdk.jobs_get(graph).await.is_err());
    let skipped = sdk.jobs_list(request(None)).await.unwrap();
    assert!(skipped.children.is_empty());
    let remaining = sdk
        .jobs_list(request(Some(skipped.next_cursor.unwrap())))
        .await
        .unwrap();
    assert_eq!(remaining.children, page.children);
    assert!(remaining.next_cursor.is_none());
    mcp.cancel().await.unwrap();
    serving.await.unwrap().unwrap();
    drop(sdk);
    stdio.join().unwrap();
}

#[cfg(all(unix, feature = "client", feature = "mcp-server"))]
#[tokio::test]
async fn attached_stream_pages_replay_without_credit_and_recheck_producer_access() {
    use aw_control::job_contracts::payload::Stream;
    use aw_control::{
        AgentRef, JobSnapshot, JobSnapshotValue, ListChildrenRequest, Method, ReadStreamRequest,
        StreamPage, TurnRef,
    };
    use aw_mcp::server::ControlServer;
    use rmcp::ServiceExt;

    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let (session, branch) = store
        .create(&actor, "output reader", root.binding())
        .unwrap();
    let binding = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let origin = agent_ref(&binding);
    let mut tools = LocalToolOptions::new(&root.0, ToolMode::ReadOnly);
    tools.selected_tools = ["read", "batch", "jobs_list", "jobs_read"]
        .map(String::from)
        .to_vec();
    tools.agent_jobs.replace(router.clone()).unwrap();
    let mut target = JournalAgent::publish_bound(
        &store,
        &actor,
        Script::new(1, "payload.txt"),
        tools,
        binding,
    )
    .await;
    router
        .register_live_owner_with_jobs(
            &origin,
            target.attach_owner(&store),
            None,
            target.agent.tool_binding_authority(),
            Some(&target.runtime),
        )
        .unwrap();
    let control = Arc::new(
        aw_host::Control::new(
            aw_host::Service::from_store(store),
            actor.clone(),
            origin.clone(),
            origin.rsplit_once("/a:").unwrap().0.to_owned(),
            router,
        )
        .unwrap(),
    );
    let (mut sdk, stdio) =
        attached_control::attach(control.clone(), &AgentRef::new(&origin).unwrap()).await;
    assert!(sdk
        .describe()
        .await
        .unwrap()
        .capabilities
        .supports(Method::JobsRead));
    let mut children = sdk
        .jobs_list(ListChildrenRequest {
            turn: TurnRef::new(format!("{origin}/t:1")).unwrap(),
            cursor: None,
            limit: 1,
        })
        .await
        .unwrap()
        .children;
    let JobSnapshot::Snapshot {
        value: JobSnapshotValue::Finite { job },
        ..
    } = sdk.jobs_get(children.pop().unwrap()).await.unwrap()
    else {
        panic!("expected Graph");
    };
    let req = ReadStreamRequest {
        target: job.node(1).unwrap(),
        view: Stream::Result,
        offset: 0.into(),
        limit: 7,
    };
    let first = sdk.jobs_read(req.clone()).await.unwrap();
    assert_eq!(first.text, "private");
    let resume = first.next_offset.unwrap();
    let (client_io, server_io) = tokio::io::duplex(65536);
    let (reader, writer) = tokio::io::split(server_io);
    let serving = tokio::spawn(ControlServer::new(control).unwrap().serve(reader, writer));
    let mcp = rmcp::model::ClientConfig::new(
        Default::default(),
        rmcp::model::Implementation::new("stream-reader", "1"),
    )
    .serve(client_io)
    .await
    .unwrap();
    let args = |offset| json!({"ref":req.target,"view":"result","offset":offset,"limit":7});
    let replay: StreamPage = serde_json::from_value(
        attached_control::mcp_call(mcp.peer(), "aw_jobs_read", args("0".to_owned())).await,
    )
    .unwrap();
    assert_eq!(first, replay);
    let next: StreamPage = serde_json::from_value(
        attached_control::mcp_call(mcp.peer(), "aw_jobs_read", args(resume.get().to_string()))
            .await,
    )
    .unwrap();
    assert_eq!(next.offset, resume);
    assert_eq!(next.text, " payloa");
    assert_no_output_credit(&target.host, &target.jobs[0]);

    target
        .agent
        .revoke_registered_source_tool(&actor, "read", &ToolSource::trusted_host())
        .unwrap();
    assert!(sdk.jobs_read(req.clone()).await.is_err());
    target
        .agent
        .permit_registered_host_tool(actor.clone(), "read")
        .unwrap();
    assert!(sdk.jobs_read(req.clone()).await.is_err());

    // Removing the reader withdraws discovery even when status is still available.
    target
        .agent
        .revoke_registered_source_tool(&actor, "jobs_read", &ToolSource::trusted_host())
        .unwrap();
    let capabilities = sdk.describe().await.unwrap().capabilities;
    assert!(!capabilities.supports(Method::JobsRead));
    assert!(capabilities.supports(Method::JobsGet));
    assert!(sdk.jobs_read(req).await.is_err());
    assert_no_output_credit(&target.host, &target.jobs[0]);
    mcp.cancel().await.unwrap();
    serving.await.unwrap().unwrap();
    drop(sdk);
    stdio.join().unwrap();
}

#[tokio::test]
async fn controlled_foreign_graph_cursor_resumes_on_the_same_actor_across_turns() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut caller = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(1, "payload.txt"),
    )
    .await;
    let target = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(2, "payload.txt"),
    )
    .await;
    let canonical = agent_ref(&target.binding);
    let relative = format!("a:{}", target.binding.agent_handle);
    let owner = target.attach_owner(&store);
    let register = || {
        router
            .register_live_owner_with_jobs(
                &canonical,
                owner.clone(),
                None,
                target.agent.tool_binding_authority(),
                Some(&target.runtime),
            )
            .unwrap()
    };
    register();
    let controlled = ControlledCaller {
        owner: caller.attach_owner(&store),
        list: caller
            .agent
            .tool_binding_authority()
            .permitted_binding(&actor, "jobs_list")
            .unwrap(),
        fingerprint: OnceLock::new(),
    };
    assert!(caller.controlled.set(controlled).is_ok());

    let roots = caller
        .controlled_page("native_children", json!({"ref":canonical}))
        .await;
    let graph = target.listed_job(continued(&roots).0, 1);
    let agent_children =
        json!({"ref":relative, "scope":"children", "limit":1,"cursor":continued(&roots).1});
    let older = caller
        .controlled_page("jobs_list", agent_children.clone())
        .await;
    target.listed_job(&older.content, 0);
    let turn = format!("{canonical}/t:1");
    let jobs = caller
        .controlled_page("native_children", json!({"ref":turn}))
        .await;
    let (newest, after) = continued(&jobs);
    assert_eq!(target.listed_job(newest, 1), graph);
    let turn_wire = json!({"ref":turn,"scope":"children","limit":1,"cursor":after});
    let older = caller.controlled_page("jobs_list", turn_wire.clone()).await;
    target.listed_job(&older.content, 0);

    let first = caller
        .controlled_page("native_children", json!({"ref":graph}))
        .await;
    let (row, cursor) = continued(&first);
    target.assert_node(row, &graph, 1, 1);
    let wire = json!({"ref":graph,"scope":"children","limit":1,"cursor":cursor});
    let last = caller.controlled_page("jobs_list", wire.clone()).await;
    target.assert_node(&last.content, &graph, 1, 2);

    let local = caller.flat_job(0);
    let local_nodes = caller
        .controlled_page("native_children", json!({"ref":local}))
        .await;
    let (row, cursor) = continued(&local_nodes);
    caller.assert_node(row, &local, 0, 1);
    let local_children = json!({"ref":local,"scope":"children","limit":1,"cursor":cursor});
    let last = caller
        .controlled_page("jobs_list", local_children.clone())
        .await;
    caller.assert_node(&last.content, &local, 0, 2);
    let own_turn_jobs = caller
        .controlled_page("native_children", json!({"ref":"t:1"}))
        .await;
    caller.listed_job(&own_turn_jobs.content, 0);
    let local_tree = caller
        .controlled_page("native_children", json!({"ref":local,"scope":"tree"}))
        .await;
    let (row, cursor) = continued(&local_tree);
    caller.assert_node(row, &local, 0, 1);
    let local_wire = json!({"ref":local,"scope":"tree","limit":1,"cursor":cursor});
    let last = caller
        .controlled_page("jobs_list", local_wire.clone())
        .await;
    caller.assert_node(&last.content, &local, 0, 2);

    let tree = caller
        .controlled_page("native_children", json!({"ref":graph,"scope":"tree"}))
        .await;
    let (row, tree_cursor) = continued(&tree);
    target.assert_node(row, &graph, 1, 1);
    let last = caller
        .controlled_page(
            "jobs_list",
            json!({"ref":graph,"scope":"tree","limit":1,"cursor":tree_cursor}),
        )
        .await;
    target.assert_node(&last.content, &graph, 1, 2);

    // A controlled cursor remains usable inside a Graph across dispatches.
    let first = caller
        .controlled_page("native_children", json!({"ref":turn,"scope":"tree"}))
        .await;
    let (row, root_cursor) = continued(&first);
    assert_eq!(target.listed_job(row, 1), graph);
    let node = caller
        .controlled_page(
            "jobs_list",
            json!({"ref":turn,"scope":"tree","limit":1,"cursor":root_cursor}),
        )
        .await;
    let (row, inside) = continued(&node);
    target.assert_node(row, &graph, 1, 1);
    let turn_tree_wire = json!({"ref":turn,"scope":"tree","limit":1,"cursor":inside});
    let resumed = caller
        .controlled_page("jobs_list", turn_tree_wire.clone())
        .await;
    target.assert_node(continued(&resumed).0, &graph, 1, 2);

    let own_turn = caller
        .controlled_page("native_children", json!({"ref":"t:1","scope":"tree"}))
        .await;
    let (row, own_cursor) = continued(&own_turn);
    caller.listed_job(row, 0);
    for (anchor, wrong) in [("t:1", inside), (turn.as_str(), own_cursor)] {
        assert!(
            caller
                .controlled_page(
                    "native_children",
                    json!({"ref":anchor,"scope":"tree","cursor":wrong})
                )
                .await
                .is_error
        );
    }

    // The same foreign Agent is addressable by short and canonical ref. Resume
    // from a native controlled observation via the wire in a later dispatch.
    let agent_tree = caller
        .controlled_page("native_children", json!({"ref":relative,"scope":"tree"}))
        .await;
    let (row, agent_cursor) = continued(&agent_tree);
    assert_eq!(target.listed_job(row, 1), graph);
    let agent_wire = json!({"ref":canonical,"scope":"tree","limit":1,"cursor":agent_cursor});
    let node = caller
        .controlled_page("jobs_list", agent_wire.clone())
        .await;
    target.assert_node(continued(&node).0, &graph, 1, 1);

    // Same caller, writer, ToolPolicy and target route; direct dispatch has no Actor evidence.
    for (resume, reason) in [
        (agent_children, "Agent child anchor unavailable"),
        (local_children, "finite child anchor unavailable"),
        (wire, "finite child anchor unavailable"),
        (turn_wire, "Turn child anchor unavailable"),
        (turn_tree_wire, "Turn tree anchor unavailable"),
        (agent_wire, "Agent tree anchor unavailable"),
        (local_wire, "finite child anchor unavailable"),
    ] {
        caller.expect_denied("jobs_list", resume, reason).await;
    }
    // A live registration on the target's new slot cannot adopt its old publications.
    assert!(router.clear_live_owner_if(&canonical, &owner).unwrap());
    target.slot.replace(router.clone()).unwrap();
    register();
    for (anchor, after) in [
        (&graph, None),
        (&graph, Some(tree_cursor)),
        (&turn, None),
        (&turn, Some(inside)),
        (&canonical, None),
        (&relative, Some(agent_cursor)),
    ] {
        let mut args = json!({"ref":anchor,"scope":"tree"});
        if let Some(cursor) = after {
            args["cursor"] = json!(cursor);
        }
        assert!(
            caller
                .controlled_page("native_children", args)
                .await
                .is_error
        );
    }
    assert_no_output_credit(&caller.host, &caller.jobs[0]);
    for id in &target.jobs {
        assert_no_output_credit(&target.host, id);
    }
}

#[tokio::test]
async fn journaled_turn_timeline_resumes_in_both_directions_without_adopting_later_admissions() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut local =
        JournalAgent::start(&root, &store, &actor, router, Script::new(1, "payload.txt")).await;
    let canonical = agent_ref(&local.binding);
    let relative = format!("a:{}", local.binding.agent_handle);
    local.children(".", None).await; // Turn 2 already committed before first page.
    let first = local
        .observe("jobs_list", json!({"scope":"turns","limit":1}))
        .await;
    let (running, c3) = continued(&first);
    assert!(
        running.starts_with(&format!("{canonical}/t:3 turn running rev=")),
        "{running}"
    );
    assert!(!running.contains("history_fact_id") && !running.contains("provenance"));
    let second = local
        .observe(
            "native_children",
            json!({"scope":"turns","ref":relative,"cursor":c3}),
        )
        .await;
    let (row, c2) = continued(&second);
    assert!(
        row.starts_with(&format!("{canonical}/t:2 turn completed rev=")),
        "{row}"
    );
    assert!(row.contains("history_fact_id=tf1_") && row.contains(" inherited=false "));
    let last = local
        .observe(
            "jobs_list",
            json!({"scope":"turns","ref":canonical,"cursor":c2}),
        )
        .await;
    assert!(last
        .content
        .starts_with(&format!("{canonical}/t:1 turn completed rev=")));
    assert_eq!(last.content.lines().count(), 1);
    let fact = store
        .committed_turn_fact(&actor, &canonical, &format!("{canonical}/t:1"))
        .unwrap();
    assert!(last.content.contains(&fact.history_fact_id));
    let (_, raw) = last.content.split_once(" provenance=").unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(raw).unwrap(),
        json!(fact.provenance.unwrap())
    );
    assert!(local.tree(".", Some(c3)).await.is_error);
    let fresh = local
        .observe("native_children", json!({"scope":"turns","ref":"."}))
        .await;
    assert!(continued(&fresh)
        .0
        .starts_with(&format!("{canonical}/t:7 turn running ")));
    assert_no_output_credit(&local.host, &local.jobs[0]);
}

#[tokio::test]
async fn controlled_foreign_turn_timeline_binds_observer_and_registration_not_target_tool_grants() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut caller = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(1, "payload.txt"),
    )
    .await;
    let mut target = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(1, "payload.txt"),
    )
    .await;
    let canonical = agent_ref(&target.binding);
    let relative = format!("a:{}", target.binding.agent_handle);
    target.children(".", None).await;
    let owner = target.attach_owner(&store);
    let auth = target.agent.tool_binding_authority();
    target
        .agent
        .revoke_registered_source_tool(&actor, "jobs_list", &ToolSource::trusted_host())
        .unwrap();
    for name in ["jobs_list", "jobs_get", "jobs_read", "read", "batch"] {
        assert!(auth.permitted_binding(&actor, name).is_err())
    }
    let controlled = ControlledCaller {
        owner: caller.attach_owner(&store),
        list: caller
            .agent
            .tool_binding_authority()
            .permitted_binding(&actor, "jobs_list")
            .unwrap(),
        fingerprint: OnceLock::new(),
    };
    assert!(caller.controlled.set(controlled).is_ok());
    let args = json!({"scope":"turns","ref":relative});
    let denied = caller
        .controlled_page("native_children", args.clone())
        .await;
    assert_eq!(denied, ToolOutput::error("Turn timeline page unavailable"));
    let register = || {
        router
            .register_live_owner_with_jobs(
                &canonical,
                owner.clone(),
                None,
                auth.clone(),
                Some(&target.runtime),
            )
            .unwrap()
    };
    register();
    let first = caller
        .controlled_page("native_children", args.clone())
        .await;
    let (row, cursor) = continued(&first);
    assert!(row.starts_with(&format!("{canonical}/t:2 turn completed ")));
    let resume = json!({"ref":canonical,"scope":"turns","cursor":cursor,"limit":1});
    let last = caller.controlled_page("jobs_list", resume.clone()).await;
    assert!(last
        .content
        .starts_with(&format!("{canonical}/t:1 turn completed ")));
    assert!(!last.content.contains("more cursor="));
    // Direct call has the same writer and tool grant, but no Actor/Envelope.
    caller.script.then("jobs_list", resume);
    let direct = caller
        .agent
        .prompt("resume without Actor", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(direct.outcome, Outcome::Failed);
    assert!(direct
        .error
        .as_deref()
        .unwrap()
        .contains("Turn timeline page unavailable"));
    assert!(router.clear_live_owner_if(&canonical, &owner).unwrap());
    register();
    assert_eq!(
        caller
            .controlled_page(
                "native_children",
                json!({"ref":relative,"scope":"turns","cursor":cursor})
            )
            .await,
        denied
    );
    assert!(
        continued(&caller.controlled_page("native_children", args).await)
            .0
            .starts_with(&format!("{canonical}/t:2 "))
    );
    assert_no_output_credit(&target.host, &target.jobs[0]);
    assert_no_output_credit(&caller.host, &caller.jobs[0]);
}

#[tokio::test]
async fn sealed_turn_timeline_releases_destination_fact_without_source_attribution() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let viewer = PrincipalId::new("timeline-viewer").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), owner.clone(), 8).unwrap());
    let mut source = JournalAgent::start(
        &root,
        &store,
        &owner,
        router.clone(),
        Script::new(1, "payload.txt"),
    )
    .await;
    let group = store
        .create_principal_group(&owner, None, "fork readers", std::slice::from_ref(&viewer))
        .unwrap();
    let (session, b) = store
        .create_agent_from_agent_history(
            &owner,
            &source.binding.session_id,
            &source.binding.branch_id,
            "sealed",
            root.binding(),
            aw_store::AgentHistoryForkAccess::Custom(vec![aw_store::AgentCreateAccessGrant {
                principal: group.reference,
                permissions: aw_store::AgentPermissions::VIEW_ONLY,
            }]),
        )
        .unwrap();
    let target_router = Arc::new(router.for_actor(session.owner.clone()));
    let target = JournalAgent::start_bound(
        &store,
        &session.owner,
        target_router.clone(),
        Script::new(0, "payload.txt"),
        LocalToolOptions::new(&root.0, ToolMode::ReadOnly),
        store
            .agent_binding(&session.owner, &session.id, &b.id)
            .unwrap(),
    )
    .await;
    let canonical = agent_ref(&target.binding);
    let source_ref = agent_ref(&source.binding);
    let original = store
        .committed_turn_fact(&owner, &source_ref, &format!("{source_ref}/t:1"))
        .unwrap();
    target_router
        .register_live_owner_with_jobs(
            &canonical,
            target.attach_owner(&store),
            None,
            target.agent.tool_binding_authority(),
            Some(&target.runtime),
        )
        .unwrap();
    let mut caller = JournalAgent::start(
        &root,
        &store,
        &viewer,
        Arc::new(router.for_actor(viewer.clone())),
        Script::new(0, "payload.txt"),
    )
    .await;
    let first = caller
        .observe("native_children", json!({"ref":canonical,"scope":"turns"}))
        .await;
    // Agent View and a HistoryGrant cover the sealed prefix, not a later
    // destination-local execution. Complete coverage cannot silently skip it.
    assert_eq!(first, ToolOutput::error("Turn timeline page unavailable"));
    let caller_ref = agent_ref(&caller.binding);
    let inherited = store
        .committed_turn_fact(&viewer, &caller_ref, &format!("{canonical}/t:1"))
        .unwrap();
    assert_eq!(inherited.history_fact_id, original.history_fact_id);
    assert!(inherited.provenance.is_none());
    // An actual two-node Graph ran on the source. The sealed Turn fact does
    // not transplant those runtime edges or make its source cursor portable.
    let live = source.tree("t:1", None).await;
    let (row, source_cursor) = continued(&live);
    source.listed_job(row, 0);
    let source_node = source.tree("t:1", Some(source_cursor)).await;
    source.assert_node(continued(&source_node).0, &source.flat_job(0), 0, 1);
    let sealed = format!("{canonical}/t:1");
    assert_eq!(caller.children(&sealed, None).await, ToolOutput::text(""));
    assert_eq!(caller.tree(&sealed, None).await, ToolOutput::text(""));
    assert!(caller.tree(&sealed, Some(source_cursor)).await.is_error);
    assert!(
        caller
            .tree(&format!("{source_ref}/t:1"), None)
            .await
            .is_error
    );
    assert_no_output_credit(&source.host, &source.jobs[0]);
    assert!(store
        .committed_turn_fact(&viewer, &caller_ref, &format!("{canonical}/t:2"))
        .is_err());
    store
        .grant(&session.owner, &session.id, &viewer, Some(false))
        .unwrap();
    store
        .committed_turn_fact(&viewer, &caller_ref, &format!("{canonical}/t:2"))
        .unwrap();
    let first = caller
        .observe("native_children", json!({"ref":canonical,"scope":"turns"}))
        .await;
    let (local, after) = continued(&first);
    assert!(local.starts_with(&format!("{canonical}/t:2 turn completed ")));
    assert!(local.contains("inherited=false"));
    let last = caller
        .observe(
            "jobs_list",
            json!({"ref":canonical,"scope":"turns","cursor":after}),
        )
        .await;
    assert!(last
        .content
        .starts_with(&format!("{canonical}/t:1 turn completed ")));
    assert!(
        last.content.ends_with(&format!(
            "history_fact_id={} inherited=true",
            original.history_fact_id
        )),
        "{}",
        last.content
    );
    assert!(!last.content.contains(&source_ref) && !last.content.contains("provenance"));
    // Fact identity is not an alternate anchor or a way back to the source.
    assert!(
        caller
            .observe(
                "native_children",
                json!({"ref":original.history_fact_id,"scope":"turns"})
            )
            .await
            .is_error
    );
    assert!(
        caller
            .observe("native_children", json!({"ref":source_ref,"scope":"turns"}))
            .await
            .is_error
    );
}

#[tokio::test]
async fn journaled_turn_timeline_rewinds_real_rows_for_marker_and_row_limits() {
    let root = Temp::payload();
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut target = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(0, "payload.txt"),
    )
    .await;
    let mut caller = JournalAgent::start(
        &root,
        &store,
        &actor,
        router.clone(),
        Script::new(0, "payload.txt"),
    )
    .await;
    let canonical = agent_ref(&target.binding);
    for _ in 1..4 {
        target.children(".", None).await;
    }
    router
        .register_live_owner_with_jobs(
            &canonical,
            target.attach_owner(&store),
            None,
            target.agent.tool_binding_authority(),
            Some(&target.runtime),
        )
        .unwrap();
    let whole = caller
        .observe("jobs_list", json!({"scope":"turns","ref":canonical}))
        .await;
    let rows: Vec<_> = whole.content.lines().collect();
    assert_eq!(rows.len(), 4);
    let exact = rows[..2].join("\n").len() + "\nmore cursor=".len() + 112;
    assert!(exact > 512 && rows[2].len() > 125);
    for (limit, bytes, returned) in [(2, exact, 2), (2, exact - 1, 1), (4, exact - 1, 1)] {
        *caller.window.lock().unwrap() = TimelineWindow { limit, bytes };
        let native = caller
            .observe("native_children", json!({"ref":canonical,"scope":"turns"}))
            .await;
        let (body, cursor) = continued(&native);
        assert_eq!(cursor.len(), 112);
        assert_eq!(body, rows[..returned].join("\n"));
        if bytes == exact {
            assert_eq!(native.content.len(), exact)
        }
        let rest = caller
            .observe(
                "jobs_list",
                json!({"ref":canonical,"scope":"turns","cursor":cursor}),
            )
            .await;
        assert_eq!(rest.content, rows[returned..].join("\n"));
    }
}

#[tokio::test]
async fn routed_direct_and_graph_reads_require_the_bound_native_layout() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let root = Temp::empty();
    let other = Temp::empty();
    for dir in [&root, &other] {
        std::fs::write(dir.0.join("note"), "bound text").unwrap();
    }
    let (session, branch) = store
        .create(
            &actor,
            "direct reads",
            SessionBinding {
                tool_root: root.0.canonicalize().unwrap(),
                ..root.binding()
            },
        )
        .unwrap();
    let binding = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    for (dir, matches) in [(&root, true), (&other, false)] {
        let mut options = LocalToolOptions::new(&dir.0, ToolMode::ReadOnly);
        options.selected_tools = vec!["read".into(), "batch".into()];
        let graph = json!({"background":true, "ops":[["read", {"path":"note", "numbered":false}]]});
        options.agent_jobs =
            Arc::new(aw_tools_adapter::agent_jobs::AgentJobRouterSlot::finite_only(router.clone()));
        let mut fixture = JournalAgent::publish_bound(
            &store,
            &actor,
            Script::with_calls(if matches {
                vec![("batch", graph.clone())]
            } else {
                vec![]
            }),
            options,
            binding.clone(),
        )
        .await;
        for arguments in [
            json!({"path":"note", "numbered":false}),
            json!({"path":"note", "line":1, "lines":1, "numbered":false, "parallel":true}),
        ] {
            if matches {
                let output = fixture.observe("read", arguments).await;
                assert!(!output.is_error && output.content.contains("bound text"));
            } else {
                fixture
                    .expect_denied(
                        "read",
                        arguments,
                        "native Tool root differs from its Store layout",
                    )
                    .await;
            }
        }
        if matches {
            let snapshot = fixture
                .host
                .manager()
                .runtime_snapshot(&fixture.jobs[0])
                .unwrap();
            assert_eq!(
                snapshot.summary.unwrap().0,
                aw_tools::filesystem::status::Primary::Ok
            );
            let job = fixture.flat_job(0);
            let tree = fixture.tree(&job, None).await;
            fixture.assert_node(&tree.content, &job, 0, 1);
            assert!(fixture.children(".", None).await.is_error);
        } else {
            fixture
                .expect_denied(
                    "batch",
                    graph,
                    "native Tool root differs from its Store layout",
                )
                .await;
        }
    }
}

#[cfg(feature = "workspace")]
#[test]
fn offline_layout_override_requires_an_exact_abandoned_node() {
    let root = Temp::empty();
    let state = root.0.canonicalize().unwrap().join("state");
    let actor = PrincipalId::new(aw_platform::local_principal().unwrap()).unwrap();
    let store = aw::sessions::open_sqlite_owner(&state).unwrap();
    let (session, branch) = store.create(&actor, "layout", root.binding()).unwrap();
    let owner = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let job = format!("{}/t:1/j:abandoned", agent_ref(&owner));
    store
        .finite_job_exposure_reserve_new(&actor, &owner, "original", &job, 8)
        .unwrap();
    let mut claim = store
        .claim_finite_process_layout(&actor, &owner, "original", &job, 1, &root.0)
        .unwrap();
    claim.arm().unwrap();
    drop(claim);
    drop(store);

    let release = |node: &str, flags: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_aw"))
            .args(["process-layout-release", "--state-dir"])
            .arg(&state)
            .args([job.as_str(), node])
            .args(flags)
            .output()
            .unwrap()
    };
    assert!(!release("1", &[]).status.success());
    let confirmation = ["--agent-confirm-quiescent"];
    assert!(!release("2", &confirmation).status.success());
    let output = release("1", &confirmation);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["scope"], "finite_process_layout_only");
    assert_eq!(result["operator_confirmed"], true);
    assert!(
        !release("1", &[]).status.success(),
        "never reinterpret manual release as no-start"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn routed_closed_process_no_start_releases_exact_finite_layout() {
    use aw_tools::filesystem::status::Primary;
    use aw_tools_adapter::{agent_jobs::AgentJobRouter, process::ContainmentRequirement};

    let root = Temp::empty();
    let state = Temp::empty();
    let store = SessionStore::open(&state.0.join("state")).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let options = |dir: &Temp| {
        let mut options = LocalToolOptions::new(&dir.0, ToolMode::Trusted);
        options.selected_tools = vec!["bash".into(), "batch".into()];
        options.bash = bash_executable();
        options.local_process_containment = ContainmentRequirement::ClosedDescendants;
        options
    };
    let (session, branch) = store
        .create(
            &actor,
            "closed Process fixture",
            SessionBinding {
                tool_root: root.0.join(""),
                ..root.binding()
            },
        )
        .unwrap();
    let binding = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let args = json!({"command":"printf spawned > marker"});
    let script = Script::with_calls(vec![
        (
            "bash",
            json!({"command":args["command"], "background":true}),
        ),
        (
            "batch",
            json!({"ops":[["bash",args],["bash",args,"*"]], "background":true}),
        ),
    ]);
    let fixture = JournalAgent::start_bound(
        &store,
        &actor,
        router.clone(),
        script,
        options(&root),
        binding.clone(),
    )
    .await;
    let generation = router.list_namespace().unwrap().to_owned();
    let mut refused = Vec::new();
    for (id, nodes) in fixture.jobs.iter().zip([1, 2]) {
        let job = fixture
            .host
            .finite_job_provenance(id)
            .unwrap()
            .canonical_job_ref;
        let snapshot = fixture.host.manager().runtime_snapshot(id).unwrap();
        assert_eq!(snapshot.summary.unwrap().0, Primary::Fail);
        assert_eq!(snapshot.finished, nodes);
        assert!(!snapshot.journal_unknown);
        for coordinate in 1..=nodes {
            // The backend refused containment, not layout admission.
            let page = fixture
                .host
                .manager()
                .output_page(id, coordinate, OutputStream::Result, 0, 1024)
                .unwrap();
            assert!(std::str::from_utf8(&page.bytes)
                .unwrap()
                .contains("required closed descendant containment is unavailable"));
        }
        assert!(matches!(
            store.claim_finite_process_layout(
                &actor,
                &fixture.binding,
                &generation,
                &job,
                1,
                &root.0,
            ),
            Err(Error::Denied(
                "finite Job layout reservation is no longer runnable"
            ))
        ));
        refused.push((job, nodes));
    }
    assert!(!root.0.join("marker").exists());
    fixture.slot.clear().unwrap();
    drop(fixture);

    let other = Temp::empty();
    let mut mismatched_options = options(&other);
    mismatched_options.local_process_containment = ContainmentRequirement::BestAvailable;
    mismatched_options.agent_jobs.replace(router).unwrap();
    let mut mismatched = JournalAgent::publish_bound(
        &store,
        &actor,
        Script::with_calls(vec![]),
        mismatched_options,
        binding.clone(),
    )
    .await;
    // Even a best-effort shell-only Graph rejects the configured root
    // before attempting to resolve its missing cwd.
    mismatched
        .expect_denied(
            "batch",
            json!({"ops":[["bash", {"command":"true", "dir":"missing"}]]}),
            "native Tool root differs from its Store layout",
        )
        .await;
    let lease = store
        .acquire_local_maintenance_lease("maintenance", Duration::from_secs(5))
        .unwrap();
    store.release_local_maintenance_lease(&lease).unwrap();

    // A missing claim or a released *armed* claim cannot pass this check.
    mismatched.slot.clear().unwrap();
    drop(mismatched);
    drop(store);
    let reopened = SessionStore::open(&state.0.join("state")).unwrap();
    for (job, nodes) in refused {
        for coordinate in 1..=nodes {
            reopened
                .release_unarmed_finite_process_layout(
                    &actor,
                    &binding,
                    &generation,
                    &job,
                    coordinate as u32,
                )
                .unwrap();
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn queued_process_settles_between_turns() {
    use aw::agent_lifecycle::HostAgentActivation;
    use aw_control::{
        FiniteJobState, GetJobRequest, JobSnapshot, JobSnapshotValue, ListChildrenRequest,
    };

    let root = Temp::empty();
    let state = Temp::empty();
    let store = SessionStore::open(&state.0.join("state")).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (session, branch) = store
        .create(&actor, "queued Process", root.binding())
        .unwrap();
    let origin = agent_ref(
        &store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap(),
    );
    let context = aw_host::CallContext::from_trusted_host(
        &actor,
        &origin,
        origin.rsplit_once("/a:").unwrap().0,
    )
    .unwrap();
    let alias = store
        .sandbox_create_fresh(
            &actor,
            origin.rsplit_once("/a:").unwrap().0,
            &root.binding(),
        )
        .unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let mut tools = LocalToolOptions::new(&root.0, ToolMode::Trusted);
    tools.selected_tools = vec!["bash".into(), "jobs_read".into()];
    tools.bash = bash_executable();
    tools.agent_jobs.replace(router.clone()).unwrap();
    // Bound the command even when an assertion fails before the gate opens.
    let script = Script::with_calls(vec![(
        "bash",
        json!({
            "command":"printf started >&2; while [[ ! -e release ]]; do (( SECONDS < 10 )) || exit 1; sleep 0.05; done; printf ready",
            "background":true
        }),
    )]);
    let options = AgentOptions::new("fixture", "model");
    let seed = Agent::builder(script, options.clone())
        .account(
            AccountDescriptor::personal("fixture", actor.clone(), "local", ["model".into()]),
            actor.clone(),
            "local",
        )
        .build()
        .unwrap();
    let selection = seed
        .provider_accounts()
        .select(&actor, "fixture", "model")
        .unwrap();
    let activation = HostAgentActivation::new(
        store.clone(),
        actor.clone(),
        selection,
        options,
        tools,
        router.clone(),
    )
    .unwrap();
    let driver = activation.activate(&origin).unwrap().unwrap();

    let service = aw_host::Service::from_store(store.clone());
    let owner = router.host_live_owner(&origin).unwrap();
    let input = service
        .agents()
        .send(
            &context,
            "process",
            &origin,
            "start the background Process",
            None,
            router.as_ref(),
        )
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while owner.queue_fact(&input.request_id).unwrap().state != aw_store::QueueState::Settled {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the creating Turn must finish before releasing the Process");

    let jobs = service.jobs_with_runtime(Some(router.as_ref()));
    let page = jobs
        .list(
            &context,
            &ListChildrenRequest {
                turn: aw_control::TurnRef::new(format!("{origin}/t:1")).unwrap(),
                cursor: None,
                limit: 2,
            },
        )
        .unwrap();
    let [process] = page.children.as_slice() else {
        panic!("expected one published Process: {page:?}")
    };
    let entered = aw_control::ReadStreamRequest {
        target: process.clone(),
        view: aw_control::Stream::Stderr,
        offset: 0.into(),
        limit: 64,
    };
    // Pipe output proves handoff completed; a file written by the child would not.
    tokio::time::timeout(Duration::from_secs(5), async {
        while !jobs
            .read(&context, &entered)
            .is_ok_and(|page| page.text == "started")
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the live Process must report through its original output owner");
    assert!(matches!(
        store.sandbox_close(&actor, &alias.canonical_ref, Some(alias.rev)),
        Err(Error::Conflict("Sandbox layout still has native workers"))
    ));
    let calls = Arc::new(AtomicUsize::new(0));
    let registry = ExtensionRegistry::new();
    let label = registry
        .register("cards", None, |r| r.view("job", 1, JobLabel(calls.clone())))
        .unwrap();
    let views = || {
        let mut views = aw_host::service::TextViews::new(&registry, &["cards.job"]).unwrap();
        views.approve(&label).unwrap();
        views
    };
    let mut request = GetJobRequest::from(process.clone());
    assert!(matches!(
        service
            .jobs()
            .snapshot_with_views(&context, &request, views())
            .await,
        Err(Error::Unavailable(_))
    ));
    let JobSnapshot::Snapshot {
        version,
        value: JobSnapshotValue::Finite { job },
    } = jobs.snapshot(&context, &request).await.unwrap()
    else {
        panic!("expected live finite Job")
    };
    assert_eq!(job.state, FiniteJobState::Running);
    std::fs::write(root.0.join("release"), []).unwrap();
    request.after = Some(version);
    request.wait_ms = 3_000;
    let ready = jobs
        .snapshot_with_views(&context, &request, views())
        .await
        .unwrap();
    assert_eq!(ready.extensions["cards.job"].as_deref(), Ok("settled"));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let settled = ready.core;
    let output = jobs
        .read(
            &context,
            &aw_control::ReadStreamRequest {
                target: process.clone(),
                view: aw_control::Stream::Stdout,
                offset: 0.into(),
                limit: 64,
            },
        )
        .unwrap();
    assert_eq!(
        store
            .sandbox_close(&actor, &alias.canonical_ref, Some(alias.rev))
            .unwrap()
            .lifecycle,
        aw_store::SandboxLifecycle::Closed
    );
    driver.close().unwrap();
    assert_eq!(output.text, "ready");
    assert!(output.writer_finished);
    let JobSnapshot::Snapshot {
        value: JobSnapshotValue::Finite { job },
        ..
    } = settled
    else {
        panic!("idle driver failed to settle its Process: {settled:?}");
    };
    assert_eq!(job.state, FiniteJobState::Ok);
    assert!(job.settled);
    assert_eq!((job.finished, job.total), (1, 1));

    // A retained Turn still has its own owner. Status and answer reads
    // must select different projections *before* computing the version.
    let turn = aw_control::TurnRef::new(format!("{origin}/t:1")).unwrap();
    let mut read = GetJobRequest::from(turn.clone());
    let status = jobs
        .status_snapshot_with_views(&context, &read, views())
        .await
        .unwrap();
    assert_eq!(status.extensions["cards.job"].as_deref(), Ok("status only"));
    assert_eq!(
        status.core,
        jobs.status_snapshot(&context, &read).await.unwrap()
    );
    let full = jobs
        .snapshot_with_views(&context, &read, views())
        .await
        .unwrap();
    assert_eq!(
        full.extensions["cards.job"].as_deref(),
        Ok("answer available")
    );
    assert_eq!(full.core, jobs.snapshot(&context, &read).await.unwrap());
    let JobSnapshot::Snapshot { version, .. } = full.core else {
        panic!("expected retained Turn");
    };

    read.after = Some(version.clone());
    let stale = jobs
        .status_snapshot_with_views(&context, &read, views())
        .await
        .unwrap();
    assert_eq!(stale.core, JobSnapshot::Stale);
    assert!(stale.extensions.is_empty());
    read.wait_ms = 1;
    let same = jobs
        .snapshot_with_views(&context, &read, views())
        .await
        .unwrap();
    assert_eq!(same.core, JobSnapshot::Unchanged { version });
    assert!(same.extensions.is_empty());

    let missing = aw_control::TurnRef::new(format!("{origin}/t:2")).unwrap();
    let source = aw_control::SourceJobRef::new(format!("{turn}/j:src_{}", "a".repeat(32))).unwrap();
    for absent in [
        GetJobRequest::from(missing.clone()),
        GetJobRequest::from(source),
    ] {
        let reply = jobs
            .snapshot_with_views(&context, &absent, views())
            .await
            .unwrap();
        assert_eq!(reply.core, jobs.snapshot(&context, &absent).await.unwrap());
        assert!(reply.extensions.is_empty());
    }
    assert_eq!(calls.load(Ordering::Relaxed), 3);

    let answer = registry
        .register("cards", None, |r| r.view("answer", 1, TurnAnswer))
        .unwrap();
    let answer_views = || {
        let mut views = aw_host::service::TextViews::new(&registry, &["cards.answer"]).unwrap();
        views.approve(&answer).unwrap();
        views
    };
    let original = jobs
        .get_with_views(&context, turn.as_str(), answer_views())
        .unwrap();
    assert_eq!(original.core, jobs.get(&context, turn.as_str()).unwrap());
    assert_eq!(original.extensions["cards.answer"].as_deref(), Ok("done"));
    let absent = jobs
        .get_with_views(&context, missing.as_str(), answer_views())
        .unwrap();
    assert!(absent.core.is_none() && absent.extensions.is_empty());
}

#[cfg(unix)]
struct JobLabel(Arc<AtomicUsize>);
#[cfg(unix)]
impl View for JobLabel {
    type Resource = aw_control::JobSnapshotValue;
    type Query = ();
    type Output = String;

    fn read(&self, value: &Self::Resource, (): ()) -> std::result::Result<String, ViewFailure> {
        use aw_control::JobSnapshotValue;
        self.0.fetch_add(1, Ordering::Relaxed);
        match value {
            JobSnapshotValue::Finite { job } if job.settled => Ok("settled".into()),
            JobSnapshotValue::Turn { job, .. } => {
                let turn = job.observation.as_ref().ok_or(ViewFailure::Unavailable)?;
                Ok(if turn.result.is_some() {
                    "answer available"
                } else {
                    "status only"
                }
                .into())
            }
            _ => Err(ViewFailure::Unavailable),
        }
    }
}

#[cfg(unix)]
struct TurnAnswer;
#[cfg(unix)]
impl View for TurnAnswer {
    type Resource = aw_store::AgentTurnView;
    type Query = ();
    type Output = String;

    fn read(&self, turn: &Self::Resource, (): ()) -> std::result::Result<String, ViewFailure> {
        Ok(turn
            .result
            .as_ref()
            .ok_or(ViewFailure::Unavailable)?
            .answer
            .clone())
    }
}
