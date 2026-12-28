//! Behavioral tests for the installed AW filesystem adapter and host tools.
//! No running model, credentials or MCP transport is needed.
use super::*;
use crate::native_filesystem::FilesystemTool;
use aw_agent_core::{
    AccountOwner, BillingOwner, CancellationToken, CredentialCustody, InvocationIdentity, Tool,
    ToolContext, ToolOutput,
};
use aw_tools::filesystem::schema::Tool as FsTool;
use base64::Engine as _;
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct DurableArtifactStore(Mutex<Vec<aw_tools::filesystem::private_artifact::Record>>);
impl aw_tools::filesystem::private_artifact::Store for DurableArtifactStore {
    fn load(
        &self,
    ) -> std::result::Result<
        Vec<aw_tools::filesystem::private_artifact::Record>,
        aw_tools::filesystem::private_artifact::Error,
    > {
        Ok(self.0.lock().unwrap().clone())
    }
    fn reserve(
        &self,
        record: &aw_tools::filesystem::private_artifact::Record,
    ) -> std::result::Result<(), aw_tools::filesystem::private_artifact::Error> {
        self.0.lock().unwrap().push(record.clone());
        Ok(())
    }
    fn finalize(
        &self,
        before: &aw_tools::filesystem::private_artifact::Record,
        after: &aw_tools::filesystem::private_artifact::Record,
    ) -> std::result::Result<(), aw_tools::filesystem::private_artifact::Error> {
        let mut records = self.0.lock().unwrap();
        let Some(at) = records.iter().position(|current| current == before) else {
            return Err(aw_tools::filesystem::private_artifact::Error::Conflict);
        };
        records[at] = after.clone();
        Ok(())
    }
    fn retire(
        &self,
        record: &aw_tools::filesystem::private_artifact::Record,
    ) -> std::result::Result<(), aw_tools::filesystem::private_artifact::Error> {
        let mut records = self.0.lock().unwrap();
        if let Some(at) = records.iter().position(|current| current == record) {
            records.remove(at);
        }
        Ok(())
    }
}

struct Tree(PathBuf);
impl Tree {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "aw-tool-port-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }
    fn path(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }
    fn root(&self) -> Arc<aw_platform::scoped_fs::Root> {
        Arc::new(aw_platform::scoped_fs::Root::open(&self.0).unwrap())
    }
    fn durable_root(&self) -> Arc<aw_platform::scoped_fs::Root> {
        let registry = aw_tools::filesystem::private_artifact::Registry::open(Arc::new(
            DurableArtifactStore::default(),
        ))
        .unwrap();
        Arc::new(
            aw_platform::scoped_fs::Root::open_with_private_artifacts(&self.0, registry).unwrap(),
        )
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn context() -> ToolContext {
    let actor = PrincipalId::new("local").unwrap();
    ToolContext {
        actor: actor.clone(),
        turn_id: 1,
        call_id: "host-direct".into(),
        source: aw_agent_core::ToolSource::trusted_host(),
        effect: aw_agent_core::ToolEffect::Unknown,
        execution_site: "local".into(),
        cancellation: CancellationToken::new(),
        result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
        identity: InvocationIdentity {
            actor: actor.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "fixture".into(),
            model: "fixture".into(),
            grant_revision: 1,
        },
        scope: None,
        execution_owner: Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                "fixture-session",
                "main",
            )
            .unwrap(),
        ),
        execution_scope: None,
        live_step_gate: None,
    }
}
fn native(root: Arc<aw_platform::scoped_fs::Root>, tool: FsTool) -> FilesystemTool {
    FilesystemTool::local(root.into(), tool, LocalToolLimits::default())
}

