//! Exercise both native Bash entry points in one Agent turn on a namespace-capable Linux worker.
//! Use the same AW_TEST_BWRAP, AW_TEST_BASH and AW_TEST_RUNTIME_DIRS as sandbox_repository.
#![cfg(target_os = "linux")]

use aw_agent_core::*;
use aw_tools::{sandbox::SandboxPolicy, sandbox_linux::RuntimeDirectory};
use aw_tools_adapter::{configure_with_sandboxed_bash, BashSandbox, LocalToolOptions, ToolMode};
use serde_json::json;
use std::{env, fs, future::pending, os::unix::fs::DirBuilderExt, path::PathBuf, sync::Arc};

struct Workspace(PathBuf);

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Session(InvocationScope);

impl TurnJournal for Session {
    fn invocation_scope(&self) -> Result<Option<InvocationScope>> {
        Ok(Some(self.0.clone()))
    }
    fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
        Box::pin(async move { Ok(input.into_plain()?.1.into()) })
    }
    fn start_invocation(&self, _: u64, _: InvocationStart) -> JournalFuture<'_, JournalAppend> {
        Box::pin(async { Ok(JournalAppend::Committed) })
    }
    fn append<'a>(&'a self, _: u64, _: JournalEntry) -> JournalFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn finish<'a>(&'a self, _: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}

struct Script;

impl Provider for Script {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        intent.text(true)
    }

    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        let messages = call.request().messages();
        Box::pin(async move {
            let (name, arguments) = match messages.iter().filter(|m| m.role == Role::Tool).count() {
                0 => ("bash", json!({"command": "source ./step.sh first"})),
                1 => (
                    "batch",
                    json!({"ops": [["bash", {"command": "source ./step.sh next"}]]}),
                ),
                _ => {
                    out.text("done")?;
                    return Ok(ModelReply::answer(Default::default()));
                }
            };
            ModelReply::calls(
                vec![ToolCall {
                    id: format!("call-{name}"),
                    name: name.into(),
                    arguments,
                }],
                Default::default(),
            )
        })
    }
}

#[tokio::test]
#[ignore = "requires Bubblewrap, payload runtime directories and working user namespaces/mounts"]
async fn agent_and_graph_share_the_isolated_bash_profile() {
    let path = fs::canonicalize(env::temp_dir())
        .unwrap()
        .join(format!("aw-agent-sandbox-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    let workspace = Workspace(path);
    let repo = workspace.0.join("repo");
    let build = repo.join("build");
    fs::create_dir_all(&build).unwrap();
    let private = workspace.0.join("private");
    fs::DirBuilder::new().mode(0o700).create(&private).unwrap();
    let sentinel = private.join("sentinel");
    fs::write(&sentinel, "private").unwrap();
    fs::write(
        repo.join("sentinel-path"),
        sentinel.as_os_str().as_encoded_bytes(),
    )
    .unwrap();
    fs::write(repo.join("seed"), "20").unwrap();
    fs::write(
        repo.join("step.sh"),
        r#"set -eu
[[ $PWD == /workspace && ! -e "$(<sentinel-path)" ]]
if (printf changed > seed) 2>/dev/null; then exit 2; fi
case $1 in
    first) printf '%s' "$(( $(<seed) + 1 ))" > build/first; printf 'first=%s\n' "$(<build/first)" ;;
    next)  printf '%s' "$(( $(<build/first) * 2 ))" > build/result ;;
esac
"#,
    )
    .unwrap();

    let launcher =
        fs::canonicalize(env::var_os("AW_TEST_BWRAP").expect("set AW_TEST_BWRAP")).unwrap();
    let bash = fs::canonicalize(env::var_os("AW_TEST_BASH").expect("set AW_TEST_BASH")).unwrap();
    let dirs = env::var_os("AW_TEST_RUNTIME_DIRS").expect("set AW_TEST_RUNTIME_DIRS");
    let mounts: Vec<_> = env::split_paths(&dirs)
        .map(|destination| (fs::canonicalize(&destination).unwrap(), destination))
        .collect();
    let runtime: Vec<_> = mounts
        .iter()
        .map(|(source, destination)| RuntimeDirectory {
            source,
            destination,
        })
        .collect();
    let policy = SandboxPolicy {
        root: &repo,
        network: false,
        writable_roots: &[&build],
        allow_root_write: false,
    }
    .validate()
    .unwrap();
    let profile = BashSandbox::prepare(&launcher, &policy, &runtime, &bash).unwrap();
    let mut options = LocalToolOptions::new(&repo, ToolMode::Trusted);
    options.selected_tools = vec!["bash".into(), "batch".into()];
    options.private_state_dir = Some(private);
    let mut agent = configure_with_sandboxed_bash(
        Agent::builder(Arc::new(Script), AgentOptions::new("fixture", "model")),
        PrincipalId::new("local").unwrap(),
        &options,
        &profile,
    )
    .unwrap()
    .builder
    .build()
    .unwrap();
    let session = Arc::new(Session(InvocationScope {
        session_id: "sandbox".into(),
        branch_id: "main".into(),
    }));
    agent
        .load_history(HistoryState::default(), Some(session.clone()))
        .unwrap();
    agent
        .bind_execution_owner(
            AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:shell",
                &session.0.session_id,
                &session.0.branch_id,
            )
            .unwrap(),
        )
        .unwrap();

    let turn = agent
        .prompt("Run the two steps", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    let [direct, graph] = turn.tool_records.as_slice() else {
        panic!("expected two Tool records: {:?}", turn.tool_records)
    };
    for (record, name, expected) in [(direct, "bash", "first=21"), (graph, "batch", "ok exit=0")] {
        assert_eq!(record.call.name, name);
        assert_eq!(record.status, ToolStatus::Succeeded, "{:?}", record.output);
        let output = record.output.as_ref().unwrap();
        assert!(
            !output.is_error && output.content.contains(expected),
            "{}",
            output.content
        );
    }
    assert_eq!(fs::read(build.join("result")).unwrap(), b"42");
    assert_eq!(fs::read(repo.join("seed")).unwrap(), b"20");
    assert_eq!(fs::read(sentinel).unwrap(), b"private");
}
