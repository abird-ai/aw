use super::*;
use aw_agent_core::{Extension, HookContext, HookEvent, HookFlow, HookFuture, HookStage};
use aw_store::{HarnessActivationCommit, HarnessActivationStart};
use std::sync::atomic::{AtomicUsize, Ordering};

struct PassThrough {
    name: String,
    stage: HookStage,
    calls: Arc<AtomicUsize>,
}

impl Extension for PassThrough {
    fn name(&self) -> &str {
        &self.name
    }

    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == self.stage
    }

    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Ok(HookFlow::Next(Some(event)))
        })
    }
}

fn definition(selection: &[(ComponentRef, HookStage)]) -> HarnessDefinition {
    let mut g = default_definition();
    let pins: Vec<_> = selection.iter().map(|(pin, _)| pin.clone()).collect();
    g.components.extend(pins.iter().cloned().map(leaf));
    g.hooks = Some(pins);
    g
}

// One checked inventory; each candidate installs only its own ordered suffix.
fn inventory(
    agent: &Agent,
    caller: &PrincipalId,
    entries: &[(ComponentRef, HookStage)],
    calls: &Arc<AtomicUsize>,
) -> Result<FrozenComponents<()>> {
    let registry = ExtensionRegistry::new();
    let graph = definition(entries);
    let (context, strategy, hooks) = registry.register(OWNER, None, |r| {
        let context = r.context("local", "v1", 1, KeepContext)?;
        let strategy = r.loop_strategy("local", "v1", 1, LoopStrategy::new(Default::default())?)?;
        let hooks = entries
            .iter()
            .map(|(pin, stage)| {
                r.hook(
                    &pin.id,
                    &pin.revision,
                    pin.contract_version,
                    PassThrough {
                        name: pin.id.clone(),
                        stage: *stage,
                        calls: calls.clone(),
                    },
                )
            })
            .collect::<aw_agent_core::Result<Vec<_>>>()?;
        Ok((context, strategy, hooks))
    })?;
    let tools = Arc::new(agent.tool_binding_authority().select_tools(&[])?);
    let route = agent
        .provider_accounts()
        .select(caller, "fixture", "echo")?;
    Ok(FrozenComponents::from_resolved(
        graph.components,
        &registry.snapshot()?,
        |r| {
            r.context(&graph.context, &context)?;
            r.loop_strategy(&graph.strategy, &strategy)?;
            r.toolset(&graph.toolset, &tools)?;
            r.route(&graph.route, &route)?;
            for ((pin, _stage), key) in entries.iter().zip(&hooks) {
                r.hook(pin, key)?;
            }
            Ok(())
        },
    )?)
}

#[tokio::test]
#[ignore = "set AW_TIMING_DIR to a fresh private directory; reports local timings"]
async fn prepared_hook_width() -> Result<()> {
    let dir = std::env::var_os("AW_TIMING_DIR").ok_or("set AW_TIMING_DIR")?;
    let dir = Path::new(&dir).canonicalize()?;
    let store = empty_store(&dir)?;
    let caller = PrincipalId::new("local")?;
    let (mut agent, target, project) = receiver(&store, &dir, &caller, Arc::new(LocalFixture))?;
    let ctx = CallContext::from_trusted_host(&caller, &target, &project)?;
    let service = Service::from_store(store.clone());
    let harnesses = service.harnesses();
    let mut entries = Vec::new();
    for (label, stage) in [("prompt", HookStage::Prompt), ("tool", HookStage::Tool)] {
        for n in 0..16 {
            entries.push((
                ComponentRef {
                    role: ComponentRole::Hook,
                    owner: OWNER.into(),
                    id: format!("{label}-{n}"),
                    revision: "v1".into(),
                    contract_version: 1,
                },
                stage,
            ));
        }
    }
    let graphs = [&entries[..0], &entries[..4], &entries[..16], &entries[16..]].map(definition);
    let expected_calls = [0, 4, 16, 0];
    let calls = Arc::new(AtomicUsize::new(0));
    let installed = inventory(&agent, &caller, &entries, &calls)?;
    let candidates = graphs
        .iter()
        .enumerate()
        .map(|(i, g)| harnesses.prepare(&ctx, &format!("candidate-{i}"), g.clone()))
        .collect::<aw_agent_core::Result<Vec<_>>>()?;
    let base = installed.prepare(graphs[0].clone())?.prepared.unwrap();
    let mut selected = harnesses.bind_native(
        &ctx,
        &target,
        candidates[0].revision.as_str(),
        &base,
        &mut agent,
    )?;

    let mut samples: [[Vec<Duration>; 5]; 4] = Default::default();
    // Starting at 0, every directed pair occurs once per cycle. Warm one cycle;
    // the next five give 15 samples per arm with balanced predecessor widths.
    let cycle = [1, 2, 3, 0, 2, 1, 3, 2, 0, 3, 1, 0];
    for (turn, i) in (1..=6 * cycle.len()).zip(cycle.into_iter().cycle()) {
        let before = calls.load(Ordering::Relaxed);
        let request = ActivateHarnessRequest {
            agent_ref: AgentRef::new(target.clone())?,
            revision: candidates[i].revision.clone(),
            expected_binding: selected.binding_revision.into(),
            boundary: HarnessActivationBoundary::NextTurn,
        };
        let key = format!("publish-{turn}");
        let now = Instant::now();
        let HarnessActivationStart::Prepared(change) =
            store.host_harness_activate_prepare(&caller, &target, &key, &request)?
        else {
            panic!("fresh key replayed")
        };
        let preflight = now.elapsed();
        let graph = graphs[i].clone();
        let now = Instant::now();
        let native = installed.prepare(graph)?.prepared.unwrap();
        let resolve = now.elapsed();
        assert_eq!(native.digest(), change.next_pin().digest);
        let native = native.into();
        let now = Instant::now();
        let HarnessActivationCommit::Applied(receipt) = change.commit()? else {
            panic!("fresh publication replayed")
        };
        let publish = now.elapsed();
        selected = harnesses.binding(&ctx, &target)?.unwrap();
        assert_eq!(
            selected.binding_revision,
            receipt.binding.binding_revision.get()
        );
        assert_eq!(selected.digest, candidates[i].digest);
        let now = Instant::now();
        harnesses.restore_with_preparation(&ctx, &selected, Some(&native), &mut agent)?;
        let install = now.elapsed();
        assert_eq!(calls.load(Ordering::Relaxed), before);
        let start = admission(&mut agent).await?;
        assert_eq!(calls.load(Ordering::Relaxed) - before, expected_calls[i]);
        assert_eq!(
            harnesses
                .for_turn(&ctx, &format!("{target}/t:{turn}"))?
                .as_ref(),
            Some(&selected)
        );
        if turn > cycle.len() {
            for (values, duration) in samples[i]
                .iter_mut()
                .zip([resolve, preflight, publish, install, start])
            {
                values.push(duration);
            }
        }
    }
    for ((g, row), callbacks) in graphs.iter().zip(&mut samples).zip(expected_calls) {
        let [resolve, preflight, publish, install, start] = row.each_mut().map(|v| median_us(v));
        println!(
            "components={} hooks={} prompt_calls={callbacks} resolve_us={resolve} preflight_us={preflight} \
             publish_us={publish} install_us={install} start_us={start}",
            g.components.len(),
            g.hooks.as_ref().unwrap().len()
        );
    }
    Ok(())
}
