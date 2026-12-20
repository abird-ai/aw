//! Optional trusted controller. All roles here are bounded local functions, not AW policies.
use super::{
    compare,
    invoice::{self, Procedure},
    Evidence, Host, Offline, Site, Trials, Worker,
};
use aw_agent_core::{Error, Result};
use aw_control::{AgentRef, HarnessBinding, HarnessField, HarnessRevisionRef, TurnStatus};
use aw_host::harness::evaluation::ExperimentReport;
use aw_store::SessionStore;
use clap::{Parser, ValueEnum};
use std::{
    path::Path,
    sync::{atomic::Ordering::Relaxed, Arc},
};
use tokio::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Task {
    A,
    B,
}

impl Task {
    fn source(self) -> &'static str {
        match self {
            Self::A => "750 P/1/300 Q/1/250 P/1/300 P/2/200",
            Self::B => "910 X/6/400 Y/6/350 X/6/560",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Mode {
    Base,
    Repeat4,
    Repeat8,
    Solo,
    Learned,
    Parallel,
    Sequential,
}

impl Mode {
    fn width(self) -> usize {
        match self {
            Self::Base | Self::Repeat4 | Self::Repeat8 => 0,
            Self::Solo | Self::Learned => 1,
            Self::Parallel | Self::Sequential => 2,
        }
    }

    fn slots(self) -> usize {
        match self {
            Self::Base => 1,
            Self::Repeat4 => 4,
            Self::Repeat8 => 8,
            _ => 4 * self.width(),
        }
    }

    fn library(self) -> bool {
        self.width() != 0 && self != Self::Solo
    }
}

#[derive(Parser)]
#[command(about = "No arguments: fixed-host A2. --harness2: opt in to local invoice experiments.")]
pub struct Options {
    #[arg(long, required = true)]
    harness2: bool,
    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        default_value = "base,repeat4,repeat8,solo,learned,parallel,sequential"
    )]
    mode: Vec<Mode>,
    /// Chronological invoice stream; each task at most once.
    #[arg(long, value_enum, value_delimiter = ',', default_value = "a,b")]
    tasks: Vec<Task>,
    /// Rotate the anonymous final pool, not the source stream.
    #[arg(long, default_value_t = 0)]
    seed: usize,
    /// Shared cap on complete worker envelopes, including validation.
    #[arg(long,default_value_t=102,value_parser=clap::value_parser!(u16).range(0..=102))]
    limit: u16,
    #[arg(long)]
    dry_run: bool,
    /// Drop the live host and recover original results from a cold Store without dispatch.
    #[arg(long)]
    resume: bool,
}

pub fn options() -> Result<Option<Options>> {
    if std::env::args_os().len() == 1 {
        return Ok(None);
    }
    let args = Options::parse();
    if args
        .tasks
        .iter()
        .enumerate()
        .any(|(n, t)| args.tasks[..n].contains(t))
        || args
            .mode
            .iter()
            .enumerate()
            .any(|(n, m)| args.mode[..n].contains(m))
    {
        return Err(Error::Config("duplicate mode or task".into()));
    }
    Ok(Some(args))
}

impl Options {
    pub fn preview(&self) -> bool {
        let mut total = 0;
        println!(
            "Local native catalog; stream={:?} seed={} limit={} spend=$0 tokens=unknown",
            self.tasks, self.seed, self.limit
        );
        for &m in &self.mode {
            total += (m.slots() + 2) * self.tasks.len();
            println!(
                "{m:?} per task: executor={} editor={} selector={} reflection={} paired=2",
                m.slots(),
                3 * m.width(),
                usize::from(m.slots() > 1 && m.width() != 1),
                usize::from(m.width() > 0)
            );
        }
        println!("Requested {total} envelopes; each reserves up to 3 model + 1 delegated attempt, 2 tools. No paid calls.");
        self.dry_run
    }
}

#[derive(Clone)]
struct Draft {
    revision: HarnessRevisionRef,
    digest: String,
    policy: Procedure,
}

struct Sample {
    draft: Draft,
    evidence: Evidence,
}

impl Sample {
    fn answer(&self, host: &Host) -> Result<String> {
        let reading = self.evidence.for_editor(host, || {})?;
        if reading.status != TurnStatus::Completed || reading.answer.is_empty() {
            return Err(Error::Unavailable("no usable completed deliverable"));
        }
        Ok(reading.answer)
    }
}

