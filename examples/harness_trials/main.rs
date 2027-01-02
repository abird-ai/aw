//! Run private fixed or contrastive trials through AW's public durable owners.
mod compare;
mod harness2;
mod invoice;
mod worker;

use aw::agent_jobs::Router;
use aw_agent_core::{CancellationToken, Error, PrincipalId, Result, ToolStatus};
use aw_control::{AgentRef, HarnessBinding, HarnessField, OperationKey, TurnRef};
use aw_host::{CallContext, Control, Service};
use aw_store::{HostOperationReceipt, QueueState, SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc},
    time::Duration,
};
use tokio::{sync::Semaphore, time::Instant};
use worker::{Offline, Worker, INITIAL, LABEL};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Site {
    session: String,
    branch: String,
    target: AgentRef,
}

impl Site {
    fn new(root: &Path, store: &SessionStore, caller: &PrincipalId, title: &str) -> Result<Self> {
        let directory = root.join(title);
        fs::create_dir(&directory)?;
        let target = worker::model();
        let (session, branch) = store.create(
            caller,
            title,
            SessionBinding {
                working_directory: directory.clone(),
                tool_root: directory,
                system_prompt: String::new(),
                profile_hint: target.account_id,
                model_hint: target.model,
                destination_fingerprint: "0".repeat(64),
            },
        )?;
        let addr = store.agent_binding(caller, &session.id, &branch.id)?;
        let target = AgentRef::new(addr.canonical_ref()).unwrap();
        Ok(Self {
            session: session.id,
            branch: branch.id,
            target,
        })
    }
}

struct Host {
    store: SessionStore,
    service: Service,
    caller: PrincipalId,
    router: Arc<Router>,
    control: Control<Router>,
    root: AgentRef,
}

impl Host {
    fn new(store: SessionStore, caller: PrincipalId, root: AgentRef) -> Result<Self> {
        let service = Service::from_store(store.clone());
        let router = Arc::new(Router::new(store.clone(), caller.clone(), 1)?);
        let control = Control::new(
            service.clone(),
            caller.clone(),
            root.as_str().into(),
            root.project_ref().to_owned(),
            router.clone(),
        )?;
        Ok(Self {
            store,
            service,
            caller,
            router,
            control,
            root,
        })
    }

    fn origin(&self) -> Result<CallContext<'_>> {
        CallContext::from_trusted_host(&self.caller, self.root.as_str(), self.root.project_ref())
    }

    fn variant(&self, parent: &Worker) -> Result<aw_control::HarnessPrepareReceipt> {
        let harnesses = self.service.harnesses();
        let ctx = &self.origin()?;
        let before = parent.pin.revision.as_str();
        let base = harnesses.fork(ctx, before, None)?;
        let mut edit = base.clone();
        edit.instructions.push(LABEL.into());
        let prepare = |definition: aw_control::HarnessDefinition| {
            let normalized = definition
                .clone()
                .normalize()
                .map_err(|_| Error::Denied("invalid proposal"))?;
            let diff = base.clone().normalize().unwrap().diff(&normalized);
            if diff.fields != [HarnessField::Instructions]
                || !diff.components.is_empty()
                || !diff.settings.is_empty()
            {
                return Err(Error::Denied("outside edit scope"));
            }
            let prepared =
                harnesses.prepare_native(ctx, "variant", definition, &parent.installed)?;
            let receipt = prepared.summary().receipt();
            assert!(prepared.prepared().is_some());
            assert_eq!(
                harnesses.diff(ctx, before, receipt.revision.as_str())?,
                diff
            );
            println!("Prepared change: {:?}", diff.fields);
            Ok(receipt.clone())
        };
        let mut forbidden = edit.clone();
        forbidden.limits.max_tool_calls += 1;
        assert!(matches!(
            prepare(forbidden),
            Err(Error::Denied("outside edit scope"))
        ));
        assert!(self.service.operations().get(ctx, "variant")?.is_none());
        prepare(edit)
    }

    // Read the keyed operation even when the submission reply was lost. Missing,
    // pending and unresolved custody must not enter the dispatch path again.
    fn lookup(&self, key: &OperationKey) -> Result<(String, aw_store::ActorQueueView)> {
        match self
            .service
            .operations()
            .get(&self.origin()?, key.as_str())?
        {
            Some(HostOperationReceipt::Send { agent_ref, receipt }) => Ok((agent_ref, receipt)),
            _ => Err(Error::Unavailable(
                "no original send; inspect, do not retry",
            )),
        }
    }

    fn observe(&self, run: &Original) -> Result<Reading> {
        let (target, receipt) = self.lookup(&run.key)?;
        if target != run.pin.agent_ref.as_str() || receipt.state != QueueState::Settled {
            return Err(Error::Unavailable("not settled for this Agent"));
        }
        let id = receipt
            .turn_id
            .ok_or(Error::Unavailable("no allocated Turn"))?;
        let execution = run.pin.agent_ref.turn_ref(id.into()).unwrap();
        let (_, turn, binding, usage) =
            self.control
                .settled_trial(&run.key, &execution, &worker::model(), run.task)?;
        if binding.binding.as_ref() != Some(&run.pin) {
            return Err(Error::Conflict("historical pin differs"));
        }
        let observation = turn
            .observation
            .ok_or(Error::Unavailable("no observation"))?;
        let result = observation
            .result
            .ok_or(Error::Unavailable("no final result"))?;
        if observation.provider_dispatch_unknown || result.needs_reconciliation {
            return Err(Error::Unavailable("inspect effects"));
        }
        if result.answer_truncated || result.answer.len() > worker::LIMITS.max_output_bytes as usize
        {
            return Err(Error::Limit("incomplete result"));
        }
        Ok(Reading {
            input: receipt.request_id,
            execution,
            answer: result.answer,
            status: observation.status,
            usage,
            add: None,
        })
    }

    fn recheck(&self, execution: &TurnRef) -> Result<()> {
        self.store
            .require_host_turn_view(&self.caller, self.root.as_str(), execution.as_str())
    }
}

