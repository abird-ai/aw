//! Drive the real observer and byte renderer against a controllable two-read owner.
use super::*;
use crate::{agent_jobs::TurnListDraft, jobs_list::JobsList};
use aw_tools::jobs_list::TurnPageDecision::{self, Full, MarkerLimit, RowLimit};
use std::sync::{
    atomic::{AtomicBool, Ordering::SeqCst},
    Mutex,
};

#[derive(Clone)]
pub(super) struct Probe {
    rows: Vec<(String, String)>,
    more: bool,
    hook: Arc<dyn Fn(ListStage) -> Result<()> + Send + Sync>,
    decision: Arc<Mutex<Option<TurnPageDecision>>>,
}
impl Probe {
    fn new(lengths: &[usize], more: bool) -> Self {
        Self {
            rows: lengths
                .iter()
                .enumerate()
                .map(|(i, n)| ("x".repeat(*n), format!("{:0112}", i + 1)))
                .collect(),
            more,
            hook: Arc::new(|_| Ok(())),
            decision: Default::default(),
        }
    }
    pub(super) fn prepare(self) -> Result<Box<dyn TurnListDraft>> {
        (self.hook)(ListStage::Page)?;
        Ok(Box::new(self))
    }
}
impl TurnListDraft for Probe {
    fn row_count(&self) -> usize {
        self.rows.len()
    }
    fn has_more(&self) -> bool {
        self.more
    }
    fn row(&self, i: usize) -> Result<(String, &str)> {
        (self.hook)(ListStage::Row)?;
        Ok((self.rows[i].0.clone(), &self.rows[i].1))
    }
    fn finish(self: Box<Self>, _: &ToolContext, decision: TurnPageDecision) -> Result<()> {
        assert!(self.decision.lock().unwrap().replace(decision).is_none());
        (self.hook)(ListStage::Proof)
    }
}