// Only these fields reach the selector. No labels, traces, identities or revisions.
fn select(source: &str, finals: &[String]) -> Result<usize> {
    invoice::repeated(source)?;
    finals
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .max_by_key(|(_, s)| (s.starts_with("checked "), s.contains(" rows=")))
        .map(|(i, _)| i)
        .ok_or(Error::Unavailable("empty final pool"))
}

struct Adoption {
    selected: usize,
    successful: bool,
}

fn adopt(finals: &[usize], choice: Result<usize>) -> Result<Adoption> {
    let first = *finals
        .first()
        .ok_or(Error::Unavailable("no executed final"))?;
    Ok(match choice.ok().and_then(|n| finals.get(n)) {
        Some(&selected) => Adoption {
            selected,
            successful: true,
        },
        None => Adoption {
            selected: first,
            successful: false,
        },
    })
}

// The only reusable lesson: when line keys collide, check both keys and review
// ordering independently. Support stays in the originating stream, never in a prompt.
#[derive(Clone, Copy)]
enum Advice {
    VerifyOrderOnRepeatedKeys,
}

struct Lesson {
    advice: Advice,
    revision: HarnessRevisionRef,
    support: [usize; 3],
}

struct Decision {
    task: Task,
    samples: Vec<Sample>,
    adoption: Adoption,
    lesson: Option<Lesson>,
}

impl Decision {
    fn chosen(&self) -> &Sample {
        &self.samples[self.adoption.selected]
    }

    fn applicable(&self, host: &Host, task: Task) -> Result<Option<Advice>> {
        let Some(lesson) = &self.lesson else {
            return Ok(None);
        };
        if !invoice::repeated(task.source())? {
            return Ok(None);
        }
        let revision = host
            .service
            .harnesses()
            .get(&host.origin()?, lesson.revision.as_str())?;
        let selected = self.chosen();
        if revision.revision != selected.draft.revision
            || revision.digest != selected.draft.digest
            || Procedure::from_graph(&revision.definition)? != selected.draft.policy
        {
            return Err(Error::Conflict("lesson dependency changed"));
        }
        for i in lesson.support {
            self.samples[i].answer(host)?;
        }
        Ok(Some(lesson.advice))
    }

    fn recover(&self, host: &Host, task: Task) -> Result<()> {
        if self.task != task {
            return Err(Error::Conflict("stream changed"));
        }
        for sample in &self.samples {
            if sample.evidence.run.task != task.source()
                || sample.evidence.run.pin.revision != sample.draft.revision
                || sample.evidence.run.pin.digest != sample.draft.digest
            {
                return Err(Error::Conflict("source or revision changed"));
            }
            sample.answer(host)?;
        }
        Ok(())
    }
}

// A separate bounded index for each owner, configuration and ordered invoice stream.
// An adopted Turn is its reflection key. Lookup, including a lost reply, never appends.
struct Stream {
    origin: AgentRef,
    mode: Mode,
    seed: usize,
    order: Vec<Task>,
    decisions: Vec<Decision>,
}

impl Stream {
    fn freeze(&self, host: &Host, position: usize) -> Result<Option<&Decision>> {
        if self.origin != host.root
            || position != self.decisions.len()
            || position >= self.order.len()
        {
            return Err(Error::Denied("wrong stream or future evidence"));
        }
        if !self.mode.library() {
            return Ok(None);
        }
        for previous in self.decisions.iter().rev() {
            if previous.applicable(host, self.order[position])?.is_some() {
                return Ok(Some(previous));
            }
        }
        Ok(None)
    }

    fn recover(&self, host: &Host) -> Result<usize> {
        if self.origin != host.root {
            return Err(Error::Denied("different audience"));
        }
        let mut recovered = 0;
        for (position, decision) in self.decisions.iter().enumerate() {
            decision.recover(host, self.order[position])?;
            recovered += decision.samples.len();
            let selected = decision.chosen();
            println!(
                "Recovered {:?}/{:?} seed={} decision={} result={} lesson={}",
                self.mode,
                decision.task,
                self.seed,
                selected.evidence.run.key.as_str(),
                selected.answer(host)?,
                decision.lesson.is_some()
            );
        }
        Ok(recovered)
    }
}

#[derive(Default)]
struct Counts {
    editors: usize,
    selectors: usize,
    reflections: usize,
    rejected: usize,
}

struct Search<'a> {
    trials: &'a Trials<'a>,
    parent: &'a Worker,
    name: String,
    task: Task,
    prior: Option<&'a Decision>,
    counts: Counts,
    samples: Vec<Sample>,
}