// One in-process allowance; each reservation spends the entire fixed Turn
// envelope, even on failure. A child, when enabled, fits inside the same reservation.
struct Trials<'a> {
    host: &'a Host,
    directory: &'a Path,
    provider: Arc<Offline>,
    stop: CancellationToken,
    deadline: Instant,
    permits: Arc<Semaphore>,
    reserve: Arc<dyn Fn() -> Result<()> + Send + Sync>,
}

struct Original {
    key: OperationKey,
    task: &'static str,
    pin: HarnessBinding,
}

impl<'a> Trials<'a> {
    fn new(
        host: &'a Host,
        directory: &'a Path,
        provider: Arc<Offline>,
        limit: usize,
        seconds: u64,
    ) -> Self {
        let permits = Arc::new(Semaphore::new(limit));
        Self {
            host,
            directory,
            provider,
            stop: CancellationToken::new(),
            deadline: Instant::now() + Duration::from_secs(seconds),
            permits: permits.clone(),
            reserve: Arc::new(move || {
                permits
                    .try_acquire()
                    .map(|p| p.forget())
                    .map_err(|_| Error::Limit("trial budget spent"))
            }),
        }
    }

    fn worker(
        &self,
        name: &str,
        revision: &aw_control::HarnessRevisionRef,
        digest: &str,
    ) -> Result<Worker> {
        let host = self.host;
        let site = Site::new(self.directory, &host.store, &host.caller, name)?;
        let worker = host.install(site, self.provider.clone(), Some(revision))?;
        assert_eq!(&worker.pin.revision, revision);
        assert_eq!(worker.pin.digest, digest);
        assert_eq!(worker.state.current()?.value, self.provider.initial());
        host.router.register_live_owner(
            worker.pin.agent_ref.as_str(),
            worker.owner.clone(),
            worker.agent.tool_binding_authority(),
        )?;
        Ok(worker)
    }