async fn call<T: Tool>(tool: &T, arguments: Value) -> ToolOutput {
    tool.execute(context(), &arguments)
        .await
        .expect("tool execution")
}
#[tokio::test]
async fn foreground_wait_requires_pending_and_clears_on_cancellation() {
    use crate::wait::{follow, observe, Wait};
    let mut ctx = context();
    ctx.effect = ToolEffect::Read;
    let record = ToolRecord {
        call: ToolCall {
            id: ctx.call_id.clone(),
            name: "jobs_get".into(),
            arguments: json!({}),
        },
        status: ToolStatus::Running,
        output: None,
        authored: None,
        effect: ctx.effect.clone(),
        execution_site: ctx.execution_site.clone(),
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    observe(async {
        let arm = || {
            let tx = tx.clone();
            follow(
                &ctx.actor,
                ctx.execution_owner.as_ref().unwrap(),
                ctx.turn_id,
                &record,
                move |reason| {
                    tx.send(reason).unwrap();
                },
            );
        };
        arm();
        Wait::Settlement.during(&ctx, std::future::ready(())).await;
        assert!(rx.try_recv().is_err());
        arm();
        tokio::select! {
            biased;
            _ = Wait::Revision.during(&ctx, std::future::pending::<()>()) => unreachable!(),
            _ = std::future::ready(()) => {}
        }
        assert_eq!(rx.try_recv().unwrap(), Some(Wait::Revision));
        assert_eq!(rx.try_recv().unwrap(), None);
    })
    .await;
}

#[tokio::test]
async fn inline_question_uses_the_original_successful_call() {
    use question::{AskUser, UserQuestion, ASK_USER};
    let args = json!({"question":"Which entry?", "options":["First","Second"]});
    let mut ctx = context();
    ctx.effect = ToolEffect::Control;
    let required = json!({"question":"Which entry?", "wait_for":"Choose the entry to write."});
    assert!(matches!(
        AskUser.execute(ctx.clone(), &required).await,
        Err(Error::Unavailable(_))
    ));
    let id = ctx.call_id.clone();
    let output = AskUser.execute(ctx, &args).await.unwrap();
    let mut record = ToolRecord {
        call: ToolCall {
            id,
            name: ASK_USER.into(),
            arguments: args,
        },
        effect: ToolEffect::Control,
        execution_site: "local".into(),
        status: ToolStatus::Succeeded,
        output: Some(output),
        authored: None,
    };
    assert_eq!(
        UserQuestion::from_record(&record).unwrap().options,
        ["First", "Second"]
    );
    record.call.name = "mcp__external__ask_user".into();
    assert!(UserQuestion::from_record(&record).is_none());
    record.call.name = ASK_USER.into();
    record.call.id.push_str("-different");
    assert!(UserQuestion::from_record(&record).is_none());
    assert!(AskUser
        .validate(&json!({"question":"Which?", "options":["one","one"]}))
        .is_err());
    assert!(AskUser
        .validate(&json!({"question":"x".repeat(2049)}))
        .is_err());
}

#[tokio::test]
async fn text_window_and_atomic_replacement_preserve_raw_bytes() {
    let dir = Tree::new();
    fs::write(dir.path("read.txt"), "alpha\r\nbeta\r\n").unwrap();
    let root = dir.root();
    let read = native(root.clone(), FsTool::Read);
    assert!(read
        .validate(&json!({"path":"read.txt","offset":1,"limit":1}))
        .is_err());
    read.validate(&json!({"path":"read.txt","parallel":true}))
        .unwrap();
    assert!(read
        .validate(&json!({"path":"read.txt","parallel":1}))
        .is_err());
    let exact = call(
        &read,
        json!({"path":"read.txt","line":2,"lines":1,"numbered":false}),
    )
    .await;
    assert_eq!(exact.content, "beta\r\n");
    let numbered = call(&read, json!({"path":"read.txt","line":2,"lines":1})).await;
    assert_eq!(numbered.content, "2\tbeta\r\n");
    let writer = native(root, FsTool::Write);
    let receipt = call(&writer, json!({"path":"read.txt","content":"replaced\n"})).await;
    assert!(!receipt.is_error, "{}", receipt.content);
    assert_eq!(
        fs::read_to_string(dir.path("read.txt")).unwrap(),
        "replaced\n"
    );
    let created = call(
        &writer,
        json!({"path":"nested/deep/new.txt","content":"brand new"}),
    )
    .await;
    assert!(!created.is_error, "{}", created.content);
    assert_eq!(
        fs::read_to_string(dir.path("nested/deep/new.txt")).unwrap(),
        "brand new"
    );
    let leaked = fs::read_dir(&dir.0)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(".aw-stage-"));
    assert!(!leaked);
}
#[tokio::test]
async fn find_and_grep_have_orthogonal_discovery_and_content_modes() {
    let dir = Tree::new();
    fs::create_dir_all(dir.path("src/deep")).unwrap();
    fs::write(dir.path("src/deep/code.rs"), "TEST\nTEST\n").unwrap();
    fs::write(dir.path("src/deep/other.txt"), "TEST\n").unwrap();
    fs::write(dir.path(".hidden"), "TEST\n").unwrap();
    let root = dir.root();
    let find = native(root.clone(), FsTool::Find);
    let result = call(&find, json!({"glob":"**/*.rs","kind":"file"})).await;
    assert!(!result.is_error);
    assert!(
        result.content.lines().any(|s| s == "f  src/deep/code.rs"),
        "{}",
        result.content
    );
    let grep = native(root, FsTool::Grep);
    let counted = call(
        &grep,
        json!({"pattern":"TEST","glob":"**/*.rs","mode":"count"}),
    )
    .await;
    assert_eq!(counted.content, "2  src/deep/code.rs\n");
    let filenames = call(
        &grep,
        json!({"pattern":"TEST","glob":"**/*.rs","mode":"files"}),
    )
    .await;
    assert_eq!(filenames.content, "src/deep/code.rs\n");
    let text = call(&grep, json!({"pattern":"TEST","path":"src/deep","limit":1})).await;
    assert!(text.content.contains("src/deep/code.rs:1:TEST"));
    assert!(text.truncated);
}
#[cfg(target_os = "linux")]
#[tokio::test]
async fn direct_file_facts_follow_the_actual_target_and_exclude_failed_edits() {
    use aw_tools::filesystem::direct::FileFact;
    use sha2::{Digest, Sha256};
    let dir = Tree::new();
    fs::write(dir.path("original"), "one").unwrap();
    std::os::unix::fs::symlink("original", dir.path("alias")).unwrap();
    let root = dir.root();
    let edit = native(root.clone(), FsTool::Edit);
    let (tx, rx) = std::sync::mpsc::channel();
    crate::native_filesystem::observe_files(
        Arc::new(move |call, fact| tx.send((call.root_id, fact)).unwrap()),
        async {
            let args = json!({"path":"alias","edits":[["one","two"]]});
            assert!(!call(&edit, args.clone()).await.is_error);
            assert!(call(&edit, args).await.is_error);
        },
    )
    .await;
    let (
        id,
        FileFact::Published {
            path,
            before,
            after,
            ..
        },
    ) = rx.recv().unwrap()
    else {
        panic!("missing edit");
    };
    assert_eq!(id, root.watch_root_identity().unwrap());
    assert_eq!(path, "original");
    assert_eq!(before, Some(Sha256::digest(b"one").into()));
    assert_eq!(after, <[u8; 32]>::from(Sha256::digest(b"two")));
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn exact_edit_and_codex_patch_share_atomic_backend() {
    let dir = Tree::new();
    fs::write(dir.path("a.txt"), "one\ntwo\n").unwrap();
    let root = dir.root();
    let edit = native(root.clone(), FsTool::Edit);
    let receipt = call(
        &edit,
        json!({"path":"a.txt","edits":[["one","ONE"],["two","TWO"]]}),
    )
    .await;
    assert!(!receipt.is_error, "{}", receipt.content);
    let bad = call(
        &edit,
        json!({"path":"a.txt","edits":[["ONE","oops"],["absent","oops"]]}),
    )
    .await;
    assert!(bad.is_error);
    assert_eq!(fs::read_to_string(dir.path("a.txt")).unwrap(), "ONE\nTWO\n");
    let patch = native(root, FsTool::Patch);
    let receipt=call(&patch,json!({"patch":
        "*** Begin Patch\n*** Update File: a.txt\n@@\n-ONE\n+new first line\n TWO\n*** Add File: new.txt\n+hello\n*** End Patch\n"})).await;
    assert!(!receipt.is_error, "{}", receipt.content);
    assert_eq!(
        fs::read_to_string(dir.path("a.txt")).unwrap(),
        "new first line\nTWO\n"
    );
    assert_eq!(fs::read_to_string(dir.path("new.txt")).unwrap(), "hello\n");
}
#[cfg(unix)]
#[tokio::test]
async fn patch_rejects_distinct_symlink_aliases_of_one_target_before_mutation() {
    use std::os::unix::fs::symlink;
    let dir = Tree::new();
    fs::write(dir.path("a.txt"), "one\ntwo\n").unwrap();
    symlink("a.txt", dir.path("alias.txt")).unwrap();
    let root = dir.root();
    let patch = native(root, FsTool::Patch);
    let rejected = call(
        &patch,
        json!({"patch":"*** Begin Patch\n*** Update File: a.txt\n@@\n-one\n+ONE\n*** Update File: alias.txt\n@@\n-two\n+TWO\n*** End Patch\n"}),
    )
    .await;
    assert!(rejected.is_error, "{}", rejected.content);
    assert_eq!(fs::read_to_string(dir.path("a.txt")).unwrap(), "one\ntwo\n");
}

#[tokio::test]
async fn binary_window_and_multi_range_edits_have_preimage_checks() {
    let dir = Tree::new();
    let root = dir.root();
    let write = native(root.clone(), FsTool::Bwrite);
    let receipt = call(&write, json!({"path":"blob.bin","data":"AAECAwQ="})).await;
    assert!(!receipt.is_error, "{}", receipt.content);
    let read = native(root.clone(), FsTool::Bread);
    let result = call(
        &read,
        json!({"path":"blob.bin","offset":1,"limit":2,"format":"hex"}),
    )
    .await;
    let data: Value = serde_json::from_str(&result.content).unwrap();
    assert_eq!(data["data"], "0102");
    assert_eq!(data["total_bytes"], 5);
    assert_eq!(data["truncated"], true);
    let edit = native(root, FsTool::Bedit);
    let bad=call(&edit,json!({"path":"blob.bin","sha256":"0000000000000000000000000000000000000000000000000000000000000000",
        "edits":[{"offset":2,"length":1,"data":"Wg=="}]})).await;
    assert!(bad.is_error);
    assert_eq!(fs::read(dir.path("blob.bin")).unwrap(), [0, 1, 2, 3, 4]);
    let receipt = call(
        &edit,
        json!({"path":"blob.bin","edits":[
        {"offset":2,"length":1,"data":"Wg=="},
        {"offset":4,"length":0,"data":"WQ=="}]}),
    )
    .await;
    assert!(!receipt.is_error, "{}", receipt.content);
    assert_eq!(
        fs::read(dir.path("blob.bin")).unwrap(),
        [0, 1, b'Z', 3, b'Y', 4]
    );
}
#[tokio::test]
async fn read_does_not_wait_for_a_mutation_lock() {
    let dir = Tree::new();
    fs::write(dir.path("same.txt"), "safe\n").unwrap();
    let root = dir.root();
    let guard = root.lock_mutations(&["same.txt".to_owned()]).unwrap();
    // A read must not accidentally take the writer's root mutex.
    let (body, more) = root.read_window("same.txt", 1, 5, 2048, false).unwrap();
    assert_eq!(body, "safe\n");
    assert!(!more);
    drop(guard);
}

#[tokio::test]
async fn scoped_globs_are_relative_to_requested_directory() {
    let dir = Tree::new();
    fs::create_dir_all(dir.path("src/nested/deep")).unwrap();
    fs::write(dir.path("src/nested/deep/file.rs"), "HELLO\n").unwrap();
    fs::write(dir.path("src/nested/deep/other.py"), "HELLO\n").unwrap();
    let root = dir.root();
    let ls = native(root.clone(), FsTool::Find);
    let listed = call(
        &ls,
        json!({"path":"src","glob":"nested/**/*.rs","kind":"file"}),
    )
    .await;
    assert_eq!(listed.content, "f  src/nested/deep/file.rs\n");

    let grep = native(root, FsTool::Grep);
    let matches = call(
        &grep,
        json!({"path":"src","glob":"nested/**/*.rs","pattern":"HELLO","mode":"files"}),
    )
    .await;
    assert_eq!(matches.content, "src/nested/deep/file.rs\n");
}
#[tokio::test]
async fn duplicate_patch_and_failed_preflight_publish_nothing() {
    let dir = Tree::new();
    fs::write(dir.path("other.txt"), "unchanged\n").unwrap();
    let patch = native(dir.root(), FsTool::Patch);
    let duplicate=call(&patch,json!({"patch":
        "*** Begin Patch\n*** Add File: z.txt\n+first\n*** Add File: z.txt\n+second\n*** End Patch\n"})).await;
    assert!(duplicate.is_error);
    assert!(!dir.path("z.txt").exists());
    let missing=call(&patch,json!({"patch":
        "*** Begin Patch\n*** Add File: z.txt\n+first\n*** Update File: other.txt\n@@\n-never was here\n+changed\n*** End Patch\n"})).await;
    assert!(missing.is_error);
    assert!(!dir.path("z.txt").exists());
    assert_eq!(
        fs::read_to_string(dir.path("other.txt")).unwrap(),
        "unchanged\n"
    );
}
#[tokio::test]
async fn canonical_read_pages_unicode_inside_long_lines() {
    let tree = Tree::new();
    let source = format!("{}\nlast\n", "🙂é".repeat(20_000));
    fs::write(tree.path("long.txt"), &source).unwrap();
    let read = native(tree.root(), FsTool::Read);
    let mut cursor = aw_tools::read::Cursor { line: 1, byte: 0 };
    let mut output = String::new();
    for attempt in 0..50 {
        let response = call(
            &read,
            serde_json::json!({
                "path":"long.txt","line":cursor.line,
                "byte":cursor.byte,"lines":100,"numbered":false
            }),
        )
        .await;
        assert!(!response.is_error, "{}", response.content);
        if response.truncated {
            let json: Value = serde_json::from_str(&response.content).unwrap();
            output.push_str(json["data"].as_str().unwrap());
            assert_eq!(json["status"], "more");
            let next = aw_tools::read::Cursor {
                line: json["next"]["line"].as_u64().unwrap() as usize,
                byte: json["next"]["byte"].as_u64().unwrap() as usize,
            };
            assert!(
                next.line > cursor.line || next.byte > cursor.byte,
                "no progress at attempt {attempt}"
            );
            cursor = next;
        } else {
            output.push_str(&response.content);
            assert_eq!(output, source);
            return;
        }
    }
    panic!("read never terminated");
}
#[tokio::test]
async fn canonical_read_cursor_is_continuous_between_lines() {
    let tree = Tree::new();
    fs::write(tree.path("three.txt"), "α\nβ\nγ\n").unwrap();
    let read = native(tree.root(), FsTool::Read);
    let first = call(&read, json!({"path":"three.txt","lines":2})).await;
    assert!(first.truncated);
    assert!(
        first.content.ends_with("more line=3 byte=0\n"),
        "one canonical status line: {:?}",
        first.content
    );
    assert!(
        !first.content.ends_with("\n\n"),
        "read status must not append an empty line"
    );
    let next = call(&read, json!({"path":"three.txt","line":3,"lines":10})).await;
    assert!(!next.truncated);
    assert_eq!(next.content, "3\tγ\n");
    let invalid = call(
        &read,
        json!({"path":"three.txt","line":1,"byte":1,
        "numbered":false}),
    )
    .await;
    assert!(invalid.is_error);
}
#[tokio::test]
async fn line_window_skips_large_preceding_line_in_constant_space() {
    let dir = Tree::new();
    let mut bytes = vec![b'x'; 1024 * 1024 + 33];
    bytes.extend_from_slice(b"\nselected\r\n");
    fs::write(dir.path("giant.txt"), bytes).unwrap();
    let root = dir.root();
    let read = native(root, FsTool::Read);
    let result = call(
        &read,
        json!({"path":"giant.txt","line":2,"lines":1,"numbered":false}),
    )
    .await;
    assert!(!result.is_error, "{}", result.content);
    assert_eq!(result.content, "selected\r\n");
}
#[cfg(unix)]
#[tokio::test]
async fn scoped_writes_keep_existing_mode_and_follow_final_symlink_target() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = Tree::new();
    fs::write(dir.path("private.sh"), "old").unwrap();
    fs::set_permissions(dir.path("private.sh"), fs::Permissions::from_mode(0o700)).unwrap();
    let root = dir.root();
    let guard = root.lock_mutations(&["private.sh".to_owned()]).unwrap();
    let staged = root.stage_replace("private.sh", b"new", &|| false).unwrap();
    let pending = fs::read_dir(&dir.0)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".aw-stage-")
        })
        .expect("private staged sibling");
    let stage_mode = fs::metadata(&pending).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        stage_mode, 0o700,
        "staging never broadens existing permissions"
    );
    assert_eq!(fs::read_to_string(dir.path("private.sh")).unwrap(), "old");
    staged.commit().unwrap();
    drop(guard);
    assert_eq!(
        fs::metadata(dir.path("private.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    symlink(dir.path("private.sh"), dir.path("link.txt")).unwrap();
    let writer = native(root, FsTool::Write);
    let result = call(&writer, json!({"path":"link.txt","content":"through-link"})).await;
    assert_eq!(result.content, "ok");
    assert!(fs::symlink_metadata(dir.path("link.txt"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(dir.path("private.sh")).unwrap(),
        "through-link"
    );
    assert_eq!(
        fs::metadata(dir.path("private.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700,
        "resolved-target replacement keeps target mode"
    );
}
#[cfg(unix)]
#[tokio::test]
async fn final_content_symlink_matrix_preserves_link_and_lifecycle_targets_link() {
    use std::os::unix::fs::symlink;
    let tree = Tree::new();
    fs::write(tree.path("real.txt"), "old\n").unwrap();
    symlink("real.txt", tree.path("alias.txt")).unwrap();
    let root = tree.durable_root();

    let read = native(root.clone(), FsTool::Read);
    let observed = call(&read, json!({"path":"alias.txt","numbered":false})).await;
    assert_eq!(observed.content, "old\n");

    let write = native(root.clone(), FsTool::Write);
    let written = call(&write, json!({"path":"alias.txt","content":"write\n"})).await;
    assert_eq!(written.content, "ok");
    assert!(fs::symlink_metadata(tree.path("alias.txt"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(tree.path("real.txt")).unwrap(),
        "write\n"
    );

    let edit = native(root.clone(), FsTool::Edit);
    let edited = call(
        &edit,
        json!({"path":"alias.txt","edits":[["write","edit"]]}),
    )
    .await;
    assert_eq!(edited.content, "ok");
    assert_eq!(fs::read_to_string(tree.path("real.txt")).unwrap(), "edit\n");
    assert!(fs::symlink_metadata(tree.path("alias.txt"))
        .unwrap()
        .file_type()
        .is_symlink());

    let patch = native(root.clone(), FsTool::Patch);
    let patched = call(
        &patch,
        json!({"patch":"*** Begin Patch\n*** Update File: alias.txt\n@@\n-edit\n+patch\n*** End Patch\n"}),
    )
    .await;
    assert_eq!(patched.content, "ok");
    assert_eq!(
        fs::read_to_string(tree.path("real.txt")).unwrap(),
        "patch\n"
    );
    assert!(fs::symlink_metadata(tree.path("alias.txt"))
        .unwrap()
        .file_type()
        .is_symlink());

    fs::write(tree.path("real.bin"), b"abc").unwrap();
    symlink("real.bin", tree.path("alias.bin")).unwrap();
    let bread = native(root.clone(), FsTool::Bread);
    let binary_read = call(
        &bread,
        json!({"path":"alias.bin","offset":0,"limit":3,"format":"hex"}),
    )
    .await;
    assert!(!binary_read.is_error, "{}", binary_read.content);
    assert!(binary_read.content.contains("616263"));

    let bwrite = native(root.clone(), FsTool::Bwrite);
    let binary_write = call(
        &bwrite,
        json!({"path":"alias.bin","data":"eHl6","encoding":"base64"}),
    )
    .await;
    assert_eq!(binary_write.content, "ok");
    assert_eq!(fs::read(tree.path("real.bin")).unwrap(), b"xyz");
    assert!(fs::symlink_metadata(tree.path("alias.bin"))
        .unwrap()
        .file_type()
        .is_symlink());

    let bedit = native(root.clone(), FsTool::Bedit);
    let binary_edit = call(
        &bedit,
        json!({"path":"alias.bin","edits":[{"offset":1,"length":1,"data":"UQ=="}]}),
    )
    .await;
    assert_eq!(binary_edit.content, "ok");
    assert_eq!(fs::read(tree.path("real.bin")).unwrap(), b"xQz");
    assert!(fs::symlink_metadata(tree.path("alias.bin"))
        .unwrap()
        .file_type()
        .is_symlink());

    let rm = native(root, FsTool::Remove);
    let removed = call(&rm, json!({"paths":["alias.txt"]})).await;
    assert_eq!(removed.content, "ok");
    assert!(!tree.path("alias.txt").exists());
    assert_eq!(
        fs::read_to_string(tree.path("real.txt")).unwrap(),
        "patch\n"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn symlinked_discovery_root_keeps_lexical_model_namespace() {
    use std::os::unix::fs::symlink;
    let tree = Tree::new();
    fs::create_dir_all(tree.path("real/sub")).unwrap();
    fs::write(tree.path("real/sub/code.rs"), "needle\n").unwrap();
    symlink("real", tree.path("alias")).unwrap();
    symlink("real", tree.path(".hidden-root")).unwrap();
    let outside = Tree::new();
    fs::write(outside.path("outside.rs"), "needle\n").unwrap();
    symlink(&outside.0, tree.path("outside-dir")).unwrap();
    let root = tree.root();

    let find = native(root.clone(), FsTool::Find);
    let page = call(
        &find,
        json!({"path":"alias","glob":"*.rs","kind":"file","limit":20}),
    )
    .await;
    assert!(!page.is_error, "{}", page.content);
    assert!(
        page.content.contains("f  alias/sub/code.rs\n"),
        "{}",
        page.content
    );
    assert!(!page.content.contains("real/sub/code.rs"));

    let hidden = call(
        &find,
        json!({"path":".hidden-root","glob":"*.rs","kind":"file","limit":20}),
    )
    .await;
    assert!(!hidden.is_error, "{}", hidden.content);
    assert!(hidden.content.contains("f  .hidden-root/sub/code.rs\n"));

    let grep = native(root.clone(), FsTool::Grep);
    let hit = call(
        &grep,
        json!({"path":"alias","pattern":"needle","mode":"content"}),
    )
    .await;
    assert!(!hit.is_error, "{}", hit.content);
    assert!(
        hit.content.contains("alias/sub/code.rs:1:needle"),
        "{}",
        hit.content
    );
    assert!(!hit.content.contains("real/sub/code.rs"));

    let exact_link = tree.path("file-alias.rs");
    symlink("real/sub/code.rs", &exact_link).unwrap();
    let exact = call(
        &grep,
        json!({"path":"file-alias.rs","pattern":"needle","mode":"content"}),
    )
    .await;
    assert!(
        exact.content.contains("file-alias.rs:1:needle"),
        "{}",
        exact.content
    );

    let denied = call(
        &find,
        json!({"path":"outside-dir","kind":"file","limit":20}),
    )
    .await;
    assert!(denied.is_error);
}

#[cfg(unix)]
#[tokio::test]
async fn final_content_symlink_dangling_outside_and_intermediate_fail_closed() {
    use std::os::unix::fs::symlink;
    let tree = Tree::new();
    let outside = Tree::new();
    fs::write(outside.path("secret.txt"), "outside\n").unwrap();

    symlink("missing.txt", tree.path("dangling.txt")).unwrap();
    symlink(outside.path("secret.txt"), tree.path("outside.txt")).unwrap();
    fs::create_dir(tree.path("real-dir")).unwrap();
    fs::write(tree.path("real-dir/inside.txt"), "inside\n").unwrap();
    symlink("real-dir", tree.path("dir-link")).unwrap();

    let root = tree.root();
    let write = native(root.clone(), FsTool::Write);
    let dangling = call(
        &write,
        json!({"path":"dangling.txt","content":"must-not-create"}),
    )
    .await;
    assert!(dangling.is_error);
    assert!(!tree.path("missing.txt").exists());
    assert!(fs::symlink_metadata(tree.path("dangling.txt"))
        .unwrap()
        .file_type()
        .is_symlink());

    let outside_write = call(
        &write,
        json!({"path":"outside.txt","content":"must-not-escape"}),
    )
    .await;
    assert!(outside_write.is_error);
    assert_eq!(
        fs::read_to_string(outside.path("secret.txt")).unwrap(),
        "outside\n"
    );

    let read = native(root, FsTool::Read);
    let intermediate = call(
        &read,
        json!({"path":"dir-link/inside.txt","numbered":false}),
    )
    .await;
    assert!(
        intermediate.is_error,
        "intermediate symlinks remain no-follow"
    );
}

#[tokio::test]
async fn staging_stale_snapshot_and_cancel_leave_old_bytes() {
    let dir = Tree::new();
    fs::write(dir.path("safe.txt"), "before").unwrap();
    let root = dir.root();
    let _guard = root.lock_mutations(&["safe.txt".to_owned()]).unwrap();
    let staged = root
        .stage_update("safe.txt", b"before", b"after", &|| false)
        .unwrap();
    fs::write(dir.path("safe.txt"), "external").unwrap();
    assert!(staged.commit().is_err());
    assert_eq!(
        fs::read_to_string(dir.path("safe.txt")).unwrap(),
        "external"
    );
    let cancelled = root.stage_replace("safe.txt", b"new", &|| true);
    assert!(cancelled.is_err());
    assert_eq!(
        fs::read_to_string(dir.path("safe.txt")).unwrap(),
        "external"
    );
    assert!(!fs::read_dir(&dir.0)
        .unwrap()
        .flatten()
        .any(|p| p.file_name().to_string_lossy().starts_with(".aw-stage-")));
}

#[test]
fn job_runtime_config_rejects_spool_that_cannot_retain_one_maximum_graph() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }
    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = || {
        Agent::builder(
            Arc::new(ProviderFixture),
            AgentOptions::new("fixture", "model"),
        )
    };
    let mut options = crate::LocalToolOptions::new(&tree.0, crate::ToolMode::ReadOnly);
    options.selected_tools = vec!["read".into(), "batch".into()];
    options.limits.result_bytes = 8192;
    // Enough for one native result reservation, but not for MAX_OPS retained
    // node results. A fresh valid Graph must never self-starve into `skip`.
    options.limits.jobs.max_spool_bytes = 8192;
    assert!(matches!(
        crate::configure(builder(), actor.clone(), &options),
        Err(Error::Config(message)) if message.contains("maximum constructible Graph")
    ));

    // The same tiny Job quota is irrelevant to a direct-only selection: no
    // Job runtime is advertised or constructed, so direct read remains valid.
    options.selected_tools = vec!["read".into()];
    assert!(crate::configure(builder(), actor.clone(), &options).is_ok());

    // Only grep fits this spool. Adding an Agent node restores the larger reservation.
    options.selected_tools = vec!["grep".into(), "batch".into()];
    options.limits.grep_work.output_bytes = 512;
    options.limits.jobs.max_spool_bytes = 512 * aw_tools::filesystem::batch::MAX_OPS as u64;
    assert!(crate::configure(builder(), actor.clone(), &options).is_ok());
    options.allow_agent_graph = true;
    assert!(matches!(
        crate::configure(builder(), actor, &options),
        Err(Error::Config(message)) if message.contains("maximum constructible Graph")
    ));
}

#[cfg(unix)]
#[test]
fn shell_only_selection_reserves_one_node_not_an_unexposed_max_graph() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }
    let tree = Tree::new();
    let shell = std::env::var_os("AW_BASH")
        .map(PathBuf::from)
        .or_else(|| {
            ["/bin/bash", "/usr/bin/bash"]
                .iter()
                .map(PathBuf::from)
                .find(|p| p.is_file())
        })
        .expect("shell fixture needs bash");
    let shell_per_node = (crate::job_host::SHELL_RESULT_BYTES
        + 2 * crate::LocalToolLimits::default().shell_stream_bytes) as u64;

    for (spool, should_pass) in [(shell_per_node - 1, false), (shell_per_node, true)] {
        let actor = PrincipalId::new("local").unwrap();
        let builder = || {
            Agent::builder(
                Arc::new(ProviderFixture),
                AgentOptions::new("fixture", "model"),
            )
        };
        let mut options = crate::LocalToolOptions::new(&tree.0, crate::ToolMode::Trusted);
        options.bash = Some(shell.clone());
        options.selected_tools = vec!["bash".into()];
        options.limits.jobs.max_spool_bytes = spool;
        for reviewed in [false, true] {
            options.require_bash_approval = reviewed;
            assert_eq!(
                crate::configure(builder(), actor.clone(), &options).is_ok(),
                should_pass,
                "shell-only Job capacity must reflect one constructible node"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn empty_trusted_selection_includes_shell_in_graph_spool_preflight() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }
    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    let mut options = crate::LocalToolOptions::new(&tree.0, crate::ToolMode::Trusted);
    options.bash = Some(
        std::env::var_os("AW_BASH")
            .map(PathBuf::from)
            .or_else(|| {
                ["/bin/bash", "/usr/bin/bash"]
                    .iter()
                    .map(PathBuf::from)
                    .find(|p| p.is_file())
            })
            .expect("shell fixture needs bash"),
    );
    let shell_per_node =
        (crate::job_host::SHELL_RESULT_BYTES + 2 * options.limits.shell_stream_bytes) as u64;
    options.limits.jobs.max_spool_bytes = shell_per_node
        .checked_mul(aw_tools::filesystem::batch::MAX_OPS as u64)
        .unwrap()
        - 1;
    assert!(options.selected_tools.is_empty());
    assert!(matches!(
        crate::configure(builder, actor, &options),
        Err(Error::Config(message)) if message.contains("maximum constructible Graph")
    ));
}

#[test]
fn serial_host_policy_configures_job_runtime_without_revalidation_drift() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }
    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
    options.concurrency = crate::LocalToolConcurrency {
        graph_width: 1,
        parallelism: aw_agent_core::ToolParallelism {
            max_parallel_reads: 1,
            allow_parallel_shell: false,
            max_parallel_shell: 1,
        },
    };
    let agent = configure(builder, actor, &options)
        .unwrap()
        .build()
        .unwrap();
    let specs = agent.tool_specs();
    assert!(specs.iter().any(|spec| spec.name == "batch"));
    let read = specs.iter().find(|spec| spec.name == "read").unwrap();
    assert!(
        read.parameters["properties"].get("parallel").is_some(),
        "parallel is a stable advisory schema field; the host scheduler may still serialize it"
    );
}

#[test]
fn direct_only_configuration_ignores_uninstantiated_job_capacity() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = || {
        Agent::builder(
            Arc::new(ProviderFixture),
            AgentOptions::new("fixture", "model"),
        )
    };
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
    options.selected_tools = vec!["read".into()];
    options.limits.jobs.max_active_nodes = 0;
    options.limits.jobs.max_spool_bytes = 0;
    assert!(configure(builder(), actor.clone(), &options).is_ok());

    // The default selection can also be direct-only. No producer, no controls.
    options.selected_tools.clear();
    let catalog = aw_tools::toolset::Toolset::builder()
        .only([FsTool::Bread])
        .build()
        .unwrap();
    let agent = configure_with_toolset(builder(), actor.clone(), &options, &catalog)
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(agent.registered_tool_names(), ["bread"]);
    options.selected_tools = vec!["bread".into(), "batch".into()];
    assert!(matches!(
        configure_with_toolset(builder(), actor, &options, &catalog),
        Err(Error::Denied(_))
    ));
}

#[test]
fn selected_tool_limits_ignore_dormant_capabilities_but_validate_when_enabled() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::Workspace);
    options.selected_tools = vec!["read".into()];
    options.limits.schema.patch_bytes = 0;
    options.limits.schema.binary_data_bytes = 0;
    options.limits.schema.binary_read_bytes = 0;
    options.limits.schema.binary_encoded_read_bytes = 0;
    options.limits.edit_text_bytes = 0;
    options.limits.binary_decoded_bytes = 0;
    options.limits.shell_stream_bytes = 0;
    options.limits.jobs.max_active_nodes = 0;
    options.limits.jobs.max_spool_bytes = 0;
    options.limits.grep_work.scan_bytes = 0;
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    assert!(configure(builder, actor.clone(), &options).is_ok());

    for enabled in ["patch", "bwrite", "edit", "grep"] {
        let mut enabled_options = options.clone();
        enabled_options.selected_tools = vec![enabled.into()];
        let builder = Agent::builder(
            Arc::new(ProviderFixture),
            AgentOptions::new("fixture", "model"),
        );
        assert!(
            configure(builder, actor.clone(), &enabled_options).is_err(),
            "enabling {enabled} must validate its own dormant limits"
        );
    }
}

#[test]
fn selected_graph_native_limits_ignore_unregistered_node_capabilities() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::Workspace);
    options.selected_tools = vec!["read".into(), "batch".into()];
    options.limits.grep_work.scan_bytes = 0;
    options.limits.schema.patch_bytes = 0;
    options.limits.schema.binary_data_bytes = 0;
    options.limits.shell_stream_bytes = 0;
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    assert!(configure(builder, actor.clone(), &options).is_ok());

    options.selected_tools = vec!["patch".into(), "batch".into()];
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    assert!(configure(builder, actor, &options).is_err());
}

#[test]
fn direct_only_result_budget_can_be_below_job_status_minimum() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let mut direct = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
    direct.selected_tools = vec!["read".into()];
    direct.limits.result_bytes = 512;
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    assert!(configure(builder, actor.clone(), &direct).is_ok());

    let mut jobs = direct;
    jobs.selected_tools = vec!["read".into(), "batch".into()];
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    let error = match configure(builder, actor, &jobs) {
        Ok(_) => panic!("Job-producing config with a 512-byte result ceiling must fail"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("compact Job status"), "{error}");
}

#[test]
fn configured_limits_narrow_advertised_schema_and_direct_validation() {
    let tree = Tree::new();
    let mut limits = crate::LocalToolLimits::default();
    limits.schema.text_write_bytes = 4;
    limits.schema.patch_bytes = aw_tools::filesystem::schema::MIN_PATCH_BYTES;
    limits.schema.binary_data_bytes = 8;
    limits.schema.binary_edit_ranges = 1;
    limits.schema.read_line_limit = 2;
    limits.result_bytes = 8192;
    limits.shell_stream_bytes = 2048;
    limits.edit_text_bytes = 8;
    limits = limits.validate().unwrap();

    let write = FilesystemTool::local(tree.root().into(), FsTool::Write, limits);
    assert_eq!(
        write.spec().parameters["properties"]["content"]["maxLength"],
        4
    );
    assert!(write
        .validate(&serde_json::json!({"path":"a.txt","content":"12345"}))
        .is_err());

    let read = FilesystemTool::local(tree.root().into(), FsTool::Read, limits);
    assert_eq!(read.spec().parameters["properties"]["lines"]["maximum"], 2);
    assert!(read
        .validate(&serde_json::json!({"path":"a.txt","lines":3}))
        .is_err());

    let patch = FilesystemTool::local(tree.root().into(), FsTool::Patch, limits);
    assert_eq!(
        patch.spec().parameters["properties"]["patch"]["maxLength"],
        aw_tools::filesystem::schema::MIN_PATCH_BYTES
    );
    assert!(patch
        .validate(&serde_json::json!({"patch":"x".repeat(aw_tools::filesystem::schema::MIN_PATCH_BYTES + 1)}))
        .is_err());

    let binary = FilesystemTool::local(tree.root().into(), FsTool::Bwrite, limits);
    assert_eq!(
        binary.spec().parameters["properties"]["data"]["maxLength"],
        8
    );
    assert!(binary
        .validate(&serde_json::json!({"path":"a.bin","data":"AAAAAAAAAAAA","encoding":"base64"}))
        .is_err());

    let edit = FilesystemTool::local(tree.root().into(), FsTool::Edit, limits);
    assert!(edit
        .validate(&serde_json::json!({
            "path":"a.txt",
            "edits":[["12345","6789"]]
        }))
        .is_err());
}

#[test]
fn local_tool_concurrency_graph_width_is_narrowing_only() {
    assert!(crate::LocalToolConcurrency {
        graph_width: 8,
        ..Default::default()
    }
    .validate()
    .is_ok());
    assert!(crate::LocalToolConcurrency {
        graph_width: 9,
        ..Default::default()
    }
    .validate()
    .is_err());
}

#[test]
fn local_tools_off_preserves_embedding_host_tool_policy_and_ignores_local_limits() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let policy = ToolPolicy {
        max_parallel_reads: 64,
        max_parallel_bash: 32,
        allow_parallel_bash: true,
        ..Default::default()
    };
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    )
    .tool_policy(policy);
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::Off);
    // Disabled local tools must not validate or publish unrelated local runtime
    // ceilings into the embedding host's global ToolPolicy.
    options.concurrency.graph_width = usize::MAX;
    options.limits.result_bytes = 1;
    let mut agent = configure(builder, actor, &options)
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(agent.tool_parallelism().max_parallel_reads, 64);
    assert_eq!(agent.tool_parallelism().max_parallel_shell, 32);
    agent.set_max_parallel_reads(128).unwrap();
    assert_eq!(agent.tool_parallelism().max_parallel_reads, 128);
}