struct Probes {
    base: usize,
    general: usize,
    domain: usize,
}

// General and domain proposals see exactly the same pre-probe observation.
fn propose(
    start: Procedure,
    references: &[String],
    advice: Option<Advice>,
    lane: usize,
) -> [(Procedure, &'static str); 2] {
    let mut general = start;
    if references.iter().any(|s| s.starts_with("draft ")) {
        general.check = true;
    }
    if lane > 0 {
        general.detail = true;
    }
    let mut domain = start;
    domain.group = true;
    domain.decimal = true;
    let learned = matches!(advice, Some(Advice::VerifyOrderOnRepeatedKeys));
    domain.review |= learned || lane > 0;
    [
        (general, "guard unchecked totals and report coverage"),
        (
            domain,
            if learned {
                "reuse key lesson and independently check ordering"
            } else {
                "keep distinct invoices and format currency"
            },
        ),
    ]
}

impl Search<'_> {
    fn answer(&self, i: usize) -> Result<String> {
        self.samples[i].answer(self.trials.host)
    }

    async fn execute(&mut self, draft: Draft) -> Result<usize> {
        let i = self.samples.len();
        let key = format!("{}-run-{i}", self.name);
        let mut worker = self.trials.worker(&key, &draft.revision, &draft.digest)?;
        let evidence = self
            .trials
            .explore(&mut worker, &key, self.task.source())
            .await?;
        self.samples.push(Sample { draft, evidence });
        self.answer(i)?;
        Ok(i)
    }

    fn prepare(&mut self, start: usize, proposal: Procedure, reason: &str) -> Result<Draft> {
        self.counts.editors += 1;
        let host = self.trials.host;
        let ctx = &host.origin()?;
        let harnesses = host.service.harnesses();
        let prior = &self.samples[start].draft;
        let before = prior.revision.as_str();
        let base = harnesses.fork(ctx, before, None)?;
        let mut draft = base.clone();
        proposal.apply(&mut draft);
        if proposal == prior.policy {
            println!(
                "{}-edit-{}: no change, reuse exact revision",
                self.name, self.counts.editors
            );
            return Ok(prior.clone());
        }
        if Procedure::from_graph(&draft).is_err() {
            self.counts.rejected += 1;
            println!(
                "{}: invalid proposal, retained starting revision",
                self.name
            );
            return Ok(prior.clone());
        }
        let diff = base
            .normalize()
            .unwrap()
            .diff(&draft.clone().normalize().unwrap());
        if diff.fields.is_empty()
            || diff
                .fields
                .iter()
                .any(|f| !matches!(f, HarnessField::Instructions | HarnessField::Hooks))
            || !diff.settings.is_empty()
            || !diff.components.is_empty()
        {
            return Err(Error::Denied("non-procedural edit"));
        }
        let key = format!("{}-edit-{}", self.name, self.counts.editors);
        let prepared = harnesses.prepare_native(ctx, &key, draft, &self.parent.installed)?;
        let receipt = prepared.summary().receipt();
        if prepared.prepared().is_none()
            || harnesses.diff(ctx, before, receipt.revision.as_str())? != diff
        {
            return Err(Error::Conflict("unresolved or changed proposal"));
        }
        println!("{key}: {reason}");
        Ok(Draft {
            revision: receipt.revision.clone(),
            digest: receipt.digest.clone(),
            policy: proposal,
        })
    }

    fn advice(&self) -> Result<Option<Advice>> {
        match self.prior {
            Some(previous) => previous.applicable(self.trials.host, self.task),
            None => Ok(None),
        }
    }

    async fn probe(&mut self, base: usize, lane: usize, references: &[usize]) -> Result<Probes> {
        let start = self.samples[base].draft.policy;
        let observed = references
            .iter()
            .map(|&i| self.answer(i))
            .collect::<Result<Vec<_>>>()?;
        let [(general, gwhy), (domain, dwhy)] = propose(start, &observed, self.advice()?, lane);
        let general = self.prepare(base, general, gwhy)?;
        let domain = self.prepare(base, domain, dwhy)?;
        let general = self.execute(general).await?;
        let domain = self.execute(domain).await?;
        Ok(Probes {
            base,
            general,
            domain,
        })
    }

    fn compose(&mut self, pool: &[Probes], lane: usize) -> Result<Draft> {
        let start = pool.last().unwrap().base;
        let mut keep = self.samples[start].draft.policy;
        for p in pool {
            let reference = self.answer(p.base)?;
            let guard = self.answer(p.general)?;
            let grouped = self.answer(p.domain)?;
            let general = self.samples[p.general].draft.policy;
            let domain = self.samples[p.domain].draft.policy;
            if guard != reference && !guard.starts_with("draft ") {
                keep.check |= general.check;
                keep.detail |= general.detail && lane > 0;
            }
            if grouped != reference && !grouped.starts_with("hold ") {
                keep.group |= domain.group;
                keep.decimal |= domain.decimal;
                keep.review |= domain.review && (self.advice()?.is_some() || lane > 0);
            }
        }
        self.prepare(
            start,
            keep,
            "retain observed checks and non-held grouping changes",
        )
    }

    // K determines information flow, not concurrency or additional permits.
    async fn search(&mut self, mode: Mode, base: Draft, seed: usize) -> Result<Adoption> {
        let k = mode.width();
        let mut references = Vec::new();
        for _ in 0..if k == 0 { mode.slots() } else { k } {
            references.push(self.execute(base.clone()).await?);
        }
        let mut finals = Vec::new();
        if k == 0 {
            finals = references;
        } else if mode == Mode::Sequential {
            let mut current = references[seed % k];
            let mut history = Vec::new();
            for lane in 0..k {
                history.push(self.probe(current, lane, &references).await?);
                let composed = self.compose(&history, lane)?;
                current = self.execute(composed).await?;
                finals.push(current);
                references.push(current);
            }
        } else {
            let mut pool = Vec::new();
            for (lane, &reference) in references.iter().enumerate() {
                pool.push(self.probe(reference, lane, &references).await?);
            }
            let drafts = (0..k)
                .map(|lane| self.compose(&pool, lane))
                .collect::<Result<Vec<_>>>()?;
            for draft in drafts {
                finals.push(self.execute(draft).await?);
            }
        }
        assert_eq!(
            (self.samples.len(), self.counts.editors),
            (mode.slots(), 3 * k)
        );
        if finals.len() == 1 {
            return adopt(&finals, Ok(0));
        }
        self.counts.selectors += 1;
        let n = finals.len();
        finals.rotate_left(seed % n);
        let released = finals
            .iter()
            .map(|&i| self.answer(i))
            .collect::<Result<Vec<_>>>()?;
        adopt(&finals, select(self.task.source(), &released))
    }

    fn reflect(&mut self, adoption: &Adoption) -> Result<Option<Lesson>> {
        self.counts.reflections += 1;
        let i = adoption.selected;
        let selected = &self.samples[i].draft;
        if !adoption.successful
            || self.counts.rejected != 0
            || !invoice::repeated(self.task.source())?
            || !self.answer(i)?.starts_with("checked ")
            || !selected.policy.group
        {
            return Ok(None);
        }
        for (j, sample) in self.samples.iter().enumerate() {
            let policy = sample.draft.policy;
            if policy.check
                && !policy.group
                && self.answer(j)?.starts_with("hold ")
                && self.answer(0)?.starts_with("draft ")
            {
                return Ok(Some(Lesson {
                    advice: Advice::VerifyOrderOnRepeatedKeys,
                    revision: selected.revision.clone(),
                    support: [0, j, i],
                }));
            }
        }
        Ok(None)
    }
}