    async fn drive(&self, worker: &mut Worker, input: &str) -> Result<aw_agent_core::TurnRecord> {
        let admitted = worker
            .owner
            .admit_next_queued(&worker.agent)?
            .ok_or(Error::Unavailable("no pending Input"))?;
        assert_eq!(admitted.request.request_id, input);
        let id = admitted.claim.unwrap().turn_id;
        let turn = worker
            .owner
            .run_once(&mut worker.agent, |_| Ok(()))
            .await?
            .ok_or(Error::Unavailable("no original Turn"))?;
        assert_eq!(turn.id, id);
        let target = worker.pin.agent_ref.as_str();
        let historical = self
            .host
            .service
            .harnesses()
            .for_turn(
                &self.host.origin()?,
                worker.pin.agent_ref.turn_ref(id.into()).unwrap().as_str(),
            )?
            .unwrap();
        assert_eq!(HarnessBinding::try_from(historical)?, worker.pin);
        assert_eq!(worker.owner.queue_fact(input)?.state, QueueState::Settled);
        self.host.router.clear_live_owner(target)?;
        Ok(turn)
    }

    fn send(&self, run: &Original) -> Result<()> {
        let ctx = self
            .host
            .origin()?
            .for_request(&self.stop, self.deadline, &*self.reserve);
        self.host.service.agents().send(
            ctx,
            run.key.as_str(),
            run.pin.agent_ref.as_str(),
            run.task,
            None,
            self.host.router.as_ref(),
        )?;
        Ok(()) // Simulate losing the acceptance reply. No allocated ID retained here.
    }

    async fn explore(
        &self,
        worker: &mut Worker,
        key: &str,
        task: &'static str,
    ) -> Result<Evidence> {
        let run = Original {
            key: OperationKey::new(key).unwrap(),
            task,
            pin: worker.pin.clone(),
        };
        self.send(&run)?;
        let (target, pending) = self.host.lookup(&run.key)?;
        assert_eq!(target, run.pin.agent_ref.as_str());
        assert_eq!(pending.state, QueueState::Pending);
        assert!(pending.turn_id.is_none());
        let turn = self.drive(worker, &pending.request_id).await?;
        let result = self.host.observe(&run)?;
        assert_eq!(turn.answer, result.answer);
        assert_eq!(pending.request_id, result.input);
        // Capture only the permitted add status, not Tool arguments or payloads.
        let add = match turn.tool_records.as_slice() {
            [record] if record.call.name == worker::ADD => Some(record.status.clone()),
            _ => None,
        };
        Ok(Evidence {
            run,
            input: result.input,
            execution: result.execution,
            add,
            withdrawn: Cell::new(false),
        })
    }
}

// Original owner reads and editor projections use the same historical facts.
// Add status is a live observation, not reconstructible from a public answer.
struct Reading {
    input: String,
    execution: TurnRef,
    status: aw_control::TurnStatus,
    answer: String,
    usage: Option<aw_agent_core::UsageSummary>,
    add: Option<ToolStatus>,
}

struct Evidence {
    run: Original,
    input: String,
    execution: TurnRef,
    add: Option<ToolStatus>,
    withdrawn: Cell<bool>,
}

impl Evidence {
    fn for_editor(&self, host: &Host, after_read: impl FnOnce()) -> Result<Reading> {
        if self.withdrawn.get() {
            return Err(Error::Denied("evidence withdrawn"));
        }
        let mut current = host.observe(&self.run)?;
        if current.input != self.input || current.execution != self.execution {
            return Err(Error::Conflict("original execution changed"));
        }
        after_read();
        host.recheck(&self.execution)?;
        if self.withdrawn.get() {
            return Err(Error::Denied("evidence withdrawn"));
        }
        current.add.clone_from(&self.add);
        Ok(current)
    }
}