#[test]
fn configured_parallel_ceiling_cannot_be_widened_after_build() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
    options.selected_tools = vec!["read".into()];
    options.concurrency = crate::LocalToolConcurrency {
        graph_width: 2,
        parallelism: aw_agent_core::ToolParallelism {
            max_parallel_reads: 2,
            allow_parallel_shell: false,
            max_parallel_shell: 1,
        },
    };
    let mut agent = configure(builder, actor, &options)
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(agent.tool_parallelism().max_parallel_reads, 2);
    assert!(!agent.tool_parallelism().allow_parallel_shell);

    assert!(agent.set_max_parallel_reads(3).is_err());
    assert_eq!(agent.tool_parallelism().max_parallel_reads, 2);
    assert!(agent.set_parallel_bash(true, 1).is_err());
    assert!(!agent.tool_parallelism().allow_parallel_shell);

    agent.set_max_parallel_reads(1).unwrap();
    assert_eq!(agent.tool_parallelism().max_parallel_reads, 1);
}

#[test]
fn local_tool_limits_reject_caller_owned_schema_capability_flags() {
    let mut limits = crate::LocalToolLimits::default();
    limits.schema.parallel_reads = false;
    assert!(
        limits.validate().is_ok(),
        "parallel_reads is a static AW schema capability independent of live scheduler ceilings"
    );
    let mut limits = crate::LocalToolLimits::default();
    limits.schema.typed_media = true;
    assert!(limits.validate().is_err());

    let mut limits = crate::LocalToolLimits::default();
    limits.job_profile.read_page_default_bytes = 1;
    limits.job_profile.read_page_max_bytes = 1;
    assert!(
        limits.validate().is_ok(),
        "a one-byte raw jobs_read page is independent of the serialized result envelope"
    );
}

#[tokio::test]
async fn mcp_binary_read_is_complete_object_only_under_tight_result_budget() {
    let tree = Tree::new();
    fs::write(tree.path("blob.bin"), vec![0x5a; 7000]).unwrap();
    let limits = crate::LocalToolLimits {
        result_bytes: 8192,
        ..Default::default()
    }
    .validate()
    .unwrap();
    let output = FilesystemTool::local(tree.root().into(), FsTool::Bread, limits)
        .execute(
            context(),
            &serde_json::json!({
                "path":"blob.bin","offset":0,"limit":7000,"format":"mcp"
            }),
        )
        .await
        .unwrap();
    assert!(output.is_error);
    assert!(output.content.contains("format=mcp complete object"));
    assert!(output.content.contains("base64/hex byte windows"));
}

#[tokio::test]
async fn encoded_and_decoded_binary_limits_are_independently_narrowable() {
    let tree = Tree::new();
    let mut limits = crate::LocalToolLimits::default();
    limits.schema.binary_data_bytes = 32;
    limits.binary_decoded_bytes = 4;
    let limits = limits.validate().unwrap();
    let tool = FilesystemTool::local(tree.root().into(), FsTool::Bwrite, limits);

    let accepted = tool
        .execute(
            context(),
            &serde_json::json!({
                "path":"ok.bin","data":"01020304","encoding":"hex"
            }),
        )
        .await
        .unwrap();
    assert!(!accepted.is_error, "{}", accepted.content);
    assert_eq!(fs::read(tree.path("ok.bin")).unwrap(), [1, 2, 3, 4]);

    assert!(tool
        .execute(
            context(),
            &serde_json::json!({
                "path":"too-large.bin","data":"0102030405","encoding":"hex"
            }),
        )
        .await
        .is_err());
    assert!(!tree.path("too-large.bin").exists());

    let mut encoded = crate::LocalToolLimits::default();
    encoded.schema.binary_data_bytes = 4;
    encoded.binary_decoded_bytes = 16;
    let encoded = encoded.validate().unwrap();
    let tool = FilesystemTool::local(tree.root().into(), FsTool::Bwrite, encoded);
    assert!(tool
        .execute(
            context(),
            &serde_json::json!({
                "path":"wire-too-large.bin","data":"010203","encoding":"hex"
            }),
        )
        .await
        .is_err());
    assert!(!tree.path("wire-too-large.bin").exists());
}

#[tokio::test]
async fn narrowed_read_defaults_remain_valid_and_use_host_ceilings() {
    let tree = Tree::new();
    fs::write(tree.path("lines.txt"), "a\nb\nc\n").unwrap();
    fs::write(tree.path("blob.bin"), b"0123456789abcdef").unwrap();
    let mut limits = crate::LocalToolLimits::default();
    limits.schema.read_line_limit = 2;
    limits.schema.binary_read_bytes = 12;
    limits.schema.binary_encoded_read_bytes = 8;
    limits.result_bytes = 8192;
    let limits = limits.validate().unwrap();

    let read = FilesystemTool::local(tree.root().into(), FsTool::Read, limits)
        .execute(
            context(),
            &serde_json::json!({"path":"lines.txt","numbered":false}),
        )
        .await
        .unwrap();
    assert!(!read.is_error, "{}", read.content);
    assert!(
        read.truncated,
        "two-line host default must page a three-line file"
    );
    let read_page: serde_json::Value = serde_json::from_str(&read.content).unwrap();
    assert_eq!(read_page["status"], "more");
    assert_eq!(read_page["next"]["line"], 3);

    let bread = FilesystemTool::local(tree.root().into(), FsTool::Bread, limits)
        .execute(
            context(),
            &serde_json::json!({"path":"blob.bin","format":"base64"}),
        )
        .await
        .unwrap();
    assert!(!bread.is_error, "{}", bread.content);
    let page: serde_json::Value = serde_json::from_str(&bread.content).unwrap();
    assert_eq!(page["bytes"], 8);
    assert_eq!(page["next_offset"], 8);
    assert_eq!(page["status"], "more offset=8");
}

#[tokio::test]
async fn configured_result_ceiling_bounds_read_search_and_binary_results() {
    let tree = Tree::new();
    fs::write(tree.path("long.txt"), "x\n".repeat(5000)).unwrap();
    for i in 0..1000 {
        fs::write(tree.path(&format!("item-{i:03}.txt")), "x").unwrap();
    }
    fs::write(tree.path("blob.bin"), vec![0x5a; 12_000]).unwrap();
    let limits = crate::LocalToolLimits {
        result_bytes: 8192,
        ..Default::default()
    }
    .validate()
    .unwrap();

    let read = FilesystemTool::local(tree.root().into(), FsTool::Read, limits)
        .execute(
            context(),
            &serde_json::json!({"path":"long.txt","numbered":false}),
        )
        .await
        .unwrap();
    assert!(
        read.content.len() <= limits.result_bytes,
        "{}",
        read.content.len()
    );
    assert!(read.truncated);

    let listing = FilesystemTool::local(tree.root().into(), FsTool::Ls, limits)
        .execute(context(), &serde_json::json!({"path":".","limit":4096}))
        .await
        .unwrap();
    assert!(listing.content.len() <= limits.result_bytes);
    assert!(listing.truncated);

    let binary_tool = FilesystemTool::local(tree.root().into(), FsTool::Bread, limits);
    let mut offset = 0u64;
    let mut reconstructed = Vec::new();
    let mut pages = 0usize;
    loop {
        let binary = binary_tool
            .execute(
                context(),
                &serde_json::json!({
                    "path":"blob.bin","offset":offset,"limit":4096,"format":"base64"
                }),
            )
            .await
            .unwrap();
        assert!(!binary.is_error, "{}", binary.content);
        assert!(binary.content.len() <= limits.result_bytes);
        let body: serde_json::Value = serde_json::from_str(&binary.content).unwrap();
        reconstructed.extend(
            base64::engine::general_purpose::STANDARD
                .decode(body["data"].as_str().unwrap())
                .unwrap(),
        );
        pages += 1;
        match body.get("next_offset").and_then(serde_json::Value::as_u64) {
            Some(next) => {
                assert!(next > offset, "binary continuation must advance");
                assert_eq!(body["status"], format!("more offset={next}"));
                offset = next;
            }
            None => break,
        }
    }
    assert!(pages > 1, "tight result ceiling must create binary pages");
    assert_eq!(reconstructed, vec![0x5a; 12_000]);
}

#[tokio::test]
async fn live_invocation_result_budget_preserves_direct_paging_cursors() {
    let tree = Tree::new();
    fs::write(tree.path("long.txt"), "line-value\n".repeat(2000)).unwrap();
    for i in 0..500 {
        fs::write(tree.path(&format!("item-{i:03}.txt")), b"x").unwrap();
    }
    fs::write(tree.path("blob.bin"), vec![0x5a; 4096]).unwrap();
    let limits = crate::LocalToolLimits::default();
    let mut ctx = context();
    ctx.result_budget_bytes = 1024;

    let read = FilesystemTool::local(tree.root().into(), FsTool::Read, limits)
        .execute(
            ctx.clone(),
            &serde_json::json!({"path":"long.txt","numbered":false}),
        )
        .await
        .unwrap();
    assert!(read.content.len() <= ctx.result_budget_bytes);
    assert!(read.truncated);
    let read_page: serde_json::Value = serde_json::from_str(&read.content).unwrap();
    assert_eq!(read_page["status"], "more");
    assert!(read_page["next"]["line"]
        .as_u64()
        .is_some_and(|line| line > 1));

    let listing = FilesystemTool::local(tree.root().into(), FsTool::Ls, limits)
        .execute(ctx.clone(), &serde_json::json!({"path":".","limit":4096}))
        .await
        .unwrap();
    assert!(listing.content.len() <= ctx.result_budget_bytes);
    assert!(listing.truncated);
    assert!(listing
        .content
        .lines()
        .any(|line| line.starts_with("more offset=")));

    let binary = FilesystemTool::local(tree.root().into(), FsTool::Bread, limits)
        .execute(
            ctx,
            &serde_json::json!({
                "path":"blob.bin","offset":0,"limit":4096,"format":"base64"
            }),
        )
        .await
        .unwrap();
    assert!(binary.content.len() <= 1024);
    let page: serde_json::Value = serde_json::from_str(&binary.content).unwrap();
    let next = page["next_offset"]
        .as_u64()
        .expect("tight binary page must advance");
    assert!(next > 0 && next < 4096);
    assert_eq!(page["status"], format!("more offset={next}"));
}