#[derive(Default)]
struct Totals {
    requested: usize,
    delivered: usize,
    usable: usize,
    scored: u32,
    validations: Vec<(compare::Check, ExperimentReport)>,
    regressions: usize,
    errors: usize,
}

impl Stream {
    async fn advance(
        &mut self,
        trials: &Trials<'_>,
        parent: &Worker,
        task: Task,
        totals: &mut Totals,
    ) -> Result<()> {
        // A lost reflection acknowledgement addresses the same stream entry.
        // Read its original facts, never interpret a retry as the next task.
        let position = self
            .order
            .iter()
            .position(|&t| t == task)
            .ok_or(Error::Denied("unrequested case"))?;
        if let Some(original) = self.decisions.get(position) {
            if self.origin != trials.host.root {
                return Err(Error::Denied("different audience"));
            }
            return original.recover(trials.host, task);
        }
        let prior = self.freeze(trials.host, position)?;
        let learned = prior.is_some();
        let mode = self.mode;
        let base = &parent.pin;
        let mut step = Search {
            trials,
            parent,
            name: format!("{mode:?}-{task:?}"),
            task,
            prior,
            counts: Counts::default(),
            samples: Vec::new(),
        };
        let initial = Draft {
            revision: base.revision.clone(),
            digest: base.digest.clone(),
            policy: Procedure::default(),
        };
        let provider = &trials.provider;
        let start = Instant::now();
        let before = provider.attempts.load(Relaxed);
        let adoption = step.search(mode, initial, self.seed).await?;
        let lesson = if mode.width() > 0 {
            step.reflect(&adoption)?
        } else {
            None
        };
        let answer = step.answer(adoption.selected)?;
        let c = &step.counts;
        let explored = provider.attempts.load(Relaxed);
        println!("{}: {} -> {} reuse={learned} executor={} editor={} selector={} selection_ok={} reflection={} lesson={} rejected={} attempts={} elapsed_ms={}",
            step.name,step.answer(0)?,answer,step.samples.len(),c.editors,c.selectors,adoption.successful,
            c.reflections,lesson.is_some() && mode.library(),c.rejected,explored-before,start.elapsed().as_millis());
        totals.delivered += usize::from(adoption.successful);
        totals.usable += usize::from(adoption.successful && answer.starts_with("checked "));
        let decision = Decision {
            task,
            samples: step.samples,
            adoption,
            lesson: lesson.filter(|_| mode.library()),
        };
        let name = step.name;
        self.decisions.push(decision);
        let decision = self.decisions.last().unwrap();
        if trials.permits.available_permits() < 2 {
            println!(
                "{}: held-out baseline=missing candidate=missing (budget)",
                name
            );
            return Ok(());
        }
        let draft = &decision.chosen().draft;
        let check = compare::Check::invoices(
            &format!("{}-pair", name),
            base.clone(),
            &draft.revision,
            task,
        )?;
        let report = check.execute(trials, &draft.digest).await?;
        let baseline = report.baseline.observed_mean_bps;
        let candidate = report.candidate.observed_mean_bps;
        let scored = report.baseline.scored + report.candidate.scored;
        totals.scored += scored;
        totals.regressions += usize::from(matches!((baseline,candidate),(Some(b),Some(c)) if c<b));
        println!("{} provisional held-out bps: baseline={baseline:?} candidate={candidate:?} graded={scored}/2 attempts={} total_ms={}",
             name,provider.attempts.load(Relaxed)-explored,start.elapsed().as_millis());
        totals.validations.push((check, report));
        Ok(())
    }
}