#[tokio::test]
async fn turn_timeline_exact_bytes_record_every_examined_row_and_resume_after_last_returned() {
    let (root, _agent, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
    ctx.result_budget_bytes = 512;
    // LF + "more cursor=" + 112 bytes: 387 bytes of row fit exactly.
    for (rows, more, expected, returned) in [
        (vec![], false, Full, 0),
        (vec![512], false, Full, 1),
        (vec![387], true, Full, 1),
        (vec![388], true, MarkerLimit { returned: 0 }, 0),
        (vec![100, 287], true, MarkerLimit { returned: 1 }, 1),
        (vec![200, 186], true, Full, 2),
        (
            vec![387, 130, 10],
            false,
            RowLimit {
                returned: 1,
                examined: 2,
            },
            1,
        ),
        (
            vec![90, 300, 200, 10],
            true,
            RowLimit {
                returned: 1,
                examined: 3,
            },
            1,
        ),
        (
            vec![513],
            false,
            RowLimit {
                returned: 0,
                examined: 1,
            },
            0,
        ),
    ] {
        let draft = Probe::new(&rows, more);
        let mut router = ListRouterFixture::new(Vec::new(), None);
        router.turn_list = Some(draft.clone());
        router.install(&runtime);
        let out = runtime
            .list_agent_turns(
                &ctx,
                ".",
                JobsList {
                    cursor: None,
                    limit: Some(rows.len().max(1)),
                },
            )
            .await;
        assert_eq!(
            *draft.decision.lock().unwrap(),
            Some(expected),
            "{rows:?} {more}"
        );
        if returned == 0 && !rows.is_empty() {
            assert!(matches!(
                out,
                Err(Error::Limit("no jobs_list prefix fits with continuation"))
            ));
        } else {
            let mut lines: Vec<_> = draft.rows[..returned].iter().map(|r| r.0.clone()).collect();
            if more || returned < rows.len() {
                lines.push(format!("more cursor={}", draft.rows[returned - 1].1))
            }
            assert_eq!(out.unwrap(), ToolOutput::text(lines.join("\n")));
        }
    }
    let _ = fs::remove_dir_all(root);
}

#[tokio::test]
async fn turn_timeline_final_host_checks_protect_rows_empty_and_no_fit() {
    let (root, agent, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
    let agent = Arc::new(Mutex::new(agent));
    let (target_root, _producer, _runtime, _, target) = foreign_list_target();
    ctx.result_budget_bytes = 512;
    for rows in [vec![80], vec![], vec![513]] {
        for fault in [
            "none",
            "row-regrant",
            "proof-regrant",
            "actor",
            "caller-slot",
            "private-limit",
            "cancel",
        ] {
            if rows.is_empty() && fault == "row-regrant" {
                continue;
            }
            ctx.cancellation = CancellationToken::new();
            let mut draft = Probe::new(&rows, false);
            let mut router = ListRouterFixture::for_target(&target, vec![]);
            let (gate, replace) = list_actor(&ctx);
            let replace = Mutex::new(Some(replace));
            let registered = Arc::new(AtomicBool::default());
            let proved = Arc::new(AtomicBool::default());
            let (reg, done) = (registered.clone(), proved.clone());
            router.on_children = Box::new(move |s| {
                assert_eq!(s, ListStage::Registration);
                assert!(
                    !done.load(SeqCst),
                    "registration callback after final proof"
                );
                reg.store(true, SeqCst);
                Ok(())
            });
            let (reg, done) = (registered.clone(), proved.clone());
            let (agent, actor, cancel, slot) = (
                agent.clone(),
                ctx.actor.clone(),
                ctx.cancellation.clone(),
                Arc::downgrade(&runtime),
            );
            draft.hook = Arc::new(move |s| {
                if s == ListStage::Proof {
                    assert!(reg.load(SeqCst));
                    done.store(true, SeqCst);
                    match fault {
                        "actor" => drop(replace.lock().unwrap().take().unwrap()()),
                        "caller-slot" => slot.upgrade().unwrap().list_router_slot().clear()?,
                        "private-limit" => {
                            return Err(Error::Limit("no jobs_list prefix fits with continuation"))
                        }
                        "cancel" => cancel.cancel(),
                        _ => (),
                    }
                }
                if (s == ListStage::Proof && fault == "proof-regrant")
                    || (s == ListStage::Row && fault == "row-regrant")
                {
                    let mut agent = agent.lock().unwrap();
                    agent.revoke_registered_source_tool(
                        &actor,
                        "jobs_list",
                        &ToolSource::trusted_host(),
                    )?;
                    agent.permit_registered_host_tool(actor.clone(), "jobs_list")?;
                }
                Ok(())
            });
            let done = proved.clone();
            ctx.live_step_gate = Some(Arc::new(ListPeer(
                Box::new(move || assert!(!done.load(SeqCst), "peer callback after final proof")),
                gate,
            )));
            router.turn_list = Some(draft);
            router.install(&runtime);
            let out = runtime
                .list_agent_turns(&ctx, LIST_TARGET, JobsList::default())
                .await;
            assert_eq!(proved.load(SeqCst), fault != "row-regrant");
            match fault {
                "none" if rows == [513] => assert!(matches!(
                    out,
                    Err(Error::Limit("no jobs_list prefix fits with continuation"))
                )),
                "none" => assert_eq!(
                    out.unwrap(),
                    ToolOutput::text("x".repeat(rows.first().copied().unwrap_or(0)))
                ),
                "cancel" => assert!(matches!(out, Err(Error::Cancelled))),
                _ => assert!(
                    matches!(out, Err(Error::Denied("Turn timeline page unavailable"))),
                    "{fault}: {out:?}"
                ),
            }
        }
    }
    // Retiring only this exact target registration can still suppress an authorized no-fit.
    ctx.cancellation = CancellationToken::new();
    ctx.live_step_gate = Some(list_actor(&ctx).0);
    let mut draft = Probe::new(&[513], false);
    let retired = target.clone();
    draft.hook = Arc::new(move |s| {
        if s == ListStage::Proof {
            retired.retire_registration()
        }
        Ok(())
    });
    let mut router = ListRouterFixture::for_target(&target, vec![]);
    router.turn_list = Some(draft);
    router.install(&runtime);
    assert!(matches!(
        runtime
            .list_agent_turns(&ctx, LIST_TARGET, JobsList::default())
            .await,
        Err(Error::Denied("Turn timeline page unavailable"))
    ));
    let _ = fs::remove_dir_all(root);
    let _ = fs::remove_dir_all(target_root);
}

#[tokio::test(flavor = "current_thread")]
async fn turn_timeline_cancels_while_either_store_read_is_blocked() {
    use std::time::Duration;
    let (root, _agent, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
    for stage in [ListStage::Page, ListStage::Proof] {
        ctx.cancellation = CancellationToken::new();
        let mut router = ListRouterFixture::new(vec![], None);
        let mut draft = Probe::new(&[], false);
        let entered = Arc::new(tokio::sync::Notify::new());
        let mark = entered.clone();
        let (release, wait) = std::sync::mpsc::channel();
        let wait = Mutex::new(wait);
        draft.hook = Arc::new(move |s| {
            if s == stage {
                mark.notify_one();
                wait.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .expect("worker not released");
            }
            Ok(())
        });
        router.turn_list = Some(draft);
        router.install(&runtime);
        let (rt, c) = (runtime.clone(), ctx.clone());
        let task =
            tokio::spawn(async move { rt.list_agent_turns(&c, ".", JobsList::default()).await });
        tokio::time::timeout(Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
        ctx.cancellation.cancel();
        let out = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(out, Err(Error::Cancelled)));
        release.send(()).unwrap();
    }
    let _ = fs::remove_dir_all(root);
}