#[test]
fn concurrent_root_listing_keeps_independent_cursors() {
    let dir = Tree::new();
    for n in 0..200 {
        fs::write(dir.path(&format!("file{n:03}.txt")), b"x").unwrap();
    }
    let root = dir.root();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            let root = root.clone();
            scope.spawn(move || {
                for _ in 0..15 {
                    let listing = root.list_with_limit("", 512).unwrap();
                    assert_eq!(listing.entries.len(), 200, "root dir cursor raced");
                    assert!(!listing.incomplete);
                }
            });
        }
    });
}
#[test]
fn cooperative_cross_process_writer_helper() {
    let Ok(path) = std::env::var("AW_TOOL_MUTATION_CHILD_ROOT") else {
        return;
    };
    let root = aw_platform::scoped_fs::Root::open(&PathBuf::from(path)).unwrap();
    let _guard = root.lock_mutations(&["shared.txt".to_string()]).unwrap();
    let original = root.read_bytes("shared.txt", 16384).unwrap();
    let mut after = original.clone();
    after.push(b'X');
    root.stage_update("shared.txt", &original, &after, &|| false)
        .unwrap()
        .commit()
        .unwrap();
}
#[test]
fn independent_aw_processes_do_not_lose_successful_mutations() {
    let dir = Tree::new();
    fs::write(dir.path("shared.txt"), "start").unwrap();
    let executable = std::env::current_exe().unwrap();
    let mut children = (0..6)
        .map(|_| {
            std::process::Command::new(&executable)
                .arg("--exact")
                .arg("tool_tests::cooperative_cross_process_writer_helper")
                .env("AW_TOOL_MUTATION_CHILD_ROOT", &dir.0)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("spawn independent AW tool process")
        })
        .collect::<Vec<_>>();
    for child in children.drain(..) {
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let body = fs::read(dir.path("shared.txt")).unwrap();
    assert_eq!(
        body.iter().filter(|&&b| b == b'X').count(),
        6,
        "every acknowledged insert survives"
    );
}

#[tokio::test]
async fn find_global_topn_sort_and_unreadable_candidate() {
    let dir = Tree::new();
    fs::create_dir_all(dir.path("a")).unwrap();
    fs::write(dir.path("a/first.rs"), "FIRST").unwrap();
    fs::write(dir.path("z.rs"), "SECOND").unwrap();
    let ls = native(dir.root(), FsTool::Find);
    let res = call(&ls, json!({"glob":"**/*.rs","limit":1,"sort":"path"})).await;
    assert!(
        res.content.starts_with("f  a/first.rs\n"),
        "{}",
        res.content
    );
    assert!(res.truncated);
    assert!(res.content.contains("more offset="));
    // Preserve precise nanosecond mtime sort, even for same-second writes.
    let newer = dir.path("z.rs");
    std::thread::sleep(std::time::Duration::from_millis(15));
    fs::write(&newer, "NEWEST").unwrap();
    let res = call(&ls, json!({"glob":"**/*.rs","limit":1,"sort":"mtime"})).await;
    assert!(res.content.starts_with("f  z.rs\n"), "{}", res.content);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let a = dir.path("a/first.rs");
        fs::set_permissions(&a, fs::Permissions::from_mode(0o0)).unwrap();
        let res = call(&ls, json!({"glob":"**/*.rs","limit":2,"sort":"path"})).await;
        assert_eq!(
            res.content
                .lines()
                .filter(|line| line.starts_with("f  "))
                .count(),
            2
        );
        fs::set_permissions(&a, fs::Permissions::from_mode(0o600)).unwrap();
    }
}
#[tokio::test]
async fn find_can_ignore_git_and_hidden_files() {
    let dir = Tree::new();
    fs::create_dir_all(dir.path("target")).unwrap();
    fs::create_dir_all(dir.path("src")).unwrap();
    fs::write(dir.path(".gitignore"), "target/\n").unwrap();
    fs::write(dir.path("target/generated.rs"), "ignored\n").unwrap();
    fs::write(dir.path("src/lib.rs"), "useful\n").unwrap();
    fs::write(dir.path(".hidden.rs"), "hidden\n").unwrap();
    let ls = native(dir.root(), FsTool::Find);
    let result = call(
        &ls,
        json!({"glob":"**/*.rs","gitignore":true,
        "kind":"file"}),
    )
    .await;
    assert_eq!(result.content, "f  src/lib.rs\n");
}
#[tokio::test]
async fn grep_filters_exact_file_and_classifies_binary_consistently() {
    let dir = Tree::new();
    fs::write(dir.path("code.rs"), "NEEDLE\n").unwrap();
    fs::write(dir.path("binary.txt"), b"NEEDLE\0ALSO\x1b[31m\n").unwrap();
    fs::create_dir(dir.path("target")).unwrap();
    fs::write(dir.path("target/generated.rs"), "NEEDLE\n").unwrap();
    fs::write(dir.path("target/.gitignore"), "!generated.rs\n").unwrap();
    fs::write(dir.path(".gitignore"), "code.rs\ntarget/\n").unwrap();
    let root = dir.root();
    let grep = native(root.clone(), FsTool::Grep);
    let wrong_glob = call(
        &grep,
        json!({"path":"code.rs","pattern":"NEEDLE",
        "glob":"*.py","mode":"files"}),
    )
    .await;
    assert_eq!(wrong_glob.content, "");
    let ignored = call(
        &grep,
        json!({"path":"code.rs","pattern":"NEEDLE",
        "gitignore":true,"mode":"files"}),
    )
    .await;
    assert_eq!(ignored.content, "");
    for (path, expected) in [
        ("target/generated.rs", ""),
        ("target", "target/generated.rs\n"),
    ] {
        let page = call(
            &grep,
            json!({"path":path,"pattern":"NEEDLE","gitignore":true,"mode":"files"}),
        )
        .await;
        assert_eq!(page.content, expected);
    }
    let all = call(&grep, json!({"pattern":"NEEDLE","mode":"files"})).await;
    assert_eq!(all.content, "code.rs\ntarget/generated.rs\n");
    let reader = native(root, FsTool::Read);
    let invalid = call(&reader, json!({"path":"binary.txt"})).await;
    assert!(invalid.is_error);
}
#[cfg(unix)]
#[tokio::test]
async fn canonical_write_does_not_require_read_permission_on_existing_file() {
    use std::os::unix::fs::PermissionsExt;
    let tree = Tree::new();
    fs::write(tree.path("write_only.txt"), b"secret").unwrap();
    fs::set_permissions(
        tree.path("write_only.txt"),
        fs::Permissions::from_mode(0o200),
    )
    .unwrap();
    let write = native(tree.root(), FsTool::Write);
    let result = write
        .execute(
            context(),
            &json!({"path":"write_only.txt",
        "content":"published"}),
        )
        .await;
    match result {
        Ok(output) => assert!(!output.is_error, "{}", output.content),
        Err(error) => panic!("write-only target failed: {error:?}"),
    }
    let mode = fs::metadata(tree.path("write_only.txt"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o200);
    fs::set_permissions(
        tree.path("write_only.txt"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    assert_eq!(fs::read(tree.path("write_only.txt")).unwrap(), b"published");
}
#[test]
fn queued_direct_writes_observe_parent_cancellation() {
    let tree = Tree::new();
    let write = native(tree.root(), FsTool::Write);
    let mut ctx = context();
    let parent = CancellationToken::new();
    ctx.execution_scope = Some(
        ExecutionOwnershipScope::from_trusted_host("/d:0/i:0/p:0/a:0/t:1/j:g/n:1", parent.clone())
            .unwrap(),
    );
    // The first worker starts after the write is queued. Only its parent stops.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .on_thread_start(move || parent.cancel())
        .build()
        .unwrap();
    let args = json!({"path":"file.txt","content":"new"});
    let result = runtime.block_on(write.execute(ctx.clone(), &args));
    assert!(!ctx.cancellation.is_cancelled());
    assert!(!tree.path("file.txt").exists());
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[tokio::test]
async fn canonical_writes_never_treat_unknown_preconditions_as_unconditional() {
    let dir = Tree::new();
    let root = dir.root();
    let text = native(root.clone(), FsTool::Write);
    let first = call(&text, json!({"path":"file.txt","content":"same"})).await;
    assert!(!first.is_error);
    #[cfg(unix)]
    let before = fs::metadata(dir.path("file.txt")).unwrap();
    let again = call(&text, json!({"path":"file.txt","content":"same"})).await;
    assert_eq!(again.content, "ok");
    #[cfg(unix)]
    let after = fs::metadata(dir.path("file.txt")).unwrap();
    assert_eq!(fs::read(dir.path("file.txt")).unwrap(), b"same");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_ne!(
            before.ino(),
            after.ino(),
            "write-only canonical publication must not be an equality oracle"
        );
    }
    for args in [
        json!(["file.txt", "other"]),
        json!({"path":"file.txt","content":"other","create_only":true}),
        json!({"path":"file.txt","content":"other","expected_sha256":"0".repeat(64)}),
    ] {
        assert!(text.validate(&args).is_err());
        assert!(text.execute(context(), &args).await.is_err());
    }
    assert_eq!(fs::read(dir.path("file.txt")).unwrap(), b"same");
    let binary = native(root, FsTool::Bwrite);
    let first = call(&binary, json!({"path":"file.bin","data":"AQID"})).await;
    assert!(!first.is_error);
    let noop = call(&binary, json!({"path":"file.bin","data":"AQID"})).await;
    assert_eq!(noop.content, "ok");
}
#[tokio::test]
async fn mcp_format_accepts_complete_file_only_and_preserves_mime() {
    let dir = Tree::new();
    fs::write(dir.path("small.png"), b"\x89PNG\r\n\x1a\nbinary-payload").unwrap();
    let read = native(dir.root(), FsTool::Bread);
    let result = call(&read, json!({"path":"small.png","format":"mcp"})).await;
    assert!(!result.is_error);
    let value: Value = serde_json::from_str(&result.content).unwrap();
    assert_eq!(value["type"], "image");
    assert_eq!(value["mime_type"], "image/png");
    assert_eq!(value["mime_source"], "signature");
    assert_eq!(value["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(value["transport"], "encoded_json");
    assert!(read
        .validate(&json!({"path":"small.png","format":"mcp","offset":1}))
        .is_err());
    let small = call(&read, json!({"path":"small.png","format":"mcp","limit":2})).await;
    assert!(small.is_error);
}
#[tokio::test]
async fn encoded_media_never_trusts_filename_extension() {
    let tree = Tree::new();
    fs::write(tree.path("spoof.png"), b"not a valid PNG signature").unwrap();
    let read = native(tree.root(), FsTool::Bread);
    let out = call(&read, json!({"path":"spoof.png","format":"mcp"})).await;
    assert!(!out.is_error, "{}", out.content);
    let result: Value = serde_json::from_str(&out.content).unwrap();
    assert_eq!(result["type"], "resource");
    assert_eq!(result["mime_type"], "application/octet-stream");
    assert_eq!(result["mime_source"], "fallback");
    assert_eq!(result["transport"], "encoded_json");
}
#[tokio::test]
async fn strict_patch_failure_cleans_staged_files_and_empty_parent_directories() {
    let dir = Tree::new();
    fs::write(dir.path("exists.txt"), "old\n").unwrap();
    let patch = native(dir.root(), FsTool::Patch);
    let failed=call(&patch,json!({"patch":
        "*** Begin Patch\n*** Add File: nested/deep/new.txt\n+hello\n*** Add File: exists.txt\n+overwrite\n*** End Patch\n"})).await;
    assert!(failed.is_error);
    assert!(!dir.path("nested/deep/new.txt").exists());
    assert!(
        !dir.path("nested").exists(),
        "aborted strict patch left an empty directory"
    );
    assert_eq!(fs::read_to_string(dir.path("exists.txt")).unwrap(), "old\n");
}
#[tokio::test]
async fn skipped_text_prefix_has_finite_32mib_budget() {
    let dir = Tree::new();
    // The selected line is tiny, but an unrestricted seek would scan many GiB.
    let mut bytes = vec![b'X'; 32 * 1024 * 1024 + 64];
    bytes.extend_from_slice(b"\nfound\n");
    fs::write(dir.path("huge.txt"), bytes).unwrap();
    let reader = native(dir.root(), FsTool::Read);
    let result = call(&reader, json!({"path":"huge.txt","line":2,"lines":1})).await;
    assert!(result.is_error);
    assert!(result.content.contains("32 MiB"), "{}", result.content);
}
#[tokio::test]
async fn grep_total_scan_budget_is_reported_and_not_silent() {
    let dir = Tree::new();
    // One directory of 33 MiB total: exceeding a call's 32 MiB scan budget.
    for n in 0..34 {
        fs::write(
            dir.path(&format!("file{n:03}.txt")),
            vec![b'Q'; 1024 * 1024 - 10],
        )
        .unwrap();
    }
    let grep = native(dir.root(), FsTool::Grep);
    let response = call(&grep, json!({"pattern":"missing","mode":"files"})).await;
    assert!(response.truncated);
    assert!(
        response.content.contains("incomplete budget"),
        "{}",
        response.content
    );
}
#[test]
fn selected_job_surface_without_explicit_producer_fails_closed() {
    struct ProviderFixture;
    impl aw_agent_core::Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [aw_agent_core::Message],
            _: &'a str,
            _: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async { Err(aw_agent_core::Error::Protocol("provider unused")) })
        }
    }
    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let provider = Arc::new(ProviderFixture);
    for selection in [
        vec!["batch".into()],
        vec!["jobs_get".into()],
        vec!["job_start".into()],
        vec!["job_list".into()],
        vec!["job_list".into(), "read".into()],
    ] {
        let builder = Agent::builder(provider.clone(), AgentOptions::new("test", "model"));
        let mut options = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
        options.selected_tools = selection;
        assert!(configure(builder, actor.clone(), &options).is_err());
    }

    let builder = Agent::builder(provider.clone(), AgentOptions::new("test", "model"));
    let mut controls = LocalToolOptions::new(tree.path("no-filesystem"), ToolMode::Off);
    controls.selected_tools = vec!["jobs_get".into()];
    controls.durable_jobs = true;
    let configured = configure_with_runtime(builder, actor.clone(), &controls).unwrap();
    assert!(configured.job_runtime.is_some());
    let agent = configured.builder.build().unwrap();
    assert_eq!(agent.tool_specs().len(), 1);
    assert_eq!(agent.tool_specs()[0].name, "jobs_get");
    assert_eq!(agent.registered_tool_names(), ["jobs_get"]);
    assert!(!controls.root.exists());

    let builder = Agent::builder(provider, AgentOptions::new("test", "model"));
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
    options.selected_tools = vec!["batch".into(), "read".into()];
    assert!(configure(builder, actor, &options).is_ok());
}

#[cfg(unix)]
#[test]
fn selecting_shell_implicitly_includes_only_required_job_controls() {
    struct ProviderFixture;
    impl aw_agent_core::Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [aw_agent_core::Message],
            _: &'a str,
            _: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async { Err(aw_agent_core::Error::Protocol("provider unused")) })
        }
    }
    let Some(bash) = std::env::var_os("AW_BASH").map(PathBuf::from) else {
        return;
    };
    let temp = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = aw_agent_core::Agent::builder(
        Arc::new(ProviderFixture),
        aw_agent_core::AgentOptions::new("fixture", "model"),
    );
    let mut options = LocalToolOptions::new(&temp.0, ToolMode::Trusted);
    options.bash = Some(bash);
    options.selected_tools = vec!["bash".into()];
    let agent = configure(builder, actor, &options)
        .unwrap()
        .build()
        .unwrap();
    let names = agent
        .tool_specs()
        .into_iter()
        .map(|spec| spec.name)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(names.contains("bash"));
    assert_eq!(names.len(), 1 + crate::JOB_CONTROL_NAMES.len());
    for &name in crate::JOB_CONTROL_NAMES {
        assert!(names.contains(name), "missing required Job control {name}");
    }
    assert!(!names.contains("batch"));
    assert!(!names.contains("jobs_subscribe"));
    assert!(!names.contains("job_start"));
    assert!(!names.contains("job_restart"));
}