pub async fn run(args: Options, host: Host, site: Site, path: &Path) -> Result<()> {
    let provider = Arc::new(Offline {
        invoices: true,
        ..Default::default()
    });
    let parent = host.install(site, provider.clone(), None)?;
    let base = parent.pin.clone();
    let trials = Trials::new(&host, path, provider.clone(), args.limit.into(), 300);
    let permits = trials.permits.clone();
    let mut streams = Vec::new();
    let mut totals = Totals::default();
    let mut failure = None;
    for mode in args.mode {
        let mut stream = Stream {
            origin: host.root.clone(),
            mode,
            seed: args.seed,
            order: args.tasks.clone(),
            decisions: Vec::new(),
        };
        for &task in &args.tasks {
            totals.requested += 1;
            if failure.is_some() || permits.available_permits() < mode.slots() {
                println!("{mode:?}-{task:?}: unscheduled; delivery=missing held-out=missing");
                continue;
            }
            if let Err(e) = stream.advance(&trials, &parent, task, &mut totals).await {
                eprintln!("{mode:?}-{task:?}: {e}; incomplete, stop without retry");
                totals.errors += 1;
                failure = Some(e);
            }
        }
        streams.push(stream);
    }
    let attempts = provider.attempts.load(Relaxed);
    let unit = if totals.usable == 0 {
        "n/a".to_owned()
    } else {
        format!(
            "$0 ({:.1} attempts)",
            attempts as f64 / totals.usable as f64
        )
    };
    println!("Coverage={}/{} provisional judgments={}/{} regressions={} errors={} reserved={} attempts={} (child={}) tools={} skill_bytes={} retries=0 cached_executions=0 spend=$0 usable={} cost_per_usable={unit} tokens=unknown",
        totals.delivered,totals.requested,totals.scored,2*totals.requested,totals.regressions,totals.errors,
        usize::from(args.limit)-permits.available_permits(),attempts,provider.child_attempts.load(Relaxed),
        provider.calls.load(Relaxed),provider.skill_bytes.load(Relaxed),totals.usable);
    if let Some(e) = failure {
        return Err(e);
    }
    assert_eq!(parent.state.current()?.value, invoice::SCALE);
    assert!(parent.owner.queue_list()?.is_empty());
    let caller = host.caller.clone();
    drop((parent, trials));
    drop(host);
    let observer = Host::new(
        SessionStore::open(&path.join("store"))?,
        caller,
        base.agent_ref.clone(),
    )?;
    let current = observer
        .service
        .harnesses()
        .binding(&observer.origin()?, base.agent_ref.as_str())?
        .unwrap();
    assert_eq!(HarnessBinding::try_from(current)?, base);
    if args.resume {
        let mut recovered = 0;
        for stream in &streams {
            recovered += stream.recover(&observer)?;
        }
        for (check, report) in &totals.validations {
            if check.report(&observer)? != *report {
                return Err(Error::Conflict("comparison changed"));
            }
            recovered += 2;
        }
        assert_eq!(
            recovered,
            usize::from(args.limit) - permits.available_permits()
        );
        println!(
            "Cold resume: {recovered} original workers, {} offline judgments rebuilt; no dispatch, no new decision or lesson.",totals.scored
        );
    }
    assert_eq!(provider.attempts.load(Relaxed), attempts);
    Ok(())
}

