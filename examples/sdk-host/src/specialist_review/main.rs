//! Run a specialist with a guardian and release the original joined result.
mod fixture;
mod work;

use aw_agent_core::{Agent, Outcome, PrincipalId, Turn, TurnJournal, TurnStart};
use aw_pipeline::ReviewSourceKind;
use aw_store::{BranchInfo, JoinedReviewRequest, ReviewOperationInfo, SessionInfo, SessionStore};
use std::{ffi::OsStr, future::pending, io, path::Path, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "specialist_review EMPTY_PRIVATE_DIR [--pause | --human]\n\
                     specialist_review release STATE_DIR REVIEW_ID SESSION BRANCH";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Automatic,
    Pause,
    Human,
}

fn coordinate(arg: &OsStr) -> Result<&str> {
    arg.to_str()
        .ok_or_else(|| "expected UTF-8 review coordinate".into())
}

// Use the same authenticated OS user as the stock `aw review` commands.
fn local_owner() -> Result<PrincipalId> {
    Ok(PrincipalId::new(aw_platform::local_principal()?)?)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let fixture_actor = PrincipalId::new("local")?;
    match args.as_slice() {
        [dir] => demo(Path::new(dir), &fixture_actor, Mode::Automatic).await,
        [dir, flag] if flag == "--pause" => demo(Path::new(dir), &fixture_actor, Mode::Pause).await,
        [dir, flag] if flag == "--human" => {
            demo(Path::new(dir), &local_owner()?, Mode::Human).await
        }
        [mode, dir, review, session, branch] if mode == "release" => {
            let dir = Path::new(dir);
            if !dir.join("sessions.sqlite3").is_file() {
                return Err("supply the existing review Store directory".into());
            }
            let store = SessionStore::open(dir)?;
            let actor = local_owner()?;
            let parent = fixture::parent(&actor)?;
            let released = store.review_release(
                &actor,
                coordinate(review)?,
                coordinate(session)?,
                coordinate(branch)?,
                &parent.default_identity()?,
            )?;
            println!(
                "{}",
                serde_json::json!({"receipt": released.release, "evidence": released.evidence})
            );
            Ok(())
        }
        [mode, dir, session, branch, turn, source, digest, revision] if mode == "review" => {
            let store =
                SessionStore::open_trusted_local_direct(Path::new(dir), Default::default())?;
            let parent = fixture::parent(&fixture_actor)?;
            let operation = review(
                &store,
                &parent,
                coordinate(session)?,
                coordinate(branch)?,
                coordinate(turn)?.parse()?,
                joined_request(
                    coordinate(source)?,
                    coordinate(digest)?,
                    coordinate(revision)?,
                    fixture::POLICY,
                ),
            )
            .await?;
            println!("Review {} is {}", operation.id, operation.state);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn joined_request<'a>(
    source_id: &'a str,
    source_sha256: &'a str,
    strategy_revision_id: &'a str,
    policy: &'a str,
) -> JoinedReviewRequest<'a> {
    JoinedReviewRequest {
        source_kind: ReviewSourceKind::Planner,
        source_id,
        source_sha256,
        strategy_revision_id,
        objective: fixture::OBJECTIVE,
        policy,
        timeout_seconds: 30,
    }
}

async fn review(
    store: &SessionStore,
    parent: &Agent,
    session: &str,
    branch: &str,
    turn: u64,
    request: JoinedReviewRequest<'_>,
) -> Result<ReviewOperationInfo> {
    let actor = parent.actor();
    let guardian = parent
        .provider_accounts()
        .select(actor, "fixture", "guardian")?;
    let prepared = store.review_admit_joined(
        actor,
        session,
        branch,
        turn,
        &parent.default_identity()?,
        request,
        guardian.identity(),
    )?;
    let id = prepared.operation().id.clone();
    if prepared.operation().state == "admitted" {
        prepared
            .execute(&parent.review_executor()?, &guardian, pending())
            .await?;
    }
    Ok(store.review_status(actor, &id)?.operation)
}

async fn demo(dir: &Path, actor: &PrincipalId, mode: Mode) -> Result<()> {
    let dir = dir.canonicalize()?;
    if dir.read_dir()?.next().is_some() {
        return Err("use an empty private directory for this example".into());
    }
    let mut store = SessionStore::open(&dir)?;
    if mode != Mode::Human {
        // The join-before-review example keeps its parent active for direct-mode peers.
        drop(store);
        store = SessionStore::open_trusted_local_direct(&dir, Default::default())?;
    }
    let (session, branch) = store.create(actor, "Specialist review", fixture::binding(&dir))?;
    let parent = fixture::parent(actor)?;
    let identity = parent.default_identity()?;
    let (view, journal) = store.activate(actor, &session.id, &branch.id)?;
    let turn_id = view.history.next_turn_id;
    // The native coordinator holds an active original Turn. Its work goes through
    // the planner, child and guardian journals; the parent makes no model request.
    journal
        .begin(TurnStart {
            turn_id,
            prompt: fixture::OBJECTIVE.into(),
            identity: identity.clone(),
        })
        .await?;
    let answer = run(&store, &dir, &session, &branch, turn_id, &parent, mode).await;
    journal
        .finish(Turn {
            id: turn_id,
            prompt: fixture::OBJECTIVE.into(),
            answer: answer.as_ref().ok().cloned().unwrap_or_default(),
            model: identity.model,
            profile: identity.account_id,
            outcome: if answer.is_ok() {
                Outcome::Completed
            } else {
                Outcome::Failed
            },
            error: answer.as_ref().err().map(ToString::to_string),
            actor: Some(actor.clone()),
            meta: None,
            tool_records: vec![],
            invocations: vec![],
            context_messages: vec![],
            needs_reconciliation: false,
        })
        .await?;
    println!("{}", answer?);
    Ok(())
}

async fn run(
    store: &SessionStore,
    dir: &Path,
    session: &SessionInfo,
    branch: &BranchInfo,
    turn: u64,
    parent: &Agent,
    mode: Mode,
) -> Result<String> {
    let actor = parent.actor();
    let guardian = parent
        .provider_accounts()
        .select(actor, "fixture", "guardian")?;
    let revision = fixture::strategy(store, "guardian", guardian.identity())?;
    let joined = work::run(store, session, branch, turn, parent).await?;
    let usage = || -> Result<_> {
        Ok(store
            .delegation_root_for_session(actor, &session.id)?
            .ok_or("missing delegation root")?)
    };
    let before = usage()?;
    assert_eq!(
        (before.children_created, before.model_attempts_finished),
        (1, 2)
    );
    assert!(store.reviews(actor)?.is_empty());
    if mode == Mode::Human {
        review(
            store,
            parent,
            &session.id,
            &branch.id,
            turn,
            joined_request(
                &joined.planner_operation_id,
                &joined.joined_sha256,
                &revision,
                fixture::HUMAN_POLICY,
            ),
        )
        .await?;
    } else {
        println!(
            "Joined planner {} at {}",
            joined.planner_operation_id, joined.joined_sha256
        );
        if mode == Mode::Pause {
            eprintln!("Press Enter to continue to the guardian while the parent Turn is active.");
            if io::stdin().read_line(&mut String::new())? == 0 {
                return Err("input closed at the review checkpoint".into());
            }
        }
        // Only coordinates cross this process boundary. The guardian obtains the
        // specialist's original joined evidence from the Store at review admission.
        let mut peer = Command::new(std::env::current_exe()?);
        peer.arg("review").arg(dir).args([
            &session.id,
            &branch.id,
            &turn.to_string(),
            &joined.planner_operation_id,
            &joined.joined_sha256,
            &revision,
        ]);
        for _ in 0..2 {
            if !peer.status()?.success() {
                return Err("review peer exited unsuccessfully".into());
            }
        }
    }
    let reviews = store.reviews(actor)?;
    let [review] = reviews.as_slice() else {
        return Err("expected one review".into());
    };
    assert_eq!(review.operation.source_id, joined.planner_operation_id);
    assert_eq!(review.operation.source_sha256, joined.joined_sha256);
    let after = usage()?;
    assert_eq!(after.id, before.id);
    assert_eq!(
        (
            after.children_created,
            after.model_attempts_started,
            after.model_attempts_finished
        ),
        (1, 3, 3)
    );
    assert_eq!(
        (after.input_tokens_known, after.output_tokens_known),
        (9, 6)
    );
    if mode == Mode::Human {
        assert_eq!(review.operation.state, "waiting_human");
        assert!(review
            .approval
            .as_ref()
            .is_some_and(|a| a.state == "waiting"));
        assert!(review.release.is_none());
        return Ok(serde_json::json!({
            "review_id": review.operation.id,
            "session_id": session.id,
            "branch_id": branch.id,
            "source_sha256": joined.joined_sha256,
        })
        .to_string());
    }
    assert_eq!(review.operation.state, "pass");
    println!(
        "One child, {} settled model attempts, {} input and {} output tokens.",
        after.model_attempts_finished, after.input_tokens_known, after.output_tokens_known
    );
    let released = store.review_release(
        actor,
        &review.operation.id,
        &session.id,
        &branch.id,
        &parent.default_identity()?,
    )?;
    assert_eq!(released.release.source_sha256, joined.joined_sha256);
    assert!(released.evidence.contains(fixture::ANSWER));
    Ok(released.evidence)
}