#[cfg(unix)]
#[test]
fn trusted_batch_schema_includes_only_prepared_bash_shellnode() {
    struct ProviderFixture;
    impl aw_agent_core::Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [aw_agent_core::Message],
            _: &'a str,
            _: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async { Err(aw_agent_core::Error::Protocol("provider unused")) })
        }
    }
    let Some(bash) = std::env::var_os("AW_BASH").map(PathBuf::from) else {
        return;
    };
    let temp = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = aw_agent_core::Agent::builder(
        Arc::new(ProviderFixture),
        aw_agent_core::AgentOptions::new("fixture", "model"),
    );
    let mut options = LocalToolOptions::new(&temp.0, ToolMode::Trusted);
    options.bash = Some(bash);
    let agent = configure(builder, actor, &options)
        .unwrap()
        .build()
        .unwrap();
    let specs = agent.tool_specs();
    let constructor = "batch";
    let spec = specs.iter().find(|spec| spec.name == constructor).unwrap();
    let names = spec.parameters["properties"]["ops"]["items"]["prefixItems"][0]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(
        names.contains("bash"),
        "{constructor} must expose prepared bash"
    );
    assert!(!names.contains("pwsh"));
    assert!(!names.contains("powershell"));

    options.require_bash_approval = true;
    // A reviewed Process must fit once, not once for every Graph node.
    options.limits.jobs.max_spool_bytes =
        (options.limits.result_bytes * aw_tools::filesystem::batch::MAX_OPS) as u64;
    options.selected_tools = ["bash", "batch"].map(String::from).into();
    let builder = || {
        aw_agent_core::Agent::builder(
            Arc::new(ProviderFixture),
            aw_agent_core::AgentOptions::new("fixture", "model"),
        )
    };
    let actor = PrincipalId::new("local").unwrap();
    assert!(matches!(
        configure(builder(), actor.clone(), &options),
        Err(Error::Denied(_))
    ));
    options.selected_tools.push("read".into());
    let reviewed = configure_with_runtime(builder(), actor, &options).unwrap();
    let runtime = reviewed.job_runtime.unwrap();
    let agent = reviewed.builder.build().unwrap();
    assert!(agent.requires_native_approval("bash"));
    let bash = agent
        .tool_specs()
        .into_iter()
        .find(|spec| spec.name == "bash")
        .unwrap();
    assert_eq!(
        bash.parameters["properties"]["interactive"],
        json!({"const":false})
    );
    assert!(bash.description.contains("requires owner approval"));
    let batch = agent
        .tool_specs()
        .into_iter()
        .find(|spec| spec.name == "batch")
        .unwrap();
    assert_eq!(
        batch.parameters["properties"]["ops"]["items"]["prefixItems"][0]["enum"],
        json!(["read"])
    );
    assert!(runtime
        .validate_graph(&json!({"ops":[["bash",{"command":"true"}]]}))
        .is_err());
    assert!(runtime
        .validate_graph(&json!({"ops":[["read",{"path":"a"}]]}))
        .is_ok());
}

#[test]
fn graph_excludes_read_only_mutations_and_direct_approval_writes() {
    struct ProviderFixture;
    impl aw_agent_core::Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [aw_agent_core::Message],
            _: &'a str,
            _: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async { Err(aw_agent_core::Error::Protocol("provider unused")) })
        }
    }
    let temp = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = || {
        aw_agent_core::Agent::builder(
            Arc::new(ProviderFixture),
            aw_agent_core::AgentOptions::new("fixture", "model"),
        )
    };
    let options = LocalToolOptions::new(&temp.0, ToolMode::ReadOnly);
    let agent = configure(builder(), actor.clone(), &options)
        .unwrap()
        .build()
        .unwrap();
    let specs = agent.tool_specs();
    assert!(specs.iter().all(|spec| spec.name != question::ASK_USER));
    for constructor in ["batch"] {
        let spec = specs.iter().find(|spec| spec.name == constructor).unwrap();
        let names = spec.parameters["properties"]["ops"]["items"]["prefixItems"][0]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        for name in ["ls", "find", "grep", "read"] {
            assert!(names.contains(name), "missing read node {name}");
        }
        assert!(
            !names.contains("bread"),
            "direct-only bread leaked into Graph schema"
        );
        for name in [
            "write", "edit", "patch", "cp", "mv", "rm", "bwrite", "bedit",
        ] {
            assert!(!names.contains(name), "read-only graph exposed {name}");
        }
    }
    let mut options = LocalToolOptions::new(&temp.0, ToolMode::Workspace);
    options.selected_tools = ["batch", "read", "write"].map(String::from).into();
    options.require_write_approval = true;
    let configured = configure_with_runtime(builder(), actor, &options).unwrap();
    let runtime = configured.job_runtime.unwrap();
    let agent = configured.builder.build().unwrap();
    assert!(agent.tool_specs().iter().any(|spec| spec.name == "write"));
    assert!(runtime
        .validate_graph(&json!({"ops":[["read",{"path":"a"}]]}))
        .is_ok());
    assert!(runtime
        .validate_graph(&json!({"ops":[["write",{"path":"a","content":"x"}]]}))
        .is_err());
}

#[tokio::test]
async fn event_tools_are_exact_host_grants_and_route_only_current_context() {
    struct ProviderFixture;
    impl aw_agent_core::Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [aw_agent_core::Message],
            _: &'a str,
            _: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async { Err(aw_agent_core::Error::Protocol("provider unused")) })
        }
    }

    #[derive(Default)]
    struct Router {
        calls: Mutex<Vec<Value>>,
    }
    impl crate::events::EventRouter for Router {
        fn publish(
            &self,
            ctx: &ToolContext,
            event: &str,
            data: Option<&Value>,
            key: Option<&aw_control::OperationKey>,
        ) -> Result<Value> {
            self.calls.lock().unwrap().push(json!({
                "kind":"publish",
                "operation_key":key,
                "actor":ctx.actor.as_str(),
                "turn":ctx.turn_id,
                "agent":ctx.execution_owner.as_ref().map(|owner| owner.canonical_ref()),
                "event":event,
                "data":data
            }));
            Ok(json!({"status":"published"}))
        }

        fn subscribe(
            &self,
            ctx: &ToolContext,
            subject: &str,
            enabled: bool,
            once: bool,
            key: Option<&aw_control::OperationKey>,
        ) -> Result<Value> {
            self.calls.lock().unwrap().push(json!({
                "kind":"subscribe",
                "operation_key":key,
                "actor":ctx.actor.as_str(),
                "turn":ctx.turn_id,
                "agent":ctx.execution_owner.as_ref().map(|owner| owner.canonical_ref()),
                "subject":subject,
                "enabled":enabled,
                "once":once
            }));
            Ok(json!({"status":"subscribed"}))
        }
    }

    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let router = Arc::new(Router::default());
    let slot = Arc::new(crate::events::EventRouterSlot::default());
    slot.replace(router.clone()).unwrap();

    let builder = aw_agent_core::Agent::builder(
        Arc::new(ProviderFixture),
        aw_agent_core::AgentOptions::new("fixture", "model"),
    );
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::Off);
    options.events = slot.clone();
    options.selected_tools = crate::events::EVENT_TOOL_NAMES
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let agent = configure(builder, actor.clone(), &options)
        .unwrap()
        .build()
        .unwrap();

    let names = agent
        .tool_specs()
        .into_iter()
        .map(|spec| spec.name)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        names,
        crate::events::EVENT_TOOL_NAMES
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    );

    let authority = agent.tool_binding_authority();
    for name in crate::events::EVENT_TOOL_NAMES {
        let binding = authority.permitted_binding(&actor, name).unwrap();
        assert_eq!(binding.effect, ToolEffect::Control);
        assert_eq!(binding.source, aw_agent_core::ToolSource::trusted_host());
        assert_eq!(binding.execution_site, "local");
    }

    let event_tools = crate::events::model_tools(slot.clone());
    let publish = event_tools
        .iter()
        .find(|tool| tool.spec().name == crate::events::EVENTS_PUBLISH)
        .unwrap();
    let publish_args = json!({"event":"#ready","data":{"n":1}});
    let publish_output = publish.execute(context(), &publish_args).await.unwrap();
    assert!(!publish_output.is_error);

    let subscribe = event_tools
        .iter()
        .find(|tool| tool.spec().name == crate::events::EVENTS_SUBSCRIBE)
        .unwrap();
    assert!(subscribe
        .validate(&json!({"subject":"e:#ready","once":"true"}))
        .is_err());
    assert!(subscribe
        .validate(&json!({"subject":"e:#ready","operation_key":"invalid key"}))
        .is_err());
    let subscribe_args = json!({"subject":"e:#ready","once":true,"operation_key":"ready-once"});
    let subscribe_output = subscribe.execute(context(), &subscribe_args).await.unwrap();
    assert!(!subscribe_output.is_error);

    let calls = router.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["agent"], "/d:0/i:0/p:0/a:0");
    assert_eq!(calls[0]["turn"], 1);
    assert_eq!(calls[1]["agent"], "/d:0/i:0/p:0/a:0");
    assert_eq!(calls[1]["enabled"], true);
    assert_eq!(calls[1]["once"], true);
    assert_eq!(calls[1]["operation_key"], "ready-once");

    let builder = aw_agent_core::Agent::builder(
        Arc::new(ProviderFixture),
        aw_agent_core::AgentOptions::new("fixture", "model"),
    );
    let mut unavailable = LocalToolOptions::new(&tree.0, ToolMode::Off);
    unavailable.selected_tools = vec![crate::events::EVENTS_PUBLISH.into()];
    assert!(configure(builder, actor, &unavailable).is_err());
}

#[test]
fn canonical_job_surface_uses_flat_jobs_without_start_or_restart() {
    struct ProviderFixture;
    impl aw_agent_core::Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [aw_agent_core::Message],
            _: &'a str,
            _: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async { Err(aw_agent_core::Error::Protocol("provider unused")) })
        }
    }
    let temp = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = aw_agent_core::Agent::builder(
        Arc::new(ProviderFixture),
        aw_agent_core::AgentOptions::new("fixture", "model"),
    );
    let options = LocalToolOptions::new(&temp.0, ToolMode::ReadOnly);
    let agent = configure(builder, actor, &options)
        .unwrap()
        .build()
        .unwrap();
    let names = agent
        .tool_specs()
        .into_iter()
        .map(|spec| spec.name)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        crate::JOB_CONTROL_NAMES,
        [
            "jobs_list",
            "jobs_get",
            "jobs_read",
            "jobs_ack",
            "jobs_send",
            "jobs_cancel",
        ]
    );
    assert!(names.contains("batch"));
    for &name in crate::JOB_CONTROL_NAMES {
        assert!(names.contains(name), "missing canonical Job tool {name}");
    }
    for legacy in [
        "jobs_subscribe",
        "jobs_control",
        "agent",
        "queue",
        "process",
        "queue_enqueue",
        "queue_update",
        "queue_delete",
        "agent_pause_after_turn",
        "process_close_stdin",
        "process_terminate",
        "job_start",
        "job_list",
        "job_get",
        "job_output",
        "job_ack",
        "job_cancel",
        "job_restart",
    ] {
        assert!(
            !names.contains(legacy),
            "legacy Job tool remained visible: {legacy}"
        );
    }
}

#[test]
fn tool_schemas_cover_dl150_ai_native_surface() {
    let surface: &[(FsTool, &[&str])] = &[
        (
            FsTool::Ls,
            &[
                "path",
                "sort",
                "meta",
                "hidden",
                "gitignore",
                "offset",
                "limit",
                "parallel",
            ],
        ),
        (
            FsTool::Find,
            &[
                "path",
                "glob",
                "regex",
                "depth",
                "kind",
                "mtime",
                "ctime",
                "btime",
                "sort",
                "meta",
                "hidden",
                "gitignore",
                "offset",
                "limit",
                "parallel",
            ],
        ),
        (
            FsTool::Grep,
            &[
                "pattern",
                "path",
                "glob",
                "depth",
                "literal",
                "ignore_case",
                "mode",
                "context",
                "before",
                "after",
                "hidden",
                "gitignore",
                "offset",
                "limit",
                "parallel",
            ],
        ),
        (
            FsTool::Read,
            &["path", "line", "lines", "byte", "numbered", "parallel"],
        ),
        (FsTool::Write, &["path", "content"]),
        (FsTool::Edit, &["path", "edits"]),
        (FsTool::Patch, &["patch"]),
        (
            FsTool::Bread,
            &["path", "offset", "limit", "format", "parallel"],
        ),
        (FsTool::Bwrite, &["path", "data", "encoding"]),
        (FsTool::Bedit, &["path", "edits", "sha256"]),
    ];
    for &(tool, expected) in surface {
        let tool = FilesystemTool::routed(tool, LocalToolLimits::default()).spec();
        for key in expected {
            assert!(
                tool.parameters["properties"].get(key).is_some(),
                "{} missing {key}",
                tool.name
            );
        }
        if tool.name == "edit" {
            let props = &tool.parameters["properties"];
            for key in ["path", "edits"] {
                assert!(props.get(key).is_some(), "edit schema missing {key}");
            }
            for legacy in ["old", "new", "all"] {
                assert!(props.get(legacy).is_none(), "edit schema exposes {legacy}");
            }
        }
        if tool.name == "ls" {
            assert!(tool.parameters["properties"].get("depth").is_none());
            assert!(tool.parameters["properties"].get("pattern").is_none());
        }
    }
}
#[tokio::test]
async fn gitignore_budgets_reject_oversized_files_and_cumulative_work() {
    let dir = Tree::new();
    fs::write(dir.path("matching.txt"), "hello\n").unwrap();
    fs::write(dir.path(".gitignore"), "matching.txt\n").unwrap();
    let root = dir.root();
    let grep = native(root.clone(), FsTool::Grep);
    let filtered = call(
        &grep,
        json!({"pattern":"hello","gitignore":true,"mode":"files"}),
    )
    .await;
    assert_eq!(filtered.content, "");
    fs::write(dir.path(".gitignore"), "x".repeat(64 * 1024 + 1)).unwrap();
    let oversized = call(
        &grep,
        json!({"pattern":"hello","gitignore":true,"mode":"files"}),
    )
    .await;
    assert!(!oversized.is_error, "{}", oversized.content);
    assert!(
        oversized.content.contains("incomplete gitignore"),
        "oversized ignore must preserve safe results and coverage warning"
    );
    // Hundreds of tiny ignore files must be covered by an aggregate
    // budget, independently of the content-matching scan byte ceiling.
    fs::write(dir.path(".gitignore"), "# okay\n").unwrap();
    for depth in 0..258 {
        let sub = format!("d{depth:03}");
        fs::create_dir(dir.path(&sub)).unwrap();
        fs::write(dir.path(&format!("{sub}/.gitignore")), "#ignored\n").unwrap();
    }
    let capped = call(
        &grep,
        json!({"pattern":"hello","gitignore":true,"mode":"files"}),
    )
    .await;
    assert!(!capped.is_error, "{}", capped.content);
    assert!(
        capped.content.contains("incomplete gitignore"),
        "ignore work exhaustion is incomplete, never a hard request failure"
    );
}
#[tokio::test]
async fn text_read_refuses_binary_skipped_prefix() {
    let dir = Tree::new();
    fs::write(dir.path("bad.txt"), b"BAD\0\nGOOD\n").unwrap();
    let reader = native(dir.root(), FsTool::Read);
    let result = call(&reader, json!({"path":"bad.txt","line":2,"lines":1})).await;
    assert!(result.is_error, "{}", result.content);
}
#[test]
fn native_shell_schema_retains_all_arguments() {
    #[cfg(unix)]
    {
        let root = Tree::new();
        let tool = shell::Bash::new(root.0.clone(), PathBuf::from("/usr/bin/env")).unwrap();
        let spec = tool.spec();
        assert_eq!(spec.name, "bash");
        for key in [
            "command",
            "dir",
            "stdin",
            "timeout_secs",
            "max_output_bytes",
            "parallel",
        ] {
            assert!(spec.parameters["properties"].get(key).is_some(), "{key}");
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn unreadable_subtrees_and_files_are_reported_as_incomplete() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Tree::new();
    fs::create_dir_all(dir.path("private")).unwrap();
    fs::write(dir.path("private/secret.txt"), "needle\n").unwrap();
    fs::write(dir.path("accessible.txt"), "needle\n").unwrap();
    let hidden = dir.path("private");
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o000)).unwrap();
    let blocked = fs::read_dir(&hidden).is_err();
    let root = dir.root();
    let ls = native(root.clone(), FsTool::Find);
    let listing = call(&ls, json!({"depth":3,"glob":"**/*.txt"})).await;

    let grep = native(root.clone(), FsTool::Grep);
    let found = call(&grep, json!({"pattern":"needle","mode":"files"})).await;

    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o700)).unwrap();
    if blocked {
        assert!(
            listing.content.contains("incomplete walk"),
            "{}",
            listing.content
        );
        assert!(
            found.content.contains("incomplete walk"),
            "{}",
            found.content
        );
    }
    let restricted = dir.path("restricted.txt");
    fs::write(&restricted, "needle\n").unwrap();
    fs::set_permissions(&restricted, fs::Permissions::from_mode(0o000)).unwrap();
    let unreadable = fs::File::open(&restricted).is_err();
    let found = call(&grep, json!({"pattern":"needle","mode":"files"})).await;

    let content = call(&grep, json!({"pattern":"needle","mode":"content"})).await;
    fs::set_permissions(&restricted, fs::Permissions::from_mode(0o600)).unwrap();
    if unreadable {
        assert!(
            found.content.contains("incomplete walk"),
            "{}",
            found.content
        );
        assert!(content.content.contains("incomplete walk"));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn missing_versus_inaccessible_gitignore_are_distinguished() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Tree::new();
    fs::write(dir.path("hit.txt"), "needle\n").unwrap();
    let ignore = dir.path(".gitignore");
    fs::write(&ignore, "hit.txt\n").unwrap();
    let root = dir.root();
    let grep = native(root, FsTool::Grep);
    let filtered = call(
        &grep,
        json!({"pattern":"needle","gitignore":true,"mode":"files"}),
    )
    .await;
    assert_eq!(filtered.content, "");
    fs::set_permissions(&ignore, fs::Permissions::from_mode(0o000)).unwrap();
    let inaccessible = fs::File::open(&ignore).is_err();
    let files = call(
        &grep,
        json!({"pattern":"needle","gitignore":true,"mode":"files"}),
    )
    .await;
    let content = call(
        &grep,
        json!({"pattern":"needle","gitignore":true,"mode":"content"}),
    )
    .await;
    fs::set_permissions(&ignore, fs::Permissions::from_mode(0o600)).unwrap();
    if inaccessible {
        assert!(
            files.content.contains("incomplete gitignore"),
            "{}",
            files.content
        );
        assert!(content.content.contains("incomplete gitignore"));
    }
    fs::remove_file(ignore).unwrap();
    let absent = call(
        &grep,
        json!({"pattern":"needle","gitignore":true,"mode":"files"}),
    )
    .await;
    assert_eq!(absent.content, "hit.txt\n");
}