#[tokio::test]
async fn learning_is_ordered_revocable_and_idempotent() -> Result<()> {
    let (temp, host, site) = super::scratch()?;
    let provider = Arc::new(Offline {
        invoices: true,
        ..Default::default()
    });
    let parent = host.install(site, provider.clone(), None)?;
    let trials = Trials::new(&host, &temp.0, provider.clone(), 4, 60);
    let mut stream = Stream {
        origin: host.root.clone(),
        mode: Mode::Learned,
        seed: 0,
        order: vec![Task::A, Task::B],
        decisions: vec![],
    };
    let mut totals = Totals::default();
    assert!(stream.freeze(&host, 1).is_err());
    stream
        .advance(&trials, &parent, Task::A, &mut totals)
        .await?;
    let attempts = provider.attempts.load(Relaxed);
    // Reflection committed but its reply was lost. There are no permits left.
    stream
        .advance(&trials, &parent, Task::A, &mut totals)
        .await?;
    assert_eq!(
        (stream.decisions.len(), totals.delivered, totals.scored),
        (1, 1, 0)
    );
    assert_eq!(provider.attempts.load(Relaxed), attempts);
    let prior = stream.freeze(&host, 1)?.expect("supported key lesson");
    assert_eq!(prior.chosen().answer(&host)?, "checked 7.50");
    assert_eq!(prior.samples[0].draft.revision, parent.pin.revision);
    assert!(prior.recover(&host, Task::B).is_err());
    prior.samples[0].evidence.withdrawn.set(true);
    assert!(stream.freeze(&host, 1).is_err());
    assert!(stream.recover(&host).is_err());
    assert_eq!(provider.attempts.load(Relaxed), attempts);
    Ok(())
}

#[tokio::test]
async fn failed_selection_and_invalid_edits_cannot_teach() -> Result<()> {
    let (temp, host, site) = super::scratch()?;
    let provider = Arc::new(Offline {
        invoices: true,
        ..Default::default()
    });
    let parent = host.install(site, provider.clone(), None)?;
    let trials = Trials::new(&host, &temp.0, provider, 4, 60);
    let mut step = Search {
        trials: &trials,
        parent: &parent,
        name: "test".into(),
        task: Task::A,
        prior: None,
        counts: Counts::default(),
        samples: vec![],
    };
    let base = Draft {
        revision: parent.pin.revision.clone(),
        digest: parent.pin.digest.clone(),
        policy: Procedure::default(),
    };
    let adopted = step.search(Mode::Learned, base, 0).await?;
    assert_eq!((adopted.selected, step.counts.selectors), (3, 0));
    assert!(adopt(&[], select(Task::A.source(), &[])).is_err());
    let fallback = adopt(&[adopted.selected], Ok(99))?;
    assert!(!fallback.successful);
    assert!(step.reflect(&fallback)?.is_none());
    let invalid = Procedure {
        review: true,
        ..Default::default()
    };
    let retained = step.prepare(0, invalid, "review without its required key procedure")?;
    assert_eq!(retained.revision, parent.pin.revision);
    assert_eq!(step.counts.rejected, 1);
    assert!(step.reflect(&adopted)?.is_none());
    assert!(host
        .service
        .operations()
        .get(&host.origin()?, "test-edit-4")?
        .is_none());
    Ok(())
}