fn scratch() -> Result<(Scratch, Host, Site)> {
    let path = std::env::temp_dir().join(format!("aw-trials-{:016x}", getrandom::u64().unwrap()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&path)?;
    let temp = Scratch(path);
    let db = temp.0.join("store");
    let caller = PrincipalId::new("local")?;
    let store = SessionStore::open(&db)?;
    let site = Site::new(&temp.0, &store, &caller, "parent")?;
    let host = Host::new(store, caller.clone(), site.target.clone())?;
    Ok((temp, host, site))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let options = harness2::options()?;
    if let Some(args) = &options {
        if args.preview() {
            return Ok(());
        }
    }
    let (temp, host, site) = scratch()?;
    let db = temp.0.join("store");
    let caller = host.caller.clone();
    if let Some(args) = options {
        return harness2::run(args, host, site, &temp.0).await;
    }
    let provider = Arc::new(Offline::default());
    let parent = host.install(site, provider.clone(), None)?;
    let base = parent.pin.clone();
    let candidate = host.variant(&parent)?;
    assert_eq!(provider.attempts.load(Ordering::Relaxed), 0);

    let trials = Trials::new(&host, &temp.0, provider.clone(), 5, 60);
    let mut one = trials.worker("original", &base.revision, &base.digest)?;
    let mut two = trials.worker("edited", &candidate.revision, &candidate.digest)?;
    let a = trials.explore(&mut one, "first", "Add 2").await?;
    assert_eq!(one.state.current()?.value, 42);
    assert_eq!(two.state.current()?.value, INITIAL);
    let b = trials.explore(&mut two, "second", "Add 2").await?;
    assert_eq!(two.state.current()?.value, 42);
    let reference = a.for_editor(&host, || {})?;
    let edited = b.for_editor(&host, || {})?;
    for reading in [&reference, &edited] {
        assert_eq!(reading.status, aw_control::TurnStatus::Completed);
        assert_eq!(reading.add, Some(ToolStatus::Succeeded));
        let usage = reading.usage.as_ref().unwrap();
        assert_eq!((usage.model_calls, usage.output_tokens), (2, None));
        assert!(!reading.answer.contains("judge-only:"));
    }
    assert_eq!(reference.answer, "42");
    assert_eq!(edited.answer, "total=42");
    println!(
        "Matched private executions: {} -> {}",
        reference.answer, edited.answer
    );
    let mut invalid = trials.worker("invalid", &base.revision, &base.digest)?;
    let failed = trials.explore(&mut invalid, "invalid", "Add 12").await?;
    assert_eq!(
        failed.for_editor(&host, || {})?.add,
        Some(ToolStatus::Failed)
    );
    assert_eq!(invalid.state.current()?.value, INITIAL);
    assert!(matches!(
        b.for_editor(&host, || b.withdrawn.set(true)),
        Err(Error::Denied(_))
    ));
    assert!(b.for_editor(&host, || {}).is_err());
    let check = compare::Check::new(base.clone(), &candidate)?;
    let report = check.execute(&trials, &candidate.digest).await?;
    let extra = trials.worker("over-budget", &base.revision, &base.digest)?;
    let rejected = Original {
        key: OperationKey::new("extra").unwrap(),
        task: "Add 3",
        pin: extra.pin.clone(),
    };
    assert!(matches!(
        trials.send(&rejected),
        Err(Error::Limit("trial budget spent"))
    ));
    assert!(extra.owner.queue_list()?.is_empty());
    assert!(host
        .service
        .operations()
        .get(&host.origin()?, "extra")?
        .is_none());
    assert_eq!(parent.state.current()?.value, INITIAL);
    assert!(parent.owner.queue_list()?.is_empty());
    let entries = || {
        (
            provider.attempts.load(Ordering::Relaxed),
            provider.calls.load(Ordering::Relaxed),
        )
    };
    assert_eq!(entries(), (10, 5));
    drop((one, two, invalid, extra, parent, trials));
    drop(host);

    // Reopen for observation only: no new allowance, Agent, State writer or provider.
    let observer = Host::new(SessionStore::open(&db)?, caller, base.agent_ref.clone())?;
    let recovered = observer.observe(&failed.run)?;
    assert_eq!(recovered.add, None);
    assert_eq!(recovered.execution, failed.execution);
    assert_eq!(observer.observe(&a.run)?.answer, reference.answer);
    let ordinary = observer
        .store
        .agent_turn_get(
            &observer.caller,
            observer.root.as_str(),
            reference.execution.as_str(),
        )?
        .unwrap();
    assert_eq!(ordinary.result.unwrap().answer, reference.answer);
    assert_eq!(check.report(&observer)?, report);
    let current = observer
        .service
        .harnesses()
        .binding(&observer.origin()?, base.agent_ref.as_str())?
        .unwrap();
    assert_eq!(HarnessBinding::try_from(current)?, base);
    assert_eq!(entries(), (10, 5));
    println!("Reopened: no replay; tool detail absent, not success. Parent unchanged. 10 model attempts, 5 tool calls; tokens unknown.");
    Ok(())
}