#[tokio::test]
async fn grep_preserves_long_matching_line_location_and_pages_beyond_fifty() {
    let tree = Tree::new();
    let long = format!("needle{}\n", "x".repeat(100_000));
    fs::write(tree.path("long.txt"), long).unwrap();
    fs::write(tree.path("many.txt"), "needle\n".repeat(60)).unwrap();
    fs::write(tree.path("other.txt"), "needle\n".repeat(3)).unwrap();
    let grep = native(tree.root(), FsTool::Grep);
    let one = call(
        &grep,
        json!({"path":"long.txt","pattern":"needle","limit":200}),
    )
    .await;
    assert!(one.is_error, "first unrenderable primary hit must fail");
    assert!(
        one.content
            .contains("grep hit/context exceeds result ceiling"),
        "{}",
        one.content
    );

    let all = call(
        &grep,
        json!({"path":"many.txt","pattern":"needle","limit":200,"mode":"content"}),
    )
    .await;
    assert!(!all.is_error, "{}", all.content);
    assert_eq!(all.content.matches(":needle\n").count(), 60);
    assert!(
        all.content.contains("many.txt:60:needle"),
        "{}",
        all.content
    );
    assert!(!all.content.contains("truncated at 50 hits"));
}

#[tokio::test]
async fn native_discovery_does_not_hide_unowned_private_looking_names() {
    let tree = Tree::new();
    fs::write(
        tree.path(".dotlink-321-0123456789abcdef.tmp"),
        "STAGING_SECRET",
    )
    .unwrap();
    fs::write(tree.path(".dotlink-notes.tmp"), "normal").unwrap();
    fs::write(
        tree.path(".aw-stage-321-0123456789abcdef.tmp"),
        "STAGING_SECRET",
    )
    .unwrap();
    fs::write(tree.path("ordinary.txt"), "STAGING_SECRET").unwrap();
    let root = tree.root();
    let ls = native(root.clone(), FsTool::Find);
    let listed = call(&ls, json!({"glob":"**/*","kind":"file","hidden":true})).await;
    assert!(listed.content.lines().any(|line| line == "f  ordinary.txt"));
    assert!(listed
        .content
        .lines()
        .any(|line| line == "f  .dotlink-notes.tmp"));
    assert!(listed
        .content
        .lines()
        .any(|line| line == "f  .dotlink-321-0123456789abcdef.tmp"));
    assert!(listed
        .content
        .lines()
        .any(|line| line == "f  .aw-stage-321-0123456789abcdef.tmp"));
    let grep = native(root, FsTool::Grep);
    let result = call(&grep, json!({"pattern":"STAGING_SECRET","mode":"files"})).await;
    assert_eq!(result.content, "ordinary.txt\n");
}

#[tokio::test]
async fn grep_abbreviated_hit_and_page_limit_both_remain_visible() {
    let tree = Tree::new();
    let long = format!("needle{}\n", "x".repeat(70_000));
    fs::write(tree.path("hits.txt"), format!("{long}needle second\n")).unwrap();
    let grep = native(tree.root(), FsTool::Grep);
    let out = call(
        &grep,
        json!({"path":"hits.txt","pattern":"needle",
        "limit":1,"mode":"content"}),
    )
    .await;
    assert!(!out.is_error, "{}", out.content);
    assert!(out.truncated);
    assert!(out.content.contains("hits.txt:1:"), "{}", out.content);
    assert!(
        out.content.contains(&"x".repeat(70_000)),
        "the complete primary hit must not be replaced with a placeholder"
    );
    assert!(!out.content.contains("matching line omitted"));
    assert!(out.content.contains("more offset=1"), "{}", out.content);
}

#[cfg(unix)]
#[test]
fn privileged_mode_replacement_is_denied() {
    use std::os::unix::fs::PermissionsExt;
    let tree = Tree::new();
    fs::write(tree.path("privileged.sh"), "old").unwrap();
    fs::set_permissions(
        tree.path("privileged.sh"),
        fs::Permissions::from_mode(0o4755),
    )
    .unwrap();
    let root = tree.root();
    let _lock = root.lock_mutations(&["privileged.sh".to_owned()]).unwrap();
    let planned = root.stage_update("privileged.sh", b"old", b"new", &|| false);
    assert!(
        planned.is_err(),
        "must not create privileged executable bytes"
    );
    assert_eq!(fs::read(tree.path("privileged.sh")).unwrap(), b"old");
}

#[cfg(windows)]
#[test]
fn windows_native_shell_identity_is_pwsh() {
    let tree = Tree::new();
    let shell = super::shell::PowerShell::new(
        tree.0.clone(),
        PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
    )
    .unwrap();
    assert_eq!(shell.spec().name, "powershell");
    let modern = super::shell::PowerShell::new(
        tree.0.clone(),
        PathBuf::from("C:/Program Files/PowerShell/7/pwsh.exe"),
    )
    .unwrap();
    assert_eq!(modern.spec().name, "pwsh");
    assert!(super::shell::PowerShell::new(
        tree.0.clone(),
        PathBuf::from("C:/Windows/System32/cmd.exe")
    )
    .is_err());
}

#[tokio::test]
async fn private_mutation_protection_uses_exact_identity_not_filename_shape() {
    let tree = Tree::new();
    let lookalike = ".aw-stage-5-0123456789abcdef.tmp";
    fs::write(tree.path(lookalike), "ordinary\n").unwrap();
    fs::write(tree.path("target.txt"), "old\n").unwrap();
    let root = tree.root();

    let read = native(root.clone(), FsTool::Read);
    let ordinary = call(&read, json!({"path":lookalike,"numbered":false})).await;
    assert_eq!(ordinary.content, "ordinary\n");

    let find = native(root.clone(), FsTool::Find);
    let listed = call(
        &find,
        json!({"path":".","kind":"file","hidden":true,"limit":100}),
    )
    .await;
    assert!(listed.content.contains(lookalike), "{}", listed.content);

    let _guard = root.lock_mutations(&["target.txt".into()]).unwrap();
    let staged = root
        .stage_replace("target.txt", b"new\n", &|| false)
        .unwrap();
    let records = root.private_artifacts().records().unwrap();
    assert_eq!(records.len(), 1);
    let private_path = records[0].name.clone();
    assert!(root.is_private_path(&private_path).unwrap());

    // Syntax validation no longer reserves a magic prefix, but execution must
    // reject the exact owned object by identity.
    let arguments = json!({"path":private_path,"numbered":false});
    assert!(read.validate(&arguments).is_ok());
    let protected = call(&read, arguments).await;
    assert!(
        protected.is_error,
        "actual private stage became model-readable"
    );

    let hidden = call(
        &find,
        json!({"path":".","kind":"file","hidden":true,"limit":100}),
    )
    .await;
    assert!(
        !hidden.content.contains(&private_path),
        "{}",
        hidden.content
    );
    assert!(hidden.content.contains(lookalike), "{}", hidden.content);

    staged.commit().unwrap();
    assert!(root.private_artifacts().records().unwrap().is_empty());
    assert_eq!(fs::read(tree.path("target.txt")).unwrap(), b"new\n");
}

#[tokio::test]
async fn canonical_text_write_rejects_binary_controls_without_creating_file() {
    let tree = Tree::new();
    let tool = native(tree.root(), FsTool::Write);
    let arguments = json!({"path":"fresh/a.txt",
        "content":"hello\u{0000}world"});
    match tool.execute(context(), &arguments).await {
        Err(aw_agent_core::Error::Denied(_)) => {}
        Ok(output) if output.is_error => {}
        other => panic!("binary control write unexpectedly accepted: {other:?}"),
    }
    assert!(!tree.path("fresh").exists());
}
#[tokio::test]
async fn sealed_snapshot_edit_noop_range_may_overlap_real_change() {
    let tree = Tree::new();
    fs::write(tree.path("sample.txt"), "abc").unwrap();
    let edit = native(tree.root(), FsTool::Edit);
    let applied = call(
        &edit,
        json!({"path":"sample.txt","edits":[
            ["ab","ab"],["b","B"]
        ]}),
    )
    .await;
    assert!(!applied.is_error, "{}", applied.content);
    assert_eq!(applied.content, "ok");
    assert_eq!(fs::read_to_string(tree.path("sample.txt")).unwrap(), "aBc");
}
#[tokio::test]
async fn snapshot_edit_tuples_are_independent_order_free_and_one_file() {
    let tree = Tree::new();
    fs::write(tree.path("f.txt"), "alpha beta gamma").unwrap();
    let tool = native(tree.root(), FsTool::Edit);
    let result = call(
        &tool,
        json!({"path":"f.txt","edits":[
            ["alpha","beta"],["beta","X"],["gamma","G"]
        ]}),
    )
    .await;
    assert_eq!(result.content, "ok");
    assert_eq!(fs::read_to_string(tree.path("f.txt")).unwrap(), "beta X G");
    let denied = call(
        &tool,
        json!({"path":"f.txt","edits":[
            ["beta","1"],["beta","2"]
        ]}),
    )
    .await;
    assert!(denied.is_error);
    assert!(denied.content.contains("overlap"));
    assert_eq!(fs::read_to_string(tree.path("f.txt")).unwrap(), "beta X G");
    let no_op = call(&tool, json!({"path":"f.txt","edits":[["X","X"]]})).await;
    assert_eq!(no_op.content, "unchanged");
    let unknown = call(&tool, json!({"path":"f.txt","edits":[["MISSING","x"]]})).await;
    assert!(unknown.is_error);
}
#[tokio::test]
async fn edit_requires_one_snapshot_and_explicit_all_for_repeated_matches() {
    let tree = Tree::new();
    fs::write(tree.path("file.txt"), "a a a").unwrap();
    let edit = native(tree.root(), FsTool::Edit);
    let ambiguous = call(&edit, json!({"path":"file.txt","edits":[["a","b"]]})).await;
    assert!(ambiguous.is_error);
    assert_eq!(fs::read_to_string(tree.path("file.txt")).unwrap(), "a a a");
    let applied = call(&edit, json!({"path":"file.txt","edits":[["a","b",true]]})).await;
    assert_eq!(applied.content, "ok");
    assert_eq!(fs::read_to_string(tree.path("file.txt")).unwrap(), "b b b");
    assert!(edit
        .validate(&json!({"path":"file.txt","old":"b","new":"c"}))
        .is_err());
    assert!(edit
        .validate(&json!({"edits":[{"path":"file.txt","old_text":"b","new_text":"c"}]}))
        .is_err());
}

#[tokio::test]
async fn codex_patch_eof_and_mixed_line_endings_adapt_from_dotlink() {
    let tree = Tree::new();
    fs::write(tree.path("mixed.txt"), b"head\r\nold\ntail\r\n").unwrap();
    fs::write(tree.path("repeat.txt"), b"same\nsame\n").unwrap();
    let patch = native(tree.root(), FsTool::Patch);
    let crlf=call(&patch,json!({"patch":
        "*** Begin Patch\n*** Update File: mixed.txt\n@@\n head\n-old\n+new\n tail\n*** End Patch\n"
    })).await;
    assert!(!crlf.is_error, "{}", crlf.content);
    assert_eq!(
        fs::read(tree.path("mixed.txt")).unwrap(),
        b"head\r\nnew\ntail\r\n"
    );
    let eof=call(&patch,json!({"patch":
        "*** Begin Patch\n*** Update File: repeat.txt\n@@\n-same\n+last\n*** End of File\n*** End Patch\n"
    })).await;
    assert!(!eof.is_error, "{}", eof.content);
    assert_eq!(fs::read(tree.path("repeat.txt")).unwrap(), b"same\nlast\n");
    let add = call(
        &patch,
        json!({"patch":
            "*** Begin Patch\r\n*** Add File: crlf.txt\r\n+one\r\n+\r\n+two\r\n*** End Patch\r\n"
        }),
    )
    .await;
    assert!(!add.is_error, "{}", add.content);
    assert_eq!(
        fs::read(tree.path("crlf.txt")).unwrap(),
        b"one\r\n\r\ntwo\r\n"
    );
}

#[tokio::test]
async fn binary_streamed_multi_range_handles_insert_delete_and_sha_precondition() {
    use sha2::Digest;
    let tree = Tree::new();
    let mut original = vec![b'A'; 4 * 1024 * 1024];
    original[10..14].copy_from_slice(b"WXYZ");
    fs::write(tree.path("blob.bin"), &original).unwrap();
    let sha = format!("{:x}", sha2::Sha256::digest(&original));
    let tool = native(tree.root(), FsTool::Bedit);
    let out = call(
        &tool,
        json!({"path":"blob.bin","sha256":sha,
            "edits":[
                {"offset":10,"length":4,"data":"QkM="},
                {"offset":1024,"length":0,"data":"WA=="},
                {"offset":2000,"length":10,"data":""}
            ]
        }),
    )
    .await;
    assert!(!out.is_error, "{}", out.content);
    assert_eq!(out.content, "ok");
    let result = fs::read(tree.path("blob.bin")).unwrap();
    assert_eq!(&result[10..12], b"BC");
    assert_eq!(result[1022], b'X');
    assert_eq!(result[1023], b'A');
    assert_eq!(result.len(), original.len() - 4 + 2 + 1 - 10);
    let stale = call(
        &tool,
        json!({"path":"blob.bin","sha256":sha,
        "edits":[{"offset":5,"length":1,"data":"WA=="}]}),
    )
    .await;
    assert!(stale.is_error);
}

#[tokio::test]
async fn search_incomplete_reasons_and_ambiguous_path_labels_are_explicit() {
    let tree = Tree::new();
    fs::write(tree.path("foo:bar.txt"), "REVIEW\n").unwrap();
    let grep = native(tree.root(), FsTool::Grep);
    let page = call(
        &grep,
        json!({"path":".","pattern":"REVIEW","mode":"content"}),
    )
    .await;
    assert!(!page.is_error, "{}", page.content);
    assert!(
        page.content.contains("\"foo:bar.txt\":1:REVIEW"),
        "{}",
        page.content
    );
    let files = call(&grep, json!({"path":".","pattern":"REVIEW","mode":"files"})).await;
    assert_eq!(files.content, r#""foo:bar.txt""#.to_string() + "\n");
    assert!(!files.truncated);
}

#[tokio::test]
async fn directory_grep_reports_oversize_skipped_files_as_incomplete() {
    let tree = Tree::new();
    let mut source = vec![b'x'; 1024 * 1024 + 2];
    source.extend_from_slice(
        b"
REVIEW_NEEDLE
",
    );
    fs::write(tree.path("oversize.txt"), source).unwrap();
    let grep = native(tree.root(), FsTool::Grep);
    let result = call(
        &grep,
        json!({"path":".","pattern":"REVIEW_NEEDLE",
        "mode":"files","limit":100}),
    )
    .await;
    assert!(!result.is_error, "{}", result.content);
    assert!(result.truncated);
    assert!(
        result.content.contains("incomplete budget"),
        "{}",
        result.content
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn grep_retains_hit_when_long_path_context_exceeds_output_budget() {
    let tree = Tree::new();
    let mut dir = String::new();
    for number in 0..17 {
        if !dir.is_empty() {
            dir.push('/');
        }
        dir.push_str(&format!("{number:03}{}", "z".repeat(225)));
    }
    fs::create_dir_all(tree.path(&dir)).unwrap();
    let path = format!("{dir}/hit.txt");
    let text = (0..17)
        .map(|line| {
            format!(
                "{}{}
",
                "a".repeat(2000),
                if line == 8 { "NEEDLE" } else { "" }
            )
        })
        .collect::<String>();
    fs::write(tree.path(&path), text).unwrap();
    let grep = native(tree.root(), FsTool::Grep);
    let result = call(
        &grep,
        json!({"path":path,"pattern":"NEEDLE",
        "before":8,"after":8,"limit":1}),
    )
    .await;
    assert!(result.is_error);
    assert!(
        result
            .content
            .contains("grep hit/context exceeds result ceiling"),
        "{}",
        result.content
    );
}

#[tokio::test]
async fn lifecycle_copy_exact_files_directories_and_symlinks_without_overwrite() {
    let tree = Tree::new();
    fs::create_dir_all(tree.path("src/nested")).unwrap();
    fs::write(tree.path("src/nested/code.rs"), b"canonical").unwrap();
    let root = tree.root();
    let cp = native(root.clone(), FsTool::Copy);
    let copied = call(
        &cp,
        json!({"from":"src/nested/code.rs",
        "to":"copies/final.rs"}),
    )
    .await;
    assert_eq!(copied.content, "ok");
    assert_eq!(
        fs::read(tree.path("copies/final.rs")).unwrap(),
        b"canonical"
    );
    let duplicate = call(
        &cp,
        json!({"from":"src/nested/code.rs",
        "to":"copies/final.rs"}),
    )
    .await;
    assert!(duplicate.is_error, "must not overwrite");
    assert_eq!(
        fs::read(tree.path("copies/final.rs")).unwrap(),
        b"canonical"
    );
    assert!(
        cp.validate(&json!({"from":"src","to":"src/copy"})).is_err(),
        "cannot copy source directory inside itself"
    );
    assert!(cp
        .validate(&json!({"from":"src","to":"src_copy","recursive":false}))
        .is_err());
    let copied = call(&cp, json!({"from":"src","to":"src_copy"})).await;
    assert_eq!(copied.content, "ok");
    assert_eq!(
        fs::read(tree.path("src_copy/nested/code.rs")).unwrap(),
        b"canonical"
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            "../../src/nested/code.rs",
            tree.path("src_copy/nested/link"),
        )
        .unwrap();
        let result = call(
            &cp,
            json!({"from":"src_copy/nested/link",
            "to":"copies/link"}),
        )
        .await;
        assert_eq!(result.content, "ok");
        assert!(fs::symlink_metadata(tree.path("copies/link"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            fs::read_link(tree.path("copies/link")).unwrap(),
            std::path::Path::new("../../src/nested/code.rs")
        );
    }
}
#[tokio::test]
async fn lifecycle_move_is_exact_atomic_rename_never_copy_delete() {
    let tree = Tree::new();
    fs::create_dir_all(tree.path("src/deep")).unwrap();
    fs::write(tree.path("src/deep/old.txt"), "payload").unwrap();
    fs::create_dir_all(tree.path("new")).unwrap();
    let mv = native(tree.root(), FsTool::Move);
    let result = call(
        &mv,
        json!({"from":"src/deep/old.txt",
        "to":"new/renamed.txt"}),
    )
    .await;
    assert_eq!(result.content, "ok");
    assert!(!tree.path("src/deep/old.txt").exists());
    assert_eq!(
        fs::read_to_string(tree.path("new/renamed.txt")).unwrap(),
        "payload"
    );
    assert!(mv
        .validate(&json!({"from":"src","to":"src/inside"}))
        .is_err());
    let denied = call(&mv, json!({"from":"src","to":"new"})).await;
    assert!(denied.is_error, "no existing destination overwrite");
    let missing_parent = call(
        &mv,
        json!({"from":"src",
        "to":"not-created/renamed-src"}),
    )
    .await;
    assert!(missing_parent.is_error);
    assert!(!tree.path("not-created").exists());
    assert!(tree.path("src").exists());
    let renamed = call(&mv, json!({"from":"src","to":"renamed_src"})).await;
    assert_eq!(renamed.content, "ok");
    assert!(!tree.path("src").exists());
    assert!(tree.path("renamed_src/deep").is_dir());
    assert_eq!(
        call(&mv, json!({"from":"renamed_src","to":"renamed_src"}))
            .await
            .content,
        "unchanged"
    );
}
#[cfg(unix)]
#[test]
fn lifecycle_partial_cancel_and_post_rename_cleanup_have_distinct_states() {
    use aw_tools::filesystem::lifecycle::RemoveOutcome;
    let tree = Tree::new();
    fs::write(tree.path("a.txt"), "a").unwrap();
    fs::write(tree.path("b.txt"), "b").unwrap();
    let root = tree.durable_root();
    let cancel_after_first_cleanup = || {
        let a_gone = !tree.path("a.txt").exists();
        let pending = fs::read_dir(&tree.0).unwrap().flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".aw-trash-")
        });
        a_gone && !pending
    };
    let _guard = root
        .lock_mutations(&["a.txt".into(), "b.txt".into()])
        .unwrap();
    let result = root
        .remove_paths(
            &["a.txt".into(), "b.txt".into()],
            false,
            &cancel_after_first_cleanup,
        )
        .unwrap();
    assert_eq!(
        result,
        RemoveOutcome::Partial {
            ok: 1,
            total: 2,
            at: 2,
            reason: "cancelled"
        }
    );
    assert!(!tree.path("a.txt").exists());
    assert!(tree.path("b.txt").exists());
    drop(_guard);

    fs::write(tree.path("c.txt"), "c").unwrap();
    let _guard = root.lock_mutations(&["c.txt".into()]).unwrap();
    let cancel_after_namespace_rename = || !tree.path("c.txt").exists();
    let result = root
        .remove_paths(&["c.txt".into()], false, &cancel_after_namespace_rename)
        .unwrap();
    assert_eq!(
        result,
        RemoveOutcome::CleanupPending {
            ok: 1,
            total: 1,
            at: 1
        }
    );
    assert!(!tree.path("c.txt").exists());
    assert!(fs::read_dir(&tree.0).unwrap().flatten().any(|entry| entry
        .file_name()
        .to_string_lossy()
        .starts_with(".aw-trash-")));
}
#[cfg(unix)]
#[tokio::test]
async fn lifecycle_hardlinks_are_regular_files_but_alias_roots_fail_preflight() {
    let tree = Tree::new();
    fs::write(tree.path("original"), b"safe").unwrap();
    fs::hard_link(tree.path("original"), tree.path("alias")).unwrap();
    let root = tree.durable_root();

    let read = native(root.clone(), FsTool::Read);
    let observed = call(&read, json!({"path":"original","numbered":false})).await;
    assert!(!observed.is_error, "{}", observed.content);
    assert_eq!(observed.content, "safe");

    let tool = native(root.clone(), FsTool::Remove);
    let aliases = call(&tool, json!({"paths":["original","alias"]})).await;
    assert!(aliases.is_error);
    assert_eq!(fs::read(tree.path("original")).unwrap(), b"safe");
    assert_eq!(fs::read(tree.path("alias")).unwrap(), b"safe");

    let single = call(&tool, json!({"paths":["original"]})).await;
    assert_eq!(single.content, "ok");
    assert!(!tree.path("original").exists());
    assert_eq!(fs::read(tree.path("alias")).unwrap(), b"safe");
}

#[cfg(unix)]
#[tokio::test]
async fn atomic_replace_of_hardlink_breaks_only_named_link() {
    let tree = Tree::new();
    fs::write(tree.path("original"), b"old").unwrap();
    fs::hard_link(tree.path("original"), tree.path("alias")).unwrap();
    let write = native(tree.root(), FsTool::Write);
    let result = call(&write, json!({"path":"original","content":"new"})).await;
    assert_eq!(result.content, "ok");
    assert_eq!(fs::read(tree.path("original")).unwrap(), b"new");
    assert_eq!(fs::read(tree.path("alias")).unwrap(), b"old");
}
#[tokio::test]
async fn lifecycle_delete_preflights_all_roots_and_does_not_follow_links() {
    let tree = Tree::new();
    fs::create_dir_all(tree.path("nested/deep")).unwrap();
    fs::write(tree.path("nested/deep/file.txt"), b"secret").unwrap();
    fs::write(tree.path("keep.txt"), b"keep").unwrap();
    fs::write(tree.path("other.txt"), b"other").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("../keep.txt", tree.path("nested/linked")).unwrap();
    let rm = native(tree.durable_root(), FsTool::Remove);
    let rejected = call(&rm, json!({"paths":["other.txt","nested"]})).await;
    assert!(rejected.is_error, "nonempty directory requires recursive");
    assert!(
        tree.path("other.txt").exists(),
        "no partial preflight effect"
    );
    assert!(
        rm.validate(&json!({"paths":["nested","nested/deep"],"recursive":true}))
            .is_err(),
        "ancestor overlaps are forbidden"
    );
    let removed = call(
        &rm,
        json!({"paths":["other.txt","nested"],"recursive":true}),
    )
    .await;
    assert_eq!(removed.content, "ok 2");
    assert!(!tree.path("nested").exists());
    assert!(!tree.path("other.txt").exists());
    assert_eq!(fs::read(tree.path("keep.txt")).unwrap(), b"keep");
    let absent = call(&rm, json!({"paths":["other.txt"]})).await;
    assert!(absent.is_error, "absent path is not silent success");
    let left = fs::read_dir(&tree.0)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect::<Vec<_>>();
    assert!(!left.iter().any(|name| name.starts_with(".aw-trash-")));
}

struct RegistrationProvider;
impl Provider for RegistrationProvider {
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async { Err(Error::Protocol("provider unused")) })
    }
}

#[test]
fn admission_and_catalog_share_one_original_spec() {
    use aw_tools::{
        toolset::{ToolText, Toolset},
        OperationId,
    };

    struct CountedRead(FilesystemTool, AtomicU64);
    impl Tool for CountedRead {
        fn spec(&self) -> ToolSpec {
            self.1.fetch_add(1, Ordering::Relaxed);
            self.0.spec()
        }
        fn validate(&self, arguments: &Value) -> Result<()> {
            self.0.validate(arguments)
        }
        fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
            self.0.execute(ctx, arguments)
        }
    }

    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let tool = Arc::new(CountedRead(
        native(tree.root(), FsTool::Read),
        AtomicU64::new(0),
    ));
    let set = Toolset::builder()
        .tool_text(
            OperationId::Fs(FsTool::Read),
            ToolText::new().description("Read once."),
        )
        .build()
        .unwrap();
    let builder = Agent::builder(
        Arc::new(RegistrationProvider),
        AgentOptions::new("fixture", "model"),
    );
    let mut policy = builder.tool_policy_snapshot();
    let mut offers = OfferContext {
        all: false,
        remaining: BTreeSet::from(["read"]),
        policy: &mut policy,
        actor: &actor,
        router: &Default::default(),
        catalog: Some(ConfiguredCatalog {
            set: &set,
            limits: &LocalToolLimits::default(),
        }),
    };
    let builder = offer_shared(builder, tool.clone(), &mut offers).unwrap();
    assert!(offers.remaining.is_empty());
    let agent = builder.tool_policy(policy).build().unwrap();
    assert_eq!(agent.tool_specs()[0].description, "Read once.");
    assert_eq!(
        agent.permitted_tool_binding(&actor, "read").unwrap().effect,
        ToolEffect::Read
    );
    assert_eq!(tool.1.load(Ordering::Relaxed), 1);
}

#[test]
fn toolset_description_hooks_flow_into_registered_aw_catalog_without_grants() {
    use aw_tools::filesystem::schema::Tool as FsTool;
    use aw_tools::{
        toolset::{GrepProfile, ToolText, Toolset},
        OperationId,
    };
    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let toolset = Toolset::builder()
        .grep(GrepProfile {
            default_context: 5,
            max_context: 8,
            ..Default::default()
        })
        .only([FsTool::Grep, FsTool::Read])
        .tool_text(
            OperationId::Fs(FsTool::Grep),
            ToolText::new()
                .title("Grep project")
                .description_suffix("Custom search limit: ${grep.max_context}.")
                .argument("pattern", "A custom pattern to match."),
        )
        .tool_text(
            OperationId::Fs(FsTool::Write),
            ToolText::new().description("A disabled tool cannot become available."),
        )
        .build()
        .unwrap();

    let builder = Agent::builder(
        Arc::new(RegistrationProvider),
        AgentOptions::new("fixture", "model"),
    );
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
    options.limits.schema.grep_context_max = 3;
    options.limits.pages.grep.max = 7;
    options.limits.schema.read_line_limit = 4;
    options.selected_tools = vec!["grep".into(), "read".into()];
    let agent = configure_with_toolset(builder, actor, &options, &toolset)
        .unwrap()
        .build()
        .unwrap();
    let specs = agent.tool_specs();
    assert_eq!(specs.len(), 2);
    let grep = specs.iter().find(|s| s.name == "grep").unwrap();
    assert_eq!(grep.effect, ToolEffect::Read);
    assert!(grep.description.contains("Custom search limit: 3."));
    assert!(toolset
        .filesystem_descriptor(FsTool::Grep)
        .unwrap()
        .description
        .contains("Custom search limit: 8."));
    assert_eq!(
        grep.parameters["properties"]["pattern"]["description"],
        "A custom pattern to match."
    );
    let props = &grep.parameters["properties"];
    assert_eq!(props["context"]["maximum"], 3);
    assert_eq!(props["context"]["default"], 3);
    assert_eq!(props["limit"]["maximum"], 7);
    assert_eq!(props["limit"]["default"], 7);
    let read = specs.iter().find(|s| s.name == "read").unwrap();
    assert_eq!(read.parameters["properties"]["lines"]["maximum"], 4);
    assert!(specs.iter().all(|s| s.name != "write"));
    // A toolset's .only() narrows AW native availability as well as the Graph.
    let builder = Agent::builder(
        Arc::new(RegistrationProvider),
        AgentOptions::new("fixture", "model"),
    );
    let mut excluded = options.clone();
    excluded.mode = ToolMode::Workspace;
    excluded.selected_tools = vec!["write".into()];
    assert!(configure_with_toolset(
        builder,
        PrincipalId::new("local").unwrap(),
        &excluded,
        &toolset
    )
    .is_err());
}

#[test]
fn toolset_host_jobs_and_batch_metadata_hooks_share_original_authority() {
    use aw_tools::{
        toolset::{ToolText, Toolset},
        OperationId,
    };
    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = Agent::builder(
        Arc::new(RegistrationProvider),
        AgentOptions::new("fixture", "model"),
    );
    let toolset = Toolset::builder()
        .tool_text(
            OperationId::Batch,
            ToolText::new().description_suffix("One Job coordinates all leaf edits."),
        )
        .tool_text(
            OperationId::JobsGet,
            ToolText::new()
                .description_suffix("Custom status guidance.")
                .argument(
                    "tail",
                    "Combined tail ${jobs.get_tail_default}/${jobs.get_tail_max}.",
                ),
        )
        .tool_text(
            OperationId::JobsList,
            ToolText::new().description_suffix("Page cap: ${jobs.list_page_max}."),
        )
        .build()
        .unwrap();
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
    options.limits.job_profile.get_tail_default = 0;
    options.limits.job_profile.get_tail_max = 32;
    options.limits.jobs.max_exposed_jobs = 4;
    options.selected_tools = vec!["read".into(), "batch".into()];
    let agent = configure_with_toolset(builder, actor.clone(), &options, &toolset)
        .unwrap()
        .build()
        .unwrap();
    let specs = agent.tool_specs();
    let authority = agent.tool_binding_authority();
    let controls = authority.select_tools(crate::JOB_CONTROL_NAMES).unwrap();
    for &name in crate::JOB_CONTROL_NAMES {
        let expected = match name {
            "jobs_list" | "jobs_get" | "jobs_read" => ToolEffect::Read,
            "jobs_ack" | "jobs_send" | "jobs_cancel" => ToolEffect::Control,
            _ => panic!("unexpected Job control {name}"),
        };
        let (_, version) = controls.pinned_tool(name).unwrap();
        let pin = if name == "jobs_send" {
            ("aw-jobs-v2", 2)
        } else {
            ("aw-jobs-v1", 1)
        };
        assert_eq!(
            (
                version.implementation_revision(),
                version.contract_version()
            ),
            pin,
            "{name}"
        );
        let spec = specs.iter().find(|s| s.name == name).unwrap();
        assert_eq!(spec.effect, expected, "{name}");
        assert_eq!(
            authority.permitted_binding(&actor, name).unwrap().effect,
            expected,
            "{name}"
        );
    }
    let batch = specs.iter().find(|s| s.name == "batch").unwrap();
    assert_eq!(batch.effect, ToolEffect::Control);
    assert!(batch
        .description
        .contains("One Job coordinates all leaf edits."));
    assert_eq!(batch.parameters["properties"]["ops"]["type"], "array");
    let get = specs.iter().find(|s| s.name == "jobs_get").unwrap();
    assert!(get.description.contains("Custom status guidance."));
    assert_eq!(
        get.parameters["properties"]["tail"]["description"],
        "Combined tail 0/32."
    );
    assert_eq!(get.parameters["properties"]["tail"]["default"], 0);
    assert_eq!(get.parameters["properties"]["tail"]["maximum"], 32);
    let list = specs.iter().find(|s| s.name == "jobs_list").unwrap();
    assert!(list.description.contains("Page cap: 4."));
    assert_eq!(list.parameters["properties"]["limit"]["maximum"], 4);
    assert!(
        specs.iter().all(|s| s.name != "write"),
        "Tool metadata must not widen the read-only mode"
    );

    // Host-supplied argument schemas are checked at actual registration.
    let invalid = Toolset::builder()
        .tool_text(
            OperationId::JobsGet,
            ToolText::new().argument("misspelled_tail", "No such field."),
        )
        .build()
        .unwrap();
    let builder = Agent::builder(
        Arc::new(RegistrationProvider),
        AgentOptions::new("fixture", "model"),
    );
    assert!(configure_with_toolset(
        builder,
        PrincipalId::new("local").unwrap(),
        &options,
        &invalid
    )
    .is_err());
}

#[tokio::test]
async fn toolset_builder_narrows_direct_grep_schema_and_execution_together() {
    use aw_tools::toolset::{GrepProfile, JobProfile, Toolset};
    let tree = Tree::new();
    fs::write(tree.path("sample.txt"), "before\nhit\nafter\n").unwrap();
    let factory = Toolset::builder()
        .grep(GrepProfile {
            default_context: 1,
            max_context: 2,
            limits: aw_tools::search::GrepLimits {
                output_bytes: 1024,
                ..Default::default()
            },
        })
        .jobs(JobProfile {
            get_tail_default: 256,
            get_tail_max: 384,
            ..Default::default()
        })
        .build()
        .unwrap();
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::ReadOnly);
    options.limits.grep_work.output_bytes = 768;
    let options = options.with_toolset(&factory);
    let limits = options
        .limits
        .validate_for_names(&["grep"], false, false)
        .unwrap();
    let grep = FilesystemTool::local(tree.root().into(), FsTool::Grep, limits);
    assert_eq!(
        grep.spec().parameters["properties"]["context"]["maximum"],
        2
    );
    assert_eq!(
        grep.spec().parameters["properties"]["context"]["default"],
        1
    );
    assert!(grep.spec().parameters["properties"]
        .get("parallel")
        .is_none());
    assert!(grep
        .validate(&json!({"pattern":"hit","parallel":true}))
        .is_err());
    let found = call(&grep, json!({"pattern":"hit","path":"sample.txt"})).await;
    assert!(!found.is_error, "{}", found.content);
    assert!(found.content.contains("before"), "{}", found.content);
    assert!(found.content.contains("after"), "{}", found.content);
    assert!(grep
        .validate(&json!({"pattern":"hit","context":3,"before":0,"after":0}))
        .is_err());
    assert!(grep.validate(&json!({"pattern":"hit","before":3})).is_err());

    fs::write(tree.path("many.txt"), "hit\n".repeat(120)).unwrap();
    let request = json!({"pattern":"hit","path":"many.txt","context":0});
    let page = call(&grep, request.clone()).await;
    assert!(page.truncated && page.content.len() <= 768);
    assert!(page.content.contains("more offset="));
    let mut ctx = context();
    ctx.result_budget_bytes = 512;
    let smaller = grep.execute(ctx, &request).await.unwrap();
    assert!(smaller.truncated && smaller.content.len() <= 512);
    assert!(smaller.content.len() < page.content.len());
}

#[tokio::test]
async fn sealed_grep_context_and_copy_recursive_default() {
    let tree = Tree::new();
    fs::create_dir_all(tree.path("source/sub")).unwrap();
    fs::write(tree.path("source/sub/f.rs"), "before\nmatch\nafter\n").unwrap();
    let find = native(tree.root(), FsTool::Grep);
    let searched = call(
        &find,
        json!({"path":"source","pattern":"match",
        "context":1}),
    )
    .await;
    assert!(!searched.is_error, "{}", searched.content);
    assert!(searched.content.contains("before"), "{}", searched.content);
    assert!(searched.content.contains("after"), "{}", searched.content);
    let cp = native(tree.root(), FsTool::Copy);
    let copied = call(&cp, json!({"from":"source","to":"copied"})).await;
    assert_eq!(copied.content, "ok");
    assert_eq!(
        fs::read_to_string(tree.path("copied/sub/f.rs")).unwrap(),
        "before\nmatch\nafter\n"
    );
    assert!(cp.spec().parameters["properties"]
        .get("recursive")
        .is_none());
    assert_eq!(
        find.spec().parameters["properties"]["before"]["maximum"],
        128
    );
    assert_eq!(
        find.spec().parameters["properties"]["after"]["maximum"],
        128
    );
    let exact = call(
        &find,
        json!({"path":"source/sub/f.rs","pattern":"match","before":1,"after":0}),
    )
    .await;
    assert!(!exact.is_error, "{}", exact.content);
    assert!(exact.content.contains("before"), "{}", exact.content);
    assert!(!exact.content.contains("after"), "{}", exact.content);
    let patch = native(tree.root(), FsTool::Patch);
    assert!(patch.spec().parameters["properties"]
        .get("best_effort")
        .is_none());
}
#[cfg(unix)]
#[test]
fn final_unix_local_catalog_schema_footprint_is_measured() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [Message],
            _: &'a str,
            _: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }
    let Some(bash) = std::env::var_os("AW_BASH").map(PathBuf::from) else {
        return;
    };
    let tree = Tree::new();
    let state = Tree::new();
    let private = state.path("private");
    aw_platform::ensure_private_dir(&private).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::Trusted);
    options.private_state_dir = Some(private);
    options.bash = Some(bash);
    let agent = configure(builder, actor, &options)
        .unwrap()
        .build()
        .unwrap();
    let specs = agent.tool_specs();
    let names = specs
        .iter()
        .map(|spec| spec.name.as_str())
        .collect::<Vec<_>>();
    let bytes = specs
        .iter()
        .map(|spec| serde_json::to_vec(spec).unwrap().len())
        .sum::<usize>();
    println!(
        "final-unix-local-catalog tools={} bytes={} approx_tokens={} names={:?}",
        specs.len(),
        bytes,
        bytes.div_ceil(4),
        names
    );
    assert_eq!(specs.len(), 21, "unexpected Unix local catalog: {names:?}");
    for expected in [
        "ls", "find", "grep", "read", "write", "edit", "patch", "cp", "mv", "rm", "bread",
        "bwrite", "bedit", "bash", "batch",
    ]
    .into_iter()
    .chain(crate::JOB_CONTROL_NAMES.iter().copied())
    {
        assert!(names.contains(&expected), "missing {expected}: {names:?}");
    }
    for removed in [
        "jobs_subscribe",
        "subagent",
        "team",
        "plan",
        "review_release",
        "job_start",
        "job_restart",
    ] {
        assert!(!names.contains(&removed), "removed tool leaked: {removed}");
    }
}

#[test]
fn dl150_schema_and_compact_rendering_budgets_are_measured() {
    let mut total = 0usize;
    for tool in FsTool::ALL {
        let spec = FilesystemTool::routed(tool, LocalToolLimits::default()).spec();
        let bytes = serde_json::to_vec(&spec).unwrap().len();
        println!("schema {} {}", spec.name, bytes);
        total += bytes;
    }
    println!("schema total tools=13 bytes={total}");
    assert!(total < 16 * 1024, "unexpected schema bloat: {total}");
    // Typical 100-file listing, equivalent semantic information.
    let mut compact = String::new();
    let mut verbose = Vec::new();
    for i in 0..100 {
        let path = format!("src/module{i:03}.rs");
        compact.push_str(&format!("f  {path}\n"));
        verbose.push(json!({"path":path,"kind":"file","size":1234}));
    }
    let legacy = json!({"entries":verbose,"truncated":false,
        "scan_incomplete":false,"incomplete_reason":null,
        "incomplete_reasons":[]})
    .to_string();
    println!(
        "listing-100 compact={} legacy_json={}",
        compact.len(),
        legacy.len()
    );
    assert!(
        compact.len() * 2 < legacy.len(),
        "compact results must be materially smaller"
    );
}
#[test]
fn volatile_workspace_configuration_omits_rm_and_selected_rm_fails_closed() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [Message],
            _: &'a str,
            _: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }
    let tree = Tree::new();
    let actor = PrincipalId::new("local").unwrap();
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    let options = LocalToolOptions::new(&tree.0, ToolMode::Workspace);
    let agent = configure(builder, actor.clone(), &options)
        .unwrap()
        .build()
        .unwrap();
    let specs = agent.tool_specs();
    assert!(!specs.iter().any(|spec| spec.name == "rm"));
    let spec = specs.iter().find(|spec| spec.name == "batch").unwrap();
    let names = spec.parameters["properties"]["ops"]["items"]["prefixItems"][0]["enum"]
        .as_array()
        .unwrap();
    assert!(!names.iter().any(|name| name == "rm"));

    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    let mut selected = LocalToolOptions::new(&tree.0, ToolMode::Workspace);
    selected.selected_tools = vec!["rm".into()];
    assert!(configure(builder, actor, &selected).is_err());
}

#[cfg(unix)]
#[test]
fn durable_private_state_enables_rm_for_direct_and_graph_surfaces() {
    struct ProviderFixture;
    impl Provider for ProviderFixture {
        fn stream<'a>(
            &'a self,
            _: &'a [Message],
            _: &'a str,
            _: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }
    let tree = Tree::new();
    let state = Tree::new();
    let private = state.path("private");
    aw_platform::ensure_private_dir(&private).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let builder = Agent::builder(
        Arc::new(ProviderFixture),
        AgentOptions::new("fixture", "model"),
    );
    let mut options = LocalToolOptions::new(&tree.0, ToolMode::Workspace);
    options.private_state_dir = Some(private);
    let agent = configure(builder, actor, &options)
        .unwrap()
        .build()
        .unwrap();
    let specs = agent.tool_specs();
    assert!(specs.iter().any(|spec| spec.name == "rm"));
    let spec = specs.iter().find(|spec| spec.name == "batch").unwrap();
    let names = spec.parameters["properties"]["ops"]["items"]["prefixItems"][0]["enum"]
        .as_array()
        .unwrap();
    assert!(names.iter().any(|name| name == "rm"));
}

#[test]
fn current_tool_modes_do_not_reinterpret_stored_labels_as_cli_grants() {
    use aw_tools::filesystem::access::{Access, Action};
    for (mode, cli, stored) in [
        (ToolMode::Workspace, "rw", "workspace"),
        (ToolMode::Trusted, "full", "trusted"),
    ] {
        assert_eq!(cli.parse::<ToolMode>().unwrap(), mode);
        assert_eq!(mode.to_string(), cli);
        assert!(stored.parse::<ToolMode>().is_err());
        assert_eq!(mode.storage_label(), stored);
        assert_eq!(
            serde_json::from_value::<ToolMode>(json!(stored)).unwrap(),
            mode
        );
    }
    assert!(!Access::ReadOnly.permits(Action::Remove));
    assert!(Access::ReadWrite.permits(Action::Copy));
    assert!(!Access::ReadWrite.permits(Action::Shell));
    assert!(Access::Full.permits(Action::Shell));
}

#[tokio::test]
async fn canonical_discovery_and_grep_page_offsets_resume_without_repeating() {
    let tree = Tree::new();
    fs::write(
        tree.path("a.txt"),
        "needle a
",
    )
    .unwrap();
    fs::write(
        tree.path("b.txt"),
        "needle b
",
    )
    .unwrap();
    fs::write(
        tree.path("c.txt"),
        "needle c
",
    )
    .unwrap();
    let mut pages = aw_tools::filesystem::schema::PageLimits::default();
    pages.find.max = 1;
    pages.grep.default = 1;
    let catalog = aw_tools::toolset::Toolset::builder()
        .pages(pages)
        .build()
        .unwrap();
    let limits = crate::LocalToolLimits::default()
        .with_toolset(&catalog)
        .validate()
        .unwrap();
    let find = FilesystemTool::local(tree.root().into(), FsTool::Find, limits);
    let schema = find.spec().parameters;
    assert_eq!(schema["properties"]["limit"]["default"], 1);
    assert_eq!(schema["properties"]["limit"]["maximum"], 1);
    assert!(find.validate(&json!({"limit":2})).is_err());
    let first = call(&find, json!({"glob":"*.txt"})).await;
    assert_eq!(
        first.content,
        "f  a.txt
more offset=1
"
    );
    let second = call(&find, json!({"glob":"*.txt","offset":1,"limit":1})).await;
    assert_eq!(
        second.content,
        "f  b.txt
more offset=2
"
    );
    let last = call(&find, json!({"glob":"*.txt","offset":2,"limit":1})).await;
    assert_eq!(
        last.content,
        "f  c.txt
"
    );
    let grep = FilesystemTool::local(tree.root().into(), FsTool::Grep, limits);
    let a = call(&grep, json!({"pattern":"needle","mode":"content"})).await;
    assert!(a.content.contains("a.txt:1:"), "{}", a.content);
    assert!(
        a.content.ends_with(
            "more offset=1
"
        ),
        "{}",
        a.content
    );
    let b = call(
        &grep,
        json!({"pattern":"needle","mode":"content",
        "offset":1,"limit":1}),
    )
    .await;
    assert!(b.content.contains("b.txt:1:"), "{}", b.content);
    assert!(
        b.content.ends_with(
            "more offset=2
"
        ),
        "{}",
        b.content
    );
}

#[tokio::test]
async fn grep_has_independent_paging_and_incomplete_coverage() {
    let tree = Tree::new();
    fs::write(tree.path("0_oversized.txt"), vec![b'x'; 1024 * 1024 + 5]).unwrap();
    fs::write(
        tree.path("a.txt"),
        "needle a
",
    )
    .unwrap();
    fs::write(
        tree.path("b.txt"),
        "needle b
",
    )
    .unwrap();
    let grep = native(tree.root(), FsTool::Grep);
    let first = call(
        &grep,
        json!({"pattern":"needle","mode":"files",
        "limit":1}),
    )
    .await;
    assert_eq!(
        first.content,
        "a.txt
more offset=1 incomplete=budget
"
    );
    assert!(first.truncated);
}

#[cfg(unix)]
#[tokio::test]
async fn sealed_atomic_parent_suffix_for_write_and_copy() {
    let tree = Tree::new();
    fs::create_dir_all(tree.path("source/sub")).unwrap();
    fs::write(tree.path("source/sub/f.txt"), "data").unwrap();
    let root = tree.root();
    let write = native(root.clone(), FsTool::Write);
    let written = call(&write, json!({"path":"fresh/deep/a.txt","content":"ok"})).await;
    assert_eq!(written.content, "ok");
    assert_eq!(fs::read(tree.path("fresh/deep/a.txt")).unwrap(), b"ok");
    let cp = native(root.clone(), FsTool::Copy);
    let result = call(&cp, json!({"from":"source","to":"copy/new/deep"})).await;
    assert_eq!(result.content, "ok");
    assert_eq!(
        fs::read(tree.path("copy/new/deep/sub/f.txt")).unwrap(),
        b"data"
    );
    let raw = root.copy_path("source", "failed/new/tree", true, &|| {
        fs::read_dir(&tree.0).unwrap().flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".aw-stage-")
        })
    });
    assert!(raw.is_err(), "cancellation after private staging must fail");
    assert!(
        !tree.path("failed").exists(),
        "no published new parent suffix"
    );
    assert!(!fs::read_dir(&tree.0).unwrap().flatten().any(|entry| entry
        .file_name()
        .to_string_lossy()
        .starts_with(".aw-stage-")));
}

#[cfg(unix)]
#[cfg(unix)]
#[tokio::test]
async fn unix_utf8_control_names_are_reversible_model_paths() {
    let tree = Tree::new();
    let newline = "line\nbreak.txt";
    let tabbed = "tab\tname.txt";
    fs::write(tree.path(newline), "newline\n").unwrap();
    fs::write(tree.path(tabbed), "tabbed\n").unwrap();
    let root = tree.durable_root();

    let find = native(root.clone(), FsTool::Find);
    let listed = call(&find, json!({"kind":"file","limit":20})).await;
    assert!(!listed.is_error, "{}", listed.content);
    assert!(
        listed.content.contains(r#""line\nbreak.txt""#),
        "{}",
        listed.content
    );
    assert!(
        listed.content.contains(r#""tab\tname.txt""#),
        "{}",
        listed.content
    );

    let read = native(root.clone(), FsTool::Read);
    let exact = call(&read, json!({"path":newline,"numbered":false})).await;
    assert_eq!(exact.content, "newline\n");

    let grep = native(root.clone(), FsTool::Grep);
    let hit = call(
        &grep,
        json!({"pattern":"newline","path":".","mode":"content"}),
    )
    .await;
    assert!(
        hit.content.contains(r#""line\nbreak.txt":1:newline"#),
        "{}",
        hit.content
    );

    let rm = native(root, FsTool::Remove);
    let removed = call(&rm, json!({"paths":[newline]})).await;
    assert_eq!(removed.content, "ok");
    assert!(!tree.path(newline).exists());
}

#[cfg(unix)]
#[tokio::test]
async fn unix_non_utf8_filenames_are_omitted_with_exact_path_encoding_warning() {
    use std::os::unix::ffi::OsStrExt;
    let tree = Tree::new();
    fs::write(
        tree.path("safe.txt"),
        "needle
",
    )
    .unwrap();
    let invalid = std::ffi::OsStr::from_bytes(b"bad\xff.txt");
    fs::write(
        tree.0.join(invalid),
        "needle
",
    )
    .unwrap();
    let root = tree.root();
    let find = native(root.clone(), FsTool::Find);
    let entries = call(&find, json!({"path":"."})).await;
    assert!(!entries.is_error, "{}", entries.content);
    assert!(entries.content.contains(
        "f  safe.txt
"
    ));
    assert!(
        entries.content.contains("incomplete path_encoding"),
        "{}",
        entries.content
    );
    assert!(
        !entries.content.contains("\u{fffd}"),
        "lossy replacement characters must not become reusable paths"
    );
    let grep = native(root, FsTool::Grep);
    let result = call(&grep, json!({"pattern":"needle","mode":"files"})).await;
    assert!(!result.is_error, "{}", result.content);
    assert!(result.content.contains(
        "safe.txt
"
    ));
    assert!(
        result.content.contains("incomplete path_encoding"),
        "{}",
        result.content
    );
}
